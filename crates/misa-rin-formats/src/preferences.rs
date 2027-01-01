//! `app_preferences.rinconfig` v60 二进制偏好设置持久化（向后兼容 v1–v59）。
//!
//! 对照原 Dart `lib/app/preferences/{app_preferences.dart, app_preferences_defaults.dart,
//! app_preferences_models.dart, app_preferences_codec.dart, app_preferences_loader.dart,
//! app_preferences_saver.dart}` 1:1 实现。

mod app;
mod appearance;
mod codec;
#[cfg(test)]
mod tests;
mod types;

/// 偏好设置目录名。
pub const PREFERENCES_FOLDER_NAME: &str = "MisaRin";
/// 偏好设置文件名。
pub const PREFERENCES_FILE_NAME: &str = "app_preferences.rinconfig";
/// 外观调优伴生 JSON 文件名（独立于 v45 75 字节二进制布局）。
pub const APPEARANCE_TUNING_FILE_NAME: &str = "appearance_tuning.json";
/// 当前偏好设置二进制格式版本。
pub const PREFERENCES_VERSION: u8 = 60;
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
/// v59 保持 121 字节定长布局，并将 `history_limit == 0` 定义为自动内存预算模式（迁移 v1–v58 默认值 30）。
pub const PREFERENCES_V59_BYTE_LEN: usize = PREFERENCES_V58_BYTE_LEN;
/// v60 追加油漆桶格纹参数块（9 字节固定头 + 变长 UTF-8 `bucket_plaid_preset_id`）。
pub const PREFERENCES_V60_MIN_BYTE_LEN: usize = 130;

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

pub const BUCKET_PLAID_PREF_MIN_TILE_SIZE: f64 = 16.0;
pub const BUCKET_PLAID_PREF_MAX_TILE_SIZE: f64 = 512.0;
pub const BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE: f64 = 96.0;
pub const BUCKET_PLAID_PREF_MIN_ANGLE_DEG: f64 = -180.0;
pub const BUCKET_PLAID_PREF_MAX_ANGLE_DEG: f64 = 180.0;
pub const BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG: f64 = 0.0;
pub const BUCKET_PLAID_PRESET_ID_MAX_BYTES: usize = 256;

/// `history_limit == 0` 表示自动模式（按设备内存与画布尺寸动态分配撤销步数）。
pub const HISTORY_LIMIT_AUTO: u16 = 0;
pub const MIN_HISTORY_LIMIT: u16 = 5;
pub const MAX_HISTORY_LIMIT: u16 = 200;
pub const DEFAULT_HISTORY_LIMIT: u16 = HISTORY_LIMIT_AUTO;
/// v1–v58 旧版默认撤销步数，用于老配置文件自动升级到自动模式。
pub const LEGACY_DEFAULT_HISTORY_LIMIT: u16 = 30;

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

pub use app::{
    AppPreferences, round_ratio, round_stroke_width, round_stroke_width_clamped, round_stylus_curve,
};
pub use appearance::{
    AppearanceTuning, CanvasFilterMode, DEFAULT_TOOLBAR_TOOL_ORDER, DarkThemeTone, ExitConfirmMode,
    TOOLBAR_PRESET_MINIMAL_VISIBLE, TOOLBAR_PRESET_STANDARD_VISIBLE, TouchActionBarMode,
    default_toolbar_tool_group, default_toolbar_tool_order,
};
pub use types::{
    BucketSwallowColorLineMode, BucketTexturePreference, CanvasBackend, EncloseFillPreferences,
    EncloseMode, EncloseTarget, LiquifyMode, LiquifyOptions, LocaleOverride, PenStrokeSliderRange,
    PlaidColorModePreference, ScatterTexturePreference, ShapeOriginPreference, SprayMode,
    SprayTexturePreference, StrokePressureProfile, ThemeMode, WorkspaceLayoutPreference,
};
