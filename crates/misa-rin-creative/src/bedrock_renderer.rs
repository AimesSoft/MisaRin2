//! Minecraft Bedrock Z-Buffer 实时渲染器 + 自阴影/地面软阴影与体积云离线烘焙引擎。
//!
//! 1:1 移植自原 Flutter 项目：
//! - `lib/app/widgets/painting_board_reference_model_zbuffer.dart`
//! - `lib/app/widgets/painting_board_reference_model_zbuffer_rasterizer.dart`
//! - `lib/app/widgets/painting_board_reference_model_zbuffer_rasterizer_self_shadow.dart`
//! - `lib/app/widgets/painting_board_reference_model_zbuffer_self_shadow.dart`
//! - `lib/app/widgets/painting_board_reference_model_zbuffer_shadows.dart`
//! - `lib/app/widgets/painting_board_reference_model_zbuffer_render.dart`
//! - `lib/app/widgets/painting_board_reference_model_zbuffer_background.dart`
//! - `lib/app/widgets/painting_board_reference_model_card_bake.dart`
//! - `lib/app/widgets/painting_board_reference_model_card_bake_support.dart`
//! - `shaders/bake_clouds.frag`（完整移植体积云光线步进到纯 Rust + `rayon` 多核并行）

use crate::bedrock_model::{
    BedrockAnimation, BedrockMesh, BedrockMeshTriangle, BedrockModelMesh,
    build_bedrock_mesh_for_pose,
};
use glam::{DMat4, DVec2, DVec3, Vec2, Vec3};
use image::ImageEncoder;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cell::RefCell;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use thiserror::Error;

pub const CAMERA_ZOOM_MIN: f64 = 0.35;
pub const CAMERA_ZOOM_MAX: f64 = 6.0;
pub const BAKE_MAX_SIDE_PX: u32 = 8192;
pub const BAKE_MAX_PIXELS: u64 = 16_000_000;
const SHADOW_DIRECTION_EPSILON: f64 = 1e-6;
const LINEAR_TO_SRGB_TABLE_SIZE: usize = 4096;
/// 单视图相机构图占比（基于三维包围球对角线，确保正方体任意旋转四角完整在视口内且角色饱满清晰）。
pub(crate) const SINGLE_VIEW_FILL_RATIO: f64 = 0.86;
/// 四视图 / 六视图相机构图占比（为每格角标与四周留出清晰边距，避免顶头或贴边）。
pub(crate) const GRID_VIEW_FILL_RATIO: f64 = 0.72;

#[derive(Debug, Error)]
pub enum BedrockRenderError {
    #[error("无效渲染分辨率: {width}x{height}（需在 1..={max_side} 范围内）")]
    InvalidResolution {
        width: u32,
        height: u32,
        max_side: u32,
    },
    #[error("渲染像素总数超限: {width}x{height}（上限 {max_pixels} 像素）")]
    TooManyPixels {
        width: u32,
        height: u32,
        max_pixels: u64,
    },
    #[error("纹理数据长度不匹配: 期望 {expected} 字节，实际 {actual} 字节")]
    InvalidTextureLength { expected: usize, actual: usize },
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("PNG 编码失败: {0}")]
    PngEncode(String),
    #[error("PNG 解码失败: {0}")]
    PngDecode(String),
}

#[inline]
pub fn validate_render_dimensions(
    width: u32,
    height: u32,
) -> Result<(u32, u32), BedrockRenderError> {
    if width == 0 || height == 0 || width > BAKE_MAX_SIDE_PX || height > BAKE_MAX_SIDE_PX {
        return Err(BedrockRenderError::InvalidResolution {
            width,
            height,
            max_side: BAKE_MAX_SIDE_PX,
        });
    }
    if (width as u64).saturating_mul(height as u64) > BAKE_MAX_PIXELS {
        return Err(BedrockRenderError::TooManyPixels {
            width,
            height,
            max_pixels: BAKE_MAX_PIXELS,
        });
    }
    Ok((width, height))
}

// ============================================================================
// 1. sRGB <-> Linear 查表与色彩工具
// ============================================================================

pub(crate) struct ColorLuts {
    pub(crate) srgb_to_linear: [f32; 256],
    pub(crate) linear_to_srgb: Vec<u8>,
}

static COLOR_LUTS: OnceLock<ColorLuts> = OnceLock::new();

pub(crate) fn color_luts() -> &'static ColorLuts {
    COLOR_LUTS.get_or_init(|| {
        let mut srgb_to_linear = [0.0f32; 256];
        for (i, slot) in srgb_to_linear.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            let lin = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
            *slot = lin as f32;
        }
        let mut linear_to_srgb = vec![0u8; LINEAR_TO_SRGB_TABLE_SIZE];
        let denom = (LINEAR_TO_SRGB_TABLE_SIZE - 1) as f64;
        for (i, slot) in linear_to_srgb.iter_mut().enumerate() {
            let l = i as f64 / denom;
            let c = if l <= 0.0031308 {
                12.92 * l
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            *slot = (c * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        ColorLuts {
            srgb_to_linear,
            linear_to_srgb,
        }
    })
}

/// RGBA8 颜色辅助类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba8(pub [u8; 4]);

impl Rgba8 {
    pub const TRANSPARENT: Self = Self([0, 0, 0, 0]);
    pub const BLACK: Self = Self([0, 0, 0, 255]);
    pub const WHITE: Self = Self([255, 255, 255, 255]);

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }

    pub const fn from_hex(hex_rgb: u32) -> Self {
        Self([
            ((hex_rgb >> 16) & 0xFF) as u8,
            ((hex_rgb >> 8) & 0xFF) as u8,
            (hex_rgb & 0xFF) as u8,
            255,
        ])
    }

    #[inline]
    pub fn to_rgb_f32(self) -> Vec3 {
        Vec3::new(
            self.0[0] as f32 / 255.0,
            self.0[1] as f32 / 255.0,
            self.0[2] as f32 / 255.0,
        )
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| {
            ((a as f64) + (b as f64 - a as f64) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self([
            mix(self.0[0], other.0[0]),
            mix(self.0[1], other.0[1]),
            mix(self.0[2], other.0[2]),
            mix(self.0[3], other.0[3]),
        ])
    }
}

/// 贴图借用视图（Straight RGBA8）。
#[derive(Debug, Clone, Copy)]
pub struct TextureView<'a> {
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
}

impl<'a> TextureView<'a> {
    pub fn new(rgba: &'a [u8], width: u32, height: u32) -> Result<Self, BedrockRenderError> {
        let expected = (width as usize) * (height as usize) * 4;
        if rgba.len() != expected {
            return Err(BedrockRenderError::InvalidTextureLength {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            rgba,
            width,
            height,
        })
    }
}

/// 渲染帧输出（RGBA8 + PNG 导出）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RenderedFrame {
    #[inline]
    pub fn into_rgba(self) -> (u32, u32, Vec<u8>) {
        (self.width, self.height, self.rgba)
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, BedrockRenderError> {
        let mut buf = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut buf);
        encoder
            .write_image(
                &self.rgba,
                self.width,
                self.height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| BedrockRenderError::PngEncode(e.to_string()))?;
        Ok(buf)
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), BedrockRenderError> {
        let bytes = self.encode_png()?;
        fs::write(path, bytes)?;
        Ok(())
    }
}

/// 云层噪声贴图（加载 `assets/clouds.png`，缺失时自动降级到纯程序化哈希噪声）。
#[derive(Debug, Clone)]
pub struct CloudNoiseTexture {
    pub width: u32,
    pub height: u32,
    /// 归一化单通道亮度 `[0.0, 1.0]`。
    pub luma: Vec<f32>,
}

impl CloudNoiseTexture {
    pub fn from_png_file(path: impl AsRef<Path>) -> Result<Self, BedrockRenderError> {
        let img = image::open(path)
            .map_err(|e| BedrockRenderError::PngDecode(e.to_string()))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        let raw = img.into_raw();
        Self::from_rgba(&raw, width, height)
    }

    pub fn from_rgba(rgba: &[u8], width: u32, height: u32) -> Result<Self, BedrockRenderError> {
        let expected = (width as usize) * (height as usize) * 4;
        if rgba.len() != expected || width == 0 || height == 0 {
            return Err(BedrockRenderError::InvalidTextureLength {
                expected,
                actual: rgba.len(),
            });
        }
        let mut luma = Vec::with_capacity((width * height) as usize);
        for px in rgba.chunks_exact(4) {
            let v = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
            let a = px[3] as f32 / 255.0;
            luma.push((v * a).clamp(0.0, 1.0));
        }
        Ok(Self {
            width,
            height,
            luma,
        })
    }

    /// 双线性环绕采样 `[0, 1)` 纹理坐标。
    #[inline]
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        let w = self.width as f32;
        let h = self.height as f32;
        let x = u.rem_euclid(1.0) * w;
        let y = v.rem_euclid(1.0) * h;
        let x0 = (x.floor() as u32) % self.width;
        let y0 = (y.floor() as u32) % self.height;
        let x1 = (x0 + 1) % self.width;
        let y1 = (y0 + 1) % self.height;
        let fx = x.fract();
        let fy = y.fract();

        let c00 = self.luma[(y0 * self.width + x0) as usize];
        let c10 = self.luma[(y0 * self.width + x1) as usize];
        let c01 = self.luma[(y1 * self.width + x0) as usize];
        let c11 = self.luma[(y1 * self.width + x1) as usize];
        let top = c00 + (c10 - c00) * fx;
        let bot = c01 + (c11 - c01) * fx;
        top + (bot - top) * fy
    }
}

// ============================================================================
// 2. 相机、多视图与实时/离线烘焙配置
// ============================================================================

/// 实时参考模型视图模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum RenderViewMode {
    #[default]
    Single,
    /// 四视图（2x2：前/后/左/右）。
    Quad,
    /// 六视图（2x3：前/后/顶/底/左/右，与原参考卡片六视图一致）。
    SixView,
}

/// 烘焙渲染预设（对应 `_ReferenceModelBakeRendererPreset`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BakeRendererPreset {
    #[default]
    Normal,
    Cinematic,
    Cycles,
}

impl BakeRendererPreset {
    #[inline]
    pub fn uses_baked_lighting(self) -> bool {
        self != Self::Normal
    }
}

/// 烘焙分辨率预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BakeResolutionPreset {
    Hd,
    FullHd,
    Qhd,
    Uhd4k,
    Custom { width: u32, height: u32 },
}

impl BakeResolutionPreset {
    pub fn dimensions(self) -> Result<(u32, u32), BedrockRenderError> {
        let (w, h) = match self {
            Self::Hd => (1280, 720),
            Self::FullHd => (1920, 1080),
            Self::Qhd => (2560, 1440),
            Self::Uhd4k => (3840, 2160),
            Self::Custom { width, height } => (width, height),
        };
        validate_render_dimensions(w, h)
    }
}

/// 实时 Z-Buffer 渲染参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RealtimeRenderOptions {
    pub width: u32,
    pub height: u32,
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    pub view_mode: RenderViewMode,
    pub background: Rgba8,
    pub grid_line_color: Rgba8,
    pub ambient: f64,
    pub diffuse: f64,
    pub light_direction: DVec3,
    pub light_follows_camera: bool,
    pub show_ground: bool,
    pub ground_color: Rgba8,
}

impl Default for RealtimeRenderOptions {
    fn default() -> Self {
        Self {
            width: 512,
            height: 512,
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            view_mode: RenderViewMode::Single,
            background: Rgba8::TRANSPARENT,
            grid_line_color: Rgba8([180, 180, 180, 255]),
            ambient: 0.55,
            diffuse: 0.45,
            light_direction: default_light_direction(),
            light_follows_camera: true,
            show_ground: false,
            ground_color: Rgba8::WHITE,
        }
    }
}

/// 离线烘焙配置参数（1:1 覆盖原烘焙对话框所有选项）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BakeRenderOptions {
    pub resolution: BakeResolutionPreset,
    pub preset: BakeRendererPreset,
    pub view_mode: RenderViewMode,
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    /// 24 小时制时间 `[0.0, 24.0)`（默认正午 12.0）。
    pub time_hours: f64,
    /// 亮度倍率 `0.5..=2.0`（默认 1.0）。
    pub brightness: f64,
    /// 对比度倍率 `0.0..=2.0`（默认 1.0）。
    pub contrast: f64,
    pub show_sky: bool,
    pub show_ground: bool,
    pub transparent_background: bool,
    pub is_dark_theme: bool,
    pub seed: u32,
}

impl Default for BakeRenderOptions {
    fn default() -> Self {
        Self {
            resolution: BakeResolutionPreset::FullHd,
            preset: BakeRendererPreset::Cycles,
            view_mode: RenderViewMode::Single,
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            time_hours: 12.0,
            brightness: 1.0,
            contrast: 1.0,
            show_sky: true,
            show_ground: true,
            transparent_background: false,
            is_dark_theme: false,
            seed: 1337,
        }
    }
}

/// 24 小时昼夜光照参数（对应 `_ReferenceModelBakeLighting`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DayNightLighting {
    pub light_direction: DVec3,
    pub ambient: f64,
    pub diffuse: f64,
    pub sun_color: Rgba8,
    pub sky_color: Rgba8,
    pub ground_bounce_color: Rgba8,
    pub specular_strength: f64,
    pub roughness: f64,
    pub exposure: f64,
    pub background: Rgba8,
    pub shadow_strength: f64,
    pub shadow_blur_radius: usize,
}

/// 天空盒配色方案（对应 `_BakeSkyboxPalette`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyboxPalette {
    pub day_blend: f64,
    pub zenith: Rgba8,
    pub horizon: Rgba8,
    pub cloud_color: Rgba8,
    pub shadow_color: Rgba8,
    pub highlight_color: Rgba8,
    pub cloud_opacity: f64,
    pub shadow_opacity: f64,
    pub highlight_opacity: f64,
    pub shader_shadow_strength: f64,
}

#[inline]
pub fn default_light_direction() -> DVec3 {
    DVec3::new(0.35, 0.7, -1.0).normalize()
}

/// 1:1 移植 `_lightingForTime`。
pub fn compute_lighting_for_time(time_hours: f64, is_dark: bool) -> DayNightLighting {
    let normalized = if time_hours.is_finite() {
        time_hours.rem_euclid(24.0)
    } else {
        12.0
    };
    let azimuth = (normalized / 24.0) * TAU;
    let day_phase = ((normalized - 6.0) / 12.0) * PI;
    let sun_height = day_phase.sin().clamp(-1.0, 1.0);
    let daylight = sun_height.clamp(0.0, 1.0);
    let night = (-sun_height).clamp(0.0, 1.0);

    let day_blend = smoothstep_f64(-0.35, 0.15, sun_height);
    let sun_strength = pow01(daylight, 1.25);
    let sun_contrast = pow01(daylight, 2.0);
    let moon_strength = pow01(night, 1.10);
    let moon_contrast = pow01(night, 1.60);

    let sun_dir = DVec3::new(azimuth.cos(), 0.08 + 0.92 * daylight, -azimuth.sin()).normalize();
    let moon_az = azimuth + PI;
    let moon_dir = DVec3::new(moon_az.cos(), 0.10 + 0.90 * night, -moon_az.sin()).normalize();

    let mixed_light = moon_dir.lerp(sun_dir, day_blend);
    let light_direction = if mixed_light.length_squared() > 1e-9 {
        mixed_light.normalize()
    } else {
        sun_dir
    };

    let ambient_day = lerp_f64(
        if is_dark { 0.32 } else { 0.28 },
        if is_dark { 0.14 } else { 0.10 },
        sun_contrast,
    )
    .clamp(0.08, 0.36);
    let diffuse_day = lerp_f64(0.08, 0.95, sun_strength).clamp(0.0, 0.95);

    let ambient_night = lerp_f64(
        if is_dark { 0.18 } else { 0.16 },
        if is_dark { 0.26 } else { 0.20 },
        moon_contrast,
    )
    .clamp(0.08, 0.36);
    let diffuse_night = lerp_f64(0.03, 0.08, moon_strength).clamp(0.0, 0.25);

    let ambient = lerp_f64(ambient_night, ambient_day, day_blend).clamp(0.0, 1.0);
    let diffuse = lerp_f64(diffuse_night, diffuse_day, day_blend).clamp(0.0, 1.0);

    let sun_warm = Rgba8::from_hex(0xFFA36D);
    let sun_neutral = Rgba8::WHITE;
    let sun_color_day = sun_warm.lerp(sun_neutral, daylight.sqrt());
    let moon_color = Rgba8::from_hex(0xB8CFFF);
    let sun_color = moon_color.lerp(sun_color_day, day_blend);

    let day_sky = Rgba8::from_hex(if is_dark { 0x2D4461 } else { 0xBFD9FF });
    let star_sky = Rgba8::from_hex(if is_dark { 0x0A1222 } else { 0x121826 });
    let moon_sky = Rgba8::from_hex(if is_dark { 0x22344F } else { 0x324A6B });
    let night_sky = star_sky.lerp(moon_sky, moon_strength);
    let sky_color = night_sky.lerp(day_sky, day_blend);

    let day_bounce = Rgba8::from_hex(0xD8D8D8);
    let night_bounce_base = Rgba8::from_hex(if is_dark { 0x111A2A } else { 0x151C2A });
    let night_bounce_moon = Rgba8::from_hex(if is_dark { 0x263651 } else { 0x2E405E });
    let night_bounce = night_bounce_base.lerp(night_bounce_moon, moon_strength);
    let ground_bounce_color = night_bounce.lerp(day_bounce, day_blend);

    let spec_day = (0.12 + (0.58 - 0.12) * sun_strength).clamp(0.0, 0.7);
    let spec_night = (0.05 + (0.18 - 0.05) * moon_strength).clamp(0.0, 0.4);
    let specular_strength = lerp_f64(spec_night, spec_day, day_blend).clamp(0.0, 1.0);

    let roughness = lerp_f64(0.60, 0.55, day_blend).clamp(0.0, 1.0);

    let exposure_day = (1.05 + (0.95 - 1.05) * sun_strength).clamp(0.85, 1.25);
    let exposure_night = (1.18 + (1.12 - 1.18) * moon_strength).clamp(0.85, 1.40);
    let exposure = lerp_f64(exposure_night, exposure_day, day_blend).clamp(0.75, 1.70);

    let shadow_strength_day = (0.25 + (0.85 - 0.25) * sun_strength).clamp(0.0, 0.9);
    let shadow_strength_night = (0.08 + (0.32 - 0.08) * moon_strength).clamp(0.0, 0.6);
    let shadow_strength =
        lerp_f64(shadow_strength_night, shadow_strength_day, day_blend).clamp(0.0, 0.85);

    let shadow_blur_day = lerp_f64(6.0, 2.0, sun_strength).round().clamp(1.0, 6.0);
    let shadow_blur_night = lerp_f64(7.0, 3.0, moon_strength).round().clamp(1.0, 6.0);
    let shadow_blur_radius = lerp_f64(shadow_blur_night, shadow_blur_day, day_blend)
        .round()
        .clamp(1.0, 6.0) as usize;

    let day_bg = Rgba8::from_hex(if is_dark { 0x101010 } else { 0xF7F7F7 });
    let star_bg = Rgba8::from_hex(if is_dark { 0x050505 } else { 0xE7E7E7 });
    let moon_bg = Rgba8::from_hex(if is_dark { 0x070A12 } else { 0xE7E7E7 });
    let night_bg = star_bg.lerp(moon_bg, moon_strength);
    let background = night_bg.lerp(day_bg, day_blend);

    DayNightLighting {
        light_direction,
        ambient,
        diffuse,
        sun_color,
        sky_color,
        ground_bounce_color,
        specular_strength,
        roughness,
        exposure,
        background,
        shadow_strength,
        shadow_blur_radius,
    }
}

/// 1:1 移植 `_computeBakeSkyboxPalette`。
pub fn compute_skybox_palette(
    time_hours: f64,
    is_dark: bool,
    sky_color: Rgba8,
    sun_color: Rgba8,
) -> SkyboxPalette {
    let normalized = if time_hours.is_finite() {
        time_hours.rem_euclid(24.0)
    } else {
        12.0
    };
    let day_phase = ((normalized - 6.0) / 12.0) * PI;
    let sun_height = day_phase.sin().clamp(-1.0, 1.0);
    let daylight = sun_height.clamp(0.0, 1.0);
    let day_blend = smoothstep_f64(-0.35, 0.15, sun_height);
    let twilight = (1.0 - smoothstep_f64(0.18, 0.70, sun_height.abs())).clamp(0.0, 1.0);

    let day_zenith_target = Rgba8::from_hex(0x2E6CFF);
    let day_horizon_target = Rgba8::from_hex(0xBDEBFF);
    let zenith_boost = ((if is_dark { 0.10 } else { 0.76 }) * daylight.powf(0.55)).clamp(0.0, 1.0);
    let mut zenith = sky_color.lerp(day_zenith_target, zenith_boost);
    let dusk_zenith_target = Rgba8::from_hex(0x3A2A66);
    let dusk_zenith_t = (twilight * if is_dark { 0.20 } else { 0.42 }).clamp(0.0, 1.0);
    zenith = zenith.lerp(dusk_zenith_target, dusk_zenith_t);

    let warm_sun_target = Rgba8::from_hex(0xFFA36D);
    let dusk_sun_color = sun_color.lerp(warm_sun_target, (twilight * 0.85).clamp(0.0, 0.85));
    let warm_t =
        (0.06 + 0.52 * twilight + 0.08 * day_blend).clamp(0.0, if is_dark { 0.50 } else { 0.80 });
    let horizon_warm = zenith.lerp(dusk_sun_color, warm_t);
    let haze_scale = (0.08 + 0.85 * daylight.powf(0.65)).clamp(0.0, 1.0);
    let haze_t = (haze_scale * day_blend).clamp(0.0, 1.0);
    let horizon = horizon_warm.lerp(day_horizon_target, haze_t);

    let cloud_base = zenith.lerp(Rgba8::WHITE, if is_dark { 0.30 } else { 0.82 });
    let cloud_color = cloud_base.lerp(sun_color, (0.04 + 0.12 * day_blend).clamp(0.0, 0.24));

    let highlight_tint = cloud_color.lerp(sun_color, 0.55 + 0.25 * day_blend);
    let highlight_color = highlight_tint.lerp(Rgba8::WHITE, 0.62);

    let shadow_tint = cloud_color.lerp(zenith, 0.62);
    let shadow_color = shadow_tint.lerp(Rgba8::BLACK, if is_dark { 0.45 } else { 0.28 });

    let cloud_opacity =
        ((0.12 + 0.50 * day_blend) * if is_dark { 0.55 } else { 0.85 }).clamp(0.0, 1.0);
    let shadow_opacity = (cloud_opacity * if is_dark { 0.55 } else { 0.60 }).clamp(0.0, 1.0);
    let highlight_opacity = (cloud_opacity * 0.55).clamp(0.0, 1.0);
    let shader_shadow_strength = if is_dark {
        0.48 + 0.12 * (1.0 - day_blend)
    } else {
        0.24 + 0.18 * (1.0 - day_blend)
    }
    .clamp(0.0, 1.0);

    SkyboxPalette {
        day_blend,
        zenith,
        horizon,
        cloud_color,
        shadow_color,
        highlight_color,
        cloud_opacity,
        shadow_opacity,
        highlight_opacity,
        shader_shadow_strength,
    }
}

// ============================================================================
// 3. 主渲染器入口 (BedrockRenderer)
// ============================================================================

/// Bedrock 3D 实时渲染器与离线烘焙引擎。
pub struct BedrockRenderer;

impl BedrockRenderer {
    /// 实时 CPU Z-Buffer 渲染，直接返回直通 RGBA8 `(width, height, pixels)`，无需 PNG 编码。
    pub fn render_realtime_rgba(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        options: &RealtimeRenderOptions,
    ) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
        Self::render_realtime(base_model, texture, animation, options).map(RenderedFrame::into_rgba)
    }

    /// 离线高质量烘焙渲染，直接返回直通 RGBA8 `(width, height, pixels)`，无需 PNG 编码。
    pub fn bake_render_rgba(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &BakeRenderOptions,
    ) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
        Self::bake_render(base_model, texture, animation, cloud_noise, options)
            .map(RenderedFrame::into_rgba)
    }

    /// 创建蒙特卡洛渐进式路径追踪会话（供渐进式预览与交互 Worker 分批调用）。
    pub fn create_path_trace_session(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &crate::bedrock_pathtracer::PathTraceOptions,
    ) -> Result<crate::bedrock_pathtracer::ProgressiveBakeSession, BedrockRenderError> {
        crate::bedrock_pathtracer::ProgressiveBakeSession::new(
            base_model,
            texture,
            animation,
            cloud_noise,
            options,
        )
    }

    /// 一次性物理路径追踪烘焙渲染，直接返回直通 RGBA8 `(width, height, pixels)`。
    pub fn bake_path_trace_rgba(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &crate::bedrock_pathtracer::PathTraceOptions,
    ) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
        crate::bedrock_pathtracer::render_path_traced_bake(
            base_model,
            texture,
            animation,
            cloud_noise,
            options,
        )
    }

    /// 实时 CPU Z-Buffer 渲染（支持单视图 / 四视图 / 六视图、动画帧采样与画布 RGBA 贴图映射）。
    pub fn render_realtime(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        options: &RealtimeRenderOptions,
    ) -> Result<RenderedFrame, BedrockRenderError> {
        validate_render_dimensions(options.width, options.height)?;

        let mesh = resolve_frame_mesh(base_model, animation);
        let zoom = options.zoom.clamp(CAMERA_ZOOM_MIN, CAMERA_ZOOM_MAX);
        let pitch = options.pitch.clamp(-FRAC_PI_2, FRAC_PI_2);

        match options.view_mode {
            RenderViewMode::Single => {
                let mut frame = render_single_view_buffers(
                    base_model,
                    &mesh,
                    texture,
                    options.width,
                    options.height,
                    &SceneRenderParams {
                        yaw: options.yaw,
                        pitch,
                        zoom,
                        fill_ratio: SINGLE_VIEW_FILL_RATIO,
                        light_direction: options.light_direction,
                        ambient: options.ambient,
                        diffuse: options.diffuse,
                        sun_color: Rgba8::WHITE,
                        sky_color: Rgba8::from_hex(0xBFD9FF),
                        ground_bounce_color: Rgba8::WHITE,
                        specular_strength: 0.25,
                        roughness: 0.55,
                        exposure: 1.0,
                        tone_map: false,
                        light_follows_camera: options.light_follows_camera,
                        show_ground: options.show_ground,
                        ground_y: base_model.mesh.bounds_min.y,
                        align_model_to_ground: false,
                        ground_color: options.ground_color,
                        show_ground_shadow: false,
                        ground_shadow_strength: 0.0,
                        ground_shadow_blur_radius: 0,
                        ground_shadow_into_alpha: false,
                        enable_self_shadow: false,
                        self_shadow_strength: 0.0,
                        self_shadow_map_size: 512,
                        self_shadow_bias: 0.02,
                        self_shadow_slope_bias: 0.03,
                        self_shadow_pcf_radius: 0,
                        enable_contact_shadow: false,
                        contact_shadow_strength: 0.0,
                        contact_shadow_blur_radius: 0,
                        contact_shadow_depth_epsilon: 0.012,
                    },
                );
                if options.background.0[3] > 0 {
                    composite_opaque_background(&mut frame.rgba, options.background);
                }
                Ok(frame)
            }
            RenderViewMode::Quad => {
                // 2x2：前、后、左、右
                let views = [(0.0, 0.0), (PI, 0.0), (-FRAC_PI_2, 0.0), (FRAC_PI_2, 0.0)];
                render_grid_views(base_model, &mesh, texture, options, zoom, 2, 2, &views)
            }
            RenderViewMode::SixView => {
                // 2x3：前、底、后、左、顶、右（对应参考卡片六视图）
                let views = [
                    (0.0, 0.0),
                    (0.0, FRAC_PI_2),
                    (PI, 0.0),
                    (-FRAC_PI_2, 0.0),
                    (0.0, -FRAC_PI_2),
                    (FRAC_PI_2, 0.0),
                ];
                render_grid_views(base_model, &mesh, texture, options, zoom, 2, 3, &views)
            }
        }
    }

    /// 离线高质量烘焙渲染（`Cycles` 预设路由至纯 Rust 物理路径追踪引擎；`Normal`/`Cinematic` 保留经典 Z-Buffer + 体积云管线）。
    pub fn bake_render(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &BakeRenderOptions,
    ) -> Result<RenderedFrame, BedrockRenderError> {
        let (width, height) = options.resolution.dimensions()?;
        if options.preset == BakeRendererPreset::Cycles {
            let pt_opts = crate::bedrock_pathtracer::PathTraceOptions::from_bake_options(
                options, width, height,
            );
            let (out_w, out_h, rgba) = crate::bedrock_pathtracer::render_path_traced_bake(
                base_model,
                texture,
                animation,
                cloud_noise,
                &pt_opts,
            )?;
            return Ok(RenderedFrame {
                width: out_w,
                height: out_h,
                rgba,
            });
        }
        let mesh = resolve_frame_mesh(base_model, animation);

        let yaw = if options.yaw.is_finite() {
            options.yaw
        } else {
            0.0
        };
        let pitch = if options.pitch.is_finite() {
            options.pitch.clamp(-FRAC_PI_2, FRAC_PI_2)
        } else {
            0.0
        };
        let zoom = if options.zoom.is_finite() {
            options.zoom.clamp(CAMERA_ZOOM_MIN, CAMERA_ZOOM_MAX)
        } else {
            1.0
        };

        let uses_baked = options.preset.uses_baked_lighting();
        let is_cinematic = options.preset == BakeRendererPreset::Cinematic;
        let is_cycles = options.preset == BakeRendererPreset::Cycles;

        let baked_lighting = if uses_baked {
            Some(compute_lighting_for_time(options.time_hours, false))
        } else {
            None
        };

        let specular_strength = match baked_lighting {
            Some(l) if is_cycles => l.specular_strength * 0.65,
            Some(l) => l.specular_strength,
            None => 0.25,
        };
        let roughness = match baked_lighting {
            Some(_) if is_cycles => 0.68,
            Some(l) => l.roughness,
            None => 0.55,
        };
        let exposure = match baked_lighting {
            Some(l) if is_cinematic => l.exposure * 1.05,
            Some(l) => l.exposure,
            None => 1.0,
        };

        let base_ambient = baked_lighting.map(|l| l.ambient).unwrap_or(0.55);
        let base_diffuse = baked_lighting.map(|l| l.diffuse).unwrap_or(0.45);
        let mut adjusted_ambient = base_ambient;
        let mut adjusted_diffuse = base_diffuse;
        let contrast = if options.contrast.is_finite() {
            options.contrast.clamp(0.0, 2.0)
        } else {
            1.0
        };
        if (contrast - 1.0).abs() > 1e-6 {
            let sum = base_ambient + base_diffuse;
            if sum > 0.0 {
                adjusted_diffuse = (base_diffuse * contrast).clamp(0.0, sum);
                adjusted_ambient = (sum - adjusted_diffuse).clamp(0.0, sum);
            }
        }
        adjusted_ambient = adjusted_ambient.clamp(0.0, 1.0);
        adjusted_diffuse = adjusted_diffuse.clamp(0.0, 1.0);

        let brightness = if options.brightness.is_finite() {
            options.brightness.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let adjusted_exposure = (exposure * brightness).clamp(0.0, 4.0);

        let show_ground_plane = if options.transparent_background {
            uses_baked
        } else {
            options.show_ground
        };
        let show_ground_shadow = show_ground_plane && uses_baked;
        let ground_shadow_blur = if show_ground_shadow {
            if is_cinematic {
                0
            } else if is_cycles {
                (baked_lighting.unwrap().shadow_blur_radius + 2).min(10)
            } else {
                baked_lighting.unwrap().shadow_blur_radius
            }
        } else {
            0
        };

        let fill_ratio = match options.view_mode {
            RenderViewMode::Single => SINGLE_VIEW_FILL_RATIO,
            RenderViewMode::Quad | RenderViewMode::SixView => GRID_VIEW_FILL_RATIO,
        };

        let scene_params = SceneRenderParams {
            yaw,
            pitch,
            zoom,
            fill_ratio,
            light_direction: baked_lighting
                .map(|l| l.light_direction)
                .unwrap_or_else(default_light_direction),
            ambient: adjusted_ambient,
            diffuse: adjusted_diffuse,
            sun_color: baked_lighting.map(|l| l.sun_color).unwrap_or(Rgba8::WHITE),
            sky_color: baked_lighting
                .map(|l| l.sky_color)
                .unwrap_or(Rgba8::from_hex(0xBFD9FF)),
            ground_bounce_color: baked_lighting
                .map(|l| l.ground_bounce_color)
                .unwrap_or(Rgba8::WHITE),
            specular_strength,
            roughness,
            exposure: adjusted_exposure,
            tone_map: uses_baked,
            light_follows_camera: !uses_baked,
            show_ground: show_ground_plane,
            ground_y: base_model.mesh.bounds_min.y,
            align_model_to_ground: false,
            ground_color: if options.transparent_background {
                Rgba8::TRANSPARENT
            } else {
                Rgba8::WHITE
            },
            show_ground_shadow,
            ground_shadow_strength: if show_ground_shadow {
                baked_lighting.unwrap().shadow_strength
            } else {
                0.0
            },
            ground_shadow_blur_radius: ground_shadow_blur,
            ground_shadow_into_alpha: options.transparent_background,
            enable_self_shadow: uses_baked,
            self_shadow_strength: 1.0,
            self_shadow_map_size: if is_cinematic { 2048 } else { 1024 },
            self_shadow_bias: if is_cycles { 0.03 } else { 0.02 },
            self_shadow_slope_bias: if is_cycles { 0.05 } else { 0.04 },
            self_shadow_pcf_radius: if is_cycles { 3 } else { 0 },
            enable_contact_shadow: uses_baked,
            contact_shadow_strength: if is_cinematic { 0.22 } else { 0.14 },
            contact_shadow_blur_radius: if is_cinematic {
                0
            } else if is_cycles {
                4
            } else {
                2
            },
            contact_shadow_depth_epsilon: 0.012,
        };

        let render_bake_view =
            |view_w: u32, view_h: u32, view_yaw: f64, view_pitch: f64| -> RenderedFrame {
                let mut params = scene_params;
                params.yaw = view_yaw;
                params.pitch = view_pitch;
                let mut frame =
                    render_single_view_buffers(base_model, &mesh, texture, view_w, view_h, &params);

                if !options.transparent_background {
                    let normal_bg = Rgba8::from_hex(if options.is_dark_theme {
                        0x101010
                    } else {
                        0xF7F7F7
                    });
                    let normal_sky_color = Rgba8::from_hex(0xBFD9FF);

                    if options.show_sky && uses_baked {
                        let lighting = baked_lighting.unwrap();
                        let palette = compute_skybox_palette(
                            options.time_hours,
                            false,
                            lighting.sky_color,
                            lighting.sun_color,
                        );
                        let cloud_params = VolumetricCloudParams {
                            width: view_w,
                            height: view_h,
                            time_hours: options.time_hours as f32,
                            seed: options.seed as f32,
                            camera_yaw: view_yaw as f32,
                            camera_pitch: view_pitch as f32,
                            camera_zoom: zoom as f32,
                            sun_dir: lighting.light_direction.as_vec3().normalize(),
                            sun_color: lighting.sun_color.to_rgb_f32(),
                            zenith_color: palette.zenith.to_rgb_f32(),
                            horizon_color: palette.horizon.to_rgb_f32(),
                            cloud_color: palette.cloud_color.to_rgb_f32(),
                            cloud_height: 60.0,
                            tile_world_size: 260.0,
                            block_texel_size: 24.0,
                            cloud_opacity: palette.cloud_opacity.clamp(0.0, 1.0) as f32,
                            shadow_strength: palette.shader_shadow_strength.clamp(0.0, 1.0) as f32,
                        };
                        composite_volumetric_skybox_parallel(
                            &mut frame.rgba,
                            &cloud_params,
                            cloud_noise,
                        );
                    } else {
                        let bg = if options.show_sky && !uses_baked {
                            normal_sky_color
                        } else {
                            baked_lighting.map(|l| l.background).unwrap_or(normal_bg)
                        };
                        composite_opaque_background(&mut frame.rgba, bg);
                    }
                }
                frame
            };

        match options.view_mode {
            RenderViewMode::Single => Ok(render_bake_view(width, height, yaw, pitch)),
            RenderViewMode::Quad => {
                // 2x2：前、后、左、右
                let views = [(0.0, 0.0), (PI, 0.0), (-FRAC_PI_2, 0.0), (FRAC_PI_2, 0.0)];
                Ok(compose_bake_grid_views(
                    width,
                    height,
                    2,
                    2,
                    &views,
                    options.transparent_background,
                    options.is_dark_theme,
                    render_bake_view,
                ))
            }
            RenderViewMode::SixView => {
                // 2x3：正、底、背、左、顶、右（对应正/背/顶/底/左/右六个标准视角）
                let views = [
                    (0.0, 0.0),
                    (0.0, FRAC_PI_2),
                    (PI, 0.0),
                    (-FRAC_PI_2, 0.0),
                    (0.0, -FRAC_PI_2),
                    (FRAC_PI_2, 0.0),
                ];
                Ok(compose_bake_grid_views(
                    width,
                    height,
                    2,
                    3,
                    &views,
                    options.transparent_background,
                    options.is_dark_theme,
                    render_bake_view,
                ))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compose_bake_grid_views<F>(
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
    views: &[(f64, f64)],
    transparent_background: bool,
    is_dark_theme: bool,
    render_cell: F,
) -> RenderedFrame
where
    F: Fn(u32, u32, f64, f64) -> RenderedFrame + Sync,
{
    let col_edge = |c: u32| -> u32 { ((c as u64 * width as u64) / cols as u64) as u32 };
    let row_edge = |r: u32| -> u32 { ((r as u64 * height as u64) / rows as u64) as u32 };

    let cell_specs: Vec<(u32, u32, u32, u32, f64, f64)> = views
        .iter()
        .enumerate()
        .map(|(idx, &(vyaw, vpitch))| {
            let col = (idx as u32) % cols;
            let row = (idx as u32) / cols;
            let x0 = col_edge(col);
            let x1 = col_edge(col + 1).max(x0 + 1).min(width);
            let y0 = row_edge(row);
            let y1 = row_edge(row + 1).max(y0 + 1).min(height);
            (x0, y0, x1 - x0, y1 - y0, vyaw, vpitch)
        })
        .collect();

    #[cfg(not(target_family = "wasm"))]
    let rendered_cells: Vec<(u32, u32, RenderedFrame)> = cell_specs
        .par_iter()
        .map(|&(ox, oy, cw, ch, vyaw, vpitch)| (ox, oy, render_cell(cw, ch, vyaw, vpitch)))
        .collect();
    #[cfg(target_family = "wasm")]
    let rendered_cells: Vec<(u32, u32, RenderedFrame)> = cell_specs
        .iter()
        .map(|&(ox, oy, cw, ch, vyaw, vpitch)| (ox, oy, render_cell(cw, ch, vyaw, vpitch)))
        .collect();

    let mut canvas = vec![0u8; (width as usize) * (height as usize) * 4];
    for (ox, oy, cell) in rendered_cells {
        for y in 0..cell.height {
            let dy = oy + y;
            if dy >= height {
                break;
            }
            let copy_w = cell.width.min(width - ox) as usize;
            let src_start = (y * cell.width) as usize * 4;
            let dst_start = (dy * width + ox) as usize * 4;
            canvas[dst_start..dst_start + copy_w * 4]
                .copy_from_slice(&cell.rgba[src_start..src_start + copy_w * 4]);
        }
    }

    if !transparent_background {
        let grid_line_color = if is_dark_theme {
            Rgba8([54, 54, 62, 255])
        } else {
            Rgba8([180, 180, 180, 255])
        };
        for c in 1..cols {
            let x = col_edge(c).min(width - 1);
            for y in 0..height {
                let di = ((y * width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&grid_line_color.0);
            }
        }
        for r in 1..rows {
            let y = row_edge(r).min(height - 1);
            for x in 0..width {
                let di = ((y * width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&grid_line_color.0);
            }
        }
    }

    RenderedFrame {
        width,
        height,
        rgba: canvas,
    }
}

pub(crate) fn resolve_frame_mesh<'a>(
    base_model: &'a BedrockModelMesh,
    animation: Option<(&BedrockAnimation, f64)>,
) -> Cow<'a, BedrockMesh> {
    match animation {
        None => Cow::Borrowed(&base_model.mesh),
        Some((anim, time_sec)) => {
            let pose = anim.sample_pose(&base_model.model, time_sec, Some(time_sec), 0.0, 1.0);
            Cow::Owned(build_bedrock_mesh_for_pose(
                &base_model.model,
                base_model.center,
                &pose,
            ))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_grid_views(
    base_model: &BedrockModelMesh,
    mesh: &BedrockMesh,
    texture: Option<TextureView<'_>>,
    options: &RealtimeRenderOptions,
    zoom: f64,
    cols: u32,
    rows: u32,
    views: &[(f64, f64)],
) -> Result<RenderedFrame, BedrockRenderError> {
    let cell_w = (options.width / cols).max(1);
    let cell_h = (options.height / rows).max(1);
    let mut canvas = vec![0u8; (options.width as usize) * (options.height as usize) * 4];
    if options.background.0[3] > 0 {
        for px in canvas.chunks_exact_mut(4) {
            px.copy_from_slice(&options.background.0);
        }
    }

    let render_cell = |&(vyaw, vpitch): &(f64, f64)| {
        render_single_view_buffers(
            base_model,
            mesh,
            texture,
            cell_w,
            cell_h,
            &SceneRenderParams {
                yaw: vyaw,
                pitch: vpitch,
                zoom,
                fill_ratio: GRID_VIEW_FILL_RATIO,
                light_direction: options.light_direction,
                ambient: options.ambient,
                diffuse: options.diffuse,
                sun_color: Rgba8::WHITE,
                sky_color: Rgba8::from_hex(0xBFD9FF),
                ground_bounce_color: Rgba8::WHITE,
                specular_strength: 0.25,
                roughness: 0.55,
                exposure: 1.0,
                tone_map: false,
                light_follows_camera: options.light_follows_camera,
                show_ground: options.show_ground,
                ground_y: base_model.mesh.bounds_min.y,
                align_model_to_ground: false,
                ground_color: options.ground_color,
                show_ground_shadow: false,
                ground_shadow_strength: 0.0,
                ground_shadow_blur_radius: 0,
                ground_shadow_into_alpha: false,
                enable_self_shadow: false,
                self_shadow_strength: 0.0,
                self_shadow_map_size: 256,
                self_shadow_bias: 0.02,
                self_shadow_slope_bias: 0.03,
                self_shadow_pcf_radius: 0,
                enable_contact_shadow: false,
                contact_shadow_strength: 0.0,
                contact_shadow_blur_radius: 0,
                contact_shadow_depth_epsilon: 0.012,
            },
        )
    };
    #[cfg(not(target_family = "wasm"))]
    let rendered_cells: Vec<RenderedFrame> = views.par_iter().map(render_cell).collect();
    #[cfg(target_family = "wasm")]
    let rendered_cells: Vec<RenderedFrame> = views.iter().map(render_cell).collect();

    for (idx, cell) in rendered_cells.into_iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = col * cell_w;
        let oy = row * cell_h;
        for y in 0..cell.height {
            let dy = oy + y;
            if dy >= options.height {
                break;
            }
            for x in 0..cell.width {
                let dx = ox + x;
                if dx >= options.width {
                    break;
                }
                let si = ((y * cell.width + x) * 4) as usize;
                let di = ((dy * options.width + dx) * 4) as usize;
                let sa = cell.rgba[si + 3];
                if sa == 255 {
                    canvas[di..di + 4].copy_from_slice(&cell.rgba[si..si + 4]);
                } else if sa > 0 {
                    let inv = 255 - sa as u32;
                    let a = sa as u32;
                    for c in 0..3 {
                        canvas[di + c] =
                            ((cell.rgba[si + c] as u32 * a + canvas[di + c] as u32 * inv + 127)
                                / 255) as u8;
                    }
                    canvas[di + 3] = (a + (canvas[di + 3] as u32 * inv + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    // 绘制多视图分隔线
    if options.grid_line_color.0[3] > 0 {
        for c in 1..cols {
            let x = (c * cell_w).min(options.width - 1);
            for y in 0..options.height {
                let di = ((y * options.width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&options.grid_line_color.0);
            }
        }
        for r in 1..rows {
            let y = (r * cell_h).min(options.height - 1);
            for x in 0..options.width {
                let di = ((y * options.width + x) * 4) as usize;
                canvas[di..di + 4].copy_from_slice(&options.grid_line_color.0);
            }
        }
    }

    Ok(RenderedFrame {
        width: options.width,
        height: options.height,
        rgba: canvas,
    })
}

// ============================================================================
// 4. CPU Z-Buffer 光栅化管线 + 自阴影 + 地面软阴影 + 接触阴影
// ============================================================================

#[derive(Clone, Copy)]
struct SceneRenderParams {
    yaw: f64,
    pitch: f64,
    zoom: f64,
    fill_ratio: f64,
    light_direction: DVec3,
    ambient: f64,
    diffuse: f64,
    sun_color: Rgba8,
    sky_color: Rgba8,
    ground_bounce_color: Rgba8,
    specular_strength: f64,
    roughness: f64,
    exposure: f64,
    tone_map: bool,
    light_follows_camera: bool,
    show_ground: bool,
    ground_y: f64,
    align_model_to_ground: bool,
    ground_color: Rgba8,
    show_ground_shadow: bool,
    ground_shadow_strength: f64,
    ground_shadow_blur_radius: usize,
    ground_shadow_into_alpha: bool,
    enable_self_shadow: bool,
    self_shadow_strength: f64,
    self_shadow_map_size: usize,
    self_shadow_bias: f64,
    self_shadow_slope_bias: f64,
    self_shadow_pcf_radius: i32,
    enable_contact_shadow: bool,
    contact_shadow_strength: f64,
    contact_shadow_blur_radius: usize,
    contact_shadow_depth_epsilon: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CameraFraming {
    pub(crate) target: DVec3,
    pub(crate) extent: f64,
    pub(crate) fill_ratio: f64,
}

/// 根据应用骨骼动画后的实际网格包围盒计算相机中心与三维对角线构图范围：
/// - 使用三维包围盒对角线（包围球直径）保证正方体等模型旋转到任意斜视角时四角仍在视口内；
/// - 将相机中心对准变形后网格的实际几何中心，避免跳跃/趴卧等动画姿态裁头或裁脚；
/// - 对极端飞头彩蛋动画（如 `anime_head` 瞬移 138 格）设定 `2.0 * base_diag` 上限保护。
pub(crate) fn compute_camera_framing(
    base_model: &BedrockModelMesh,
    mesh: &BedrockMesh,
    fill_ratio: f64,
) -> Option<CameraFraming> {
    let base_size = base_model.mesh.size();
    let base_max_axis = base_size
        .x
        .abs()
        .max(base_size.y.abs().max(base_size.z.abs()));
    let base_diag = base_size.length().max(base_max_axis);
    if !base_diag.is_finite() || base_diag <= 0.0 {
        return None;
    }

    let mesh_size = mesh.size();
    let mesh_max_axis = mesh_size
        .x
        .abs()
        .max(mesh_size.y.abs().max(mesh_size.z.abs()));
    let mesh_diag = mesh_size.length().max(mesh_max_axis);
    if !mesh_diag.is_finite() || mesh_diag <= 0.0 {
        return Some(CameraFraming {
            target: DVec3::ZERO,
            extent: base_diag,
            fill_ratio: fill_ratio.clamp(0.4, 0.95),
        });
    }

    let max_extent = base_diag * 2.0;
    let extent = mesh_diag.max(base_diag).min(max_extent);
    let raw_center = mesh.center();
    let target = if mesh_diag <= max_extent {
        raw_center
    } else {
        raw_center * (max_extent / mesh_diag)
    };
    Some(CameraFraming {
        target,
        extent,
        fill_ratio: fill_ratio.clamp(0.4, 0.95),
    })
}

struct RenderScratchBuffers {
    color_buffer: Vec<u8>,
    depth_buffer: Vec<f32>,
    shadow_mask: Vec<u8>,
    shadow_scratch: Vec<u8>,
}

thread_local! {
    static RENDER_SCRATCH: RefCell<RenderScratchBuffers> = const {
        RefCell::new(RenderScratchBuffers {
            color_buffer: Vec::new(),
            depth_buffer: Vec::new(),
            shadow_mask: Vec::new(),
            shadow_scratch: Vec::new(),
        })
    };
}

fn render_single_view_buffers(
    base_model: &BedrockModelMesh,
    mesh: &BedrockMesh,
    texture: Option<TextureView<'_>>,
    width: u32,
    height: u32,
    params: &SceneRenderParams,
) -> RenderedFrame {
    let w = width as usize;
    let h = height as usize;
    let pixel_count = w * h;
    let color_bytes = pixel_count * 4;

    let Some(framing) = compute_camera_framing(base_model, mesh, params.fill_ratio) else {
        return RenderedFrame {
            width,
            height,
            rgba: vec![0u8; color_bytes],
        };
    };
    if mesh.triangles.is_empty() {
        return RenderedFrame {
            width,
            height,
            rgba: vec![0u8; color_bytes],
        };
    }

    RENDER_SCRATCH.with(|scratch_cell| {
        let mut scratch = scratch_cell.borrow_mut();
        let RenderScratchBuffers {
            color_buffer,
            depth_buffer,
            shadow_mask,
            shadow_scratch,
        } = &mut *scratch;

        if color_buffer.len() != color_bytes {
            color_buffer.resize(color_bytes, 0);
        }
        color_buffer.fill(0);

        if depth_buffer.len() != pixel_count {
            depth_buffer.resize(pixel_count, 0.0);
        }
        depth_buffer.fill(0.0);

        let extent_scalar = framing.extent;
        let model_y_offset = if params.show_ground && params.align_model_to_ground {
            params.ground_y - base_model.mesh.bounds_min.y
        } else {
            0.0
        };
        // 统一将场景平移至相机目标中心：保持模型与地面的相对高度不变，同时让动画姿态居中不裁头。
        let model_offset = DVec3::new(
            -framing.target.x,
            model_y_offset - framing.target.y,
            -framing.target.z,
        );
        let ground_y_shifted = params.ground_y - framing.target.y;

        let light_dir = if params.light_direction.length_squared() > 0.0 {
            params.light_direction.normalize()
        } else {
            default_light_direction()
        };

        if params.show_ground_shadow || params.enable_contact_shadow {
            if shadow_mask.len() != pixel_count {
                shadow_mask.resize(pixel_count, 0);
            }
            if shadow_scratch.len() != pixel_count {
                shadow_scratch.resize(pixel_count, 0);
            }
        }

        // 1. 地面与地面平面投影软阴影
        if params.show_ground {
            let ground_half_size = (extent_scalar * 128.0).max(256.0);
            let ground_mesh = build_ground_mesh(ground_y_shifted, ground_half_size, true);
            rasterize_mesh(
                &ground_mesh,
                color_buffer,
                depth_buffer,
                w,
                h,
                extent_scalar,
                framing.fill_ratio,
                params.yaw,
                params.pitch,
                params.zoom,
                DVec3::ZERO,
                light_dir,
                params.ambient,
                params.diffuse,
                params.sun_color,
                params.sky_color,
                params.ground_bounce_color,
                params.specular_strength,
                params.roughness,
                params.exposure,
                params.tone_map,
                params.light_follows_camera,
                None,
                0,
                0,
                params.ground_color,
                None,
                0.0,
                0.02,
                0.03,
                0,
            );

            if params.show_ground_shadow {
                shadow_mask.fill(0);
                rasterize_planar_shadow_mask(
                    mesh,
                    shadow_mask,
                    depth_buffer,
                    w,
                    h,
                    extent_scalar,
                    framing.fill_ratio,
                    params.yaw,
                    params.pitch,
                    params.zoom,
                    light_dir,
                    params.light_follows_camera,
                    ground_y_shifted,
                    model_offset,
                    texture,
                    base_model.model.texture_width,
                    base_model.model.texture_height,
                    1,
                );
                if params.ground_shadow_blur_radius > 0 {
                    blur_mask(
                        shadow_mask,
                        shadow_scratch,
                        w,
                        h,
                        params.ground_shadow_blur_radius,
                    );
                }
                if params.ground_shadow_into_alpha && params.ground_color.0[3] == 0 {
                    apply_shadow_mask_to_alpha(
                        color_buffer,
                        depth_buffer,
                        shadow_mask,
                        params.ground_shadow_strength,
                    );
                } else {
                    apply_shadow_mask(
                        color_buffer,
                        depth_buffer,
                        shadow_mask,
                        params.ground_shadow_strength,
                    );
                }
            }

            if params.tone_map {
                apply_ground_distance_fade(
                    color_buffer,
                    depth_buffer,
                    w,
                    h,
                    extent_scalar * 2.4,
                    ground_half_size,
                );
            }
        }

        // 2. 构建正交自阴影深度图
        let self_shadow_map = if params.enable_self_shadow && params.self_shadow_strength > 0.0 {
            build_self_shadow_map(
                mesh,
                extent_scalar,
                params.yaw,
                params.pitch,
                model_offset,
                light_dir,
                params.light_follows_camera,
                params.self_shadow_map_size,
                texture,
                base_model.model.texture_width,
                base_model.model.texture_height,
                1,
            )
        } else {
            None
        };

        // 3. 光栅化角色 3D 网格
        rasterize_mesh(
            mesh,
            color_buffer,
            depth_buffer,
            w,
            h,
            extent_scalar,
            framing.fill_ratio,
            params.yaw,
            params.pitch,
            params.zoom,
            model_offset,
            light_dir,
            params.ambient,
            params.diffuse,
            params.sun_color,
            params.sky_color,
            params.ground_bounce_color,
            params.specular_strength,
            params.roughness,
            params.exposure,
            params.tone_map,
            params.light_follows_camera,
            texture,
            base_model.model.texture_width,
            base_model.model.texture_height,
            Rgba8::from_rgb(200, 204, 212),
            self_shadow_map.as_ref(),
            params.self_shadow_strength,
            params.self_shadow_bias,
            params.self_shadow_slope_bias,
            params.self_shadow_pcf_radius,
        );

        // 4. 屏幕空间接触阴影
        if params.enable_contact_shadow && params.contact_shadow_strength > 0.0 {
            rasterize_contact_shadow_mask(
                depth_buffer,
                shadow_mask,
                w,
                h,
                params.contact_shadow_depth_epsilon,
            );
            if params.contact_shadow_blur_radius > 0 {
                blur_mask(
                    shadow_mask,
                    shadow_scratch,
                    w,
                    h,
                    params.contact_shadow_blur_radius,
                );
            }
            apply_shadow_mask(
                color_buffer,
                depth_buffer,
                shadow_mask,
                params.contact_shadow_strength,
            );
        }

        RenderedFrame {
            width,
            height,
            rgba: color_buffer.clone(),
        }
    })
}

struct SelfShadowMap {
    depth: Vec<f32>,
    size: usize,
    light_dir: DVec3,
    right: DVec3,
    up: DVec3,
    u_min: f64,
    v_min: f64,
    u_scale: f64,
    v_scale: f64,
}

#[allow(clippy::too_many_arguments)]
fn build_self_shadow_map(
    mesh: &BedrockMesh,
    extent: f64,
    yaw: f64,
    pitch: f64,
    model_offset: DVec3,
    light_direction: DVec3,
    light_follows_camera: bool,
    map_size: usize,
    texture: Option<TextureView<'_>>,
    model_tex_w: u32,
    model_tex_h: u32,
    alpha_cutoff: u8,
) -> Option<SelfShadowMap> {
    if mesh.triangles.is_empty() {
        return None;
    }
    let size = map_size.clamp(64, 2048);
    if extent <= 0.0 {
        return None;
    }
    if light_direction.length_squared() <= 0.0 {
        return None;
    }
    let light_dir = light_direction.normalize();
    let rot = DMat4::from_rotation_x(pitch) * DMat4::from_rotation_y(yaw);

    let light_dir_view = if light_follows_camera {
        light_dir
    } else {
        rot.transform_vector3(light_dir).normalize()
    };
    let mut up_ref = DVec3::Y;
    if light_dir_view.dot(up_ref).abs() > 0.92 {
        up_ref = DVec3::X;
    }
    let right = up_ref.cross(light_dir_view).normalize();
    let up = light_dir_view.cross(right).normalize();

    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;

    for tri in &mesh.triangles {
        for p in [tri.p0, tri.p1, tri.p2] {
            let pw = rot.transform_vector3(p + model_offset);
            let u = pw.dot(right);
            let v = pw.dot(up);
            u_min = u_min.min(u);
            u_max = u_max.max(u);
            v_min = v_min.min(v);
            v_max = v_max.max(v);
        }
    }

    let u_span = u_max - u_min;
    let v_span = v_max - v_min;
    if !u_span.is_finite() || !v_span.is_finite() || u_span <= 1e-9 || v_span <= 1e-9 {
        return None;
    }
    let pad_u = u_span * 0.06 + 1e-3;
    let pad_v = v_span * 0.06 + 1e-3;
    u_min -= pad_u;
    u_max += pad_u;
    v_min -= pad_v;
    v_max += pad_v;

    let u_scale = (size - 1) as f64 / (u_max - u_min);
    let v_scale = (size - 1) as f64 / (v_max - v_min);
    let mut depth = vec![f32::NEG_INFINITY; size * size];

    let alpha_test = texture.is_some() && model_tex_w > 0 && model_tex_h > 0;
    let tex_u_scale = texture
        .map(|t| {
            if model_tex_w > 0 {
                t.width as f64 / model_tex_w as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);
    let tex_v_scale = texture
        .map(|t| {
            if model_tex_h > 0 {
                t.height as f64 / model_tex_h as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);

    for tri in &mesh.triangles {
        let p0w = rot.transform_vector3(tri.p0 + model_offset);
        let p1w = rot.transform_vector3(tri.p1 + model_offset);
        let p2w = rot.transform_vector3(tri.p2 + model_offset);

        let u0 = (p0w.dot(right) - u_min) * u_scale;
        let v0 = (p0w.dot(up) - v_min) * v_scale;
        let u1 = (p1w.dot(right) - u_min) * u_scale;
        let v1 = (p1w.dot(up) - v_min) * v_scale;
        let u2 = (p2w.dot(right) - u_min) * u_scale;
        let v2 = (p2w.dot(up) - v_min) * v_scale;

        let d0 = p0w.dot(light_dir_view);
        let d1 = p1w.dot(light_dir_view);
        let d2 = p2w.dot(light_dir_view);

        let area = edge_fn(u0, v0, u1, v1, u2, v2);
        if area == 0.0 {
            continue;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };
        let abs_inv_area = sign / area;

        let x_min = u0.min(u1.min(u2));
        let x_max = u0.max(u1.max(u2));
        let y_min = v0.min(v1.min(v2));
        let y_max = v0.max(v1.max(v2));
        if x_max < 0.0 || x_min >= size as f64 || y_max < 0.0 || y_min >= size as f64 {
            continue;
        }
        let x_start = (x_min.floor() as isize).clamp(0, size as isize - 1) as usize;
        let x_end = (x_max.ceil() as isize).clamp(0, size as isize - 1) as usize;
        let y_start = (y_min.floor() as isize).clamp(0, size as isize - 1) as usize;
        let y_end = (y_max.ceil() as isize).clamp(0, size as isize - 1) as usize;

        let tu0 = tri.uv0.x * tex_u_scale;
        let tv0 = tri.uv0.y * tex_v_scale;
        let tu1 = tri.uv1.x * tex_u_scale;
        let tv1 = tri.uv1.y * tex_v_scale;
        let tu2 = tri.uv2.x * tex_u_scale;
        let tv2 = tri.uv2.y * tex_v_scale;

        let px0 = x_start as f64 + 0.5;
        let py0 = y_start as f64 + 0.5;
        let mut w0_row = edge_fn(u1, v1, u2, v2, px0, py0) * sign;
        let mut w1_row = edge_fn(u2, v2, u0, v0, px0, py0) * sign;
        let mut w2_row = edge_fn(u0, v0, u1, v1, px0, py0) * sign;
        let dw0_dx = (v2 - v1) * sign;
        let dw1_dx = (v0 - v2) * sign;
        let dw2_dx = (v1 - v0) * sign;
        let dw0_dy = (u1 - u2) * sign;
        let dw1_dy = (u2 - u0) * sign;
        let dw2_dy = (u0 - u1) * sign;
        let alpha_min = alpha_cutoff.max(1);

        for y in y_start..=y_end {
            let row = y * size;
            let mut w0 = w0_row;
            let mut w1 = w1_row;
            let mut w2 = w2_row;
            for x in x_start..=x_end {
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let a = w0 * abs_inv_area;
                    let b = w1 * abs_inv_area;
                    let c = w2 * abs_inv_area;

                    let mut visible = true;
                    if alpha_test {
                        let tex = texture.unwrap();
                        let ut = (a * tu0 + b * tu1 + c * tu2).floor() as isize;
                        let vt = (a * tv0 + b * tv1 + c * tv2).floor() as isize;
                        let us = ut.clamp(0, tex.width as isize - 1) as usize;
                        let vs = vt.clamp(0, tex.height as isize - 1) as usize;
                        if tex.rgba[(vs * tex.width as usize + us) * 4 + 3] < alpha_min {
                            visible = false;
                        }
                    }

                    if visible {
                        let depth_val = (a * d0 + b * d1 + c * d2) as f32;
                        let idx = row + x;
                        if depth_val > depth[idx] {
                            depth[idx] = depth_val;
                        }
                    }
                }
                w0 += dw0_dx;
                w1 += dw1_dx;
                w2 += dw2_dx;
            }
            w0_row += dw0_dy;
            w1_row += dw1_dy;
            w2_row += dw2_dy;
        }
    }

    Some(SelfShadowMap {
        depth,
        size,
        light_dir: light_dir_view,
        right,
        up,
        u_min,
        v_min,
        u_scale,
        v_scale,
    })
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn compute_self_shadow_factor(
    map: &SelfShadowMap,
    su_lin: f64,
    sv_lin: f64,
    sd_lin: f64,
    radius: i32,
    bias: f64,
    strength: f64,
) -> f64 {
    if map.size == 0 || strength <= 0.0 {
        return 1.0;
    }
    let sx = (su_lin - map.u_min) * map.u_scale;
    let sy = (sv_lin - map.v_min) * map.v_scale;
    if !sx.is_finite() || !sy.is_finite() {
        return 1.0;
    }
    let base_x = sx.floor() as i32;
    let base_y = sy.floor() as i32;
    let size_i = map.size as i32;
    if base_x < 0 || base_y < 0 || base_x >= size_i || base_y >= size_i {
        return 1.0;
    }

    let mut lit = 0i32;
    let mut total = 0i32;
    for oy in -radius..=radius {
        let py = base_y + oy;
        if py < 0 || py >= size_i {
            continue;
        }
        let row = (py as usize) * map.size;
        for ox in -radius..=radius {
            let px = base_x + ox;
            if px < 0 || px >= size_i {
                continue;
            }
            total += 1;
            let map_depth = map.depth[row + px as usize] as f64;
            if map_depth.is_infinite() && map_depth.is_sign_negative() {
                lit += 1;
                continue;
            }
            if sd_lin >= map_depth - bias {
                lit += 1;
            }
        }
    }
    if total <= 0 {
        return 1.0;
    }
    let vis = lit as f64 / total as f64;
    (1.0 - strength * (1.0 - vis)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy)]
struct ClipVert {
    x: f64,
    y: f64,
    z: f64,
    u: f64,
    v: f64,
    su: f64,
    sv: f64,
    sd: f64,
}

#[allow(clippy::too_many_arguments)]
fn rasterize_mesh(
    mesh: &BedrockMesh,
    color_buffer: &mut [u8],
    depth_buffer: &mut [f32],
    width: usize,
    height: usize,
    extent: f64,
    fill_ratio: f64,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    model_offset: DVec3,
    light_direction: DVec3,
    ambient: f64,
    diffuse: f64,
    sun_color: Rgba8,
    sky_color: Rgba8,
    ground_bounce_color: Rgba8,
    specular_strength: f64,
    roughness: f64,
    exposure: f64,
    tone_map: bool,
    light_follows_camera: bool,
    texture: Option<TextureView<'_>>,
    model_tex_w: u32,
    model_tex_h: u32,
    untextured_base_color: Rgba8,
    self_shadow_map: Option<&SelfShadowMap>,
    self_shadow_strength: f64,
    self_shadow_bias: f64,
    self_shadow_slope_bias: f64,
    self_shadow_pcf_radius: i32,
) {
    if mesh.triangles.is_empty() || width == 0 || height == 0 {
        return;
    }
    if extent <= 0.0 {
        return;
    }

    let has_texture = texture.is_some() && model_tex_w > 0 && model_tex_h > 0;
    let u_scale = texture
        .map(|t| {
            if model_tex_w > 0 {
                t.width as f64 / model_tex_w as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);
    let v_scale = texture
        .map(|t| {
            if model_tex_h > 0 {
                t.height as f64 / model_tex_h as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);

    let light_dir = if light_direction.length_squared() > 0.0 {
        light_direction.normalize()
    } else {
        default_light_direction()
    };
    let ambient_c = ambient.clamp(0.0, 1.0);
    let diffuse_c = diffuse.clamp(0.0, 1.0);
    let exposure_c = if exposure.is_finite() {
        exposure.clamp(0.0, 4.0)
    } else {
        1.0
    };
    let spec_str_c = specular_strength.clamp(0.0, 1.0);
    let roughness_c = roughness.clamp(0.0, 1.0);
    let ss_str_c = self_shadow_strength.clamp(0.0, 1.0);
    let ss_bias_c = self_shadow_bias.clamp(0.0, 1.0);
    let ss_slope_c = self_shadow_slope_bias.clamp(0.0, 1.0);
    let ss_radius_c = self_shadow_pcf_radius.clamp(0, 4);
    let enable_ss = self_shadow_map.is_some() && ss_str_c > 0.0 && diffuse_c > 0.0;

    let luts = color_luts();
    let s2l = &luts.srgb_to_linear;
    let l2s = &luts.linear_to_srgb;
    let lin_max = (LINEAR_TO_SRGB_TABLE_SIZE - 1) as f64;

    let sun_lin = DVec3::new(
        s2l[sun_color.0[0] as usize] as f64,
        s2l[sun_color.0[1] as usize] as f64,
        s2l[sun_color.0[2] as usize] as f64,
    );
    let sky_lin = DVec3::new(
        s2l[sky_color.0[0] as usize] as f64,
        s2l[sky_color.0[1] as usize] as f64,
        s2l[sky_color.0[2] as usize] as f64,
    );
    let ground_lin = DVec3::new(
        s2l[ground_bounce_color.0[0] as usize] as f64,
        s2l[ground_bounce_color.0[1] as usize] as f64,
        s2l[ground_bounce_color.0[2] as usize] as f64,
    );
    let untex_lin = DVec3::new(
        s2l[untextured_base_color.0[0] as usize] as f64,
        s2l[untextured_base_color.0[1] as usize] as f64,
        s2l[untextured_base_color.0[2] as usize] as f64,
    );
    let untex_a8 = untextured_base_color.0[3];

    let rot = DMat4::from_rotation_x(pitch) * DMat4::from_rotation_y(yaw);
    let center_x = width as f64 * 0.5;
    let center_y = height as f64 * 0.5;
    let base_scale = ((width.min(height) as f64) / extent) * fill_ratio;
    let scale = base_scale * zoom;
    let camera_distance = extent * 2.4;
    let near_plane = (camera_distance * 0.01).max(1e-3);

    let intersect_near = |a: ClipVert, b: ClipVert| -> ClipVert {
        let denom = b.z - a.z;
        let t = if denom.abs() <= 1e-9 {
            0.0
        } else {
            ((near_plane - a.z) / denom).clamp(0.0, 1.0)
        };
        ClipVert {
            x: a.x + (b.x - a.x) * t,
            y: a.y + (b.y - a.y) * t,
            z: near_plane,
            u: a.u + (b.u - a.u) * t,
            v: a.v + (b.v - a.v) * t,
            su: a.su + (b.su - a.su) * t,
            sv: a.sv + (b.sv - a.sv) * t,
            sd: a.sd + (b.sd - a.sd) * t,
        }
    };

    for tri in &mesh.triangles {
        let n = rot.transform_vector3(tri.normal);
        let p0w = rot.transform_vector3(tri.p0 + model_offset);
        let p1w = rot.transform_vector3(tri.p1 + model_offset);
        let p2w = rot.transform_vector3(tri.p2 + model_offset);

        let centroid = (p0w + p1w + p2w) / 3.0;
        let view_vec = DVec3::new(-centroid.x, -centroid.y, -(centroid.z + camera_distance));
        if n.dot(view_vec) < 0.0 {
            continue;
        }

        let n_len = n.length();
        let (tri_amb, tri_sun, tri_spec, tri_use_ss, tri_bias) = if n_len <= 0.0 {
            (
                DVec3::splat(ambient_c),
                DVec3::ZERO,
                DVec3::ZERO,
                false,
                0.0,
            )
        } else {
            let nv = n / n_len;
            let lv_raw = if light_follows_camera {
                light_dir
            } else {
                rot.transform_vector3(light_dir)
            };
            let lv = if lv_raw.length_squared() > 0.0 {
                lv_raw.normalize()
            } else {
                lv_raw
            };
            let ndotl = nv.dot(lv).max(0.0);
            let sun_intensity = diffuse_c * ndotl;

            let up_dot = if light_follows_camera {
                nv.y
            } else {
                tri.normal.y
            };
            let hemi = ((up_dot * 0.5) + 0.5).clamp(0.0, 1.0);
            let amb = (ground_lin * (1.0 - hemi) + sky_lin * hemi) * ambient_c;
            let sun_term = sun_lin * sun_intensity;

            let use_ss = enable_ss && sun_intensity > 0.0;
            let bias = if use_ss {
                ss_bias_c + ss_slope_c * (1.0 - ndotl)
            } else {
                0.0
            };

            let mut spec = DVec3::ZERO;
            if spec_str_c > 0.0 && sun_intensity > 0.0 {
                let v = view_vec.normalize_or_zero();
                let h_vec = (lv + v).normalize_or_zero();
                let ndoth = nv.dot(h_vec).max(0.0);
                let ndotv = nv.dot(v).max(0.0);
                let smooth = 1.0 - roughness_c;
                let shininess = 8.0 + (smooth * smooth) * 120.0;
                let spec_pow = ndoth.powf(shininess);
                let one_minus = 1.0 - ndotv;
                let fresnel = 0.04 + 0.96 * one_minus.powi(5);
                let spec_intensity = spec_str_c * spec_pow * fresnel * sun_intensity;
                spec = sun_lin * spec_intensity;
            }
            (amb, sun_term, spec, use_ss, bias)
        };

        let make_vert = |pw: DVec3, uv: DVec2| -> ClipVert {
            let (su, sv, sd) = if let Some(smap) = self_shadow_map.filter(|_| enable_ss) {
                (pw.dot(smap.right), pw.dot(smap.up), pw.dot(smap.light_dir))
            } else {
                (0.0, 0.0, 0.0)
            };
            ClipVert {
                x: pw.x,
                y: pw.y,
                z: pw.z + camera_distance,
                u: uv.x * u_scale,
                v: uv.y * v_scale,
                su,
                sv,
                sd,
            }
        };

        let v0 = make_vert(p0w, tri.uv0);
        let v1 = make_vert(p1w, tri.uv1);
        let v2 = make_vert(p2w, tri.uv2);

        let in0 = v0.z > near_plane;
        let in1 = v1.z > near_plane;
        let in2 = v2.z > near_plane;
        let inside_count = (in0 as u8) + (in1 as u8) + (in2 as u8);
        if inside_count == 0 {
            continue;
        }

        let mut clipped = [None, None];
        match inside_count {
            3 => clipped[0] = Some((v0, v1, v2)),
            1 => {
                if in0 {
                    clipped[0] = Some((v0, intersect_near(v0, v1), intersect_near(v0, v2)));
                } else if in1 {
                    clipped[0] = Some((v1, intersect_near(v1, v2), intersect_near(v1, v0)));
                } else {
                    clipped[0] = Some((v2, intersect_near(v2, v0), intersect_near(v2, v1)));
                }
            }
            2 => {
                if !in0 {
                    let p10 = intersect_near(v1, v0);
                    let p20 = intersect_near(v2, v0);
                    clipped[0] = Some((v1, v2, p20));
                    clipped[1] = Some((v1, p20, p10));
                } else if !in1 {
                    let p01 = intersect_near(v0, v1);
                    let p21 = intersect_near(v2, v1);
                    clipped[0] = Some((v2, v0, p01));
                    clipped[1] = Some((v2, p01, p21));
                } else {
                    let p02 = intersect_near(v0, v2);
                    let p12 = intersect_near(v1, v2);
                    clipped[0] = Some((v0, v1, p12));
                    clipped[1] = Some((v0, p12, p02));
                }
            }
            _ => {}
        }

        for (va, vb, vc) in clipped.into_iter().flatten() {
            if va.z <= 0.0 || vb.z <= 0.0 || vc.z <= 0.0 {
                continue;
            }
            let inv_z0 = 1.0 / va.z;
            let inv_z1 = 1.0 / vb.z;
            let inv_z2 = 1.0 / vc.z;

            let s0 = camera_distance * inv_z0;
            let s1 = camera_distance * inv_z1;
            let s2 = camera_distance * inv_z2;

            let x0 = center_x + va.x * s0 * scale;
            let y0 = center_y - va.y * s0 * scale;
            let x1 = center_x + vb.x * s1 * scale;
            let y1 = center_y - vb.y * s1 * scale;
            let x2 = center_x + vc.x * s2 * scale;
            let y2 = center_y - vc.y * s2 * scale;

            let area = edge_fn(x0, y0, x1, y1, x2, y2);
            if area == 0.0 {
                continue;
            }
            let sign = if area > 0.0 { 1.0 } else { -1.0 };
            let abs_inv_area = sign / area;

            let x_min = x0.min(x1.min(x2));
            let x_max = x0.max(x1.max(x2));
            let y_min = y0.min(y1.min(y2));
            let y_max = y0.max(y1.max(y2));
            if x_max < 0.0 || x_min >= width as f64 || y_max < 0.0 || y_min >= height as f64 {
                continue;
            }
            let x_start = (x_min.floor() as isize).clamp(0, width as isize - 1) as usize;
            let x_end = (x_max.ceil() as isize).clamp(0, width as isize - 1) as usize;
            let y_start = (y_min.floor() as isize).clamp(0, height as isize - 1) as usize;
            let y_end = (y_max.ceil() as isize).clamp(0, height as isize - 1) as usize;

            let u0z = va.u * inv_z0;
            let v0z = va.v * inv_z0;
            let u1z = vb.u * inv_z1;
            let v1z = vb.v * inv_z1;
            let u2z = vc.u * inv_z2;
            let v2z = vc.v * inv_z2;

            let su0z = va.su * inv_z0;
            let sv0z = va.sv * inv_z0;
            let sd0z = va.sd * inv_z0;
            let su1z = vb.su * inv_z1;
            let sv1z = vb.sv * inv_z1;
            let sd1z = vb.sd * inv_z1;
            let su2z = vc.su * inv_z2;
            let sv2z = vc.sv * inv_z2;
            let sd2z = vc.sd * inv_z2;

            let px0 = x_start as f64 + 0.5;
            let py0 = y_start as f64 + 0.5;
            let mut w0_row = edge_fn(x1, y1, x2, y2, px0, py0) * sign;
            let mut w1_row = edge_fn(x2, y2, x0, y0, px0, py0) * sign;
            let mut w2_row = edge_fn(x0, y0, x1, y1, px0, py0) * sign;
            let dw0_dx = (y2 - y1) * sign;
            let dw1_dx = (y0 - y2) * sign;
            let dw2_dx = (y1 - y0) * sign;
            let dw0_dy = (x1 - x2) * sign;
            let dw1_dy = (x2 - x0) * sign;
            let dw2_dy = (x0 - x1) * sign;

            let tex_ref = if has_texture { texture } else { None };
            let (tex_w_usize, tex_max_u, tex_max_v) = if let Some(tex) = tex_ref {
                (
                    tex.width as usize,
                    tex.width as isize - 1,
                    tex.height as isize - 1,
                )
            } else {
                (0, 0, 0)
            };
            let full_light_col = tri_amb + tri_sun;
            let full_spec_col = tri_spec;

            for y in y_start..=y_end {
                let row = y * width;
                let mut w0 = w0_row;
                let mut w1 = w1_row;
                let mut w2 = w2_row;
                for x in x_start..=x_end {
                    if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                        let a = w0 * abs_inv_area;
                        let b = w1 * abs_inv_area;
                        let c = w2 * abs_inv_area;
                        let inv_z = a * inv_z0 + b * inv_z1 + c * inv_z2;
                        if inv_z > 0.0 {
                            let idx = row + x;
                            let inv_z_f32 = inv_z as f32;
                            if inv_z_f32 > depth_buffer[idx] {
                                let z = 1.0 / inv_z;
                                let mut skip_pixel = false;
                                let (base_lin, a_out) = if let Some(tex) = tex_ref {
                                    let u = (a * u0z + b * u1z + c * u2z) * z;
                                    let v = (a * v0z + b * v1z + c * v2z) * z;
                                    let tu = (u.floor() as isize).clamp(0, tex_max_u) as usize;
                                    let tv = (v.floor() as isize).clamp(0, tex_max_v) as usize;
                                    let ti = (tv * tex_w_usize + tu) * 4;
                                    let ta = tex.rgba[ti + 3];
                                    if ta == 0 {
                                        skip_pixel = true;
                                        (DVec3::ZERO, 0)
                                    } else {
                                        (
                                            DVec3::new(
                                                s2l[tex.rgba[ti] as usize] as f64,
                                                s2l[tex.rgba[ti + 1] as usize] as f64,
                                                s2l[tex.rgba[ti + 2] as usize] as f64,
                                            ),
                                            ta,
                                        )
                                    }
                                } else {
                                    (untex_lin, untex_a8)
                                };

                                if !skip_pixel {
                                    let (light_col, spec_col) = if tri_use_ss {
                                        if let Some(smap) = self_shadow_map {
                                            let su = (a * su0z + b * su1z + c * su2z) * z;
                                            let sv = (a * sv0z + b * sv1z + c * sv2z) * z;
                                            let sd = (a * sd0z + b * sd1z + c * sd2z) * z;
                                            let shadow = compute_self_shadow_factor(
                                                smap,
                                                su,
                                                sv,
                                                sd,
                                                ss_radius_c,
                                                tri_bias,
                                                ss_str_c,
                                            );
                                            (tri_amb + tri_sun * shadow, tri_spec * shadow)
                                        } else {
                                            (full_light_col, full_spec_col)
                                        }
                                    } else {
                                        (full_light_col, full_spec_col)
                                    };

                                    let r_lin =
                                        (base_lin.x * light_col.x + spec_col.x) * exposure_c;
                                    let g_lin =
                                        (base_lin.y * light_col.y + spec_col.y) * exposure_c;
                                    let b_lin =
                                        (base_lin.z * light_col.z + spec_col.z) * exposure_c;

                                    let r_map = if tone_map {
                                        r_lin / (1.0 + r_lin)
                                    } else {
                                        r_lin
                                    };
                                    let g_map = if tone_map {
                                        g_lin / (1.0 + g_lin)
                                    } else {
                                        g_lin
                                    };
                                    let b_map = if tone_map {
                                        b_lin / (1.0 + b_lin)
                                    } else {
                                        b_lin
                                    };

                                    let r_out =
                                        l2s[(r_map.clamp(0.0, 1.0) * lin_max).round() as usize];
                                    let g_out =
                                        l2s[(g_map.clamp(0.0, 1.0) * lin_max).round() as usize];
                                    let b_out =
                                        l2s[(b_map.clamp(0.0, 1.0) * lin_max).round() as usize];

                                    depth_buffer[idx] = inv_z_f32;
                                    let bi = idx * 4;
                                    if a_out == 0 {
                                        color_buffer[bi] = 0;
                                        color_buffer[bi + 1] = 0;
                                        color_buffer[bi + 2] = 0;
                                        color_buffer[bi + 3] = 0;
                                    } else {
                                        color_buffer[bi] = r_out;
                                        color_buffer[bi + 1] = g_out;
                                        color_buffer[bi + 2] = b_out;
                                        color_buffer[bi + 3] = a_out;
                                    }
                                }
                            }
                        }
                    }
                    w0 += dw0_dx;
                    w1 += dw1_dx;
                    w2 += dw2_dx;
                }
                w0_row += dw0_dy;
                w1_row += dw1_dy;
                w2_row += dw2_dy;
            }
        }
    }
}

fn build_ground_mesh(ground_y: f64, half_size: f64, double_sided: bool) -> BedrockMesh {
    let p0 = DVec3::new(-half_size, ground_y, -half_size);
    let p1 = DVec3::new(half_size, ground_y, -half_size);
    let p2 = DVec3::new(half_size, ground_y, half_size);
    let p3 = DVec3::new(-half_size, ground_y, half_size);
    let mut triangles = vec![
        BedrockMeshTriangle {
            p0,
            p1,
            p2,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::Y,
        },
        BedrockMeshTriangle {
            p0,
            p1: p2,
            p2: p3,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::Y,
        },
    ];
    if double_sided {
        triangles.push(BedrockMeshTriangle {
            p0,
            p1: p2,
            p2: p1,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::NEG_Y,
        });
        triangles.push(BedrockMeshTriangle {
            p0,
            p1: p3,
            p2,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::NEG_Y,
        });
    }
    BedrockMesh {
        triangles,
        bounds_min: DVec3::new(-half_size, ground_y, -half_size),
        bounds_max: DVec3::new(half_size, ground_y, half_size),
    }
}

#[allow(clippy::too_many_arguments)]
fn rasterize_planar_shadow_mask(
    mesh: &BedrockMesh,
    mask: &mut [u8],
    depth_buffer: &[f32],
    width: usize,
    height: usize,
    extent: f64,
    fill_ratio: f64,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    light_direction: DVec3,
    light_follows_camera: bool,
    ground_y: f64,
    model_offset: DVec3,
    texture: Option<TextureView<'_>>,
    model_tex_w: u32,
    model_tex_h: u32,
    alpha_cutoff: u8,
) {
    if mesh.triangles.is_empty() || width == 0 || height == 0 {
        return;
    }
    if extent <= 0.0 {
        return;
    }

    let rot = DMat4::from_rotation_x(pitch) * DMat4::from_rotation_y(yaw);
    let light_dir = if light_direction.length_squared() > 0.0 {
        light_direction.normalize()
    } else {
        default_light_direction()
    };
    let light_dir_model = if light_follows_camera {
        rot.transpose().transform_vector3(light_dir).normalize()
    } else {
        light_dir
    };
    let shadow_dir = -light_dir_model;
    if shadow_dir.y.abs() <= SHADOW_DIRECTION_EPSILON {
        return;
    }

    let center_x = width as f64 * 0.5;
    let center_y = height as f64 * 0.5;
    let scale = ((width.min(height) as f64) / extent) * fill_ratio * zoom;
    let camera_distance = extent * 2.4;

    let alpha_test = texture.is_some() && model_tex_w > 0 && model_tex_h > 0;
    let tex_u_scale = texture
        .map(|t| {
            if model_tex_w > 0 {
                t.width as f64 / model_tex_w as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);
    let tex_v_scale = texture
        .map(|t| {
            if model_tex_h > 0 {
                t.height as f64 / model_tex_h as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);

    let project = |p: DVec3| -> DVec3 {
        let shifted = p + model_offset;
        let t = (ground_y - shifted.y) / shadow_dir.y;
        DVec3::new(
            shifted.x + shadow_dir.x * t,
            shifted.y + shadow_dir.y * t,
            shifted.z + shadow_dir.z * t,
        )
    };

    for tri in &mesh.triangles {
        let a = rot.transform_vector3(project(tri.p0));
        let b = rot.transform_vector3(project(tri.p1));
        let c = rot.transform_vector3(project(tri.p2));

        let za = a.z + camera_distance;
        let zb = b.z + camera_distance;
        let zc = c.z + camera_distance;
        if za <= 0.0 || zb <= 0.0 || zc <= 0.0 {
            continue;
        }
        let sa = camera_distance / za;
        let sb = camera_distance / zb;
        let sc = camera_distance / zc;

        let x0 = center_x + a.x * sa * scale;
        let y0 = center_y - a.y * sa * scale;
        let x1 = center_x + b.x * sb * scale;
        let y1 = center_y - b.y * sb * scale;
        let x2 = center_x + c.x * sc * scale;
        let y2 = center_y - c.y * sc * scale;

        let area = edge_fn(x0, y0, x1, y1, x2, y2);
        if area == 0.0 {
            continue;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };
        let abs_inv_area = sign / area;

        let x_min = x0.min(x1.min(x2));
        let x_max = x0.max(x1.max(x2));
        let y_min = y0.min(y1.min(y2));
        let y_max = y0.max(y1.max(y2));
        if x_max < 0.0 || x_min >= width as f64 || y_max < 0.0 || y_min >= height as f64 {
            continue;
        }
        let x_start = (x_min.floor() as isize).clamp(0, width as isize - 1) as usize;
        let x_end = (x_max.ceil() as isize).clamp(0, width as isize - 1) as usize;
        let y_start = (y_min.floor() as isize).clamp(0, height as isize - 1) as usize;
        let y_end = (y_max.ceil() as isize).clamp(0, height as isize - 1) as usize;

        let tu0 = tri.uv0.x * tex_u_scale;
        let tv0 = tri.uv0.y * tex_v_scale;
        let tu1 = tri.uv1.x * tex_u_scale;
        let tv1 = tri.uv1.y * tex_v_scale;
        let tu2 = tri.uv2.x * tex_u_scale;
        let tv2 = tri.uv2.y * tex_v_scale;

        let px0 = x_start as f64 + 0.5;
        let py0 = y_start as f64 + 0.5;
        let mut w0_row = edge_fn(x1, y1, x2, y2, px0, py0) * sign;
        let mut w1_row = edge_fn(x2, y2, x0, y0, px0, py0) * sign;
        let mut w2_row = edge_fn(x0, y0, x1, y1, px0, py0) * sign;
        let dw0_dx = (y2 - y1) * sign;
        let dw1_dx = (y0 - y2) * sign;
        let dw2_dx = (y1 - y0) * sign;
        let dw0_dy = (x1 - x2) * sign;
        let dw1_dy = (x2 - x0) * sign;
        let dw2_dy = (x0 - x1) * sign;
        let alpha_min = alpha_cutoff.max(1);

        for y in y_start..=y_end {
            let row = y * width;
            let mut w0 = w0_row;
            let mut w1 = w1_row;
            let mut w2 = w2_row;
            for x in x_start..=x_end {
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let alpha = w0 * abs_inv_area;
                    let beta = w1 * abs_inv_area;
                    let gamma = w2 * abs_inv_area;
                    if alpha * za + beta * zb + gamma * zc > 0.0 {
                        let idx = row + x;
                        if depth_buffer[idx] > 0.0 {
                            let mut visible = true;
                            if alpha_test {
                                let tex = texture.unwrap();
                                let us = ((alpha * tu0 + beta * tu1 + gamma * tu2).floor() as isize)
                                    .clamp(0, tex.width as isize - 1)
                                    as usize;
                                let vs = ((alpha * tv0 + beta * tv1 + gamma * tv2).floor() as isize)
                                    .clamp(0, tex.height as isize - 1)
                                    as usize;
                                if tex.rgba[(vs * tex.width as usize + us) * 4 + 3] < alpha_min {
                                    visible = false;
                                }
                            }
                            if visible {
                                mask[idx] = 255;
                            }
                        }
                    }
                }
                w0 += dw0_dx;
                w1 += dw1_dx;
                w2 += dw2_dx;
            }
            w0_row += dw0_dy;
            w1_row += dw1_dy;
            w2_row += dw2_dy;
        }
    }
}

fn rasterize_contact_shadow_mask(
    depth_buffer: &[f32],
    mask: &mut [u8],
    width: usize,
    height: usize,
    depth_epsilon: f64,
) {
    let eps = if depth_epsilon.is_finite() {
        depth_epsilon.clamp(0.0, 0.25)
    } else {
        0.01
    };
    mask.fill(0);
    if eps <= 0.0 || width == 0 || height == 0 {
        return;
    }
    let rel_factor = 1.0 / (1.0 - eps) - 1.0;
    let max_inv_z = depth_buffer.iter().copied().fold(0.0f32, f32::max) as f64;
    if max_inv_z <= 0.0 || rel_factor <= 0.0 {
        return;
    }
    let min_dim = width.min(height);
    let min_delta_scale = if min_dim == 0 {
        0.25
    } else {
        (1.0 / (rel_factor * min_dim as f64)).max(0.25)
    };
    let min_delta = max_inv_z * rel_factor * min_delta_scale;

    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let idx = row + x;
            let inv_z = depth_buffer[idx] as f64;
            if inv_z <= 0.0 {
                continue;
            }
            let threshold = inv_z + (inv_z * rel_factor).max(min_delta);
            let mut occluded = false;
            'outer: for oy in -1isize..=1 {
                let ny = y as isize + oy;
                if ny < 0 || ny >= height as isize {
                    continue;
                }
                let n_row = (ny as usize) * width;
                for ox in -1isize..=1 {
                    if ox == 0 && oy == 0 {
                        continue;
                    }
                    let nx = x as isize + ox;
                    if nx < 0 || nx >= width as isize {
                        continue;
                    }
                    if (depth_buffer[n_row + nx as usize] as f64) > threshold {
                        occluded = true;
                        break 'outer;
                    }
                }
            }
            if occluded {
                mask[idx] = 255;
            }
        }
    }
}

fn blur_mask(mask: &mut [u8], scratch: &mut [u8], width: usize, height: usize, radius: usize) {
    if radius == 0 || width == 0 || height == 0 {
        return;
    }
    let r = radius as isize;
    let window = (radius * 2 + 1) as u32;

    for y in 0..height {
        let row = y * width;
        let mut sum = 0u32;
        for i in -r..=r {
            let x = i.clamp(0, width as isize - 1) as usize;
            sum += mask[row + x] as u32;
        }
        for x in 0..width {
            scratch[row + x] = (sum / window) as u8;
            let rx = (x as isize - r).clamp(0, width as isize - 1) as usize;
            let ax = (x as isize + r + 1).clamp(0, width as isize - 1) as usize;
            sum = sum + mask[row + ax] as u32 - mask[row + rx] as u32;
        }
    }

    for x in 0..width {
        let mut sum = 0u32;
        for i in -r..=r {
            let y = i.clamp(0, height as isize - 1) as usize;
            sum += scratch[y * width + x] as u32;
        }
        for y in 0..height {
            mask[y * width + x] = (sum / window) as u8;
            let ry = (y as isize - r).clamp(0, height as isize - 1) as usize;
            let ay = (y as isize + r + 1).clamp(0, height as isize - 1) as usize;
            sum = sum + scratch[ay * width + x] as u32 - scratch[ry * width + x] as u32;
        }
    }
}

fn apply_shadow_mask(color_buffer: &mut [u8], depth_buffer: &[f32], mask: &[u8], strength: f64) {
    let s = strength.clamp(0.0, 1.0);
    if s <= 0.0 {
        return;
    }
    for (i, &a) in mask.iter().enumerate() {
        if a == 0 || depth_buffer[i] <= 0.0 {
            continue;
        }
        let factor = 1.0 - s * (a as f64 / 255.0);
        let bi = i * 4;
        color_buffer[bi] = (color_buffer[bi] as f64 * factor).round().clamp(0.0, 255.0) as u8;
        color_buffer[bi + 1] = (color_buffer[bi + 1] as f64 * factor)
            .round()
            .clamp(0.0, 255.0) as u8;
        color_buffer[bi + 2] = (color_buffer[bi + 2] as f64 * factor)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
}

fn apply_shadow_mask_to_alpha(
    color_buffer: &mut [u8],
    depth_buffer: &[f32],
    mask: &[u8],
    strength: f64,
) {
    let s = strength.clamp(0.0, 1.0);
    let strength8 = (s * 255.0).round().clamp(0.0, 255.0) as u32;
    if strength8 == 0 {
        return;
    }
    for (i, &a) in mask.iter().enumerate() {
        if a == 0 || depth_buffer[i] <= 0.0 {
            continue;
        }
        let shadow_alpha = ((a as u32 * strength8 + 127) / 255) as u8;
        if shadow_alpha == 0 {
            continue;
        }
        let bi = i * 4;
        if shadow_alpha <= color_buffer[bi + 3] {
            continue;
        }
        color_buffer[bi] = 0;
        color_buffer[bi + 1] = 0;
        color_buffer[bi + 2] = 0;
        color_buffer[bi + 3] = shadow_alpha;
    }
}

fn apply_ground_distance_fade(
    color_buffer: &mut [u8],
    depth_buffer: &[f32],
    width: usize,
    height: usize,
    camera_distance: f64,
    ground_half_size: f64,
) {
    if width == 0 || height == 0 || camera_distance <= 0.0 || ground_half_size <= 0.0 {
        return;
    }
    let start = camera_distance + ground_half_size * 0.85;
    let end = camera_distance + ground_half_size * 1.45;
    if end <= start {
        return;
    }
    let inv_start = 1.0 / start;
    let inv_end = 1.0 / end;
    let inv_range = 1.0 / (inv_start - inv_end);

    for (i, &inv_z_f32) in depth_buffer.iter().enumerate() {
        let inv_z = inv_z_f32 as f64;
        if inv_z <= 0.0 {
            continue;
        }
        let fade_t = smoothstep_f64(0.0, 1.0, (inv_start - inv_z) * inv_range);
        if fade_t <= 0.0 {
            continue;
        }
        let fade_float = 255.0 * (1.0 - fade_t);
        let mut fade_alpha = fade_float.floor() as i32;
        let frac = ((fade_float - fade_alpha as f64) * 256.0)
            .floor()
            .clamp(0.0, 255.0) as u32;
        let dither = ((i as u32).wrapping_mul(1103515245).wrapping_add(12345) >> 16) & 0xFF;
        if frac > dither {
            fade_alpha += 1;
        }
        let fade_alpha = fade_alpha.clamp(0, 255) as u8;
        if fade_alpha >= 255 {
            continue;
        }
        let bi = i * 4;
        let a = color_buffer[bi + 3];
        if a == 0 || a <= fade_alpha {
            continue;
        }
        if fade_alpha == 0 {
            color_buffer[bi..bi + 4].fill(0);
            continue;
        }
        // `color_buffer` 存储直通（Straight）RGBA8：淡出仅衰减 Alpha，保持直通 RGB 不被重复预乘。
        color_buffer[bi + 3] = fade_alpha;
    }
}

fn composite_opaque_background(rgba: &mut [u8], background: Rgba8) {
    let bg_r = background.0[0] as u32;
    let bg_g = background.0[1] as u32;
    let bg_b = background.0[2] as u32;
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 255 {
            continue;
        }
        if a == 0 {
            px[0] = bg_r as u8;
            px[1] = bg_g as u8;
            px[2] = bg_b as u8;
            px[3] = 255;
            continue;
        }
        // 直通（Straight）前景覆叠到不透明背景：out = fg * a + bg * (1 - a)
        let inv_a = 255 - a;
        px[0] = ((px[0] as u32 * a + bg_r * inv_a + 127) / 255) as u8;
        px[1] = ((px[1] as u32 * a + bg_g * inv_a + 127) / 255) as u8;
        px[2] = ((px[2] as u32 * a + bg_b * inv_a + 127) / 255) as u8;
        px[3] = 255;
    }
}

// ============================================================================
// 5. 体积云光线步进天空盒（完整 1:1 移植 `shaders/bake_clouds.frag` + `rayon` 并行）
// ============================================================================

/// 体积云渲染 Uniform 参数（1:1 对应 `shaders/bake_clouds.frag` 全部 uniform）。
#[derive(Debug, Clone, Copy)]
pub struct VolumetricCloudParams {
    pub width: u32,
    pub height: u32,
    pub time_hours: f32,
    pub seed: f32,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub camera_zoom: f32,
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub zenith_color: Vec3,
    pub horizon_color: Vec3,
    pub cloud_color: Vec3,
    pub cloud_height: f32,
    pub tile_world_size: f32,
    pub block_texel_size: f32,
    pub cloud_opacity: f32,
    pub shadow_strength: f32,
}

/// 独立渲染纯体积云天空盒 RGBA8 帧（`rayon` 行级多核并行）。
pub fn render_volumetric_skybox_parallel(
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
) -> RenderedFrame {
    let mut rgba = vec![0u8; (params.width as usize) * (params.height as usize) * 4];
    composite_volumetric_skybox_parallel(&mut rgba, params, cloud_noise);
    RenderedFrame {
        width: params.width,
        height: params.height,
        rgba,
    }
}

/// 并行评估体积云光线步进天空盒并与前景模型 RGBA8 缓冲合成（跳过前景完全不透明像素，极大提速！）。
pub fn composite_volumetric_skybox_parallel(
    rgba: &mut [u8],
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
) {
    let width = params.width as usize;
    let height = params.height as usize;
    if width == 0 || height == 0 {
        return;
    }

    let row_bytes = width * 4;
    let process_row = |(y, row): (usize, &mut [u8])| {
        let py = y as f32 + 0.5;
        for x in 0..width {
            let bi = x * 4;
            let fg_a = row[bi + 3];
            if fg_a == 255 {
                continue;
            }
            let sky_col = eval_bake_clouds_pixel(x as f32 + 0.5, py, params, cloud_noise);
            let bg_r = (sky_col.x.clamp(0.0, 1.0) * 255.0).round() as u32;
            let bg_g = (sky_col.y.clamp(0.0, 1.0) * 255.0).round() as u32;
            let bg_b = (sky_col.z.clamp(0.0, 1.0) * 255.0).round() as u32;

            if fg_a == 0 {
                row[bi] = bg_r as u8;
                row[bi + 1] = bg_g as u8;
                row[bi + 2] = bg_b as u8;
                row[bi + 3] = 255;
            } else {
                // 直通（Straight）前景覆叠到天空盒：out = fg * a + bg * (1 - a)
                let a = fg_a as u32;
                let inv_a = 255 - a;
                row[bi] = ((row[bi] as u32 * a + bg_r * inv_a + 127) / 255) as u8;
                row[bi + 1] = ((row[bi + 1] as u32 * a + bg_g * inv_a + 127) / 255) as u8;
                row[bi + 2] = ((row[bi + 2] as u32 * a + bg_b * inv_a + 127) / 255) as u8;
                row[bi + 3] = 255;
            }
        }
    };
    #[cfg(not(target_family = "wasm"))]
    rgba.par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(process_row);
    #[cfg(target_family = "wasm")]
    rgba.chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(process_row);
}

#[inline]
fn rotate_y_f32(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(c * v.x + s * v.z, v.y, -s * v.x + c * v.z)
}

#[inline]
fn rotate_x_f32(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(v.x, c * v.y - s * v.z, s * v.y + c * v.z)
}

#[inline]
fn fract_f32(x: f32) -> f32 {
    x - x.floor()
}

#[inline]
fn fract_vec3(v: Vec3) -> Vec3 {
    Vec3::new(fract_f32(v.x), fract_f32(v.y), fract_f32(v.z))
}

#[inline]
fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash11(n: f32) -> f32 {
    fract_f32(n.sin() * 43758.5453)
}

#[inline]
fn hash12(p: Vec2) -> f32 {
    let mut p3 = fract_vec3(Vec3::new(p.x, p.y, p.x) * 0.1031);
    p3 += Vec3::splat(p3.dot(Vec3::new(p3.y, p3.z, p3.x) + Vec3::splat(33.33)));
    fract_f32((p3.x + p3.y) * p3.z)
}

#[inline]
fn hash13(p3: Vec3) -> f32 {
    let mut p3 = fract_vec3(p3 * 0.1031);
    p3 += Vec3::splat(p3.dot(Vec3::new(p3.y, p3.z, p3.x) + Vec3::splat(33.33)));
    fract_f32((p3.x + p3.y) * p3.z)
}

#[inline]
fn noise2(x: Vec2, cloud_noise: Option<&CloudNoiseTexture>) -> f32 {
    if let Some(tex) = cloud_noise {
        // 使用加载的 `assets/clouds.png` 作为平铺天气/云噪声贴图
        return tex.sample_bilinear(x.x * 0.125, x.y * 0.125);
    }
    let i = x.floor();
    let mut f = x - i;
    f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let a = hash12(i);
    let b = hash12(i + Vec2::new(1.0, 0.0));
    let c = hash12(i + Vec2::new(0.0, 1.0));
    let d = hash12(i + Vec2::new(1.0, 1.0));
    let u = a + (b - a) * f.x;
    let v = c + (d - c) * f.x;
    u + (v - u) * f.y
}

#[inline]
fn noise3(x: Vec3) -> f32 {
    let i = x.floor();
    let mut f = x - i;
    f = f * f * (Vec3::splat(3.0) - 2.0 * f);

    let n000 = hash13(i + Vec3::new(0.0, 0.0, 0.0));
    let n100 = hash13(i + Vec3::new(1.0, 0.0, 0.0));
    let n010 = hash13(i + Vec3::new(0.0, 1.0, 0.0));
    let n110 = hash13(i + Vec3::new(1.0, 1.0, 0.0));
    let n001 = hash13(i + Vec3::new(0.0, 0.0, 1.0));
    let n101 = hash13(i + Vec3::new(1.0, 0.0, 1.0));
    let n011 = hash13(i + Vec3::new(0.0, 1.0, 1.0));
    let n111 = hash13(i + Vec3::new(1.0, 1.0, 1.0));

    let n00 = n000 + (n100 - n000) * f.x;
    let n10 = n010 + (n110 - n010) * f.x;
    let n01 = n001 + (n101 - n001) * f.x;
    let n11 = n011 + (n111 - n011) * f.x;

    let n0 = n00 + (n10 - n00) * f.y;
    let n1 = n01 + (n11 - n01) * f.y;
    n0 + (n1 - n0) * f.z
}

#[inline]
fn fbm3(mut p: Vec3) -> f32 {
    // GLSL 列主序 mat3(0.00, 0.80, 0.60, -0.80, 0.36, -0.48, -0.60, -0.48, 0.64)
    let mul_m = |v: Vec3| -> Vec3 {
        Vec3::new(
            0.00 * v.x - 0.80 * v.y - 0.60 * v.z,
            0.80 * v.x + 0.36 * v.y - 0.48 * v.z,
            0.60 * v.x - 0.48 * v.y + 0.64 * v.z,
        )
    };
    let mut f = 0.0;
    f += 0.5000 * noise3(p);
    p = mul_m(p) * 2.02;
    f += 0.2500 * noise3(p);
    p = mul_m(p) * 2.03;
    f += 0.1250 * noise3(p);
    f
}

#[inline]
fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = (1.0 + g2 - 2.0 * g * cos_theta).max(1e-4);
    (1.0 - g2) / denom.powf(1.5)
}

#[inline]
fn numerical_mie_fit(costh: f32) -> f32 {
    const BP: [f32; 10] = [
        9.805233e-06,
        -6.500000e+01,
        -5.500000e+01,
        8.194068e-01,
        1.388198e-01,
        -8.370334e+01,
        7.810083e+00,
        2.054747e-03,
        2.600563e-02,
        -4.552125e-12,
    ];
    let p1 = costh + BP[3];
    let e0 = (BP[1] * costh + BP[2]).exp() * BP[0];
    let e1 = (BP[5] * p1 * p1).exp() * BP[4];
    let e2 = (BP[6] * costh).exp() * BP[7];
    let e3 = (BP[9] * costh).exp() * BP[8];
    e0 + e1 + e2 + e3
}

fn sample_clouds_density(
    p: Vec3,
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
    fast: bool,
) -> (f32, f32) {
    let cloud_base = params.cloud_height.max(0.0);
    let cloud_thickness = params.block_texel_size.max(12.0);
    let cloud_h = ((p.y - cloud_base) / cloud_thickness.max(1e-3)).clamp(0.0, 1.0);
    if cloud_h <= 0.0 || cloud_h >= 1.0 {
        return (0.0, cloud_h);
    }

    let world_scale = params.tile_world_size.max(1.0) / 16.0;
    let mut wp =
        p * world_scale + Vec3::new(params.seed * 0.27, params.seed * 0.19, params.seed * 0.23);

    wp.z += params.time_hours * 10.3;
    let large_weather = ((noise2(Vec2::new(-0.00005 * wp.z, -0.00005 * wp.x), cloud_noise) - 0.18)
        * 5.0)
        .clamp(0.0, 2.0);
    wp.x += params.time_hours * 8.3;
    let mut weather = large_weather
        * (noise2(Vec2::new(0.0002 * wp.z, 0.0002 * wp.x), cloud_noise) - 0.28).max(0.0)
        / 0.72;
    weather *= smoothstep_f32(0.0, 0.5, cloud_h) * smoothstep_f32(1.0, 0.5, cloud_h);
    let cloud_shape = weather.powf(0.3 + 1.5 * smoothstep_f32(0.2, 0.5, cloud_h));
    if cloud_shape <= 0.0 {
        return (0.0, cloud_h);
    }

    wp.x += params.time_hours * 12.3;
    let mut den = (cloud_shape - 0.7 * fbm3(wp * 0.01)).max(0.0);
    if den <= 0.0 {
        return (0.0, cloud_h);
    }
    if fast {
        return (large_weather * 0.2 * (5.0 * den).min(1.0), cloud_h);
    }
    wp.y += params.time_hours * 15.2;
    den = (den - 0.2 * fbm3(wp * 0.05)).max(0.0);
    (large_weather * 0.2 * (5.0 * den).min(1.0), cloud_h)
}

#[allow(clippy::too_many_arguments)]
fn eval_light_ray(
    mut p: Vec3,
    phase_fn: f32,
    dc: f32,
    mu: f32,
    sun_dir: Vec3,
    cloud_h: f32,
    cloud_thickness: f32,
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
    fast: bool,
) -> f32 {
    let nb_sample_light = if fast { 7 } else { 16 };
    let z_maxl = (cloud_thickness * 2.5).max(24.0);
    let step_l = z_maxl / nb_sample_light as f32;

    let mut light_ray_den = 0.0f32;
    p += sun_dir * step_l * hash11(p.dot(Vec3::new(12.256, 2.646, 6.356)) + params.time_hours);
    for j in 0..nb_sample_light {
        let (d, _) =
            sample_clouds_density(p + sun_dir * (j as f32 * step_l), params, cloud_noise, fast);
        light_ray_den += d;
    }

    if fast {
        let result = (0.5 * (-0.4 * step_l * light_ray_den).exp()
            + (-mu * 0.6 + 0.3).max(0.0) * (-0.02 * step_l * light_ray_den).exp())
            * phase_fn;
        return result.clamp(0.0, 1.0);
    }

    let scatter_amount = 0.008 + (1.0 - 0.008) * smoothstep_f32(0.96, 0.0, mu);
    let beers_law = (-step_l * light_ray_den).exp()
        + 0.5 * scatter_amount * (-0.1 * step_l * light_ray_den).exp()
        + scatter_amount * 0.4 * (-0.02 * step_l * light_ray_den).exp();
    let height_boost = 0.3 + 5.5 * cloud_h;
    let dens_boost = (dc * 8.5).min(1.0).powf(height_boost);
    let t_mix = (light_ray_den * 0.4).clamp(0.0, 1.0);
    let mult = (0.05 + 1.5 * dens_boost) * (1.0 - t_mix) + t_mix;
    (beers_law * phase_fn * mult).clamp(0.0, 1.0)
}

fn eval_bake_clouds_pixel(
    coord_x: f32,
    coord_y: f32,
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
) -> Vec3 {
    let res_x = params.width as f32;
    let res_y = (params.height as f32).max(1.0);
    let uv_x = coord_x / res_x;
    let uv_y = coord_y / res_y;

    let normalized_time = params.time_hours.rem_euclid(24.0);
    let pi_f = std::f32::consts::PI;
    let tau_f = std::f32::consts::TAU;
    let day_phase = ((normalized_time - 6.0) / 12.0) * pi_f;
    let sun_height = day_phase.sin().clamp(-1.0, 1.0);
    let day_blend = smoothstep_f32(-0.35, 0.15, sun_height);
    let night_blend = 1.0 - day_blend;

    let aspect = res_x / res_y;
    let px = (uv_x - 0.5) * 2.0 * aspect;
    let py = (0.5 - uv_y) * 2.0;
    let zoom = params.camera_zoom.clamp(0.8, 2.5);
    let fov = 1.1 / zoom;
    let mut ray_dir = Vec3::new(px, py, fov).normalize();
    ray_dir = rotate_x_f32(ray_dir, -params.camera_pitch);
    ray_dir = rotate_y_f32(ray_dir, -params.camera_yaw);

    let sun_dir = params.sun_dir.normalize_or_zero();
    let sky_t = (1.0 - ray_dir.y).clamp(0.0, 1.0);
    let mut sky = params.zenith_color.lerp(params.horizon_color, sky_t);

    // 星空（夜间可见，位于云层之后）
    let mut stars_strength = night_blend.clamp(0.0, 1.0).powf(1.8);
    stars_strength *= smoothstep_f32(0.02, 0.38, ray_dir.y);
    if stars_strength > 0.001 {
        let sky_uv = Vec2::new(
            ray_dir.x.atan2(ray_dir.z) / tau_f + 0.5,
            ray_dir.y.clamp(-1.0, 1.0).asin() / pi_f + 0.5,
        );
        let star_coord = sky_uv * Vec2::new(520.0, 260.0);
        let base_cell = star_coord.floor();
        let mut stars = Vec3::ZERO;
        for oy in -1..=1 {
            for ox in -1..=1 {
                let cell = base_cell + Vec2::new(ox as f32, oy as f32);
                let rnd = hash12(cell + Vec2::splat(params.seed * 0.031 + 12.34));
                if rnd > 0.985 {
                    let jitter = Vec2::new(
                        hash12(cell + Vec2::new(3.1, 5.7)),
                        hash12(cell + Vec2::new(7.3, 1.9)),
                    );
                    let star_pos = cell + jitter;
                    let d = star_coord - star_pos;
                    let dist2 = d.dot(d);
                    let size = 0.03 + (0.11 - 0.03) * hash12(cell + Vec2::new(2.2, 9.4));
                    let size2 = (size * size).max(1e-4);
                    let core = smoothstep_f32(size2, 0.0, dist2);
                    let sparkle = smoothstep_f32(0.985, 0.9995, rnd);
                    let twinkle =
                        0.75 + 0.25 * ((params.time_hours * 0.18 + rnd * 17.0) * tau_f).sin();
                    let intensity = core * sparkle * twinkle;
                    let star_col = Vec3::new(0.65, 0.72, 1.0)
                        .lerp(Vec3::ONE, hash12(cell + Vec2::new(5.9, 2.6)));
                    stars += star_col * intensity;
                }
            }
        }
        sky += stars * stars_strength * 0.95;
    }

    // 太阳与月亮
    let azimuth = (normalized_time / 24.0) * tau_f;
    let sun_disc_dir = Vec3::new(azimuth.cos(), sun_height, -azimuth.sin()).normalize();
    let moon_disc_dir =
        Vec3::new((azimuth + pi_f).cos(), -sun_height, -(azimuth + pi_f).sin()).normalize();
    let sun_dot = ray_dir.dot(sun_disc_dir).clamp(-1.0, 1.0);
    let moon_dot = ray_dir.dot(moon_disc_dir).clamp(-1.0, 1.0);

    let sun_core = smoothstep_f32(0.040f32.cos(), 1.0, sun_dot);
    let sun_glow = smoothstep_f32(0.130f32.cos(), 1.0, sun_dot).powf(2.4);
    let sun_vis = smoothstep_f32(-0.12, 0.05, sun_height) * day_blend;
    let sun_col = Vec3::new(1.0, 0.66, 0.34).lerp(params.sun_color, 0.65);
    sky += sun_col * sun_vis * (sun_glow * 0.45 + sun_core * 1.35);

    let moon_core = smoothstep_f32(0.034f32.cos(), 1.0, moon_dot);
    let moon_glow = smoothstep_f32(0.090f32.cos(), 1.0, moon_dot).powf(2.0);
    let moon_vis = smoothstep_f32(-0.10, 0.06, -sun_height) * night_blend;
    let moon_col = Vec3::new(0.55, 0.62, 0.85).lerp(params.sun_color, 0.85);
    sky += moon_col * moon_vis * (moon_glow * 0.22 + moon_core * 0.62);

    if ray_dir.y <= 0.001 {
        return sky.clamp(Vec3::ZERO, Vec3::ONE);
    }

    let cloud_base = params.cloud_height;
    let thickness = params.block_texel_size.max(6.0);
    let cloud_top = cloud_base + thickness;
    let mut t0 = cloud_base / ray_dir.y;
    let mut t1 = cloud_top / ray_dir.y;
    if t1 <= 0.0 {
        return sky.clamp(Vec3::ZERO, Vec3::ONE);
    }
    t0 = t0.max(0.0);
    t1 = t1.min(t0 + thickness * 7.0);
    if t1 <= t0 {
        return sky.clamp(Vec3::ZERO, Vec3::ONE);
    }

    let shadow_strength = params.shadow_strength.clamp(0.0, 1.0);
    let mut density_scale = 0.18 + (0.88 - 0.18) * params.cloud_opacity.clamp(0.0, 1.0);
    density_scale *= smoothstep_f32(0.05, 0.28, ray_dir.y);

    const STEPS: usize = 24;
    let dt = (t1 - t0) / STEPS as f32;
    let jitter = hash13(Vec3::new(coord_x, coord_y, params.seed)) - 0.5;
    let t_start = t0 + jitter * dt;

    let mut trans = 1.0f32;
    let mut accum = Vec3::ZERO;
    let absorption = 0.48f32;
    let scatter_scale = 1.75f32;
    let mu = ray_dir.dot(sun_dir).clamp(-1.0, 1.0);
    let phase = hg_phase(mu, 0.70);
    let phase_forward = hg_phase(mu, 0.90) * 0.18;
    let mie_phase = (numerical_mie_fit(mu) * 0.12).clamp(0.0, 1.0);
    let fast = (res_x * res_y) > 900_000.0;

    for i in 0..STEPS {
        let pos = ray_dir * (t_start + i as f32 * dt);
        let (raw_d, cloud_h) = sample_clouds_density(pos, params, cloud_noise, fast);
        let d = raw_d * density_scale;
        if d > 0.001 {
            let mut light_t = 1.0f32;
            if shadow_strength > 0.001 {
                let raw_light = eval_light_ray(
                    pos,
                    mie_phase,
                    d,
                    mu,
                    sun_dir,
                    cloud_h,
                    thickness,
                    params,
                    cloud_noise,
                    fast,
                );
                light_t = 1.0 + (raw_light - 1.0) * shadow_strength;
            }

            let ambient_tint = sky.lerp(Vec3::ONE, 0.28);
            let ambient = ambient_tint * (0.34 + 0.62 * (1.0 - sky_t));
            let sun_lit = params.sun_color * (0.62 * phase + phase_forward) * light_t;
            let lighting = (ambient + sun_lit).max(ambient_tint * 0.25 + Vec3::splat(0.04));

            let step_ext = d * dt * absorption;
            let atten = (-step_ext).exp();
            let scatter_amt = 1.0 - atten;

            let albedo = Vec3::ONE.lerp(params.cloud_color, 0.18);
            let powder = 1.0 - (-d * 2.4).exp();
            let mut col = albedo * lighting * (0.88 + 0.70 * powder);
            col += albedo * params.sun_color * (0.06 + 0.04 * powder) * (1.0 - light_t);

            accum += trans * scatter_amt * col * scatter_scale;
            trans *= atten;
            if trans < 0.012 {
                break;
            }
        }
    }

    (sky * trans + accum).clamp(Vec3::ZERO, Vec3::ONE)
}

#[inline]
fn edge_fn(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (cx - ax) * (by - ay) - (cy - ay) * (bx - ax)
}

#[inline]
fn smoothstep_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
fn pow01(v: f64, p: f64) -> f64 {
    if v <= 0.0 {
        0.0
    } else if v >= 1.0 {
        1.0
    } else {
        v.powf(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bedrock_model::{
        BedrockAnimationLibrary, BedrockGeometryModel, build_bedrock_model_mesh,
    };
    use std::path::PathBuf;

    fn assets_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    fn make_checker_skin_64x64() -> Vec<u8> {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let idx = (y * 64 + x) * 4;
                let check = ((x / 4) + (y / 4)) % 2 == 0;
                rgba[idx] = if check { 220 } else { 70 };
                rgba[idx + 1] = if check { 160 } else { 130 };
                rgba[idx + 2] = if check { 120 } else { 210 };
                rgba[idx + 3] = 255;
            }
        }
        rgba
    }

    #[test]
    fn test_realtime_zbuffer_single_and_quad_render() {
        let steve = BedrockGeometryModel::from_file(
            assets_dir().join("bedrock_models/armor_steve.json"),
            None,
        )
        .unwrap();
        let base_mesh = build_bedrock_model_mesh(steve);
        let skin = make_checker_skin_64x64();
        let tex = TextureView::new(&skin, 64, 64).unwrap();

        let single = BedrockRenderer::render_realtime(
            &base_mesh,
            Some(tex),
            None,
            &RealtimeRenderOptions {
                width: 160,
                height: 160,
                yaw: 0.45,
                pitch: 0.15,
                zoom: 1.1,
                view_mode: RenderViewMode::Single,
                ..Default::default()
            },
        )
        .unwrap();
        let painted_single = single.rgba.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(
            painted_single > 800,
            "single view should paint model pixels, got {painted_single}"
        );

        let quad = BedrockRenderer::render_realtime(
            &base_mesh,
            Some(tex),
            None,
            &RealtimeRenderOptions {
                width: 200,
                height: 200,
                view_mode: RenderViewMode::Quad,
                ..Default::default()
            },
        )
        .unwrap();
        let painted_quad = quad.rgba.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(painted_quad > 1000);
    }

    #[test]
    fn test_cycles_bake_with_volumetric_clouds_shadows_and_png_export() {
        let dir = assets_dir();
        let steve =
            BedrockGeometryModel::from_file(dir.join("bedrock_models/armor_steve.json"), None)
                .unwrap();
        let base_mesh = build_bedrock_model_mesh(steve);
        let anim_lib = BedrockAnimationLibrary::from_file(
            dir.join("bedrock_models/dfsteve_armor.animation.json"),
        )
        .unwrap();
        let anim = anim_lib
            .animations
            .get("animation.armor.shoot")
            .expect("missing animation.armor.shoot");

        let skin = make_checker_skin_64x64();
        let tex = TextureView::new(&skin, 64, 64).unwrap();
        let cloud_tex = CloudNoiseTexture::from_png_file(dir.join("clouds.png")).ok();
        assert!(cloud_tex.is_some(), "assets/clouds.png should load cleanly");

        let baked = BedrockRenderer::bake_render(
            &base_mesh,
            Some(tex),
            Some((anim, 0.5)),
            cloud_tex.as_ref(),
            &BakeRenderOptions {
                resolution: BakeResolutionPreset::Custom {
                    width: 256,
                    height: 144,
                },
                preset: BakeRendererPreset::Cycles,
                view_mode: RenderViewMode::Single,
                yaw: 0.55,
                pitch: -0.18,
                zoom: 1.0,
                time_hours: 15.5,
                brightness: 1.05,
                contrast: 1.1,
                show_sky: true,
                show_ground: true,
                transparent_background: false,
                is_dark_theme: false,
                seed: 1337,
            },
        )
        .unwrap();

        assert_eq!(baked.width, 256);
        assert_eq!(baked.height, 144);
        assert_eq!(baked.rgba.len(), 256 * 144 * 4);
        // 所有像素不透明且具有丰富的色彩变化（天空 + 体积云 + 模型 + 地面阴影）
        assert!(baked.rgba.chunks_exact(4).all(|px| px[3] == 255));
        let unique_luma: std::collections::HashSet<u8> = baked
            .rgba
            .chunks_exact(4)
            .map(|px| ((px[0] as u16 + px[1] as u16 + px[2] as u16) / 3) as u8)
            .collect();
        assert!(
            unique_luma.len() > 30,
            "baked cycles image should have rich tonal variation, got {} levels",
            unique_luma.len()
        );

        let png_bytes = baked.encode_png().unwrap();
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png_bytes.len() > 1024);

        // 验证透明背景 + 夜间烘焙 + 8192px 校验
        let night_transparent = BedrockRenderer::bake_render(
            &base_mesh,
            Some(tex),
            None,
            None,
            &BakeRenderOptions {
                resolution: BakeResolutionPreset::Custom {
                    width: 128,
                    height: 128,
                },
                preset: BakeRendererPreset::Cinematic,
                time_hours: 23.0,
                transparent_background: true,
                ..Default::default()
            },
        )
        .unwrap();
        let has_transparent = night_transparent.rgba.chunks_exact(4).any(|p| p[3] == 0);
        let has_opaque = night_transparent.rgba.chunks_exact(4).any(|p| p[3] == 255);
        assert!(has_transparent && has_opaque);

        // 校验像素保护上限：单边最大 8192px，总像素上限 16_000_000
        assert!(
            BakeResolutionPreset::Custom {
                width: 8192,
                height: 1953,
            }
            .dimensions()
            .is_ok()
        );
        assert!(
            BakeResolutionPreset::Custom {
                width: 4000,
                height: 4000,
            }
            .dimensions()
            .is_ok()
        );
        assert!(matches!(
            BakeResolutionPreset::Custom {
                width: 8192,
                height: 8192,
            }
            .dimensions(),
            Err(BedrockRenderError::TooManyPixels { .. })
        ));
        assert!(matches!(
            BakeResolutionPreset::Custom {
                width: 8193,
                height: 100,
            }
            .dimensions(),
            Err(BedrockRenderError::InvalidResolution { .. })
        ));
    }

    #[test]
    fn test_straight_alpha_compositing_no_white_halo() {
        // 1) 纯色背景覆叠：直通半透明前景 [200, 100, 50, 128] 叠在 [40, 80, 160, 255] 上
        // 若误用预乘公式会出现 fg + bg * (1 - a) = 200 + 20 = 220（泛白亮边）；
        // 正确直通公式为 (fg * 128 + bg * 127 + 127) / 255 = [120, 90, 105, 255]。
        let mut buf = vec![
            200u8, 100, 50, 128, 0, 0, 0, 128, 0, 0, 0, 0, 10, 20, 30, 255,
        ];
        composite_opaque_background(&mut buf, Rgba8::from_rgb(40, 80, 160));
        assert_eq!(&buf[0..4], &[120, 90, 105, 255]);
        // 黑色半透明阴影 [0, 0, 0, 128] 叠在 [40, 80, 160] 上 -> 约一半亮度 [20, 40, 80]
        assert_eq!(&buf[4..8], &[20, 40, 80, 255]);
        // 全透明像素 -> 纯背景色
        assert_eq!(&buf[8..12], &[40, 80, 160, 255]);
        // 全不透明像素 -> 保持前景
        assert_eq!(&buf[12..16], &[10, 20, 30, 255]);

        // 2) 体积云天空盒覆叠：先渲染纯天空盒作参考，再将 [220, 180, 140, 128] 与天空盒合成
        let cloud_params = VolumetricCloudParams {
            width: 4,
            height: 4,
            time_hours: 12.0,
            seed: 42.0,
            camera_yaw: 0.0,
            camera_pitch: 0.0,
            camera_zoom: 1.0,
            sun_dir: Vec3::new(0.0, 1.0, 0.0),
            sun_color: Vec3::ONE,
            zenith_color: Vec3::new(0.2, 0.5, 0.9),
            horizon_color: Vec3::new(0.7, 0.85, 1.0),
            cloud_color: Vec3::ONE,
            cloud_height: 60.0,
            tile_world_size: 260.0,
            block_texel_size: 24.0,
            cloud_opacity: 0.5,
            shadow_strength: 0.3,
        };
        let sky_only = render_volumetric_skybox_parallel(&cloud_params, None);
        let fg = [220u8, 180, 140, 128];
        let mut composed = vec![0u8; 4 * 4 * 4];
        for px in composed.chunks_exact_mut(4) {
            px.copy_from_slice(&fg);
        }
        composite_volumetric_skybox_parallel(&mut composed, &cloud_params, None);
        for i in 0..(4 * 4) {
            let off = i * 4;
            for c in 0..3 {
                let expected =
                    ((fg[c] as u32 * 128 + sky_only.rgba[off + c] as u32 * 127 + 127) / 255) as u8;
                assert_eq!(
                    composed[off + c],
                    expected,
                    "skybox pixel {i} channel {c} should use straight-alpha over"
                );
            }
            assert_eq!(composed[off + 3], 255);
        }
    }

    #[test]
    fn test_bake_six_view_and_transparent_ground_shadow_into_alpha() {
        let dir = assets_dir();
        let steve =
            BedrockGeometryModel::from_file(dir.join("bedrock_models/armor_steve.json"), None)
                .unwrap();
        let base_mesh = build_bedrock_model_mesh(steve);
        let skin = make_checker_skin_64x64();
        let tex = TextureView::new(&skin, 64, 64).unwrap();

        // 1) 六视图 2x3 烘焙（直接返回 RGBA8）
        let (w, h, six_rgba) = BedrockRenderer::bake_render_rgba(
            &base_mesh,
            Some(tex),
            None,
            None,
            &BakeRenderOptions {
                resolution: BakeResolutionPreset::Custom {
                    width: 240,
                    height: 360,
                },
                preset: BakeRendererPreset::Normal,
                view_mode: RenderViewMode::SixView,
                show_sky: false,
                show_ground: false,
                transparent_background: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!((w, h), (240, 360));
        assert_eq!(six_rgba.len(), 240 * 360 * 4);
        // 验证 2x3 的全部 6 个子格都有渲染像素
        for row in 0..3u32 {
            for col in 0..2u32 {
                let mut opaque_in_cell = 0usize;
                for y in (row * 120)..((row + 1) * 120) {
                    for x in (col * 120)..((col + 1) * 120) {
                        if six_rgba[((y * w + x) * 4 + 3) as usize] > 0 {
                            opaque_in_cell += 1;
                        }
                    }
                }
                assert!(
                    opaque_in_cell > 100,
                    "SixView bake cell ({col}, {row}) should contain model pixels, got {opaque_in_cell}"
                );
            }
        }

        // 2) 透明背景 + 烘焙光照：地面投影应写入 Alpha 通道（黑色半透明像素 [0,0,0,a] 且 0 < a < 255）
        let (_, _, trans_rgba) = BedrockRenderer::bake_render_rgba(
            &base_mesh,
            Some(tex),
            None,
            None,
            &BakeRenderOptions {
                resolution: BakeResolutionPreset::Custom {
                    width: 192,
                    height: 192,
                },
                preset: BakeRendererPreset::Cycles,
                view_mode: RenderViewMode::Single,
                yaw: 0.45,
                pitch: -0.35,
                zoom: 0.9,
                time_hours: 10.5,
                show_sky: false,
                show_ground: true,
                transparent_background: true,
                ..Default::default()
            },
        )
        .unwrap();
        let shadow_alpha_pixels = trans_rgba
            .chunks_exact(4)
            .filter(|px| px[0] == 0 && px[1] == 0 && px[2] == 0 && px[3] > 0 && px[3] < 255)
            .count();
        assert!(
            shadow_alpha_pixels > 20,
            "transparent bake should write ground shadow into alpha channel, got {shadow_alpha_pixels}"
        );
    }

    #[test]
    fn test_transparent_64x64_skin_outer_layer_alpha_zero_and_uv_v_orientation() {
        let steve = BedrockGeometryModel::from_file(
            assets_dir().join("bedrock_models/armor_steve.json"),
            None,
        )
        .unwrap();
        let base_mesh = build_bedrock_model_mesh(steve);

        // 透明底 64x64 皮肤画布：所有外层区域（hat [32..64, 0..16]、jacket [16..40, 32..48]、
        // sleeves/pants）均保持 Alpha=0，仅在内层头/脸与内层躯干填色。
        let mut skin = vec![0u8; 64 * 64 * 4];
        let mut fill_rect = |x0: usize, y0: usize, w: usize, h: usize, rgba: [u8; 4]| {
            for y in y0..(y0 + h) {
                for x in x0..(x0 + w) {
                    let i = (y * 64 + x) * 4;
                    skin[i..i + 4].copy_from_slice(&rgba);
                }
            }
        };
        // 内层脸部 North 面 UV: x=[8..16), y=[8..16)
        // 上半脸填暖红肤色（额头），下半脸填偏黄肤色（下巴），同时验证 V 轴未上下翻转
        fill_rect(8, 8, 8, 4, [235, 130, 110, 255]);
        fill_rect(8, 12, 8, 4, [230, 195, 120, 255]);
        // 内层躯干 North 面 UV: x=[20..28), y=[20..32) 填蓝衣色
        fill_rect(20, 20, 8, 12, [40, 145, 225, 255]);

        let tex = TextureView::new(&skin, 64, 64).unwrap();
        let frame = BedrockRenderer::render_realtime(
            &base_mesh,
            Some(tex),
            None,
            &RealtimeRenderOptions {
                width: 200,
                height: 200,
                yaw: 0.0,
                pitch: 0.0,
                zoom: 1.0,
                view_mode: RenderViewMode::Single,
                background: Rgba8::TRANSPARENT,
                ..Default::default()
            },
        )
        .unwrap();

        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * frame.width + x) * 4) as usize;
            [
                frame.rgba[i],
                frame.rgba[i + 1],
                frame.rgba[i + 2],
                frame.rgba[i + 3],
            ]
        };

        // 找出中心竖线 x=100 上全部不透明像素的垂直范围
        let col_x = frame.width / 2;
        let opaque_ys: Vec<u32> = (0..frame.height)
            .filter(|&y| sample(col_x, y)[3] == 255)
            .collect();
        assert!(
            opaque_ys.len() > 60,
            "transparent-outer Steve should paint inner face & torso, got {} pixels on center column",
            opaque_ys.len()
        );
        let y_top = *opaque_ys.first().unwrap();
        let y_bot = *opaque_ys.last().unwrap();
        let span = y_bot - y_top;

        // 额头（靠近头顶 ~10% 高度处）与下巴（~30% 高度处）应透出内层肤色且非纯白
        let forehead = sample(col_x, y_top + span / 10);
        let chin = sample(col_x, y_top + (span * 3) / 10);
        // 躯干中心（~68% 高度处）应透出内层蓝衣色
        let torso = sample(col_x, y_top + (span * 68) / 100);

        assert_eq!(forehead[3], 255, "forehead should be opaque");
        assert!(
            forehead[0] > forehead[2] + 35 && forehead[0] > 120,
            "forehead should render warm skin tone (not white/blank), got {forehead:?}"
        );
        assert_eq!(chin[3], 255, "chin should be opaque");
        assert!(
            chin[1] > forehead[1] + 20,
            "V axis should not be flipped: chin ({chin:?}) should be greener/yellower than forehead ({forehead:?})"
        );
        assert_eq!(torso[3], 255, "torso should be opaque");
        assert!(
            torso[2] > torso[0] + 50 && torso[2] > 120,
            "torso should render blue shirt (not white/blank), got {torso:?}"
        );
    }

    #[test]
    fn test_animated_jump_pose_cube_corners_and_six_view_margins() {
        let dir = assets_dir();
        let steve =
            BedrockGeometryModel::from_file(dir.join("bedrock_models/armor_steve.json"), None)
                .unwrap();
        let steve_mesh = build_bedrock_model_mesh(steve);
        let anim_lib = BedrockAnimationLibrary::from_file(
            dir.join("bedrock_models/dfsteve_armor.animation.json"),
        )
        .unwrap();
        let skin = make_checker_skin_64x64();
        let tex = TextureView::new(&skin, 64, 64).unwrap();

        // 1) 芳文跳（houbunjump_pose）与睡觉（sleep_pose）居中且不裁头、不裁脚
        for pose_id in [
            "animation.dfsteve_armor.houbunjump_pose",
            "animation.dfsteve_armor.sleep_pose",
        ] {
            let anim = anim_lib.animations.get(pose_id).expect("missing pose");
            let frame = BedrockRenderer::render_realtime(
                &steve_mesh,
                Some(tex),
                Some((anim, 0.0)),
                &RealtimeRenderOptions {
                    width: 240,
                    height: 240,
                    yaw: 0.25,
                    pitch: -0.1,
                    zoom: 1.0,
                    view_mode: RenderViewMode::Single,
                    background: Rgba8::TRANSPARENT,
                    ..Default::default()
                },
            )
            .unwrap();
            let top_hits = (0..frame.width)
                .filter(|&x| frame.rgba[(x as usize) * 4 + 3] > 0)
                .count();
            let bot_y = (frame.height - 1) as usize;
            let bot_hits = (0..frame.width)
                .filter(|&x| frame.rgba[(bot_y * frame.width as usize + x as usize) * 4 + 3] > 0)
                .count();
            assert_eq!(top_hits, 0, "{pose_id} should not clip at top border");
            assert_eq!(bot_hits, 0, "{pose_id} should not clip at bottom border");
        }

        // 2) cube.json 在典型与极端斜视角下四角完整落在视口内
        let cube =
            BedrockGeometryModel::from_file(dir.join("bedrock_models/cube.json"), None).unwrap();
        let cube_mesh = build_bedrock_model_mesh(cube);
        for (yaw_deg, pitch_deg) in [(35.0f64, -25.0f64), (45.0, -35.26), (-45.0, 35.26)] {
            let frame = BedrockRenderer::render_realtime(
                &cube_mesh,
                Some(tex),
                None,
                &RealtimeRenderOptions {
                    width: 220,
                    height: 220,
                    yaw: yaw_deg.to_radians(),
                    pitch: pitch_deg.to_radians(),
                    zoom: 1.0,
                    view_mode: RenderViewMode::Single,
                    background: Rgba8::TRANSPARENT,
                    ..Default::default()
                },
            )
            .unwrap();
            let w = frame.width as usize;
            let h = frame.height as usize;
            let edge_hits = (0..w)
                .filter(|&x| frame.rgba[x * 4 + 3] > 0 || frame.rgba[((h - 1) * w + x) * 4 + 3] > 0)
                .count()
                + (0..h)
                    .filter(|&y| {
                        frame.rgba[(y * w) * 4 + 3] > 0 || frame.rgba[(y * w + (w - 1)) * 4 + 3] > 0
                    })
                    .count();
            assert_eq!(
                edge_hits, 0,
                "cube at ({yaw_deg}, {pitch_deg}) should stay strictly inside viewport borders"
            );
        }

        // 3) 六视图 2x3 每个子格顶部与底部均有清晰留白（至少 6% 高度）
        let six = BedrockRenderer::render_realtime(
            &steve_mesh,
            Some(tex),
            None,
            &RealtimeRenderOptions {
                width: 240,
                height: 360,
                zoom: 1.0,
                view_mode: RenderViewMode::SixView,
                background: Rgba8::TRANSPARENT,
                grid_line_color: Rgba8::TRANSPARENT,
                ..Default::default()
            },
        )
        .unwrap();
        let cell_w = 120usize;
        let cell_h = 120usize;
        let min_margin = 8usize;
        for row in 0..3usize {
            for col in 0..2usize {
                let mut min_y = cell_h;
                let mut max_y = 0usize;
                for ly in 0..cell_h {
                    for lx in 0..cell_w {
                        let gx = col * cell_w + lx;
                        let gy = row * cell_h + ly;
                        if six.rgba[(gy * six.width as usize + gx) * 4 + 3] > 0 {
                            min_y = min_y.min(ly);
                            max_y = max_y.max(ly);
                        }
                    }
                }
                assert!(
                    min_y >= min_margin && max_y + min_margin < cell_h,
                    "SixView cell ({col},{row}) margins too tight: min_y={min_y}, max_y={max_y} in {cell_h}px"
                );
            }
        }
    }
}
