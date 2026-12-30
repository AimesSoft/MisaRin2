//! `LegMesh`（`legs.glb` 解析与蒙皮）、Surface Nets 人台网格生成、平面裁切与支撑道具网格。

use super::figure::{LEGS_GLB_ZIP_B64, decode_base64, lower_figure, upper_figure};
use super::kinematics::{
    BOARD_DEPTH, BOARD_HEIGHT, BOARD_ROUND, BOARD_WIDTH, BOARD_Z, BodyPrimitive, CutPlane,
    FLOOR_HEIGHT, FLOOR_RADIUS, FLOOR_ROUND, FLOOR_Z, Figure, STOOL_RADIUS, STOOL_ROUND, STOOL_Z,
    TorsoFrames, visible_stool_height,
};
use super::sdf::{BodyShape, shape_sdf, smooth_union};
use super::skeleton::{BodyHalf, TORSO_SCALE};
use crate::handref::types::{
    FabricFinish, MeshMaterialKind, RenderMesh, TORSO_JOINT_COUNT, UpperFigure,
};
use glam::{DVec3, Mat4, Vec3};
use std::collections::{BTreeMap, HashMap};
use std::f32::consts::{PI, TAU};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::OnceLock;

// ============================================================================
// legs.glb 加载器（2912 顶点 / 5652 三角形 / WEIGHTS_0 u8 ÷ 255.0）与蒙皮
// ============================================================================

/// 加载后的下身真实腿部网格（静止姿态）。
#[derive(Debug, Clone)]
pub struct LegMesh {
    pub rest_positions: Vec<[f32; 3]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl LegMesh {
    /// 从标准 GLB 2.0 二进制字节解析 `POSITION`、`JOINTS_0`、`WEIGHTS_0`（u8 自动 `/ 255.0`）与三角形索引。
    pub fn from_glb_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
            return Err("无效的 GLB 魔数".into());
        }
        let u32_le = |off: usize| -> u32 {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        let version = u32_le(4);
        if version != 2 {
            return Err(format!("不支持的 GLB 版本: {version}"));
        }
        let json_len = u32_le(12) as usize;
        if &bytes[16..20] != b"JSON" || 20 + json_len + 8 > bytes.len() {
            return Err("GLB JSON chunk 损坏".into());
        }
        let json_str = std::str::from_utf8(&bytes[20..20 + json_len])
            .map_err(|e| format!("GLB JSON UTF-8 错误: {e}"))?;
        let bin_hdr = 20 + json_len;
        let bin_len = u32_le(bin_hdr) as usize;
        if &bytes[bin_hdr + 4..bin_hdr + 8] != b"BIN\0" || bin_hdr + 8 + bin_len > bytes.len() {
            return Err("GLB BIN chunk 损坏".into());
        }
        let bin = &bytes[bin_hdr + 8..bin_hdr + 8 + bin_len];

        let root: serde_json::Value =
            serde_json::from_str(json_str).map_err(|e| format!("GLB JSON 解析失败: {e}"))?;
        let prim = &root["meshes"][0]["primitives"][0];
        let attrs = &prim["attributes"];
        let accessors = root["accessors"].as_array().ok_or("GLB 缺少 accessors")?;
        let views = root["bufferViews"]
            .as_array()
            .ok_or("GLB 缺少 bufferViews")?;

        let slice_of = |acc_idx: usize| -> Result<(&[u8], usize, u64), String> {
            let acc = &accessors[acc_idx];
            let bv_idx = acc["bufferView"]
                .as_u64()
                .ok_or("accessor 缺少 bufferView")? as usize;
            let bv = &views[bv_idx];
            let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let len = bv["byteLength"]
                .as_u64()
                .ok_or("bufferView 缺少 byteLength")? as usize;
            let count = acc["count"].as_u64().ok_or("accessor 缺少 count")? as usize;
            let comp = acc["componentType"]
                .as_u64()
                .ok_or("accessor 缺少 componentType")?;
            if off + len > bin.len() {
                return Err("GLB bufferView 越界".into());
            }
            Ok((&bin[off..off + len], count, comp))
        };

        let pos_acc = attrs["POSITION"].as_u64().ok_or("缺少 POSITION")? as usize;
        let jnt_acc = attrs["JOINTS_0"].as_u64().ok_or("缺少 JOINTS_0")? as usize;
        let wgt_acc = attrs["WEIGHTS_0"].as_u64().ok_or("缺少 WEIGHTS_0")? as usize;
        let idx_acc = prim["indices"].as_u64().ok_or("缺少 indices")? as usize;

        let (pos_bytes, vcount, pos_comp) = slice_of(pos_acc)?;
        if pos_comp != 5126 || pos_bytes.len() < vcount * 12 {
            return Err("POSITION 格式不是 f32x3".into());
        }
        let mut rest_positions = Vec::with_capacity(vcount);
        for i in 0..vcount {
            let b = i * 12;
            let x = f32::from_le_bytes(pos_bytes[b..b + 4].try_into().unwrap());
            let y = f32::from_le_bytes(pos_bytes[b + 4..b + 8].try_into().unwrap());
            let z = f32::from_le_bytes(pos_bytes[b + 8..b + 12].try_into().unwrap());
            rest_positions.push([x, y, z]);
        }

        let (jnt_bytes, jcount, jnt_comp) = slice_of(jnt_acc)?;
        if jcount != vcount {
            return Err("JOINTS_0 数量与顶点不匹配".into());
        }
        let mut joints = Vec::with_capacity(vcount);
        match jnt_comp {
            5121 => {
                for i in 0..vcount {
                    let b = i * 4;
                    joints.push([
                        jnt_bytes[b] as u16,
                        jnt_bytes[b + 1] as u16,
                        jnt_bytes[b + 2] as u16,
                        jnt_bytes[b + 3] as u16,
                    ]);
                }
            }
            5123 => {
                for i in 0..vcount {
                    let b = i * 8;
                    joints.push([
                        u16::from_le_bytes([jnt_bytes[b], jnt_bytes[b + 1]]),
                        u16::from_le_bytes([jnt_bytes[b + 2], jnt_bytes[b + 3]]),
                        u16::from_le_bytes([jnt_bytes[b + 4], jnt_bytes[b + 5]]),
                        u16::from_le_bytes([jnt_bytes[b + 6], jnt_bytes[b + 7]]),
                    ]);
                }
            }
            _ => return Err(format!("不支持的 JOINTS_0 类型: {jnt_comp}")),
        }

        let (wgt_bytes, wcount, wgt_comp) = slice_of(wgt_acc)?;
        if wcount != vcount {
            return Err("WEIGHTS_0 数量与顶点不匹配".into());
        }
        let mut weights = Vec::with_capacity(vcount);
        match wgt_comp {
            5121 => {
                // legs.glb 使用 u8 归一化字节权重，显式除以 255.0 还原为 0..=1
                for i in 0..vcount {
                    let b = i * 4;
                    weights.push([
                        wgt_bytes[b] as f32 / 255.0,
                        wgt_bytes[b + 1] as f32 / 255.0,
                        wgt_bytes[b + 2] as f32 / 255.0,
                        wgt_bytes[b + 3] as f32 / 255.0,
                    ]);
                }
            }
            5126 => {
                for i in 0..vcount {
                    let b = i * 16;
                    weights.push([
                        f32::from_le_bytes(wgt_bytes[b..b + 4].try_into().unwrap()),
                        f32::from_le_bytes(wgt_bytes[b + 4..b + 8].try_into().unwrap()),
                        f32::from_le_bytes(wgt_bytes[b + 8..b + 12].try_into().unwrap()),
                        f32::from_le_bytes(wgt_bytes[b + 12..b + 16].try_into().unwrap()),
                    ]);
                }
            }
            _ => return Err(format!("不支持的 WEIGHTS_0 类型: {wgt_comp}")),
        }

        let (idx_bytes, icount, idx_comp) = slice_of(idx_acc)?;
        let mut indices = Vec::with_capacity(icount);
        match idx_comp {
            5123 => {
                for i in 0..icount {
                    let b = i * 2;
                    indices.push(u16::from_le_bytes([idx_bytes[b], idx_bytes[b + 1]]) as u32);
                }
            }
            5125 => {
                for i in 0..icount {
                    let b = i * 4;
                    indices.push(u32::from_le_bytes(idx_bytes[b..b + 4].try_into().unwrap()));
                }
            }
            _ => return Err(format!("不支持的 indices 类型: {idx_comp}")),
        }

        Ok(Self {
            rest_positions,
            joints,
            weights,
            indices,
        })
    }

    pub fn from_glb_path(path: &Path) -> Result<Self, String> {
        let bytes =
            std::fs::read(path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
        Self::from_glb_bytes(&bytes)
    }

    /// 加载内置 `legs.glb`（2912 顶点、5652 三角形），支持外部资产覆盖且全 6 端（含 WASM）零路径依赖。
    pub fn load_default() -> Result<&'static Self, String> {
        static CACHE: OnceLock<Result<LegMesh, String>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let zip_bytes = decode_base64(LEGS_GLB_ZIP_B64)?;
                let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
                    .map_err(|e| format!("解压内置 legs.glb.zip 失败: {e}"))?;
                let mut file = archive
                    .by_index(0)
                    .map_err(|e| format!("读取内置 legs.glb 条目失败: {e}"))?;
                let mut glb = Vec::with_capacity(file.size() as usize);
                file.read_to_end(&mut glb)
                    .map_err(|e| format!("读取内置 legs.glb 内容失败: {e}"))?;
                Self::from_glb_bytes(&glb)
            })
            .as_ref()
            .map_err(|e| e.clone())
    }

    /// 将腿部网格按当前姿态蒙皮并执行膝窝压缩，转换为场景空间 `RenderMesh`（`part_id = 1`）。
    pub fn to_posed_render_mesh(
        &self,
        figure: &Figure,
        frames: &TorsoFrames,
        body: Option<&BodyShape>,
    ) -> RenderMesh {
        let mut mats = [Mat4::IDENTITY; TORSO_JOINT_COUNT];
        for j in 0..TORSO_JOINT_COUNT {
            let bind_inv = Mat4::from_translation(-figure.rest[j]);
            let cur = Mat4::from_rotation_translation(frames.q[j], frames.p[j]);
            mats[j] = cur * bind_inv;
        }
        let mut posed = vec![[0.0f32; 3]; self.rest_positions.len()];
        for i in 0..self.rest_positions.len() {
            let p = Vec3::from_array(self.rest_positions[i]);
            let mut acc = Vec3::ZERO;
            for k in 0..4 {
                let w = self.weights[i][k];
                if w <= 0.0 {
                    continue;
                }
                let j = (self.joints[i][k] as usize).min(TORSO_JOINT_COUNT - 1);
                acc += mats[j].transform_point3(p) * w;
            }
            posed[i] = acc.to_array();
        }
        if let Some(b) = body {
            b.compress_thighs(&self.rest_positions, &mut posed);
        }

        let mut scene_pos = Vec::with_capacity(posed.len());
        for p in &posed {
            let s = (Vec3::from_array(*p) - figure.center) * TORSO_SCALE;
            scene_pos.push(s.to_array());
        }
        let normals = compute_vertex_normals(&scene_pos, &self.indices);
        RenderMesh {
            positions: scene_pos,
            normals,
            colors: None,
            indices: self.indices.clone(),
            part_id: 1,
            material: MeshMaterialKind::Mannequin,
            base_color: DRESS_FORM_COLOR,
            fabric_finish: Some(DRESS_FORM_FINISH),
            double_sided: false,
            front_face_shadow_only: false,
            ..Default::default()
        }
    }
}

/// 人台与圆台/圆凳/坐板统一的浅灰亚麻色 `#b9b4ab`（对应 HandRef `DRESS_FORM_COLOR`）。
pub const DRESS_FORM_COLOR: [f32; 3] = [
    0xb9 as f32 / 255.0,
    0xb4 as f32 / 255.0,
    0xab as f32 / 255.0,
];
/// 人台与圆台/圆凳/坐板统一的亚麻物理材质（对应 HandRef `DRESS_FORM_FINISH`）。
pub const DRESS_FORM_FINISH: FabricFinish = FabricFinish {
    roughness: 0.9,
    sheen: 0.35,
    sheen_roughness: 0.7,
    specular_intensity: 0.2,
    clearcoat: 0.0,
    clearcoat_roughness: 0.0,
};
/// 上半身人台 Surface Nets 网格采样间距（米，对应 HandRef `dressForm.ts:CELL = 0.008`）。
pub const DRESS_FORM_CELL: f32 = 0.008;

/// 人台亚麻色 `#b9b4ab`（向后兼容别名）。
pub const MANNEQUIN_COLOR: [f32; 3] = DRESS_FORM_COLOR;
/// 圆凳/坐板/圆台亚麻色 `#b9b4ab`（统一对齐原版 `DRESS_FORM_COLOR`）。
pub const PROP_COLOR: [f32; 3] = DRESS_FORM_COLOR;

/// 计算三角形网格的平滑顶点法线。
pub fn compute_vertex_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let p0 = Vec3::from_array(positions[i0]);
        let p1 = Vec3::from_array(positions[i1]);
        let p2 = Vec3::from_array(positions[i2]);
        let n = (p1 - p0).cross(p2 - p0);
        acc[i0] += n;
        acc[i1] += n;
        acc[i2] += n;
    }
    acc.into_iter()
        .map(|n| n.normalize_or(Vec3::Y).to_array())
        .collect()
}

// ============================================================================
// 上半身男/女人台 SDF Surface Nets + 平面切口封盖（dressForm.ts + surfaceNets.ts + clip.ts）
// ============================================================================

/// 单根骨骼在静姿人体空间中的平滑融合 SDF 与切平面（对应 `bodyShape.ts:jointShape`）。
#[derive(Debug, Clone)]
pub struct JointShape {
    parts: Vec<BodyPrimitive>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub cut: Option<CutPlane>,
}

impl JointShape {
    #[inline]
    pub fn distance(&self, p: Vec3) -> f32 {
        let mut d = f32::INFINITY;
        for part in &self.parts {
            let pd = shape_sdf(part.shape, p);
            d = if !d.is_finite() {
                pd
            } else {
                smooth_union(d, pd, part.blend)
            };
        }
        d
    }
}

/// 提取某根骨骼上的基本形融合距离场、包围盒与切平面；该骨骼无基本形时返回 `None`。
pub fn joint_shape(figure: &Figure, joint: usize) -> Option<JointShape> {
    let parts: Vec<BodyPrimitive> = figure
        .primitives
        .iter()
        .copied()
        .filter(|p| p.joint == joint)
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut bounds_min = Vec3::splat(f32::INFINITY);
    let mut bounds_max = Vec3::splat(f32::NEG_INFINITY);
    let mut cut = None;
    for p in &parts {
        let ext = Vec3::splat(p.radius);
        bounds_min = bounds_min.min(p.center - ext);
        bounds_max = bounds_max.max(p.center + ext);
        if cut.is_none() && p.cut.is_some() {
            cut = p.cut;
        }
    }
    Some(JointShape {
        parts,
        bounds_min,
        bounds_max,
        cut,
    })
}

/// 等值面或平面裁剪后的三维带法线网格（对应 `surfaceNets.ts:SurfaceMesh`）。
#[derive(Debug, Clone)]
pub struct SurfaceMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// 立方体 12 条棱端点（角点编号 3 bit 依次为 x, y, z）。
const CUBE_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// Surface Nets 等值面提取 + 1 步牛顿法零等值面投影 + SDF 梯度平滑法线（1:1 对齐 `src/math/surfaceNets.ts`）。
pub fn surface_nets<F>(field: F, bounds_min: Vec3, bounds_max: Vec3, cell: f32) -> SurfaceMesh
where
    F: Fn(Vec3) -> f32,
{
    let origin = bounds_min - Vec3::splat(cell);
    let size = (bounds_max + Vec3::splat(cell)) - origin;
    let nx = (size.x / cell).ceil().max(1.0) as usize + 1;
    let ny = (size.y / cell).ceil().max(1.0) as usize + 1;
    let nz = (size.z / cell).ceil().max(1.0) as usize + 1;
    let n = [nx, ny, nz];
    let at = |i: usize, j: usize, k: usize| -> usize { i + nx * (j + ny * k) };

    let mut values = vec![0.0f32; nx * ny * nz];
    for k in 0..nz {
        let z = origin.z + k as f32 * cell;
        for j in 0..ny {
            let y = origin.y + j as f32 * cell;
            for i in 0..nx {
                let x = origin.x + i as f32 * cell;
                values[at(i, j, k)] = field(Vec3::new(x, y, z));
            }
        }
    }

    let cx_len = nx - 1;
    let cy_len = ny - 1;
    let cz_len = nz - 1;
    let mut cell_vertex = vec![-1i32; cx_len * cy_len * cz_len];
    let cell_at = |i: usize, j: usize, k: usize| -> usize { i + cx_len * (j + cy_len * k) };

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let eps = cell * 0.25;

    for k in 0..cz_len {
        for j in 0..cy_len {
            for i in 0..cx_len {
                let mut corner = [0.0f32; 8];
                let mut inside = 0usize;
                for c in 0..8 {
                    let v = values[at(i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1))];
                    corner[c] = v;
                    if v < 0.0 {
                        inside += 1;
                    }
                }
                if inside == 0 || inside == 8 {
                    continue;
                }

                let mut sx = 0.0f32;
                let mut sy = 0.0f32;
                let mut sz = 0.0f32;
                let mut count = 0usize;
                for &(a, b) in &CUBE_EDGES {
                    if (corner[a] < 0.0) == (corner[b] < 0.0) {
                        continue;
                    }
                    let t = corner[a] / (corner[a] - corner[b]);
                    let ax = (a & 1) as f32;
                    let ay = ((a >> 1) & 1) as f32;
                    let az = ((a >> 2) & 1) as f32;
                    let bx = (b & 1) as f32;
                    let by = ((b >> 1) & 1) as f32;
                    let bz = ((b >> 2) & 1) as f32;
                    sx += ax + (bx - ax) * t;
                    sy += ay + (by - ay) * t;
                    sz += az + (bz - az) * t;
                    count += 1;
                }
                let inv_c = 1.0 / count as f32;
                let mut p = origin
                    + Vec3::new(
                        i as f32 + sx * inv_c,
                        j as f32 + sy * inv_c,
                        k as f32 + sz * inv_c,
                    ) * cell;

                // 一步牛顿迭代投影到零等值面，随后在表面点处重算 SDF 梯度作为平滑顶点法线
                let mut gx = field(p + Vec3::X * eps) - field(p - Vec3::X * eps);
                let mut gy = field(p + Vec3::Y * eps) - field(p - Vec3::Y * eps);
                let mut gz = field(p + Vec3::Z * eps) - field(p - Vec3::Z * eps);
                let g2 = gx * gx + gy * gy + gz * gz;
                if g2 > 0.0 {
                    let step = (field(p) * 2.0 * eps) / g2;
                    p -= Vec3::new(gx, gy, gz) * step;
                    gx = field(p + Vec3::X * eps) - field(p - Vec3::X * eps);
                    gy = field(p + Vec3::Y * eps) - field(p - Vec3::Y * eps);
                    gz = field(p + Vec3::Z * eps) - field(p - Vec3::Z * eps);
                }
                let g = Vec3::new(gx, gy, gz);
                let gl = g.length();
                let nrm = if gl > 1e-12 { g / gl } else { Vec3::Y };
                cell_vertex[cell_at(i, j, k)] = positions.len() as i32;
                positions.push(p.to_array());
                normals.push(nrm.to_array());
            }
        }
    }

    let mut indices: Vec<u32> = Vec::new();
    for axis in 0..3 {
        let u = (axis + 1) % 3;
        let w = (axis + 2) % 3;
        let mut step = [0usize; 3];
        step[axis] = 1;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = [i, j, k];
                    if c[axis] + 1 >= n[axis]
                        || c[u] == 0
                        || c[w] == 0
                        || c[u] >= n[u] - 1
                        || c[w] >= n[w] - 1
                    {
                        continue;
                    }
                    let v0 = values[at(i, j, k)];
                    let v1 = values[at(i + step[0], j + step[1], k + step[2])];
                    if (v0 < 0.0) == (v1 < 0.0) {
                        continue;
                    }

                    let offsets: [(isize, isize); 4] = [(-1, -1), (0, -1), (0, 0), (-1, 0)];
                    let mut quad = [0u32; 4];
                    for (qi, &(du, dw)) in offsets.iter().enumerate() {
                        let mut q = [i as isize, j as isize, k as isize];
                        q[u] += du;
                        q[w] += dw;
                        quad[qi] = cell_vertex[cell_at(q[0] as usize, q[1] as usize, q[2] as usize)]
                            as u32;
                    }
                    let [a, b, cc, d] = if v0 < 0.0 {
                        quad
                    } else {
                        [quad[0], quad[3], quad[2], quad[1]]
                    };
                    let pa = Vec3::from_array(positions[a as usize]);
                    let pb = Vec3::from_array(positions[b as usize]);
                    let pc = Vec3::from_array(positions[cc as usize]);
                    let pd = Vec3::from_array(positions[d as usize]);
                    if pa.distance_squared(pc) <= pb.distance_squared(pd) {
                        indices.extend_from_slice(&[a, b, cc, a, cc, d]);
                    } else {
                        indices.extend_from_slice(&[a, b, d, b, cc, d]);
                    }
                }
            }
        }
    }

    SurfaceMesh {
        positions,
        normals,
        indices,
    }
}

/// 沿切平面精确裁剪封闭网格并生成独立顶点的平面三角扇封口盖子（1:1 对齐 `src/math/clip.ts:clipMesh`）。
///
/// 去掉 `dot(p - cut.point, cut.normal) >= 0` 的一侧；切口盖子拥有独立顶点，法线严格等于切平面外法线 `cut.normal`。
pub fn clip_mesh(mesh: &SurfaceMesh, cut: CutPlane) -> SurfaceMesh {
    let vcount = mesh.positions.len();
    let cut_pt = DVec3::new(cut.point.x as f64, cut.point.y as f64, cut.point.z as f64);
    let cut_normal_vec = cut.normal.normalize_or(Vec3::Y);
    let cut_n = DVec3::new(
        cut_normal_vec.x as f64,
        cut_normal_vec.y as f64,
        cut_normal_vec.z as f64,
    );

    let mut side = Vec::with_capacity(vcount);
    for p in &mesh.positions {
        let pv = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        side.push((pv - cut_pt).dot(cut_n));
    }

    let mut out_positions: Vec<[f32; 3]> = Vec::new();
    let mut out_normals: Vec<[f32; 3]> = Vec::new();
    let mut out_indices: Vec<u32> = Vec::new();

    let add = |pos: &mut Vec<[f32; 3]>, nrm: &mut Vec<[f32; 3]>, p: Vec3, n: Vec3| -> u32 {
        let idx = pos.len() as u32;
        pos.push(p.to_array());
        nrm.push(n.to_array());
        idx
    };

    let mut kept: HashMap<u32, u32> = HashMap::new();
    let mut crossings: HashMap<u64, u32> = HashMap::new();
    let mut rim: BTreeMap<u32, u32> = BTreeMap::new();

    for tri in mesh.indices.chunks_exact(3) {
        let mut polygon: Vec<u32> = Vec::with_capacity(4);
        let mut from: Option<u32> = None;
        let mut to: Option<u32> = None;

        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            let a_in = side[a as usize] < 0.0;
            let b_in = side[b as usize] < 0.0;
            if a_in {
                let kv = *kept.entry(a).or_insert_with(|| {
                    add(
                        &mut out_positions,
                        &mut out_normals,
                        Vec3::from_array(mesh.positions[a as usize]),
                        Vec3::from_array(mesh.normals[a as usize]),
                    )
                });
                polygon.push(kv);
            }
            if a_in == b_in {
                continue;
            }
            let (i, j) = if a < b { (a, b) } else { (b, a) };
            let key = ((i as u64) << 32) | (j as u64);
            let cv = *crossings.entry(key).or_insert_with(|| {
                let si = side[i as usize];
                let sj = side[j as usize];
                let t = (si / (si - sj)) as f32;
                let pi = Vec3::from_array(mesh.positions[i as usize]);
                let pj = Vec3::from_array(mesh.positions[j as usize]);
                let ni = Vec3::from_array(mesh.normals[i as usize]);
                let nj = Vec3::from_array(mesh.normals[j as usize]);
                let p = pi.lerp(pj, t);
                let n = ni.lerp(nj, t).normalize_or(cut_normal_vec);
                add(&mut out_positions, &mut out_normals, p, n)
            });
            polygon.push(cv);
            if a_in {
                from = Some(cv);
            } else {
                to = Some(cv);
            }
        }

        for k in 2..polygon.len() {
            out_indices.extend_from_slice(&[polygon[0], polygon[k - 1], polygon[k]]);
        }
        if let (Some(f), Some(t_end)) = (from, to) {
            rim.insert(f, t_end);
        }
    }

    // 封口盖子：每圈切口环复制独立顶点，法线严格等于切平面外法线 cut_normal_vec，绕序与侧面相反以确保水密外向
    while let Some(&start) = rim.keys().next() {
        let mut loop_verts: Vec<u32> = Vec::new();
        let mut v = start;
        while let Some(next) = rim.remove(&v) {
            loop_verts.push(v);
            v = next;
        }
        if loop_verts.len() < 3 {
            continue;
        }
        let mut sum = Vec3::ZERO;
        let points: Vec<Vec3> = loop_verts
            .iter()
            .map(|&vi| {
                let p = Vec3::from_array(out_positions[vi as usize]);
                sum += p;
                p
            })
            .collect();
        let center_p = sum / (points.len() as f32);
        let center = add(
            &mut out_positions,
            &mut out_normals,
            center_p,
            cut_normal_vec,
        );
        let ring: Vec<u32> = points
            .iter()
            .map(|&p| add(&mut out_positions, &mut out_normals, p, cut_normal_vec))
            .collect();
        for k in 0..ring.len() {
            out_indices.extend_from_slice(&[center, ring[(k + 1) % ring.len()], ring[k]]);
        }
    }

    SurfaceMesh {
        positions: out_positions,
        normals: out_normals,
        indices: out_indices,
    }
}

#[derive(Debug, Clone)]
pub(super) struct BoneMeshPart {
    pub(super) joint: usize,
    pub(super) local_positions: Vec<[f32; 3]>,
    pub(super) local_normals: Vec<[f32; 3]>,
    pub(super) indices: Vec<u32>,
}

pub(super) fn upper_bone_parts(kind: UpperFigure) -> &'static Vec<BoneMeshPart> {
    static MALE_PARTS: OnceLock<Vec<BoneMeshPart>> = OnceLock::new();
    static FEMALE_PARTS: OnceLock<Vec<BoneMeshPart>> = OnceLock::new();
    let build = |fig: &Figure| -> Vec<BoneMeshPart> {
        let mut parts = Vec::new();
        for joint in 0..TORSO_JOINT_COUNT {
            let Some(shape) = joint_shape(fig, joint) else {
                continue;
            };
            let whole = surface_nets(
                |p| shape.distance(p),
                shape.bounds_min,
                shape.bounds_max,
                DRESS_FORM_CELL,
            );
            let clipped = if let Some(cut) = shape.cut {
                clip_mesh(&whole, cut)
            } else {
                whole
            };
            let origin = fig.rest[joint];
            let local_positions = clipped
                .positions
                .into_iter()
                .map(|p| (Vec3::from_array(p) - origin).to_array())
                .collect();
            parts.push(BoneMeshPart {
                joint,
                local_positions,
                local_normals: clipped.normals,
                indices: clipped.indices,
            });
        }
        parts
    };
    match kind {
        UpperFigure::Male => MALE_PARTS.get_or_init(|| build(upper_figure(UpperFigure::Male))),
        UpperFigure::Female => {
            FEMALE_PARTS.get_or_init(|| build(upper_figure(UpperFigure::Female)))
        }
    }
}

/// 生成当前姿态的上身（男/女，Surface Nets + 切口平面封盖）或下身（真实 `legs.glb`）人台 `RenderMesh`（`part_id = 1`）。
pub fn build_mannequin_mesh(
    half: BodyHalf,
    upper: UpperFigure,
    frames: &TorsoFrames,
    body: Option<&BodyShape>,
) -> RenderMesh {
    match half {
        BodyHalf::Lower => {
            let fig = lower_figure();
            if let Ok(legs) = LegMesh::load_default() {
                legs.to_posed_render_mesh(fig, frames, body)
            } else {
                RenderMesh {
                    positions: Vec::new(),
                    normals: Vec::new(),
                    colors: None,
                    indices: Vec::new(),
                    part_id: 1,
                    material: MeshMaterialKind::Mannequin,
                    base_color: DRESS_FORM_COLOR,
                    fabric_finish: Some(DRESS_FORM_FINISH),
                    double_sided: false,
                    front_face_shadow_only: false,
                    ..Default::default()
                }
            }
        }
        BodyHalf::Upper => {
            let fig = upper_figure(upper);
            let parts = upper_bone_parts(upper);
            let total_verts: usize = parts.iter().map(|p| p.local_positions.len()).sum();
            let total_idx: usize = parts.iter().map(|p| p.indices.len()).sum();
            let mut positions = Vec::with_capacity(total_verts);
            let mut normals = Vec::with_capacity(total_verts);
            let mut indices = Vec::with_capacity(total_idx);
            for part in parts {
                let base = positions.len() as u32;
                let pj = frames.p[part.joint];
                let qj = frames.q[part.joint];
                for (&lp, &ln) in part.local_positions.iter().zip(part.local_normals.iter()) {
                    let wp = pj + qj * Vec3::from_array(lp);
                    let sp = (wp - fig.center) * TORSO_SCALE;
                    let wn = (qj * Vec3::from_array(ln)).normalize_or(Vec3::Y);
                    positions.push(sp.to_array());
                    normals.push(wn.to_array());
                }
                for &i in &part.indices {
                    indices.push(base + i);
                }
            }
            RenderMesh {
                positions,
                normals,
                colors: None,
                indices,
                part_id: 1,
                material: MeshMaterialKind::Mannequin,
                base_color: DRESS_FORM_COLOR,
                fabric_finish: Some(DRESS_FORM_FINISH),
                double_sided: false,
                front_face_shadow_only: false,
                ..Default::default()
            }
        }
    }
}

/// 生成带 7 点上沿圆弧倒角 × 96 段旋转体（Lathe）圆盘/圆凳柱网格，含独立平面法线的顶盖与底盖（对齐 `DressedForm.ts:support`）。
fn append_lathe_support_disc(
    out_pos: &mut Vec<[f32; 3]>,
    out_nrm: &mut Vec<[f32; 3]>,
    out_idx: &mut Vec<u32>,
    figure_center: Vec3,
    cx: f32,
    y_bot: f32,
    y_top: f32,
    cz: f32,
    radius: f32,
    round: f32,
    segs: usize,
) {
    let height = (y_top - y_bot).max(1e-4);
    let r_bevel = round.min(height).min(radius * 0.95);
    let to_scene = |p: Vec3| ((p - figure_center) * TORSO_SCALE).to_array();

    // 1. 独立底盖（平面法线严格为 -Y）
    let bot_center_idx = out_pos.len() as u32;
    out_pos.push(to_scene(Vec3::new(cx, y_bot, cz)));
    out_nrm.push([0.0, -1.0, 0.0]);
    for i in 0..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        let p = Vec3::new(cx + radius * theta.cos(), y_bot, cz + radius * theta.sin());
        out_pos.push(to_scene(p));
        out_nrm.push([0.0, -1.0, 0.0]);
    }
    for i in 0..segs as u32 {
        let d0 = bot_center_idx + 1 + i;
        let d1 = d0 + 1;
        out_idx.extend_from_slice(&[bot_center_idx, d0, d1]);
    }

    // 2. 侧壁（若 height > r_bevel）+ 7 点四分之一圆弧上沿倒角（96 段解析平滑法线）
    // 轮廓环序列：(r, y, nr, ny) 从下往上
    let mut rings: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(8);
    if height > r_bevel + 1e-6 {
        rings.push((radius, y_bot, 1.0, 0.0));
    }
    for k in 0..7 {
        let a = (k as f32 / 6.0) * (PI * 0.5);
        let ca = a.cos();
        let sa = a.sin();
        let r = (radius - r_bevel) + r_bevel * ca;
        let y = (y_top - r_bevel) + r_bevel * sa;
        rings.push((r, y, ca, sa));
    }

    let side_base = out_pos.len() as u32;
    let stride = (segs + 1) as u32;
    for &(r, y, nr, ny) in &rings {
        for i in 0..=segs {
            let theta = (i as f32 / segs as f32) * TAU;
            let ct = theta.cos();
            let st = theta.sin();
            out_pos.push(to_scene(Vec3::new(cx + r * ct, y, cz + r * st)));
            out_nrm.push(
                Vec3::new(nr * ct, ny, nr * st)
                    .normalize_or(Vec3::Y)
                    .to_array(),
            );
        }
    }
    for ri in 0..(rings.len() as u32 - 1) {
        for i in 0..segs as u32 {
            let a0 = side_base + ri * stride + i;
            let a1 = a0 + 1;
            let b0 = a0 + stride;
            let b1 = b0 + 1;
            out_idx.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
        }
    }

    // 3. 独立顶盖（平面法线严格为 +Y）
    let top_r = (radius - r_bevel).max(0.0);
    if top_r > 1e-6 {
        let top_center_idx = out_pos.len() as u32;
        out_pos.push(to_scene(Vec3::new(cx, y_top, cz)));
        out_nrm.push([0.0, 1.0, 0.0]);
        for i in 0..=segs {
            let theta = (i as f32 / segs as f32) * TAU;
            let p = Vec3::new(cx + top_r * theta.cos(), y_top, cz + top_r * theta.sin());
            out_pos.push(to_scene(p));
            out_nrm.push([0.0, 1.0, 0.0]);
        }
        for i in 0..segs as u32 {
            let t0 = top_center_idx + 1 + i;
            let t1 = t0 + 1;
            out_idx.extend_from_slice(&[top_center_idx, t1, t0]);
        }
    }
}

/// 生成圆凳托板下方的 96 段直圆柱立柱（带独立顶底平面盖）。
fn append_smooth_cylinder(
    out_pos: &mut Vec<[f32; 3]>,
    out_nrm: &mut Vec<[f32; 3]>,
    out_idx: &mut Vec<u32>,
    figure_center: Vec3,
    cx: f32,
    y_bot: f32,
    y_top: f32,
    cz: f32,
    radius: f32,
    segs: usize,
) {
    if y_top <= y_bot + 1e-5 {
        return;
    }
    let to_scene = |p: Vec3| ((p - figure_center) * TORSO_SCALE).to_array();

    // 底盖 (-Y)
    let bot_c = out_pos.len() as u32;
    out_pos.push(to_scene(Vec3::new(cx, y_bot, cz)));
    out_nrm.push([0.0, -1.0, 0.0]);
    for i in 0..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        out_pos.push(to_scene(Vec3::new(
            cx + radius * theta.cos(),
            y_bot,
            cz + radius * theta.sin(),
        )));
        out_nrm.push([0.0, -1.0, 0.0]);
    }
    for i in 0..segs as u32 {
        out_idx.extend_from_slice(&[bot_c, bot_c + 1 + i, bot_c + 2 + i]);
    }

    // 侧面 (平滑径向法线)
    let side_base = out_pos.len() as u32;
    let stride = (segs + 1) as u32;
    for &y in &[y_bot, y_top] {
        for i in 0..=segs {
            let theta = (i as f32 / segs as f32) * TAU;
            let ct = theta.cos();
            let st = theta.sin();
            out_pos.push(to_scene(Vec3::new(cx + radius * ct, y, cz + radius * st)));
            out_nrm.push([ct, 0.0, st]);
        }
    }
    for i in 0..segs as u32 {
        let a0 = side_base + i;
        let a1 = a0 + 1;
        let b0 = a0 + stride;
        let b1 = b0 + 1;
        out_idx.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
    }

    // 顶盖 (+Y)
    let top_c = out_pos.len() as u32;
    out_pos.push(to_scene(Vec3::new(cx, y_top, cz)));
    out_nrm.push([0.0, 1.0, 0.0]);
    for i in 0..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        out_pos.push(to_scene(Vec3::new(
            cx + radius * theta.cos(),
            y_top,
            cz + radius * theta.sin(),
        )));
        out_nrm.push([0.0, 1.0, 0.0]);
    }
    for i in 0..segs as u32 {
        out_idx.extend_from_slice(&[top_c, top_c + 2 + i, top_c + 1 + i]);
    }
}

/// 生成真圆角长方体（RoundedBox）水密平滑法线网格（对齐 Three.js `RoundedBoxGeometry(BOARD.width, BOARD.height, BOARD.depth, 3, BOARD.round)`）。
fn append_rounded_box(
    out_pos: &mut Vec<[f32; 3]>,
    out_nrm: &mut Vec<[f32; 3]>,
    out_idx: &mut Vec<u32>,
    figure_center: Vec3,
    box_center: Vec3,
    size: Vec3,
    round: f32,
    bevel_segs: usize,
) {
    let seg = bevel_segs.max(1);
    let half = size * 0.5;
    let r = round.min(half.x).min(half.y).min(half.z).max(0.0);
    let inner = (half - Vec3::splat(r)).max(Vec3::ZERO);
    let n_max = 2 * seg + 1;

    let axis_param = |k: usize, inner_half: f32| -> (f32, f32) {
        if k <= seg {
            let phi = ((seg - k) as f32 / seg as f32) * (PI * 0.25);
            (-inner_half, -phi.tan())
        } else {
            let phi = ((k - seg - 1) as f32 / seg as f32) * (PI * 0.25);
            (inner_half, phi.tan())
        }
    };

    let mut vert_map: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let mut get_vert = |ix: usize, iy: usize, iz: usize| -> u32 {
        *vert_map.entry((ix, iy, iz)).or_insert_with(|| {
            let (cx, dx) = axis_param(ix, inner.x);
            let (cy, dy) = axis_param(iy, inner.y);
            let (cz, dz) = axis_param(iz, inner.z);
            let nrm = Vec3::new(dx, dy, dz).normalize_or(Vec3::Y);
            let p_body = box_center + Vec3::new(cx, cy, cz) + nrm * r;
            let p_scene = (p_body - figure_center) * TORSO_SCALE;
            let idx = out_pos.len() as u32;
            out_pos.push(p_scene.to_array());
            out_nrm.push(nrm.to_array());
            idx
        })
    };

    // 6 个面，(u × v = 外法线) 严格保证全部四边形逆时针外向且跨棱角顶点共享封闭水密
    let mut emit_face = |map_uv: &dyn Fn(usize, usize) -> (usize, usize, usize)| {
        for iv in 0..n_max {
            for iu in 0..n_max {
                let (x00, y00, z00) = map_uv(iu, iv);
                let (x10, y10, z10) = map_uv(iu + 1, iv);
                let (x11, y11, z11) = map_uv(iu + 1, iv + 1);
                let (x01, y01, z01) = map_uv(iu, iv + 1);
                let v00 = get_vert(x00, y00, z00);
                let v10 = get_vert(x10, y10, z10);
                let v11 = get_vert(x11, y11, z11);
                let v01 = get_vert(x01, y01, z01);
                if v00 != v10 && v10 != v11 && v00 != v11 {
                    out_idx.extend_from_slice(&[v00, v10, v11]);
                }
                if v00 != v11 && v11 != v01 && v00 != v01 {
                    out_idx.extend_from_slice(&[v00, v11, v01]);
                }
            }
        }
    };

    // +Z: u = +X, v = +Y
    emit_face(&|u, v| (u, v, n_max));
    // -Z: u = -X, v = +Y
    emit_face(&|u, v| (n_max - u, v, 0));
    // +X: u = -Z, v = +Y
    emit_face(&|u, v| (n_max, v, n_max - u));
    // -X: u = +Z, v = +Y
    emit_face(&|u, v| (0, v, u));
    // +Y: u = +X, v = -Z
    emit_face(&|u, v| (u, n_max, n_max - v));
    // -Y: u = +X, v = +Z
    emit_face(&|u, v| (u, 0, v));
}

/// 生成下装圆台、圆凳与长方形坐板 `RenderMesh`（`part_id = 2`，指定目标坐高 `target_seat_height` 配合 `visible_stool_height` 防穿模显示）。
pub fn build_support_prop_meshes_with_target(
    figure: &Figure,
    frames: &TorsoFrames,
    target_seat_height: f32,
) -> Vec<RenderMesh> {
    if !figure.grounded {
        return Vec::new();
    }
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();

    // 1. FLOOR 圆台（radius = 0.45, height = 0.02, round = 0.006, z = 0.126, 7 点圆角 × 96 段 Lathe）
    append_lathe_support_disc(
        &mut positions,
        &mut normals,
        &mut indices,
        figure.center,
        0.0,
        -FLOOR_HEIGHT,
        0.0,
        FLOOR_Z,
        FLOOR_RADIUS,
        FLOOR_ROUND,
        96,
    );

    // 2. STOOL 圆凳 / BOARD 坐板（按 visible_stool_height 判定腿部让开后整体出现，柱底始终从 y = 0 贴合地台升起）
    let height = visible_stool_height(frames, target_seat_height);
    if height > 0.0 {
        if frames.board {
            let col_top = (height - BOARD_HEIGHT).max(0.0);
            append_smooth_cylinder(
                &mut positions,
                &mut normals,
                &mut indices,
                figure.center,
                0.0,
                0.0,
                col_top,
                BOARD_Z,
                STOOL_RADIUS,
                96,
            );
            append_rounded_box(
                &mut positions,
                &mut normals,
                &mut indices,
                figure.center,
                Vec3::new(0.0, height - BOARD_HEIGHT * 0.5, BOARD_Z),
                Vec3::new(BOARD_WIDTH, BOARD_HEIGHT, BOARD_DEPTH),
                BOARD_ROUND,
                3,
            );
        } else {
            append_lathe_support_disc(
                &mut positions,
                &mut normals,
                &mut indices,
                figure.center,
                0.0,
                0.0,
                height,
                STOOL_Z,
                STOOL_RADIUS,
                STOOL_ROUND,
                96,
            );
        }
    }

    vec![RenderMesh {
        positions,
        normals,
        colors: None,
        indices,
        part_id: 2,
        material: MeshMaterialKind::Mannequin,
        base_color: DRESS_FORM_COLOR,
        fabric_finish: Some(DRESS_FORM_FINISH),
        double_sided: false,
        front_face_shadow_only: false,
        ..Default::default()
    }]
}

/// 生成下装圆台、圆凳与长方形坐板 `RenderMesh`（向后兼容入口，委托 `build_support_prop_meshes_with_target(..., frames.stool)`）。
pub fn build_support_prop_meshes(figure: &Figure, frames: &TorsoFrames) -> Vec<RenderMesh> {
    build_support_prop_meshes_with_target(figure, frames, frames.stool)
}
