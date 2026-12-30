use misa_rin_engine::brush_math::{
    CubicCurve, CurveCombineMode, DynamicsCurveOption, DynamicsSensorId, SensorCurveConfig,
    StrokeSampleInfo,
};
use serde::{Deserialize, Serialize};

use crate::rin::CanvasLayerBlendMode;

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
}
