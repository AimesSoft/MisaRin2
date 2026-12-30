use std::collections::VecDeque;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::{
    CubicCurve, SPEED_MAX_ALLOWED, SPEED_MIN_TRACKING_DIST, SPEED_VALUE_SMOOTHING,
};

// ============================================================================
// 5. Dynamic Input Sensors, Curve Combination & Velocity Smoother
// ============================================================================

/// Input sensor channels that can modulate brush parameters along a stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DynamicsSensorId {
    Pressure = 0,
    Speed = 1,
    TiltElevation = 2,
    TiltDirection = 3,
    DrawingAngle = 4,
    Rotation = 5,
    Distance = 6,
    Fade = 7,
    FuzzyDab = 8,
    FuzzyStroke = 9,
}

impl DynamicsSensorId {
    pub fn from_str_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pressure" => Some(Self::Pressure),
            "speed" => Some(Self::Speed),
            "tiltelevation" | "tilt_elevation" => Some(Self::TiltElevation),
            "tiltdirection" | "tilt_direction" => Some(Self::TiltDirection),
            "drawingangle" | "drawing_angle" => Some(Self::DrawingAngle),
            "rotation" | "barrelrotation" | "barrel_rotation" => Some(Self::Rotation),
            "distance" => Some(Self::Distance),
            "fade" => Some(Self::Fade),
            "fuzzy" | "fuzzydab" | "fuzzy_dab" => Some(Self::FuzzyDab),
            "fuzzystroke" | "fuzzy_stroke" => Some(Self::FuzzyStroke),
            _ => None,
        }
    }

    pub fn as_str_id(self) -> &'static str {
        match self {
            Self::Pressure => "pressure",
            Self::Speed => "speed",
            Self::TiltElevation => "tiltElevation",
            Self::TiltDirection => "tiltDirection",
            Self::DrawingAngle => "drawingAngle",
            Self::Rotation => "rotation",
            Self::Distance => "distance",
            Self::Fade => "fade",
            Self::FuzzyDab => "fuzzyDab",
            Self::FuzzyStroke => "fuzzyStroke",
        }
    }

    #[inline]
    pub fn is_additive(self) -> bool {
        matches!(self, Self::Rotation | Self::TiltDirection)
    }

    #[inline]
    pub fn is_absolute_rotation(self) -> bool {
        matches!(self, Self::DrawingAngle)
    }
}

impl std::str::FromStr for DynamicsSensorId {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_str_id(s).ok_or(())
    }
}

/// Combination operator when multiple scaling sensors drive the same dynamics channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveCombineMode {
    Multiply = 0,
    Add = 1,
    Max = 2,
    Min = 3,
    Difference = 4,
}

impl CurveCombineMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Add,
            2 => Self::Max,
            3 => Self::Min,
            4 => Self::Difference,
            _ => Self::Multiply,
        }
    }
}

/// Per-sensor configuration inside a `DynamicsCurveOption`.
#[derive(Clone, Debug, PartialEq)]
pub struct SensorCurveConfig {
    pub sensor: DynamicsSensorId,
    pub enabled: bool,
    pub curve: CubicCurve,
    /// Optional auxiliary parameter (Distance/Fade span in px or angular offset in deg).
    pub param: f64,
}

impl SensorCurveConfig {
    pub fn pressure(curve: CubicCurve) -> Self {
        Self {
            sensor: DynamicsSensorId::Pressure,
            enabled: true,
            curve,
            param: 0.0,
        }
    }
}

/// Multi-sensor dynamic curve option driving a single brush attribute (size, opacity, flow, etc.).
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicsCurveOption {
    pub enabled: bool,
    pub use_curve: bool,
    pub strength_value: f64,
    pub curve_mode: CurveCombineMode,
    pub sensors: Vec<SensorCurveConfig>,
}

impl DynamicsCurveOption {
    pub fn disabled(strength_value: f64) -> Self {
        Self {
            enabled: false,
            use_curve: false,
            strength_value: strength_value.clamp(0.0, 1.0),
            curve_mode: CurveCombineMode::Multiply,
            sensors: Vec::new(),
        }
    }

    pub fn pressure_curve(curve: CubicCurve) -> Self {
        Self {
            enabled: true,
            use_curve: true,
            strength_value: 1.0,
            curve_mode: CurveCombineMode::Multiply,
            sensors: vec![SensorCurveConfig::pressure(curve)],
        }
    }

    pub fn pressure_linear() -> Self {
        Self::pressure_curve(CubicCurve::identity())
    }
}

/// Per-dab stylus, motion, and viewport sample passed into dynamics evaluation.
#[derive(Clone, Copy, Debug, Default)]
pub struct StrokeSampleInfo {
    /// Calibrated stylus pressure in `[0.0, 1.0]`.
    pub pressure: f64,
    /// Smoothed normalized drawing speed in `[0.0, 1.0]`.
    pub drawing_speed: f64,
    /// Stylus X tilt in degrees (`[-60.0, 60.0]`).
    pub x_tilt_deg: f64,
    /// Stylus Y tilt in degrees (`[-60.0, 60.0]`).
    pub y_tilt_deg: f64,
    /// Stroke tangent angle in radians (`[-PI, PI]`).
    pub drawing_angle_rad: f64,
    /// Stylus barrel rotation in degrees (`[-180.0, 180.0]`).
    pub barrel_rotation_deg: f64,
    /// Cumulative stroke arc length in pixels.
    pub stroke_distance_px: f64,
    /// Zero-based dab index within the current stroke.
    pub dab_index: u32,
    /// Deterministic per-dab random value in `[0.0, 1.0]`.
    pub fuzzy_dab: f64,
    /// Deterministic per-stroke random value in `[0.0, 1.0]`.
    pub fuzzy_stroke: f64,
    /// Canvas viewport rotation in degrees.
    pub canvas_rotation_deg: f64,
    pub canvas_mirrored_h: bool,
    pub canvas_mirrored_v: bool,
    pub is_hovering: bool,
}

/// Convert stylus `(x_tilt_deg, y_tilt_deg)` into normalized elevation `[0.0, 1.0]`
/// (`1.0` = vertical stylus perpendicular to tablet, `0.0` = tilted flat).
#[inline]
pub fn compute_tilt_elevation(x_tilt_deg: f64, y_tilt_deg: f64, max_x: f64, max_y: f64) -> f64 {
    let xt = (x_tilt_deg / max_x.max(1e-6)).clamp(-1.0, 1.0);
    let yt = (y_tilt_deg / max_y.max(1e-6)).clamp(-1.0, 1.0);
    // Normalize square-domain tilt coordinates onto the unit disk.
    let norm_scale = if xt.abs() > yt.abs() {
        (1.0 + yt * yt).sqrt()
    } else {
        (1.0 + xt * xt).sqrt()
    };
    let radial = (xt.hypot(yt) / norm_scale).clamp(0.0, 1.0);
    let elevation_rad = radial.acos(); // [0, PI/2]
    (elevation_rad / FRAC_PI_2).clamp(0.0, 1.0)
}

/// Convert stylus `(x_tilt_deg, y_tilt_deg)` into normalized azimuth `[0.0, 1.0]`.
#[inline]
pub fn compute_tilt_direction(x_tilt_deg: f64, y_tilt_deg: f64, offset_deg: f64) -> f64 {
    let mut theta = if x_tilt_deg.abs() < 1e-6 && y_tilt_deg.abs() < 1e-6 {
        -FRAC_PI_2
    } else {
        (-x_tilt_deg).atan2(y_tilt_deg)
    };
    theta += offset_deg.to_radians();
    theta = ((theta + PI).rem_euclid(TAU)) - PI;
    (theta / TAU + 0.5).clamp(0.0, 1.0)
}

#[inline]
fn wrap_unit(v: f64) -> f64 {
    let r = v.rem_euclid(1.0);
    if r >= 1.0 {
        0.0
    } else {
        r
    }
}

#[inline]
fn wrap_range(v: f64, min: f64, max: f64) -> f64 {
    let span = max - min;
    if span <= 0.0 {
        return min;
    }
    min + (v - min).rem_euclid(span)
}

/// Wrap any finite barrel rotation angle in degrees into `(-180.0, 180.0]`.
/// Non-finite inputs (`NaN`, `±inf`) return `0.0`.
#[inline]
pub fn normalize_barrel_rotation_deg(deg: f64) -> f64 {
    if !deg.is_finite() {
        return 0.0;
    }
    let mut wrapped = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if wrapped <= -180.0 {
        wrapped += 360.0;
    }
    if wrapped == 0.0 {
        0.0
    } else {
        wrapped
    }
}

#[inline]
fn eval_single_sensor(cfg: &SensorCurveConfig, info: &StrokeSampleInfo) -> f64 {
    let raw = match cfg.sensor {
        DynamicsSensorId::Pressure => info.pressure.clamp(0.0, 1.0),
        DynamicsSensorId::Speed => info.drawing_speed.clamp(0.0, 1.0),
        DynamicsSensorId::TiltElevation => {
            compute_tilt_elevation(info.x_tilt_deg, info.y_tilt_deg, 60.0, 60.0)
        }
        DynamicsSensorId::TiltDirection => {
            -1.0 + 2.0 * compute_tilt_direction(info.x_tilt_deg, info.y_tilt_deg, cfg.param)
        }
        DynamicsSensorId::Rotation => {
            (normalize_barrel_rotation_deg(info.barrel_rotation_deg) / 180.0).clamp(-1.0, 1.0)
        }
        DynamicsSensorId::DrawingAngle => {
            wrap_unit(0.5 + info.drawing_angle_rad / TAU + cfg.param / 360.0)
        }
        DynamicsSensorId::Distance => {
            let span = if cfg.param > 1.0 { cfg.param } else { 30.0 };
            (info.stroke_distance_px / span).clamp(0.0, 1.0)
        }
        DynamicsSensorId::Fade => {
            let span = if cfg.param > 1.0 { cfg.param } else { 1000.0 };
            (info.dab_index as f64 / span).clamp(0.0, 1.0)
        }
        DynamicsSensorId::FuzzyDab => info.fuzzy_dab.clamp(0.0, 1.0),
        DynamicsSensorId::FuzzyStroke => info.fuzzy_stroke.clamp(0.0, 1.0),
    };

    if cfg.curve.is_identity() {
        return raw;
    }
    let curve_in = if cfg.sensor.is_additive() {
        0.5 * (1.0 + raw)
    } else if cfg.sensor.is_absolute_rotation() {
        wrap_unit(raw + 0.5)
    } else {
        raw
    };
    let mapped = cfg.curve.eval_lut(curve_in);
    if cfg.sensor.is_additive() {
        -1.0 + 2.0 * mapped
    } else if cfg.sensor.is_absolute_rotation() {
        wrap_unit(mapped + 0.5)
    } else {
        mapped
    }
}

struct CombinedSensors {
    scaling: f64,
    has_scaling: bool,
    additive: f64,
    has_additive: bool,
    absolute_offset: f64,
    has_absolute_offset: bool,
}

fn combine_sensors(opt: &DynamicsCurveOption, info: &StrokeSampleInfo) -> CombinedSensors {
    let mut out = CombinedSensors {
        scaling: 1.0,
        has_scaling: false,
        additive: 0.0,
        has_additive: false,
        absolute_offset: 0.0,
        has_absolute_offset: false,
    };
    if !opt.use_curve {
        return out;
    }
    let mut s_min = f64::INFINITY;
    let mut s_max = f64::NEG_INFINITY;
    for cfg in &opt.sensors {
        if !cfg.enabled {
            continue;
        }
        let val = eval_single_sensor(cfg, info);
        if cfg.sensor.is_additive() {
            out.additive += val;
            out.has_additive = true;
        } else if cfg.sensor.is_absolute_rotation() {
            out.absolute_offset = val;
            out.has_absolute_offset = true;
        } else if !out.has_scaling {
            out.scaling = val;
            out.has_scaling = true;
            s_min = val;
            s_max = val;
        } else {
            s_min = s_min.min(val);
            s_max = s_max.max(val);
            out.scaling = match opt.curve_mode {
                CurveCombineMode::Multiply => out.scaling * val,
                CurveCombineMode::Add => out.scaling + val,
                CurveCombineMode::Max => out.scaling.max(val),
                CurveCombineMode::Min => out.scaling.min(val),
                CurveCombineMode::Difference => s_max - s_min,
            };
        }
    }
    out
}

impl DynamicsCurveOption {
    /// Evaluate a multiplicative scalar channel (size, opacity, flow, softness, ratio, spacing, scatter).
    pub fn compute_size_like_value(
        &self,
        info: &StrokeSampleInfo,
        min_val: f64,
        max_val: f64,
        use_strength_value: bool,
    ) -> f64 {
        if !self.enabled {
            return max_val;
        }
        let base = if use_strength_value {
            self.strength_value
        } else {
            1.0
        };
        let c = combine_sensors(self, info);
        let offset = if c.has_absolute_offset {
            c.absolute_offset
        } else {
            1.0
        };
        let scaling = if c.has_scaling { c.scaling } else { 1.0 };
        let additive = if c.has_additive {
            0.5 * (1.0 + c.additive)
        } else {
            1.0
        };
        (base * offset * scaling * additive).clamp(min_val, max_val)
    }

    /// Evaluate angular rotation in radians wrapped to `[0, 2*PI)`.
    pub fn compute_rotation_rad(&self, info: &StrokeSampleInfo) -> f64 {
        if !self.enabled {
            return info.canvas_rotation_deg.to_radians().rem_euclid(TAU);
        }
        let c = combine_sensors(self, info);
        let base_turn = -info.canvas_rotation_deg / 360.0;
        let flipped = info.canvas_mirrored_h != info.canvas_mirrored_v;
        let offset = if !c.has_absolute_offset {
            base_turn
        } else if flipped {
            0.5 - c.absolute_offset
        } else {
            c.absolute_offset
        };
        let scaling = if c.has_scaling && !info.is_hovering {
            -1.0 + 2.0 * c.scaling
        } else {
            0.0
        };
        let additive = if c.has_additive { c.additive } else { 0.0 };
        let signed_turn = wrap_range(
            2.0 * offset + self.strength_value * (-scaling + additive),
            -1.0,
            1.0,
        );
        ((1.0 - signed_turn) * PI).rem_euclid(TAU)
    }
}

/// Outlier-trimmed rolling-window pointer velocity estimator producing `[0.0, 1.0]`.
#[derive(Clone, Debug)]
pub struct StrokeSpeedSmoother {
    pub(super) history: VecDeque<f64>, // distance in pixels
    time_diffs: VecDeque<f64>,
    pub(super) sorted_diffs: Vec<f64>,
    last_x: f64,
    last_y: f64,
    last_ts_ms: f64,
    last_speed: f64,
    initialized: bool,
}

impl Default for StrokeSpeedSmoother {
    fn default() -> Self {
        Self::new()
    }
}

impl StrokeSpeedSmoother {
    pub fn new() -> Self {
        Self {
            history: VecDeque::with_capacity(512),
            time_diffs: VecDeque::with_capacity(200),
            sorted_diffs: Vec::with_capacity(200),
            last_x: 0.0,
            last_y: 0.0,
            last_ts_ms: 0.0,
            last_speed: 0.0,
            initialized: false,
        }
    }

    pub fn reset(&mut self) {
        self.history.clear();
        self.time_diffs.clear();
        self.sorted_diffs.clear();
        self.last_speed = 0.0;
        self.initialized = false;
    }

    /// Push a new view-space pointer event and return normalized speed in `[0.0, 1.0]`.
    pub fn next_speed(&mut self, view_x: f64, view_y: f64, timestamp_ms: f64) -> f64 {
        if !self.initialized {
            self.last_x = view_x;
            self.last_y = view_y;
            self.last_ts_ms = timestamp_ms;
            self.last_speed = 0.0;
            self.initialized = true;
            return 0.0;
        }
        let dist = (view_x - self.last_x).hypot(view_y - self.last_y);
        if dist < 1e-6 {
            return (self.last_speed / SPEED_MAX_ALLOWED).clamp(0.0, 1.0);
        }
        let dt = (timestamp_ms - self.last_ts_ms).max(0.0);
        self.last_x = view_x;
        self.last_y = view_y;
        self.last_ts_ms = timestamp_ms;

        if self.history.len() >= 512 {
            self.history.pop_front();
        }
        self.history.push_back(dist);

        if dt > 0.0 && dt < 2000.0 {
            let expired = if self.time_diffs.len() == 200 {
                self.time_diffs.pop_front()
            } else {
                None
            };
            self.time_diffs.push_back(dt);
            // Replaying a virtual-pressure tail can visit 192 contacts per
            // frame. Maintain the exact sorted order once per change.
            if expired != Some(dt) {
                if let Some(old) = expired {
                    let index = self.sorted_diffs.partition_point(|&v| v < old);
                    self.sorted_diffs.remove(index);
                }
                let index = self.sorted_diffs.partition_point(|&v| v < dt);
                self.sorted_diffs.insert(index, dt);
            }
        }

        // 10% two-sided trimmed mean of inter-sample delta times to suppress OS timer jitter.
        let avg_dt = if self.time_diffs.is_empty() {
            8.0
        } else {
            let sorted = &self.sorted_diffs;
            let n = sorted.len();
            let cut = ((n as f64) * 0.1).floor() as usize;
            let middle = if n > 2 * cut {
                &sorted[cut..n - cut]
            } else {
                &sorted[..]
            };
            let sum: f64 = middle.iter().sum();
            (sum / middle.len().max(1) as f64).max(0.5)
        };

        let mut total_dist = 0.0;
        let mut total_time = 0.0;
        let mut count = 0usize;
        for &d in self.history.iter().rev() {
            total_dist += d;
            total_time += avg_dt;
            count += 1;
            if count > SPEED_VALUE_SMOOTHING && total_dist > SPEED_MIN_TRACKING_DIST {
                break;
            }
        }
        if total_time > 0.0 && total_dist > SPEED_MIN_TRACKING_DIST {
            self.last_speed = total_dist / total_time;
        }
        (self.last_speed / SPEED_MAX_ALLOWED).clamp(0.0, 1.0)
    }
}

