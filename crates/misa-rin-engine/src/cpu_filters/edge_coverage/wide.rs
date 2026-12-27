//! Wide strokes have a solid core and an inward transition that grows
//! with diameter. Estimate the diameter of a disc tangent to the outline,
//! then integrate the pencil falloff along neighbouring edge normals.
//! Use short overlapping bands, so scratch memory is bounded by the active
//! rows even on very tall canvases.
use super::{visible, Raster, AXES};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
pub(super) const RADIUS: i32 = 18;
const FIXED: f32 = 65536.;

#[derive(Clone, Copy, Default)]
struct Influence {
    // At most 4*(2*RADIUS+1)^2 contributions per pixel. Accumulating
    // fixed-point weights keeps flips and quarter turns independent of order.
    sum: u32,
    weight: u32,
    ink: u32,
}

struct Band<'a> {
    src: Raster<'a>,
    paper: u32,
    start: usize,
    end: usize,
    buf: Vec<Influence>,
}

struct Contour {
    dx: f32,
    dy: f32,
    proj: f32,
    shift: f32,
    curvature: f32,
    movement: bool,
}

// Mean and spread of the inward transition. Calibrated against a row of
// round 0.65-hardness pencil impressions spaced at 0.8 * sqrt(diameter).
// The observed width is smaller after paper or midpoint extraction. Fit
// the correction to that measured width, without needing the original size.
fn pencil_tip(src: Raster<'_>, d: f32, scan: f32, cap: f32) -> (f32, f32) {
    let paper = scan * src.line_art;
    let clear = src.expanded * src.line_art;
    let middle = 1. - src.line_art;
    let stroke = 0.422
        + d * (0.1215 - 0.000234 * d)
        + paper * (0.06 + d * (0.0108 - 0.000056 * d))
        + middle * (0.085 + d * (0.0153 - 0.000085 * d));
    // At the very end of a stroke there is only one impression. Its
    // feather spans (1 - hardness) * radius, with the midpoint halfway in.
    let inset = stroke + cap * (0.175 * d - stroke);
    let hard = 0.266 + d * (0.06086 - 0.000121 * d) - clear * (0.048 + 0.0028 * d);
    let paper_shift = 0.071 + d * (0.01978 - 0.000041 * d);
    let offset = (hard + (paper_shift - hard) * scan) * src.line_art + middle * 0.00167 * d;
    let end = (0.0875 - clear * 0.004 - 0.061 * paper) * d * src.line_art;
    (inset, offset + cap * (end - offset))
}

// The body is a sequence of overlapping dabs. Average the Wash coverage
// 1 - product(1 - dab_alpha) over the possible phases of the dab spacing.
// Samples are 1/18 of the fitted transition apart, including its inner tail.
fn pencil_coverage(t: f32, cap: f32) -> f32 {
    const WASH: [f32; 22] = [
        0., 0.007, 0.026, 0.060, 0.109, 0.173, 0.250, 0.336, 0.428, 0.520, 0.610, 0.693, 0.767,
        0.830, 0.881, 0.921, 0.950, 0.970, 0.984, 0.992, 0.996, 1.,
    ];
    let h = t.clamp(0., 7. / 6.) * 18.;
    let i = (h as usize).min(WASH.len() - 2);
    let body = WASH[i] + (h - i as f32) * (WASH[i + 1] - WASH[i]);
    let f = t.clamp(0., 1.);
    let end = f * f * (3. - 2. * f);
    body + cap * (end - body)
}

impl Band<'_> {
    // Fit a local quadratic at the face midpoint. The first moment
    // estimates the inward normal. Excess mass and tangential inertia
    // in a disk determine the offset and curvature of the outline.
    fn contour(&self, x: usize, y: usize, a: i32, b: i32, ink: u32, size: i32) -> Option<Contour> {
        let Self { src, paper, .. } = *self;
        let (mut area, mut mx, mut my, mut xx, mut yy, mut xy) = (0, 0, 0, 0, 0, 0);
        let mut movement = false;
        for u in -size..=size {
            for v in -size..=size {
                let (x2, y2) = (2 * v - a, 2 * u - b);
                if x2 * x2 + y2 * y2 > 4 * size * size {
                    continue;
                }
                let color = src.at(x, y, v, u);
                if color != ink && color != paper {
                    return None;
                }
                let on = color == ink;
                movement |= on != (x2 * a + y2 * b < 0);
                let sign = if on { 1 } else { -1 };
                area += sign;
                mx += sign * x2;
                my += sign * y2;
                xx += sign * x2 * x2;
                yy += sign * y2 * y2;
                xy += sign * x2 * y2;
            }
        }
        let r = size as f32;
        let len = ((mx * mx + my * my) as f32).sqrt();
        if len < 0.648 * r * r * r {
            return None;
        }
        let dx = mx as f32 / len;
        let dy = my as f32 / len;
        let proj = -(dx * a as f32 + dy * b as f32);
        if proj <= 0. {
            return None;
        }
        let along = xx as f32 * dy * dy + yy as f32 * dx * dx - 2. * xy as f32 * (dx * dy);
        let height = -(area as f32) / (4. * r);
        let quadratic = -3. * along / (16. * r * r * r);
        // For y = h + k*t²/2 the two moments give h + k*r²/6 and
        // h + 3*k*r²/10. Dampen the curvature on long, shallow runs
        // where small grid errors would bend the entire shoulder.
        let gain = if size < 10 { 7.5 } else { 2. };
        let curvature = (gain * (quadratic - height) / (r * r)).clamp(-0.35, 0.35);
        let shift = height - curvature * (r * r / 6.);
        Some(Contour {
            dx,
            dy,
            proj,
            shift,
            curvature,
            movement,
        })
    }

    fn face(&mut self, x: usize, y: usize, a: i32, b: i32, ink: u32) {
        let Self { src, paper, .. } = *self;
        let at = |h, t| src.at(x, y, a * h - b * t, b * h + a * t);
        let Some(mut fit) = self.contour(x, y, a, b, ink, 10) else {
            return;
        };
        // An inward displacement beyond the ink pixel means that the
        // disk may also see the other side of a tight cap. Refit closer
        // to the face so that the two sides cannot create a second rim.
        let tight = fit.shift > 0.5;
        if tight {
            let radius = ((10. - 1.6 * fit.shift).round() as i32).clamp(6, 8);
            let Some(local) = self.contour(x, y, a, b, ink, radius) else {
                return;
            };
            fit = local;
            fit.shift = fit.shift.clamp(-0.5, 0.5);
        }
        let Contour {
            dx,
            dy,
            proj,
            shift,
            curvature,
            movement,
        } = fit;
        let px = a as f32 * 0.5 + dx * shift;
        let py = b as f32 * 0.5 + dy * shift;
        let get = |n: f32, t: f32| {
            src.at(
                x,
                y,
                (px + n * dx - t * dy).round() as i32,
                (py + n * dy + t * dx).round() as i32,
            )
        };
        let depth = if tight { 6. } else { 8. };
        if get(depth, 0.) != ink {
            return;
        }
        if !movement
            && ![-1, 1].iter().any(|&dir| {
                for n in 5..=160 {
                    let t = dir * n;
                    if at(0, t) != ink {
                        return at(-1, t) == ink;
                    }
                    if at(1, t) != paper {
                        return at(2, t) == paper;
                    }
                }
                false
            })
        {
            return;
        }
        // A ray at angle theta to the inward normal crosses a tangent
        // circle after D * cos(theta). Oblique rays resolve a rounded cap
        // even where the central ray runs along the entire stroke.
        let mut diam = 88f32;
        for (c, s) in [
            (1., 0.),
            (0.8, 0.6),
            (0.8, -0.6),
            (0.5, 0.8660254),
            (0.5, -0.8660254),
        ] {
            let mut d = (depth * c) as i32;
            while d as f32 <= c * diam {
                let sample = get(c * d as f32, s * d as f32);
                if sample != ink {
                    if sample != paper {
                        return;
                    }
                    diam = diam.min((d as f32 - 0.5) / c);
                    break;
                }
                d += 1;
            }
        }
        let base = if tight { 8. } else { 9. };
        if !(base..86.0).contains(&diam) {
            return;
        }
        // A stroke must continue beyond this disk.
        let near = diam * 0.5;
        let elong = diam * 0.70;
        use std::f32::consts::FRAC_1_SQRT_2 as FRAC;
        if ![(0., 1.), (1., 0.), (FRAC, FRAC), (FRAC, -FRAC)]
            .into_iter()
            .any(|(p, q)| {
                get(near + p * elong, q * elong) == ink || get(near - p * elong, -q * elong) == ink
            })
        {
            return;
        }
        let scan = src.scanned * (1. - src.expanded);
        // Blend the large-tip fit into the local model around the
        // built-in tip's switch away from subpixel sampling at 10 px.
        let weight = ((diam - base) / if tight { 2.5 } else { 5. }).min(1.);
        // Round ends receive fewer overlapping impressions than the
        // central strip. Compare the two shoulders with a tangent disk.
        let mut cap = 0f32;
        for side in [-1., 1.] {
            for k in [0.03, 0.08, 0.135] {
                if get(k * diam, side * 0.39 * diam) == paper {
                    cap += 1.;
                }
            }
        }
        let rounded = (cap * 0.23).min(1.);
        let (cap, convexity, tangent) = if tight {
            // Limit tangential averaging around an end. The local fit
            // already accounts for most of the curvature of the tip.
            (rounded, rounded * (1.5 / diam), (0.28 * diam).min(9.))
        } else {
            (
                rounded * ((diam - 13.) / 16.).clamp(0., 1.),
                rounded * (9. / diam),
                9.,
            )
        };

        let (inset, offset) = pencil_tip(src, diam, scan, cap);
        let level = 0.5 - offset / inset;
        let radius = ((inset + tangent).ceil() as i32).min(RADIUS);
        for u in -radius..=radius {
            let yi = y.wrapping_add_signed(u as isize);
            if !(self.start..self.end).contains(&yi) {
                continue;
            }
            for v in -radius..=radius {
                let xi = x.wrapping_add_signed(v as isize);
                if xi >= src.width {
                    continue;
                }
                let rx = v as f32 - px;
                let ry = u as f32 - py;
                let t = ry * dx - rx * dy;
                if t.abs() >= tangent {
                    continue;
                }
                let d = rx * dx + ry * dy - 0.5 * curvature * t * t + convexity;
                if d < -(1.8 + 0.35 * inset * scan) || d > inset + 0.9 {
                    continue;
                }
                let i = yi * src.width + xi;
                let raw = visible(src.pixels[i]);
                if (d > 1. || raw != paper) && (d < -1. || raw != ink) {
                    continue;
                }
                let opacity = pencil_coverage(d / inset + level, cap);
                let k = (1. - t * t / (tangent * tangent)).powi(2) * proj;
                let v = k * weight * FIXED * (3. / tangent);
                let contribution = v.round() as u32;
                if contribution == 0 {
                    continue;
                }
                let cell = &mut self.buf[i - self.start * src.width];
                // At a shared fringe keep the local junction estimate if
                // another ink also projects onto this paper pixel.
                if cell.weight == 0 {
                    cell.ink = ink;
                } else if cell.ink != ink {
                    cell.ink = paper;
                }
                cell.weight += contribution;
                cell.sum += (v * if raw == ink { 1. - opacity } else { opacity }).round() as u32;
            }
        }
    }

    fn render(&mut self, out: &mut [u32]) {
        let Self {
            src,
            paper,
            start,
            end,
            ..
        } = *self;
        for y in start.saturating_sub(RADIUS as usize)..(end + RADIUS as usize).min(src.height) {
            for x in 0..src.width {
                let ink = visible(src.pixels[y * src.width + x]);
                if ink == paper {
                    continue;
                }
                for (a, b) in AXES {
                    if src.at(x, y, a, b) == paper {
                        self.face(x, y, a, b, ink);
                    }
                }
            }
        }
        for (i, (&cov, dst)) in self.buf.iter().zip(out).enumerate() {
            if cov.weight == 0 || cov.ink == paper {
                continue;
            }
            let ink = cov.ink;
            let c = src.pixels[start * src.width + i];
            let raw = visible(c);
            let amount = (cov.sum as f32 * 255. / cov.weight as f32).round() as u32;
            let target = if amount == 0 {
                c
            } else {
                src.mix(raw, if raw == ink { paper } else { ink }, amount)
            };
            let strength = (cov.weight as f32 * 0.56 / FIXED).min(1.);
            if *dst != target {
                *dst = if strength >= 1. {
                    target
                } else {
                    src.mix(*dst, target, (255. * strength).round() as u32)
                };
                *dst = super::keep_hidden(c, *dst);
            }
        }
    }
}

pub(super) fn render(src: Raster<'_>, out: &mut [u32]) {
    let Some(paper) = src.paper else {
        return;
    };
    let rows = (262144 / src.width).clamp(16, 128).min(src.height);
    let render = |(n, chunk): (usize, &mut [u32])| {
        let start = n * rows;
        Band {
            src,
            paper,
            start,
            end: start + chunk.len() / src.width,
            buf: vec![Influence::default(); chunk.len()],
        }
        .render(chunk);
    };
    #[cfg(not(target_family = "wasm"))]
    out.par_chunks_mut(rows * src.width)
        .enumerate()
        .for_each(render);
    #[cfg(target_family = "wasm")]
    out.chunks_mut(rows * src.width)
        .enumerate()
        .for_each(render);
}
