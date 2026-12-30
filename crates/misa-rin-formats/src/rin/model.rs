use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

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

