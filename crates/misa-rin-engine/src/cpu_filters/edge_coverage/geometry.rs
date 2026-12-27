pub(super) const AXES: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];
pub(super) const LOCAL_RADIUS: usize = 14;
const REACH: i32 = 32;
const RINGS: usize = 22;
const EDGE: usize = 42;
const SPAN: usize = 10;
pub(super) type Features = [f32; RINGS + EDGE];

// A 90-degree turn or reflection just permutes the samples within a ring.
// Store counts per symmetry orbit plus magnitudes of its first two moments.
// These separate a single edge, a narrow strip and a corner of equal area.
pub(super) fn describe(
    differs: impl Fn(i32, i32) -> bool,
    trace_differs: impl Fn(i32, i32) -> bool,
) -> (Features, f32, (i32, i32)) {
    let mut features = [0.; RINGS + EDGE];
    let mut n = 0;
    let mut normal = (0, 0);
    for r in 1i32..=4 {
        let mut counts = [0; 5];
        let (mut x, mut y, mut xx_yy, mut xy) = (0, 0, 0, 0);
        for t in -r..r {
            // Quarter turns negate the second moment. Opposite samples
            // cancel in the first, so all four share the same products.
            let a = differs(t, -r) as i32;
            let b = differs(r, t) as i32;
            let c = differs(-t, r) as i32;
            let d = differs(-r, -t) as i32;
            counts[t.unsigned_abs() as usize] += a + b + c + d;
            x += t * (a - c) + r * (b - d);
            y += r * (c - a) + t * (b - d);
            let parity = a + c - b - d;
            xx_yy += (t * t - r * r) * parity;
            xy -= 2 * t * r * parity;
        }
        for (i, &v) in counts[..=r as usize].iter().enumerate() {
            features[n] = v as f32 / if i == 0 || i == r as usize { 4. } else { 8. };
            n += 1;
        }
        if r == 3 {
            normal = (x, y);
        }
        features[13 + r as usize] = ((x * x + y * y) as f32).sqrt() / (3 * r * r) as f32;
        features[17 + r as usize] =
            ((xx_yy * xx_yy + xy * xy) as f32).sqrt() / (3 * r * r * r) as f32;
    }

    // Sum opposite directions first. This gives an identical floating-point
    // addition order even when a quarter turn swaps the axes at a junction.
    let mut activity: f32 = if features[0] == 0. { 1. } else { 0. };
    for pair in AXES.as_chunks::<2>().0 {
        let mut edge = [0.; EDGE];
        for &(a, b) in pair {
            if differs(a, b) {
                activity = activity.max(describe_edge(&differs, &trace_differs, a, b, &mut edge));
            }
        }
        for (slot, value) in features[RINGS..].iter_mut().zip(edge) {
            *slot += value;
        }
    }
    (features, activity, normal)
}

// Shallow slopes can have steps much farther apart than the local rings.
// Trace both ends of each grid edge. At opposite turns, interpolate
// between the two half-pixel crossings. At like turns fit a rounded peak.
fn describe_edge(
    differs: impl Fn(i32, i32) -> bool,
    trace_differs: impl Fn(i32, i32) -> bool,
    a: i32,
    b: i32,
    edge: &mut [f32; EDGE],
) -> f32 {
    let trace = |sign| {
        for j in 1..=192 {
            let (u, v) = (-b * sign * j, a * sign * j);
            let inner = trace_differs(u, v);
            let outer = trace_differs(u + a, v + b);
            if inner || !outer {
                let turn = match (inner, outer) {
                    (true, true) => -1.,
                    (false, false) => 1.,
                    _ => 0.,
                };
                let step = if inner {
                    !trace_differs(u - a, v - b)
                } else {
                    trace_differs(u + 2 * a, v + 2 * b)
                };
                let offset = if j > REACH {
                    (REACH as f32 + 0.5, 0.)
                } else {
                    (j as f32 - 0.5, turn)
                };
                return (offset.0, offset.1, step);
            }
        }
        (REACH as f32 + 0.5, 0., false)
    };
    let (l, ls, left_step) = trace(1);
    let (r, rs, right_step) = trace(-1);
    let activity = if left_step || right_step {
        1.
    } else {
        (2. - l.min(r)).clamp(0., 1.)
    };
    let t = (l - r) / (l + r);
    let shift = if ls == rs {
        ls * t * t
    } else if ls == 0. || rs == 0. {
        (ls + rs) * (1. - l.min(r) / (REACH as f32 + 0.5)).powi(2)
    } else {
        rs * t
    };
    let depth = |s, start| {
        (1..LOCAL_RADIUS as i32)
            .find(|&j| differs(a * (start + s * j), b * (start + s * j)) != (start != 0))
            .unwrap_or(LOCAL_RADIUS as i32) as f32
    };
    let inside = depth(-1, 0);
    let outside = depth(1, 1);
    let span = (l + r).min(20.) * 0.05;
    let slope = 1. / (l + r);
    // Walk the same boundary for up to ten columns in both directions.
    // Paired heights give the even (curvature) component and a
    // least-squares slope without choosing a preferred direction.
    let heights = |sign: i32| {
        let mut k = 0;
        let mut heights = [0; SPAN];
        let mut valid = 0;
        for j in 1..=SPAN as i32 {
            let (u, v) = (-b * sign * j, a * sign * j);
            let side = |step| differs(u + a * step, v + b * step);
            if side(k) {
                if side(k - 1) {
                    break;
                }
                k -= 1;
            } else if !side(k + 1) {
                if !side(k + 2) {
                    break;
                }
                k += 1;
            }
            heights[j as usize - 1] = k;
            valid += 1;
        }
        (heights, valid)
    };
    let (la, ln) = heights(1);
    let (ra, rn) = heights(-1);
    let common = ln.min(rn);
    let curve = curve_features(&la, &ra, common);
    let extra = phase_features(&la, ln, &ra, rn, inside, outside);
    let stats = [
        shift,
        shift.abs(),
        shift * shift,
        slope,
        span,
        shift * span,
        ls * rs,
        1. / inside,
        1. / outside,
        inside / 14.,
        outside / 14.,
        shift / inside,
        shift / outside,
        shift * slope,
        curve[0],
        curve[1],
        curve[2],
        curve[3],
        curve[4],
        curve[5],
        curve[6],
        curve[7],
    ];
    for (acc, value) in edge.iter_mut().zip(stats.into_iter().chain(extra)) {
        *acc += value;
    }
    activity
}

fn curve_features(la: &[i32; SPAN], ra: &[i32; SPAN], common: usize) -> [f32; 8] {
    let both = common.min(6);
    let mut curve = [0.; 8];
    if both > 0 {
        let mut height_sum = 0;
        let mut grad = 0;
        for i in 0..both {
            let sum = la[i] + ra[i];
            height_sum += sum;
            grad += (la[i] - ra[i]) * (i + 1) as i32;
            if i < 3 {
                curve[i] = sum as f32 / 3.;
            }
        }
        let denom = both as f32;
        curve[3] = (height_sum as f32) / (2. * denom);
        curve[4] = (grad.abs() as f32) * 3. / (denom * (denom + 1.) * (2. * denom + 1.));
        curve[5] = denom / 6.;
        curve[6] = curve[3] * curve[4];
        curve[7] = curve[3] * curve[5];
    }

    curve
}

// Refine subpixel phase over a longer run. A hard sample at
// height h constrains the continuous contour to [h-0.5,h+0.5].
// Intersect the projected intervals in a least-squares frame.
// Also fit a quadratic to separate the centre from its curvature.
fn phase_features(
    la: &[i32; SPAN],
    ln: usize,
    ra: &[i32; SPAN],
    rn: usize,
    inside: f32,
    outside: f32,
) -> [f32; 20] {
    let common = ln.min(rn);
    let mut extra = [0.; 20];
    if common >= 3 {
        let (mut mass, mut tangent, mut bend) = (0, 0, 0);
        for i in 0..common {
            let t = (i + 1) as i32;
            let pair = la[i] + ra[i];
            mass += pair;
            tangent += t * (la[i] - ra[i]);
            bend += t * t * pair;
            if (3..6).contains(&i) {
                extra[i - 3] = pair as f32 / 4.;
            }
        }
        let n = common as f32;
        let count = 2. * n + 1.;
        let variance = n * (n + 1.) / 3.;
        let fourth = variance * (3. * n * (n + 1.) - 1.) / 5.;
        let k = tangent as f32 / (variance * count);
        let q = (bend as f32 - variance * mass as f32) / (count * (fourth - variance * variance));
        let centre = mass as f32 / count - q * variance;
        let (mut lo, mut hi) = (0f32, 0f32);
        let (mut arc_lo, mut arc_hi) = (0f32, 0f32);
        for i in 0..common {
            let t = (i + 1) as f32;
            let left = la[i] as f32 - k * t;
            let right = ra[i] as f32 + k * t;
            let l = left.min(right);
            let h = left.max(right);
            lo = lo.min(l);
            hi = hi.max(h);
            arc_lo = arc_lo.min(l - q * t * t);
            arc_hi = arc_hi.max(h - q * t * t);
        }
        let phase = (lo + hi) * 0.5;
        let arc = (arc_lo + arc_hi) * 0.5;
        let error = (hi - lo - 1.).clamp(-1., 1.);
        let wide = (arc_hi - arc_lo - 1.).clamp(-1., 1.);
        let proj = (1. + k * k).sqrt().recip();
        extra[3..17].copy_from_slice(&[
            n * 0.1,
            mass as f32 / count,
            k.abs(),
            q * variance,
            centre,
            centre * proj,
            phase,
            error,
            phase * error,
            arc,
            wide,
            arc * wide,
            inside * proj / 14.,
            outside * proj / 14.,
        ]);
    }
    let (l1, l2) = if ln >= rn { (la, ln) } else { (ra, rn) };
    if common < l2 {
        let t = common.min(4);
        extra[17] = l1[t] as f32 / (t + 1) as f32;
        extra[18] = (l2 - common) as f32 / 10.;
        extra[19] = l1[l2 - 1] as f32 / l2 as f32;
    }

    extra
}
