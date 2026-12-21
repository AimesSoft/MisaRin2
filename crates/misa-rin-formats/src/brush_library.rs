//! `.mrb` 笔刷包（`MRB-TEXT 1` / ZIP）、23 项 `BrushPreset` 属性、自定义笔尖栅格化与 `.abr` 转换器。
//!
//! 对照原 Dart `lib/brushes/{brush_preset.dart, brush_package.dart, brush_library.dart,
//! brush_shape_library.dart, brush_shape_raster.dart, abr_brush_converter.dart}` 1:1 实现。

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine as _;
use image::ImageEncoder;
use misa_rin_engine::brush_math::{
    CubicCurve, CurveCombineMode, DynamicsCurveOption, DynamicsSensorId, SensorCurveConfig,
    StrokeSampleInfo,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::rin::CanvasLayerBlendMode;
use crate::{FormatError, Result};

/// `.mrb` 文本打包格式魔数。
pub const MRB_TEXT_MAGIC: &str = "MRB-TEXT 1";
/// 笔刷包内默认配置文件名。
pub const BRUSH_CONFIG_FILE_NAME: &str = "brush.json";
/// 笔刷包内默认多语言文件名。
pub const DEFAULT_LOCALIZATION_FILE_NAME: &str = "brush_lang.txt";
/// 笔刷包 JSON 中多语言文件名键。
pub const LOCALIZATION_FILE_KEY: &str = "langFile";

/// 默认内置 11 个笔刷文件名（前 10 个顺序与原 Dart `_defaultBrushAssets` 一致）。
pub const DEFAULT_BUILTIN_BRUSH_FILES: &[&str] = &[
    "pencil.mrb",
    "cel.mrb",
    "pen.mrb",
    "sumi_e.mrb",
    "chalk.mrb",
    "screentone.mrb",
    "pixel.mrb",
    "triangle.mrb",
    "square.mrb",
    "star.mrb",
    "foam.mrb",
];

/// 内置基础笔尖形状枚举（索引 0..=3 与 `.mrb` / `app_preferences.rinconfig` 一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum BrushShape {
    #[default]
    Circle = 0,
    Triangle = 1,
    Square = 2,
    Star = 3,
}

impl BrushShape {
    pub fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Circle,
            1 => Self::Triangle,
            2 => Self::Square,
            3 => Self::Star,
            _ => Self::Circle,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.to_ascii_lowercase().as_str() {
            "circle" => Some(Self::Circle),
            "triangle" => Some(Self::Triangle),
            "square" => Some(Self::Square),
            "star" => Some(Self::Star),
            _ => None,
        }
    }

    pub fn as_id(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Triangle => "triangle",
            Self::Square => "square",
            Self::Star => "star",
        }
    }
}

/// 笔尖文件格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BrushShapeFileType {
    Svg,
    Png,
    Gbr,
    Gih,
}

impl BrushShapeFileType {
    pub fn from_str_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "svg" => Some(Self::Svg),
            "png" => Some(Self::Png),
            "gbr" => Some(Self::Gbr),
            "gih" => Some(Self::Gih),
            _ => None,
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".svg") {
            Some(Self::Svg)
        } else if lower.ends_with(".png") {
            Some(Self::Png)
        } else if lower.ends_with(".gbr") {
            Some(Self::Gbr)
        } else if lower.ends_with(".gih") {
            Some(Self::Gih)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
            Self::Gbr => "gbr",
            Self::Gih => "gih",
        }
    }

    pub fn is_binary(self) -> bool {
        !matches!(self, Self::Svg)
    }
}

/// 笔尖来源类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BrushShapeSource {
    BuiltIn,
    User,
    Imported,
}

/// 完整 23+ 项 `BrushPreset`（与 `brush_preset.dart` JSON 字段名完全 1:1 对齐）。
#[derive(Debug, Clone, PartialEq)]
pub struct BrushPreset {
    pub id: String,
    pub name: String,
    pub shape: BrushShape,
    pub shape_id: Option<String>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub spacing: f64,
    pub hardness: f64,
    pub flow: f64,
    pub scatter: f64,
    pub random_rotation: bool,
    pub smooth_rotation: bool,
    pub rotation_jitter: f64,
    pub antialias_level: i32,
    pub hollow_enabled: bool,
    pub hollow_ratio: f64,
    pub hollow_erase_occluded_parts: bool,
    pub auto_sharp_taper: bool,
    pub snap_to_pixel: bool,
    pub screentone_enabled: bool,
    pub screentone_spacing: f64,
    pub screentone_dot_size: f64,
    pub screentone_rotation: f64,
    pub screentone_softness: f64,
    pub screentone_shape: BrushShape,
    // ---- Pixel Brush Tip Optics & Dynamics fields ----
    /// Aspect ratio (`0.01..=1.0`, default `1.0`).
    pub ratio: f64,
    /// Horizontal fade / hardness (`0.0..=1.0`).
    pub hfade: f64,
    /// Vertical fade / hardness (`0.0..=1.0`).
    pub vfade: f64,
    /// Circle mask spikes (`2..=20`, default `2` = smooth circle/ellipse).
    pub spikes: u32,
    /// Dab pixel density (`0.0..=1.0`, default `1.0`).
    pub density: f64,
    /// Dab pixel alpha randomness (`0.0..=1.0`, default `0.0`).
    pub randomness: f64,
    /// Square-root Auto Spacing toggle (`useAutoSpacing`, `calc_auto_spacing(v, c)`).
    pub use_auto_spacing: bool,
    /// Auto Spacing coefficient (`autoSpacingCoeff`, default `0.8`).
    pub auto_spacing_coeff: f64,
    /// Isotropic Spacing toggle (`isotropicSpacing`, default `false`).
    pub isotropic_spacing: bool,
    /// Stroke Painting Mode (`0 = Wash`, `1 = BuildUp`, default `0`).
    pub paint_mode: u32,
    /// Smooth (`true`) vs hard (`false`) Wash alpha-darken compositing.
    pub creamy_alpha_darken: bool,
    /// Base brush opacity (`0.0..=1.0`, default `1.0`, independent from `flow`).
    pub opacity: f64,
    /// Per-brush Size sensor option.
    pub size_dynamics_enabled: bool,
    pub size_curve: String,
    pub size_sensor: String,
    /// Per-brush Opacity sensor option.
    pub opacity_dynamics_enabled: bool,
    pub opacity_curve: String,
    pub opacity_sensor: String,
    /// Per-brush Flow sensor option.
    pub flow_dynamics_enabled: bool,
    pub flow_curve: String,
    pub flow_sensor: String,
    /// Per-brush Softness sensor option (range `[0.1, 1.0]`).
    pub softness_dynamics_enabled: bool,
    pub softness_curve: String,
    pub softness_sensor: String,
    /// Per-brush Rotation sensor option.
    pub rotation_dynamics_enabled: bool,
    pub rotation_curve: String,
    pub rotation_sensor: String,
    /// Per-brush Aspect Ratio sensor option.
    pub ratio_dynamics_enabled: bool,
    pub ratio_curve: String,
    pub ratio_sensor: String,
    /// Multi-sensor combine mode (`0=Multiply, 1=Add, 2=Max, 3=Min, 4=Difference`).
    pub curve_combine_mode: u32,
    // ---- Per-brush Blend Mode ----
    /// Per-brush compositing blend mode (default `Normal`, JSON key `"blendMode"`).
    pub blend_mode: CanvasLayerBlendMode,
    // ---- Masked Brush (Dual-Tip Dynamic Mask) ----
    pub masked_brush_enabled: bool,
    pub masked_brush_shape: BrushShape,
    pub masked_brush_shape_id: Option<String>,
    pub masked_brush_size_scale: f64,
    pub masked_brush_hardness: f64,
    pub masked_brush_ratio: f64,
    pub masked_brush_rotation: f64,
    pub masked_brush_rotation_jitter: f64,
    pub masked_brush_scatter: f64,
    /// `0` = Multiply, `1` = Subtract, `2` = Darken, `3` = AlphaDarken
    pub masked_brush_blend_mode: u32,
    pub masked_brush_opacity: f64,
    // ---- Pattern Paper Texture ----
    pub pattern_enabled: bool,
    pub pattern_id: Option<String>,
    pub pattern_scale: f64,
    pub pattern_strength: f64,
    /// `0` = Multiply, `1` = Subtract, `2` = Cutoff
    pub pattern_mode: u32,
    pub pattern_invert: bool,
    // ---- Extended Pixel Brush Dynamics (Spacing / Scatter / HSV Color Jitter) ----
    pub spacing_dynamics_enabled: bool,
    pub spacing_curve: String,
    pub spacing_sensor: String,
    pub scatter_dynamics_enabled: bool,
    pub scatter_curve: String,
    pub scatter_sensor: String,
    pub color_dynamics_enabled: bool,
    pub hue_jitter: f64,
    pub saturation_jitter: f64,
    pub value_jitter: f64,
    pub hue_dynamics_enabled: bool,
    pub hue_curve: String,
    pub hue_sensor: String,
    pub saturation_dynamics_enabled: bool,
    pub saturation_curve: String,
    pub saturation_sensor: String,
    pub value_dynamics_enabled: bool,
    pub value_curve: String,
    pub value_sensor: String,
    // ---- Eraser / Color Smudge / Source Engine Metadata ----
    /// Whether this preset acts as an eraser (`CompositeOp=erase` / `EraserMode` / MyPaint `eraser`).
    pub is_eraser: bool,
    /// Color smudge / wet paint blending toggle (`colorsmudge` / MyPaint `smudge`).
    pub smudge_enabled: bool,
    /// Smudge pickup rate (`0.0..=1.0`, default `0.5`).
    pub smudge_rate: f64,
    /// Foreground color mix rate during smudge (`0.0..=1.0`, default `0.5`).
    pub color_rate: f64,
    /// Color Smudge dulling mode (`SmudgeMode=1` / `SmudgeRateMode=1`).
    pub smudge_dulling: bool,
    /// Color Smudge overlay / merged layers sampling (`OverlayMode` / `MergedPaint`).
    pub smudge_overlay: bool,
    /// Neutral engine tag (e.g. `"pixel"`, `"smudge"`, `"mypaint"`).
    pub source_engine: Option<String>,
    /// Plugin brush pack ID if installed from an external brush pack (`None` for built-in/user brushes).
    pub pack_id: Option<String>,
    /// Plugin brush pack display name for UI grouping (`None` for built-in/user brushes).
    pub pack_name: Option<String>,
}

/// Compiled 11-channel brush dynamics (zero per-dab string parsing).
#[derive(Debug, Clone)]
pub struct BrushDynamics {
    pub size: DynamicsCurveOption,
    pub opacity: DynamicsCurveOption,
    pub flow: DynamicsCurveOption,
    pub softness: DynamicsCurveOption,
    pub rotation: DynamicsCurveOption,
    pub ratio: DynamicsCurveOption,
    pub spacing: DynamicsCurveOption,
    pub scatter: DynamicsCurveOption,
    pub hue: DynamicsCurveOption,
    pub saturation: DynamicsCurveOption,
    pub value: DynamicsCurveOption,
}

impl BrushDynamics {
    #[inline]
    pub fn eval_size(&self, info: &StrokeSampleInfo) -> f64 {
        self.size.compute_size_like_value(info, 0.0, 1.0, true)
    }

    #[inline]
    pub fn eval_opacity(&self, info: &StrokeSampleInfo, base_opacity: f64) -> f64 {
        if !self.opacity.enabled {
            return base_opacity.clamp(0.0, 1.0);
        }
        (base_opacity * self.opacity.compute_size_like_value(info, 0.0, 1.0, false)).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn eval_flow(&self, info: &StrokeSampleInfo, base_flow: f64) -> f64 {
        if !self.flow.enabled {
            return base_flow.clamp(0.0, 1.0);
        }
        (base_flow * self.flow.compute_size_like_value(info, 0.0, 1.0, false)).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn eval_softness(&self, info: &StrokeSampleInfo) -> f64 {
        self.softness.compute_size_like_value(info, 0.1, 1.0, true)
    }

    #[inline]
    pub fn eval_rotation_rad(&self, info: &StrokeSampleInfo) -> f64 {
        self.rotation.compute_rotation_rad(info)
    }

    #[inline]
    pub fn eval_ratio(&self, info: &StrokeSampleInfo, base_ratio: f64) -> f64 {
        if !self.ratio.enabled {
            return base_ratio.clamp(0.01, 1.0);
        }
        (base_ratio * self.ratio.compute_size_like_value(info, 0.01, 1.0, false)).clamp(0.01, 1.0)
    }

    #[inline]
    pub fn eval_spacing(&self, info: &StrokeSampleInfo, base_spacing: f64) -> f64 {
        if !self.spacing.enabled {
            return base_spacing.clamp(0.02, 2.5);
        }
        let mult = self.spacing.compute_size_like_value(info, 0.02, 1.0, false);
        (base_spacing * mult).clamp(0.02, 2.5)
    }

    #[inline]
    pub fn eval_scatter(&self, info: &StrokeSampleInfo, base_scatter: f64) -> f64 {
        if !self.scatter.enabled {
            return base_scatter.clamp(0.0, 1.0);
        }
        (base_scatter * self.scatter.compute_size_like_value(info, 0.0, 1.0, false)).clamp(0.0, 1.0)
    }

    /// Evaluate bipolar Hue delta in `[-1.0, 1.0]` scaled by `hue_jitter`.
    #[inline]
    pub fn eval_hue_delta(&self, info: &StrokeSampleInfo, hue_jitter: f64) -> f64 {
        let j = hue_jitter.clamp(0.0, 1.0);
        if j <= 1e-6 {
            return 0.0;
        }
        let raw = if self.hue.enabled {
            self.hue.compute_size_like_value(info, 0.0, 1.0, false)
        } else {
            info.fuzzy_dab.clamp(0.0, 1.0)
        };
        ((raw * 2.0 - 1.0) * j).clamp(-1.0, 1.0)
    }

    /// Evaluate bipolar Saturation delta in `[-1.0, 1.0]` scaled by `saturation_jitter`.
    #[inline]
    pub fn eval_saturation_delta(&self, info: &StrokeSampleInfo, saturation_jitter: f64) -> f64 {
        let j = saturation_jitter.clamp(0.0, 1.0);
        if j <= 1e-6 {
            return 0.0;
        }
        let raw = if self.saturation.enabled {
            self.saturation
                .compute_size_like_value(info, 0.0, 1.0, false)
        } else {
            info.fuzzy_dab.clamp(0.0, 1.0)
        };
        ((raw * 2.0 - 1.0) * j).clamp(-1.0, 1.0)
    }

    /// Evaluate bipolar Value delta in `[-1.0, 1.0]` scaled by `value_jitter`.
    #[inline]
    pub fn eval_value_delta(&self, info: &StrokeSampleInfo, value_jitter: f64) -> f64 {
        let j = value_jitter.clamp(0.0, 1.0);
        if j <= 1e-6 {
            return 0.0;
        }
        let raw = if self.value.enabled {
            self.value.compute_size_like_value(info, 0.0, 1.0, false)
        } else {
            info.fuzzy_dab.clamp(0.0, 1.0)
        };
        ((raw * 2.0 - 1.0) * j).clamp(-1.0, 1.0)
    }
}

fn build_dynamics_option(
    enabled: bool,
    strength_value: f64,
    curve_str: &str,
    sensor_list: &str,
    combine_mode: u32,
) -> DynamicsCurveOption {
    if !enabled {
        return DynamicsCurveOption::disabled(strength_value);
    }
    let curve = CubicCurve::parse_str(curve_str);
    let mut sensors = Vec::new();
    for part in sensor_list.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some(id) = DynamicsSensorId::from_str_id(p) {
            sensors.push(SensorCurveConfig {
                sensor: id,
                enabled: true,
                curve: curve.clone(),
                param: 0.0,
            });
        }
    }
    if sensors.is_empty() {
        sensors.push(SensorCurveConfig::pressure(curve));
    }
    DynamicsCurveOption {
        enabled: true,
        use_curve: true,
        strength_value: strength_value.clamp(0.0, 1.0),
        curve_mode: CurveCombineMode::from_u32(combine_mode),
        sensors,
    }
}

impl Default for BrushPreset {
    fn default() -> Self {
        Self {
            id: "pencil".to_string(),
            name: "Pencil".to_string(),
            shape: BrushShape::Circle,
            shape_id: Some("circle".to_string()),
            author: Some("Misa Rin".to_string()),
            version: Some("1.0.0".to_string()),
            spacing: 0.15,
            hardness: 0.8,
            flow: 1.0,
            scatter: 0.0,
            random_rotation: false,
            smooth_rotation: false,
            rotation_jitter: 1.0,
            antialias_level: 1,
            hollow_enabled: false,
            hollow_ratio: 0.0,
            hollow_erase_occluded_parts: false,
            auto_sharp_taper: false,
            snap_to_pixel: false,
            screentone_enabled: false,
            screentone_spacing: 10.0,
            screentone_dot_size: 0.6,
            screentone_rotation: 45.0,
            screentone_softness: 0.0,
            screentone_shape: BrushShape::Circle,
            ratio: 1.0,
            hfade: 0.8,
            vfade: 0.8,
            spikes: 2,
            density: 1.0,
            randomness: 0.0,
            use_auto_spacing: false,
            auto_spacing_coeff: 0.8,
            isotropic_spacing: false,
            paint_mode: 0,
            creamy_alpha_darken: true,
            opacity: 1.0,
            size_dynamics_enabled: true,
            size_curve: "0,0;1,1;".to_string(),
            size_sensor: "pressure".to_string(),
            opacity_dynamics_enabled: false,
            opacity_curve: "0,0;1,1;".to_string(),
            opacity_sensor: "pressure".to_string(),
            flow_dynamics_enabled: false,
            flow_curve: "0,0;1,1;".to_string(),
            flow_sensor: "pressure".to_string(),
            softness_dynamics_enabled: false,
            softness_curve: "0,0;1,1;".to_string(),
            softness_sensor: "pressure".to_string(),
            rotation_dynamics_enabled: false,
            rotation_curve: "0,0;1,1;".to_string(),
            rotation_sensor: "drawingAngle".to_string(),
            ratio_dynamics_enabled: false,
            ratio_curve: "0,0;1,1;".to_string(),
            ratio_sensor: "pressure".to_string(),
            curve_combine_mode: 0,
            blend_mode: CanvasLayerBlendMode::Normal,
            masked_brush_enabled: false,
            masked_brush_shape: BrushShape::Circle,
            masked_brush_shape_id: None,
            masked_brush_size_scale: 1.0,
            masked_brush_hardness: 0.8,
            masked_brush_ratio: 1.0,
            masked_brush_rotation: 0.0,
            masked_brush_rotation_jitter: 0.0,
            masked_brush_scatter: 0.0,
            masked_brush_blend_mode: 0,
            masked_brush_opacity: 1.0,
            pattern_enabled: false,
            pattern_id: None,
            pattern_scale: 1.0,
            pattern_strength: 0.5,
            pattern_mode: 0,
            pattern_invert: false,
            spacing_dynamics_enabled: false,
            spacing_curve: "0,0;1,1;".to_string(),
            spacing_sensor: "pressure".to_string(),
            scatter_dynamics_enabled: false,
            scatter_curve: "0,0;1,1;".to_string(),
            scatter_sensor: "pressure".to_string(),
            color_dynamics_enabled: false,
            hue_jitter: 0.0,
            saturation_jitter: 0.0,
            value_jitter: 0.0,
            hue_dynamics_enabled: false,
            hue_curve: "0,0;1,1;".to_string(),
            hue_sensor: "fuzzyDab".to_string(),
            saturation_dynamics_enabled: false,
            saturation_curve: "0,0;1,1;".to_string(),
            saturation_sensor: "fuzzyDab".to_string(),
            value_dynamics_enabled: false,
            value_curve: "0,0;1,1;".to_string(),
            value_sensor: "fuzzyDab".to_string(),
            is_eraser: false,
            smudge_enabled: false,
            smudge_rate: 0.5,
            color_rate: 0.5,
            smudge_dulling: false,
            smudge_overlay: false,
            source_engine: None,
            pack_id: None,
            pack_name: None,
        }
    }
}

impl BrushPreset {
    /// 参数合法化与边界裁剪（与 Dart `BrushPreset.sanitized()` 1:1 一致）。
    pub fn sanitized(&self) -> Self {
        let spacing = if self.spacing.is_finite() {
            self.spacing
        } else {
            0.15
        }
        .clamp(0.02, 2.5);
        let hardness = if self.hardness.is_finite() {
            self.hardness
        } else {
            0.8
        }
        .clamp(0.0, 1.0);
        let flow = if self.flow.is_finite() {
            self.flow
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        let scatter = if self.scatter.is_finite() {
            self.scatter
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let mut rotation_jitter = if self.rotation_jitter.is_finite() {
            self.rotation_jitter
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        if self.random_rotation && rotation_jitter <= 0.0001 {
            rotation_jitter = 1.0;
        }
        let antialias_level = self.antialias_level.clamp(0, 9);
        let hollow_ratio = if self.hollow_ratio.is_finite() {
            self.hollow_ratio
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let screentone_spacing = if self.screentone_spacing.is_finite() {
            self.screentone_spacing
        } else {
            10.0
        }
        .clamp(2.0, 200.0);
        let screentone_dot_size = if self.screentone_dot_size.is_finite() {
            self.screentone_dot_size
        } else {
            0.6
        }
        .clamp(0.0, 1.0);
        let screentone_rotation = if self.screentone_rotation.is_finite() {
            self.screentone_rotation
        } else {
            45.0
        }
        .clamp(-180.0, 180.0);
        let screentone_softness = if self.screentone_softness.is_finite() {
            self.screentone_softness
        } else {
            0.0
        }
        .clamp(0.0, 1.0);

        let shape_id = self
            .shape_id
            .clone()
            .or_else(|| Some(self.shape.as_id().to_string()));
        let ratio = if self.ratio.is_finite() {
            self.ratio
        } else {
            1.0
        }
        .clamp(0.01, 1.0);
        let hfade = if self.hfade.is_finite() {
            self.hfade
        } else {
            hardness
        }
        .clamp(0.0, 1.0);
        let vfade = if self.vfade.is_finite() {
            self.vfade
        } else {
            hardness
        }
        .clamp(0.0, 1.0);
        let spikes = self.spikes.clamp(2, 20);
        let density = if self.density.is_finite() {
            self.density
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        let randomness = if self.randomness.is_finite() {
            self.randomness
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let auto_spacing_coeff = if self.auto_spacing_coeff.is_finite() {
            self.auto_spacing_coeff
        } else {
            0.8
        }
        .clamp(0.05, 5.0);
        let opacity = if self.opacity.is_finite() {
            self.opacity
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        let norm_curve = |s: &str| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                "0,0;1,1;".to_string()
            } else {
                trimmed.to_string()
            }
        };
        let norm_sensor = |s: &str, fallback: &str| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                fallback.to_string()
            } else {
                trimmed.to_string()
            }
        };
        let masked_brush_shape_id = self
            .masked_brush_shape_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let masked_brush_size_scale = if self.masked_brush_size_scale.is_finite() {
            self.masked_brush_size_scale
        } else {
            1.0
        }
        .clamp(0.05, 4.0);
        let masked_brush_hardness = if self.masked_brush_hardness.is_finite() {
            self.masked_brush_hardness
        } else {
            0.8
        }
        .clamp(0.0, 1.0);
        let masked_brush_ratio = if self.masked_brush_ratio.is_finite() {
            self.masked_brush_ratio
        } else {
            1.0
        }
        .clamp(0.01, 1.0);
        let masked_brush_rotation = if self.masked_brush_rotation.is_finite() {
            self.masked_brush_rotation
        } else {
            0.0
        }
        .clamp(-180.0, 180.0);
        let masked_brush_rotation_jitter = if self.masked_brush_rotation_jitter.is_finite() {
            self.masked_brush_rotation_jitter
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let masked_brush_scatter = if self.masked_brush_scatter.is_finite() {
            self.masked_brush_scatter
        } else {
            0.0
        }
        .clamp(0.0, 2.0);
        let masked_brush_opacity = if self.masked_brush_opacity.is_finite() {
            self.masked_brush_opacity
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        let pattern_id = self
            .pattern_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let pattern_scale = if self.pattern_scale.is_finite() {
            self.pattern_scale
        } else {
            1.0
        }
        .clamp(0.1, 10.0);
        let pattern_strength = if self.pattern_strength.is_finite() {
            self.pattern_strength
        } else {
            0.5
        }
        .clamp(0.0, 1.0);
        let hue_jitter = if self.hue_jitter.is_finite() {
            self.hue_jitter
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let saturation_jitter = if self.saturation_jitter.is_finite() {
            self.saturation_jitter
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let value_jitter = if self.value_jitter.is_finite() {
            self.value_jitter
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let smudge_rate = if self.smudge_rate.is_finite() {
            self.smudge_rate
        } else {
            0.5
        }
        .clamp(0.0, 1.0);
        let color_rate = if self.color_rate.is_finite() {
            self.color_rate
        } else {
            0.5
        }
        .clamp(0.0, 1.0);
        let source_engine = self
            .source_engine
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let pack_id = self
            .pack_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let pack_name = self
            .pack_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        Self {
            id: self.id.clone(),
            name: self.name.clone(),
            shape: self.shape,
            shape_id,
            author: self.author.clone(),
            version: self.version.clone(),
            spacing,
            hardness,
            flow,
            scatter,
            random_rotation: self.random_rotation,
            smooth_rotation: self.smooth_rotation,
            rotation_jitter,
            antialias_level,
            hollow_enabled: self.hollow_enabled,
            hollow_ratio,
            hollow_erase_occluded_parts: self.hollow_erase_occluded_parts,
            auto_sharp_taper: self.auto_sharp_taper,
            snap_to_pixel: self.snap_to_pixel,
            screentone_enabled: self.screentone_enabled,
            screentone_spacing,
            screentone_dot_size,
            screentone_rotation,
            screentone_softness,
            screentone_shape: self.screentone_shape,
            ratio,
            hfade,
            vfade,
            spikes,
            density,
            randomness,
            use_auto_spacing: self.use_auto_spacing,
            auto_spacing_coeff,
            isotropic_spacing: self.isotropic_spacing,
            paint_mode: self.paint_mode.min(1),
            creamy_alpha_darken: self.creamy_alpha_darken,
            opacity,
            size_dynamics_enabled: self.size_dynamics_enabled,
            size_curve: norm_curve(&self.size_curve),
            size_sensor: norm_sensor(&self.size_sensor, "pressure"),
            opacity_dynamics_enabled: self.opacity_dynamics_enabled,
            opacity_curve: norm_curve(&self.opacity_curve),
            opacity_sensor: norm_sensor(&self.opacity_sensor, "pressure"),
            flow_dynamics_enabled: self.flow_dynamics_enabled,
            flow_curve: norm_curve(&self.flow_curve),
            flow_sensor: norm_sensor(&self.flow_sensor, "pressure"),
            softness_dynamics_enabled: self.softness_dynamics_enabled,
            softness_curve: norm_curve(&self.softness_curve),
            softness_sensor: norm_sensor(&self.softness_sensor, "pressure"),
            rotation_dynamics_enabled: self.rotation_dynamics_enabled,
            rotation_curve: norm_curve(&self.rotation_curve),
            rotation_sensor: norm_sensor(&self.rotation_sensor, "drawingAngle"),
            ratio_dynamics_enabled: self.ratio_dynamics_enabled,
            ratio_curve: norm_curve(&self.ratio_curve),
            ratio_sensor: norm_sensor(&self.ratio_sensor, "pressure"),
            curve_combine_mode: self.curve_combine_mode.min(4),
            blend_mode: self.blend_mode,
            masked_brush_enabled: self.masked_brush_enabled,
            masked_brush_shape: self.masked_brush_shape,
            masked_brush_shape_id,
            masked_brush_size_scale,
            masked_brush_hardness,
            masked_brush_ratio,
            masked_brush_rotation,
            masked_brush_rotation_jitter,
            masked_brush_scatter,
            masked_brush_blend_mode: self.masked_brush_blend_mode.min(3),
            masked_brush_opacity,
            pattern_enabled: self.pattern_enabled,
            pattern_id,
            pattern_scale,
            pattern_strength,
            pattern_mode: self.pattern_mode.min(2),
            pattern_invert: self.pattern_invert,
            spacing_dynamics_enabled: self.spacing_dynamics_enabled,
            spacing_curve: norm_curve(&self.spacing_curve),
            spacing_sensor: norm_sensor(&self.spacing_sensor, "pressure"),
            scatter_dynamics_enabled: self.scatter_dynamics_enabled,
            scatter_curve: norm_curve(&self.scatter_curve),
            scatter_sensor: norm_sensor(&self.scatter_sensor, "pressure"),
            color_dynamics_enabled: self.color_dynamics_enabled,
            hue_jitter,
            saturation_jitter,
            value_jitter,
            hue_dynamics_enabled: self.hue_dynamics_enabled,
            hue_curve: norm_curve(&self.hue_curve),
            hue_sensor: norm_sensor(&self.hue_sensor, "fuzzyDab"),
            saturation_dynamics_enabled: self.saturation_dynamics_enabled,
            saturation_curve: norm_curve(&self.saturation_curve),
            saturation_sensor: norm_sensor(&self.saturation_sensor, "fuzzyDab"),
            value_dynamics_enabled: self.value_dynamics_enabled,
            value_curve: norm_curve(&self.value_curve),
            value_sensor: norm_sensor(&self.value_sensor, "fuzzyDab"),
            is_eraser: self.is_eraser,
            smudge_enabled: self.smudge_enabled,
            smudge_rate,
            color_rate,
            smudge_dulling: self.smudge_dulling,
            smudge_overlay: self.smudge_overlay,
            source_engine,
            pack_id,
            pack_name,
        }
    }

    /// Compile this preset's 11-channel dynamic sensor options into cached 256-sample LUTs.
    pub fn build_dynamics(&self) -> BrushDynamics {
        let s = self.sanitized();
        BrushDynamics {
            size: build_dynamics_option(
                s.size_dynamics_enabled,
                1.0,
                &s.size_curve,
                &s.size_sensor,
                s.curve_combine_mode,
            ),
            opacity: build_dynamics_option(
                s.opacity_dynamics_enabled,
                s.opacity,
                &s.opacity_curve,
                &s.opacity_sensor,
                s.curve_combine_mode,
            ),
            flow: build_dynamics_option(
                s.flow_dynamics_enabled,
                s.flow,
                &s.flow_curve,
                &s.flow_sensor,
                s.curve_combine_mode,
            ),
            softness: build_dynamics_option(
                s.softness_dynamics_enabled,
                1.0,
                &s.softness_curve,
                &s.softness_sensor,
                s.curve_combine_mode,
            ),
            rotation: build_dynamics_option(
                s.rotation_dynamics_enabled,
                1.0,
                &s.rotation_curve,
                &s.rotation_sensor,
                s.curve_combine_mode,
            ),
            ratio: build_dynamics_option(
                s.ratio_dynamics_enabled,
                s.ratio,
                &s.ratio_curve,
                &s.ratio_sensor,
                s.curve_combine_mode,
            ),
            spacing: build_dynamics_option(
                s.spacing_dynamics_enabled,
                1.0,
                &s.spacing_curve,
                &s.spacing_sensor,
                s.curve_combine_mode,
            ),
            scatter: build_dynamics_option(
                s.scatter_dynamics_enabled,
                1.0,
                &s.scatter_curve,
                &s.scatter_sensor,
                s.curve_combine_mode,
            ),
            hue: build_dynamics_option(
                s.hue_dynamics_enabled,
                1.0,
                &s.hue_curve,
                &s.hue_sensor,
                s.curve_combine_mode,
            ),
            saturation: build_dynamics_option(
                s.saturation_dynamics_enabled,
                1.0,
                &s.saturation_curve,
                &s.saturation_sensor,
                s.curve_combine_mode,
            ),
            value: build_dynamics_option(
                s.value_dynamics_enabled,
                1.0,
                &s.value_curve,
                &s.value_sensor,
                s.curve_combine_mode,
            ),
        }
    }

    pub fn resolved_shape_id(&self) -> String {
        self.shape_id
            .clone()
            .unwrap_or_else(|| self.shape.as_id().to_string())
    }

    pub fn from_json_value(json: &serde_json::Map<String, Value>) -> Self {
        let shape_index = json
            .get("shape")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 3) as u8;
        let shape_id = json
            .get("shapeId")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let resolved_shape = shape_id
            .as_deref()
            .and_then(BrushShape::from_id)
            .unwrap_or_else(|| BrushShape::from_u8(shape_index));
        let screentone_shape_index = json
            .get("screentoneShape")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 3) as u8;

        let hardness = json.get("hardness").and_then(Value::as_f64).unwrap_or(0.8);
        let preset = Self {
            id: json
                .get("id")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("brush_{}", crate::rin::now_micros())),
            name: json
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Brush")
                .to_string(),
            shape: resolved_shape,
            shape_id,
            author: json
                .get("author")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            version: json
                .get("version")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            spacing: json.get("spacing").and_then(Value::as_f64).unwrap_or(0.15),
            hardness,
            flow: json.get("flow").and_then(Value::as_f64).unwrap_or(1.0),
            scatter: json.get("scatter").and_then(Value::as_f64).unwrap_or(0.0),
            random_rotation: json
                .get("randomRotation")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smooth_rotation: json
                .get("smoothRotation")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            rotation_jitter: json
                .get("rotationJitter")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            antialias_level: json
                .get("antialiasLevel")
                .and_then(Value::as_i64)
                .unwrap_or(1) as i32,
            hollow_enabled: json
                .get("hollowEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hollow_ratio: json
                .get("hollowRatio")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            hollow_erase_occluded_parts: json
                .get("hollowEraseOccludedParts")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            auto_sharp_taper: json
                .get("autoSharpTaper")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            snap_to_pixel: json
                .get("snapToPixel")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            screentone_enabled: json
                .get("screentoneEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            screentone_spacing: json
                .get("screentoneSpacing")
                .and_then(Value::as_f64)
                .unwrap_or(10.0),
            screentone_dot_size: json
                .get("screentoneDotSize")
                .and_then(Value::as_f64)
                .unwrap_or(0.6),
            screentone_rotation: json
                .get("screentoneRotation")
                .and_then(Value::as_f64)
                .unwrap_or(45.0),
            screentone_softness: json
                .get("screentoneSoftness")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            screentone_shape: BrushShape::from_u8(screentone_shape_index),
            ratio: json.get("ratio").and_then(Value::as_f64).unwrap_or(1.0),
            hfade: json
                .get("hfade")
                .and_then(Value::as_f64)
                .unwrap_or(hardness),
            vfade: json
                .get("vfade")
                .and_then(Value::as_f64)
                .unwrap_or(hardness),
            spikes: json.get("spikes").and_then(Value::as_u64).unwrap_or(2) as u32,
            density: json.get("density").and_then(Value::as_f64).unwrap_or(1.0),
            randomness: json
                .get("randomness")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            use_auto_spacing: json
                .get("useAutoSpacing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            auto_spacing_coeff: json
                .get("autoSpacingCoeff")
                .and_then(Value::as_f64)
                .unwrap_or(0.8),
            isotropic_spacing: json
                .get("isotropicSpacing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            paint_mode: json.get("paintMode").and_then(Value::as_u64).unwrap_or(0) as u32,
            creamy_alpha_darken: json
                .get("creamyAlphaDarken")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            opacity: json.get("opacity").and_then(Value::as_f64).unwrap_or(1.0),
            size_dynamics_enabled: json
                .get("sizeDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            size_curve: json
                .get("sizeCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            size_sensor: json
                .get("sizeSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            opacity_dynamics_enabled: json
                .get("opacityDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            opacity_curve: json
                .get("opacityCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            opacity_sensor: json
                .get("opacitySensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            flow_dynamics_enabled: json
                .get("flowDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            flow_curve: json
                .get("flowCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            flow_sensor: json
                .get("flowSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            softness_dynamics_enabled: json
                .get("softnessDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            softness_curve: json
                .get("softnessCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            softness_sensor: json
                .get("softnessSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            rotation_dynamics_enabled: json
                .get("rotationDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            rotation_curve: json
                .get("rotationCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            rotation_sensor: json
                .get("rotationSensor")
                .and_then(Value::as_str)
                .unwrap_or("drawingAngle")
                .to_string(),
            ratio_dynamics_enabled: json
                .get("ratioDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            ratio_curve: json
                .get("ratioCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            ratio_sensor: json
                .get("ratioSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            curve_combine_mode: json
                .get("curveCombineMode")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            blend_mode: json
                .get("blendMode")
                .map(blend_mode_from_json_value)
                .unwrap_or(CanvasLayerBlendMode::Normal),
            masked_brush_enabled: json
                .get("maskedBrushEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            masked_brush_shape: {
                let raw_idx = json
                    .get("maskedBrushShape")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(0, 3) as u8;
                json.get("maskedBrushShapeId")
                    .and_then(Value::as_str)
                    .and_then(BrushShape::from_id)
                    .unwrap_or_else(|| BrushShape::from_u8(raw_idx))
            },
            masked_brush_shape_id: json
                .get("maskedBrushShapeId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            masked_brush_size_scale: json
                .get("maskedBrushSizeScale")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            masked_brush_hardness: json
                .get("maskedBrushHardness")
                .and_then(Value::as_f64)
                .unwrap_or(0.8),
            masked_brush_ratio: json
                .get("maskedBrushRatio")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            masked_brush_rotation: json
                .get("maskedBrushRotation")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            masked_brush_rotation_jitter: json
                .get("maskedBrushRotationJitter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            masked_brush_scatter: json
                .get("maskedBrushScatter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            masked_brush_blend_mode: json
                .get("maskedBrushBlendMode")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            masked_brush_opacity: json
                .get("maskedBrushOpacity")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            pattern_enabled: json
                .get("patternEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            pattern_id: json
                .get("patternId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            pattern_scale: json
                .get("patternScale")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            pattern_strength: json
                .get("patternStrength")
                .and_then(Value::as_f64)
                .unwrap_or(0.5),
            pattern_mode: json.get("patternMode").and_then(Value::as_u64).unwrap_or(0) as u32,
            pattern_invert: json
                .get("patternInvert")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            spacing_dynamics_enabled: json
                .get("spacingDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            spacing_curve: json
                .get("spacingCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            spacing_sensor: json
                .get("spacingSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            scatter_dynamics_enabled: json
                .get("scatterDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            scatter_curve: json
                .get("scatterCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            scatter_sensor: json
                .get("scatterSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            color_dynamics_enabled: json
                .get("colorDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hue_jitter: json.get("hueJitter").and_then(Value::as_f64).unwrap_or(0.0),
            saturation_jitter: json
                .get("saturationJitter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            value_jitter: json
                .get("valueJitter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            hue_dynamics_enabled: json
                .get("hueDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hue_curve: json
                .get("hueCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            hue_sensor: json
                .get("hueSensor")
                .and_then(Value::as_str)
                .unwrap_or("fuzzyDab")
                .to_string(),
            saturation_dynamics_enabled: json
                .get("saturationDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            saturation_curve: json
                .get("saturationCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            saturation_sensor: json
                .get("saturationSensor")
                .and_then(Value::as_str)
                .unwrap_or("fuzzyDab")
                .to_string(),
            value_dynamics_enabled: json
                .get("valueDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            value_curve: json
                .get("valueCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            value_sensor: json
                .get("valueSensor")
                .and_then(Value::as_str)
                .unwrap_or("fuzzyDab")
                .to_string(),
            is_eraser: json
                .get("isEraser")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smudge_enabled: json
                .get("smudgeEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smudge_rate: json
                .get("smudgeRate")
                .and_then(Value::as_f64)
                .unwrap_or(0.5),
            color_rate: json.get("colorRate").and_then(Value::as_f64).unwrap_or(0.5),
            smudge_dulling: json
                .get("smudgeDulling")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smudge_overlay: json
                .get("smudgeOverlay")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            source_engine: json
                .get("sourceEngine")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            pack_id: json
                .get("packId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            pack_name: json
                .get("packName")
                .and_then(Value::as_str)
                .map(ToString::to_string),
        };
        preset.sanitized()
    }

    pub fn to_json_map(&self) -> serde_json::Map<String, Value> {
        let mut map = serde_json::Map::new();
        map.insert("id".into(), Value::String(self.id.clone()));
        map.insert("name".into(), Value::String(self.name.clone()));
        map.insert("shape".into(), Value::from(self.shape as u8));
        map.insert(
            "shapeId".into(),
            self.shape_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "author".into(),
            self.author
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "version".into(),
            self.version
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert("spacing".into(), Value::from(self.spacing));
        map.insert("hardness".into(), Value::from(self.hardness));
        map.insert("flow".into(), Value::from(self.flow));
        map.insert("scatter".into(), Value::from(self.scatter));
        map.insert("randomRotation".into(), Value::from(self.random_rotation));
        map.insert("smoothRotation".into(), Value::from(self.smooth_rotation));
        map.insert("rotationJitter".into(), Value::from(self.rotation_jitter));
        map.insert("antialiasLevel".into(), Value::from(self.antialias_level));
        map.insert("hollowEnabled".into(), Value::from(self.hollow_enabled));
        map.insert("hollowRatio".into(), Value::from(self.hollow_ratio));
        map.insert(
            "hollowEraseOccludedParts".into(),
            Value::from(self.hollow_erase_occluded_parts),
        );
        map.insert("autoSharpTaper".into(), Value::from(self.auto_sharp_taper));
        map.insert("snapToPixel".into(), Value::from(self.snap_to_pixel));
        map.insert(
            "screentoneEnabled".into(),
            Value::from(self.screentone_enabled),
        );
        map.insert(
            "screentoneSpacing".into(),
            Value::from(self.screentone_spacing),
        );
        map.insert(
            "screentoneDotSize".into(),
            Value::from(self.screentone_dot_size),
        );
        map.insert(
            "screentoneRotation".into(),
            Value::from(self.screentone_rotation),
        );
        map.insert(
            "screentoneSoftness".into(),
            Value::from(self.screentone_softness),
        );
        map.insert(
            "screentoneShape".into(),
            Value::from(self.screentone_shape as u8),
        );
        map.insert("ratio".into(), Value::from(self.ratio));
        map.insert("hfade".into(), Value::from(self.hfade));
        map.insert("vfade".into(), Value::from(self.vfade));
        map.insert("spikes".into(), Value::from(self.spikes));
        map.insert("density".into(), Value::from(self.density));
        map.insert("randomness".into(), Value::from(self.randomness));
        map.insert("useAutoSpacing".into(), Value::from(self.use_auto_spacing));
        map.insert(
            "autoSpacingCoeff".into(),
            Value::from(self.auto_spacing_coeff),
        );
        map.insert(
            "isotropicSpacing".into(),
            Value::from(self.isotropic_spacing),
        );
        map.insert("paintMode".into(), Value::from(self.paint_mode));
        map.insert(
            "creamyAlphaDarken".into(),
            Value::from(self.creamy_alpha_darken),
        );
        map.insert("opacity".into(), Value::from(self.opacity));
        map.insert(
            "sizeDynamicsEnabled".into(),
            Value::from(self.size_dynamics_enabled),
        );
        map.insert("sizeCurve".into(), Value::String(self.size_curve.clone()));
        map.insert("sizeSensor".into(), Value::String(self.size_sensor.clone()));
        map.insert(
            "opacityDynamicsEnabled".into(),
            Value::from(self.opacity_dynamics_enabled),
        );
        map.insert(
            "opacityCurve".into(),
            Value::String(self.opacity_curve.clone()),
        );
        map.insert(
            "opacitySensor".into(),
            Value::String(self.opacity_sensor.clone()),
        );
        map.insert(
            "flowDynamicsEnabled".into(),
            Value::from(self.flow_dynamics_enabled),
        );
        map.insert("flowCurve".into(), Value::String(self.flow_curve.clone()));
        map.insert("flowSensor".into(), Value::String(self.flow_sensor.clone()));
        map.insert(
            "softnessDynamicsEnabled".into(),
            Value::from(self.softness_dynamics_enabled),
        );
        map.insert(
            "softnessCurve".into(),
            Value::String(self.softness_curve.clone()),
        );
        map.insert(
            "softnessSensor".into(),
            Value::String(self.softness_sensor.clone()),
        );
        map.insert(
            "rotationDynamicsEnabled".into(),
            Value::from(self.rotation_dynamics_enabled),
        );
        map.insert(
            "rotationCurve".into(),
            Value::String(self.rotation_curve.clone()),
        );
        map.insert(
            "rotationSensor".into(),
            Value::String(self.rotation_sensor.clone()),
        );
        map.insert(
            "ratioDynamicsEnabled".into(),
            Value::from(self.ratio_dynamics_enabled),
        );
        map.insert("ratioCurve".into(), Value::String(self.ratio_curve.clone()));
        map.insert(
            "ratioSensor".into(),
            Value::String(self.ratio_sensor.clone()),
        );
        map.insert(
            "curveCombineMode".into(),
            Value::from(self.curve_combine_mode),
        );
        map.insert(
            "blendMode".into(),
            Value::String(self.blend_mode.as_name().to_string()),
        );
        map.insert(
            "maskedBrushEnabled".into(),
            Value::from(self.masked_brush_enabled),
        );
        map.insert(
            "maskedBrushShape".into(),
            Value::from(self.masked_brush_shape as u8),
        );
        map.insert(
            "maskedBrushShapeId".into(),
            self.masked_brush_shape_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "maskedBrushSizeScale".into(),
            Value::from(self.masked_brush_size_scale),
        );
        map.insert(
            "maskedBrushHardness".into(),
            Value::from(self.masked_brush_hardness),
        );
        map.insert(
            "maskedBrushRatio".into(),
            Value::from(self.masked_brush_ratio),
        );
        map.insert(
            "maskedBrushRotation".into(),
            Value::from(self.masked_brush_rotation),
        );
        map.insert(
            "maskedBrushRotationJitter".into(),
            Value::from(self.masked_brush_rotation_jitter),
        );
        map.insert(
            "maskedBrushScatter".into(),
            Value::from(self.masked_brush_scatter),
        );
        map.insert(
            "maskedBrushBlendMode".into(),
            Value::from(self.masked_brush_blend_mode),
        );
        map.insert(
            "maskedBrushOpacity".into(),
            Value::from(self.masked_brush_opacity),
        );
        map.insert("patternEnabled".into(), Value::from(self.pattern_enabled));
        map.insert(
            "patternId".into(),
            self.pattern_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert("patternScale".into(), Value::from(self.pattern_scale));
        map.insert("patternStrength".into(), Value::from(self.pattern_strength));
        map.insert("patternMode".into(), Value::from(self.pattern_mode));
        map.insert("patternInvert".into(), Value::from(self.pattern_invert));
        map.insert(
            "spacingDynamicsEnabled".into(),
            Value::from(self.spacing_dynamics_enabled),
        );
        map.insert(
            "spacingCurve".into(),
            Value::String(self.spacing_curve.clone()),
        );
        map.insert(
            "spacingSensor".into(),
            Value::String(self.spacing_sensor.clone()),
        );
        map.insert(
            "scatterDynamicsEnabled".into(),
            Value::from(self.scatter_dynamics_enabled),
        );
        map.insert(
            "scatterCurve".into(),
            Value::String(self.scatter_curve.clone()),
        );
        map.insert(
            "scatterSensor".into(),
            Value::String(self.scatter_sensor.clone()),
        );
        map.insert(
            "colorDynamicsEnabled".into(),
            Value::from(self.color_dynamics_enabled),
        );
        map.insert("hueJitter".into(), Value::from(self.hue_jitter));
        map.insert(
            "saturationJitter".into(),
            Value::from(self.saturation_jitter),
        );
        map.insert("valueJitter".into(), Value::from(self.value_jitter));
        map.insert(
            "hueDynamicsEnabled".into(),
            Value::from(self.hue_dynamics_enabled),
        );
        map.insert("hueCurve".into(), Value::String(self.hue_curve.clone()));
        map.insert("hueSensor".into(), Value::String(self.hue_sensor.clone()));
        map.insert(
            "saturationDynamicsEnabled".into(),
            Value::from(self.saturation_dynamics_enabled),
        );
        map.insert(
            "saturationCurve".into(),
            Value::String(self.saturation_curve.clone()),
        );
        map.insert(
            "saturationSensor".into(),
            Value::String(self.saturation_sensor.clone()),
        );
        map.insert(
            "valueDynamicsEnabled".into(),
            Value::from(self.value_dynamics_enabled),
        );
        map.insert("valueCurve".into(), Value::String(self.value_curve.clone()));
        map.insert(
            "valueSensor".into(),
            Value::String(self.value_sensor.clone()),
        );
        map.insert("isEraser".into(), Value::from(self.is_eraser));
        map.insert("smudgeEnabled".into(), Value::from(self.smudge_enabled));
        map.insert("smudgeRate".into(), Value::from(self.smudge_rate));
        map.insert("colorRate".into(), Value::from(self.color_rate));
        map.insert("smudgeDulling".into(), Value::from(self.smudge_dulling));
        map.insert("smudgeOverlay".into(), Value::from(self.smudge_overlay));
        map.insert(
            "sourceEngine".into(),
            self.source_engine
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "packId".into(),
            self.pack_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "packName".into(),
            self.pack_name
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map
    }

    pub fn is_same_as(&self, other: &Self) -> bool {
        #[inline]
        fn approx(x: f64, y: f64) -> bool {
            (x - y).abs() <= 1e-12
        }
        let a = self.sanitized();
        let b = other.sanitized();
        a.name == b.name
            && a.resolved_shape_id() == b.resolved_shape_id()
            && approx(a.spacing, b.spacing)
            && approx(a.hardness, b.hardness)
            && approx(a.flow, b.flow)
            && approx(a.scatter, b.scatter)
            && a.random_rotation == b.random_rotation
            && a.smooth_rotation == b.smooth_rotation
            && approx(a.rotation_jitter, b.rotation_jitter)
            && a.antialias_level == b.antialias_level
            && a.hollow_enabled == b.hollow_enabled
            && approx(a.hollow_ratio, b.hollow_ratio)
            && a.hollow_erase_occluded_parts == b.hollow_erase_occluded_parts
            && a.auto_sharp_taper == b.auto_sharp_taper
            && a.snap_to_pixel == b.snap_to_pixel
            && a.screentone_enabled == b.screentone_enabled
            && approx(a.screentone_spacing, b.screentone_spacing)
            && approx(a.screentone_dot_size, b.screentone_dot_size)
            && approx(a.screentone_rotation, b.screentone_rotation)
            && approx(a.screentone_softness, b.screentone_softness)
            && a.screentone_shape == b.screentone_shape
            && approx(a.ratio, b.ratio)
            && approx(a.hfade, b.hfade)
            && approx(a.vfade, b.vfade)
            && a.spikes == b.spikes
            && approx(a.density, b.density)
            && approx(a.randomness, b.randomness)
            && a.use_auto_spacing == b.use_auto_spacing
            && approx(a.auto_spacing_coeff, b.auto_spacing_coeff)
            && a.isotropic_spacing == b.isotropic_spacing
            && a.paint_mode == b.paint_mode
            && a.creamy_alpha_darken == b.creamy_alpha_darken
            && approx(a.opacity, b.opacity)
            && a.size_dynamics_enabled == b.size_dynamics_enabled
            && a.size_curve == b.size_curve
            && a.size_sensor == b.size_sensor
            && a.opacity_dynamics_enabled == b.opacity_dynamics_enabled
            && a.opacity_curve == b.opacity_curve
            && a.opacity_sensor == b.opacity_sensor
            && a.flow_dynamics_enabled == b.flow_dynamics_enabled
            && a.flow_curve == b.flow_curve
            && a.flow_sensor == b.flow_sensor
            && a.softness_dynamics_enabled == b.softness_dynamics_enabled
            && a.softness_curve == b.softness_curve
            && a.softness_sensor == b.softness_sensor
            && a.rotation_dynamics_enabled == b.rotation_dynamics_enabled
            && a.rotation_curve == b.rotation_curve
            && a.rotation_sensor == b.rotation_sensor
            && a.ratio_dynamics_enabled == b.ratio_dynamics_enabled
            && a.ratio_curve == b.ratio_curve
            && a.ratio_sensor == b.ratio_sensor
            && a.curve_combine_mode == b.curve_combine_mode
            && a.blend_mode == b.blend_mode
            && a.masked_brush_enabled == b.masked_brush_enabled
            && a.masked_brush_shape == b.masked_brush_shape
            && a.masked_brush_shape_id == b.masked_brush_shape_id
            && approx(a.masked_brush_size_scale, b.masked_brush_size_scale)
            && approx(a.masked_brush_hardness, b.masked_brush_hardness)
            && approx(a.masked_brush_ratio, b.masked_brush_ratio)
            && approx(a.masked_brush_rotation, b.masked_brush_rotation)
            && approx(
                a.masked_brush_rotation_jitter,
                b.masked_brush_rotation_jitter,
            )
            && approx(a.masked_brush_scatter, b.masked_brush_scatter)
            && a.masked_brush_blend_mode == b.masked_brush_blend_mode
            && approx(a.masked_brush_opacity, b.masked_brush_opacity)
            && a.pattern_enabled == b.pattern_enabled
            && a.pattern_id == b.pattern_id
            && approx(a.pattern_scale, b.pattern_scale)
            && approx(a.pattern_strength, b.pattern_strength)
            && a.pattern_mode == b.pattern_mode
            && a.pattern_invert == b.pattern_invert
            && a.spacing_dynamics_enabled == b.spacing_dynamics_enabled
            && a.spacing_curve == b.spacing_curve
            && a.spacing_sensor == b.spacing_sensor
            && a.scatter_dynamics_enabled == b.scatter_dynamics_enabled
            && a.scatter_curve == b.scatter_curve
            && a.scatter_sensor == b.scatter_sensor
            && a.color_dynamics_enabled == b.color_dynamics_enabled
            && approx(a.hue_jitter, b.hue_jitter)
            && approx(a.saturation_jitter, b.saturation_jitter)
            && approx(a.value_jitter, b.value_jitter)
            && a.hue_dynamics_enabled == b.hue_dynamics_enabled
            && a.hue_curve == b.hue_curve
            && a.hue_sensor == b.hue_sensor
            && a.saturation_dynamics_enabled == b.saturation_dynamics_enabled
            && a.saturation_curve == b.saturation_curve
            && a.saturation_sensor == b.saturation_sensor
            && a.value_dynamics_enabled == b.value_dynamics_enabled
            && a.value_curve == b.value_curve
            && a.value_sensor == b.value_sensor
            && a.is_eraser == b.is_eraser
            && a.smudge_enabled == b.smudge_enabled
            && approx(a.smudge_rate, b.smudge_rate)
            && approx(a.color_rate, b.color_rate)
            && a.smudge_dulling == b.smudge_dulling
            && a.smudge_overlay == b.smudge_overlay
            && a.source_engine == b.source_engine
            && a.pack_id == b.pack_id
            && a.pack_name == b.pack_name
            && a.author == b.author
            && a.version == b.version
    }
}

fn blend_mode_from_json_value(v: &Value) -> CanvasLayerBlendMode {
    if let Some(n) = v.as_u64() {
        return CanvasLayerBlendMode::from_u8(n.min(26) as u8);
    }
    if let Some(n) = v.as_i64() {
        return CanvasLayerBlendMode::from_u8(n.clamp(0, 26) as u8);
    }
    if let Some(s) = v.as_str() {
        if let Some(mode) = CanvasLayerBlendMode::from_name(s) {
            return mode;
        }
        if let Ok(n) = s.trim().parse::<u8>() {
            return CanvasLayerBlendMode::from_u8(n);
        }
    }
    CanvasLayerBlendMode::Normal
}

/// 多语言词表（解析自 `brush_lang.txt` 的 `key|locale|value` 或制表符分隔格式）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrushLocalizationTable {
    /// `key -> (normalized_locale -> value)`
    pub entries: BTreeMap<String, BTreeMap<String, String>>,
}

impl BrushLocalizationTable {
    pub fn has_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn resolve(&self, key: &str, locale_tag: &str) -> Option<&str> {
        let values = self.entries.get(key)?;
        if values.is_empty() {
            return None;
        }
        let normalized = normalize_locale(locale_tag);
        let mut candidates = Vec::new();
        if !normalized.is_empty() {
            candidates.push(normalized.clone());
            match normalized.as_str() {
                "zh_hans" | "zh_cn" | "zh_sg" => {
                    candidates.push("zh_hans".to_string());
                    candidates.push("zh_cn".to_string());
                    candidates.push("zh".to_string());
                }
                "zh_hant" | "zh_tw" | "zh_hk" | "zh_mo" => {
                    candidates.push("zh_hant".to_string());
                    candidates.push("zh_tw".to_string());
                    candidates.push("zh_hk".to_string());
                    candidates.push("zh".to_string());
                }
                _ => {
                    if let Some(split) = normalized.find('_') {
                        if split > 0 {
                            candidates.push(normalized[..split].to_string());
                        }
                    }
                }
            }
        }
        candidates.push("default".to_string());
        candidates.push("*".to_string());

        for candidate in &candidates {
            if let Some(val) = values.get(candidate) {
                if !val.is_empty() {
                    return Some(val.as_str());
                }
            }
        }
        values.values().next().map(String::as_str)
    }

    pub fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let mut entries: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            let mut parts: Vec<&str> = line.split('|').collect();
            if parts.len() < 3 {
                parts = line.split('\t').collect();
            }
            if parts.len() < 3 {
                continue;
            }
            let key = parts[0].trim();
            let locale = parts[1].trim();
            let value = parts[2..].join("|");
            let value = value.trim();
            if key.is_empty() || locale.is_empty() || value.is_empty() {
                continue;
            }
            entries
                .entry(key.to_string())
                .or_default()
                .insert(normalize_locale(locale), value.to_string());
        }
        Self { entries }
    }

    pub fn encode(&self) -> String {
        let mut lines = Vec::new();
        for (key, locales) in &self.entries {
            for (locale, value) in locales {
                if !value.is_empty() {
                    lines.push(format!("{key}|{locale}|{value}"));
                }
            }
        }
        lines.join("\n")
    }
}

fn normalize_locale(raw: &str) -> String {
    raw.replace('-', "_").trim().to_ascii_lowercase()
}

pub fn canonical_ui_locale(locale_tag: &str) -> &'static str {
    let norm = normalize_locale(locale_tag);
    if norm.starts_with("zh_hant")
        || norm.starts_with("zh_tw")
        || norm.starts_with("zh_hk")
        || norm.starts_with("zh_mo")
    {
        "zh-Hant"
    } else if norm.starts_with("zh") {
        "zh-Hans"
    } else if norm.starts_with("ja") {
        "ja"
    } else if norm.starts_with("ko") {
        "ko"
    } else if norm.starts_with("en") {
        "en"
    } else {
        "zh-Hans"
    }
}

fn strip_brush_extension(mut s: String) -> String {
    loop {
        let lower = s.to_ascii_lowercase();
        let mut stripped = false;
        for ext in [".kpp", ".myb", ".mrb", ".abr"] {
            if lower.ends_with(ext) && s.len() > ext.len() {
                s.truncate(s.len() - ext.len());
                s = s.trim().to_string();
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    s
}

fn strip_krita_sort_prefix(s: &str) -> &str {
    // 1. Standard Krita sorting prefix: `a)_`, `j)_`, `m)_`, `01)_`, `1)_`, `a) `, `01) `, etc.
    if let Some(paren_idx) = s.find(')') {
        if (1..=3).contains(&paren_idx) && s[..paren_idx].bytes().all(|b| b.is_ascii_alphanumeric())
        {
            let rest = &s[paren_idx + 1..];
            if rest.starts_with('_') || rest.starts_with(' ') || rest.starts_with('-') {
                let after =
                    rest.trim_start_matches(|c: char| c == '_' || c.is_whitespace() || c == '-');
                if !after.is_empty() {
                    return after;
                }
            }
        }
    }

    // 2. Sanitized Krita sorting prefix where `)_` became `__`: e.g. `a__`, `j__`, `1__`, `01__`.
    if let Some(dbl_idx) = s.find("__") {
        let prefix = &s[..dbl_idx];
        let is_single_alpha = prefix.len() == 1 && prefix.bytes().all(|b| b.is_ascii_alphabetic());
        let is_short_digits =
            (1..=2).contains(&prefix.len()) && prefix.bytes().all(|b| b.is_ascii_digit());
        if is_single_alpha || is_short_digits {
            let after = s[dbl_idx + 2..].trim_start_matches('_');
            if !after.is_empty() {
                return after;
            }
        }
    }

    s
}

fn strip_mypaint_suffix(mut s: String) -> String {
    const SUFFIXES: &[&str] = &[
        "_(mypaint)",
        " (mypaint)",
        "-(mypaint)",
        "(mypaint)",
        "__mypaint_",
        "_mypaint_",
        "__mypaint",
        "_mypaint",
    ];
    loop {
        let lower = s.to_ascii_lowercase();
        let mut matched = false;
        for suffix in SUFFIXES {
            if lower.ends_with(suffix) && s.len() > suffix.len() {
                let candidate = s[..s.len() - suffix.len()]
                    .trim_end_matches(|c: char| c == '_' || c.is_whitespace());
                if !candidate.is_empty() {
                    s = candidate.to_string();
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            break;
        }
    }
    s
}

fn normalize_brush_token(token: &str) -> String {
    if token.contains('-') {
        return token
            .split('-')
            .map(normalize_brush_word)
            .collect::<Vec<_>>()
            .join("-");
    }
    normalize_brush_word(token)
}

fn normalize_brush_word(word: &str) -> String {
    if word.eq_ignore_ascii_case("waterc") {
        "Watercolor".to_string()
    } else if word.eq_ignore_ascii_case("fx") {
        "FX".to_string()
    } else if word.eq_ignore_ascii_case("rgba") {
        "RGBA".to_string()
    } else {
        word.to_string()
    }
}

/// 清洗外部导入笔刷（Krita `.kpp` / MyPaint `.myb` / `.mrb` / `.abr`）的原始名称，
/// 去除排序前缀、MyPaint 尾缀、扩展名，规整下划线与空格，并规范化常见缩写。
pub fn clean_imported_brush_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return raw.to_string();
    }

    let no_ext = strip_brush_extension(trimmed.to_string());
    let no_prefix = strip_krita_sort_prefix(&no_ext).to_string();
    let no_suffix = strip_mypaint_suffix(no_prefix);

    let replaced = no_suffix.replace('_', " ");
    let words: Vec<String> = replaced
        .split_whitespace()
        .map(normalize_brush_token)
        .collect();
    let cleaned = words.join(" ");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        raw.to_string()
    } else {
        cleaned.to_string()
    }
}

fn looks_like_raw_imported_brush_name(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".kpp")
        || lower.ends_with(".myb")
        || lower.ends_with(".mrb")
        || lower.ends_with(".abr")
    {
        return true;
    }
    if lower.contains("_(mypaint)")
        || lower.contains(" (mypaint)")
        || lower.contains("(mypaint)")
        || lower.contains("__mypaint")
        || lower.contains("waterc_")
        || trimmed.contains(")_")
        || trimmed.contains("__")
    {
        return true;
    }
    if let Some(paren_idx) = trimmed.find(')') {
        if (1..=3).contains(&paren_idx)
            && trimmed[..paren_idx]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric())
        {
            let rest = &trimmed[paren_idx + 1..];
            if rest.starts_with('_') || rest.starts_with(' ') || rest.starts_with('-') {
                return true;
            }
        }
    }
    false
}

/// 笔刷包级 5 语本地化词表（`brush_lang.json`），支持多级键规范化匹配。
#[derive(Clone, Debug, Default)]
pub struct PackBrushLocalizationTable {
    /// key: raw name or brush id -> canonical locale ("zh-Hans"|"zh-Hant"|"en"|"ja"|"ko") -> localized display name
    entries: BTreeMap<String, BTreeMap<String, String>>,
    /// Normalized alias keys (lowercase raw, sanitized file id, cleaned name) -> primary key in `entries`
    alias_index: BTreeMap<String, String>,
}

impl PackBrushLocalizationTable {
    /// 解析笔刷包 `brush_lang.json` 字节流：
    /// `{ "schema_version": 1, "brushes": { "<raw_key>": { "zh-Hans": "...", ... } } }`
    pub fn from_json_bytes(bytes: &[u8]) -> std::result::Result<Self, String> {
        let trimmed_bytes = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            &bytes[3..]
        } else {
            bytes
        };
        let root: Value = serde_json::from_slice(trimmed_bytes)
            .map_err(|e| format!("解析 brush_lang.json 失败: {e}"))?;
        let obj = root
            .as_object()
            .ok_or_else(|| "brush_lang.json 根节点必须为 JSON 对象".to_string())?;
        let brushes = obj
            .get("brushes")
            .and_then(Value::as_object)
            .ok_or_else(|| "brush_lang.json 缺少 brushes 对象".to_string())?;

        let mut table = Self::default();
        for (raw_key, val) in brushes {
            let key = raw_key.trim();
            if key.is_empty() {
                continue;
            }
            let Some(loc_obj) = val.as_object() else {
                continue;
            };
            let mut loc_map: BTreeMap<String, String> = BTreeMap::new();
            for (loc_raw, name_val) in loc_obj {
                let Some(name_str) = name_val.as_str().map(str::trim).filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let canon_loc = canonical_ui_locale(loc_raw).to_string();
                loc_map.insert(canon_loc, name_str.to_string());
            }
            if !loc_map.is_empty() {
                table.insert_entry(key, loc_map);
            }
        }
        Ok(table)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    fn insert_entry(&mut self, raw_key: &str, locales: BTreeMap<String, String>) {
        let primary = raw_key.trim().to_string();
        if primary.is_empty() {
            return;
        }
        self.entries.insert(primary.clone(), locales);

        // Build multi-level lookup aliases: raw lowercase, sanitized id, cleaned name, cleaned sanitized id.
        let mut aliases = Vec::with_capacity(6);
        aliases.push(primary.to_ascii_lowercase());
        let sanitized = sanitize_file_id(&primary, "");
        if !sanitized.is_empty() {
            aliases.push(sanitized.clone());
            aliases.push(sanitized.to_ascii_lowercase());
        }
        let cleaned = clean_imported_brush_name(&primary);
        if !cleaned.is_empty() {
            aliases.push(cleaned.clone());
            aliases.push(cleaned.to_ascii_lowercase());
            let cleaned_sanitized = sanitize_file_id(&cleaned, "");
            if !cleaned_sanitized.is_empty() {
                aliases.push(cleaned_sanitized.to_ascii_lowercase());
            }
        }
        for alias in aliases {
            if !alias.is_empty() && alias != primary {
                self.alias_index
                    .entry(alias)
                    .or_insert_with(|| primary.clone());
            }
        }
    }

    fn lookup_locales(&self, query: &str) -> Option<&BTreeMap<String, String>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(v) = self.entries.get(trimmed) {
            return Some(v);
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(primary) = self.alias_index.get(&lower) {
            if let Some(v) = self.entries.get(primary) {
                return Some(v);
            }
        }
        let sanitized = sanitize_file_id(trimmed, "");
        if !sanitized.is_empty() {
            if let Some(v) = self.entries.get(&sanitized) {
                return Some(v);
            }
            if let Some(primary) = self
                .alias_index
                .get(&sanitized)
                .or_else(|| self.alias_index.get(&sanitized.to_ascii_lowercase()))
            {
                if let Some(v) = self.entries.get(primary) {
                    return Some(v);
                }
            }
        }
        let cleaned = clean_imported_brush_name(trimmed);
        if !cleaned.is_empty() {
            if let Some(v) = self.entries.get(&cleaned) {
                return Some(v);
            }
            if let Some(primary) = self
                .alias_index
                .get(&cleaned)
                .or_else(|| self.alias_index.get(&cleaned.to_ascii_lowercase()))
            {
                if let Some(v) = self.entries.get(primary) {
                    return Some(v);
                }
            }
            let cleaned_sanitized = sanitize_file_id(&cleaned, "").to_ascii_lowercase();
            if let Some(primary) = self.alias_index.get(&cleaned_sanitized) {
                if let Some(v) = self.entries.get(primary) {
                    return Some(v);
                }
            }
        }
        None
    }

    pub fn resolve(&self, key: &str, locale_tag: &str) -> Option<&str> {
        let values = self.lookup_locales(key)?;
        if values.is_empty() {
            return None;
        }
        let loc = canonical_ui_locale(locale_tag);
        let fallback_chain: &[&str] = match loc {
            "zh-Hant" => &["zh-Hant", "zh-Hans", "en"],
            "zh-Hans" => &["zh-Hans", "en"],
            "ja" => &["ja", "en"],
            "ko" => &["ko", "en"],
            _ => &["en"],
        };
        for cand in fallback_chain {
            if let Some(val) = values.get(*cand) {
                let t = val.trim();
                if !t.is_empty() {
                    return Some(t);
                }
            }
        }
        values
            .values()
            .map(String::as_str)
            .map(str::trim)
            .find(|s| !s.is_empty())
    }
}

fn is_builtin_default_name(preset_id: &str, name: &str) -> bool {
    if name == preset_id {
        return true;
    }
    for loc in ["zh-Hans", "zh-Hant", "en", "ja", "ko"] {
        if builtin_brush_display_name(preset_id, loc) == Some(name) {
            return true;
        }
    }
    false
}

/// 内置默认笔刷的 5 语言本地化名称兜底映射（与原版 MisaRin `.mrb` + ARB 一致）。
pub fn builtin_brush_display_name(preset_id: &str, locale_tag: &str) -> Option<&'static str> {
    let loc = canonical_ui_locale(locale_tag);
    match preset_id {
        "pencil" => Some(match loc {
            "zh-Hant" => "鉛筆",
            "en" => "Pencil",
            "ja" => "鉛筆",
            "ko" => "연필",
            _ => "铅笔",
        }),
        "cel" => Some(match loc {
            "zh-Hant" => "賽璐璐畫筆",
            "en" => "Cel Brush",
            "ja" => "セル画ブラシ",
            "ko" => "셀화 브러시",
            _ => "赛璐璐画笔",
        }),
        "pen" => Some(match loc {
            "zh-Hant" => "鋼筆",
            "en" => "Pen",
            "ja" => "ペン",
            "ko" => "펜",
            _ => "钢笔",
        }),
        "sumi_e" => Some(match loc {
            "zh-Hant" => "毛筆",
            "en" => "Sumi-e",
            "ja" => "墨絵",
            "ko" => "수묵화",
            _ => "毛笔",
        }),
        "chalk" => Some(match loc {
            "zh-Hant" => "粉筆",
            "en" => "Chalk",
            "ja" => "チョーク",
            "ko" => "분필",
            _ => "粉笔",
        }),
        "screentone" => Some(match loc {
            "zh-Hant" => "網點筆",
            "en" => "Screentone",
            "ja" => "スクリーントーン",
            "ko" => "스크린톤",
            _ => "网点笔",
        }),
        "pixel" => Some(match loc {
            "zh-Hant" => "像素筆",
            "en" => "Pixel",
            "ja" => "ピクセル",
            "ko" => "픽셀",
            _ => "像素笔",
        }),
        "triangle" => Some(match loc {
            "zh-Hant" => "枯墨",
            "en" => "Dry Ink",
            "ja" => "枯墨",
            "ko" => "드라이 잉크",
            _ => "枯墨",
        }),
        "square" => Some(match loc {
            "zh-Hant" => "炭筆",
            "en" => "Charcoal",
            "ja" => "木炭",
            "ko" => "차콜",
            _ => "炭笔",
        }),
        "star" => Some(match loc {
            "zh-Hant" => "星星筆",
            "en" => "Star Brush",
            "ja" => "星形ブラシ",
            "ko" => "별 브러시",
            _ => "星星笔",
        }),
        "foam" => Some(match loc {
            "zh-Hant" => "泡沫筆",
            "en" => "Foam",
            "ja" => "泡ブラシ",
            "ko" => "거품 브러시",
            _ => "泡沫笔",
        }),
        _ => None,
    }
}

/// 内置 4 种基础笔尖形状的 5 语言本地化名称映射。
pub fn builtin_shape_display_name(shape_id: &str, locale_tag: &str) -> Option<&'static str> {
    let loc = canonical_ui_locale(locale_tag);
    match shape_id {
        "circle" => Some(match loc {
            "zh-Hant" => "圓形",
            "en" => "Circle",
            "ja" => "円",
            "ko" => "원",
            _ => "圆形",
        }),
        "triangle" => Some(match loc {
            "zh-Hant" => "三角形",
            "en" => "Triangle",
            "ja" => "三角形",
            "ko" => "삼각형",
            _ => "三角形",
        }),
        "square" => Some(match loc {
            "zh-Hant" => "正方形",
            "en" => "Square",
            "ja" => "正方形",
            "ko" => "정사각형",
            _ => "正方形",
        }),
        "star" => Some(match loc {
            "zh-Hant" => "五角星",
            "en" => "Star",
            "ja" => "五芒星",
            "ko" => "오각별",
            _ => "五角星",
        }),
        _ => None,
    }
}

/// 解码后的 `.mrb` 笔刷包数据。
#[derive(Debug, Clone, PartialEq)]
pub struct BrushPackageData {
    pub preset: BrushPreset,
    pub shape_file_name: Option<String>,
    pub shape_type: Option<BrushShapeFileType>,
    pub shape_bytes: Option<Vec<u8>>,
    pub masked_shape_file_name: Option<String>,
    pub masked_shape_type: Option<BrushShapeFileType>,
    pub masked_shape_bytes: Option<Vec<u8>>,
    pub localization_file_name: Option<String>,
    pub localizations: Option<BrushLocalizationTable>,
}

/// `.mrb` 编解码器（支持 `MRB-TEXT 1` 文本格式含 CRLF 恢复，以及 ZIP 格式）。
pub struct BrushPackageCodec;

impl BrushPackageCodec {
    /// 自动识别并解码 `.mrb`（优先尝试 `MRB-TEXT 1`，含 CRLF 容错，其次回退 ZIP）。
    pub fn decode(bytes: &[u8]) -> Result<BrushPackageData> {
        if bytes.is_empty() {
            return Err(FormatError::InvalidData("MRB 笔刷包为空".into()));
        }
        if starts_with_text_magic(bytes) {
            if let Ok(pkg) = decode_text_package(bytes, false) {
                return Ok(pkg);
            }
            if let Ok(pkg) = decode_text_package(bytes, true) {
                return Ok(pkg);
            }
        }
        decode_zip_package(bytes)
    }

    /// 编码 `.mrb`（`as_text = true` 写出 `MRB-TEXT 1`，`false` 写出 ZIP）。
    pub fn encode(
        preset: &BrushPreset,
        shape_bytes: Option<&[u8]>,
        shape_file_name: Option<&str>,
        shape_type: Option<BrushShapeFileType>,
        localizations: Option<&BrushLocalizationTable>,
        localization_file_name: Option<&str>,
        as_text: bool,
    ) -> Result<Vec<u8>> {
        Self::encode_with_masked_shape(
            preset,
            shape_bytes,
            shape_file_name,
            shape_type,
            None,
            None,
            None,
            localizations,
            localization_file_name,
            as_text,
        )
    }

    /// 编码含主笔尖与可选次笔尖（Masked Brush）的 `.mrb` 笔刷包。
    #[allow(clippy::too_many_arguments)]
    pub fn encode_with_masked_shape(
        preset: &BrushPreset,
        shape_bytes: Option<&[u8]>,
        shape_file_name: Option<&str>,
        shape_type: Option<BrushShapeFileType>,
        masked_shape_bytes: Option<&[u8]>,
        masked_shape_file_name: Option<&str>,
        masked_shape_type: Option<BrushShapeFileType>,
        localizations: Option<&BrushLocalizationTable>,
        localization_file_name: Option<&str>,
        as_text: bool,
    ) -> Result<Vec<u8>> {
        if as_text {
            encode_text_package(
                preset,
                shape_bytes,
                shape_file_name,
                shape_type,
                masked_shape_bytes,
                masked_shape_file_name,
                masked_shape_type,
                localizations,
                localization_file_name,
            )
        } else {
            encode_zip_package(
                preset,
                shape_bytes,
                shape_file_name,
                shape_type,
                masked_shape_bytes,
                masked_shape_file_name,
                masked_shape_type,
                localizations,
                localization_file_name,
            )
        }
    }
}

fn skip_utf8_bom(bytes: &[u8]) -> usize {
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        3
    } else {
        0
    }
}

fn starts_with_text_magic(bytes: &[u8]) -> bool {
    let offset = skip_utf8_bom(bytes);
    bytes[offset..].starts_with(MRB_TEXT_MAGIC.as_bytes())
}

fn parse_section_length(line: &str) -> Option<usize> {
    let trimmed = line.trim();
    let raw = trimmed
        .strip_prefix("length:")
        .or_else(|| trimmed.strip_prefix("length="))
        .or_else(|| trimmed.strip_prefix("len:"))?;
    raw.trim().parse::<usize>().ok()
}

struct TextCursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> TextCursor<'a> {
    fn new(bytes: &'a [u8], offset: usize) -> Self {
        Self { bytes, offset }
    }

    fn is_done(&self) -> bool {
        self.offset >= self.bytes.len()
    }

    fn read_line(&mut self) -> Option<String> {
        if self.is_done() {
            return None;
        }
        let mut end = self.offset;
        while end < self.bytes.len() && self.bytes[end] != b'\n' {
            end += 1;
        }
        let mut line_end = end;
        if line_end > self.offset && self.bytes[line_end - 1] == b'\r' {
            line_end -= 1;
        }
        let line = String::from_utf8_lossy(&self.bytes[self.offset..line_end]).into_owned();
        self.offset = if end < self.bytes.len() { end + 1 } else { end };
        Some(line)
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(len)?;
        let out = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(out)
    }

    fn read_bytes_normalized(&mut self, len: usize) -> Option<Vec<u8>> {
        if len > self.bytes.len().saturating_sub(self.offset) {
            return None;
        }
        let mut out = Vec::with_capacity(len);
        while out.len() < len && self.offset < self.bytes.len() {
            let b = self.bytes[self.offset];
            self.offset += 1;
            if b == b'\r' {
                if self.offset < self.bytes.len() && self.bytes[self.offset] == b'\n' {
                    self.offset += 1;
                }
                out.push(b'\n');
            } else {
                out.push(b);
            }
        }
        if out.len() < len {
            return None;
        }
        Some(out)
    }

    fn consume_line_break(&mut self) {
        if self.is_done() {
            return;
        }
        if self.bytes[self.offset] == b'\r' {
            self.offset += 1;
            if !self.is_done() && self.bytes[self.offset] == b'\n' {
                self.offset += 1;
            }
            return;
        }
        if self.bytes[self.offset] == b'\n' {
            self.offset += 1;
        }
    }
}

fn decode_text_shape_section(
    file_name: &str,
    section_bytes: &[u8],
    explicit_type: Option<BrushShapeFileType>,
) -> Result<(String, BrushShapeFileType, Vec<u8>)> {
    let lower = file_name.to_ascii_lowercase();
    let (clean_name, had_b64_suffix) = if lower.ends_with(".base64") {
        (&file_name[..file_name.len() - ".base64".len()], true)
    } else {
        (file_name, false)
    };
    let shape_type = explicit_type
        .or_else(|| BrushShapeFileType::from_path(clean_name))
        .unwrap_or(BrushShapeFileType::Svg);
    let data = if had_b64_suffix || shape_type.is_binary() {
        // Packages written by the editor use a single base64 run, often
        // several MiB long. Only older, wrapped exports need normalization.
        let codec = base64::engine::general_purpose::STANDARD;
        codec
            .decode(section_bytes)
            .or_else(|error| {
                let text = String::from_utf8_lossy(section_bytes);
                if !text.contains(char::is_whitespace) {
                    return Err(error);
                }
                let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                codec.decode(cleaned)
            })
            .map_err(|e| FormatError::InvalidData(format!("笔尖 base64 解码失败: {e}")))?
    } else {
        section_bytes.to_vec()
    };
    Ok((clean_name.to_string(), shape_type, data))
}

fn find_text_section<'a>(
    sections: &'a [(String, Cow<'_, [u8]>)],
    target_name: &str,
) -> Option<(&'a str, &'a [u8])> {
    let target_b64 = format!("{target_name}.base64");
    for (name, data) in sections {
        if name == target_name
            || name.eq_ignore_ascii_case(target_name)
            || name.eq_ignore_ascii_case(&target_b64)
        {
            return Some((name.as_str(), data.as_ref()));
        }
    }
    None
}

fn decode_text_package(bytes: &[u8], normalize_crlf: bool) -> Result<BrushPackageData> {
    let mut cursor = TextCursor::new(bytes, skip_utf8_bom(bytes));
    let magic_line = cursor
        .read_line()
        .ok_or_else(|| FormatError::InvalidData("MRB-TEXT 缺少头部魔数".into()))?;
    if magic_line.trim() != MRB_TEXT_MAGIC {
        return Err(FormatError::InvalidData("MRB-TEXT 魔数不匹配".into()));
    }

    let mut config_bytes = None;
    let mut localization_bytes = None;
    let mut localization_file_name: Option<String> = None;
    let mut shape_sections = Vec::new();

    while !cursor.is_done() {
        let Some(header_line) = cursor.read_line() else {
            break;
        };
        let header = header_line.trim();
        if header.is_empty() {
            continue;
        }
        if !header.starts_with('[') || !header.ends_with(']') {
            return Err(FormatError::InvalidData(format!(
                "无效的 MRB-TEXT 区块头: {header}"
            )));
        }
        let file_name = header[1..header.len() - 1].trim().to_string();
        if file_name.is_empty() {
            return Err(FormatError::InvalidData("MRB-TEXT 区块文件名为空".into()));
        }
        let length_line = cursor
            .read_line()
            .ok_or_else(|| FormatError::InvalidData("MRB-TEXT 缺少 length 行".into()))?;
        let len = parse_section_length(&length_line)
            .ok_or_else(|| FormatError::InvalidData(format!("无效的 length 行: {length_line}")))?;
        let section_bytes = if normalize_crlf {
            cursor.read_bytes_normalized(len).map(Cow::Owned)
        } else {
            cursor.read_bytes(len).map(Cow::Borrowed)
        }
        .ok_or_else(|| FormatError::InvalidData("MRB-TEXT 区块长度超出文件末尾".into()))?;
        cursor.consume_line_break();

        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".json") {
            if config_bytes.is_none() {
                config_bytes = Some(section_bytes);
            }
        } else if lower.ends_with(".txt") {
            localization_bytes = Some(section_bytes);
            localization_file_name = Some(file_name);
        } else {
            let clean_lower = lower.strip_suffix(".base64").unwrap_or(&lower);
            if BrushShapeFileType::from_path(clean_lower).is_some() {
                shape_sections.push((file_name, section_bytes));
            }
        }
    }

    let config_raw =
        config_bytes.ok_or_else(|| FormatError::InvalidData("MRB-TEXT 缺少 brush.json".into()))?;
    let config_val: Value = serde_json::from_slice(&config_raw)?;
    let config = config_val
        .as_object()
        .ok_or_else(|| FormatError::InvalidData("brush.json 根节点必须为对象".into()))?;

    let preset = BrushPreset::from_json_value(config);
    let config_shape_file = config
        .get("shapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let config_shape_type = config
        .get("shapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose);
    let config_masked_shape_file = config
        .get("maskedShapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let config_masked_shape_type = config
        .get("maskedShapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose);

    let mut shape_bytes: Option<Vec<u8>> = None;
    let mut shape_file_name: Option<String> = None;
    let mut shape_type: Option<BrushShapeFileType> = None;

    if let Some(ref target) = config_shape_file {
        if let Some((sec_name, sec_data)) = find_text_section(&shape_sections, target) {
            let (clean, st, data) =
                decode_text_shape_section(sec_name, sec_data, config_shape_type)?;
            shape_file_name = Some(clean);
            shape_type = Some(st);
            shape_bytes = Some(data);
        }
    }
    if shape_bytes.is_none() {
        // 兼容未写 shapeFile 的旧 MRB-TEXT 包：取首个非 maskedShapeFile 的笔尖区块
        for (sec_name, sec_data) in &shape_sections {
            let is_masked = config_masked_shape_file.as_deref().is_some_and(|m| {
                sec_name.eq_ignore_ascii_case(m)
                    || sec_name.eq_ignore_ascii_case(&format!("{m}.base64"))
            });
            if is_masked {
                continue;
            }
            let (clean, st, data) =
                decode_text_shape_section(sec_name, sec_data, config_shape_type)?;
            shape_file_name = Some(clean);
            shape_type = Some(st);
            shape_bytes = Some(data);
            break;
        }
    }

    let mut masked_shape_bytes: Option<Vec<u8>> = None;
    let mut masked_shape_file_name: Option<String> = None;
    let mut masked_shape_type: Option<BrushShapeFileType> = None;
    if let Some(ref target) = config_masked_shape_file {
        if let Some((sec_name, sec_data)) = find_text_section(&shape_sections, target) {
            let (clean, st, data) =
                decode_text_shape_section(sec_name, sec_data, config_masked_shape_type)?;
            masked_shape_file_name = Some(clean);
            masked_shape_type = Some(st);
            masked_shape_bytes = Some(data);
        }
    }

    let resolved_shape_type = shape_type.or(config_shape_type).or_else(|| {
        config_shape_file
            .as_deref()
            .and_then(BrushShapeFileType::from_path)
    });
    let resolved_shape_file = shape_file_name.or(config_shape_file);
    let resolved_masked_shape_type = masked_shape_type.or(config_masked_shape_type).or_else(|| {
        config_masked_shape_file
            .as_deref()
            .and_then(BrushShapeFileType::from_path)
    });
    let resolved_masked_shape_file = masked_shape_file_name.or(config_masked_shape_file);
    let resolved_loc_file = localization_file_name.or_else(|| {
        config
            .get(LOCALIZATION_FILE_KEY)
            .and_then(Value::as_str)
            .map(ToString::to_string)
    });
    let localizations = localization_bytes
        .as_deref()
        .map(BrushLocalizationTable::parse);

    Ok(BrushPackageData {
        preset,
        shape_file_name: resolved_shape_file,
        shape_type: resolved_shape_type,
        shape_bytes,
        masked_shape_file_name: resolved_masked_shape_file,
        masked_shape_type: resolved_masked_shape_type,
        masked_shape_bytes,
        localization_file_name: resolved_loc_file,
        localizations,
    })
}

fn decode_zip_package(bytes: &[u8]) -> Result<BrushPackageData> {
    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| FormatError::InvalidData(format!("无法解压 MRB ZIP 包: {e}")))?;

    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| FormatError::InvalidData(format!("读取 ZIP 条目失败: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        files.insert(entry.name().to_string(), data);
    }

    let config_raw = files
        .get(BRUSH_CONFIG_FILE_NAME)
        .or_else(|| {
            files
                .iter()
                .find(|(k, _)| k.to_ascii_lowercase().ends_with(".json"))
                .map(|(_, v)| v)
        })
        .ok_or_else(|| FormatError::InvalidData("MRB ZIP 缺少 brush.json".into()))?;

    let config_val: Value = serde_json::from_slice(config_raw)?;
    let config = config_val
        .as_object()
        .ok_or_else(|| FormatError::InvalidData("brush.json 根节点必须为对象".into()))?;

    let preset = BrushPreset::from_json_value(config);
    let shape_file_name = config
        .get("shapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let shape_type = config
        .get("shapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose)
        .or_else(|| {
            shape_file_name
                .as_deref()
                .and_then(BrushShapeFileType::from_path)
        });
    let shape_bytes = shape_file_name
        .as_deref()
        .and_then(|name| files.get(name))
        .cloned();

    let masked_shape_file_name = config
        .get("maskedShapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let masked_shape_type = config
        .get("maskedShapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose)
        .or_else(|| {
            masked_shape_file_name
                .as_deref()
                .and_then(BrushShapeFileType::from_path)
        });
    let masked_shape_bytes = masked_shape_file_name
        .as_deref()
        .and_then(|name| files.get(name))
        .cloned();

    let loc_file_name = config
        .get(LOCALIZATION_FILE_KEY)
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| {
            if files.contains_key(DEFAULT_LOCALIZATION_FILE_NAME) {
                Some(DEFAULT_LOCALIZATION_FILE_NAME.to_string())
            } else {
                files
                    .keys()
                    .find(|k| k.to_ascii_lowercase().ends_with(".txt"))
                    .cloned()
            }
        });
    let localizations = loc_file_name
        .as_deref()
        .and_then(|name| files.get(name))
        .map(|b| BrushLocalizationTable::parse(b));

    Ok(BrushPackageData {
        preset,
        shape_file_name,
        shape_type,
        shape_bytes,
        masked_shape_file_name,
        masked_shape_type,
        masked_shape_bytes,
        localization_file_name: loc_file_name,
        localizations,
    })
}

fn default_shape_filename(prefix: &str, shape_type: Option<BrushShapeFileType>) -> String {
    let ext = shape_type.unwrap_or(BrushShapeFileType::Svg).as_str();
    format!("{prefix}.{ext}")
}

#[allow(clippy::too_many_arguments)]
fn encode_text_package(
    preset: &BrushPreset,
    shape_bytes: Option<&[u8]>,
    shape_file_name: Option<&str>,
    shape_type: Option<BrushShapeFileType>,
    masked_shape_bytes: Option<&[u8]>,
    masked_shape_file_name: Option<&str>,
    masked_shape_type: Option<BrushShapeFileType>,
    localizations: Option<&BrushLocalizationTable>,
    localization_file_name: Option<&str>,
) -> Result<Vec<u8>> {
    let mut config = preset.to_json_map();
    config.insert("formatVersion".into(), Value::from(1));

    let resolved_shape_type =
        shape_type.or_else(|| shape_file_name.and_then(BrushShapeFileType::from_path));
    let resolved_shape_name = if shape_bytes.is_some() {
        Some(
            shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("shape", resolved_shape_type)),
        )
    } else {
        shape_file_name.map(ToString::to_string)
    };
    if let Some(ref name) = resolved_shape_name {
        config.insert("shapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_shape_type {
        config.insert("shapeType".into(), Value::String(st.as_str().to_string()));
    }

    let resolved_masked_type = masked_shape_type
        .or_else(|| masked_shape_file_name.and_then(BrushShapeFileType::from_path));
    let mut resolved_masked_name = if masked_shape_bytes.is_some() {
        Some(
            masked_shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("masked_shape", resolved_masked_type)),
        )
    } else {
        masked_shape_file_name.map(ToString::to_string)
    };
    if let (Some(main_n), Some(mask_n)) = (&resolved_shape_name, &resolved_masked_name) {
        if main_n.eq_ignore_ascii_case(mask_n) && masked_shape_bytes.is_some() {
            resolved_masked_name = Some(format!("masked_{mask_n}"));
        }
    }
    if let Some(ref name) = resolved_masked_name {
        config.insert("maskedShapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_masked_type {
        config.insert(
            "maskedShapeType".into(),
            Value::String(st.as_str().to_string()),
        );
    }

    let mut resolved_loc_file = localization_file_name.map(ToString::to_string);
    if let Some(table) = localizations {
        if !table.entries.is_empty() {
            let loc_name =
                resolved_loc_file.get_or_insert_with(|| DEFAULT_LOCALIZATION_FILE_NAME.to_string());
            config.insert(
                LOCALIZATION_FILE_KEY.into(),
                Value::String(loc_name.clone()),
            );
        }
    }

    let json_text = serde_json::to_string_pretty(&Value::Object(config))?;
    let mut sections: Vec<(String, Vec<u8>)> =
        vec![(BRUSH_CONFIG_FILE_NAME.to_string(), json_text.into_bytes())];

    if let (Some(table), Some(loc_file)) = (localizations, resolved_loc_file) {
        if !table.entries.is_empty() {
            sections.push((loc_file, table.encode().into_bytes()));
        }
    }

    if let (Some(bytes), Some(file_name)) = (shape_bytes, resolved_shape_name) {
        let st = resolved_shape_type
            .or_else(|| BrushShapeFileType::from_path(&file_name))
            .unwrap_or(BrushShapeFileType::Svg);
        let payload = if st.is_binary() {
            base64::engine::general_purpose::STANDARD
                .encode(bytes)
                .into_bytes()
        } else {
            bytes.to_vec()
        };
        sections.push((file_name, payload));
    }

    if let (Some(bytes), Some(file_name)) = (masked_shape_bytes, resolved_masked_name) {
        let st = resolved_masked_type
            .or_else(|| BrushShapeFileType::from_path(&file_name))
            .unwrap_or(BrushShapeFileType::Svg);
        let payload = if st.is_binary() {
            base64::engine::general_purpose::STANDARD
                .encode(bytes)
                .into_bytes()
        } else {
            bytes.to_vec()
        };
        sections.push((file_name, payload));
    }

    let mut out = Vec::new();
    out.extend_from_slice(MRB_TEXT_MAGIC.as_bytes());
    out.push(b'\n');
    for (name, data) in sections {
        out.extend_from_slice(format!("[{name}]\n").as_bytes());
        out.extend_from_slice(format!("length:{}\n", data.len()).as_bytes());
        out.extend_from_slice(&data);
        out.push(b'\n');
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn encode_zip_package(
    preset: &BrushPreset,
    shape_bytes: Option<&[u8]>,
    shape_file_name: Option<&str>,
    shape_type: Option<BrushShapeFileType>,
    masked_shape_bytes: Option<&[u8]>,
    masked_shape_file_name: Option<&str>,
    masked_shape_type: Option<BrushShapeFileType>,
    localizations: Option<&BrushLocalizationTable>,
    localization_file_name: Option<&str>,
) -> Result<Vec<u8>> {
    let mut config = preset.to_json_map();
    config.insert("formatVersion".into(), Value::from(1));

    let resolved_shape_type =
        shape_type.or_else(|| shape_file_name.and_then(BrushShapeFileType::from_path));
    let resolved_shape_name = if shape_bytes.is_some() {
        Some(
            shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("shape", resolved_shape_type)),
        )
    } else {
        shape_file_name.map(ToString::to_string)
    };
    if let Some(ref name) = resolved_shape_name {
        config.insert("shapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_shape_type {
        config.insert("shapeType".into(), Value::String(st.as_str().to_string()));
    }

    let resolved_masked_type = masked_shape_type
        .or_else(|| masked_shape_file_name.and_then(BrushShapeFileType::from_path));
    let mut resolved_masked_name = if masked_shape_bytes.is_some() {
        Some(
            masked_shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("masked_shape", resolved_masked_type)),
        )
    } else {
        masked_shape_file_name.map(ToString::to_string)
    };
    if let (Some(main_n), Some(mask_n)) = (&resolved_shape_name, &resolved_masked_name) {
        if main_n.eq_ignore_ascii_case(mask_n) && masked_shape_bytes.is_some() {
            resolved_masked_name = Some(format!("masked_{mask_n}"));
        }
    }
    if let Some(ref name) = resolved_masked_name {
        config.insert("maskedShapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_masked_type {
        config.insert(
            "maskedShapeType".into(),
            Value::String(st.as_str().to_string()),
        );
    }

    let mut resolved_loc_file = localization_file_name.map(ToString::to_string);
    if let Some(table) = localizations {
        if !table.entries.is_empty() {
            let loc_name =
                resolved_loc_file.get_or_insert_with(|| DEFAULT_LOCALIZATION_FILE_NAME.to_string());
            config.insert(
                LOCALIZATION_FILE_KEY.into(),
                Value::String(loc_name.clone()),
            );
        }
    }

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let json_bytes = serde_json::to_vec(&Value::Object(config))?;
        zip.start_file(BRUSH_CONFIG_FILE_NAME, opts)
            .map_err(|e| FormatError::InvalidData(format!("ZIP 写入失败: {e}")))?;
        zip.write_all(&json_bytes)?;

        if let (Some(bytes), Some(name)) = (shape_bytes, &resolved_shape_name) {
            zip.start_file(name, opts)
                .map_err(|e| FormatError::InvalidData(format!("ZIP 写入笔尖失败: {e}")))?;
            zip.write_all(bytes)?;
        }

        if let (Some(bytes), Some(name)) = (masked_shape_bytes, &resolved_masked_name) {
            zip.start_file(name, opts)
                .map_err(|e| FormatError::InvalidData(format!("ZIP 写入次笔尖失败: {e}")))?;
            zip.write_all(bytes)?;
        }

        if let (Some(table), Some(loc_file)) = (localizations, resolved_loc_file) {
            if !table.entries.is_empty() {
                zip.start_file(loc_file, opts)
                    .map_err(|e| FormatError::InvalidData(format!("ZIP 写入词表失败: {e}")))?;
                zip.write_all(table.encode().as_bytes())?;
            }
        }

        zip.finish()
            .map_err(|e| FormatError::InvalidData(format!("ZIP 封包失败: {e}")))?;
    }
    Ok(cursor.into_inner())
}

// ---------------------------------------------------------------------------
// 笔尖栅格化与笔尖库
// ---------------------------------------------------------------------------

/// 预栅格化笔尖遮罩（硬边缘 `alpha` + 3×3 柔化 `soft_alpha`，范围 0..=255）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrushShapeRaster {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
    pub soft_alpha: Vec<u8>,
    /// 彩色笔尖的直通 ARGB8888 (`0xAARRGGBB`) 像素（`.gbr` 4-bpp / `.gih` 首帧 4-bpp / 彩色 `.png`）。
    pub rgba: Option<Vec<u32>>,
    /// `.gih` 多帧笔管的其余帧列表，每项为 `(width, height, alpha, soft_alpha)`。
    pub extra_frames: Vec<(u32, u32, Vec<u8>, Vec<u8>)>,
    /// `.gih` 选帧模式（`0=Constant, 1=Incremental, 2=Random, 3=Angular, 4=Pressure, 5=Tilt`）。
    pub frame_selection_mode: u32,
}

impl BrushShapeRaster {
    /// 生成交错打包的 `[alpha0, soft0, alpha1, soft1, ...]` 遮罩（直接供笔刷引擎采样）。
    pub fn packed_mask(&self) -> Vec<u8> {
        let count = (self.width as usize) * (self.height as usize);
        if count == 0 || self.alpha.len() != count || self.soft_alpha.len() != count {
            return Vec::new();
        }
        let mut packed = Vec::with_capacity(count * 2);
        for i in 0..count {
            packed.push(self.alpha[i]);
            packed.push(self.soft_alpha[i]);
        }
        packed
    }
}

/// 笔尖定义。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrushShapeDefinition {
    pub id: String,
    pub name: String,
    pub file_type: BrushShapeFileType,
    pub source: BrushShapeSource,
    pub file_path: Option<PathBuf>,
    pub built_in_shape: Option<BrushShape>,
}

fn resize_alpha_if_needed(
    width: u32,
    height: u32,
    alpha: Vec<u8>,
    rgba: Option<Vec<u32>>,
    target: Option<u32>,
) -> (u32, u32, Vec<u8>, Option<Vec<u32>>) {
    let Some(t) = target.filter(|&s| s > 0 && (s != width || s != height)) else {
        return (width, height, alpha, rgba);
    };
    let resized_alpha = if let Some(img) = image::GrayImage::from_raw(width, height, alpha.clone())
    {
        image::imageops::resize(&img, t, t, image::imageops::FilterType::Triangle).into_raw()
    } else {
        return (width, height, alpha, rgba);
    };
    let resized_rgba = rgba.and_then(|argb| {
        let mut rgba_bytes = Vec::with_capacity(argb.len() * 4);
        for px in argb {
            rgba_bytes.push(((px >> 16) & 0xFF) as u8);
            rgba_bytes.push(((px >> 8) & 0xFF) as u8);
            rgba_bytes.push((px & 0xFF) as u8);
            rgba_bytes.push(((px >> 24) & 0xFF) as u8);
        }
        let img = image::RgbaImage::from_raw(width, height, rgba_bytes)?;
        let scaled = image::imageops::resize(&img, t, t, image::imageops::FilterType::Triangle);
        Some(
            scaled
                .into_raw()
                .chunks_exact(4)
                .map(|p| {
                    ((p[3] as u32) << 24)
                        | ((p[0] as u32) << 16)
                        | ((p[1] as u32) << 8)
                        | (p[2] as u32)
                })
                .collect(),
        )
    });
    (t, t, resized_alpha, resized_rgba)
}

/// 栅格化 SVG / PNG / GBR / GIH 字节为 `BrushShapeRaster`（默认 SVG 尺寸 128×128，与 Dart 一致）。
pub fn rasterize_brush_shape(
    id: impl Into<String>,
    bytes: &[u8],
    file_type: BrushShapeFileType,
    size: Option<u32>,
) -> Result<BrushShapeRaster> {
    let id = id.into();
    match file_type {
        BrushShapeFileType::Png => {
            let img = image::load_from_memory(bytes)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 PNG 解码失败: {e}")))?;
            let rgba_img = if let Some(target) = size.filter(|&s| s > 0) {
                img.resize_exact(target, target, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            } else {
                img.to_rgba8()
            };
            let (width, height) = rgba_img.dimensions();
            let raw = rgba_img.into_raw();
            let all_opaque = raw.chunks_exact(4).all(|px| px[3] == 255);
            let has_color = raw.chunks_exact(4).any(|px| {
                px[3] > 0
                    && (px[0].abs_diff(px[1]) > 2
                        || px[1].abs_diff(px[2]) > 2
                        || px[0].abs_diff(px[2]) > 2)
            });

            let mut alpha = Vec::with_capacity((width as usize) * (height as usize));
            let mut rgba_out = if has_color {
                Some(Vec::with_capacity((width as usize) * (height as usize)))
            } else {
                None
            };
            for px in raw.chunks_exact(4) {
                let r = px[0];
                let g = px[1];
                let b = px[2];
                let a = px[3];
                if all_opaque {
                    let luma = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    alpha.push(255u8.saturating_sub(luma));
                } else {
                    alpha.push(a);
                }
                if let Some(ref mut buf) = rgba_out {
                    buf.push(
                        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32),
                    );
                }
            }
            let soft_alpha = blur_alpha_3x3(&alpha, width as usize, height as usize);
            Ok(BrushShapeRaster {
                id,
                width,
                height,
                alpha,
                soft_alpha,
                rgba: rgba_out,
                extra_frames: Vec::new(),
                frame_selection_mode: 0,
            })
        }
        BrushShapeFileType::Svg => {
            let raster_size = size.filter(|&s| s > 0).unwrap_or(128);
            let opt = resvg::usvg::Options::default();
            let tree = resvg::usvg::Tree::from_data(bytes, &opt)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 SVG 解析失败: {e}")))?;
            let src = tree.size();
            let mut pixmap = resvg::tiny_skia::Pixmap::new(raster_size, raster_size)
                .ok_or_else(|| FormatError::InvalidData("无法创建 SVG 笔尖栅格缓冲".into()))?;
            let transform = if src.width() > 0.0 && src.height() > 0.0 {
                let scale =
                    (raster_size as f32 / src.width()).min(raster_size as f32 / src.height());
                let dx = (raster_size as f32 - src.width() * scale) * 0.5;
                let dy = (raster_size as f32 - src.height() * scale) * 0.5;
                resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy)
            } else {
                resvg::tiny_skia::Transform::identity()
            };
            resvg::render(&tree, transform, &mut pixmap.as_mut());
            let alpha: Vec<u8> = pixmap.data().chunks_exact(4).map(|px| px[3]).collect();
            let soft_alpha = blur_alpha_3x3(&alpha, raster_size as usize, raster_size as usize);
            Ok(BrushShapeRaster {
                id,
                width: raster_size,
                height: raster_size,
                alpha,
                soft_alpha,
                rgba: None,
                extra_frames: Vec::new(),
                frame_selection_mode: 0,
            })
        }
        BrushShapeFileType::Gbr => {
            let frame = crate::gbr::decode_gbr(bytes)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 GBR 解码失败: {e}")))?;
            let (width, height, alpha, rgba) =
                resize_alpha_if_needed(frame.width, frame.height, frame.alpha, frame.rgba, size);
            let soft_alpha = blur_alpha_3x3(&alpha, width as usize, height as usize);
            Ok(BrushShapeRaster {
                id,
                width,
                height,
                alpha,
                soft_alpha,
                rgba,
                extra_frames: Vec::new(),
                frame_selection_mode: 0,
            })
        }
        BrushShapeFileType::Gih => {
            let gih = crate::gbr::decode_gih(bytes)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 GIH 解码失败: {e}")))?;
            let mut iter = gih.frames.into_iter();
            let first = iter
                .next()
                .ok_or_else(|| FormatError::InvalidData("GIH 笔尖不含有效帧".into()))?;
            let (width, height, alpha, rgba) =
                resize_alpha_if_needed(first.width, first.height, first.alpha, first.rgba, size);
            let soft_alpha = blur_alpha_3x3(&alpha, width as usize, height as usize);

            let mut extra_frames = Vec::new();
            for frame in iter {
                let (fw, fh, f_alpha, _) =
                    resize_alpha_if_needed(frame.width, frame.height, frame.alpha, None, size);
                let f_soft = blur_alpha_3x3(&f_alpha, fw as usize, fh as usize);
                extra_frames.push((fw, fh, f_alpha, f_soft));
            }
            Ok(BrushShapeRaster {
                id,
                width,
                height,
                alpha,
                soft_alpha,
                rgba,
                extra_frames,
                frame_selection_mode: gih.selection_mode.as_u32(),
            })
        }
    }
}

fn blur_alpha_3x3(src: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; src.len()];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0u32;
            let mut count = 0u32;
            for dy in -1i32..=1 {
                let yy = y as i32 + dy;
                if yy < 0 || yy >= height as i32 {
                    continue;
                }
                for dx in -1i32..=1 {
                    let xx = x as i32 + dx;
                    if xx < 0 || xx >= width as i32 {
                        continue;
                    }
                    sum += src[yy as usize * width + xx as usize] as u32;
                    count += 1;
                }
            }
            out[y * width + x] =
                ((sum as f64 / count.max(1) as f64).round()).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// One size of one tip, shared between the active brush and the asynchronous
/// image reader. A preview must not borrow or lock the running engine.
#[derive(Debug)]
pub struct BrushTipAsset {
    shape: BrushShapeDefinition,
    size: Option<u32>,
    bytes: Option<Arc<Vec<u8>>>,
    raster: OnceLock<BrushShapeRaster>,
    decoding: Mutex<()>,
}

impl BrushTipAsset {
    pub fn raster(&self) -> Result<&BrushShapeRaster> {
        if let Some(raster) = self.raster.get() {
            return Ok(raster);
        }
        // A thumbnail and the first stroke can race for the same tip. Lock
        // only the cold path and keep I/O failures retryable.
        let _guard = self.decoding.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(raster) = self.raster.get() {
            return Ok(raster);
        }
        let file;
        let bytes = if let Some(bytes) = &self.bytes {
            bytes.as_slice()
        } else if let Some(path) = &self.shape.file_path {
            file = fs::read(path)?;
            &file
        } else {
            return Err(FormatError::NotFound(format!(
                "笔尖缺少数据来源: {}",
                self.shape.id
            )));
        };
        let raster = rasterize_brush_shape(&self.shape.id, bytes, self.shape.file_type, self.size)?;
        Ok(self.raster.get_or_init(|| raster))
    }
}

/// 笔尖资源库（加载 `assets/brush_shapes/*.svg` 与用户自定义 `.svg`/`.png`）。
#[derive(Debug, Default)]
pub struct BrushShapeLibrary {
    shapes: Vec<BrushShapeDefinition>,
    embedded_bytes: HashMap<String, Arc<Vec<u8>>>,
    raster_cache: HashMap<String, Arc<BrushTipAsset>>,
    shape_directory: Option<PathBuf>,
}

impl BrushShapeLibrary {
    /// 从指定内置笔尖目录（如 `assets/brush_shapes`）与可选用户笔尖目录加载。
    pub fn load(builtin_shapes_dir: Option<&Path>, user_shapes_dir: Option<&Path>) -> Result<Self> {
        #[cfg(not(target_family = "wasm"))]
        let shape_directory = user_shapes_dir.map(Path::to_path_buf);
        #[cfg(target_family = "wasm")]
        let shape_directory = None;

        let mut lib = Self {
            shapes: Vec::new(),
            embedded_bytes: HashMap::new(),
            raster_cache: HashMap::new(),
            shape_directory,
        };

        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(dir) = builtin_shapes_dir {
                if dir.exists() {
                    lib.scan_dir(dir, true)?;
                }
            }
            if let Some(dir) = user_shapes_dir {
                fs::create_dir_all(dir)?;
                lib.scan_dir(dir, false)?;
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = (builtin_shapes_dir, user_shapes_dir);
            const EMBEDDED_SHAPES: &[(&str, &[u8])] = &[
                (
                    "circle",
                    include_bytes!("../../../assets/brush_shapes/circle.svg"),
                ),
                (
                    "square",
                    include_bytes!("../../../assets/brush_shapes/square.svg"),
                ),
                (
                    "star",
                    include_bytes!("../../../assets/brush_shapes/star.svg"),
                ),
                (
                    "triangle",
                    include_bytes!("../../../assets/brush_shapes/triangle.svg"),
                ),
            ];
            for &(id, bytes) in EMBEDDED_SHAPES {
                lib.shapes.push(BrushShapeDefinition {
                    id: id.to_string(),
                    name: title_case_id(id),
                    file_type: BrushShapeFileType::Svg,
                    source: BrushShapeSource::BuiltIn,
                    file_path: None,
                    built_in_shape: BrushShape::from_id(id),
                });
                lib.embedded_bytes
                    .insert(id.to_string(), Arc::new(bytes.to_vec()));
            }
        }
        lib.shapes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(lib)
    }

    #[cfg(not(target_family = "wasm"))]
    fn scan_dir(&mut self, dir: &Path, is_builtin: bool) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let Some(file_type) = BrushShapeFileType::from_str_loose(ext) else {
                continue;
            };
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if self.shapes.iter().any(|s| s.id == id) {
                continue;
            }
            let built_in_shape = BrushShape::from_id(id);
            self.shapes.push(BrushShapeDefinition {
                id: id.to_string(),
                name: title_case_id(id),
                file_type,
                source: if is_builtin || built_in_shape.is_some() {
                    BrushShapeSource::BuiltIn
                } else {
                    BrushShapeSource::User
                },
                file_path: Some(path),
                built_in_shape,
            });
        }
        Ok(())
    }

    pub fn shapes(&self) -> &[BrushShapeDefinition] {
        &self.shapes
    }

    pub fn resolve(&self, id: &str) -> Option<&BrushShapeDefinition> {
        self.shapes.iter().find(|s| s.id == id)
    }

    pub fn display_name_for(&self, shape_id: &str, locale_tag: &str) -> String {
        if let Some(builtin_name) = builtin_shape_display_name(shape_id, locale_tag) {
            return builtin_name.to_string();
        }
        self.resolve(shape_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| title_case_id(shape_id))
    }

    /// 注册内存中的笔尖字节（例如从 `.mrb` 笔刷包内嵌提取的笔尖）。
    pub fn register_embedded_shape(
        &mut self,
        id: &str,
        bytes: Vec<u8>,
        file_type: BrushShapeFileType,
    ) -> String {
        let sanitized = sanitize_file_id(id, "shape");
        if BrushShape::from_id(&sanitized).is_some() && self.resolve(&sanitized).is_some() {
            return sanitized;
        }
        if let Some(existing) = self.load_shape_bytes(&sanitized).ok() {
            if shape_bytes_equal(&existing, &bytes, file_type) {
                return sanitized;
            }
        }
        let mut final_id = sanitized.clone();
        if self.resolve(&final_id).is_some() {
            let mut suffix = 2usize;
            while self.resolve(&format!("{sanitized}_{suffix}")).is_some() {
                suffix += 1;
            }
            final_id = format!("{sanitized}_{suffix}");
        }
        self.embedded_bytes
            .insert(final_id.clone(), Arc::new(bytes));
        self.shapes.push(BrushShapeDefinition {
            id: final_id.clone(),
            name: title_case_id(&final_id),
            file_type,
            source: BrushShapeSource::Imported,
            file_path: None,
            built_in_shape: BrushShape::from_id(&final_id),
        });
        final_id
    }

    /// 导入自定义笔尖并持久化到用户笔尖目录（若配置了目录）。
    pub fn import_shape_bytes(
        &mut self,
        id: &str,
        bytes: &[u8],
        file_type: BrushShapeFileType,
    ) -> Result<String> {
        let Some(dir) = self.shape_directory.clone() else {
            return Ok(self.register_embedded_shape(id, bytes.to_vec(), file_type));
        };
        fs::create_dir_all(&dir)?;
        let sanitized = sanitize_file_id(id, "shape");
        let ext = file_type.as_str();
        let mut final_id = sanitized.clone();
        let mut path = dir.join(format!("{final_id}.{ext}"));
        if path.exists() {
            let existing = fs::read(&path)?;
            if !shape_bytes_equal(&existing, bytes, file_type) {
                let mut suffix = 2usize;
                loop {
                    let cand_id = format!("{sanitized}_{suffix}");
                    let cand_path = dir.join(format!("{cand_id}.{ext}"));
                    if !cand_path.exists() {
                        final_id = cand_id;
                        path = cand_path;
                        break;
                    }
                    let cand_bytes = fs::read(&cand_path)?;
                    if shape_bytes_equal(&cand_bytes, bytes, file_type) {
                        return Ok(cand_id);
                    }
                    suffix += 1;
                }
            }
        }
        fs::write(&path, bytes)?;
        if self.resolve(&final_id).is_none() {
            self.shapes.push(BrushShapeDefinition {
                id: final_id.clone(),
                name: title_case_id(&final_id),
                file_type,
                source: BrushShapeSource::Imported,
                file_path: Some(path),
                built_in_shape: BrushShape::from_id(&final_id),
            });
        }
        Ok(final_id)
    }

    pub fn load_shape_bytes(&self, id: &str) -> Result<Vec<u8>> {
        if let Some(embedded) = self.embedded_bytes.get(id) {
            return Ok(embedded.as_ref().clone());
        }
        let shape = self
            .resolve(id)
            .ok_or_else(|| FormatError::NotFound(format!("未找到笔尖: {id}")))?;
        if let Some(ref path) = shape.file_path {
            return Ok(fs::read(path)?);
        }
        Err(FormatError::NotFound(format!("笔尖缺少数据来源: {id}")))
    }

    /// 取得可按需解码的笔尖，不读取文件或分配像素。
    pub fn tip_asset(&mut self, id: &str, size: Option<u32>) -> Result<&Arc<BrushTipAsset>> {
        if self
            .raster_cache
            .get(id)
            .is_none_or(|entry| entry.size != size)
        {
            let shape = self
                .resolve(id)
                .ok_or_else(|| FormatError::NotFound(format!("未找到笔尖: {id}")))?;
            let asset = BrushTipAsset {
                shape: shape.clone(),
                size,
                bytes: self.embedded_bytes.get(id).cloned(),
                raster: OnceLock::new(),
                decoding: Mutex::new(()),
            };
            self.raster_cache.insert(id.to_string(), Arc::new(asset));
        }
        self.raster_cache
            .get(id)
            .ok_or_else(|| FormatError::NotFound(format!("笔尖栅格缓存缺失: {id}")))
    }

    /// 栅格化并缓存指定笔尖遮罩。
    pub fn load_raster(&mut self, id: &str, size: Option<u32>) -> Result<&BrushShapeRaster> {
        self.tip_asset(id, size)?.raster()
    }
}

// ---------------------------------------------------------------------------
// 笔刷库管理器
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum BrushSource {
    BuiltIn(PathBuf),
    UserFile(PathBuf),
}

impl BrushSource {
    fn is_built_in(&self) -> bool {
        matches!(self, Self::BuiltIn(_))
    }

    fn path(&self) -> &Path {
        match self {
            Self::BuiltIn(p) | Self::UserFile(p) => p.as_path(),
        }
    }
}

/// 笔刷库管理器：加载 `assets/brushes/*.mrb`、`assets/brush_shapes/*.svg` 与用户笔刷目录。
#[derive(Debug)]
pub struct BrushLibrary {
    shape_library: BrushShapeLibrary,
    presets: Vec<BrushPreset>,
    base_presets: HashMap<String, BrushPreset>,
    overrides: BTreeMap<String, BrushPreset>,
    sources: HashMap<String, BrushSource>,
    localizations: HashMap<String, BrushLocalizationTable>,
    pack_localizations: BTreeMap<String, PackBrushLocalizationTable>,
    selected_id: String,
    user_brushes_dir: Option<PathBuf>,
    library_meta_path: Option<PathBuf>,
}

impl BrushLibrary {
    /// 从内置资源目录（`assets/brushes` 与 `assets/brush_shapes`）及可选用户目录加载笔刷库。
    pub fn load(
        builtin_brushes_dir: &Path,
        builtin_shapes_dir: &Path,
        user_root_dir: Option<&Path>,
    ) -> Result<Self> {
        #[cfg(not(target_family = "wasm"))]
        let (user_shapes_dir, user_brushes_dir, library_meta_path) = (
            user_root_dir.map(|r| r.join("brush_shapes")),
            user_root_dir.map(|r| r.join("brushes")),
            user_root_dir.map(|r| r.join("brush_library.json")),
        );
        #[cfg(target_family = "wasm")]
        let (user_shapes_dir, user_brushes_dir, library_meta_path): (
            Option<PathBuf>,
            Option<PathBuf>,
            Option<PathBuf>,
        ) = {
            let _ = user_root_dir;
            (None, None, None)
        };

        let mut shape_library =
            BrushShapeLibrary::load(Some(builtin_shapes_dir), user_shapes_dir.as_deref())?;
        let mut presets = Vec::new();
        let mut base_presets = HashMap::new();
        let mut sources = HashMap::new();
        let mut localizations = HashMap::new();

        // 1. 按固定顺序加载内置笔刷
        #[cfg(not(target_family = "wasm"))]
        for file_name in DEFAULT_BUILTIN_BRUSH_FILES {
            let path = builtin_brushes_dir.join(file_name);
            if !path.is_file() {
                continue;
            }
            let bytes = fs::read(&path)?;
            let pkg = BrushPackageCodec::decode(&bytes)?;
            let mut preset = pkg.preset.sanitized();
            ensure_shape_for_package(&mut shape_library, &mut preset, &pkg)?;
            if let Some(table) = pkg.localizations {
                localizations.insert(preset.id.clone(), table);
            }
            base_presets.insert(preset.id.clone(), preset.clone());
            sources.insert(preset.id.clone(), BrushSource::BuiltIn(path));
            presets.push(preset);
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = builtin_brushes_dir;
            const EMBEDDED_BRUSHES: &[(&str, &[u8])] = &[
                (
                    "pencil.mrb",
                    include_bytes!("../../../assets/brushes/pencil.mrb"),
                ),
                ("cel.mrb", include_bytes!("../../../assets/brushes/cel.mrb")),
                ("pen.mrb", include_bytes!("../../../assets/brushes/pen.mrb")),
                (
                    "sumi_e.mrb",
                    include_bytes!("../../../assets/brushes/sumi_e.mrb"),
                ),
                (
                    "chalk.mrb",
                    include_bytes!("../../../assets/brushes/chalk.mrb"),
                ),
                (
                    "screentone.mrb",
                    include_bytes!("../../../assets/brushes/screentone.mrb"),
                ),
                (
                    "pixel.mrb",
                    include_bytes!("../../../assets/brushes/pixel.mrb"),
                ),
                (
                    "triangle.mrb",
                    include_bytes!("../../../assets/brushes/triangle.mrb"),
                ),
                (
                    "square.mrb",
                    include_bytes!("../../../assets/brushes/square.mrb"),
                ),
                (
                    "star.mrb",
                    include_bytes!("../../../assets/brushes/star.mrb"),
                ),
                (
                    "foam.mrb",
                    include_bytes!("../../../assets/brushes/foam.mrb"),
                ),
            ];
            for &(file_name, bytes) in EMBEDDED_BRUSHES {
                if let Ok(pkg) = BrushPackageCodec::decode(bytes) {
                    let mut preset = pkg.preset.sanitized();
                    let _ = ensure_shape_for_package(&mut shape_library, &mut preset, &pkg);
                    if let Some(table) = pkg.localizations {
                        localizations.insert(preset.id.clone(), table);
                    }
                    base_presets.insert(preset.id.clone(), preset.clone());
                    sources.insert(
                        preset.id.clone(),
                        BrushSource::BuiltIn(PathBuf::from(file_name)),
                    );
                    presets.push(preset);
                }
            }
        }

        // 2. 加载用户目录中的 .mrb
        #[cfg(not(target_family = "wasm"))]
        if let Some(ref dir) = user_brushes_dir {
            fs::create_dir_all(dir)?;
            let mut user_files: Vec<PathBuf> = fs::read_dir(dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("mrb"))
                            .unwrap_or(false)
                })
                .collect();
            user_files.sort();
            // Decode independent packages in bounded batches. Registration must
            // stay in sorted order to keep duplicate IDs and shape aliases stable.
            use rayon::prelude::*;
            let mut used_ids: HashSet<_> = base_presets.keys().cloned().collect();
            let mut used_names: HashSet<_> = presets.iter().map(|p| p.name.clone()).collect();
            for batch in user_files.chunks(8) {
                let decoded: Vec<_> = batch
                    .par_iter()
                    .map(|path| BrushPackageCodec::decode(&fs::read(path).ok()?).ok())
                    .collect();
                for (path, package) in batch.iter().zip(decoded) {
                    let Some(pkg) = package else { continue };
                    let mut preset = pkg.preset.sanitized();
                    preset.id = unique_id(&preset.id, &used_ids);
                    preset.name = unique_name(&preset.name, &used_names);
                    used_ids.insert(preset.id.clone());
                    used_names.insert(preset.name.clone());
                    ensure_shape_for_package(&mut shape_library, &mut preset, &pkg)?;
                    if let Some(table) = pkg.localizations {
                        localizations.insert(preset.id.clone(), table);
                    }
                    base_presets.insert(preset.id.clone(), preset.clone());
                    sources.insert(preset.id.clone(), BrushSource::UserFile(path.clone()));
                    presets.push(preset);
                }
            }
        }

        if presets.is_empty() {
            let fallback = BrushPreset::default().sanitized();
            base_presets.insert(fallback.id.clone(), fallback.clone());
            presets.push(fallback);
        }

        let selected_id = presets[0].id.clone();

        let mut lib = Self {
            shape_library,
            presets,
            base_presets,
            overrides: BTreeMap::new(),
            sources,
            localizations,
            pack_localizations: BTreeMap::new(),
            selected_id,
            user_brushes_dir,
            library_meta_path,
        };

        #[cfg(not(target_family = "wasm"))]
        if let Some(ref meta_path) = lib.library_meta_path {
            if let Ok(bytes) = fs::read(meta_path) {
                let _ = lib.apply_state_json(&bytes);
            }
        }

        Ok(lib)
    }

    pub fn export_state_json(&self) -> Result<Vec<u8>> {
        let mut overrides_map = serde_json::Map::new();
        for (id, preset) in &self.overrides {
            overrides_map.insert(id.clone(), Value::Object(preset.to_json_map()));
        }
        let mut root = serde_json::Map::new();
        root.insert("version".into(), Value::from(1));
        root.insert("selectedId".into(), Value::String(self.selected_id.clone()));
        root.insert("overrides".into(), Value::Object(overrides_map));
        Ok(serde_json::to_vec_pretty(&Value::Object(root))?)
    }

    pub fn apply_state_json(&mut self, bytes: &[u8]) -> Result<()> {
        let root: Value = serde_json::from_slice(bytes)?;
        let Some(obj) = root.as_object() else {
            return Err(FormatError::InvalidData(
                "brush_library.json 根节点必须为对象".into(),
            ));
        };
        if let Some(overrides_obj) = obj.get("overrides").and_then(Value::as_object) {
            for (id, val) in overrides_obj {
                let Some(map) = val.as_object() else {
                    continue;
                };
                let mut preset = BrushPreset::from_json_value(map);
                preset.id = id.clone();
                // Auto-heal stale or drifted shape IDs (e.g. legacy "circle_2" from an older WASM cache)
                // back to the canonical builtin shape or base preset shape.
                if let Some(sid) = preset.shape_id.clone() {
                    let healed = if let Some((base, suffix)) = sid.rsplit_once('_') {
                        if !suffix.is_empty()
                            && suffix.chars().all(|c| c.is_ascii_digit())
                            && BrushShape::from_id(base).is_some()
                        {
                            Some(base.to_string())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(canonical_id) = healed {
                        if let Some(builtin) = BrushShape::from_id(&canonical_id) {
                            preset.shape = builtin;
                            preset.shape_id = Some(canonical_id);
                        }
                    } else if self.shape_library.resolve(&sid).is_none() {
                        preset.shape_id = self
                            .base_presets
                            .get(id)
                            .and_then(|b| b.shape_id.clone())
                            .or_else(|| Some(preset.shape.as_id().to_string()));
                    }
                }
                if let Some(idx) = self.presets.iter().position(|p| p.id == *id) {
                    self.presets[idx] = preset.clone();
                    if self
                        .base_presets
                        .get(id)
                        .is_some_and(|b| b.is_same_as(&preset))
                    {
                        self.overrides.remove(id);
                    } else {
                        self.overrides.insert(id.clone(), preset);
                    }
                }
            }
        }
        if let Some(sel) = obj.get("selectedId").and_then(Value::as_str) {
            if self.presets.iter().any(|p| p.id == sel) {
                self.selected_id = sel.to_string();
            }
        }
        Ok(())
    }

    fn save_state_best_effort(&self) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(ref meta_path) = self.library_meta_path {
            if let Ok(bytes) = self.export_state_json() {
                if let Some(parent) = meta_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                let _ = fs::write(meta_path, bytes);
            }
        }
    }

    pub fn presets(&self) -> &[BrushPreset] {
        &self.presets
    }

    pub fn shape_library(&self) -> &BrushShapeLibrary {
        &self.shape_library
    }

    pub fn shape_library_mut(&mut self) -> &mut BrushShapeLibrary {
        &mut self.shape_library
    }

    pub fn selected_id(&self) -> &str {
        &self.selected_id
    }

    pub fn select_preset(&mut self, id: &str) -> bool {
        if self.presets.iter().any(|p| p.id == id) {
            self.selected_id = id.to_string();
            self.save_state_best_effort();
            true
        } else {
            false
        }
    }

    /// Select a preset in memory without persisting state to disk (used during action replay).
    pub fn select_preset_transient(&mut self, id: &str) -> bool {
        if self.presets.iter().any(|p| p.id == id) {
            self.selected_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn is_built_in(&self, id: &str) -> bool {
        self.sources.get(id).is_some_and(BrushSource::is_built_in)
    }

    pub fn source_path(&self, id: &str) -> Option<&Path> {
        self.sources.get(id).map(BrushSource::path)
    }

    /// 移除用户自定义笔刷（不允许删除内置笔刷或最后一个笔刷）。
    pub fn remove_preset(&mut self, id: &str) -> Result<bool> {
        if self.presets.len() <= 1 {
            return Ok(false);
        }
        if !self.presets.iter().any(|p| p.id == id) {
            return Ok(false);
        }
        if self.is_built_in(id) {
            return Ok(false);
        }
        let file_path = match self.sources.get(id) {
            Some(BrushSource::UserFile(path)) => Some(path.clone()),
            _ => None,
        };
        self.presets.retain(|p| p.id != id);
        self.base_presets.remove(id);
        self.overrides.remove(id);
        self.sources.remove(id);
        self.localizations.remove(id);
        if self.selected_id == id {
            if let Some(first) = self.presets.first() {
                self.selected_id = first.id.clone();
            }
        }
        if let Some(file_path) = file_path {
            if file_path.exists() {
                fs::remove_file(file_path)?;
            }
        }
        self.save_state_best_effort();
        Ok(true)
    }

    pub fn set_pack_localizations(&mut self, pack_id: &str, table: PackBrushLocalizationTable) {
        let key = pack_id.trim();
        if key.is_empty() {
            return;
        }
        if table.is_empty() {
            self.pack_localizations.remove(key);
        } else {
            self.pack_localizations.insert(key.to_string(), table);
        }
    }

    pub fn clear_pack_localizations(&mut self) {
        self.pack_localizations.clear();
    }

    pub fn is_name_localized(&self, preset: &BrushPreset, locale_tag: &str) -> bool {
        if self.is_built_in(&preset.id)
            && is_builtin_default_name(&preset.id, &preset.name)
            && builtin_brush_display_name(&preset.id, locale_tag).is_some()
        {
            return true;
        }
        if let Some(table) = self.localizations.get(&preset.id) {
            if table.resolve(&preset.name, locale_tag).is_some() {
                return true;
            }
        }
        if let Some(pack_id) = preset.pack_id.as_deref() {
            if let Some(table) = self.pack_localizations.get(pack_id) {
                if table.resolve(&preset.name, locale_tag).is_some()
                    || table.resolve(&preset.id, locale_tag).is_some()
                {
                    return true;
                }
            }
        }
        if preset.pack_id.is_some() || looks_like_raw_imported_brush_name(&preset.name) {
            if clean_imported_brush_name(&preset.name) != preset.name {
                return true;
            }
        }
        false
    }

    pub fn display_name_for(&self, preset: &BrushPreset, locale_tag: &str) -> String {
        if self.is_built_in(&preset.id) && is_builtin_default_name(&preset.id, &preset.name) {
            if let Some(name) = builtin_brush_display_name(&preset.id, locale_tag) {
                return name.to_string();
            }
        }
        if let Some(table) = self.localizations.get(&preset.id) {
            if let Some(resolved) = table.resolve(&preset.name, locale_tag) {
                return resolved.to_string();
            }
        }
        if let Some(pack_id) = preset.pack_id.as_deref() {
            if let Some(table) = self.pack_localizations.get(pack_id) {
                if let Some(resolved) = table
                    .resolve(&preset.name, locale_tag)
                    .or_else(|| table.resolve(&preset.id, locale_tag))
                {
                    return resolved.to_string();
                }
            }
        }
        if preset.pack_id.is_some() || looks_like_raw_imported_brush_name(&preset.name) {
            return clean_imported_brush_name(&preset.name);
        }
        preset.name.clone()
    }

    pub fn is_preset_modified(&self, id: &str) -> bool {
        let Some(cur) = self.presets.iter().find(|p| p.id == id) else {
            return false;
        };
        let Some(base) = self.base_presets.get(id) else {
            return false;
        };
        !cur.is_same_as(base)
    }

    pub fn base_preset(&self, id: &str) -> Option<&BrushPreset> {
        self.base_presets.get(id)
    }

    /// 导入 `.mrb` 字节并加入笔刷库。
    pub fn import_mrb_bytes(&mut self, bytes: &[u8]) -> Result<BrushPreset> {
        let pkg = BrushPackageCodec::decode(bytes)?;
        let mut preset = pkg.preset.sanitized();
        let used_ids: HashSet<String> = self.base_presets.keys().cloned().collect();
        let used_names: HashSet<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        preset.id = unique_id(&preset.id, &used_ids);
        preset.name = unique_name(&preset.name, &used_names);
        ensure_shape_for_package(&mut self.shape_library, &mut preset, &pkg)?;

        if let Some(table) = pkg.localizations.clone() {
            self.localizations.insert(preset.id.clone(), table);
        }

        if let Some(ref dir) = self.user_brushes_dir {
            fs::create_dir_all(dir)?;
            let base = sanitize_file_id(&preset.id, "brush");
            let mut path = dir.join(format!("{base}.mrb"));
            let mut suffix = 2usize;
            while path.exists() {
                path = dir.join(format!("{base}_{suffix}.mrb"));
                suffix += 1;
            }
            let encoded = BrushPackageCodec::encode_with_masked_shape(
                &preset,
                pkg.shape_bytes.as_deref(),
                pkg.shape_file_name.as_deref(),
                pkg.shape_type,
                pkg.masked_shape_bytes.as_deref(),
                pkg.masked_shape_file_name.as_deref(),
                pkg.masked_shape_type,
                pkg.localizations.as_ref(),
                pkg.localization_file_name.as_deref(),
                true,
            )?;
            fs::write(&path, encoded)?;
            self.sources
                .insert(preset.id.clone(), BrushSource::UserFile(path));
        }

        self.base_presets.insert(preset.id.clone(), preset.clone());
        self.presets.push(preset.clone());
        Ok(preset)
    }

    /// 直接从内存 `.abr` 字节转换并导入全部笔刷到笔刷库（WASM 与桌面端通用）。
    pub fn import_abr_bytes(&mut self, bytes: &[u8], file_name: &str) -> Result<Vec<BrushPreset>> {
        let mut used_ids: HashSet<String> = self.base_presets.keys().cloned().collect();
        let mut used_names: HashSet<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        let file_name_opt = (!file_name.trim().is_empty()).then_some(file_name);
        let converted =
            convert_abr_bytes_to_mrb(bytes, file_name_opt, &mut used_ids, &mut used_names)?;
        let mut imported = Vec::with_capacity(converted.packages.len());
        for pkg in converted.packages {
            let preset = self.import_mrb_bytes(&pkg.package_bytes)?;
            imported.push(preset);
        }
        Ok(imported)
    }

    /// 保存笔刷编辑器草稿：
    /// - 若为已有内置笔刷：原地更新并记录到 `brush_library.json` 的 `overrides`（与原版 MisaRin 一致，可用 `reset_preset` 还原）；
    /// - 若为已有自定义笔刷：原地更新并覆盖 `.mrb` 文件；
    /// - 若为全新笔刷：新建自定义笔刷并落盘。
    pub fn save_preset(&mut self, preset: BrushPreset) -> Result<BrushPreset> {
        let sanitized = preset.sanitized();
        if let Some(idx) = self.presets.iter().position(|p| p.id == sanitized.id) {
            if self.is_built_in(&sanitized.id) {
                self.presets[idx] = sanitized.clone();
                if self
                    .base_presets
                    .get(&sanitized.id)
                    .is_some_and(|base| base.is_same_as(&sanitized))
                {
                    self.overrides.remove(&sanitized.id);
                } else {
                    self.overrides
                        .insert(sanitized.id.clone(), sanitized.clone());
                }
                self.save_state_best_effort();
                return Ok(sanitized);
            }

            self.presets[idx] = sanitized.clone();
            self.base_presets
                .insert(sanitized.id.clone(), sanitized.clone());
            self.overrides.remove(&sanitized.id);
            if let Some(BrushSource::UserFile(path)) = self.sources.get(&sanitized.id).cloned() {
                let encoded = self.export_mrb_bytes(&sanitized.id, true)?;
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                fs::write(&path, encoded)?;
            }
            self.save_state_best_effort();
            return Ok(sanitized);
        }

        let shape_id = sanitized.resolved_shape_id();
        let (shape_bytes, shape_file_name, shape_type) =
            if let Some(def) = self.shape_library.resolve(&shape_id) {
                let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
                let file_name = def
                    .file_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
                (bytes, Some(file_name), Some(def.file_type))
            } else {
                (None, None, None)
            };
        let (masked_bytes, masked_file_name, masked_type) =
            if let Some(ref m_id) = sanitized.masked_brush_shape_id {
                if let Some(def) = self.shape_library.resolve(m_id) {
                    let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
                    let file_name = def
                        .file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
                    (bytes, Some(file_name), Some(def.file_type))
                } else {
                    (None, None, None)
                }
            } else {
                (None, None, None)
            };
        let encoded = BrushPackageCodec::encode_with_masked_shape(
            &sanitized,
            shape_bytes.as_deref(),
            shape_file_name.as_deref(),
            shape_type,
            masked_bytes.as_deref(),
            masked_file_name.as_deref(),
            masked_type,
            None,
            None,
            true,
        )?;
        let saved = self.import_mrb_bytes(&encoded)?;
        self.save_state_best_effort();
        Ok(saved)
    }

    /// 基于默认圆笔新建自定义笔刷并选中。
    pub fn create_new_preset(&mut self, base_name: &str) -> Result<BrushPreset> {
        let used_ids: HashSet<String> = self.base_presets.keys().cloned().collect();
        let used_names: HashSet<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        let clean_name = if base_name.trim().is_empty() {
            "New Brush"
        } else {
            base_name.trim()
        };
        let preset = BrushPreset {
            id: unique_id("custom_brush", &used_ids),
            name: unique_name(clean_name, &used_names),
            shape: BrushShape::Circle,
            shape_id: Some("circle".to_string()),
            author: Some("MisaRin2".to_string()),
            version: Some("1.0.0".to_string()),
            spacing: 0.12,
            hardness: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            use_auto_spacing: true,
            auto_spacing_coeff: 0.8,
            ..BrushPreset::default()
        };
        let created = self.save_preset(preset)?;
        self.select_preset(&created.id);
        Ok(created)
    }

    /// 将指定笔刷重置为其初始预设参数，并清除覆盖记录。
    pub fn reset_preset(&mut self, id: &str) -> Result<Option<BrushPreset>> {
        let Some(base) = self.base_presets.get(id).cloned() else {
            return Ok(None);
        };
        if let Some(idx) = self.presets.iter().position(|p| p.id == id) {
            self.presets[idx] = base.clone();
            self.overrides.remove(id);
            self.save_state_best_effort();
            return Ok(Some(base));
        }
        Ok(None)
    }

    /// 导出指定 ID 的笔刷为 `.mrb` 字节流。
    pub fn export_mrb_bytes(&self, id: &str, as_text: bool) -> Result<Vec<u8>> {
        let preset = self
            .presets
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| FormatError::NotFound(format!("未找到笔刷预设: {id}")))?;
        let shape_id = preset.resolved_shape_id();
        let shape_def = self.shape_library.resolve(&shape_id);
        let (shape_bytes, shape_file_name, shape_type) = if let Some(def) = shape_def {
            let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
            let file_name = def
                .file_path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
            (bytes, Some(file_name), Some(def.file_type))
        } else {
            (None, None, None)
        };
        let (masked_bytes, masked_file_name, masked_type) =
            if let Some(ref m_id) = preset.masked_brush_shape_id {
                if let Some(def) = self.shape_library.resolve(m_id) {
                    let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
                    let file_name = def
                        .file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
                    (bytes, Some(file_name), Some(def.file_type))
                } else {
                    (None, None, None)
                }
            } else {
                (None, None, None)
            };
        let localizations = self.localizations.get(id);
        BrushPackageCodec::encode_with_masked_shape(
            preset,
            shape_bytes.as_deref(),
            shape_file_name.as_deref(),
            shape_type,
            masked_bytes.as_deref(),
            masked_file_name.as_deref(),
            masked_type,
            localizations,
            None,
            as_text,
        )
    }
}

fn ensure_shape_for_package(
    shape_library: &mut BrushShapeLibrary,
    preset: &mut BrushPreset,
    pkg: &BrushPackageData,
) -> Result<()> {
    let shape_id = preset.resolved_shape_id();
    if let (Some(bytes), Some(file_type)) = (pkg.shape_bytes.as_deref(), pkg.shape_type) {
        let already_same = shape_library
            .load_shape_bytes(&shape_id)
            .ok()
            .is_some_and(|existing| {
                !existing.is_empty() && shape_bytes_equal(&existing, bytes, file_type)
            });
        if !already_same {
            let imported_id = shape_library.import_shape_bytes(&shape_id, bytes, file_type)?;
            if imported_id != shape_id {
                preset.shape_id = Some(imported_id);
            }
        }
    }

    if let (Some(bytes), Some(file_type)) =
        (pkg.masked_shape_bytes.as_deref(), pkg.masked_shape_type)
    {
        let mask_id = preset
            .masked_brush_shape_id
            .clone()
            .unwrap_or_else(|| format!("{}_mask", preset.id));
        let already_same = shape_library
            .load_shape_bytes(&mask_id)
            .ok()
            .is_some_and(|existing| {
                !existing.is_empty() && shape_bytes_equal(&existing, bytes, file_type)
            });
        if !already_same {
            let imported_id = shape_library.import_shape_bytes(&mask_id, bytes, file_type)?;
            preset.masked_brush_shape_id = Some(imported_id);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// ABR -> MRB 转换器（调用 crate::abr::abr_decode）
// ---------------------------------------------------------------------------

/// 转换后的单个原生 `.mrb` 笔刷包。
#[derive(Debug, Clone)]
pub struct AbrConvertedPackage {
    pub preset_id: String,
    pub preset_name: String,
    pub preset: BrushPreset,
    pub shape_png_bytes: Vec<u8>,
    pub package_bytes: Vec<u8>,
}

/// `.abr` 批量转换为 `.mrb` 的结果。
#[derive(Debug, Clone)]
pub struct AbrNativeConversionResult {
    pub version: i32,
    pub subversion: i32,
    pub packages: Vec<AbrConvertedPackage>,
}

/// 调用 `crate::abr::abr_decode` 将 Photoshop `.abr` 字节流转换为一组原生 `.mrb` 笔刷包。
pub fn convert_abr_bytes_to_mrb(
    abr_bytes: &[u8],
    file_name: Option<&str>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<AbrNativeConversionResult> {
    let abr_data = crate::abr::abr_decode(abr_bytes.to_vec(), file_name.map(ToString::to_string))
        .map_err(FormatError::InvalidData)?;

    if abr_data.tips.is_empty() {
        return Err(FormatError::InvalidData("ABR 中没有可导入的笔刷".into()));
    }

    let source_stem = file_name
        .and_then(|f| Path::new(f).file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("abr_brush");
    let source_base = sanitize_file_id(source_stem, "brush");

    let mut packages = Vec::new();
    for (i, tip) in abr_data.tips.iter().enumerate() {
        if tip.width <= 0
            || tip.height <= 0
            || tip.alpha_mask.len() != (tip.width as usize) * (tip.height as usize)
        {
            continue;
        }
        let shape_png_bytes =
            encode_alpha_mask_png(&tip.alpha_mask, tip.width as u32, tip.height as u32)?;

        let raw_name = tip.name.trim();
        let base_name = if raw_name.is_empty() {
            format!("{source_base}_{}", i + 1)
        } else {
            raw_name.to_string()
        };
        let base_id = sanitize_file_id(&base_name, "brush");
        let preset_id = unique_id(&base_id, used_ids);
        used_ids.insert(preset_id.clone());
        let preset_name = unique_name(&base_name, used_names);
        used_names.insert(preset_name.clone());

        let spacing = tip
            .spacing
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(f64::from)
            .unwrap_or(0.25);
        let antialias_level = match tip.antialias {
            None => 1,
            Some(false) => 0,
            Some(true) => 1,
        };

        let preset = BrushPreset {
            id: preset_id.clone(),
            name: preset_name.clone(),
            shape: BrushShape::Circle,
            shape_id: Some(format!("{preset_id}_shape")),
            author: Some("ABR Import".to_string()),
            version: Some(format!("ABR {}.{}", abr_data.version, abr_data.subversion)),
            spacing,
            hardness: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            rotation_jitter: 0.0,
            antialias_level,
            hollow_ratio: 0.7,
            ..BrushPreset::default()
        }
        .sanitized();

        let shape_file_name = format!("{preset_id}_shape.png");
        let package_bytes = BrushPackageCodec::encode(
            &preset,
            Some(&shape_png_bytes),
            Some(&shape_file_name),
            Some(BrushShapeFileType::Png),
            None,
            None,
            true,
        )?;

        packages.push(AbrConvertedPackage {
            preset_id,
            preset_name,
            preset,
            shape_png_bytes,
            package_bytes,
        });
    }

    if packages.is_empty() {
        return Err(FormatError::InvalidData("ABR 笔尖转换结果为空".into()));
    }

    Ok(AbrNativeConversionResult {
        version: abr_data.version,
        subversion: abr_data.subversion,
        packages,
    })
}

/// 从磁盘路径读取 `.abr` 并转换为原生 `.mrb` 笔刷包列表。
pub fn convert_abr_file_to_mrb(
    path: impl AsRef<Path>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<AbrNativeConversionResult> {
    let path = path.as_ref();
    let bytes = fs::read(path)?;
    let file_name = path.file_name().and_then(|n| n.to_str());
    convert_abr_bytes_to_mrb(&bytes, file_name, used_ids, used_names)
}

fn encode_alpha_mask_png(mask: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let mut rgba = Vec::with_capacity(mask.len() * 4);
    for &a in mask {
        rgba.push(255);
        rgba.push(255);
        rgba.push(255);
        rgba.push(a);
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| FormatError::InvalidData(format!("编码笔尖 PNG 失败: {e}")))?;
    Ok(out)
}

fn shape_bytes_equal(a: &[u8], b: &[u8], file_type: BrushShapeFileType) -> bool {
    a == b
        || (file_type == BrushShapeFileType::Svg
            && normalize_line_endings(a).trim_ascii() == normalize_line_endings(b).trim_ascii())
}

fn normalize_line_endings(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 1;
            }
            out.push(b'\n');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    out
}

pub(crate) fn sanitize_file_id(raw: &str, fallback: &str) -> String {
    let sanitized: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if sanitized.is_empty() {
        fallback.to_string()
    } else {
        sanitized
    }
}

fn title_case_id(id: &str) -> String {
    let replaced = id.replace(['_', '-'], " ");
    let mut chars = replaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub(crate) fn unique_id(base: &str, used: &HashSet<String>) -> String {
    if !used.contains(base) {
        return base.to_string();
    }
    let mut counter = 2usize;
    loop {
        let candidate = format!("{base}_{counter}");
        if !used.contains(&candidate) {
            return candidate;
        }
        counter += 1;
    }
}

pub(crate) fn unique_name(base: &str, used: &HashSet<String>) -> String {
    if !used.contains(base) {
        return base.to_string();
    }
    let mut counter = 2usize;
    loop {
        let candidate = format!("{base} {counter}");
        if !used.contains(&candidate) {
            return candidate;
        }
        counter += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_tip_sections_read_unwrapped_and_legacy_text() {
        for data in ["AQIDBA==", "AQID\r\nBA==", " AQID\u{3000}BA==\t"] {
            let (_, ty, bytes) =
                decode_text_shape_section("tip.png.base64", data.as_bytes(), None).unwrap();
            assert_eq!(ty, BrushShapeFileType::Png);
            assert_eq!(bytes, [1, 2, 3, 4]);
        }
        assert!(decode_text_shape_section("tip.png.base64", b"bad***", None).is_err());
        let mut cursor = TextCursor::new(b"abc", 1);
        assert!(cursor.read_bytes_normalized(usize::MAX).is_none());
        assert_eq!(cursor.read_bytes(2), Some(&b"bc"[..]));
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn tip_preview_and_stroke_share_pixels_and_keep_the_requested_size() {
        let bytes = crate::export::encode_png_rgba(&[0, 0, 0, 255], 1, 1).unwrap();
        let mut lib = BrushShapeLibrary::default();
        let id = lib.register_embedded_shape("shared_tip", bytes, BrushShapeFileType::Png);
        let preview = lib.tip_asset(&id, Some(48)).unwrap().clone();
        assert!(preview.raster.get().is_none());
        std::thread::scope(|scope| {
            let image = scope.spawn(|| preview.raster().unwrap());
            let stroke = lib.load_raster(&id, Some(48)).unwrap();
            assert!(std::ptr::eq(stroke, image.join().unwrap()));
        });
        assert_eq!(lib.load_raster(&id, None).unwrap().width, 1);
        assert_eq!(preview.raster().unwrap().width, 48);
    }

    #[test]
    fn brush_preset_new_fields_json_and_mrb_roundtrip() {
        let preset = BrushPreset {
            id: "dynamics_full".to_string(),
            name: "Dynamics Full".to_string(),
            blend_mode: CanvasLayerBlendMode::Overlay,
            masked_brush_enabled: true,
            masked_brush_shape: BrushShape::Square,
            masked_brush_shape_id: Some("square".to_string()),
            masked_brush_size_scale: 1.75,
            masked_brush_hardness: 0.45,
            masked_brush_ratio: 0.65,
            masked_brush_rotation: -35.0,
            masked_brush_rotation_jitter: 0.4,
            masked_brush_scatter: 1.25,
            masked_brush_blend_mode: 2,
            masked_brush_opacity: 0.72,
            pattern_enabled: true,
            pattern_id: Some("watercolor_cold".to_string()),
            pattern_scale: 2.4,
            pattern_strength: 0.8,
            pattern_mode: 1,
            pattern_invert: true,
            spacing_dynamics_enabled: true,
            spacing_curve: "0,0.2;1,1;".to_string(),
            spacing_sensor: "speed".to_string(),
            scatter_dynamics_enabled: true,
            scatter_curve: "0,0;0.5,0.8;1,1;".to_string(),
            scatter_sensor: "pressure".to_string(),
            color_dynamics_enabled: true,
            hue_jitter: 0.3,
            saturation_jitter: 0.2,
            value_jitter: 0.15,
            hue_dynamics_enabled: true,
            hue_curve: "0,0.1;1,0.9;".to_string(),
            hue_sensor: "fuzzyDab".to_string(),
            saturation_dynamics_enabled: true,
            saturation_curve: "0,0.2;1,0.8;".to_string(),
            saturation_sensor: "pressure".to_string(),
            value_dynamics_enabled: true,
            value_curve: "0,0;1,1;".to_string(),
            value_sensor: "fade".to_string(),
            ..BrushPreset::default()
        }
        .sanitized();

        // JSON 往返
        let map = preset.to_json_map();
        let parsed = BrushPreset::from_json_value(&map);
        assert!(parsed.is_same_as(&preset));
        assert_eq!(parsed.blend_mode, CanvasLayerBlendMode::Overlay);

        // MRB-TEXT 1 往返
        let text_mrb = BrushPackageCodec::encode(&preset, None, None, None, None, None, true)
            .expect("encode mrb text");
        let decoded_text = BrushPackageCodec::decode(&text_mrb).expect("decode mrb text");
        assert!(decoded_text.preset.is_same_as(&preset));

        // MRB ZIP 往返
        let zip_mrb = BrushPackageCodec::encode(&preset, None, None, None, None, None, false)
            .expect("encode mrb zip");
        let decoded_zip = BrushPackageCodec::decode(&zip_mrb).expect("decode mrb zip");
        assert!(decoded_zip.preset.is_same_as(&preset));

        // 11 通道 BrushDynamics 编译与求值验证
        let dyn_compiled = preset.build_dynamics();
        assert!(dyn_compiled.spacing.enabled);
        assert!(dyn_compiled.scatter.enabled);
        assert!(dyn_compiled.hue.enabled);
        assert!(dyn_compiled.saturation.enabled);
        assert!(dyn_compiled.value.enabled);

        let info = StrokeSampleInfo {
            pressure: 0.5,
            drawing_speed: 0.5,
            fuzzy_dab: 1.0,
            ..StrokeSampleInfo::default()
        };
        let h_delta = dyn_compiled.eval_hue_delta(&info, preset.hue_jitter);
        assert!(h_delta > 0.0 && h_delta <= preset.hue_jitter + 1e-6);
    }

    #[test]
    fn brush_preset_legacy_json_defaults_and_integer_blend_mode() {
        let legacy: serde_json::Map<String, Value> = serde_json::from_str(
            r#"{
                "id": "legacy_pen",
                "name": "Legacy Pen",
                "shape": 0,
                "spacing": 0.12,
                "blendMode": 1
            }"#,
        )
        .unwrap();
        let p = BrushPreset::from_json_value(&legacy);
        assert_eq!(p.blend_mode, CanvasLayerBlendMode::Multiply);
        assert!(!p.masked_brush_enabled);
        assert!((p.masked_brush_size_scale - 1.0).abs() < 1e-6);
        assert!(!p.pattern_enabled);
        assert_eq!(p.pattern_id, None);
        assert!((p.pattern_scale - 1.0).abs() < 1e-6);
        assert!((p.pattern_strength - 0.5).abs() < 1e-6);
        assert!(!p.spacing_dynamics_enabled);
        assert!(!p.scatter_dynamics_enabled);
        assert!(!p.color_dynamics_enabled);
        assert_eq!(p.hue_sensor, "fuzzyDab");
        assert_eq!(p.saturation_sensor, "fuzzyDab");
        assert_eq!(p.value_sensor, "fuzzyDab");
        assert!(!p.is_eraser);
        assert!(!p.smudge_enabled);
        assert!((p.smudge_rate - 0.5).abs() < 1e-6);
        assert!((p.color_rate - 0.5).abs() < 1e-6);
        assert!(!p.smudge_dulling);
        assert!(!p.smudge_overlay);
        assert_eq!(p.source_engine, None);
        assert_eq!(p.pack_id, None);
        assert_eq!(p.pack_name, None);
    }

    #[test]
    fn brush_preset_smudge_eraser_and_mrb_gbr_gih_masked_roundtrip() {
        let preset = BrushPreset {
            id: "smudge_dual".to_string(),
            name: "Smudge Dual".to_string(),
            shape_id: Some("tip_hose".to_string()),
            masked_brush_enabled: true,
            masked_brush_shape_id: Some("tip_mask".to_string()),
            is_eraser: true,
            smudge_enabled: true,
            smudge_rate: 0.72,
            color_rate: 0.35,
            smudge_dulling: true,
            smudge_overlay: true,
            source_engine: Some("smudge".to_string()),
            pack_id: Some("classic_pack".to_string()),
            pack_name: Some("Classic Pack".to_string()),
            ..BrushPreset::default()
        }
        .sanitized();

        // Build synthetic 1-bpp .gbr + 2-frame .gih
        let make_gbr = |name: &str, px: &[u8]| {
            let mut nb = name.as_bytes().to_vec();
            nb.push(0);
            let hsize = 28 + nb.len() as u32;
            let mut out = Vec::new();
            out.extend_from_slice(&hsize.to_be_bytes());
            out.extend_from_slice(&2u32.to_be_bytes());
            out.extend_from_slice(&2u32.to_be_bytes());
            out.extend_from_slice(&2u32.to_be_bytes());
            out.extend_from_slice(&1u32.to_be_bytes());
            out.extend_from_slice(b"GIMP");
            out.extend_from_slice(&10u32.to_be_bytes());
            out.extend_from_slice(&nb);
            out.extend_from_slice(px);
            out
        };
        let gbr1 = make_gbr("f1", &[0, 128, 255, 64]);
        let gbr2 = make_gbr("f2", &[255, 255, 0, 0]);
        let mut gih = Vec::new();
        gih.extend_from_slice(b"TestHose\n2 ncells:2 sel0:pressure\n");
        gih.extend_from_slice(&gbr1);
        gih.extend_from_slice(&gbr2);

        // Roundtrip in both MRB-TEXT and MRB-ZIP
        for as_text in [true, false] {
            let encoded = BrushPackageCodec::encode_with_masked_shape(
                &preset,
                Some(&gih),
                Some("tip_hose.gih"),
                Some(BrushShapeFileType::Gih),
                Some(&gbr1),
                Some("tip_mask.gbr"),
                Some(BrushShapeFileType::Gbr),
                None,
                None,
                as_text,
            )
            .expect("encode mrb with gih + masked gbr");

            let decoded = BrushPackageCodec::decode(&encoded).expect("decode mrb");
            assert!(decoded.preset.is_same_as(&preset));
            assert!(decoded.preset.is_eraser);
            assert!(decoded.preset.smudge_enabled);
            assert!((decoded.preset.smudge_rate - 0.72).abs() < 1e-6);
            assert!((decoded.preset.color_rate - 0.35).abs() < 1e-6);
            assert!(decoded.preset.smudge_dulling);
            assert!(decoded.preset.smudge_overlay);
            assert_eq!(decoded.preset.source_engine.as_deref(), Some("smudge"));
            assert_eq!(decoded.preset.pack_id.as_deref(), Some("classic_pack"));
            assert_eq!(decoded.preset.pack_name.as_deref(), Some("Classic Pack"));
            assert_eq!(decoded.shape_type, Some(BrushShapeFileType::Gih));
            assert_eq!(decoded.shape_bytes.as_deref(), Some(gih.as_slice()));
            assert_eq!(decoded.masked_shape_type, Some(BrushShapeFileType::Gbr));
            assert_eq!(decoded.masked_shape_bytes.as_deref(), Some(gbr1.as_slice()));
        }

        // Rasterize GIH and verify multi-frame + selection mode
        let gih_raster = rasterize_brush_shape("tip_hose", &gih, BrushShapeFileType::Gih, None)
            .expect("rasterize gih");
        assert_eq!(gih_raster.width, 2);
        assert_eq!(gih_raster.height, 2);
        assert_eq!(gih_raster.alpha, vec![0, 128, 255, 64]);
        assert_eq!(gih_raster.extra_frames.len(), 1);
        assert_eq!(gih_raster.extra_frames[0].2, vec![255, 255, 0, 0]);
        assert_eq!(gih_raster.frame_selection_mode, 4); // Pressure

        // Rasterize opaque grayscale PNG -> must extract 255 - luma instead of all 255!
        let mut opaque_gray_png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut opaque_gray_png)
            .write_image(
                &[255, 255, 255, 255, 0, 0, 0, 255],
                2,
                1,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        let png_gray_raster =
            rasterize_brush_shape("gray_png", &opaque_gray_png, BrushShapeFileType::Png, None)
                .expect("rasterize opaque gray png");
        assert_eq!(png_gray_raster.alpha, vec![0, 255]);
        assert!(png_gray_raster.rgba.is_none());

        // Rasterize color RGBA PNG -> must preserve rgba
        let mut color_png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut color_png)
            .write_image(
                &[255, 0, 0, 200, 0, 0, 255, 100],
                2,
                1,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        let png_color_raster =
            rasterize_brush_shape("color_png", &color_png, BrushShapeFileType::Png, None)
                .expect("rasterize color png");
        assert_eq!(png_color_raster.alpha, vec![200, 100]);
        assert_eq!(png_color_raster.rgba, Some(vec![0xC8FF_0000, 0x6400_00FF]));
    }

    #[test]
    fn clean_imported_brush_name_handles_krita_mypaint_and_sanitized_ids() {
        assert_eq!(
            clean_imported_brush_name("a)_Eraser_Circle"),
            "Eraser Circle"
        );
        assert_eq!(
            clean_imported_brush_name("j)_WaterC_Basic_Lines-Dry"),
            "Watercolor Basic Lines-Dry"
        );
        assert_eq!(
            clean_imported_brush_name("m)_RGBA_01_Thick-dry"),
            "RGBA 01 Thick-dry"
        );
        assert_eq!(
            clean_imported_brush_name("c)_Pencil_1_Sketch_(mypaint)"),
            "Pencil 1 Sketch"
        );
        assert_eq!(
            clean_imported_brush_name("a__Eraser_Circle"),
            "Eraser Circle"
        );
        assert_eq!(
            clean_imported_brush_name("c__Pencil_1_Sketch__mypaint_"),
            "Pencil 1 Sketch"
        );
        assert_eq!(
            clean_imported_brush_name("01)_FX_Glow_Add.kpp"),
            "FX Glow Add"
        );
        assert_eq!(
            clean_imported_brush_name("1)_2B_Wet-Dry (mypaint).myb"),
            "2B Wet-Dry"
        );
        assert_eq!(clean_imported_brush_name("   "), "   ");
    }

    #[test]
    fn pack_brush_localization_table_matches_raw_sanitized_and_cleaned_keys_across_five_locales() {
        let json = br#"{
          "schema_version": 1,
          "brushes": {
            "a)_Eraser_Circle": {
              "zh-Hans": "\u5706\u5f62\u6a61\u76ae\u64e6",
              "zh-Hant": "\u5713\u5f62\u6a61\u76ae\u64e6",
              "en": "Circle Eraser",
              "ja": "\u5186\u5f62\u6d88\u3057\u30b4\u30e0",
              "ko": "\uc6d0\ud615 \uc9c0\uc6b0\uac1c"
            },
            "c)_Pencil_1_Sketch_(mypaint)": {
              "zh-Hans": "\u7d20\u63cf\u94c5\u7b14 1",
              "en": "Sketch Pencil 1"
            },
            "j)_WaterC_Basic_Lines-Dry": {
              "zh-Hans": "\u6c34\u5f69\u5e72\u7ebf",
              "en": "Watercolor Dry Lines",
              "ja": "\u6c34\u5f69\u30c9\u30e9\u30a4\u30e9\u30a4\u30f3"
            }
          }
        }"#;
        let table = PackBrushLocalizationTable::from_json_bytes(json).expect("parse pack lang");
        assert_eq!(table.len(), 3);

        // 5-locale exact match on raw key
        assert_eq!(
            table.resolve("a)_Eraser_Circle", "zh-Hans"),
            Some("圆形橡皮擦")
        );
        assert_eq!(
            table.resolve("a)_Eraser_Circle", "zh-Hant"),
            Some("圓形橡皮擦")
        );
        assert_eq!(
            table.resolve("a)_Eraser_Circle", "en"),
            Some("Circle Eraser")
        );
        assert_eq!(
            table.resolve("a)_Eraser_Circle", "ja"),
            Some("円形消しゴム")
        );
        assert_eq!(table.resolve("a)_Eraser_Circle", "ko"), Some("원형 지우개"));

        // Sanitized ID match (legacy installed .mrb on disk)
        assert_eq!(
            table.resolve("a__Eraser_Circle", "zh-Hans"),
            Some("圆形橡皮擦")
        );
        assert_eq!(
            table.resolve("a__Eraser_Circle", "en"),
            Some("Circle Eraser")
        );
        assert_eq!(
            table.resolve("c__Pencil_1_Sketch__mypaint_", "zh-Hans"),
            Some("素描铅笔 1")
        );
        // Fallback chain: zh-Hant -> zh-Hans, ja/ko -> en
        assert_eq!(
            table.resolve("c__Pencil_1_Sketch__mypaint_", "zh-Hant"),
            Some("素描铅笔 1")
        );
        assert_eq!(
            table.resolve("c__Pencil_1_Sketch__mypaint_", "ja"),
            Some("Sketch Pencil 1")
        );
        assert_eq!(
            table.resolve("c__Pencil_1_Sketch__mypaint_", "ko"),
            Some("Sketch Pencil 1")
        );

        // Cleaned key match (new kpp/myb import where preset.name is cleaned)
        assert_eq!(
            table.resolve("Watercolor Basic Lines-Dry", "ja"),
            Some("水彩ドライライン")
        );
        assert_eq!(
            table.resolve("Watercolor Basic Lines-Dry", "zh-Hans"),
            Some("水彩干线")
        );
        assert_eq!(table.resolve("Eraser Circle", "ko"), Some("원형 지우개"));

        // Integration with BrushLibrary::display_name_for + live locale switching
        let temp_dir =
            std::env::temp_dir().join(format!("misarin_pack_loc_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        let mut lib = BrushLibrary::load(
            Path::new("/nonexistent_builtin_brushes"),
            Path::new("/nonexistent_builtin_shapes"),
            Some(&temp_dir),
        )
        .expect("load fallback brush lib");
        lib.set_pack_localizations("classic-collection-brushes", table);

        // Legacy preset on disk with sanitized raw name/id
        let legacy_preset = BrushPreset {
            id: "a__Eraser_Circle".to_string(),
            name: "a__Eraser_Circle".to_string(),
            pack_id: Some("classic-collection-brushes".to_string()),
            ..BrushPreset::default()
        };
        assert_eq!(
            lib.display_name_for(&legacy_preset, "zh-Hans"),
            "圆形橡皮擦"
        );
        assert_eq!(
            lib.display_name_for(&legacy_preset, "zh-Hant"),
            "圓形橡皮擦"
        );
        assert_eq!(lib.display_name_for(&legacy_preset, "en"), "Circle Eraser");
        assert_eq!(lib.display_name_for(&legacy_preset, "ja"), "円形消しゴム");
        assert_eq!(lib.display_name_for(&legacy_preset, "ko"), "원형 지우개");
        assert!(lib.is_name_localized(&legacy_preset, "en"));

        // Pack preset missing from table -> automatically cleaned instead of raw Krita ID
        let unlisted_pack_preset = BrushPreset {
            id: "m__RGBA_01_Thick-dry".to_string(),
            name: "m)_RGBA_01_Thick-dry".to_string(),
            pack_id: Some("classic-collection-brushes".to_string()),
            ..BrushPreset::default()
        };
        assert_eq!(
            lib.display_name_for(&unlisted_pack_preset, "en"),
            "RGBA 01 Thick-dry"
        );

        // Standalone raw Krita/MyPaint brush (no pack_id) -> cleaned
        let standalone_raw = BrushPreset {
            id: "c__Pencil_1_Sketch__mypaint_".to_string(),
            name: "c)_Pencil_1_Sketch_(mypaint)".to_string(),
            pack_id: None,
            ..BrushPreset::default()
        };
        assert_eq!(
            lib.display_name_for(&standalone_raw, "en"),
            "Pencil 1 Sketch"
        );

        // Builtin preset whose name was previously saved as localized default name still switches language
        let mut builtin_saved_zh = BrushPreset {
            id: "pencil".to_string(),
            name: "铅笔".to_string(),
            ..BrushPreset::default()
        };
        lib.sources.insert(
            "pencil".to_string(),
            BrushSource::BuiltIn(PathBuf::from("pencil.mrb")),
        );
        assert_eq!(lib.display_name_for(&builtin_saved_zh, "en"), "Pencil");
        assert_eq!(lib.display_name_for(&builtin_saved_zh, "ja"), "鉛筆");
        assert_eq!(lib.display_name_for(&builtin_saved_zh, "ko"), "연필");
        // User-renamed builtin preset keeps custom name
        builtin_saved_zh.name = "My Favorite Pencil".to_string();
        assert_eq!(
            lib.display_name_for(&builtin_saved_zh, "zh-Hans"),
            "My Favorite Pencil"
        );

        lib.clear_pack_localizations();
        assert_eq!(
            lib.display_name_for(&legacy_preset, "zh-Hans"),
            "Eraser Circle"
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
