//! Clean-room mathematical primitives for MisaRin2's pixel brush engine:
//! - Natural cubic spline transfer curves (`CubicCurve`) with C⁰ corner splitting via Thomas tridiagonal solver
//! - Wash / BuildUp stroke painting modes (`StrokePaintMode`) and weighted-cap alpha-darken compositing
//! - Square-root adaptive spacing & anisotropic directional step projection
//! - Analytical dual-ellipse / star-sector brush tip coverage mask (`EllipticalTipMask`) with subpixel supersampling
//! - Multi-sensor dynamics evaluation (`DynamicsSensorId`, `DynamicsCurveOption`, `StrokeSampleInfo`)
//! - Outlier-trimmed rolling-window pointer velocity smoother (`StrokeSpeedSmoother`)
//! - Dual-tip mask blending, paper pattern modulation, and RGB↔HSV color jitter

use std::collections::VecDeque;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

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

// ============================================================================
// 1. Natural Cubic Spline Transfer Curve (with C⁰ Corner Splitting)
// ============================================================================

/// Control point on a normalized `[0, 1] -> [0, 1]` transfer curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    pub x: f64,
    pub y: f64,
    pub is_corner: bool,
}

impl CurvePoint {
    pub const fn new(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            is_corner: false,
        }
    }

    pub const fn corner(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            is_corner: true,
        }
    }
}

/// Local-origin cubic polynomial `((a * dx + b) * dx + c) * dx + d` where `dx = x - x0`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LocalCubicSegment {
    x0: f64,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
}

impl LocalCubicSegment {
    #[inline]
    fn eval(&self, x: f64) -> f64 {
        let dx = x - self.x0;
        ((self.a * dx + self.b) * dx + self.c) * dx + self.d
    }
}

/// Natural cubic spline curve over `[0, 1]` supporting C⁰ sharp corner knots (`@` suffix)
/// and a precomputed 256-sample linear-interpolated LUT.
#[derive(Clone, Debug, PartialEq)]
pub struct CubicCurve {
    points: Vec<CurvePoint>,
    segments: Vec<LocalCubicSegment>,
    lut: Vec<f32>,
    is_identity: bool,
}

impl Default for CubicCurve {
    fn default() -> Self {
        Self::identity()
    }
}

impl CubicCurve {
    pub fn identity() -> Self {
        Self::from_points(vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 1.0)])
    }

    /// Concave-up size pressure taper curve: `"0,0;0.35,0.1;1,1;"`.
    pub fn default_size_taper() -> Self {
        Self::from_points(vec![
            CurvePoint::new(0.0, 0.0),
            CurvePoint::new(0.35, 0.1),
            CurvePoint::new(1.0, 1.0),
        ])
    }

    /// Rapid-onset flow pressure ramp curve: `"0,0;0.0361991,0.266332;0.0678731,0.994975;1,1;"`.
    pub fn default_flow_ramp() -> Self {
        Self::from_points(vec![
            CurvePoint::new(0.0, 0.0),
            CurvePoint::new(0.0361991, 0.266332),
            CurvePoint::new(0.0678731, 0.994975),
            CurvePoint::new(1.0, 1.0),
        ])
    }

    pub fn from_points(mut pts: Vec<CurvePoint>) -> Self {
        pts.retain(|p| p.x.is_finite() && p.y.is_finite());
        for p in &mut pts {
            p.x = p.x.clamp(0.0, 1.0);
            p.y = p.y.clamp(0.0, 1.0);
        }
        pts.sort_by(|a, b| a.x.total_cmp(&b.x));

        // Enforce strictly increasing x coordinates by keeping the latest knot at duplicate x.
        let mut dedup: Vec<CurvePoint> = Vec::with_capacity(pts.len());
        for p in pts {
            if let Some(last) = dedup.last_mut() {
                if (p.x - last.x).abs() < 1e-6 {
                    *last = p;
                    continue;
                }
            }
            dedup.push(p);
        }
        if dedup.is_empty() {
            dedup.push(CurvePoint::new(0.0, 0.0));
            dedup.push(CurvePoint::new(1.0, 1.0));
        }

        let is_identity = dedup.len() == 2
            && (dedup[0].x - 0.0).abs() < 1e-6
            && (dedup[0].y - 0.0).abs() < 1e-6
            && (dedup[1].x - 1.0).abs() < 1e-6
            && (dedup[1].y - 1.0).abs() < 1e-6;

        let segments = build_piecewise_natural_spline(&dedup);
        let mut curve = Self {
            points: dedup,
            segments,
            lut: Vec::new(),
            is_identity,
        };
        curve.lut = curve.float_transfer(CURVE_LUT_SIZE);
        curve
    }

    /// Parse semicolon-separated `"x,y;..."` curve strings (optional `@` corner marker).
    pub fn parse_str(s: &str) -> Self {
        let mut pts = Vec::new();
        for token in s.split(';') {
            let t = token.trim();
            if t.is_empty() {
                continue;
            }
            let (body, is_corner) = match t.strip_suffix('@') {
                Some(stripped) => (stripped, true),
                None => (t, false),
            };
            let mut parts = body.split(',');
            let Some(xs) = parts.next() else {
                continue;
            };
            let Some(ys) = parts.next() else {
                continue;
            };
            if let (Ok(x), Ok(y)) = (xs.trim().parse::<f64>(), ys.trim().parse::<f64>()) {
                if x.is_finite() && y.is_finite() {
                    pts.push(CurvePoint { x, y, is_corner });
                }
            }
        }
        if pts.is_empty() {
            Self::identity()
        } else {
            Self::from_points(pts)
        }
    }

    /// Serialize to compact `"x,y;..."` notation with `@` corner markers.
    pub fn to_curve_string(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for p in &self.points {
            let _ = write!(out, "{:.6}", p.x);
            trim_decimal_zeros(&mut out);
            out.push(',');
            let _ = write!(out, "{:.6}", p.y);
            trim_decimal_zeros(&mut out);
            if p.is_corner {
                out.push('@');
            }
            out.push(';');
        }
        out
    }

    #[inline]
    pub fn is_identity(&self) -> bool {
        self.is_identity
    }

    #[inline]
    pub fn points(&self) -> &[CurvePoint] {
        &self.points
    }

    /// Evaluate the exact spline value at `x`, clamped to `[0.0, 1.0]`.
    pub fn value(&self, x: f64) -> f64 {
        if self.points.is_empty() {
            return x.clamp(0.0, 1.0);
        }
        if self.points.len() == 1 {
            return self.points[0].y.clamp(0.0, 1.0);
        }
        let x0 = self.points[0].x;
        let xn = self.points[self.points.len() - 1].x;
        let xc = x.clamp(x0, xn);
        let seg_count = self.segments.len();
        let mut idx = seg_count.saturating_sub(1);
        for i in 0..seg_count {
            if xc < self.points[i + 1].x {
                idx = i;
                break;
            }
        }
        self.segments[idx].eval(xc).clamp(0.0, 1.0)
    }

    /// Sample the curve uniformly into a lookup table of `size` entries in `[0.0, 1.0]`.
    pub fn float_transfer(&self, size: usize) -> Vec<f32> {
        let n = size.max(2);
        let mut table = Vec::with_capacity(n);
        let step = 1.0 / ((n - 1) as f64);
        for i in 0..n {
            table.push(self.value(i as f64 * step).clamp(0.0, 1.0) as f32);
        }
        table
    }

    /// Linearly interpolate a normalized input against a transfer table, preserving sign.
    #[inline]
    pub fn interpolate_linear(normalized_value: f64, transfer: &[f32]) -> f64 {
        if transfer.is_empty() {
            return normalized_value;
        }
        let max_idx = (transfer.len() - 1) as f64;
        let scaled = (normalized_value.abs() * max_idx).clamp(0.0, max_idx);
        let i0 = scaled.floor() as usize;
        let i1 = scaled.ceil() as usize;
        let frac = scaled - (i0 as f64);
        const SNAP_EPS: f64 = 1e-6;
        let mag = if frac < SNAP_EPS {
            transfer[i0] as f64
        } else if frac > 1.0 - SNAP_EPS {
            transfer[i1] as f64
        } else {
            let y0 = transfer[i0] as f64;
            let y1 = transfer[i1] as f64;
            y0 + frac * (y1 - y0)
        };
        mag.copysign(normalized_value)
    }

    /// Fast evaluation via the cached 256-sample LUT.
    #[inline]
    pub fn eval_lut(&self, x: f64) -> f64 {
        if self.is_identity {
            return x.clamp(0.0, 1.0);
        }
        Self::interpolate_linear(x.clamp(0.0, 1.0), &self.lut).clamp(0.0, 1.0)
    }
}

fn trim_decimal_zeros(buf: &mut String) {
    if !buf.contains('.') {
        return;
    }
    while buf.ends_with('0') {
        buf.pop();
    }
    if buf.ends_with('.') {
        buf.pop();
    }
}

/// Partition knots at C⁰ corner points and solve each smooth sub-chain as an
/// independent natural cubic spline via the O(n) Thomas tridiagonal algorithm.
fn build_piecewise_natural_spline(pts: &[CurvePoint]) -> Vec<LocalCubicSegment> {
    let n = pts.len();
    if n == 0 {
        return vec![LocalCubicSegment {
            x0: 0.0,
            a: 0.0,
            b: 0.0,
            c: 1.0,
            d: 0.0,
        }];
    }
    if n == 1 {
        return vec![LocalCubicSegment {
            x0: pts[0].x,
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: pts[0].y,
        }];
    }

    let mut segments = Vec::with_capacity(n - 1);
    let mut chain_start = 0usize;
    for idx in 1..n {
        let is_end = idx == n - 1;
        if pts[idx].is_corner || is_end {
            solve_natural_spline_chain(&pts[chain_start..=idx], &mut segments);
            chain_start = idx;
        }
    }
    segments
}

/// Solve a C² natural cubic spline (`S''(x_0) = S''(x_k) = 0`) over `chain` using the
/// standard Thomas tridiagonal elimination algorithm.
fn solve_natural_spline_chain(chain: &[CurvePoint], out: &mut Vec<LocalCubicSegment>) {
    let k = chain.len() - 1;
    if k == 0 {
        return;
    }
    if k == 1 {
        let h = chain[1].x - chain[0].x;
        let slope = if h.abs() > 1e-12 {
            (chain[1].y - chain[0].y) / h
        } else {
            0.0
        };
        out.push(LocalCubicSegment {
            x0: chain[0].x,
            a: 0.0,
            b: 0.0,
            c: slope,
            d: chain[0].y,
        });
        return;
    }

    let mut h = Vec::with_capacity(k);
    for i in 0..k {
        h.push((chain[i + 1].x - chain[i].x).max(1e-12));
    }

    // Interior second derivatives M[1..k] satisfy a strictly diagonally dominant
    // symmetric tridiagonal linear system of dimension m = k - 1.
    let m = k - 1;
    let mut diag = Vec::with_capacity(m);
    let mut upper = Vec::with_capacity(m);
    let mut lower = Vec::with_capacity(m);
    let mut rhs = Vec::with_capacity(m);

    for i in 1..k {
        let h_prev = h[i - 1];
        let h_next = h[i];
        lower.push(h_prev);
        diag.push(2.0 * (h_prev + h_next));
        upper.push(h_next);
        let slope_next = (chain[i + 1].y - chain[i].y) / h_next;
        let slope_prev = (chain[i].y - chain[i - 1].y) / h_prev;
        rhs.push(6.0 * (slope_next - slope_prev));
    }

    // Forward elimination (Thomas sweep).
    let mut c_prime = vec![0.0f64; m];
    let mut d_prime = vec![0.0f64; m];
    c_prime[0] = upper[0] / diag[0];
    d_prime[0] = rhs[0] / diag[0];
    for i in 1..m {
        let denom = diag[i] - lower[i] * c_prime[i - 1];
        c_prime[i] = if i + 1 < m { upper[i] / denom } else { 0.0 };
        d_prime[i] = (rhs[i] - lower[i] * d_prime[i - 1]) / denom;
    }

    // Back substitution into full second-derivative vector M[0..=k] with M[0] = M[k] = 0.
    let mut sec = vec![0.0f64; k + 1];
    sec[k - 1] = d_prime[m - 1];
    for i in (0..m.saturating_sub(1)).rev() {
        sec[i + 1] = d_prime[i] - c_prime[i] * sec[i + 2];
    }

    for i in 0..k {
        let hi = h[i];
        let mi = sec[i];
        let mi1 = sec[i + 1];
        let a = (mi1 - mi) / (6.0 * hi);
        let b = 0.5 * mi;
        let c = (chain[i + 1].y - chain[i].y) / hi - hi * (2.0 * mi + mi1) / 6.0;
        let d = chain[i].y;
        out.push(LocalCubicSegment {
            x0: chain[i].x,
            a,
            b,
            c,
            d,
        });
    }
}

// ============================================================================
// 2. Stroke Painting Mode & Single-Stroke Alpha-Darken Wash Compositing
// ============================================================================

/// Painting compositing mode for dab accumulation:
/// - `Wash`: accumulates into a per-stroke temporary alpha buffer capped by running opacity.
/// - `BuildUp`: composites each dab incrementally onto the destination surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokePaintMode {
    Wash = 0,
    BuildUp = 1,
}

impl StrokePaintMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::BuildUp,
            _ => Self::Wash,
        }
    }
}

/// Exponentially smoothed running opacity ceiling used across overlapping dabs in Wash mode.
/// Rises immediately on heavier strokes and decays smoothly when pressure eases off.
#[inline]
pub fn update_average_opacity(avg_opacity: f32, dab_opacity: f32) -> f32 {
    if avg_opacity < dab_opacity {
        dab_opacity
    } else {
        0.1 * dab_opacity + 0.9 * avg_opacity
    }
}

/// Computes the next temporary stroke-layer alpha in `[0.0, 1.0]` for Wash mode using a
/// Porter-Duff / weighted-opacity-cap alpha-darken model (smooth `creamy` or sharp `hard` flow).
#[inline(always)]
pub fn alpha_darken_wash_alpha(
    dst_alpha: f32,
    msk_alpha: f32,
    opacity_in: f32,
    flow_in: f32,
    avg_opacity_in: f32,
    creamy: bool,
) -> f32 {
    let msk = msk_alpha.clamp(0.0, 1.0);
    if msk <= 0.0 {
        return dst_alpha;
    }
    let flow = flow_in.clamp(0.0, 1.0);

    let (eff_opacity, eff_cap, low_flow_base) = if creamy {
        (
            opacity_in.clamp(0.0, 1.0),
            avg_opacity_in.clamp(0.0, 1.0),
            dst_alpha,
        )
    } else {
        let op = (flow * opacity_in).clamp(0.0, 1.0);
        let cap = (flow * avg_opacity_in).clamp(0.0, 1.0);
        let contrib = msk * op;
        let union = contrib + dst_alpha * (1.0 - contrib);
        (op, cap, union)
    };

    let target_full_flow = if eff_cap > eff_opacity {
        if eff_cap > dst_alpha && eff_cap > 1e-6 {
            let src_a = msk * eff_opacity;
            src_a + (eff_cap - src_a) * (dst_alpha / eff_cap)
        } else {
            dst_alpha
        }
    } else if eff_opacity > dst_alpha {
        dst_alpha + (eff_opacity - dst_alpha) * msk
    } else {
        dst_alpha
    };

    let blended = if flow >= 1.0 - 1e-6 {
        target_full_flow
    } else {
        low_flow_base + flow * (target_full_flow - low_flow_base)
    };
    blended.clamp(0.0, 1.0)
}

// ============================================================================
// 3. Adaptive Square-Root Spacing & Anisotropic Directional Stepping
// ============================================================================

/// Square-root adaptive spacing law: linear below 1 px diameter and proportional to `sqrt(d)` above.
#[inline]
pub fn calc_auto_spacing(diameter: f32, coeff: f32) -> f32 {
    let c = coeff.max(0.01);
    let d = diameter.abs();
    c * if d < 1.0 { d } else { d.sqrt() }
}

/// Compute 2D dab spacing `(sx, sy)` in pixels, each floored at `MIN_DISTANCE_SPACING (0.5 px)`.
#[inline]
pub fn effective_spacing_2d(
    dab_width: f32,
    dab_height: f32,
    use_auto_spacing: bool,
    auto_spacing_coeff: f32,
    manual_spacing: f32,
    isotropic_spacing: bool,
    extra_scale: f32,
) -> (f32, f32) {
    let scale = if extra_scale.is_finite() && extra_scale > 0.0 {
        extra_scale
    } else {
        1.0
    };
    let manual = if manual_spacing.is_finite() {
        manual_spacing.clamp(0.02, 10.0)
    } else {
        0.1
    };
    let (sx, sy) = if isotropic_spacing {
        let major = dab_width.abs().max(dab_height.abs());
        let s = if use_auto_spacing {
            calc_auto_spacing(major, auto_spacing_coeff)
        } else {
            major * manual
        };
        (s * scale, s * scale)
    } else if use_auto_spacing {
        (
            calc_auto_spacing(dab_width, auto_spacing_coeff) * scale,
            calc_auto_spacing(dab_height, auto_spacing_coeff) * scale,
        )
    } else {
        (
            dab_width.abs() * manual * scale,
            dab_height.abs() * manual * scale,
        )
    };
    (sx.max(MIN_DISTANCE_SPACING), sy.max(MIN_DISTANCE_SPACING))
}

/// Scalar step length along stroke direction `(dir_x, dir_y)` projected onto a rotated
/// anisotropic spacing ellipse with semi-axes `(sx, sy)`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn directional_spacing(
    dab_width: f32,
    dab_height: f32,
    use_auto_spacing: bool,
    auto_spacing_coeff: f32,
    manual_spacing: f32,
    isotropic_spacing: bool,
    extra_scale: f32,
    dir_x: f32,
    dir_y: f32,
    rot_sin: f32,
    rot_cos: f32,
) -> f32 {
    let (sx, sy) = effective_spacing_2d(
        dab_width,
        dab_height,
        use_auto_spacing,
        auto_spacing_coeff,
        manual_spacing,
        isotropic_spacing,
        extra_scale,
    );
    if isotropic_spacing || (sx - sy).abs() <= 1e-4 {
        return sx;
    }
    let len = dir_x.hypot(dir_y);
    if !len.is_finite() || len <= 1e-6 {
        return sx.min(sy);
    }
    let ux = dir_x / len;
    let uy = dir_y / len;
    // Rotate unit movement vector into dab local coordinates.
    let lx = ux * rot_cos + uy * rot_sin;
    let ly = -ux * rot_sin + uy * rot_cos;
    let inv_step = (lx / sx).hypot(ly / sy);
    if inv_step > 1e-6 && inv_step.is_finite() {
        (1.0 / inv_step).max(MIN_DISTANCE_SPACING)
    } else {
        sx.min(sy)
    }
}

// ============================================================================
// 4. Analytical Elliptical / Star-Sector Tip Coverage Mask
// ============================================================================

/// Analytical brush tip coverage generator for elliptical and star-symmetric shapes.
///
/// - Outer boundary is the ellipse `(x / rx)^2 + (y / ry)^2 = 1` where `rx = diameter / 2`
///   and `ry = diameter * ratio / 2`.
/// - Inner solid plateau ratios are `(hfade * softness, vfade * softness)` in `[0, 1]`.
/// - When `hfade == 0.0 && vfade == 0.0` (fully soft airbrush / Gaussian-like tip), the inner
///   plateau collapses smoothly to a single peak at the center (`coverage(0, 0) = 1.0`) and
///   decays via a C¹ cubic Hermite falloff to `0.0` at the outer boundary, never producing
///   `NaN` or collapsing to zero at any diameter.
/// - Small tips (`< 10 px` or `< 1 px`) automatically enable 3×3 or 6×6 subpixel supersampling
///   when `antialias_edges` is set. For hard, axis-aligned tips narrower than one pixel,
///   integrate the ellipse area to avoid visible steps as the center crosses a grid line.
#[derive(Clone, Copy, Debug)]
pub struct EllipticalTipMask {
    pub effective_w: f32,
    pub effective_h: f32,
    inv_rx: f32,
    inv_ry: f32,
    inner_ratio_x: f32,
    inner_ratio_y: f32,
    aa_edge_width: f32,
    pub spikes: u32,
    half_sector_angle: f32,
    pub antialias_edges: bool,
    pub supersample: u32,
    empty: bool,
}

impl EllipticalTipMask {
    #[inline]
    pub fn new(
        diameter: f32,
        ratio: f32,
        hfade: f32,
        vfade: f32,
        softness: f32,
        spikes: u32,
        antialias_edges: bool,
    ) -> Self {
        let d = if diameter.is_finite() && diameter > 0.0 {
            diameter
        } else {
            0.0
        };
        let r = if ratio.is_finite() {
            ratio.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let empty = d <= 0.0 || r <= 0.0;
        let eff_w = d;
        let eff_h = d * r;
        let inv_rx = if eff_w > 1e-6 { 2.0 / eff_w } else { 0.0 };
        let inv_ry = if eff_h > 1e-6 { 2.0 / eff_h } else { 0.0 };

        let hf = if hfade.is_finite() {
            hfade.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let vf = if vfade.is_finite() {
            vfade.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let soft = if softness.is_finite() {
            softness.clamp(0.01, 1.0)
        } else {
            1.0
        };

        let inner_ratio_x = (hf * soft).clamp(0.0, 1.0);
        let inner_ratio_y = (vf * soft).clamp(0.0, 1.0);

        let sp = spikes.max(2);
        let half_sector_angle = (PI / (sp as f64)) as f32;

        let supersample = if antialias_edges && (eff_w < 10.0 || eff_h < 10.0) {
            if eff_w < 1.0 || eff_h < 1.0 {
                6
            } else {
                3
            }
        } else {
            1
        };

        // For non-supersampled tips with antialiasing enabled, reserve a 1-pixel smooth edge
        // transition in normalized radial units so hard tips still anti-alias cleanly.
        let aa_edge_width = if antialias_edges && supersample == 1 {
            let min_radius = (eff_w.min(eff_h) * 0.5).max(1e-4);
            (1.0 / min_radius).clamp(0.0, 0.5)
        } else {
            0.0
        };

        Self {
            effective_w: eff_w,
            effective_h: eff_h,
            inv_rx,
            inv_ry,
            inner_ratio_x,
            inner_ratio_y,
            aa_edge_width,
            spikes: sp,
            half_sector_angle,
            antialias_edges,
            supersample,
            empty,
        }
    }

    #[inline(always)]
    fn fold_star_sector(&self, x: f32, y: f32) -> (f32, f32) {
        if self.spikes <= 2 {
            return (x, y);
        }
        let sector = 2.0 * self.half_sector_angle;
        let angle = y.atan2(x);
        let k = (angle / sector).round();
        let folded = angle - k * sector;
        let dist = x.hypot(y);
        (dist * folded.cos(), dist * folded.sin())
    }

    /// Evaluate analytical coverage in `[0.0, 1.0]` at local tip coordinates `(x, y)`.
    #[inline(always)]
    pub fn coverage_at_point(&self, x: f32, y: f32) -> f32 {
        if self.empty {
            return 0.0;
        }
        let (xr, yr) = self.fold_star_sector(x, y);
        let nx = xr * self.inv_rx;
        let ny = yr * self.inv_ry;
        let r2 = nx * nx + ny * ny;
        if r2 >= 1.0 {
            return 0.0;
        }
        if r2 <= 1e-12 {
            return 1.0;
        }
        let r = r2.sqrt();

        // Compute normalized inner plateau radius along the ray through (nx, ny).
        // With a hard tip the edge ramp clamps the plateau below any
        // rounding error in the directional radius. Keep the same ramp
        // calculation, including its exact floating-point endpoints.
        let mut r_inner = if self.inner_ratio_x == 1.0
            && self.inner_ratio_y == 1.0
            && self.aa_edge_width > 16.0 * f32::EPSILON
        {
            1.0
        } else if self.inner_ratio_x <= 1e-5 && self.inner_ratio_y <= 1e-5 {
            0.0
        } else {
            let cx = self.inner_ratio_x.max(1e-4);
            let cy = self.inner_ratio_y.max(1e-4);
            // Ray unit vector in normalized ellipse space: (ux, uy) = (nx / r, ny / r).
            // Inner ellipse boundary along ray: (r_in * ux / cx)^2 + (r_in * uy / cy)^2 = 1.
            let inv_r_in = ((nx / cx).hypot(ny / cy)) / r;
            if inv_r_in.is_finite() && inv_r_in > 1e-6 {
                (1.0 / inv_r_in).min(1.0)
            } else {
                1.0
            }
        };

        // Ensure at least a 1-pixel anti-aliased edge ramp for hard tips when AA is enabled.
        if self.aa_edge_width > 0.0 {
            let max_plateau = (1.0 - self.aa_edge_width).max(0.0);
            if r_inner > max_plateau {
                r_inner = max_plateau;
            }
        }

        if r <= r_inner {
            return 1.0;
        }
        let span = 1.0 - r_inner;
        if span <= 1e-6 {
            return 0.0;
        }
        let t = ((r - r_inner) / span).clamp(0.0, 1.0);
        // C¹ cubic Hermite smoothstep falloff: 1 at t=0, 0 at t=1, zero slope at both ends.
        let smooth = t * t * (3.0 - 2.0 * t);
        (1.0 - smooth).clamp(0.0, 1.0)
    }

    // Hard, unrotated ellipses have binary subpixel coverage. Reuse the
    // squared x projection across rows, retaining the original sample grid
    // and the general calculation within rounding distance of the edge.
    #[inline]
    fn hard_grid<const N: usize>(&self, dx: f32, dy: f32) -> f32 {
        if dx.abs() > self.effective_w * 0.5 + 0.5 || dy.abs() > self.effective_h * 0.5 + 0.5 {
            return 0.0;
        }
        let inv = 1.0 / N as f32;
        let x0 = dx - 0.5 + 0.5 * inv;
        let y0 = dy - 0.5 + 0.5 * inv;
        let xs: [f32; N] = std::array::from_fn(|i| {
            let nx = (x0 + i as f32 * inv) * self.inv_rx;
            nx * nx
        });
        const INTERIOR: f32 = 1.0 - 16.0 * f32::EPSILON;
        if N == 3 {
            // A convex ellipse covers the grid if it covers all four corners.
            let xx = xs[0].max(xs[N - 1]);
            let ny = y0.abs().max((y0 + (N - 1) as f32 * inv).abs()) * self.inv_ry;
            if xx + ny * ny < INTERIOR {
                return 1.0;
            }
        }
        let mut count = 0;
        let mut boundary = false;
        for j in 0..N {
            let ny = (y0 + j as f32 * inv) * self.inv_ry;
            let yy = ny * ny;
            for xx in xs {
                let r2 = xx + yy;
                count += (r2 < 1.0) as u32;
                boundary |= r2 > INTERIOR && r2 < 1.0;
            }
        }
        // Keep the hot loop vectorizable. Only re-evaluate the original
        // point samples if rounding could have changed the coverage.
        if boundary {
            let mut result = 0.0;
            for j in 0..N {
                for i in 0..N {
                    result += self.coverage_at_point(x0 + i as f32 * inv, y0 + j as f32 * inv);
                }
            }
            return result / (N * N) as f32;
        }
        count as f32 / (N * N) as f32
    }

    // The footprint is narrower than one pixel on both axes. After
    // reflecting the center into the first quadrant only the two nearer
    // pixel edges can clip its normalized disk. Each edge removes a
    // circular segment. Account for their intersection once.
    #[inline]
    fn subpixel_area(&self, dx: f32, dy: f32) -> f32 {
        use std::f32::consts::{FRAC_PI_2, PI};

        let x = (dx.abs() - 0.5) * self.inv_rx;
        let y = (dy.abs() - 0.5) * self.inv_ry;
        if x >= 1.0 || y >= 1.0 {
            return 0.0;
        }
        #[inline]
        fn segment(d: f32) -> f32 {
            if d >= 1.0 {
                0.0
            } else {
                d.acos() - d * (1.0 - d * d).sqrt()
            }
        }
        let a = segment(x.abs());
        let b = segment(y.abs());
        let corner = if x * x + y * y < 1.0 {
            0.5 * (a + b - FRAC_PI_2) + (x * y).abs()
        } else {
            0.0
        };
        let unit_area = match (x < 0.0, y < 0.0) {
            (true, true) => PI - a - b + corner,
            (true, false) => b - corner,
            (false, true) => a - corner,
            (false, false) => corner,
        };
        unit_area.clamp(0.0, PI) * (self.effective_w * self.effective_h * 0.25)
    }

    /// Evaluate pixel coverage using the exact subpixel area or the configured sample grid.
    #[inline(always)]
    pub fn pixel_coverage(&self, dx: f32, dy: f32, rot_sin: f32, rot_cos: f32) -> f32 {
        if self.empty {
            return 0.0;
        }
        if self.supersample == 1 {
            let mx = rot_cos * dx - rot_sin * dy;
            let my = rot_sin * dx + rot_cos * dy;
            return self.coverage_at_point(mx, my);
        }
        let ss = self.supersample;
        if rot_sin == 0.0
            && rot_cos == 1.0
            && self.spikes == 2
            && self.inner_ratio_x == 1.0
            && self.inner_ratio_y == 1.0
            && self.inv_rx > 0.0
            && self.inv_ry > 0.0
        {
            if ss == 3 {
                return self.hard_grid::<3>(dx, dy);
            }
            if ss == 6 {
                if self.effective_w < 1.0 {
                    return self.subpixel_area(dx, dy);
                }
                return self.hard_grid::<6>(dx, dy);
            }
        }
        let inv_ss = 1.0 / (ss as f32);
        let base_x = dx - 0.5 + 0.5 * inv_ss;
        let base_y = dy - 0.5 + 0.5 * inv_ss;
        let mut acc = 0.0f32;
        for sy in 0..ss {
            let y_off = base_y + (sy as f32) * inv_ss;
            for sx in 0..ss {
                let x_off = base_x + (sx as f32) * inv_ss;
                let mx = rot_cos * x_off - rot_sin * y_off;
                let my = rot_sin * x_off + rot_cos * y_off;
                acc += self.coverage_at_point(mx, my);
            }
        }
        (acc / ((ss * ss) as f32)).clamp(0.0, 1.0)
    }
}

/// Deterministic fast 2D integer hash returning a uniform value in `[0.0, 1.0)`.
#[inline(always)]
pub fn pixel_rand01(x: u32, y: u32, seed: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Apply per-pixel `randomness` attenuation and stochastic `density` dropout to mask coverage.
#[inline(always)]
pub fn apply_randomness_and_density(
    cov: f32,
    randomness: f32,
    density: f32,
    x: u32,
    y: u32,
    seed: u32,
) -> f32 {
    if cov <= 0.0 {
        return 0.0;
    }
    let mut out = cov;
    if randomness > 1e-6 {
        let r = pixel_rand01(x, y, seed);
        out *= (1.0 - randomness) + randomness * r;
    }
    if density < 1.0 - 1e-6 && out > 0.0 {
        let r = pixel_rand01(x, y, seed ^ 0x51F1_5EAB);
        if !(density >= r) {
            return 0.0;
        }
    }
    out.clamp(0.0, 1.0)
}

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
    history: VecDeque<f64>, // distance in pixels
    time_diffs: VecDeque<f64>,
    sorted_diffs: Vec<f64>,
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

// ============================================================================
// 6. Masked Brush / Pattern Texture Modes & RGB↔HSV Color Jitter
// ============================================================================

/// 双笔尖遮罩（Masked Brush）合成模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum MaskedBrushBlendMode {
    #[default]
    Multiply = 0,
    Subtract = 1,
    Darken = 2,
    AlphaDarken = 3,
}

impl MaskedBrushBlendMode {
    #[inline]
    pub const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Subtract,
            2 => Self::Darken,
            3 => Self::AlphaDarken,
            _ => Self::Multiply,
        }
    }

    #[inline]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// 纸张/图案纹理（Pattern Texture）调制模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum PatternTextureMode {
    #[default]
    Multiply = 0,
    Subtract = 1,
    Cutoff = 2,
}

impl PatternTextureMode {
    #[inline]
    pub const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Subtract,
            2 => Self::Cutoff,
            _ => Self::Multiply,
        }
    }

    #[inline]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// 将归一化 RGB (`0.0..=1.0`) 转换为 HSV（`H` in `0.0..360.0`, `S/V` in `0.0..=1.0`）。
#[inline]
pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let r = if r.is_finite() {
        r.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let g = if g.is_finite() {
        g.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let b = if b.is_finite() {
        b.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let v = max;
    let s = if max > 1e-6 { delta / max } else { 0.0 };
    let mut h = if delta <= 1e-6 {
        0.0
    } else if r >= g && r >= b {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if g >= r && g >= b {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    h = h.rem_euclid(360.0);
    if h >= 360.0 || !h.is_finite() {
        h = 0.0;
    }
    (h, s.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
}

/// 将 HSV（`H` 环绕 `0.0..360.0`, `S/V` in `0.0..=1.0`）转换为 RGB (`0.0..=1.0`)。
#[inline]
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = if h.is_finite() {
        let wrapped = h.rem_euclid(360.0);
        if wrapped >= 360.0 {
            0.0
        } else {
            wrapped
        }
    } else {
        0.0
    };
    let s = if s.is_finite() {
        s.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let v = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };

    if s <= 1e-6 {
        return (v, v, v);
    }

    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let m = v - c;

    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    (
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    )
}

/// 对 ARGB (`0xAARRGGBB`) 颜色施加 HSV 色彩抖动（保持 Alpha 不变）。
#[inline]
pub fn apply_hsv_jitter(
    color_argb: u32,
    hue_delta_deg: f32,
    sat_delta: f32,
    val_delta: f32,
) -> u32 {
    let dh = if hue_delta_deg.is_finite() {
        hue_delta_deg
    } else {
        0.0
    };
    let ds = if sat_delta.is_finite() {
        sat_delta
    } else {
        0.0
    };
    let dv = if val_delta.is_finite() {
        val_delta
    } else {
        0.0
    };
    if dh.abs() <= 1e-6 && ds.abs() <= 1e-6 && dv.abs() <= 1e-6 {
        return color_argb;
    }

    let a = color_argb & 0xFF00_0000;
    let r = ((color_argb >> 16) & 0xff) as f32 / 255.0;
    let g = ((color_argb >> 8) & 0xff) as f32 / 255.0;
    let b = (color_argb & 0xff) as f32 / 255.0;

    let (h, s, v) = rgb_to_hsv(r, g, b);
    let nh = (h + dh).rem_euclid(360.0);
    let ns = (s + ds).clamp(0.0, 1.0);
    let nv = (v + dv).clamp(0.0, 1.0);

    let (nr, ng, nb) = hsv_to_rgb(nh, ns, nv);
    let rb = (nr * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let gb = (ng * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let bb = (nb * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    a | (rb << 16) | (gb << 8) | bb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cubic_curve_size_and_flow_natural_spline() {
        let size_c = CubicCurve::default_size_taper();
        assert!((size_c.value(0.0) - 0.0).abs() < 1e-6);
        assert!((size_c.value(0.35) - 0.1).abs() < 1e-6);
        assert!((size_c.value(1.0) - 1.0).abs() < 1e-6);
        assert!(size_c.value(0.20) < 0.06);
        assert!(size_c.value(0.70) > 0.45 && size_c.value(0.70) < 0.65);

        let parsed = CubicCurve::parse_str(&size_c.to_curve_string());
        assert!((parsed.eval_lut(0.35) - 0.1).abs() < 0.005);

        let flow_c = CubicCurve::default_flow_ramp();
        assert!((flow_c.value(0.0) - 0.0).abs() < 1e-6);
        assert!((flow_c.value(0.0361991) - 0.266332).abs() < 1e-4);
        assert!((flow_c.value(0.0678731) - 0.994975).abs() < 1e-4);
        assert!((flow_c.value(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_cubic_curve_corner_point_c0() {
        let c = CubicCurve::parse_str("0,0;0.5,0.2@;1,1;");
        assert!((c.value(0.0) - 0.0).abs() < 1e-6);
        assert!((c.value(0.5) - 0.2).abs() < 1e-6);
        assert!((c.value(1.0) - 1.0).abs() < 1e-6);
        // Each side of a 3-point C0 corner is an independent 2-point straight segment.
        assert!((c.value(0.25) - 0.1).abs() < 1e-6);
        assert!((c.value(0.75) - 0.6).abs() < 1e-6);
    }

    #[test]
    fn test_alpha_darken_creamy_wash_cap_and_flow() {
        let mut a = 0.0f32;
        let mut avg = 0.0f32;
        for _ in 0..20 {
            avg = update_average_opacity(avg, 0.5);
            a = alpha_darken_wash_alpha(a, 0.5, 0.5, 1.0, avg, true);
        }
        assert!((a - 0.5).abs() < 1e-3, "wash cap failed: a={a}");

        let a1 = alpha_darken_wash_alpha(0.0, 1.0, 1.0, 0.2, 1.0, true);
        assert!((a1 - 0.2).abs() < 1e-5);
        let a2 = alpha_darken_wash_alpha(a1, 1.0, 1.0, 0.2, 1.0, true);
        assert!((a2 - 0.36).abs() < 1e-5);
    }

    #[test]
    fn test_auto_spacing_and_floor() {
        assert!((calc_auto_spacing(40.0, 0.8) - 0.8 * 40.0f32.sqrt()).abs() < 1e-5);
        assert!((calc_auto_spacing(0.5, 0.8) - 0.4).abs() < 1e-5);
        let (sx, sy) = effective_spacing_2d(0.5, 0.5, true, 0.8, 0.1, false, 1.0);
        assert_eq!(sx, MIN_DISTANCE_SPACING);
        assert_eq!(sy, MIN_DISTANCE_SPACING);
    }

    #[test]
    fn test_elliptical_tip_mask_hard_aa_and_supersampling() {
        let m40 = EllipticalTipMask::new(40.0, 1.0, 1.0, 1.0, 1.0, 2, true);
        assert_eq!(m40.supersample, 1);
        assert_eq!(m40.coverage_at_point(0.0, 0.0), 1.0);
        assert_eq!(m40.coverage_at_point(20.5, 0.0), 0.0);
        let edge = m40.coverage_at_point(19.5, 0.0);
        assert!(edge > 0.1 && edge < 0.9, "edge AA should be smooth: {edge}");

        let m5 = EllipticalTipMask::new(5.0, 1.0, 1.0, 1.0, 1.0, 2, true);
        assert_eq!(m5.supersample, 3);
        let m05 = EllipticalTipMask::new(0.5, 1.0, 1.0, 1.0, 1.0, 2, true);
        assert_eq!(m05.supersample, 6);
    }

    #[test]
    fn test_elliptical_tip_mask_zero_fade_soft_airbrush_all_sizes() {
        // Airbrush / Gaussian tips with hfade=0, vfade=0 must stay centered at 1.0
        // and decay monotonically to 0.0 at every diameter (from 0.5px to 300px).
        for &(diam, aa) in &[
            (0.5f32, true),
            (1.5, false),
            (5.0, false),
            (5.0, true),
            (60.0, false),
            (100.0, false),
            (100.0, true),
            (300.0, false),
        ] {
            let mask = EllipticalTipMask::new(diam, 1.0, 0.0, 0.0, 1.0, 2, aa);
            let center = mask.coverage_at_point(0.0, 0.0);
            assert!(
                (center - 1.0).abs() < 1e-5,
                "center coverage must be 1.0 for diam={diam}, aa={aa}, got {center}"
            );
            let r = diam * 0.5;
            let q1 = mask.coverage_at_point(r * 0.25, 0.0);
            let q2 = mask.coverage_at_point(r * 0.50, 0.0);
            let q3 = mask.coverage_at_point(r * 0.75, 0.0);
            let outside = mask.coverage_at_point(r * 1.02, 0.0);
            assert!(
                q1.is_finite() && q2.is_finite() && q3.is_finite(),
                "non-finite soft mask coverage for diam={diam}"
            );
            assert!(
                center > q1 && q1 > q2 && q2 > q3 && q3 > 0.0 && outside == 0.0,
                "expected strict smooth decay for diam={diam}, aa={aa}: c={center}, q1={q1}, q2={q2}, q3={q3}, out={outside}"
            );
            let px_center = mask.pixel_coverage(0.0, 0.0, 0.0, 1.0);
            let min_expected = if diam >= 2.0 { 0.5 } else { 0.03 };
            assert!(
                px_center > min_expected && px_center.is_finite(),
                "pixel center coverage must remain positive for diam={diam}, got {px_center}"
            );
        }
    }

    #[test]
    fn test_tilt_elevation_and_direction() {
        assert!((compute_tilt_elevation(0.0, 0.0, 60.0, 60.0) - 1.0).abs() < 1e-6);
        assert!((compute_tilt_elevation(60.0, 0.0, 60.0, 60.0) - 0.0).abs() < 1e-6);
        assert!((compute_tilt_direction(0.0, 0.0, 0.0) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn subpixel_hard_tips_keep_their_area_across_pixel_edges() {
        for (width, ratio) in [(0.04, 1.0), (0.535, 1.0), (0.75, 0.4), (0.999, 1.0)] {
            let m = EllipticalTipMask::new(width, ratio, 1.0, 1.0, 1.0, 2, true);
            let area = std::f32::consts::PI * width * (width * ratio) * 0.25;
            let cov = |x, y| m.pixel_coverage(x, y, 0.0, 1.0);
            assert!((cov(0.0, 0.0) - area).abs() < 1e-6);
            assert!((cov(0.5, 0.0) - 0.5 * area).abs() < 1e-6);
            assert!((cov(0.5, 0.5) - 0.25 * area).abs() < 1e-6);
            for i in 0..=64 {
                for j in 0..=64 {
                    let x = i as f32 / 64.0;
                    let y = j as f32 / 64.0;
                    let total =
                        cov(x, y) + cov(x - 1.0, y) + cov(x, y - 1.0) + cov(x - 1.0, y - 1.0);
                    assert!((total - area).abs() < 1e-6);
                    assert_eq!(cov(x, y), cov(-x, -y));
                }
            }
        }
    }

    #[test]
    fn subpixel_hard_tip_matches_independent_strip_integration() {
        // Integrate vertical slices at a much finer resolution than the old
        // point grid, including the four different ways a pixel clips a tip.
        let mask = EllipticalTipMask::new(0.9, 0.6, 1.0, 1.0, 1.0, 2, true);
        let rx = 0.5 * f64::from(mask.effective_w);
        let ry = 0.5 * f64::from(mask.effective_h);
        const N: usize = 4096;
        for dx in [0.1, 0.42, 0.55, 0.73, 0.93] {
            for dy in [0.13, 0.35, 0.52, 0.65, 0.75] {
                let mut sum = 0.0;
                for i in 0..N {
                    let x = f64::from(dx) - 0.5 + (i as f64 + 0.5) / N as f64;
                    let h = ry * (1.0 - (x / rx).powi(2)).max(0.0).sqrt();
                    let top = h.min(f64::from(dy) + 0.5);
                    let bottom = (-h).max(f64::from(dy) - 0.5);
                    sum += (top - bottom).max(0.0);
                }
                let actual = mask.pixel_coverage(dx, dy, 0.0, 1.0);
                assert!((f64::from(actual) - sum / N as f64).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn hard_ellipse_grid_matches_individual_subpixel_coverage() {
        for (width, ratio) in [
            (1.0, 1.0),
            (1.0, 0.4),
            (1.2, 0.7),
            (1.6, 0.5),
            (3.4, 1.0),
            (9.999, 0.92),
            (13.0, 0.7),
            (24.0, 0.02),
        ] {
            let m = EllipticalTipMask::new(width, ratio, 1.0, 1.0, 1.0, 2, true);
            let n = m.supersample;
            assert!(n == 3 || n == 6);
            let inv = 1.0 / n as f32;
            let reference = |dx: f32, dy: f32| {
                let mut acc = 0.0;
                for sy in 0..n {
                    let y = dy - 0.5 + 0.5 * inv + sy as f32 * inv;
                    for sx in 0..n {
                        let x = dx - 0.5 + 0.5 * inv + sx as f32 * inv;
                        acc += m.coverage_at_point(x, y);
                    }
                }
                acc / (n * n) as f32
            };
            for i in 0..5000 {
                let a = i as f32 * 0.073;
                let t = match i % 4 {
                    0 => 1.0,
                    1 => 1.0 - f32::EPSILON,
                    2 => 1.0 + f32::EPSILON,
                    _ => (i % 173) as f32 * 0.012,
                };
                let sub = (i % n) as f32 * inv + 0.5 * inv - 0.5;
                let dx = a.cos() * t * m.effective_w * 0.5 - sub;
                let dy = a.sin() * t * m.effective_h * 0.5 + sub;
                assert_eq!(m.pixel_coverage(dx, dy, 0.0, 1.0), reference(dx, dy));
            }
        }
    }

    #[test]
    fn rolling_speed_retains_the_exact_sorted_window() {
        let mut sm = StrokeSpeedSmoother::new();
        for _ in 0..2 {
            let mut t = 0.0;
            let mut history = VecDeque::new();
            sm.next_speed(0.0, 0.0, t);
            for i in 1..=1100 {
                let dt = match i % 43 {
                    0 => -1.0,
                    1 => 0.0,
                    2 => 2300.0,
                    _ if i < 400 => 4.0,
                    _ => (i % 31) as f64 / 3.0,
                };
                let last = t;
                t += dt;
                if t > last && t - last < 2000.0 {
                    history.push_back(t - last);
                    if history.len() > 200 {
                        history.pop_front();
                    }
                }
                sm.next_speed(i as f64, 0.0, t);
                let mut sorted = history.iter().copied().collect::<Vec<_>>();
                sorted.sort_by(f64::total_cmp);
                assert_eq!(sm.sorted_diffs, sorted);
                assert_eq!(sm.history.len(), i.min(512));
            }
            sm.reset();
            assert!(sm.sorted_diffs.is_empty());
        }
    }

    #[test]
    fn test_speed_smoother_monotonic_and_clamped() {
        let mut sm = StrokeSpeedSmoother::new();
        assert_eq!(sm.next_speed(0.0, 0.0, 0.0), 0.0);
        let mut s = 0.0;
        for i in 1..=10 {
            s = sm.next_speed(i as f64 * 12.0, 0.0, i as f64 * 8.0);
        }
        assert!(s > 0.02 && s <= 1.0, "unexpected smoothed speed: {s}");
    }

    #[test]
    fn test_rgb_hsv_roundtrip_and_jitter() {
        for &(r, g, b) in &[
            (1.0, 0.0, 0.0),
            (0.0, 1.0, 0.0),
            (0.0, 0.0, 1.0),
            (0.8, 0.4, 0.2),
            (0.5, 0.5, 0.5),
            (0.0, 0.0, 0.0),
        ] {
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let (rr, gg, bb) = hsv_to_rgb(h, s, v);
            assert!((r - rr).abs() < 1e-5);
            assert!((g - gg).abs() < 1e-5);
            assert!((b - bb).abs() < 1e-5);
        }

        let red = 0xCCFF_0000u32;
        let green = apply_hsv_jitter(red, 120.0, 0.0, 0.0);
        assert_eq!(green >> 24, 0xCC);
        assert_eq!((green >> 8) & 0xff, 255);
        assert_eq!((green >> 16) & 0xff, 0);
    }

    #[test]
    fn test_normalize_barrel_rotation_deg_and_rotation_sensor_wrap() {
        assert_eq!(normalize_barrel_rotation_deg(0.0), 0.0);
        assert_eq!(normalize_barrel_rotation_deg(-0.0), 0.0);
        assert_eq!(normalize_barrel_rotation_deg(90.0), 90.0);
        assert_eq!(normalize_barrel_rotation_deg(-90.0), -90.0);
        assert_eq!(normalize_barrel_rotation_deg(180.0), 180.0);
        assert_eq!(normalize_barrel_rotation_deg(-180.0), 180.0);
        assert!((normalize_barrel_rotation_deg(270.0) - (-90.0)).abs() < 1e-9);
        assert!((normalize_barrel_rotation_deg(360.0) - 0.0).abs() < 1e-9);
        assert!((normalize_barrel_rotation_deg(450.0) - 90.0).abs() < 1e-9);
        assert!((normalize_barrel_rotation_deg(-270.0) - 90.0).abs() < 1e-9);
        assert!((normalize_barrel_rotation_deg(540.0) - 180.0).abs() < 1e-9);
        assert_eq!(normalize_barrel_rotation_deg(f64::NAN), 0.0);
        assert_eq!(normalize_barrel_rotation_deg(f64::INFINITY), 0.0);
        assert_eq!(normalize_barrel_rotation_deg(f64::NEG_INFINITY), 0.0);

        // Verify Apple Pencil Pro 0..360 roll angles wrap smoothly instead of clamping at 180 deg.
        let opt = DynamicsCurveOption {
            enabled: true,
            use_curve: true,
            strength_value: 1.0,
            curve_mode: CurveCombineMode::Multiply,
            sensors: vec![SensorCurveConfig {
                sensor: DynamicsSensorId::Rotation,
                enabled: true,
                curve: CubicCurve::identity(),
                param: 0.0,
            }],
        };
        let info_neg90 = StrokeSampleInfo {
            barrel_rotation_deg: -90.0,
            ..StrokeSampleInfo::default()
        };
        let info_270 = StrokeSampleInfo {
            barrel_rotation_deg: 270.0,
            ..StrokeSampleInfo::default()
        };
        let info_180 = StrokeSampleInfo {
            barrel_rotation_deg: 180.0,
            ..StrokeSampleInfo::default()
        };
        let rot_neg90 = opt.compute_rotation_rad(&info_neg90);
        let rot_270 = opt.compute_rotation_rad(&info_270);
        let rot_180 = opt.compute_rotation_rad(&info_180);
        assert!(
            (rot_270 - rot_neg90).abs() < 1e-6,
            "270 deg roll must equal -90 deg roll: rot_270={rot_270}, rot_neg90={rot_neg90}"
        );
        assert!(
            (rot_270 - rot_180).abs() > 0.5,
            "270 deg roll must NOT clamp to 180 deg: rot_270={rot_270}, rot_180={rot_180}"
        );
    }
}
