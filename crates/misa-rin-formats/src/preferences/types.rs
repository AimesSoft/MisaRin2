use serde::{Deserialize, Serialize};

use super::{
    BUCKET_PATTERN_DEFAULT_DENSITY, BUCKET_PATTERN_DEFAULT_SIZE,
    BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG, BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE,
    SCATTER_DEFAULT_ASPECT_RATIO, SCATTER_DEFAULT_DENSITY, SCATTER_DEFAULT_OPACITY_JITTER,
    SCATTER_DEFAULT_PARTICLE_SIZE, SCATTER_DEFAULT_ROTATION_JITTER, SCATTER_DEFAULT_SIZE_JITTER,
    SCATTER_DEFAULT_WIDTH, SPRAY_SCREENTONE_DEFAULT_ANGLE, SPRAY_SCREENTONE_DEFAULT_SPACING,
};

/// 主题模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ThemeMode {
    Light = 0,
    #[default]
    Dark = 1,
    System = 2,
}

impl ThemeMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Light,
            1 => Self::Dark,
            _ => Self::System,
        }
    }
}

/// 界面语言覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum LocaleOverride {
    En = 1,
    Ja = 2,
    Ko = 3,
    ZhCn = 4,
    ZhTw = 5,
}

impl LocaleOverride {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::En),
            2 => Some(Self::Ja),
            3 => Some(Self::Ko),
            4 => Some(Self::ZhCn),
            5 => Some(Self::ZhTw),
            _ => None,
        }
    }

    pub fn encode(opt: Option<Self>) -> u8 {
        match opt {
            None => 0,
            Some(v) => v as u8,
        }
    }

    pub fn language_tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::ZhCn => "zh_CN",
            Self::ZhTw => "zh_TW",
        }
    }
}

/// 旧版模拟压感轮廓。保留二进制偏好设置中的原始字段，绘制时不再使用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum StrokePressureProfile {
    TaperEnds = 0,
    TaperCenter = 1,
    #[default]
    Auto = 2,
}

impl StrokePressureProfile {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::TaperEnds,
            1 => Self::TaperCenter,
            _ => Self::Auto,
        }
    }
}

/// 笔刷线宽滑块量程档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum PenStrokeSliderRange {
    #[default]
    Compact = 0,
    Medium = 1,
    Full = 2,
    Huge = 3,
}

impl PenStrokeSliderRange {
    pub fn bounds(self) -> (f64, f64) {
        match self {
            Self::Compact => (1.0, 60.0),
            Self::Medium => (1.0, 500.0),
            Self::Full => (1.0, 1000.0),
            Self::Huge => (1.0, 5000.0),
        }
    }

    pub fn clamp(self, value: f64) -> f64 {
        let (min, max) = self.bounds();
        value.clamp(min, max)
    }

    pub fn next(self) -> Self {
        match self {
            Self::Compact => Self::Medium,
            Self::Medium => Self::Full,
            Self::Full => Self::Huge,
            Self::Huge => Self::Compact,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Compact,
            1 => Self::Medium,
            2 => Self::Full,
            3 => Self::Huge,
            _ => Self::Full,
        }
    }
}

/// 油漆桶吞噬色线模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum BucketSwallowColorLineMode {
    #[default]
    All = 0,
    Red = 1,
    Green = 2,
    Blue = 3,
}

impl BucketSwallowColorLineMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::All,
            1 => Self::Red,
            2 => Self::Green,
            3 => Self::Blue,
            _ => Self::All,
        }
    }
}

/// 油漆桶填充纹理模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum BucketTexturePreference {
    #[default]
    Solid = 0,
    Screentone = 1,
    MangaGrid = 2,
    Plaid = 3,
}

impl BucketTexturePreference {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Screentone,
            2 => Self::MangaGrid,
            3 => Self::Plaid,
            _ => Self::Solid,
        }
    }
}

/// 油漆桶格纹着色模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum PlaidColorModePreference {
    #[default]
    PresetFull = 0,
    TransparentOverlay = 1,
    ForegroundDerived = 2,
}

impl PlaidColorModePreference {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::TransparentOverlay,
            2 => Self::ForegroundDerived,
            _ => Self::PresetFull,
        }
    }
}

pub(super) fn default_bucket_pattern_size() -> f64 {
    BUCKET_PATTERN_DEFAULT_SIZE
}

pub(super) fn default_bucket_pattern_density() -> u8 {
    BUCKET_PATTERN_DEFAULT_DENSITY
}

pub(super) fn default_bucket_plaid_tile_size() -> f64 {
    BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE
}

pub(super) fn default_bucket_plaid_angle_deg() -> f64 {
    BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG
}

pub(super) fn default_bucket_plaid_twill() -> bool {
    true
}

/// 喷枪纹理类型（纯色 / 网点纸）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum SprayTexturePreference {
    #[default]
    Solid = 0,
    Screentone = 1,
}

impl SprayTexturePreference {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Screentone,
            _ => Self::Solid,
        }
    }
}

/// 散布纹理类型（圆形 / 树叶）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ScatterTexturePreference {
    #[default]
    Circle = 0,
    Leaf = 1,
}

impl ScatterTexturePreference {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Leaf,
            _ => Self::Circle,
        }
    }
}

pub(super) fn default_spray_flow() -> u8 {
    100
}

pub(super) fn default_spray_screentone_spacing() -> f64 {
    SPRAY_SCREENTONE_DEFAULT_SPACING
}

pub(super) fn default_spray_screentone_angle() -> u8 {
    SPRAY_SCREENTONE_DEFAULT_ANGLE
}

pub(super) fn default_scatter_stroke_width() -> f64 {
    SCATTER_DEFAULT_WIDTH
}

pub(super) fn default_scatter_slider_range() -> PenStrokeSliderRange {
    PenStrokeSliderRange::Huge
}

pub(super) fn default_scatter_particle_size() -> u8 {
    SCATTER_DEFAULT_PARTICLE_SIZE
}

pub(super) fn default_scatter_density() -> u8 {
    SCATTER_DEFAULT_DENSITY
}

pub(super) fn default_scatter_size_jitter() -> u8 {
    SCATTER_DEFAULT_SIZE_JITTER
}

pub(super) fn default_scatter_rotation_jitter() -> u8 {
    SCATTER_DEFAULT_ROTATION_JITTER
}

pub(super) fn default_scatter_opacity_jitter() -> u8 {
    SCATTER_DEFAULT_OPACITY_JITTER
}

pub(super) fn default_scatter_aspect_ratio() -> u8 {
    SCATTER_DEFAULT_ASPECT_RATIO
}

/// 形状工具绘制起点。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ShapeOriginPreference {
    #[default]
    TopLeft = 0,
    Center = 1,
}

impl ShapeOriginPreference {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Center,
            _ => Self::TopLeft,
        }
    }
}

/// 液化的空间变形方式。编号同时用于二进制偏好设置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum LiquifyMode {
    #[default]
    Push = 0,
    Expand = 1,
    Pinch = 2,
    TwirlClockwise = 3,
    TwirlCounterclockwise = 4,
    Restore = 5,
}

impl LiquifyMode {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Expand,
            2 => Self::Pinch,
            3 => Self::TwirlClockwise,
            4 => Self::TwirlCounterclockwise,
            5 => Self::Restore,
            _ => Self::Push,
        }
    }
}

/// Captured with a stroke so playback never inherits the current toolbar mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiquifyOptions {
    pub mode: LiquifyMode,
    pub size_pressure: bool,
    pub strength_pressure: bool,
}

impl Default for LiquifyOptions {
    fn default() -> Self {
        Self {
            mode: LiquifyMode::Push,
            size_pressure: true,
            strength_pressure: true,
        }
    }
}

/// 喷枪模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum SprayMode {
    #[default]
    Smudge = 0,
    Splatter = 1,
}

impl SprayMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Splatter,
            _ => Self::Smudge,
        }
    }
}

/// 工作区布局风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum WorkspaceLayoutPreference {
    #[default]
    Floating = 0,
    Sai2 = 1,
    Csp = 2,
}

impl WorkspaceLayoutPreference {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Sai2,
            2 => Self::Csp,
            _ => Self::Floating,
        }
    }
}

/// 画布渲染后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum CanvasBackend {
    #[default]
    RustWgpu = 0,
}

impl CanvasBackend {
    pub fn from_u8(_v: u8) -> Self {
        Self::RustWgpu
    }
}

pub(super) fn default_selection_pen_pressure_enabled() -> bool {
    true
}

pub(super) fn default_brush_cursor_follows_pressure() -> bool {
    true
}

pub(super) fn default_grab_stroke_width() -> f64 {
    86.0
}

pub(super) fn default_lasso_mask_enabled() -> bool {
    true
}

pub use misa_rin_engine::api::bucket_fill::EncloseTarget;

#[derive(Serialize, Deserialize)]
#[serde(remote = "EncloseTarget")]
pub(super) enum TargetRepr {
    WhiteOrTransparent,
    Transparent,
    White,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum EncloseMode {
    #[default]
    Enclose = 0,
    Cross = 1,
}

/// Separate from the point bucket. A new empty layer normally samples
/// the visible linework above it, including pale antialiased pencil lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EncloseFillPreferences {
    pub mode: EncloseMode,
    pub ignore_exterior: bool,
    #[serde(with = "TargetRepr")]
    pub target: EncloseTarget,
    pub tolerance: u8,
    pub gap: u8,
    pub expand: i8,
    pub antialias: u8,
    pub all_layers: bool,
    pub canvas_edge: bool,
}

impl Default for EncloseFillPreferences {
    fn default() -> Self {
        Self {
            mode: EncloseMode::Enclose,
            ignore_exterior: true,
            target: EncloseTarget::WhiteOrTransparent,
            tolerance: 20,
            gap: 20,
            expand: 0,
            antialias: 2,
            all_layers: true,
            canvas_edge: true,
        }
    }
}

impl EncloseFillPreferences {
    pub(super) fn sanitize(&mut self) {
        self.gap = self.gap.min(64);
        self.expand = self.expand.clamp(-16, 16);
        self.antialias = self.antialias.min(9);
    }
}
