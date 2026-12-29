//! `.rin` 原生工程二进制编解码器（读取兼容 v4–v10，写出 v10）。
//!
//! 对照原 Dart `project_binary_codec.dart` 与 `project_document.dart` 实现字节级 1:1 兼容：
//! - Magic: `MISARIN`（7 字节 ASCII）
//! - Version: Big-Endian `u16`（v4..=v10）
//! - 整数/浮点均使用 Big-Endian
//! - 字符串为 Big-Endian `u32` 长度前缀 + UTF-8 字节
//! - 位图与预览图按需使用 zlib（`1`）或 raw（`0`），取较小者

use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};

use crate::{FormatError, Result};

/// `.rin` 文件魔数。
pub const RIN_MAGIC: &[u8; 7] = b"MISARIN";
/// 当前写出格式版本（v10）。
pub const RIN_CURRENT_VERSION: u16 = 10;
/// 支持读取的最低格式版本（v4）。
pub const RIN_MIN_VERSION: u16 = 4;

const COMPRESSION_RAW: u8 = 0;
const COMPRESSION_ZLIB: u8 = 1;
const SCENE_3D_CHUNK_TAG: &[u8; 4] = b"SC3D";
const SCENE_3D_CHUNK_VERSION: u16 = 3;

fn default_true() -> bool {
    true
}

static ID_COUNTER: AtomicU64 = AtomicU64::new(1);

/// 生成唯一项目 ID（与原 Dart `timestamp_hex-random_hex` 风格一致）。
pub fn generate_project_id() -> String {
    let micros = now_micros() as u64;
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mix = (micros.wrapping_mul(0x9E37_79B9) ^ seq.wrapping_mul(0x85EB_CA6B)) & 0x7FFF_FFFF;
    format!("{:x}-{:x}", micros, mix)
}

/// 生成唯一图层 ID（与原 Dart `layer_<ts>_<rand>` 一致）。
pub fn generate_layer_id() -> String {
    let micros = now_micros() as u64;
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mix = (micros.wrapping_mul(0x7FEB_352D) ^ seq.wrapping_mul(0x846C_A68B)) & 0x7FFF_FFFF;
    format!("layer_{:x}_{:x}", micros, mix)
}

/// 获取当前 UTC 微秒时间戳。
pub fn now_micros() -> i64 {
    chrono::Utc::now().timestamp_micros()
}

/// 画布创建模式（`.rin` v6+ 字段）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum CanvasCreationLogic {
    #[default]
    MultiThread = 0,
}

impl CanvasCreationLogic {
    pub fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::MultiThread,
            _ => Self::MultiThread,
        }
    }
}

/// 28 种图层混合模式（枚举索引 0..=26 为传统 27 种混合模式，27 为图层组默认「穿透」模式）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum CanvasLayerBlendMode {
    #[default]
    Normal = 0,
    Multiply = 1,
    Dissolve = 2,
    Darken = 3,
    ColorBurn = 4,
    LinearBurn = 5,
    DarkerColor = 6,
    Lighten = 7,
    Screen = 8,
    ColorDodge = 9,
    LinearDodge = 10,
    LighterColor = 11,
    Overlay = 12,
    SoftLight = 13,
    HardLight = 14,
    VividLight = 15,
    LinearLight = 16,
    PinLight = 17,
    HardMix = 18,
    Difference = 19,
    Exclusion = 20,
    Subtract = 21,
    Divide = 22,
    Hue = 23,
    Saturation = 24,
    Color = 25,
    Luminosity = 26,
    PassThrough = 27,
}

impl CanvasLayerBlendMode {
    pub const ALL: [Self; 28] = [
        Self::Normal,
        Self::Multiply,
        Self::Dissolve,
        Self::Darken,
        Self::ColorBurn,
        Self::LinearBurn,
        Self::DarkerColor,
        Self::Lighten,
        Self::Screen,
        Self::ColorDodge,
        Self::LinearDodge,
        Self::LighterColor,
        Self::Overlay,
        Self::SoftLight,
        Self::HardLight,
        Self::VividLight,
        Self::LinearLight,
        Self::PinLight,
        Self::HardMix,
        Self::Difference,
        Self::Exclusion,
        Self::Subtract,
        Self::Divide,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
        Self::PassThrough,
    ];

    pub fn from_u8(raw: u8) -> Self {
        Self::ALL.get(raw as usize).copied().unwrap_or(Self::Normal)
    }

    pub fn to_u8(self) -> u8 {
        self as u8
    }

    /// 转换为 PSD 4 字节混合模式键（与 `blend_mode_utils.dart` 完全一致）。
    pub fn psd_key(self) -> &'static str {
        match self {
            Self::Normal => "norm",
            Self::Dissolve => "diss",
            Self::Darken => "dark",
            Self::Multiply => "mul ",
            Self::ColorBurn => "idiv",
            Self::LinearBurn => "lbrn",
            Self::DarkerColor => "dkCl",
            Self::Lighten => "lite",
            Self::Screen => "scrn",
            Self::ColorDodge => "div ",
            Self::LinearDodge => "lddg",
            Self::LighterColor => "lgCl",
            Self::Overlay => "over",
            Self::SoftLight => "sLit",
            Self::HardLight => "hLit",
            Self::VividLight => "vLit",
            Self::LinearLight => "lLit",
            Self::PinLight => "pLit",
            Self::HardMix => "hMix",
            Self::Difference => "diff",
            Self::Exclusion => "smud",
            Self::Subtract => "fsub",
            Self::Divide => "fdiv",
            Self::Hue => "hue ",
            Self::Saturation => "sat ",
            Self::Color => "colr",
            Self::Luminosity => "lum ",
            Self::PassThrough => "pass",
        }
    }

    /// 从 PSD 4 字节键（允许裁剪空格与大小写不敏感）解析混合模式。
    pub fn from_psd_key(key: &str) -> Self {
        let lower_trimmed = key.trim().to_ascii_lowercase();
        for mode in Self::ALL {
            if mode.psd_key() == key || mode.psd_key().trim().eq_ignore_ascii_case(&lower_trimmed) {
                return mode;
            }
        }
        Self::Normal
    }

    /// 转换为 SAI2 4 字节混合模式键。
    pub fn sai2_key(self) -> &'static str {
        match self {
            Self::Normal => "norm",
            Self::Screen => "scrn",
            Self::Overlay => "over",
            Self::ColorDodge => "ddge",
            Self::Multiply => "mul ",
            _ => "norm",
        }
    }

    /// 从 SAI2 4 字节键解析混合模式。
    pub fn from_sai2_key(key: &str) -> Self {
        match key {
            "scrn" => Self::Screen,
            "over" => Self::Overlay,
            "ddge" => Self::ColorDodge,
            "mul " => Self::Multiply,
            _ => Self::Normal,
        }
    }

    /// 规范混合模式英文名称（与 JSON 持久化字段一致）。
    pub fn as_name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Dissolve => "Dissolve",
            Self::Darken => "Darken",
            Self::ColorBurn => "ColorBurn",
            Self::LinearBurn => "LinearBurn",
            Self::DarkerColor => "DarkerColor",
            Self::Lighten => "Lighten",
            Self::Screen => "Screen",
            Self::ColorDodge => "ColorDodge",
            Self::LinearDodge => "LinearDodge",
            Self::LighterColor => "LighterColor",
            Self::Overlay => "Overlay",
            Self::SoftLight => "SoftLight",
            Self::HardLight => "HardLight",
            Self::VividLight => "VividLight",
            Self::LinearLight => "LinearLight",
            Self::PinLight => "PinLight",
            Self::HardMix => "HardMix",
            Self::Difference => "Difference",
            Self::Exclusion => "Exclusion",
            Self::Subtract => "Subtract",
            Self::Divide => "Divide",
            Self::Hue => "Hue",
            Self::Saturation => "Saturation",
            Self::Color => "Color",
            Self::Luminosity => "Luminosity",
            Self::PassThrough => "PassThrough",
        }
    }

    /// 从混合模式名称（大小写不敏感，忽略下划线/连字符/空格，兼容常见行业别名）解析。
    pub fn from_name(raw: &str) -> Option<Self> {
        let key: String = raw
            .chars()
            .filter(|c| !matches!(c, '_' | '-' | ' '))
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match key.as_str() {
            "normal" | "alphadarken" => Some(Self::Normal),
            "multiply" | "mul" => Some(Self::Multiply),
            "dissolve" => Some(Self::Dissolve),
            "darken" => Some(Self::Darken),
            "colorburn" | "burn" => Some(Self::ColorBurn),
            "linearburn" => Some(Self::LinearBurn),
            "darkercolor" => Some(Self::DarkerColor),
            "lighten" => Some(Self::Lighten),
            "screen" => Some(Self::Screen),
            "colordodge" | "dodge" => Some(Self::ColorDodge),
            "lineardodge" | "add" | "addition" => Some(Self::LinearDodge),
            "lightercolor" => Some(Self::LighterColor),
            "overlay" => Some(Self::Overlay),
            "softlight" | "softlightsvg" | "softlightifsillusions" | "softlightpegtopdelphi" => {
                Some(Self::SoftLight)
            }
            "hardlight" => Some(Self::HardLight),
            "vividlight" => Some(Self::VividLight),
            "linearlight" => Some(Self::LinearLight),
            "pinlight" => Some(Self::PinLight),
            "hardmix" | "hardmixphotoshop" | "hardmixsofterphotoshop" => Some(Self::HardMix),
            "difference" | "diff" => Some(Self::Difference),
            "exclusion" => Some(Self::Exclusion),
            "subtract" => Some(Self::Subtract),
            "divide" => Some(Self::Divide),
            "hue" | "huehsy" | "huehsv" | "huehsl" => Some(Self::Hue),
            "saturation" | "saturationhsy" | "saturationhsv" | "saturationhsl" => {
                Some(Self::Saturation)
            }
            "color" | "colorhsy" | "colorhsv" | "colorhsl" => Some(Self::Color),
            "luminosity" | "luminize" | "value" | "lightness" => Some(Self::Luminosity),
            "passthrough" | "pass" => Some(Self::PassThrough),
            _ => None,
        }
    }
}

/// 文本对齐（与 Flutter `dart:ui` `TextAlign` 枚举序号 0..=5 一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum CanvasTextAlign {
    #[default]
    Left = 0,
    Right = 1,
    Center = 2,
    Justify = 3,
    Start = 4,
    End = 5,
}

impl CanvasTextAlign {
    pub fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Left,
            1 => Self::Right,
            2 => Self::Center,
            3 => Self::Justify,
            4 => Self::Start,
            5 => Self::End,
            _ => Self::Left,
        }
    }
}

/// 文本排版方向（`.rin` v7+ 字段）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum CanvasTextOrientation {
    #[default]
    Horizontal = 0,
    Vertical = 1,
}

impl CanvasTextOrientation {
    pub fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Horizontal,
            1 => Self::Vertical,
            _ => Self::Horizontal,
        }
    }
}

/// 文本图层元数据（`.rin` v7+，兼容 v7 `leftMargin` 迁移为 v8+ `letterSpacing`，v10+ 支持样式、旋转与区域文本框高度）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasTextData {
    pub text: String,
    pub origin_x: f32,
    pub origin_y: f32,
    pub font_size: f32,
    pub font_family: String,
    /// ARGB (`0xAARRGGBB`)
    pub color: u32,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub max_width: Option<f32>,
    pub align: CanvasTextAlign,
    pub orientation: CanvasTextOrientation,
    pub antialias: bool,
    pub stroke_enabled: bool,
    pub stroke_width: f32,
    /// ARGB (`0xAARRGGBB`)
    pub stroke_color: u32,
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
            font_size: 16.0,
            font_family: String::new(),
            color: 0xFF00_0000,
            line_height: 1.0,
            letter_spacing: 0.0,
            max_width: None,
            align: CanvasTextAlign::Left,
            orientation: CanvasTextOrientation::Horizontal,
            antialias: true,
            stroke_enabled: false,
            stroke_width: 1.0,
            stroke_color: 0xFF00_0000,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            rotation_deg: 0.0,
            box_height: None,
        }
    }
}

/// 透视辅助线模式（`.rin` v9+）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum PerspectiveGuideMode {
    #[default]
    Off = 0,
    OnePoint = 1,
    TwoPoint = 2,
    ThreePoint = 3,
}

impl PerspectiveGuideMode {
    pub fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Off,
            1 => Self::OnePoint,
            2 => Self::TwoPoint,
            3 => Self::ThreePoint,
            _ => Self::Off,
        }
    }
}

/// 二维浮点坐标点（灭点等）。
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

impl PointF {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// 透视辅助线状态（`.rin` v9+，支持 1/2/3 点灭点与地平线）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerspectiveGuideState {
    pub mode: PerspectiveGuideMode,
    pub enabled: bool,
    pub visible: bool,
    pub horizon_y: f32,
    pub vp1: PointF,
    pub vp2: Option<PointF>,
    pub vp3: Option<PointF>,
    pub snap_angle_tolerance_degrees: f32,
}

impl PerspectiveGuideState {
    /// 与原 Dart `PerspectiveGuideState.defaults(Size)` 完全一致。
    pub fn defaults(canvas_width: f32, canvas_height: f32) -> Self {
        let horizon = canvas_height * 0.5;
        Self {
            mode: PerspectiveGuideMode::Off,
            enabled: false,
            visible: false,
            horizon_y: horizon,
            vp1: PointF::new(canvas_width * 0.5, horizon),
            vp2: Some(PointF::new(canvas_width * 0.75, horizon)),
            vp3: Some(PointF::new(canvas_width * 0.5, canvas_height * -0.4)),
            snap_angle_tolerance_degrees: 14.0,
        }
    }
}

/// 画布配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasSettings {
    pub width: f32,
    pub height: f32,
    /// ARGB (`0xAARRGGBB`)
    pub background_color: u32,
    pub creation_logic: CanvasCreationLogic,
}

impl Default for CanvasSettings {
    fn default() -> Self {
        Self {
            width: 1920.0,
            height: 1080.0,
            background_color: 0xFFFF_FFFF,
            creation_logic: CanvasCreationLogic::MultiThread,
        }
    }
}

/// 3D 图层内部的单个 2D 自绘子层（UV 纹理空间上的直通 RGBA8888 像素）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasScene3dPaintLayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub base_locked: bool,
    pub width: u32,
    pub height: u32,
    /// 直通 RGBA8888 像素（`.rin` 二进制序列化时按需使用 zlib 压缩）
    pub rgba: Vec<u8>,
}

/// 通用 3D 图层持久化数据（资产定位、相机、渲染光照、参考线、多自绘子层与 V2 扩展参数/场景图）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasScene3dData {
    // 资产定位与兜底
    pub asset_id: String,
    pub plugin_id: Option<String>,
    pub asset_rel_path: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_display_name: String,
    /// 仅本地直接导入 `.glb` 时内嵌，插件资产为 `None` 以免工程膨胀
    pub embedded_glb: Option<Vec<u8>>,
    pub embedded_meta_json: Option<Vec<u8>>,
    // 相机参数
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub fov_deg: f32,
    pub distance: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub model_scale: f32,
    // 渲染与光照
    pub shading_mode: u8,
    pub light_preset: u8,
    pub light_azimuth_deg: f32,
    pub light_elevation_deg: f32,
    pub show_outline: bool,
    pub outline_width: f32,
    pub show_base_texture: bool,
    #[serde(default = "default_true")]
    pub show_shading: bool,
    pub view_morph_enabled: bool,
    pub view_morph_strength: f32,
    // 作画参考线与对称
    /// `0=Off, 1=Structure, 2=Planes, 3=Both`
    pub guide_mode: u8,
    pub guide_opacity: f32,
    pub guide_above_paint: bool,
    pub symmetry_x: bool,
    // 多自绘子层
    pub active_paint_layer_id: String,
    pub paint_layers: Vec<CanvasScene3dPaintLayer>,
    /// V2 完整渲染参数 JSON（Face Mixer / 7 部位五官 / 双光源 / 自阴影 / PBR / 漫画透视 / 参考线细分）
    #[serde(default)]
    pub params_json: Option<String>,
    /// V2 多节点场景图与全身人偶挂接元数据 JSON
    #[serde(default)]
    pub attachments_json: Option<String>,
    /// V2 本地直接挂载的外部附件 `.glb` 内嵌字节表 `(node_id, glb_bytes)`
    #[serde(default)]
    pub embedded_attachments: Vec<(String, Vec<u8>)>,
}

/// 单图层持久化数据（RGBA8888 位图、纯色填充、文本层、3D 场景层、图层分组、偏移量、混合属性）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasLayerData {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub locked: bool,
    #[serde(default)]
    pub alpha_lock: bool,
    pub clipping_mask: bool,
    pub blend_mode: CanvasLayerBlendMode,
    /// ARGB (`0xAARRGGBB`)
    pub fill_color: Option<u32>,
    /// RGBA8888 紧密排列像素
    pub bitmap: Option<Vec<u8>>,
    pub bitmap_width: Option<u32>,
    pub bitmap_height: Option<u32>,
    pub bitmap_left: Option<i32>,
    pub bitmap_top: Option<i32>,
    pub text: Option<CanvasTextData>,
    #[serde(default)]
    pub scene_3d: Option<CanvasScene3dData>,
    /// Optional editable drawing and transform, independent of the flattened
    /// bitmap used by importers, thumbnails and older application versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform_source: Option<Vec<u8>>,
    #[serde(default)]
    pub is_group: bool,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default = "default_true")]
    pub expanded: bool,
}

impl CanvasLayerData {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            alpha_lock: false,
            clipping_mask: false,
            blend_mode: CanvasLayerBlendMode::Normal,
            fill_color: None,
            bitmap: None,
            bitmap_width: None,
            bitmap_height: None,
            bitmap_left: None,
            bitmap_top: None,
            text: None,
            scene_3d: None,
            transform_source: None,
            is_group: false,
            parent_id: None,
            expanded: true,
        }
    }

    pub fn new_group(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            alpha_lock: false,
            clipping_mask: false,
            blend_mode: CanvasLayerBlendMode::PassThrough,
            fill_color: None,
            bitmap: None,
            bitmap_width: None,
            bitmap_height: None,
            bitmap_left: None,
            bitmap_top: None,
            text: None,
            scene_3d: None,
            transform_source: None,
            is_group: true,
            parent_id: None,
            expanded: true,
        }
    }

    pub fn has_bitmap(&self) -> bool {
        self.bitmap.is_some() && self.bitmap_width.is_some() && self.bitmap_height.is_some()
    }
}

/// `.rin` 工程完整文档。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectDocument {
    pub id: String,
    pub name: String,
    pub settings: CanvasSettings,
    /// UTC 微秒时间戳
    pub created_at_micros: i64,
    /// UTC 微秒时间戳
    pub updated_at_micros: i64,
    /// 图层列表（自下而上：底层在前，顶层在后）
    pub layers: Vec<CanvasLayerData>,
    /// 缩略图字节（通常为 PNG/WebP 字节流）
    pub preview_bytes: Option<Vec<u8>>,
    pub path: Option<String>,
    pub perspective_guide: Option<PerspectiveGuideState>,
    /// 可选内嵌的双轨作画过程录像包（对应 `.rin` 尾部 `b"TLAP"` TLV 扩展块）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timelapse_bundle: Option<crate::timelapse::TimelapseEmbeddedBundle>,
}

impl ProjectDocument {
    /// 创建一个标准新项目（含默认背景层与“图层 2”）。
    pub fn new_project(settings: CanvasSettings, name: impl Into<String>) -> Self {
        let now = now_micros();
        let width = settings.width.round();
        let height = settings.height.round();
        let mut bg = CanvasLayerData::new(generate_layer_id(), "背景");
        bg.fill_color = Some(settings.background_color);
        let top = CanvasLayerData::new(generate_layer_id(), "图层 2");
        Self {
            id: generate_project_id(),
            name: name.into(),
            settings,
            created_at_micros: now,
            updated_at_micros: now,
            layers: vec![bg, top],
            preview_bytes: None,
            path: None,
            perspective_guide: Some(PerspectiveGuideState::defaults(width, height)),
            timelapse_bundle: None,
        }
    }
}

/// `.rin` 快速摘要（读取时跳过所有图层位图字节的解压，仅提取元信息与缩略图）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub path: String,
    pub updated_at_micros: i64,
    pub last_opened_micros: i64,
    pub settings: CanvasSettings,
    pub preview_bytes: Option<Vec<u8>>,
}

/// 将 `ProjectDocument` 编码为 `.rin` v10 二进制字节流。
pub fn encode(document: &ProjectDocument) -> Result<Vec<u8>> {
    let mut writer = BigEndianWriter::new();
    writer.write_bytes(RIN_MAGIC);
    writer.write_u16(RIN_CURRENT_VERSION);

    writer.write_string(&document.id)?;
    writer.write_string(&document.name)?;
    writer.write_i64(document.created_at_micros);
    writer.write_i64(document.updated_at_micros);

    writer.write_f32(document.settings.width);
    writer.write_f32(document.settings.height);
    writer.write_u32(document.settings.background_color);
    writer.write_u8(document.settings.creation_logic as u8);

    let layer_count = u32::try_from(document.layers.len())
        .map_err(|_| FormatError::InvalidData("图层数量超出 u32 范围".into()))?;
    writer.write_u32(layer_count);

    for layer in &document.layers {
        writer.write_string(&layer.id)?;
        writer.write_string(&layer.name)?;
        writer.write_bool(layer.visible);
        writer.write_f32(layer.opacity);
        writer.write_bool(layer.locked);
        writer.write_bool(layer.clipping_mask);
        writer.write_u8(layer.blend_mode.to_u8());

        writer.write_bool(layer.fill_color.is_some());
        if let Some(fill) = layer.fill_color {
            writer.write_u32(fill);
        }

        let has_bitmap = layer.has_bitmap();
        writer.write_bool(has_bitmap);
        if has_bitmap {
            writer.write_i32(layer.bitmap_left.unwrap_or(0));
            writer.write_i32(layer.bitmap_top.unwrap_or(0));
            writer.write_u32(layer.bitmap_width.unwrap_or(0));
            writer.write_u32(layer.bitmap_height.unwrap_or(0));
            let raw = layer.bitmap.as_deref().unwrap_or(&[]);
            write_maybe_zlib(&mut writer, raw)?;
        }

        writer.write_bool(layer.text.is_some());
        if let Some(ref text) = layer.text {
            write_text_block(&mut writer, text)?;
        }
    }

    write_perspective_guide(&mut writer, document.perspective_guide.as_ref());

    match document.preview_bytes.as_deref() {
        Some(preview) if !preview.is_empty() => {
            writer.write_bool(true);
            write_maybe_zlib(&mut writer, preview)?;
        }
        _ => {
            writer.write_bool(false);
        }
    }

    // 向后兼容的可选尾部扩展块：仅当任意图层启用了 alpha_lock 时写出
    if document.layers.iter().any(|l| l.alpha_lock) {
        writer.write_bytes(b"ALCK");
        writer.write_u32(layer_count);
        for layer in &document.layers {
            writer.write_bool(layer.alpha_lock);
        }
    }

    // 通用尾部 TLV 扩展块：仅当至少有一个 3D 图层时写出 `SC3D`
    if document.layers.iter().any(|l| l.scene_3d.is_some()) {
        write_scene_3d_chunk(&mut writer, &document.layers)?;
    }

    // 通用尾部 TLV 扩展块：仅当存在图层分组或层级元数据时写出 `LGRP`
    if document
        .layers
        .iter()
        .any(|l| l.is_group || l.parent_id.is_some() || !l.expanded)
    {
        write_layer_groups_chunk(&mut writer, &document.layers)?;
    }

    // Each layer has its own optional compressed record. Existing v10
    // decoders skip unknown tags and continue to read the rendered pixels.
    for (index, layer) in document.layers.iter().enumerate() {
        if let Some(data) = &layer.transform_source {
            let size = u32::try_from(data.len())
                .map_err(|_| FormatError::InvalidData("变换图层数据超出大小限制".into()))?;
            writer.write_bytes(b"XFRM");
            let offset = writer.buf.len();
            writer.write_u32(0);
            writer.write_u16(1);
            writer.write_u32(index as u32);
            writer.write_u32(size);
            write_maybe_zlib(&mut writer, data)?;
            let len = u32::try_from(writer.buf.len() - offset - 4)
                .map_err(|_| FormatError::InvalidData("变换扩展块过大".into()))?;
            writer.buf[offset..offset + 4].copy_from_slice(&len.to_be_bytes());
        }
    }

    // 通用尾部 TLV 扩展块：仅当显式内嵌了作画过程录像时写出 `TLAP`
    if let Some(bundle) = &document.timelapse_bundle {
        let payload = bundle.encode_tlv_payload();
        writer.write_bytes(crate::timelapse::RIN_TIMELAPSE_TLV_TAG);
        writer.write_u32(payload.len() as u32);
        writer.write_bytes(&payload);
    }

    Ok(writer.into_bytes())
}

/// 解码 `.rin`（v4–v10）二进制字节流为完整 `ProjectDocument`。
pub fn decode(bytes: &[u8], path: Option<String>) -> Result<ProjectDocument> {
    let mut reader = BigEndianReader::new(bytes);
    reader.expect_magic(RIN_MAGIC)?;
    let version = reader.read_u16()?;
    ensure_supported_version(version)?;

    let id = reader.read_string()?;
    let name = reader.read_string()?;
    let created_at_micros = reader.read_i64()?;
    let updated_at_micros = reader.read_i64()?;

    let width = reader.read_f32()?;
    let height = reader.read_f32()?;
    let background_color = reader.read_u32()?;
    let creation_logic = if version >= 6 {
        CanvasCreationLogic::from_u8(reader.read_u8()?)
    } else {
        CanvasCreationLogic::MultiThread
    };
    let settings = CanvasSettings {
        width,
        height,
        background_color,
        creation_logic,
    };

    let layer_count = reader.read_u32()? as usize;
    let mut layers = Vec::with_capacity(layer_count.min(4096));
    for _ in 0..layer_count {
        let layer_id = reader.read_string()?;
        let layer_name = reader.read_string()?;
        let visible = reader.read_bool()?;
        let opacity = reader.read_f32()?;
        let locked = reader.read_bool()?;
        let clipping_mask = reader.read_bool()?;
        let blend_mode = CanvasLayerBlendMode::from_u8(reader.read_u8()?);

        let fill_color = if reader.read_bool()? {
            Some(reader.read_u32()?)
        } else {
            None
        };

        let mut bitmap = None;
        let mut bitmap_width = None;
        let mut bitmap_height = None;
        let mut bitmap_left = 0i32;
        let mut bitmap_top = 0i32;
        if reader.read_bool()? {
            if version >= 5 {
                bitmap_left = reader.read_i32()?;
                bitmap_top = reader.read_i32()?;
            }
            bitmap_width = Some(reader.read_u32()?);
            bitmap_height = Some(reader.read_u32()?);
            let decoded = read_maybe_zlib(&mut reader)?;
            bitmap = Some(decoded);
        }

        let text = if version >= 7 {
            if reader.read_bool()? {
                Some(read_text_block(&mut reader, version)?)
            } else {
                None
            }
        } else {
            None
        };

        let has_bmp = bitmap.is_some();
        layers.push(CanvasLayerData {
            id: layer_id,
            name: layer_name,
            visible,
            opacity,
            locked,
            alpha_lock: false,
            clipping_mask,
            blend_mode,
            fill_color,
            bitmap,
            bitmap_width,
            bitmap_height,
            bitmap_left: if has_bmp { Some(bitmap_left) } else { None },
            bitmap_top: if has_bmp { Some(bitmap_top) } else { None },
            text,
            scene_3d: None,
            transform_source: None,
            is_group: false,
            parent_id: None,
            expanded: true,
        });
    }

    let perspective_guide = if version >= 9 {
        read_perspective_guide(&mut reader, width, height)?
    } else {
        PerspectiveGuideState::defaults(width, height)
    };

    let preview_bytes = if reader.read_bool()? {
        Some(read_maybe_zlib(&mut reader)?)
    } else {
        None
    };

    // 可选尾部扩展块：读取每图层 alpha_lock（旧版 .rin 无此尾部块，保持默认 false）
    if reader.remaining() >= 8 && reader.peek_bytes(4) == Some(b"ALCK") {
        let _ = reader.read_bytes(4)?;
        let count = reader.read_u32()? as usize;
        for i in 0..count {
            let locked_alpha = reader.read_bool()?;
            if let Some(layer) = layers.get_mut(i) {
                layer.alpha_lock = locked_alpha;
            }
        }
    }

    // 通用尾部 TLV 扩展块循环：tag (4B) + payload_len (u32 BE) + payload
    let mut timelapse_bundle = None;
    while reader.remaining() >= 8 {
        let tag = reader.read_bytes(4)?;
        let payload_len = reader.read_u32()? as usize;
        let payload = reader.read_bytes(payload_len)?;
        match tag {
            b"SC3D" => {
                read_scene_3d_chunk(payload, &mut layers)?;
            }
            b"LGRP" => {
                read_layer_groups_chunk(payload, &mut layers)?;
            }
            b"XFRM" => {
                let mut record = BigEndianReader::new(payload);
                if record.read_u16()? != 1 {
                    continue;
                }
                let index = record.read_u32()? as usize;
                if let Some(layer) = layers.get_mut(index).filter(|l| !l.is_group) {
                    let expected = record.read_u32()? as usize;
                    let data = read_limited_block(&mut record, expected as u64 + 1)?;
                    if data.len() != expected || record.remaining() != 0 {
                        return Err(FormatError::InvalidData("变换扩展块长度不匹配".into()));
                    }
                    layer.transform_source = Some(data);
                }
            }
            b"TLAP" => {
                if let Ok(bundle) =
                    crate::timelapse::TimelapseEmbeddedBundle::decode_tlv_payload(payload)
                {
                    timelapse_bundle = Some(bundle);
                }
            }
            _ => {
                // 遇到未来未知 4B 扩展块，按 payload_len 已安全跳过
            }
        }
    }

    Ok(ProjectDocument {
        id,
        name,
        settings,
        created_at_micros,
        updated_at_micros,
        layers,
        preview_bytes,
        path,
        perspective_guide: Some(perspective_guide),
        timelapse_bundle,
    })
}

/// 快速解码 `.rin` 摘要：跳过所有图层像素数据，不执行图层 zlib 解压。
pub fn decode_summary(
    bytes: &[u8],
    path: impl Into<String>,
    last_opened_micros: Option<i64>,
) -> Result<ProjectSummary> {
    let mut reader = BigEndianReader::new(bytes);
    reader.expect_magic(RIN_MAGIC)?;
    let version = reader.read_u16()?;
    ensure_supported_version(version)?;

    let id = reader.read_string()?;
    let name = reader.read_string()?;
    let _created_at = reader.read_i64()?;
    let updated_at_micros = reader.read_i64()?;

    let width = reader.read_f32()?;
    let height = reader.read_f32()?;
    let background_color = reader.read_u32()?;
    let creation_logic = if version >= 6 {
        CanvasCreationLogic::from_u8(reader.read_u8()?)
    } else {
        CanvasCreationLogic::MultiThread
    };

    let layer_count = reader.read_u32()? as usize;
    for _ in 0..layer_count {
        reader.skip_string()?; // layer id
        reader.skip_string()?; // layer name
        let _visible = reader.read_bool()?;
        let _opacity = reader.read_f32()?;
        let _locked = reader.read_bool()?;
        let _clipping = reader.read_bool()?;
        let _blend = reader.read_u8()?;

        if reader.read_bool()? {
            let _fill = reader.read_u32()?;
        }

        if reader.read_bool()? {
            if version >= 5 {
                let _left = reader.read_i32()?;
                let _top = reader.read_i32()?;
            }
            let _w = reader.read_u32()?;
            let _h = reader.read_u32()?;
            let _compression = reader.read_u8()?;
            let data_len = reader.read_u32()? as usize;
            reader.skip(data_len)?;
        }

        if version >= 7 && reader.read_bool()? {
            let _ = read_text_block(&mut reader, version)?;
        }
    }

    if version >= 9 {
        let _ = read_perspective_guide(&mut reader, width, height)?;
    }

    let preview_bytes = if reader.read_bool()? {
        Some(read_maybe_zlib(&mut reader)?)
    } else {
        None
    };

    Ok(ProjectSummary {
        id,
        name,
        path: path.into(),
        updated_at_micros,
        last_opened_micros: last_opened_micros.unwrap_or(updated_at_micros),
        settings: CanvasSettings {
            width,
            height,
            background_color,
            creation_logic,
        },
        preview_bytes,
    })
}

fn ensure_supported_version(version: u16) -> Result<()> {
    if !(RIN_MIN_VERSION..=RIN_CURRENT_VERSION).contains(&version) {
        return Err(FormatError::Unsupported(format!(
            "不支持的项目文件版本：{version}"
        )));
    }
    Ok(())
}

fn write_maybe_zlib(writer: &mut BigEndianWriter, raw: &[u8]) -> Result<()> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(raw)?;
    let compressed = encoder.finish()?;
    if compressed.len() < raw.len() {
        writer.write_u8(COMPRESSION_ZLIB);
        let len = u32::try_from(compressed.len())
            .map_err(|_| FormatError::InvalidData("压缩数据超出 u32 范围".into()))?;
        writer.write_u32(len);
        writer.write_bytes(&compressed);
    } else {
        writer.write_u8(COMPRESSION_RAW);
        let len = u32::try_from(raw.len())
            .map_err(|_| FormatError::InvalidData("原始数据超出 u32 范围".into()))?;
        writer.write_u32(len);
        writer.write_bytes(raw);
    }
    Ok(())
}

fn read_maybe_zlib(reader: &mut BigEndianReader<'_>) -> Result<Vec<u8>> {
    read_limited_block(reader, u64::MAX)
}

fn read_limited_block(reader: &mut BigEndianReader<'_>, limit: u64) -> Result<Vec<u8>> {
    let compression = reader.read_u8()?;
    let data_len = reader.read_u32()? as usize;
    let encoded = reader.read_bytes(data_len)?;
    match compression {
        COMPRESSION_ZLIB => {
            let mut decoder = ZlibDecoder::new(encoded).take(limit);
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|e| FormatError::InvalidData(format!("zlib 解压失败: {e}")))?;
            Ok(out)
        }
        COMPRESSION_RAW => Ok(encoded.to_vec()),
        other => Err(FormatError::Unsupported(format!(
            "未知的 .rin 压缩方式: {other}"
        ))),
    }
}

fn write_text_block(writer: &mut BigEndianWriter, text: &CanvasTextData) -> Result<()> {
    writer.write_f32(text.origin_x);
    writer.write_f32(text.origin_y);
    writer.write_f32(text.font_size);
    writer.write_f32(text.line_height);
    writer.write_f32(text.letter_spacing);
    writer.write_bool(text.max_width.is_some());
    if let Some(max_width) = text.max_width {
        writer.write_f32(max_width);
    }
    writer.write_u8(text.align as u8);
    writer.write_u8(text.orientation as u8);
    writer.write_bool(text.antialias);
    writer.write_bool(text.stroke_enabled);
    writer.write_f32(text.stroke_width);
    writer.write_u32(text.color);
    writer.write_u32(text.stroke_color);
    writer.write_string(&text.font_family)?;
    writer.write_string(&text.text)?;
    let mut flags = 0u8;
    if text.bold {
        flags |= 1 << 0;
    }
    if text.italic {
        flags |= 1 << 1;
    }
    if text.underline {
        flags |= 1 << 2;
    }
    if text.strikethrough {
        flags |= 1 << 3;
    }
    if text.box_height.is_some() {
        flags |= 1 << 4;
    }
    writer.write_u8(flags);
    if let Some(box_height) = text.box_height {
        writer.write_f32(box_height);
    }
    writer.write_f32(text.rotation_deg);
    Ok(())
}

fn read_text_block(reader: &mut BigEndianReader<'_>, version: u16) -> Result<CanvasTextData> {
    let origin_x = reader.read_f32()?;
    let origin_y = reader.read_f32()?;
    let font_size = reader.read_f32()?;
    let line_height = reader.read_f32()?;
    let spacing_field = reader.read_f32()?;
    let has_width = reader.read_bool()?;
    let max_width = if has_width {
        Some(reader.read_f32()?)
    } else {
        None
    };
    let align = CanvasTextAlign::from_u8(reader.read_u8()?);
    let orientation = CanvasTextOrientation::from_u8(reader.read_u8()?);
    let antialias = reader.read_bool()?;
    let stroke_enabled = reader.read_bool()?;
    let stroke_width = reader.read_f32()?;
    let color = reader.read_u32()?;
    let stroke_color = reader.read_u32()?;
    let font_family = reader.read_string()?;
    let text = reader.read_string()?;

    let (bold, italic, underline, strikethrough, box_height, rotation_deg) = if version >= 10 {
        let flags = reader.read_u8()?;
        let bold = (flags & (1 << 0)) != 0;
        let italic = (flags & (1 << 1)) != 0;
        let underline = (flags & (1 << 2)) != 0;
        let strikethrough = (flags & (1 << 3)) != 0;
        let box_height = if (flags & (1 << 4)) != 0 {
            Some(reader.read_f32()?)
        } else {
            None
        };
        let rotation_deg = reader.read_f32()?;
        (
            bold,
            italic,
            underline,
            strikethrough,
            box_height,
            rotation_deg,
        )
    } else {
        (false, false, false, false, None, 0.0)
    };

    let resolved_origin_x = if version < 8 {
        origin_x + spacing_field
    } else {
        origin_x
    };
    let letter_spacing = if version >= 8 { spacing_field } else { 0.0 };

    Ok(CanvasTextData {
        text,
        origin_x: resolved_origin_x,
        origin_y,
        font_size,
        font_family,
        color,
        line_height,
        letter_spacing,
        max_width,
        align,
        orientation,
        antialias,
        stroke_enabled,
        stroke_width,
        stroke_color,
        bold,
        italic,
        underline,
        strikethrough,
        rotation_deg,
        box_height,
    })
}

fn write_perspective_guide(writer: &mut BigEndianWriter, guide: Option<&PerspectiveGuideState>) {
    let Some(guide) = guide else {
        writer.write_bool(false);
        return;
    };
    writer.write_bool(true);
    writer.write_u8(guide.mode as u8);
    writer.write_bool(guide.enabled);
    writer.write_bool(guide.visible);
    writer.write_f32(guide.horizon_y);
    writer.write_f32(guide.vp1.x);
    writer.write_f32(guide.vp1.y);

    writer.write_bool(guide.vp2.is_some());
    if let Some(vp2) = guide.vp2 {
        writer.write_f32(vp2.x);
        writer.write_f32(vp2.y);
    }

    writer.write_bool(guide.vp3.is_some());
    if let Some(vp3) = guide.vp3 {
        writer.write_f32(vp3.x);
        writer.write_f32(vp3.y);
    }
    writer.write_f32(guide.snap_angle_tolerance_degrees);
}

fn read_perspective_guide(
    reader: &mut BigEndianReader<'_>,
    canvas_width: f32,
    canvas_height: f32,
) -> Result<PerspectiveGuideState> {
    if !reader.read_bool()? {
        return Ok(PerspectiveGuideState::defaults(canvas_width, canvas_height));
    }
    let mode = PerspectiveGuideMode::from_u8(reader.read_u8()?);
    let enabled = reader.read_bool()?;
    let visible = reader.read_bool()?;
    let horizon_y = reader.read_f32()?;
    let vp1 = PointF::new(reader.read_f32()?, reader.read_f32()?);
    let vp2 = if reader.read_bool()? {
        Some(PointF::new(reader.read_f32()?, reader.read_f32()?))
    } else {
        None
    };
    let vp3 = if reader.read_bool()? {
        Some(PointF::new(reader.read_f32()?, reader.read_f32()?))
    } else {
        None
    };
    let snap_angle_tolerance_degrees = reader.read_f32()?;
    Ok(PerspectiveGuideState {
        mode,
        enabled,
        visible,
        horizon_y,
        vp1,
        vp2,
        vp3,
        snap_angle_tolerance_degrees,
    })
}

fn write_opt_string(writer: &mut BigEndianWriter, value: Option<&str>) -> Result<()> {
    match value {
        Some(s) => {
            writer.write_bool(true);
            writer.write_string(s)?;
        }
        None => {
            writer.write_bool(false);
        }
    }
    Ok(())
}

fn read_opt_string(reader: &mut BigEndianReader<'_>) -> Result<Option<String>> {
    if reader.read_bool()? {
        Ok(Some(reader.read_string()?))
    } else {
        Ok(None)
    }
}

fn write_opt_maybe_zlib(writer: &mut BigEndianWriter, value: Option<&[u8]>) -> Result<()> {
    match value {
        Some(bytes) => {
            writer.write_bool(true);
            write_maybe_zlib(writer, bytes)?;
        }
        None => {
            writer.write_bool(false);
        }
    }
    Ok(())
}

fn read_opt_maybe_zlib(reader: &mut BigEndianReader<'_>) -> Result<Option<Vec<u8>>> {
    if reader.read_bool()? {
        Ok(Some(read_maybe_zlib(reader)?))
    } else {
        Ok(None)
    }
}

fn write_scene_3d_data(writer: &mut BigEndianWriter, data: &CanvasScene3dData) -> Result<()> {
    // 资产定位与兜底
    writer.write_string(&data.asset_id)?;
    write_opt_string(writer, data.plugin_id.as_deref())?;
    write_opt_string(writer, data.asset_rel_path.as_deref())?;
    write_opt_string(writer, data.asset_sha256.as_deref())?;
    writer.write_string(&data.asset_display_name)?;
    write_opt_maybe_zlib(writer, data.embedded_glb.as_deref())?;
    write_opt_maybe_zlib(writer, data.embedded_meta_json.as_deref())?;

    // 相机参数
    writer.write_f32(data.yaw_deg);
    writer.write_f32(data.pitch_deg);
    writer.write_f32(data.roll_deg);
    writer.write_f32(data.fov_deg);
    writer.write_f32(data.distance);
    writer.write_f32(data.pan_x);
    writer.write_f32(data.pan_y);
    writer.write_f32(data.model_scale);

    // 渲染与光照
    writer.write_u8(data.shading_mode);
    writer.write_u8(data.light_preset);
    writer.write_f32(data.light_azimuth_deg);
    writer.write_f32(data.light_elevation_deg);
    writer.write_bool(data.show_outline);
    writer.write_f32(data.outline_width);
    writer.write_bool(data.show_base_texture);
    writer.write_bool(data.show_shading);
    writer.write_bool(data.view_morph_enabled);
    writer.write_f32(data.view_morph_strength);

    // 作画参考线与对称
    writer.write_u8(data.guide_mode);
    writer.write_f32(data.guide_opacity);
    writer.write_bool(data.guide_above_paint);
    writer.write_bool(data.symmetry_x);

    // 多自绘子层
    writer.write_string(&data.active_paint_layer_id)?;
    let paint_count = u32::try_from(data.paint_layers.len())
        .map_err(|_| FormatError::InvalidData("3D 自绘子层数量超出 u32 范围".into()))?;
    writer.write_u32(paint_count);
    for paint_layer in &data.paint_layers {
        writer.write_string(&paint_layer.id)?;
        writer.write_string(&paint_layer.name)?;
        writer.write_bool(paint_layer.visible);
        writer.write_f32(paint_layer.opacity);
        writer.write_u32(paint_layer.width);
        writer.write_u32(paint_layer.height);
        write_maybe_zlib(writer, &paint_layer.rgba)?;
        writer.write_bool(paint_layer.locked);
        writer.write_bool(paint_layer.base_locked);
    }

    // V3 扩展：完整渲染参数 JSON、场景图元数据 JSON、本地内嵌附件 GLB
    write_opt_string(writer, data.params_json.as_deref())?;
    write_opt_string(writer, data.attachments_json.as_deref())?;
    let emb_att_count = u32::try_from(data.embedded_attachments.len())
        .map_err(|_| FormatError::InvalidData("3D 内嵌附件数量超出 u32 范围".into()))?;
    writer.write_u32(emb_att_count);
    for (node_id, glb) in &data.embedded_attachments {
        writer.write_string(node_id)?;
        write_maybe_zlib(writer, glb)?;
    }
    Ok(())
}

fn read_scene_3d_data(
    reader: &mut BigEndianReader<'_>,
    sub_version: u16,
) -> Result<CanvasScene3dData> {
    // 资产定位与兜底
    let asset_id = reader.read_string()?;
    let plugin_id = read_opt_string(reader)?;
    let asset_rel_path = read_opt_string(reader)?;
    let asset_sha256 = read_opt_string(reader)?;
    let asset_display_name = reader.read_string()?;
    let embedded_glb = read_opt_maybe_zlib(reader)?;
    let embedded_meta_json = read_opt_maybe_zlib(reader)?;

    // 相机参数
    let yaw_deg = reader.read_f32()?;
    let pitch_deg = reader.read_f32()?;
    let roll_deg = reader.read_f32()?;
    let fov_deg = reader.read_f32()?;
    let distance = reader.read_f32()?;
    let pan_x = reader.read_f32()?;
    let pan_y = reader.read_f32()?;
    let model_scale = reader.read_f32()?;

    // 渲染与光照
    let shading_mode = reader.read_u8()?;
    let light_preset = reader.read_u8()?;
    let light_azimuth_deg = reader.read_f32()?;
    let light_elevation_deg = reader.read_f32()?;
    let show_outline = reader.read_bool()?;
    let outline_width = reader.read_f32()?;
    let show_base_texture = reader.read_bool()?;
    let show_shading = if sub_version >= 2 {
        reader.read_bool()?
    } else {
        true
    };
    let view_morph_enabled = reader.read_bool()?;
    let view_morph_strength = reader.read_f32()?;

    // 作画参考线与对称
    let guide_mode = reader.read_u8()?;
    let guide_opacity = reader.read_f32()?;
    let guide_above_paint = reader.read_bool()?;
    let symmetry_x = reader.read_bool()?;

    // 多自绘子层
    let active_paint_layer_id = reader.read_string()?;
    let paint_count = reader.read_u32()? as usize;
    let mut paint_layers = Vec::with_capacity(paint_count.min(256));
    for _ in 0..paint_count {
        let id = reader.read_string()?;
        let name = reader.read_string()?;
        let visible = reader.read_bool()?;
        let opacity = reader.read_f32()?;
        let width = reader.read_u32()?;
        let height = reader.read_u32()?;
        let rgba = read_maybe_zlib(reader)?;
        let (locked, base_locked) = if sub_version >= 3 {
            (reader.read_bool()?, reader.read_bool()?)
        } else {
            (false, false)
        };
        paint_layers.push(CanvasScene3dPaintLayer {
            id,
            name,
            visible,
            opacity,
            locked,
            base_locked,
            width,
            height,
            rgba,
        });
    }

    let (params_json, attachments_json, embedded_attachments) = if sub_version >= 3 {
        let pj = read_opt_string(reader)?;
        let aj = read_opt_string(reader)?;
        let emb_count = reader.read_u32()? as usize;
        let mut embs = Vec::with_capacity(emb_count.min(64));
        for _ in 0..emb_count {
            let node_id = reader.read_string()?;
            let glb = read_maybe_zlib(reader)?;
            embs.push((node_id, glb));
        }
        (pj, aj, embs)
    } else {
        (None, None, Vec::new())
    };

    Ok(CanvasScene3dData {
        asset_id,
        plugin_id,
        asset_rel_path,
        asset_sha256,
        asset_display_name,
        embedded_glb,
        embedded_meta_json,
        yaw_deg,
        pitch_deg,
        roll_deg,
        fov_deg,
        distance,
        pan_x,
        pan_y,
        model_scale,
        shading_mode,
        light_preset,
        light_azimuth_deg,
        light_elevation_deg,
        show_outline,
        outline_width,
        show_base_texture,
        show_shading,
        view_morph_enabled,
        view_morph_strength,
        guide_mode,
        guide_opacity,
        guide_above_paint,
        symmetry_x,
        active_paint_layer_id,
        paint_layers,
        params_json,
        attachments_json,
        embedded_attachments,
    })
}

fn write_scene_3d_chunk(writer: &mut BigEndianWriter, layers: &[CanvasLayerData]) -> Result<()> {
    let entries: Vec<(u32, &CanvasScene3dData)> = layers
        .iter()
        .enumerate()
        .filter_map(|(idx, layer)| layer.scene_3d.as_ref().map(|scene| (idx as u32, scene)))
        .collect();
    let count = u32::try_from(entries.len())
        .map_err(|_| FormatError::InvalidData("3D 图层数量超出 u32 范围".into()))?;

    let mut payload_writer = BigEndianWriter::new();
    payload_writer.write_u16(SCENE_3D_CHUNK_VERSION);
    payload_writer.write_u32(count);
    for (layer_index, scene) in entries {
        payload_writer.write_u32(layer_index);
        write_scene_3d_data(&mut payload_writer, scene)?;
    }

    let payload = payload_writer.into_bytes();
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| FormatError::InvalidData("3D 扩展块长度超出 u32 范围".into()))?;
    writer.write_bytes(SCENE_3D_CHUNK_TAG);
    writer.write_u32(payload_len);
    writer.write_bytes(&payload);
    Ok(())
}

fn read_scene_3d_chunk(payload: &[u8], layers: &mut [CanvasLayerData]) -> Result<()> {
    let mut reader = BigEndianReader::new(payload);
    let sub_version = reader.read_u16()?;
    if !(1..=SCENE_3D_CHUNK_VERSION).contains(&sub_version) {
        return Err(FormatError::Unsupported(format!(
            "不支持的 3D 图层扩展块版本：{sub_version}"
        )));
    }
    let count = reader.read_u32()? as usize;
    for _ in 0..count {
        let layer_index = reader.read_u32()? as usize;
        let scene = read_scene_3d_data(&mut reader, sub_version)?;
        if let Some(layer) = layers.get_mut(layer_index) {
            layer.scene_3d = Some(scene);
        }
    }
    Ok(())
}

const LAYER_GROUPS_CHUNK_TAG: &[u8; 4] = b"LGRP";
const LAYER_GROUPS_CHUNK_VERSION: u16 = 1;

fn write_layer_groups_chunk(writer: &mut BigEndianWriter, layers: &[CanvasLayerData]) -> Result<()> {
    let count = u32::try_from(layers.len())
        .map_err(|_| FormatError::InvalidData("图层数量超出 u32 范围".into()))?;
    let mut payload_writer = BigEndianWriter::new();
    payload_writer.write_u16(LAYER_GROUPS_CHUNK_VERSION);
    payload_writer.write_u32(count);
    for layer in layers {
        let mut flags: u8 = 0;
        if layer.is_group {
            flags |= 0x01;
        }
        if layer.expanded {
            flags |= 0x02;
        }
        if layer.parent_id.is_some() {
            flags |= 0x04;
        }
        payload_writer.write_u8(flags);
        if let Some(ref parent_id) = layer.parent_id {
            payload_writer.write_string(parent_id)?;
        }
    }
    let payload = payload_writer.into_bytes();
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| FormatError::InvalidData("图层分组扩展块长度超出 u32 范围".into()))?;
    writer.write_bytes(LAYER_GROUPS_CHUNK_TAG);
    writer.write_u32(payload_len);
    writer.write_bytes(&payload);
    Ok(())
}

fn read_layer_groups_chunk(payload: &[u8], layers: &mut [CanvasLayerData]) -> Result<()> {
    let mut reader = BigEndianReader::new(payload);
    let sub_version = reader.read_u16()?;
    if !(1..=LAYER_GROUPS_CHUNK_VERSION).contains(&sub_version) {
        return Err(FormatError::Unsupported(format!(
            "不支持的图层分组扩展块版本：{sub_version}"
        )));
    }
    let count = reader.read_u32()? as usize;
    for idx in 0..count {
        let flags = reader.read_u8()?;
        let is_group = (flags & 0x01) != 0;
        let expanded = (flags & 0x02) != 0;
        let has_parent = (flags & 0x04) != 0;
        let parent_id = if has_parent {
            let pid = reader.read_string()?;
            if pid.is_empty() { None } else { Some(pid) }
        } else {
            None
        };
        if let Some(layer) = layers.get_mut(idx) {
            layer.is_group = is_group;
            layer.expanded = expanded;
            layer.parent_id = parent_id;
        }
    }
    Ok(())
}

struct BigEndianWriter {
    buf: Vec<u8>,
}

impl BigEndianWriter {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn write_bool(&mut self, v: bool) {
        self.write_u8(if v { 1 } else { 0 });
    }

    fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_string(&mut self, s: &str) -> Result<()> {
        let bytes = s.as_bytes();
        let len = u32::try_from(bytes.len())
            .map_err(|_| FormatError::InvalidData("字符串长度超出 u32 范围".into()))?;
        self.write_u32(len);
        self.write_bytes(bytes);
        Ok(())
    }

    fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

struct BigEndianReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> BigEndianReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset)
    }

    fn peek_bytes(&self, len: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(len)?;
        if end <= self.bytes.len() {
            Some(&self.bytes[self.offset..end])
        } else {
            None
        }
    }

    fn expect_magic(&mut self, expected: &[u8]) -> Result<()> {
        let actual = self
            .read_bytes(expected.len())
            .map_err(|_| FormatError::InvalidData("项目文件头部损坏".into()))?;
        if actual != expected {
            return Err(FormatError::InvalidData("项目文件头部不匹配".into()));
        }
        Ok(())
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| FormatError::InvalidData("项目文件长度溢出".into()))?;
        if end > self.bytes.len() {
            return Err(FormatError::InvalidData("项目文件结构不完整".into()));
        }
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    fn skip(&mut self, len: usize) -> Result<()> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| FormatError::InvalidData("项目文件长度溢出".into()))?;
        if end > self.bytes.len() {
            return Err(FormatError::InvalidData("项目文件结构不完整".into()));
        }
        self.offset = end;
        Ok(())
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read_u8()? != 0)
    }

    fn read_u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Result<i32> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i64(&mut self) -> Result<i64> {
        let b = self.read_bytes(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_f32(&mut self) -> Result<f32> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_string(&mut self) -> Result<String> {
        let len = self.read_u32()? as usize;
        if len == 0 {
            return Ok(String::new());
        }
        let b = self.read_bytes(len)?;
        String::from_utf8(b.to_vec())
            .map_err(|e| FormatError::InvalidData(format!("无效的 UTF-8 字符串: {e}")))
    }

    fn skip_string(&mut self) -> Result<()> {
        let len = self.read_u32()? as usize;
        self.skip(len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rin_alpha_lock_binary_and_serde_backward_compat() {
        let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "AlphaLock Test");
        doc.layers[1].alpha_lock = true;

        let encoded = encode(&doc).expect("encode .rin with alpha_lock");
        let decoded = decode(&encoded, None).expect("decode .rin with alpha_lock");
        assert!(!decoded.layers[0].alpha_lock);
        assert!(decoded.layers[1].alpha_lock);

        let summary = decode_summary(&encoded, "/tmp/a.rin", None).expect("decode_summary");
        assert_eq!(summary.name, "AlphaLock Test");

        // JSON 缺省 alpha_lock 时反序列化向后兼容
        let legacy_json = r#"{
            "id": "l1",
            "name": "Layer 1",
            "visible": true,
            "opacity": 1.0,
            "locked": false,
            "clipping_mask": false,
            "blend_mode": "Normal",
            "fill_color": null,
            "bitmap": null,
            "bitmap_width": null,
            "bitmap_height": null,
            "bitmap_left": null,
            "bitmap_top": null,
            "text": null
        }"#;
        let parsed: CanvasLayerData = serde_json::from_str(legacy_json).expect("legacy json");
        assert!(!parsed.alpha_lock);
        assert!(parsed.scene_3d.is_none());
        assert!(parsed.transform_source.is_none());
    }

    #[test]
    fn rin_transform_sources_are_optional_and_independent_per_layer() {
        let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "Ink");
        let legacy = encode(&doc).unwrap();
        assert!(!legacy.windows(4).any(|tag| tag == b"XFRM"));
        doc.layers[0].transform_source = Some(vec![3; 1024]);
        doc.layers[1].transform_source = Some(vec![7, 12, 13]);
        let mut bytes = encode(&doc).unwrap();
        assert_eq!(&bytes[..legacy.len()], legacy);
        assert_eq!(decode(&bytes, None).unwrap(), doc);
        assert_eq!(decode_summary(&bytes, "ink.rin", None).unwrap().name, "Ink");
        // Unknown record versions and unknown tags skip exactly one layer.
        let start = legacy.len();
        bytes[start + 9] = 99;
        doc.layers[0].transform_source = None;
        assert_eq!(decode(&bytes, None).unwrap(), doc);
        bytes[start..start + 4].copy_from_slice(b"NEW1");
        assert_eq!(decode(&bytes, None).unwrap(), doc);
        bytes[start..start + 4].copy_from_slice(b"XFRM");
        bytes[start + 9] = 1;
        bytes[start + 14..start + 18].copy_from_slice(&8u32.to_be_bytes());
        assert!(decode(&bytes, None).is_err());
    }

    #[test]
    fn rin_pure_2d_document_omits_sc3d_chunk() {
        let doc = ProjectDocument::new_project(CanvasSettings::default(), "Pure 2D");
        let encoded = encode(&doc).expect("encode pure 2D .rin");
        assert!(
            !encoded.windows(4).any(|w| w == b"SC3D"),
            "纯 2D 文档不应写出 SC3D 扩展块"
        );
        let decoded = decode(&encoded, None).expect("decode pure 2D .rin");
        assert_eq!(decoded, doc);

        let summary = decode_summary(&encoded, "/tmp/pure2d.rin", None).expect("decode_summary");
        assert_eq!(summary.name, "Pure 2D");
    }

    #[test]
    fn rin_scene_3d_roundtrip_with_alck_and_unknown_tlv() {
        let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "Scene3D Project");
        doc.preview_bytes = Some(vec![
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3,
        ]);
        // 在背景层之上开启 alpha_lock，确保 ALCK 与 SC3D 共存
        doc.layers[1].alpha_lock = true;

        // 1) 插件引用模式 3D 图层（embedded_glb = None，多自绘子层含全透明与彩色像素）
        let transparent_rgba = vec![0u8; 8 * 8 * 4];
        let mut colored_rgba = vec![0u8; 16 * 16 * 4];
        for (i, px) in colored_rgba.chunks_exact_mut(4).enumerate() {
            px[0] = ((i * 7) % 256) as u8;
            px[1] = ((i * 13) % 256) as u8;
            px[2] = ((i * 29) % 256) as u8;
            px[3] = if i % 3 == 0 { 0 } else { 220 };
        }
        let mut plugin_3d_layer = CanvasLayerData::new("layer_3d_plugin", "3D 头模（插件）");
        plugin_3d_layer.alpha_lock = true;
        plugin_3d_layer.scene_3d = Some(CanvasScene3dData {
            asset_id: "anime_head_v1".into(),
            plugin_id: Some("com.aimessoft.head3d".into()),
            asset_rel_path: Some("models/anime_head_v1.glb".into()),
            asset_sha256: Some(
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
            ),
            asset_display_name: "日系标准头模".into(),
            embedded_glb: None,
            embedded_meta_json: None,
            yaw_deg: -22.5,
            pitch_deg: 11.25,
            roll_deg: 3.5,
            fov_deg: 38.0,
            distance: 2.75,
            pan_x: -0.15,
            pan_y: 0.25,
            model_scale: 1.12,
            shading_mode: 2,
            light_preset: 1,
            light_azimuth_deg: 45.0,
            light_elevation_deg: 32.5,
            show_outline: true,
            outline_width: 1.75,
            show_base_texture: true,
            show_shading: true,
            view_morph_enabled: true,
            view_morph_strength: 0.65,
            guide_mode: 3,
            guide_opacity: 0.72,
            guide_above_paint: true,
            symmetry_x: true,
            active_paint_layer_id: "paint_lineart".into(),
            paint_layers: vec![
                CanvasScene3dPaintLayer {
                    id: "paint_base".into(),
                    name: "底色透明层".into(),
                    visible: true,
                    opacity: 0.85,
                    locked: true,
                    base_locked: true,
                    width: 8,
                    height: 8,
                    rgba: transparent_rgba,
                },
                CanvasScene3dPaintLayer {
                    id: "paint_lineart".into(),
                    name: "五官草稿".into(),
                    visible: false,
                    opacity: 1.0,
                    locked: false,
                    base_locked: false,
                    width: 16,
                    height: 16,
                    rgba: colored_rgba,
                },
            ],
            params_json: Some(r#"{"face_mixer":{"chibi":0.5}}"#.into()),
            attachments_json: Some(r#"{"show_parent_figure_head":false,"nodes":[]}"#.into()),
            embedded_attachments: vec![("att_1".into(), vec![1, 2, 3, 4])],
        });

        // 2) 本地嵌入式 .glb 模式 3D 图层（embedded_glb & embedded_meta_json 非空）
        let fake_glb = [b"glTF".as_slice(), &[2, 0, 0, 0], &[0xAB; 512]].concat();
        let fake_meta = br#"{"schema":1,"unit":"meter","rig":"none"}"#.to_vec();
        let mut embedded_3d_layer = CanvasLayerData::new("layer_3d_local", "本地导入手办");
        embedded_3d_layer.scene_3d = Some(CanvasScene3dData {
            asset_id: "local_figure_01".into(),
            plugin_id: None,
            asset_rel_path: None,
            asset_sha256: Some(
                "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210".into(),
            ),
            asset_display_name: "本地手办.glb".into(),
            embedded_glb: Some(fake_glb),
            embedded_meta_json: Some(fake_meta),
            yaw_deg: 180.0,
            pitch_deg: -15.0,
            roll_deg: 0.0,
            fov_deg: 50.0,
            distance: 4.2,
            pan_x: 0.0,
            pan_y: -0.05,
            model_scale: 0.9,
            shading_mode: 0,
            light_preset: 3,
            light_azimuth_deg: -120.0,
            light_elevation_deg: 60.0,
            show_outline: false,
            outline_width: 0.0,
            show_base_texture: false,
            show_shading: false,
            view_morph_enabled: false,
            view_morph_strength: 0.0,
            guide_mode: 1,
            guide_opacity: 0.4,
            guide_above_paint: false,
            symmetry_x: false,
            active_paint_layer_id: "paint_only".into(),
            paint_layers: vec![CanvasScene3dPaintLayer {
                id: "paint_only".into(),
                name: "细节".into(),
                visible: true,
                opacity: 0.95,
                locked: false,
                base_locked: false,
                width: 2,
                height: 2,
                rgba: vec![
                    255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 64, 255, 255, 255, 0,
                ],
            }],
            params_json: None,
            attachments_json: None,
            embedded_attachments: Vec::new(),
        });

        doc.layers.push(plugin_3d_layer);
        doc.layers.push(embedded_3d_layer);

        let encoded = encode(&doc).expect("encode .rin with SC3D + ALCK");
        assert!(encoded.windows(4).any(|w| w == b"ALCK"));
        assert!(encoded.windows(4).any(|w| w == b"SC3D"));

        let decoded = decode(&encoded, None).expect("decode .rin with SC3D + ALCK");
        assert_eq!(decoded, doc);

        // `decode_summary` 不受 SC3D 扩展块影响
        let summary = decode_summary(&encoded, "/tmp/scene3d.rin", Some(12345))
            .expect("decode_summary with SC3D");
        assert_eq!(summary.id, doc.id);
        assert_eq!(summary.name, "Scene3D Project");
        assert_eq!(summary.preview_bytes, doc.preview_bytes);
        assert_eq!(summary.last_opened_micros, 12345);

        // 尾部追加未知 TLV 扩展块时应能安全跳过并完整还原
        let mut with_unknown = encoded.clone();
        with_unknown.extend_from_slice(b"FUTR");
        with_unknown.extend_from_slice(&5u32.to_be_bytes());
        with_unknown.extend_from_slice(&[1, 2, 3, 4, 5]);
        let decoded_with_unknown =
            decode(&with_unknown, None).expect("decode .rin with trailing unknown TLV");
        assert_eq!(decoded_with_unknown, doc);
    }

    #[test]
    fn scene_3d_chunk_v1_backward_compat_defaults_show_shading_true() {
        let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "Scene3D V1 Compat");
        let mut layer = CanvasLayerData::new("layer_3d_v1", "旧版3D层");
        layer.scene_3d = Some(CanvasScene3dData {
            asset_id: "anime_head_v1".into(),
            plugin_id: Some("anime-head-3d".into()),
            asset_rel_path: Some("anime_female_head.glb".into()),
            asset_sha256: None,
            asset_display_name: "旧版人头".into(),
            embedded_glb: None,
            embedded_meta_json: None,
            yaw_deg: 15.0,
            pitch_deg: -5.0,
            roll_deg: 0.0,
            fov_deg: 35.0,
            distance: 2.6,
            pan_x: 0.0,
            pan_y: 0.0,
            model_scale: 1.0,
            shading_mode: 0,
            light_preset: 1,
            light_azimuth_deg: 36.0,
            light_elevation_deg: 28.0,
            show_outline: true,
            outline_width: 1.35,
            show_base_texture: false,
            show_shading: true,
            view_morph_enabled: true,
            view_morph_strength: 1.0,
            guide_mode: 1,
            guide_opacity: 0.65,
            guide_above_paint: true,
            symmetry_x: false,
            active_paint_layer_id: "sub_0".into(),
            paint_layers: vec![CanvasScene3dPaintLayer {
                id: "sub_0".into(),
                name: "草稿".into(),
                visible: true,
                opacity: 1.0,
                locked: false,
                base_locked: false,
                width: 2,
                height: 2,
                rgba: vec![0u8; 16],
            }],
            params_json: None,
            attachments_json: None,
            embedded_attachments: Vec::new(),
        });
        doc.layers.push(layer);

        // 先用无 SC3D 的基线文档编码，再手工拼入严格 v1 格式（无 show_shading 字节）的 SC3D 块
        let mut base_doc = doc.clone();
        base_doc.layers.last_mut().unwrap().scene_3d = None;
        let mut encoded_v1 = encode(&base_doc).expect("encode base .rin");

        let s = doc.layers.last().unwrap().scene_3d.as_ref().unwrap();
        let mut payload = BigEndianWriter::new();
        payload.write_u16(1); // sub_version = 1
        payload.write_u32(1); // count = 1
        payload.write_u32((doc.layers.len() - 1) as u32);
        payload.write_string(&s.asset_id).unwrap();
        write_opt_string(&mut payload, s.plugin_id.as_deref()).unwrap();
        write_opt_string(&mut payload, s.asset_rel_path.as_deref()).unwrap();
        write_opt_string(&mut payload, s.asset_sha256.as_deref()).unwrap();
        payload.write_string(&s.asset_display_name).unwrap();
        write_opt_maybe_zlib(&mut payload, s.embedded_glb.as_deref()).unwrap();
        write_opt_maybe_zlib(&mut payload, s.embedded_meta_json.as_deref()).unwrap();
        payload.write_f32(s.yaw_deg);
        payload.write_f32(s.pitch_deg);
        payload.write_f32(s.roll_deg);
        payload.write_f32(s.fov_deg);
        payload.write_f32(s.distance);
        payload.write_f32(s.pan_x);
        payload.write_f32(s.pan_y);
        payload.write_f32(s.model_scale);
        payload.write_u8(s.shading_mode);
        payload.write_u8(s.light_preset);
        payload.write_f32(s.light_azimuth_deg);
        payload.write_f32(s.light_elevation_deg);
        payload.write_bool(s.show_outline);
        payload.write_f32(s.outline_width);
        payload.write_bool(s.show_base_texture);
        // v1 不写 show_shading，直接写 view_morph_enabled
        payload.write_bool(s.view_morph_enabled);
        payload.write_f32(s.view_morph_strength);
        payload.write_u8(s.guide_mode);
        payload.write_f32(s.guide_opacity);
        payload.write_bool(s.guide_above_paint);
        payload.write_bool(s.symmetry_x);
        payload.write_string(&s.active_paint_layer_id).unwrap();
        payload.write_u32(s.paint_layers.len() as u32);
        for pl in &s.paint_layers {
            payload.write_string(&pl.id).unwrap();
            payload.write_string(&pl.name).unwrap();
            payload.write_bool(pl.visible);
            payload.write_f32(pl.opacity);
            payload.write_u32(pl.width);
            payload.write_u32(pl.height);
            write_maybe_zlib(&mut payload, &pl.rgba).unwrap();
        }
        let payload_bytes = payload.into_bytes();
        encoded_v1.extend_from_slice(SCENE_3D_CHUNK_TAG);
        encoded_v1.extend_from_slice(&(payload_bytes.len() as u32).to_be_bytes());
        encoded_v1.extend_from_slice(&payload_bytes);

        let decoded = decode(&encoded_v1, None).expect("decode v1 SC3D .rin");
        let decoded_s3d = decoded
            .layers
            .last()
            .and_then(|l| l.scene_3d.as_ref())
            .expect("decoded v1 scene_3d");
        assert!(
            decoded_s3d.show_shading,
            "v1 SC3D 应默认 show_shading == true"
        );
        assert!(!decoded_s3d.show_base_texture);
        assert_eq!(decoded, doc);
    }
}
