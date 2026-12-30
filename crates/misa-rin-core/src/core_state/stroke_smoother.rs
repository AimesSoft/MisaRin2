//! Cubic Hermite/Bezier stroke smoothing state and brush dab chord sampling math.

use super::*;

/// Sample point buffered by the 3-point cubic Bezier tangent smoother.
#[derive(Clone, Copy, Debug)]
pub(super) struct CubicSmoothSample {
    pub(super) pos: Point2,
    pub(super) radius: f32,
    pub(super) timestamp_ms: f64,
    pub(super) pressure: f64,
    pub(super) speed: f64,
    pub(super) tilt_x: f64,
    pub(super) tilt_y: f64,
    pub(super) barrel_rotation_deg: f64,
}

/// Per-stroke interactive smoothing & timestamp continuity state owned by `CoreState`.
#[derive(Clone, Debug, Default)]
pub(crate) struct ActiveStrokeSmootherState {
    /// Smoothed last valid positive delta-time (ms) to avoid 16ms jumps on `raw_dt <= 0.0`.
    pub(super) last_valid_dt_ms: f64,
    /// Monotonically advancing effective timestamp (ms) for stable cubic tangents.
    pub(super) effective_ts_ms: f64,
    /// Last raw mouse position accepted past the spatial stair-step gate (`zoom >= 1.0`).
    pub(super) last_accepted_raw_pos: Option<Point2>,
    /// Deferred mouse position suppressed below the stair-step threshold (flushed on `POINTER_UP`).
    pub(super) pending_mouse_pos: Option<Point2>,
    /// 3-point cubic tangent state (`older -> previous -> current`).
    pub(super) smooth_older: Option<CubicSmoothSample>,
    pub(super) smooth_previous: Option<CubicSmoothSample>,
    pub(super) smooth_prev_tangent: Point2,
    /// C1 monotone PCHIP radius slope (dr / ds) at `smooth_older` for kink-free width curves.
    pub(super) smooth_prev_r_slope: f32,
    pub(super) smooth_have_tangent: bool,
    /// True for `Pen` / `Eraser` when `!params.snap_to_pixel`.
    pub(super) cubic_enabled: bool,
    /// True when the stroke originated from plain `DEVICE_MOUSE` without simulated pressure.
    pub(super) is_mouse: bool,
    /// Fixed-alpha low-pass filter for raw mouse samples when zoomed out (`< 1:1`)
    /// with stabilizer disabled. Keeps tablet strokes untouched and avoids
    /// double-filtering when the stabilizer is active.
    pub(super) mouse_filter_enabled: bool,
    pub(super) mouse_filter_pos: Option<Point2>,
}

impl ActiveStrokeSmootherState {
    pub(super) fn begin(&mut self, pos: Point2, radius: f32, cubic_enabled: bool, is_mouse: bool) {
        self.last_valid_dt_ms = 0.0;
        // Sub-tick interpolation produces fractional milliseconds. Keep the
        // fitting clock relative to pen-down: adding these to a system uptime
        // or wall clock would round identical packet sequences differently.
        self.effective_ts_ms = 0.0;
        self.last_accepted_raw_pos = Some(pos);
        self.pending_mouse_pos = None;
        self.smooth_older = None;
        self.smooth_previous = Some(CubicSmoothSample {
            pos,
            radius,
            timestamp_ms: self.effective_ts_ms,
            pressure: 1.0,
            speed: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            barrel_rotation_deg: 0.0,
        });
        self.smooth_prev_tangent = Point2::ZERO;
        self.smooth_prev_r_slope = 0.0;
        self.smooth_have_tangent = false;
        self.cubic_enabled = cubic_enabled;
        self.is_mouse = is_mouse;
        self.mouse_filter_enabled = false;
        self.mouse_filter_pos = None;
    }

    pub(super) fn reset(&mut self) {
        self.last_valid_dt_ms = 0.0;
        self.effective_ts_ms = 0.0;
        self.last_accepted_raw_pos = None;
        self.pending_mouse_pos = None;
        self.smooth_older = None;
        self.smooth_previous = None;
        self.smooth_prev_tangent = Point2::ZERO;
        self.smooth_prev_r_slope = 0.0;
        self.smooth_have_tangent = false;
        self.cubic_enabled = false;
        self.is_mouse = false;
        self.mouse_filter_enabled = false;
        self.mouse_filter_pos = None;
    }

    pub(super) fn enable_mouse_filter(&mut self) {
        // Seed on the first move instead of pointer-down so the live tip
        // reaches the first reported contact exactly, without a start-up lag.
        self.mouse_filter_enabled = true;
        self.mouse_filter_pos = None;
    }

    pub(super) fn disable_mouse_filter(&mut self) {
        self.mouse_filter_enabled = false;
        self.mouse_filter_pos = None;
    }

    pub(super) fn filter_mouse_position(&mut self, pos: Point2) -> Point2 {
        if !self.mouse_filter_enabled {
            return pos;
        }
        // Filtering starts from the second sample of the stroke. The first
        // move establishes the actual motion anchor at the raw contact, so
        // quick initial moves never trail behind the pointer.
        let Some(prev) = self.mouse_filter_pos else {
            self.mouse_filter_pos = Some(pos);
            return pos;
        };
        if !pos.x.is_finite() || !pos.y.is_finite() || !prev.x.is_finite() || !prev.y.is_finite() {
            self.mouse_filter_pos = Some(pos);
            return pos;
        }
        // Per-sample low-pass, independent of timestamps, zoom and raw step
        // size. Scaling alpha by step size turns quantized ticks into visible
        // waves; making it time-based breaks pixel-identical replay at a
        // different packet cadence. A fixed sample alpha smooths the dense
        // mouse path without either wobble.
        const MOUSE_FILTER_ALPHA: f64 = 0.55;
        let alpha = MOUSE_FILTER_ALPHA;
        let smoothed = Point2::new(
            prev.x + (pos.x - prev.x) * alpha,
            prev.y + (pos.y - prev.y) * alpha,
        );
        self.mouse_filter_pos = Some(smoothed);
        smoothed
    }
}

/// Fritsch-Carlson monotone-preserving C1 interior radius slope (`dr / ds`) across three samples.
#[inline]
pub(super) fn pchip_radius_slope(r0: f32, r1: f32, r2: f32, h0: f32, h1: f32) -> f32 {
    if h0 <= 1.0e-4 || h1 <= 1.0e-4 {
        return 0.0;
    }
    let d0 = (r1 - r0) / h0;
    let d1 = (r2 - r1) / h1;
    if d0 * d1 <= 0.0 {
        return 0.0;
    }
    let w1 = 2.0 * h1 + h0;
    let w2 = h1 + 2.0 * h0;
    let denom = (w1 / d0) + (w2 / d1);
    if !denom.is_finite() || denom.abs() <= 1.0e-9 {
        0.0
    } else {
        (w1 + w2) / denom
    }
}

/// Clamp Hermite endpoint slopes to satisfy the Fritsch-Carlson strict monotonicity guarantee
/// (zero overshoot, zero negative dip, C1 smooth shoulder transitions).
#[inline]
pub(super) fn clamp_monotone_hermite_slopes(
    r0: f32,
    r1: f32,
    h: f32,
    mut m0: f32,
    mut m1: f32,
) -> (f32, f32) {
    if h <= 1.0e-4 {
        return (0.0, 0.0);
    }
    let d = (r1 - r0) / h;
    if d.abs() <= 1.0e-6 {
        return (0.0, 0.0);
    }
    if m0 * d <= 0.0 {
        m0 = 0.0;
    }
    if m1 * d <= 0.0 {
        m1 = 0.0;
    }
    let a = m0 / d;
    let b = m1 / d;
    let mag_sq = a * a + b * b;
    if mag_sq > 9.0 {
        let tau = 3.0 / mag_sq.sqrt();
        m0 = tau * a * d;
        m1 = tau * b * d;
    }
    (m0, m1)
}

#[inline]
pub(crate) fn eval_cubic_hermite_radius(r0: f32, r1: f32, m0: f32, m1: f32, h: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    let r = h00 * r0 + h10 * (m0 * h) + h01 * r1 + h11 * (m1 * h);
    let lo = r0.min(r1);
    let hi = r0.max(r1);
    r.clamp(lo, hi)
}

#[inline]
pub(super) fn cubic_tangent_between(a: CubicSmoothSample, b: CubicSmoothSample) -> Point2 {
    let dt_ms = (b.timestamp_ms - a.timestamp_ms).max(1.0);
    Point2::new((b.pos.x - a.pos.x) / dt_ms, (b.pos.y - a.pos.y) / dt_ms)
}

#[inline]
pub(super) fn cubic_tangent_is_zero(t: Point2) -> bool {
    if !t.x.is_finite() || !t.y.is_finite() {
        return true;
    }
    t.x.abs() <= 1.0e-6 && t.y.abs() <= 1.0e-6
}

#[inline]
pub(crate) fn cubic_bezier_point(p0: Point2, p1: Point2, p2: Point2, p3: Point2, t: f64) -> Point2 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    Point2::new(
        uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y,
    )
}

pub(super) fn cubic_bezier_length_approx(p0: Point2, p1: Point2, p2: Point2, p3: Point2) -> f64 {
    const STEPS: usize = 8;
    let mut length = 0.0;
    let mut prev = p0;
    for i in 1..=STEPS {
        let t = i as f64 / STEPS as f64;
        let curr = cubic_bezier_point(p0, p1, p2, p3, t);
        length += prev.distance(curr);
        prev = curr;
    }
    length
}

pub(super) fn line_intersection_unbounded(
    a1: Point2,
    a2: Point2,
    b1: Point2,
    b2: Point2,
) -> Option<Point2> {
    let r = Point2::new(a2.x - a1.x, a2.y - a1.y);
    let s = Point2::new(b2.x - b1.x, b2.y - b1.y);
    let denom = r.x * s.y - r.y * s.x;
    if denom.abs() <= 1.0e-6 {
        return None;
    }
    let u = Point2::new(b1.x - a1.x, b1.y - a1.y);
    let t = (u.x * s.y - u.y * s.x) / denom;
    Some(Point2::new(a1.x + t * r.x, a1.y + t * r.y))
}

pub(super) fn line_intersection_bounded(
    a1: Point2,
    a2: Point2,
    b1: Point2,
    b2: Point2,
) -> Option<Point2> {
    let r = Point2::new(a2.x - a1.x, a2.y - a1.y);
    let s = Point2::new(b2.x - b1.x, b2.y - b1.y);
    let denom = r.x * s.y - r.y * s.x;
    if denom.abs() <= 1.0e-6 {
        return None;
    }
    let u = Point2::new(b1.x - a1.x, b1.y - a1.y);
    let t = (u.x * s.y - u.y * s.x) / denom;
    let v = (u.x * r.y - u.y * r.x) / denom;
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&v) {
        return None;
    }
    Some(Point2::new(a1.x + t * r.x, a1.y + t * r.y))
}

pub(super) fn point_on_line(start: Point2, end: Point2, length: f64) -> Point2 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= 1.0e-6 {
        return start;
    }
    let t = length / dist;
    Point2::new(start.x + dx * t, start.y + dy * t)
}

/// Velocity/length-damped cubic Bezier control handles from endpoint tangents.
pub(super) fn bezier_controls_from_tangents(
    p0: Point2,
    p3: Point2,
    t1: Point2,
    t2: Point2,
) -> (Point2, Point2) {
    let seg_len = p0.distance(p3);
    let max_reach = (seg_len * 2.0).max(1.0);
    let control_dir1 = Point2::new(p0.x + t1.x, p0.y + t1.y);
    let control_dir2 = Point2::new(p3.x - t2.x, p3.y - t2.y);

    let (control_target1, control_target2) =
        if line_intersection_bounded(control_dir1, control_dir2, p0, p3).is_some() {
            let control_length = seg_len * 0.5;
            (
                point_on_line(p0, control_dir1, control_length),
                point_on_line(p3, control_dir2, control_length),
            )
        } else if let Some(intersection) =
            line_intersection_unbounded(p0, control_dir1, p3, control_dir2).filter(|p| {
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.distance(p0) <= max_reach
                    && p.distance(p3) <= max_reach
            })
        {
            (intersection, intersection)
        } else {
            let control_length = seg_len * 0.5;
            (
                point_on_line(p0, control_dir1, control_length),
                point_on_line(p3, control_dir2, control_length),
            )
        };

    let mut coeff = 0.8;
    let mut v1 = (t1.x * t1.x + t1.y * t1.y).sqrt();
    let mut v2 = (t2.x * t2.x + t2.y * t2.y).sqrt();
    if v1 <= 0.0 {
        v1 = 1.0e-6;
    }
    if v2 <= 0.0 {
        v2 = 1.0e-6;
    }
    let mut similarity = (v1 / v2).min(v2 / v1);
    if similarity < 0.5 {
        similarity = 0.5;
    }
    coeff *= 1.0 - (similarity - 0.8).max(0.0);

    if v1 > v2 {
        let control1 = Point2::new(
            p0.x * (1.0 - coeff) + control_target1.x * coeff,
            p0.y * (1.0 - coeff) + control_target1.y * coeff,
        );
        coeff *= similarity;
        let control2 = Point2::new(
            p3.x * (1.0 - coeff) + control_target2.x * coeff,
            p3.y * (1.0 - coeff) + control_target2.y * coeff,
        );
        (control1, control2)
    } else {
        let control2 = Point2::new(
            p3.x * (1.0 - coeff) + control_target2.x * coeff,
            p3.y * (1.0 - coeff) + control_target2.y * coeff,
        );
        coeff *= similarity;
        let control1 = Point2::new(
            p0.x * (1.0 - coeff) + control_target1.x * coeff,
            p0.y * (1.0 - coeff) + control_target1.y * coeff,
        );
        (control1, control2)
    }
}

/// Evaluate per-dab HSV color jitter when `color_dynamics_enabled` and any jitter or HSV
/// sensor channel is active; returns `None` (zero allocation) otherwise.
#[inline]
pub(super) fn eval_dab_color_if_enabled(
    session: &ActiveStrokeSession,
    info: &StrokeSampleInfo,
    params: BrushDrawParams,
    base_color_argb: u32,
) -> Option<u32> {
    if !params.color_dynamics_enabled {
        return None;
    }
    let dyn_k = &session.brush_dynamics;
    let has_hsv = params.hue_jitter > 1e-6
        || params.saturation_jitter > 1e-6
        || params.value_jitter > 1e-6
        || dyn_k.hue.enabled
        || dyn_k.saturation.enabled
        || dyn_k.value.enabled;
    if !has_hsv {
        return None;
    }
    let h_amp = if params.hue_jitter > 1e-6 {
        params.hue_jitter as f64
    } else if dyn_k.hue.enabled {
        1.0
    } else {
        0.0
    };
    let s_amp = if params.saturation_jitter > 1e-6 {
        params.saturation_jitter as f64
    } else if dyn_k.saturation.enabled {
        1.0
    } else {
        0.0
    };
    let v_amp = if params.value_jitter > 1e-6 {
        params.value_jitter as f64
    } else if dyn_k.value.enabled {
        1.0
    } else {
        0.0
    };
    let info_h = StrokeSampleInfo {
        fuzzy_dab: pixel_rand01(session.seed, session.dab_index, 0x517C_C1B7) as f64,
        ..*info
    };
    let info_s = StrokeSampleInfo {
        fuzzy_dab: pixel_rand01(session.seed, session.dab_index, 0x6C62_272E) as f64,
        ..*info
    };
    let info_v = StrokeSampleInfo {
        fuzzy_dab: pixel_rand01(session.seed, session.dab_index, 0x94D0_49BB) as f64,
        ..*info
    };
    let dh = (dyn_k.eval_hue_delta(&info_h, h_amp) * 180.0) as f32;
    let ds = dyn_k.eval_saturation_delta(&info_s, s_amp) as f32;
    let dv = dyn_k.eval_value_delta(&info_v, v_amp) as f32;
    Some(apply_hsv_jitter(base_color_argb, dh, ds, dv))
}

/// Construct a single evaluated `BrushDab` (and optional per-dab HSV jitter color) at `(x, y)`
/// using all 11 dynamics sensor channels including Barrel Rotation, Scatter dynamics, and HSV jitter.
#[allow(clippy::too_many_arguments)]
pub(super) fn make_brush_dab_for_session(
    session: &mut ActiveStrokeSession,
    x: f32,
    y: f32,
    diameter: f32,
    pressure: f64,
    speed: f64,
    tilt_x: f64,
    tilt_y: f64,
    barrel_rotation_deg: f64,
    drawing_angle_rad: f64,
    canvas_rot_deg: f64,
    params: BrushDrawParams,
    base_color_argb: u32,
) -> (BrushDab, Option<u32>) {
    session.seed = session.seed.wrapping_add(1);
    session.dab_index = session.dab_index.wrapping_add(1);
    let fuzzy_dab = pixel_rand01(session.seed, session.dab_index, 0x9E37_79B1) as f64;
    let info = StrokeSampleInfo {
        pressure: pressure.clamp(0.0, 1.0),
        drawing_speed: speed.clamp(0.0, 1.0),
        x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
        y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
        drawing_angle_rad,
        barrel_rotation_deg: if barrel_rotation_deg.is_finite() {
            barrel_rotation_deg
        } else {
            0.0
        },
        stroke_distance_px: session.stroke_distance_px,
        dab_index: session.dab_index,
        fuzzy_dab,
        fuzzy_stroke: session.fuzzy_stroke,
        canvas_rotation_deg: canvas_rot_deg,
        ..StrokeSampleInfo::default()
    };
    let dab_opacity = session.brush_dynamics.eval_opacity(&info, 1.0) as f32;
    let dab_flow = session.brush_dynamics.eval_flow(&info, params.flow) as f32;
    let dab_softness = session.brush_dynamics.eval_softness(&info) as f32;
    let dab_ratio = session
        .brush_dynamics
        .eval_ratio(&info, params.ratio as f64) as f32;
    let mut rot_rad = if session.brush_dynamics.rotation.enabled {
        session.brush_dynamics.eval_rotation_rad(&info) as f32
    } else if params.smooth_rotation {
        drawing_angle_rad as f32
    } else {
        0.0f32
    };
    if params.random_rotation && params.rotation_jitter > 0.0001 {
        let r_rand = pixel_rand01(session.seed, session.dab_index, 0x7F4A_7C15);
        rot_rad += (r_rand - 0.5) * std::f32::consts::TAU * params.rotation_jitter;
    }
    let (mut sx, mut sy) = (x, y);
    let eff_scatter = if session.brush_dynamics.scatter.enabled {
        session
            .brush_dynamics
            .eval_scatter(&info, params.scatter as f64) as f32
    } else {
        params.scatter
    };
    if eff_scatter > 0.0001 {
        let scatter_r = (diameter * 0.5) * eff_scatter * 2.0;
        let a_rand =
            pixel_rand01(session.seed, session.dab_index, 0x3C6E_F372) * std::f32::consts::TAU;
        let d_rand = pixel_rand01(session.seed, session.dab_index, 0xBB67_AE85).sqrt() * scatter_r;
        sx += a_rand.cos() * d_rand;
        sy += a_rand.sin() * d_rand;
    }
    let dab_color = eval_dab_color_if_enabled(session, &info, params, base_color_argb);
    let dab = BrushDab {
        x: sx,
        y: sy,
        diameter: diameter.max(0.04),
        ratio: dab_ratio,
        hfade: params.hfade,
        vfade: params.vfade,
        softness: dab_softness,
        spikes: params.spikes,
        opacity: dab_opacity,
        flow: dab_flow,
        rot_sin: rot_rad.sin(),
        rot_cos: rot_rad.cos(),
        density: params.density,
        randomness: params.randomness,
        seed: session.seed,
    };
    (dab, dab_color)
}

/// Walk exact arc-length residual spacing along `(ax, ay) -> (bx, by)` using
/// `directional_spacing` (Auto Spacing or Manual Spacing + dynamic Spacing channel)
/// and push evaluated `BrushDab`s (plus optional HSV colors).
#[allow(clippy::too_many_arguments)]
pub(super) fn sample_brush_dabs_along_chord(
    session: &mut ActiveStrokeSession,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    r0: f32,
    r1: f32,
    p0: f64,
    p1: f64,
    spd0: f64,
    spd1: f64,
    tx0: f64,
    tx1: f64,
    ty0: f64,
    ty1: f64,
    br0: f64,
    br1: f64,
    canvas_rot_deg: f64,
    params: BrushDrawParams,
    base_color_argb: u32,
    residual: &mut f32,
) {
    let dx = bx - ax;
    let dy = by - ay;
    let dist = (dx * dx + dy * dy).sqrt();
    if !dist.is_finite() || dist <= 1.0e-5 {
        return;
    }
    let mut carry = if residual.is_finite() && *residual >= 0.0 {
        *residual
    } else {
        0.0
    };
    // Every directional spacing is at least MIN_DISTANCE_SPACING.
    // Dense input often splits a single dab interval into several chords.
    // Preserve the exact subtraction and strict comparison of the full walk.
    if MIN_DISTANCE_SPACING - carry > dist {
        *residual = carry + dist;
        return;
    }
    let angle = (dy as f64).atan2(dx as f64);
    let (sin, cos) = if params.isotropic_spacing || params.ratio == 1.0 {
        (0.0, 1.0)
    } else {
        ((angle as f32).sin(), (angle as f32).cos())
    };
    let mut traveled = 0.0f32;
    let mut guard = 0u32;
    let base_diam = (session.base_radius * 2.0) as f32;
    while traveled < dist && guard < 4096 {
        guard += 1;
        let t_cur = (traveled / dist).clamp(0.0, 1.0) as f64;
        let cur_info = StrokeSampleInfo {
            pressure: (p0 + (p1 - p0) * t_cur).clamp(0.0, 1.0),
            drawing_speed: (spd0 + (spd1 - spd0) * t_cur).clamp(0.0, 1.0),
            x_tilt_deg: ((tx0 + (tx1 - tx0) * t_cur) * 90.0).clamp(-60.0, 60.0),
            y_tilt_deg: ((ty0 + (ty1 - ty0) * t_cur) * 90.0).clamp(-60.0, 60.0),
            drawing_angle_rad: angle,
            barrel_rotation_deg: br0 + (br1 - br0) * t_cur,
            stroke_distance_px: session.stroke_distance_px,
            dab_index: session.dab_index,
            fuzzy_dab: 0.5,
            fuzzy_stroke: session.fuzzy_stroke,
            canvas_rotation_deg: canvas_rot_deg,
            ..StrokeSampleInfo::default()
        };
        let d_cur = if session.pressure_source.enabled() {
            (base_diam * session.brush_dynamics.eval_size(&cur_info) as f32).max(0.04)
        } else {
            ((r0 + (r1 - r0) * (t_cur as f32)).max(0.02)) * 2.0
        };
        let (eff_manual_spacing, eff_extra_scale) = if session.brush_dynamics.spacing.enabled {
            if params.use_auto_spacing {
                (
                    params.spacing,
                    session
                        .brush_dynamics
                        .eval_spacing(&cur_info, 1.0)
                        .clamp(0.02, 2.5) as f32,
                )
            } else {
                (
                    session
                        .brush_dynamics
                        .eval_spacing(&cur_info, params.spacing as f64)
                        .clamp(0.02, 2.5) as f32,
                    1.0,
                )
            }
        } else {
            (params.spacing, 1.0)
        };
        let step = directional_spacing(
            d_cur,
            d_cur * params.ratio,
            params.use_auto_spacing,
            params.auto_spacing_coeff,
            eff_manual_spacing,
            params.isotropic_spacing,
            eff_extra_scale,
            dx,
            dy,
            sin,
            cos,
        );
        let need = (step - carry).max(0.0);
        if traveled + need > dist {
            carry += dist - traveled;
            break;
        }
        traveled += need;
        carry = 0.0;
        session.stroke_distance_px += need as f64;
        let t = (traveled / dist).clamp(0.0, 1.0) as f64;
        let tf = t as f32;
        let px = ax + dx * tf;
        let py = ay + dy * tf;
        let pr = p0 + (p1 - p0) * t;
        let sp = spd0 + (spd1 - spd0) * t;
        let tx = tx0 + (tx1 - tx0) * t;
        let ty = ty0 + (ty1 - ty0) * t;
        let br = br0 + (br1 - br0) * t;
        let dab_diam = if session.pressure_source.enabled() {
            let dab_info = StrokeSampleInfo {
                pressure: pr.clamp(0.0, 1.0),
                drawing_speed: sp.clamp(0.0, 1.0),
                x_tilt_deg: (tx * 90.0).clamp(-60.0, 60.0),
                y_tilt_deg: (ty * 90.0).clamp(-60.0, 60.0),
                drawing_angle_rad: angle,
                barrel_rotation_deg: br,
                stroke_distance_px: session.stroke_distance_px,
                dab_index: session.dab_index,
                fuzzy_dab: 0.5,
                fuzzy_stroke: session.fuzzy_stroke,
                canvas_rotation_deg: canvas_rot_deg,
                ..StrokeSampleInfo::default()
            };
            (base_diam * session.brush_dynamics.eval_size(&dab_info) as f32).max(0.04)
        } else {
            ((r0 + (r1 - r0) * tf).max(0.02)) * 2.0
        };
        let (dab, dab_col) = make_brush_dab_for_session(
            session,
            px,
            py,
            dab_diam,
            pr,
            sp,
            tx,
            ty,
            br,
            angle,
            canvas_rot_deg,
            params,
            base_color_argb,
        );
        session.scratch_dabs.push(dab);
        if let Some(col) = dab_col {
            session.scratch_colors.push(col);
        }
        if traveled + MIN_DISTANCE_SPACING > dist && guard < 4096 {
            carry = dist - traveled;
            break;
        }
    }
    *residual = carry;
}
