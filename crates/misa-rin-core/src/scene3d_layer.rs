//! 通用 3D 图层运行时状态、GLB 资产缓存、多自绘子层合成、屏幕空间代理笔划会话与 64×64 UV 瓦片 Undo Delta。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use bern::media::MediaSource;
use misa_rin_creative::{
    DEFAULT_LINE_THRESHOLD_DEG, DEFAULT_LINE_TOON_STEPS, DEFAULT_LINE_WIDTH,
    DEFAULT_NOTAN_THRESHOLD, Point2, Scene3dAsset, Scene3dAttachAnchor, Scene3dCamera,
    Scene3dCompositeNode, Scene3dFaceMixer, Scene3dFacialFeatures, Scene3dFeaturePart,
    Scene3dFeatureSide, Scene3dGBuffer, Scene3dGizmoMode, Scene3dGuideMode, Scene3dLtParams,
    Scene3dNodeTransform, Scene3dPaintSublayer, Scene3dProxyMode, Scene3dRenderParams,
    Scene3dShadingMode, Scene3dToneDotStyle, composite_paint_sublayers,
    default_scene3d_camera_presets, extract_scene3d_lt_layers, recomposite_scene3d_from_gbuffer,
    render_scene3d_frame, render_scene3d_frame_interactive_into, render_scene3d_quad_view,
    render_scene3d_scene_graph, render_scene3d_scene_graph_interactive_into,
};
use misa_rin_formats::rin::{CanvasScene3dData, CanvasScene3dPaintLayer};
use misa_rin_protocol::misarin::{
    ActiveScene3dState, Scene3dCameraPresetSummary, Scene3dModelOption, Scene3dNodeSummary,
    Scene3dPaintSublayerSummary, Scene3dTemplateSummary,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::document::{SavedTile, UNDO_TILE_SIZE};
use crate::plugin_manager::{
    ANIME_HEAD_MODEL, ANIME_HEAD_PLUGIN_ID, PluginScene3dModelOption, normalize_plugin_asset_rel,
    supports_scene3d_model,
};

/// 默认 3D 自绘子层 UV 贴图分辨率（2048×2048）。
pub const DEFAULT_SCENE3D_PAINT_RESOLUTION: u32 = 2048;
/// 四视图面板每格渲染尺寸（240×240）。
pub const SCENE3D_QUAD_VIEW_PANE_SIZE: u32 = 240;
/// 角色模板缩略图尺寸（256×256）。
pub const SCENE3D_TEMPLATE_THUMB_SIZE: u32 = 256;

static NEXT_SCENE3D_SUBLAYER_SEQ: AtomicU64 = AtomicU64::new(1);
static NEXT_SCENE3D_NODE_SEQ: AtomicU64 = AtomicU64::new(1);
static NEXT_SCENE3D_TEMPLATE_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn generate_scene3d_sublayer_id() -> String {
    let seq = NEXT_SCENE3D_SUBLAYER_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("scene3d_paint_{seq}")
}

pub fn generate_scene3d_node_id(prefix: &str) -> String {
    let seq = NEXT_SCENE3D_NODE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("scene3d_{prefix}_{seq}")
}

pub fn generate_scene3d_template_id() -> String {
    let seq = NEXT_SCENE3D_TEMPLATE_SEQ.fetch_add(1, Ordering::Relaxed);
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    format!("tpl_{micros}_{seq}")
}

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
#[derive(Clone)]
pub struct Active3dStrokeProxy {
    pub mode: Scene3dProxyMode,
    pub sublayer_id: String,
    /// 落笔前 3D 图层的完整渲染像素（用于取消恢复与脏区外预览底图）。
    pub saved_rendered_pixels: Arc<Vec<u32>>,
    /// 激活子层下方的合成自绘纹理（`Overlay` 模式下包含激活子层原有内容；`Replace` 模式下仅含更底层子层）。
    pub other_below_paint: Vec<u32>,
    /// 激活子层上方的合成自绘纹理。
    pub other_above_paint: Vec<u32>,
    /// `Replace` 模式下落笔前投影到画布的激活子层无光照基线（供抬笔差分防未触碰区重采样）。
    pub proxy_base_argb: Option<Vec<u32>>,
    /// 供 `ThreeTierCompositeCache` 采样的实时 3D 光照合成预览缓冲（仅按脏区增量刷新）。
    pub preview_argb: Vec<u32>,
}

/// 多节点场景图附加节点类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scene3dNodeKind {
    /// 父级全身 3D 人偶（如 `anime-pose-3d` 的 `anime_female_6head.glb`）
    BodyFigure,
    /// 挂接在头/身体各挂点上的 3D 配件（眼镜、帽子、发饰等）
    Attachment,
}

/// 可序列化的场景图附加节点元数据（存入 `.rin` 与角色模板）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene3dSceneNodeRecord {
    pub id: String,
    pub name: String,
    pub kind: Scene3dNodeKind,
    /// 父节点 ID：`None` 表示根节点，`"primary_head"` 表示挂在主人头上
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub attach_anchor: Scene3dAttachAnchor,
    #[serde(default = "default_true_node")]
    pub visible: bool,
    #[serde(default)]
    pub transform: Scene3dNodeTransform,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub asset_rel_path: Option<String>,
    #[serde(default)]
    pub asset_sha256: Option<String>,
    #[serde(default)]
    pub has_embedded_glb: bool,
    /// 可选保存的全身人偶蒙皮姿势与体型参数（JSON，向后兼容）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_pose_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Scene3dBodyPosePayload {
    pose: misa_rin_creative::AnimeCustomPose,
    #[serde(default)]
    body_shape: misa_rin_creative::AnimeBodyShapeParams,
}

fn load_or_cache_anime_pose_asset(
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

fn apply_saved_body_pose_to_scene3d_asset(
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

fn default_true_node() -> bool {
    true
}

/// 持久化到 `CanvasScene3dData.attachments_json` 的多节点清单
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene3dAttachmentsManifest {
    #[serde(default)]
    pub show_parent_figure_head: bool,
    #[serde(default)]
    pub head_attach_transform: Scene3dNodeTransform,
    #[serde(default)]
    pub nodes: Vec<Scene3dSceneNodeRecord>,
}

/// 场景图附加节点运行时状态（携带已缓存 `Scene3dAsset` 与可选内嵌 GLB 字节）
#[derive(Clone)]
pub struct Scene3dSceneNodeRuntime {
    pub record: Scene3dSceneNodeRecord,
    pub embedded_glb: Option<Arc<Vec<u8>>>,
    pub embedded_meta_json: Option<Arc<Vec<u8>>>,
    pub asset: Option<Arc<Scene3dAsset>>,
}

/// 角色模板库本地持久化清单（存入 `<user_data_dir>/scene3d_templates/<id>/template.json`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3dTemplateRecord {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at_micros: u64,
    pub asset_id: String,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub asset_rel_path: Option<String>,
    #[serde(default)]
    pub asset_sha256: Option<String>,
    pub asset_display_name: String,
    #[serde(default)]
    pub has_embedded_glb: bool,
    #[serde(default)]
    pub has_embedded_meta: bool,
    pub paint_width: u32,
    pub paint_height: u32,
    pub params: Scene3dRenderParams,
    #[serde(default)]
    pub attachments_json: Option<String>,
}

/// 画布 3D 操纵器（Gizmo）屏幕投影结果（导出到 `overlay_json` 并用于指针拖拽命中）。
#[derive(Debug, Clone)]
pub struct Scene3dGizmoOverlay {
    pub mode: Scene3dGizmoMode,
    pub active_axis: Option<char>,
    pub center: [f64; 2],
    pub x_end: [f64; 2],
    pub y_end: [f64; 2],
    pub z_end: [f64; 2],
}

/// 画布 3D Gizmo 拖拽会话（实时修改 `head.scale_xyz` / 旋转 / 平移，松手压入单条 Undo）。
#[derive(Clone)]
pub struct Scene3dGizmoDragSession {
    pub layer_id: String,
    pub mode: Scene3dGizmoMode,
    pub axis: char,
    pub start_pos: Point2,
    pub last_pos: Point2,
    pub axis_dir_2d: [f64; 2],
    pub initial_camera: Scene3dCamera,
    pub initial_scale_xyz: [f32; 3],
    pub initial_meta: Scene3dMetaSnapshot,
    pub moved: bool,
}

/// 3D 图层元信息、资产绑定、子层结构与多节点场景图快照（供轻量 `Scene3dMetaDelta` 撤销/重做使用，内部像素与资产均 `Arc` 零拷贝）。
#[derive(Clone)]
pub struct Scene3dMetaSnapshot {
    pub asset_id: String,
    pub plugin_id: Option<String>,
    pub asset_rel_path: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_display_name: String,
    pub embedded_glb: Option<Arc<Vec<u8>>>,
    pub embedded_meta_json: Option<Arc<Vec<u8>>>,
    pub asset: Option<Arc<Scene3dAsset>>,
    pub missing_asset: bool,
    pub params: Scene3dRenderParams,
    pub paint_layers: Vec<Scene3dPaintSublayer>,
    pub active_paint_layer_id: String,
    pub extra_nodes: Vec<Scene3dSceneNodeRuntime>,
    pub show_parent_figure_head: bool,
    pub head_attach_transform: Scene3dNodeTransform,
}

/// 3D 图层配置/相机/子层结构的双向轻量 Undo Delta。
#[derive(Clone)]
pub struct Scene3dMetaDelta {
    pub layer_id: String,
    pub meta: Scene3dMetaSnapshot,
    pub revision: u64,
}

/// 3D 自绘子层 64×64 UV 瓦片的双向增量 Undo Delta。
#[derive(Clone)]
pub struct Scene3dPaintTileDelta {
    pub layer_id: String,
    pub sublayer_id: String,
    pub width: u32,
    pub height: u32,
    pub tiles: Vec<SavedTile>,
    pub revision: u64,
}

/// 3D 图层相机交互拖拽会话（`LayerAdjust` 或 `orbit_mode` 拖动旋转/平移/缩放）。
#[derive(Clone)]
pub struct Scene3dCameraDragSession {
    pub layer_id: String,
    pub start_pos: Point2,
    pub last_pos: Point2,
    pub initial_camera: Scene3dCamera,
    pub initial_meta: Scene3dMetaSnapshot,
    pub moved: bool,
}

/// 挂载在 `LiveLayer.scene_3d` 上的通用 3D 图层完整运行时状态。
#[derive(Clone)]
pub struct Scene3dLayerState {
    pub asset_id: String,
    pub plugin_id: Option<String>,
    pub asset_rel_path: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_display_name: String,
    /// 本地直接导入 `.glb` 时内嵌字节；插件资产保持 `None` 避免 `.rin` 工程膨胀。
    pub embedded_glb: Option<Arc<Vec<u8>>>,
    /// 元数据 JSON（插件资产也可保留几 KB 以便重开工程时还原参考线与预设路径）。
    pub embedded_meta_json: Option<Arc<Vec<u8>>>,
    /// 已解析并缓存的 3D 模型资产；若依赖插件未安装则为 `None`（只读冻结兜底）。
    pub asset: Option<Arc<Scene3dAsset>>,
    pub missing_asset: bool,
    pub params: Scene3dRenderParams,
    pub paint_width: u32,
    pub paint_height: u32,
    pub paint_layers: Vec<Scene3dPaintSublayer>,
    pub active_paint_layer_id: String,
    /// 全部可见自绘子层合成缓存（`paint_width * paint_height` ARGB8888）。
    pub composited_paint: Arc<Vec<u32>>,
    /// `composited_paint` 中是否存在任意非透明像素（为 `false` 时跳过 16MB UV 纹理采样）。
    pub paint_has_pixels: bool,
    /// 当前视角/光照/轮廓/参考线对应的紧凑 Surface G-Buffer。
    pub gbuffer: Option<Arc<Scene3dGBuffer>>,
    /// 最近一次渲染（完整或交互快速渲染）产生的模型屏幕包围盒 `(x, y, w, h)`。
    pub last_rendered_bbox: Option<(u32, u32, u32, u32)>,
    /// 交互快速渲染复用的紧凑深度缓冲（避免每帧堆分配；不进历史快照）。
    pub depth_scratch: Vec<f32>,
    /// 落笔期间的临时屏幕空间代理会话（不持久化、不进历史快照）。
    pub active_proxy: Option<Box<Active3dStrokeProxy>>,
    /// 多节点 3D 场景图附加节点（父级全身人偶 / 眼镜帽子等配件）。
    pub extra_nodes: Vec<Scene3dSceneNodeRuntime>,
    /// 当绑定全身人偶父节点时，是否保留显示原人偶头部网格（默认 `false` 自动隐藏原人偶头部）。
    pub show_parent_figure_head: bool,
    /// 主人头在绑定父级全身人偶时的局部微调变换（默认自动匹配头围比例）。
    pub head_attach_transform: Scene3dNodeTransform,
}

impl Scene3dLayerState {
    /// 构建一个新的 3D 图层状态（自动初始化默认自绘子层与空合成缓存）。
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_asset(
        asset: Arc<Scene3dAsset>,
        asset_id: String,
        plugin_id: Option<String>,
        asset_rel_path: Option<String>,
        asset_sha256: Option<String>,
        asset_display_name: String,
        embedded_glb: Option<Arc<Vec<u8>>>,
        embedded_meta_json: Option<Arc<Vec<u8>>>,
        paint_resolution: u32,
        default_sublayer_names: &[&str],
    ) -> Self {
        let res = paint_resolution.clamp(256, 4096);
        let mut paint_layers = Vec::new();
        for &name in default_sublayer_names {
            paint_layers.push(Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                name,
                res,
                res,
            ));
        }
        if paint_layers.is_empty() {
            paint_layers.push(Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                "草稿",
                res,
                res,
            ));
        }
        let active_paint_layer_id = paint_layers[0].id.clone();

        let mut params = Scene3dRenderParams::default();
        if let Some(first_preset) = asset.camera_presets.first() {
            params.camera = Scene3dCamera::from_preset(first_preset);
        }
        // 少女人头新建时显示原绘五官。重开工程时直接使用已保存的渲染参数。
        if !asset.has_view_morphs && !asset.head_info.has_head {
            params.shading_mode = Scene3dShadingMode::Shaded;
            params.view_morph_enabled = false;
        } else {
            params.show_base_texture = plugin_id.as_deref() == Some(ANIME_HEAD_PLUGIN_ID);
        }
        let composited_paint = Arc::new(vec![0u32; (res as usize) * (res as usize)]);

        Self {
            asset_id,
            plugin_id,
            asset_rel_path,
            asset_sha256,
            asset_display_name,
            embedded_glb,
            embedded_meta_json,
            asset: Some(asset),
            missing_asset: false,
            params,
            paint_width: res,
            paint_height: res,
            paint_layers,
            active_paint_layer_id,
            composited_paint,
            paint_has_pixels: false,
            gbuffer: None,
            last_rendered_bbox: None,
            depth_scratch: Vec::new(),
            active_proxy: None,
            extra_nodes: Vec::new(),
            show_parent_figure_head: false,
            head_attach_transform: Scene3dNodeTransform::default(),
        }
    }

    /// 供 `HistorySnapshot` 克隆：剔除临时 `active_proxy` 与 `depth_scratch`，其余重量级缓冲均走 `Arc` O(1) 克隆。
    pub fn clone_for_history(&self) -> Self {
        Self {
            asset_id: self.asset_id.clone(),
            plugin_id: self.plugin_id.clone(),
            asset_rel_path: self.asset_rel_path.clone(),
            asset_sha256: self.asset_sha256.clone(),
            asset_display_name: self.asset_display_name.clone(),
            embedded_glb: self.embedded_glb.clone(),
            embedded_meta_json: self.embedded_meta_json.clone(),
            asset: self.asset.clone(),
            missing_asset: self.missing_asset,
            params: self.params.clone(),
            paint_width: self.paint_width,
            paint_height: self.paint_height,
            paint_layers: self.paint_layers.clone(),
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            composited_paint: self.composited_paint.clone(),
            paint_has_pixels: self.paint_has_pixels,
            gbuffer: self.gbuffer.clone(),
            last_rendered_bbox: self.last_rendered_bbox,
            depth_scratch: Vec::new(),
            active_proxy: None,
            extra_nodes: self.extra_nodes.clone(),
            show_parent_figure_head: self.show_parent_figure_head,
            head_attach_transform: self.head_attach_transform,
        }
    }

    pub fn meta_snapshot(&self) -> Scene3dMetaSnapshot {
        Scene3dMetaSnapshot {
            asset_id: self.asset_id.clone(),
            plugin_id: self.plugin_id.clone(),
            asset_rel_path: self.asset_rel_path.clone(),
            asset_sha256: self.asset_sha256.clone(),
            asset_display_name: self.asset_display_name.clone(),
            embedded_glb: self.embedded_glb.clone(),
            embedded_meta_json: self.embedded_meta_json.clone(),
            asset: self.asset.clone(),
            missing_asset: self.missing_asset,
            params: self.params.clone(),
            paint_layers: self.paint_layers.clone(),
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            extra_nodes: self.extra_nodes.clone(),
            show_parent_figure_head: self.show_parent_figure_head,
            head_attach_transform: self.head_attach_transform,
        }
    }

    /// 是否存在已加载的附加场景图节点（父人偶或配件）。
    #[inline]
    pub fn has_scene_graph_nodes(&self) -> bool {
        self.extra_nodes.iter().any(|n| n.asset.is_some())
    }

    /// 当前 3D 人头是否已绑定到父级全身人偶。
    #[inline]
    pub fn attached_to_body_figure(&self) -> bool {
        self.extra_nodes
            .iter()
            .any(|n| n.record.kind == Scene3dNodeKind::BodyFigure)
    }

    /// 构建多节点场景图渲染列表（自动处理全身人偶父节点 + 主人头 + 任意挂点配件）。
    pub fn build_composite_nodes<'a>(&'a self) -> Option<Vec<Scene3dCompositeNode<'a>>> {
        let primary_asset = self.asset.as_ref()?;
        let mut nodes: Vec<Scene3dCompositeNode<'a>> =
            Vec::with_capacity(self.extra_nodes.len() + 1);
        let mut id_to_idx: HashMap<&str, usize> = HashMap::new();

        // 1. 若有父级全身人偶节点，先放入根节点 0
        let body_idx = if let Some(body) = self
            .extra_nodes
            .iter()
            .find(|n| n.record.kind == Scene3dNodeKind::BodyFigure && n.asset.is_some())
        {
            let mut n = Scene3dCompositeNode::new(body.asset.as_ref().unwrap());
            n.transform = body.record.transform;
            n.parent_index = None;
            n.attach_anchor = Scene3dAttachAnchor::Root;
            n.hide_head_primitives = !self.show_parent_figure_head;
            n.visible = body.record.visible;
            let idx = nodes.len();
            id_to_idx.insert(body.record.id.as_str(), idx);
            nodes.push(n);
            Some(idx)
        } else {
            None
        };

        // 2. 放入主人头节点
        let mut head_node = Scene3dCompositeNode::new(primary_asset);
        head_node.paint_composited = self.active_paint_slice();
        head_node.paint_w = self.paint_width;
        head_node.paint_h = self.paint_height;
        head_node.visible = true;
        if let Some(bidx) = body_idx {
            head_node.parent_index = Some(bidx);
            head_node.attach_anchor = Scene3dAttachAnchor::Head;
            head_node.transform = self.head_attach_transform;
        }
        let head_idx = nodes.len();
        id_to_idx.insert("primary_head", head_idx);
        nodes.push(head_node);

        // 3. 放入所有附件节点
        for att in self
            .extra_nodes
            .iter()
            .filter(|n| n.record.kind == Scene3dNodeKind::Attachment)
        {
            let Some(att_asset) = att.asset.as_ref() else {
                continue;
            };
            let mut n = Scene3dCompositeNode::new(att_asset);
            n.transform = att.record.transform;
            n.attach_anchor = att.record.attach_anchor.clone();
            n.visible = att.record.visible;
            n.parent_index = match att.record.parent_id.as_deref() {
                None | Some("") | Some("primary_head") => Some(head_idx),
                Some("root") => None,
                Some(pid) => id_to_idx.get(pid).copied().or(Some(head_idx)),
            };
            let idx = nodes.len();
            id_to_idx.insert(att.record.id.as_str(), idx);
            nodes.push(n);
        }

        Some(nodes)
    }

    pub fn active_sublayer_index(&self) -> Option<usize> {
        self.paint_layers
            .iter()
            .position(|l| l.id == self.active_paint_layer_id)
            .or_else(|| {
                if self.paint_layers.is_empty() {
                    None
                } else {
                    Some(0)
                }
            })
    }

    pub fn ensure_valid_active_sublayer(&mut self) {
        if self.paint_layers.is_empty() {
            let sub = Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                "草稿",
                self.paint_width.max(256),
                self.paint_height.max(256),
            );
            self.active_paint_layer_id = sub.id.clone();
            self.paint_layers.push(sub);
            return;
        }
        if !self
            .paint_layers
            .iter()
            .any(|l| l.id == self.active_paint_layer_id)
        {
            self.active_paint_layer_id = self.paint_layers[0].id.clone();
        }
    }

    /// 重新合成全部可见自绘子层到 `composited_paint`（支持局部 UV 脏区）并精确维护 `paint_has_pixels`。
    pub fn recomposite_paint_layers(&mut self, dirty_uv: Option<(u32, u32, u32, u32)>) {
        let out = Arc::make_mut(&mut self.composited_paint);
        composite_paint_sublayers(
            &self.paint_layers,
            self.paint_width,
            self.paint_height,
            dirty_uv,
            out,
        );
        if let Some((dx, dy, dw, dh)) = dirty_uv {
            let pw = self.paint_width as usize;
            let ph = self.paint_height as usize;
            let x0 = (dx as usize).min(pw);
            let y0 = (dy as usize).min(ph);
            let x1 = (dx.saturating_add(dw) as usize).min(pw);
            let y1 = (dy.saturating_add(dh) as usize).min(ph);
            let mut dirty_has_px = false;
            'scan: for py in y0..y1 {
                let row = py * pw;
                for &px in &out[row + x0..row + x1] {
                    if (px >> 24) != 0 {
                        dirty_has_px = true;
                        break 'scan;
                    }
                }
            }
            if dirty_has_px {
                self.paint_has_pixels = true;
            } else if self.paint_has_pixels {
                self.paint_has_pixels = out.iter().any(|&p| (p >> 24) != 0);
            }
        } else {
            self.paint_has_pixels = out.iter().any(|&p| (p >> 24) != 0);
        }
    }

    #[inline]
    pub fn active_paint_slice(&self) -> Option<&[u32]> {
        if self.paint_has_pixels {
            Some(self.composited_paint.as_slice())
        } else {
            None
        }
    }

    /// 完整渲染一帧 3D 图层并更新紧凑 G-Buffer，返回 `(canvas_argb, bbox)`。
    /// 若存在附加场景图节点（父人偶或配件）自动走多节点场景图渲染，单节点保持零开销快路径。
    pub fn render_full(
        &mut self,
        canvas_w: u32,
        canvas_h: u32,
    ) -> Option<(Vec<u32>, (u32, u32, u32, u32))> {
        let frame = if self.has_scene_graph_nodes() {
            let nodes = self.build_composite_nodes()?;
            render_scene3d_scene_graph(&nodes, &self.params, canvas_w, canvas_h)
        } else {
            let asset = self.asset.as_ref()?;
            render_scene3d_frame(
                asset,
                self.active_paint_slice(),
                self.paint_width,
                self.paint_height,
                &self.params,
                canvas_w,
                canvas_h,
            )
        };
        self.last_rendered_bbox = Some(frame.bbox);
        self.gbuffer = Some(Arc::new(frame.gbuffer));
        Some((frame.canvas_argb, frame.bbox))
    }

    /// 交互拖拽快速渲染一帧 3D 图层并直接复用调用方 `out_canvas_argb` 与内部 `depth_scratch`。
    /// 交互期间会失效旧 `gbuffer`（由抬笔或落笔前兜底重建），返回 `(prev_bbox, new_bbox)`。
    pub fn render_interactive_into(
        &mut self,
        canvas_w: u32,
        canvas_h: u32,
        fallback_prev_bbox: Option<(u32, u32, u32, u32)>,
        out_canvas_argb: &mut [u32],
    ) -> Option<(Option<(u32, u32, u32, u32)>, (u32, u32, u32, u32))> {
        let prev_bbox = self
            .last_rendered_bbox
            .or_else(|| self.gbuffer.as_ref().map(|g| g.bbox))
            .or(fallback_prev_bbox);
        self.gbuffer = None;
        let new_bbox = if self.has_scene_graph_nodes() {
            let mut depth_scratch = std::mem::take(&mut self.depth_scratch);
            let new_bbox = {
                let nodes = self.build_composite_nodes()?;
                render_scene3d_scene_graph_interactive_into(
                    &nodes,
                    &self.params,
                    canvas_w,
                    canvas_h,
                    prev_bbox,
                    out_canvas_argb,
                    &mut depth_scratch,
                )
            };
            self.depth_scratch = depth_scratch;
            new_bbox
        } else {
            let asset = self.asset.as_ref()?;
            let paint_opt = if self.paint_has_pixels {
                Some(self.composited_paint.as_slice())
            } else {
                None
            };
            render_scene3d_frame_interactive_into(
                asset,
                paint_opt,
                self.paint_width,
                self.paint_height,
                &self.params,
                canvas_w,
                canvas_h,
                prev_bbox,
                out_canvas_argb,
                &mut self.depth_scratch,
            )
        };
        self.last_rendered_bbox = Some(new_bbox);
        Some((prev_bbox, new_bbox))
    }

    /// 渲染四视图预览（`[Current, Front, Side, Top]`，每格 `pane_w × pane_h`），支持多节点场景图。
    pub fn render_quad_view_buffers(&self, pane_w: u32, pane_h: u32) -> Option<[Vec<u32>; 4]> {
        if !self.has_scene_graph_nodes() {
            let asset = self.asset.as_ref()?;
            return Some(render_scene3d_quad_view(
                asset,
                self.active_paint_slice(),
                self.paint_width,
                self.paint_height,
                &self.params,
                pane_w,
                pane_h,
            ));
        }
        let nodes = self.build_composite_nodes()?;
        let pw = pane_w.max(1);
        let ph = pane_h.max(1);
        let total = (pw as usize).saturating_mul(ph as usize);
        let make_pane = |yaw: Option<f32>, pitch: Option<f32>, reset_roll: bool| -> Vec<u32> {
            let mut p = self.params.clone();
            p.camera.pan_x = 0.0;
            p.camera.pan_y = 0.0;
            if let Some(y) = yaw {
                p.camera.yaw_deg = y;
            }
            if let Some(pt) = pitch {
                p.camera.pitch_deg = pt;
            }
            if reset_roll {
                p.camera.roll_deg = 0.0;
            }
            let mut buf = vec![0u32; total];
            let mut depth = Vec::new();
            let _ = render_scene3d_scene_graph_interactive_into(
                &nodes, &p, pw, ph, None, &mut buf, &mut depth,
            );
            buf
        };
        Some([
            make_pane(None, None, false),
            make_pane(Some(0.0), Some(0.0), true),
            make_pane(Some(90.0), Some(0.0), true),
            make_pane(Some(0.0), Some(-82.0), true),
        ])
    }

    /// 相机/光照/描边未变时，用缓存 G-Buffer 微秒级重合成 `out_canvas_argb`。
    /// 返回本次受影响的画布区域 `Option<(x, y, w, h)>`。
    pub fn recomposite_from_gbuffer(
        &self,
        out_canvas_argb: &mut [u32],
        dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
    ) -> Option<(u32, u32, u32, u32)> {
        let gb = self.gbuffer.as_ref()?;
        let rect = dirty_canvas_rect.unwrap_or(gb.bbox);
        recomposite_scene3d_from_gbuffer(
            gb,
            self.active_paint_slice(),
            self.paint_width,
            self.paint_height,
            &self.params,
            out_canvas_argb,
            Some(rect),
        );
        Some(rect)
    }

    /// 转换为 `.rin` 持久化数据结构。
    pub fn to_rin_data(&self) -> CanvasScene3dData {
        let paint_layers = self
            .paint_layers
            .iter()
            .map(|sub| CanvasScene3dPaintLayer {
                id: sub.id.clone(),
                name: sub.name.clone(),
                visible: sub.visible,
                opacity: sub.opacity,
                locked: sub.locked,
                base_locked: sub.base_locked,
                width: sub.width,
                height: sub.height,
                rgba: argb_slice_to_rgba_vec(&sub.pixels),
            })
            .collect();

        let params_json = serde_json::to_string(&self.params).ok();
        let (attachments_json, embedded_attachments) = if self.extra_nodes.is_empty()
            && !self.show_parent_figure_head
            && self.head_attach_transform.is_identity()
        {
            (None, Vec::new())
        } else {
            let manifest = Scene3dAttachmentsManifest {
                show_parent_figure_head: self.show_parent_figure_head,
                head_attach_transform: self.head_attach_transform,
                nodes: self.extra_nodes.iter().map(|n| n.record.clone()).collect(),
            };
            let json = serde_json::to_string(&manifest).ok();
            let emb = self
                .extra_nodes
                .iter()
                .filter_map(|n| {
                    n.embedded_glb
                        .as_ref()
                        .map(|b| (n.record.id.clone(), (**b).clone()))
                })
                .collect();
            (json, emb)
        };

        CanvasScene3dData {
            asset_id: self.asset_id.clone(),
            plugin_id: self.plugin_id.clone(),
            asset_rel_path: self.asset_rel_path.clone(),
            asset_sha256: self.asset_sha256.clone(),
            asset_display_name: self.asset_display_name.clone(),
            embedded_glb: self.embedded_glb.as_ref().map(|b| (**b).clone()),
            embedded_meta_json: self.embedded_meta_json.as_ref().map(|b| (**b).clone()),
            yaw_deg: self.params.camera.yaw_deg,
            pitch_deg: self.params.camera.pitch_deg,
            roll_deg: self.params.camera.roll_deg,
            fov_deg: self.params.camera.fov_deg,
            distance: self.params.camera.distance,
            pan_x: self.params.camera.pan_x,
            pan_y: self.params.camera.pan_y,
            model_scale: self.params.camera.model_scale,
            shading_mode: shading_mode_to_u8(self.params.shading_mode),
            light_preset: self.params.light_preset,
            light_azimuth_deg: self.params.light_azimuth_deg,
            light_elevation_deg: self.params.light_elevation_deg,
            show_outline: self.params.show_outline,
            outline_width: self.params.outline_width,
            show_base_texture: self.params.show_base_texture,
            show_shading: self.params.show_shading,
            view_morph_enabled: self.params.view_morph_enabled,
            view_morph_strength: self.params.view_morph_strength,
            guide_mode: guide_mode_to_u8(self.params.guide_mode),
            guide_opacity: self.params.guide_opacity,
            guide_above_paint: self.params.guide_above_paint,
            symmetry_x: self.params.symmetry_x,
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            paint_layers,
            params_json,
            attachments_json,
            embedded_attachments,
        }
    }

    /// 从 `.rin` 持久化数据恢复 `Scene3dLayerState`。
    /// 优先加载 `embedded_glb`；若是插件资产则通过 `resolve_plugin_file(plugin_id, rel_path)` 解析。
    /// 若依赖插件未安装，保持 `missing_asset = true` 并完整保留持久化字段与自绘子层数据（只读冻结兜底）。
    pub fn from_rin_data<F>(data: CanvasScene3dData, resolve_plugin_file: &mut F) -> Self
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        let mut paint_width = DEFAULT_SCENE3D_PAINT_RESOLUTION;
        let mut paint_height = DEFAULT_SCENE3D_PAINT_RESOLUTION;
        let mut paint_layers = Vec::with_capacity(data.paint_layers.len().max(1));
        for pl in data.paint_layers {
            let w = pl.width.clamp(64, 4096);
            let h = pl.height.clamp(64, 4096);
            if paint_layers.is_empty() {
                paint_width = w;
                paint_height = h;
            }
            let expected = (w as usize).saturating_mul(h as usize);
            let argb = rgba_slice_to_argb_vec(&pl.rgba, expected);
            paint_layers.push(Scene3dPaintSublayer {
                id: if pl.id.is_empty() {
                    generate_scene3d_sublayer_id()
                } else {
                    pl.id
                },
                name: pl.name,
                visible: pl.visible,
                opacity: pl.opacity.clamp(0.0, 1.0),
                locked: pl.locked,
                base_locked: pl.base_locked,
                width: w,
                height: h,
                pixels: Arc::new(argb),
            });
        }
        if paint_layers.is_empty() {
            paint_layers.push(Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                "草稿",
                paint_width,
                paint_height,
            ));
        }
        let active_paint_layer_id = if paint_layers
            .iter()
            .any(|l| l.id == data.active_paint_layer_id)
        {
            data.active_paint_layer_id
        } else {
            paint_layers[0].id.clone()
        };

        let mut params = data
            .params_json
            .as_deref()
            .and_then(|s| serde_json::from_str::<Scene3dRenderParams>(s).ok())
            .unwrap_or_else(|| {
                let mut p = Scene3dRenderParams::default();
                p.camera = Scene3dCamera {
                    yaw_deg: data.yaw_deg,
                    pitch_deg: data.pitch_deg,
                    roll_deg: data.roll_deg,
                    fov_deg: data.fov_deg.clamp(15.0, 85.0),
                    distance: data.distance.clamp(0.35, 25.0),
                    pan_x: data.pan_x,
                    pan_y: data.pan_y,
                    model_scale: data.model_scale.clamp(0.1, 10.0),
                    manga_perspective: 0.0,
                };
                p.shading_mode = shading_mode_from_u8(data.shading_mode);
                p.light_preset = data.light_preset.min(5);
                p.light_azimuth_deg = data.light_azimuth_deg;
                p.light_elevation_deg = data.light_elevation_deg;
                p.show_outline = data.show_outline;
                p.outline_width = data.outline_width.clamp(0.0, 6.0);
                p.show_base_texture = data.show_base_texture;
                p.show_shading = data.show_shading;
                p.view_morph_enabled = data.view_morph_enabled;
                p.view_morph_strength = data.view_morph_strength.clamp(0.0, 1.5);
                p.guide_mode = guide_mode_from_u8(data.guide_mode);
                p.guide_opacity = data.guide_opacity.clamp(0.0, 1.0);
                p.guide_above_paint = data.guide_above_paint;
                p.symmetry_x = data.symmetry_x;
                p
            });
        // 安全范围收口
        params.camera.fov_deg = params.camera.fov_deg.clamp(15.0, 85.0);
        params.camera.distance = params.camera.distance.clamp(0.35, 25.0);
        params.camera.model_scale = params.camera.model_scale.clamp(0.1, 10.0);
        params.camera.manga_perspective = params.camera.manga_perspective.clamp(0.0, 1.0);
        params.notan_threshold = if params.notan_threshold.is_finite() {
            params.notan_threshold.clamp(0.05, 0.95)
        } else {
            DEFAULT_NOTAN_THRESHOLD
        };
        params.line_width = if params.line_width.is_finite() {
            params.line_width.clamp(0.5, 4.0)
        } else {
            DEFAULT_LINE_WIDTH
        };
        params.line_threshold_deg = if params.line_threshold_deg.is_finite() {
            params.line_threshold_deg.clamp(2.0, 45.0)
        } else {
            DEFAULT_LINE_THRESHOLD_DEG
        };
        params.toon_steps = params.toon_steps.clamp(2, 3);

        let embedded_glb = data.embedded_glb.map(Arc::new);
        let embedded_meta_json = data.embedded_meta_json.map(Arc::new);

        let mut emb_att_map: HashMap<String, Vec<u8>> =
            data.embedded_attachments.into_iter().collect();
        let manifest: Scene3dAttachmentsManifest = data
            .attachments_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let extra_nodes: Vec<Scene3dSceneNodeRuntime> = manifest
            .nodes
            .into_iter()
            .map(|rec| {
                let glb = emb_att_map.remove(&rec.id).map(Arc::new);
                Scene3dSceneNodeRuntime {
                    record: rec,
                    embedded_glb: glb,
                    embedded_meta_json: None,
                    asset: None,
                }
            })
            .collect();

        let mut composited = Vec::new();
        composite_paint_sublayers(
            &paint_layers,
            paint_width,
            paint_height,
            None,
            &mut composited,
        );
        let paint_has_pixels = composited.iter().any(|&p| (p >> 24) != 0);

        let mut state = Self {
            asset_id: data.asset_id,
            plugin_id: data.plugin_id,
            asset_rel_path: data.asset_rel_path,
            asset_sha256: data.asset_sha256,
            asset_display_name: data.asset_display_name,
            embedded_glb,
            embedded_meta_json,
            asset: None,
            missing_asset: true,
            params,
            paint_width,
            paint_height,
            paint_layers,
            active_paint_layer_id,
            composited_paint: Arc::new(composited),
            paint_has_pixels,
            gbuffer: None,
            last_rendered_bbox: None,
            depth_scratch: Vec::new(),
            active_proxy: None,
            extra_nodes,
            show_parent_figure_head: manifest.show_parent_figure_head,
            head_attach_transform: manifest.head_attach_transform,
        };

        state.try_resolve_asset(resolve_plugin_file);
        state
    }

    /// 尝试解析本 3D 图层依赖的资产（先检查内嵌 GLB，再通过插件回调读取 GLB + Meta + Guides）。
    /// 返回 `true` 表示资产已就绪（`missing_asset == false`）。
    pub fn try_resolve_asset<F>(&mut self, resolve_plugin_file: &mut F) -> bool
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        self.try_resolve_extra_nodes(resolve_plugin_file);
        if self.asset.is_some() {
            self.missing_asset = false;
            return true;
        }

        // 1. 本地内嵌 GLB
        if let Some(glb) = self.embedded_glb.as_ref() {
            let sha = self
                .asset_sha256
                .clone()
                .unwrap_or_else(|| compute_sha256_hex(glb));
            let meta_hash = self
                .embedded_meta_json
                .as_ref()
                .map(|m| compute_sha256_hex(m))
                .unwrap_or_default();
            let key = format!("embedded:{sha}:{meta_hash}");
            match load_or_cache_scene3d_asset(
                &key,
                glb,
                self.embedded_meta_json.as_deref().map(|v| v.as_slice()),
                None,
                None,
            ) {
                Ok(asset) => {
                    self.asset = Some(asset);
                    self.missing_asset = false;
                    return true;
                }
                Err(err) => {
                    log::warn!("[scene3d] Failed to parse embedded GLB: {err}");
                    self.missing_asset = true;
                    return false;
                }
            }
        }

        // 2. 插件资产解析
        let (Some(plugin_id), Some(asset_rel)) =
            (self.plugin_id.as_deref(), self.asset_rel_path.as_deref())
        else {
            self.missing_asset = true;
            return false;
        };

        let Some(glb_bytes) = resolve_plugin_file(plugin_id, asset_rel) else {
            self.missing_asset = true;
            return false;
        };

        let meta_bytes: Option<Vec<u8>> = self
            .embedded_meta_json
            .as_ref()
            .map(|b| (**b).clone())
            .or_else(|| {
                // 尝试自动推断 `<stem>_meta.json`
                let stem = asset_rel.strip_suffix(".glb").unwrap_or(asset_rel);
                resolve_plugin_file(plugin_id, &format!("{stem}_meta.json"))
            });

        let (structure_png, planes_png) = if let Some(ref mb) = meta_bytes {
            let (_, extras) = normalize_meta_json_bytes(mb);
            let s_png = extras
                .guide_structure_rel
                .as_deref()
                .and_then(|rel| resolve_plugin_file(plugin_id, rel));
            let p_png = extras
                .guide_planes_rel
                .as_deref()
                .and_then(|rel| resolve_plugin_file(plugin_id, rel));
            (s_png, p_png)
        } else {
            (None, None)
        };

        let sha = compute_sha256_hex(&glb_bytes);
        let key = format!("plugin:{plugin_id}:{asset_rel}:{sha}");
        match load_or_cache_scene3d_asset(
            &key,
            &glb_bytes,
            meta_bytes.as_deref(),
            structure_png.as_deref(),
            planes_png.as_deref(),
        ) {
            Ok(asset) => {
                self.asset = Some(asset);
                self.missing_asset = false;
                true
            }
            Err(err) => {
                log::warn!("[scene3d] Failed to parse plugin GLB ({plugin_id}/{asset_rel}): {err}");
                self.missing_asset = true;
                false
            }
        }
    }

    /// 尝试解析所有附加场景图节点（父级全身人偶、外部配件）的 `.glb` 资产。
    pub fn try_resolve_extra_nodes<F>(&mut self, resolve_plugin_file: &mut F)
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        for node in &mut self.extra_nodes {
            if node.asset.is_some() {
                continue;
            }
            if let Some(glb) = node.embedded_glb.as_ref() {
                let sha = node
                    .record
                    .asset_sha256
                    .clone()
                    .unwrap_or_else(|| compute_sha256_hex(glb));
                let key = format!("embedded_att:{sha}");
                if let Ok(asset) = load_or_cache_scene3d_asset(
                    &key,
                    glb,
                    node.embedded_meta_json.as_deref().map(|v| v.as_slice()),
                    None,
                    None,
                ) {
                    let final_asset = if node.record.kind == Scene3dNodeKind::BodyFigure {
                        apply_saved_body_pose_to_scene3d_asset(
                            asset,
                            glb,
                            node.embedded_meta_json.as_deref().map(|v| v.as_slice()),
                            node.record.body_pose_json.as_deref(),
                            &format!("pose_emb:{sha}"),
                        )
                    } else {
                        asset
                    };
                    node.asset = Some(final_asset);
                }
                continue;
            }
            if let (Some(pid), Some(rel)) = (
                node.record.plugin_id.as_deref(),
                node.record.asset_rel_path.as_deref(),
            ) {
                if let Some(glb_bytes) = resolve_plugin_file(pid, rel) {
                    let stem = rel.strip_suffix(".glb").unwrap_or(rel);
                    let meta_bytes = resolve_plugin_file(pid, &format!("{stem}_meta.json"));
                    let sha = compute_sha256_hex(&glb_bytes);
                    let key = format!("plugin_att:{pid}:{rel}:{sha}");
                    if let Ok(asset) = load_or_cache_scene3d_asset(
                        &key,
                        &glb_bytes,
                        meta_bytes.as_deref(),
                        None,
                        None,
                    ) {
                        let final_asset = if node.record.kind == Scene3dNodeKind::BodyFigure {
                            apply_saved_body_pose_to_scene3d_asset(
                                asset,
                                &glb_bytes,
                                meta_bytes.as_deref(),
                                node.record.body_pose_json.as_deref(),
                                &format!("pose_plugin:{pid}:{rel}:{sha}"),
                            )
                        } else {
                            asset
                        };
                        node.asset = Some(final_asset);
                    }
                }
            }
        }
    }

    /// 构建协议层 `ActiveScene3dState` 快照供前端画布悬浮条与详情面板绑定。
    #[allow(clippy::too_many_arguments)]
    pub fn build_active_state(
        &self,
        layer_id: &str,
        orbit_mode: bool,
        panel_expanded: bool,
        is_zh: bool,
        selected_feature_part: Scene3dFeaturePart,
        selected_feature_side: Scene3dFeatureSide,
        quad_view_open: bool,
        quad_view_version: i64,
        quad_view_urls: &[MediaSource; 4],
        gizmo_mode: Scene3dGizmoMode,
        templates: Vec<Scene3dTemplateSummary>,
        plugin_models: Vec<PluginScene3dModelOption>,
    ) -> ActiveScene3dState {
        let paint_layers = self
            .paint_layers
            .iter()
            .rev()
            .map(|sub| Scene3dPaintSublayerSummary {
                id: sub.id.clone(),
                name: sub.name.clone(),
                visible: sub.visible,
                opacity: sub.opacity as f64,
                opacity_pct: (sub.opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
                is_active: sub.id == self.active_paint_layer_id,
                locked: sub.locked,
                base_locked: sub.base_locked,
            })
            .collect();

        let presets_src = self
            .asset
            .as_ref()
            .map(|a| a.camera_presets.clone())
            .unwrap_or_else(default_scene3d_camera_presets);
        let camera_presets = presets_src
            .into_iter()
            .map(|p| Scene3dCameraPresetSummary {
                id: p.id,
                label: if is_zh {
                    if !p.label_zh.is_empty() {
                        p.label_zh
                    } else {
                        p.label_en
                    }
                } else if !p.label_en.is_empty() {
                    p.label_en
                } else {
                    p.label_zh
                },
                yaw_deg: p.yaw_deg as f64,
                pitch_deg: p.pitch_deg as f64,
                fov_deg: p.fov_deg as f64,
            })
            .collect();

        let mut nodes = Vec::with_capacity(self.extra_nodes.len() + 1);
        let body_id = self
            .extra_nodes
            .iter()
            .find(|n| n.record.kind == Scene3dNodeKind::BodyFigure)
            .map(|n| n.record.id.clone());
        for n in &self.extra_nodes {
            if n.record.kind == Scene3dNodeKind::BodyFigure {
                let r = &n.record;
                nodes.push(Scene3dNodeSummary {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    kind: "body_figure".to_string(),
                    parent_id: String::new(),
                    attach_anchor: "root".to_string(),
                    visible: r.visible,
                    tx: round_2dp(r.transform.translation[0] as f64),
                    ty: round_2dp(r.transform.translation[1] as f64),
                    tz: round_2dp(r.transform.translation[2] as f64),
                    rx_deg: round_1dp(r.transform.rotation_deg[0] as f64),
                    ry_deg: round_1dp(r.transform.rotation_deg[1] as f64),
                    rz_deg: round_1dp(r.transform.rotation_deg[2] as f64),
                    sx: round_2dp(r.transform.scale[0] as f64),
                    sy: round_2dp(r.transform.scale[1] as f64),
                    sz: round_2dp(r.transform.scale[2] as f64),
                });
            }
        }
        nodes.push(Scene3dNodeSummary {
            id: "primary_head".to_string(),
            name: self.asset_display_name.clone(),
            kind: "head".to_string(),
            parent_id: body_id.clone().unwrap_or_default(),
            attach_anchor: if body_id.is_some() {
                "head".to_string()
            } else {
                "root".to_string()
            },
            visible: true,
            tx: round_2dp(self.head_attach_transform.translation[0] as f64),
            ty: round_2dp(self.head_attach_transform.translation[1] as f64),
            tz: round_2dp(self.head_attach_transform.translation[2] as f64),
            rx_deg: round_1dp(self.head_attach_transform.rotation_deg[0] as f64),
            ry_deg: round_1dp(self.head_attach_transform.rotation_deg[1] as f64),
            rz_deg: round_1dp(self.head_attach_transform.rotation_deg[2] as f64),
            sx: round_2dp(self.head_attach_transform.scale[0] as f64),
            sy: round_2dp(self.head_attach_transform.scale[1] as f64),
            sz: round_2dp(self.head_attach_transform.scale[2] as f64),
        });
        for n in &self.extra_nodes {
            if n.record.kind == Scene3dNodeKind::Attachment {
                let r = &n.record;
                nodes.push(Scene3dNodeSummary {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    kind: "attachment".to_string(),
                    parent_id: r
                        .parent_id
                        .clone()
                        .unwrap_or_else(|| "primary_head".to_string()),
                    attach_anchor: attach_anchor_to_str(&r.attach_anchor),
                    visible: r.visible,
                    tx: round_2dp(r.transform.translation[0] as f64),
                    ty: round_2dp(r.transform.translation[1] as f64),
                    tz: round_2dp(r.transform.translation[2] as f64),
                    rx_deg: round_1dp(r.transform.rotation_deg[0] as f64),
                    ry_deg: round_1dp(r.transform.rotation_deg[1] as f64),
                    rz_deg: round_1dp(r.transform.rotation_deg[2] as f64),
                    sx: round_2dp(r.transform.scale[0] as f64),
                    sy: round_2dp(r.transform.scale[1] as f64),
                    sz: round_2dp(r.transform.scale[2] as f64),
                });
            }
        }

        let feat_vals = active_feature_scalars(
            &self.params.facial_features,
            selected_feature_part,
            selected_feature_side,
        );
        let facial_features_json =
            serde_json::to_string(&self.params.facial_features).unwrap_or_default();

        let current_rel_norm = self
            .asset_rel_path
            .as_deref()
            .map(normalize_plugin_asset_rel)
            .unwrap_or_default();
        let model_options: Vec<Scene3dModelOption> = plugin_models
            .into_iter()
            .map(|opt| {
                let opt_norm = normalize_plugin_asset_rel(&opt.asset_rel_path);
                let active = !current_rel_norm.is_empty() && opt_norm == current_rel_norm;
                Scene3dModelOption {
                    id: opt.id,
                    label: opt.label,
                    asset_rel_path: opt.asset_rel_path,
                    meta_rel_path: opt.meta_rel_path,
                    active,
                }
            })
            .collect();
        let has_model_switcher = model_options.len() > 1;

        ActiveScene3dState {
            active: true,
            layer_id: layer_id.to_string(),
            asset_display_name: self.asset_display_name.clone(),
            asset_rel_path: self.asset_rel_path.clone().unwrap_or_default(),
            has_model_switcher,
            model_options,
            missing_asset: self.missing_asset,
            missing_plugin_id: if self.missing_asset {
                self.plugin_id.clone().unwrap_or_default()
            } else {
                String::new()
            },
            orbit_mode,
            has_view_morphs: self.asset.as_ref().is_some_and(|a| a.has_view_morphs),
            has_style_morphs: self.asset.as_ref().is_some_and(|a| a.has_style_morphs),
            has_feature_morphs: self.asset.as_ref().is_some_and(|a| a.has_feature_morphs),
            yaw_deg: round_1dp(self.params.camera.yaw_deg as f64),
            pitch_deg: round_1dp(self.params.camera.pitch_deg as f64),
            roll_deg: round_1dp(self.params.camera.roll_deg as f64),
            fov_deg: round_1dp(self.params.camera.fov_deg as f64),
            distance: round_2dp(self.params.camera.distance as f64),
            pan_x: round_1dp(self.params.camera.pan_x as f64),
            pan_y: round_1dp(self.params.camera.pan_y as f64),
            model_scale: round_2dp(self.params.camera.model_scale as f64),
            manga_perspective: round_2dp(self.params.camera.manga_perspective as f64),
            shading_mode: shading_mode_to_u8(self.params.shading_mode) as i64,
            shading_mode_name: shading_mode_to_name(self.params.shading_mode).to_string(),
            light_preset: self.params.light_preset as i64,
            light_azimuth_deg: round_1dp(self.params.light_azimuth_deg as f64),
            light_elevation_deg: round_1dp(self.params.light_elevation_deg as f64),
            key_light_enabled: self.params.key_light_enabled,
            key_light_color: rgb_f32_to_hex(self.params.key_light_color),
            key_light_intensity: round_2dp(self.params.key_light_intensity as f64),
            fill_light_enabled: self.params.fill_light_enabled,
            fill_light_azimuth_deg: round_1dp(self.params.fill_light_azimuth_deg as f64),
            fill_light_elevation_deg: round_1dp(self.params.fill_light_elevation_deg as f64),
            fill_light_color: rgb_f32_to_hex(self.params.fill_light_color),
            fill_light_intensity: round_2dp(self.params.fill_light_intensity as f64),
            cast_shadows: self.params.cast_shadows,
            shadow_softness: round_2dp(self.params.shadow_softness as f64),
            shadow_strength: round_2dp(self.params.shadow_strength as f64),
            mat_base_color: rgb_f32_to_hex(self.params.material.base_color),
            mat_opacity: round_2dp(self.params.material.opacity as f64),
            mat_roughness: round_2dp(self.params.material.roughness as f64),
            mat_metallic: round_2dp(self.params.material.metallic as f64),
            mat_glow_color: rgb_f32_to_hex(self.params.material.glow_color),
            mat_glow_strength: round_2dp(self.params.material.glow_strength as f64),
            mat_ao_strength: round_2dp(self.params.material.ao_strength as f64),
            mat_normal_strength: round_2dp(self.params.material.normal_strength as f64),
            show_outline: self.params.show_outline,
            outline_width: round_2dp(self.params.outline_width as f64),
            notan_threshold: round_2dp(self.params.notan_threshold as f64),
            line_width: round_1dp(self.params.line_width as f64),
            line_threshold_deg: round_1dp(self.params.line_threshold_deg as f64),
            line_shade: self.params.line_shade,
            toon_steps: self.params.toon_steps as i64,
            show_base_texture: self.params.show_base_texture,
            show_shading: self.params.show_shading,
            view_morph_enabled: self.params.view_morph_enabled,
            view_morph_strength: round_2dp(self.params.view_morph_strength as f64),
            guide_mode: guide_mode_to_u8(self.params.guide_mode) as i64,
            guide_opacity: round_2dp(self.params.guide_opacity as f64),
            guide_opacity_pct: (self.params.guide_opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
            guide_above_paint: self.params.guide_above_paint,
            guide_show_center_line: self.params.guide_show_center_line,
            guide_show_plane_break: self.params.guide_show_plane_break,
            guide_show_neck_planes: self.params.guide_show_neck_planes,
            symmetry_x: self.params.symmetry_x,
            panel_expanded,
            mix_realistic: round_2dp(self.params.face_mixer.realistic as f64),
            mix_manga_soft: round_2dp(self.params.face_mixer.manga_soft as f64),
            mix_manga_hard: round_2dp(self.params.face_mixer.manga_hard as f64),
            mix_anime_soft: round_2dp(self.params.face_mixer.anime_soft as f64),
            mix_anime_hard: round_2dp(self.params.face_mixer.anime_hard as f64),
            mix_toon_soft: round_2dp(self.params.face_mixer.toon_soft as f64),
            mix_tough: round_2dp(self.params.face_mixer.tough as f64),
            mix_chibi: round_2dp(self.params.face_mixer.chibi as f64),
            limit_face_mixer: self.params.face_mixer.limit_face_mixer,
            selected_feature_part: feature_part_to_str(selected_feature_part).to_string(),
            selected_feature_side: feature_side_to_str(selected_feature_side).to_string(),
            feat_v0: feat_vals[0],
            feat_v1: feat_vals[1],
            feat_v2: feat_vals[2],
            feat_v3: feat_vals[3],
            feat_v4: feat_vals[4],
            feat_v5: feat_vals[5],
            head_scale_x: round_2dp(self.params.facial_features.head.scale_xyz[0] as f64),
            head_scale_y: round_2dp(self.params.facial_features.head.scale_xyz[1] as f64),
            head_scale_z: round_2dp(self.params.facial_features.head.scale_xyz[2] as f64),
            head_dir_tilt_deg: round_1dp(self.params.facial_features.direction.tilt_deg as f64),
            head_dir_angle_deg: round_1dp(self.params.facial_features.direction.angle_deg as f64),
            head_dir_side_tilt_deg: round_1dp(
                self.params.facial_features.direction.side_tilt_deg as f64,
            ),
            facial_features_json,
            quad_view_open,
            quad_view_version,
            quad_view_current_url: quad_view_urls[0].clone(),
            quad_view_front_url: quad_view_urls[1].clone(),
            quad_view_side_url: quad_view_urls[2].clone(),
            quad_view_top_url: quad_view_urls[3].clone(),
            gizmo_mode: gizmo_mode_to_str(gizmo_mode).to_string(),
            attached_to_body_figure: body_id.is_some(),
            show_parent_figure_head: self.show_parent_figure_head,
            nodes,
            templates,
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            paint_layers,
            camera_presets,
        }
    }
}

/// 当选中图层不是 3D 图层时返回的默认空 `ActiveScene3dState`。
#[allow(clippy::too_many_arguments)]
pub fn empty_active_scene3d_state(
    orbit_mode: bool,
    panel_expanded: bool,
    selected_feature_part: Scene3dFeaturePart,
    selected_feature_side: Scene3dFeatureSide,
    quad_view_open: bool,
    quad_view_version: i64,
    quad_view_urls: &[MediaSource; 4],
    gizmo_mode: Scene3dGizmoMode,
    templates: Vec<Scene3dTemplateSummary>,
) -> ActiveScene3dState {
    ActiveScene3dState {
        active: false,
        layer_id: String::new(),
        asset_display_name: String::new(),
        asset_rel_path: String::new(),
        has_model_switcher: false,
        model_options: Vec::new(),
        missing_asset: false,
        missing_plugin_id: String::new(),
        orbit_mode,
        has_view_morphs: false,
        has_style_morphs: false,
        has_feature_morphs: false,
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        fov_deg: 35.0,
        distance: 2.6,
        pan_x: 0.0,
        pan_y: 0.0,
        model_scale: 1.0,
        manga_perspective: 0.0,
        shading_mode: 0,
        shading_mode_name: "cel".to_string(),
        light_preset: 1,
        light_azimuth_deg: 36.0,
        light_elevation_deg: 28.0,
        key_light_enabled: true,
        key_light_color: "#FFFFFF".to_string(),
        key_light_intensity: 1.0,
        fill_light_enabled: false,
        fill_light_azimuth_deg: -55.0,
        fill_light_elevation_deg: 12.0,
        fill_light_color: "#B8D6FF".to_string(),
        fill_light_intensity: 0.45,
        cast_shadows: false,
        shadow_softness: 1.0,
        shadow_strength: 0.65,
        mat_base_color: "#FFFFFF".to_string(),
        mat_opacity: 1.0,
        mat_roughness: 0.55,
        mat_metallic: 0.0,
        mat_glow_color: "#000000".to_string(),
        mat_glow_strength: 0.0,
        mat_ao_strength: 1.0,
        mat_normal_strength: 1.0,
        show_outline: true,
        outline_width: 1.35,
        notan_threshold: round_2dp(DEFAULT_NOTAN_THRESHOLD as f64),
        line_width: round_1dp(DEFAULT_LINE_WIDTH as f64),
        line_threshold_deg: round_1dp(DEFAULT_LINE_THRESHOLD_DEG as f64),
        line_shade: false,
        toon_steps: DEFAULT_LINE_TOON_STEPS as i64,
        show_base_texture: true,
        show_shading: true,
        view_morph_enabled: true,
        view_morph_strength: 1.0,
        guide_mode: 0,
        guide_opacity: 0.65,
        guide_opacity_pct: 65,
        guide_above_paint: true,
        guide_show_center_line: true,
        guide_show_plane_break: true,
        guide_show_neck_planes: true,
        symmetry_x: false,
        panel_expanded,
        mix_realistic: 0.0,
        mix_manga_soft: 0.0,
        mix_manga_hard: 0.0,
        mix_anime_soft: 0.0,
        mix_anime_hard: 0.0,
        mix_toon_soft: 0.0,
        mix_tough: 0.0,
        mix_chibi: 0.0,
        limit_face_mixer: true,
        selected_feature_part: feature_part_to_str(selected_feature_part).to_string(),
        selected_feature_side: feature_side_to_str(selected_feature_side).to_string(),
        feat_v0: 0.0,
        feat_v1: 0.0,
        feat_v2: 0.0,
        feat_v3: 0.0,
        feat_v4: 0.0,
        feat_v5: 0.0,
        head_scale_x: 1.0,
        head_scale_y: 1.0,
        head_scale_z: 1.0,
        head_dir_tilt_deg: 0.0,
        head_dir_angle_deg: 0.0,
        head_dir_side_tilt_deg: 0.0,
        facial_features_json: "{}".to_string(),
        quad_view_open,
        quad_view_version,
        quad_view_current_url: quad_view_urls[0].clone(),
        quad_view_front_url: quad_view_urls[1].clone(),
        quad_view_side_url: quad_view_urls[2].clone(),
        quad_view_top_url: quad_view_urls[3].clone(),
        gizmo_mode: gizmo_mode_to_str(gizmo_mode).to_string(),
        attached_to_body_figure: false,
        show_parent_figure_head: false,
        nodes: Vec::new(),
        templates,
        active_paint_layer_id: String::new(),
        paint_layers: Vec::new(),
        camera_presets: Vec::new(),
    }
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
fn round_1dp(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

#[inline]
fn round_2dp(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

// ============================================================================
// CoreState 3D 图层命令与资产解析实现
// ============================================================================

impl crate::core_state::CoreState {
    /// 尝试使用当前已安装的 `self.plugins` 解析指定文档中缺失资产的 3D 图层。
    pub fn resolve_scene3d_assets_in_doc(&mut self, doc_index: usize) -> usize {
        if doc_index >= self.documents.len() {
            return 0;
        }
        let plugins = &self.plugins;
        let doc = &mut self.documents[doc_index];
        doc.resolve_scene3d_assets(&mut |plugin_id, rel_path| {
            plugins.read_plugin_asset_bytes(plugin_id, rel_path)
        })
    }

    pub fn resolve_scene3d_assets_in_active_doc(&mut self) -> usize {
        let idx = self.active_doc_index;
        self.resolve_scene3d_assets_in_doc(idx)
    }

    /// 检查当前选中图层是否为缺失资产的 3D 图层；若是则弹出清晰提示并返回 `true`（拒绝修改）。
    pub(crate) fn guard_active_scene3d_missing(&mut self) -> bool {
        let Some((missing, plugin_id)) = self.active_doc().selected_layer().and_then(|l| {
            l.scene_3d
                .as_ref()
                .map(|s| (s.missing_asset, s.plugin_id.clone().unwrap_or_default()))
        }) else {
            return false;
        };
        if !missing {
            return false;
        }
        self.status_notice = if plugin_id.is_empty() {
            "当前 3D 图层资产缺失，已冻结为只读预览，无法绘制或调整视角".to_string()
        } else {
            format!(
                "当前 3D 图层依赖插件「{plugin_id}」资产缺失，已冻结为只读预览，请安装插件后再编辑"
            )
        };
        true
    }

    /// 检查当前选中 3D 图层的激活自绘子层是否处于锁定状态（`locked || base_locked`）。
    /// 若已锁定则设置状态栏提示并返回 `true`（拒绝笔刷/橡皮擦/涂抹/液化/油漆桶修改）。
    pub(crate) fn guard_active_scene3d_sublayer_locked(&mut self) -> bool {
        let locked_name = self.active_doc().selected_layer().and_then(|l| {
            let s3d = l.scene_3d.as_deref()?;
            let idx = s3d.active_sublayer_index()?;
            let sub = s3d.paint_layers.get(idx)?;
            if sub.locked || sub.base_locked {
                Some(sub.name.clone())
            } else {
                None
            }
        });
        if let Some(name) = locked_name {
            self.status_notice = format!("3D 自绘子层「{name}」已锁定，请切换或解锁子层后再绘制");
            true
        } else {
            false
        }
    }

    /// 获取当前选中且未锁定、未缺资产的 3D 图层 id。
    fn require_editable_active_scene3d_layer(&self) -> Result<String, String> {
        let Some(layer) = self.active_doc().selected_layer() else {
            return Err("当前没有选中图层".to_string());
        };
        let Some(s3d) = layer.scene_3d.as_deref() else {
            return Err("当前选中图层不是 3D 图层".to_string());
        };
        if layer.locked {
            return Err("当前 3D 图层已锁定".to_string());
        }
        if s3d.missing_asset || s3d.asset.is_none() {
            let pid = s3d.plugin_id.as_deref().unwrap_or("");
            if pid.is_empty() {
                return Err("3D 图层资产缺失，处于只读冻结状态".to_string());
            }
            return Err(format!(
                "3D 图层依赖的插件「{pid}」未安装或资产缺失，处于只读冻结状态"
            ));
        }
        Ok(layer.id.clone())
    }

    /// 导入任意本地 `.glb` 文件成为通用 3D 图层（字节内嵌到 `.rin`）。
    pub fn import_glb_as_3d_layer(&mut self, path: &str) -> Result<String, String> {
        let bytes = crate::file_io::read_bytes(path).map_err(|e| e.message)?;
        let display_file = crate::file_io::display_name(path);
        let stem = std::path::Path::new(&display_file)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("3D 模型")
            .to_string();

        let sha = compute_sha256_hex(&bytes);
        let cache_key = format!("embedded:{sha}:");
        let asset = load_or_cache_scene3d_asset(&cache_key, &bytes, None, None, None)?;
        let display_name = asset
            .meta
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| stem.clone());
        let res = asset
            .meta
            .default_paint_resolution
            .unwrap_or(DEFAULT_SCENE3D_PAINT_RESOLUTION);
        let default_sublayers: &[&str] = if asset.head_info.has_head || asset.has_view_morphs {
            &["草稿", "五官"]
        } else {
            &["草稿", "绘制"]
        };

        let use_original_face = display_file == ANIME_HEAD_MODEL && asset.has_view_morphs;
        let mut state = Scene3dLayerState::new_with_asset(
            asset,
            format!("local:{sha}"),
            None,
            None,
            Some(sha),
            display_name.clone(),
            Some(Arc::new(bytes)),
            None,
            res,
            default_sublayers,
        );
        if use_original_face {
            state.params.show_base_texture = true;
        }
        let history_limit = self.prefs.history_limit as usize;
        let layer_id =
            self.active_doc_mut()
                .insert_3d_layer(display_name.clone(), state, history_limit);
        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已导入 3D 图层: {display_name}");
        Ok(layer_id)
    }

    /// 供插件通过 `"canvas.scene3d"` 权限调用：从插件 `assets/`（或 VFS）加载 `.glb`、可选 `meta.json`
    /// 与 `guides/` 参考线贴图，插入通用 3D 图层并默认初始化「草稿」与「五官」两个自绘子层。
    pub fn scene3d_insert_layer_from_plugin(
        &mut self,
        plugin_id: &str,
        asset_rel_path: &str,
        meta_rel_path: &str,
        layer_name: &str,
    ) -> Result<String, String> {
        let pid = plugin_id.trim();
        let asset_rel = asset_rel_path.trim();
        if pid.is_empty() || asset_rel.is_empty() {
            return Err("插件 ID 与模型路径不能为空".to_string());
        }
        if !supports_scene3d_model(pid, asset_rel) {
            return Err("人头插件仅支持二次元少女模型".into());
        }
        let glb_bytes = self
            .plugins
            .read_plugin_asset_bytes(pid, asset_rel)
            .ok_or_else(|| format!("未在插件「{pid}」中找到 3D 资产: {asset_rel}"))?;

        let meta_bytes = if !meta_rel_path.trim().is_empty() {
            self.plugins
                .read_plugin_asset_bytes(pid, meta_rel_path.trim())
        } else {
            let stem = asset_rel.strip_suffix(".glb").unwrap_or(asset_rel);
            self.plugins
                .read_plugin_asset_bytes(pid, &format!("{stem}_meta.json"))
        };

        let (extras, structure_png, planes_png) = if let Some(ref mb) = meta_bytes {
            let (_, extras) = normalize_meta_json_bytes(mb);
            let s_png = extras
                .guide_structure_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(pid, rel));
            let p_png = extras
                .guide_planes_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(pid, rel));
            (extras, s_png, p_png)
        } else {
            (NormalizedMetaExtras::default(), None, None)
        };

        let sha = compute_sha256_hex(&glb_bytes);
        let cache_key = format!("plugin:{pid}:{asset_rel}:{sha}");
        let asset = load_or_cache_scene3d_asset(
            &cache_key,
            &glb_bytes,
            meta_bytes.as_deref(),
            structure_png.as_deref(),
            planes_png.as_deref(),
        )?;

        let fallback_stem = std::path::Path::new(asset_rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("3D 图层")
            .to_string();
        let display_name = extras
            .display_name
            .clone()
            .or_else(|| asset.meta.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| fallback_stem.clone());
        let final_layer_name = if !layer_name.trim().is_empty() {
            layer_name.trim().to_string()
        } else {
            display_name.clone()
        };
        let asset_id = extras
            .asset_id
            .unwrap_or_else(|| format!("{pid}:{asset_rel}"));
        let res = extras
            .default_paint_resolution
            .or(asset.meta.default_paint_resolution)
            .unwrap_or(DEFAULT_SCENE3D_PAINT_RESOLUTION);

        let state = Scene3dLayerState::new_with_asset(
            asset,
            asset_id,
            Some(pid.to_string()),
            Some(asset_rel.to_string()),
            Some(sha),
            display_name,
            None, // 插件资产不内嵌 GLB，避免 `.rin` 工程膨胀
            meta_bytes.map(Arc::new),
            res,
            &["草稿", "五官"],
        );

        let history_limit = self.prefs.history_limit as usize;
        let layer_id =
            self.active_doc_mut()
                .insert_3d_layer(final_layer_name.clone(), state, history_limit);
        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已插入 3D 图层: {final_layer_name}");
        Ok(layer_id)
    }

    /// 在 3D 工作台内热切换当前 3D 图层的主模型到同一插件内的另一个 `.glb` 资产，
    /// 保留当前镜头、光照、参考线与自绘 UV 子层，并写入可撤销/重做的轻量快照。
    pub fn scene3d_switch_plugin_model(
        &mut self,
        asset_rel_path: &str,
        meta_rel_path: &str,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let target_asset_rel = asset_rel_path.trim();
        if target_asset_rel.is_empty() {
            return Err("目标模型路径不能为空".to_string());
        }

        let (plugin_id, current_rel, before) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let pid = s3d
                .plugin_id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or("当前 3D 图层不是插件模型，无法在插件内切换")?;
            (pid, s3d.asset_rel_path.clone(), s3d.meta_snapshot())
        };

        if !supports_scene3d_model(&plugin_id, target_asset_rel) {
            return Err("人头插件仅支持二次元少女模型".into());
        }
        let target_norm = normalize_plugin_asset_rel(target_asset_rel);
        if current_rel
            .as_deref()
            .is_some_and(|cur| normalize_plugin_asset_rel(cur) == target_norm)
        {
            return Ok(());
        }

        let glb_bytes = self
            .plugins
            .read_plugin_asset_bytes(&plugin_id, target_asset_rel)
            .ok_or_else(|| format!("未在插件「{plugin_id}」中找到 3D 资产: {target_asset_rel}"))?;

        let meta_bytes = if !meta_rel_path.trim().is_empty() {
            self.plugins
                .read_plugin_asset_bytes(&plugin_id, meta_rel_path.trim())
        } else {
            let stem = target_asset_rel
                .strip_suffix(".glb")
                .unwrap_or(target_asset_rel);
            self.plugins
                .read_plugin_asset_bytes(&plugin_id, &format!("{stem}_meta.json"))
        };

        let (extras, structure_png, planes_png) = if let Some(ref mb) = meta_bytes {
            let (_, extras) = normalize_meta_json_bytes(mb);
            let s_png = extras
                .guide_structure_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(&plugin_id, rel));
            let p_png = extras
                .guide_planes_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(&plugin_id, rel));
            (extras, s_png, p_png)
        } else {
            (NormalizedMetaExtras::default(), None, None)
        };

        let sha = compute_sha256_hex(&glb_bytes);
        let stored_rel = format!("assets/{target_norm}");
        let cache_key = format!("plugin:{plugin_id}:{stored_rel}:{sha}");
        let asset = load_or_cache_scene3d_asset(
            &cache_key,
            &glb_bytes,
            meta_bytes.as_deref(),
            structure_png.as_deref(),
            planes_png.as_deref(),
        )?;

        let fallback_stem = std::path::Path::new(&target_norm)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("3D 模型")
            .to_string();
        let display_name = extras
            .display_name
            .clone()
            .or_else(|| asset.meta.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_stem);
        let asset_id = extras
            .asset_id
            .unwrap_or_else(|| format!("{plugin_id}:{stored_rel}"));

        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        {
            let doc = self.active_doc_mut();
            if let Some(idx) = doc.layer_index(&layer_id) {
                if let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() {
                    s3d.asset_id = asset_id;
                    s3d.asset_rel_path = Some(stored_rel);
                    s3d.asset_sha256 = Some(sha);
                    s3d.asset_display_name = display_name.clone();
                    s3d.embedded_glb = None;
                    s3d.embedded_meta_json = meta_bytes.map(Arc::new);
                    if asset.has_view_morphs
                        && before
                            .asset
                            .as_ref()
                            .is_some_and(|prev| !prev.has_view_morphs && !prev.head_info.has_head)
                    {
                        s3d.params.view_morph_enabled = true;
                    }
                    s3d.asset = Some(asset);
                    s3d.missing_asset = false;
                }
            }
            doc.rerender_3d_layer_full(&layer_id, true);
            doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        }
        self.maybe_refresh_scene3d_quad_view();
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已切换 3D 模型: {display_name}");
        Ok(())
    }

    pub fn scene3d_set_orbit_mode(&mut self, enabled: bool) {
        self.scene3d_orbit_mode = enabled;
    }

    pub fn scene3d_toggle_panel_expanded(&mut self) {
        self.scene3d_panel_expanded = !self.scene3d_panel_expanded;
    }

    pub fn scene3d_apply_camera_preset(&mut self, preset_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        let pid = preset_id.trim();

        let (before, new_camera) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let cam = if pid.eq_ignore_ascii_case("reset") {
                s3d.asset
                    .as_ref()
                    .and_then(|a| a.camera_presets.first())
                    .map(Scene3dCamera::from_preset)
                    .unwrap_or_default()
            } else if let Some(preset) = s3d
                .asset
                .as_ref()
                .and_then(|a| a.camera_presets.iter().find(|p| p.id == pid))
            {
                let mut c = Scene3dCamera::from_preset(preset);
                c.model_scale = s3d.params.camera.model_scale;
                c
            } else if let Some(preset) = default_scene3d_camera_presets()
                .into_iter()
                .find(|p| p.id == pid)
            {
                let mut c = Scene3dCamera::from_preset(&preset);
                c.model_scale = s3d.params.camera.model_scale;
                c
            } else {
                return Err(format!("未知的 3D 机位预设: {pid}"));
            };
            (before, cam)
        };

        let doc = self.active_doc_mut();
        if let Some(idx) = doc.layer_index(&layer_id) {
            if let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() {
                if s3d.params.camera == new_camera {
                    return Ok(());
                }
                s3d.params.camera = new_camera;
            }
        }
        doc.rerender_3d_layer_full(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_preview_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let need_capture = self
            .scene3d_preview_initial_meta
            .as_ref()
            .is_none_or(|(id, _)| id != &layer_id);
        if need_capture {
            if let Some(meta) = self
                .active_doc()
                .layer_index(&layer_id)
                .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                .map(|s| s.meta_snapshot())
            {
                self.scene3d_preview_initial_meta = Some((layer_id.clone(), meta));
            }
        }

        let doc = self.active_doc_mut();
        if let Some(idx) = doc.layer_index(&layer_id) {
            if let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() {
                apply_camera_scalars(
                    &mut s3d.params.camera,
                    yaw_deg,
                    pitch_deg,
                    roll_deg,
                    fov_deg,
                    distance,
                    pan_x,
                    pan_y,
                );
            }
        }
        doc.rerender_3d_layer_interactive(&layer_id, false);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_commit_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let before = self
            .scene3d_preview_initial_meta
            .take()
            .filter(|(id, _)| id == &layer_id)
            .map(|(_, m)| m)
            .or_else(|| {
                self.active_doc()
                    .layer_index(&layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .map(|s| s.meta_snapshot())
            })
            .ok_or("未找到 3D 图层")?;

        let (changed, need_gbuffer) = {
            let doc = self.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err("未找到 3D 图层".to_string());
            };
            let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() else {
                return Err("图层不是 3D 图层".to_string());
            };
            apply_camera_scalars(
                &mut s3d.params.camera,
                yaw_deg,
                pitch_deg,
                roll_deg,
                fov_deg,
                distance,
                pan_x,
                pan_y,
            );
            (
                s3d.params.camera != before.params.camera,
                s3d.gbuffer
                    .as_ref()
                    .is_none_or(|g| g.surface.primitives.is_empty()),
            )
        };
        if changed || need_gbuffer {
            let doc = self.active_doc_mut();
            doc.rerender_3d_layer_full(&layer_id, changed);
            if changed {
                doc.push_scene3d_meta_undo(layer_id, before, history_limit);
                self.schedule_thumbnail_refresh();
            }
        }
        Ok(())
    }

    fn mutate_active_scene3d_params<F>(
        &mut self,
        rebuild_gbuffer: bool,
        recomposite_only: bool,
        mutate: F,
    ) -> Result<(), String>
    where
        F: FnOnce(&mut Scene3dRenderParams) -> bool,
    {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err("未找到 3D 图层".to_string());
            };
            let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() else {
                return Err("图层不是 3D 图层".to_string());
            };
            let before = s3d.meta_snapshot();
            let changed = mutate(&mut s3d.params);
            (before, changed)
        };
        if !changed {
            return Ok(());
        }
        let doc = self.active_doc_mut();
        if rebuild_gbuffer {
            doc.rerender_3d_layer_full(&layer_id, true);
        } else if recomposite_only {
            doc.recomposite_3d_layer_paint(&layer_id, true);
        }
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        if rebuild_gbuffer || recomposite_only {
            self.schedule_thumbnail_refresh();
        }
        Ok(())
    }

    pub fn scene3d_set_shading_mode(&mut self, mode: i64) -> Result<(), String> {
        let target = shading_mode_from_u8(mode.clamp(0, 8) as u8);
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.shading_mode == target {
                false
            } else {
                p.shading_mode = target;
                true
            }
        })
    }

    pub fn scene3d_set_light_preset(&mut self, preset: i64) -> Result<(), String> {
        let target = preset.clamp(0, 5) as u8;
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.light_preset == target {
                false
            } else {
                p.light_preset = target;
                true
            }
        })
    }

    pub fn scene3d_set_light_angles(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Result<(), String> {
        let az = if azimuth_deg.is_finite() {
            azimuth_deg.clamp(-360.0, 360.0) as f32
        } else {
            return Ok(());
        };
        let el = if elevation_deg.is_finite() {
            elevation_deg.clamp(-89.0, 89.0) as f32
        } else {
            return Ok(());
        };
        self.mutate_active_scene3d_params(true, false, |p| {
            if (p.light_azimuth_deg - az).abs() <= 1e-4
                && (p.light_elevation_deg - el).abs() <= 1e-4
            {
                false
            } else {
                p.light_azimuth_deg = az;
                p.light_elevation_deg = el;
                true
            }
        })
    }

    pub fn scene3d_set_outline(&mut self, enabled: bool, width: f64) -> Result<(), String> {
        let w = if width.is_finite() {
            width.clamp(0.0, 6.0) as f32
        } else {
            1.35
        };
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.show_outline == enabled && (p.outline_width - w).abs() <= 1e-4 {
                false
            } else {
                p.show_outline = enabled;
                p.outline_width = w;
                true
            }
        })
    }

    pub fn scene3d_set_base_texture(&mut self, enabled: bool) -> Result<(), String> {
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.show_base_texture == enabled {
                false
            } else {
                p.show_base_texture = enabled;
                true
            }
        })
    }

    pub fn scene3d_set_shading(&mut self, enabled: bool) -> Result<(), String> {
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.show_shading == enabled {
                false
            } else {
                p.show_shading = enabled;
                true
            }
        })
    }

    pub fn scene3d_set_view_morph(&mut self, enabled: bool, strength: f64) -> Result<(), String> {
        let s = if strength.is_finite() {
            strength.clamp(0.0, 1.5) as f32
        } else {
            1.0
        };
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.view_morph_enabled == enabled && (p.view_morph_strength - s).abs() <= 1e-4 {
                false
            } else {
                p.view_morph_enabled = enabled;
                p.view_morph_strength = s;
                true
            }
        })
    }

    pub fn scene3d_set_guide(
        &mut self,
        mode: i64,
        opacity: f64,
        above_paint: bool,
    ) -> Result<(), String> {
        let target_mode = guide_mode_from_u8(mode.clamp(0, 3) as u8);
        let target_op = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0) as f32
        } else {
            0.65
        };
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        let (before, need_gbuffer, changed) = {
            let doc = self.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err("未找到 3D 图层".to_string());
            };
            let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() else {
                return Err("图层不是 3D 图层".to_string());
            };
            let before = s3d.meta_snapshot();
            let g_changed = s3d.params.guide_mode != target_mode
                || (s3d.params.guide_opacity - target_op).abs() > 1e-4;
            let o_changed = s3d.params.guide_above_paint != above_paint;
            if !g_changed && !o_changed {
                (before, false, false)
            } else {
                s3d.params.guide_mode = target_mode;
                s3d.params.guide_opacity = target_op;
                s3d.params.guide_above_paint = above_paint;
                (before, g_changed, true)
            }
        };
        if !changed {
            return Ok(());
        }
        let doc = self.active_doc_mut();
        if need_gbuffer {
            doc.rerender_3d_layer_full(&layer_id, true);
        } else {
            doc.recomposite_3d_layer_paint(&layer_id, true);
        }
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_set_symmetry_x(&mut self, enabled: bool) -> Result<(), String> {
        self.mutate_active_scene3d_params(false, false, |p| {
            if p.symmetry_x == enabled {
                false
            } else {
                p.symmetry_x = enabled;
                true
            }
        })
    }

    pub fn scene3d_sync_perspective_guide(&mut self) -> Result<u8, String> {
        let history_limit = self.prefs.history_limit as usize;
        let mode = self
            .active_doc_mut()
            .sync_perspective_from_active_3d(history_limit)?;
        self.status_notice = format!("已从 3D 视角同步 {mode} 点透视尺");
        Ok(mode)
    }

    pub fn scene3d_rasterize_layer(&mut self, layer_id: &str) -> Result<(), String> {
        self.flush_pending_scene3d_interactive_render();
        let target_id = if layer_id.trim().is_empty() {
            self.active_doc().selected_layer_id.clone()
        } else {
            layer_id.trim().to_string()
        };
        let history_limit = self.prefs.history_limit as usize;
        self.active_doc_mut()
            .rasterize_3d_layer(&target_id, history_limit)?;
        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.status_notice = "已将 3D 图层栅格化为普通像素图层".to_string();
        Ok(())
    }

    pub fn scene3d_add_paint_sublayer(&mut self, name: &str) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, new_id) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let sub_name = if name.trim().is_empty() {
                format!("自绘层 {}", s3d.paint_layers.len() + 1)
            } else {
                name.trim().to_string()
            };
            let sub = Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                sub_name,
                s3d.paint_width,
                s3d.paint_height,
            );
            let new_id = sub.id.clone();
            s3d.paint_layers.push(sub);
            s3d.active_paint_layer_id = new_id.clone();
            (before, new_id)
        };
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        Ok(new_id)
    }

    pub fn scene3d_select_paint_sublayer(&mut self, sublayer_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let doc = self.active_doc_mut();
        let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
        let s3d = doc.layers[idx]
            .scene_3d
            .as_deref_mut()
            .ok_or("图层不是 3D 图层")?;
        if !s3d.paint_layers.iter().any(|l| l.id == sublayer_id) {
            return Err(format!("未找到 3D 自绘子层: {sublayer_id}"));
        }
        s3d.active_paint_layer_id = sublayer_id.to_string();
        Ok(())
    }

    pub fn scene3d_toggle_paint_sublayer_visible(
        &mut self,
        sublayer_id: &str,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            sub.visible = !sub.visible;
            before
        };
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_set_paint_sublayer_opacity(
        &mut self,
        sublayer_id: &str,
        opacity: f64,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let op = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0) as f32
        } else {
            return Ok(());
        };
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            if (sub.opacity - op).abs() <= 1e-4 {
                (before, false)
            } else {
                sub.opacity = op;
                (before, true)
            }
        };
        if !changed {
            return Ok(());
        }
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_rename_paint_sublayer(
        &mut self,
        sublayer_id: &str,
        name: &str,
    ) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("子层名称不能为空".to_string());
        }
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            if sub.name == trimmed {
                (before, false)
            } else {
                sub.name = trimmed.to_string();
                (before, true)
            }
        };
        if changed {
            self.active_doc_mut()
                .push_scene3d_meta_undo(layer_id, before, history_limit);
        }
        Ok(())
    }

    pub fn scene3d_clear_paint_sublayer(&mut self, sublayer_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let target_id = if sublayer_id.trim().is_empty() {
                s3d.active_paint_layer_id.clone()
            } else {
                sublayer_id.to_string()
            };
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == target_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {target_id}"))?;
            if sub.locked || sub.base_locked {
                return Err(format!("自绘子层「{}」已锁定，请先解锁后再清空", sub.name));
            }
            let len = (sub.width as usize).saturating_mul(sub.height as usize);
            sub.pixels = Arc::new(vec![0u32; len]);
            before
        };
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_delete_paint_sublayer(&mut self, sublayer_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let target_pos = s3d
                .paint_layers
                .iter()
                .position(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            if s3d.paint_layers[target_pos].locked || s3d.paint_layers[target_pos].base_locked {
                return Err(format!(
                    "自绘子层「{}」已锁定，请先解锁后再删除",
                    s3d.paint_layers[target_pos].name
                ));
            }
            if s3d.paint_layers.len() <= 1 {
                // 至少保留 1 个自绘子层：仅清空像素内容
                let sub = &mut s3d.paint_layers[0];
                let len = (sub.width as usize).saturating_mul(sub.height as usize);
                sub.pixels = Arc::new(vec![0u32; len]);
            } else {
                s3d.paint_layers.remove(target_pos);
                s3d.ensure_valid_active_sublayer();
            }
            before
        };
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_export_paint_sublayer_png(
        &mut self,
        sublayer_id: &str,
        path: &str,
    ) -> Result<(), String> {
        let Some(layer) = self.active_doc().selected_layer() else {
            return Err("当前没有选中图层".to_string());
        };
        let Some(s3d) = layer.scene_3d.as_deref() else {
            return Err("当前选中图层不是 3D 图层".to_string());
        };
        let target_id = if sublayer_id.trim().is_empty() {
            s3d.active_paint_layer_id.as_str()
        } else {
            sublayer_id.trim()
        };
        let sub = s3d
            .paint_layers
            .iter()
            .find(|l| l.id == target_id)
            .ok_or_else(|| format!("未找到 3D 自绘子层: {target_id}"))?;
        let rgba = argb_slice_to_rgba_vec(&sub.pixels);
        let png = misa_rin_formats::export::encode_png_rgba(&rgba, sub.width, sub.height)
            .map_err(|e| e.to_string())?;
        crate::file_io::write_bytes(path, &png).map_err(|e| e.message)?;
        self.status_notice = format!("已导出 3D 自绘子层贴图: {}", sub.name);
        Ok(())
    }

    pub fn scene3d_import_paint_sublayer_png(&mut self, path: &str) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let bytes = crate::file_io::read_bytes(path).map_err(|e| e.message)?;
        let decoded = misa_rin_formats::export::decode_bitmap_image(&bytes)
            .map_err(|e| format!("PNG 解码失败: {e}"))?;
        let display_file = crate::file_io::display_name(path);
        let stem = std::path::Path::new(&display_file)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("导入贴图")
            .to_string();

        let history_limit = self.prefs.history_limit as usize;
        let (before, new_id) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let pw = s3d.paint_width;
            let ph = s3d.paint_height;
            let rgba = if decoded.width == pw && decoded.height == ph {
                decoded.rgba
            } else {
                misa_rin_formats::export::resize_rgba(
                    &decoded.rgba,
                    decoded.width,
                    decoded.height,
                    pw,
                    ph,
                    misa_rin_formats::export::ResampleFilter::Bilinear,
                )
                .map_err(|e| format!("缩放导入贴图失败: {e}"))?
            };
            let argb = rgba_slice_to_argb_vec(&rgba, (pw as usize) * (ph as usize));
            let new_id = generate_scene3d_sublayer_id();
            s3d.paint_layers.push(Scene3dPaintSublayer {
                id: new_id.clone(),
                name: stem.clone(),
                visible: true,
                opacity: 1.0,
                locked: false,
                base_locked: false,
                width: pw,
                height: ph,
                pixels: Arc::new(argb),
            });
            s3d.active_paint_layer_id = new_id.clone();
            (before, new_id)
        };

        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已导入 3D 自绘子层: {stem}");
        Ok(new_id)
    }

    pub fn scene3d_set_paint_sublayer_locked(
        &mut self,
        sublayer_id: &str,
        locked: bool,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let target_id = if sublayer_id.trim().is_empty() {
                s3d.active_paint_layer_id.clone()
            } else {
                sublayer_id.trim().to_string()
            };
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == target_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {target_id}"))?;
            let cur_eff = sub.locked || sub.base_locked;
            if cur_eff == locked && sub.locked == locked {
                (before, false)
            } else {
                sub.locked = locked;
                if !locked {
                    sub.base_locked = false;
                }
                (before, true)
            }
        };
        if changed {
            self.active_doc_mut()
                .push_scene3d_meta_undo(layer_id, before, history_limit);
        }
        Ok(())
    }

    /// 通用 V2 参数修改辅助（支持 `commit = false` 实时交互预览 + `commit = true` 完整 G-Buffer 与单条 Undo）。
    fn mutate_active_scene3d_params_live<F>(
        &mut self,
        commit: bool,
        mutate: F,
    ) -> Result<(), String>
    where
        F: FnOnce(&mut Scene3dRenderParams) -> Result<bool, String>,
    {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        if !commit {
            let need_capture = self
                .scene3d_preview_initial_meta
                .as_ref()
                .is_none_or(|(id, _)| id != &layer_id);
            if need_capture {
                if let Some(meta) = self
                    .active_doc()
                    .layer_index(&layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .map(|s| s.meta_snapshot())
                {
                    self.scene3d_preview_initial_meta = Some((layer_id.clone(), meta));
                }
            }
            let changed = {
                let doc = self.active_doc_mut();
                let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
                let s3d = doc.layers[idx]
                    .scene_3d
                    .as_deref_mut()
                    .ok_or("图层不是 3D 图层")?;
                mutate(&mut s3d.params)?
            };
            if changed {
                self.active_doc_mut()
                    .rerender_3d_layer_interactive(&layer_id, false);
                self.maybe_refresh_scene3d_quad_view();
            }
            return Ok(());
        }

        let before = self
            .scene3d_preview_initial_meta
            .take()
            .filter(|(id, _)| id == &layer_id)
            .map(|(_, m)| m)
            .or_else(|| {
                self.active_doc()
                    .layer_index(&layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .map(|s| s.meta_snapshot())
            })
            .ok_or("未找到 3D 图层")?;

        let (mutated_now, changed_vs_before, need_gbuffer) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let mutated_now = mutate(&mut s3d.params)?;
            let changed_vs_before = s3d.params != before.params;
            let need_gbuffer = s3d
                .gbuffer
                .as_ref()
                .is_none_or(|g| g.surface.primitives.is_empty());
            (mutated_now, changed_vs_before, need_gbuffer)
        };

        if changed_vs_before || mutated_now || need_gbuffer {
            self.active_doc_mut()
                .rerender_3d_layer_full(&layer_id, changed_vs_before);
            if changed_vs_before {
                self.active_doc_mut()
                    .push_scene3d_meta_undo(layer_id, before, history_limit);
                self.schedule_thumbnail_refresh();
            }
            self.maybe_refresh_scene3d_quad_view();
        }
        Ok(())
    }

    // ========================================================================
    // V2: Face Mixer（9 风格 + 限幅）
    // ========================================================================

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_face_mixer(
        &mut self,
        realistic: f64,
        manga_soft: f64,
        manga_hard: f64,
        anime_soft: f64,
        anime_hard: f64,
        toon_soft: f64,
        tough: f64,
        chibi: f64,
        limit_face_mixer: bool,
        commit: bool,
    ) -> Result<(), String> {
        let next = Scene3dFaceMixer {
            realistic: if realistic.is_finite() {
                realistic.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            manga_soft: if manga_soft.is_finite() {
                manga_soft.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            manga_hard: if manga_hard.is_finite() {
                manga_hard.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            anime_soft: if anime_soft.is_finite() {
                anime_soft.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            anime_hard: if anime_hard.is_finite() {
                anime_hard.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            toon_soft: if toon_soft.is_finite() {
                toon_soft.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            tough: if tough.is_finite() {
                tough.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            chibi: if chibi.is_finite() {
                chibi.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            limit_face_mixer,
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            if p.face_mixer == next {
                Ok(false)
            } else {
                p.face_mixer = next;
                Ok(true)
            }
        })
    }

    pub fn scene3d_apply_style_preset(&mut self, preset_id: &str) -> Result<(), String> {
        let pid = preset_id.trim().to_string();
        self.mutate_active_scene3d_params_live(true, |p| {
            let mut next = p.face_mixer;
            next.set_preset(&pid);
            if p.face_mixer == next {
                Ok(false)
            } else {
                p.face_mixer = next;
                Ok(true)
            }
        })
    }

    pub fn scene3d_reset_face_mixer(&mut self) -> Result<(), String> {
        self.mutate_active_scene3d_params_live(true, |p| {
            let mut next = p.face_mixer;
            next.reset();
            if p.face_mixer == next {
                Ok(false)
            } else {
                p.face_mixer = next;
                Ok(true)
            }
        })
    }

    // ========================================================================
    // V2: 7 部位五官精细调节与独立头颈转向
    // ========================================================================

    pub fn scene3d_select_feature_part(&mut self, part: &str, side: &str) {
        self.scene3d_selected_feature_part = feature_part_from_str(part);
        if !side.trim().is_empty() {
            self.scene3d_selected_feature_side = feature_side_from_str(side);
        }
    }

    pub fn scene3d_set_facial_feature(
        &mut self,
        part: &str,
        side: &str,
        param: &str,
        value: f64,
        commit: bool,
    ) -> Result<(), String> {
        let p_enum = if part.trim().is_empty() {
            self.scene3d_selected_feature_part
        } else {
            let pe = feature_part_from_str(part);
            self.scene3d_selected_feature_part = pe;
            pe
        };
        let s_enum = if side.trim().is_empty() {
            self.scene3d_selected_feature_side
        } else {
            let se = feature_side_from_str(side);
            self.scene3d_selected_feature_side = se;
            se
        };
        let param_owned = param.to_string();
        self.mutate_active_scene3d_params_live(commit, |p| {
            apply_facial_feature_param(
                &mut p.facial_features,
                p_enum,
                s_enum,
                &param_owned,
                value as f32,
            )
        })
    }

    pub fn scene3d_reset_facial_feature(&mut self, part: &str, side: &str) -> Result<(), String> {
        let trimmed = part.trim().to_ascii_lowercase();
        let s_enum = if side.trim().is_empty() {
            self.scene3d_selected_feature_side
        } else {
            feature_side_from_str(side)
        };
        let selected_part = self.scene3d_selected_feature_part;
        self.mutate_active_scene3d_params_live(true, |p| {
            let before = p.facial_features;
            if trimmed == "all" {
                p.facial_features.reset_all();
            } else {
                let p_enum = if trimmed.is_empty() {
                    selected_part
                } else {
                    feature_part_from_str(&trimmed)
                };
                p.facial_features.reset_part(p_enum, s_enum);
            }
            Ok(p.facial_features != before)
        })
    }

    pub fn scene3d_set_head_scale_xyz(
        &mut self,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), String> {
        let target = [
            if sx.is_finite() {
                sx.clamp(0.4, 2.2) as f32
            } else {
                1.0
            },
            if sy.is_finite() {
                sy.clamp(0.4, 2.2) as f32
            } else {
                1.0
            },
            if sz.is_finite() {
                sz.clamp(0.4, 2.2) as f32
            } else {
                1.0
            },
        ];
        self.mutate_active_scene3d_params_live(commit, |p| {
            if p.facial_features.head.scale_xyz == target {
                Ok(false)
            } else {
                p.facial_features.head.scale_xyz = target;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_head_direction(
        &mut self,
        tilt: f64,
        angle: f64,
        side_tilt: f64,
        commit: bool,
    ) -> Result<(), String> {
        let t = if tilt.is_finite() {
            tilt.clamp(-45.0, 45.0) as f32
        } else {
            0.0
        };
        let a = if angle.is_finite() {
            angle.clamp(-70.0, 70.0) as f32
        } else {
            0.0
        };
        let s = if side_tilt.is_finite() {
            side_tilt.clamp(-40.0, 40.0) as f32
        } else {
            0.0
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            let d = &mut p.facial_features.direction;
            if (d.tilt_deg - t).abs() <= 1e-4
                && (d.angle_deg - a).abs() <= 1e-4
                && (d.side_tilt_deg - s).abs() <= 1e-4
            {
                Ok(false)
            } else {
                d.tilt_deg = t;
                d.angle_deg = a;
                d.side_tilt_deg = s;
                Ok(true)
            }
        })
    }

    // ========================================================================
    // V2: 着色器名称、漫画透视、双光源、自阴影、PBR 材质与参考线细分
    // ========================================================================

    pub fn scene3d_set_shading_mode_name(&mut self, mode: &str) -> Result<(), String> {
        let target =
            shading_mode_from_name(mode).ok_or_else(|| format!("未知的 3D 着色模式: {mode}"))?;
        self.mutate_active_scene3d_params_live(true, |p| {
            if p.shading_mode == target {
                Ok(false)
            } else {
                p.shading_mode = target;
                Ok(true)
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
        commit: bool,
    ) -> Result<(), String> {
        let nt = if notan_threshold.is_finite() {
            Some(notan_threshold.clamp(0.05, 0.95) as f32)
        } else {
            None
        };
        let lw = if line_width.is_finite() {
            Some(line_width.clamp(0.5, 4.0) as f32)
        } else {
            None
        };
        let lt = if line_threshold_deg.is_finite() {
            Some(line_threshold_deg.clamp(2.0, 45.0) as f32)
        } else {
            None
        };
        let ts = toon_steps.clamp(2, 3) as u8;
        self.mutate_active_scene3d_params_live(commit, |p| {
            let next_nt = nt.unwrap_or(p.notan_threshold);
            let next_lw = lw.unwrap_or(p.line_width);
            let next_lt = lt.unwrap_or(p.line_threshold_deg);
            if (p.notan_threshold - next_nt).abs() <= 1e-4
                && (p.line_width - next_lw).abs() <= 1e-4
                && (p.line_threshold_deg - next_lt).abs() <= 1e-4
                && p.line_shade == line_shade
                && p.toon_steps == ts
            {
                Ok(false)
            } else {
                p.notan_threshold = next_nt;
                p.line_width = next_lw;
                p.line_threshold_deg = next_lt;
                p.line_shade = line_shade;
                p.toon_steps = ts;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_manga_perspective(
        &mut self,
        strength: f64,
        commit: bool,
    ) -> Result<(), String> {
        let s = if strength.is_finite() {
            strength.clamp(0.0, 1.0) as f32
        } else {
            return Ok(());
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            if (p.camera.manga_perspective - s).abs() <= 1e-4 {
                Ok(false)
            } else {
                p.camera.manga_perspective = s;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_key_light(
        &mut self,
        enabled: bool,
        color_hex: &str,
        intensity: f64,
        commit: bool,
    ) -> Result<(), String> {
        let color = hex_to_rgb_f32(color_hex);
        let inten = if intensity.is_finite() {
            intensity.clamp(0.0, 4.0) as f32
        } else {
            1.0
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            let new_color = color.unwrap_or(p.key_light_color);
            if p.key_light_enabled == enabled
                && p.key_light_color == new_color
                && (p.key_light_intensity - inten).abs() <= 1e-4
            {
                Ok(false)
            } else {
                p.key_light_enabled = enabled;
                p.key_light_color = new_color;
                p.key_light_intensity = inten;
                Ok(true)
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_fill_light(
        &mut self,
        enabled: bool,
        azimuth_deg: f64,
        elevation_deg: f64,
        color_hex: &str,
        intensity: f64,
        commit: bool,
    ) -> Result<(), String> {
        let az = if azimuth_deg.is_finite() {
            azimuth_deg.clamp(-360.0, 360.0) as f32
        } else {
            -55.0
        };
        let el = if elevation_deg.is_finite() {
            elevation_deg.clamp(-89.0, 89.0) as f32
        } else {
            12.0
        };
        let color = hex_to_rgb_f32(color_hex);
        let inten = if intensity.is_finite() {
            intensity.clamp(0.0, 4.0) as f32
        } else {
            0.45
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            let new_color = color.unwrap_or(p.fill_light_color);
            if p.fill_light_enabled == enabled
                && (p.fill_light_azimuth_deg - az).abs() <= 1e-4
                && (p.fill_light_elevation_deg - el).abs() <= 1e-4
                && p.fill_light_color == new_color
                && (p.fill_light_intensity - inten).abs() <= 1e-4
            {
                Ok(false)
            } else {
                p.fill_light_enabled = enabled;
                p.fill_light_azimuth_deg = az;
                p.fill_light_elevation_deg = el;
                p.fill_light_color = new_color;
                p.fill_light_intensity = inten;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_shadows(
        &mut self,
        enabled: bool,
        softness: f64,
        strength: f64,
        commit: bool,
    ) -> Result<(), String> {
        let soft = if softness.is_finite() {
            softness.clamp(0.0, 3.0) as f32
        } else {
            1.0
        };
        let strn = if strength.is_finite() {
            strength.clamp(0.0, 1.0) as f32
        } else {
            0.65
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            if p.cast_shadows == enabled
                && (p.shadow_softness - soft).abs() <= 1e-4
                && (p.shadow_strength - strn).abs() <= 1e-4
            {
                Ok(false)
            } else {
                p.cast_shadows = enabled;
                p.shadow_softness = soft;
                p.shadow_strength = strn;
                Ok(true)
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_material(
        &mut self,
        base_color_hex: &str,
        opacity: f64,
        roughness: f64,
        metallic: f64,
        glow_color_hex: &str,
        glow_strength: f64,
        ao_strength: f64,
        normal_strength: f64,
        commit: bool,
    ) -> Result<(), String> {
        let base_c = hex_to_rgb_f32(base_color_hex);
        let glow_c = hex_to_rgb_f32(glow_color_hex);
        self.mutate_active_scene3d_params_live(commit, |p| {
            let mut m = p.material;
            if let Some(bc) = base_c {
                m.base_color = bc;
            }
            if opacity.is_finite() {
                m.opacity = opacity.clamp(0.0, 1.0) as f32;
            }
            if roughness.is_finite() {
                m.roughness = roughness.clamp(0.04, 1.0) as f32;
            }
            if metallic.is_finite() {
                m.metallic = metallic.clamp(0.0, 1.0) as f32;
            }
            if let Some(gc) = glow_c {
                m.glow_color = gc;
            }
            if glow_strength.is_finite() {
                m.glow_strength = glow_strength.clamp(0.0, 4.0) as f32;
            }
            if ao_strength.is_finite() {
                m.ao_strength = ao_strength.clamp(0.0, 2.0) as f32;
            }
            if normal_strength.is_finite() {
                m.normal_strength = normal_strength.clamp(0.0, 2.0) as f32;
            }
            if p.material == m {
                Ok(false)
            } else {
                p.material = m;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_guide_options(
        &mut self,
        show_center_line: bool,
        show_plane_break: bool,
        show_neck_planes: bool,
    ) -> Result<(), String> {
        self.mutate_active_scene3d_params_live(true, |p| {
            if p.guide_show_center_line == show_center_line
                && p.guide_show_plane_break == show_plane_break
                && p.guide_show_neck_planes == show_neck_planes
            {
                Ok(false)
            } else {
                p.guide_show_center_line = show_center_line;
                p.guide_show_plane_break = show_plane_break;
                p.guide_show_neck_planes = show_neck_planes;
                Ok(true)
            }
        })
    }

    // ========================================================================
    // V2: 角色模板库（保存 / 列表 / 加载+锁定底绘 / 删除）
    // ========================================================================

    pub fn scene3d_templates_dir(&self) -> PathBuf {
        self.user_data_dir.join("scene3d_templates")
    }

    pub fn scene3d_list_templates(&mut self) -> Vec<Scene3dTemplateSummary> {
        let dir = self.scene3d_templates_dir();
        let list = scan_scene3d_templates(&dir);
        self.scene3d_templates = list.clone();
        list
    }

    pub fn scene3d_save_template(&mut self, name: &str) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let (record, base_paint_rgba, pw, ph, thumb_png, emb_glb, emb_meta, emb_atts) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let tpl_id = generate_scene3d_template_id();
            let tpl_name = if name.trim().is_empty() {
                format!("{} 模板", s3d.asset_display_name)
            } else {
                name.trim().to_string()
            };
            let created_at_micros = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_micros() as u64)
                .unwrap_or(0);

            // 合成 256×256 缩略图
            let thumb_argb = if let Some([cur, _, _, _]) = s3d
                .render_quad_view_buffers(SCENE3D_TEMPLATE_THUMB_SIZE, SCENE3D_TEMPLATE_THUMB_SIZE)
            {
                cur
            } else {
                vec![0u32; (SCENE3D_TEMPLATE_THUMB_SIZE * SCENE3D_TEMPLATE_THUMB_SIZE) as usize]
            };
            let thumb_rgba = argb_slice_to_rgba_vec(&thumb_argb);
            let thumb_png = misa_rin_formats::export::encode_png_rgba(
                &thumb_rgba,
                SCENE3D_TEMPLATE_THUMB_SIZE,
                SCENE3D_TEMPLATE_THUMB_SIZE,
            )
            .map_err(|e| format!("模板缩略图编码失败: {e}"))?;

            let base_paint_rgba = argb_slice_to_rgba_vec(&s3d.composited_paint);

            let (attachments_json, emb_atts): (Option<String>, Vec<(String, Vec<u8>)>) =
                if s3d.extra_nodes.is_empty()
                    && !s3d.show_parent_figure_head
                    && s3d.head_attach_transform.is_identity()
                {
                    (None, Vec::new())
                } else {
                    let manifest = Scene3dAttachmentsManifest {
                        show_parent_figure_head: s3d.show_parent_figure_head,
                        head_attach_transform: s3d.head_attach_transform,
                        nodes: s3d.extra_nodes.iter().map(|n| n.record.clone()).collect(),
                    };
                    let embs = s3d
                        .extra_nodes
                        .iter()
                        .filter_map(|n| {
                            n.embedded_glb
                                .as_ref()
                                .map(|b| (n.record.id.clone(), (**b).clone()))
                        })
                        .collect();
                    (serde_json::to_string(&manifest).ok(), embs)
                };

            let record = Scene3dTemplateRecord {
                id: tpl_id,
                name: tpl_name,
                created_at_micros,
                asset_id: s3d.asset_id.clone(),
                plugin_id: s3d.plugin_id.clone(),
                asset_rel_path: s3d.asset_rel_path.clone(),
                asset_sha256: s3d.asset_sha256.clone(),
                asset_display_name: s3d.asset_display_name.clone(),
                has_embedded_glb: s3d.embedded_glb.is_some(),
                has_embedded_meta: s3d.embedded_meta_json.is_some(),
                paint_width: s3d.paint_width,
                paint_height: s3d.paint_height,
                params: s3d.params.clone(),
                attachments_json,
            };
            (
                record,
                base_paint_rgba,
                s3d.paint_width,
                s3d.paint_height,
                thumb_png,
                s3d.embedded_glb.clone(),
                s3d.embedded_meta_json.clone(),
                emb_atts,
            )
        };

        let tpl_dir = self.scene3d_templates_dir().join(&record.id);
        std::fs::create_dir_all(&tpl_dir).map_err(|e| format!("创建模板目录失败: {e}"))?;
        let base_png = misa_rin_formats::export::encode_png_rgba(&base_paint_rgba, pw, ph)
            .map_err(|e| format!("模板底绘编码失败: {e}"))?;
        std::fs::write(tpl_dir.join("base_paint.png"), &base_png)
            .map_err(|e| format!("写入模板底绘失败: {e}"))?;
        std::fs::write(tpl_dir.join("thumb.png"), &thumb_png)
            .map_err(|e| format!("写入模板缩略图失败: {e}"))?;
        if let Some(glb) = emb_glb {
            std::fs::write(tpl_dir.join("model.glb"), glb.as_slice())
                .map_err(|e| format!("写入模板内嵌 GLB 失败: {e}"))?;
        }
        if let Some(meta) = emb_meta {
            std::fs::write(tpl_dir.join("meta.json"), meta.as_slice())
                .map_err(|e| format!("写入模板元数据失败: {e}"))?;
        }
        for (nid, bytes) in emb_atts {
            let safe_nid: String = nid
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            std::fs::write(tpl_dir.join(format!("att_{safe_nid}.glb")), &bytes)
                .map_err(|e| format!("写入模板附件 GLB 失败: {e}"))?;
        }
        let meta_str = serde_json::to_string_pretty(&record)
            .map_err(|e| format!("序列化模板清单失败: {e}"))?;
        std::fs::write(tpl_dir.join("template.json"), meta_str)
            .map_err(|e| format!("写入 template.json 失败: {e}"))?;

        let saved_id = record.id.clone();
        let saved_name = record.name.clone();
        self.scene3d_list_templates();
        self.status_notice = format!("已保存 3D 角色模板: {saved_name}");
        Ok(saved_id)
    }

    pub fn scene3d_load_template(
        &mut self,
        template_id: &str,
        insert_as_new_layer: bool,
    ) -> Result<String, String> {
        let tid = template_id.trim();
        if tid.is_empty() || tid.contains('/') || tid.contains('\\') || tid.contains("..") {
            return Err("无效的模板 ID".to_string());
        }
        let tpl_dir = self.scene3d_templates_dir().join(tid);
        let raw_json = std::fs::read_to_string(tpl_dir.join("template.json"))
            .map_err(|e| format!("未找到角色模板「{tid}」: {e}"))?;
        let rec: Scene3dTemplateRecord =
            serde_json::from_str(&raw_json).map_err(|e| format!("解析角色模板失败: {e}"))?;

        let pw = rec.paint_width.clamp(64, 4096);
        let ph = rec.paint_height.clamp(64, 4096);
        let base_argb = if let Ok(png_bytes) = std::fs::read(tpl_dir.join("base_paint.png")) {
            let decoded = misa_rin_formats::export::decode_bitmap_image(&png_bytes)
                .map_err(|e| format!("解码模板底绘失败: {e}"))?;
            let rgba = if decoded.width == pw && decoded.height == ph {
                decoded.rgba
            } else {
                misa_rin_formats::export::resize_rgba(
                    &decoded.rgba,
                    decoded.width,
                    decoded.height,
                    pw,
                    ph,
                    misa_rin_formats::export::ResampleFilter::Bilinear,
                )
                .map_err(|e| format!("缩放模板底绘失败: {e}"))?
            };
            rgba_slice_to_argb_vec(&rgba, (pw as usize) * (ph as usize))
        } else {
            vec![0u32; (pw as usize) * (ph as usize)]
        };

        let emb_glb = if rec.has_embedded_glb {
            std::fs::read(tpl_dir.join("model.glb")).ok().map(Arc::new)
        } else {
            None
        };
        let emb_meta = if rec.has_embedded_meta {
            std::fs::read(tpl_dir.join("meta.json")).ok().map(Arc::new)
        } else {
            None
        };

        let manifest: Scene3dAttachmentsManifest = rec
            .attachments_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let extra_nodes: Vec<Scene3dSceneNodeRuntime> = manifest
            .nodes
            .into_iter()
            .map(|nrec| {
                let safe_nid: String = nrec
                    .id
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                let glb = if nrec.has_embedded_glb {
                    std::fs::read(tpl_dir.join(format!("att_{safe_nid}.glb")))
                        .ok()
                        .map(Arc::new)
                } else {
                    None
                };
                Scene3dSceneNodeRuntime {
                    record: nrec,
                    embedded_glb: glb,
                    embedded_meta_json: None,
                    asset: None,
                }
            })
            .collect();

        // 构造「锁定底绘子层 + 上方可绘细节子层」工作流
        let base_sub = Scene3dPaintSublayer::new_locked_base(
            generate_scene3d_sublayer_id(),
            "底绘（锁定）",
            pw,
            ph,
            Arc::new(base_argb),
        );
        let top_sub =
            Scene3dPaintSublayer::new_empty(generate_scene3d_sublayer_id(), "眼神/细节层", pw, ph);
        let active_paint_layer_id = top_sub.id.clone();
        let paint_layers = vec![base_sub, top_sub];

        let mut composited = Vec::new();
        composite_paint_sublayers(&paint_layers, pw, ph, None, &mut composited);
        let paint_has_pixels = composited.iter().any(|&p| (p >> 24) != 0);

        let mut new_state = Scene3dLayerState {
            asset_id: rec.asset_id.clone(),
            plugin_id: rec.plugin_id.clone(),
            asset_rel_path: rec.asset_rel_path.clone(),
            asset_sha256: rec.asset_sha256.clone(),
            asset_display_name: rec.asset_display_name.clone(),
            embedded_glb: emb_glb,
            embedded_meta_json: emb_meta,
            asset: None,
            missing_asset: true,
            params: rec.params.clone(),
            paint_width: pw,
            paint_height: ph,
            paint_layers,
            active_paint_layer_id,
            composited_paint: Arc::new(composited),
            paint_has_pixels,
            gbuffer: None,
            last_rendered_bbox: None,
            depth_scratch: Vec::new(),
            active_proxy: None,
            extra_nodes,
            show_parent_figure_head: manifest.show_parent_figure_head,
            head_attach_transform: manifest.head_attach_transform,
        };
        let plugins = &self.plugins;
        new_state.try_resolve_asset(&mut |pid, rel| plugins.read_plugin_asset_bytes(pid, rel));

        let history_limit = self.prefs.history_limit as usize;
        let can_apply_in_place = !insert_as_new_layer
            && self
                .active_doc()
                .selected_layer()
                .is_some_and(|l| l.scene_3d.is_some() && !l.locked);

        let result_layer_id = if can_apply_in_place {
            let layer_id = self.active_doc().selected_layer_id.clone();
            let doc = self.active_doc_mut();
            doc.push_undo(history_limit);
            if let Some(idx) = doc.layer_index(&layer_id) {
                doc.layers[idx].scene_3d = Some(Box::new(new_state));
            }
            doc.rerender_3d_layer_full(&layer_id, true);
            layer_id
        } else {
            self.active_doc_mut()
                .insert_3d_layer(rec.name.clone(), new_state, history_limit)
        };

        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = format!("已加载 3D 角色模板: {}（底绘已锁定）", rec.name);
        Ok(result_layer_id)
    }

    pub fn scene3d_delete_template(&mut self, template_id: &str) -> Result<(), String> {
        let tid = template_id.trim();
        if tid.is_empty() || tid.contains('/') || tid.contains('\\') || tid.contains("..") {
            return Err("无效的模板 ID".to_string());
        }
        let tpl_dir = self.scene3d_templates_dir().join(tid);
        if tpl_dir.exists() {
            std::fs::remove_dir_all(&tpl_dir).map_err(|e| format!("删除角色模板失败: {e}"))?;
        }
        self.scene3d_list_templates();
        self.status_notice = "已删除 3D 角色模板".to_string();
        Ok(())
    }

    // ========================================================================
    // V2: 四视图面板（All Sides View）
    // ========================================================================

    pub fn scene3d_set_quad_view_open(&mut self, open: bool) -> Result<(), String> {
        self.scene3d_quad_view_open = open;
        if open {
            let _ = self.scene3d_refresh_quad_view();
        }
        Ok(())
    }

    pub fn maybe_refresh_scene3d_quad_view(&mut self) {
        if self.scene3d_quad_view_open {
            let _ = self.scene3d_refresh_quad_view();
        }
    }

    pub fn scene3d_refresh_quad_view(&mut self) -> Result<(), String> {
        let buffers = {
            let Some(layer) = self.active_doc().selected_layer() else {
                return Err("当前没有选中图层".to_string());
            };
            let Some(s3d) = layer.scene_3d.as_deref() else {
                return Err("当前选中图层不是 3D 图层".to_string());
            };
            if s3d.missing_asset || s3d.asset.is_none() {
                return Err("当前 3D 图层资产缺失".to_string());
            }
            s3d.render_quad_view_buffers(SCENE3D_QUAD_VIEW_PANE_SIZE, SCENE3D_QUAD_VIEW_PANE_SIZE)
                .ok_or("四视图渲染失败")?
        };
        let slots = [
            "scene3d/quad/current",
            "scene3d/quad/front",
            "scene3d/quad/side",
            "scene3d/quad/top",
        ];
        let mut urls = [
            crate::mem_images::blank_placeholder(),
            crate::mem_images::blank_placeholder(),
            crate::mem_images::blank_placeholder(),
            crate::mem_images::blank_placeholder(),
        ];
        for (i, buf) in buffers.iter().enumerate() {
            let rgba = argb_slice_to_rgba_vec(buf);
            let png = misa_rin_formats::export::encode_png_rgba(
                &rgba,
                SCENE3D_QUAD_VIEW_PANE_SIZE,
                SCENE3D_QUAD_VIEW_PANE_SIZE,
            )
            .map_err(|e| format!("四视图 PNG 编码失败: {e}"))?;
            urls[i] = crate::mem_images::put_png(slots[i], png);
        }
        self.scene3d_quad_view_urls = urls;
        self.scene3d_quad_view_version = self.scene3d_quad_view_version.saturating_add(1);
        Ok(())
    }

    pub fn scene3d_quad_view_orbit(&mut self, pane: &str, dx: f64, dy: f64) -> Result<(), String> {
        if !dx.is_finite() || !dy.is_finite() {
            return Ok(());
        }
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let pane_key = pane.trim().to_ascii_lowercase();

        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let prev_cam = s3d.params.camera;
            let (dyaw, dpitch, droll) = match pane_key.as_str() {
                "top" => (-(dx as f32) * 0.45, -(dy as f32) * 0.25, 0.0),
                "side" => (-(dx as f32) * 0.35, -(dy as f32) * 0.40, 0.0),
                _ => (-(dx as f32) * 0.35, -(dy as f32) * 0.35, 0.0),
            };
            let mut yaw = s3d.params.camera.yaw_deg + dyaw;
            while yaw > 180.0 {
                yaw -= 360.0;
            }
            while yaw < -180.0 {
                yaw += 360.0;
            }
            s3d.params.camera.yaw_deg = yaw;
            s3d.params.camera.pitch_deg = (s3d.params.camera.pitch_deg + dpitch).clamp(-84.0, 84.0);
            s3d.params.camera.roll_deg += droll;
            (before, s3d.params.camera != prev_cam)
        };

        if changed {
            self.active_doc_mut()
                .rerender_3d_layer_full(&layer_id, true);
            self.active_doc_mut()
                .push_scene3d_meta_undo(layer_id, before, history_limit);
            self.schedule_thumbnail_refresh();
            let _ = self.scene3d_refresh_quad_view();
        }
        Ok(())
    }

    // ========================================================================
    // V2: 画布 3D Gizmo 模式切换
    // ========================================================================

    pub fn scene3d_set_gizmo_mode(&mut self, mode: &str) {
        self.scene3d_gizmo_mode = gizmo_mode_from_str(mode);
        self.scene3d_gizmo_drag = None;
        self.scene3d_gizmo_active_axis = None;
        self.active_doc_mut().mark_overlay_changed();
    }

    // ========================================================================
    // V2: 多节点 3D 场景图与全身人偶父子绑定
    // ========================================================================

    pub fn scene3d_attach_body_figure(
        &mut self,
        hide_figure_head: bool,
        custom_glb_path: &str,
    ) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        let (glb_bytes, meta_bytes, plugin_id, asset_rel_path, display_name, embed_glb) =
            if !custom_glb_path.trim().is_empty() {
                let bytes =
                    crate::file_io::read_bytes(custom_glb_path.trim()).map_err(|e| e.message)?;
                let fname = crate::file_io::display_name(custom_glb_path.trim());
                let stem = Path::new(&fname)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("全身人偶")
                    .to_string();
                (bytes, None, None, None, stem, true)
            } else {
                let glb_candidates = [
                    "anime_female_6head.glb",
                    "models/anime_female_6head.glb",
                    "assets/anime_female_6head.glb",
                ];
                let meta_candidates = [
                    "anime_female_6head_meta.json",
                    "models/anime_female_6head_meta.json",
                    "assets/anime_female_6head_meta.json",
                ];
                let mut found: Option<(Vec<u8>, String)> = None;
                for rel in &glb_candidates {
                    if let Some(b) = self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel) {
                        found = Some((b, (*rel).to_string()));
                        break;
                    }
                }
                let Some((bytes, matched_rel)) = found else {
                    return Err(
                        "未找到已安装的 anime-pose-3d 全身人偶资产（anime_female_6head.glb），请先安装插件或提供自定义 GLB 路径".to_string(),
                    );
                };
                let meta = meta_candidates
                    .iter()
                    .find_map(|rel| self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel));
                (
                    bytes,
                    meta,
                    Some("anime-pose-3d".to_string()),
                    Some(matched_rel),
                    "二次元全身人偶".to_string(),
                    false,
                )
            };

        let sha = compute_sha256_hex(&glb_bytes);
        let cache_key = if let Some(ref rel) = asset_rel_path {
            format!("body_figure:anime-pose-3d:{rel}:{sha}")
        } else {
            format!("body_figure:local:{sha}")
        };
        let body_asset =
            load_or_cache_scene3d_asset(&cache_key, &glb_bytes, meta_bytes.as_deref(), None, None)?;

        let node_id = generate_scene3d_node_id("body");
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();

            // 移除已有全身人偶父节点（单父替换）
            s3d.extra_nodes
                .retain(|n| n.record.kind != Scene3dNodeKind::BodyFigure);

            // 根据人偶头围半径与独立人头半径自动计算合理挂接比例
            let head_scale = if let Some(head_asset) = s3d.asset.as_ref() {
                let br = body_asset.head_info.radius.max(0.05);
                let hr = head_asset.head_info.radius.max(0.05);
                (br / hr).clamp(0.12, 1.5)
            } else {
                0.35
            };
            s3d.head_attach_transform = Scene3dNodeTransform {
                translation: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [head_scale, head_scale, head_scale],
            };
            s3d.show_parent_figure_head = !hide_figure_head;

            let runtime = Scene3dSceneNodeRuntime {
                record: Scene3dSceneNodeRecord {
                    id: node_id.clone(),
                    name: display_name,
                    kind: Scene3dNodeKind::BodyFigure,
                    parent_id: None,
                    attach_anchor: Scene3dAttachAnchor::Root,
                    visible: true,
                    transform: Scene3dNodeTransform::default(),
                    plugin_id,
                    asset_rel_path,
                    asset_sha256: Some(sha),
                    has_embedded_glb: embed_glb,
                    body_pose_json: None,
                },
                embedded_glb: if embed_glb {
                    Some(Arc::new(glb_bytes))
                } else {
                    None
                },
                embedded_meta_json: meta_bytes.map(Arc::new),
                asset: Some(body_asset),
            };
            s3d.extra_nodes.insert(0, runtime);
            before
        };

        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = "已将 3D 人头挂接到全身人偶".to_string();
        Ok(node_id)
    }

    /// 将当前二次元人偶工作台的全身姿势与体型形变同步应用到活动 3D 图层的 `BodyFigure` 节点。
    /// 若活动 3D 图层尚未绑定全身人偶，则自动绑定 `anime-pose-3d` 默认全身人偶并应用当前姿势。
    pub fn anime_pose_apply_to_scene3d(&mut self) -> Result<(), String> {
        self.ensure_anime_pose_model();
        let pose_asset = self
            .anime_pose_host
            .asset()
            .ok_or_else(|| "未加载二次元人偶模型，请先安装 anime-pose-3d 插件".to_string())?;
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        let glb_candidates = [
            "anime_female_6head.glb",
            "models/anime_female_6head.glb",
            "assets/anime_female_6head.glb",
        ];
        let meta_candidates = [
            "anime_female_6head_meta.json",
            "models/anime_female_6head_meta.json",
            "assets/anime_female_6head_meta.json",
        ];
        let mut found: Option<(Vec<u8>, String)> = None;
        for rel in &glb_candidates {
            if let Some(b) = self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel) {
                found = Some((b, (*rel).to_string()));
                break;
            }
        }
        let Some((glb_bytes, matched_rel)) = found else {
            return Err(
                "未找到已安装的 anime-pose-3d 全身人偶资产（anime_female_6head.glb）".to_string(),
            );
        };
        let meta_bytes = meta_candidates
            .iter()
            .find_map(|rel| self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel));

        let sha = compute_sha256_hex(&glb_bytes);
        let cache_key = format!("body_figure:anime-pose-3d:{matched_rel}:{sha}");
        let base_body_asset =
            load_or_cache_scene3d_asset(&cache_key, &glb_bytes, meta_bytes.as_deref(), None, None)?;

        let mut current_pose = self.anime_pose_host.current_pose.clone();
        current_pose.clamp_all();
        let body_shape = crate::anime_pose_host::body_shape_from_state(&self.anime_pose_state);
        let posed_asset = Arc::new(pose_asset.pose_scene3d_body_asset(
            &base_body_asset,
            &current_pose,
            &body_shape,
        ));
        let body_pose_json = serde_json::to_string(&Scene3dBodyPosePayload {
            pose: current_pose,
            body_shape,
        })
        .ok();

        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();

            if let Some(existing) = s3d
                .extra_nodes
                .iter_mut()
                .find(|n| n.record.kind == Scene3dNodeKind::BodyFigure)
            {
                existing.record.plugin_id = Some("anime-pose-3d".to_string());
                existing.record.asset_rel_path = Some(matched_rel);
                existing.record.asset_sha256 = Some(sha);
                existing.record.has_embedded_glb = false;
                existing.record.body_pose_json = body_pose_json;
                existing.embedded_glb = None;
                existing.embedded_meta_json = meta_bytes.map(Arc::new);
                existing.asset = Some(posed_asset);
            } else {
                let head_scale = if let Some(head_asset) = s3d.asset.as_ref() {
                    let br = base_body_asset.head_info.radius.max(0.05);
                    let hr = head_asset.head_info.radius.max(0.05);
                    (br / hr).clamp(0.12, 1.5)
                } else {
                    0.35
                };
                s3d.head_attach_transform = Scene3dNodeTransform {
                    translation: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [head_scale, head_scale, head_scale],
                };
                s3d.show_parent_figure_head = false;
                let node_id = generate_scene3d_node_id("body");
                let runtime = Scene3dSceneNodeRuntime {
                    record: Scene3dSceneNodeRecord {
                        id: node_id,
                        name: "二次元全身人偶".to_string(),
                        kind: Scene3dNodeKind::BodyFigure,
                        parent_id: None,
                        attach_anchor: Scene3dAttachAnchor::Root,
                        visible: true,
                        transform: Scene3dNodeTransform::default(),
                        plugin_id: Some("anime-pose-3d".to_string()),
                        asset_rel_path: Some(matched_rel),
                        asset_sha256: Some(sha),
                        has_embedded_glb: false,
                        body_pose_json,
                    },
                    embedded_glb: None,
                    embedded_meta_json: meta_bytes.map(Arc::new),
                    asset: Some(posed_asset),
                };
                s3d.extra_nodes.insert(0, runtime);
            }
            before
        };

        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = "已将人偶工作台姿势同步到 3D 图层".to_string();
        Ok(())
    }

    pub fn scene3d_detach_body_figure(&mut self) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, removed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let prev_len = s3d.extra_nodes.len();
            s3d.extra_nodes
                .retain(|n| n.record.kind != Scene3dNodeKind::BodyFigure);
            let removed = s3d.extra_nodes.len() != prev_len;
            if removed {
                s3d.head_attach_transform = Scene3dNodeTransform::default();
                s3d.show_parent_figure_head = false;
            }
            (before, removed)
        };
        if !removed {
            return Ok(());
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = "已解除全身人偶父子绑定".to_string();
        Ok(())
    }

    pub fn scene3d_set_show_parent_figure_head(&mut self, show: bool) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            if s3d.show_parent_figure_head == show {
                (before, false)
            } else {
                s3d.show_parent_figure_head = show;
                (before, true)
            }
        };
        if !changed {
            return Ok(());
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    pub fn scene3d_add_attachment_glb(
        &mut self,
        path: &str,
        name: &str,
        anchor: &str,
    ) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let bytes = crate::file_io::read_bytes(path.trim()).map_err(|e| e.message)?;
        let sha = compute_sha256_hex(&bytes);
        let cache_key = format!("att_local:{sha}");
        let att_asset = load_or_cache_scene3d_asset(&cache_key, &bytes, None, None, None)?;

        let display_name = if !name.trim().is_empty() {
            name.trim().to_string()
        } else {
            let fname = crate::file_io::display_name(path.trim());
            Path::new(&fname)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("3D 配件")
                .to_string()
        };
        let attach_anchor = if anchor.trim().is_empty() {
            Scene3dAttachAnchor::Head
        } else {
            attach_anchor_from_str(anchor)
        };
        let node_id = generate_scene3d_node_id("att");

        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let runtime = Scene3dSceneNodeRuntime {
                record: Scene3dSceneNodeRecord {
                    id: node_id.clone(),
                    name: display_name.clone(),
                    kind: Scene3dNodeKind::Attachment,
                    parent_id: Some("primary_head".to_string()),
                    attach_anchor,
                    visible: true,
                    transform: Scene3dNodeTransform {
                        translation: [0.0, 0.0, 0.0],
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: [0.35, 0.35, 0.35],
                    },
                    plugin_id: None,
                    asset_rel_path: None,
                    asset_sha256: Some(sha),
                    has_embedded_glb: true,
                    body_pose_json: None,
                },
                embedded_glb: Some(Arc::new(bytes)),
                embedded_meta_json: None,
                asset: Some(att_asset),
            };
            s3d.extra_nodes.push(runtime);
            before
        };

        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = format!("已挂接 3D 配件: {display_name}");
        Ok(node_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_update_attachment_transform(
        &mut self,
        node_id: &str,
        tx: f64,
        ty: f64,
        tz: f64,
        rx: f64,
        ry: f64,
        rz: f64,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let next = Scene3dNodeTransform {
            translation: [
                if tx.is_finite() { tx as f32 } else { 0.0 },
                if ty.is_finite() { ty as f32 } else { 0.0 },
                if tz.is_finite() { tz as f32 } else { 0.0 },
            ],
            rotation_deg: [
                if rx.is_finite() { rx as f32 } else { 0.0 },
                if ry.is_finite() { ry as f32 } else { 0.0 },
                if rz.is_finite() { rz as f32 } else { 0.0 },
            ],
            scale: [
                if sx.is_finite() {
                    sx.clamp(0.01, 20.0) as f32
                } else {
                    1.0
                },
                if sy.is_finite() {
                    sy.clamp(0.01, 20.0) as f32
                } else {
                    1.0
                },
                if sz.is_finite() {
                    sz.clamp(0.01, 20.0) as f32
                } else {
                    1.0
                },
            ],
        };

        if !commit {
            let need_capture = self
                .scene3d_preview_initial_meta
                .as_ref()
                .is_none_or(|(id, _)| id != &layer_id);
            if need_capture {
                if let Some(meta) = self
                    .active_doc()
                    .layer_index(&layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .map(|s| s.meta_snapshot())
                {
                    self.scene3d_preview_initial_meta = Some((layer_id.clone(), meta));
                }
            }
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            if node_id == "primary_head" {
                s3d.head_attach_transform = next;
            } else if let Some(n) = s3d.extra_nodes.iter_mut().find(|n| n.record.id == node_id) {
                n.record.transform = next;
            } else {
                return Err(format!("未找到场景图节点: {node_id}"));
            }
            self.active_doc_mut()
                .rerender_3d_layer_interactive(&layer_id, false);
            return Ok(());
        }

        let before = self
            .scene3d_preview_initial_meta
            .take()
            .filter(|(id, _)| id == &layer_id)
            .map(|(_, m)| m)
            .or_else(|| {
                self.active_doc()
                    .layer_index(&layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .map(|s| s.meta_snapshot())
            })
            .ok_or("未找到 3D 图层")?;

        {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            if node_id == "primary_head" {
                s3d.head_attach_transform = next;
            } else if let Some(n) = s3d.extra_nodes.iter_mut().find(|n| n.record.id == node_id) {
                n.record.transform = next;
            } else {
                return Err(format!("未找到场景图节点: {node_id}"));
            }
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    pub fn scene3d_set_attachment_visible(
        &mut self,
        node_id: &str,
        visible: bool,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let node = s3d
                .extra_nodes
                .iter_mut()
                .find(|n| n.record.id == node_id)
                .ok_or_else(|| format!("未找到场景图节点: {node_id}"))?;
            if node.record.visible == visible {
                (before, false)
            } else {
                node.record.visible = visible;
                (before, true)
            }
        };
        if !changed {
            return Ok(());
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    pub fn scene3d_remove_attachment(&mut self, node_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, removed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let prev = s3d.extra_nodes.len();
            s3d.extra_nodes.retain(|n| n.record.id != node_id);
            let removed = s3d.extra_nodes.len() != prev;
            if removed && !s3d.attached_to_body_figure() {
                s3d.head_attach_transform = Scene3dNodeTransform::default();
                s3d.show_parent_figure_head = false;
            }
            (before, removed)
        };
        if !removed {
            return Err(format!("未找到场景图节点: {node_id}"));
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    // ========================================================================
    // V2: 一键 G-Buffer LT 转换（线稿矢量层 + 漫画网点阴影层）
    // ========================================================================

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_convert_lt(
        &mut self,
        edge_threshold: f64,
        normal_threshold: f64,
        line_width: f64,
        extract_vector_lines: bool,
        extract_tone: bool,
        tone_levels: i64,
        tone_lpi: f64,
        tone_angle_deg: f64,
        tone_dot_style: &str,
    ) -> Result<(String, Option<String>), String> {
        self.flush_pending_scene3d_interactive_render();
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        // 1. 确保当前 3D 图层具备最新完整 G-Buffer
        let needs_gbuffer = self
            .active_doc()
            .layer_index(&layer_id)
            .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
            .is_some_and(|s| s.gbuffer.is_none());
        if needs_gbuffer {
            self.active_doc_mut()
                .rerender_3d_layer_full(&layer_id, false);
        }

        let (gb, params) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let gb = s3d.gbuffer.clone().ok_or("当前 3D 图层 G-Buffer 未就绪")?;
            (gb, s3d.params.clone())
        };

        let dot_style = match tone_dot_style.trim().to_ascii_lowercase().as_str() {
            "line" | "lines" => Scene3dToneDotStyle::Line,
            "cross" | "hatch" => Scene3dToneDotStyle::Cross,
            _ => Scene3dToneDotStyle::Circle,
        };
        let lt_params = Scene3dLtParams {
            edge_threshold: if edge_threshold.is_finite() {
                edge_threshold.clamp(0.05, 0.95) as f32
            } else {
                0.28
            },
            normal_threshold: if normal_threshold.is_finite() {
                normal_threshold.clamp(0.05, 1.95) as f32
            } else {
                0.35
            },
            line_width: if line_width.is_finite() {
                line_width.clamp(0.5, 8.0) as f32
            } else {
                1.5
            },
            extract_vector_lines,
            extract_tone,
            tone_levels: tone_levels.clamp(2, 6) as u8,
            tone_lpi: if tone_lpi.is_finite() {
                tone_lpi.clamp(15.0, 180.0) as f32
            } else {
                60.0
            },
            tone_angle_deg: if tone_angle_deg.is_finite() {
                tone_angle_deg as f32
            } else {
                45.0
            },
            tone_dot_style: dot_style,
            ..Scene3dLtParams::default()
        };

        let out = extract_scene3d_lt_layers(&gb, &params, &lt_params);
        let line_name = if extract_vector_lines {
            "3D 线稿（矢量）".to_string()
        } else {
            "3D 线稿".to_string()
        };
        let vec_strokes = if extract_vector_lines {
            Some(out.vector_polylines)
        } else {
            None
        };
        let tone_opt = if extract_tone {
            Some(("3D 网点阴影".to_string(), out.tone_argb_pixels))
        } else {
            None
        };

        let (line_id, tone_id) = self
            .active_doc_mut()
            .insert_scene3d_lt_layers_above(
                &layer_id,
                line_name,
                out.line_argb_pixels,
                vec_strokes,
                tone_opt,
                history_limit,
            )
            .ok_or("LT 转换写入图层失败")?;

        self.schedule_thumbnail_refresh();
        self.status_notice = if tone_id.is_some() {
            "已完成 3D LT 转换（已生成线稿与网点阴影图层）".to_string()
        } else {
            "已完成 3D LT 转换（已生成线稿图层）".to_string()
        };
        Ok((line_id, tone_id))
    }
}

/// 扫描 `<user_data_dir>/scene3d_templates/` 目录并构建协议层模板摘要列表（缩略图注册至 `mem_images`）。
pub fn scan_scene3d_templates(dir: &Path) -> Vec<Scene3dTemplateSummary> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut rows: Vec<(u64, Scene3dTemplateSummary)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(path.join("template.json")) else {
            continue;
        };
        let Ok(rec) = serde_json::from_str::<Scene3dTemplateRecord>(&raw) else {
            continue;
        };
        let thumb_file = path.join("thumb.png");
        let thumb_url = if let Ok(png) = std::fs::read(&thumb_file) {
            crate::mem_images::put_png(&format!("scene3d/tpl/{}", rec.id), png)
        } else {
            crate::mem_images::blank_placeholder()
        };
        rows.push((
            rec.created_at_micros,
            Scene3dTemplateSummary {
                id: rec.id,
                name: rec.name,
                asset_display_name: rec.asset_display_name,
                thumb_url,
                thumb_path: thumb_file.to_string_lossy().to_string(),
            },
        ));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.into_iter().map(|(_, s)| s).collect()
}

/// 将 3D 世界坐标点按 `Scene3dCamera` 严格匹配光栅化相机矩阵投影到画布像素坐标 `[x, y]`。
pub fn project_scene3d_world_point(
    camera: &Scene3dCamera,
    canvas_w: u32,
    canvas_h: u32,
    p: [f32; 3],
) -> Option<[f64; 2]> {
    let w = canvas_w.max(1) as f32;
    let h = canvas_h.max(1) as f32;
    let base_dist = camera.distance.clamp(0.35, 25.0);
    let base_fov_deg = camera.fov_deg.clamp(15.0, 85.0);
    let mp = camera.manga_perspective.clamp(0.0, 1.0);
    let (eff_fov_rad, eff_dist, z_stretch) = if mp <= 1e-5 {
        (base_fov_deg.to_radians(), base_dist, 1.0f32)
    } else {
        let eff_fov_deg = (base_fov_deg + mp * 44.0).clamp(15.0, 118.0);
        let base_tan = (base_fov_deg.to_radians() * 0.5).tan();
        let eff_tan = (eff_fov_deg.to_radians() * 0.5).tan();
        let dist_dolly = (base_dist * (base_tan / eff_tan.max(1e-4))).max(0.55);
        (eff_fov_deg.to_radians(), dist_dolly, 1.0 + mp * 0.35)
    };

    let yaw_r = camera.yaw_deg.to_radians();
    let pitch_r = camera.pitch_deg.clamp(-84.0, 84.0).to_radians();
    let roll_r = camera.roll_deg.to_radians();
    let cp = pitch_r.cos();
    let cam_dir = [cp * yaw_r.sin(), -pitch_r.sin(), cp * yaw_r.cos()];
    let cam_pos = [
        cam_dir[0] * eff_dist,
        cam_dir[1] * eff_dist,
        cam_dir[2] * eff_dist,
    ];

    // right = normalize(Y x cam_dir)
    let mut right = [cam_dir[2], 0.0, -cam_dir[0]];
    let rlen = (right[0] * right[0] + right[2] * right[2]).sqrt();
    if rlen > 1e-5 {
        right[0] /= rlen;
        right[2] /= rlen;
    } else {
        right = [1.0, 0.0, 0.0];
    }
    // up0 = cam_dir x right
    let up0 = [
        cam_dir[1] * right[2] - cam_dir[2] * right[1],
        cam_dir[2] * right[0] - cam_dir[0] * right[2],
        cam_dir[0] * right[1] - cam_dir[1] * right[0],
    ];
    let rc = roll_r.cos();
    let rs = roll_r.sin();
    let up = [
        up0[0] * rc + right[0] * rs,
        up0[1] * rc + right[1] * rs,
        up0[2] * rc + right[2] * rs,
    ];
    // Right-handed look_at basis: f = -cam_dir, s = f x up = right_rolled, u = s x f
    let f = [-cam_dir[0], -cam_dir[1], -cam_dir[2]];
    let s = [
        f[1] * up[2] - f[2] * up[1],
        f[2] * up[0] - f[0] * up[2],
        f[0] * up[1] - f[1] * up[0],
    ];
    let slen = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1e-6);
    let s = [s[0] / slen, s[1] / slen, s[2] / slen];
    let u = [
        s[1] * f[2] - s[2] * f[1],
        s[2] * f[0] - s[0] * f[2],
        s[0] * f[1] - s[1] * f[0],
    ];

    let rel = [p[0] - cam_pos[0], p[1] - cam_pos[1], p[2] - cam_pos[2]];
    let vx = rel[0] * s[0] + rel[1] * s[1] + rel[2] * s[2];
    let vy = rel[0] * u[0] + rel[1] * u[1] + rel[2] * u[2];
    let vz_raw = -(rel[0] * f[0] + rel[1] * f[1] + rel[2] * f[2]);
    let vz = (vz_raw + eff_dist) * z_stretch - eff_dist;
    if vz >= -0.05 {
        return None;
    }

    let aspect = w / h;
    let tan_half = (eff_fov_rad * 0.5).tan().max(1e-5);
    let ndc_x = (vx / (-vz * tan_half * aspect)) + camera.pan_x * 2.0 / w;
    let ndc_y = (vy / (-vz * tan_half)) - camera.pan_y * 2.0 / h;
    let sx = ((ndc_x * 0.5 + 0.5) * w) as f64;
    let sy = ((0.5 - ndc_y * 0.5) * h) as f64;
    if sx.is_finite() && sy.is_finite() {
        Some([sx, sy])
    } else {
        None
    }
}

/// 计算当前 3D 图层画布操纵器（Gizmo）的屏幕坐标投影。
pub fn compute_scene3d_gizmo_overlay(
    s3d: &Scene3dLayerState,
    canvas_w: u32,
    canvas_h: u32,
    mode: Scene3dGizmoMode,
    active_axis: Option<char>,
) -> Option<Scene3dGizmoOverlay> {
    if mode == Scene3dGizmoMode::None || s3d.missing_asset || s3d.asset.is_none() {
        return None;
    }
    let scale = s3d.params.camera.model_scale.clamp(0.1, 10.0);
    let arm = 0.65 * scale;
    let center =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [0.0, 0.0, 0.0])?;
    let x_end =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [arm, 0.0, 0.0])?;
    let y_end =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [0.0, arm, 0.0])?;
    let z_end =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [0.0, 0.0, arm])?;
    Some(Scene3dGizmoOverlay {
        mode,
        active_axis,
        center,
        x_end,
        y_end,
        z_end,
    })
}

/// 命中测试 3D Gizmo 三轴手柄，返回命中的轴字符 (`'x' | 'y' | 'z'`) 与归一化 2D 轴方向向量。
pub fn hit_test_scene3d_gizmo(
    overlay: &Scene3dGizmoOverlay,
    pos: Point2,
    view_zoom: f64,
) -> Option<(char, [f64; 2])> {
    let threshold = 16.0 / view_zoom.clamp(0.1, 16.0);
    let c = overlay.center;
    let axes = [
        ('x', overlay.x_end),
        ('y', overlay.y_end),
        ('z', overlay.z_end),
    ];
    let mut best: Option<(f64, char, [f64; 2])> = None;
    for (axis, end) in axes {
        let dx = end[0] - c[0];
        let dy = end[1] - c[1];
        let len = dx.hypot(dy);
        let dir = if len > 1e-4 {
            [dx / len, dy / len]
        } else {
            [1.0, 0.0]
        };
        // 点到线段与端点的最小距离（终点优先略有加成）
        let end_dist = (pos.x - end[0]).hypot(pos.y - end[1]);
        let seg_dist = if len > 1e-4 {
            let t = (((pos.x - c[0]) * dx + (pos.y - c[1]) * dy) / (len * len)).clamp(0.15, 1.0);
            let px = c[0] + dx * t;
            let py = c[1] + dy * t;
            (pos.x - px).hypot(pos.y - py)
        } else {
            end_dist
        };
        let d = (end_dist * 0.85).min(seg_dist);
        if d <= threshold {
            if best.is_none_or(|(bd, _, _)| d < bd) {
                best = Some((d, axis, dir));
            }
        }
    }
    best.map(|(_, axis, dir)| (axis, dir))
}

#[allow(clippy::too_many_arguments)]
fn apply_camera_scalars(
    cam: &mut Scene3dCamera,
    yaw_deg: f64,
    pitch_deg: f64,
    roll_deg: f64,
    fov_deg: f64,
    distance: f64,
    pan_x: f64,
    pan_y: f64,
) {
    if yaw_deg.is_finite() {
        cam.yaw_deg = yaw_deg as f32;
    }
    if pitch_deg.is_finite() {
        cam.pitch_deg = pitch_deg.clamp(-84.0, 84.0) as f32;
    }
    if roll_deg.is_finite() {
        cam.roll_deg = roll_deg as f32;
    }
    if fov_deg.is_finite() {
        cam.fov_deg = fov_deg.clamp(15.0, 85.0) as f32;
    }
    if distance.is_finite() {
        cam.distance = distance.clamp(0.35, 25.0) as f32;
    }
    if pan_x.is_finite() {
        cam.pan_x = pan_x as f32;
    }
    if pan_y.is_finite() {
        cam.pan_y = pan_y as f32;
    }
}
