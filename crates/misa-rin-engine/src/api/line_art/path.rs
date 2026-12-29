//! Recover the axis of a digital stroke before rotating it. All adjustments
//! stay within the source cells. No pixels or colours are blended here.
use super::InkSegment;

#[derive(Default)]
pub(super) struct Trace {
    pub chain: Vec<usize>,
    offsets: Vec<[i8; 2]>,
    split: Vec<(usize, usize)>,
}

impl Trace {
    pub fn append(&mut self, width: usize, color: u32, closed: bool, out: &mut Vec<InkSegment>) {
        let chain = &self.chain;
        let n = chain.len() - 1;
        let xy = |i: usize| ((chain[i] % width) as f64, (chain[i] / width) as f64);
        let (x0, y0) = xy(0);
        let (x1, y1) = xy(n);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let span = dx.abs() + dy.abs();
        // Two adjacent, fully populated diagonals also form a chain of
        // alternating horizontal and vertical steps. Keep every step.
        // Splitting at the largest deviation would peel one cell at a
        // time, making a long two-pixel diagonal quadratic to process.
        if n >= 4
            && n == span as usize
            && chain.windows(3).all(|v| {
                (v[0] % width).abs_diff(v[2] % width) == 1
                    && (v[0] / width).abs_diff(v[2] / width) == 1
            })
        {
            out.extend(
                chain
                    .windows(2)
                    .map(|p| InkSegment::new(p[0] as u32, p[1] as u32, color)),
            );
            return;
        }
        if !closed && span > 0. && n >= 4 {
            // The support of a square cell along the normal (-dy, dx)
            // is (|dy| + |dx|) / 2. A steep pen stroke can hit a corner
            // farther than half a pixel from the axis. Check the entire
            // ordered chain once, never a subspan of a thicker ribbon.
            let len2 = dx * dx + dy * dy;
            let mut previous = 0.;
            if (1..n).all(|i| {
                let (x, y) = xy(i);
                let (u, v) = (x - x0, y - y0);
                let along = u * dx + v * dy;
                let fits =
                    along >= previous && along <= len2 && (v * dx - u * dy).abs() <= span * 0.5;
                previous = along;
                fits
            }) {
                out.push(InkSegment::new(chain[0] as u32, chain[n] as u32, color));
                return;
            }
        }

        self.offsets.clear();
        if n >= 10 {
            // A closed chain repeats its first vertex. For an open stroke
            // the sampling window must never wrap across a gap or junction.
            let period = if closed { n } else { n + 1 };
            for i in 0..=n {
                if !closed && (i < 3 || i + 3 > n) {
                    self.offsets.push([0; 2]);
                    continue;
                }
                let (x, y) = xy(i);
                let delta = |k: usize| {
                    let (u, v) = xy(k % period);
                    (u - x, v - y)
                };
                // Reject turns sharper than 45 degrees. Confirm at a
                // second distance so a single grid step on a smooth arc
                // cannot look like a deliberate corner.
                let sharp = |r: usize| {
                    let (ax, ay) = delta(i + period - r);
                    let (bx, by) = delta(i + r);
                    let dot = ax * bx + ay * by;
                    dot >= 0. || 2. * dot * dot < (ax * ax + ay * ay) * (bx * bx + by * by)
                };
                if sharp(3) && ((!closed && (i < 4 || i + 4 > n)) || sharp(4)) {
                    self.offsets.push([0; 2]);
                    continue;
                }
                // The mean of five consecutive positions removes the
                // staircase bias. Bound each shift to 2/5 of a cell.
                let (mut sx, mut sy) = (0., 0.);
                for k in [i + period - 2, i + period - 1, i + 1, i + 2] {
                    let (u, v) = delta(k);
                    sx += u;
                    sy += v;
                }
                self.offsets
                    .push([sx.clamp(-2., 2.) as i8, sy.clamp(-2., 2.) as i8]);
            }
        }

        // Split iteratively at the greatest deviation. Once the grid
        // staircase has been removed, keep bends down to a fifth of a cell.
        let offsets = &self.offsets;
        let offset = |k: usize| offsets.get(k).copied().unwrap_or_default();
        let point = |k| {
            let (x, y) = xy(k);
            let [u, v] = offset(k);
            (x + u as f64 / 5., y + v as f64 / 5.)
        };
        let tolerance = if offsets.is_empty() { 0.51f64 } else { 0.2 };
        self.split.push((0, n));
        while let Some((a, b)) = self.split.pop() {
            let (x, y) = point(a);
            let (u, v) = point(b);
            let (dx, dy) = (u - x, v - y);
            let len2 = dx * dx + dy * dy;
            let mut worst = tolerance.powi(2);
            let mut cut = None;
            for k in a + 1..b {
                let (px, py) = point(k);
                let (rx, ry) = (px - x, py - y);
                let t = if len2 == 0. {
                    0.
                } else {
                    ((rx * dx + ry * dy) / len2).clamp(0., 1.)
                };
                let dist = (rx - t * dx).powi(2) + (ry - t * dy).powi(2);
                if dist > worst {
                    cut = Some(k);
                    worst = dist;
                }
            }
            if let Some(k) = cut {
                self.split.push((k, b));
                self.split.push((a, k));
            } else {
                out.push(InkSegment {
                    start: chain[a] as u32,
                    end: chain[b] as u32,
                    color,
                    offsets: [offset(a), offset(b)],
                });
            }
        }
    }
}
