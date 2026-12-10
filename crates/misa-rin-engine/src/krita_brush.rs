//! Exact 1:1 Rust port of Krita's pixel brush mathematical core (`KisBrushOp`):
//! - `KisCubicCurve` (`libs/image/kis_cubic_curve_spline.h`, `kis_cubic_curve.cpp`)
//! - `KoCompositeOpAlphaDarken` Creamy & Hard + `averageOpacity` (`KoCompositeOpAlphaDarken.h`, `kis_painter.cc`)
//! - Auto Spacing (`libs/image/brushengine/kis_paintop_utils.h`, `.cpp`, `kis_distance_information.cpp`)
//! - `KisCircleMaskGenerator` & `KisBrushMaskScalarApplicator` (`kis_circle_mask_generator.cpp`, `kis_base_mask_generator.cpp`, `kis_brush_mask_scalar_applicator.h`)
//! - Dynamic Sensors & `KisCurveOption` / `KisRotationOption` (`KisDynamicSensor.cpp`, `KisCurveOption.cpp`, `KisRotationOption.cpp`, `kis_paint_information.cc`)
//! - `KisSpeedSmoother` (`libs/ui/tool/kis_speed_smoother.cpp`)

use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Krita's minimum spacing floor in pixels (`libs/image/kis_distance_information.cpp:21`).
pub const KRITA_MIN_DISTANCE_SPACING: f32 = 0.5;
/// Krita's default sensor LUT resolution (`libs/image/kis_cubic_curve.h:113`).
pub const KRITA_CURVE_LUT_SIZE: usize = 256;
/// Krita's global tablet pressure curve LUT resolution (`kis_painting_information_builder.cpp:48`).
pub const KRITA_GLOBAL_PRESSURE_LUT_SIZE: usize = 1025;
/// Krita's `KisSpeedSmoother` defaults (`libs/ui/tool/kis_speed_smoother.cpp`).
pub const KRITA_SPEED_MAX_ALLOWED: f64 = 30.0;
pub const KRITA_SPEED_MIN_TRACKING_DIST: f64 = 5.0;
pub const KRITA_SPEED_VALUE_SMOOTHING: usize = 3;

// ============================================================================
// 1. KisCubicCurve (Natural Cubic Spline with Corner Support)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KritaCurvePoint {
    pub x: f64,
    pub y: f64,
    pub is_corner: bool,
}

impl KritaCurvePoint {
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

#[derive(Clone, Copy, Debug, PartialEq)]
struct CubicPoly {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
}

impl CubicPoly {
    #[inline]
    fn eval(&self, x: f64) -> f64 {
        ((self.a * x + self.b) * x + self.c) * x + self.d
    }
}

/// Exact port of Krita's `KisCubicCurve` (`KisCubicSpline` with optional corners + 256-sample LUT).
#[derive(Clone, Debug, PartialEq)]
pub struct KisCubicCurve {
    points: Vec<KritaCurvePoint>,
    segments: Vec<CubicPoly>,
    lut: Vec<f32>,
    is_identity: bool,
}

impl Default for KisCubicCurve {
    fn default() -> Self {
        Self::identity()
    }
}

impl KisCubicCurve {
    pub fn identity() -> Self {
        Self::from_points(vec![
            KritaCurvePoint::new(0.0, 0.0),
            KritaCurvePoint::new(1.0, 1.0),
        ])
    }

    /// Krita `b)_Basic-5_Size_default.kpp` Size sensor curve: `0,0;0.35,0.1;1,1;`
    pub fn krita_basic5_size() -> Self {
        Self::from_points(vec![
            KritaCurvePoint::new(0.0, 0.0),
            KritaCurvePoint::new(0.35, 0.1),
            KritaCurvePoint::new(1.0, 1.0),
        ])
    }

    /// Krita `b)_Basic-5_Size_default.kpp` Flow sensor curve: `0,0;0.0361991,0.266332;0.0678731,0.994975;1,1;`
    pub fn krita_basic5_flow() -> Self {
        Self::from_points(vec![
            KritaCurvePoint::new(0.0, 0.0),
            KritaCurvePoint::new(0.0361991, 0.266332),
            KritaCurvePoint::new(0.0678731, 0.994975),
            KritaCurvePoint::new(1.0, 1.0),
        ])
    }

    pub fn from_points(mut pts: Vec<KritaCurvePoint>) -> Self {
        pts.retain(|p| p.x.is_finite() && p.y.is_finite());
        for p in &mut pts {
            p.x = p.x.clamp(0.0, 1.0);
            p.y = p.y.clamp(0.0, 1.0);
        }
        pts.sort_by(|a, b| a.x.total_cmp(&b.x));
        // Deduplicate nearly identical x values (keep latest, matching Krita's strict monotone x)
        let mut dedup: Vec<KritaCurvePoint> = Vec::with_capacity(pts.len());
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
            dedup.push(KritaCurvePoint::new(0.0, 0.0));
            dedup.push(KritaCurvePoint::new(1.0, 1.0));
        }
        let is_identity = dedup.len() == 2
            && (dedup[0].x - 0.0).abs() < 1e-6
            && (dedup[0].y - 0.0).abs() < 1e-6
            && (dedup[1].x - 1.0).abs() < 1e-6
            && (dedup[1].y - 1.0).abs() < 1e-6;
        let segments = solve_krita_cubic_spline(&dedup);
        let mut curve = Self {
            points: dedup,
            segments,
            lut: Vec::new(),
            is_identity,
        };
        curve.lut = curve.float_transfer(KRITA_CURVE_LUT_SIZE);
        curve
    }

    /// Parse Krita curve string format: `"0,0;0.35,0.1;1,1;"` (optional `@` suffix for corners).
    pub fn parse_krita_str(s: &str) -> Self {
        let mut pts = Vec::new();
        for token in s.split(';') {
            let t = token.trim();
            if t.is_empty() {
                continue;
            }
            let (body, is_corner) = if let Some(stripped) = t.strip_suffix('@') {
                (stripped, true)
            } else {
                (t, false)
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
                    pts.push(KritaCurvePoint { x, y, is_corner });
                }
            }
        }
        if pts.is_empty() {
            Self::identity()
        } else {
            Self::from_points(pts)
        }
    }

    pub fn to_krita_string(&self) -> String {
        let mut out = String::new();
        for p in &self.points {
            use std::fmt::Write;
            let _ = write!(out, "{:.6},{:.6}", p.x, p.y);
            // Trim trailing zeros neatly while keeping exact numbers
            while out.ends_with('0') && !out.ends_with(".0") {
                out.pop();
            }
            if out.ends_with(".0") {
                out.truncate(out.len() - 2);
            }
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
    pub fn points(&self) -> &[KritaCurvePoint] {
        &self.points
    }

    /// Exact port of `KisCubicCurve::value(qreal x)` (`kis_cubic_curve.cpp:125-134`, `kis_cubic_curve_spline.h:364-379`).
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
        let m = self.segments.len();
        let mut seg_idx = m.saturating_sub(1);
        for i in 0..m {
            if xc < self.points[i + 1].x {
                seg_idx = i;
                break;
            }
        }
        self.segments[seg_idx].eval(xc).clamp(0.0, 1.0)
    }

    /// Exact port of `KisCubicCurve::floatTransfer(int size)` (`kis_cubic_curve.cpp:137-152`).
    pub fn float_transfer(&self, size: usize) -> Vec<f32> {
        let n = size.max(2);
        let mut v = Vec::with_capacity(n);
        let step = 1.0 / ((n - 1) as f64);
        for i in 0..n {
            v.push(self.value(i as f64 * step).clamp(0.0, 1.0) as f32);
        }
        v
    }

    /// Exact port of `KisCubicCurve::interpolateLinear(qreal normalizedValue, const QVector<T>& transfer)`
    /// (`kis_cubic_curve.cpp:405-431`).
    #[inline]
    pub fn interpolate_linear(normalized_value: f64, transfer: &[f32]) -> f64 {
        if transfer.is_empty() {
            return normalized_value;
        }
        let max_idx = (transfer.len() - 1) as f64;
        let scaled = (normalized_value.abs() * max_idx).clamp(0.0, max_idx);
        let x0 = scaled.floor() as usize;
        let x1 = scaled.ceil() as usize;
        let t = scaled - (x0 as f64);
        const EPS: f64 = 1e-6;
        let res = if t < EPS {
            transfer[x0] as f64
        } else if t > 1.0 - EPS {
            transfer[x1] as f64
        } else {
            let y0 = transfer[x0] as f64;
            let y1 = transfer[x1] as f64;
            y0 + t * (y1 - y0)
        };
        res.copysign(normalized_value)
    }

    /// Evaluate using Krita's cached 256-sample `floatTransfer` + `interpolateLinear`.
    #[inline]
    pub fn eval_lut(&self, x: f64) -> f64 {
        if self.is_identity {
            return x.clamp(0.0, 1.0);
        }
        Self::interpolate_linear(x.clamp(0.0, 1.0), &self.lut).clamp(0.0, 1.0)
    }
}

/// Exact port of `KisCubicSpline::createSpline` (`kis_cubic_curve_spline.h:240-359`):
/// Builds and solves the exact `4m × 4m` natural cubic spline linear system with corner support.
fn solve_krita_cubic_spline(pts: &[KritaCurvePoint]) -> Vec<CubicPoly> {
    let n = pts.len();
    if n == 0 {
        return vec![CubicPoly {
            a: 0.0,
            b: 0.0,
            c: 1.0,
            d: 0.0,
        }];
    }
    if n == 1 {
        return vec![CubicPoly {
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: pts[0].y,
        }];
    }
    if n == 2 {
        let dx = pts[1].x - pts[0].x;
        let c = if dx.abs() > 1e-12 {
            (pts[1].y - pts[0].y) / dx
        } else {
            0.0
        };
        let d = pts[0].y - c * pts[0].x;
        return vec![CubicPoly { a: 0.0, b: 0.0, c, d }];
    }

    let m = n - 1;
    let dim = 4 * m;
    let mut mat = vec![0.0f64; dim * dim];
    let mut rhs = vec![0.0f64; dim];
    let mut row = 0usize;

    // 1. Endpoint value constraints for each segment i: s_i(x_i) = y_i, s_i(x_{i+1}) = y_{i+1}
    for i in 0..m {
        let x0 = pts[i].x;
        let x1 = pts[i + 1].x;
        let col = 4 * i;
        mat[row * dim + col] = x0 * x0 * x0;
        mat[row * dim + col + 1] = x0 * x0;
        mat[row * dim + col + 2] = x0;
        mat[row * dim + col + 3] = 1.0;
        rhs[row] = pts[i].y;
        row += 1;

        mat[row * dim + col] = x1 * x1 * x1;
        mat[row * dim + col + 1] = x1 * x1;
        mat[row * dim + col + 2] = x1;
        mat[row * dim + col + 3] = 1.0;
        rhs[row] = pts[i + 1].y;
        row += 1;
    }

    // 2. Natural boundary conditions: s_0''(x_0) = 0, s_{m-1}''(x_{n-1}) = 0
    {
        let x0 = pts[0].x;
        mat[row * dim + 0] = 6.0 * x0;
        mat[row * dim + 1] = 2.0;
        rhs[row] = 0.0;
        row += 1;

        let xn = pts[n - 1].x;
        let last_col = 4 * (m - 1);
        mat[row * dim + last_col] = 6.0 * xn;
        mat[row * dim + last_col + 1] = 2.0;
        rhs[row] = 0.0;
        row += 1;
    }

    // 3. Internal nodes i in 1..n-1
    for i in 1..(n - 1) {
        let xi = pts[i].x;
        let c_prev = 4 * (i - 1);
        let c_next = 4 * i;
        if pts[i].is_corner {
            // Corner: independent natural boundary on both sides (C^0 only)
            mat[row * dim + c_prev] = 6.0 * xi;
            mat[row * dim + c_prev + 1] = 2.0;
            rhs[row] = 0.0;
            row += 1;

            mat[row * dim + c_next] = 6.0 * xi;
            mat[row * dim + c_next + 1] = 2.0;
            rhs[row] = 0.0;
            row += 1;
        } else {
            // Smooth node: C^1 (first derivative) and C^2 (second derivative) continuity
            mat[row * dim + c_prev] = 3.0 * xi * xi;
            mat[row * dim + c_prev + 1] = 2.0 * xi;
            mat[row * dim + c_prev + 2] = 1.0;
            mat[row * dim + c_next] = -3.0 * xi * xi;
            mat[row * dim + c_next + 1] = -2.0 * xi;
            mat[row * dim + c_next + 2] = -1.0;
            rhs[row] = 0.0;
            row += 1;

            mat[row * dim + c_prev] = 6.0 * xi;
            mat[row * dim + c_prev + 1] = 2.0;
            mat[row * dim + c_next] = -6.0 * xi;
            mat[row * dim + c_next + 1] = -2.0;
            rhs[row] = 0.0;
            row += 1;
        }
    }

    if let Some(sol) = solve_linear_system_pivoted(dim, &mut mat, &mut rhs) {
        let mut segs = Vec::with_capacity(m);
        for i in 0..m {
            let base = 4 * i;
            segs.push(CubicPoly {
                a: sol[base],
                b: sol[base + 1],
                c: sol[base + 2],
                d: sol[base + 3],
            });
        }
        return segs;
    }

    // Fallback to piecewise linear if degenerate
    let mut segs = Vec::with_capacity(m);
    for i in 0..m {
        let dx = pts[i + 1].x - pts[i].x;
        let c = if dx.abs() > 1e-12 {
            (pts[i + 1].y - pts[i].y) / dx
        } else {
            0.0
        };
        let d = pts[i].y - c * pts[i].x;
        segs.push(CubicPoly { a: 0.0, b: 0.0, c, d });
    }
    segs
}

fn solve_linear_system_pivoted(n: usize, mat: &mut [f64], rhs: &mut [f64]) -> Option<Vec<f64>> {
    for k in 0..n {
        let mut pivot_row = k;
        let mut max_val = mat[k * n + k].abs();
        for r in (k + 1)..n {
            let v = mat[r * n + k].abs();
            if v > max_val {
                max_val = v;
                pivot_row = r;
            }
        }
        if max_val < 1e-14 || !max_val.is_finite() {
            return None;
        }
        if pivot_row != k {
            for c in k..n {
                mat.swap(k * n + c, pivot_row * n + c);
            }
            rhs.swap(k, pivot_row);
        }
        let pivot = mat[k * n + k];
        for r in (k + 1)..n {
            let factor = mat[r * n + k] / pivot;
            if factor == 0.0 {
                continue;
            }
            mat[r * n + k] = 0.0;
            for c in (k + 1)..n {
                mat[r * n + c] -= factor * mat[k * n + c];
            }
            rhs[r] -= factor * rhs[k];
        }
    }
    let mut x = vec![0.0f64; n];
    for r in (0..n).rev() {
        let mut sum = rhs[r];
        for c in (r + 1)..n {
            sum -= mat[r * n + c] * x[c];
        }
        let diag = mat[r * n + r];
        if diag.abs() < 1e-14 {
            return None;
        }
        let val = sum / diag;
        if !val.is_finite() {
            return None;
        }
        x[r] = val;
    }
    Some(x)
}

// ============================================================================
// 2. KoCompositeOpAlphaDarken (Creamy & Hard) + averageOpacity
// ============================================================================

/// Krita PaintOp painting mode (`Wash` uses per-stroke temp buffer + `ALPHA_DARKEN`;
/// `BuildUp` composites every dab directly onto destination).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KritaPaintMode {
    Wash = 0,
    BuildUp = 1,
}

impl KritaPaintMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::BuildUp,
            _ => Self::Wash,
        }
    }
}

/// Exact port of Krita's `averageOpacity` update (`libs/image/kis_painter.cc:2698-2705`,
/// `KisDabRenderingQueue.cpp:326-327`).
#[inline]
pub fn krita_update_average_opacity(avg_opacity: f32, dab_opacity: f32) -> f32 {
    if avg_opacity < dab_opacity {
        dab_opacity
    } else {
        0.1 * dab_opacity + 0.9 * avg_opacity
    }
}

/// Exact port of Krita's `KoCompositeOpAlphaDarken` (Wash mode, `KoCompositeOpAlphaDarken.h:61-157`).
/// Computes the updated temporary stroke-layer alpha `dst_alpha'` in `[0.0, 1.0]`.
#[inline(always)]
pub fn krita_alpha_darken_wash_alpha(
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
    let (opacity, average_opacity, zero_flow_alpha) = if creamy {
        (opacity_in.clamp(0.0, 1.0), avg_opacity_in.clamp(0.0, 1.0), dst_alpha)
    } else {
        let op = (flow * opacity_in).clamp(0.0, 1.0);
        let avg = (flow * avg_opacity_in).clamp(0.0, 1.0);
        let src_a = msk * op;
        let union_a = src_a + dst_alpha - src_a * dst_alpha;
        (op, avg, union_a)
    };
    let src_alpha = msk * opacity;

    let full_flow_alpha = if average_opacity > opacity {
        if average_opacity > dst_alpha && average_opacity > 1e-6 {
            src_alpha + (average_opacity - src_alpha) * (dst_alpha / average_opacity)
        } else {
            dst_alpha
        }
    } else if opacity > dst_alpha {
        dst_alpha + (opacity - dst_alpha) * msk
    } else {
        dst_alpha
    };

    let out = if flow >= 1.0 - 1e-6 {
        full_flow_alpha
    } else {
        zero_flow_alpha + flow * (full_flow_alpha - zero_flow_alpha)
    };
    out.clamp(0.0, 1.0)
}

// ============================================================================
// 3. Auto Spacing (`calcAutoSpacing` / `effectiveSpacing`)
// ============================================================================

/// Exact port of `KisPaintOpUtils::calcAutoSpacing` (`libs/image/brushengine/kis_paintop_utils.h:162-173`).
#[inline]
pub fn krita_calc_auto_spacing(v: f32, coeff: f32) -> f32 {
    let c = coeff.max(0.01);
    let av = v.abs();
    c * if av < 1.0 { av } else { av.sqrt() }
}

/// Exact port of Krita's `effectiveSpacing` (`kis_paintop_utils.cpp:18-45`, `kis_distance_information.cpp:464, 499-500`).
/// Returns `(spacing_x, spacing_y)` in pixels, each clamped to `>= KRITA_MIN_DISTANCE_SPACING (0.5px)`.
#[inline]
pub fn krita_effective_spacing_2d(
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
    let s_manual = if manual_spacing.is_finite() {
        manual_spacing.clamp(0.02, 10.0)
    } else {
        0.1
    };
    let (sx, sy) = if isotropic_spacing {
        let d = dab_width.abs().max(dab_height.abs());
        let s = if use_auto_spacing {
            krita_calc_auto_spacing(d, auto_spacing_coeff)
        } else {
            d * s_manual
        };
        (s * scale, s * scale)
    } else if use_auto_spacing {
        (
            krita_calc_auto_spacing(dab_width, auto_spacing_coeff) * scale,
            krita_calc_auto_spacing(dab_height, auto_spacing_coeff) * scale,
        )
    } else {
        (
            dab_width.abs() * s_manual * scale,
            dab_height.abs() * s_manual * scale,
        )
    };
    (
        sx.max(KRITA_MIN_DISTANCE_SPACING),
        sy.max(KRITA_MIN_DISTANCE_SPACING),
    )
}

/// Scalar directional step along movement `(dir_x, dir_y)` for an optionally rotated anisotropic dab,
/// matching Krita's `KisDistanceInformation::getNextPointPositionAnisotropic`.
#[inline]
pub fn krita_directional_spacing(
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
    let (sx, sy) = krita_effective_spacing_2d(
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
    let len = (dir_x * dir_x + dir_y * dir_y).sqrt();
    if !len.is_finite() || len <= 1e-6 {
        return sx.min(sy);
    }
    let ux = dir_x / len;
    let uy = dir_y / len;
    // Transform movement direction into rotated dab frame
    let lx = ux * rot_cos + uy * rot_sin;
    let ly = -ux * rot_sin + uy * rot_cos;
    let denom = ((lx / sx) * (lx / sx) + (ly / sy) * (ly / sy)).sqrt();
    if denom > 1e-6 && denom.is_finite() {
        (1.0 / denom).max(KRITA_MIN_DISTANCE_SPACING)
    } else {
        sx.min(sy)
    }
}

// ============================================================================
// 4. KisCircleMaskGenerator & KisBrushMaskScalarApplicator
// ============================================================================

/// Exact port of Krita's `KisCircleMaskGenerator` (`kis_circle_mask_generator.cpp:45-101`,
/// `kis_base_mask_generator.cpp:112-125, 214-227, 306-321`).
#[derive(Clone, Copy, Debug)]
pub struct KritaCircleMask {
    pub effective_w: f32,
    pub effective_h: f32,
    xcoef: f32,
    ycoef: f32,
    transformed_fade_x: f32,
    transformed_fade_y: f32,
    pub spikes: u32,
    cached_spikes_angle: f32,
    spike_cs: f32,
    spike_ss: f32,
    pub antialias_edges: bool,
    pub supersample: u32,
    empty: bool,
}

impl KritaCircleMask {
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
        let xcoef = if eff_w > 1e-6 { 2.0 / eff_w } else { 0.0 };
        let ycoef = if eff_h > 1e-6 { 2.0 / eff_h } else { 0.0 };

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
        let xfadecoef = if hf == 0.0 || eff_w <= 1e-6 {
            1.0
        } else {
            2.0 / (hf * eff_w)
        };
        let yfadecoef = if vf == 0.0 || eff_h <= 1e-6 {
            1.0
        } else {
            2.0 / (vf * eff_h)
        };
        let safe_soft = 1.0 / softness.clamp(0.01, 1.0);
        let transformed_fade_x = xfadecoef * safe_soft;
        let transformed_fade_y = yfadecoef * safe_soft;

        let sp = spikes.max(2);
        let cached_spikes_angle = (PI / (sp as f64)) as f32;
        let rot = -TAU / (sp as f64);
        let spike_cs = rot.cos() as f32;
        let spike_ss = rot.sin() as f32;

        // Exact Krita `shouldSupersample` / `shouldSupersample6x6` (`kis_base_mask_generator.cpp:117-125`)
        let supersample = if antialias_edges && (eff_w < 10.0 || eff_h < 10.0) {
            if eff_w < 1.0 || eff_h < 1.0 {
                6
            } else {
                3
            }
        } else {
            1
        };

        Self {
            effective_w: eff_w,
            effective_h: eff_h,
            xcoef,
            ycoef,
            transformed_fade_x,
            transformed_fade_y,
            spikes: sp,
            cached_spikes_angle,
            spike_cs,
            spike_ss,
            antialias_edges,
            supersample,
            empty,
        }
    }

    #[inline(always)]
    fn fix_rotation(&self, mut xr: f32, mut yr: f32) -> (f32, f32) {
        if self.spikes <= 2 {
            return (xr, yr);
        }
        let mut angle = yr.atan2(xr);
        let step = 2.0 * self.cached_spikes_angle;
        let mut guard = 0u32;
        while angle > self.cached_spikes_angle && guard < self.spikes {
            let nx = self.spike_cs * xr - self.spike_ss * yr;
            let ny = self.spike_ss * xr + self.spike_cs * yr;
            xr = nx;
            yr = ny;
            angle -= step;
            guard += 1;
        }
        (xr, yr)
    }

    /// Exact port of `KisCircleMaskGenerator::valueAt(x, y)` (`kis_circle_mask_generator.cpp:71-92`),
    /// returning opacity coverage in `[0.0, 1.0]` (`1.0` = fully opaque, `0.0` = transparent,
    /// i.e. `1.0 - krita_inverse_mask / 255.0`).
    #[inline(always)]
    pub fn coverage_at_point(&self, x: f32, y: f32) -> f32 {
        if self.empty {
            return 0.0;
        }
        let (mut xr, mut yr) = if self.spikes > 2 {
            self.fix_rotation(x, y.abs())
        } else {
            (x, y.abs())
        };
        let n = (xr * self.xcoef) * (xr * self.xcoef) + (yr * self.ycoef) * (yr * self.ycoef);
        if n > 1.0 {
            return 0.0;
        }
        if self.antialias_edges {
            xr = xr.abs() + 1.0;
            yr = yr.abs() + 1.0;
        }
        let nf = (xr * self.transformed_fade_x) * (xr * self.transformed_fade_x)
            + (yr * self.transformed_fade_y) * (yr * self.transformed_fade_y);
        if nf < 1.0 {
            return 1.0;
        }
        let denom = nf - n;
        if denom <= 1e-7 {
            return 0.0;
        }
        let inv_val = (n * (nf - 1.0) / denom).clamp(0.0, 1.0);
        1.0 - inv_val
    }

    /// Exact port of `KisBrushMaskScalarApplicator` supersampling + rotation (`kis_brush_mask_scalar_applicator.h:39-59`).
    #[inline(always)]
    pub fn pixel_coverage(
        &self,
        dx: f32,
        dy: f32,
        rot_sin: f32,
        rot_cos: f32,
    ) -> f32 {
        if self.empty {
            return 0.0;
        }
        if self.supersample == 1 {
            let mx = rot_cos * dx - rot_sin * dy;
            let my = rot_sin * dx + rot_cos * dy;
            return self.coverage_at_point(mx, my);
        }
        let ss = self.supersample;
        let invss = 1.0 / (ss as f32);
        // Center the supersample grid on the pixel (dx, dy are relative to pixel center = x + 0.5)
        let base_x = dx - 0.5 + 0.5 * invss;
        let base_y = dy - 0.5 + 0.5 * invss;
        let mut acc = 0.0f32;
        for sy in 0..ss {
            let y_off = base_y + (sy as f32) * invss;
            for sx in 0..ss {
                let x_off = base_x + (sx as f32) * invss;
                let mx = rot_cos * x_off - rot_sin * y_off;
                let my = rot_sin * x_off + rot_cos * y_off;
                acc += self.coverage_at_point(mx, my);
            }
        }
        acc / ((ss * ss) as f32)
    }
}

/// Deterministic fast hash in `[0.0, 1.0)` for Krita `randomness` and `density` per pixel/dab.
#[inline(always)]
pub fn krita_pixel_rand01(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Apply Krita's exact `randomness` and `density` mask post-processing (`kis_brush_mask_scalar_applicator.h:61-75`).
#[inline(always)]
pub fn krita_apply_randomness_and_density(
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
        let r = krita_pixel_rand01(x, y, seed);
        let factor = (1.0 - randomness) + randomness * r;
        out *= factor;
    }
    if density < 1.0 - 1e-6 && out > 0.0 {
        let r = krita_pixel_rand01(x, y, seed ^ 0x51F1_5EAB);
        if !(density >= r) {
            return 0.0;
        }
    }
    out.clamp(0.0, 1.0)
}

// ============================================================================
// 5. Dynamic Sensors, KisCurveOption, KisPaintInformation, KisSpeedSmoother
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KritaSensorId {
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

impl KritaSensorId {
    pub fn from_str_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pressure" => Some(Self::Pressure),
            "speed" => Some(Self::Speed),
            "tiltelevation" | "tilt_elevation" => Some(Self::TiltElevation),
            "tiltdirection" | "tilt_direction" => Some(Self::TiltDirection),
            "drawingangle" | "drawing_angle" => Some(Self::DrawingAngle),
            "rotation" => Some(Self::Rotation),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KritaCurveMode {
    Multiply = 0,
    Add = 1,
    Max = 2,
    Min = 3,
    Difference = 4,
}

impl KritaCurveMode {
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

#[derive(Clone, Debug, PartialEq)]
pub struct KritaSensorConfig {
    pub sensor: KritaSensorId,
    pub enabled: bool,
    pub curve: KisCubicCurve,
    /// Optional parameter for Distance/Fade length (px) or DrawingAngle offset (deg).
    pub param: f64,
}

impl KritaSensorConfig {
    pub fn pressure(curve: KisCubicCurve) -> Self {
        Self {
            sensor: KritaSensorId::Pressure,
            enabled: true,
            curve,
            param: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KritaCurveOption {
    pub enabled: bool,
    pub use_curve: bool,
    pub strength_value: f64,
    pub curve_mode: KritaCurveMode,
    pub sensors: Vec<KritaSensorConfig>,
}

impl KritaCurveOption {
    pub fn disabled(strength_value: f64) -> Self {
        Self {
            enabled: false,
            use_curve: false,
            strength_value: strength_value.clamp(0.0, 1.0),
            curve_mode: KritaCurveMode::Multiply,
            sensors: Vec::new(),
        }
    }

    pub fn pressure_curve(curve: KisCubicCurve) -> Self {
        Self {
            enabled: true,
            use_curve: true,
            strength_value: 1.0,
            curve_mode: KritaCurveMode::Multiply,
            sensors: vec![KritaSensorConfig::pressure(curve)],
        }
    }

    pub fn pressure_linear() -> Self {
        Self::pressure_curve(KisCubicCurve::identity())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KritaPaintInfo {
    /// Hardware pressure after global tablet pressure curve (`0.0..=1.0`).
    pub pressure: f64,
    /// Normalized drawing speed from `KritaSpeedSmoother` (`0.0..=1.0`).
    pub drawing_speed: f64,
    /// Stylus X tilt in degrees (`[-60.0, 60.0]`).
    pub x_tilt_deg: f64,
    /// Stylus Y tilt in degrees (`[-60.0, 60.0]`).
    pub y_tilt_deg: f64,
    /// Stroke movement angle in radians (`[-PI, PI]`).
    pub drawing_angle_rad: f64,
    /// Barrel rotation in degrees (`[-180, 180]`).
    pub barrel_rotation_deg: f64,
    /// Cumulative stroke distance in pixels.
    pub stroke_distance_px: f64,
    /// Dab index within stroke (for Fade sensor).
    pub dab_index: u32,
    /// Per-dab deterministic random in `[0, 1]`.
    pub fuzzy_dab: f64,
    /// Per-stroke deterministic random in `[0, 1]`.
    pub fuzzy_stroke: f64,
    /// Canvas viewport rotation in degrees.
    pub canvas_rotation_deg: f64,
    pub canvas_mirrored_h: bool,
    pub canvas_mirrored_v: bool,
    pub is_hovering: bool,
}

/// Exact port of `KisPaintInformation::tiltElevation` (`kis_paint_information.cc:687-704`).
#[inline]
pub fn krita_tilt_elevation(x_tilt_deg: f64, y_tilt_deg: f64, max_x: f64, max_y: f64) -> f64 {
    let xt = (x_tilt_deg / max_x.max(1e-6)).clamp(-1.0, 1.0);
    let yt = (y_tilt_deg / max_y.max(1e-6)).clamp(-1.0, 1.0);
    let e = if xt.abs() > yt.abs() {
        (1.0 + yt * yt).sqrt()
    } else {
        (1.0 + xt * xt).sqrt()
    };
    let cos_alpha = ((xt * xt + yt * yt).sqrt() / e).clamp(-1.0, 1.0);
    let elevation = cos_alpha.acos(); // [0, PI/2]
    (elevation / FRAC_PI_2).clamp(0.0, 1.0)
}

/// Exact port of `KisPaintInformation::tiltDirection` (`kis_paint_information.cc:651-685`).
#[inline]
pub fn krita_tilt_direction(x_tilt_deg: f64, y_tilt_deg: f64, offset_deg: f64) -> f64 {
    let mut theta = if x_tilt_deg.abs() < 1e-6 && y_tilt_deg.abs() < 1e-6 {
        -FRAC_PI_2
    } else {
        (-x_tilt_deg).atan2(y_tilt_deg)
    };
    theta += offset_deg.to_radians();
    while theta > PI {
        theta -= TAU;
    }
    while theta < -PI {
        theta += TAU;
    }
    (theta / TAU + 0.5).clamp(0.0, 1.0)
}

#[inline]
fn wrap_unit(v: f64) -> f64 {
    let r = v.rem_euclid(1.0);
    if r >= 1.0 { 0.0 } else { r }
}

#[inline]
fn wrap_range(v: f64, min: f64, max: f64) -> f64 {
    let span = max - min;
    if span <= 0.0 {
        return min;
    }
    let mut r = (v - min) % span;
    if r < 0.0 {
        r += span;
    }
    min + r
}

#[inline]
fn eval_single_sensor(cfg: &KritaSensorConfig, info: &KritaPaintInfo) -> f64 {
    let raw = match cfg.sensor {
        KritaSensorId::Pressure => info.pressure.clamp(0.0, 1.0),
        KritaSensorId::Speed => info.drawing_speed.clamp(0.0, 1.0),
        KritaSensorId::TiltElevation => krita_tilt_elevation(info.x_tilt_deg, info.y_tilt_deg, 60.0, 60.0),
        KritaSensorId::TiltDirection => {
            -1.0 + 2.0 * krita_tilt_direction(info.x_tilt_deg, info.y_tilt_deg, cfg.param)
        }
        KritaSensorId::Rotation => (info.barrel_rotation_deg / 180.0).clamp(-1.0, 1.0),
        KritaSensorId::DrawingAngle => {
            let mut ret = 0.5 + info.drawing_angle_rad / TAU + cfg.param / 360.0;
            if ret > 1.0 {
                ret -= 1.0;
            }
            wrap_unit(ret)
        }
        KritaSensorId::Distance => {
            let len = if cfg.param > 1.0 { cfg.param } else { 30.0 };
            (info.stroke_distance_px / len).clamp(0.0, 1.0)
        }
        KritaSensorId::Fade => {
            let len = if cfg.param > 1.0 { cfg.param } else { 1000.0 };
            (info.dab_index as f64 / len).clamp(0.0, 1.0)
        }
        KritaSensorId::FuzzyDab => info.fuzzy_dab.clamp(0.0, 1.0),
        KritaSensorId::FuzzyStroke => info.fuzzy_stroke.clamp(0.0, 1.0),
    };

    if cfg.curve.is_identity() {
        return raw;
    }
    // Exact port of `KisDynamicSensor::parameter` (`KisDynamicSensor.cpp:35-51`)
    let scaled = if cfg.sensor.is_additive() {
        0.5 * (1.0 + raw)
    } else if cfg.sensor.is_absolute_rotation() {
        wrap_unit(raw + 0.5)
    } else {
        raw
    };
    let mapped = cfg.curve.eval_lut(scaled);
    if cfg.sensor.is_additive() {
        -1.0 + 2.0 * mapped
    } else if cfg.sensor.is_absolute_rotation() {
        wrap_unit(mapped + 0.5)
    } else {
        mapped
    }
}

struct CombinedSensorComponents {
    scaling: f64,
    has_scaling: bool,
    additive: f64,
    has_additive: bool,
    absolute_offset: f64,
    has_absolute_offset: bool,
}

fn combine_sensors(opt: &KritaCurveOption, info: &KritaPaintInfo) -> CombinedSensorComponents {
    let mut comp = CombinedSensorComponents {
        scaling: 1.0,
        has_scaling: false,
        additive: 0.0,
        has_additive: false,
        absolute_offset: 0.0,
        has_absolute_offset: false,
    };
    if !opt.use_curve {
        return comp;
    }
    let mut scaling_min = f64::INFINITY;
    let mut scaling_max = f64::NEG_INFINITY;
    for s in &opt.sensors {
        if !s.enabled {
            continue;
        }
        let v = eval_single_sensor(s, info);
        if s.sensor.is_additive() {
            comp.additive += v;
            comp.has_additive = true;
        } else if s.sensor.is_absolute_rotation() {
            comp.absolute_offset = v;
            comp.has_absolute_offset = true;
        } else {
            if !comp.has_scaling {
                comp.scaling = v;
                comp.has_scaling = true;
                scaling_min = v;
                scaling_max = v;
            } else {
                scaling_min = scaling_min.min(v);
                scaling_max = scaling_max.max(v);
                comp.scaling = match opt.curve_mode {
                    KritaCurveMode::Multiply => comp.scaling * v,
                    KritaCurveMode::Add => comp.scaling + v,
                    KritaCurveMode::Max => comp.scaling.max(v),
                    KritaCurveMode::Min => comp.scaling.min(v),
                    KritaCurveMode::Difference => scaling_max - scaling_min,
                };
            }
        }
    }
    comp
}

impl KritaCurveOption {
    /// Exact port of `KisCurveOption::computeSizeLikeValue` (`KisCurveOption.cpp:78-88`).
    pub fn compute_size_like_value(
        &self,
        info: &KritaPaintInfo,
        min_val: f64,
        max_val: f64,
        use_strength_value: bool,
    ) -> f64 {
        if !self.enabled {
            return max_val;
        }
        let constant = if use_strength_value {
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
        let real_scaling = if c.has_scaling { c.scaling } else { 1.0 };
        let real_additive = if c.has_additive {
            0.5 * (1.0 + c.additive)
        } else {
            1.0
        };
        (constant * offset * real_scaling * real_additive).clamp(min_val, max_val)
    }

    /// Exact port of `KisRotationOption::apply` + `KisCurveOption::computeRotationLikeValue`
    /// (`KisRotationOption.cpp:34-53`, `KisCurveOption.cpp:61-76`). Returns radians in `[0, 2*PI)`.
    pub fn compute_rotation_rad(&self, info: &KritaPaintInfo) -> f64 {
        if !self.enabled {
            return info.canvas_rotation_deg.to_radians().rem_euclid(TAU);
        }
        let c = combine_sensors(self, info);
        let normalized_base_angle = -info.canvas_rotation_deg / 360.0;
        let axes_flipped = info.canvas_mirrored_h != info.canvas_mirrored_v;
        let offset = if !c.has_absolute_offset {
            normalized_base_angle
        } else if axes_flipped {
            0.5 - c.absolute_offset
        } else {
            c.absolute_offset
        };
        let real_scaling = if c.has_scaling && !info.is_hovering {
            -1.0 + 2.0 * c.scaling
        } else {
            0.0
        };
        let real_additive = if c.has_additive { c.additive } else { 0.0 };
        let v = wrap_range(
            2.0 * offset + self.strength_value * (-real_scaling + real_additive),
            -1.0,
            1.0,
        );
        ((1.0 - v) * PI).rem_euclid(TAU)
    }
}

/// Exact port of Krita's `KisSpeedSmoother` (`libs/ui/tool/kis_speed_smoother.cpp:107-166`).
#[derive(Clone, Debug)]
pub struct KritaSpeedSmoother {
    history: Vec<(f64, f64)>, // (distance, timestamp_ms)
    time_diffs: Vec<f64>,     // rolling window of up to 200 dt samples for filtered rolling mean
    last_x: f64,
    last_y: f64,
    last_ts_ms: f64,
    last_speed: f64,
    initialized: bool,
}

impl Default for KritaSpeedSmoother {
    fn default() -> Self {
        Self::new()
    }
}

impl KritaSpeedSmoother {
    pub fn new() -> Self {
        Self {
            history: Vec::with_capacity(512),
            time_diffs: Vec::with_capacity(200),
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
        self.last_speed = 0.0;
        self.initialized = false;
    }

    /// Feed a new view-space pointer sample and return normalized `drawingSpeed` in `[0.0, 1.0]`.
    pub fn next_speed(&mut self, view_x: f64, view_y: f64, timestamp_ms: f64) -> f64 {
        if !self.initialized {
            self.last_x = view_x;
            self.last_y = view_y;
            self.last_ts_ms = timestamp_ms;
            self.last_speed = 0.0;
            self.initialized = true;
            return 0.0;
        }
        let dist = ((view_x - self.last_x).powi(2) + (view_y - self.last_y).powi(2)).sqrt();
        if dist < 1e-6 {
            return (self.last_speed / KRITA_SPEED_MAX_ALLOWED).clamp(0.0, 1.0);
        }
        let dt = (timestamp_ms - self.last_ts_ms).max(0.0);
        self.last_x = view_x;
        self.last_y = view_y;
        self.last_ts_ms = timestamp_ms;

        if self.history.len() >= 512 {
            self.history.remove(0);
        }
        self.history.push((dist, timestamp_ms));

        if dt > 0.0 && dt < 2000.0 {
            if self.time_diffs.len() >= 200 {
                self.time_diffs.remove(0);
            }
            self.time_diffs.push(dt);
        }

        // KisFilteredRollingMean(window=200, cutOff=0.8): drop top/bottom 10% outliers
        let avg_dt = if self.time_diffs.is_empty() {
            8.0
        } else {
            let mut sorted = self.time_diffs.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let n = sorted.len();
            let cut = ((n as f64) * 0.1).floor() as usize;
            let slice = if n > 2 * cut {
                &sorted[cut..n - cut]
            } else {
                &sorted[..]
            };
            let sum: f64 = slice.iter().sum();
            (sum / slice.len().max(1) as f64).max(0.5)
        };

        let mut total_dist = 0.0;
        let mut total_time = 0.0;
        let mut searched = 0usize;
        for &(d, _) in self.history.iter().rev() {
            total_dist += d;
            total_time += avg_dt;
            searched += 1;
            if searched > KRITA_SPEED_VALUE_SMOOTHING && total_dist > KRITA_SPEED_MIN_TRACKING_DIST {
                break;
            }
        }
        if total_time > 0.0 && total_dist > KRITA_SPEED_MIN_TRACKING_DIST {
            self.last_speed = total_dist / total_time;
        }
        (self.last_speed / KRITA_SPEED_MAX_ALLOWED).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kis_cubic_curve_basic5_size_and_flow_exact() {
        let size_c = KisCubicCurve::krita_basic5_size();
        assert!((size_c.value(0.0) - 0.0).abs() < 1e-6);
        assert!((size_c.value(0.35) - 0.1).abs() < 1e-6);
        assert!((size_c.value(1.0) - 1.0).abs() < 1e-6);
        // Natural cubic spline through (0,0), (0.35,0.1), (1,1) is strictly concave-up
        assert!(size_c.value(0.20) < 0.06);
        assert!(size_c.value(0.70) > 0.45 && size_c.value(0.70) < 0.65);

        let parsed = KisCubicCurve::parse_krita_str(&size_c.to_krita_string());
        assert!((parsed.eval_lut(0.35) - 0.1).abs() < 0.005);

        let flow_c = KisCubicCurve::krita_basic5_flow();
        assert!((flow_c.value(0.0) - 0.0).abs() < 1e-6);
        assert!((flow_c.value(0.0361991) - 0.266332).abs() < 1e-4);
        assert!((flow_c.value(0.0678731) - 0.994975).abs() < 1e-4);
        assert!((flow_c.value(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_kis_cubic_curve_corner_point_c0() {
        let c = KisCubicCurve::parse_krita_str("0,0;0.5,0.2@;1,1;");
        assert!((c.value(0.0) - 0.0).abs() < 1e-6);
        assert!((c.value(0.5) - 0.2).abs() < 1e-6);
        assert!((c.value(1.0) - 1.0).abs() < 1e-6);
        // Both sides of a corner with 3 points become straight segments!
        assert!((c.value(0.25) - 0.1).abs() < 1e-6);
        assert!((c.value(0.75) - 0.6).abs() < 1e-6);
    }

    #[test]
    fn test_krita_alpha_darken_creamy_wash_cap_and_flow() {
        // Wash cap at opacity=0.5, flow=1.0: repeated dabs must approach 0.5 and NEVER exceed 0.5
        let mut a = 0.0f32;
        let mut avg = 0.0f32;
        for _ in 0..20 {
            avg = krita_update_average_opacity(avg, 0.5);
            a = krita_alpha_darken_wash_alpha(a, 0.5, 0.5, 1.0, avg, true);
        }
        assert!((a - 0.5).abs() < 1e-3, "wash cap failed: a={a}");

        // Flow=0.2 builds up smoothly toward opacity=1.0 without overshooting
        let a1 = krita_alpha_darken_wash_alpha(0.0, 1.0, 1.0, 0.2, 1.0, true);
        assert!((a1 - 0.2).abs() < 1e-5);
        let a2 = krita_alpha_darken_wash_alpha(a1, 1.0, 1.0, 0.2, 1.0, true);
        assert!((a2 - 0.36).abs() < 1e-5);
    }

    #[test]
    fn test_krita_auto_spacing_exact() {
        assert!((krita_calc_auto_spacing(40.0, 0.8) - (0.8 * 40.0f32.sqrt())).abs() < 1e-5);
        assert!((krita_calc_auto_spacing(0.5, 0.8) - 0.4).abs() < 1e-5);
        let (sx, sy) = krita_effective_spacing_2d(0.5, 0.5, true, 0.8, 0.1, false, 1.0);
        assert_eq!(sx, 0.5);
        assert_eq!(sy, 0.5);
    }

    #[test]
    fn test_krita_circle_mask_supersampling_and_aa() {
        let m40 = KritaCircleMask::new(40.0, 1.0, 1.0, 1.0, 1.0, 2, true);
        assert_eq!(m40.supersample, 1);
        assert_eq!(m40.coverage_at_point(0.0, 0.0), 1.0);
        assert_eq!(m40.coverage_at_point(20.5, 0.0), 0.0);
        let edge = m40.coverage_at_point(19.5, 0.0);
        assert!(edge > 0.1 && edge < 0.9, "edge AA should be smooth: {edge}");

        let m5 = KritaCircleMask::new(5.0, 1.0, 1.0, 1.0, 1.0, 2, true);
        assert_eq!(m5.supersample, 3);
        let m05 = KritaCircleMask::new(0.5, 1.0, 1.0, 1.0, 1.0, 2, true);
        assert_eq!(m05.supersample, 6);
    }

    #[test]
    fn test_krita_tilt_elevation_and_direction() {
        assert!((krita_tilt_elevation(0.0, 0.0, 60.0, 60.0) - 1.0).abs() < 1e-6);
        assert!((krita_tilt_elevation(60.0, 0.0, 60.0, 60.0) - 0.0).abs() < 1e-6);
        assert!((krita_tilt_direction(0.0, 0.0, 0.0) - 0.25).abs() < 1e-6);
    }
}
