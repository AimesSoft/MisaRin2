//! MisaRin2 动作集（Actions）数据模型、内置默认动作与 `.mra` / JSON 持久化读写。
//!
//! 动作库使用可向后兼容的 JSON 格式序列化（带版本号与字段默认值），
//! 同时支持单动作组导出（`.mra` / `ActionSetFile`）与兼容多形态 JSON 导入。

use std::fmt;
use std::fs;
use std::path::Path;

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};

use crate::{FormatError, Result};

/// 当前 MisaRin2 动作库持久化格式版本号。
pub const ACTION_LIBRARY_VERSION: u32 = 2;

/// `.mra` / JSON 动作组导出文件格式标识。
pub const ACTION_SET_FILE_FORMAT: &str = "misarin-actions";

/// 动作标签颜色（与 Photoshop 动作面板 8 色标签对齐，索引 `0..=7`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionLabelColor {
    #[default]
    None,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Gray,
}

impl ActionLabelColor {
    /// 从 Photoshop `.atn` 颜色索引（`0..=7`）映射标签颜色。
    pub const fn from_ps_color_index(index: u16) -> Self {
        match index {
            1 => Self::Red,
            2 => Self::Orange,
            3 => Self::Yellow,
            4 => Self::Green,
            5 => Self::Blue,
            6 => Self::Purple,
            7 => Self::Gray,
            _ => Self::None,
        }
    }

    /// 转换为 Photoshop 兼容的颜色索引（`0..=7`）。
    pub const fn to_ps_color_index(self) -> u16 {
        match self {
            Self::None => 0,
            Self::Red => 1,
            Self::Orange => 2,
            Self::Yellow => 3,
            Self::Green => 4,
            Self::Blue => 5,
            Self::Purple => 6,
            Self::Gray => 7,
        }
    }
}

/// 动作回放速度模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionPlaybackMode {
    /// 全速连续回放。
    #[default]
    Accelerated,
    /// 逐步回放（每步后刷新画布）。
    StepByStep,
    /// 每步之间按指定秒数暂停。
    PauseSeconds,
}

/// 动作回放选项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionPlaybackOptions {
    pub mode: ActionPlaybackMode,
    pub pause_seconds: f64,
}

impl Default for ActionPlaybackOptions {
    fn default() -> Self {
        Self {
            mode: ActionPlaybackMode::Accelerated,
            pause_seconds: 1.0,
        }
    }
}

/// 动作步骤中对目标图层的引用方式。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerTargetRef {
    /// 当前激活图层。
    #[default]
    Active,
    /// 按图层名称匹配。
    ByName(String),
    /// 上一层（图层栈向上 / Photoshop `Frwr`）。
    Forward,
    /// 下一层（图层栈向下 / Photoshop `Bckw`）。
    Backward,
    /// 最顶层（Photoshop `Frnt`）。
    Front,
    /// 最底层（Photoshop `Back`）。
    Back,
    /// 按 MisaRin2 图层 ID 匹配。
    ById(String),
}

/// 录制的画笔采样点。
///
/// 为控制长笔触动作库体积，序列化为紧凑数组：
/// - 无倾斜时：`[x, y, pressure, dt_ms]`
/// - 含倾斜时：`[x, y, pressure, dt_ms, tilt_x, tilt_y]`
/// 反序列化同时兼容上述紧凑数组与旧版 JSON 对象格式。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordedStrokePoint {
    pub x: f64,
    pub y: f64,
    pub pressure: f64,
    pub tilt_x: f64,
    pub tilt_y: f64,
    pub dt_ms: f64,
}

impl Default for RecordedStrokePoint {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms: 0.0,
        }
    }
}

impl Serialize for RecordedStrokePoint {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let has_tilt = self.tilt_x != 0.0 || self.tilt_y != 0.0;
        let len = if has_tilt { 6 } else { 4 };
        let mut seq = serializer.serialize_seq(Some(len))?;
        seq.serialize_element(&self.x)?;
        seq.serialize_element(&self.y)?;
        seq.serialize_element(&self.pressure)?;
        seq.serialize_element(&self.dt_ms)?;
        if has_tilt {
            seq.serialize_element(&self.tilt_x)?;
            seq.serialize_element(&self.tilt_y)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for RecordedStrokePoint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct PointVisitor;

        impl<'de> Visitor<'de> for PointVisitor {
            type Value = RecordedStrokePoint;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "a compact [x, y, pressure?, dt_ms?, tilt_x?, tilt_y?] array or a point object",
                )
            }

            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut pt = RecordedStrokePoint::default();
                if let Some(x) = seq.next_element::<f64>()? {
                    pt.x = x;
                }
                if let Some(y) = seq.next_element::<f64>()? {
                    pt.y = y;
                }
                if let Some(p) = seq.next_element::<f64>()? {
                    pt.pressure = p;
                }
                if let Some(dt) = seq.next_element::<f64>()? {
                    pt.dt_ms = dt;
                }
                if let Some(tx) = seq.next_element::<f64>()? {
                    pt.tilt_x = tx;
                }
                if let Some(ty) = seq.next_element::<f64>()? {
                    pt.tilt_y = ty;
                }
                while seq.next_element::<de::IgnoredAny>()?.is_some() {}
                Ok(pt)
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut pt = RecordedStrokePoint::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "x" => pt.x = map.next_value()?,
                        "y" => pt.y = map.next_value()?,
                        "pressure" => pt.pressure = map.next_value()?,
                        "tilt_x" => pt.tilt_x = map.next_value()?,
                        "tilt_y" => pt.tilt_y = map.next_value()?,
                        "dt_ms" => pt.dt_ms = map.next_value()?,
                        _ => {
                            let _ = map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(pt)
            }
        }

        deserializer.deserialize_any(PointVisitor)
    }
}

fn default_true() -> bool {
    true
}

fn default_one() -> f64 {
    1.0
}

fn default_brush_size() -> f64 {
    16.0
}

fn default_opaque_black() -> u32 {
    0xFF00_0000
}

fn default_library_version() -> u32 {
    ACTION_LIBRARY_VERSION
}

fn default_action_set_file_format() -> String {
    ACTION_SET_FILE_FORMAT.to_string()
}

/// 动作步骤类型与载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionStepKind {
    /// 直接调用 MisaRin2 协议命令（如 `misarin.apply_filter_direct`、`misarin.resize_image`）。
    Command {
        target: String,
        #[serde(default)]
        params: Value,
        #[serde(default)]
        layer_target: Option<LayerTargetRef>,
    },
    /// 插入停止提示（对应 Photoshop `Stop`）。
    Stop {
        #[serde(default)]
        message: String,
        #[serde(default = "default_true")]
        allow_continue: bool,
    },
    /// 插入菜单命令项（通过命令 ID 触发）。
    MenuItem {
        command_id: String,
        #[serde(default)]
        label: String,
    },
    /// 内嵌脚本步骤。
    Script {
        #[serde(default)]
        title: String,
        #[serde(default)]
        code: String,
    },
    /// 录制的笔触笔画回放步骤。
    BrushStroke {
        tool: String,
        #[serde(default)]
        points: Vec<RecordedStrokePoint>,
        #[serde(default = "default_opaque_black")]
        color_argb: u32,
        #[serde(default = "default_brush_size")]
        brush_size: f64,
        #[serde(default = "default_one")]
        opacity: f64,
        #[serde(default = "default_one")]
        hardness: f64,
        #[serde(default)]
        erase: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brush_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stabilizer_strength: Option<f64>,
        /// Unversioned recordings predate the calibrated low-strength curve.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stabilizer_curve: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        streamline_strength: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spray_mode: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        smudge_strength: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        smudge_softness: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        liquify_strength: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        liquify_softness: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        liquify_mix: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        liquify_options: Option<crate::preferences::LiquifyOptions>,
    },
    /// 从 `.atn` 导入但暂无法直接映射的罕见步骤（保留原始参数供检查或替换）。
    UnsupportedImported {
        ps_event: String,
        #[serde(default)]
        ps_name: String,
        #[serde(default)]
        raw_params: Value,
    },
}

/// 单个动作步骤定义。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionStep {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub detail_lines: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub modal_control: bool,
    #[serde(default)]
    pub has_dialog: bool,
    #[serde(default)]
    pub expanded: bool,
    pub kind: ActionStepKind,
}

/// 单个动作定义（包含若干顺序执行的步骤）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: ActionLabelColor,
    #[serde(default)]
    pub shortcut: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub expanded: bool,
    #[serde(default)]
    pub steps: Vec<ActionStep>,
}

/// 动作组（对应 Photoshop 动作面板中的一个文件夹 / `.atn` 集合）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionSet {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub expanded: bool,
    #[serde(default)]
    pub actions: Vec<ActionDef>,
}

/// MisaRin2 全局动作库持久化状态。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionLibrary {
    // A missing version on disk predates v1. New libraries still default to v2.
    #[serde(default)]
    pub version: u32,
    pub sets: Vec<ActionSet>,
    pub playback_options: ActionPlaybackOptions,
    pub button_mode: bool,
    #[serde(default = "default_true")]
    pub allow_tool_recording: bool,
}

impl Default for ActionLibrary {
    fn default() -> Self {
        Self {
            version: ACTION_LIBRARY_VERSION,
            sets: Vec::new(),
            playback_options: ActionPlaybackOptions::default(),
            button_mode: false,
            allow_tool_recording: true,
        }
    }
}

/// `.mra` / JSON 动作组导入导出文件包装结构。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionSetFile {
    #[serde(default = "default_action_set_file_format")]
    pub format: String,
    #[serde(default = "default_library_version")]
    pub version: u32,
    #[serde(default)]
    pub sets: Vec<ActionSet>,
}

impl ActionSetFile {
    pub fn from_set(set: ActionSet) -> Self {
        Self {
            format: ACTION_SET_FILE_FORMAT.to_string(),
            version: ACTION_LIBRARY_VERSION,
            sets: vec![set],
        }
    }

    pub fn from_sets(sets: Vec<ActionSet>) -> Self {
        Self {
            format: ACTION_SET_FILE_FORMAT.to_string(),
            version: ACTION_LIBRARY_VERSION,
            sets,
        }
    }
}

/// 构建内置「默认动作 / Default Actions」动作组列表，包含 4 个开箱即可播放的实用动作。
pub fn default_action_sets() -> Vec<ActionSet> {
    let soft_glow = ActionDef {
        id: "builtin_soft_glow".to_string(),
        name: "柔和柔光 (Soft Glow)".to_string(),
        color: ActionLabelColor::Blue,
        shortcut: String::new(),
        enabled: true,
        expanded: false,
        steps: vec![
            ActionStep {
                id: "builtin_soft_glow_s1".to_string(),
                name: "复制当前图层".to_string(),
                summary: "复制当前激活图层".to_string(),
                detail_lines: vec!["目标图层: 当前图层".to_string()],
                enabled: true,
                modal_control: false,
                has_dialog: false,
                expanded: false,
                kind: ActionStepKind::Command {
                    target: "misarin.duplicate_layer".to_string(),
                    params: json!({}),
                    layer_target: Some(LayerTargetRef::Active),
                },
            },
            ActionStep {
                id: "builtin_soft_glow_s2".to_string(),
                name: "高斯模糊".to_string(),
                summary: "半径 12.0 px（回放时弹出对话框微调）".to_string(),
                detail_lines: vec![
                    "滤镜: GaussianBlur".to_string(),
                    "半径 (p1): 12.0 px".to_string(),
                ],
                enabled: true,
                modal_control: true,
                has_dialog: true,
                expanded: false,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "GaussianBlur",
                        "p1": 12.0,
                        "p2": 0.0,
                        "p3": 0.0,
                        "int_param": 0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            },
            ActionStep {
                id: "builtin_soft_glow_s3".to_string(),
                name: "设置混合模式".to_string(),
                summary: "混合模式: 滤色 (Screen)".to_string(),
                detail_lines: vec!["混合模式: Screen".to_string()],
                enabled: true,
                modal_control: false,
                has_dialog: false,
                expanded: false,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_blend_mode".to_string(),
                    params: json!({
                        "mode": "Screen"
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            },
            ActionStep {
                id: "builtin_soft_glow_s4".to_string(),
                name: "设置图层不透明度".to_string(),
                summary: "不透明度: 65%".to_string(),
                detail_lines: vec!["不透明度: 0.65 (65%)".to_string()],
                enabled: true,
                modal_control: false,
                has_dialog: false,
                expanded: false,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_opacity".to_string(),
                    params: json!({
                        "opacity": 0.65
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            },
        ],
    };

    let bw_contrast = ActionDef {
        id: "builtin_bw_contrast".to_string(),
        name: "黑白高反差 (B&W Contrast)".to_string(),
        color: ActionLabelColor::Gray,
        shortcut: String::new(),
        enabled: true,
        expanded: false,
        steps: vec![
            ActionStep {
                id: "builtin_bw_contrast_s1".to_string(),
                name: "黑白调整".to_string(),
                summary: "转为黑白影调".to_string(),
                detail_lines: vec!["滤镜: BlackAndWhite".to_string()],
                enabled: true,
                modal_control: false,
                has_dialog: true,
                expanded: false,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "BlackAndWhite",
                        "p1": 0.0,
                        "p2": 100.0,
                        "p3": 0.0,
                        "int_param": 0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            },
            ActionStep {
                id: "builtin_bw_contrast_s2".to_string(),
                name: "亮度 / 对比度".to_string(),
                summary: "亮度 0，对比度 +25%".to_string(),
                detail_lines: vec![
                    "滤镜: BrightnessContrast".to_string(),
                    "亮度: 0.0".to_string(),
                    "对比度: 0.25 (+25%)".to_string(),
                ],
                enabled: true,
                modal_control: false,
                has_dialog: true,
                expanded: false,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "BrightnessContrast",
                        "brightness": 0.0,
                        "contrast": 0.25,
                        "p1": 0.0,
                        "p2": 25.0,
                        "p3": 0.0,
                        "int_param": 0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            },
        ],
    };

    let resize_1024 = ActionDef {
        id: "builtin_resize_1024".to_string(),
        name: "像素缩放至 1024px (Resize 1024px)".to_string(),
        color: ActionLabelColor::Green,
        shortcut: String::new(),
        enabled: true,
        expanded: false,
        steps: vec![ActionStep {
            id: "builtin_resize_1024_s1".to_string(),
            name: "图像大小".to_string(),
            summary: "1024 × 1024 px · Lanczos".to_string(),
            detail_lines: vec![
                "宽度: 1024 px".to_string(),
                "高度: 1024 px".to_string(),
                "重采样: Lanczos".to_string(),
            ],
            enabled: true,
            modal_control: false,
            has_dialog: true,
            expanded: false,
            kind: ActionStepKind::Command {
                target: "misarin.resize_image".to_string(),
                params: json!({
                    "width": 1024,
                    "height": 1024,
                    "resample": "Lanczos"
                }),
                layer_target: None,
            },
        }],
    };

    let invert = ActionDef {
        id: "builtin_invert".to_string(),
        name: "负片反色 (Invert)".to_string(),
        color: ActionLabelColor::Purple,
        shortcut: String::new(),
        enabled: true,
        expanded: false,
        steps: vec![ActionStep {
            id: "builtin_invert_s1".to_string(),
            name: "颜色反相".to_string(),
            summary: "反转当前图层 RGB 通道".to_string(),
            detail_lines: vec!["滤镜: Invert".to_string()],
            enabled: true,
            modal_control: false,
            has_dialog: false,
            expanded: false,
            kind: ActionStepKind::Command {
                target: "misarin.apply_filter_direct".to_string(),
                params: json!({
                    "kind": "Invert"
                }),
                layer_target: Some(LayerTargetRef::Active),
            },
        }],
    };

    vec![ActionSet {
        id: "builtin_default_actions".to_string(),
        name: "默认动作 / Default Actions".to_string(),
        expanded: true,
        actions: vec![soft_glow, bw_contrast, resize_1024, invert],
    }]
}

/// 构建带内置「默认动作 / Default Actions」动作组的默认全局动作库。
pub fn default_action_library() -> ActionLibrary {
    ActionLibrary {
        version: ACTION_LIBRARY_VERSION,
        sets: default_action_sets(),
        playback_options: ActionPlaybackOptions::default(),
        button_mode: false,
        allow_tool_recording: true,
    }
}

fn strip_utf8_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

/// 从 JSON 字节流解析全局动作库（`ActionLibrary`）。
pub fn parse_action_library_json(bytes: &[u8]) -> Result<ActionLibrary> {
    let clean = strip_utf8_bom(bytes);
    if clean.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(FormatError::InvalidData("动作库 JSON 内容为空".to_string()));
    }
    // Load straight into the library during startup. A second JSON tree for
    // every high-rate sample is expensive even when the actions panel is shut.
    let mut lib: ActionLibrary = match serde_json::from_slice(clean) {
        Ok(lib) => lib,
        // The original reader accepted duplicate keys (last value wins).
        Err(err) if err.is_data() => serde_json::from_value(serde_json::from_slice(clean)?)?,
        Err(err) => return Err(err.into()),
    };
    if lib.version < 2 {
        // v1 persisted `allow_tool_recording: false` by default, preventing canvas drawing
        // from being captured out-of-the-box; migrate existing v1 libraries once to v2 default.
        lib.allow_tool_recording = true;
        lib.version = ACTION_LIBRARY_VERSION;
    }
    Ok(lib)
}

/// 将全局动作库序列化为紧凑 JSON 字节数组（显著减小含大量画布笔触时的体积与落盘耗时）。
pub fn serialize_action_library_json(lib: &ActionLibrary) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(lib)?)
}

/// 将单个动作组包装为 `.mra`（`ActionSetFile`）JSON 字节数组导出。
pub fn export_action_set_json(set: &ActionSet) -> Result<Vec<u8>> {
    let file = ActionSetFile::from_set(set.clone());
    Ok(serde_json::to_vec(&file)?)
}

/// 将多个动作组包装为 `.mra`（`ActionSetFile`）JSON 字节数组导出。
pub fn export_action_sets_json(sets: &[ActionSet]) -> Result<Vec<u8>> {
    let file = ActionSetFile::from_sets(sets.to_vec());
    Ok(serde_json::to_vec(&file)?)
}

/// 从 `.mra` / JSON 字节流导入一个或多个动作组。
///
/// 同时兼容以下 4 种结构：
/// 1. `ActionSetFile`（含 `"format": "misarin-actions"` 与 `"sets"`）
/// 2. 整库 `ActionLibrary`（含 `"sets"` 数组）
/// 3. 单个 `ActionSet`（含 `"actions"` 数组）
/// 4. 顶层 `ActionSet` JSON 数组
pub fn import_action_sets_from_json(bytes: &[u8]) -> Result<Vec<ActionSet>> {
    let clean = strip_utf8_bom(bytes);
    if clean.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(FormatError::InvalidData("动作集 JSON 内容为空".to_string()));
    }

    let raw: Value = serde_json::from_slice(clean)?;
    match &raw {
        Value::Array(_) => {
            let sets: Vec<ActionSet> = serde_json::from_value(raw)?;
            Ok(sets)
        }
        Value::Object(map) => {
            if let Some(format_val) = map.get("format") {
                let format_str = format_val.as_str().unwrap_or_default();
                if !format_str.is_empty() && format_str != ACTION_SET_FILE_FORMAT {
                    return Err(FormatError::Unsupported(format!(
                        "不支持的动作文件格式标识: {format_str}"
                    )));
                }
                let file: ActionSetFile = serde_json::from_value(raw)?;
                return Ok(file.sets);
            }
            if map.contains_key("sets") {
                let lib: ActionLibrary = serde_json::from_value(raw)?;
                return Ok(lib.sets);
            }
            if map.contains_key("actions") {
                let set: ActionSet = serde_json::from_value(raw)?;
                return Ok(vec![set]);
            }
            Err(FormatError::InvalidData(
                "无法识别的动作 JSON 结构：缺少 sets 或 actions 字段".to_string(),
            ))
        }
        _ => Err(FormatError::InvalidData(
            "动作 JSON 根节点必须为对象或数组".to_string(),
        )),
    }
}

/// 从磁盘文件读取全局动作库 JSON。
pub fn load_action_library_file<P: AsRef<Path>>(path: P) -> Result<ActionLibrary> {
    let bytes = fs::read(path)?;
    parse_action_library_json(&bytes)
}

/// 将全局动作库保存为磁盘 JSON 文件。
pub fn save_action_library_file<P: AsRef<Path>>(path: P, lib: &ActionLibrary) -> Result<()> {
    let bytes = serialize_action_library_json(lib)?;
    fs::write(path, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_library_has_four_playable_builtin_actions() {
        let lib = default_action_library();
        assert_eq!(lib.version, ACTION_LIBRARY_VERSION);
        assert_eq!(lib.sets.len(), 1);
        assert!(!lib.button_mode);
        assert!(lib.allow_tool_recording);
        assert_eq!(lib.playback_options.mode, ActionPlaybackMode::Accelerated);

        let default_set = &lib.sets[0];
        assert_eq!(default_set.actions.len(), 4);

        // 1. Soft Glow
        let soft_glow = &default_set.actions[0];
        assert_eq!(soft_glow.steps.len(), 4);
        assert!(soft_glow.steps[1].modal_control);
        assert!(soft_glow.steps[1].has_dialog);
        match &soft_glow.steps[0].kind {
            ActionStepKind::Command { target, .. } => assert_eq!(target, "misarin.duplicate_layer"),
            other => panic!("unexpected step kind: {other:?}"),
        }
        match &soft_glow.steps[2].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.set_layer_blend_mode");
                assert_eq!(params["mode"], "Screen");
            }
            other => panic!("unexpected step kind: {other:?}"),
        }
        match &soft_glow.steps[3].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.set_layer_opacity");
                assert_eq!(params["opacity"], 0.65);
            }
            other => panic!("unexpected step kind: {other:?}"),
        }

        // 2. B&W Contrast
        let bw = &default_set.actions[1];
        assert_eq!(bw.steps.len(), 2);
        assert!(bw.steps[1].has_dialog);
        match &bw.steps[0].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "BlackAndWhite");
            }
            other => panic!("unexpected step kind: {other:?}"),
        }
        match &bw.steps[1].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "BrightnessContrast");
                assert_eq!(params["contrast"], 0.25);
            }
            other => panic!("unexpected step kind: {other:?}"),
        }

        // 3. Resize 1024px
        let resize = &default_set.actions[2];
        assert_eq!(resize.steps.len(), 1);
        assert!(resize.steps[0].has_dialog);
        match &resize.steps[0].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.resize_image");
                assert_eq!(params["width"], 1024);
                assert_eq!(params["height"], 1024);
                assert_eq!(params["resample"], "Lanczos");
            }
            other => panic!("unexpected step kind: {other:?}"),
        }

        // 4. Invert
        let invert = &default_set.actions[3];
        assert_eq!(invert.steps.len(), 1);
        match &invert.steps[0].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "Invert");
            }
            other => panic!("unexpected step kind: {other:?}"),
        }
    }

    #[test]
    fn library_roundtrip_and_all_step_kinds() {
        let mut lib = default_action_library();
        lib.button_mode = true;
        lib.allow_tool_recording = true;
        lib.playback_options = ActionPlaybackOptions {
            mode: ActionPlaybackMode::PauseSeconds,
            pause_seconds: 2.5,
        };
        lib.sets[0].actions.push(ActionDef {
            id: "custom_all_kinds".to_string(),
            name: "复合步骤测试".to_string(),
            color: ActionLabelColor::Orange,
            shortcut: "Cmd+Shift+F5".to_string(),
            enabled: true,
            expanded: true,
            steps: vec![
                ActionStep {
                    id: "s_stop".to_string(),
                    name: "停止".to_string(),
                    summary: "请检查选区".to_string(),
                    detail_lines: vec!["消息: 请检查选区".to_string()],
                    enabled: true,
                    modal_control: false,
                    has_dialog: true,
                    expanded: false,
                    kind: ActionStepKind::Stop {
                        message: "请检查选区".to_string(),
                        allow_continue: true,
                    },
                },
                ActionStep {
                    id: "s_menu".to_string(),
                    name: "插入菜单项".to_string(),
                    summary: "全选".to_string(),
                    detail_lines: vec![],
                    enabled: true,
                    modal_control: false,
                    has_dialog: false,
                    expanded: false,
                    kind: ActionStepKind::MenuItem {
                        command_id: "misarin.select_all".to_string(),
                        label: "全选".to_string(),
                    },
                },
                ActionStep {
                    id: "s_script".to_string(),
                    name: "自定义脚本".to_string(),
                    summary: "批处理钩子".to_string(),
                    detail_lines: vec![],
                    enabled: true,
                    modal_control: false,
                    has_dialog: false,
                    expanded: false,
                    kind: ActionStepKind::Script {
                        title: "Batch Hook".to_string(),
                        code: "log('ok')".to_string(),
                    },
                },
                ActionStep {
                    id: "s_brush".to_string(),
                    name: "录制画笔".to_string(),
                    summary: "2 个采样点".to_string(),
                    detail_lines: vec![],
                    enabled: true,
                    modal_control: false,
                    has_dialog: false,
                    expanded: false,
                    kind: ActionStepKind::BrushStroke {
                        tool: "brush".to_string(),
                        points: vec![
                            RecordedStrokePoint {
                                x: 10.0,
                                y: 20.0,
                                pressure: 0.5,
                                tilt_x: 0.1,
                                tilt_y: -0.2,
                                dt_ms: 0.0,
                            },
                            RecordedStrokePoint {
                                x: 40.0,
                                y: 60.0,
                                pressure: 0.9,
                                tilt_x: 0.0,
                                tilt_y: 0.0,
                                dt_ms: 16.0,
                            },
                        ],
                        color_argb: 0xFF33_6699,
                        brush_size: 24.0,
                        opacity: 0.8,
                        hardness: 0.7,
                        erase: false,
                        brush_id: Some("builtin_pen".to_string()),
                        stabilizer_strength: Some(0.35),
                        stabilizer_curve: None,
                        streamline_strength: Some(0.25),
                        spray_mode: None,
                        smudge_strength: None,
                        smudge_softness: None,
                        liquify_strength: None,
                        liquify_softness: None,
                        liquify_mix: None,
                        liquify_options: None,
                    },
                },
                ActionStep {
                    id: "s_unsup".to_string(),
                    name: "曲线".to_string(),
                    summary: "未直接映射的 Photoshop 步骤".to_string(),
                    detail_lines: vec!["事件: Crvs".to_string()],
                    enabled: false,
                    modal_control: false,
                    has_dialog: false,
                    expanded: false,
                    kind: ActionStepKind::UnsupportedImported {
                        ps_event: "Crvs".to_string(),
                        ps_name: "Curves".to_string(),
                        raw_params: json!({"preset": "Strong Contrast"}),
                    },
                },
            ],
        });

        let bytes = serialize_action_library_json(&lib).expect("serialize library");
        let parsed = parse_action_library_json(&bytes).expect("parse library");
        assert_eq!(parsed, lib);
    }

    #[test]
    fn import_action_sets_supports_mra_single_set_library_and_bom() {
        let lib = default_action_library();
        let set = &lib.sets[0];

        // 1. ActionSetFile (.mra)
        let mra_bytes = export_action_set_json(set).expect("export mra");
        let from_mra = import_action_sets_from_json(&mra_bytes).expect("import mra");
        assert_eq!(from_mra.len(), 1);
        assert_eq!(from_mra[0], *set);

        // 2. Single ActionSet JSON with UTF-8 BOM
        let mut bom_single = vec![0xEF, 0xBB, 0xBF];
        bom_single.extend_from_slice(&serde_json::to_vec(set).unwrap());
        let from_single = import_action_sets_from_json(&bom_single).expect("import single set");
        assert_eq!(from_single, vec![set.clone()]);

        // 3. Whole ActionLibrary JSON
        let lib_bytes = serialize_action_library_json(&lib).expect("serialize lib");
        let from_lib = import_action_sets_from_json(&lib_bytes).expect("import library");
        assert_eq!(from_lib, lib.sets);

        // 4. Reject unknown format tag
        let bad = br#"{"format":"unknown-format","version":1,"sets":[]}"#;
        assert!(import_action_sets_from_json(bad).is_err());
    }

    #[test]
    fn backward_compatible_deserialization_fills_defaults() {
        let minimal_json = br#"{
            "sets": [{
                "id": "s1",
                "name": "Legacy",
                "actions": [{
                    "id": "a1",
                    "name": "Minimal",
                    "steps": [{
                        "id": "st1",
                        "name": "Add Layer",
                        "kind": { "type": "command", "target": "misarin.add_layer" }
                    }]
                }]
            }]
        }"#;

        let lib = parse_action_library_json(minimal_json).expect("parse minimal");
        assert_eq!(lib.version, ACTION_LIBRARY_VERSION);
        assert!(lib.allow_tool_recording);
        assert_eq!(lib.playback_options.mode, ActionPlaybackMode::Accelerated);
        assert!(lib.sets[0].expanded);
        assert!(lib.sets[0].actions[0].enabled);
        assert_eq!(lib.sets[0].actions[0].color, ActionLabelColor::None);
        assert!(lib.sets[0].actions[0].steps[0].enabled);
        assert!(!lib.sets[0].actions[0].steps[0].modal_control);
    }

    #[test]
    fn v1_library_migrates_tool_recording_while_v2_respects_user_toggle() {
        let unversioned = br#"{"allow_tool_recording":false,"sets":[]}"#;
        let migrated = parse_action_library_json(unversioned).unwrap();
        assert_eq!(migrated.version, ACTION_LIBRARY_VERSION);
        assert!(migrated.allow_tool_recording);
        assert_eq!(ActionLibrary::default().version, ACTION_LIBRARY_VERSION);

        let duplicate = br#"{"version":1,"version":2,"sets":[],"allow_tool_recording":false}"#;
        let kept = parse_action_library_json(duplicate).unwrap();
        assert_eq!(kept.version, 2);
        assert!(!kept.allow_tool_recording);

        let v1_json = br#"{
            "version": 1,
            "sets": [],
            "allow_tool_recording": false
        }"#;
        let migrated = parse_action_library_json(v1_json).expect("parse v1");
        assert_eq!(migrated.version, ACTION_LIBRARY_VERSION);
        assert!(migrated.allow_tool_recording);

        let v2_disabled = br#"{
            "version": 2,
            "sets": [],
            "allow_tool_recording": false
        }"#;
        let kept = parse_action_library_json(v2_disabled).expect("parse v2");
        assert_eq!(kept.version, 2);
        assert!(!kept.allow_tool_recording);
    }

    #[test]
    fn compact_stroke_points_serialization_and_legacy_object_compatibility() {
        // 1. Legacy object-formatted stroke points must still parse identically.
        let legacy_json = br#"{
            "version": 2,
            "sets": [{
                "id": "s1",
                "name": "Set",
                "actions": [{
                    "id": "a1",
                    "name": "Draw",
                    "steps": [{
                        "id": "st1",
                        "name": "Stroke",
                        "kind": {
                            "type": "brush_stroke",
                            "tool": "Pen",
                            "points": [
                                {"x": 1.5, "y": 2.5, "pressure": 0.75, "tilt_x": 0.0, "tilt_y": 0.0, "dt_ms": 0.0},
                                {"x": 10.0, "y": 20.0, "pressure": 0.9, "tilt_x": 0.2, "tilt_y": -0.1, "dt_ms": 16.0}
                            ]
                        }
                    }]
                }]
            }]
        }"#;
        let parsed_legacy = parse_action_library_json(legacy_json).expect("parse legacy points");

        // 2. Re-serializing uses compact array encoding ([x,y,p,dt] when tilt is zero).
        let compact_bytes =
            serialize_action_library_json(&parsed_legacy).expect("serialize compact");
        let compact_str = String::from_utf8(compact_bytes.clone()).unwrap();
        assert!(compact_str.contains("[1.5,2.5,0.75,0.0]"));
        assert!(compact_str.contains("[10.0,20.0,0.9,16.0,0.2,-0.1]"));
        assert!(!compact_str.contains("\"tilt_x\""));
        assert!(compact_bytes.len() < legacy_json.len());

        // 3. Round-trip preserves exact values.
        let reparsed = parse_action_library_json(&compact_bytes).expect("reparse compact");
        assert_eq!(reparsed, parsed_legacy);
    }
}
