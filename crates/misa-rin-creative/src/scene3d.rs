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

mod asset;
mod camera_lights;
mod color_blend;
mod frame_prep;
mod gltf_io;
mod paint;
#[cfg(not(target_family = "wasm"))]
mod preview;
mod raster_binning;
mod render;
mod shading;
mod stylized;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use glam::{Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::anime_pose::MorphTargetData;
use crate::scene3d_morph::{Scene3dFaceMixer, Scene3dFacialFeatures};
use crate::stylized_shading::{
    DEFAULT_LINE_THRESHOLD_DEG, DEFAULT_LINE_TOON_STEPS, DEFAULT_LINE_WIDTH,
    DEFAULT_NOTAN_THRESHOLD, StylizedShadingParams,
};

pub use asset::Scene3dAsset;
pub use camera_lights::{SyncedPerspectiveGuide, compute_perspective_guide_from_camera};
pub(crate) use camera_lights::{compute_camera_matrices, resolve_scene3d_dual_lights};
pub(crate) use color_blend::sample_argb_bilinear_premul;
pub(crate) use frame_prep::{
    PreparedScene3dFrame, effective_outline_argb, finalize_prepared_frame,
    material_opacity_alpha_u32, transform_asset_primitives_into,
};
pub use paint::{
    Scene3dPaintSublayer, bake_screen_proxy_to_paint_sublayer, composite_paint_sublayers,
    composite_stroke_proxy_with_gbuffer, project_paint_sublayer_unlit_to_canvas,
};
pub(crate) use raster_binning::{
    SCENE3D_BAND_H, SCENE3D_BAND_SCRATCH, VIS_MISS, VIS_OUTLINE, build_binned_triangles_with,
    rasterize_band_visibility,
};
pub use render::{
    recomposite_scene3d_from_gbuffer, render_scene3d_frame, render_scene3d_frame_interactive_into,
    render_scene3d_frame_preview_into,
};
pub(crate) use shading::{
    clear_bbox_difference, evaluate_surface_pixel, shade_gbuffer_pixel, shade_surface_components,
};
pub(crate) use stylized::{
    render_stylized_lineart_into_canvas, render_stylized_notan_2x_into_canvas,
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
pub(super) struct Scene3dMaterial {
    pub(super) name: String,
    pub(super) base_color_factor: [f32; 4],
    pub(super) base_color_texture: Option<usize>,
    pub(super) double_sided: bool,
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
