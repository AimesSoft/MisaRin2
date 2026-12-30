use super::CURVE_LUT_SIZE;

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

