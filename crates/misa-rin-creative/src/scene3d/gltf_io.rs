use glam::{Mat4, Quat, Vec2, Vec3};

use super::Scene3dError;

// ============================================================================
// GLB 二进制访问器解析辅助（支持 u8/u16/u32 索引、稀疏访问器与完整边界校验）
// ============================================================================

pub(super) fn read_buffer_view<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    bv_idx: usize,
) -> Result<&'a [u8], Scene3dError> {
    let bv = bvs.get(bv_idx).ok_or_else(|| {
        Scene3dError::InvalidAccessor(format!("bufferView {bv_idx} out of range"))
    })?;
    let offset = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let len = bv
        .get("byteLength")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            Scene3dError::InvalidAccessor(format!("bufferView {bv_idx} missing byteLength"))
        })? as usize;
    let end = offset
        .checked_add(len)
        .ok_or_else(|| Scene3dError::InvalidAccessor(format!("bufferView {bv_idx} overflow")))?;
    bin.get(offset..end)
        .ok_or_else(|| Scene3dError::InvalidAccessor(format!("bufferView {bv_idx} slice OOB")))
}

pub(super) fn accessor_slice<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<(&'a [u8], usize, u64, usize), Scene3dError> {
    let acc = accs
        .get(acc_idx)
        .ok_or_else(|| Scene3dError::InvalidAccessor(format!("accessor {acc_idx} out of range")))?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            Scene3dError::InvalidAccessor(format!("accessor {acc_idx} missing bufferView"))
        })? as usize;
    let count =
        acc.get("count").and_then(|v| v.as_u64()).ok_or_else(|| {
            Scene3dError::InvalidAccessor(format!("accessor {acc_idx} missing count"))
        })? as usize;
    let comp_type = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            Scene3dError::InvalidAccessor(format!("accessor {acc_idx} missing componentType"))
        })?;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv = bvs.get(bv_idx).ok_or_else(|| {
        Scene3dError::InvalidAccessor(format!("bufferView {bv_idx} out of range"))
    })?;
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let slice = read_buffer_view(bin, bvs, bv_idx)?;
    let sub = slice
        .get(acc_off..)
        .ok_or_else(|| Scene3dError::InvalidAccessor(format!("accessor {acc_idx} offset OOB")))?;
    Ok((sub, count, comp_type, stride))
}

pub(super) fn read_vec2_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Vec2>, Scene3dError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5126 => {
            let step = if stride > 0 { stride } else { 8 };
            for i in 0..count {
                let o = i * step;
                if o + 8 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} VEC2 f32 OOB"
                    )));
                }
                let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
                let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
                out.push(Vec2::new(x, y));
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                if o + 4 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} VEC2 u16 OOB"
                    )));
                }
                let x = u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as f32 / 65535.0;
                let y = u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()) as f32 / 65535.0;
                out.push(Vec2::new(x, y));
            }
        }
        5121 => {
            let step = if stride > 0 { stride } else { 2 };
            for i in 0..count {
                let o = i * step;
                if o + 2 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} VEC2 u8 OOB"
                    )));
                }
                out.push(Vec2::new(
                    data[o] as f32 / 255.0,
                    data[o + 1] as f32 / 255.0,
                ));
            }
        }
        _ => {
            return Err(Scene3dError::InvalidAccessor(format!(
                "unsupported VEC2 componentType {comp}"
            )));
        }
    }
    Ok(out)
}

pub(super) fn read_vec3_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Vec3>, Scene3dError> {
    let acc = accs
        .get(acc_idx)
        .ok_or_else(|| Scene3dError::InvalidAccessor(format!("accessor {acc_idx} out of range")))?;
    let count =
        acc.get("count").and_then(|v| v.as_u64()).ok_or_else(|| {
            Scene3dError::InvalidAccessor(format!("accessor {acc_idx} missing count"))
        })? as usize;
    let comp = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            Scene3dError::InvalidAccessor(format!("accessor {acc_idx} missing componentType"))
        })?;
    if comp != 5126 {
        return Err(Scene3dError::InvalidAccessor(format!(
            "expected f32 VEC3, got {comp}"
        )));
    }

    let mut out = if acc.get("bufferView").and_then(|v| v.as_u64()).is_some() {
        let (data, _, _, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
        let step = if stride > 0 { stride } else { 12 };
        let mut base = Vec::with_capacity(count);
        for i in 0..count {
            let o = i * step;
            if o + 12 > data.len() {
                return Err(Scene3dError::InvalidAccessor(format!(
                    "accessor {acc_idx} VEC3 element {i} OOB"
                )));
            }
            let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
            let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
            let z = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap());
            base.push(Vec3::new(x, y, z));
        }
        base
    } else {
        vec![Vec3::ZERO; count]
    };

    if let Some(sparse) = acc.get("sparse") {
        let s_count = sparse.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        if s_count > 0 {
            let idx_obj = sparse.get("indices").ok_or_else(|| {
                Scene3dError::InvalidAccessor(format!("sparse accessor {acc_idx} missing indices"))
            })?;
            let val_obj = sparse.get("values").ok_or_else(|| {
                Scene3dError::InvalidAccessor(format!("sparse accessor {acc_idx} missing values"))
            })?;
            let idx_bv = idx_obj
                .get("bufferView")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    Scene3dError::InvalidAccessor(format!(
                        "sparse indices {acc_idx} missing bufferView"
                    ))
                })? as usize;
            let idx_off = idx_obj
                .get("byteOffset")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            let idx_comp = idx_obj
                .get("componentType")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    Scene3dError::InvalidAccessor(format!(
                        "sparse indices {acc_idx} missing componentType"
                    ))
                })?;
            let val_bv = val_obj
                .get("bufferView")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    Scene3dError::InvalidAccessor(format!(
                        "sparse values {acc_idx} missing bufferView"
                    ))
                })? as usize;
            let val_off = val_obj
                .get("byteOffset")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;

            let idx_slice = read_buffer_view(bin, bvs, idx_bv)?
                .get(idx_off..)
                .ok_or_else(|| {
                    Scene3dError::InvalidAccessor(format!("sparse indices {acc_idx} offset OOB"))
                })?;
            let val_slice = read_buffer_view(bin, bvs, val_bv)?
                .get(val_off..)
                .ok_or_else(|| {
                    Scene3dError::InvalidAccessor(format!("sparse values {acc_idx} offset OOB"))
                })?;

            for k in 0..s_count {
                let target_i = match idx_comp {
                    5121 => {
                        if k >= idx_slice.len() {
                            return Err(Scene3dError::InvalidAccessor(format!(
                                "sparse u8 index {k} OOB"
                            )));
                        }
                        idx_slice[k] as usize
                    }
                    5123 => {
                        let o = k * 2;
                        if o + 2 > idx_slice.len() {
                            return Err(Scene3dError::InvalidAccessor(format!(
                                "sparse u16 index {k} OOB"
                            )));
                        }
                        u16::from_le_bytes(idx_slice[o..o + 2].try_into().unwrap()) as usize
                    }
                    5125 => {
                        let o = k * 4;
                        if o + 4 > idx_slice.len() {
                            return Err(Scene3dError::InvalidAccessor(format!(
                                "sparse u32 index {k} OOB"
                            )));
                        }
                        u32::from_le_bytes(idx_slice[o..o + 4].try_into().unwrap()) as usize
                    }
                    other => {
                        return Err(Scene3dError::InvalidAccessor(format!(
                            "unsupported sparse index componentType {other}"
                        )));
                    }
                };
                let vo = k * 12;
                if vo + 12 > val_slice.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "sparse VEC3 value {k} OOB"
                    )));
                }
                let x = f32::from_le_bytes(val_slice[vo..vo + 4].try_into().unwrap());
                let y = f32::from_le_bytes(val_slice[vo + 4..vo + 8].try_into().unwrap());
                let z = f32::from_le_bytes(val_slice[vo + 8..vo + 12].try_into().unwrap());
                if let Some(slot) = out.get_mut(target_i) {
                    *slot = Vec3::new(x, y, z);
                }
            }
        }
    }

    Ok(out)
}

pub(super) fn read_vec4_norm_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<[f32; 4]>, Scene3dError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5126 => {
            let step = if stride > 0 { stride } else { 16 };
            for i in 0..count {
                let o = i * step;
                if o + 16 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} VEC4 f32 OOB"
                    )));
                }
                out.push([
                    f32::from_le_bytes(data[o..o + 4].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap()),
                ]);
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 8 };
            for i in 0..count {
                let o = i * step;
                if o + 8 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} VEC4 u16 OOB"
                    )));
                }
                out.push([
                    u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 4..o + 6].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 6..o + 8].try_into().unwrap()) as f32 / 65535.0,
                ]);
            }
        }
        5121 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                if o + 4 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} VEC4 u8 OOB"
                    )));
                }
                out.push([
                    data[o] as f32 / 255.0,
                    data[o + 1] as f32 / 255.0,
                    data[o + 2] as f32 / 255.0,
                    data[o + 3] as f32 / 255.0,
                ]);
            }
        }
        _ => {
            return Err(Scene3dError::InvalidAccessor(format!(
                "unsupported VEC4 componentType {comp}"
            )));
        }
    }
    Ok(out)
}

pub(super) fn read_joints_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<[u16; 4]>, Scene3dError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5121 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                if o + 4 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} JOINTS u8 OOB"
                    )));
                }
                out.push([
                    data[o] as u16,
                    data[o + 1] as u16,
                    data[o + 2] as u16,
                    data[o + 3] as u16,
                ]);
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 8 };
            for i in 0..count {
                let o = i * step;
                if o + 8 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} JOINTS u16 OOB"
                    )));
                }
                out.push([
                    u16::from_le_bytes(data[o..o + 2].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 4..o + 6].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 6..o + 8].try_into().unwrap()),
                ]);
            }
        }
        _ => {
            return Err(Scene3dError::InvalidAccessor(format!(
                "unsupported JOINTS_0 componentType {comp}"
            )));
        }
    }
    Ok(out)
}

pub(super) fn read_indices_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<u32>, Scene3dError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5121 => {
            let step = if stride > 0 { stride } else { 1 };
            for i in 0..count {
                let o = i * step;
                if o >= data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} indices u8 OOB"
                    )));
                }
                out.push(data[o] as u32);
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 2 };
            for i in 0..count {
                let o = i * step;
                if o + 2 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} indices u16 OOB"
                    )));
                }
                out.push(u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as u32);
            }
        }
        5125 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                if o + 4 > data.len() {
                    return Err(Scene3dError::InvalidAccessor(format!(
                        "accessor {acc_idx} indices u32 OOB"
                    )));
                }
                out.push(u32::from_le_bytes(data[o..o + 4].try_into().unwrap()));
            }
        }
        _ => {
            return Err(Scene3dError::InvalidAccessor(format!(
                "unsupported indices componentType {comp}"
            )));
        }
    }
    Ok(out)
}

pub(super) fn read_mat4_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Mat4>, Scene3dError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    if comp != 5126 {
        return Err(Scene3dError::InvalidAccessor(format!(
            "expected f32 MAT4, got {comp}"
        )));
    }
    let step = if stride > 0 { stride } else { 64 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * step;
        if o + 64 > data.len() {
            return Err(Scene3dError::InvalidAccessor(format!(
                "accessor {acc_idx} MAT4 OOB"
            )));
        }
        let mut cols = [0.0f32; 16];
        for k in 0..16 {
            cols[k] = f32::from_le_bytes(data[o + k * 4..o + k * 4 + 4].try_into().unwrap());
        }
        out.push(Mat4::from_cols_array(&cols));
    }
    Ok(out)
}

pub(super) fn read_vec3_opt(v: Option<&serde_json::Value>) -> Option<Vec3> {
    let a = v?.as_array()?;
    if a.len() < 3 {
        return None;
    }
    Some(Vec3::new(
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
    ))
}

pub(super) fn read_quat_opt(v: Option<&serde_json::Value>) -> Option<Quat> {
    let a = v?.as_array()?;
    if a.len() < 4 {
        return None;
    }
    Some(Quat::from_xyzw(
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
        a[3].as_f64()? as f32,
    ))
}

/// 零依赖标准 Base64 解码器（供 `meta_json` 内嵌参考线 PNG 使用）
pub(super) fn decode_base64_str(input: &str) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("invalid base64 byte"),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

