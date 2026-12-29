//! Snapped square brush geometry, shared by hard and composited strokes.
use super::*;

// The snapped brush covers whole pixels. Scaling the actual footprint of
// a dot (e.g. a 5x5 square), rather than its nominal diameter, keeps it
// consistent with the source raster when resizing and rotating together.
pub(super) fn half_side(radius: f32) -> f64 {
    let snapped = (radius * 2.).round() * 0.5;
    (snapped * std::f32::consts::FRAC_1_SQRT_2).floor() as f64 + 0.5
}

// For a translating square with a linearly changing radius, the distance
// in the infinity norm minus the radius is piecewise linear. Its minimum
// is at an endpoint or where the two absolute coordinates coincide.
pub(super) fn in_swept_square(x: f64, y: f64, d: Point2, r0: f64, dr: f64) -> bool {
    let inside = |t: f64| {
        let r = r0 + t * dr;
        (-r..r).contains(&(x - t * d.x)) && (-r..r).contains(&(y - t * d.y))
    };
    let crosses = |numerator: f64, denominator: f64| {
        if denominator == 0. {
            return false;
        }
        let t = numerator / denominator;
        (0.0..=1.).contains(&t) && inside(t)
    };
    inside(0.) || inside(1.) || crosses(x - y, d.x - d.y) || crosses(x + y, d.x + d.y)
}

impl Stroke {
    pub(super) fn on_pixel_grid(&self, m: Affine2D) -> bool {
        self.linear_pixel_path
            && (m.a.hypot(m.c) - 1.).abs() < 1e-8
            && (m.b.hypot(m.d) - 1.).abs() < 1e-8
            && (m.a * m.b + m.c * m.d).abs() < 1e-8
    }

    // Snap the *rotated* samples, as in the pixel pen. The native square
    // is inscribed in the tip's circle (its side is not the diameter).
    // Integer limits count exactly the sample centres inside that square.
    pub(super) fn pixel_path(&self, target: &mut Target<'_>, m: Affine2D, color: u32) {
        let mut last: Option<(f64, f64, f64)> = None;
        self.sample_pixel_path(m, |p, radius, connect| {
            let x = p.x.floor();
            let y = p.y.floor();
            let r = half_side(radius) - 0.5;
            if let Some((px, py, pr)) = last.filter(|_| connect) {
                if (x, y, r) == (px, py, pr) {
                    return;
                }
                if r == 0. && pr == 0. && ((x - px).abs() > 1. || (y - py).abs() > 1.) {
                    target.hairline(Point2::new(px, py), p, color);
                }
            }
            last = Some((x, y, r));
            let (l, t, right, bottom) = target.rect;
            let from = l.max((x - r) as u32);
            let to = right.min((x + r + 1.) as u32);
            if from >= to {
                return;
            }
            for v in t.max((y - r) as u32)..bottom.min((y + r + 1.) as u32) {
                if target.page.is_none() {
                    let row = v as usize * target.w;
                    target.pixels[row + from as usize..row + to as usize].fill(color);
                } else {
                    for u in from..to {
                        target.ink(u as usize, v as usize, color);
                    }
                }
            }
        });
    }

    // The same snapped geometry is required when the brush has reduced
    // hardness, a blend mode or translucent ink. Render these tips with
    // the existing brush kernel so they still composite with earlier ink.
    pub(super) fn pixel_dabs(&self, m: Affine2D) -> Vec<BrushDab> {
        let mut dabs = Vec::with_capacity(self.tips.len());
        let initial = self.tips[0];
        let mut append = |p: Point2, radius: f32, tip: Tip| {
            let mut dab = tip.transform(Affine2D::IDENTITY, self.style);
            dab.x = p.x.floor() as f32 + 0.5;
            dab.y = p.y.floor() as f32 + 0.5;
            dab.diameter = (radius * 2.).round().max(0.02);
            dabs.push(dab);
        };
        if self.tips.iter().all(|tip| {
            tip.opacity == initial.opacity
                && tip.flow == initial.flow
                && tip.ratio == initial.ratio
                && tip.angle == initial.angle
                && tip.softness == initial.softness
        }) {
            self.sample_pixel_path(m, |point, r, _| append(point, r, initial));
        } else {
            for tip in &self.tips {
                append(
                    m.transform_point(Point2::new(tip.x as _, tip.y as _)),
                    tip.radius,
                    *tip,
                );
            }
        }
        dabs
    }

    // Carry the fractional spacing across input packets, just like a newly
    // drawn stroke. A zero-length segment records a stamp emitted on lift.
    fn sample_pixel_path(&self, m: Affine2D, mut stamp: impl FnMut(Point2, f32, bool)) {
        // Quarter-turns are permutations of the original snapped samples.
        // Snapping a second time would move points exactly on a cell edge.
        if grid_map(m).is_some() || self.curves.is_empty() || !self.style.connect {
            for tip in &self.tips {
                stamp(
                    m.transform_point(Point2::new(tip.x as _, tip.y as _)),
                    tip.radius,
                    false,
                );
            }
            return;
        }
        let mut residual = 0.;
        let mut points = Vec::new();
        let mut previous = None;
        for c in &self.curves {
            let a = m.transform_point(c.points[0]);
            let b = m.transform_point(c.points[3]);
            let [r0, r1] = c.radii;
            if c.points[0] == c.points[3] {
                stamp(b, r1, previous == Some(c.points[0]));
                previous = Some(c.points[3]);
                residual = 0.;
                continue;
            }
            if previous != Some(c.points[0]) {
                stamp(a, r0, false);
                residual = 0.;
            }
            points.clear();
            cpu_brush_sample_segment_points_with_residual(
                &mut points,
                a.x as f32,
                a.y as f32,
                b.x as f32,
                b.y as f32,
                r0,
                r1,
                self.style.shape,
                false,
                false,
                false,
                0,
                0.,
                self.style.spacing,
                0.,
                true,
                None,
                &mut residual,
            );
            for point in &points {
                stamp(Point2::new(point.x as _, point.y as _), point.radius, true);
            }
            previous = Some(c.points[3]);
        }
    }
}
