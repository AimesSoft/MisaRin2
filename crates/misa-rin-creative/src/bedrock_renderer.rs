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

mod lighting;
mod pipeline;
mod rasterizer;
mod skybox;
#[cfg(test)]
mod tests;

use glam::{DVec3, Vec3};
use image::ImageEncoder;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use thiserror::Error;

pub use lighting::{
    DayNightLighting, SkyboxPalette, compute_lighting_for_time, compute_skybox_palette,
    default_light_direction,
};
pub use pipeline::BedrockRenderer;
pub(crate) use pipeline::{compute_camera_framing, resolve_frame_mesh};
pub use skybox::{
    VolumetricCloudParams, composite_volumetric_skybox_parallel,
    render_volumetric_skybox_parallel,
};

pub const CAMERA_ZOOM_MIN: f64 = 0.35;
pub const CAMERA_ZOOM_MAX: f64 = 6.0;
pub const BAKE_MAX_SIDE_PX: u32 = 8192;
pub const BAKE_MAX_PIXELS: u64 = 16_000_000;
pub(super) const SHADOW_DIRECTION_EPSILON: f64 = 1e-6;
pub(super) const LINEAR_TO_SRGB_TABLE_SIZE: usize = 4096;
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

