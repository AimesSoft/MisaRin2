//! `.mrb` 笔刷包（`MRB-TEXT 1` / ZIP）、23 项 `BrushPreset` 属性、自定义笔尖栅格化与 `.abr` 转换器。
//!
//! 对照原 Dart `lib/brushes/{brush_preset.dart, brush_package.dart, brush_library.dart,
//! brush_shape_library.dart, brush_shape_raster.dart, abr_brush_converter.dart}` 1:1 实现。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use image::ImageEncoder;
use serde::{Deserialize, Serialize};
use misa_rin_engine::krita_brush::{
    KisCubicCurve, KritaCurveMode, KritaCurveOption, KritaPaintInfo, KritaSensorConfig,
    KritaSensorId,
};
use serde_json::Value;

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
}

impl BrushShapeFileType {
    pub fn from_str_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "svg" => Some(Self::Svg),
            "png" => Some(Self::Png),
            _ => None,
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".svg") {
            Some(Self::Svg)
        } else if lower.ends_with(".png") {
            Some(Self::Png)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
        }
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
    // ---- Krita Pixel Brush (`KisBrushOp`) 1:1 parity fields ----
    /// Aspect ratio (`KisMaskGenerator::ratio`, `0.01..=1.0`, default `1.0`).
    pub ratio: f64,
    /// Horizontal fade / hardness (`KisCircleMaskGenerator::hfade`, `0.0..=1.0`).
    pub hfade: f64,
    /// Vertical fade / hardness (`KisCircleMaskGenerator::vfade`, `0.0..=1.0`).
    pub vfade: f64,
    /// Circle mask spikes (`2..=20`, default `2` = smooth circle/ellipse).
    pub spikes: u32,
    /// Dab pixel density (`0.0..=1.0`, default `1.0`).
    pub density: f64,
    /// Dab pixel alpha randomness (`0.0..=1.0`, default `0.0`).
    pub randomness: f64,
    /// Krita Auto Spacing toggle (`useAutoSpacing`, `calcAutoSpacing(v, c)`).
    pub use_auto_spacing: bool,
    /// Krita Auto Spacing coefficient (`autoSpacingCoeff`, default `0.8`).
    pub auto_spacing_coeff: f64,
    /// Krita Isotropic Spacing toggle (`isotropicSpacing`, default `false`).
    pub isotropic_spacing: bool,
    /// Krita Painting Mode (`0 = Wash`, `1 = BuildUp`, default `0`).
    pub paint_mode: u32,
    /// Krita Creamy vs Hard `KoCompositeOpAlphaDarken` (`true` = Creamy default).
    pub creamy_alpha_darken: bool,
    /// Base brush opacity (`0.0..=1.0`, default `1.0`, independent from `flow`).
    pub opacity: f64,
    /// Per-brush Size sensor option (`KisSizeOption`).
    pub size_dynamics_enabled: bool,
    pub size_curve: String,
    pub size_sensor: String,
    /// Per-brush Opacity sensor option (`KisOpacityOption`).
    pub opacity_dynamics_enabled: bool,
    pub opacity_curve: String,
    pub opacity_sensor: String,
    /// Per-brush Flow sensor option (`KisFlowOption`).
    pub flow_dynamics_enabled: bool,
    pub flow_curve: String,
    pub flow_sensor: String,
    /// Per-brush Softness sensor option (`KisSoftnessOption`, range `[0.1, 1.0]`).
    pub softness_dynamics_enabled: bool,
    pub softness_curve: String,
    pub softness_sensor: String,
    /// Per-brush Rotation sensor option (`KisRotationOption`).
    pub rotation_dynamics_enabled: bool,
    pub rotation_curve: String,
    pub rotation_sensor: String,
    /// Per-brush Aspect Ratio sensor option (`KisRatioOption`).
    pub ratio_dynamics_enabled: bool,
    pub ratio_curve: String,
    pub ratio_sensor: String,
    /// Multi-sensor combine mode (`0=Multiply, 1=Add, 2=Max, 3=Min, 4=Difference`).
    pub curve_combine_mode: u32,
}

/// Compiled Krita 6-channel brush dynamics (zero per-dab string parsing).
#[derive(Debug, Clone)]
pub struct KritaBrushDynamics {
    pub size: KritaCurveOption,
    pub opacity: KritaCurveOption,
    pub flow: KritaCurveOption,
    pub softness: KritaCurveOption,
    pub rotation: KritaCurveOption,
    pub ratio: KritaCurveOption,
}

impl KritaBrushDynamics {
    #[inline]
    pub fn eval_size(&self, info: &KritaPaintInfo) -> f64 {
        self.size.compute_size_like_value(info, 0.0, 1.0, true)
    }

    #[inline]
    pub fn eval_opacity(&self, info: &KritaPaintInfo, base_opacity: f64) -> f64 {
        if !self.opacity.enabled {
            return base_opacity.clamp(0.0, 1.0);
        }
        (base_opacity * self.opacity.compute_size_like_value(info, 0.0, 1.0, false)).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn eval_flow(&self, info: &KritaPaintInfo, base_flow: f64) -> f64 {
        if !self.flow.enabled {
            return base_flow.clamp(0.0, 1.0);
        }
        (base_flow * self.flow.compute_size_like_value(info, 0.0, 1.0, false)).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn eval_softness(&self, info: &KritaPaintInfo) -> f64 {
        self.softness.compute_size_like_value(info, 0.1, 1.0, true)
    }

    #[inline]
    pub fn eval_rotation_rad(&self, info: &KritaPaintInfo) -> f64 {
        self.rotation.compute_rotation_rad(info)
    }

    #[inline]
    pub fn eval_ratio(&self, info: &KritaPaintInfo, base_ratio: f64) -> f64 {
        if !self.ratio.enabled {
            return base_ratio.clamp(0.01, 1.0);
        }
        (base_ratio * self.ratio.compute_size_like_value(info, 0.01, 1.0, false)).clamp(0.01, 1.0)
    }
}

fn build_krita_option(
    enabled: bool,
    strength_value: f64,
    curve_str: &str,
    sensor_list: &str,
    combine_mode: u32,
) -> KritaCurveOption {
    if !enabled {
        return KritaCurveOption::disabled(strength_value);
    }
    let curve = KisCubicCurve::parse_krita_str(curve_str);
    let mut sensors = Vec::new();
    for part in sensor_list.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some(id) = KritaSensorId::from_str_id(p) {
            sensors.push(KritaSensorConfig {
                sensor: id,
                enabled: true,
                curve: curve.clone(),
                param: 0.0,
            });
        }
    }
    if sensors.is_empty() {
        sensors.push(KritaSensorConfig::pressure(curve));
    }
    KritaCurveOption {
        enabled: true,
        use_curve: true,
        strength_value: strength_value.clamp(0.0, 1.0),
        curve_mode: KritaCurveMode::from_u32(combine_mode),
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
        }
    }

    /// Compile this preset's Krita 6-channel dynamic sensor options into cached 256-sample LUTs.
    pub fn build_krita_dynamics(&self) -> KritaBrushDynamics {
        let s = self.sanitized();
        KritaBrushDynamics {
            size: build_krita_option(
                s.size_dynamics_enabled,
                1.0,
                &s.size_curve,
                &s.size_sensor,
                s.curve_combine_mode,
            ),
            opacity: build_krita_option(
                s.opacity_dynamics_enabled,
                s.opacity,
                &s.opacity_curve,
                &s.opacity_sensor,
                s.curve_combine_mode,
            ),
            flow: build_krita_option(
                s.flow_dynamics_enabled,
                s.flow,
                &s.flow_curve,
                &s.flow_sensor,
                s.curve_combine_mode,
            ),
            softness: build_krita_option(
                s.softness_dynamics_enabled,
                1.0,
                &s.softness_curve,
                &s.softness_sensor,
                s.curve_combine_mode,
            ),
            rotation: build_krita_option(
                s.rotation_dynamics_enabled,
                1.0,
                &s.rotation_curve,
                &s.rotation_sensor,
                s.curve_combine_mode,
            ),
            ratio: build_krita_option(
                s.ratio_dynamics_enabled,
                s.ratio,
                &s.ratio_curve,
                &s.ratio_sensor,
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
            hfade: json.get("hfade").and_then(Value::as_f64).unwrap_or(hardness),
            vfade: json.get("vfade").and_then(Value::as_f64).unwrap_or(hardness),
            spikes: json.get("spikes").and_then(Value::as_u64).unwrap_or(2) as u32,
            density: json.get("density").and_then(Value::as_f64).unwrap_or(1.0),
            randomness: json.get("randomness").and_then(Value::as_f64).unwrap_or(0.0),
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
        map
    }

    pub fn is_same_as(&self, other: &Self) -> bool {
        let a = self.sanitized();
        let b = other.sanitized();
        a.name == b.name
            && a.resolved_shape_id() == b.resolved_shape_id()
            && a.spacing == b.spacing
            && a.hardness == b.hardness
            && a.flow == b.flow
            && a.scatter == b.scatter
            && a.random_rotation == b.random_rotation
            && a.smooth_rotation == b.smooth_rotation
            && a.rotation_jitter == b.rotation_jitter
            && a.antialias_level == b.antialias_level
            && a.hollow_enabled == b.hollow_enabled
            && a.hollow_ratio == b.hollow_ratio
            && a.hollow_erase_occluded_parts == b.hollow_erase_occluded_parts
            && a.auto_sharp_taper == b.auto_sharp_taper
            && a.snap_to_pixel == b.snap_to_pixel
            && a.screentone_enabled == b.screentone_enabled
            && a.screentone_spacing == b.screentone_spacing
            && a.screentone_dot_size == b.screentone_dot_size
            && a.screentone_rotation == b.screentone_rotation
            && a.screentone_softness == b.screentone_softness
            && a.screentone_shape == b.screentone_shape
            && a.ratio == b.ratio
            && a.hfade == b.hfade
            && a.vfade == b.vfade
            && a.spikes == b.spikes
            && a.density == b.density
            && a.randomness == b.randomness
            && a.use_auto_spacing == b.use_auto_spacing
            && a.auto_spacing_coeff == b.auto_spacing_coeff
            && a.isotropic_spacing == b.isotropic_spacing
            && a.paint_mode == b.paint_mode
            && a.creamy_alpha_darken == b.creamy_alpha_darken
            && a.opacity == b.opacity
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
            && a.author == b.author
            && a.version == b.version
    }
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

fn canonical_ui_locale(locale_tag: &str) -> &'static str {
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
        if as_text {
            encode_text_package(
                preset,
                shape_bytes,
                shape_file_name,
                shape_type,
                localizations,
                localization_file_name,
            )
        } else {
            encode_zip_package(
                preset,
                shape_bytes,
                shape_file_name,
                shape_type,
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

    fn read_bytes(&mut self, len: usize) -> Option<Vec<u8>> {
        let end = self.offset.checked_add(len)?;
        if end > self.bytes.len() {
            return None;
        }
        let out = self.bytes[self.offset..end].to_vec();
        self.offset = end;
        Some(out)
    }

    fn read_bytes_normalized(&mut self, len: usize) -> Option<Vec<u8>> {
        if self.is_done() && len > 0 {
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

fn decode_text_package(bytes: &[u8], normalize_crlf: bool) -> Result<BrushPackageData> {
    let mut cursor = TextCursor::new(bytes, skip_utf8_bom(bytes));
    let magic_line = cursor
        .read_line()
        .ok_or_else(|| FormatError::InvalidData("MRB-TEXT 缺少头部魔数".into()))?;
    if magic_line.trim() != MRB_TEXT_MAGIC {
        return Err(FormatError::InvalidData("MRB-TEXT 魔数不匹配".into()));
    }

    let mut config_bytes: Option<Vec<u8>> = None;
    let mut localization_bytes: Option<Vec<u8>> = None;
    let mut localization_file_name: Option<String> = None;
    let mut shape_bytes: Option<Vec<u8>> = None;
    let mut shape_file_name: Option<String> = None;
    let mut shape_type: Option<BrushShapeFileType> = None;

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
            cursor.read_bytes_normalized(len)
        } else {
            cursor.read_bytes(len)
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
        } else if lower.ends_with(".svg") {
            shape_bytes = Some(section_bytes);
            shape_file_name = Some(file_name);
            shape_type = Some(BrushShapeFileType::Svg);
        } else if lower.ends_with(".png.base64") {
            let cleaned: String = String::from_utf8_lossy(&section_bytes)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(&cleaned)
                .map_err(|e| FormatError::InvalidData(format!("PNG base64 解码失败: {e}")))?;
            shape_bytes = Some(decoded);
            shape_file_name = Some(file_name[..file_name.len() - ".base64".len()].to_string());
            shape_type = Some(BrushShapeFileType::Png);
        } else if lower.ends_with(".png") {
            let cleaned: String = String::from_utf8_lossy(&section_bytes)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(&cleaned)
                .map_err(|e| FormatError::InvalidData(format!("PNG base64 解码失败: {e}")))?;
            shape_bytes = Some(decoded);
            shape_file_name = Some(file_name);
            shape_type = Some(BrushShapeFileType::Png);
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
    let shape_type_raw = config.get("shapeType").and_then(Value::as_str);

    let resolved_shape_type = shape_type
        .or_else(|| shape_type_raw.and_then(BrushShapeFileType::from_str_loose))
        .or_else(|| {
            config_shape_file
                .as_deref()
                .and_then(BrushShapeFileType::from_path)
        });
    let resolved_shape_file = shape_file_name.or(config_shape_file);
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
        localization_file_name: loc_file_name,
        localizations,
    })
}

fn encode_text_package(
    preset: &BrushPreset,
    shape_bytes: Option<&[u8]>,
    shape_file_name: Option<&str>,
    shape_type: Option<BrushShapeFileType>,
    localizations: Option<&BrushLocalizationTable>,
    localization_file_name: Option<&str>,
) -> Result<Vec<u8>> {
    let mut config = preset.to_json_map();
    config.insert("formatVersion".into(), Value::from(1));

    let resolved_shape_type = shape_type.or_else(|| {
        shape_file_name.and_then(BrushShapeFileType::from_path)
    });
    if let Some(name) = shape_file_name {
        config.insert("shapeFile".into(), Value::String(name.to_string()));
    }
    if let Some(st) = resolved_shape_type {
        config.insert("shapeType".into(), Value::String(st.as_str().to_string()));
    }

    let mut resolved_loc_file = localization_file_name.map(ToString::to_string);
    if let Some(table) = localizations {
        if !table.entries.is_empty() {
            let loc_name = resolved_loc_file
                .get_or_insert_with(|| DEFAULT_LOCALIZATION_FILE_NAME.to_string());
            config.insert(LOCALIZATION_FILE_KEY.into(), Value::String(loc_name.clone()));
        }
    }

    let json_text = serde_json::to_string_pretty(&Value::Object(config))?;
    let mut sections: Vec<(String, Vec<u8>)> = vec![(
        BRUSH_CONFIG_FILE_NAME.to_string(),
        json_text.into_bytes(),
    )];

    if let (Some(table), Some(loc_file)) = (localizations, resolved_loc_file) {
        if !table.entries.is_empty() {
            sections.push((loc_file, table.encode().into_bytes()));
        }
    }

    if let Some(bytes) = shape_bytes {
        let mut st = resolved_shape_type;
        let mut fname = shape_file_name.map(ToString::to_string);
        if st.is_none() {
            if let Some(ref n) = fname {
                st = BrushShapeFileType::from_path(n);
            }
        }
        if st.is_none() && fname.is_none() {
            st = Some(BrushShapeFileType::Svg);
            fname = Some("shape.svg".to_string());
        } else if fname.is_none() {
            fname = Some(match st {
                Some(BrushShapeFileType::Png) => "shape.png".to_string(),
                _ => "shape.svg".to_string(),
            });
        }
        if let Some(file_name) = fname {
            let payload = if st == Some(BrushShapeFileType::Png) {
                base64::engine::general_purpose::STANDARD
                    .encode(bytes)
                    .into_bytes()
            } else {
                bytes.to_vec()
            };
            sections.push((file_name, payload));
        }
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

fn encode_zip_package(
    preset: &BrushPreset,
    shape_bytes: Option<&[u8]>,
    shape_file_name: Option<&str>,
    shape_type: Option<BrushShapeFileType>,
    localizations: Option<&BrushLocalizationTable>,
    localization_file_name: Option<&str>,
) -> Result<Vec<u8>> {
    let mut config = preset.to_json_map();
    config.insert("formatVersion".into(), Value::from(1));
    if let Some(name) = shape_file_name {
        config.insert("shapeFile".into(), Value::String(name.to_string()));
    }
    if let Some(st) = shape_type {
        config.insert("shapeType".into(), Value::String(st.as_str().to_string()));
    }
    let mut resolved_loc_file = localization_file_name.map(ToString::to_string);
    if let Some(table) = localizations {
        if !table.entries.is_empty() {
            let loc_name = resolved_loc_file
                .get_or_insert_with(|| DEFAULT_LOCALIZATION_FILE_NAME.to_string());
            config.insert(LOCALIZATION_FILE_KEY.into(), Value::String(loc_name.clone()));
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

        if let (Some(bytes), Some(name)) = (shape_bytes, shape_file_name) {
            zip.start_file(name, opts)
                .map_err(|e| FormatError::InvalidData(format!("ZIP 写入笔尖失败: {e}")))?;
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

/// 栅格化 SVG 或 PNG 字节为 `BrushShapeRaster`（默认 SVG 尺寸 128×128，与 Dart 一致）。
pub fn rasterize_brush_shape(
    id: impl Into<String>,
    bytes: &[u8],
    file_type: BrushShapeFileType,
    size: Option<u32>,
) -> Result<BrushShapeRaster> {
    let id = id.into();
    let (width, height, alpha) = match file_type {
        BrushShapeFileType::Png => {
            let img = image::load_from_memory(bytes)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 PNG 解码失败: {e}")))?;
            let rgba = if let Some(target) = size.filter(|&s| s > 0) {
                img.resize_exact(target, target, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            } else {
                img.to_rgba8()
            };
            let (w, h) = rgba.dimensions();
            let raw = rgba.into_raw();
            let alpha: Vec<u8> = raw.chunks_exact(4).map(|px| px[3]).collect();
            (w, h, alpha)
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
                let scale = (raster_size as f32 / src.width())
                    .min(raster_size as f32 / src.height());
                let dx = (raster_size as f32 - src.width() * scale) * 0.5;
                let dy = (raster_size as f32 - src.height() * scale) * 0.5;
                resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy)
            } else {
                resvg::tiny_skia::Transform::identity()
            };
            resvg::render(&tree, transform, &mut pixmap.as_mut());
            let alpha: Vec<u8> = pixmap.data().chunks_exact(4).map(|px| px[3]).collect();
            (raster_size, raster_size, alpha)
        }
    };

    let soft_alpha = blur_alpha_3x3(&alpha, width as usize, height as usize);
    Ok(BrushShapeRaster {
        id,
        width,
        height,
        alpha,
        soft_alpha,
    })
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
            out[y * width + x] = ((sum as f64 / count.max(1) as f64).round()).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// 笔尖资源库（加载 `assets/brush_shapes/*.svg` 与用户自定义 `.svg`/`.png`）。
#[derive(Debug, Default)]
pub struct BrushShapeLibrary {
    shapes: Vec<BrushShapeDefinition>,
    embedded_bytes: HashMap<String, Vec<u8>>,
    raster_cache: HashMap<String, BrushShapeRaster>,
    shape_directory: Option<PathBuf>,
}

impl BrushShapeLibrary {
    /// 从指定内置笔尖目录（如 `assets/brush_shapes`）与可选用户笔尖目录加载。
    pub fn load(
        builtin_shapes_dir: Option<&Path>,
        user_shapes_dir: Option<&Path>,
    ) -> Result<Self> {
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
                ("circle", include_bytes!("../../../assets/brush_shapes/circle.svg")),
                ("square", include_bytes!("../../../assets/brush_shapes/square.svg")),
                ("star", include_bytes!("../../../assets/brush_shapes/star.svg")),
                ("triangle", include_bytes!("../../../assets/brush_shapes/triangle.svg")),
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
                lib.embedded_bytes.insert(id.to_string(), bytes.to_vec());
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
        self.embedded_bytes.insert(final_id.clone(), bytes);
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
            return Ok(embedded.clone());
        }
        let shape = self
            .resolve(id)
            .ok_or_else(|| FormatError::NotFound(format!("未找到笔尖: {id}")))?;
        if let Some(ref path) = shape.file_path {
            return Ok(fs::read(path)?);
        }
        Err(FormatError::NotFound(format!("笔尖缺少数据来源: {id}")))
    }

    /// 栅格化并缓存指定笔尖遮罩。
    pub fn load_raster(&mut self, id: &str, size: Option<u32>) -> Result<&BrushShapeRaster> {
        if !self.raster_cache.contains_key(id) {
            let shape = self
                .resolve(id)
                .ok_or_else(|| FormatError::NotFound(format!("未找到笔尖: {id}")))?;
            let file_type = shape.file_type;
            let bytes = self.load_shape_bytes(id)?;
            let raster = rasterize_brush_shape(id, &bytes, file_type, size)?;
            self.raster_cache.insert(id.to_string(), raster);
        }
        self.raster_cache
            .get(id)
            .ok_or_else(|| FormatError::NotFound(format!("笔尖栅格缓存缺失: {id}")))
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
                ("pencil.mrb", include_bytes!("../../../assets/brushes/pencil.mrb")),
                ("cel.mrb", include_bytes!("../../../assets/brushes/cel.mrb")),
                ("pen.mrb", include_bytes!("../../../assets/brushes/pen.mrb")),
                ("sumi_e.mrb", include_bytes!("../../../assets/brushes/sumi_e.mrb")),
                ("chalk.mrb", include_bytes!("../../../assets/brushes/chalk.mrb")),
                ("screentone.mrb", include_bytes!("../../../assets/brushes/screentone.mrb")),
                ("pixel.mrb", include_bytes!("../../../assets/brushes/pixel.mrb")),
                ("triangle.mrb", include_bytes!("../../../assets/brushes/triangle.mrb")),
                ("square.mrb", include_bytes!("../../../assets/brushes/square.mrb")),
                ("star.mrb", include_bytes!("../../../assets/brushes/star.mrb")),
                ("foam.mrb", include_bytes!("../../../assets/brushes/foam.mrb")),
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
            for path in user_files {
                let bytes = match fs::read(&path) {
                    Ok(b) => b,
                    Err(_) => continue,
                };
                let Ok(pkg) = BrushPackageCodec::decode(&bytes) else {
                    continue;
                };
                let mut preset = pkg.preset.sanitized();
                let used_ids: HashSet<String> = base_presets.keys().cloned().collect();
                let used_names: HashSet<String> =
                    presets.iter().map(|p| p.name.clone()).collect();
                preset.id = unique_id(&preset.id, &used_ids);
                preset.name = unique_name(&preset.name, &used_names);
                ensure_shape_for_package(&mut shape_library, &mut preset, &pkg)?;
                if let Some(table) = pkg.localizations {
                    localizations.insert(preset.id.clone(), table);
                }
                base_presets.insert(preset.id.clone(), preset.clone());
                sources.insert(preset.id.clone(), BrushSource::UserFile(path));
                presets.push(preset);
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
            return Err(FormatError::InvalidData("brush_library.json 根节点必须为对象".into()));
        };
        if let Some(overrides_obj) = obj.get("overrides").and_then(Value::as_object) {
            for (id, val) in overrides_obj {
                let Some(map) = val.as_object() else {
                    continue;
                };
                let mut preset = BrushPreset::from_json_value(map);
                preset.id = id.clone();
                // Auto-heal stale shape IDs (e.g. legacy "circle_2" from an older WASM cache)
                // when the referenced shape no longer exists in the shape library.
                if let Some(ref sid) = preset.shape_id {
                    if self.shape_library.resolve(sid).is_none() {
                        preset.shape_id = self
                            .base_presets
                            .get(id)
                            .and_then(|b| b.shape_id.clone())
                            .or_else(|| Some(preset.shape.as_id().to_string()));
                    }
                }
                if let Some(idx) = self.presets.iter().position(|p| p.id == *id) {
                    self.presets[idx] = preset.clone();
                    if self.base_presets.get(id).is_some_and(|b| b.is_same_as(&preset)) {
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

    pub fn is_name_localized(&self, preset: &BrushPreset, locale_tag: &str) -> bool {
        if self.is_built_in(&preset.id)
            && preset.name == preset.id
            && builtin_brush_display_name(&preset.id, locale_tag).is_some()
        {
            return true;
        }
        if let Some(table) = self.localizations.get(&preset.id) {
            return table.resolve(&preset.name, locale_tag).is_some();
        }
        false
    }

    pub fn display_name_for(&self, preset: &BrushPreset, locale_tag: &str) -> String {
        if self.is_built_in(&preset.id) && preset.name == preset.id {
            if let Some(name) = builtin_brush_display_name(&preset.id, locale_tag) {
                return name.to_string();
            }
        }
        if let Some(table) = self.localizations.get(&preset.id) {
            if let Some(resolved) = table.resolve(&preset.name, locale_tag) {
                return resolved.to_string();
            }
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
            let encoded = BrushPackageCodec::encode(
                &preset,
                pkg.shape_bytes.as_deref(),
                pkg.shape_file_name.as_deref(),
                pkg.shape_type,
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
        let mut used_names: HashSet<String> =
            self.presets.iter().map(|p| p.name.clone()).collect();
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
                    self.overrides.insert(sanitized.id.clone(), sanitized.clone());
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
        let encoded = BrushPackageCodec::encode(
            &sanitized,
            shape_bytes.as_deref(),
            shape_file_name.as_deref(),
            shape_type,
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
        let localizations = self.localizations.get(id);
        BrushPackageCodec::encode(
            preset,
            shape_bytes.as_deref(),
            shape_file_name.as_deref(),
            shape_type,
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
    let (Some(bytes), Some(file_type)) = (pkg.shape_bytes.as_deref(), pkg.shape_type) else {
        return Ok(());
    };
    if let Some(existing_bytes) = shape_library.load_shape_bytes(&shape_id).ok() {
        if !existing_bytes.is_empty() && shape_bytes_equal(&existing_bytes, bytes, file_type) {
            return Ok(());
        }
    }
    let imported_id = shape_library.import_shape_bytes(&shape_id, bytes, file_type)?;
    if imported_id != shape_id {
        preset.shape_id = Some(imported_id);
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
    let abr_data = crate::abr::abr_decode(
        abr_bytes.to_vec(),
        file_name.map(ToString::to_string),
    )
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
    if file_type == BrushShapeFileType::Svg {
        let na = normalize_line_endings(a);
        let nb = normalize_line_endings(b);
        na.trim_ascii() == nb.trim_ascii()
    } else {
        a == b
    }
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

fn sanitize_file_id(raw: &str, fallback: &str) -> String {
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

fn unique_id(base: &str, used: &HashSet<String>) -> String {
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

fn unique_name(base: &str, used: &HashSet<String>) -> String {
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
