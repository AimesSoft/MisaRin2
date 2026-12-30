use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use misa_rin_creative::{
    Scene3dAsset, Scene3dAttachAnchor, Scene3dFacialFeatures, Scene3dFeaturePart,
    Scene3dFeatureSide, Scene3dGizmoMode, Scene3dGuideMode, Scene3dRenderParams,
    Scene3dShadingMode,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::document::{SavedTile, UNDO_TILE_SIZE};

/// 计算字节切片的 SHA-256 十六进制摘要（用于资产缓存键与 `.rin` 校验）。
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[inline]
pub fn shading_mode_to_u8(mode: Scene3dShadingMode) -> u8 {
    match mode {
        Scene3dShadingMode::Cel => 0,
        Scene3dShadingMode::Sketch => 1,
        Scene3dShadingMode::Sculpt => 2,
        Scene3dShadingMode::Shaded => 3,
        Scene3dShadingMode::Gouraud => 4,
        Scene3dShadingMode::Phong => 5,
        Scene3dShadingMode::Realistic => 6,
        Scene3dShadingMode::Notan => 7,
        Scene3dShadingMode::LineArt => 8,
    }
}

#[inline]
pub fn shading_mode_from_u8(v: u8) -> Scene3dShadingMode {
    match v {
        0 => Scene3dShadingMode::Cel,
        1 => Scene3dShadingMode::Sketch,
        2 => Scene3dShadingMode::Sculpt,
        3 => Scene3dShadingMode::Shaded,
        4 => Scene3dShadingMode::Gouraud,
        5 => Scene3dShadingMode::Phong,
        6 => Scene3dShadingMode::Realistic,
        7 => Scene3dShadingMode::Notan,
        8 => Scene3dShadingMode::LineArt,
        _ => Scene3dShadingMode::Shaded,
    }
}

#[inline]
pub fn shading_mode_to_name(mode: Scene3dShadingMode) -> &'static str {
    match mode {
        Scene3dShadingMode::Cel => "cel",
        Scene3dShadingMode::Sketch => "sketch",
        Scene3dShadingMode::Sculpt => "sculpt",
        Scene3dShadingMode::Shaded => "shaded",
        Scene3dShadingMode::Gouraud => "gouraud",
        Scene3dShadingMode::Phong => "phong",
        Scene3dShadingMode::Realistic => "realistic",
        Scene3dShadingMode::Notan => "notan",
        Scene3dShadingMode::LineArt => "lineart",
    }
}

pub fn shading_mode_from_name(name: &str) -> Option<Scene3dShadingMode> {
    match name.trim().to_ascii_lowercase().as_str() {
        "cel" | "toon" => Some(Scene3dShadingMode::Cel),
        "sketch" => Some(Scene3dShadingMode::Sketch),
        "sculpt" => Some(Scene3dShadingMode::Sculpt),
        "shaded" => Some(Scene3dShadingMode::Shaded),
        "gouraud" => Some(Scene3dShadingMode::Gouraud),
        "phong" | "basic" => Some(Scene3dShadingMode::Phong),
        "realistic" | "pbr" => Some(Scene3dShadingMode::Realistic),
        "notan" => Some(Scene3dShadingMode::Notan),
        "lineart" | "line_art" | "line" => Some(Scene3dShadingMode::LineArt),
        _ => None,
    }
}

#[inline]
pub fn feature_part_from_str(s: &str) -> Scene3dFeaturePart {
    match s.trim().to_ascii_lowercase().as_str() {
        "direction" | "dir" => Scene3dFeaturePart::Direction,
        "eyebrows" | "brows" | "brow" => Scene3dFeaturePart::Eyebrows,
        "eyes" | "eye" => Scene3dFeaturePart::Eyes,
        "nose" => Scene3dFeaturePart::Nose,
        "mouth" | "lips" => Scene3dFeaturePart::Mouth,
        "ears" | "ear" => Scene3dFeaturePart::Ears,
        "neck" => Scene3dFeaturePart::Neck,
        _ => Scene3dFeaturePart::Head,
    }
}

#[inline]
pub fn feature_part_to_str(p: Scene3dFeaturePart) -> &'static str {
    match p {
        Scene3dFeaturePart::Head => "head",
        Scene3dFeaturePart::Direction => "direction",
        Scene3dFeaturePart::Eyebrows => "eyebrows",
        Scene3dFeaturePart::Eyes => "eyes",
        Scene3dFeaturePart::Nose => "nose",
        Scene3dFeaturePart::Mouth => "mouth",
        Scene3dFeaturePart::Ears => "ears",
        Scene3dFeaturePart::Neck => "neck",
    }
}

#[inline]
pub fn feature_side_from_str(s: &str) -> Scene3dFeatureSide {
    match s.trim().to_ascii_lowercase().as_str() {
        "left" | "l" => Scene3dFeatureSide::Left,
        "right" | "r" => Scene3dFeatureSide::Right,
        _ => Scene3dFeatureSide::Both,
    }
}

#[inline]
pub fn feature_side_to_str(s: Scene3dFeatureSide) -> &'static str {
    match s {
        Scene3dFeatureSide::Both => "both",
        Scene3dFeatureSide::Left => "left",
        Scene3dFeatureSide::Right => "right",
    }
}

#[inline]
pub fn gizmo_mode_from_str(s: &str) -> Scene3dGizmoMode {
    match s.trim().to_ascii_lowercase().as_str() {
        "rotate" | "rot" => Scene3dGizmoMode::Rotate,
        "scale" => Scene3dGizmoMode::Scale,
        "translate" | "move" => Scene3dGizmoMode::Translate,
        _ => Scene3dGizmoMode::None,
    }
}

#[inline]
pub fn gizmo_mode_to_str(m: Scene3dGizmoMode) -> &'static str {
    match m {
        Scene3dGizmoMode::None => "none",
        Scene3dGizmoMode::Rotate => "rotate",
        Scene3dGizmoMode::Scale => "scale",
        Scene3dGizmoMode::Translate => "translate",
    }
}

pub fn attach_anchor_from_str(s: &str) -> Scene3dAttachAnchor {
    let trimmed = s.trim();
    if let Some(bone) = trimmed
        .strip_prefix("bone:")
        .or_else(|| trimmed.strip_prefix("Bone:"))
    {
        if !bone.trim().is_empty() {
            return Scene3dAttachAnchor::CustomBone(bone.trim().to_string());
        }
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "root" | "" => Scene3dAttachAnchor::Root,
        "head" => Scene3dAttachAnchor::Head,
        "crown" | "top" | "hat" => Scene3dAttachAnchor::Crown,
        "nose" | "glasses" => Scene3dAttachAnchor::Nose,
        "left_ear" | "leftear" | "ear_l" => Scene3dAttachAnchor::LeftEar,
        "right_ear" | "rightear" | "ear_r" => Scene3dAttachAnchor::RightEar,
        "neck" => Scene3dAttachAnchor::Neck,
        _ => Scene3dAttachAnchor::CustomBone(trimmed.to_string()),
    }
}

pub fn attach_anchor_to_str(a: &Scene3dAttachAnchor) -> String {
    match a {
        Scene3dAttachAnchor::Root => "root".to_string(),
        Scene3dAttachAnchor::Head => "head".to_string(),
        Scene3dAttachAnchor::Crown => "crown".to_string(),
        Scene3dAttachAnchor::Nose => "nose".to_string(),
        Scene3dAttachAnchor::LeftEar => "left_ear".to_string(),
        Scene3dAttachAnchor::RightEar => "right_ear".to_string(),
        Scene3dAttachAnchor::Neck => "neck".to_string(),
        Scene3dAttachAnchor::CustomBone(name) => format!("bone:{name}"),
    }
}

pub fn rgb_f32_to_hex(rgb: [f32; 3]) -> String {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn hex_to_rgb_f32(hex: &str) -> Option<[f32; 3]> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
    Some([r, g, b])
}

/// 按当前选中部位与左右侧提取最多 6 路滑块值供 UI 响应式直接绑定。
pub fn active_feature_scalars(
    f: &Scene3dFacialFeatures,
    part: Scene3dFeaturePart,
    side: Scene3dFeatureSide,
) -> [f64; 6] {
    match part {
        Scene3dFeaturePart::Head => [
            round_2dp(f.head.crown_height as f64),
            round_2dp(f.head.head_width as f64),
            round_2dp(f.head.head_depth as f64),
            round_2dp(f.head.jaw_width as f64),
            round_2dp(f.head.chin_length as f64),
            round_2dp(f.head.cheek_fullness as f64),
        ],
        Scene3dFeaturePart::Direction => [
            round_1dp(f.direction.tilt_deg as f64),
            round_1dp(f.direction.angle_deg as f64),
            round_1dp(f.direction.side_tilt_deg as f64),
            0.0,
            0.0,
            0.0,
        ],
        Scene3dFeaturePart::Eyebrows => {
            let s = match side {
                Scene3dFeatureSide::Right => &f.eyebrows.right,
                _ => &f.eyebrows.left,
            };
            [
                round_2dp(s.pos_y as f64),
                round_2dp(s.pos_x as f64),
                round_2dp(s.pos_z as f64),
                round_2dp(s.size as f64),
                round_2dp(s.angle as f64),
                round_2dp(s.curve as f64),
            ]
        }
        Scene3dFeaturePart::Eyes => {
            let s = match side {
                Scene3dFeatureSide::Right => &f.eyes.right,
                _ => &f.eyes.left,
            };
            [
                round_2dp(s.pos_y as f64),
                round_2dp(s.pos_x as f64),
                round_2dp(s.pos_z as f64),
                round_2dp(s.size as f64),
                round_2dp(s.angle as f64),
                round_2dp(s.openness as f64),
            ]
        }
        Scene3dFeaturePart::Nose => [
            round_2dp(f.nose.pos_y as f64),
            round_2dp(f.nose.size as f64),
            round_2dp(f.nose.bridge_height as f64),
            round_2dp(f.nose.width as f64),
            round_2dp(f.nose.tip_angle as f64),
            0.0,
        ],
        Scene3dFeaturePart::Mouth => [
            round_2dp(f.mouth.pos_y as f64),
            round_2dp(f.mouth.width as f64),
            round_2dp(f.mouth.lip_thickness as f64),
            round_2dp(f.mouth.depth as f64),
            round_2dp(f.mouth.corner_angle as f64),
            0.0,
        ],
        Scene3dFeaturePart::Ears => {
            let s = match side {
                Scene3dFeatureSide::Right => &f.ears.right,
                _ => &f.ears.left,
            };
            [
                round_2dp(s.pos_y as f64),
                round_2dp(s.size as f64),
                round_2dp(s.angle as f64),
                round_2dp(s.flare as f64),
                0.0,
                0.0,
            ]
        }
        Scene3dFeaturePart::Neck => [
            round_2dp(f.neck.thickness as f64),
            round_2dp(f.neck.length as f64),
            0.0,
            0.0,
            0.0,
            0.0,
        ],
    }
}

/// 写入单个五官部位参数，返回是否发生实际变更。
pub fn apply_facial_feature_param(
    f: &mut Scene3dFacialFeatures,
    part: Scene3dFeaturePart,
    side: Scene3dFeatureSide,
    param: &str,
    value: f32,
) -> Result<bool, String> {
    if !value.is_finite() {
        return Ok(false);
    }
    let key = param.trim().to_ascii_lowercase();
    let set_f32 = |dst: &mut f32, v: f32| -> bool {
        if (*dst - v).abs() <= 1e-5 {
            false
        } else {
            *dst = v;
            true
        }
    };

    match part {
        Scene3dFeaturePart::Head => {
            let v = value.clamp(-1.0, 1.0);
            let changed = match key.as_str() {
                "crown_height" | "v0" => set_f32(&mut f.head.crown_height, v),
                "head_width" | "v1" => set_f32(&mut f.head.head_width, v),
                "head_depth" | "v2" => set_f32(&mut f.head.head_depth, v),
                "jaw_width" | "v3" => set_f32(&mut f.head.jaw_width, v),
                "chin_length" | "v4" => set_f32(&mut f.head.chin_length, v),
                "cheek_fullness" | "v5" => set_f32(&mut f.head.cheek_fullness, v),
                "scale_x" => set_f32(&mut f.head.scale_xyz[0], value.clamp(0.4, 2.2)),
                "scale_y" => set_f32(&mut f.head.scale_xyz[1], value.clamp(0.4, 2.2)),
                "scale_z" => set_f32(&mut f.head.scale_xyz[2], value.clamp(0.4, 2.2)),
                _ => return Err(format!("未知的头部参数: {param}")),
            };
            Ok(changed)
        }
        Scene3dFeaturePart::Direction => {
            let changed = match key.as_str() {
                "tilt_deg" | "tilt" | "v0" => {
                    set_f32(&mut f.direction.tilt_deg, value.clamp(-45.0, 45.0))
                }
                "angle_deg" | "angle" | "yaw" | "v1" => {
                    set_f32(&mut f.direction.angle_deg, value.clamp(-70.0, 70.0))
                }
                "side_tilt_deg" | "side_tilt" | "roll" | "v2" => {
                    set_f32(&mut f.direction.side_tilt_deg, value.clamp(-40.0, 40.0))
                }
                _ => return Err(format!("未知的头颈转向参数: {param}")),
            };
            Ok(changed)
        }
        Scene3dFeaturePart::Eyebrows => {
            let v = value.clamp(-1.0, 1.0);
            let apply_one =
                |s: &mut misa_rin_creative::Scene3dBrowSideParams| -> Result<bool, String> {
                    let c = match key.as_str() {
                        "pos_y" | "v0" => set_f32(&mut s.pos_y, v),
                        "pos_x" | "v1" => set_f32(&mut s.pos_x, v),
                        "pos_z" | "v2" => set_f32(&mut s.pos_z, v),
                        "size" | "v3" => set_f32(&mut s.size, v),
                        "angle" | "v4" => set_f32(&mut s.angle, v),
                        "curve" | "v5" => set_f32(&mut s.curve, v),
                        _ => return Err(format!("未知的眉毛参数: {param}")),
                    };
                    Ok(c)
                };
            match side {
                Scene3dFeatureSide::Both => {
                    let c1 = apply_one(&mut f.eyebrows.left)?;
                    let c2 = apply_one(&mut f.eyebrows.right)?;
                    Ok(c1 || c2)
                }
                Scene3dFeatureSide::Left => apply_one(&mut f.eyebrows.left),
                Scene3dFeatureSide::Right => apply_one(&mut f.eyebrows.right),
            }
        }
        Scene3dFeaturePart::Eyes => {
            let v = value.clamp(-1.0, 1.0);
            let apply_one =
                |s: &mut misa_rin_creative::Scene3dEyeSideParams| -> Result<bool, String> {
                    let c = match key.as_str() {
                        "pos_y" | "v0" => set_f32(&mut s.pos_y, v),
                        "pos_x" | "v1" => set_f32(&mut s.pos_x, v),
                        "pos_z" | "v2" => set_f32(&mut s.pos_z, v),
                        "size" | "v3" => set_f32(&mut s.size, v),
                        "angle" | "v4" => set_f32(&mut s.angle, v),
                        "openness" | "v5" => set_f32(&mut s.openness, v),
                        _ => return Err(format!("未知的眼睛参数: {param}")),
                    };
                    Ok(c)
                };
            match side {
                Scene3dFeatureSide::Both => {
                    let c1 = apply_one(&mut f.eyes.left)?;
                    let c2 = apply_one(&mut f.eyes.right)?;
                    Ok(c1 || c2)
                }
                Scene3dFeatureSide::Left => apply_one(&mut f.eyes.left),
                Scene3dFeatureSide::Right => apply_one(&mut f.eyes.right),
            }
        }
        Scene3dFeaturePart::Nose => {
            let v = value.clamp(-1.0, 1.0);
            let changed = match key.as_str() {
                "pos_y" | "v0" => set_f32(&mut f.nose.pos_y, v),
                "size" | "v1" => set_f32(&mut f.nose.size, v),
                "bridge_height" | "v2" => set_f32(&mut f.nose.bridge_height, v),
                "width" | "v3" => set_f32(&mut f.nose.width, v),
                "tip_angle" | "v4" => set_f32(&mut f.nose.tip_angle, v),
                _ => return Err(format!("未知的鼻子参数: {param}")),
            };
            Ok(changed)
        }
        Scene3dFeaturePart::Mouth => {
            let v = value.clamp(-1.0, 1.0);
            let changed = match key.as_str() {
                "pos_y" | "v0" => set_f32(&mut f.mouth.pos_y, v),
                "width" | "v1" => set_f32(&mut f.mouth.width, v),
                "lip_thickness" | "v2" => set_f32(&mut f.mouth.lip_thickness, v),
                "depth" | "v3" => set_f32(&mut f.mouth.depth, v),
                "corner_angle" | "v4" => set_f32(&mut f.mouth.corner_angle, v),
                _ => return Err(format!("未知的嘴巴参数: {param}")),
            };
            Ok(changed)
        }
        Scene3dFeaturePart::Ears => {
            let v = value.clamp(-1.0, 1.0);
            let apply_one =
                |s: &mut misa_rin_creative::Scene3dEarSideParams| -> Result<bool, String> {
                    let c = match key.as_str() {
                        "pos_y" | "v0" => set_f32(&mut s.pos_y, v),
                        "size" | "v1" => set_f32(&mut s.size, v),
                        "angle" | "v2" => set_f32(&mut s.angle, v),
                        "flare" | "v3" => set_f32(&mut s.flare, v),
                        _ => return Err(format!("未知的耳朵参数: {param}")),
                    };
                    Ok(c)
                };
            match side {
                Scene3dFeatureSide::Both => {
                    let c1 = apply_one(&mut f.ears.left)?;
                    let c2 = apply_one(&mut f.ears.right)?;
                    Ok(c1 || c2)
                }
                Scene3dFeatureSide::Left => apply_one(&mut f.ears.left),
                Scene3dFeatureSide::Right => apply_one(&mut f.ears.right),
            }
        }
        Scene3dFeaturePart::Neck => {
            let v = value.clamp(-1.0, 1.0);
            let changed = match key.as_str() {
                "thickness" | "v0" => set_f32(&mut f.neck.thickness, v),
                "length" | "v1" => set_f32(&mut f.neck.length, v),
                _ => return Err(format!("未知的颈部参数: {param}")),
            };
            Ok(changed)
        }
    }
}

#[inline]
pub fn guide_mode_to_u8(mode: Scene3dGuideMode) -> u8 {
    match mode {
        Scene3dGuideMode::Off => 0,
        Scene3dGuideMode::StructureLines => 1,
        Scene3dGuideMode::ColorPlanes => 2,
        Scene3dGuideMode::Both => 3,
    }
}

#[inline]
pub fn guide_mode_from_u8(v: u8) -> Scene3dGuideMode {
    match v {
        1 => Scene3dGuideMode::StructureLines,
        2 => Scene3dGuideMode::ColorPlanes,
        3 => Scene3dGuideMode::Both,
        _ => Scene3dGuideMode::Off,
    }
}

/// 从 `meta.json` 提取的辅助信息（同时兼容 `Scene3dMeta` 与 `anime_female_head_meta.json` 风格字段）。
#[derive(Debug, Clone, Default)]
pub struct NormalizedMetaExtras {
    pub asset_id: Option<String>,
    pub display_name: Option<String>,
    pub guide_structure_rel: Option<String>,
    pub guide_planes_rel: Option<String>,
    pub default_paint_resolution: Option<u32>,
}

/// 将外部插件 `meta.json` 规范化为 `Scene3dAsset::from_glb_bytes` 可完整解析的 `Scene3dMeta` JSON，
/// 同时提取 `asset_id` / `display_name` / `guides` 路径。
pub fn normalize_meta_json_bytes(raw: &[u8]) -> (Vec<u8>, NormalizedMetaExtras) {
    let Ok(mut val) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return (raw.to_vec(), NormalizedMetaExtras::default());
    };
    let mut extras = NormalizedMetaExtras::default();
    if let Some(obj) = val.as_object_mut() {
        if let Some(id) = obj.get("asset_id").and_then(|v| v.as_str()) {
            extras.asset_id = Some(id.to_string());
        }
        let disp = obj
            .get("display_name")
            .and_then(|v| v.as_str())
            .or_else(|| obj.get("name").and_then(|v| v.as_str()))
            .map(|s| s.to_string());
        extras.display_name = disp.clone();
        if !obj.contains_key("name") {
            if let Some(d) = disp {
                obj.insert("name".to_string(), serde_json::Value::String(d));
            }
        }
        if let Some(res) = obj.get("default_paint_resolution").and_then(|v| v.as_u64()) {
            extras.default_paint_resolution = Some((res as u32).clamp(256, 4096));
        }

        // 兼容 `guides: { structure_lines, color_planes }` 与扁平字段 `guide_structure_path` / `guide_planes_path`
        let struct_rel = obj
            .get("guide_structure_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                obj.get("guides")
                    .and_then(|g| g.get("structure_lines"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            });
        let planes_rel = obj
            .get("guide_planes_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                obj.get("guides")
                    .and_then(|g| g.get("color_planes"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            });
        if let Some(ref s) = struct_rel {
            obj.entry("guide_structure_path".to_string())
                .or_insert_with(|| serde_json::Value::String(s.clone()));
        }
        if let Some(ref p) = planes_rel {
            obj.entry("guide_planes_path".to_string())
                .or_insert_with(|| serde_json::Value::String(p.clone()));
        }
        extras.guide_structure_rel = struct_rel;
        extras.guide_planes_rel = planes_rel;

        // 兼容 `camera_presets` 中仅提供 `label` 而无 `label_zh` / `label_en` 的情况
        if let Some(presets) = obj.get_mut("camera_presets").and_then(|v| v.as_array_mut()) {
            for item in presets.iter_mut() {
                if let Some(pobj) = item.as_object_mut() {
                    let label = pobj
                        .get("label")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    if let Some(lbl) = label {
                        pobj.entry("label_zh".to_string())
                            .or_insert_with(|| serde_json::Value::String(lbl.clone()));
                        pobj.entry("label_en".to_string())
                            .or_insert_with(|| serde_json::Value::String(lbl));
                    }
                    // 确保必填字段有默认值，避免整份 meta 反序列化失败
                    pobj.entry("label_zh".to_string())
                        .or_insert_with(|| serde_json::Value::String(String::new()));
                    pobj.entry("label_en".to_string())
                        .or_insert_with(|| serde_json::Value::String(String::new()));
                    pobj.entry("yaw_deg".to_string())
                        .or_insert_with(|| serde_json::json!(0.0));
                    pobj.entry("pitch_deg".to_string())
                        .or_insert_with(|| serde_json::json!(0.0));
                }
            }
        }
    }
    let normalized = serde_json::to_vec(&val).unwrap_or_else(|_| raw.to_vec());
    (normalized, extras)
}

/// 全局共享已解析 `Scene3dAsset` 缓存，按 `(plugin_id, rel_path)` 或 `sha256` 命中，避免重复解析大体积 GLB。
static SCENE3D_ASSET_CACHE: OnceLock<Mutex<HashMap<String, Arc<Scene3dAsset>>>> = OnceLock::new();

fn asset_cache() -> &'static Mutex<HashMap<String, Arc<Scene3dAsset>>> {
    SCENE3D_ASSET_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn load_or_cache_scene3d_asset(
    cache_key: &str,
    glb_bytes: &[u8],
    meta_json_raw: Option<&[u8]>,
    structure_guide_png: Option<&[u8]>,
    planes_guide_png: Option<&[u8]>,
) -> Result<Arc<Scene3dAsset>, String> {
    if let Ok(guard) = asset_cache().lock() {
        if let Some(hit) = guard.get(cache_key) {
            return Ok(hit.clone());
        }
    }

    let normalized_meta = meta_json_raw.map(|raw| normalize_meta_json_bytes(raw).0);
    let mut asset = Scene3dAsset::from_glb_bytes(glb_bytes, normalized_meta.as_deref())
        .map_err(|e| e.to_string())?;
    if structure_guide_png.is_some() || planes_guide_png.is_some() {
        asset = asset
            .with_guide_textures_bytes(structure_guide_png, planes_guide_png)
            .map_err(|e| e.to_string())?;
    }
    let arc = Arc::new(asset);
    if let Ok(mut guard) = asset_cache().lock() {
        // 简单上限防无限增长
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(cache_key.to_string(), arc.clone());
    }
    Ok(arc)
}

/// 从 ARGB8888 切片转换为 `.rin` 持久化直通 RGBA8888 字节数组。
pub fn argb_slice_to_rgba_vec(argb: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(argb.len() * 4);
    for &px in argb {
        out.push(((px >> 16) & 0xff) as u8);
        out.push(((px >> 8) & 0xff) as u8);
        out.push((px & 0xff) as u8);
        out.push(((px >> 24) & 0xff) as u8);
    }
    out
}

/// 从 `.rin` 持久化直通 RGBA8888 字节数组转换为 ARGB8888 像素切片。
pub fn rgba_slice_to_argb_vec(rgba: &[u8], expected_pixels: usize) -> Vec<u32> {
    let mut out = vec![0u32; expected_pixels];
    for (dst, chunk) in out.iter_mut().zip(rgba.chunks_exact(4)) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        let a = chunk[3] as u32;
        *dst = (a << 24) | (r << 16) | (g << 8) | b;
    }
    out
}

/// 落笔期间的屏幕空间代理绘制会话（暂存原渲染帧、上下子层缓存与实时合成预览帧）。

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Scene3dBodyPosePayload {
    pub(super) pose: misa_rin_creative::AnimeCustomPose,
    #[serde(default)]
    pub(super) body_shape: misa_rin_creative::AnimeBodyShapeParams,
}

pub(super) fn load_or_cache_anime_pose_asset(
    cache_key: &str,
    glb_bytes: &[u8],
    meta_bytes: Option<&[u8]>,
) -> Option<Arc<misa_rin_creative::AnimePoseAsset>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<misa_rin_creative::AnimePoseAsset>>>> =
        OnceLock::new();
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(existing) = map
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(cache_key)
        .cloned()
    {
        return Some(existing);
    }
    let parsed = misa_rin_creative::AnimePoseAsset::from_glb_bytes(glb_bytes, meta_bytes).ok()?;
    let arc = Arc::new(parsed);
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    if guard.len() >= 16 {
        guard.clear();
    }
    guard.insert(cache_key.to_string(), Arc::clone(&arc));
    Some(arc)
}

pub(super) fn apply_saved_body_pose_to_scene3d_asset(
    base_asset: Arc<Scene3dAsset>,
    glb_bytes: &[u8],
    meta_bytes: Option<&[u8]>,
    pose_json: Option<&str>,
    pose_cache_key: &str,
) -> Arc<Scene3dAsset> {
    let Some(raw) = pose_json.map(str::trim).filter(|s| !s.is_empty()) else {
        return base_asset;
    };
    let payload = serde_json::from_str::<Scene3dBodyPosePayload>(raw)
        .ok()
        .or_else(|| {
            serde_json::from_str::<misa_rin_creative::AnimeCustomPose>(raw)
                .ok()
                .map(|pose| Scene3dBodyPosePayload {
                    pose,
                    body_shape: misa_rin_creative::AnimeBodyShapeParams::default(),
                })
        });
    let Some(mut payload) = payload else {
        return base_asset;
    };
    payload.pose.clamp_all();
    let Some(pose_asset) = load_or_cache_anime_pose_asset(pose_cache_key, glb_bytes, meta_bytes)
    else {
        return base_asset;
    };
    Arc::new(pose_asset.pose_scene3d_body_asset(&base_asset, &payload.pose, &payload.body_shape))
}


/// 判断两组 `Scene3dRenderParams` 的差异是否需要完整重建 Surface G-Buffer（若仅改 `symmetry_x` 或 `guide_above_paint` 则无需重建 G-Buffer）。
pub fn params_require_gbuffer_rebuild(a: &Scene3dRenderParams, b: &Scene3dRenderParams) -> bool {
    a.camera != b.camera
        || a.shading_mode != b.shading_mode
        || a.light_preset != b.light_preset
        || (a.sun_time_hours - b.sun_time_hours).abs() > 1e-5
        || (a.light_azimuth_deg - b.light_azimuth_deg).abs() > 1e-5
        || (a.light_elevation_deg - b.light_elevation_deg).abs() > 1e-5
        || a.follow_camera_light != b.follow_camera_light
        || (a.ambient_strength - b.ambient_strength).abs() > 1e-5
        || (a.rim_strength - b.rim_strength).abs() > 1e-5
        || (a.cel_threshold - b.cel_threshold).abs() > 1e-5
        || a.show_outline != b.show_outline
        || (a.outline_width - b.outline_width).abs() > 1e-5
        || a.outline_argb != b.outline_argb
        || a.show_base_texture != b.show_base_texture
        || a.show_shading != b.show_shading
        || a.view_morph_enabled != b.view_morph_enabled
        || (a.view_morph_strength - b.view_morph_strength).abs() > 1e-5
        || a.guide_mode != b.guide_mode
        || (a.guide_opacity - b.guide_opacity).abs() > 1e-5
        || a.guide_show_center_line != b.guide_show_center_line
        || a.guide_show_plane_break != b.guide_show_plane_break
        || a.guide_show_neck_planes != b.guide_show_neck_planes
        || a.face_mixer != b.face_mixer
        || a.facial_features != b.facial_features
        || a.key_light_enabled != b.key_light_enabled
        || a.key_light_color != b.key_light_color
        || (a.key_light_intensity - b.key_light_intensity).abs() > 1e-5
        || a.fill_light_enabled != b.fill_light_enabled
        || (a.fill_light_azimuth_deg - b.fill_light_azimuth_deg).abs() > 1e-5
        || (a.fill_light_elevation_deg - b.fill_light_elevation_deg).abs() > 1e-5
        || a.fill_light_color != b.fill_light_color
        || (a.fill_light_intensity - b.fill_light_intensity).abs() > 1e-5
        || a.cast_shadows != b.cast_shadows
        || (a.shadow_softness - b.shadow_softness).abs() > 1e-5
        || (a.shadow_strength - b.shadow_strength).abs() > 1e-5
        || a.material != b.material
        || (a.notan_threshold - b.notan_threshold).abs() > 1e-5
        || (a.line_width - b.line_width).abs() > 1e-5
        || (a.line_threshold_deg - b.line_threshold_deg).abs() > 1e-5
        || a.line_shade != b.line_shade
        || a.toon_steps != b.toon_steps
}

/// 对比自绘子层修改前后的像素，在 `dirty_uv` 范围内仅提取真正发生变动的 64×64 UV 瓦片（存储修改前像素，用于双向 Swap Undo）。
pub fn extract_changed_uv_tiles(
    before: &[u32],
    after: &[u32],
    width: u32,
    height: u32,
    dirty_uv: (u32, u32, u32, u32),
) -> Vec<SavedTile> {
    let total = (width as usize).saturating_mul(height as usize);
    if total == 0 || before.len() < total || after.len() < total {
        return Vec::new();
    }
    let (dx, dy, dw, dh) = dirty_uv;
    if dw == 0 || dh == 0 {
        return Vec::new();
    }
    let x0 = dx.min(width);
    let y0 = dy.min(height);
    let x1 = x0.saturating_add(dw).min(width);
    let y1 = y0.saturating_add(dh).min(height);
    if x0 >= x1 || y0 >= y1 {
        return Vec::new();
    }

    let tx0 = x0 / UNDO_TILE_SIZE;
    let ty0 = y0 / UNDO_TILE_SIZE;
    let tx1 = (x1 - 1) / UNDO_TILE_SIZE;
    let ty1 = (y1 - 1) / UNDO_TILE_SIZE;
    let stride = width as usize;
    let mut tiles = Vec::new();

    for ty in ty0..=ty1 {
        let py0 = ty * UNDO_TILE_SIZE;
        let th = (height - py0).min(UNDO_TILE_SIZE);
        for tx in tx0..=tx1 {
            let px0 = tx * UNDO_TILE_SIZE;
            let tw = (width - px0).min(UNDO_TILE_SIZE);
            let mut changed = false;
            'check: for row in 0..th as usize {
                let off = (py0 as usize + row) * stride + px0 as usize;
                if before[off..off + tw as usize] != after[off..off + tw as usize] {
                    changed = true;
                    break 'check;
                }
            }
            if !changed {
                continue;
            }
            let mut saved = Vec::with_capacity((tw as usize) * (th as usize));
            for row in 0..th as usize {
                let off = (py0 as usize + row) * stride + px0 as usize;
                saved.extend_from_slice(&before[off..off + tw as usize]);
            }
            tiles.push(SavedTile {
                tx,
                ty,
                w: tw,
                h: th,
                pixels: saved,
            });
        }
    }
    tiles
}

/// 合并两个 `(x, y, w, h)` 矩形，忽略空矩形。
pub fn union_xywh(
    a: Option<(u32, u32, u32, u32)>,
    b: Option<(u32, u32, u32, u32)>,
) -> Option<(u32, u32, u32, u32)> {
    match (a, b) {
        (Some((ax, ay, aw, ah)), Some((bx, by, bw, bh)))
            if aw > 0 && ah > 0 && bw > 0 && bh > 0 =>
        {
            let x0 = ax.min(bx);
            let y0 = ay.min(by);
            let x1 = ax.saturating_add(aw).max(bx.saturating_add(bw));
            let y1 = ay.saturating_add(ah).max(by.saturating_add(bh));
            Some((x0, y0, x1 - x0, y1 - y0))
        }
        (Some((ax, ay, aw, ah)), _) if aw > 0 && ah > 0 => Some((ax, ay, aw, ah)),
        (_, Some((bx, by, bw, bh))) if bw > 0 && bh > 0 => Some((bx, by, bw, bh)),
        _ => None,
    }
}

#[inline]
pub(super) fn round_1dp(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

#[inline]
pub(super) fn round_2dp(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

// ============================================================================
// CoreState 3D 图层命令与资产解析实现
// ============================================================================

