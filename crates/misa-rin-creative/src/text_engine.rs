//! 漫画横排/竖排文本排版、交互布局几何与描边栅格化引擎（纯 Rust 实现）。
//!
//! - 基于 `fontdb` + `swash` 自动加载系统字体（完整支持 `.ttf` / `.otf` / `.ttc` 字体集与 CJK 回退）；
//! - 完整属性：字体家族、字号 `6–1000 px`、行高 `0.50–3.00`、字距 `-100.0..200.0 px`、左/中/右对齐；
//! - 真实/合成粗体与斜体（优先匹配真粗体/真斜体字体面，缺失时自动启用轮廓斜切与水平偏置合成）；
//! - 下划线与删除线装饰（先写入正文蒙版再参与描边膨胀，确保描边包裹装饰线）；
//! - 横排 (`Horizontal`) 词级自动换行与漫画竖排 (`Vertical`) 区域高度自动换列；
//! - 旋转渲染（`rotation_deg == 0` 零开销直通，非零时围绕局部中心高质量旋转）；
//! - 完整交互布局几何 (`TextLayoutGeometry`)：命中测试、光标线段、跨行/跨列选区、IME 预编辑下划线、
//!   8+1 变换控点与 UTF-8/UTF-16/词边界导航辅助函数。

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple_ct;
mod font_db;
mod font_resolve;
mod layout;
mod layout_geometry;
mod raster;
#[cfg(test)]
mod tests;

use font_db::CachedFace;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use swash::scale::ScaleContext;
use thiserror::Error;

pub use font_db::{
    SystemOutlineFontInfo, list_system_outline_fonts, read_system_font_face_bytes,
    with_system_font_face,
};
pub use layout_geometry::{
    TextHandleKind, TextLayoutCell, TextLayoutGeometry, TextLayoutLine, TextTransformHandle,
    next_char_offset, next_word_offset, prev_char_offset, prev_word_offset, utf8_offset_to_utf16,
    utf16_offset_to_utf8, word_bounds_at,
};

pub const TEXT_FONT_SIZE_MIN: f32 = 6.0;
pub const TEXT_FONT_SIZE_MAX: f32 = 1000.0;
pub const TEXT_LINE_HEIGHT_MIN: f32 = 0.50;
pub const TEXT_LINE_HEIGHT_MAX: f32 = 3.00;
pub const TEXT_LETTER_SPACING_MIN: f32 = -100.0;
pub const TEXT_LETTER_SPACING_MAX: f32 = 200.0;
pub const TEXT_STROKE_WIDTH_MIN: f32 = 0.5;
pub const TEXT_STROKE_WIDTH_MAX: f32 = 20.0;

/// 合成斜体倾斜因子（tan(12°) ≈ 0.21255656）。
/// `swash` 轮廓坐标系为 Y-up（`Origin::BottomLeft`），正值使字形顶部向右倾斜。
pub(super) const SYNTH_ITALIC_SHEAR: f32 = 0.21255656;

pub(super) const BOX_DIM_MAX: f32 = 16384.0;

#[derive(Debug, Error)]
pub enum TextEngineError {
    #[error("未找到任何可用字体（系统字体库为空且未注册内置字体）")]
    NoAvailableFont,
}

/// 文本排布方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CanvasTextOrientation {
    #[default]
    Horizontal,
    Vertical,
}

/// 文本对齐方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CanvasTextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// 文本图层数据模型（对应 `CanvasTextData`，可直接序列化保存以支持二次编辑）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasTextData {
    pub text: String,
    pub origin_x: f32,
    pub origin_y: f32,
    pub font_size: f32,
    pub font_family: String,
    /// 正文颜色 RGBA8。
    pub color: [u8; 4],
    pub line_height: f32,
    pub letter_spacing: f32,
    pub max_width: Option<f32>,
    pub align: CanvasTextAlign,
    pub orientation: CanvasTextOrientation,
    pub antialias: bool,
    pub stroke_enabled: bool,
    pub stroke_width: f32,
    /// 描边颜色 RGBA8。
    pub stroke_color: [u8; 4],
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default)]
    pub box_height: Option<f32>,
}

impl Default for CanvasTextData {
    fn default() -> Self {
        Self {
            text: String::new(),
            origin_x: 0.0,
            origin_y: 0.0,
            font_size: 24.0,
            font_family: String::new(),
            color: [0, 0, 0, 255],
            line_height: 1.2,
            letter_spacing: 0.0,
            max_width: None,
            align: CanvasTextAlign::Left,
            orientation: CanvasTextOrientation::Horizontal,
            antialias: true,
            stroke_enabled: false,
            stroke_width: 2.0,
            stroke_color: [255, 255, 255, 255],
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            rotation_deg: 0.0,
            box_height: None,
        }
    }
}

impl CanvasTextData {
    pub fn clamped_font_size(&self) -> f32 {
        if self.font_size.is_finite() {
            self.font_size.clamp(TEXT_FONT_SIZE_MIN, TEXT_FONT_SIZE_MAX)
        } else {
            16.0
        }
    }

    pub fn clamped_line_height(&self) -> f32 {
        if self.line_height.is_finite() {
            self.line_height
                .clamp(TEXT_LINE_HEIGHT_MIN, TEXT_LINE_HEIGHT_MAX)
        } else {
            1.2
        }
    }

    pub fn clamped_letter_spacing(&self) -> f32 {
        if self.letter_spacing.is_finite() {
            self.letter_spacing
                .clamp(TEXT_LETTER_SPACING_MIN, TEXT_LETTER_SPACING_MAX)
        } else {
            0.0
        }
    }

    pub fn clamped_stroke_width(&self) -> f32 {
        if self.stroke_width.is_finite() {
            self.stroke_width
                .clamp(TEXT_STROKE_WIDTH_MIN, TEXT_STROKE_WIDTH_MAX)
        } else {
            1.0
        }
    }

    pub fn clamped_rotation_deg(&self) -> f32 {
        if self.rotation_deg.is_finite() {
            self.rotation_deg
        } else {
            0.0
        }
    }
}

/// 栅格化后的文本位图输出（Straight RGBA8，可直接贴入画布文本图层）。
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedTextBitmap {
    /// 像素缓冲宽度。
    pub width: u32,
    /// 像素缓冲高度。
    pub height: u32,
    /// 在画布中的左上角 X 坐标（像素）。
    pub left: i32,
    /// 在画布中的左上角 Y 坐标（像素）。
    pub top: i32,
    /// 首行基线相对位图顶部的 Y 偏移（像素）。
    pub baseline_y: f32,
    /// 逻辑排版包围盒宽度。
    pub bounds_width: f32,
    /// 逻辑排版包围盒高度。
    pub bounds_height: f32,
    /// RGBA8 像素数据，长度为 `width * height * 4`。
    pub pixels: Vec<u8>,
}

/// 漫画横竖排文本排版与栅格化引擎。
pub struct TextEngine {
    db: Arc<fontdb::Database>,
    face_cache: HashMap<fontdb::ID, CachedFace>,
    preferred_cjk_ids: Vec<fontdb::ID>,
    preferred_latin_ids: Vec<fontdb::ID>,
    all_face_ids: Vec<fontdb::ID>,
    scale_ctx: ScaleContext,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    apple_ct: apple_ct::AppleCtCache,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new_with_system_fonts()
    }
}
