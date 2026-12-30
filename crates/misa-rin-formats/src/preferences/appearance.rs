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

/// 默认左侧工具栏工具顺序（按 5 个逻辑分组排列，共 24 项）。
pub const DEFAULT_TOOLBAR_TOOL_ORDER: &[&str] = &[
    // 组 1：选区与移动
    "selection",
    "lasso",
    "magic_wand",
    "selection_pen",
    "layer_adjust",
    "crop",
    // 组 2：绘制与变形擦除
    "pen",
    "perspective_pen",
    "spray",
    "scatter",
    "smudge",
    "grab",
    "liquify",
    "eraser",
    "intersect_eraser",
    // 组 3：填色与取色
    "bucket",
    "enclose_fill",
    "eyedropper",
    // 组 4：矢量形状文本
    "curve_pen",
    "vector_pen",
    "shape",
    "text",
    // 组 5：画布导航
    "hand",
    "rotate",
];

/// 工具预设：「精简」（10 项高频基础工具）。
pub const TOOLBAR_PRESET_MINIMAL_VISIBLE: &[&str] = &[
    "selection",
    "lasso",
    "layer_adjust",
    "pen",
    "smudge",
    "eraser",
    "bucket",
    "eyedropper",
    "hand",
    "rotate",
];

/// 工具预设：「常规」（18 项日常插画工具）。
pub const TOOLBAR_PRESET_STANDARD_VISIBLE: &[&str] = &[
    "selection",
    "lasso",
    "magic_wand",
    "layer_adjust",
    "crop",
    "pen",
    "spray",
    "scatter",
    "smudge",
    "liquify",
    "eraser",
    "bucket",
    "enclose_fill",
    "eyedropper",
    "shape",
    "text",
    "hand",
    "rotate",
];

/// 返回默认分组索引（0..=4），用于默认顺序下自动在分组边界插入分割线。
pub fn default_toolbar_tool_group(id: &str) -> u8 {
    match id {
        "selection" | "lasso" | "magic_wand" | "selection_pen" | "layer_adjust" | "crop" => 0,
        "pen" | "perspective_pen" | "spray" | "scatter" | "smudge" | "grab" | "liquify"
        | "eraser" | "intersect_eraser" => 1,
        "bucket" | "enclose_fill" | "eyedropper" => 2,
        "curve_pen" | "vector_pen" | "shape" | "text" => 3,
        _ => 4,
    }
}

/// 返回默认左侧工具栏工具顺序列表。
pub fn default_toolbar_tool_order() -> Vec<String> {
    DEFAULT_TOOLBAR_TOOL_ORDER
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

/// 独立持久化的外观与扩展精细调优配置（伴生 JSON `appearance_tuning.json`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// 左侧工具栏工具显示顺序（按稳定工具 ID 排列；为空或缺失项自动补全默认顺序）。
    #[serde(default = "default_toolbar_tool_order")]
    pub toolbar_tool_order: Vec<String>,
    /// 左侧工具栏隐藏的工具 ID 列表（默认为空，即全部显示；至少保留 1 个可见工具）。
    #[serde(default)]
    pub toolbar_hidden_tools: Vec<String>,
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
            toolbar_tool_order: default_toolbar_tool_order(),
            toolbar_hidden_tools: Vec::new(),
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

    /// 规范化字段（夹紧 `0.0..=1.0`、保留 2 位小数、对齐最近档位、补齐并校验工具栏配置）。
    pub fn sanitize(&mut self) {
        self.dark_brightness = normalize_dark_brightness(self.dark_brightness);
        self.dark_tone = DarkThemeTone::nearest_for_brightness(self.dark_brightness);
        if self.timelapse_default_resolution > 2 {
            self.timelapse_default_resolution = default_timelapse_resolution();
        }
        self.sanitize_toolbar();
    }

    /// 规范化左侧工具栏顺序与隐藏列表：去重、过滤未知 ID、补齐缺失工具，并保底至少保留 1 个可见工具。
    pub fn sanitize_toolbar(&mut self) {
        let mut normalized_order = Vec::with_capacity(DEFAULT_TOOLBAR_TOOL_ORDER.len());
        for id in &self.toolbar_tool_order {
            if DEFAULT_TOOLBAR_TOOL_ORDER.contains(&id.as_str())
                && !normalized_order.iter().any(|existing| existing == id)
            {
                normalized_order.push(id.clone());
            }
        }
        // Insert the new tool next to Move in pre-crop workspaces.
        if !normalized_order.iter().any(|id| id == "crop")
            && let Some(index) = normalized_order.iter().position(|id| id == "layer_adjust")
        {
            normalized_order.insert(index + 1, "crop".into());
        }
        for &default_id in DEFAULT_TOOLBAR_TOOL_ORDER {
            if !normalized_order
                .iter()
                .any(|existing| existing == default_id)
            {
                normalized_order.push(default_id.to_string());
            }
        }
        self.toolbar_tool_order = normalized_order;

        let mut normalized_hidden = Vec::new();
        for id in &self.toolbar_hidden_tools {
            if DEFAULT_TOOLBAR_TOOL_ORDER.contains(&id.as_str())
                && !normalized_hidden.iter().any(|existing| existing == id)
            {
                normalized_hidden.push(id.clone());
            }
        }
        // 至少保留 1 个可见工具。
        if normalized_hidden.len() >= self.toolbar_tool_order.len() {
            if let Some(first_tool) = self.toolbar_tool_order.first() {
                normalized_hidden.retain(|id| id != first_tool);
            }
        }
        self.toolbar_hidden_tools = normalized_hidden;
    }

    /// 判断当前工具栏顺序是否与默认顺序完全一致。
    pub fn is_default_toolbar_order(&self) -> bool {
        self.toolbar_tool_order.len() == DEFAULT_TOOLBAR_TOOL_ORDER.len()
            && self
                .toolbar_tool_order
                .iter()
                .zip(DEFAULT_TOOLBAR_TOOL_ORDER.iter())
                .all(|(a, b)| a == b)
    }

    /// 返回当前可见集合对应的预设名称：`"minimal"` / `"standard"` / `"all"` / `"custom"`。
    pub fn active_toolbar_preset(&self) -> &'static str {
        if self.toolbar_hidden_tools.is_empty() {
            return "all";
        }
        let matches_visible_set = |visible_set: &[&str]| {
            let expected_hidden_count = DEFAULT_TOOLBAR_TOOL_ORDER.len() - visible_set.len();
            self.toolbar_hidden_tools.len() == expected_hidden_count
                && self
                    .toolbar_hidden_tools
                    .iter()
                    .all(|id| !visible_set.contains(&id.as_str()))
        };
        if matches_visible_set(TOOLBAR_PRESET_MINIMAL_VISIBLE) {
            "minimal"
        } else if matches_visible_set(TOOLBAR_PRESET_STANDARD_VISIBLE) {
            "standard"
        } else {
            "custom"
        }
    }

    /// 设置单个工具在左侧工具栏中的显隐；若尝试隐藏最后一个可见工具则保持不变并返回 `false`。
    pub fn set_toolbar_tool_visible(&mut self, tool_id: &str, visible: bool) -> bool {
        self.sanitize_toolbar();
        if !DEFAULT_TOOLBAR_TOOL_ORDER.contains(&tool_id) {
            return false;
        }
        if visible {
            let before = self.toolbar_hidden_tools.len();
            self.toolbar_hidden_tools.retain(|id| id != tool_id);
            before != self.toolbar_hidden_tools.len()
        } else {
            if self.toolbar_hidden_tools.iter().any(|id| id == tool_id) {
                return false;
            }
            let visible_count = self
                .toolbar_tool_order
                .len()
                .saturating_sub(self.toolbar_hidden_tools.len());
            if visible_count <= 1 {
                return false;
            }
            self.toolbar_hidden_tools.push(tool_id.to_string());
            true
        }
    }

    /// 将工具从 `from_index` 移动到 `to_index`（均为规范化后的 0-based 序号）。
    pub fn reorder_toolbar_tool(&mut self, from_index: usize, to_index: usize) -> bool {
        self.sanitize_toolbar();
        let len = self.toolbar_tool_order.len();
        if from_index >= len || to_index >= len || from_index == to_index {
            return false;
        }
        let item = self.toolbar_tool_order.remove(from_index);
        self.toolbar_tool_order.insert(to_index, item);
        true
    }

    /// 应用快选预设（`"minimal"` / `"standard"` / `"all"`），仅更新显隐列表、保留用户自定义顺序。
    pub fn apply_toolbar_preset(&mut self, preset: &str) -> bool {
        self.sanitize_toolbar();
        let visible_set: Option<&[&str]> = match preset {
            "minimal" => Some(TOOLBAR_PRESET_MINIMAL_VISIBLE),
            "standard" => Some(TOOLBAR_PRESET_STANDARD_VISIBLE),
            "all" => None,
            _ => return false,
        };
        match visible_set {
            None => self.toolbar_hidden_tools.clear(),
            Some(visible) => {
                self.toolbar_hidden_tools = DEFAULT_TOOLBAR_TOOL_ORDER
                    .iter()
                    .filter(|id| !visible.contains(id))
                    .map(|id| (*id).to_string())
                    .collect();
            }
        }
        true
    }

    /// 恢复默认工具栏顺序与全部显示。
    pub fn reset_toolbar_config(&mut self) {
        self.toolbar_tool_order = default_toolbar_tool_order();
        self.toolbar_hidden_tools.clear();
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
        let mut normalized = self.clone();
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
