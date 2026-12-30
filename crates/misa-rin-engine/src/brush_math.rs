//! Clean-room mathematical primitives for MisaRin2's pixel brush engine:
//! - Natural cubic spline transfer curves (`CubicCurve`) with C⁰ corner splitting via Thomas tridiagonal solver
//! - Wash / BuildUp stroke painting modes (`StrokePaintMode`) and weighted-cap alpha-darken compositing
//! - Square-root adaptive spacing & anisotropic directional step projection
//! - Analytical dual-ellipse / star-sector brush tip coverage mask (`EllipticalTipMask`) with subpixel supersampling
//! - Multi-sensor dynamics evaluation (`DynamicsSensorId`, `DynamicsCurveOption`, `StrokeSampleInfo`)
//! - Outlier-trimmed rolling-window pointer velocity smoother (`StrokeSpeedSmoother`)
//! - Dual-tip mask blending, paper pattern modulation, and RGB↔HSV color jitter

mod color_and_modes;
mod curve;
mod dynamics;
mod paint_and_spacing;
mod tip_mask;

#[cfg(test)]
mod tests;

/// Minimum dab step distance floor in canvas pixels.
pub const MIN_DISTANCE_SPACING: f32 = 0.5;
/// Default lookup-table resolution for per-sensor transfer curves.
pub const CURVE_LUT_SIZE: usize = 256;
/// Global tablet pressure calibration lookup-table resolution.
pub const GLOBAL_PRESSURE_LUT_SIZE: usize = 1025;
/// Velocity smoother normalization ceiling (view pixels per millisecond).
pub const SPEED_MAX_ALLOWED: f64 = 30.0;
/// Minimum cumulative pointer travel before updating smoothed velocity.
pub const SPEED_MIN_TRACKING_DIST: f64 = 5.0;
/// Minimum trailing samples integrated per velocity estimate.
pub const SPEED_VALUE_SMOOTHING: usize = 3;

pub use color_and_modes::{
    apply_hsv_jitter, hsv_to_rgb, rgb_to_hsv, MaskedBrushBlendMode, PatternTextureMode,
};
pub use curve::{CubicCurve, CurvePoint};
pub use dynamics::{
    compute_tilt_direction, compute_tilt_elevation, normalize_barrel_rotation_deg,
    CurveCombineMode, DynamicsCurveOption, DynamicsSensorId, SensorCurveConfig, StrokeSampleInfo,
    StrokeSpeedSmoother,
};
pub use paint_and_spacing::{
    alpha_darken_wash_alpha, calc_auto_spacing, directional_spacing, effective_spacing_2d,
    update_average_opacity, StrokePaintMode,
};
pub use tip_mask::{apply_randomness_and_density, pixel_rand01, EllipticalTipMask};
