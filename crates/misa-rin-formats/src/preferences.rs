//! `app_preferences.rinconfig` v58 二进制偏好设置持久化（向后兼容 v1–v57）。
//!
//! 对照原 Dart `lib/app/preferences/{app_preferences.dart, app_preferences_defaults.dart,
//! app_preferences_models.dart, app_preferences_codec.dart, app_preferences_loader.dart,
//! app_preferences_saver.dart}` 1:1 实现。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[cfg(not(target_family = "wasm"))]
use crate::FormatError;
use crate::Result;
use crate::brush_library::BrushShape;

/// 偏好设置目录名。
pub const PREFERENCES_FOLDER_NAME: &str = "MisaRin";
/// 偏好设置文件名。
pub const PREFERENCES_FILE_NAME: &str = "app_preferences.rinconfig";
/// 外观调优伴生 JSON 文件名（独立于 v45 75 字节二进制布局）。
pub const APPEARANCE_TUNING_FILE_NAME: &str = "appearance_tuning.json";
/// 当前偏好设置二进制格式版本。
pub const PREFERENCES_VERSION: u8 = 58;
/// v45 编码后的固定字节长度（历史兼容常量）。
pub const PREFERENCES_V45_BYTE_LEN: usize = 75;
/// v46 编码后的固定字节长度（历史兼容常量）。
pub const PREFERENCES_V46_BYTE_LEN: usize = 76;
/// v47 编码后的固定字节长度（历史兼容常量）。
pub const PREFERENCES_V47_BYTE_LEN: usize = 77;
/// v48 编码后的固定字节长度（历史兼容常量）。
pub const PREFERENCES_V48_BYTE_LEN: usize = 78;
/// v49 编码后的固定字节长度（历史兼容常量）。
pub const PREFERENCES_V49_BYTE_LEN: usize = 79;
/// v50 编码后的固定字节长度（历史兼容常量）。
pub const PREFERENCES_V50_BYTE_LEN: usize = 80;
/// v51 编码后的固定字节长度。
pub const PREFERENCES_V51_BYTE_LEN: usize = 81;
/// v52 追加独立的围住涂抹参数。
pub const PREFERENCES_V52_BYTE_LEN: usize = 88;
/// v53 追加涂抹模式和穿线时忽略外部区域的开关。
pub const PREFERENCES_V53_BYTE_LEN: usize = 90;
/// v54 追加油漆桶纹理类型、单元素大小与疏密程度。
pub const PREFERENCES_V54_BYTE_LEN: usize = 94;
/// v55 追加形状工具绘制起点（左上角 / 中心）。
pub const PREFERENCES_V55_BYTE_LEN: usize = 95;
/// v56 追加液化模式以及尺寸、强度的独立压感开关。
pub const PREFERENCES_V56_BYTE_LEN: usize = 98;
/// v57 追加独立拖拽工具的直径。
pub const PREFERENCES_V57_BYTE_LEN: usize = 100;
/// v58 追加喷枪纹理/流量/硬度/网点纸参数与独立散布工具全套参数。
pub const PREFERENCES_V58_BYTE_LEN: usize = 121;

pub const SPRAY_SCREENTONE_MIN_SPACING: f64 = 4.0;
pub const SPRAY_SCREENTONE_MAX_SPACING: f64 = 64.0;
pub const SPRAY_SCREENTONE_DEFAULT_SPACING: f64 = 12.0;
pub const SPRAY_SCREENTONE_DEFAULT_ANGLE: u8 = 45;
pub const SCATTER_STROKE_MIN: f64 = 1.0;
pub const SCATTER_STROKE_MAX: f64 = 5000.0;
pub const SCATTER_DEFAULT_WIDTH: f64 = 120.0;
pub const SCATTER_MIN_PARTICLE_SIZE: u8 = 2;
pub const SCATTER_MAX_PARTICLE_SIZE: u8 = 100;
pub const SCATTER_DEFAULT_PARTICLE_SIZE: u8 = 22;
pub const SCATTER_MIN_DENSITY: u8 = 1;
pub const SCATTER_MAX_DENSITY: u8 = 100;
pub const SCATTER_DEFAULT_DENSITY: u8 = 45;
pub const SCATTER_DEFAULT_SIZE_JITTER: u8 = 60;
pub const SCATTER_DEFAULT_ROTATION_JITTER: u8 = 100;
pub const SCATTER_DEFAULT_OPACITY_JITTER: u8 = 25;
pub const SCATTER_MIN_ASPECT_RATIO: u8 = 20;
pub const SCATTER_MAX_ASPECT_RATIO: u8 = 100;
pub const SCATTER_DEFAULT_ASPECT_RATIO: u8 = 100;

pub const BUCKET_PATTERN_MIN_SIZE: f64 = 1.0;
pub const BUCKET_PATTERN_MAX_SIZE: f64 = 128.0;
pub const BUCKET_PATTERN_DEFAULT_SIZE: f64 = 4.0;
pub const BUCKET_PATTERN_MIN_DENSITY: u8 = 5;
pub const BUCKET_PATTERN_MAX_DENSITY: u8 = 95;
pub const BUCKET_PATTERN_DEFAULT_DENSITY: u8 = 35;

/// 深色主题明度预设（100% 纯中性无彩色 R=G=B）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DarkThemeTone {
    /// 方案 A · 深石墨（brightness = 0.25）
    DeepGraphite,
    /// 方案 B · 护眼中深灰（默认，brightness = 0.50）
    #[default]
    BalancedGray,
    /// 方案 C · 柔光中性灰（brightness = 0.80）
    SoftNeutral,
}

impl DarkThemeTone {
    /// 各预设档位对应的标准亮度锚点。
    pub fn default_brightness(self) -> f64 {
        match self {
            Self::DeepGraphite => 0.25,
            Self::BalancedGray => 0.50,
            Self::SoftNeutral => 0.80,
        }
    }

    /// 按连续亮度值 `0.0..=1.0` 自动归类到最近的明度档位。
    pub fn nearest_for_brightness(brightness: f64) -> Self {
        let b = if brightness.is_finite() {
            brightness.clamp(0.0, 1.0)
        } else {
            0.50
        };
        if b < 0.375 {
            Self::DeepGraphite
        } else if b < 0.65 {
            Self::BalancedGray
        } else {
            Self::SoftNeutral
        }
    }
}

/// 画布视口缩放过滤模式（伴生 JSON `appearance_tuning.json` 持久化，不破坏 v45 75 字节二进制布局）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CanvasFilterMode {
    /// 智能（默认）：`max(w, h) <= 512` 像素画全程最邻近；`> 512` 时 `< 100%` 物理缩放使用 Mipmap 三线性、
    /// `101%–199%` 或非 90° 旋转使用双线性、精确 `100%` 无旋转与 `>= 200%` 放大严格使用最邻近。
    #[default]
    Smart,
    /// 平滑优先：除精确 `100%` 无旋转与 `>= 200%` 放大外，所有画布尺寸（含 `<= 512`）均启用三线性/双线性平滑。
    Smooth,
    /// 严格最邻近：任何倍率与旋转角度均严格使用 `NEAREST` 采样。
    Nearest,
}

impl CanvasFilterMode {
    pub fn as_code(self) -> i64 {
        match self {
            Self::Smart => 0,
            Self::Smooth => 1,
            Self::Nearest => 2,
        }
    }
}

/// 退出应用时存在未保存内容的询问策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExitConfirmMode {
    /// 直接退出，不询问。
    Never,
    /// 仅当前画布存在未保存内容时询问。
    CurrentCanvas,
    /// 任意打开的画布存在未保存内容时询问（默认）。
    #[default]
    AllCanvases,
}

/// 触屏画布左上角悬浮快捷操作条的显示策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchActionBarMode {
    /// 自动（默认）：在触屏设备（`window.touch`）上显示。
    #[default]
    Auto,
    /// 始终显示（便于无触屏数位屏或桌面调试使用）。
    Always,
    /// 关闭。
    Off,
}

/// 独立持久化的外观与扩展精细调优配置（伴生 JSON `appearance_tuning.json`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AppearanceTuning {
    #[serde(default)]
    pub dark_tone: DarkThemeTone,
    #[serde(default = "default_dark_brightness")]
    pub dark_brightness: f64,
    /// 是否启用系统动态配色（默认关闭，维持暗房中性灰阶；开启后清空运行时色板覆写交由系统/MD3E 动态配色接管）。
    #[serde(default)]
    pub use_system_dynamic_color: bool,
    #[serde(default)]
    pub canvas_filter_mode: CanvasFilterMode,
    /// 新建画布是否默认自动开启作画过程录制（默认开启）。
    #[serde(default = "default_timelapse_auto_record")]
    pub timelapse_auto_record: bool,
    /// 作画过程默认录制清晰度档位：`0 = 720p`、`1 = 1080p`、`2 = 2K`。
    #[serde(default = "default_timelapse_resolution")]
    pub timelapse_default_resolution: u8,
    /// 保存 `.rin` 工程时是否可选内嵌过程录像数据（默认关闭，走独立流式缓存）。
    #[serde(default)]
    pub timelapse_embed_in_rin: bool,
    /// 是否已完成或跳过首次启动引导（默认 false）。
    #[serde(default)]
    pub onboarding_completed: bool,
    /// 可选功能：实时流线（默认开启）。
    #[serde(default = "default_true")]
    pub feature_streamline: bool,
    /// 可选功能：虚拟压感（默认开启）。
    #[serde(default = "default_true")]
    pub feature_virtual_pressure: bool,
    /// 可选功能：调色板区域（默认开启）。
    #[serde(default = "default_true")]
    pub feature_palette_area: bool,
    /// 可选功能：常用笔刷区域（默认开启）。
    #[serde(default = "default_true")]
    pub feature_favorite_brushes_area: bool,
    /// 可选功能：插件系统（默认开启）。
    #[serde(default = "default_true")]
    pub feature_plugins: bool,
    /// 退出应用时存在未保存内容的询问策略（默认所有画布未保存时询问）。
    #[serde(default)]
    pub exit_confirm_mode: ExitConfirmMode,
    /// 是否在鼠标悬停时显示工具、按钮和面板的提示卡片（默认开启）。
    #[serde(default = "default_true")]
    pub show_tooltips: bool,
    /// 触屏画布左上角悬浮快捷操作条显示策略（默认自动跟随触屏设备）。
    #[serde(default)]
    pub touch_action_bar_mode: TouchActionBarMode,
}

fn default_true() -> bool {
    true
}

fn default_dark_brightness() -> f64 {
    DarkThemeTone::BalancedGray.default_brightness()
}

fn default_timelapse_auto_record() -> bool {
    true
}

fn default_timelapse_resolution() -> u8 {
    #[cfg(target_family = "wasm")]
    {
        0
    }
    #[cfg(not(target_family = "wasm"))]
    {
        1
    }
}

fn normalize_dark_brightness(value: f64) -> f64 {
    let clamped = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        default_dark_brightness()
    };
    (clamped * 100.0).round() / 100.0
}

impl Default for AppearanceTuning {
    fn default() -> Self {
        Self {
            dark_tone: DarkThemeTone::BalancedGray,
            dark_brightness: DarkThemeTone::BalancedGray.default_brightness(),
            use_system_dynamic_color: false,
            canvas_filter_mode: CanvasFilterMode::Smart,
            timelapse_auto_record: default_timelapse_auto_record(),
            timelapse_default_resolution: default_timelapse_resolution(),
            timelapse_embed_in_rin: false,
            onboarding_completed: false,
            feature_streamline: true,
            feature_virtual_pressure: true,
            feature_palette_area: true,
            feature_favorite_brushes_area: true,
            feature_plugins: true,
            exit_confirm_mode: ExitConfirmMode::AllCanvases,
            show_tooltips: true,
            touch_action_bar_mode: TouchActionBarMode::Auto,
        }
    }
}

impl AppearanceTuning {
    /// 根据指定预设档位构造外观调优配置。
    pub fn from_tone(tone: DarkThemeTone) -> Self {
        Self {
            dark_tone: tone,
            dark_brightness: tone.default_brightness(),
            ..Self::default()
        }
    }

    /// 根据连续亮度值 `0.0..=1.0` 构造外观调优配置并自动归类最近档位。
    pub fn from_brightness(brightness: f64) -> Self {
        let dark_brightness = normalize_dark_brightness(brightness);
        Self {
            dark_tone: DarkThemeTone::nearest_for_brightness(dark_brightness),
            dark_brightness,
            ..Self::default()
        }
    }

    /// 就地更新深色主题档位（保留其他伴生配置如 `canvas_filter_mode`）。
    pub fn set_tone(&mut self, tone: DarkThemeTone) {
        self.dark_tone = tone;
        self.dark_brightness = tone.default_brightness();
    }

    /// 就地更新深色主题亮度（保留其他伴生配置如 `canvas_filter_mode`）。
    pub fn set_brightness(&mut self, brightness: f64) {
        self.dark_brightness = normalize_dark_brightness(brightness);
        self.dark_tone = DarkThemeTone::nearest_for_brightness(self.dark_brightness);
    }

    /// 返回与 `app_preferences.rinconfig` 同目录的 `appearance_tuning.json` 路径。
    pub fn companion_path_for(preferences_path: impl AsRef<Path>) -> PathBuf {
        let path = preferences_path.as_ref();
        match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => {
                parent.join(APPEARANCE_TUNING_FILE_NAME)
            }
            _ => PathBuf::from(APPEARANCE_TUNING_FILE_NAME),
        }
    }

    /// 规范化字段（夹紧 `0.0..=1.0`、保留 2 位小数、对齐最近档位）。
    pub fn sanitize(&mut self) {
        self.dark_brightness = normalize_dark_brightness(self.dark_brightness);
        self.dark_tone = DarkThemeTone::nearest_for_brightness(self.dark_brightness);
        if self.timelapse_default_resolution > 2 {
            self.timelapse_default_resolution = default_timelapse_resolution();
        }
    }

    /// 从指定路径读取伴生 JSON；缺失、不可读或内容损坏时安全返回方案 B 默认值。
    pub fn load_from_path(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref();
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(mut parsed) = serde_json::from_str::<Self>(&raw) else {
            return Self::default();
        };
        parsed.sanitize();
        parsed
    }

    /// 从 `app_preferences.rinconfig` 同目录读取伴生 JSON。
    pub fn load_companion(preferences_path: impl AsRef<Path>) -> Self {
        Self::load_from_path(Self::companion_path_for(preferences_path))
    }

    /// 保存伴生 JSON 到指定路径（自动创建父目录）。
    pub fn save_to_path(&self, path: impl AsRef<Path>) -> Result<()> {
        let mut normalized = *self;
        normalized.sanitize();
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(&normalized)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// 尽力保存伴生 JSON 到 `app_preferences.rinconfig` 同目录；写失败静默忽略不阻塞。
    pub fn save_companion_best_effort(&self, preferences_path: impl AsRef<Path>) {
        let _ = self.save_to_path(Self::companion_path_for(preferences_path));
    }
}

pub const MIN_HISTORY_LIMIT: u16 = 5;
pub const MAX_HISTORY_LIMIT: u16 = 200;
pub const DEFAULT_HISTORY_LIMIT: u16 = 30;

pub const PEN_STROKE_MIN: f64 = 1.0;
pub const PEN_STROKE_MAX: f64 = 5000.0;
pub const SPRAY_STROKE_MIN: f64 = 1.0;
pub const SPRAY_STROKE_MAX: f64 = 5000.0;
pub const ERASER_STROKE_MIN: f64 = 1.0;
pub const ERASER_STROKE_MAX: f64 = 5000.0;

pub const STYLUS_CURVE_LOWER_BOUND: f64 = 0.25;
pub const STYLUS_CURVE_UPPER_BOUND: f64 = 3.2;

pub const MIN_AUTOSAVE_CLEANUP_THRESHOLD_MB: u16 = 100;
pub const MAX_AUTOSAVE_CLEANUP_THRESHOLD_MB: u16 = 5000;
pub const DEFAULT_AUTOSAVE_CLEANUP_THRESHOLD_MB: u16 = 500;

pub const MIN_NEW_CANVAS_DIMENSION: u16 = 1;
pub const MAX_NEW_CANVAS_DIMENSION: u16 = 16000;
pub const DEFAULT_NEW_CANVAS_WIDTH: u16 = 1920;
pub const DEFAULT_NEW_CANVAS_HEIGHT: u16 = 1080;

/// 色线固定预设色（红、蓝、绿，ARGB）。
pub const COLOR_LINE_PRESETS: [u32; 3] = [0xFFFF_0000, 0xFF00_00FF, 0xFF00_FF00];
pub const DEFAULT_COLOR_LINE_COLOR: u32 = COLOR_LINE_PRESETS[0];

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
}

impl BucketTexturePreference {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Screentone,
            2 => Self::MangaGrid,
            _ => Self::Solid,
        }
    }
}

fn default_bucket_pattern_size() -> f64 {
    BUCKET_PATTERN_DEFAULT_SIZE
}

fn default_bucket_pattern_density() -> u8 {
    BUCKET_PATTERN_DEFAULT_DENSITY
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

fn default_spray_flow() -> u8 {
    100
}

fn default_spray_screentone_spacing() -> f64 {
    SPRAY_SCREENTONE_DEFAULT_SPACING
}

fn default_spray_screentone_angle() -> u8 {
    SPRAY_SCREENTONE_DEFAULT_ANGLE
}

fn default_scatter_stroke_width() -> f64 {
    SCATTER_DEFAULT_WIDTH
}

fn default_scatter_slider_range() -> PenStrokeSliderRange {
    PenStrokeSliderRange::Huge
}

fn default_scatter_particle_size() -> u8 {
    SCATTER_DEFAULT_PARTICLE_SIZE
}

fn default_scatter_density() -> u8 {
    SCATTER_DEFAULT_DENSITY
}

fn default_scatter_size_jitter() -> u8 {
    SCATTER_DEFAULT_SIZE_JITTER
}

fn default_scatter_rotation_jitter() -> u8 {
    SCATTER_DEFAULT_ROTATION_JITTER
}

fn default_scatter_opacity_jitter() -> u8 {
    SCATTER_DEFAULT_OPACITY_JITTER
}

fn default_scatter_aspect_ratio() -> u8 {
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

fn default_selection_pen_pressure_enabled() -> bool {
    true
}

fn default_brush_cursor_follows_pressure() -> bool {
    true
}

fn default_grab_stroke_width() -> f64 {
    86.0
}

fn default_lasso_mask_enabled() -> bool {
    true
}

pub use misa_rin_engine::api::bucket_fill::EncloseTarget;

#[derive(Serialize, Deserialize)]
#[serde(remote = "EncloseTarget")]
enum TargetRepr {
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
    fn sanitize(&mut self) {
        self.gap = self.gap.min(64);
        self.expand = self.expand.clamp(-16, 16);
        self.antialias = self.antialias.min(9);
    }
}

/// MisaRin2 完整应用偏好设置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppPreferences {
    #[serde(default)]
    pub enclose: EncloseFillPreferences,
    pub bucket_sample_all_layers: bool,
    pub bucket_contiguous: bool,
    pub history_limit: u16,
    pub theme_mode: ThemeMode,
    pub locale_override: Option<LocaleOverride>,
    pub pen_stroke_width: f64,
    pub simulate_pen_pressure: bool,
    pub pen_pressure_profile: StrokePressureProfile,
    pub pen_antialias_level: u8,
    pub stylus_pressure_enabled: bool,
    pub stylus_pressure_curve: f64,
    /// 兼容旧存档的保留位，不参与笔触生成。
    pub auto_sharp_peak_enabled: bool,
    pub pen_stroke_slider_range: PenStrokeSliderRange,
    pub spray_stroke_slider_range: PenStrokeSliderRange,
    pub eraser_stroke_slider_range: PenStrokeSliderRange,
    pub stroke_stabilizer_strength: f64,
    pub streamline_strength: f64,
    pub brush_shape: BrushShape,
    pub brush_random_rotation_enabled: bool,
    pub hollow_stroke_enabled: bool,
    pub hollow_stroke_ratio: f64,
    pub hollow_stroke_erase_occluded_parts: bool,
    pub spray_stroke_width: f64,
    pub eraser_stroke_width: f64,
    #[serde(default)]
    pub liquify_options: LiquifyOptions,
    #[serde(default = "default_grab_stroke_width")]
    pub grab_stroke_width: f64,
    pub liquify_stroke_width: f64,
    pub liquify_strength: f64,
    pub liquify_softness: f64,
    pub liquify_mix: f64,
    pub smudge_stroke_width: f64,
    pub smudge_strength: f64,
    pub smudge_softness: f64,
    pub spray_mode: SprayMode,
    #[serde(default)]
    pub spray_texture: SprayTexturePreference,
    #[serde(default = "default_spray_flow")]
    pub spray_flow: u8,
    #[serde(default)]
    pub spray_hardness: u8,
    #[serde(default = "default_spray_screentone_spacing")]
    pub spray_screentone_spacing: f64,
    #[serde(default = "default_spray_screentone_angle")]
    pub spray_screentone_angle: u8,
    #[serde(default)]
    pub spray_screentone_softness: u8,
    #[serde(default = "default_scatter_stroke_width")]
    pub scatter_stroke_width: f64,
    #[serde(default = "default_scatter_slider_range")]
    pub scatter_stroke_slider_range: PenStrokeSliderRange,
    #[serde(default)]
    pub scatter_texture: ScatterTexturePreference,
    #[serde(default = "default_scatter_particle_size")]
    pub scatter_particle_size: u8,
    #[serde(default = "default_scatter_density")]
    pub scatter_density: u8,
    #[serde(default = "default_scatter_size_jitter")]
    pub scatter_size_jitter: u8,
    #[serde(default = "default_scatter_rotation_jitter")]
    pub scatter_rotation_jitter: u8,
    #[serde(default)]
    pub scatter_angle: i16,
    #[serde(default = "default_scatter_opacity_jitter")]
    pub scatter_opacity_jitter: u8,
    #[serde(default)]
    pub scatter_hue_jitter: u8,
    #[serde(default)]
    pub scatter_lightness_jitter: u8,
    #[serde(default = "default_scatter_aspect_ratio")]
    pub scatter_aspect_ratio: u8,
    pub new_canvas_width: u16,
    pub new_canvas_height: u16,
    /// ARGB (`0xAARRGGBB`)
    pub new_canvas_background_color: u32,
    pub canvas_backend: CanvasBackend,
    pub layer_adjust_crop_outside: bool,
    /// ARGB (`0xAARRGGBB`)
    pub color_line_color: u32,
    pub bucket_swallow_color_line: bool,
    pub bucket_swallow_color_line_mode: BucketSwallowColorLineMode,
    #[serde(default)]
    pub bucket_texture: BucketTexturePreference,
    #[serde(default = "default_bucket_pattern_size")]
    pub bucket_pattern_size: f64,
    #[serde(default = "default_bucket_pattern_density")]
    pub bucket_pattern_density: u8,
    /// ARGB (`0xAARRGGBB`)
    pub primary_color: u32,
    pub shape_tool_fill_enabled: bool,
    #[serde(default)]
    pub shape_tool_origin: ShapeOriginPreference,
    pub bucket_tolerance: u8,
    pub bucket_fill_gap: u8,
    pub magic_wand_tolerance: u8,
    pub brush_tools_eraser_mode: bool,
    pub touch_drawing_enabled: bool,
    pub block_ui_touch_while_drawing: bool,
    #[serde(default = "default_selection_pen_pressure_enabled")]
    pub selection_pen_pressure_enabled: bool,
    /// 绘画时画笔光标环跟随实时有效笔刷直径（关闭后固定显示最大直径）。
    #[serde(default = "default_brush_cursor_follows_pressure")]
    pub brush_cursor_follows_pressure: bool,
    /// 吸管工具是否无视图层效果（混合模式、不透明度、剪贴蒙版），直接吸取图层原始像素颜色。
    #[serde(default)]
    pub eyedropper_ignore_layer_effects: bool,
    /// 套索工具是否显示半透明紫色选区遮罩（默认开启，关闭时仅显示蚂蚁线）。
    #[serde(default = "default_lasso_mask_enabled")]
    pub lasso_mask_enabled: bool,
    pub bucket_antialias_level: u8,
    pub show_fps_overlay: bool,
    pub pixel_grid_visible: bool,
    pub auto_save_cleanup_threshold_mb: u16,
    pub workspace_layout: WorkspaceLayoutPreference,
    pub floating_color_panel_height: Option<f64>,
    pub sai2_color_panel_height: Option<f64>,
    pub sai2_tool_panel_split: f64,
    pub sai2_layer_panel_width_split: f64,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            enclose: EncloseFillPreferences::default(),
            bucket_sample_all_layers: false,
            bucket_contiguous: true,
            history_limit: DEFAULT_HISTORY_LIMIT,
            theme_mode: ThemeMode::Dark,
            locale_override: None,
            pen_stroke_width: 3.0,
            simulate_pen_pressure: false,
            pen_pressure_profile: StrokePressureProfile::Auto,
            pen_antialias_level: 1,
            stylus_pressure_enabled: true,
            stylus_pressure_curve: 1.0,
            auto_sharp_peak_enabled: false,
            pen_stroke_slider_range: PenStrokeSliderRange::Compact,
            spray_stroke_slider_range: PenStrokeSliderRange::Huge,
            eraser_stroke_slider_range: PenStrokeSliderRange::Medium,
            stroke_stabilizer_strength: 0.0,
            streamline_strength: 1.0,
            brush_shape: BrushShape::Circle,
            brush_random_rotation_enabled: false,
            hollow_stroke_enabled: false,
            hollow_stroke_ratio: 0.7,
            hollow_stroke_erase_occluded_parts: false,
            spray_stroke_width: 120.0,
            eraser_stroke_width: 3.0,
            liquify_options: LiquifyOptions::default(),
            grab_stroke_width: default_grab_stroke_width(),
            liquify_stroke_width: 90.0,
            liquify_strength: 0.45,
            liquify_softness: 0.65,
            liquify_mix: 0.0,
            smudge_stroke_width: 72.0,
            smudge_strength: 0.42,
            smudge_softness: 0.78,
            spray_mode: SprayMode::Smudge,
            spray_texture: SprayTexturePreference::Solid,
            spray_flow: default_spray_flow(),
            spray_hardness: 0,
            spray_screentone_spacing: SPRAY_SCREENTONE_DEFAULT_SPACING,
            spray_screentone_angle: SPRAY_SCREENTONE_DEFAULT_ANGLE,
            spray_screentone_softness: 0,
            scatter_stroke_width: SCATTER_DEFAULT_WIDTH,
            scatter_stroke_slider_range: PenStrokeSliderRange::Huge,
            scatter_texture: ScatterTexturePreference::Circle,
            scatter_particle_size: SCATTER_DEFAULT_PARTICLE_SIZE,
            scatter_density: SCATTER_DEFAULT_DENSITY,
            scatter_size_jitter: SCATTER_DEFAULT_SIZE_JITTER,
            scatter_rotation_jitter: SCATTER_DEFAULT_ROTATION_JITTER,
            scatter_angle: 0,
            scatter_opacity_jitter: SCATTER_DEFAULT_OPACITY_JITTER,
            scatter_hue_jitter: 0,
            scatter_lightness_jitter: 0,
            scatter_aspect_ratio: SCATTER_DEFAULT_ASPECT_RATIO,
            new_canvas_width: DEFAULT_NEW_CANVAS_WIDTH,
            new_canvas_height: DEFAULT_NEW_CANVAS_HEIGHT,
            new_canvas_background_color: 0xFFFF_FFFF,
            canvas_backend: CanvasBackend::RustWgpu,
            layer_adjust_crop_outside: false,
            color_line_color: DEFAULT_COLOR_LINE_COLOR,
            bucket_swallow_color_line: false,
            bucket_swallow_color_line_mode: BucketSwallowColorLineMode::All,
            bucket_texture: BucketTexturePreference::Solid,
            bucket_pattern_size: BUCKET_PATTERN_DEFAULT_SIZE,
            bucket_pattern_density: BUCKET_PATTERN_DEFAULT_DENSITY,
            primary_color: 0xFF00_0000,
            shape_tool_fill_enabled: false,
            shape_tool_origin: ShapeOriginPreference::TopLeft,
            bucket_tolerance: 0,
            bucket_fill_gap: 0,
            magic_wand_tolerance: 0,
            brush_tools_eraser_mode: false,
            touch_drawing_enabled: true,
            block_ui_touch_while_drawing: true,
            selection_pen_pressure_enabled: true,
            brush_cursor_follows_pressure: true,
            eyedropper_ignore_layer_effects: false,
            lasso_mask_enabled: true,
            bucket_antialias_level: 2,
            show_fps_overlay: false,
            pixel_grid_visible: false,
            auto_save_cleanup_threshold_mb: DEFAULT_AUTOSAVE_CLEANUP_THRESHOLD_MB,
            workspace_layout: WorkspaceLayoutPreference::Floating,
            floating_color_panel_height: None,
            sai2_color_panel_height: None,
            sai2_tool_panel_split: 0.5,
            sai2_layer_panel_width_split: 0.5,
        }
    }
}

impl AppPreferences {
    /// 获取默认配置文件路径 `<Documents>/MisaRin/app_preferences.rinconfig`。
    pub fn default_file_path() -> Result<PathBuf> {
        #[cfg(not(target_family = "wasm"))]
        let base = dirs::document_dir()
            .or_else(dirs::data_local_dir)
            .ok_or_else(|| FormatError::NotFound("无法定位系统文档目录".into()))?;
        #[cfg(target_family = "wasm")]
        let base = PathBuf::from(".");
        Ok(base
            .join(PREFERENCES_FOLDER_NAME)
            .join(PREFERENCES_FILE_NAME))
    }

    /// 裁剪并规范化所有字段至有效范围。
    pub fn sanitize(&mut self) {
        self.history_limit = clamp_history_limit(self.history_limit);
        self.pen_stroke_width = round_stroke_width(clamp_finite(
            self.pen_stroke_width,
            3.0,
            PEN_STROKE_MIN,
            PEN_STROKE_MAX,
        ));
        self.spray_stroke_width = round_stroke_width(clamp_finite(
            self.spray_stroke_width,
            120.0,
            SPRAY_STROKE_MIN,
            SPRAY_STROKE_MAX,
        ));
        self.spray_flow = self.spray_flow.clamp(1, 100);
        self.spray_hardness = self.spray_hardness.min(100);
        self.spray_screentone_spacing = round_bucket_pattern_size(clamp_finite(
            self.spray_screentone_spacing,
            SPRAY_SCREENTONE_DEFAULT_SPACING,
            SPRAY_SCREENTONE_MIN_SPACING,
            SPRAY_SCREENTONE_MAX_SPACING,
        ));
        self.spray_screentone_angle = self.spray_screentone_angle.min(90);
        self.spray_screentone_softness = self.spray_screentone_softness.min(100);
        self.scatter_stroke_width = round_stroke_width(clamp_finite(
            self.scatter_stroke_width,
            SCATTER_DEFAULT_WIDTH,
            SCATTER_STROKE_MIN,
            SCATTER_STROKE_MAX,
        ));
        self.scatter_particle_size = self
            .scatter_particle_size
            .clamp(SCATTER_MIN_PARTICLE_SIZE, SCATTER_MAX_PARTICLE_SIZE);
        self.scatter_density = self
            .scatter_density
            .clamp(SCATTER_MIN_DENSITY, SCATTER_MAX_DENSITY);
        self.scatter_size_jitter = self.scatter_size_jitter.min(100);
        self.scatter_rotation_jitter = self.scatter_rotation_jitter.min(100);
        self.scatter_angle = self.scatter_angle.clamp(-180, 180);
        self.scatter_opacity_jitter = self.scatter_opacity_jitter.min(100);
        self.scatter_hue_jitter = self.scatter_hue_jitter.min(100);
        self.scatter_lightness_jitter = self.scatter_lightness_jitter.min(100);
        self.scatter_aspect_ratio = self
            .scatter_aspect_ratio
            .clamp(SCATTER_MIN_ASPECT_RATIO, SCATTER_MAX_ASPECT_RATIO);
        self.eraser_stroke_width = round_stroke_width(clamp_finite(
            self.eraser_stroke_width,
            3.0,
            ERASER_STROKE_MIN,
            ERASER_STROKE_MAX,
        ));
        self.grab_stroke_width = round_stroke_width_clamped(
            clamp_finite(
                self.grab_stroke_width,
                default_grab_stroke_width(),
                8.0,
                500.0,
            ),
            8.0,
            500.0,
        );
        self.liquify_stroke_width = round_stroke_width_clamped(
            clamp_finite(self.liquify_stroke_width, 90.0, 8.0, 500.0),
            8.0,
            500.0,
        );
        self.liquify_strength = round_ratio(clamp_finite(self.liquify_strength, 0.45, 0.0, 1.0));
        self.liquify_softness = round_ratio(clamp_finite(self.liquify_softness, 0.65, 0.0, 1.0));
        self.liquify_mix = round_ratio(clamp_finite(self.liquify_mix, 0.0, 0.0, 1.0));
        self.smudge_stroke_width = round_stroke_width_clamped(
            clamp_finite(self.smudge_stroke_width, 72.0, 8.0, 500.0),
            8.0,
            500.0,
        );
        self.smudge_strength = round_ratio(clamp_finite(self.smudge_strength, 0.42, 0.0, 1.0));
        self.smudge_softness = round_ratio(clamp_finite(self.smudge_softness, 0.78, 0.0, 1.0));
        self.stylus_pressure_curve = round_stylus_curve(clamp_finite(
            self.stylus_pressure_curve,
            0.85,
            STYLUS_CURVE_LOWER_BOUND,
            STYLUS_CURVE_UPPER_BOUND,
        ));
        self.stroke_stabilizer_strength =
            round_ratio(clamp_finite(self.stroke_stabilizer_strength, 0.0, 0.0, 1.0));
        self.streamline_strength =
            round_ratio(clamp_finite(self.streamline_strength, 1.0, 0.0, 1.0));
        self.hollow_stroke_ratio =
            round_ratio(clamp_finite(self.hollow_stroke_ratio, 0.7, 0.0, 1.0));
        self.pen_antialias_level = self.pen_antialias_level.min(9);
        self.enclose.sanitize();
        self.bucket_antialias_level = self.bucket_antialias_level.min(9);
        self.bucket_fill_gap = self.bucket_fill_gap.min(64);
        self.bucket_pattern_size = round_bucket_pattern_size(clamp_finite(
            self.bucket_pattern_size,
            BUCKET_PATTERN_DEFAULT_SIZE,
            BUCKET_PATTERN_MIN_SIZE,
            BUCKET_PATTERN_MAX_SIZE,
        ));
        self.bucket_pattern_density = self
            .bucket_pattern_density
            .clamp(BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MAX_DENSITY);
        self.new_canvas_width =
            decode_new_canvas_dimension(self.new_canvas_width, DEFAULT_NEW_CANVAS_WIDTH);
        self.new_canvas_height =
            decode_new_canvas_dimension(self.new_canvas_height, DEFAULT_NEW_CANVAS_HEIGHT);
        self.auto_save_cleanup_threshold_mb =
            clamp_autosave_threshold_mb(self.auto_save_cleanup_threshold_mb);
        self.sai2_tool_panel_split =
            round_ratio(clamp_finite(self.sai2_tool_panel_split, 0.5, 0.0, 1.0));
        self.sai2_layer_panel_width_split = round_ratio(clamp_finite(
            self.sai2_layer_panel_width_split,
            0.5,
            0.0,
            1.0,
        ));
        self.canvas_backend = CanvasBackend::RustWgpu;
    }

    /// 编码为当前版本的定长 `.rinconfig`，保留历史字段偏移。
    pub fn encode(&self) -> Vec<u8> {
        let mut p = self.clone();
        p.sanitize();

        let history = p.history_limit;
        let stroke_width = encode_pen_stroke_width(p.pen_stroke_width);
        let spray_width = p.spray_stroke_width.round().clamp(1.0, 5000.0) as u16;
        let eraser_width = p.eraser_stroke_width.round().clamp(1.0, 5000.0) as u16;
        // Small diameters use half-pixel steps on the size track.
        let [grab_lo, grab_hi] = ((p.grab_stroke_width * 2.0) as u16).to_le_bytes();
        let liquify_width = p.liquify_stroke_width.round().clamp(8.0, 500.0) as u16;
        let smudge_width = p.smudge_stroke_width.round().clamp(8.0, 500.0) as u16;

        let floating_color = encode_panel_extent(p.floating_color_panel_height);
        let sai2_color = encode_panel_extent(p.sai2_color_panel_height);
        let spray_slider =
            encode_optional_slider_range(p.spray_stroke_slider_range, PenStrokeSliderRange::Huge);
        let eraser_slider = encode_optional_slider_range(
            p.eraser_stroke_slider_range,
            PenStrokeSliderRange::Medium,
        );

        let primary = p.primary_color;
        let new_bg = p.new_canvas_background_color;
        let bucket_pattern_size_tenths = (p.bucket_pattern_size * 10.0).round().clamp(
            BUCKET_PATTERN_MIN_SIZE * 10.0,
            BUCKET_PATTERN_MAX_SIZE * 10.0,
        ) as u16;
        let spray_tone_spacing_tenths = (p.spray_screentone_spacing * 10.0).round().clamp(
            SPRAY_SCREENTONE_MIN_SPACING * 10.0,
            SPRAY_SCREENTONE_MAX_SPACING * 10.0,
        ) as u16;
        let scatter_width = p.scatter_stroke_width.round().clamp(1.0, 5000.0) as u16;
        let scatter_slider =
            encode_optional_slider_range(p.scatter_stroke_slider_range, PenStrokeSliderRange::Huge);
        let [scatter_angle_lo, scatter_angle_hi] = p.scatter_angle.to_le_bytes();

        let out = vec![
            PREFERENCES_VERSION,                  // 0
            u8::from(p.bucket_sample_all_layers), // 1
            u8::from(p.bucket_contiguous),        // 2
            (history & 0xff) as u8,               // 3
            (history >> 8) as u8,                 // 4
            p.theme_mode as u8,                   // 5
            (stroke_width & 0xff) as u8,          // 6
            (stroke_width >> 8) as u8,            // 7
            u8::from(p.simulate_pen_pressure),    // 8
            p.pen_pressure_profile as u8,         // 9
            p.pen_antialias_level.min(9),         // 10
            u8::from(p.stylus_pressure_enabled),  // 11
            encode_stylus_factor(
                p.stylus_pressure_curve,
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            ), // 12
            u8::from(p.auto_sharp_peak_enabled),  // 13
            p.pen_stroke_slider_range as u8,      // 14
            encode_ratio_byte(p.stroke_stabilizer_strength), // 15
            p.brush_shape as u8,                  // 16
            u8::from(p.layer_adjust_crop_outside), // 17
            encode_color_line_color(p.color_line_color), // 18
            u8::from(p.bucket_swallow_color_line), // 19
            p.bucket_tolerance,                   // 20
            p.magic_wand_tolerance,               // 21
            u8::from(p.brush_tools_eraser_mode),  // 22
            p.bucket_antialias_level.min(9),      // 23
            u8::from(p.show_fps_overlay),         // 24
            p.workspace_layout as u8,             // 25
            (floating_color & 0xff) as u8,        // 26
            (floating_color >> 8) as u8,          // 27
            (sai2_color & 0xff) as u8,            // 28
            (sai2_color >> 8) as u8,              // 29
            encode_ratio_byte(p.sai2_tool_panel_split), // 30
            encode_ratio_byte(p.sai2_layer_panel_width_split), // 31
            spray_slider,                         // 32
            eraser_slider,                        // 33
            u8::from(p.shape_tool_fill_enabled),  // 34
            (spray_width & 0xff) as u8,           // 35
            (spray_width >> 8) as u8,             // 36
            p.spray_mode as u8,                   // 37
            u8::from(p.pixel_grid_visible),       // 38
            (primary & 0xff) as u8,               // 39
            ((primary >> 8) & 0xff) as u8,        // 40
            ((primary >> 16) & 0xff) as u8,       // 41
            ((primary >> 24) & 0xff) as u8,       // 42
            0,                                    // 43 reserved
            LocaleOverride::encode(p.locale_override), // 44
            u8::from(p.hollow_stroke_enabled),    // 45
            encode_ratio_byte(p.hollow_stroke_ratio), // 46
            u8::from(p.hollow_stroke_erase_occluded_parts), // 47
            p.bucket_swallow_color_line_mode as u8, // 48
            p.bucket_fill_gap.min(64),            // 49
            u8::from(p.brush_random_rotation_enabled), // 50
            encode_ratio_byte(p.streamline_strength), // 51
            p.canvas_backend as u8,               // 52
            (p.new_canvas_width & 0xff) as u8,    // 53
            (p.new_canvas_width >> 8) as u8,      // 54
            (p.new_canvas_height & 0xff) as u8,   // 55
            (p.new_canvas_height >> 8) as u8,     // 56
            (new_bg & 0xff) as u8,                // 57
            ((new_bg >> 8) & 0xff) as u8,         // 58
            ((new_bg >> 16) & 0xff) as u8,        // 59
            ((new_bg >> 24) & 0xff) as u8,        // 60
            (p.auto_save_cleanup_threshold_mb & 0xff) as u8, // 61
            (p.auto_save_cleanup_threshold_mb >> 8) as u8, // 62
            (eraser_width & 0xff) as u8,          // 63
            (eraser_width >> 8) as u8,            // 64
            u8::from(p.touch_drawing_enabled),    // 65
            (liquify_width & 0xff) as u8,         // 66
            (liquify_width >> 8) as u8,           // 67
            encode_ratio_byte(p.liquify_strength), // 68
            encode_ratio_byte(p.liquify_softness), // 69
            encode_ratio_byte(p.liquify_mix),     // 70
            (smudge_width & 0xff) as u8,          // 71
            (smudge_width >> 8) as u8,            // 72
            encode_ratio_byte(p.smudge_strength), // 73
            encode_ratio_byte(p.smudge_softness), // 74
            u8::from(p.block_ui_touch_while_drawing), // 75
            u8::from(p.selection_pen_pressure_enabled), // 76
            u8::from(p.brush_cursor_follows_pressure), // 77
            u8::from(p.eyedropper_ignore_layer_effects), // 78
            u8::from(p.lasso_mask_enabled),       // 79
            0,                               // 80 (reserved; formerly eraser_erase_to_intersection)
            p.enclose.target as u8,          // 81
            p.enclose.tolerance,             // 82
            p.enclose.gap,                   // 83
            p.enclose.expand as u8,          // 84 (signed)
            p.enclose.antialias,             // 85
            u8::from(p.enclose.all_layers),  // 86
            u8::from(p.enclose.canvas_edge), // 87
            p.enclose.mode as u8,            // 88
            u8::from(p.enclose.ignore_exterior), // 89
            p.bucket_texture as u8,          // 90
            (bucket_pattern_size_tenths & 0xff) as u8, // 91
            (bucket_pattern_size_tenths >> 8) as u8, // 92
            p.bucket_pattern_density,        // 93
            p.shape_tool_origin as u8,       // 94
            p.liquify_options.mode as u8,    // 95
            u8::from(p.liquify_options.size_pressure), // 96
            u8::from(p.liquify_options.strength_pressure), // 97
            grab_lo,                         // 98
            grab_hi,                         // 99
            p.spray_texture as u8,           // 100
            p.spray_flow,                    // 101
            p.spray_hardness,                // 102
            (spray_tone_spacing_tenths & 0xff) as u8, // 103
            (spray_tone_spacing_tenths >> 8) as u8, // 104
            p.spray_screentone_angle,        // 105
            p.spray_screentone_softness,     // 106
            (scatter_width & 0xff) as u8,    // 107
            (scatter_width >> 8) as u8,      // 108
            scatter_slider,                  // 109
            p.scatter_texture as u8,         // 110
            p.scatter_particle_size,         // 111
            p.scatter_density,               // 112
            p.scatter_size_jitter,           // 113
            p.scatter_rotation_jitter,       // 114
            scatter_angle_lo,                // 115
            scatter_angle_hi,                // 116
            p.scatter_opacity_jitter,        // 117
            p.scatter_hue_jitter,            // 118
            p.scatter_lightness_jitter,      // 119
            p.scatter_aspect_ratio,          // 120
        ];
        debug_assert_eq!(out.len(), PREFERENCES_V58_BYTE_LEN);
        out
    }

    /// 解码 `.rinconfig`（兼容 v1–v58，缺失字段保留默认值）。
    pub fn decode(bytes: &[u8]) -> Self {
        if bytes.is_empty() {
            return Self::default();
        }
        let version = bytes[0];
        let mut prefs = Self::default();

        if version == 0 {
            return prefs;
        }

        if version >= 52 && bytes.len() >= PREFERENCES_V52_BYTE_LEN {
            prefs.enclose = EncloseFillPreferences {
                target: match bytes[81] {
                    1 => EncloseTarget::Transparent,
                    2 => EncloseTarget::White,
                    _ => EncloseTarget::WhiteOrTransparent,
                },
                tolerance: bytes[82],
                gap: bytes[83],
                expand: bytes[84] as i8,
                antialias: bytes[85],
                all_layers: bytes[86] != 0,
                canvas_edge: bytes[87] != 0,
                ..prefs.enclose
            };
            prefs.enclose.sanitize();
        }
        if version >= 53 && bytes.len() >= PREFERENCES_V53_BYTE_LEN {
            if bytes[88] == EncloseMode::Cross as u8 {
                prefs.enclose.mode = EncloseMode::Cross;
            }
            prefs.enclose.ignore_exterior = bytes[89] != 0;
        }
        if version >= 54 && bytes.len() >= PREFERENCES_V54_BYTE_LEN {
            prefs.bucket_texture = BucketTexturePreference::from_u8(bytes[90]);
            let raw_size = u16::from_le_bytes([bytes[91], bytes[92]]);
            prefs.bucket_pattern_size = round_bucket_pattern_size(clamp_finite(
                f64::from(raw_size) / 10.0,
                BUCKET_PATTERN_DEFAULT_SIZE,
                BUCKET_PATTERN_MIN_SIZE,
                BUCKET_PATTERN_MAX_SIZE,
            ));
            prefs.bucket_pattern_density =
                bytes[93].clamp(BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MAX_DENSITY);
        }
        if version >= 55 && bytes.len() >= PREFERENCES_V55_BYTE_LEN {
            prefs.shape_tool_origin = ShapeOriginPreference::from_u8(bytes[94]);
        }
        if version >= 56 && bytes.len() >= PREFERENCES_V56_BYTE_LEN {
            prefs.liquify_options = LiquifyOptions {
                mode: LiquifyMode::from_u8(bytes[95]),
                size_pressure: bytes[96] != 0,
                strength_pressure: bytes[97] != 0,
            };
        }
        if version >= 57 && bytes.len() >= PREFERENCES_V57_BYTE_LEN {
            let half_pixels = u16::from_le_bytes([bytes[98], bytes[99]]);
            prefs.grab_stroke_width =
                round_stroke_width_clamped(f64::from(half_pixels) * 0.5, 8., 500.);
        }
        if version >= 58 && bytes.len() >= PREFERENCES_V58_BYTE_LEN {
            prefs.spray_texture = SprayTexturePreference::from_u8(bytes[100]);
            prefs.spray_flow = bytes[101].clamp(1, 100);
            prefs.spray_hardness = bytes[102].min(100);
            let raw_spacing = u16::from_le_bytes([bytes[103], bytes[104]]);
            prefs.spray_screentone_spacing = round_bucket_pattern_size(clamp_finite(
                f64::from(raw_spacing) / 10.0,
                SPRAY_SCREENTONE_DEFAULT_SPACING,
                SPRAY_SCREENTONE_MIN_SPACING,
                SPRAY_SCREENTONE_MAX_SPACING,
            ));
            prefs.spray_screentone_angle = bytes[105].min(90);
            prefs.spray_screentone_softness = bytes[106].min(100);
            prefs.scatter_stroke_width =
                u16::from_le_bytes([bytes[107], bytes[108]]).clamp(1, 5000) as f64;
            prefs.scatter_stroke_slider_range =
                decode_optional_slider_range(bytes[109], PenStrokeSliderRange::Huge);
            prefs.scatter_texture = ScatterTexturePreference::from_u8(bytes[110]);
            prefs.scatter_particle_size =
                bytes[111].clamp(SCATTER_MIN_PARTICLE_SIZE, SCATTER_MAX_PARTICLE_SIZE);
            prefs.scatter_density = bytes[112].clamp(SCATTER_MIN_DENSITY, SCATTER_MAX_DENSITY);
            prefs.scatter_size_jitter = bytes[113].min(100);
            prefs.scatter_rotation_jitter = bytes[114].min(100);
            prefs.scatter_angle = i16::from_le_bytes([bytes[115], bytes[116]]).clamp(-180, 180);
            prefs.scatter_opacity_jitter = bytes[117].min(100);
            prefs.scatter_hue_jitter = bytes[118].min(100);
            prefs.scatter_lightness_jitter = bytes[119].min(100);
            prefs.scatter_aspect_ratio =
                bytes[120].clamp(SCATTER_MIN_ASPECT_RATIO, SCATTER_MAX_ASPECT_RATIO);
        }
        // 通用扩展块
        if version >= 15 && bytes.len() >= 20 {
            prefs.color_line_color = decode_color_line_color(bytes[18]);
            prefs.bucket_swallow_color_line = bytes[19] != 0;
        }
        if version >= 33 && bytes.len() >= 49 {
            prefs.bucket_swallow_color_line_mode = BucketSwallowColorLineMode::from_u8(bytes[48]);
        }
        if version >= 34 && bytes.len() >= 50 {
            prefs.bucket_fill_gap = bytes[49].min(64);
        }
        if version >= 35 && bytes.len() >= 51 {
            prefs.brush_random_rotation_enabled = bytes[50] != 0;
        }
        if version >= 38 && bytes.len() >= 52 {
            prefs.streamline_strength = decode_ratio_byte(bytes[51]);
        }
        if version >= 40 && bytes.len() >= 53 {
            prefs.canvas_backend = CanvasBackend::from_u8(bytes[52]);
        }
        if version >= 41 && bytes.len() >= 63 {
            prefs.auto_save_cleanup_threshold_mb =
                clamp_autosave_threshold_mb(u16::from_le_bytes([bytes[61], bytes[62]]));
        }

        // v10+ 基础头（前 14 字节）
        if version >= 10 && bytes.len() >= 14 {
            prefs.bucket_sample_all_layers = bytes[1] != 0;
            prefs.bucket_contiguous = bytes[2] != 0;
            prefs.history_limit = clamp_history_limit(u16::from_le_bytes([bytes[3], bytes[4]]));
            prefs.theme_mode = ThemeMode::from_u8(bytes[5]);
            prefs.pen_stroke_width =
                decode_pen_stroke_width_v10(u16::from_le_bytes([bytes[6], bytes[7]]));
            prefs.simulate_pen_pressure = bytes[8] != 0;
            prefs.pen_pressure_profile = StrokePressureProfile::from_u8(bytes[9]);
            prefs.pen_antialias_level = bytes[10].min(9);
            prefs.stylus_pressure_enabled = bytes[11] != 0;
            prefs.stylus_pressure_curve = decode_stylus_factor(
                bytes[12],
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            );
            prefs.auto_sharp_peak_enabled = bytes[13] != 0;

            if version >= 11 && bytes.len() >= 15 {
                prefs.pen_stroke_slider_range = PenStrokeSliderRange::from_u8(bytes[14]);
            }
            if version >= 12 && bytes.len() >= 16 {
                prefs.stroke_stabilizer_strength = decode_ratio_byte(bytes[15]);
            }
            if version >= 13 && bytes.len() >= 17 {
                prefs.brush_shape = BrushShape::from_u8(bytes[16]);
            }
            if version >= 14 && bytes.len() >= 18 {
                prefs.layer_adjust_crop_outside = bytes[17] != 0;
            }
            if version == 16 && bytes.len() >= 25 {
                prefs.bucket_tolerance = bytes[20];
                prefs.magic_wand_tolerance = bytes[21];
                prefs.brush_tools_eraser_mode = bytes[22] != 0 || bytes[23] != 0 || bytes[24] != 0;
            } else if version >= 17 && bytes.len() >= 23 {
                prefs.bucket_tolerance = bytes[20];
                prefs.magic_wand_tolerance = bytes[21];
                prefs.brush_tools_eraser_mode = bytes[22] != 0;
                if version >= 18 && bytes.len() >= 24 {
                    prefs.bucket_antialias_level = bytes[23].min(9);
                }
                if version >= 19 && bytes.len() >= 25 {
                    prefs.show_fps_overlay = bytes[24] != 0;
                }
                if version >= 20 && bytes.len() >= 26 {
                    prefs.workspace_layout = WorkspaceLayoutPreference::from_u8(bytes[25]);
                    if version >= 21 && bytes.len() >= 32 {
                        prefs.floating_color_panel_height =
                            decode_panel_extent(bytes[26], bytes[27]);
                        prefs.sai2_color_panel_height = decode_panel_extent(bytes[28], bytes[29]);
                        prefs.sai2_tool_panel_split = decode_ratio_byte(bytes[30]);
                        prefs.sai2_layer_panel_width_split = decode_ratio_byte(bytes[31]);
                    }
                    if version >= 28 && bytes.len() >= 35 {
                        prefs.spray_stroke_slider_range =
                            decode_optional_slider_range(bytes[32], PenStrokeSliderRange::Huge);
                        prefs.eraser_stroke_slider_range =
                            decode_optional_slider_range(bytes[33], PenStrokeSliderRange::Medium);
                    }
                    if version >= 23 {
                        if version >= 28 && bytes.len() >= 35 {
                            prefs.shape_tool_fill_enabled = bytes[34] != 0;
                        } else if version < 28 && bytes.len() >= 34 {
                            prefs.shape_tool_fill_enabled = bytes[33] != 0;
                        }
                    }
                    if version >= 24 {
                        if version >= 28 && bytes.len() >= 37 {
                            prefs.spray_stroke_width =
                                u16::from_le_bytes([bytes[35], bytes[36]]).clamp(1, 5000) as f64;
                        } else if version < 28 && bytes.len() >= 36 {
                            prefs.spray_stroke_width =
                                u16::from_le_bytes([bytes[34], bytes[35]]).clamp(1, 5000) as f64;
                        }
                    }
                    if version >= 28 && bytes.len() >= 43 {
                        prefs.spray_mode = SprayMode::from_u8(bytes[37]);
                        prefs.pixel_grid_visible = bytes[38] != 0;
                        prefs.primary_color =
                            u32::from_le_bytes([bytes[39], bytes[40], bytes[41], bytes[42]]);
                        prefs.eraser_stroke_width = if version >= 42 && bytes.len() >= 65 {
                            u16::from_le_bytes([bytes[63], bytes[64]]).clamp(1, 5000) as f64
                        } else {
                            prefs
                                .pen_stroke_width
                                .clamp(ERASER_STROKE_MIN, ERASER_STROKE_MAX)
                        };
                        if version >= 30 && bytes.len() >= 45 {
                            prefs.locale_override = LocaleOverride::from_u8(bytes[44]);
                        }
                        if version >= 32 && bytes.len() >= 48 {
                            prefs.hollow_stroke_enabled = bytes[45] != 0;
                            prefs.hollow_stroke_ratio = decode_ratio_byte(bytes[46]);
                            prefs.hollow_stroke_erase_occluded_parts = bytes[47] != 0;
                        } else if version >= 31 && bytes.len() >= 51 {
                            prefs.hollow_stroke_enabled = bytes[45] != 0;
                            prefs.hollow_stroke_ratio = decode_ratio_byte(bytes[46]);
                        }
                        if version >= 39 && bytes.len() >= 61 {
                            prefs.new_canvas_width = decode_new_canvas_dimension(
                                u16::from_le_bytes([bytes[53], bytes[54]]),
                                DEFAULT_NEW_CANVAS_WIDTH,
                            );
                            prefs.new_canvas_height = decode_new_canvas_dimension(
                                u16::from_le_bytes([bytes[55], bytes[56]]),
                                DEFAULT_NEW_CANVAS_HEIGHT,
                            );
                            prefs.new_canvas_background_color =
                                u32::from_le_bytes([bytes[57], bytes[58], bytes[59], bytes[60]]);
                        }
                        if version >= 43 && bytes.len() >= 66 {
                            prefs.touch_drawing_enabled = bytes[65] != 0;
                        }
                        if version >= 44 && bytes.len() >= 71 {
                            let lw = u16::from_le_bytes([bytes[66], bytes[67]]);
                            prefs.liquify_stroke_width = if lw == 0 {
                                90.0
                            } else {
                                lw.clamp(8, 500) as f64
                            };
                            prefs.liquify_strength = decode_ratio_byte(bytes[68]);
                            prefs.liquify_softness = decode_ratio_byte(bytes[69]);
                            // Old installations stored a 25% wet blend by default.
                            // The geometry brush must start clean on upgrade too.
                            if version >= 56 {
                                prefs.liquify_mix = decode_ratio_byte(bytes[70]);
                            }
                        }
                        if version >= 45 && bytes.len() >= 75 {
                            let sw = u16::from_le_bytes([bytes[71], bytes[72]]);
                            prefs.smudge_stroke_width = if sw == 0 {
                                72.0
                            } else {
                                sw.clamp(8, 500) as f64
                            };
                            prefs.smudge_strength = decode_ratio_byte(bytes[73]);
                            prefs.smudge_softness = decode_ratio_byte(bytes[74]);
                        }
                        if version >= 46 && bytes.len() >= 76 {
                            prefs.block_ui_touch_while_drawing = bytes[75] != 0;
                        }
                        if version >= 47 && bytes.len() >= 77 {
                            prefs.selection_pen_pressure_enabled = bytes[76] != 0;
                        }
                        if version >= 48 && bytes.len() >= 78 {
                            prefs.brush_cursor_follows_pressure = bytes[77] != 0;
                        }
                        if version >= 49 && bytes.len() >= 79 {
                            prefs.eyedropper_ignore_layer_effects = bytes[78] != 0;
                        }
                        if version >= 50 && bytes.len() >= 80 {
                            prefs.lasso_mask_enabled = bytes[79] != 0;
                        }
                        // Byte 80 (v51) is reserved after IntersectEraser became a standalone tool.
                    } else if version >= 25 && bytes.len() >= 37 {
                        prefs.spray_mode = SprayMode::from_u8(bytes[36]);
                        if version >= 26 && bytes.len() >= 38 {
                            prefs.pixel_grid_visible = bytes[37] != 0;
                        }
                        if version >= 27 && bytes.len() >= 42 {
                            prefs.primary_color =
                                u32::from_le_bytes([bytes[38], bytes[39], bytes[40], bytes[41]]);
                            prefs.eraser_stroke_width = prefs
                                .pen_stroke_width
                                .clamp(ERASER_STROKE_MIN, ERASER_STROKE_MAX);
                        }
                    }
                }
            }
            prefs.canvas_backend = CanvasBackend::RustWgpu;
            return prefs;
        }

        // 旧版本 v1–v9 兼容
        if version >= 1 && bytes.len() >= 3 {
            prefs.bucket_sample_all_layers = bytes[1] != 0;
            prefs.bucket_contiguous = bytes[2] != 0;
        }
        if version >= 2 && bytes.len() >= 5 {
            prefs.history_limit = clamp_history_limit(u16::from_le_bytes([bytes[3], bytes[4]]));
        }
        if version >= 3 && bytes.len() >= 6 {
            prefs.theme_mode = ThemeMode::from_u8(bytes[5]);
        }
        if version >= 4 && bytes.len() >= 9 {
            prefs.pen_stroke_width =
                (bytes[6].clamp(1, 60) as f64).clamp(PEN_STROKE_MIN, PEN_STROKE_MAX);
            prefs.simulate_pen_pressure = bytes[7] != 0;
            prefs.pen_pressure_profile = StrokePressureProfile::from_u8(bytes[8]);
        }
        if version == 5 && bytes.len() >= 10 {
            prefs.pen_antialias_level = if bytes[9] != 0 { 2 } else { 0 };
        } else if version >= 6 && bytes.len() >= 10 {
            prefs.pen_antialias_level = bytes[9].min(9);
        }
        if version == 7 && bytes.len() >= 14 {
            prefs.stylus_pressure_enabled = bytes[10] != 0;
            prefs.stylus_pressure_curve = decode_stylus_factor(
                bytes[13],
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            );
        } else if version >= 8 && bytes.len() >= 12 {
            prefs.stylus_pressure_enabled = bytes[10] != 0;
            prefs.stylus_pressure_curve = decode_stylus_factor(
                bytes[11],
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            );
            if version >= 9 && bytes.len() >= 13 {
                prefs.auto_sharp_peak_enabled = bytes[12] != 0;
            }
        }
        prefs.canvas_backend = CanvasBackend::RustWgpu;
        prefs
    }

    /// 从指定文件路径加载偏好设置（不存在时返回默认值）。
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = fs::read(path)?;
        Ok(Self::decode(&bytes))
    }

    /// 保存偏好设置到指定文件路径（自动创建父目录）。
    pub fn save_to_path(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, self.encode())?;
        Ok(())
    }
}

fn clamp_history_limit(v: u16) -> u16 {
    v.clamp(MIN_HISTORY_LIMIT, MAX_HISTORY_LIMIT)
}

fn decode_new_canvas_dimension(v: u16, fallback: u16) -> u16 {
    if v == 0 {
        fallback
    } else {
        v.clamp(MIN_NEW_CANVAS_DIMENSION, MAX_NEW_CANVAS_DIMENSION)
    }
}

fn clamp_autosave_threshold_mb(v: u16) -> u16 {
    if v == 0 {
        0
    } else {
        v.clamp(
            MIN_AUTOSAVE_CLEANUP_THRESHOLD_MB,
            MAX_AUTOSAVE_CLEANUP_THRESHOLD_MB,
        )
    }
}

fn round_bucket_pattern_size(v: f64) -> f64 {
    (v.clamp(BUCKET_PATTERN_MIN_SIZE, BUCKET_PATTERN_MAX_SIZE) * 10.0).round() / 10.0
}

fn clamp_finite(value: f64, fallback: f64, min: f64, max: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn encode_color_line_color(color: u32) -> u8 {
    COLOR_LINE_PRESETS
        .iter()
        .position(|&c| c == color)
        .unwrap_or(0) as u8
}

fn decode_color_line_color(index: u8) -> u32 {
    COLOR_LINE_PRESETS
        .get(index as usize)
        .copied()
        .unwrap_or(DEFAULT_COLOR_LINE_COLOR)
}

fn encode_panel_extent(value: Option<f64>) -> u16 {
    match value {
        Some(v) if v.is_finite() && v > 0.0 => v.clamp(0.0, 65535.0).round() as u16,
        _ => 0,
    }
}

fn decode_panel_extent(low: u8, high: u8) -> Option<f64> {
    let raw = u16::from_le_bytes([low, high]);
    if raw == 0 { None } else { Some(raw as f64) }
}

/// 将笔刷直径规范化到干净数值（`< 60.0` 按 `0.5` 步进吸附，`>= 60.0` 四舍五入为整数），消除 IEEE754 长尾浮点噪声。
pub fn round_stroke_width(value: f64) -> f64 {
    round_stroke_width_clamped(value, PEN_STROKE_MIN, PEN_STROKE_MAX)
}

/// 将笔刷直径夹紧至 `[min, max]` 并做干净舍入（`< 60.0` 按 `0.5` 步进，`>= 60.0` 取整）。
pub fn round_stroke_width_clamped(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() {
        return min;
    }
    let clamped = value.clamp(min, max);
    let rounded = if clamped < 60.0 {
        (clamped * 2.0).round() / 2.0
    } else {
        clamped.round()
    };
    rounded.clamp(min, max)
}

/// 将 `0.0..=1.0` 比例四舍五入至 2 位小数（整数百分比 `0.00..=1.00`）。
pub fn round_ratio(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// 将压感曲线系数夹紧并四舍五入至 2 位小数。
pub fn round_stylus_curve(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.85;
    }
    let clamped = value.clamp(STYLUS_CURVE_LOWER_BOUND, STYLUS_CURVE_UPPER_BOUND);
    ((clamped * 100.0).round() / 100.0).clamp(STYLUS_CURVE_LOWER_BOUND, STYLUS_CURVE_UPPER_BOUND)
}

fn encode_ratio_byte(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round().clamp(0.0, 255.0) as u8
}

fn decode_ratio_byte(value: u8) -> f64 {
    round_ratio(value as f64 / 255.0)
}

fn encode_pen_stroke_width(value: f64) -> u16 {
    let clamped = value.clamp(PEN_STROKE_MIN, PEN_STROKE_MAX);
    if clamped <= PEN_STROKE_MIN {
        return 0;
    }
    if clamped >= PEN_STROKE_MAX {
        return 0xFFFF;
    }
    let num = (clamped / PEN_STROKE_MIN).ln();
    let den = (PEN_STROKE_MAX / PEN_STROKE_MIN).ln();
    let norm = if den == 0.0 { 0.0 } else { num / den };
    (norm * 65535.0).round().clamp(0.0, 65535.0) as u16
}

fn decode_pen_stroke_width_v10(raw: u16) -> f64 {
    if raw == 0 {
        return PEN_STROKE_MIN;
    }
    if raw == 0xFFFF {
        return PEN_STROKE_MAX;
    }
    let t = raw as f64 / 65535.0;
    let ratio = PEN_STROKE_MAX / PEN_STROKE_MIN;
    round_stroke_width(PEN_STROKE_MIN * ratio.powf(t))
}

fn encode_stylus_factor(value: f64, lower: f64, upper: f64) -> u8 {
    let clamped = value.clamp(lower, upper);
    if upper <= lower {
        return 0;
    }
    let norm = (clamped - lower) / (upper - lower);
    (norm * 255.0).round().clamp(0.0, 255.0) as u8
}

fn decode_stylus_factor(value: u8, lower: f64, upper: f64) -> f64 {
    let t = value as f64 / 255.0;
    let raw = lower + (upper - lower) * t;
    ((raw * 100.0).round() / 100.0).clamp(lower, upper)
}

fn encode_optional_slider_range(value: PenStrokeSliderRange, fallback: PenStrokeSliderRange) -> u8 {
    if value == fallback {
        0
    } else {
        (value as u8) + 1
    }
}

fn decode_optional_slider_range(raw: u8, fallback: PenStrokeSliderRange) -> PenStrokeSliderRange {
    if raw == 0 {
        fallback
    } else {
        PenStrokeSliderRange::from_u8(raw - 1)
    }
}

#[cfg(test)]
mod appearance_tuning_tests {
    use super::*;

    #[test]
    fn default_tuning_is_balanced_gray_scheme_b() {
        let tuning = AppearanceTuning::default();
        assert_eq!(tuning.dark_tone, DarkThemeTone::BalancedGray);
        assert!((tuning.dark_brightness - 0.50).abs() < 1e-9);
    }

    #[test]
    fn tone_presets_and_brightness_classification() {
        let a = AppearanceTuning::from_tone(DarkThemeTone::DeepGraphite);
        assert_eq!(a.dark_tone, DarkThemeTone::DeepGraphite);
        assert!((a.dark_brightness - 0.25).abs() < 1e-9);

        let b = AppearanceTuning::from_tone(DarkThemeTone::BalancedGray);
        assert_eq!(b.dark_tone, DarkThemeTone::BalancedGray);
        assert!((b.dark_brightness - 0.50).abs() < 1e-9);

        let c = AppearanceTuning::from_tone(DarkThemeTone::SoftNeutral);
        assert_eq!(c.dark_tone, DarkThemeTone::SoftNeutral);
        assert!((c.dark_brightness - 0.80).abs() < 1e-9);

        let low = AppearanceTuning::from_brightness(-0.4);
        assert_eq!(low.dark_tone, DarkThemeTone::DeepGraphite);
        assert!((low.dark_brightness - 0.0).abs() < 1e-9);

        let high = AppearanceTuning::from_brightness(1.8);
        assert_eq!(high.dark_tone, DarkThemeTone::SoftNeutral);
        assert!((high.dark_brightness - 1.0).abs() < 1e-9);

        let nan = AppearanceTuning::from_brightness(f64::NAN);
        assert_eq!(nan.dark_tone, DarkThemeTone::BalancedGray);
        assert!((nan.dark_brightness - 0.50).abs() < 1e-9);
    }

    #[test]
    fn companion_json_roundtrip_and_fallback() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "misarin2_appearance_tuning_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        let prefs_path = tmp_dir.join(PREFERENCES_FILE_NAME);

        // Missing file safely returns Scheme B defaults.
        let missing = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(missing, AppearanceTuning::default());

        // Round-trip save & load companion JSON without affecting v45 binary preferences.
        let saved = AppearanceTuning::from_brightness(0.84);
        saved.save_companion_best_effort(&prefs_path);
        let loaded = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(loaded.dark_tone, DarkThemeTone::SoftNeutral);
        assert!((loaded.dark_brightness - 0.84).abs() < 1e-9);

        // Preserve the v51 prefix including the reserved byte at index 80.
        let mut prefs = AppPreferences::default();
        assert!(prefs.selection_pen_pressure_enabled);
        assert!(prefs.brush_cursor_follows_pressure);
        assert!(!prefs.eyedropper_ignore_layer_effects);
        assert!(prefs.lasso_mask_enabled);
        let encoded_default = prefs.encode();
        assert_eq!(encoded_default.len(), PREFERENCES_V58_BYTE_LEN);
        let mut legacy_v57 = encoded_default[..PREFERENCES_V57_BYTE_LEN].to_vec();
        legacy_v57[0] = 57;
        let decoded_v57 = AppPreferences::decode(&legacy_v57);
        assert_eq!(decoded_v57.spray_texture, SprayTexturePreference::Solid);
        assert_eq!(decoded_v57.spray_flow, 100);
        assert_eq!(decoded_v57.scatter_texture, ScatterTexturePreference::Circle);
        assert_eq!(decoded_v57.scatter_stroke_width, SCATTER_DEFAULT_WIDTH);
        let mut legacy_v55 = encoded_default[..PREFERENCES_V55_BYTE_LEN].to_vec();
        legacy_v55[0] = 55;
        assert_eq!(
            AppPreferences::decode(&legacy_v55).liquify_options,
            LiquifyOptions::default()
        );
        let mut legacy_v54 = encoded_default[..PREFERENCES_V54_BYTE_LEN].to_vec();
        legacy_v54[0] = 54;
        assert_eq!(
            AppPreferences::decode(&legacy_v54).shape_tool_origin,
            ShapeOriginPreference::TopLeft
        );
        let mut legacy_v53 = encoded_default[..PREFERENCES_V53_BYTE_LEN].to_vec();
        legacy_v53[0] = 53;
        let decoded_v53 = AppPreferences::decode(&legacy_v53);
        assert_eq!(decoded_v53.bucket_texture, BucketTexturePreference::Solid);
        assert_eq!(decoded_v53.bucket_pattern_size, BUCKET_PATTERN_DEFAULT_SIZE);
        assert_eq!(
            decoded_v53.bucket_pattern_density,
            BUCKET_PATTERN_DEFAULT_DENSITY
        );
        let mut legacy_v51 = encoded_default[..PREFERENCES_V51_BYTE_LEN].to_vec();
        legacy_v51[0] = 51;
        assert_eq!(
            AppPreferences::decode(&legacy_v51).enclose,
            EncloseFillPreferences::default()
        );
        assert_eq!(encoded_default[80], 0);
        prefs.selection_pen_pressure_enabled = false;
        prefs.brush_cursor_follows_pressure = false;
        prefs.eyedropper_ignore_layer_effects = true;
        prefs.lasso_mask_enabled = false;
        let decoded_off = AppPreferences::decode(&prefs.encode());
        assert!(!decoded_off.selection_pen_pressure_enabled);
        assert!(!decoded_off.brush_cursor_follows_pressure);
        assert!(decoded_off.eyedropper_ignore_layer_effects);
        assert!(!decoded_off.lasso_mask_enabled);
        let mut legacy_v46 = encoded_default[..PREFERENCES_V46_BYTE_LEN].to_vec();
        legacy_v46[0] = 46;
        assert!(AppPreferences::decode(&legacy_v46).selection_pen_pressure_enabled);
        let mut legacy_v47 = encoded_default[..PREFERENCES_V47_BYTE_LEN].to_vec();
        legacy_v47[0] = 47;
        assert!(AppPreferences::decode(&legacy_v47).brush_cursor_follows_pressure);
        let mut legacy_v48 = encoded_default[..PREFERENCES_V48_BYTE_LEN].to_vec();
        legacy_v48[0] = 48;
        assert!(!AppPreferences::decode(&legacy_v48).eyedropper_ignore_layer_effects);
        let mut legacy_v49 = encoded_default[..PREFERENCES_V49_BYTE_LEN].to_vec();
        legacy_v49[0] = 49;
        assert!(AppPreferences::decode(&legacy_v49).lasso_mask_enabled);
        let mut legacy_v50 = encoded_default[..PREFERENCES_V50_BYTE_LEN].to_vec();
        legacy_v50[0] = 50;
        assert!(AppPreferences::decode(&legacy_v50).lasso_mask_enabled);

        // Corrupted JSON falls back cleanly to Scheme B defaults.
        let json_path = AppearanceTuning::companion_path_for(&prefs_path);
        fs::write(&json_path, "{broken json").unwrap();
        let fallback = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(fallback, AppearanceTuning::default());

        // Legacy JSON missing onboarding / optional feature fields deserializes backward-compatibly.
        fs::write(
            &json_path,
            r#"{"dark_tone":"DeepGraphite","dark_brightness":0.25,"canvas_filter_mode":"Nearest"}"#,
        )
        .unwrap();
        let legacy = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(legacy.dark_tone, DarkThemeTone::DeepGraphite);
        assert!(!legacy.onboarding_completed);
        assert!(legacy.feature_streamline);
        assert!(legacy.feature_virtual_pressure);
        assert!(legacy.feature_palette_area);
        assert!(legacy.feature_favorite_brushes_area);
        assert!(legacy.feature_plugins);

        // Full round-trip of onboarding and optional feature fields.
        let mut custom = AppearanceTuning::default();
        custom.onboarding_completed = true;
        custom.feature_streamline = false;
        custom.feature_virtual_pressure = false;
        custom.feature_palette_area = true;
        custom.feature_favorite_brushes_area = false;
        custom.feature_plugins = false;
        custom.save_companion_best_effort(&prefs_path);
        let reloaded = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(reloaded, custom);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn exit_confirm_mode_defaults_and_roundtrips() {
        let legacy: AppearanceTuning = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.exit_confirm_mode, ExitConfirmMode::AllCanvases);

        for mode in [
            ExitConfirmMode::Never,
            ExitConfirmMode::CurrentCanvas,
            ExitConfirmMode::AllCanvases,
        ] {
            let mut tuning = AppearanceTuning::default();
            tuning.exit_confirm_mode = mode;
            let raw = serde_json::to_string(&tuning).unwrap();
            let decoded: AppearanceTuning = serde_json::from_str(&raw).unwrap();
            assert_eq!(decoded.exit_confirm_mode, mode);
        }
    }

    #[test]
    fn show_tooltips_defaults_and_roundtrips() {
        assert!(AppearanceTuning::default().show_tooltips);

        let legacy: AppearanceTuning = serde_json::from_str("{}").unwrap();
        assert!(legacy.show_tooltips);

        for enabled in [false, true] {
            let mut tuning = AppearanceTuning::default();
            tuning.show_tooltips = enabled;
            let raw = serde_json::to_string(&tuning).unwrap();
            let decoded: AppearanceTuning = serde_json::from_str(&raw).unwrap();
            assert_eq!(decoded.show_tooltips, enabled);
        }
    }

    #[test]
    fn pen_stroke_width_and_ratio_byte_roundtrip_exact_without_float_tail() {
        // Specifically guard against 12.0 -> 12.000068945223807 regression.
        assert_eq!(
            decode_pen_stroke_width_v10(encode_pen_stroke_width(12.0)),
            12.0
        );
        assert_eq!(
            decode_pen_stroke_width_v10(encode_pen_stroke_width(12.5)),
            12.5
        );
        assert_eq!(
            decode_pen_stroke_width_v10(encode_pen_stroke_width(42.5)),
            42.5
        );

        // Exhaustive check: every 0.5 step in 1.0..=60.0 round-trips identically.
        for half_steps in 2..=120 {
            let expected = half_steps as f64 * 0.5;
            let raw = encode_pen_stroke_width(expected);
            let decoded = decode_pen_stroke_width_v10(raw);
            assert_eq!(
                decoded, expected,
                "pen width {expected} drifted to {decoded} (raw={raw})"
            );
        }

        // Exhaustive check: every integer in 60..=5000 round-trips identically.
        for px in 60..=5000 {
            let expected = px as f64;
            let raw = encode_pen_stroke_width(expected);
            let decoded = decode_pen_stroke_width_v10(raw);
            assert_eq!(
                decoded, expected,
                "pen width {expected} drifted to {decoded} (raw={raw})"
            );
        }

        // Exhaustive check: every integer percentage 0..=100 round-trips cleanly.
        for pct in 0..=100 {
            let expected = pct as f64 / 100.0;
            let raw = encode_ratio_byte(expected);
            let decoded = decode_ratio_byte(raw);
            assert!(
                (decoded - expected).abs() < 1e-12,
                "ratio {expected} drifted to {decoded} (raw={raw})"
            );
        }
    }

    #[test]
    fn grab_diameter_is_independent_and_legacy_preferences_keep_the_default() {
        let prefs = AppPreferences {
            grab_stroke_width: 427.0,
            liquify_stroke_width: 163.0,
            ..AppPreferences::default()
        };
        let mut bytes = prefs.encode();
        assert_eq!(bytes.len(), PREFERENCES_V58_BYTE_LEN);
        assert_eq!(AppPreferences::decode(&bytes).grab_stroke_width, 427.0);
        let mut small = prefs.clone();
        small.grab_stroke_width = 18.5;
        assert_eq!(
            AppPreferences::decode(&small.encode()).grab_stroke_width,
            18.5
        );
        let mut json = serde_json::to_value(&prefs).unwrap();
        json.as_object_mut().unwrap().remove("grab_stroke_width");
        assert_eq!(
            serde_json::from_value::<AppPreferences>(json)
                .unwrap()
                .grab_stroke_width,
            86.0
        );
        assert_eq!(AppPreferences::decode(&bytes[..99]).grab_stroke_width, 86.0);
        bytes[0] = 56;
        let migrated = AppPreferences::decode(&bytes[..PREFERENCES_V56_BYTE_LEN]);
        assert_eq!(migrated.grab_stroke_width, 86.0);
        assert_eq!(migrated.liquify_stroke_width, 163.0);
    }

    #[test]
    fn liquify_preferences_v56_roundtrip_and_upgrade() {
        let mut prefs = AppPreferences::default();
        assert_eq!(prefs.liquify_mix, 0.0);
        for mode in 0..6 {
            prefs.liquify_options = LiquifyOptions {
                mode: LiquifyMode::from_u8(mode),
                size_pressure: mode % 2 == 0,
                strength_pressure: mode % 3 == 0,
            };
            let encoded = prefs.encode();
            assert_eq!(encoded[95], mode);
            assert_eq!(
                AppPreferences::decode(&encoded).liquify_options,
                prefs.liquify_options
            );
        }
        let mut old = prefs.encode();
        old[0] = 55;
        old[70] = encode_ratio_byte(0.25);
        let migrated = AppPreferences::decode(&old[..PREFERENCES_V55_BYTE_LEN]);
        assert_eq!(migrated.liquify_options, LiquifyOptions::default());
        assert_eq!(migrated.liquify_mix, 0.0);
        assert_eq!(migrated.liquify_stroke_width, prefs.liquify_stroke_width);
    }

    #[test]
    fn bucket_texture_preferences_v54_roundtrip() {
        for (texture, size, density) in [
            (BucketTexturePreference::Solid, 4.0, 35),
            (BucketTexturePreference::Screentone, 6.5, 55),
            (BucketTexturePreference::MangaGrid, 128.0, 95),
            (BucketTexturePreference::Screentone, 1.0, 5),
        ] {
            let mut prefs = AppPreferences::default();
            prefs.bucket_texture = texture;
            prefs.bucket_pattern_size = size;
            prefs.bucket_pattern_density = density;
            let encoded = prefs.encode();
            assert_eq!(encoded.len(), PREFERENCES_V58_BYTE_LEN);
            let decoded = AppPreferences::decode(&encoded);
            assert_eq!(decoded.bucket_texture, texture);
            assert_eq!(decoded.bucket_pattern_size, size);
            assert_eq!(decoded.bucket_pattern_density, density);
        }

        let mut out_of_range = AppPreferences::default();
        out_of_range.bucket_pattern_size = 999.0;
        out_of_range.bucket_pattern_density = 250;
        let decoded = AppPreferences::decode(&out_of_range.encode());
        assert_eq!(decoded.bucket_pattern_size, BUCKET_PATTERN_MAX_SIZE);
        assert_eq!(decoded.bucket_pattern_density, BUCKET_PATTERN_MAX_DENSITY);
    }

    #[test]
    fn shape_origin_preference_v55_roundtrip() {
        for origin in [ShapeOriginPreference::TopLeft, ShapeOriginPreference::Center] {
            let mut prefs = AppPreferences::default();
            prefs.shape_tool_origin = origin;
            let encoded = prefs.encode();
            assert_eq!(encoded.len(), PREFERENCES_V58_BYTE_LEN);
            let decoded = AppPreferences::decode(&encoded);
            assert_eq!(decoded.shape_tool_origin, origin);
        }
    }

    #[test]
    fn spray_and_scatter_preferences_v58_roundtrip_and_upgrade() {
        let mut prefs = AppPreferences::default();
        prefs.spray_texture = SprayTexturePreference::Screentone;
        prefs.spray_flow = 68;
        prefs.spray_hardness = 35;
        prefs.spray_screentone_spacing = 18.5;
        prefs.spray_screentone_angle = 30;
        prefs.spray_screentone_softness = 22;
        prefs.scatter_stroke_width = 240.0;
        prefs.scatter_stroke_slider_range = PenStrokeSliderRange::Medium;
        prefs.scatter_texture = ScatterTexturePreference::Leaf;
        prefs.scatter_particle_size = 34;
        prefs.scatter_density = 72;
        prefs.scatter_size_jitter = 80;
        prefs.scatter_rotation_jitter = 35;
        prefs.scatter_angle = -25;
        prefs.scatter_opacity_jitter = 40;
        prefs.scatter_hue_jitter = 18;
        prefs.scatter_lightness_jitter = 28;
        prefs.scatter_aspect_ratio = 45;

        let encoded = prefs.encode();
        assert_eq!(encoded.len(), PREFERENCES_V58_BYTE_LEN);
        let decoded = AppPreferences::decode(&encoded);
        assert_eq!(decoded.spray_texture, SprayTexturePreference::Screentone);
        assert_eq!(decoded.spray_flow, 68);
        assert_eq!(decoded.spray_hardness, 35);
        assert_eq!(decoded.spray_screentone_spacing, 18.5);
        assert_eq!(decoded.spray_screentone_angle, 30);
        assert_eq!(decoded.spray_screentone_softness, 22);
        assert_eq!(decoded.scatter_stroke_width, 240.0);
        assert_eq!(
            decoded.scatter_stroke_slider_range,
            PenStrokeSliderRange::Medium
        );
        assert_eq!(decoded.scatter_texture, ScatterTexturePreference::Leaf);
        assert_eq!(decoded.scatter_particle_size, 34);
        assert_eq!(decoded.scatter_density, 72);
        assert_eq!(decoded.scatter_size_jitter, 80);
        assert_eq!(decoded.scatter_rotation_jitter, 35);
        assert_eq!(decoded.scatter_angle, -25);
        assert_eq!(decoded.scatter_opacity_jitter, 40);
        assert_eq!(decoded.scatter_hue_jitter, 18);
        assert_eq!(decoded.scatter_lightness_jitter, 28);
        assert_eq!(decoded.scatter_aspect_ratio, 45);
    }
}
