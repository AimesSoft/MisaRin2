//! When a whole stroke is many pixels wide its two cutoffs can look
//! identical in a 3x3 mask. Measure the regularity of digitized curves,
//! plus the distribution of widths on long parallel sections.
const SPAN: usize = 9;
const LENGTH: usize = SPAN * 2 + 1;
const SCALES: [usize; 4] = [3, 5, 7, 9];
const CONTOUR: usize = 32;
const WIDTH: usize = 31;
const BASE: usize = CONTOUR * SCALES.len();
pub(super) const SIZE: usize = BASE + 6 * WIDTH + 2;

pub(super) struct Stats {
    pub histogram: [u64; SIZE],
    pub slopes: [u64; LENGTH],
}
impl Default for Stats {
    fn default() -> Self {
        Self {
            histogram: [0; SIZE],
            slopes: [0; LENGTH],
        }
    }
}
impl Stats {
    pub(super) fn interior(&mut self, w: usize, h: usize, x: usize, y: usize) {
        if x > SPAN && x + SPAN + 1 < w && y > SPAN && y + SPAN + 1 < h {
            self.histogram[SIZE - 1] += 1;
        }
    }
    pub(super) fn add(
        &mut self,
        w: usize,
        h: usize,
        i: usize,
        y: usize,
        ink: impl Fn(usize) -> bool + Copy,
    ) {
        let x = i - y * w;
        if x <= SPAN || x + SPAN + 1 >= w || y <= SPAN || y + SPAN + 1 >= h {
            return;
        }
        let w = w as isize;
        for (u, v, depth) in [
            (1, w, x),
            (-1, w, w as usize - x - 1),
            (w, 1, y),
            (-w, 1, h - y - 1),
        ] {
            if !ink(i.wrapping_add_signed(u)) {
                self.histogram[SIZE - 2] += 1;
                self.face(
                    |a, b| ink(i.wrapping_add_signed(a * u + b * v)),
                    depth as isize,
                );
            }
        }
    }
    fn face(&mut self, at: impl Fn(isize, isize) -> bool, depth: isize) {
        // Walk on either side of the face. Stop when an edge goes through
        // more than one row in a single step or another contour interrupts it.
        let walk = |start: isize, dir: isize| {
            let mut z = [0i32; LENGTH];
            let mut reach = SPAN;
            for s in [-1, 1] {
                let mut k = 0;
                for j in 1..=reach {
                    let q = s * j as isize;
                    let on = |h| at(start + dir * h, q);
                    if !on(k) {
                        if !on(k - 1) {
                            reach = j - 1;
                            break;
                        }
                        k -= 1;
                    } else if on(k + 1) {
                        if on(k + 2) {
                            reach = j - 1;
                            break;
                        }
                        k += 1;
                    }
                    z[(SPAN as isize + q) as usize] = k as i32;
                }
            }
            (z, reach)
        };
        let (z, reach) = walk(0, 1);
        // All four sides of a rotated rectangle share an unsigned
        // slope after folding the axes. A round tip spans many slopes.
        if reach == SPAN {
            self.slopes[(z[0] - z[LENGTH - 1]).unsigned_abs() as usize] += 1;
        }
        for (l, &j) in SCALES.iter().enumerate() {
            if j > reach {
                break;
            }
            let span = &z[SPAN - j..=SPAN + j];
            let k = l * CONTOUR;
            // Displacement at the midpoint of a quadratic least-squares fit.
            let mut sy = 0;
            let mut ss = 0;
            for t in 1..=j {
                let pair = z[SPAN - t] + z[SPAN + t];
                sy += pair;
                ss += pair * (t * t) as i32;
            }
            let n = j as f32;
            let m2 = n * (n + 1.) / 3.;
            let m4 = m2 * (3. * n * (n + 1.) - 1.) / 5.;
            let m0 = 2. * n + 1.;
            let curv = (ss as f32 - m2 * sy as f32) / (m0 * (m4 - m2 * m2));
            let residual = sy as f32 / m0 - curv * m2;
            self.histogram[k + ((residual.abs() * 18.).round() as usize).min(12)] += 1;
            self.histogram[k + 13 + (curv.abs() * 120.).min(4.) as usize] += 1;
            // On an ideal sampled line, displacements of equal length
            // can only differ by one pixel. Count larger fluctuations.
            let (mut irregular, mut reversals) = (0, 0);
            for d in 1..=j.min(5) {
                let mut lo = i32::MAX;
                let mut hi = i32::MIN;
                let mut up = false;
                let mut down = false;
                for (&a, &b) in span.iter().zip(&span[d..]) {
                    let delta = b - a;
                    up |= delta - 1 > lo;
                    down |= delta + 1 < hi;
                    lo = lo.min(delta);
                    hi = hi.max(delta);
                }
                irregular += usize::from(up || down);
                reversals += usize::from(up && down);
            }
            self.histogram[k + 18 + irregular] += 1;
            self.histogram[k + 24 + reversals] += 1;
            self.histogram
                [k + 30 + usize::from((span[0] - span[j * 2]).unsigned_abs() as usize > j)] += 1;
        }
        if reach < 5 {
            return;
        }
        let Some(n) = (1..=(depth - SPAN as isize).min(80)).find(|&n| !at(-n, 0)) else {
            return;
        };
        let (q, back) = walk(1 - n, -1);
        let limit = back.min(reach);
        if limit < 4 {
            return;
        }
        // Width from the two contours projected onto their common normal.
        let (mut sum, mut grad, mut tip, mut hi, mut lo) = (0, 0, 0, i32::MIN, i32::MAX);
        for k in SPAN - limit..=SPAN + limit {
            let a = z[k];
            let b = q[k];
            let t = k as i32 - SPAN as i32;
            sum += a + b;
            grad += (a - b) * t;
            tip += (a + b) * t;
            hi = hi.max(a + b);
            lo = lo.min(a + b);
        }
        let l = limit as f32;
        let steps = 2. * l + 1.;
        let div = l * (l + 1.) * steps / 3.;
        let slope = grad as f32 * 0.5 / div;
        let diam = (n as f32 + sum as f32 / steps) / (1. + slope * slope).sqrt();
        let rate = tip.unsigned_abs() as f32 / div;
        let bin = match diam {
            ..6.0 => 0,
            ..9.9 => 1,
            ..16.5 => 2,
            ..25. => 3,
            ..38. => 4,
            _ => 5,
        };
        let b = BASE + bin * WIDTH;
        self.histogram[b + ((hi - lo) as usize).min(4)] += 1;
        self.histogram[b + 5 + (rate * 28.).min(5.) as usize] += 1;
        // Integer brush sizes are common. Tabulate the fractional width,
        // both observed and after compensating for the pencil shoulder.
        for (j, d) in [
            diam,
            if diam < 9. {
                diam / 0.891
            } else {
                diam / 0.935 + 0.63
            },
        ]
        .into_iter()
        .enumerate()
        {
            let r = (d - d.round()).abs();
            let slot = b + 11 + 10 * j + (r * 10.).min(4.) as usize;
            self.histogram[slot] += 1;
            if rate < 0.06 {
                self.histogram[slot + 5] += 1;
            }
        }
    }
}
