use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

use super::APPEARANCE_TUNING_FILE_NAME;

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
