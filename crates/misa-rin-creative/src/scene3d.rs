//! MisaRin2 通用 3D 图层渲染与全笔刷投影绘制引擎。
//!
//! 核心能力：
//! - 通用 `.glb` 资产加载：完整解析 glTF 节点层级（TRS / `matrix`）、材质（`baseColorTexture` /
//!   `baseColorFactor` / `doubleSided`）、自动居中包围盒归一化、视角形变 Morph（`vd_g_*` / `vd_yaw_*`）
//!   以及作画参考线贴图（支持外置 PNG 与轻量程序化回退）；
//! - 多自绘子层纹理栈（`Scene3dPaintSublayer`）及支持脏区的 Straight-Alpha Porter-Duff Over 快速合成；
//! - 紧凑屏幕包围盒 Surface G-Buffer 软件光栅化器（支持 `Cel` / `Sketch` / `Sculpt` / `Shaded`、
//!   Face SDF、球面化法线、Inverted-Hull 平滑法线描边与多核并行），以及微秒级 G-Buffer 重合成、
//!   无光照代理投影与落笔实时预览合成；
//! - 工业级全笔刷 2D->3D UV 投影回投（`Overlay` 叠加 / `Replace` 替换防重采样、深度遮挡防穿模、
//!   掠射角柔和衰减、3D 模型空间左右对称 `symmetry_x` 与 2px UV 岛接缝外扩）；
//! - 3D 相机向 MisaRin2 透视尺（1/2/3 点透视与地平线）的精确数学同步。

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::path::Path;
use std::sync::Arc;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::anime_pose::{
    AnimeLightingPreset, AnimePoseRenderParams, DecodedTexture, DualQuat, MorphTargetData,
    ResolvedAnimeLighting, blend_dual_quats, build_procedural_face_sdf,
    evaluate_anime_feature_weights, evaluate_classic_rbf_weights, evaluate_grid_6x7_weights,
    is_rigid_mat4, resolve_anime_lighting, sample_face_sdf, smoothstep,
};
use crate::scene3d_morph::{
    ParametricHeadDeformContext, Scene3dFaceMixer, Scene3dFacialFeatures,
    collect_face_and_feature_morph_weights, is_supported_scene3d_morph_name,
};
use crate::scene3d_shadow::Scene3dShadowMap;
use crate::stylized_shading::{
    DEFAULT_LINE_THRESHOLD_DEG, DEFAULT_LINE_TOON_STEPS, DEFAULT_LINE_WIDTH,
    DEFAULT_NOTAN_THRESHOLD, LineBand, LineFilter, STYLIZED_PAPER_SRGB, StylizedLineSample,
    StylizedShadingParams, downsample_rgba_2x2_premul, eval_lineart_toon_shade_srgb,
    eval_notan_srgb,
};

// ============================================================================
// 错误与基础枚举类型
// ============================================================================

#[derive(Debug, Error)]
pub enum Scene3dError {
    #[error("无效的 GLB 文件头或版本不受支持")]
    InvalidGlbHeader,
    #[error("GLB 缺少 JSON 或 BIN 数据块")]
    MissingGlbChunk,
    #[error("GLB JSON 解析失败: {0}")]
    JsonParse(String),
    #[error("GLB 缓冲区或访问器越界: {0}")]
    InvalidAccessor(String),
    #[error("GLB 中未找到可渲染网格")]
    NoMeshFound,
    #[error("贴图解码失败: {0}")]
    TextureDecode(String),
    #[error("参考线文件读取失败: {0}")]
    Io(String),
}

/// 3D 图层着色风格
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Scene3dShadingMode {
    /// 赛璐珞二分上色（含 Face SDF 与边缘光）
    #[default]
    Cel,
    /// 起稿线稿素白体模
    Sketch,
    /// 素描体积灰模（半兰伯特 + 天地反光）
    Sculpt,
    /// 通用平滑着色（适合任意外部静态 `.glb` 模型）
    Shaded,
    /// 极速顶点着色（顶点级光照 + 像素重心插值）
    Gouraud,
    /// 平滑 Blinn-Phong 明暗（支持光泽/高光色与双平行光）
    Phong,
    /// PBR 写实着色（GGX Cook-Torrance 微表面 + Fresnel + 金属度/粗糙度/AO/自发光）
    Realistic,
    /// 二分明暗（Notan 商业级亮暗双色阴影切分，无黑边干扰）
    Notan,
    /// 商业级屏幕空间线稿（边缘/折痕/自遮挡/部位交界墨线，可选叠加 2/3 阶明暗）
    LineArt,
}

/// 3D 作画参考线叠加模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Scene3dGuideMode {
    #[default]
    Off,
    /// 结构比例线（十字中线/眼鼻口线/经纬网格）
    StructureLines,
    /// 彩色块面分区（阿萨罗/体块朝向色区）
    ColorPlanes,
    /// 同时叠加结构线与彩色块面
    Both,
}

/// 落笔代理绘制模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scene3dProxyMode {
    /// 常规叠加笔刷（铅笔/喷枪/水彩/油漆桶/形状等）：透明底新画内容叠加到目标自绘子层
    Overlay,
    /// 替换类笔刷（橡皮擦/涂抹/液化/混色等）：基于无光照投影底图修改，仅回写真正变化像素
    Replace,
}

// ============================================================================
// 相机预设、元数据与通用 Scene3dAsset
// ============================================================================

fn default_fov_deg() -> f32 {
    35.0
}
fn default_camera_distance() -> f32 {
    2.6
}
fn default_model_scale() -> f32 {
    1.0
}
fn default_true() -> bool {
    true
}
fn default_one() -> f32 {
    1.0
}
fn default_white_rgb() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_roughness() -> f32 {
    0.55
}
fn default_fill_azimuth() -> f32 {
    -55.0
}
fn default_fill_elevation() -> f32 {
    12.0
}
fn default_fill_color() -> [f32; 3] {
    [0.72, 0.84, 1.0]
}
fn default_fill_intensity() -> f32 {
    0.45
}
fn default_shadow_softness() -> f32 {
    1.0
}
fn default_shadow_strength() -> f32 {
    0.65
}
fn default_notan_threshold() -> f32 {
    DEFAULT_NOTAN_THRESHOLD
}
fn default_line_width() -> f32 {
    DEFAULT_LINE_WIDTH
}
fn default_line_threshold_deg() -> f32 {
    DEFAULT_LINE_THRESHOLD_DEG
}
fn default_toon_steps() -> u8 {
    DEFAULT_LINE_TOON_STEPS
}

#[inline]
pub(crate) fn is_stylized_mode(mode: Scene3dShadingMode) -> bool {
    matches!(
        mode,
        Scene3dShadingMode::Notan | Scene3dShadingMode::LineArt
    )
}

#[inline]
pub(crate) fn needs_stylized_shadow_map(params: &Scene3dRenderParams) -> bool {
    params.shading_mode == Scene3dShadingMode::Notan
        || (params.shading_mode == Scene3dShadingMode::LineArt && params.line_shade)
}

#[inline]
pub(crate) fn needs_material_shadow_map(params: &Scene3dRenderParams, key_enabled: bool) -> bool {
    !is_stylized_mode(params.shading_mode)
        && params.cast_shadows
        && params.show_shading
        && key_enabled
}

#[inline]
pub(crate) fn should_use_stylized_ssaa(cw: u32, ch: u32) -> bool {
    cw.saturating_mul(2) <= 2560 && ch.saturating_mul(2) <= 2560
}

#[inline]
fn rgba8_to_argb_u32(r: u8, g: u8, b: u8, a: u8) -> u32 {
    if a == 0 {
        0
    } else {
        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }
}

/// 3D 相机视角预设
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene3dCameraPreset {
    pub id: String,
    #[serde(default, alias = "label")]
    pub label_zh: String,
    #[serde(default)]
    pub label_en: String,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    #[serde(default)]
    pub roll_deg: f32,
    #[serde(default = "default_fov_deg")]
    pub fov_deg: f32,
    #[serde(default = "default_camera_distance")]
    pub distance: f32,
    #[serde(default)]
    pub pan_x: f32,
    #[serde(default)]
    pub pan_y: f32,
}

/// 默认内置 5 组常用机位预设（正脸 / 3/4 侧 / 正侧 / 仰视 / 俯视）
pub fn default_scene3d_camera_presets() -> Vec<Scene3dCameraPreset> {
    vec![
        Scene3dCameraPreset {
            id: "front".to_string(),
            label_zh: "正脸".to_string(),
            label_en: "Front".to_string(),
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            fov_deg: 35.0,
            distance: 2.6,
            pan_x: 0.0,
            pan_y: 0.0,
        },
        Scene3dCameraPreset {
            id: "three_quarter".to_string(),
            label_zh: "3/4 侧".to_string(),
            label_en: "3/4 View".to_string(),
            yaw_deg: 35.0,
            pitch_deg: -4.0,
            roll_deg: 0.0,
            fov_deg: 35.0,
            distance: 2.6,
            pan_x: 0.0,
            pan_y: 0.0,
        },
        Scene3dCameraPreset {
            id: "profile".to_string(),
            label_zh: "正侧".to_string(),
            label_en: "Profile".to_string(),
            yaw_deg: 88.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            fov_deg: 35.0,
            distance: 2.65,
            pan_x: 0.0,
            pan_y: 0.0,
        },
        Scene3dCameraPreset {
            id: "low_angle".to_string(),
            label_zh: "仰视".to_string(),
            label_en: "Low Angle".to_string(),
            yaw_deg: 20.0,
            pitch_deg: 26.0,
            roll_deg: 0.0,
            fov_deg: 40.0,
            distance: 2.65,
            pan_x: 0.0,
            pan_y: 0.0,
        },
        Scene3dCameraPreset {
            id: "high_angle".to_string(),
            label_zh: "俯视".to_string(),
            label_en: "High Angle".to_string(),
            yaw_deg: 22.0,
            pitch_deg: -32.0,
            roll_deg: 0.0,
            fov_deg: 38.0,
            distance: 2.65,
            pan_x: 0.0,
            pan_y: 0.0,
        },
    ]
}

/// 兼容 `anime_female_6head_meta.json` 与独立人头 `anime_female_head_meta.json` 的元数据描述
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scene3dMeta {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub head_radius: Option<f32>,
    #[serde(default)]
    pub head_local_offset_gltf: Option<[f32; 3]>,
    #[serde(default)]
    pub face_guide_norm_ys: Option<[f32; 4]>,
    #[serde(default)]
    pub head_node_name: Option<String>,
    #[serde(default)]
    pub guide_structure_path: Option<String>,
    #[serde(default)]
    pub guide_planes_path: Option<String>,
    #[serde(default)]
    pub guide_structure_png_base64: Option<String>,
    #[serde(default)]
    pub guide_planes_png_base64: Option<String>,
    #[serde(default)]
    pub default_paint_resolution: Option<u32>,
    #[serde(default)]
    pub camera_presets: Vec<Scene3dCameraPreset>,
}

#[derive(Debug, Clone)]
struct Scene3dMaterial {
    name: String,
    base_color_factor: [f32; 4],
    base_color_texture: Option<usize>,
    double_sided: bool,
}

impl Default for Scene3dMaterial {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            base_color_texture: None,
            double_sided: false,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Scene3dPrimitive {
    pub(crate) is_head: bool,
    pub(crate) texture_index: Option<usize>,
    pub(crate) base_color_factor: [f32; 4],
    pub(crate) double_sided: bool,
    /// 已应用节点变换并归一化到统一参考尺度的基础顶点坐标
    pub(crate) positions: Vec<Vec3>,
    /// 对应单位法线
    pub(crate) normals: Vec<Vec3>,
    /// UV 坐标（TEXCOORD_0）
    pub(crate) uvs: Vec<Vec2>,
    /// 平滑描边法线（归一化空间单位向量）与描边权重
    pub(crate) smooth_normals: Vec<Vec3>,
    pub(crate) outline_masks: Vec<f32>,
    /// 三角形索引
    pub(crate) indices: Vec<u32>,
    /// 视角/风格/五官形变 Morph（位移已同步施加节点线性变换与 `normalize_scale`）
    pub(crate) morphs: HashMap<String, MorphTargetData>,
}

/// 头部参考坐标信息（位于归一化后的模型空间）
#[derive(Debug, Clone, Copy)]
pub struct Scene3dHeadInfo {
    pub has_head: bool,
    pub center: Vec3,
    pub radius: f32,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub face_guide_norm_ys: [f32; 4],
}

impl Default for Scene3dHeadInfo {
    fn default() -> Self {
        Self {
            has_head: false,
            center: Vec3::ZERO,
            radius: 0.45,
            forward: Vec3::Z,
            right: Vec3::X,
            up: Vec3::Y,
            face_guide_norm_ys: [-0.0377, -0.2471, -0.4649, -0.6718],
        }
    }
}

/// 通用 3D 图层模型资产（兼容任意静态 `.glb` 与带 `vd_*` / `style_*` / `feat_*` 形态键的二次元人头/人偶 `.glb`）
#[derive(Debug, Clone)]
pub struct Scene3dAsset {
    pub(crate) primitives: Vec<Scene3dPrimitive>,
    pub(crate) textures: Vec<DecodedTexture>,
    pub meta: Scene3dMeta,
    /// 原始模型包围盒最小点（已应用节点变换，未归一化）
    pub raw_bounds_min: Vec3,
    /// 原始模型包围盒最大点（已应用节点变换，未归一化）
    pub raw_bounds_max: Vec3,
    /// 自动居中平移中心（原始空间）
    pub normalize_center: Vec3,
    /// 自动归一化缩放因子（将最大边长缩放到统一参考尺度 `1.6`）
    pub normalize_scale: f32,
    /// 是否检测到 `vd_g_*` / `vd_yaw_*` 等视角形变 Morph
    pub has_view_morphs: bool,
    /// 是否检测到 `style_*` 风格预设 Morph Targets
    pub has_style_morphs: bool,
    /// 是否检测到 `feat_*` 五官细节 Morph Targets
    pub has_feature_morphs: bool,
    pub(crate) available_morph_names: HashSet<String>,
    /// 归一化模型空间下各命名骨骼/节点的世界变换（小写键名，供场景图挂点绑定）
    pub(crate) bone_transforms: HashMap<String, Mat4>,
    pub(crate) use_grid_6x7: bool,
    pub head_info: Scene3dHeadInfo,
    /// 可选外置结构比例参考线贴图（UV 空间）
    pub guide_structure_tex: Option<DecodedTexture>,
    /// 可选外置彩色块面分区贴图（UV 空间）
    pub guide_planes_tex: Option<DecodedTexture>,
    /// 可用机位预设列表（默认 5 组，可被 `meta_json` 覆盖）
    pub camera_presets: Vec<Scene3dCameraPreset>,
    pub(crate) face_sdf: Vec<f32>,
    pub(crate) face_sdf_size: u32,
}

impl Scene3dAsset {
    /// 从 `.glb` 字节与可选 `meta.json` 字节加载通用 3D 资产。
    pub fn from_glb_bytes(glb: &[u8], meta_json: Option<&[u8]>) -> Result<Self, Scene3dError> {
        if glb.len() < 20 {
            return Err(Scene3dError::InvalidGlbHeader);
        }
        let magic = u32::from_le_bytes(glb[0..4].try_into().unwrap());
        let version = u32::from_le_bytes(glb[4..8].try_into().unwrap());
        if magic != 0x4654_6C67 || version != 2 {
            return Err(Scene3dError::InvalidGlbHeader);
        }

        let mut offset = 12usize;
        let mut json_bytes: Option<&[u8]> = None;
        let mut bin_bytes: Option<&[u8]> = None;
        while offset + 8 <= glb.len() {
            let chunk_len =
                u32::from_le_bytes(glb[offset..offset + 4].try_into().unwrap()) as usize;
            let chunk_type = u32::from_le_bytes(glb[offset + 4..offset + 8].try_into().unwrap());
            offset += 8;
            if offset + chunk_len > glb.len() {
                break;
            }
            let slice = &glb[offset..offset + chunk_len];
            match chunk_type {
                0x4E4F_534A => json_bytes = Some(slice),
                0x004E_4942 => bin_bytes = Some(slice),
                _ => {}
            }
            offset += chunk_len;
        }
        let json_slice = json_bytes.ok_or(Scene3dError::MissingGlbChunk)?;
        let bin = bin_bytes.ok_or(Scene3dError::MissingGlbChunk)?;
        let doc: serde_json::Value = serde_json::from_slice(json_slice)
            .map_err(|e| Scene3dError::JsonParse(e.to_string()))?;

        let meta: Scene3dMeta = match meta_json {
            Some(b) => match serde_json::from_slice::<Scene3dMeta>(b) {
                Ok(m) => m,
                Err(err) => {
                    log::warn!(
                        "scene3d: failed to parse meta_json, falling back to default: {err}"
                    );
                    Scene3dMeta::default()
                }
            },
            None => Scene3dMeta::default(),
        };

        let buffer_views = doc
            .get("bufferViews")
            .and_then(|v| v.as_array())
            .ok_or_else(|| Scene3dError::InvalidAccessor("missing bufferViews".into()))?;
        let accessors = doc
            .get("accessors")
            .and_then(|v| v.as_array())
            .ok_or_else(|| Scene3dError::InvalidAccessor("missing accessors".into()))?;

        // 1. 解码所有内嵌贴图
        let mut textures = Vec::new();
        if let Some(img_arr) = doc.get("images").and_then(|v| v.as_array()) {
            for img_val in img_arr {
                if let Some(bv_idx) = img_val.get("bufferView").and_then(|v| v.as_u64()) {
                    let slice = read_buffer_view(bin, buffer_views, bv_idx as usize)?;
                    let dyn_img = image::load_from_memory(slice)
                        .map_err(|e| Scene3dError::TextureDecode(e.to_string()))?;
                    let rgba = dyn_img.to_rgba8();
                    textures.push(DecodedTexture {
                        width: rgba.width(),
                        height: rgba.height(),
                        rgba: rgba.into_raw(),
                    });
                } else {
                    textures.push(DecodedTexture {
                        width: 1,
                        height: 1,
                        rgba: vec![246, 241, 238, 255],
                    });
                }
            }
        }

        let mut tex_to_img = Vec::new();
        if let Some(tex_arr) = doc.get("textures").and_then(|v| v.as_array()) {
            for t in tex_arr {
                tex_to_img.push(t.get("source").and_then(|v| v.as_u64()).map(|v| v as usize));
            }
        }

        // 2. 解析材质（baseColorTexture / baseColorFactor / doubleSided）
        let mut materials = Vec::new();
        if let Some(mat_arr) = doc.get("materials").and_then(|v| v.as_array()) {
            for m in mat_arr {
                let name = m
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let pbr = m.get("pbrMetallicRoughness");
                let base_color_texture = pbr
                    .and_then(|p| p.get("baseColorTexture"))
                    .and_then(|t| t.get("index"))
                    .and_then(|v| v.as_u64())
                    .and_then(|ti| tex_to_img.get(ti as usize).copied().flatten());
                let base_color_factor = pbr
                    .and_then(|p| p.get("baseColorFactor"))
                    .and_then(|v| v.as_array())
                    .and_then(|arr| {
                        if arr.len() >= 4 {
                            Some([
                                arr[0].as_f64()? as f32,
                                arr[1].as_f64()? as f32,
                                arr[2].as_f64()? as f32,
                                arr[3].as_f64()? as f32,
                            ])
                        } else if arr.len() == 3 {
                            Some([
                                arr[0].as_f64()? as f32,
                                arr[1].as_f64()? as f32,
                                arr[2].as_f64()? as f32,
                                1.0,
                            ])
                        } else {
                            None
                        }
                    })
                    .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                let double_sided = m
                    .get("doubleSided")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                materials.push(Scene3dMaterial {
                    name,
                    base_color_factor,
                    base_color_texture,
                    double_sided,
                });
            }
        }

        // 3. 解析节点层级（同时支持 matrix 与 TRS）
        struct ParsedNode {
            name: String,
            parent: Option<usize>,
            local_mat: Mat4,
            mesh: Option<usize>,
            skin: Option<usize>,
        }
        let node_arr = doc
            .get("nodes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut nodes = Vec::with_capacity(node_arr.len());
        for n in &node_arr {
            let name = n
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let local_mat = if let Some(mat_arr) = n.get("matrix").and_then(|v| v.as_array()) {
                if mat_arr.len() == 16 {
                    let mut cols = [0.0f32; 16];
                    for (k, val) in mat_arr.iter().enumerate() {
                        cols[k] = val.as_f64().unwrap_or(if k % 5 == 0 { 1.0 } else { 0.0 }) as f32;
                    }
                    Mat4::from_cols_array(&cols)
                } else {
                    Mat4::IDENTITY
                }
            } else {
                let t = read_vec3_opt(n.get("translation")).unwrap_or(Vec3::ZERO);
                let r = read_quat_opt(n.get("rotation"))
                    .unwrap_or(Quat::IDENTITY)
                    .normalize();
                let s = read_vec3_opt(n.get("scale")).unwrap_or(Vec3::ONE);
                Mat4::from_scale_rotation_translation(s, r, t)
            };
            let mesh = n.get("mesh").and_then(|v| v.as_u64()).map(|v| v as usize);
            let skin = n.get("skin").and_then(|v| v.as_u64()).map(|v| v as usize);
            nodes.push(ParsedNode {
                name,
                parent: None,
                local_mat,
                mesh,
                skin,
            });
        }
        for (pi, n) in node_arr.iter().enumerate() {
            if let Some(children) = n.get("children").and_then(|v| v.as_array()) {
                for c in children {
                    if let Some(ci) = c.as_u64() {
                        if let Some(child) = nodes.get_mut(ci as usize) {
                            child.parent = Some(pi);
                        }
                    }
                }
            }
        }
        let mut node_order = Vec::with_capacity(nodes.len());
        let mut visited = vec![false; nodes.len()];
        fn dfs_node(
            idx: usize,
            nodes: &[ParsedNode],
            visited: &mut [bool],
            order: &mut Vec<usize>,
        ) {
            if visited[idx] {
                return;
            }
            visited[idx] = true;
            if let Some(p) = nodes[idx].parent {
                if p < nodes.len() {
                    dfs_node(p, nodes, visited, order);
                }
            }
            order.push(idx);
        }
        for i in 0..nodes.len() {
            dfs_node(i, &nodes, &mut visited, &mut node_order);
        }
        let mut node_world_mats = vec![Mat4::IDENTITY; nodes.len()];
        for &ni in &node_order {
            node_world_mats[ni] = match nodes[ni].parent {
                Some(p) if p < nodes.len() => node_world_mats[p] * nodes[ni].local_mat,
                _ => nodes[ni].local_mat,
            };
        }

        // 4. 解析 Skins（供带骨骼的 GLB 在静态 rest pose 准确计算位置）
        struct ParsedSkin {
            joints: Vec<usize>,
            inverse_bind_matrices: Vec<Mat4>,
        }
        let mut skins = Vec::new();
        if let Some(skin_arr) = doc.get("skins").and_then(|v| v.as_array()) {
            for s in skin_arr {
                let mut joints = Vec::new();
                if let Some(j_arr) = s.get("joints").and_then(|v| v.as_array()) {
                    for j in j_arr {
                        if let Some(ji) = j.as_u64() {
                            joints.push(ji as usize);
                        }
                    }
                }
                let mut ibms =
                    if let Some(ibm_idx) = s.get("inverseBindMatrices").and_then(|v| v.as_u64()) {
                        read_mat4_accessor(bin, buffer_views, accessors, ibm_idx as usize)?
                    } else {
                        Vec::new()
                    };
                if ibms.len() < joints.len() {
                    ibms.resize(joints.len(), Mat4::IDENTITY);
                }
                skins.push(ParsedSkin {
                    joints,
                    inverse_bind_matrices: ibms,
                });
            }
        }

        // 5. 解析所有 Meshes 原始数据
        struct RawPrimitive {
            is_head: bool,
            texture_index: Option<usize>,
            base_color_factor: [f32; 4],
            double_sided: bool,
            positions: Vec<Vec3>,
            normals: Vec<Vec3>,
            uvs: Vec<Vec2>,
            smooth_normals: Vec<Vec3>,
            outline_masks: Vec<f32>,
            joints: Option<Vec<[u16; 4]>>,
            weights: Option<Vec<[f32; 4]>>,
            indices: Vec<u32>,
            morphs: HashMap<String, MorphTargetData>,
        }

        let mesh_arr = doc
            .get("meshes")
            .and_then(|v| v.as_array())
            .ok_or(Scene3dError::NoMeshFound)?;

        let mut use_grid_6x7 = false;
        let mut has_view_morphs = false;
        let mut has_style_morphs = false;
        let mut has_feature_morphs = false;
        let mut available_morph_names: HashSet<String> = HashSet::new();
        let mut parsed_meshes: Vec<Vec<RawPrimitive>> = Vec::with_capacity(mesh_arr.len());

        for m in mesh_arr {
            let mesh_name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let mesh_target_names: Vec<String> = m
                .get("extras")
                .and_then(|e| e.get("targetNames"))
                .and_then(|t| t.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();

            let mut mesh_prims = Vec::new();
            if let Some(prims) = m.get("primitives").and_then(|v| v.as_array()) {
                for pr in prims {
                    // 仅支持三角形列表（glTF mode 缺省为 4 = TRIANGLES）
                    let mode = pr.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
                    if mode != 4 {
                        continue;
                    }
                    let attrs = pr
                        .get("attributes")
                        .and_then(|v| v.as_object())
                        .ok_or_else(|| {
                            Scene3dError::InvalidAccessor("missing primitive attributes".into())
                        })?;
                    let pos_acc = attrs
                        .get("POSITION")
                        .and_then(|v| v.as_u64())
                        .ok_or_else(|| Scene3dError::InvalidAccessor("missing POSITION".into()))?
                        as usize;
                    let positions = read_vec3_accessor(bin, buffer_views, accessors, pos_acc)?;
                    let vcount = positions.len();
                    if vcount == 0 {
                        continue;
                    }

                    let indices = if let Some(i_acc) = pr.get("indices").and_then(|v| v.as_u64()) {
                        read_indices_accessor(bin, buffer_views, accessors, i_acc as usize)?
                    } else {
                        (0..vcount as u32).collect()
                    };

                    let normals = if let Some(n_acc) = attrs.get("NORMAL").and_then(|v| v.as_u64())
                    {
                        read_vec3_accessor(bin, buffer_views, accessors, n_acc as usize)?
                    } else {
                        compute_vertex_normals(&positions, &indices)
                    };
                    let uvs = if let Some(uv_acc) = attrs.get("TEXCOORD_0").and_then(|v| v.as_u64())
                    {
                        read_vec2_accessor(bin, buffer_views, accessors, uv_acc as usize)?
                    } else {
                        vec![Vec2::ZERO; vcount]
                    };
                    let joints = attrs
                        .get("JOINTS_0")
                        .and_then(|v| v.as_u64())
                        .map(|a| read_joints_accessor(bin, buffer_views, accessors, a as usize))
                        .transpose()?;
                    let weights = attrs
                        .get("WEIGHTS_0")
                        .and_then(|v| v.as_u64())
                        .map(|a| read_vec4_norm_accessor(bin, buffer_views, accessors, a as usize))
                        .transpose()?;

                    let (smooth_normals, outline_masks) = if let Some(c_acc) =
                        attrs.get("COLOR_0").and_then(|v| v.as_u64())
                    {
                        let cols =
                            read_vec4_norm_accessor(bin, buffer_views, accessors, c_acc as usize)?;
                        let mut sn = Vec::with_capacity(vcount);
                        let mut om = Vec::with_capacity(vcount);
                        for (i, c) in cols.into_iter().enumerate() {
                            let n = Vec3::new(c[0] * 2.0 - 1.0, c[1] * 2.0 - 1.0, c[2] * 2.0 - 1.0);
                            sn.push(if n.length_squared() > 1e-6 {
                                n.normalize()
                            } else {
                                normals[i]
                            });
                            om.push(c[3].clamp(0.0, 1.0));
                        }
                        (sn, om)
                    } else {
                        (
                            compute_welded_smooth_normals(&positions, &normals),
                            vec![1.0; vcount],
                        )
                    };

                    let mat = pr
                        .get("material")
                        .and_then(|v| v.as_u64())
                        .and_then(|mi| materials.get(mi as usize))
                        .cloned()
                        .unwrap_or_default();
                    let mat_lower = mat.name.to_ascii_lowercase();
                    let mesh_lower = mesh_name.to_ascii_lowercase();
                    let is_head = mat_lower.contains("head")
                        || mat_lower.contains("face")
                        || mesh_lower.contains("head")
                        || mesh_lower.contains("face");

                    let prim_target_names: Vec<String> = pr
                        .get("extras")
                        .and_then(|e| e.get("targetNames"))
                        .and_then(|t| t.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    let target_names = if !prim_target_names.is_empty() {
                        &prim_target_names
                    } else {
                        &mesh_target_names
                    };

                    let mut morphs = HashMap::new();
                    if let Some(t_arr) = pr.get("targets").and_then(|v| v.as_array()) {
                        for (ti, t_val) in t_arr.iter().enumerate() {
                            let Some(name) = target_names.get(ti) else {
                                continue;
                            };
                            if !is_supported_scene3d_morph_name(name) {
                                continue;
                            }
                            if is_view_morph_name(name) {
                                has_view_morphs = true;
                                if name.starts_with("vd_g_") {
                                    use_grid_6x7 = true;
                                }
                            } else if name.starts_with("style_") {
                                has_style_morphs = true;
                            } else if name.starts_with("feat_") {
                                has_feature_morphs = true;
                            }
                            available_morph_names.insert(name.clone());
                            let m_pos = t_val
                                .get("POSITION")
                                .and_then(|v| v.as_u64())
                                .map(|a| {
                                    read_vec3_accessor(bin, buffer_views, accessors, a as usize)
                                })
                                .transpose()?
                                .unwrap_or_else(|| vec![Vec3::ZERO; vcount]);
                            let m_norm = t_val
                                .get("NORMAL")
                                .and_then(|v| v.as_u64())
                                .map(|a| {
                                    read_vec3_accessor(bin, buffer_views, accessors, a as usize)
                                })
                                .transpose()?
                                .unwrap_or_else(|| vec![Vec3::ZERO; vcount]);
                            morphs.insert(
                                name.clone(),
                                MorphTargetData {
                                    positions: m_pos,
                                    normals: m_norm,
                                },
                            );
                        }
                    }

                    mesh_prims.push(RawPrimitive {
                        is_head,
                        texture_index: mat.base_color_texture,
                        base_color_factor: mat.base_color_factor,
                        double_sided: mat.double_sided,
                        positions,
                        normals,
                        uvs,
                        smooth_normals,
                        outline_masks,
                        joints,
                        weights,
                        indices,
                        morphs,
                    });
                }
            }
            parsed_meshes.push(mesh_prims);
        }

        // 6. 通过场景节点图实例化所有 mesh（应用节点层级 TRS/matrix 或静态 Skin Rest Pose）
        let mut active_mesh_nodes: Vec<(usize, Mat4, Option<usize>)> = Vec::new();
        let scene_roots: Vec<usize> = doc
            .get("scenes")
            .and_then(|v| v.as_array())
            .and_then(|scenes| {
                let idx = doc.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                scenes.get(idx).or_else(|| scenes.first())
            })
            .and_then(|sc| sc.get("nodes"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_u64().map(|u| u as usize))
                    .collect()
            })
            .unwrap_or_default();

        if !nodes.is_empty() {
            // 若指定了默认 scene，仅遍历从 scene roots 可达的节点；否则遍历全部节点
            let mut reachable = vec![scene_roots.is_empty(); nodes.len()];
            if !scene_roots.is_empty() {
                let mut stack = scene_roots;
                while let Some(ni) = stack.pop() {
                    if ni >= nodes.len() || reachable[ni] {
                        continue;
                    }
                    reachable[ni] = true;
                    if let Some(children) = node_arr[ni].get("children").and_then(|v| v.as_array())
                    {
                        for c in children {
                            if let Some(ci) = c.as_u64() {
                                stack.push(ci as usize);
                            }
                        }
                    }
                }
            }
            for &ni in &node_order {
                if !reachable[ni] {
                    continue;
                }
                if let Some(mi) = nodes[ni].mesh {
                    if mi < parsed_meshes.len() {
                        active_mesh_nodes.push((mi, node_world_mats[ni], nodes[ni].skin));
                    }
                }
            }
        }
        // 兼容无 nodes 或 nodes 未引用 mesh 的极简 GLB
        if active_mesh_nodes.is_empty() {
            for mi in 0..parsed_meshes.len() {
                active_mesh_nodes.push((mi, Mat4::IDENTITY, None));
            }
        }

        struct WorldPrimitive {
            is_head: bool,
            texture_index: Option<usize>,
            base_color_factor: [f32; 4],
            double_sided: bool,
            positions: Vec<Vec3>,
            normals: Vec<Vec3>,
            uvs: Vec<Vec2>,
            smooth_normals: Vec<Vec3>,
            outline_masks: Vec<f32>,
            indices: Vec<u32>,
            morphs: HashMap<String, MorphTargetData>,
        }

        let mut world_prims: Vec<WorldPrimitive> = Vec::new();
        let mut bbox_min = Vec3::splat(f32::INFINITY);
        let mut bbox_max = Vec3::splat(f32::NEG_INFINITY);

        for (mesh_idx, node_mat, skin_opt) in active_mesh_nodes {
            let Some(prims) = parsed_meshes.get(mesh_idx) else {
                continue;
            };
            // 预计算静态 rest-pose skin 矩阵（若该节点挂有 skin）
            let skin_data = skin_opt.and_then(|si| skins.get(si)).map(|sk| {
                let mut mats = Vec::with_capacity(sk.joints.len());
                let mut use_dqs = !sk.joints.is_empty();
                for (ji, &node_idx) in sk.joints.iter().enumerate() {
                    let wm = node_world_mats
                        .get(node_idx)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    let sm = wm * sk.inverse_bind_matrices[ji];
                    if use_dqs && !is_rigid_mat4(&sm) {
                        use_dqs = false;
                    }
                    mats.push(sm);
                }
                let dqs = if use_dqs {
                    mats.iter()
                        .copied()
                        .map(DualQuat::from_rigid_mat4)
                        .collect()
                } else {
                    Vec::new()
                };
                (mats, dqs, use_dqs)
            });

            for raw in prims {
                let vcount = raw.positions.len();
                let mut positions = Vec::with_capacity(vcount);
                let mut normals = Vec::with_capacity(vcount);
                let mut smooth_normals = Vec::with_capacity(vcount);
                let mut indices = raw.indices.clone();

                let use_skin = skin_data.is_some()
                    && raw.joints.is_some()
                    && raw.weights.is_some()
                    && !skin_data.as_ref().unwrap().0.is_empty();

                let (linear_mat, normal_mat, flip_winding) = if use_skin {
                    (Mat3::IDENTITY, Mat3::IDENTITY, false)
                } else {
                    let lm = Mat3::from_mat4(node_mat);
                    let det = lm.determinant();
                    let nm = if det.abs() > 1e-8 {
                        lm.inverse().transpose()
                    } else {
                        lm
                    };
                    (lm, nm, det < 0.0)
                };

                if flip_winding {
                    for tri in indices.chunks_exact_mut(3) {
                        tri.swap(1, 2);
                    }
                }

                if use_skin {
                    let (ref skin_mats, ref skin_dqs, use_dqs) = *skin_data.as_ref().unwrap();
                    let joints = raw.joints.as_ref().unwrap();
                    let weights = raw.weights.as_ref().unwrap();
                    for i in 0..vcount {
                        let p = raw.positions[i];
                        let n = raw.normals[i];
                        let sn = raw.smooth_normals[i];
                        let j = joints[i];
                        let bw = weights[i];
                        let (wp, wn, wsn) = if use_dqs {
                            let dq = blend_dual_quats(skin_dqs, j, bw);
                            let (wp, wn) = dq.transform_point_and_normal(p, n);
                            let (_, wsn) = dq.transform_point_and_normal(Vec3::ZERO, sn);
                            (wp, wn, wsn)
                        } else {
                            let sm = sample_skin_mat(skin_mats, j, bw);
                            let sm3 = Mat3::from_mat4(sm);
                            (
                                sm.transform_point3(p),
                                (sm3 * n).normalize_or_zero(),
                                (sm3 * sn).normalize_or_zero(),
                            )
                        };
                        bbox_min = bbox_min.min(wp);
                        bbox_max = bbox_max.max(wp);
                        positions.push(wp);
                        normals.push(wn);
                        smooth_normals.push(wsn);
                    }
                } else {
                    for i in 0..vcount {
                        let wp = node_mat.transform_point3(raw.positions[i]);
                        let wn = (normal_mat * raw.normals[i]).normalize_or_zero();
                        let wsn = (normal_mat * raw.smooth_normals[i]).normalize_or_zero();
                        bbox_min = bbox_min.min(wp);
                        bbox_max = bbox_max.max(wp);
                        positions.push(wp);
                        normals.push(wn);
                        smooth_normals.push(wsn);
                    }
                }

                // 变换 Morph Target 增量到与基础顶点相同的世界空间
                let mut morphs = HashMap::with_capacity(raw.morphs.len());
                for (name, md) in &raw.morphs {
                    let mut mp = Vec::with_capacity(vcount);
                    let mut mn = Vec::with_capacity(vcount);
                    if use_skin {
                        let (ref skin_mats, ref skin_dqs, use_dqs) = *skin_data.as_ref().unwrap();
                        let joints = raw.joints.as_ref().unwrap();
                        let weights = raw.weights.as_ref().unwrap();
                        for i in 0..vcount {
                            let dp = md.positions.get(i).copied().unwrap_or(Vec3::ZERO);
                            let dn = md.normals.get(i).copied().unwrap_or(Vec3::ZERO);
                            if dp.length_squared() <= 1e-12 && dn.length_squared() <= 1e-12 {
                                mp.push(Vec3::ZERO);
                                mn.push(Vec3::ZERO);
                                continue;
                            }
                            let j = joints[i];
                            let bw = weights[i];
                            if use_dqs {
                                let dq = blend_dual_quats(skin_dqs, j, bw);
                                mp.push(dq.real.mul_vec3(dp));
                                mn.push(dq.real.mul_vec3(dn));
                            } else {
                                let sm3 = Mat3::from_mat4(sample_skin_mat(skin_mats, j, bw));
                                mp.push(sm3 * dp);
                                mn.push(sm3 * dn);
                            }
                        }
                    } else {
                        for i in 0..vcount {
                            let dp = md.positions.get(i).copied().unwrap_or(Vec3::ZERO);
                            let dn = md.normals.get(i).copied().unwrap_or(Vec3::ZERO);
                            mp.push(linear_mat * dp);
                            mn.push(normal_mat * dn);
                        }
                    }
                    morphs.insert(
                        name.clone(),
                        MorphTargetData {
                            positions: mp,
                            normals: mn,
                        },
                    );
                }

                world_prims.push(WorldPrimitive {
                    is_head: raw.is_head
                        || ((has_view_morphs || has_style_morphs || has_feature_morphs)
                            && !raw.morphs.is_empty()),
                    texture_index: raw.texture_index,
                    base_color_factor: raw.base_color_factor,
                    double_sided: raw.double_sided,
                    positions,
                    normals,
                    uvs: raw.uvs.clone(),
                    smooth_normals,
                    outline_masks: raw.outline_masks.clone(),
                    indices,
                    morphs,
                });
            }
        }

        if world_prims.is_empty() || !bbox_min.is_finite() || !bbox_max.is_finite() {
            return Err(Scene3dError::NoMeshFound);
        }

        // 7. 计算自动居中包围盒与统一参考尺度归一化参数（目标最大边 = 1.6）
        let normalize_center = (bbox_min + bbox_max) * 0.5;
        let extent = bbox_max - bbox_min;
        let max_dim = extent.x.max(extent.y).max(extent.z).max(1e-4);
        let normalize_scale = 1.6 / max_dim;

        let mut primitives = Vec::with_capacity(world_prims.len());
        for mut wp in world_prims {
            for p in &mut wp.positions {
                *p = (*p - normalize_center) * normalize_scale;
            }
            for md in wp.morphs.values_mut() {
                for dp in &mut md.positions {
                    *dp *= normalize_scale;
                }
            }
            primitives.push(Scene3dPrimitive {
                is_head: wp.is_head,
                texture_index: wp.texture_index,
                base_color_factor: wp.base_color_factor,
                double_sided: wp.double_sided,
                positions: wp.positions,
                normals: wp.normals,
                uvs: wp.uvs,
                smooth_normals: wp.smooth_normals,
                outline_masks: wp.outline_masks,
                indices: wp.indices,
                morphs: wp.morphs,
            });
        }

        // 8. 解析头部参考信息（兼容全身人偶与独立裁剪人头 GLB）
        let target_head_name = meta.head_node_name.as_deref().unwrap_or("head");
        let head_node_idx = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case(target_head_name));
        let any_head_prim = primitives.iter().any(|p| p.is_head);
        let has_head = head_node_idx.is_some()
            || has_view_morphs
            || any_head_prim
            || meta.head_radius.is_some();

        let head_info = if has_head {
            let all_head_prims = !primitives.is_empty() && primitives.iter().all(|p| p.is_head);
            let use_skeleton_head_bone = head_node_idx.is_some_and(|hi| {
                nodes[hi].mesh.is_none() && (!all_head_prims || meta.head_radius.is_some())
            });
            let (raw_center, forward, right, up, raw_radius) = if use_skeleton_head_bone {
                let hi = head_node_idx.unwrap();
                let hm = node_world_mats[hi];
                let local_off =
                    Vec3::from_array(meta.head_local_offset_gltf.unwrap_or([0.0, 0.1117, 0.0154]));
                let hm3 = Mat3::from_mat4(hm);
                let c = hm.transform_point3(local_off);
                let f = hm3.col(2).normalize_or_zero();
                let r = hm3.col(0).normalize_or_zero();
                let u = hm3.col(1).normalize_or_zero();
                let rad = meta.head_radius.unwrap_or(0.1369);
                (
                    c,
                    if f.length_squared() > 0.1 { f } else { Vec3::Z },
                    if r.length_squared() > 0.1 { r } else { Vec3::X },
                    if u.length_squared() > 0.1 { u } else { Vec3::Y },
                    rad,
                )
            } else {
                // 独立人头 GLB（即便网格节点名为 "Head"）或无骨骼节点：按实际包围盒估算头部中心与半径
                let local_off = meta
                    .head_local_offset_gltf
                    .map(Vec3::from_array)
                    .unwrap_or(Vec3::ZERO);
                let c = if local_off.length_squared() > 1e-6 && max_dim < 0.6 {
                    normalize_center + local_off * 0.15
                } else {
                    normalize_center
                };
                let rad = meta.head_radius.unwrap_or(max_dim * 0.45);
                (c, Vec3::Z, Vec3::X, Vec3::Y, rad)
            };
            Scene3dHeadInfo {
                has_head: true,
                center: (raw_center - normalize_center) * normalize_scale,
                radius: (raw_radius * normalize_scale).max(0.05),
                forward,
                right,
                up,
                face_guide_norm_ys: meta
                    .face_guide_norm_ys
                    .unwrap_or([-0.0377, -0.2471, -0.4649, -0.6718]),
            }
        } else {
            Scene3dHeadInfo::default()
        };

        // 9. 从 meta_json 内嵌 base64 可选加载参考线贴图
        let guide_structure_tex = if let Some(b64) = meta.guide_structure_png_base64.as_deref() {
            let bytes = decode_base64_str(b64)
                .map_err(|e| Scene3dError::TextureDecode(format!("guide_structure base64: {e}")))?;
            Some(decode_png_to_texture(&bytes)?)
        } else {
            None
        };
        let guide_planes_tex = if let Some(b64) = meta.guide_planes_png_base64.as_deref() {
            let bytes = decode_base64_str(b64)
                .map_err(|e| Scene3dError::TextureDecode(format!("guide_planes base64: {e}")))?;
            Some(decode_png_to_texture(&bytes)?)
        } else {
            None
        };

        let camera_presets = if !meta.camera_presets.is_empty() {
            meta.camera_presets.clone()
        } else {
            default_scene3d_camera_presets()
        };

        let face_sdf_size = 256u32;
        let face_sdf = build_procedural_face_sdf(face_sdf_size);

        // 记录归一化模型空间中各命名骨骼/节点的世界刚体位姿（保留旋转与归一化平移，缩放归一化为 1）
        let mut bone_transforms = HashMap::new();
        for (ni, n) in nodes.iter().enumerate() {
            if n.name.is_empty() {
                continue;
            }
            let wm = node_world_mats[ni];
            let (_, rot, trans) = wm.to_scale_rotation_translation();
            let norm_t = (trans - normalize_center) * normalize_scale;
            let norm_mat =
                Mat4::from_scale_rotation_translation(Vec3::ONE, rot.normalize(), norm_t);
            bone_transforms.insert(n.name.to_ascii_lowercase(), norm_mat);
        }

        Ok(Self {
            primitives,
            textures,
            meta,
            raw_bounds_min: bbox_min,
            raw_bounds_max: bbox_max,
            normalize_center,
            normalize_scale,
            has_view_morphs,
            has_style_morphs,
            has_feature_morphs,
            available_morph_names,
            bone_transforms,
            use_grid_6x7,
            head_info,
            guide_structure_tex,
            guide_planes_tex,
            camera_presets,
            face_sdf,
            face_sdf_size,
        })
    }

    /// 挂载外置 PNG 字节作为作画参考线贴图（结构比例线 / 彩色块面分区）。
    pub fn with_guide_textures_bytes(
        mut self,
        structure_png: Option<&[u8]>,
        planes_png: Option<&[u8]>,
    ) -> Result<Self, Scene3dError> {
        if let Some(bytes) = structure_png {
            self.guide_structure_tex = Some(decode_png_to_texture(bytes)?);
        }
        if let Some(bytes) = planes_png {
            self.guide_planes_tex = Some(decode_png_to_texture(bytes)?);
        }
        Ok(self)
    }

    /// 直接设置已解码的参考线贴图。
    pub fn set_guide_textures(
        &mut self,
        structure: Option<DecodedTexture>,
        planes: Option<DecodedTexture>,
    ) {
        self.guide_structure_tex = structure;
        self.guide_planes_tex = planes;
    }

    /// 按 `meta.guide_structure_path` / `meta.guide_planes_path` 从指定目录加载参考线 PNG。
    pub fn load_guide_textures_from_dir(&mut self, base_dir: &Path) -> Result<(), Scene3dError> {
        if let Some(rel) = self.meta.guide_structure_path.as_deref() {
            let path = base_dir.join(rel);
            let bytes = std::fs::read(&path)
                .map_err(|e| Scene3dError::Io(format!("{}: {e}", path.display())))?;
            self.guide_structure_tex = Some(decode_png_to_texture(&bytes)?);
        }
        if let Some(rel) = self.meta.guide_planes_path.as_deref() {
            let path = base_dir.join(rel);
            let bytes = std::fs::read(&path)
                .map_err(|e| Scene3dError::Io(format!("{}: {e}", path.display())))?;
            self.guide_planes_tex = Some(decode_png_to_texture(&bytes)?);
        }
        Ok(())
    }

    pub fn vertex_count(&self) -> usize {
        self.primitives.iter().map(|p| p.positions.len()).sum()
    }

    pub fn triangle_count(&self) -> usize {
        self.primitives.iter().map(|p| p.indices.len() / 3).sum()
    }

    pub fn primitive_count(&self) -> usize {
        self.primitives.len()
    }

    /// 按骨骼/节点名（忽略大小写）查询其在归一化模型空间中的位姿矩阵
    pub fn bone_transform(&self, bone_name: &str) -> Option<Mat4> {
        self.bone_transforms
            .get(&bone_name.trim().to_ascii_lowercase())
            .copied()
    }

    /// 将原始 glTF 世界空间中的骨骼矩阵按当前资产的 `(normalize_center, normalize_scale)`
    /// 转换为归一化空间刚体位姿矩阵（平移归一化，缩放保持 `1.0`，与 `from_glb_bytes` 契约一致）。
    pub(crate) fn set_posed_bone_transform(&mut self, bone_name: &str, world_mat: Mat4) {
        let trimmed = bone_name.trim();
        if trimmed.is_empty() {
            return;
        }
        let (_, rot, trans) = world_mat.to_scale_rotation_translation();
        let norm_t = (trans - self.normalize_center) * self.normalize_scale;
        let norm_mat = Mat4::from_scale_rotation_translation(Vec3::ONE, rot.normalize(), norm_t);
        self.bone_transforms
            .insert(trimmed.to_ascii_lowercase(), norm_mat);
    }

    /// 返回资产中已解析到的全部 Morph Target 名称列表（已排序）
    pub fn morph_target_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.available_morph_names.iter().cloned().collect();
        names.sort();
        names
    }
}

fn decode_png_to_texture(bytes: &[u8]) -> Result<DecodedTexture, Scene3dError> {
    let dyn_img =
        image::load_from_memory(bytes).map_err(|e| Scene3dError::TextureDecode(e.to_string()))?;
    let rgba = dyn_img.to_rgba8();
    Ok(DecodedTexture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

fn is_view_morph_name(name: &str) -> bool {
    name.starts_with("vd_g_")
        || name.starts_with("vd_yaw_")
        || name.starts_with("vd_pitch_")
        || name.starts_with("vd_diag_")
        || name.starts_with("vd_eye_far_")
        || name.starts_with("vd_mouth_shift_")
}

#[inline]
fn sample_skin_mat(skin_mats: &[Mat4], joints: [u16; 4], weights: [f32; 4]) -> Mat4 {
    let mut sum = Mat4::ZERO;
    let mut w_sum = 0.0f32;
    for k in 0..4 {
        let w = weights[k];
        if w <= 1e-6 {
            continue;
        }
        if let Some(&m) = skin_mats.get(joints[k] as usize) {
            sum += m * w;
            w_sum += w;
        }
    }
    if w_sum > 1e-6 { sum } else { Mat4::IDENTITY }
}

fn compute_vertex_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 < positions.len() && i1 < positions.len() && i2 < positions.len() {
            let n = (positions[i1] - positions[i0]).cross(positions[i2] - positions[i0]);
            acc[i0] += n;
            acc[i1] += n;
            acc[i2] += n;
        }
    }
    acc.into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Z))
        .collect()
}

fn compute_welded_smooth_normals(positions: &[Vec3], normals: &[Vec3]) -> Vec<Vec3> {
    let mut welded: HashMap<[i32; 3], Vec3> = HashMap::with_capacity(positions.len());
    for (p, n) in positions.iter().zip(normals.iter()) {
        let key = [
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        ];
        *welded.entry(key).or_insert(Vec3::ZERO) += *n;
    }
    positions
        .iter()
        .zip(normals.iter())
        .map(|(p, n)| {
            let key = [
                (p.x * 10_000.0).round() as i32,
                (p.y * 10_000.0).round() as i32,
                (p.z * 10_000.0).round() as i32,
            ];
            welded
                .get(&key)
                .copied()
                .and_then(|v| v.try_normalize())
                .unwrap_or(*n)
        })
        .collect()
}

// ============================================================================
// 多子层纹理栈与快速重合成
// ============================================================================

/// 3D 模型表面自绘子层（UV 空间 Straight-Alpha ARGB8888 纹理）
#[derive(Debug, Clone)]
pub struct Scene3dPaintSublayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    /// 编辑锁定标志（开启时禁止常规/橡皮擦笔刷修改）
    pub locked: bool,
    /// 角色模板底绘锁定标志（作为模板加载的基准底绘子层标记为 `true`）
    pub base_locked: bool,
    pub width: u32,
    pub height: u32,
    /// ARGB8888 (`0xAARRGGBB`)，默认全透明 `0`
    pub pixels: Arc<Vec<u32>>,
}

impl Scene3dPaintSublayer {
    pub fn new_empty(
        id: impl Into<String>,
        name: impl Into<String>,
        width: u32,
        height: u32,
    ) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            id: id.into(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            base_locked: false,
            width,
            height,
            pixels: Arc::new(vec![0u32; len]),
        }
    }

    /// 构造带锁定的角色模板底绘子层（`locked = true` 且 `base_locked = true`）
    pub fn new_locked_base(
        id: impl Into<String>,
        name: impl Into<String>,
        width: u32,
        height: u32,
        pixels: Arc<Vec<u32>>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: true,
            base_locked: true,
            width,
            height,
            pixels,
        }
    }
}

/// 标准 Straight-Alpha Porter-Duff Over 合成多张自绘子层，支持局部脏区更新。
///
/// `dirty_rect` 格式为 `(x, y, width, height)`；为 `None` 时执行全图合成。
pub fn composite_paint_sublayers(
    layers: &[Scene3dPaintSublayer],
    w: u32,
    h: u32,
    dirty_rect: Option<(u32, u32, u32, u32)>,
    out: &mut Vec<u32>,
) {
    let total = (w as usize).saturating_mul(h as usize);
    if total == 0 {
        out.clear();
        return;
    }

    let full_reset = out.len() != total;
    if full_reset {
        out.clear();
        out.resize(total, 0);
    }

    let (rx, ry, rw, rh) = if full_reset {
        (0, 0, w, h)
    } else if let Some((x, y, rw, rh)) = dirty_rect {
        let x0 = x.min(w);
        let y0 = y.min(h);
        let x1 = x0.saturating_add(rw).min(w);
        let y1 = y0.saturating_add(rh).min(h);
        (x0, y0, x1 - x0, y1 - y0)
    } else {
        (0, 0, w, h)
    };

    if rw == 0 || rh == 0 {
        return;
    }

    // 先清零目标脏区
    if !full_reset {
        for py in ry..(ry + rh) {
            let row = (py as usize) * (w as usize);
            out[row + rx as usize..row + (rx + rw) as usize].fill(0);
        }
    }

    // 按从底到顶顺序做 Porter-Duff Over
    for layer in layers {
        if !layer.visible || layer.opacity <= 1e-4 || layer.width == 0 || layer.height == 0 {
            continue;
        }
        let expected_len = (layer.width as usize).saturating_mul(layer.height as usize);
        if layer.pixels.len() < expected_len {
            continue;
        }
        let op = layer.opacity.clamp(0.0, 1.0);
        let same_size = layer.width == w && layer.height == h;
        let src = layer.pixels.as_slice();

        if same_size {
            for py in ry..(ry + rh) {
                let row = (py as usize) * (w as usize);
                for px in rx..(rx + rw) {
                    let idx = row + px as usize;
                    let s = src[idx];
                    if (s >> 24) == 0 {
                        continue;
                    }
                    let d = out[idx];
                    out[idx] = porter_duff_over_argb(d, s, op);
                }
            }
        } else {
            let sx_scale = layer.width as f32 / w as f32;
            let sy_scale = layer.height as f32 / h as f32;
            for py in ry..(ry + rh) {
                let sy = ((py as f32 + 0.5) * sy_scale).floor() as u32;
                let sy = sy.min(layer.height - 1);
                let srow = (sy as usize) * (layer.width as usize);
                let drow = (py as usize) * (w as usize);
                for px in rx..(rx + rw) {
                    let sx = ((px as f32 + 0.5) * sx_scale).floor() as u32;
                    let sx = sx.min(layer.width - 1);
                    let s = src[srow + sx as usize];
                    if (s >> 24) == 0 {
                        continue;
                    }
                    let idx = drow + px as usize;
                    out[idx] = porter_duff_over_argb(out[idx], s, op);
                }
            }
        }
    }
}

// ============================================================================
// 相机、渲染参数与紧凑 Surface G-Buffer
// ============================================================================

/// 3D 图层相机参数
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scene3dCamera {
    /// 水平旋转角（度；0 = 正面 +Z）
    pub yaw_deg: f32,
    /// 俯仰角（度；正值仰视、负值俯视，与 `anime_pose` 保持一致）
    pub pitch_deg: f32,
    /// 镜头滚转角（度）
    #[serde(default)]
    pub roll_deg: f32,
    /// 垂直视场角（度，默认 35，范围 15..=85）
    #[serde(default = "default_fov_deg")]
    pub fov_deg: f32,
    /// 相机到模型中心距离（默认 2.6，数值越小画面越大）
    #[serde(default = "default_camera_distance")]
    pub distance: f32,
    /// 画布水平偏移（像素，正值模型向右移）
    #[serde(default)]
    pub pan_x: f32,
    /// 画布垂直偏移（像素，正值模型向下移）
    #[serde(default)]
    pub pan_y: f32,
    /// 额外模型缩放倍率（默认 1.0）
    #[serde(default = "default_model_scale")]
    pub model_scale: f32,
    /// 漫画透视纵深夸大强度（`0.0..=1.0`，默认 `0.0`）
    #[serde(default)]
    pub manga_perspective: f32,
}

impl Default for Scene3dCamera {
    fn default() -> Self {
        Self {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            fov_deg: 35.0,
            distance: 2.6,
            pan_x: 0.0,
            pan_y: 0.0,
            model_scale: 1.0,
            manga_perspective: 0.0,
        }
    }
}

impl Scene3dCamera {
    pub fn from_preset(preset: &Scene3dCameraPreset) -> Self {
        Self {
            yaw_deg: preset.yaw_deg,
            pitch_deg: preset.pitch_deg,
            roll_deg: preset.roll_deg,
            fov_deg: preset.fov_deg,
            distance: preset.distance,
            pan_x: preset.pan_x,
            pan_y: preset.pan_y,
            model_scale: 1.0,
            manga_perspective: 0.0,
        }
    }
}

/// PBR 与通用材质覆写参数（支持 `Realistic` GGX / `Phong` / `Gouraud` / `Cel` 及半透明渲染）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scene3dMaterialOverride {
    #[serde(default = "default_white_rgb")]
    pub base_color: [f32; 3],
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default)]
    pub glow_color: [f32; 3],
    #[serde(default)]
    pub glow_strength: f32,
    #[serde(default = "default_one")]
    pub ao_strength: f32,
    #[serde(default = "default_one")]
    pub normal_strength: f32,
    #[serde(default = "default_white_rgb")]
    pub specular_color: [f32; 3],
}

impl Default for Scene3dMaterialOverride {
    fn default() -> Self {
        Self {
            base_color: [1.0, 1.0, 1.0],
            opacity: 1.0,
            roughness: 0.55,
            metallic: 0.0,
            glow_color: [0.0, 0.0, 0.0],
            glow_strength: 0.0,
            ao_strength: 1.0,
            normal_strength: 1.0,
            specular_color: [1.0, 1.0, 1.0],
        }
    }
}

/// 3D 图层完整渲染参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene3dRenderParams {
    pub camera: Scene3dCamera,
    pub shading_mode: Scene3dShadingMode,
    /// 复用 0..6 光照预设：0=Sun, 1=Studio, 2=Backlight, 3=TopDrama, 4=Moonlight, 5=NeonDual
    pub light_preset: u8,
    pub sun_time_hours: f32,
    pub light_azimuth_deg: f32,
    pub light_elevation_deg: f32,
    pub follow_camera_light: bool,
    pub ambient_strength: f32,
    pub rim_strength: f32,
    pub cel_threshold: f32,
    pub show_outline: bool,
    pub outline_width: f32,
    pub outline_argb: u32,
    pub show_base_texture: bool,
    #[serde(default = "default_true")]
    pub show_shading: bool,
    pub view_morph_enabled: bool,
    pub view_morph_strength: f32,
    pub guide_mode: Scene3dGuideMode,
    pub guide_opacity: f32,
    pub guide_above_paint: bool,
    pub symmetry_x: bool,
    /// 9 风格预设 Face Mixer
    #[serde(default)]
    pub face_mixer: Scene3dFaceMixer,
    /// 7 部位五官精细调节与独立头颈转向
    #[serde(default)]
    pub facial_features: Scene3dFacialFeatures,
    /// 主平行光开关、颜色与强度
    #[serde(default = "default_true")]
    pub key_light_enabled: bool,
    #[serde(default = "default_white_rgb")]
    pub key_light_color: [f32; 3],
    #[serde(default = "default_one")]
    pub key_light_intensity: f32,
    /// 副平行光开关、方位角、仰角、颜色与强度
    #[serde(default)]
    pub fill_light_enabled: bool,
    #[serde(default = "default_fill_azimuth")]
    pub fill_light_azimuth_deg: f32,
    #[serde(default = "default_fill_elevation")]
    pub fill_light_elevation_deg: f32,
    #[serde(default = "default_fill_color")]
    pub fill_light_color: [f32; 3],
    #[serde(default = "default_fill_intensity")]
    pub fill_light_intensity: f32,
    /// 局部正交 512×512 Shadow Map 自阴影开关与参数
    #[serde(default)]
    pub cast_shadows: bool,
    #[serde(default = "default_shadow_softness")]
    pub shadow_softness: f32,
    #[serde(default = "default_shadow_strength")]
    pub shadow_strength: f32,
    /// PBR 与通用材质覆写
    #[serde(default)]
    pub material: Scene3dMaterialOverride,
    /// 参考线细分控制：中轴线
    #[serde(default = "default_true")]
    pub guide_show_center_line: bool,
    /// 参考线细分控制：正侧面交界与鼻唇块面
    #[serde(default = "default_true")]
    pub guide_show_plane_break: bool,
    /// 参考线细分控制：颈部块面
    #[serde(default = "default_true")]
    pub guide_show_neck_planes: bool,
    /// 二分（Notan）亮暗切分阈值（默认 0.35）
    #[serde(default = "default_notan_threshold")]
    pub notan_threshold: f32,
    /// 线稿（LineArt）墨线宽度（输出像素，默认 1.5）
    #[serde(default = "default_line_width")]
    pub line_width: f32,
    /// 线稿（LineArt）法线折痕阈值角度（度，默认 12.0）
    #[serde(default = "default_line_threshold_deg")]
    pub line_threshold_deg: f32,
    /// 线稿（LineArt）是否叠加 2/3 阶明暗（默认 false）
    #[serde(default)]
    pub line_shade: bool,
    /// 线稿（LineArt）叠加明暗阶数（2 或 3，默认 2）
    #[serde(default = "default_toon_steps")]
    pub toon_steps: u8,
}

impl Scene3dRenderParams {
    /// 提取共享风格化着色参数（供 Notan 与 LineArt 通路使用）。
    #[inline]
    pub fn stylized_params(&self) -> StylizedShadingParams {
        StylizedShadingParams {
            notan_threshold: self.notan_threshold,
            line_width: self.line_width,
            line_threshold_deg: self.line_threshold_deg,
            line_shade: self.line_shade,
            toon_steps: self.toon_steps,
        }
    }
}

impl Default for Scene3dRenderParams {
    fn default() -> Self {
        Self {
            camera: Scene3dCamera::default(),
            shading_mode: Scene3dShadingMode::Cel,
            light_preset: 1, // Studio 柔光作为通用 3D 绘制默认光最清晰稳定
            sun_time_hours: 10.5,
            light_azimuth_deg: 36.0,
            light_elevation_deg: 28.0,
            follow_camera_light: false,
            ambient_strength: 0.48,
            rim_strength: 0.35,
            cel_threshold: 0.05,
            show_outline: true,
            outline_width: 1.35,
            outline_argb: 0xFF26212B,
            show_base_texture: true,
            show_shading: true,
            view_morph_enabled: true,
            view_morph_strength: 1.0,
            guide_mode: Scene3dGuideMode::Off,
            guide_opacity: 0.65,
            guide_above_paint: true,
            symmetry_x: false,
            face_mixer: Scene3dFaceMixer::default(),
            facial_features: Scene3dFacialFeatures::default(),
            key_light_enabled: true,
            key_light_color: default_white_rgb(),
            key_light_intensity: default_one(),
            fill_light_enabled: false,
            fill_light_azimuth_deg: default_fill_azimuth(),
            fill_light_elevation_deg: default_fill_elevation(),
            fill_light_color: default_fill_color(),
            fill_light_intensity: default_fill_intensity(),
            cast_shadows: false,
            shadow_softness: default_shadow_softness(),
            shadow_strength: default_shadow_strength(),
            material: Scene3dMaterialOverride::default(),
            guide_show_center_line: true,
            guide_show_plane_break: true,
            guide_show_neck_planes: true,
            notan_threshold: default_notan_threshold(),
            line_width: default_line_width(),
            line_threshold_deg: default_line_threshold_deg(),
            line_shade: false,
            toon_steps: default_toon_steps(),
        }
    }
}

/// 紧凑 G-Buffer 单像素表面记录
#[derive(Debug, Clone, Copy, Default)]
pub struct Scene3dGBufferPixel {
    /// 0=背景未命中, 1=命中模型表面或描边
    pub hit: u8,
    /// 0=模型表面, 1=Inverted-Hull 描边像素
    pub is_outline: u8,
    /// 所属场景图节点索引（单节点恒为 0）
    pub node_index: u16,
    /// 底模未受光照的 RGB8 颜色（含材质贴图/baseColorFactor/着色模式基底色）
    pub base_rgb: [u8; 3],
    /// 表面 UV 坐标
    pub u: f32,
    pub v: f32,
    /// NDC 深度（-1..1）
    pub depth: f32,
    /// 视线夹角余弦 `N·V`
    pub ndotv: f32,
    /// 世界空间单位表面法线（供 G-Buffer LT 转换折痕检测使用）
    pub normal: [f32; 3],
    /// 乘性光照因子 RGB（直接作用于 base + paint + guide）
    pub light_rgb: [f32; 3],
    /// 加性光照分量 RGB（边缘光、高光、底面反光、自发光）
    pub add_rgb: [f32; 3],
    /// 已预计算（已乘 guide_opacity）的参考线 Straight-Alpha ARGB8888
    pub guide_argb: u32,
    /// 描边颜色 ARGB8888
    pub outline_argb: u32,
}

/// 单个 Primitive 在当前帧变换后的几何缓存（供抬笔 UV 回投使用）
#[derive(Debug, Clone)]
pub struct TransformedPrimitiveCache {
    pub double_sided: bool,
    /// 归一化模型空间局部坐标（已应用视角 Morph；对称轴为局部 `X = 0`）
    pub positions_local: Vec<Vec3>,
    /// 世界空间坐标（已乘 `model_scale`）
    pub positions_world: Vec<Vec3>,
    /// 归一化模型空间局部法线
    pub normals_local: Vec<Vec3>,
    /// 世界空间法线
    pub normals_world: Vec<Vec3>,
    /// 顶点 UV
    pub uvs: Vec<Vec2>,
    /// 屏幕像素坐标 `(sx, sy)`
    pub screen_xy: Vec<Vec2>,
    /// 裁剪空间 `1 / w`
    pub inv_w: Vec<f32>,
    /// NDC 深度
    pub depths: Vec<f32>,
    /// 三角形索引
    pub indices: Vec<u32>,
}

/// 当前帧的完整变换几何与相机矩阵缓存
#[derive(Debug, Clone)]
pub struct TransformedSurfaceCache {
    pub primitives: Vec<TransformedPrimitiveCache>,
    pub view: Mat4,
    pub proj: Mat4,
    pub view_proj: Mat4,
    pub model_mat: Mat4,
    pub cam_pos: Vec3,
    pub canvas_w: u32,
    pub canvas_h: u32,
}

/// 紧凑 Surface G-Buffer（仅分配可见模型包围盒 `bbox` 像素，避免 4K 全屏大内存分配）
#[derive(Debug, Clone)]
pub struct Scene3dGBuffer {
    pub canvas_w: u32,
    pub canvas_h: u32,
    /// 模型可见屏幕包围盒 `(x, y, width, height)`
    pub bbox: (u32, u32, u32, u32),
    /// 长度为 `bbox.2 * bbox.3` 的紧凑像素缓存
    pub pixels: Vec<Scene3dGBufferPixel>,
    /// 本帧变换后的 3D 表面与相机缓存
    pub surface: TransformedSurfaceCache,
}

impl Scene3dGBuffer {
    #[inline]
    pub fn get(&self, x: u32, y: u32) -> Option<&Scene3dGBufferPixel> {
        let (bx, by, bw, bh) = self.bbox;
        if bw == 0 || bh == 0 || x < bx || y < by || x >= bx + bw || y >= by + bh {
            return None;
        }
        let lx = x - bx;
        let ly = y - by;
        self.pixels.get((ly * bw + lx) as usize)
    }

    /// 返回当前 G-Buffer 已命中的总像素数（便于测试与统计）。
    pub fn hit_pixel_count(&self) -> usize {
        self.pixels.iter().filter(|p| p.hit != 0).count()
    }
}

/// 单帧渲染完整输出
#[derive(Debug, Clone)]
pub struct Scene3dFrameOutput {
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub bbox: (u32, u32, u32, u32),
    /// 全画布透明底 ARGB8888 渲染结果（长度 = `canvas_w * canvas_h`）
    pub canvas_argb: Vec<u32>,
    pub gbuffer: Scene3dGBuffer,
}

#[derive(Clone, Copy)]
pub(crate) struct CameraMatrices {
    pub(crate) cam_pos: Vec3,
    pub(crate) cam_dir: Vec3,
    pub(crate) view: Mat4,
    pub(crate) proj: Mat4,
    pub(crate) view_proj: Mat4,
    pub(crate) fov_rad: f32,
}

pub(crate) fn compute_camera_matrices(
    camera: &Scene3dCamera,
    canvas_w: u32,
    canvas_h: u32,
) -> CameraMatrices {
    let w = canvas_w.max(1) as f32;
    let h = canvas_h.max(1) as f32;
    let base_dist = camera.distance.clamp(0.35, 25.0);
    let base_fov_deg = camera.fov_deg.clamp(15.0, 85.0);
    let mp = camera.manga_perspective.clamp(0.0, 1.0);

    let (eff_fov_rad, eff_dist, z_exag_mat) = if mp <= 1e-5 {
        (base_fov_deg.to_radians(), base_dist, Mat4::IDENTITY)
    } else {
        // 漫画透视：Dolly-Zoom 广角拉焦（主体中心画面占比保持稳定，近处剧烈放大）+ 可逆视图 Z 纵深拉伸
        let eff_fov_deg = (base_fov_deg + mp * 44.0).clamp(15.0, 118.0);
        let base_tan = (base_fov_deg.to_radians() * 0.5).tan();
        let eff_tan = (eff_fov_deg.to_radians() * 0.5).tan();
        let dist_dolly = (base_dist * (base_tan / eff_tan.max(1e-4))).max(0.55);
        let z_stretch = 1.0 + mp * 0.35;
        let z_mat = Mat4::from_translation(Vec3::new(0.0, 0.0, -dist_dolly))
            * Mat4::from_scale(Vec3::new(1.0, 1.0, z_stretch))
            * Mat4::from_translation(Vec3::new(0.0, 0.0, dist_dolly));
        (eff_fov_deg.to_radians(), dist_dolly, z_mat)
    };

    let yaw_r = camera.yaw_deg.to_radians();
    let pitch_r = camera.pitch_deg.clamp(-84.0, 84.0).to_radians();
    let roll_r = camera.roll_deg.to_radians();
    let cp = pitch_r.cos();
    let cam_dir = Vec3::new(cp * yaw_r.sin(), -pitch_r.sin(), cp * yaw_r.cos()).normalize();
    let cam_pos = cam_dir * eff_dist;

    let right = Vec3::Y.cross(cam_dir).normalize_or_zero();
    let right = if right.length_squared() > 1e-6 {
        right
    } else {
        Vec3::X
    };
    let up0 = cam_dir.cross(right).normalize_or_zero();
    let up = (up0 * roll_r.cos() + right * roll_r.sin()).normalize_or_zero();

    let view = Mat4::look_at_rh(cam_pos, Vec3::ZERO, up);
    let aspect = w / h;
    let base_proj = Mat4::perspective_rh(eff_fov_rad, aspect, 0.05, 60.0);
    // 画布像素平移作为主点偏移编码进投影矩阵，确保光栅化/回投/透视尺共用严格同一 view_proj
    let pan_mat = Mat4::from_translation(Vec3::new(
        camera.pan_x * 2.0 / w,
        -camera.pan_y * 2.0 / h,
        0.0,
    ));
    let proj = pan_mat * base_proj * z_exag_mat;
    let view_proj = proj * view;

    CameraMatrices {
        cam_pos,
        cam_dir,
        view,
        proj,
        view_proj,
        fov_rad: eff_fov_rad,
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ResolvedDualLights {
    pub(crate) base: ResolvedAnimeLighting,
    pub(crate) key_enabled: bool,
    pub(crate) key_dir: Vec3,
    pub(crate) key_color: Vec3,
    pub(crate) fill_enabled: bool,
    pub(crate) fill_dir: Vec3,
    pub(crate) fill_color: Vec3,
}

pub(crate) fn resolve_scene3d_dual_lights(
    params: &Scene3dRenderParams,
    cam_dir: Vec3,
) -> ResolvedDualLights {
    let preset = match params.light_preset {
        0 => AnimeLightingPreset::Sun,
        1 => AnimeLightingPreset::Studio,
        2 => AnimeLightingPreset::Backlight,
        3 => AnimeLightingPreset::TopDrama,
        4 => AnimeLightingPreset::Moonlight,
        _ => AnimeLightingPreset::NeonDual,
    };
    let mut ap = AnimePoseRenderParams::default();
    ap.lighting_preset = preset;
    ap.sun_time_hours = params.sun_time_hours;
    ap.light_azimuth_deg = params.light_azimuth_deg;
    ap.light_elevation_deg = params.light_elevation_deg;
    ap.follow_camera_light = params.follow_camera_light;
    ap.ambient_strength = params.ambient_strength;
    ap.rim_strength = params.rim_strength;
    ap.cel_threshold = params.cel_threshold;
    let base = resolve_anime_lighting(&ap, cam_dir);

    let key_enabled = params.key_light_enabled && params.key_light_intensity > 1e-4;
    let key_tint = Vec3::from_array(params.key_light_color).clamp(Vec3::ZERO, Vec3::splat(4.0));
    let key_int = params.key_light_intensity.clamp(0.0, 4.0);
    let key_color = if key_enabled {
        base.key_color * key_tint * key_int
    } else {
        Vec3::ZERO
    };

    let fill_enabled = params.fill_light_enabled && params.fill_light_intensity > 1e-4;
    let fill_dir = if fill_enabled {
        let az = params.fill_light_azimuth_deg.to_radians();
        let el = params
            .fill_light_elevation_deg
            .clamp(-85.0, 85.0)
            .to_radians();
        let ce = el.cos();
        let local_d = Vec3::new(ce * az.sin(), el.sin(), ce * az.cos()).normalize_or_zero();
        if params.follow_camera_light {
            let fwd = cam_dir.normalize_or_zero();
            let right = Vec3::Y.cross(fwd).normalize_or_zero();
            let right = if right.length_squared() > 1e-6 {
                right
            } else {
                Vec3::X
            };
            let up = fwd.cross(right).normalize_or_zero();
            (right * local_d.x + up * local_d.y + fwd * local_d.z).normalize_or_zero()
        } else {
            local_d
        }
    } else {
        Vec3::Y
    };
    let fill_color = if fill_enabled {
        Vec3::from_array(params.fill_light_color).clamp(Vec3::ZERO, Vec3::splat(4.0))
            * params.fill_light_intensity.clamp(0.0, 4.0)
    } else {
        Vec3::ZERO
    };

    ResolvedDualLights {
        base,
        key_enabled,
        key_dir: base.key_dir,
        key_color,
        fill_enabled,
        fill_dir,
        fill_color,
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct RasterVert {
    pub(crate) view_pos: Vec3,
    pub(crate) screen_xy: Vec2,
    pub(crate) inv_w: f32,
    pub(crate) depth: f32,
    pub(crate) local_pos: Vec3,
    pub(crate) world_pos: Vec3,
    pub(crate) world_normal: Vec3,
    pub(crate) uv: Vec2,
    pub(crate) head_norm_pos: Vec3,
    pub(crate) head_mask: f32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OutlineRasterVert {
    pub(crate) screen_xy: Vec2,
    pub(crate) depth: f32,
    pub(crate) mask: f32,
}

pub(crate) const SCENE3D_BAND_H: u32 = 16;

pub(crate) const VIS_MISS: u32 = u32::MAX;
pub(crate) const VIS_OUTLINE: u32 = u32::MAX - 1;

pub(crate) struct BandVisScratch {
    pub(crate) depth: Vec<f32>,
    pub(crate) tri_id: Vec<u32>,
    pub(crate) w0: Vec<f32>,
    pub(crate) w1: Vec<f32>,
}

impl BandVisScratch {
    pub(crate) fn new() -> Self {
        Self {
            depth: Vec::new(),
            tri_id: Vec::new(),
            w0: Vec::new(),
            w1: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn reset(&mut self, len: usize) {
        if self.depth.len() < len {
            self.depth.resize(len, f32::INFINITY);
            self.tri_id.resize(len, VIS_MISS);
            self.w0.resize(len, 0.0);
            self.w1.resize(len, 0.0);
        }
        self.depth[..len].fill(f32::INFINITY);
        self.tri_id[..len].fill(VIS_MISS);
    }
}

thread_local! {
    pub(crate) static SCENE3D_BAND_SCRATCH: std::cell::RefCell<BandVisScratch> =
        std::cell::RefCell::new(BandVisScratch::new());
}

/// 填充单个 Y-band 的 L2 驻留 Visibility Buffer：
/// Pass 1 正面表面深度+可见性（零着色开销），Pass 2 Inverted-Hull 描边 Early-Z。
#[inline]
pub(crate) fn rasterize_band_visibility(
    band_idx: u32,
    prepared: &PreparedScene3dFrame,
    binned: &BinnedSceneTriangles,
    scratch: &mut BandVisScratch,
) -> usize {
    rasterize_band_visibility_bbox(band_idx, prepared.bbox, prepared, binned, scratch)
}

/// 在指定 `bbox`（支持 `1×` 或 `2×` 超采样坐标空间）内填充单个 Y-band Visibility Buffer。
#[inline]
pub(crate) fn rasterize_band_visibility_bbox(
    band_idx: u32,
    bbox: (u32, u32, u32, u32),
    prepared: &PreparedScene3dFrame,
    binned: &BinnedSceneTriangles,
    scratch: &mut BandVisScratch,
) -> usize {
    let (bx0, by0, bw, bh) = bbox;
    let ly_start = band_idx * SCENE3D_BAND_H;
    let ly_end = (ly_start + SCENE3D_BAND_H).min(bh);
    if ly_start >= ly_end {
        return 0;
    }
    let rows_in_band = (ly_end - ly_start) as usize;
    let band_pixels = rows_in_band * (bw as usize);
    scratch.reset(band_pixels);

    let py_start = by0 + ly_start;
    let py_end = by0 + ly_end;
    let band_depth = &mut scratch.depth[..band_pixels];
    let band_tri = &mut scratch.tri_id[..band_pixels];
    let band_w0 = &mut scratch.w0[..band_pixels];
    let band_w1 = &mut scratch.w1[..band_pixels];

    // Pass 1：正面表面深度与可见性写入（零着色开销）
    for &tri_idx in &binned.surf_bins[band_idx as usize] {
        let tri = &binned.surf_tris[tri_idx as usize];
        let vs = &prepared.draw_prims[tri.p_idx as usize].verts;
        let d0 = vs[tri.i0 as usize].depth;
        let d1 = vs[tri.i1 as usize].depth;
        let d2 = vs[tri.i2 as usize].depth;

        let y0_c = tri.min_y.max(py_start as i32);
        let y1_c = tri.max_y.min(py_end as i32 - 1);
        let fx_start = tri.min_x as f32 + 0.5;

        for py in y0_c..=y1_c {
            let fy = py as f32 + 0.5;
            let local_row = (py as u32 - py_start) * bw;
            let mut w0 = ((tri.sx1 - fx_start) * (tri.sy2 - fy)
                - (tri.sx2 - fx_start) * (tri.sy1 - fy))
                * tri.inv_area;
            let mut w1 = ((tri.sx2 - fx_start) * (tri.sy0 - fy)
                - (tri.sx0 - fx_start) * (tri.sy2 - fy))
                * tri.inv_area;
            let mut entered = false;

            for px in tri.min_x..=tri.max_x {
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    entered = true;
                    let z = w0 * d0 + w1 * d1 + w2 * d2;
                    if z >= -1.0 && z <= 1.0 {
                        let di = (local_row + (px as u32 - bx0)) as usize;
                        if z < band_depth[di] {
                            band_depth[di] = z;
                            band_tri[di] = tri_idx;
                            band_w0[di] = w0;
                            band_w1[di] = w1;
                        }
                    }
                } else if entered {
                    break;
                }
                w0 += tri.dw0_dx;
                w1 += tri.dw1_dx;
            }
        }
    }

    // Pass 2：Inverted-Hull 描边（利用正面深度 Early-Z 拒绝 95%+ 内部像素）
    if prepared.outline_px > 0.05 {
        for &tri_idx in &binned.outline_bins[band_idx as usize] {
            let tri = &binned.outline_tris[tri_idx as usize];
            let y0_c = tri.min_y.max(py_start as i32);
            let y1_c = tri.max_y.min(py_end as i32 - 1);
            let fx_start = tri.min_x as f32 + 0.5;

            for py in y0_c..=y1_c {
                let fy = py as f32 + 0.5;
                let local_row = (py as u32 - py_start) * bw;
                let mut w0 = ((tri.sx1 - fx_start) * (tri.sy2 - fy)
                    - (tri.sx2 - fx_start) * (tri.sy1 - fy))
                    * tri.inv_area;
                let mut w1 = ((tri.sx2 - fx_start) * (tri.sy0 - fy)
                    - (tri.sx0 - fx_start) * (tri.sy2 - fy))
                    * tri.inv_area;
                let mut entered = false;

                for px in tri.min_x..=tri.max_x {
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                        entered = true;
                        let z = w0 * tri.d0 + w1 * tri.d1 + w2 * tri.d2;
                        if z >= -1.0 && z <= 1.0 {
                            let di = (local_row + (px as u32 - bx0)) as usize;
                            if z < band_depth[di] {
                                band_depth[di] = z;
                                band_tri[di] = VIS_OUTLINE;
                            }
                        }
                    } else if entered {
                        break;
                    }
                    w0 += tri.dw0_dx;
                    w1 += tri.dw1_dx;
                }
            }
        }
    }

    band_pixels
}

pub(crate) struct PrimDrawData {
    pub(crate) node_index: u16,
    pub(crate) prim_index: usize,
    pub(crate) is_head: bool,
    pub(crate) double_sided: bool,
    pub(crate) texture_index: Option<usize>,
    pub(crate) base_color_factor: [f32; 4],
    pub(crate) verts: Vec<RasterVert>,
    pub(crate) outline_verts: Vec<OutlineRasterVert>,
    /// 仅在 `Scene3dShadingMode::Gouraud` 下填充，其余模式为空切片零内存开销
    pub(crate) gouraud_lights: Vec<Vec3>,
}

pub(crate) struct PreparedScene3dFrame {
    pub(crate) cam: CameraMatrices,
    pub(crate) dual_lights: ResolvedDualLights,
    pub(crate) shadow_map: Option<Scene3dShadowMap>,
    pub(crate) head_center_world: Vec3,
    pub(crate) head_forward: Vec3,
    pub(crate) outline_px: f32,
    pub(crate) r_dot_l: f32,
    pub(crate) sdf_edge: f32,
    pub(crate) guide_ys: [f32; 4],
    pub(crate) guide_opacity: f32,
    pub(crate) sphere_strength: f32,
    pub(crate) material_alpha_u32: u32,
    pub(crate) has_material_tint: bool,
    pub(crate) material_base_color: Vec3,
    pub(crate) has_normal_strength: bool,
    pub(crate) has_glow: bool,
    pub(crate) glow_rgb: Vec3,
    pub(crate) bbox: (u32, u32, u32, u32),
    pub(crate) draw_prims: Vec<PrimDrawData>,
    pub(crate) surface: Option<TransformedSurfaceCache>,
}

#[derive(Clone, Copy)]
pub(crate) struct BinnedSurfTri {
    pub(crate) p_idx: u32,
    pub(crate) i0: u32,
    pub(crate) i1: u32,
    pub(crate) i2: u32,
    pub(crate) sx0: f32,
    pub(crate) sy0: f32,
    pub(crate) sx1: f32,
    pub(crate) sy1: f32,
    pub(crate) sx2: f32,
    pub(crate) sy2: f32,
    pub(crate) inv_area: f32,
    pub(crate) dw0_dx: f32,
    pub(crate) dw1_dx: f32,
    pub(crate) normal_sign: f32,
    pub(crate) min_x: i32,
    pub(crate) max_x: i32,
    pub(crate) min_y: i32,
    pub(crate) max_y: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct BinnedOutlineTri {
    pub(crate) sx0: f32,
    pub(crate) sy0: f32,
    pub(crate) sx1: f32,
    pub(crate) sy1: f32,
    pub(crate) sx2: f32,
    pub(crate) sy2: f32,
    pub(crate) d0: f32,
    pub(crate) d1: f32,
    pub(crate) d2: f32,
    pub(crate) inv_area: f32,
    pub(crate) dw0_dx: f32,
    pub(crate) dw1_dx: f32,
    pub(crate) min_x: i32,
    pub(crate) max_x: i32,
    pub(crate) min_y: i32,
    pub(crate) max_y: i32,
}

pub(crate) struct BinnedSceneTriangles {
    pub(crate) surf_tris: Vec<BinnedSurfTri>,
    pub(crate) surf_bins: Vec<Vec<u32>>,
    pub(crate) outline_tris: Vec<BinnedOutlineTri>,
    pub(crate) outline_bins: Vec<Vec<u32>>,
}

#[inline]
pub(crate) fn material_opacity_alpha_u32(params: &Scene3dRenderParams) -> u32 {
    let op = params.material.opacity.clamp(0.0, 1.0);
    if op >= 0.999 {
        0xFF00_0000
    } else {
        let a = (op * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
        a << 24
    }
}

#[inline]
pub(crate) fn effective_outline_argb(params: &Scene3dRenderParams) -> u32 {
    let op = params.material.opacity.clamp(0.0, 1.0);
    if op >= 0.999 {
        params.outline_argb | 0xFF00_0000
    } else {
        let a = (op * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
        (a << 24) | (params.outline_argb & 0x00FF_FFFF)
    }
}

#[inline]
fn compute_gouraud_vertex_light(
    wn: Vec3,
    dual: &ResolvedDualLights,
    ambient_strength: f32,
) -> Vec3 {
    let hemi = wn.y * 0.5 + 0.5;
    let amb = dual
        .base
        .shadow_color
        .lerp(Vec3::new(0.88, 0.90, 0.95), hemi * 0.42)
        * (0.34 + 0.48 * ambient_strength.clamp(0.0, 1.0));
    let mut light = amb;
    if dual.key_enabled {
        let ndl = wn.dot(dual.key_dir).max(0.0);
        light += dual.key_color * (ndl * 0.88);
    }
    if dual.fill_enabled {
        let ndl2 = wn.dot(dual.fill_dir).max(0.0);
        light += dual.fill_color * (ndl2 * 0.78);
    }
    light
}

/// 变换单个资产的所有可见 Primitive（支持单节点快路径与多节点场景图通用世界变换矩阵），
/// 返回 `(min_sx, min_sy, max_sx, max_sy, world_min, world_max, eff_morph_strength)`。
#[allow(clippy::too_many_arguments)]
pub(crate) fn transform_asset_primitives_into(
    asset: &Scene3dAsset,
    node_index: u16,
    node_world_mat: Mat4,
    uniform_scale_fast: Option<f32>,
    hide_head_primitives: bool,
    apply_face_deform: bool,
    params: &Scene3dRenderParams,
    cam: &CameraMatrices,
    dual_lights: &ResolvedDualLights,
    cw: u32,
    ch: u32,
    outline_world_scale: f32,
    outline_enabled: bool,
    build_surface: bool,
    draw_prims: &mut Vec<PrimDrawData>,
    surface_prims: &mut Vec<TransformedPrimitiveCache>,
) -> (f32, f32, f32, f32, Vec3, Vec3, f32) {
    let wf = cw as f32;
    let hf = ch as f32;
    let view_rot = Mat3::from_mat4(cam.view);
    let linear_mat = Mat3::from_mat4(node_world_mat);
    let linear_det = linear_mat.determinant();
    let normal_mat = if uniform_scale_fast.is_some() {
        Mat3::IDENTITY
    } else if linear_det.abs() > 1e-8 {
        linear_mat.inverse().transpose()
    } else {
        linear_mat
    };
    let node_scale_approx = uniform_scale_fast.unwrap_or_else(|| {
        let sx = linear_mat.x_axis.length();
        let sy = linear_mat.y_axis.length();
        let sz = linear_mat.z_axis.length();
        ((sx + sy + sz) / 3.0).max(0.05)
    });

    let head_center_world = if let Some(s) = uniform_scale_fast {
        asset.head_info.center * s
    } else {
        node_world_mat.transform_point3(asset.head_info.center)
    };
    let head_radius_world = (asset.head_info.radius * node_scale_approx).max(0.05);
    let inv_head_radius = 1.0 / head_radius_world;
    let head_forward = if uniform_scale_fast.is_some() {
        asset.head_info.forward.normalize_or_zero()
    } else {
        (normal_mat * asset.head_info.forward).normalize_or_zero()
    };
    let head_right = if uniform_scale_fast.is_some() {
        asset.head_info.right.normalize_or_zero()
    } else {
        (normal_mat * asset.head_info.right).normalize_or_zero()
    };
    let head_up = if uniform_scale_fast.is_some() {
        asset.head_info.up.normalize_or_zero()
    } else {
        (normal_mat * asset.head_info.up).normalize_or_zero()
    };

    let cam_in_head = {
        let d = cam.cam_pos - head_center_world;
        Vec3::new(d.dot(head_right), d.dot(head_up), d.dot(head_forward))
    };
    let (head_yaw_deg, head_pitch_deg) = if cam_in_head.length_squared() > 1e-8 {
        let d = cam_in_head.normalize();
        let yaw = d.x.atan2(d.z).to_degrees();
        let horiz = d.x.hypot(d.z);
        let pitch = (-d.y).atan2(horiz).to_degrees();
        (yaw, pitch)
    } else {
        (0.0, 0.0)
    };

    let eff_morph_strength = if asset.has_view_morphs && params.view_morph_enabled {
        params.view_morph_strength.clamp(0.0, 1.5)
    } else {
        0.0
    };
    let mut morph_weights: HashMap<String, f32> = HashMap::new();
    if eff_morph_strength > 1e-4 {
        if asset.use_grid_6x7 {
            evaluate_grid_6x7_weights(
                head_yaw_deg,
                head_pitch_deg,
                eff_morph_strength,
                &mut morph_weights,
            );
        } else {
            evaluate_classic_rbf_weights(
                head_yaw_deg,
                head_pitch_deg,
                32.0,
                eff_morph_strength,
                &mut morph_weights,
            );
            evaluate_anime_feature_weights(
                head_yaw_deg,
                eff_morph_strength,
                0.25,
                0.85,
                &mut morph_weights,
            );
        }
    }

    // 2. 收集 Face Mixer (`style_*`) 与五官 (`feat_*`) Morph 权重 + 参数化变形上下文（全默认零值 fast-path 零开销）
    let (use_style_fallback, feat_cov) = if apply_face_deform
        && (!params.face_mixer.is_neutral() || !params.facial_features.is_neutral())
    {
        collect_face_and_feature_morph_weights(
            &params.face_mixer,
            &params.facial_features,
            &asset.available_morph_names,
            &mut morph_weights,
        )
    } else {
        (false, Default::default())
    };
    let deform_ctx = ParametricHeadDeformContext::build(
        apply_face_deform && asset.head_info.has_head,
        asset.head_info.center,
        asset.head_info.radius,
        asset.head_info.right,
        asset.head_info.up,
        asset.head_info.forward,
        asset.head_info.face_guide_norm_ys,
        &params.face_mixer,
        &params.facial_features,
        use_style_fallback,
        feat_cov,
    );

    let has_head = asset.head_info.has_head;
    let is_gouraud = params.show_shading && params.shading_mode == Scene3dShadingMode::Gouraud;
    let track_world_bbox = needs_stylized_shadow_map(params)
        || needs_material_shadow_map(params, dual_lights.key_enabled);

    let mut min_sx = f32::INFINITY;
    let mut min_sy = f32::INFINITY;
    let mut max_sx = f32::NEG_INFINITY;
    let mut max_sy = f32::NEG_INFINITY;
    let mut w_min = Vec3::splat(f32::INFINITY);
    let mut w_max = Vec3::splat(f32::NEG_INFINITY);

    for (prim_index, prim) in asset.primitives.iter().enumerate() {
        if hide_head_primitives && prim.is_head {
            continue;
        }
        let mut active_morphs: Vec<(&str, &MorphTargetData, f32)> = if morph_weights.is_empty() {
            Vec::new()
        } else {
            morph_weights
                .iter()
                .filter_map(|(name, &wt)| {
                    if wt.abs() > 1e-4 {
                        prim.morphs.get(name).map(|m| (name.as_str(), m, wt))
                    } else {
                        None
                    }
                })
                .collect()
        };
        // 按名称排序确保浮点累加顺序严格确定，避免 HashMap 随机迭代顺序引起 1 ULP 抖动
        if active_morphs.len() > 1 {
            active_morphs.sort_unstable_by(|a, b| a.0.cmp(b.0));
        }

        let vcount = prim.positions.len();
        let prim_is_head = prim.is_head;
        let prim_deform_active = deform_ctx.active;
        let transform_one = |i: usize| -> (
            RasterVert,
            OutlineRasterVert,
            (f32, f32, f32, f32),
            Vec3,
            Vec3,
        ) {
            let mut lp = prim.positions[i];
            let mut ln = prim.normals[i];
            for &(_, md, wt) in &active_morphs {
                lp += md.positions[i] * wt;
                ln += md.normals[i] * wt;
            }
            ln = ln.normalize_or_zero();

            // 参数化风格兜底 + 7 部位五官精细变形 + 独立头颈转向（默认零值时跳过零开销）
            let mut sn_local = prim.smooth_normals[i];
            if prim_deform_active {
                let (dlp, dln) = deform_ctx.deform_vertex(lp, ln);
                if deform_ctx.has_direction {
                    // 描边平滑法线同步施加头部转向，避免转头时轮廓方向漂移
                    let h0 = (lp - asset.head_info.center) / asset.head_info.radius.max(0.05);
                    let rot_w = smoothstep(-1.38, -0.68, h0.y);
                    if rot_w > 1e-4 {
                        let q = if rot_w >= 0.9999 {
                            deform_ctx.dir_quat
                        } else {
                            Quat::IDENTITY.slerp(deform_ctx.dir_quat, rot_w)
                        };
                        sn_local = q.mul_vec3(sn_local).normalize_or_zero();
                    }
                }
                lp = dlp;
                ln = dln;
            }

            let (wp, wn) = if let Some(s) = uniform_scale_fast {
                (lp * s, ln)
            } else {
                (
                    node_world_mat.transform_point3(lp),
                    (normal_mat * ln).normalize_or_zero(),
                )
            };

            let head_local = {
                let d = wp - head_center_world;
                Vec3::new(d.dot(head_right), d.dot(head_up), d.dot(head_forward))
            };
            let head_norm_pos = head_local * inv_head_radius;
            let head_mask = if !has_head {
                0.0
            } else if prim_is_head {
                1.0
            } else {
                1.0 - smoothstep(1.05, 1.55, head_norm_pos.length())
            };

            let view_pos = cam.view.transform_point3(wp);
            let clip = cam.proj * Vec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
            let inv_w = if clip.w.abs() > 1e-6 {
                1.0 / clip.w
            } else {
                0.0
            };
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            let depth = clip.z * inv_w;
            let sx = (ndc_x * 0.5 + 0.5) * wf;
            let sy = (0.5 - ndc_y * 0.5) * hf;

            let mut bmin_x = f32::INFINITY;
            let mut bmin_y = f32::INFINITY;
            let mut bmax_x = f32::NEG_INFINITY;
            let mut bmax_y = f32::NEG_INFINITY;
            if view_pos.z < -0.02 && sx.is_finite() && sy.is_finite() {
                bmin_x = sx;
                bmin_y = sy;
                bmax_x = sx;
                bmax_y = sy;
            }

            let rv = RasterVert {
                view_pos,
                screen_xy: Vec2::new(sx, sy),
                inv_w,
                depth,
                local_pos: lp,
                world_pos: wp,
                world_normal: wn,
                uv: prim.uvs[i],
                head_norm_pos,
                head_mask,
            };

            let ov = if outline_enabled {
                let omask = prim.outline_masks[i];
                let sn_world = if uniform_scale_fast.is_some() {
                    sn_local
                } else {
                    (normal_mat * sn_local).normalize_or_zero()
                };
                let sn_view = (view_rot * sn_world).normalize_or_zero();
                let extrude = (-view_pos.z).max(0.15) * outline_world_scale * omask;
                let out_view = view_pos
                    + Vec3::new(
                        sn_view.x * extrude,
                        sn_view.y * extrude,
                        sn_view.z * extrude * 0.25,
                    );
                let out_clip = cam.proj * Vec4::new(out_view.x, out_view.y, out_view.z, 1.0);
                let o_inv_w = if out_clip.w.abs() > 1e-6 {
                    1.0 / out_clip.w
                } else {
                    0.0
                };
                let osx = (out_clip.x * o_inv_w * 0.5 + 0.5) * wf;
                let osy = (0.5 - out_clip.y * o_inv_w * 0.5) * hf;
                if out_view.z < -0.02 && osx.is_finite() && osy.is_finite() {
                    bmin_x = bmin_x.min(osx);
                    bmin_y = bmin_y.min(osy);
                    bmax_x = bmax_x.max(osx);
                    bmax_y = bmax_y.max(osy);
                }
                OutlineRasterVert {
                    screen_xy: Vec2::new(osx, osy),
                    depth: out_clip.z * o_inv_w + 0.00018,
                    mask: omask,
                }
            } else {
                OutlineRasterVert::default()
            };

            let (pw_min, pw_max) = if track_world_bbox {
                (wp, wp)
            } else {
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY))
            };
            (rv, ov, (bmin_x, bmin_y, bmax_x, bmax_y), pw_min, pw_max)
        };

        let mut verts = vec![RasterVert::default(); vcount];
        let mut outline_verts = if outline_enabled {
            vec![OutlineRasterVert::default(); vcount]
        } else {
            Vec::new()
        };

        #[cfg(not(target_family = "wasm"))]
        let (p_min_x, p_min_y, p_max_x, p_max_y, pw0, pw1) = if vcount >= 1024 {
            const CHUNK: usize = 256;
            if outline_enabled {
                verts
                    .par_chunks_mut(CHUNK)
                    .zip(outline_verts.par_chunks_mut(CHUNK))
                    .enumerate()
                    .map(|(ci, (v_chunk, o_chunk))| {
                        let base = ci * CHUNK;
                        let mut lx0 = f32::INFINITY;
                        let mut ly0 = f32::INFINITY;
                        let mut lx1 = f32::NEG_INFINITY;
                        let mut ly1 = f32::NEG_INFINITY;
                        let mut lwm0 = Vec3::splat(f32::INFINITY);
                        let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
                        for k in 0..v_chunk.len() {
                            let (rv, ov, (x0, y0, x1, y1), wm0, wm1) = transform_one(base + k);
                            v_chunk[k] = rv;
                            o_chunk[k] = ov;
                            lx0 = lx0.min(x0);
                            ly0 = ly0.min(y0);
                            lx1 = lx1.max(x1);
                            ly1 = ly1.max(y1);
                            if track_world_bbox {
                                lwm0 = lwm0.min(wm0);
                                lwm1 = lwm1.max(wm1);
                            }
                        }
                        (lx0, ly0, lx1, ly1, lwm0, lwm1)
                    })
                    .reduce(
                        || {
                            (
                                f32::INFINITY,
                                f32::INFINITY,
                                f32::NEG_INFINITY,
                                f32::NEG_INFINITY,
                                Vec3::splat(f32::INFINITY),
                                Vec3::splat(f32::NEG_INFINITY),
                            )
                        },
                        |a, b| {
                            (
                                a.0.min(b.0),
                                a.1.min(b.1),
                                a.2.max(b.2),
                                a.3.max(b.3),
                                a.4.min(b.4),
                                a.5.max(b.5),
                            )
                        },
                    )
            } else {
                verts
                    .par_chunks_mut(CHUNK)
                    .enumerate()
                    .map(|(ci, v_chunk)| {
                        let base = ci * CHUNK;
                        let mut lx0 = f32::INFINITY;
                        let mut ly0 = f32::INFINITY;
                        let mut lx1 = f32::NEG_INFINITY;
                        let mut ly1 = f32::NEG_INFINITY;
                        let mut lwm0 = Vec3::splat(f32::INFINITY);
                        let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
                        for k in 0..v_chunk.len() {
                            let (rv, _, (x0, y0, x1, y1), wm0, wm1) = transform_one(base + k);
                            v_chunk[k] = rv;
                            lx0 = lx0.min(x0);
                            ly0 = ly0.min(y0);
                            lx1 = lx1.max(x1);
                            ly1 = ly1.max(y1);
                            if track_world_bbox {
                                lwm0 = lwm0.min(wm0);
                                lwm1 = lwm1.max(wm1);
                            }
                        }
                        (lx0, ly0, lx1, ly1, lwm0, lwm1)
                    })
                    .reduce(
                        || {
                            (
                                f32::INFINITY,
                                f32::INFINITY,
                                f32::NEG_INFINITY,
                                f32::NEG_INFINITY,
                                Vec3::splat(f32::INFINITY),
                                Vec3::splat(f32::NEG_INFINITY),
                            )
                        },
                        |a, b| {
                            (
                                a.0.min(b.0),
                                a.1.min(b.1),
                                a.2.max(b.2),
                                a.3.max(b.3),
                                a.4.min(b.4),
                                a.5.max(b.5),
                            )
                        },
                    )
            }
        } else {
            let mut lx0 = f32::INFINITY;
            let mut ly0 = f32::INFINITY;
            let mut lx1 = f32::NEG_INFINITY;
            let mut ly1 = f32::NEG_INFINITY;
            let mut lwm0 = Vec3::splat(f32::INFINITY);
            let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
            for i in 0..vcount {
                let (rv, ov, (x0, y0, x1, y1), wm0, wm1) = transform_one(i);
                verts[i] = rv;
                if outline_enabled {
                    outline_verts[i] = ov;
                }
                lx0 = lx0.min(x0);
                ly0 = ly0.min(y0);
                lx1 = lx1.max(x1);
                ly1 = ly1.max(y1);
                if track_world_bbox {
                    lwm0 = lwm0.min(wm0);
                    lwm1 = lwm1.max(wm1);
                }
            }
            (lx0, ly0, lx1, ly1, lwm0, lwm1)
        };

        #[cfg(target_family = "wasm")]
        let (p_min_x, p_min_y, p_max_x, p_max_y, pw0, pw1) = {
            let mut lx0 = f32::INFINITY;
            let mut ly0 = f32::INFINITY;
            let mut lx1 = f32::NEG_INFINITY;
            let mut ly1 = f32::NEG_INFINITY;
            let mut lwm0 = Vec3::splat(f32::INFINITY);
            let mut lwm1 = Vec3::splat(f32::NEG_INFINITY);
            for i in 0..vcount {
                let (rv, ov, (x0, y0, x1, y1), wm0, wm1) = transform_one(i);
                verts[i] = rv;
                if outline_enabled {
                    outline_verts[i] = ov;
                }
                lx0 = lx0.min(x0);
                ly0 = ly0.min(y0);
                lx1 = lx1.max(x1);
                ly1 = ly1.max(y1);
                if track_world_bbox {
                    lwm0 = lwm0.min(wm0);
                    lwm1 = lwm1.max(wm1);
                }
            }
            (lx0, ly0, lx1, ly1, lwm0, lwm1)
        };

        min_sx = min_sx.min(p_min_x);
        min_sy = min_sy.min(p_min_y);
        max_sx = max_sx.max(p_max_x);
        max_sy = max_sy.max(p_max_y);
        if track_world_bbox {
            w_min = w_min.min(pw0);
            w_max = w_max.max(pw1);
        }

        if build_surface {
            let mut positions_local = Vec::with_capacity(vcount);
            let mut positions_world = Vec::with_capacity(vcount);
            let mut normals_local = Vec::with_capacity(vcount);
            let mut normals_world = Vec::with_capacity(vcount);
            let mut screen_xy = Vec::with_capacity(vcount);
            let mut inv_w_vec = Vec::with_capacity(vcount);
            let mut depths_vec = Vec::with_capacity(vcount);
            for rv in &verts {
                positions_local.push(rv.local_pos);
                positions_world.push(rv.world_pos);
                normals_local.push(rv.world_normal);
                normals_world.push(rv.world_normal);
                screen_xy.push(rv.screen_xy);
                inv_w_vec.push(rv.inv_w);
                depths_vec.push(rv.depth);
            }
            surface_prims.push(TransformedPrimitiveCache {
                double_sided: prim.double_sided,
                positions_local,
                positions_world,
                normals_local,
                normals_world,
                uvs: prim.uvs.clone(),
                screen_xy,
                inv_w: inv_w_vec,
                depths: depths_vec,
                indices: prim.indices.clone(),
            });
        }

        let gouraud_lights = if is_gouraud {
            verts
                .iter()
                .map(|rv| {
                    compute_gouraud_vertex_light(
                        rv.world_normal,
                        dual_lights,
                        params.ambient_strength,
                    )
                })
                .collect()
        } else {
            Vec::new()
        };

        draw_prims.push(PrimDrawData {
            node_index,
            prim_index,
            is_head: prim.is_head,
            double_sided: prim.double_sided,
            texture_index: prim.texture_index,
            base_color_factor: prim.base_color_factor,
            verts,
            outline_verts,
            gouraud_lights,
        });
    }

    (
        min_sx,
        min_sy,
        max_sx,
        max_sy,
        w_min,
        w_max,
        eff_morph_strength,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_prepared_frame(
    head_info: Scene3dHeadInfo,
    has_view_morphs: bool,
    eff_morph_strength: f32,
    head_world_mat: Mat4,
    cam: CameraMatrices,
    dual_lights: ResolvedDualLights,
    shadow_map: Option<Scene3dShadowMap>,
    outline_px: f32,
    params: &Scene3dRenderParams,
    cw: u32,
    ch: u32,
    min_sx: f32,
    min_sy: f32,
    max_sx: f32,
    max_sy: f32,
    draw_prims: Vec<PrimDrawData>,
    surface: Option<TransformedSurfaceCache>,
) -> PreparedScene3dFrame {
    let wf = cw as f32;
    let hf = ch as f32;
    let head_center_world = head_world_mat.transform_point3(head_info.center);
    let head_rot = Mat3::from_mat4(head_world_mat);
    let dir_q = if !params.facial_features.direction.is_neutral() {
        params.facial_features.direction.rotation_quat()
    } else {
        Quat::IDENTITY
    };
    let head_forward = (head_rot * (dir_q * head_info.forward)).normalize_or_zero();
    let head_right = (head_rot * (dir_q * head_info.right)).normalize_or_zero();

    let head_fwd_xz = Vec3::new(head_forward.x, 0.0, head_forward.z + 1e-4).normalize_or_zero();
    let head_right_xz = Vec3::new(head_right.x + 1e-4, 0.0, head_right.z).normalize_or_zero();
    let light_xz =
        Vec3::new(dual_lights.key_dir.x, 0.0, dual_lights.key_dir.z + 1e-4).normalize_or_zero();
    let f_dot_l = head_fwd_xz.dot(light_xz).clamp(-1.0, 1.0);
    let r_dot_l = head_right_xz.dot(light_xz);
    let light_angle01 = f_dot_l.acos() / PI;
    let pitch_bias = (-dual_lights.key_dir.y * 0.16).clamp(-0.18, 0.18);
    let sdf_edge = light_angle01 + 0.02 + pitch_bias;
    let guide_ys = head_info.face_guide_norm_ys;
    let guide_opacity = params.guide_opacity.clamp(0.0, 1.0);
    let sphere_strength = if head_info.has_head && params.shading_mode == Scene3dShadingMode::Cel {
        0.65 * if has_view_morphs {
            eff_morph_strength.min(1.0).max(0.5)
        } else {
            0.5
        }
    } else {
        0.0
    };

    let bbox = if !min_sx.is_finite()
        || !min_sy.is_finite()
        || max_sx < 0.0
        || max_sy < 0.0
        || min_sx >= wf
        || min_sy >= hf
    {
        (0, 0, 0, 0)
    } else {
        let pad = if params.shading_mode == Scene3dShadingMode::LineArt {
            (params.line_width.clamp(0.4, 6.0) * 0.5).ceil() as i32 + 2
        } else {
            2
        };
        let bx0 = (min_sx.floor() as i32 - pad).clamp(0, cw as i32 - 1) as u32;
        let by0 = (min_sy.floor() as i32 - pad).clamp(0, ch as i32 - 1) as u32;
        let bx1 = (max_sx.ceil() as i32 + pad).clamp(bx0 as i32 + 1, cw as i32) as u32;
        let by1 = (max_sy.ceil() as i32 + pad).clamp(by0 as i32 + 1, ch as i32) as u32;
        (bx0, by0, bx1 - bx0, by1 - by0)
    };

    let mat = &params.material;
    let material_base_color = Vec3::from_array(mat.base_color).clamp(Vec3::ZERO, Vec3::ONE);
    let has_material_tint = (material_base_color - Vec3::ONE).length_squared() > 1e-6;
    let has_normal_strength = (mat.normal_strength - 1.0).abs() > 1e-3;
    let glow_str = mat.glow_strength.clamp(0.0, 4.0);
    let glow_rgb = Vec3::from_array(mat.glow_color).clamp(Vec3::ZERO, Vec3::ONE) * glow_str;
    let has_glow = glow_rgb.length_squared() > 1e-7;
    let material_alpha_u32 = material_opacity_alpha_u32(params);

    PreparedScene3dFrame {
        cam,
        dual_lights,
        shadow_map,
        head_center_world,
        head_forward,
        outline_px,
        r_dot_l,
        sdf_edge,
        guide_ys,
        guide_opacity,
        sphere_strength,
        material_alpha_u32,
        has_material_tint,
        material_base_color,
        has_normal_strength,
        has_glow,
        glow_rgb,
        bbox,
        draw_prims,
        surface,
    }
}

/// 预处理当前帧的相机、视角/风格/五官形变 Morph、双光源、局部自阴影、并行顶点变换与紧凑屏幕包围盒。
/// 当 `build_surface == false`（交互拖拽快速路径）时完全跳过 `TransformedSurfaceCache` 分配与索引拷贝。
fn prepare_scene3d_frame(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    cw: u32,
    ch: u32,
    build_surface: bool,
) -> PreparedScene3dFrame {
    let interactive = !build_surface;
    let cam = compute_camera_matrices(&params.camera, cw, ch);
    let model_scale = params.camera.model_scale.clamp(0.1, 10.0);
    let model_mat = Mat4::from_scale(Vec3::splat(model_scale));

    let dual_lights = resolve_scene3d_dual_lights(params, cam.cam_dir);
    let hf = ch as f32;
    let outline_px = if params.show_outline && !is_stylized_mode(params.shading_mode) {
        params.outline_width.clamp(0.0, 6.0) * (hf / 720.0).max(0.75)
    } else {
        0.0
    };
    let outline_enabled = outline_px > 0.05;
    let half_fov_tan = (cam.fov_rad * 0.5).tan();
    let outline_world_scale = if outline_enabled {
        (2.0 * half_fov_tan * outline_px) / hf.max(1.0)
    } else {
        0.0
    };

    let mut draw_prims = Vec::with_capacity(asset.primitives.len());
    let mut surface_prims = if build_surface {
        Vec::with_capacity(asset.primitives.len())
    } else {
        Vec::new()
    };

    let (min_sx, min_sy, max_sx, max_sy, w_min, w_max, eff_morph_strength) =
        transform_asset_primitives_into(
            asset,
            0,
            model_mat,
            Some(model_scale),
            false,
            true,
            params,
            &cam,
            &dual_lights,
            cw,
            ch,
            outline_world_scale,
            outline_enabled,
            build_surface,
            &mut draw_prims,
            &mut surface_prims,
        );

    let want_stylized_shadow = needs_stylized_shadow_map(params);
    let shadow_map = if want_stylized_shadow {
        let map_size = if interactive { 512 } else { 1024 };
        let tri_iter = draw_prims.iter().flat_map(|pdata| {
            let indices = &asset.primitives[pdata.prim_index].indices;
            let vs = &pdata.verts;
            indices.chunks_exact(3).map(move |t| {
                (
                    vs[t[0] as usize].world_pos,
                    vs[t[1] as usize].world_pos,
                    vs[t[2] as usize].world_pos,
                )
            })
        });
        Scene3dShadowMap::build_from_world_bounds_and_tris_with_size(
            w_min,
            w_max,
            dual_lights.key_dir,
            map_size,
            tri_iter,
        )
    } else if needs_material_shadow_map(params, dual_lights.key_enabled) {
        let tri_iter = draw_prims.iter().flat_map(|pdata| {
            let indices = &asset.primitives[pdata.prim_index].indices;
            let vs = &pdata.verts;
            indices.chunks_exact(3).map(move |t| {
                (
                    vs[t[0] as usize].world_pos,
                    vs[t[1] as usize].world_pos,
                    vs[t[2] as usize].world_pos,
                )
            })
        });
        Scene3dShadowMap::build_from_world_bounds_and_tris(
            w_min,
            w_max,
            dual_lights.key_dir,
            tri_iter,
        )
    } else {
        None
    };

    let surface = if build_surface {
        Some(TransformedSurfaceCache {
            primitives: surface_prims,
            view: cam.view,
            proj: cam.proj,
            view_proj: cam.view_proj,
            model_mat,
            cam_pos: cam.cam_pos,
            canvas_w: cw,
            canvas_h: ch,
        })
    } else {
        None
    };

    finalize_prepared_frame(
        asset.head_info,
        asset.has_view_morphs,
        eff_morph_strength,
        model_mat,
        cam,
        dual_lights,
        shadow_map,
        outline_px,
        params,
        cw,
        ch,
        min_sx,
        min_sy,
        max_sx,
        max_sy,
        draw_prims,
        surface,
    )
}

/// 单遍预处理全部可见三角形并按 16px Y-band 分桶（支持单资产或多节点场景图索引查找）。
pub(crate) fn build_binned_triangles_with<'a, F>(
    prepared: &PreparedScene3dFrame,
    indices_for: F,
) -> BinnedSceneTriangles
where
    F: Fn(&PrimDrawData) -> &'a [u32],
{
    build_binned_triangles_scaled(prepared, 1, prepared.bbox, indices_for)
}

/// 在指定整数倍超采样尺度（`ss_scale = 1` 或 `2`）与对应 `ss_bbox` 下预处理三角形并按 Y-band 分桶。
/// 复用已变换的 1× 顶点（仅缩放 `screen_xy * ss_scale`），避免重复 Morph、矩阵变换与阴影贴图构建。
pub(crate) fn build_binned_triangles_scaled<'a, F>(
    prepared: &PreparedScene3dFrame,
    ss_scale: u32,
    ss_bbox: (u32, u32, u32, u32),
    indices_for: F,
) -> BinnedSceneTriangles
where
    F: Fn(&PrimDrawData) -> &'a [u32],
{
    let (bx0, by0, bw, bh) = ss_bbox;
    let bx1 = bx0 + bw;
    let by1 = by0 + bh;
    let num_bands = ((bh + SCENE3D_BAND_H - 1) / SCENE3D_BAND_H) as usize;
    let outline_enabled = prepared.outline_px > 0.05 && ss_scale == 1;
    let scale_f = ss_scale as f32;

    let total_tris: usize = prepared
        .draw_prims
        .iter()
        .map(|p| indices_for(p).len() / 3)
        .sum();
    let mut surf_tris = Vec::with_capacity(total_tris / 2 + 16);
    let mut surf_bins = vec![Vec::<u32>::new(); num_bands];
    let mut outline_tris = if outline_enabled {
        Vec::with_capacity(total_tris / 2 + 16)
    } else {
        Vec::new()
    };
    let mut outline_bins = if outline_enabled {
        vec![Vec::<u32>::new(); num_bands]
    } else {
        Vec::new()
    };

    for (p_idx, pdata) in prepared.draw_prims.iter().enumerate() {
        let indices = indices_for(pdata);
        let vs = &pdata.verts;
        let ovs = &pdata.outline_verts;
        let double_sided = pdata.double_sided;

        for tri in indices.chunks_exact(3) {
            let i0 = tri[0];
            let i1 = tri[1];
            let i2 = tri[2];

            // 1. 表面三角形预处理 + Y-band 分桶
            let v0 = &vs[i0 as usize];
            let v1 = &vs[i1 as usize];
            let v2 = &vs[i2 as usize];
            if v0.view_pos.z < -0.02 && v1.view_pos.z < -0.02 && v2.view_pos.z < -0.02 {
                let sx0 = v0.screen_xy.x * scale_f;
                let sy0 = v0.screen_xy.y * scale_f;
                let sx1 = v1.screen_xy.x * scale_f;
                let sy1 = v1.screen_xy.y * scale_f;
                let sx2 = v2.screen_xy.x * scale_f;
                let sy2 = v2.screen_xy.y * scale_f;

                let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                let is_backface = area > 0.0;
                if area.abs() > 1e-4 && (!is_backface || double_sided) {
                    let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(bx0 as i32);
                    let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(bx1 as i32 - 1);
                    if min_x <= max_x {
                        let min_y = (sy0.min(sy1).min(sy2).floor() as i32).max(by0 as i32);
                        let max_y = (sy0.max(sy1).max(sy2).ceil() as i32).min(by1 as i32 - 1);
                        if min_y <= max_y {
                            let inv_area = 1.0 / area;
                            let dw0_dx = (sy1 - sy2) * inv_area;
                            let dw1_dx = (sy2 - sy0) * inv_area;
                            let tri_idx = surf_tris.len() as u32;
                            surf_tris.push(BinnedSurfTri {
                                p_idx: p_idx as u32,
                                i0,
                                i1,
                                i2,
                                sx0,
                                sy0,
                                sx1,
                                sy1,
                                sx2,
                                sy2,
                                inv_area,
                                dw0_dx,
                                dw1_dx,
                                normal_sign: if is_backface { -1.0 } else { 1.0 },
                                min_x,
                                max_x,
                                min_y,
                                max_y,
                            });
                            let b0 = ((min_y as u32) - by0) / SCENE3D_BAND_H;
                            let b1 = ((max_y as u32) - by0) / SCENE3D_BAND_H;
                            for bin in &mut surf_bins[b0 as usize..=b1 as usize] {
                                bin.push(tri_idx);
                            }
                        }
                    }
                }
            }

            // 2. Inverted-Hull 描边三角形预处理 + Y-band 分桶
            if outline_enabled {
                let ov0 = ovs[i0 as usize];
                let ov1 = ovs[i1 as usize];
                let ov2 = ovs[i2 as usize];
                if ov0.mask + ov1.mask + ov2.mask >= 0.05 {
                    let sx0 = ov0.screen_xy.x;
                    let sy0 = ov0.screen_xy.y;
                    let sx1 = ov1.screen_xy.x;
                    let sy1 = ov1.screen_xy.y;
                    let sx2 = ov2.screen_xy.x;
                    let sy2 = ov2.screen_xy.y;

                    // 屏幕 Y 向下：CCW 正面 area < 0，背面（Inverted Hull）area > 0
                    let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                    if area > 1e-4 {
                        let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(bx0 as i32);
                        let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(bx1 as i32 - 1);
                        if min_x <= max_x {
                            let min_y = (sy0.min(sy1).min(sy2).floor() as i32).max(by0 as i32);
                            let max_y = (sy0.max(sy1).max(sy2).ceil() as i32).min(by1 as i32 - 1);
                            if min_y <= max_y {
                                let inv_area = 1.0 / area;
                                let dw0_dx = (sy1 - sy2) * inv_area;
                                let dw1_dx = (sy2 - sy0) * inv_area;
                                let tri_idx = outline_tris.len() as u32;
                                outline_tris.push(BinnedOutlineTri {
                                    sx0,
                                    sy0,
                                    sx1,
                                    sy1,
                                    sx2,
                                    sy2,
                                    d0: ov0.depth,
                                    d1: ov1.depth,
                                    d2: ov2.depth,
                                    inv_area,
                                    dw0_dx,
                                    dw1_dx,
                                    min_x,
                                    max_x,
                                    min_y,
                                    max_y,
                                });
                                let b0 = ((min_y as u32) - by0) / SCENE3D_BAND_H;
                                let b1 = ((max_y as u32) - by0) / SCENE3D_BAND_H;
                                for bin in &mut outline_bins[b0 as usize..=b1 as usize] {
                                    bin.push(tri_idx);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    BinnedSceneTriangles {
        surf_tris,
        surf_bins,
        outline_tris,
        outline_bins,
    }
}

fn build_binned_triangles(
    asset: &Scene3dAsset,
    prepared: &PreparedScene3dFrame,
) -> BinnedSceneTriangles {
    build_binned_triangles_with(prepared, |pdata| {
        &asset.primitives[pdata.prim_index].indices
    })
}

#[inline(always)]
fn eval_ggx_direct(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    light_col: Vec3,
    f0: Vec3,
    roughness: f32,
    metallic: f32,
) -> (Vec3, Vec3) {
    let ndl = n.dot(l).max(0.0);
    if ndl <= 1e-5 {
        return (Vec3::ZERO, Vec3::ZERO);
    }
    let ndv = n.dot(v).max(1e-4);
    let h = (v + l).normalize_or_zero();
    let ndh = n.dot(h).max(0.0);
    let hdv = h.dot(v).clamp(0.0, 1.0);

    let a = roughness * roughness;
    let a2 = a * a;
    let denom_d = ndh * ndh * (a2 - 1.0) + 1.0;
    let d_ggx = a2 / (PI * denom_d * denom_d).max(1e-5);

    let k = (roughness + 1.0) * (roughness + 1.0) * 0.125;
    let g_v = ndv / (ndv * (1.0 - k) + k).max(1e-4);
    let g_l = ndl / (ndl * (1.0 - k) + k).max(1e-4);
    let g_smith = g_v * g_l;

    let om = 1.0 - hdv;
    let om2 = om * om;
    let fresnel = f0 + (Vec3::ONE - f0) * (om2 * om2 * om);

    let spec = (d_ggx * g_smith / (4.0 * ndv * ndl).max(1e-4)) * fresnel * light_col * ndl;
    let kd = (Vec3::ONE - fresnel) * (1.0 - metallic);
    let diff = kd * light_col * ndl;
    (diff, spec)
}

#[inline(never)]
fn apply_normal_strength_cold(
    has_head: bool,
    head_center_world: Vec3,
    wpos: Vec3,
    view_v: Vec3,
    n_geom: Vec3,
    normal_strength: f32,
) -> Vec3 {
    let ns = normal_strength.clamp(0.0, 2.0);
    let smooth_ref = if has_head {
        (wpos - head_center_world).normalize_or_zero()
    } else {
        view_v
    };
    if ns <= 1.0 {
        smooth_ref.lerp(n_geom, ns).normalize_or_zero()
    } else {
        (n_geom + (n_geom - smooth_ref) * (ns - 1.0) * 0.65).normalize_or_zero()
    }
}

#[inline(never)]
fn sample_shadow_factor_cold(
    sm: &Scene3dShadowMap,
    wpos: Vec3,
    n_geom: Vec3,
    key_dir: Vec3,
    shadow_softness: f32,
    shadow_strength: f32,
) -> f32 {
    let vis = sm.sample_visibility_pcf2x2(wpos, n_geom, key_dir, shadow_softness);
    1.0 - (1.0 - vis) * shadow_strength.clamp(0.0, 1.0)
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn eval_phong_shading_cold(
    params: &Scene3dRenderParams,
    dual: &ResolvedDualLights,
    n_raw: Vec3,
    view_v: Vec3,
    shadow_factor: f32,
    rim_mask: f32,
    sec_rim: f32,
) -> (Vec3, Vec3) {
    let lighting = &dual.base;
    let mat = &params.material;
    let rough = mat.roughness.clamp(0.04, 1.0);
    let shininess = 8.0 + (1.0 - rough).powi(2) * 120.0;
    let spec_col = Vec3::from_array(mat.specular_color).clamp(Vec3::ZERO, Vec3::ONE);
    let spec_scale = (0.12 + (1.0 - rough) * 0.55).clamp(0.05, 0.85);
    let hemi = n_raw.y * 0.5 + 0.5;
    let amb_c = lighting
        .shadow_color
        .lerp(Vec3::new(0.90, 0.92, 0.96), hemi * 0.48)
        * (0.30 + 0.48 * params.ambient_strength.clamp(0.0, 1.0));
    let mut m = amb_c;
    let mut a =
        lighting.rim_color * rim_mask * 0.28 + lighting.secondary_rim_color * sec_rim * 0.24;
    if dual.key_enabled {
        let d = n_raw.dot(dual.key_dir).max(0.0) * shadow_factor;
        m += dual.key_color * (d * 0.92);
        if d > 1e-4 {
            let hv = (dual.key_dir + view_v).normalize_or_zero();
            let nh = n_raw.dot(hv).max(0.0);
            let sp = nh.powf(shininess) * spec_scale * shadow_factor;
            a += dual.key_color * spec_col * sp;
        }
    }
    if dual.fill_enabled {
        let d2 = n_raw.dot(dual.fill_dir).max(0.0);
        m += dual.fill_color * (d2 * 0.82);
        if d2 > 1e-4 {
            let hv2 = (dual.fill_dir + view_v).normalize_or_zero();
            let nh2 = n_raw.dot(hv2).max(0.0);
            let sp2 = nh2.powf(shininess) * (spec_scale * 0.65);
            a += dual.fill_color * spec_col * sp2;
        }
    }
    (m, a)
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn eval_realistic_pbr_shading_cold(
    params: &Scene3dRenderParams,
    dual: &ResolvedDualLights,
    albedo: Vec3,
    n_raw: Vec3,
    view_v: Vec3,
    ndotv: f32,
    shadow_factor: f32,
    rim_mask: f32,
    sec_rim: f32,
) -> (Vec3, Vec3) {
    let lighting = &dual.base;
    let mat = &params.material;
    let rough = mat.roughness.clamp(0.04, 1.0);
    let metallic = mat.metallic.clamp(0.0, 1.0);
    let spec_tint = Vec3::from_array(mat.specular_color).clamp(Vec3::ZERO, Vec3::ONE);
    let ao_str = mat.ao_strength.clamp(0.0, 1.5);
    let cavity_ao = (0.58 + 0.42 * (n_raw.y * 0.5 + 0.5)) * (0.78 + 0.22 * ndotv);
    let ao = (1.0 - (1.0 - cavity_ao) * ao_str).clamp(0.22, 1.0);

    let f0 = (Vec3::splat(0.04) * spec_tint).lerp(albedo * spec_tint, metallic);
    let hemi = n_raw.y * 0.5 + 0.5;
    let sky_col = Vec3::new(0.86, 0.90, 0.98);
    let ground_col = lighting.shadow_color * 0.65;
    let env_diff = ground_col.lerp(sky_col, hemi)
        * (0.24 + 0.52 * params.ambient_strength.clamp(0.0, 1.0))
        * (1.0 - metallic)
        * ao;

    let refl_dir = (-view_v + n_raw * (2.0 * n_raw.dot(view_v))).normalize_or_zero();
    let refl_hemi = refl_dir.y * 0.5 + 0.5;
    let env_spec_col = Vec3::new(0.18, 0.20, 0.24).lerp(
        Vec3::new(0.82, 0.87, 0.95),
        smoothstep(0.15, 0.85, refl_hemi),
    );
    let om_nv = 1.0 - ndotv;
    let f_env = f0
        + (Vec3::splat((1.0 - rough).max(0.04)).max(f0) - f0)
            * (om_nv * om_nv * om_nv * om_nv * om_nv);
    let env_spec = env_spec_col * f_env * (1.0 - rough * 0.68) * ao * 0.65;

    let mut m = env_diff;
    let mut a = env_spec
        + lighting.rim_color * rim_mask * 0.18 * (1.0 - rough * 0.5)
        + lighting.secondary_rim_color * sec_rim * 0.14;

    if dual.key_enabled {
        let (d_key, s_key) = eval_ggx_direct(
            n_raw,
            view_v,
            dual.key_dir,
            dual.key_color * shadow_factor,
            f0,
            rough,
            metallic,
        );
        m += d_key;
        a += s_key;
    }
    if dual.fill_enabled {
        let (d_fill, s_fill) = eval_ggx_direct(
            n_raw,
            view_v,
            dual.fill_dir,
            dual.fill_color,
            f0,
            rough,
            metallic,
        );
        m += d_fill;
        a += s_fill;
    }
    (m, a)
}

/// 单像素表面属性着色求值（被完整 G-Buffer 渲染、交互快速渲染与多节点场景图严格共用，保证逐像素 100% 一致）。
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_surface_pixel(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    prepared: &PreparedScene3dFrame,
    pdata: &PrimDrawData,
    tex: Option<&DecodedTexture>,
    bcf: Vec3,
    i0: usize,
    i1: usize,
    i2: usize,
    w0: f32,
    w1: f32,
    w2: f32,
    normal_sign: f32,
    need_uv: bool,
) -> ([u8; 3], Vec2, f32, Vec3, [f32; 3], [f32; 3], u32) {
    let vs = &pdata.verts;
    let v0 = &vs[i0];
    let v1 = &vs[i1];
    let v2 = &vs[i2];

    // 透视校正插值
    let pw0 = w0 * v0.inv_w;
    let pw1 = w1 * v1.inv_w;
    let pw2 = w2 * v2.inv_w;
    let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
    let b0 = pw0 * inv_pw;
    let b1 = pw1 * inv_pw;
    let b2 = pw2 * inv_pw;

    let stylized = is_stylized_mode(params.shading_mode);
    let want_guide = params.guide_mode != Scene3dGuideMode::Off && prepared.guide_opacity > 1e-4;
    let wpos = v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2;
    let n_geom = ((v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
        * normal_sign)
        .normalize_or_zero();
    let uv = if need_uv || want_guide || (!stylized && params.show_base_texture) {
        v0.uv * b0 + v1.uv * b1 + v2.uv * b2
    } else {
        Vec2::ZERO
    };
    let (hnp, hmask) = if asset.head_info.has_head && (params.show_shading || want_guide) {
        (
            v0.head_norm_pos * b0 + v1.head_norm_pos * b1 + v2.head_norm_pos * b2,
            v0.head_mask * b0 + v1.head_mask * b1 + v2.head_mask * b2,
        )
    } else {
        (Vec3::ZERO, 0.0)
    };

    // 前脸区域遮罩与 Face SDF
    let face_front =
        if asset.head_info.has_head && hmask > 0.01 && (params.show_shading || want_guide) {
            smoothstep(0.45, 0.82, hmask)
                * smoothstep(0.05, 0.38, hnp.z)
                * (1.0 - smoothstep(0.78, 1.02, hnp.x.abs()))
                * (1.0 - smoothstep(0.88, 1.12, hnp.y.abs()))
        } else {
            0.0
        };

    let view_v = (prepared.cam.cam_pos - wpos).normalize_or_zero();
    // 可选法线强度调节（默认 1.0 跳过零开销，冷分支不内联）
    let n_raw = if prepared.has_normal_strength {
        apply_normal_strength_cold(
            asset.head_info.has_head,
            prepared.head_center_world,
            wpos,
            view_v,
            n_geom,
            params.material.normal_strength,
        )
    } else {
        n_geom
    };
    let ndotv = n_raw.dot(view_v).clamp(0.0, 1.0);

    // 商业级二分（Notan）与线稿（LineArt）专用着色分支（零条纹双线性 3×3 PCF 阴影）
    let (albedo, light_rgb, add_rgb) = if stylized {
        let dual = &prepared.dual_lights;
        let vis = if let Some(ref sm) = prepared.shadow_map {
            sm.sample_visibility_pcf_bilinear(wpos, n_geom, dual.key_dir, 1.25)
        } else {
            1.0
        };
        let srgb = match params.shading_mode {
            Scene3dShadingMode::Notan => {
                let ndl = if dual.key_enabled {
                    n_raw.dot(dual.key_dir)
                } else {
                    -1.0
                };
                eval_notan_srgb(ndl, vis, params.notan_threshold)
            }
            Scene3dShadingMode::LineArt => {
                if params.line_shade {
                    let ndl = if dual.key_enabled {
                        n_raw.dot(dual.key_dir)
                    } else {
                        0.0
                    };
                    eval_lineart_toon_shade_srgb(ndl, vis, [1.0, 1.0, 1.0], params.toon_steps)
                } else {
                    STYLIZED_PAPER_SRGB
                }
            }
            _ => unreachable!(),
        };
        (Vec3::from_array(srgb), Vec3::ONE, Vec3::ZERO)
    } else {
        // 底模反照率（支持 PBR 材质 base_color 覆写；默认 [1,1,1] 走零开销快路径）
        let default_clay = Vec3::ONE;
        let mut albedo = if !params.show_shading {
            if params.show_base_texture {
                if let Some(t) = tex {
                    (t.sample_bilinear_rgb(uv) * bcf).clamp(Vec3::ZERO, Vec3::ONE)
                } else {
                    (default_clay * bcf).clamp(Vec3::ZERO, Vec3::ONE)
                }
            } else {
                Vec3::ONE
            }
        } else if params.shading_mode == Scene3dShadingMode::Sketch {
            Vec3::new(0.96, 0.965, 0.975)
        } else if params.show_base_texture {
            if let Some(t) = tex {
                (t.sample_bilinear_rgb(uv) * bcf).clamp(Vec3::ZERO, Vec3::ONE)
            } else {
                (default_clay * bcf).clamp(Vec3::ZERO, Vec3::ONE)
            }
        } else {
            default_clay
        };
        if prepared.has_material_tint && (params.show_shading || params.show_base_texture) {
            albedo = (albedo * prepared.material_base_color).clamp(Vec3::ZERO, Vec3::ONE);
        }

        // 将着色拆分为线性乘性光 light_rgb 与加性光 add_rgb，确保 G-Buffer 重合成与交互直写完全一致
        let (light_rgb, add_rgb) = if !params.show_shading {
            (Vec3::ONE, Vec3::ZERO)
        } else {
            let dual = &prepared.dual_lights;
            let lighting = &dual.base;
            let n_shade = if face_front > 1e-3 && prepared.sphere_strength > 1e-3 {
                let sphere_n = (wpos - prepared.head_center_world).normalize_or_zero();
                let anime_face_n = sphere_n
                    .lerp(prepared.head_forward, 0.28)
                    .normalize_or_zero();
                n_raw
                    .lerp(
                        anime_face_n,
                        (face_front * prepared.sphere_strength).clamp(0.0, 1.0),
                    )
                    .normalize_or_zero()
            } else {
                n_raw
            };
            let ndl = n_shade.dot(dual.key_dir);

            // 局部 512×512 正交 Shadow Map 2×2 PCF 阴影调制因子（未开启时恒为 1.0 零开销）
            let shadow_factor = if let Some(ref sm) = prepared.shadow_map {
                sample_shadow_factor_cold(
                    sm,
                    wpos,
                    n_geom,
                    dual.key_dir,
                    params.shadow_softness,
                    params.shadow_strength,
                )
            } else {
                1.0
            };

            let (mut mul, mut add) = match params.shading_mode {
                Scene3dShadingMode::Sketch => {
                    let eff_ndl = if dual.key_enabled {
                        ndl * shadow_factor
                    } else {
                        -0.5
                    };
                    let soft = smoothstep(-0.7, 0.85, eff_ndl) * 0.14 + 0.86;
                    let edge = (1.0 - ndotv).powf(2.5);
                    let mut m = Vec3::splat(soft);
                    if dual.fill_enabled {
                        let f_ndl = n_shade.dot(dual.fill_dir).max(0.0);
                        m += dual.fill_color * (f_ndl * 0.15);
                    }
                    let a = -Vec3::new(0.06, 0.07, 0.09) * edge;
                    (m, a)
                }
                Scene3dShadingMode::Gouraud => {
                    let gl = &pdata.gouraud_lights;
                    let mut m = gl[i0] * b0 + gl[i1] * b1 + gl[i2] * b2;
                    if shadow_factor < 0.999 {
                        m *= 0.45 + 0.55 * shadow_factor;
                    }
                    (m, Vec3::ZERO)
                }
                mode => {
                    let ndl_rim = if dual.key_enabled && lighting.rim_strength > 1e-4 {
                        smoothstep(-0.15, 0.45, ndl) * lighting.rim_strength * shadow_factor
                    } else {
                        0.0
                    };
                    let ndl_sec = if lighting.secondary_rim_strength > 1e-3 {
                        let ndl2 = n_shade.dot(lighting.secondary_rim_dir);
                        smoothstep(-0.15, 0.45, ndl2) * lighting.secondary_rim_strength
                    } else {
                        0.0
                    };
                    let (rim_mask, sec_rim) = if ndl_rim > 0.0 || ndl_sec > 0.0 {
                        let one_minus_ndv = 1.0 - n_shade.dot(view_v).clamp(0.0, 1.0);
                        let fresnel = if one_minus_ndv > 1e-5 {
                            one_minus_ndv.powf(3.4)
                        } else {
                            0.0
                        };
                        (fresnel * ndl_rim, fresnel * ndl_sec)
                    } else {
                        (0.0, 0.0)
                    };

                    match mode {
                        Scene3dShadingMode::Cel => {
                            let body_lit = if dual.key_enabled {
                                smoothstep(
                                    lighting.cel_threshold - 0.06,
                                    lighting.cel_threshold + 0.06,
                                    ndl,
                                ) * shadow_factor
                            } else {
                                0.0
                            };
                            let combined_lit = if dual.key_enabled && face_front > 1e-3 {
                                let face_u = (hnp.x * 0.55 + 0.5).clamp(0.0, 1.0);
                                let face_v = (hnp.y * 0.50 + 0.52).clamp(0.0, 1.0);
                                let sdf_u = if prepared.r_dot_l > 0.0 {
                                    face_u
                                } else {
                                    1.0 - face_u
                                };
                                let sdf_thr = sample_face_sdf(
                                    &asset.face_sdf,
                                    asset.face_sdf_size,
                                    sdf_u,
                                    face_v,
                                );
                                let face_lit = smoothstep(
                                    prepared.sdf_edge - 0.045,
                                    prepared.sdf_edge + 0.045,
                                    sdf_thr,
                                ) * shadow_factor;
                                body_lit + (face_lit - body_lit) * face_front
                            } else {
                                body_lit
                            };
                            let dark_l =
                                lighting.shadow_color * (0.90 + 0.16 * (n_raw.y * 0.5 + 0.5));
                            let mut m = dark_l.lerp(dual.key_color, combined_lit);
                            if dual.fill_enabled {
                                let fill_lit = smoothstep(
                                    lighting.cel_threshold - 0.08,
                                    lighting.cel_threshold + 0.14,
                                    n_shade.dot(dual.fill_dir),
                                );
                                m += dual.fill_color * (fill_lit * 0.45);
                            }
                            let a = lighting.rim_color * rim_mask * (1.0 - face_front * 0.52)
                                + lighting.secondary_rim_color
                                    * sec_rim
                                    * (1.0 - face_front * 0.45);
                            (m, a)
                        }
                        Scene3dShadingMode::Sculpt => {
                            let half_l = ndl * 0.5 + 0.5;
                            let term = if dual.key_enabled {
                                smoothstep(0.32, 0.68, half_l) * shadow_factor
                            } else {
                                0.0
                            };
                            let cool = lighting.shadow_color.lerp(Vec3::new(0.55, 0.58, 0.68), 0.4);
                            let mut m = cool.lerp(dual.key_color, term);
                            if dual.fill_enabled {
                                let fill_t =
                                    smoothstep(0.28, 0.72, n_shade.dot(dual.fill_dir) * 0.5 + 0.5);
                                m += dual.fill_color * (fill_t * 0.42);
                            }
                            let bounce = Vec3::new(0.10, 0.09, 0.11) * (-n_raw.y).clamp(0.0, 1.0);
                            let a = bounce
                                + lighting.rim_color * rim_mask * 0.45
                                + lighting.secondary_rim_color * sec_rim * 0.40;
                            (m, a)
                        }
                        Scene3dShadingMode::Shaded => {
                            let diff = if dual.key_enabled {
                                ndl.max(0.0) * shadow_factor
                            } else {
                                0.0
                            };
                            let hemi = n_raw.y * 0.5 + 0.5;
                            let amb_c = lighting
                                .shadow_color
                                .lerp(Vec3::new(0.88, 0.90, 0.94), hemi * 0.45)
                                * (0.35 + 0.45 * params.ambient_strength.clamp(0.0, 1.0));
                            let mut m = amb_c + dual.key_color * (diff * 0.88);
                            let mut a = Vec3::ZERO;
                            if dual.key_enabled {
                                let half_v = (dual.key_dir + view_v).normalize_or_zero();
                                let nh = n_raw.dot(half_v).max(0.0);
                                let nh2 = nh * nh;
                                let nh4 = nh2 * nh2;
                                let nh8 = nh4 * nh4;
                                let nh16 = nh8 * nh8;
                                let spec = (nh16 * nh16) * 0.18 * shadow_factor;
                                a += dual.key_color * spec;
                            }
                            if dual.fill_enabled {
                                let fill_diff = n_raw.dot(dual.fill_dir).max(0.0);
                                m += dual.fill_color * (fill_diff * 0.75);
                            }
                            a += lighting.rim_color * rim_mask * 0.35
                                + lighting.secondary_rim_color * sec_rim * 0.30;
                            (m, a)
                        }
                        Scene3dShadingMode::Phong => eval_phong_shading_cold(
                            params,
                            dual,
                            n_raw,
                            view_v,
                            shadow_factor,
                            rim_mask,
                            sec_rim,
                        ),
                        Scene3dShadingMode::Realistic => eval_realistic_pbr_shading_cold(
                            params,
                            dual,
                            albedo,
                            n_raw,
                            view_v,
                            ndotv,
                            shadow_factor,
                            rim_mask,
                            sec_rim,
                        ),
                        Scene3dShadingMode::Sketch
                        | Scene3dShadingMode::Gouraud
                        | Scene3dShadingMode::Notan
                        | Scene3dShadingMode::LineArt => unreachable!(),
                    }
                }
            };

            // 统一叠加自发光（glow_color * glow_strength）
            if prepared.has_glow {
                add += prepared.glow_rgb;
            }
            // 避免极端多光源下乘性因子为负
            mul = mul.max(Vec3::ZERO);
            (mul, add)
        };
        (albedo, light_rgb, add_rgb)
    };

    // 参考线计算（支持外置 PNG 贴图、程序化结构/块面回退与中轴/交界/颈部细分过滤）
    let guide_argb = if want_guide {
        let lpos = v0.local_pos * b0 + v1.local_pos * b1 + v2.local_pos * b2;
        evaluate_guide_argb(
            asset,
            params,
            prepared.guide_opacity,
            uv,
            lpos,
            n_raw,
            hnp,
            face_front,
            pdata.is_head,
            prepared.guide_ys,
        )
    } else {
        0
    };

    let base_rgb = [
        (albedo.x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (albedo.y.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (albedo.z.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
    ];

    (
        base_rgb,
        uv,
        ndotv,
        n_raw,
        light_rgb.to_array(),
        add_rgb.to_array(),
        guide_argb,
    )
}

#[inline]
pub(crate) fn shade_surface_components(
    base_rgb: [u8; 3],
    light_rgb: [f32; 3],
    add_rgb: [f32; 3],
    guide_argb: u32,
    paint_rgba: [f32; 4],
    guide_above: bool,
    opacity_alpha_u32: u32,
) -> u32 {
    if opacity_alpha_u32 == 0 {
        return 0;
    }
    let mut rgb = [
        base_rgb[0] as f32 * (1.0 / 255.0),
        base_rgb[1] as f32 * (1.0 / 255.0),
        base_rgb[2] as f32 * (1.0 / 255.0),
    ];
    let has_guide = (guide_argb >> 24) != 0;
    let guide_rgba = if has_guide {
        unpack_argb_f32(guide_argb)
    } else {
        [0.0; 4]
    };

    if !guide_above && has_guide {
        rgb = blend_rgb_over(rgb, guide_rgba);
    }
    if paint_rgba[3] > 1e-4 {
        rgb = blend_rgb_over(rgb, paint_rgba);
    }
    if guide_above && has_guide {
        rgb = blend_rgb_over(rgb, guide_rgba);
    }

    let r = (rgb[0] * light_rgb[0] + add_rgb[0]).clamp(0.0, 1.0);
    let gr = (rgb[1] * light_rgb[1] + add_rgb[1]).clamp(0.0, 1.0);
    let b = (rgb[2] * light_rgb[2] + add_rgb[2]).clamp(0.0, 1.0);
    opacity_alpha_u32
        | (((r * 255.0 + 0.5) as u32) << 16)
        | (((gr * 255.0 + 0.5) as u32) << 8)
        | ((b * 255.0 + 0.5) as u32)
}

/// 仅清零 `prev_bbox \ new_bbox` 差集区域的旧像素（重叠区域在条带光栅化开始前由并行线程原地清零）。
pub(crate) fn clear_bbox_difference(
    out_canvas_argb: &mut [u32],
    cw: u32,
    ch: u32,
    prev_bbox: Option<(u32, u32, u32, u32)>,
    new_bbox: (u32, u32, u32, u32),
) {
    let Some((ox, oy, ow, oh)) = prev_bbox else {
        return;
    };
    if ow == 0 || oh == 0 {
        return;
    }
    let px0 = ox.min(cw);
    let py0 = oy.min(ch);
    let px1 = ox.saturating_add(ow).min(cw);
    let py1 = oy.saturating_add(oh).min(ch);
    if px0 >= px1 || py0 >= py1 {
        return;
    }

    let (nx, ny, nw, nh) = new_bbox;
    if nw == 0 || nh == 0 {
        for py in py0..py1 {
            let row = (py as usize) * (cw as usize);
            out_canvas_argb[row + px0 as usize..row + px1 as usize].fill(0);
        }
        return;
    }

    let bx0 = nx.min(cw);
    let by0 = ny.min(ch);
    let bx1 = nx.saturating_add(nw).min(cw);
    let by1 = ny.saturating_add(nh).min(ch);

    // Top strip: py0 .. min(py1, by0)
    let top_end = py1.min(by0);
    for py in py0..top_end {
        let row = (py as usize) * (cw as usize);
        out_canvas_argb[row + px0 as usize..row + px1 as usize].fill(0);
    }
    // Bottom strip: max(py0, by1) .. py1
    let bot_start = py0.max(by1);
    for py in bot_start..py1 {
        let row = (py as usize) * (cw as usize);
        out_canvas_argb[row + px0 as usize..row + px1 as usize].fill(0);
    }
    // Left / right strips on overlapping rows
    let mid_start = py0.max(by0);
    let mid_end = py1.min(by1);
    if mid_start < mid_end {
        let left_end = px1.min(bx0);
        let right_start = px0.max(bx1);
        for py in mid_start..mid_end {
            let row = (py as usize) * (cw as usize);
            if px0 < left_end {
                out_canvas_argb[row + px0 as usize..row + left_end as usize].fill(0);
            }
            if right_start < px1 {
                out_canvas_argb[row + right_start as usize..row + px1 as usize].fill(0);
            }
        }
    }
}

/// 计算单个可见像素的参考线 ARGB（被常规着色、Notan 2× SSAA 与 LineArt 1×/2× 共用）。
#[inline]
#[allow(clippy::too_many_arguments)]
fn compute_pixel_guide_argb(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    prepared: &PreparedScene3dFrame,
    pdata: &PrimDrawData,
    v0: &RasterVert,
    v1: &RasterVert,
    v2: &RasterVert,
    b0: f32,
    b1: f32,
    b2: f32,
    n_raw: Vec3,
) -> u32 {
    let uv = v0.uv * b0 + v1.uv * b1 + v2.uv * b2;
    let lpos = v0.local_pos * b0 + v1.local_pos * b1 + v2.local_pos * b2;
    let (hnp, hmask) = if asset.head_info.has_head {
        (
            v0.head_norm_pos * b0 + v1.head_norm_pos * b1 + v2.head_norm_pos * b2,
            v0.head_mask * b0 + v1.head_mask * b1 + v2.head_mask * b2,
        )
    } else {
        (Vec3::ZERO, 0.0)
    };
    let face_front = if asset.head_info.has_head && hmask > 0.01 {
        smoothstep(0.45, 0.82, hmask)
            * smoothstep(0.05, 0.38, hnp.z)
            * (1.0 - smoothstep(0.78, 1.02, hnp.x.abs()))
            * (1.0 - smoothstep(0.88, 1.12, hnp.y.abs()))
    } else {
        0.0
    };
    evaluate_guide_argb(
        asset,
        params,
        prepared.guide_opacity,
        uv,
        lpos,
        n_raw,
        hnp,
        face_front,
        pdata.is_head,
        prepared.guide_ys,
    )
}

/// 商业级二分（Notan）`2×` 超采样光栅化 + 预乘 Alpha `2×2` 降采样，支持单节点与多节点场景图。
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stylized_notan_2x_into_canvas<'a, FA, FP>(
    prepared: &PreparedScene3dFrame,
    params: &Scene3dRenderParams,
    cw: u32,
    asset_for: FA,
    paint_for: FP,
    out_canvas_argb: &mut [u32],
) where
    FA: Fn(u16) -> &'a Scene3dAsset + Sync,
    FP: Fn(u16) -> Option<(&'a [u32], u32, u32)> + Sync,
{
    let (bx, by, bw, bh) = prepared.bbox;
    if bw == 0 || bh == 0 {
        return;
    }
    let ss_bbox = (bx * 2, by * 2, bw * 2, bh * 2);
    let sbw = bw * 2;
    let sbh = bh * 2;
    let binned = build_binned_triangles_scaled(prepared, 2, ss_bbox, |pdata| {
        &asset_for(pdata.node_index).primitives[pdata.prim_index].indices
    });

    let want_guide = params.guide_mode != Scene3dGuideMode::Off && prepared.guide_opacity > 1e-4;
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = prepared.material_alpha_u32;
    let dual = &prepared.dual_lights;
    let threshold = params.notan_threshold;

    let mut ss_rgba = vec![0u8; (sbw as usize) * (sbh as usize) * 4];
    let band_h = SCENE3D_BAND_H;
    let band_rgba_len = (band_h as usize) * (sbw as usize) * 4;
    let num_bands = (sbh + band_h - 1) / band_h;

    let shade_band = |band_idx: u32, band_rgba: &mut [u8]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels =
                rasterize_band_visibility_bbox(band_idx, ss_bbox, prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            for di in 0..band_pixels {
                let tid = scratch.tri_id[di];
                if tid == VIS_MISS || tid == VIS_OUTLINE {
                    continue;
                }
                let tri = &binned.surf_tris[tid as usize];
                let pdata = &prepared.draw_prims[tri.p_idx as usize];
                let asset = asset_for(pdata.node_index);
                let vs = &pdata.verts;
                let v0 = &vs[tri.i0 as usize];
                let v1 = &vs[tri.i1 as usize];
                let v2 = &vs[tri.i2 as usize];

                let w0 = scratch.w0[di];
                let w1 = scratch.w1[di];
                let w2 = 1.0 - w0 - w1;
                let pw0 = w0 * v0.inv_w;
                let pw1 = w1 * v1.inv_w;
                let pw2 = w2 * v2.inv_w;
                let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
                let b0 = pw0 * inv_pw;
                let b1 = pw1 * inv_pw;
                let b2 = pw2 * inv_pw;

                let wpos = v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2;
                let n_geom = ((v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
                    * tri.normal_sign)
                    .normalize_or_zero();
                let n_raw = if prepared.has_normal_strength {
                    let view_v = (prepared.cam.cam_pos - wpos).normalize_or_zero();
                    apply_normal_strength_cold(
                        asset.head_info.has_head,
                        prepared.head_center_world,
                        wpos,
                        view_v,
                        n_geom,
                        params.material.normal_strength,
                    )
                } else {
                    n_geom
                };

                let ndl = if dual.key_enabled {
                    n_raw.dot(dual.key_dir)
                } else {
                    -1.0
                };
                let vis = if let Some(ref sm) = prepared.shadow_map {
                    sm.sample_visibility_pcf_bilinear(wpos, n_geom, dual.key_dir, 1.25)
                } else {
                    1.0
                };
                let srgb = eval_notan_srgb(ndl, vis, threshold);
                let base_rgb = [
                    (srgb[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                    (srgb[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                    (srgb[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                ];
                let guide_argb = if want_guide {
                    compute_pixel_guide_argb(
                        asset, params, prepared, pdata, v0, v1, v2, b0, b1, b2, n_raw,
                    )
                } else {
                    0
                };
                let paint_rgba = if let Some((p, tw, th)) = paint_for(pdata.node_index) {
                    let uv = v0.uv * b0 + v1.uv * b1 + v2.uv * b2;
                    sample_argb_bilinear_premul(p, tw, th, uv.x, uv.y)
                } else {
                    [0.0; 4]
                };
                let argb = shade_surface_components(
                    base_rgb,
                    [1.0, 1.0, 1.0],
                    [0.0, 0.0, 0.0],
                    guide_argb,
                    paint_rgba,
                    guide_above,
                    opacity_alpha_u32,
                );
                let dst = di * 4;
                band_rgba[dst] = ((argb >> 16) & 0xFF) as u8;
                band_rgba[dst + 1] = ((argb >> 8) & 0xFF) as u8;
                band_rgba[dst + 2] = (argb & 0xFF) as u8;
                band_rgba[dst + 3] = ((argb >> 24) & 0xFF) as u8;
            }
        });
    };

    #[cfg(not(target_family = "wasm"))]
    {
        ss_rgba
            .par_chunks_mut(band_rgba_len)
            .enumerate()
            .for_each(|(idx, br)| shade_band(idx as u32, br));
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let s = idx * band_rgba_len;
            let e = (s + band_rgba_len).min(ss_rgba.len());
            shade_band(idx as u32, &mut ss_rgba[s..e]);
        }
    }
    let _ = num_bands;

    let resolved = downsample_rgba_2x2_premul(&ss_rgba, bw, bh);
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;
    for ly in 0..bh as usize {
        let py = by as usize + ly;
        let out_row = &mut out_canvas_argb
            [py * cw_usize + bx as usize..py * cw_usize + bx as usize + bw_usize];
        let src_row = ly * bw_usize;
        for lx in 0..bw_usize {
            let si = (src_row + lx) * 4;
            out_row[lx] = rgba8_to_argb_u32(
                resolved[si],
                resolved[si + 1],
                resolved[si + 2],
                resolved[si + 3],
            );
        }
    }
}

/// 商业级屏幕空间线稿（LineArt）`1×` / `2×` 光栅化与墨线解算，支持单节点与多节点场景图。
/// 透明底输出（`transparent_bg = true`），并支持可选 2/3 阶明暗与参考线叠加。
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stylized_lineart_into_canvas<'a, FA>(
    prepared: &PreparedScene3dFrame,
    params: &Scene3dRenderParams,
    cw: u32,
    ch: u32,
    ss_scale: u32,
    asset_for: FA,
    out_canvas_argb: &mut [u32],
) where
    FA: Fn(u16) -> &'a Scene3dAsset + Sync,
{
    let (bx, by, bw, bh) = prepared.bbox;
    if bw == 0 || bh == 0 {
        return;
    }
    let ss_scale = ss_scale.clamp(1, 2);
    let ss_w = cw * ss_scale;
    let ss_h = ch * ss_scale;
    let ss_bbox = (bx * ss_scale, by * ss_scale, bw * ss_scale, bh * ss_scale);
    let (sbx, sby, sbw, sbh) = ss_bbox;
    let binned = build_binned_triangles_scaled(prepared, ss_scale, ss_bbox, |pdata| {
        &asset_for(pdata.node_index).primitives[pdata.prim_index].indices
    });

    let want_guide = params.guide_mode != Scene3dGuideMode::Off && prepared.guide_opacity > 1e-4;
    let use_shade = params.line_shade;
    // 轮廓解析保持整幅画布的投影坐标，只为可见区域及滤镜边缘分配采样点。
    let focal_y = 1.0 / (prepared.cam.fov_rad * 0.5).tan().max(1e-4);
    let filter = LineFilter::new(
        ss_w,
        ss_h,
        ss_scale as f32,
        focal_y,
        params.stylized_params(),
        true,
    );
    let margin = filter.border as u32;
    let x0 = sbx.saturating_sub(margin);
    let y0 = sby.saturating_sub(margin);
    let stride = ((sbx + sbw + margin).min(ss_w) - x0) as usize;
    let rows = ((sby + sbh + margin).min(ss_h) - y0) as usize;
    let local_x = (sbx - x0) as usize;
    let local_y = (sby - y0) as usize;
    let view_rot = Mat3::from_mat4(prepared.cam.view);
    let dual = &prepared.dual_lights;

    let mut samples = vec![StylizedLineSample::default(); stride * rows];
    let mut ss_guide_rgba = if want_guide {
        vec![0u8; (sbw as usize) * (sbh as usize) * 4]
    } else {
        Vec::new()
    };

    let band_h = SCENE3D_BAND_H;
    let num_bands = (sbh + band_h - 1) / band_h;
    let sbw_usize = sbw as usize;
    let sample_band_len = (band_h as usize) * stride;
    let guide_band_len = (band_h as usize) * sbw_usize * 4;

    let fill_band = |band_idx: u32,
                     band_samples: &mut [StylizedLineSample],
                     mut band_guide: Option<&mut [u8]>| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels =
                rasterize_band_visibility_bbox(band_idx, ss_bbox, prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            let rows_in_band = band_pixels / sbw_usize;
            for r in 0..rows_in_band {
                let local_row = r * sbw_usize;
                let dst_row =
                    &mut band_samples[r * stride + local_x..r * stride + local_x + sbw_usize];
                for lx in 0..sbw_usize {
                    let di = local_row + lx;
                    let tid = scratch.tri_id[di];
                    if tid == VIS_MISS || tid == VIS_OUTLINE {
                        continue;
                    }
                    let tri = &binned.surf_tris[tid as usize];
                    let pdata = &prepared.draw_prims[tri.p_idx as usize];
                    let asset = asset_for(pdata.node_index);
                    let vs = &pdata.verts;
                    let v0 = &vs[tri.i0 as usize];
                    let v1 = &vs[tri.i1 as usize];
                    let v2 = &vs[tri.i2 as usize];

                    let w0 = scratch.w0[di];
                    let w1 = scratch.w1[di];
                    let w2 = 1.0 - w0 - w1;
                    let pw0 = w0 * v0.inv_w;
                    let pw1 = w1 * v1.inv_w;
                    let pw2 = w2 * v2.inv_w;
                    let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
                    let b0 = pw0 * inv_pw;
                    let b1 = pw1 * inv_pw;
                    let b2 = pw2 * inv_pw;

                    let view_pos = v0.view_pos * b0 + v1.view_pos * b1 + v2.view_pos * b2;
                    let view_z = (-view_pos.z).max(1e-4);
                    let n_geom =
                        ((v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
                            * tri.normal_sign)
                            .normalize_or_zero();
                    let wpos = if use_shade || prepared.has_normal_strength {
                        v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2
                    } else {
                        Vec3::ZERO
                    };
                    let mut n_raw = if prepared.has_normal_strength {
                        let view_v = (prepared.cam.cam_pos - wpos).normalize_or_zero();
                        apply_normal_strength_cold(
                            asset.head_info.has_head,
                            prepared.head_center_world,
                            wpos,
                            view_v,
                            n_geom,
                            params.material.normal_strength,
                        )
                    } else {
                        n_geom
                    };
                    let mut n_view = (view_rot * n_raw).normalize_or_zero();
                    if n_view.length_squared() < 1e-6 {
                        n_view = Vec3::Z;
                    } else if pdata.double_sided && n_view.dot(-view_pos) < 0.0 {
                        n_view = -n_view;
                        n_raw = -n_raw;
                    }

                    let part_id = ((pdata.node_index as usize) * 16 + pdata.prim_index) as f32;
                    let shade_srgb = if use_shade {
                        let ndl = if dual.key_enabled {
                            n_raw.dot(dual.key_dir)
                        } else {
                            0.0
                        };
                        let vis = if let Some(ref sm) = prepared.shadow_map {
                            sm.sample_visibility_pcf_bilinear(wpos, n_geom, dual.key_dir, 1.25)
                        } else {
                            1.0
                        };
                        filter.surface_shade(ndl, vis)
                    } else {
                        [1.0, 1.0, 1.0]
                    };

                    dst_row[lx] = StylizedLineSample {
                        covered: true,
                        view_z,
                        normal_view: n_view.to_array(),
                        part_id,
                        shade_srgb,
                    };

                    if let Some(ref mut g_slice) = band_guide {
                        let g_argb = compute_pixel_guide_argb(
                            asset, params, prepared, pdata, v0, v1, v2, b0, b1, b2, n_raw,
                        );
                        if (g_argb >> 24) != 0 {
                            let gi = di * 4;
                            g_slice[gi] = ((g_argb >> 16) & 0xFF) as u8;
                            g_slice[gi + 1] = ((g_argb >> 8) & 0xFF) as u8;
                            g_slice[gi + 2] = (g_argb & 0xFF) as u8;
                            g_slice[gi + 3] = ((g_argb >> 24) & 0xFF) as u8;
                        }
                    }
                }
            }
        });
    };

    let sample_rows = &mut samples[local_y * stride..(local_y + sbh as usize) * stride];
    #[cfg(not(target_family = "wasm"))]
    {
        if want_guide {
            sample_rows
                .par_chunks_mut(sample_band_len)
                .zip(ss_guide_rgba.par_chunks_mut(guide_band_len))
                .enumerate()
                .for_each(|(idx, (bs, bg))| fill_band(idx as u32, bs, Some(bg)));
        } else {
            sample_rows
                .par_chunks_mut(sample_band_len)
                .enumerate()
                .for_each(|(idx, bs)| fill_band(idx as u32, bs, None));
        }
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let ss0 = idx * sample_band_len;
            let se0 = (ss0 + sample_band_len).min(sample_rows.len());
            if want_guide {
                let gs0 = idx * guide_band_len;
                let ge0 = (gs0 + guide_band_len).min(ss_guide_rgba.len());
                fill_band(
                    idx as u32,
                    &mut sample_rows[ss0..se0],
                    Some(&mut ss_guide_rgba[gs0..ge0]),
                );
            } else {
                fill_band(idx as u32, &mut sample_rows[ss0..se0], None);
            }
        }
    }
    let _ = num_bands;

    let image = LineBand {
        samples: &samples,
        x: x0 as usize,
        y: y0 as usize,
        width: stride,
        height: rows,
    };
    let resolved_rgba = filter.resolve(
        &image,
        (local_x, local_y, bw as usize, bh as usize),
        ss_scale as usize,
    );

    let guide_out_rgba = if want_guide {
        if ss_scale == 2 {
            Some(downsample_rgba_2x2_premul(&ss_guide_rgba, bw, bh))
        } else {
            Some(ss_guide_rgba)
        }
    } else {
        None
    };

    let opacity = params.material.opacity.clamp(0.0, 1.0);
    let scale_alpha = opacity < 0.999;
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;

    for ly in 0..bh as usize {
        let py = by as usize + ly;
        let out_row = &mut out_canvas_argb
            [py * cw_usize + bx as usize..py * cw_usize + bx as usize + bw_usize];
        for lx in 0..bw_usize {
            let si = (ly * bw_usize + lx) * 4;
            let mut a = resolved_rgba[si + 3];
            if scale_alpha && a > 0 {
                a = ((a as f32) * opacity + 0.5).clamp(0.0, 255.0) as u8;
            }
            let mut argb = rgba8_to_argb_u32(
                resolved_rgba[si],
                resolved_rgba[si + 1],
                resolved_rgba[si + 2],
                a,
            );
            if let Some(ref g_buf) = guide_out_rgba {
                let gi = (ly * bw_usize + lx) * 4;
                let ga = g_buf[gi + 3];
                if ga > 0 {
                    let g_argb = rgba8_to_argb_u32(g_buf[gi], g_buf[gi + 1], g_buf[gi + 2], ga);
                    argb = porter_duff_over_argb(argb, g_argb, 1.0);
                }
            }
            out_row[lx] = argb;
        }
    }
}

/// 完整渲染一帧 3D 图层，并输出紧凑 Surface G-Buffer 与整幅画布 ARGB8888 像素。
pub fn render_scene3d_frame(
    asset: &Scene3dAsset,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
) -> Scene3dFrameOutput {
    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let mut prepared = prepare_scene3d_frame(asset, params, cw, ch, true);
    let surface = prepared.surface.take().unwrap();
    let (_, _, bw, bh) = prepared.bbox;

    // 模型完全在画布外时直接返回空 bbox，零 G-Buffer 分配
    if bw == 0 || bh == 0 {
        let gbuffer = Scene3dGBuffer {
            canvas_w: cw,
            canvas_h: ch,
            bbox: (0, 0, 0, 0),
            pixels: Vec::new(),
            surface,
        };
        return Scene3dFrameOutput {
            canvas_w: cw,
            canvas_h: ch,
            bbox: (0, 0, 0, 0),
            canvas_argb: vec![0u32; (cw as usize) * (ch as usize)],
            gbuffer,
        };
    }

    let bbox = prepared.bbox;
    let binned = build_binned_triangles(asset, &prepared);
    let outline_argb = effective_outline_argb(params);

    // 4. 仅按紧凑 bbox 分配 G-Buffer，并按 Y-band 复用线程局部 L2 驻留 Visibility Buffer 并行光栅化
    let mut gb_pixels = vec![Scene3dGBufferPixel::default(); (bw as usize) * (bh as usize)];

    let band_h = SCENE3D_BAND_H;
    let num_bands = (bh + band_h - 1) / band_h;

    let shade_band_gbuffer = |band_idx: u32, band_gb: &mut [Scene3dGBufferPixel]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels = rasterize_band_visibility(band_idx, &prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            // Pass 3：仅对每个可见像素执行恰好一次着色写入 G-Buffer
            for di in 0..band_pixels {
                let tid = scratch.tri_id[di];
                if tid == VIS_MISS {
                    continue;
                }
                let z = scratch.depth[di];
                if tid == VIS_OUTLINE {
                    let slot = &mut band_gb[di];
                    slot.hit = 1;
                    slot.is_outline = 1;
                    slot.node_index = 0;
                    slot.depth = z;
                    slot.outline_argb = outline_argb;
                    continue;
                }
                let tri = &binned.surf_tris[tid as usize];
                let pdata = &prepared.draw_prims[tri.p_idx as usize];
                let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));
                let bcf = Vec3::new(
                    pdata.base_color_factor[0],
                    pdata.base_color_factor[1],
                    pdata.base_color_factor[2],
                );
                let w0 = scratch.w0[di];
                let w1 = scratch.w1[di];
                let w2 = 1.0 - w0 - w1;
                let (base_rgb, uv, ndotv, n_raw, light_rgb, add_rgb, guide_argb) =
                    evaluate_surface_pixel(
                        asset,
                        params,
                        &prepared,
                        pdata,
                        tex,
                        bcf,
                        tri.i0 as usize,
                        tri.i1 as usize,
                        tri.i2 as usize,
                        w0,
                        w1,
                        w2,
                        tri.normal_sign,
                        true,
                    );
                let slot = &mut band_gb[di];
                slot.hit = 1;
                slot.is_outline = 0;
                slot.node_index = pdata.node_index;
                slot.base_rgb = base_rgb;
                slot.u = uv.x;
                slot.v = uv.y;
                slot.depth = z;
                slot.ndotv = ndotv;
                slot.normal = n_raw.to_array();
                slot.light_rgb = light_rgb;
                slot.add_rgb = add_rgb;
                slot.guide_argb = guide_argb;
                slot.outline_argb = 0;
            }
        });
    };

    let band_len = (band_h as usize) * (bw as usize);
    #[cfg(not(target_family = "wasm"))]
    {
        gb_pixels
            .par_chunks_mut(band_len)
            .enumerate()
            .for_each(|(idx, gb)| {
                shade_band_gbuffer(idx as u32, gb);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let s = idx * band_len;
            let e = (s + band_len).min(gb_pixels.len());
            shade_band_gbuffer(idx as u32, &mut gb_pixels[s..e]);
        }
    }
    let _ = num_bands;

    let gbuffer = Scene3dGBuffer {
        canvas_w: cw,
        canvas_h: ch,
        bbox,
        pixels: gb_pixels,
        surface,
    };

    let mut canvas_argb = vec![0u32; (cw as usize) * (ch as usize)];
    match params.shading_mode {
        Scene3dShadingMode::LineArt => {
            let ss_scale = if should_use_stylized_ssaa(cw, ch) {
                2
            } else {
                1
            };
            render_stylized_lineart_into_canvas(
                &prepared,
                params,
                cw,
                ch,
                ss_scale,
                |_| asset,
                &mut canvas_argb,
            );
        }
        Scene3dShadingMode::Notan if should_use_stylized_ssaa(cw, ch) => {
            let paint_valid = paint_composited.filter(|p| {
                tex_w > 0 && tex_h > 0 && p.len() >= (tex_w as usize).saturating_mul(tex_h as usize)
            });
            render_stylized_notan_2x_into_canvas(
                &prepared,
                params,
                cw,
                |_| asset,
                |_| paint_valid.map(|p| (p, tex_w, tex_h)),
                &mut canvas_argb,
            );
        }
        _ => {
            recomposite_scene3d_from_gbuffer(
                &gbuffer,
                paint_composited,
                tex_w,
                tex_h,
                params,
                &mut canvas_argb,
                None,
            );
        }
    }

    Scene3dFrameOutput {
        canvas_w: cw,
        canvas_h: ch,
        bbox,
        canvas_argb,
        gbuffer,
    }
}

/// 交互旋转/缩放/平移无损快速渲染：
/// - 跳过 `TransformedSurfaceCache` 与 `Scene3dGBuffer` 构建；
/// - 原地复用调用方 `out_canvas_argb`，仅清零 `prev_bbox \ new_bbox` 差集并在每条 Y-band
///   内通过线程局部 L2 驻留 Visibility Buffer 消除 overdraw 着色、直写最终 ARGB8888 像素；
/// - 与 `render_scene3d_frame` 共用完全一致的着色数学，逐像素 100% 无损等价；
/// - 当 `paint_composited` 为 `None` 时完全跳过 UV 自绘层纹理采样；
/// - 返回本帧可见屏幕包围盒 `(x, y, w, h)`。
#[allow(clippy::too_many_arguments)]
pub fn render_scene3d_frame_interactive_into(
    asset: &Scene3dAsset,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
    prev_bbox: Option<(u32, u32, u32, u32)>,
    out_canvas_argb: &mut [u32],
    _depth_scratch: &mut Vec<f32>,
) -> (u32, u32, u32, u32) {
    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let total = (cw as usize).saturating_mul(ch as usize);
    if total == 0 || out_canvas_argb.len() < total {
        return (0, 0, 0, 0);
    }

    let prepared = prepare_scene3d_frame(asset, params, cw, ch, false);
    let (bx0, by0, bw, bh) = prepared.bbox;
    if bw == 0 || bh == 0 {
        clear_bbox_difference(out_canvas_argb, cw, ch, prev_bbox, (0, 0, 0, 0));
        return (0, 0, 0, 0);
    }

    clear_bbox_difference(out_canvas_argb, cw, ch, prev_bbox, prepared.bbox);

    // 线稿模式交互期走 1× 屏幕空间墨线解算，确保拖拽/四视图实时稳定出线稿
    if params.shading_mode == Scene3dShadingMode::LineArt {
        render_stylized_lineart_into_canvas(
            &prepared,
            params,
            cw,
            ch,
            1,
            |_| asset,
            out_canvas_argb,
        );
        return prepared.bbox;
    }

    let binned = build_binned_triangles(asset, &prepared);
    let outline_argb = effective_outline_argb(params);
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = prepared.material_alpha_u32;
    let paint_valid = paint_composited.filter(|p| {
        tex_w > 0 && tex_h > 0 && p.len() >= (tex_w as usize).saturating_mul(tex_h as usize)
    });
    let need_uv = paint_valid.is_some();

    let band_h = SCENE3D_BAND_H;
    let num_bands = (bh + band_h - 1) / band_h;
    let by1 = by0 + bh;
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;
    let bx0_usize = bx0 as usize;

    let rasterize_band_direct = |band_idx: u32, band_canvas: &mut [u32]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels = rasterize_band_visibility(band_idx, &prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            let rows_in_band = band_pixels / bw_usize;
            let band_tri = &scratch.tri_id[..band_pixels];
            let band_w0 = &scratch.w0[..band_pixels];
            let band_w1 = &scratch.w1[..band_pixels];

            // Pass 3：单遍顺序扫描条带内像素，未命中写 0、描边写描边色、命中仅着色 1 次直写画布
            for r in 0..rows_in_band {
                let local_row = r * bw_usize;
                let out_row =
                    &mut band_canvas[r * cw_usize + bx0_usize..r * cw_usize + bx0_usize + bw_usize];
                for lx in 0..bw_usize {
                    let di = local_row + lx;
                    let tid = band_tri[di];
                    if tid == VIS_MISS {
                        out_row[lx] = 0;
                        continue;
                    }
                    if tid == VIS_OUTLINE {
                        out_row[lx] = outline_argb;
                        continue;
                    }
                    let tri = &binned.surf_tris[tid as usize];
                    let pdata = &prepared.draw_prims[tri.p_idx as usize];
                    let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));
                    let bcf = Vec3::new(
                        pdata.base_color_factor[0],
                        pdata.base_color_factor[1],
                        pdata.base_color_factor[2],
                    );
                    let w0 = band_w0[di];
                    let w1 = band_w1[di];
                    let w2 = 1.0 - w0 - w1;
                    let (base_rgb, uv, _ndotv, _n_raw, light_rgb, add_rgb, guide_argb) =
                        evaluate_surface_pixel(
                            asset,
                            params,
                            &prepared,
                            pdata,
                            tex,
                            bcf,
                            tri.i0 as usize,
                            tri.i1 as usize,
                            tri.i2 as usize,
                            w0,
                            w1,
                            w2,
                            tri.normal_sign,
                            need_uv,
                        );
                    let paint_rgba = match paint_valid {
                        Some(p) => sample_argb_bilinear_premul(p, tex_w, tex_h, uv.x, uv.y),
                        None => [0.0; 4],
                    };
                    out_row[lx] = shade_surface_components(
                        base_rgb,
                        light_rgb,
                        add_rgb,
                        guide_argb,
                        paint_rgba,
                        guide_above,
                        opacity_alpha_u32,
                    );
                }
            }
        });
    };

    let canvas_bbox_rows =
        &mut out_canvas_argb[(by0 as usize * cw_usize)..(by1 as usize * cw_usize)];
    let canvas_band_len = (band_h as usize) * cw_usize;

    #[cfg(not(target_family = "wasm"))]
    {
        canvas_bbox_rows
            .par_chunks_mut(canvas_band_len)
            .enumerate()
            .for_each(|(idx, bc)| {
                rasterize_band_direct(idx as u32, bc);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let cs = idx * canvas_band_len;
            let ce = (cs + canvas_band_len).min(canvas_bbox_rows.len());
            rasterize_band_direct(idx as u32, &mut canvas_bbox_rows[cs..ce]);
        }
    }
    let _ = num_bands;

    prepared.bbox
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn evaluate_guide_argb(
    asset: &Scene3dAsset,
    params: &Scene3dRenderParams,
    opacity: f32,
    uv: Vec2,
    local_pos: Vec3,
    n_world: Vec3,
    hnp: Vec3,
    face_front: f32,
    is_head: bool,
    guide_ys: [f32; 4],
) -> u32 {
    let mode = params.guide_mode;
    let want_planes = matches!(mode, Scene3dGuideMode::ColorPlanes | Scene3dGuideMode::Both);
    let want_lines = matches!(
        mode,
        Scene3dGuideMode::StructureLines | Scene3dGuideMode::Both
    );
    let show_center = params.guide_show_center_line;
    let show_plane_break = params.guide_show_plane_break;
    let show_neck_planes = params.guide_show_neck_planes;
    let is_neck_zone = asset.head_info.has_head && hnp.y < -0.78;

    let mut acc = 0u32;

    if want_planes && (show_plane_break || show_neck_planes) {
        let allow_plane_here = if is_neck_zone {
            show_neck_planes
        } else {
            show_plane_break
        };
        if allow_plane_here {
            let plane_argb = if let Some(ref tex) = asset.guide_planes_tex {
                let [r, g, b, a] = tex.sample_bilinear_rgba(uv);
                pack_argb_f32(r, g, b, a * 0.55)
            } else {
                // 轻量程序化体块分区回退：按法线六向（顶/底/前/后/左/右）区分柔和色块
                let ax = n_world.x.abs();
                let ay = n_world.y.abs();
                let az = n_world.z.abs();
                let col = if ay >= ax && ay >= az {
                    if n_world.y >= 0.0 {
                        Vec3::new(0.96, 0.84, 0.52) // 顶面暖黄
                    } else {
                        Vec3::new(0.36, 0.42, 0.62) // 底面冷蓝灰
                    }
                } else if az >= ax {
                    if n_world.z >= 0.0 {
                        Vec3::new(0.95, 0.68, 0.66) // 正面柔红
                    } else {
                        Vec3::new(0.54, 0.60, 0.78) // 背面冷紫
                    }
                } else if n_world.x >= 0.0 {
                    Vec3::new(0.56, 0.82, 0.72) // 左侧青绿
                } else {
                    Vec3::new(0.56, 0.74, 0.88) // 右侧天蓝
                };
                pack_argb_f32(col.x, col.y, col.z, 0.34)
            };
            if (plane_argb >> 24) != 0 {
                acc = porter_duff_over_argb(acc, plane_argb, 1.0);
            }
        }
    }

    if want_lines {
        let line_argb = if let Some(ref tex) = asset.guide_structure_tex {
            let allow_tex = if is_neck_zone && !show_neck_planes {
                false
            } else if !show_center && hnp.x.abs() < 0.032 && face_front > 0.1 {
                false
            } else {
                true
            };
            if allow_tex {
                let [r, g, b, a] = tex.sample_bilinear_rgba(uv);
                pack_argb_f32(r, g, b, a)
            } else {
                0
            }
        } else if asset.head_info.has_head && (is_head || face_front > 0.04) && face_front > 0.04 {
            // 二次元人头十字五官比例线（中轴线 + 眉/眼/鼻/口线 + 正侧面交界线）
            let c_line = if show_center {
                1.0 - smoothstep(0.011, 0.024, hnp.x.abs())
            } else {
                0.0
            };
            let b_line = 1.0 - smoothstep(0.008, 0.020, (hnp.y - guide_ys[0]).abs());
            let e_line = 1.0 - smoothstep(0.011, 0.024, (hnp.y - guide_ys[1]).abs());
            let n_line = 1.0 - smoothstep(0.007, 0.019, (hnp.y - guide_ys[2]).abs());
            let m_line = 1.0 - smoothstep(0.007, 0.019, (hnp.y - guide_ys[3]).abs());
            let plane_break = if show_plane_break {
                (1.0 - smoothstep(0.012, 0.028, (hnp.x.abs() - 0.60).abs())) * 0.68
            } else {
                0.0
            };
            let sec_g = b_line.max(n_line).max(m_line).max(plane_break) * face_front * 0.65;
            let pri_g = c_line.max(e_line) * face_front * 0.90;
            if pri_g >= sec_g && pri_g > 0.02 {
                pack_argb_f32(0.88, 0.28, 0.44, pri_g)
            } else if sec_g > 0.02 {
                pack_argb_f32(0.28, 0.55, 0.85, sec_g)
            } else {
                0
            }
        } else {
            // 任意外部模型轻量程序化经纬网格 + 中轴红线
            let center_line = if show_center {
                1.0 - smoothstep(0.006, 0.014, local_pos.x.abs())
            } else {
                0.0
            };
            let step = 0.20f32;
            let gx = ((local_pos.x / step).fract().abs() - 0.5).abs();
            let gy = ((local_pos.y / step).fract().abs() - 0.5).abs();
            let gz = ((local_pos.z / step).fract().abs() - 0.5).abs();
            let grid_y = 1.0 - smoothstep(0.455, 0.495, gy);
            let grid_xz =
                (1.0 - smoothstep(0.46, 0.495, gx)).max(1.0 - smoothstep(0.46, 0.495, gz));
            let g_alpha = if show_plane_break {
                (grid_y * 0.42).max(grid_xz * 0.28)
            } else {
                0.0
            };
            if center_line > 0.05 {
                pack_argb_f32(0.88, 0.28, 0.44, center_line * 0.85)
            } else if g_alpha > 0.02 {
                pack_argb_f32(0.26, 0.52, 0.82, g_alpha)
            } else {
                0
            }
        };
        if (line_argb >> 24) != 0 {
            acc = porter_duff_over_argb(acc, line_argb, 1.0);
        }
    }

    if (acc >> 24) == 0 {
        0
    } else {
        let a = (((acc >> 24) as f32) * opacity).round().clamp(0.0, 255.0) as u32;
        (a << 24) | (acc & 0x00FF_FFFF)
    }
}

/// 相机未动时，用缓存的紧凑 G-Buffer + 最新 `paint_composited` 微秒级重合成到 `out_canvas_argb`。
///
/// 仅清零并更新 `dirty_canvas_rect`（若为 `None` 则更新全画布，且仅对与 `gbuffer.bbox` 相交区域做着色）。
pub fn recomposite_scene3d_from_gbuffer(
    gbuffer: &Scene3dGBuffer,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    out_canvas_argb: &mut [u32],
    dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
) {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    if cw == 0 || ch == 0 || out_canvas_argb.len() < (cw as usize) * (ch as usize) {
        return;
    }

    let (dx0, dy0, dx1, dy1) = clamp_rect_bounds(dirty_canvas_rect, cw, ch);
    if dx0 >= dx1 || dy0 >= dy1 {
        return;
    }

    // 清空脏区
    for py in dy0..dy1 {
        let row = (py as usize) * (cw as usize);
        out_canvas_argb[row + dx0 as usize..row + dx1 as usize].fill(0);
    }

    let (bx, by, bw, bh) = gbuffer.bbox;
    if bw == 0 || bh == 0 || gbuffer.pixels.len() < (bw as usize) * (bh as usize) {
        return;
    }
    let ix0 = dx0.max(bx);
    let iy0 = dy0.max(by);
    let ix1 = dx1.min(bx + bw);
    let iy1 = dy1.min(by + bh);
    if ix0 >= ix1 || iy0 >= iy1 {
        return;
    }

    let paint_valid = paint_composited.filter(|p| {
        tex_w > 0 && tex_h > 0 && p.len() >= (tex_w as usize).saturating_mul(tex_h as usize)
    });
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = material_opacity_alpha_u32(params);
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;

    let shade_row = |py: u32, out_row: &mut [u32]| {
        let gb_row = ((py - by) as usize) * bw_usize;
        if let Some(paint) = paint_valid {
            for px in ix0..ix1 {
                let g = &gbuffer.pixels[gb_row + (px - bx) as usize];
                if g.hit == 0 {
                    continue;
                }
                if g.is_outline != 0 {
                    out_row[px as usize] = g.outline_argb;
                    continue;
                }
                let paint_rgba = sample_argb_bilinear_premul(paint, tex_w, tex_h, g.u, g.v);
                out_row[px as usize] =
                    shade_gbuffer_pixel(g, paint_rgba, guide_above, opacity_alpha_u32);
            }
        } else {
            for px in ix0..ix1 {
                let g = &gbuffer.pixels[gb_row + (px - bx) as usize];
                if g.hit == 0 {
                    continue;
                }
                if g.is_outline != 0 {
                    out_row[px as usize] = g.outline_argb;
                    continue;
                }
                out_row[px as usize] =
                    shade_gbuffer_pixel(g, [0.0; 4], guide_above, opacity_alpha_u32);
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        let area = ((ix1 - ix0) as usize).saturating_mul((iy1 - iy0) as usize);
        if area >= 65_536 {
            let rows_slice =
                &mut out_canvas_argb[(iy0 as usize * cw_usize)..(iy1 as usize * cw_usize)];
            rows_slice
                .par_chunks_mut(cw_usize)
                .enumerate()
                .for_each(|(ri, out_row)| {
                    shade_row(iy0 + ri as u32, out_row);
                });
        } else {
            for py in iy0..iy1 {
                let start = (py as usize) * cw_usize;
                shade_row(py, &mut out_canvas_argb[start..start + cw_usize]);
            }
        }
    }
    #[cfg(target_family = "wasm")]
    {
        for py in iy0..iy1 {
            let start = (py as usize) * cw_usize;
            shade_row(py, &mut out_canvas_argb[start..start + cw_usize]);
        }
    }
}

/// 落笔前将当前激活自绘子层的无光照颜色精确投影到画布，作为橡皮擦/涂抹/液化/混色笔刷的代理底图。
pub fn project_paint_sublayer_unlit_to_canvas(
    gbuffer: &Scene3dGBuffer,
    sublayer_pixels: &[u32],
    tex_w: u32,
    tex_h: u32,
    out_canvas_argb: &mut [u32],
) {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    let total = (cw as usize).saturating_mul(ch as usize);
    if total == 0 || out_canvas_argb.len() < total {
        return;
    }
    out_canvas_argb[..total].fill(0);

    let (bx, by, bw, bh) = gbuffer.bbox;
    if bw == 0
        || bh == 0
        || tex_w == 0
        || tex_h == 0
        || sublayer_pixels.len() < (tex_w as usize).saturating_mul(tex_h as usize)
        || gbuffer.pixels.len() < (bw as usize) * (bh as usize)
    {
        return;
    }

    for ly in 0..bh {
        let out_row = ((by + ly) as usize) * (cw as usize);
        let gb_row = (ly as usize) * (bw as usize);
        for lx in 0..bw {
            let g = &gbuffer.pixels[gb_row + lx as usize];
            if g.hit == 0 || g.is_outline != 0 {
                continue;
            }
            let [r, g_c, b, a] =
                sample_argb_bilinear_premul(sublayer_pixels, tex_w, tex_h, g.u, g.v);
            if a > 1e-4 {
                out_canvas_argb[out_row + (bx + lx) as usize] = pack_argb_f32(r, g_c, b, a);
            }
        }
    }
}

/// 落笔期间实时预览合成：将 2D `proxy_argb` 与 G-Buffer 光照、底模、参考线、其他上下自绘子层和描边即时合成。
///
/// - `proxy_mode == Overlay`：调用方把当前激活子层原有内容合并进 `other_below_paint`，`proxy_argb` 为透明底新笔触；
/// - `proxy_mode == Replace`：`proxy_argb` 为修改后的激活子层无光照投影，`other_below_paint` 为其下方的其它子层。
#[allow(clippy::too_many_arguments)]
pub fn composite_stroke_proxy_with_gbuffer(
    gbuffer: &Scene3dGBuffer,
    proxy_argb: &[u32],
    _proxy_mode: Scene3dProxyMode,
    other_below_paint: Option<&[u32]>,
    other_above_paint: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    out_canvas_argb: &mut [u32],
    dirty_rect: Option<(u32, u32, u32, u32)>,
) {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    let total = (cw as usize).saturating_mul(ch as usize);
    if total == 0 || out_canvas_argb.len() < total || proxy_argb.len() < total {
        return;
    }

    let (dx0, dy0, dx1, dy1) = clamp_rect_bounds(dirty_rect, cw, ch);
    if dx0 >= dx1 || dy0 >= dy1 {
        return;
    }

    for py in dy0..dy1 {
        let row = (py as usize) * (cw as usize);
        out_canvas_argb[row + dx0 as usize..row + dx1 as usize].fill(0);
    }

    let (bx, by, bw, bh) = gbuffer.bbox;
    if bw == 0 || bh == 0 || gbuffer.pixels.len() < (bw as usize) * (bh as usize) {
        return;
    }
    let ix0 = dx0.max(bx);
    let iy0 = dy0.max(by);
    let ix1 = dx1.min(bx + bw);
    let iy1 = dy1.min(by + bh);
    if ix0 >= ix1 || iy0 >= iy1 {
        return;
    }

    let tex_len = (tex_w as usize).saturating_mul(tex_h as usize);
    let below_valid = other_below_paint.filter(|p| tex_w > 0 && tex_h > 0 && p.len() >= tex_len);
    let above_valid = other_above_paint.filter(|p| tex_w > 0 && tex_h > 0 && p.len() >= tex_len);
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = material_opacity_alpha_u32(params);

    for py in iy0..iy1 {
        let row = (py as usize) * (cw as usize);
        let gb_row = ((py - by) as usize) * (bw as usize);
        for px in ix0..ix1 {
            let g = &gbuffer.pixels[gb_row + (px - bx) as usize];
            if g.hit == 0 {
                continue;
            }
            if g.is_outline != 0 {
                out_canvas_argb[row + px as usize] = g.outline_argb;
                continue;
            }
            let mut paint_rgba = below_valid
                .map(|p| sample_argb_bilinear_premul(p, tex_w, tex_h, g.u, g.v))
                .unwrap_or([0.0; 4]);

            let proxy_px = proxy_argb[row + px as usize];
            if (proxy_px >> 24) != 0 {
                let pr = unpack_argb_f32(proxy_px);
                paint_rgba = over_rgba_f32(paint_rgba, pr);
            }

            if let Some(above) = above_valid {
                let ab = sample_argb_bilinear_premul(above, tex_w, tex_h, g.u, g.v);
                if ab[3] > 1e-4 {
                    paint_rgba = over_rgba_f32(paint_rgba, ab);
                }
            }

            out_canvas_argb[row + px as usize] =
                shade_gbuffer_pixel(g, paint_rgba, guide_above, opacity_alpha_u32);
        }
    }
}

#[inline]
pub(crate) fn shade_gbuffer_pixel(
    g: &Scene3dGBufferPixel,
    paint_rgba: [f32; 4],
    guide_above: bool,
    opacity_alpha_u32: u32,
) -> u32 {
    shade_surface_components(
        g.base_rgb,
        g.light_rgb,
        g.add_rgb,
        g.guide_argb,
        paint_rgba,
        guide_above,
        opacity_alpha_u32,
    )
}

// ============================================================================
// 工业级全笔刷 2D -> 3D UV 投影回投
// ============================================================================

/// 将屏幕 2D 代理画布内容精确投影回投到 3D 模型的目标 UV 自绘子层。
///
/// 特性：
/// - `Overlay` 模式：透明底新笔触按 Straight-Alpha Porter-Duff Over 叠加到目标子层；
/// - `Replace` 模式：对比 `proxy_base_argb`，仅回写真正发生变化的像素，未触碰区域零重采样；
/// - 屏幕脏区三角形裁剪 + G-Buffer 深度遮挡防穿模 + 掠射角 `N·V` 柔和衰减 + 预乘双线性采样；
/// - `symmetry_x`：在 3D 模型归一化局部空间执行 `X -> -X` 精确左右对称回投（任意斜视角有效）；
/// - 2px UV 岛外接缝外扩（Dilation），不污染 UV 岛内部或刚被橡皮擦除的区域；
/// - 返回被修改的 UV 脏矩形 `Option<(x, y, w, h)>`，供上层 64×64 Tile Undo 使用。
#[allow(clippy::too_many_arguments)]
pub fn bake_screen_proxy_to_paint_sublayer(
    gbuffer: &Scene3dGBuffer,
    proxy_argb: &[u32],
    proxy_base_argb: Option<&[u32]>,
    proxy_mode: Scene3dProxyMode,
    dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
    symmetry_x: bool,
    target_pixels: &mut [u32],
    tex_w: u32,
    tex_h: u32,
) -> Option<(u32, u32, u32, u32)> {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    let canvas_len = (cw as usize).saturating_mul(ch as usize);
    let tex_len = (tex_w as usize).saturating_mul(tex_h as usize);
    if canvas_len == 0
        || tex_len == 0
        || proxy_argb.len() < canvas_len
        || target_pixels.len() < tex_len
    {
        return None;
    }
    let (bx, by, bw, bh) = gbuffer.bbox;
    if bw == 0 || bh == 0 {
        return None;
    }

    let (dx0, dy0, dx1, dy1) = clamp_rect_bounds(dirty_canvas_rect, cw, ch);
    // 与模型可见 bbox 求交并外扩 1px 保护双线性采样边界
    let sx_min = dx0.max(bx).saturating_sub(1);
    let sy_min = dy0.max(by).saturating_sub(1);
    let sx_max = dx1.min(bx + bw).saturating_add(1).min(cw);
    let sy_max = dy1.min(by + bh).saturating_add(1).min(ch);
    if sx_min >= sx_max || sy_min >= sy_max {
        return None;
    }
    let dirty_f = (sx_min as f32, sy_min as f32, sx_max as f32, sy_max as f32);

    let proxy_base_valid = proxy_base_argb.filter(|b| b.len() >= canvas_len);
    let surface = &gbuffer.surface;
    let model_mat = surface.model_mat;
    let model_rot = Mat3::from_mat4(model_mat);
    let view_proj = surface.view_proj;
    let cam_pos = surface.cam_pos;
    let wf = cw as f32;
    let hf = ch as f32;
    let tw_m1 = (tex_w - 1).max(1) as f32;
    let th_m1 = (tex_h - 1).max(1) as f32;

    // 防止三角形共享边重复叠加，并追踪 UV 岛覆盖以便 2px 接缝外扩绝不污染岛内/橡皮擦区域
    let mut written_mask = vec![0u8; tex_len];
    let mut min_tx = tex_w;
    let mut min_ty = tex_h;
    let mut max_tx = 0u32;
    let mut max_ty = 0u32;
    let mut any_written = false;

    let project_point_screen = |lp: Vec3| -> Option<(f32, f32, f32)> {
        let wp = model_mat.transform_point3(lp);
        let clip = view_proj * wp.extend(1.0);
        if clip.w <= 1e-5 {
            return None;
        }
        let inv_w = 1.0 / clip.w;
        let ndc_x = clip.x * inv_w;
        let ndc_y = clip.y * inv_w;
        let ndc_z = clip.z * inv_w;
        let sx = (ndc_x * 0.5 + 0.5) * wf - 0.5;
        let sy = (0.5 - ndc_y * 0.5) * hf - 0.5;
        Some((sx, sy, ndc_z))
    };

    // 尝试将局部点/法线（原始或 X 镜像）投影到屏幕并采样代理画布
    let try_sample_proxy =
        |lp: Vec3, ln: Vec3, double_sided: bool, mirror: bool| -> Option<([f32; 4], f32)> {
            let (p_loc, n_loc) = if mirror {
                (Vec3::new(-lp.x, lp.y, lp.z), Vec3::new(-ln.x, ln.y, ln.z))
            } else {
                (lp, ln)
            };
            let wp = model_mat.transform_point3(p_loc);
            let wn = (model_rot * n_loc).normalize_or_zero();
            let view_dir = (cam_pos - wp).normalize_or_zero();
            let raw_ndotv = wn.dot(view_dir);
            let ndotv = if double_sided {
                raw_ndotv.abs()
            } else {
                raw_ndotv
            };
            if ndotv <= 0.08 {
                return None;
            }

            let clip = view_proj * wp.extend(1.0);
            if clip.w <= 1e-5 {
                return None;
            }
            let inv_w = 1.0 / clip.w;
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            let ndc_z = clip.z * inv_w;
            if ndc_z < -1.0 || ndc_z > 1.0 {
                return None;
            }

            let sx = (ndc_x * 0.5 + 0.5) * wf - 0.5;
            let sy = (0.5 - ndc_y * 0.5) * hf - 0.5;
            if sx < dirty_f.0 - 0.5
                || sx > dirty_f.2 + 0.5
                || sy < dirty_f.1 - 0.5
                || sy > dirty_f.3 + 0.5
            {
                return None;
            }
            if sx < 0.0 || sx >= wf || sy < 0.0 || sy >= hf {
                return None;
            }

            // 深度遮挡检查（取中心及紧邻有效 G-Buffer 最小深度，防自遮挡且严格挡住背面遮挡物）
            let cx = sx.round().clamp(0.0, wf - 1.0) as u32;
            let cy = sy.round().clamp(0.0, hf - 1.0) as u32;
            let mut min_gb_depth = f32::INFINITY;
            let mut any_surface_hit = false;
            for oy in -1i32..=1 {
                let ny = cy as i32 + oy;
                if ny < 0 || ny >= ch as i32 {
                    continue;
                }
                for ox in -1i32..=1 {
                    let nx = cx as i32 + ox;
                    if nx < 0 || nx >= cw as i32 {
                        continue;
                    }
                    if let Some(gp) = gbuffer.get(nx as u32, ny as u32) {
                        if gp.hit != 0 && gp.is_outline == 0 {
                            any_surface_hit = true;
                            min_gb_depth = min_gb_depth.min(gp.depth);
                        }
                    }
                }
            }
            if !any_surface_hit {
                return None;
            }
            // 深度容差：允许平面内微小斜率差异，但可靠拦住前方器官/肢体遮挡
            if ndc_z > min_gb_depth + 0.0045 {
                return None;
            }

            let grazing = smoothstep(0.08, 0.28, ndotv);
            if grazing <= 1e-4 {
                return None;
            }

            match proxy_mode {
                Scene3dProxyMode::Overlay => {
                    let rgba = sample_screen_argb_bilinear_premul(proxy_argb, cw, ch, sx, sy);
                    if rgba[3] <= 1e-4 {
                        return None;
                    }
                    Some((rgba, grazing))
                }
                Scene3dProxyMode::Replace => {
                    if let Some(base) = proxy_base_valid {
                        if !screen_neighborhood_changed(proxy_argb, base, cw, ch, sx, sy) {
                            return None;
                        }
                    }
                    let rgba = sample_screen_argb_bilinear_premul(proxy_argb, cw, ch, sx, sy);
                    Some((rgba, grazing))
                }
            }
        };

    for prim in &surface.primitives {
        for tri in prim.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 >= prim.positions_local.len()
                || i1 >= prim.positions_local.len()
                || i2 >= prim.positions_local.len()
            {
                continue;
            }

            // 路径 A：原始三角形屏幕投影检查
            let s0 = prim.screen_xy[i0];
            let s1 = prim.screen_xy[i1];
            let s2 = prim.screen_xy[i2];
            let s_area = (s1.x - s0.x) * (s2.y - s0.y) - (s2.x - s0.x) * (s1.y - s0.y);
            let front_ok = prim.double_sided || s_area < -1e-4;
            let direct_hit = front_ok && {
                let tmin_x = s0.x.min(s1.x).min(s2.x);
                let tmax_x = s0.x.max(s1.x).max(s2.x);
                let tmin_y = s0.y.min(s1.y).min(s2.y);
                let tmax_y = s0.y.max(s1.y).max(s2.y);
                tmax_x >= dirty_f.0 - 2.0
                    && tmin_x <= dirty_f.2 + 2.0
                    && tmax_y >= dirty_f.1 - 2.0
                    && tmin_y <= dirty_f.3 + 2.0
            };

            // 路径 B：开启 3D 左右对称时，检查镜像三角形（局部 X -> -X）屏幕投影是否与脏区相交
            let mirror_hit = symmetry_x && {
                let p0m = Vec3::new(
                    -prim.positions_local[i0].x,
                    prim.positions_local[i0].y,
                    prim.positions_local[i0].z,
                );
                let p1m = Vec3::new(
                    -prim.positions_local[i1].x,
                    prim.positions_local[i1].y,
                    prim.positions_local[i1].z,
                );
                let p2m = Vec3::new(
                    -prim.positions_local[i2].x,
                    prim.positions_local[i2].y,
                    prim.positions_local[i2].z,
                );
                match (
                    project_point_screen(p0m),
                    project_point_screen(p1m),
                    project_point_screen(p2m),
                ) {
                    (Some((x0, y0, _)), Some((x1, y1, _)), Some((x2, y2, _))) => {
                        let tmin_x = x0.min(x1).min(x2);
                        let tmax_x = x0.max(x1).max(x2);
                        let tmin_y = y0.min(y1).min(y2);
                        let tmax_y = y0.max(y1).max(y2);
                        tmax_x >= dirty_f.0 - 2.0
                            && tmin_x <= dirty_f.2 + 2.0
                            && tmax_y >= dirty_f.1 - 2.0
                            && tmin_y <= dirty_f.3 + 2.0
                    }
                    _ => false,
                }
            };

            if !direct_hit && !mirror_hit {
                continue;
            }

            // 在 UV 空间光栅化该三角形
            let uv0 = prim.uvs[i0];
            let uv1 = prim.uvs[i1];
            let uv2 = prim.uvs[i2];
            let ux0 = uv0.x * tw_m1;
            let uy0 = uv0.y * th_m1;
            let ux1 = uv1.x * tw_m1;
            let uy1 = uv1.y * th_m1;
            let ux2 = uv2.x * tw_m1;
            let uy2 = uv2.y * th_m1;

            let uv_area = (ux1 - ux0) * (uy2 - uy0) - (ux2 - ux0) * (uy1 - uy0);
            if uv_area.abs() < 1e-6 {
                continue;
            }
            let inv_uv_area = 1.0 / uv_area;

            let u_min = ux0.min(ux1).min(ux2).floor() as i32 - 1;
            let u_max = ux0.max(ux1).max(ux2).ceil() as i32 + 1;
            let v_min = uy0.min(uy1).min(uy2).floor() as i32 - 1;
            let v_max = uy0.max(uy1).max(uy2).ceil() as i32 + 1;

            let p0 = prim.positions_local[i0];
            let p1 = prim.positions_local[i1];
            let p2 = prim.positions_local[i2];
            let n0 = prim.normals_local[i0];
            let n1 = prim.normals_local[i1];
            let n2 = prim.normals_local[i2];

            for iv in v_min..=v_max {
                let fy = iv as f32;
                let ty = iv.rem_euclid(tex_h as i32) as u32;
                let row = (ty as usize) * (tex_w as usize);
                for iu in u_min..=u_max {
                    let fx = iu as f32;
                    let w0 = ((ux1 - fx) * (uy2 - fy) - (ux2 - fx) * (uy1 - fy)) * inv_uv_area;
                    let w1 = ((ux2 - fx) * (uy0 - fy) - (ux0 - fx) * (uy2 - fy)) * inv_uv_area;
                    let w2 = 1.0 - w0 - w1;
                    // 轻微容差覆盖 UV 岛边缘半像素，但仍严格要求在三角形内
                    if w0 < -0.015 || w1 < -0.015 || w2 < -0.015 {
                        continue;
                    }
                    let tx = iu.rem_euclid(tex_w as i32) as u32;
                    let idx = row + tx as usize;
                    if written_mask[idx] != 0 {
                        continue;
                    }

                    let cw0 = w0.max(0.0);
                    let cw1 = w1.max(0.0);
                    let cw2 = w2.max(0.0);
                    let csum = (cw0 + cw1 + cw2).max(1e-6);
                    let b0 = cw0 / csum;
                    let b1 = cw1 / csum;
                    let b2 = cw2 / csum;

                    let lp = p0 * b0 + p1 * b1 + p2 * b2;
                    let ln = (n0 * b0 + n1 * b1 + n2 * b2).normalize_or_zero();

                    let sampled = if direct_hit {
                        try_sample_proxy(lp, ln, prim.double_sided, false).or_else(|| {
                            if mirror_hit {
                                try_sample_proxy(lp, ln, prim.double_sided, true)
                            } else {
                                None
                            }
                        })
                    } else if mirror_hit {
                        try_sample_proxy(lp, ln, prim.double_sided, true)
                    } else {
                        None
                    };

                    let Some((rgba, grazing)) = sampled else {
                        continue;
                    };

                    let old_px = target_pixels[idx];
                    let new_px = match proxy_mode {
                        Scene3dProxyMode::Overlay => {
                            let eff_src = pack_argb_f32(rgba[0], rgba[1], rgba[2], rgba[3]);
                            porter_duff_over_argb(old_px, eff_src, grazing)
                        }
                        Scene3dProxyMode::Replace => {
                            if grazing >= 0.999 {
                                pack_argb_f32(rgba[0], rgba[1], rgba[2], rgba[3])
                            } else {
                                lerp_argb_premul(old_px, rgba, grazing)
                            }
                        }
                    };

                    if new_px != old_px {
                        target_pixels[idx] = new_px;
                        written_mask[idx] = 1;
                        any_written = true;
                        min_tx = min_tx.min(tx);
                        min_ty = min_ty.min(ty);
                        max_tx = max_tx.max(tx);
                        max_ty = max_ty.max(ty);
                    }
                }
            }
        }
    }

    if !any_written {
        return None;
    }

    // 2px UV 接缝外扩（Dilation）：仅向 UV 岛外的透明 padding 区域外扩，绝不污染岛内未画区域或橡皮擦区域
    let pad = 3u32;
    let dx0_uv = min_tx.saturating_sub(pad);
    let dy0_uv = min_ty.saturating_sub(pad);
    let dx1_uv = (max_tx + 1 + pad).min(tex_w);
    let dy1_uv = (max_ty + 1 + pad).min(tex_h);
    let dw = (dx1_uv - dx0_uv) as usize;
    let dh = (dy1_uv - dy0_uv) as usize;

    if dw > 0 && dh > 0 {
        let mut uv_island_covered = vec![0u8; dw * dh];
        mark_uv_island_coverage(
            &surface.primitives,
            tex_w,
            tex_h,
            dx0_uv,
            dy0_uv,
            dx1_uv,
            dy1_uv,
            &mut uv_island_covered,
        );

        let mut source_frontier = vec![0u8; dw * dh];
        for ly in 0..dh {
            let ty = dy0_uv as usize + ly;
            let trow = ty * (tex_w as usize);
            let lrow = ly * dw;
            for lx in 0..dw {
                let tx = dx0_uv as usize + lx;
                let idx = trow + tx;
                if written_mask[idx] != 0 && (target_pixels[idx] >> 24) != 0 {
                    source_frontier[lrow + lx] = 1;
                }
            }
        }

        // 执行 2 轮 1px 8-邻域外扩
        for _pass in 0..2 {
            let mut next_writes: Vec<(usize, usize, u32)> = Vec::new();
            for ly in 0..dh {
                let ty = dy0_uv + ly as u32;
                let trow = (ty as usize) * (tex_w as usize);
                for lx in 0..dw {
                    let lidx = ly * dw + lx;
                    // 仅填充位于 UV 岛外且当前完全透明的 padding 纹素
                    if uv_island_covered[lidx] != 0 {
                        continue;
                    }
                    let tx = dx0_uv + lx as u32;
                    let tidx = trow + tx as usize;
                    if (target_pixels[tidx] >> 24) != 0 {
                        continue;
                    }

                    let mut r_sum = 0.0f32;
                    let mut g_sum = 0.0f32;
                    let mut b_sum = 0.0f32;
                    let mut a_sum = 0.0f32;
                    let mut w_sum = 0.0f32;

                    for oy in -1i32..=1 {
                        let nly = ly as i32 + oy;
                        if nly < 0 || nly >= dh as i32 {
                            continue;
                        }
                        for ox in -1i32..=1 {
                            if ox == 0 && oy == 0 {
                                continue;
                            }
                            let nlx = lx as i32 + ox;
                            if nlx < 0 || nlx >= dw as i32 {
                                continue;
                            }
                            let nlidx = (nly as usize) * dw + (nlx as usize);
                            if source_frontier[nlidx] == 0 {
                                continue;
                            }
                            let ntx = dx0_uv + nlx as u32;
                            let nty = dy0_uv + nly as u32;
                            let npx =
                                target_pixels[(nty as usize) * (tex_w as usize) + ntx as usize];
                            let na = ((npx >> 24) & 0xFF) as f32;
                            if na <= 0.0 {
                                continue;
                            }
                            let wt = if ox == 0 || oy == 0 { 1.0 } else { 0.707 };
                            r_sum += (((npx >> 16) & 0xFF) as f32) * wt;
                            g_sum += (((npx >> 8) & 0xFF) as f32) * wt;
                            b_sum += ((npx & 0xFF) as f32) * wt;
                            a_sum += na * wt;
                            w_sum += wt;
                        }
                    }

                    if w_sum > 0.0 {
                        let inv = 1.0 / w_sum;
                        let a = (a_sum * inv).round().clamp(1.0, 255.0) as u32;
                        let r = (r_sum * inv).round().clamp(0.0, 255.0) as u32;
                        let g = (g_sum * inv).round().clamp(0.0, 255.0) as u32;
                        let b = (b_sum * inv).round().clamp(0.0, 255.0) as u32;
                        next_writes.push((lx, ly, (a << 24) | (r << 16) | (g << 8) | b));
                    }
                }
            }

            if next_writes.is_empty() {
                break;
            }
            for (lx, ly, px) in next_writes {
                let tx = dx0_uv + lx as u32;
                let ty = dy0_uv + ly as u32;
                target_pixels[(ty as usize) * (tex_w as usize) + tx as usize] = px;
                source_frontier[ly * dw + lx] = 1;
                min_tx = min_tx.min(tx);
                min_ty = min_ty.min(ty);
                max_tx = max_tx.max(tx);
                max_ty = max_ty.max(ty);
            }
        }
    }

    Some((min_tx, min_ty, max_tx - min_tx + 1, max_ty - min_ty + 1))
}

#[allow(clippy::too_many_arguments)]
fn mark_uv_island_coverage(
    prims: &[TransformedPrimitiveCache],
    tex_w: u32,
    tex_h: u32,
    rx0: u32,
    ry0: u32,
    rx1: u32,
    ry1: u32,
    covered: &mut [u8],
) {
    let dw = (rx1 - rx0) as usize;
    let tw_m1 = (tex_w - 1).max(1) as f32;
    let th_m1 = (tex_h - 1).max(1) as f32;
    let f_rx0 = rx0 as f32;
    let f_ry0 = ry0 as f32;
    let f_rx1 = rx1 as f32;
    let f_ry1 = ry1 as f32;

    for prim in prims {
        for tri in prim.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 >= prim.uvs.len() || i1 >= prim.uvs.len() || i2 >= prim.uvs.len() {
                continue;
            }
            let ux0 = prim.uvs[i0].x * tw_m1;
            let uy0 = prim.uvs[i0].y * th_m1;
            let ux1 = prim.uvs[i1].x * tw_m1;
            let uy1 = prim.uvs[i1].y * th_m1;
            let ux2 = prim.uvs[i2].x * tw_m1;
            let uy2 = prim.uvs[i2].y * th_m1;

            let min_u = ux0.min(ux1).min(ux2);
            let max_u = ux0.max(ux1).max(ux2);
            let min_v = uy0.min(uy1).min(uy2);
            let max_v = uy0.max(uy1).max(uy2);
            if max_u < f_rx0 || min_u > f_rx1 || max_v < f_ry0 || min_v > f_ry1 {
                continue;
            }

            let area = (ux1 - ux0) * (uy2 - uy0) - (ux2 - ux0) * (uy1 - uy0);
            if area.abs() < 1e-6 {
                continue;
            }
            let inv_area = 1.0 / area;
            let u0 = (min_u.floor() as i32).max(rx0 as i32);
            let u1 = (max_u.ceil() as i32).min(rx1 as i32 - 1);
            let v0 = (min_v.floor() as i32).max(ry0 as i32);
            let v1 = (max_v.ceil() as i32).min(ry1 as i32 - 1);

            for iv in v0..=v1 {
                let fy = iv as f32;
                let lrow = (iv as u32 - ry0) as usize * dw;
                for iu in u0..=u1 {
                    let fx = iu as f32;
                    let w0 = ((ux1 - fx) * (uy2 - fy) - (ux2 - fx) * (uy1 - fy)) * inv_area;
                    let w1 = ((ux2 - fx) * (uy0 - fy) - (ux0 - fx) * (uy2 - fy)) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= -0.015 && w1 >= -0.015 && w2 >= -0.015 {
                        covered[lrow + (iu as u32 - rx0) as usize] = 1;
                    }
                }
            }
        }
    }
}

// ============================================================================
// 3D 相机一键同步 MisaRin2 透视尺
// ============================================================================

/// 同步到 MisaRin2 透视尺的 1/2/3 点灭点与地平线坐标（画布像素空间）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SyncedPerspectiveGuide {
    /// 1 = 一点透视, 2 = 两点透视, 3 = 三点透视
    pub mode: u8,
    pub horizon_y: f64,
    pub vp1: (f64, f64),
    pub vp2: Option<(f64, f64)>,
    pub vp3: Option<(f64, f64)>,
}

/// 用相机 `view_proj` 精确投影世界正交轴无穷远点 `(1,0,0,0)`, `(0,0,1,0)`, `(0,1,0,0)`，
/// 按偏航角与俯仰角自动输出 1 点、2 点或 3 点透视尺坐标（画布像素空间，带安全 clamp 防无穷远爆炸）。
pub fn compute_perspective_guide_from_camera(
    camera: &Scene3dCamera,
    canvas_w: u32,
    canvas_h: u32,
) -> SyncedPerspectiveGuide {
    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let wf = cw as f64;
    let hf = ch as f64;
    let cam = compute_camera_matrices(camera, cw, ch);
    let vp_mat = cam.view_proj;
    let max_coord = wf.max(hf) * 12.0;

    let project_inf_dir = |dir: Vec3| -> Option<(f64, f64)> {
        let clip = vp_mat * Vec4::new(dir.x, dir.y, dir.z, 0.0);
        if clip.w.abs() < 1e-4 {
            return None;
        }
        let ndc_x = (clip.x / clip.w) as f64;
        let ndc_y = (clip.y / clip.w) as f64;
        if !ndc_x.is_finite() || !ndc_y.is_finite() {
            return None;
        }
        let sx = ((ndc_x * 0.5 + 0.5) * wf).clamp(-max_coord, wf + max_coord);
        let sy = ((0.5 - ndc_y * 0.5) * hf).clamp(-max_coord, hf + max_coord);
        Some((sx, sy))
    };

    // 水平面正前方无穷远点确定精确地平线高度
    let yaw_r = camera.yaw_deg.to_radians();
    let horiz_fwd = Vec3::new(-yaw_r.sin(), 0.0, -yaw_r.cos());
    let horizon_pt = project_inf_dir(horiz_fwd).unwrap_or((wf * 0.5, hf * 0.5));
    let horizon_y = horizon_pt.1;

    let vp_x = project_inf_dir(Vec3::X);
    let vp_z = project_inf_dir(Vec3::Z);
    let vp_y = project_inf_dir(Vec3::Y);

    let yaw_rem = camera.yaw_deg.rem_euclid(90.0);
    let yaw_off_axis = yaw_rem.min(90.0 - yaw_rem);
    let abs_pitch = camera.pitch_deg.abs();

    // 选出最靠近画面中心的正交水平主轴灭点（用于 1 点透视）
    let center_dist = |p: (f64, f64)| (p.0 - wf * 0.5).hypot(p.1 - hf * 0.5);
    let primary_horiz = match (vp_x, vp_z) {
        (Some(px), Some(pz)) => {
            if center_dist(px) <= center_dist(pz) {
                px
            } else {
                pz
            }
        }
        (Some(px), None) => px,
        (None, Some(pz)) => pz,
        (None, None) => (wf * 0.5, horizon_y),
    };

    // 3 点透视：明显仰视或俯视（|pitch| >= 10°）且垂直灭点有效
    if abs_pitch >= 10.0 {
        if let Some(p3) = vp_y {
            let (p1, p2) = match (vp_x, vp_z) {
                (Some(a), Some(b)) if (a.0 - b.0).abs() > 1.0 => {
                    if a.0 <= b.0 {
                        (a, b)
                    } else {
                        (b, a)
                    }
                }
                _ => {
                    // 相机正对坐标轴且抬头/低头时，取对称水平灭点保证 3 点尺完整可用
                    let span = wf * 1.6;
                    (
                        (
                            (primary_horiz.0 - span).clamp(-max_coord, wf + max_coord),
                            horizon_y,
                        ),
                        (
                            (primary_horiz.0 + span).clamp(-max_coord, wf + max_coord),
                            horizon_y,
                        ),
                    )
                }
            };
            return SyncedPerspectiveGuide {
                mode: 3,
                horizon_y,
                vp1: p1,
                vp2: Some(p2),
                vp3: Some(p3),
            };
        }
    }

    // 2 点透视：水平偏离主轴（yaw_off_axis >= 6°）且 X/Z 两水平灭点均有效
    if yaw_off_axis >= 6.0 {
        if let (Some(a), Some(b)) = (vp_x, vp_z) {
            let (left, right) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            return SyncedPerspectiveGuide {
                mode: 2,
                horizon_y,
                vp1: left,
                vp2: Some(right),
                vp3: None,
            };
        }
    }

    // 1 点透视：平视正对主轴
    SyncedPerspectiveGuide {
        mode: 1,
        horizon_y,
        vp1: primary_horiz,
        vp2: None,
        vp3: None,
    }
}

// ============================================================================
// 像素颜色、混合、采样与脏区工具函数
// ============================================================================

#[inline]
fn clamp_rect_bounds(rect: Option<(u32, u32, u32, u32)>, w: u32, h: u32) -> (u32, u32, u32, u32) {
    match rect {
        Some((x, y, rw, rh)) => {
            let x0 = x.min(w);
            let y0 = y.min(h);
            let x1 = x0.saturating_add(rw).min(w);
            let y1 = y0.saturating_add(rh).min(h);
            (x0, y0, x1, y1)
        }
        None => (0, 0, w, h),
    }
}

#[inline]
fn unpack_argb_f32(c: u32) -> [f32; 4] {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        ((c >> 24) & 0xFF) as f32 / 255.0,
    ]
}

#[inline]
fn pack_argb_f32(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let ai = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    if ai == 0 {
        return 0;
    }
    let ri = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let gi = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let bi = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (ai << 24) | (ri << 16) | (gi << 8) | bi
}

#[inline]
fn blend_rgb_over(dst: [f32; 3], src: [f32; 4]) -> [f32; 3] {
    let a = src[3].clamp(0.0, 1.0);
    let inv = 1.0 - a;
    [
        src[0] * a + dst[0] * inv,
        src[1] * a + dst[1] * inv,
        src[2] * a + dst[2] * inv,
    ]
}

#[inline]
fn over_rgba_f32(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let sa = src[3].clamp(0.0, 1.0);
    if sa <= 1e-6 {
        return dst;
    }
    let da = dst[3].clamp(0.0, 1.0);
    if da <= 1e-6 {
        return src;
    }
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-6 {
        return [0.0; 4];
    }
    let inv_out = 1.0 / out_a;
    let d_factor = da * (1.0 - sa);
    [
        (src[0] * sa + dst[0] * d_factor) * inv_out,
        (src[1] * sa + dst[1] * d_factor) * inv_out,
        (src[2] * sa + dst[2] * d_factor) * inv_out,
        out_a,
    ]
}

/// 标准 Straight-Alpha Porter-Duff Over（支持上层乘性 opacity）
#[inline]
fn porter_duff_over_argb(dst: u32, src: u32, opacity: f32) -> u32 {
    let sa_u8 = (src >> 24) & 0xFF;
    if sa_u8 == 0 || opacity <= 1e-5 {
        return dst;
    }
    let sa = (sa_u8 as f32 / 255.0) * opacity.clamp(0.0, 1.0);
    if sa <= 1e-6 {
        return dst;
    }
    let da_u8 = (dst >> 24) & 0xFF;
    if da_u8 == 0 {
        let a = (sa * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
        return if a == 0 {
            0
        } else {
            (a << 24) | (src & 0x00FF_FFFF)
        };
    }
    if sa >= 0.9999 {
        return 0xFF00_0000 | (src & 0x00FF_FFFF);
    }

    let da = da_u8 as f32 / 255.0;
    let d_w = da * (1.0 - sa);
    let out_a = sa + d_w;
    if out_a <= 1e-6 {
        return 0;
    }
    let inv_a = 1.0 / out_a;

    let sr = ((src >> 16) & 0xFF) as f32;
    let sg = ((src >> 8) & 0xFF) as f32;
    let sb = (src & 0xFF) as f32;

    let dr = ((dst >> 16) & 0xFF) as f32;
    let dg = ((dst >> 8) & 0xFF) as f32;
    let db = (dst & 0xFF) as f32;

    let r = ((sr * sa + dr * d_w) * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = ((sg * sa + dg * d_w) * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let b = ((sb * sa + db * d_w) * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let a = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

#[inline]
fn lerp_argb_premul(old_argb: u32, target_rgba: [f32; 4], t: f32) -> u32 {
    let old = unpack_argb_f32(old_argb);
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let oa = old[3] * inv + target_rgba[3] * t;
    if oa <= 1e-5 {
        return 0;
    }
    let inv_a = 1.0 / oa;
    let r = (old[0] * old[3] * inv + target_rgba[0] * target_rgba[3] * t) * inv_a;
    let g = (old[1] * old[3] * inv + target_rgba[1] * target_rgba[3] * t) * inv_a;
    let b = (old[2] * old[3] * inv + target_rgba[2] * target_rgba[3] * t) * inv_a;
    pack_argb_f32(r, g, b, oa)
}

/// UV 空间 ARGB8888 预乘双线性采样（防透明边界黑晕）
#[inline]
pub(crate) fn sample_argb_bilinear_premul(buf: &[u32], w: u32, h: u32, u: f32, v: f32) -> [f32; 4] {
    let uu = if (0.0..1.0).contains(&u) {
        u
    } else {
        u.rem_euclid(1.0)
    };
    let vv = if (0.0..1.0).contains(&v) {
        v
    } else {
        v.rem_euclid(1.0)
    };
    let fx = uu * (w - 1).max(1) as f32;
    let fy = vv * (h - 1).max(1) as f32;
    sample_screen_argb_bilinear_premul(buf, w, h, fx, fy)
}

/// 像素坐标空间 ARGB8888 预乘双线性采样
#[inline]
fn sample_screen_argb_bilinear_premul(buf: &[u32], w: u32, h: u32, fx: f32, fy: f32) -> [f32; 4] {
    let fx = fx.clamp(0.0, (w - 1) as f32);
    let fy = fy.clamp(0.0, (h - 1) as f32);
    let x0 = (fx.floor() as u32).min(w - 1);
    let y0 = (fy.floor() as u32).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let p00 = buf[(y0 as usize) * (w as usize) + x0 as usize];
    let p10 = buf[(y0 as usize) * (w as usize) + x1 as usize];
    let p01 = buf[(y1 as usize) * (w as usize) + x0 as usize];
    let p11 = buf[(y1 as usize) * (w as usize) + x1 as usize];
    if ((p00 | p10 | p01 | p11) >> 24) == 0 {
        return [0.0; 4];
    }

    let to_pm = |c: u32| -> [f32; 4] {
        let a = ((c >> 24) & 0xFF) as f32 / 255.0;
        [
            (((c >> 16) & 0xFF) as f32 / 255.0) * a,
            (((c >> 8) & 0xFF) as f32 / 255.0) * a,
            ((c & 0xFF) as f32 / 255.0) * a,
            a,
        ]
    };
    let c00 = to_pm(p00);
    let c10 = to_pm(p10);
    let c01 = to_pm(p01);
    let c11 = to_pm(p11);

    let mut pm = [0.0f32; 4];
    for i in 0..4 {
        let r0 = c00[i] + (c10[i] - c00[i]) * tx;
        let r1 = c01[i] + (c11[i] - c01[i]) * tx;
        pm[i] = r0 + (r1 - r0) * ty;
    }
    if pm[3] > 1e-5 {
        let inv = 1.0 / pm[3];
        [
            (pm[0] * inv).clamp(0.0, 1.0),
            (pm[1] * inv).clamp(0.0, 1.0),
            (pm[2] * inv).clamp(0.0, 1.0),
            pm[3].clamp(0.0, 1.0),
        ]
    } else {
        [0.0; 4]
    }
}

#[inline]
fn screen_neighborhood_changed(
    proxy: &[u32],
    base: &[u32],
    w: u32,
    h: u32,
    fx: f32,
    fy: f32,
) -> bool {
    let fx = fx.clamp(0.0, (w - 1) as f32);
    let fy = fy.clamp(0.0, (h - 1) as f32);
    let x0 = (fx.floor() as u32).min(w - 1);
    let y0 = (fy.floor() as u32).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let i00 = (y0 as usize) * (w as usize) + x0 as usize;
    let i10 = (y0 as usize) * (w as usize) + x1 as usize;
    let i01 = (y1 as usize) * (w as usize) + x0 as usize;
    let i11 = (y1 as usize) * (w as usize) + x1 as usize;
    proxy[i00] != base[i00]
        || proxy[i10] != base[i10]
        || proxy[i01] != base[i01]
        || proxy[i11] != base[i11]
}

// ============================================================================
// GLB 二进制访问器解析辅助（支持 u8/u16/u32 索引、稀疏访问器与完整边界校验）
// ============================================================================

fn read_buffer_view<'a>(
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

fn accessor_slice<'a>(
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

fn read_vec2_accessor(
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

fn read_vec3_accessor(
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

fn read_vec4_norm_accessor(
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

fn read_joints_accessor(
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

fn read_indices_accessor(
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

fn read_mat4_accessor(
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

fn read_vec3_opt(v: Option<&serde_json::Value>) -> Option<Vec3> {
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

fn read_quat_opt(v: Option<&serde_json::Value>) -> Option<Quat> {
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
fn decode_base64_str(input: &str) -> Result<Vec<u8>, &'static str> {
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// 构造一个带节点 TRS 变换的最小合法 GLB（正面朝 +Z 的对称矩形板，UV 覆盖 [0.1, 0.9] 留出 UV 岛边界以便测试 2px Dilation）
    fn build_minimal_transformed_quad_glb() -> Vec<u8> {
        // 局部顶点：未居中且放大 2 倍，由父节点 translation + scale 变换，用于验证节点层级与自动归一化
        let positions: [[f32; 3]; 4] = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ];
        let normals: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
        // UV 刻意收缩在 [0.15, 0.85]，便于验证岛外 2px Dilation
        let uvs: [[f32; 2]; 4] = [[0.15, 0.85], [0.85, 0.85], [0.85, 0.15], [0.15, 0.15]];
        let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];

        let mut bin = Vec::new();
        let pos_off = bin.len();
        for p in &positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_off;

        let norm_off = bin.len();
        for n in &normals {
            for c in n {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_len = bin.len() - norm_off;

        let uv_off = bin.len();
        for uv in &uvs {
            for c in uv {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let uv_len = bin.len() - uv_off;

        let idx_off = bin.len();
        for &idx in &indices {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let json_val = serde_json::json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [
                {
                    "name": "RootOffset",
                    "translation": [10.0, -5.0, 3.0],
                    "scale": [2.0, 2.0, 2.0],
                    "children": [1]
                },
                {
                    "name": "QuadChild",
                    "translation": [0.0, 1.0, 0.0],
                    "mesh": 0
                }
            ],
            "materials": [
                {
                    "name": "QuadMat",
                    "doubleSided": false,
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.92, 0.88, 0.84, 1.0]
                    }
                }
            ],
            "meshes": [
                {
                    "name": "TestQuad",
                    "primitives": [
                        {
                            "attributes": {
                                "POSITION": 0,
                                "NORMAL": 1,
                                "TEXCOORD_0": 2
                            },
                            "indices": 3,
                            "material": 0
                        }
                    ]
                }
            ],
            "bufferViews": [
                { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
                { "buffer": 0, "byteOffset": norm_off, "byteLength": norm_len },
                { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len },
                { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
                { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" },
                { "bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR" }
            ],
            "buffers": [
                { "byteLength": bin.len() }
            ]
        });

        let mut json_bytes = serde_json::to_vec(&json_val).unwrap();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes()); // glTF
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // JSON
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // BIN
        glb.extend_from_slice(&bin);
        glb
    }

    #[test]
    fn load_minimal_transformed_glb_and_render_gbuffer() {
        let glb = build_minimal_transformed_quad_glb();
        let asset = Scene3dAsset::from_glb_bytes(&glb, None).expect("minimal GLB should load");
        assert_eq!(asset.vertex_count(), 4);
        assert_eq!(asset.triangle_count(), 2);
        assert!(!asset.has_view_morphs);
        // 父节点 translation=(10,-5,3), scale=2 + 子节点 translation=(0,1,0) => 世界中心 (10, -3, 3)，宽 4.0
        assert!((asset.normalize_center - Vec3::new(10.0, -3.0, 3.0)).length() < 1e-4);
        assert!((asset.normalize_scale - 0.4).abs() < 1e-4);

        let mut params = Scene3dRenderParams::default();
        params.show_outline = false;
        params.guide_mode = Scene3dGuideMode::Both;
        let frame = render_scene3d_frame(&asset, None, 128, 128, &params, 256, 256);

        assert!(frame.bbox.2 > 40 && frame.bbox.3 > 40);
        assert!(
            frame.bbox.2 < 256 && frame.bbox.3 < 256,
            "bbox should be compact"
        );
        let hit_cnt = frame.gbuffer.hit_pixel_count();
        assert!(hit_cnt > 1000, "expected substantial hits, got {hit_cnt}");

        // 中心像素应当命中且 UV 位于 (0.5, 0.5)
        let center_gb = frame
            .gbuffer
            .get(128, 128)
            .expect("center should be in bbox");
        assert_eq!(center_gb.hit, 1);
        assert!((center_gb.u - 0.5).abs() < 0.03);
        assert!((center_gb.v - 0.5).abs() < 0.03);
        assert_ne!(frame.canvas_argb[128 * 256 + 128] >> 24, 0);
    }

    #[test]
    fn optional_anime_female_6head_glb_loads_and_renders() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let glb_path =
            manifest_dir.join("../../design-demos/anime-pose-lab/assets/anime_female_6head.glb");
        let meta_path = manifest_dir
            .join("../../design-demos/anime-pose-lab/assets/anime_female_6head_meta.json");
        if !glb_path.exists() {
            return;
        }
        let glb = std::fs::read(&glb_path).unwrap();
        let meta = std::fs::read(&meta_path).ok();
        let asset = Scene3dAsset::from_glb_bytes(&glb, meta.as_deref())
            .expect("anime_female_6head.glb should load");
        assert!(asset.has_view_morphs, "should detect vd_g_* morphs");
        assert!(asset.head_info.has_head);

        let mut params = Scene3dRenderParams::default();
        params.camera.yaw_deg = 28.0;
        let frame = render_scene3d_frame(&asset, None, 256, 256, &params, 240, 240);
        assert!(frame.gbuffer.hit_pixel_count() > 2000);
        let opaque_pixels = frame.canvas_argb.iter().filter(|&&c| (c >> 24) > 0).count();
        assert!(opaque_pixels > 2000);
    }

    #[test]
    fn bake_overlay_replace_and_3d_symmetry_x_on_oblique_angle() {
        let glb = build_minimal_transformed_quad_glb();
        let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

        // 使用 3/4 斜视角（yaw = 32°）测试回投 + 3D 空间对称
        let mut params = Scene3dRenderParams::default();
        params.show_outline = false;
        params.camera.yaw_deg = 32.0;
        params.camera.pitch_deg = -6.0;
        params.camera.distance = 2.4;

        let cw = 256u32;
        let ch = 256u32;
        let tex_w = 128u32;
        let tex_h = 128u32;
        let frame = render_scene3d_frame(&asset, None, tex_w, tex_h, &params, cw, ch);

        // 定位模型左半侧（UV u ≈ 0.30, v ≈ 0.50）对应的屏幕像素
        let mut target_sx = None;
        let mut target_sy = None;
        let mut best_dist = f32::INFINITY;
        let (bx, by, bw, bh) = frame.gbuffer.bbox;
        for ly in 0..bh {
            for lx in 0..bw {
                let px = bx + lx;
                let py = by + ly;
                if let Some(g) = frame.gbuffer.get(px, py) {
                    if g.hit != 0 && g.is_outline == 0 {
                        let d = (g.u - 0.30).hypot(g.v - 0.50);
                        if d < best_dist {
                            best_dist = d;
                            target_sx = Some(px);
                            target_sy = Some(py);
                        }
                    }
                }
            }
        }
        let sx = target_sx.expect("should find left-side surface pixel");
        let sy = target_sy.unwrap();

        // 1. 测试 Overlay + symmetry_x：只在左半侧画一个红色圆点
        let mut proxy_overlay = vec![0u32; (cw * ch) as usize];
        let red = 0xFFFF_2020u32;
        for py in sy.saturating_sub(6)..=(sy + 6).min(ch - 1) {
            for px in sx.saturating_sub(6)..=(sx + 6).min(cw - 1) {
                let dx = px as i32 - sx as i32;
                let dy = py as i32 - sy as i32;
                if dx * dx + dy * dy <= 36 {
                    proxy_overlay[(py * cw + px) as usize] = red;
                }
            }
        }

        let mut paint_tex = vec![0u32; (tex_w * tex_h) as usize];
        let dirty_uv = bake_screen_proxy_to_paint_sublayer(
            &frame.gbuffer,
            &proxy_overlay,
            None,
            Scene3dProxyMode::Overlay,
            Some((sx.saturating_sub(8), sy.saturating_sub(8), 18, 18)),
            true,
            &mut paint_tex,
            tex_w,
            tex_h,
        );
        assert!(
            dirty_uv.is_some(),
            "Overlay bake should return dirty UV rect"
        );

        // 检查左侧 UV (u ≈ 0.30, v ≈ 0.50) 和对称右侧 UV (u ≈ 0.70, v ≈ 0.50) 都被准确涂红
        let left_tx = (0.30 * (tex_w - 1) as f32).round() as usize;
        let right_tx = (0.70 * (tex_w - 1) as f32).round() as usize;
        let mid_ty = (0.50 * (tex_h - 1) as f32).round() as usize;
        let left_px = paint_tex[mid_ty * tex_w as usize + left_tx];
        let right_px = paint_tex[mid_ty * tex_w as usize + right_tx];
        assert!(
            (left_px >> 24) > 200 && ((left_px >> 16) & 0xFF) > 220,
            "left UV should be red: 0x{left_px:08X}"
        );
        assert!(
            (right_px >> 24) > 200 && ((right_px >> 16) & 0xFF) > 220,
            "right symmetric UV should also be red under oblique 32deg camera: 0x{right_px:08X}"
        );

        // 检查未触碰的顶部 UV 区域严格保持透明 0
        let untouched_ty = (0.22 * (tex_h - 1) as f32).round() as usize;
        assert_eq!(paint_tex[untouched_ty * tex_w as usize + left_tx], 0);

        // 2. 测试 Replace 模式（橡皮擦）：仅擦除左侧红点，验证未碰区域（右侧对称红点）零变化
        let mut base_unlit = vec![0u32; (cw * ch) as usize];
        project_paint_sublayer_unlit_to_canvas(
            &frame.gbuffer,
            &paint_tex,
            tex_w,
            tex_h,
            &mut base_unlit,
        );
        assert_ne!(base_unlit[(sy * cw + sx) as usize] >> 24, 0);

        let mut modified_proxy = base_unlit.clone();
        for py in sy.saturating_sub(3)..=(sy + 3).min(ch - 1) {
            for px in sx.saturating_sub(3)..=(sx + 3).min(cw - 1) {
                modified_proxy[(py * cw + px) as usize] = 0;
            }
        }
        let right_before = paint_tex[mid_ty * tex_w as usize + right_tx];
        let dirty_erase = bake_screen_proxy_to_paint_sublayer(
            &frame.gbuffer,
            &modified_proxy,
            Some(&base_unlit),
            Scene3dProxyMode::Replace,
            Some((sx.saturating_sub(5), sy.saturating_sub(5), 12, 12)),
            false,
            &mut paint_tex,
            tex_w,
            tex_h,
        );
        assert!(dirty_erase.is_some());
        let left_after = paint_tex[mid_ty * tex_w as usize + left_tx];
        let right_after = paint_tex[mid_ty * tex_w as usize + right_tx];
        assert_eq!(
            left_after >> 24,
            0,
            "erased center should become transparent"
        );
        assert_eq!(
            right_after, right_before,
            "untouched right side must have zero resampling drift"
        );
    }

    #[test]
    fn recomposite_from_gbuffer_matches_full_render_and_is_faster() {
        let glb = build_minimal_transformed_quad_glb();
        let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

        let tex_w = 128u32;
        let tex_h = 128u32;
        let mut sub1 = Scene3dPaintSublayer::new_empty("l1", "Base", tex_w, tex_h);
        {
            let px = Arc::make_mut(&mut sub1.pixels);
            for y in 30..90 {
                for x in 30..90 {
                    px[(y * tex_w + x) as usize] = 0xCC30_80EE;
                }
            }
        }
        let mut sub2 = Scene3dPaintSublayer::new_empty("l2", "Line", tex_w, tex_h);
        sub2.opacity = 0.75;
        {
            let px = Arc::make_mut(&mut sub2.pixels);
            for y in 50..70 {
                for x in 25..100 {
                    px[(y * tex_w + x) as usize] = 0xFFFF_4060;
                }
            }
        }
        let mut composited = Vec::new();
        composite_paint_sublayers(&[sub1, sub2], tex_w, tex_h, None, &mut composited);

        let params = Scene3dRenderParams::default();
        let t0 = Instant::now();
        let full = render_scene3d_frame(&asset, Some(&composited), tex_w, tex_h, &params, 320, 320);
        let full_dt = t0.elapsed();

        let mut recomposited = vec![0u32; 320 * 320];
        let t1 = Instant::now();
        recomposite_scene3d_from_gbuffer(
            &full.gbuffer,
            Some(&composited),
            tex_w,
            tex_h,
            &params,
            &mut recomposited,
            None,
        );
        let recomp_dt = t1.elapsed();

        assert_eq!(
            full.canvas_argb, recomposited,
            "G-Buffer recomposite must match full render pixel-for-pixel"
        );
        // 验证至少能快速执行（在 debug 构建下也远快于完整渲染或极短）
        assert!(
            recomp_dt <= full_dt * 2 + std::time::Duration::from_millis(5),
            "recomposite={recomp_dt:?}, full={full_dt:?}"
        );
    }

    #[test]
    fn compute_perspective_guide_modes_1_2_3_point() {
        let w = 1920u32;
        let h = 1080u32;

        // 1 点透视：正视平视
        let cam1 = Scene3dCamera {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            ..Default::default()
        };
        let g1 = compute_perspective_guide_from_camera(&cam1, w, h);
        assert_eq!(g1.mode, 1);
        assert!((g1.horizon_y - h as f64 * 0.5).abs() < 1.0);
        assert!((g1.vp1.0 - w as f64 * 0.5).abs() < 1.0);
        assert!(g1.vp2.is_none() && g1.vp3.is_none());

        // 2 点透视：水平斜视 35°
        let cam2 = Scene3dCamera {
            yaw_deg: 35.0,
            pitch_deg: 0.0,
            ..Default::default()
        };
        let g2 = compute_perspective_guide_from_camera(&cam2, w, h);
        assert_eq!(g2.mode, 2);
        let vp2 = g2.vp2.expect("2-point guide must have vp2");
        assert!(g2.vp1.0 < w as f64 * 0.5 && vp2.0 > w as f64 * 0.5);
        assert!((g2.vp1.1 - g2.horizon_y).abs() < 2.0);
        assert!((vp2.1 - g2.horizon_y).abs() < 2.0);
        assert!(g2.vp3.is_none());

        // 3 点透视（仰视 pitch = +28°）：垂直灭点 vp3 位于地平线上方（y < horizon_y）
        let cam3_up = Scene3dCamera {
            yaw_deg: 32.0,
            pitch_deg: 28.0,
            ..Default::default()
        };
        let g3_up = compute_perspective_guide_from_camera(&cam3_up, w, h);
        assert_eq!(g3_up.mode, 3);
        let vp3_up = g3_up.vp3.expect("3-point up guide must have vp3");
        assert!(
            vp3_up.1 < g3_up.horizon_y,
            "low-angle vp3 should be above horizon"
        );
        assert!(vp3_up.0.is_finite() && vp3_up.1.is_finite());

        // 3 点透视（俯视 pitch = -30°）：垂直灭点 vp3 位于地平线下方（y > horizon_y）
        let cam3_down = Scene3dCamera {
            yaw_deg: 32.0,
            pitch_deg: -30.0,
            ..Default::default()
        };
        let g3_down = compute_perspective_guide_from_camera(&cam3_down, w, h);
        assert_eq!(g3_down.mode, 3);
        let vp3_down = g3_down.vp3.expect("3-point down guide must have vp3");
        assert!(
            vp3_down.1 > g3_down.horizon_y,
            "high-angle vp3 should be below horizon"
        );
        assert!(vp3_down.0.is_finite() && vp3_down.1.is_finite());
    }

    #[test]
    fn bake_prevents_depth_bleed_and_dilates_uv_seam_only_outside_island() {
        // 1. 测试 2px UV 接缝外扩：在 UV 岛左上边界附近涂色，验证岛外 2px 获得填充，岛外第 4px 仍透明
        let glb = build_minimal_transformed_quad_glb();
        let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
        let mut params = Scene3dRenderParams::default();
        params.show_outline = false;
        let cw = 256u32;
        let ch = 256u32;
        let tex_w = 128u32;
        let tex_h = 128u32;
        let frame = render_scene3d_frame(&asset, None, tex_w, tex_h, &params, cw, ch);

        // 全屏涂绿，把整个 UV 岛 [0.15, 0.85] 都画满，检验岛边界外 2px 外扩
        let proxy_green = vec![0xFF20_D040u32; (cw * ch) as usize];
        let mut paint_tex = vec![0u32; (tex_w * tex_h) as usize];
        let dirty = bake_screen_proxy_to_paint_sublayer(
            &frame.gbuffer,
            &proxy_green,
            None,
            Scene3dProxyMode::Overlay,
            None,
            false,
            &mut paint_tex,
            tex_w,
            tex_h,
        );
        assert!(dirty.is_some());

        // UV 岛左边界大约在 u = 0.15 * 127 = 19.05 -> tx = 19；岛外 1px(tx=18) 与 2px(tx=17) 应被外扩填充
        let mid_y = 64usize;
        assert_ne!(
            paint_tex[mid_y * tex_w as usize + 19] >> 24,
            0,
            "inside island should be painted"
        );
        assert_ne!(
            paint_tex[mid_y * tex_w as usize + 18] >> 24,
            0,
            "1px outside UV seam should be dilated"
        );
        assert_ne!(
            paint_tex[mid_y * tex_w as usize + 17] >> 24,
            0,
            "2px outside UV seam should be dilated"
        );
        assert_eq!(
            paint_tex[mid_y * tex_w as usize + 12] >> 24,
            0,
            "far outside UV island must stay transparent"
        );

        // 2. 验证前后深度遮挡防穿模：构造两块前后叠放的平面（前板 UV u∈[0.05,0.45]，后板 UV u∈[0.55,0.95]）
        let positions: [[f32; 3]; 8] = [
            // 前板 z = +0.4
            [-0.8, -0.8, 0.4],
            [0.8, -0.8, 0.4],
            [0.8, 0.8, 0.4],
            [-0.8, 0.8, 0.4],
            // 后板 z = -0.4（完全被前板遮挡）
            [-0.8, -0.8, -0.4],
            [0.8, -0.8, -0.4],
            [0.8, 0.8, -0.4],
            [-0.8, 0.8, -0.4],
        ];
        let normals: [[f32; 3]; 8] = [[0.0, 0.0, 1.0]; 8];
        let uvs: [[f32; 2]; 8] = [
            [0.05, 0.90],
            [0.45, 0.90],
            [0.45, 0.10],
            [0.05, 0.10],
            [0.55, 0.90],
            [0.95, 0.90],
            [0.95, 0.10],
            [0.55, 0.10],
        ];
        let indices: [u16; 12] = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];

        let mut bin = Vec::new();
        let pos_off = bin.len();
        for p in &positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_off;
        let norm_off = bin.len();
        for n in &normals {
            for c in n {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_len = bin.len() - norm_off;
        let uv_off = bin.len();
        for uv in &uvs {
            for c in uv {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let uv_len = bin.len() - uv_off;
        let idx_off = bin.len();
        for &idx in &indices {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let json_val = serde_json::json!({
            "asset": { "version": "2.0" },
            "meshes": [{
                "primitives": [{
                    "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
                    "indices": 3
                }]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
                { "buffer": 0, "byteOffset": norm_off, "byteLength": norm_len },
                { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len },
                { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5126, "count": 8, "type": "VEC3" },
                { "bufferView": 2, "componentType": 5126, "count": 8, "type": "VEC2" },
                { "bufferView": 3, "componentType": 5123, "count": 12, "type": "SCALAR" }
            ],
            "buffers": [{ "byteLength": bin.len() }]
        });
        let mut json_bytes = serde_json::to_vec(&json_val).unwrap();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut stacked_glb = Vec::with_capacity(total_len);
        stacked_glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        stacked_glb.extend_from_slice(&2u32.to_le_bytes());
        stacked_glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        stacked_glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        stacked_glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        stacked_glb.extend_from_slice(&json_bytes);
        stacked_glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        stacked_glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        stacked_glb.extend_from_slice(&bin);

        let stacked = Scene3dAsset::from_glb_bytes(&stacked_glb, None).unwrap();
        let sframe = render_scene3d_frame(&stacked, None, tex_w, tex_h, &params, cw, ch);

        let mut center_proxy = vec![0u32; (cw * ch) as usize];
        for py in 120..136 {
            for px in 120..136 {
                center_proxy[(py * cw + px) as usize] = 0xFFFF_AA00;
            }
        }
        let mut stacked_tex = vec![0u32; (tex_w * tex_h) as usize];
        bake_screen_proxy_to_paint_sublayer(
            &sframe.gbuffer,
            &center_proxy,
            None,
            Scene3dProxyMode::Overlay,
            Some((118, 118, 20, 20)),
            false,
            &mut stacked_tex,
            tex_w,
            tex_h,
        );
        // 前板中心 UV (u=0.25, v=0.5) 必须上色，被遮挡的后板中心 UV (u=0.75, v=0.5) 必须严格保持透明（零穿模）
        let front_tx = (0.25 * (tex_w - 1) as f32).round() as usize;
        let back_tx = (0.75 * (tex_w - 1) as f32).round() as usize;
        assert_ne!(
            stacked_tex[mid_y * tex_w as usize + front_tx] >> 24,
            0,
            "front quad should receive stroke"
        );
        assert_eq!(
            stacked_tex[mid_y * tex_w as usize + back_tx] >> 24,
            0,
            "occluded back quad must not bleed through"
        );
    }

    #[test]
    fn stroke_proxy_preview_clips_to_model_and_respects_layer_order() {
        let glb = build_minimal_transformed_quad_glb();
        let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
        let mut params = Scene3dRenderParams::default();
        params.show_outline = false;
        let cw = 192u32;
        let ch = 192u32;
        let tex_w = 64u32;
        let tex_h = 64u32;
        let frame = render_scene3d_frame(&asset, None, tex_w, tex_h, &params, cw, ch);

        // 全屏绿色 proxy + 顶层全蓝色 above_paint：模型外必须被裁切透明，模型内应显示顶层蓝盖住绿
        let proxy = vec![0xFF00_FF00u32; (cw * ch) as usize];
        let above = vec![0xFF00_20FFu32; (tex_w * tex_h) as usize];
        let mut preview = vec![0xFFFF_FFFFu32; (cw * ch) as usize];
        composite_stroke_proxy_with_gbuffer(
            &frame.gbuffer,
            &proxy,
            Scene3dProxyMode::Overlay,
            None,
            Some(&above),
            tex_w,
            tex_h,
            &params,
            &mut preview,
            None,
        );

        // 角落像素在模型外部，必须被裁切为透明 0
        assert_eq!(preview[0], 0);
        // 中心像素在模型内，蓝色通道显著高于绿色通道（above_paint 盖住了 proxy 绿色）
        let c = preview[(ch / 2 * cw + cw / 2) as usize];
        assert_eq!(c >> 24, 255);
        let g = (c >> 8) & 0xFF;
        let b = c & 0xFF;
        assert!(
            b > g + 60,
            "above_paint blue should dominate green proxy: 0x{c:08X}"
        );
    }

    #[test]
    fn unshaded_white_clay_produces_strict_pure_white_across_all_modes() {
        let glb = build_minimal_transformed_quad_glb();
        let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
        let cw = 128u32;
        let ch = 128u32;

        for mode in [
            Scene3dShadingMode::Cel,
            Scene3dShadingMode::Sketch,
            Scene3dShadingMode::Sculpt,
            Scene3dShadingMode::Shaded,
        ] {
            let mut params = Scene3dRenderParams::default();
            params.shading_mode = mode;
            params.show_base_texture = false;
            params.show_shading = false;
            params.show_outline = false;

            let frame = render_scene3d_frame(&asset, None, 64, 64, &params, cw, ch);
            let mut interior_count = 0usize;
            for py in 0..ch {
                for px in 0..cw {
                    if let Some(g) = frame.gbuffer.get(px, py) {
                        if g.hit != 0 && g.is_outline == 0 {
                            interior_count += 1;
                            let pixel = frame.canvas_argb[(py * cw + px) as usize];
                            assert_eq!(
                                pixel, 0xFFFF_FFFF,
                                "mode={mode:?} at ({px},{py}) must be pure #FFFFFF, got 0x{pixel:08X}"
                            );
                        }
                    }
                }
            }
            assert!(
                interior_count > 100,
                "mode={mode:?} should render interior surface pixels"
            );
        }
    }

    fn plugin_repo_root() -> std::path::PathBuf {
        if let Ok(p) = std::env::var("MISARIN_PLUGIN_REPO") {
            return std::path::PathBuf::from(p);
        }
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../misarin2_plugin")
    }

    #[test]
    fn interactive_fast_render_matches_full_render_pixel_for_pixel() {
        let head_assets = plugin_repo_root().join("plugins/anime-head-3d/assets");
        let head_glb = head_assets.join("anime_female_head.glb");
        let head_meta = head_assets.join("anime_female_head_meta.json");
        let asset = if head_glb.exists() {
            let glb = std::fs::read(&head_glb).unwrap();
            let meta = std::fs::read(&head_meta).ok();
            Scene3dAsset::from_glb_bytes(&glb, meta.as_deref()).unwrap()
        } else {
            let glb = build_minimal_transformed_quad_glb();
            Scene3dAsset::from_glb_bytes(&glb, None).unwrap()
        };

        let cw = 320u32;
        let ch = 240u32;
        let tex_w = 128u32;
        let tex_h = 128u32;
        let mut paint = vec![0u32; (tex_w * tex_h) as usize];
        for y in 20..100 {
            for x in 20..100 {
                paint[(y * tex_w + x) as usize] = 0xCC22_66EE;
            }
        }

        let mut canvas_reuse = vec![0u32; (cw * ch) as usize];
        let mut depth_scratch = Vec::new();
        let mut prev_bbox: Option<(u32, u32, u32, u32)> = None;

        let configs = [
            (
                0.0f32,
                0.0f32,
                Scene3dShadingMode::Cel,
                Scene3dGuideMode::Off,
                true,
                false,
            ),
            (
                35.0,
                -12.0,
                Scene3dShadingMode::Cel,
                Scene3dGuideMode::Both,
                true,
                true,
            ),
            (
                -42.0,
                18.0,
                Scene3dShadingMode::Sculpt,
                Scene3dGuideMode::StructureLines,
                true,
                true,
            ),
            (
                15.0,
                5.0,
                Scene3dShadingMode::Sketch,
                Scene3dGuideMode::ColorPlanes,
                false,
                false,
            ),
            (
                -70.0,
                -20.0,
                Scene3dShadingMode::Shaded,
                Scene3dGuideMode::Off,
                true,
                true,
            ),
        ];

        for (yaw, pitch, shading, guide, outline, use_paint) in configs {
            let mut params = Scene3dRenderParams::default();
            params.camera.yaw_deg = yaw;
            params.camera.pitch_deg = pitch;
            params.shading_mode = shading;
            params.guide_mode = guide;
            params.show_outline = outline;
            params.show_base_texture = use_paint;

            let paint_opt = if use_paint {
                Some(paint.as_slice())
            } else {
                None
            };
            let full = render_scene3d_frame(&asset, paint_opt, tex_w, tex_h, &params, cw, ch);
            let inter_bbox = render_scene3d_frame_interactive_into(
                &asset,
                paint_opt,
                tex_w,
                tex_h,
                &params,
                cw,
                ch,
                prev_bbox,
                &mut canvas_reuse,
                &mut depth_scratch,
            );
            prev_bbox = Some(inter_bbox);

            assert_eq!(
                inter_bbox, full.bbox,
                "bbox mismatch for yaw={yaw}, mode={shading:?}"
            );
            assert_eq!(
                canvas_reuse, full.canvas_argb,
                "pixel mismatch for yaw={yaw}, mode={shading:?}, guide={guide:?}, outline={outline}, paint={use_paint}"
            );
        }
    }

    #[test]
    fn bench_anime_female_head_1920x1080_full_and_interactive() {
        let head_assets = plugin_repo_root().join("plugins/anime-head-3d/assets");
        let head_glb = head_assets.join("anime_female_head.glb");
        let head_meta = head_assets.join("anime_female_head_meta.json");
        if !head_glb.exists() {
            return;
        }
        let glb = std::fs::read(&head_glb).unwrap();
        let meta = std::fs::read(&head_meta).ok();
        let asset = Scene3dAsset::from_glb_bytes(&glb, meta.as_deref())
            .expect("anime_female_head.glb should load");

        let cw = 1920u32;
        let ch = 1080u32;
        let mut params = Scene3dRenderParams::default();
        params.show_base_texture = false;
        params.show_outline = true;
        params.shading_mode = Scene3dShadingMode::Cel;

        // Warmup
        let warm_full = render_scene3d_frame(&asset, None, 2048, 2048, &params, cw, ch);
        let mut canvas_reuse = vec![0u32; (cw * ch) as usize];
        let mut depth_scratch = Vec::new();
        let mut prev_bbox = Some(render_scene3d_frame_interactive_into(
            &asset,
            None,
            2048,
            2048,
            &params,
            cw,
            ch,
            None,
            &mut canvas_reuse,
            &mut depth_scratch,
        ));
        assert_eq!(canvas_reuse, warm_full.canvas_argb);

        let iters = if cfg!(debug_assertions) { 3 } else { 30 };

        let t_full = Instant::now();
        for i in 0..iters {
            params.camera.yaw_deg = -45.0 + (i as f32) * 3.0;
            let _ = render_scene3d_frame(&asset, None, 2048, 2048, &params, cw, ch);
        }
        let full_ms = t_full.elapsed().as_secs_f64() * 1000.0 / (iters as f64);

        let t_inter = Instant::now();
        for i in 0..iters {
            params.camera.yaw_deg = -45.0 + (i as f32) * 3.0;
            let b = render_scene3d_frame_interactive_into(
                &asset,
                None,
                2048,
                2048,
                &params,
                cw,
                ch,
                prev_bbox,
                &mut canvas_reuse,
                &mut depth_scratch,
            );
            prev_bbox = Some(b);
        }
        let inter_ms = t_inter.elapsed().as_secs_f64() * 1000.0 / (iters as f64);

        // 额外验证最后一帧交互输出与完整渲染 100% 像素一致 + 阶段耗时拆解
        let tp0 = Instant::now();
        let prep = prepare_scene3d_frame(&asset, &params, cw, ch, false);
        let tp1 = Instant::now();
        let bin = build_binned_triangles(&asset, &prep);
        let tp2 = Instant::now();
        let verify_full = render_scene3d_frame(&asset, None, 2048, 2048, &params, cw, ch);
        let mut diff_count = 0usize;
        let mut first_diff = None;
        for (idx, (&a, &b)) in canvas_reuse
            .iter()
            .zip(verify_full.canvas_argb.iter())
            .enumerate()
        {
            if a != b {
                diff_count += 1;
                if first_diff.is_none() {
                    let x = (idx as u32) % cw;
                    let y = (idx as u32) / cw;
                    first_diff = Some((x, y, a, b));
                }
            }
        }
        eprintln!(
            "[scene3d 1920x1080 bench] verts={} tris={} surf_tris={} out_tris={} bbox={:?} | prep={:.2}ms bin={:.2}ms | full: {:.2} ms ({:.1} FPS) | interactive: {:.2} ms ({:.1} FPS) | diffs={diff_count} first={first_diff:?}",
            asset.vertex_count(),
            asset.triangle_count(),
            bin.surf_tris.len(),
            bin.outline_tris.len(),
            verify_full.bbox,
            (tp1 - tp0).as_secs_f64() * 1000.0,
            (tp2 - tp1).as_secs_f64() * 1000.0,
            full_ms,
            1000.0 / full_ms.max(1e-6),
            inter_ms,
            1000.0 / inter_ms.max(1e-6),
        );
        assert_eq!(
            diff_count, 0,
            "interactive vs full pixel mismatch: diffs={diff_count}, first={first_diff:?}"
        );
    }

    fn build_test_uv_sphere_asset(radius: f32, stacks: usize, slices: usize) -> Scene3dAsset {
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut indices = Vec::new();

        for i in 0..=stacks {
            let v = i as f32 / stacks as f32;
            let phi = v * PI;
            let sp = phi.sin();
            let cp = phi.cos();
            for j in 0..=slices {
                let u = j as f32 / slices as f32;
                let theta = u * 2.0 * PI;
                let n = Vec3::new(sp * theta.cos(), cp, sp * theta.sin()).normalize();
                positions.push(n * radius);
                normals.push(n);
                uvs.push(Vec2::new(u, v));
            }
        }
        let stride = (slices + 1) as u32;
        for i in 0..stacks as u32 {
            for j in 0..slices as u32 {
                let a = i * stride + j;
                let b = a + stride;
                let c = b + 1;
                let d = a + 1;
                indices.extend_from_slice(&[a, c, b, a, d, c]);
            }
        }
        let vcount = positions.len();
        Scene3dAsset {
            primitives: vec![Scene3dPrimitive {
                is_head: true,
                texture_index: None,
                base_color_factor: [1.0, 1.0, 1.0, 1.0],
                double_sided: false,
                positions,
                normals: normals.clone(),
                uvs,
                smooth_normals: normals,
                outline_masks: vec![1.0; vcount],
                indices,
                morphs: HashMap::new(),
            }],
            textures: Vec::new(),
            meta: Scene3dMeta::default(),
            raw_bounds_min: Vec3::splat(-radius),
            raw_bounds_max: Vec3::splat(radius),
            normalize_center: Vec3::ZERO,
            normalize_scale: 1.0,
            has_view_morphs: false,
            has_style_morphs: false,
            has_feature_morphs: false,
            available_morph_names: HashSet::new(),
            bone_transforms: HashMap::new(),
            use_grid_6x7: false,
            head_info: Scene3dHeadInfo {
                has_head: true,
                center: Vec3::ZERO,
                radius,
                ..Scene3dHeadInfo::default()
            },
            guide_structure_tex: None,
            guide_planes_tex: None,
            camera_presets: default_scene3d_camera_presets(),
            face_sdf: build_procedural_face_sdf(32),
            face_sdf_size: 32,
        }
    }

    #[test]
    fn notan_renders_two_tone_light_and_shadow_on_transparent_bg() {
        let sphere = build_test_uv_sphere_asset(0.65, 24, 32);
        let cw = 160u32;
        let ch = 160u32;

        let mut params = Scene3dRenderParams::default();
        params.shading_mode = Scene3dShadingMode::Notan;
        params.cast_shadows = false; // 必须自动开启阴影贴图
        params.show_outline = true; // Notan 必须跳过 Inverted-Hull 描边
        params.outline_argb = 0xFF00_FF00; // 亮绿哨兵色，确认不会出现在 Notan 输出中
        params.light_azimuth_deg = 42.0;
        params.light_elevation_deg = 25.0;
        params.notan_threshold = 0.35;

        let frame = render_scene3d_frame(&sphere, None, 0, 0, &params, cw, ch);
        assert!(frame.gbuffer.hit_pixel_count() > 2000);
        // 四个角必须是完全透明背景
        for &(x, y) in &[(0, 0), (cw - 1, 0), (0, ch - 1), (cw - 1, ch - 1)] {
            assert_eq!(frame.canvas_argb[(y * cw + x) as usize] >> 24, 0);
        }

        let mut light_px = 0usize;
        let mut shadow_px = 0usize;
        let mut outline_sentinel_px = 0usize;
        for &c in &frame.canvas_argb {
            let a = c >> 24;
            if a == 255 {
                let rgb = c & 0x00FF_FFFF;
                if rgb == 0xECE7DE {
                    light_px += 1;
                } else if rgb == 0x6F6964 {
                    shadow_px += 1;
                } else if rgb == 0x00FF00 {
                    outline_sentinel_px += 1;
                }
            }
        }
        assert!(
            light_px > 500,
            "Notan should contain prominent #ece7de lit region, got {light_px}"
        );
        assert!(
            shadow_px > 500,
            "Notan should contain prominent #6f6964 shadow region, got {shadow_px}"
        );
        assert_eq!(
            outline_sentinel_px, 0,
            "Notan must skip Inverted-Hull outline"
        );

        // 交互 1× 路径也必须正常产出双色二分与透明底
        let mut inter_buf = vec![0u32; (cw * ch) as usize];
        let mut depth = Vec::new();
        let inter_bbox = render_scene3d_frame_interactive_into(
            &sphere,
            None,
            0,
            0,
            &params,
            cw,
            ch,
            None,
            &mut inter_buf,
            &mut depth,
        );
        assert!(inter_bbox.2 > 0 && inter_bbox.3 > 0);
        assert_eq!(inter_buf[0], 0);
        assert!(inter_buf.contains(&0xFFEC_E7DE));
        assert!(inter_buf.contains(&0xFF6F_6964));

        // 开启参考线叠加时，Notan 表面必须出现参考线像素变化
        let mut guide_params = params.clone();
        guide_params.guide_mode = Scene3dGuideMode::StructureLines;
        let guide_frame = render_scene3d_frame(&sphere, None, 0, 0, &guide_params, cw, ch);
        let guide_diffs = guide_frame
            .canvas_argb
            .iter()
            .zip(frame.canvas_argb.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            guide_diffs > 30,
            "Notan with StructureLines guide should visibly overlay guides, diffs={guide_diffs}"
        );
    }

    #[test]
    fn lineart_without_shade_has_transparent_bg_and_flat_interior_with_ink_contours() {
        let glb = build_minimal_transformed_quad_glb();
        let quad = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
        let cw = 160u32;
        let ch = 160u32;

        let mut params = Scene3dRenderParams::default();
        params.shading_mode = Scene3dShadingMode::LineArt;
        params.line_shade = false;
        params.line_width = 2.0;
        params.show_outline = true;
        params.outline_argb = 0xFF00_FF00;

        let frame = render_scene3d_frame(&quad, None, 0, 0, &params, cw, ch);
        assert!(frame.gbuffer.hit_pixel_count() > 500);
        // 画布外部四角全透明
        for &(x, y) in &[(0, 0), (cw - 1, 0), (0, ch - 1), (cw - 1, ch - 1)] {
            assert_eq!(frame.canvas_argb[(y * cw + x) as usize] >> 24, 0);
        }
        // 平面中心内部平坦区必须全透明（无误画线、无底色填充）
        let center_px = frame.canvas_argb[((ch / 2) * cw + (cw / 2)) as usize];
        assert_eq!(
            center_px >> 24,
            0,
            "flat quad interior center must be transparent in unshaded LineArt, got 0x{center_px:08X}"
        );

        // 轮廓区域必须存在高透明度的 #1d1b1a 墨线像素，且无哨兵绿描边
        let mut ink_px = 0usize;
        for &c in &frame.canvas_argb {
            let a = c >> 24;
            if a > 120 {
                let r = (c >> 16) & 0xFF;
                let g = (c >> 8) & 0xFF;
                let b = c & 0xFF;
                assert!(
                    (r as i32 - 0x1d).abs() <= 2
                        && (g as i32 - 0x1b).abs() <= 2
                        && (b as i32 - 0x1a).abs() <= 2,
                    "unshaded LineArt ink pixel must be #1d1b1a, got 0x{c:08X}"
                );
                ink_px += 1;
            }
        }
        assert!(
            ink_px > 40,
            "unshaded LineArt should draw clear silhouette ink contours, got {ink_px}"
        );

        // 交互 1× 路径与四视图也必须正常出墨线、不黑屏不空白
        let mut inter_buf = vec![0u32; (cw * ch) as usize];
        let mut depth = Vec::new();
        let inter_bbox = render_scene3d_frame_interactive_into(
            &quad,
            None,
            0,
            0,
            &params,
            cw,
            ch,
            None,
            &mut inter_buf,
            &mut depth,
        );
        assert!(inter_bbox.2 > 0 && inter_bbox.3 > 0);
        assert_eq!(inter_buf[0], 0);
        assert_eq!(inter_buf[((ch / 2) * cw + (cw / 2)) as usize] >> 24, 0);
        let inter_ink = inter_buf.iter().filter(|&&c| (c >> 24) > 120).count();
        assert!(
            inter_ink > 40,
            "interactive 1x LineArt should draw silhouette ink, got {inter_ink}"
        );

        // 多节点场景图在相邻节点交界处应产出清晰墨线
        let sphere = build_test_uv_sphere_asset(0.50, 20, 24);
        let mut n0 = crate::scene3d_graph::Scene3dCompositeNode::new(&sphere);
        n0.transform.translation = [-0.28, 0.0, 0.0];
        let mut n1 = crate::scene3d_graph::Scene3dCompositeNode::new(&sphere);
        n1.transform.translation = [0.28, 0.0, 0.0];
        let graph_out =
            crate::scene3d_graph::render_scene3d_scene_graph(&[n0, n1], &params, cw, ch);
        let graph_ink = graph_out
            .canvas_argb
            .iter()
            .filter(|&&c| (c >> 24) > 120)
            .count();
        assert!(
            graph_ink > 80,
            "multi-node scene graph LineArt should draw contours + part seam, got {graph_ink}"
        );
        assert_eq!(graph_out.canvas_argb[0] >> 24, 0);
    }

    #[test]
    fn pure_lineart_skips_material_shadow_even_if_cast_shadows_is_enabled() {
        let sphere = build_test_uv_sphere_asset(0.55, 16, 24);
        let mut params = Scene3dRenderParams {
            shading_mode: Scene3dShadingMode::LineArt,
            show_shading: true,
            cast_shadows: true,
            line_shade: false,
            ..Default::default()
        };
        let prepare = |p: &Scene3dRenderParams| prepare_scene3d_frame(&sphere, p, 193, 171, false);
        assert!(prepare(&params).shadow_map.is_none());
        params.line_shade = true;
        assert!(prepare(&params).shadow_map.is_some());
        params.shading_mode = Scene3dShadingMode::Cel;
        assert!(prepare(&params).shadow_map.is_some());
    }

    #[test]
    fn lineart_with_line_shade_produces_stepped_toon_shading_and_transparent_bg() {
        let sphere = build_test_uv_sphere_asset(0.65, 24, 32);
        let cw = 160u32;
        let ch = 160u32;

        let mut params = Scene3dRenderParams::default();
        params.shading_mode = Scene3dShadingMode::LineArt;
        params.line_shade = true;
        params.toon_steps = 2;
        params.cast_shadows = false; // 自动启用阴影贴图
        params.light_azimuth_deg = 45.0;
        params.light_elevation_deg = 22.0;

        let frame = render_scene3d_frame(&sphere, None, 0, 0, &params, cw, ch);
        assert_eq!(frame.canvas_argb[0] >> 24, 0);

        let mut bright_interior = 0usize;
        let mut dark_interior = 0usize;
        let mut ink_pixels = 0usize;
        for &c in &frame.canvas_argb {
            let a = c >> 24;
            if a == 255 {
                let r = (c >> 16) & 0xFF;
                let g = (c >> 8) & 0xFF;
                let b = c & 0xFF;
                let luma = (r * 3 + g * 6 + b) / 10;
                if luma < 45 {
                    ink_pixels += 1;
                } else if luma > 205 {
                    bright_interior += 1;
                } else if (115..=190).contains(&luma) {
                    dark_interior += 1;
                }
            }
        }
        assert!(
            bright_interior > 300,
            "LineArt + line_shade should have bright lit toon step, got {bright_interior}"
        );
        assert!(
            dark_interior > 300,
            "LineArt + line_shade should have darker shadow toon step, got {dark_interior}"
        );
        assert!(
            ink_pixels > 40,
            "LineArt + line_shade should keep crisp dark ink contour, got {ink_pixels}"
        );
    }

    #[test]
    fn legacy_scene3d_render_params_json_deserializes_with_stylized_defaults() {
        let default_params = Scene3dRenderParams::default();
        let mut val = serde_json::to_value(&default_params).expect("serialize default params");
        let obj = val
            .as_object_mut()
            .expect("params must serialize as JSON object");
        for key in [
            "notan_threshold",
            "line_width",
            "line_threshold_deg",
            "line_shade",
            "toon_steps",
        ] {
            assert!(
                obj.remove(key).is_some(),
                "expected key `{key}` in serialized JSON"
            );
        }
        let legacy_json = serde_json::to_string(&val).expect("serialize legacy JSON");
        let parsed: Scene3dRenderParams = serde_json::from_str(&legacy_json)
            .expect("legacy JSON without 5 new fields must deserialize");
        assert!((parsed.notan_threshold - DEFAULT_NOTAN_THRESHOLD).abs() < 1e-6);
        assert!((parsed.line_width - DEFAULT_LINE_WIDTH).abs() < 1e-6);
        assert!((parsed.line_threshold_deg - DEFAULT_LINE_THRESHOLD_DEG).abs() < 1e-6);
        assert!(!parsed.line_shade);
        assert_eq!(parsed.toon_steps, DEFAULT_LINE_TOON_STEPS);
        assert_eq!(parsed.stylized_params(), StylizedShadingParams::default());
    }
}
