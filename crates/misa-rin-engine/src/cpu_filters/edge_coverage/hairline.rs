//! Reconstruct one-pixel strokes that momentarily fall between sample
//! centres. Use the surrounding marks to distinguish an oblique taper
//! from isolated dots, and successive step lengths for shallow slopes.
use super::{visible, Raster};

// Subpixel cel dabs may only hit every other row at the end of a taper.
// Fit a line to the sparse samples, regressing on the longer axis. Require
// a single narrow strip with ink on both sides of the candidate pixel.
pub(super) fn sparse_tip(src: Raster<'_>, x: usize, y: usize, ink: u32, paper: u32) -> Option<u32> {
    const R: i32 = 7;
    let mut points = [(0, 0); (2 * R + 1) as usize];
    let (mut sx, mut sy, mut xx, mut yy, mut xy, mut n) = (0, 0, 0, 0, 0, 0);
    for j in -R..=R {
        for i in -R..=R {
            let c = src.at(x, y, i, j);
            if c == paper {
                continue;
            }
            if c != ink || n as usize == points.len() {
                return None;
            }
            points[n as usize] = (i, j);
            n += 1;
            sx += i;
            sy += j;
            xx += i * i;
            yy += j * j;
            xy += i * j;
        }
    }
    let (u, v, t) = (xx * n - sx * sx, yy * n - sy * sy, xy * n - sx * sy);
    // Reject axis-aligned gaps, perfectly collinear dots and ties where
    // choosing one regression axis would break reflection symmetry.
    if n < 4 || u.min(v) < 2 * n || t == 0 || u == v || u * v == t * t {
        return None;
    }
    let (dx, dy) = if u > v { (u, t) } else { (t, v) };
    let norm = ((dx * dx + dy * dy) as f32).sqrt();
    let offset = (dy * sx - dx * sy) as f32 / n as f32;
    let mut columns = 0u32;
    let (mut lo, mut hi, mut left, mut right) = (0, 0, R + 1, R + 1);
    for &(i, j) in &points[..n as usize] {
        if ((dy * i - dx * j) as f32 - offset).abs() > 0.55 * norm {
            return None;
        }
        let k = if u > v { i } else { j };
        let bit = 1 << (k + R);
        if columns & bit != 0 {
            return None;
        }
        columns |= bit;
        lo = lo.min(k);
        hi = hi.max(k);
        if k < 0 {
            left = left.min(-k);
        } else if k > 0 {
            right = right.min(k);
        }
    }
    let span = hi - lo + 1;
    if lo > -2 || hi < 2 || left > 5 || right > 5 || span < 8 || span == n {
        return None;
    }
    if columns & (1 << R) == 0 && left + right > 4 {
        return None;
    }
    // A sparser trace indicates lighter pressure. Keep new taps below
    // half coverage to avoid turning a paper gap into a solid connection.
    let peak = (132. * n as f32 / span as f32).max(46.);
    let a = ((0.93 - offset.abs() / norm) / 0.86).clamp(0., 1.);
    let weight = (a * a * (3. - 2. * a) * peak).round() as u32;
    (weight >= 3).then(|| src.mix(paper, ink, weight))
}

#[derive(Clone, Copy)]
pub(super) struct Start {
    pub index: usize,
    pub vertical: bool,
}

#[derive(Clone, Copy)]
struct Strip<'a> {
    src: Raster<'a>,
    ink: u32,
    paper: u32,
    vertical: bool,
}

#[derive(Clone, Copy)]
struct Turn {
    offset: isize,
    gap: isize,
    another: bool,
}

impl Strip<'_> {
    fn index(self, x: isize, y: isize) -> Option<usize> {
        let (x, y) = if self.vertical { (y, x) } else { (x, y) };
        ((x as usize) < self.src.width && (y as usize) < self.src.height)
            .then(|| y as usize * self.src.width + x as usize)
    }

    fn at(self, x: isize, y: isize) -> Option<u32> {
        self.index(x, y).map(|i| visible(self.src.pixels[i]))
    }

    // Ignore runs touching another stroke or a partially covered pixel.
    fn end(self, start: isize, y: isize, dir: isize) -> Option<isize> {
        for d in 0..=192 {
            let x = start + d * dir;
            if self.at(x, y) != Some(self.ink) {
                return (d >= 3).then_some(x - dir);
            }
            if self.at(x, y + 1) != Some(self.paper) || self.at(x, y - 1) != Some(self.paper) {
                break;
            }
        }
        None
    }

    fn step(self, end: isize, y: isize, dir: isize) -> Option<(isize, isize, isize)> {
        for gap in 0..=3 {
            let x = end + dir * (gap + 1);
            if self.at(x, y) != Some(self.paper) {
                break;
            }
            let a = self.at(x, y - 1)?;
            let b = self.at(x, y + 1)?;
            if a == self.paper && b == self.paper {
                continue;
            }
            let side = if a == self.ink && b == self.paper {
                -1
            } else if b == self.ink && a == self.paper {
                1
            } else {
                return None;
            };
            return Some((side, gap, self.end(x, y + side, dir)?));
        }
        None
    }

    fn turn(self, end: isize, y: isize, dir: isize) -> Option<Turn> {
        let (offset, gap, far) = self.step(end, y, dir)?;
        let another = self.step(far, y + offset, dir).is_some();
        Some(Turn {
            offset,
            gap,
            another,
        })
    }

    fn draw(self, x: isize, y: isize, out: &mut [u32], reset: bool) {
        let Some(end) = self.end(x, y, 1) else {
            return;
        };
        let l = self.turn(x, y, -1);
        let r = self.turn(end, y, 1);
        if !(l.is_some() && r.is_some()
            || l.is_some_and(|s| s.another)
            || r.is_some_and(|s| s.another))
        {
            return;
        }
        let lo = -0.5 * l.map_or(1, |s| s.gap + 1) as f32;
        let hi = (end - x) as f32 + 0.5 * r.map_or(1, |s| s.gap + 1) as f32;
        let left = l.map_or(0, |s| s.offset);
        let right = r.map_or(0, |s| s.offset);
        for u in lo.ceil() as isize..=hi.floor() as isize {
            let t = (2. * u as f32 - lo - hi) / (hi - lo);
            let shift = if left == right {
                t * t * left as f32
            } else if left == 0 || right == 0 {
                (left + right) as f32 * (if left == 0 { t } else { -t }).max(0.)
            } else {
                t * right as f32
            };
            // Average coverage of a 1 px pencil tip along the stroke.
            let weight = (0.5 - (1. - shift.abs()) * 0.62).max(0.);
            let tap = weight * weight * (3. - 2. * weight);
            let total = 160.;
            let side = (tap * total).round() as u32;
            for k in -1..=1 {
                let Some(i) = self.index(x + u, y + k) else {
                    continue;
                };
                let raw = self.src.pixels[i];
                if reset {
                    out[i] = raw;
                    continue;
                }
                let w = if k == 0 {
                    total as u32 - side
                } else if k as f32 * shift > 0. {
                    side
                } else {
                    continue;
                };
                if w == 0 {
                    continue;
                }
                let value = super::keep_hidden(raw, self.src.mix(self.paper, self.ink, w));
                let rank = |color| {
                    (
                        super::distance(self.src.pigment(self.paper), self.src.pigment(color)),
                        color,
                    )
                };
                if out[i] == raw || rank(value) > rank(out[i]) {
                    out[i] = value;
                }
            }
        }
    }
}

pub(super) fn render(src: Raster<'_>, starts: &[Start], out: &mut [u32]) {
    let Some(paper) = src.paper else {
        return;
    };
    // Adjacent runs can share their fringe. First discard the generic
    // estimate on those pixels, then keep the stronger of the two taps.
    // This avoids both filling a narrow gap and favouring the last row.
    for reset in [true, false] {
        for &Start { index, vertical } in starts {
            let strip = Strip {
                src,
                ink: visible(src.pixels[index]),
                paper,
                vertical,
            };
            let (x, y) = ((index % src.width) as isize, (index / src.width) as isize);
            let (x, y) = if vertical { (y, x) } else { (x, y) };
            strip.draw(x, y, out, reset);
        }
    }
}
