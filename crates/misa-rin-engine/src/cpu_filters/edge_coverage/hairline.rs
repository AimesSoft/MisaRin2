//! Reconstruct shallow, one-pixel strokes that momentarily fall between
//! sample centres. Require a chain of at least three clean runs; never
//! extend an isolated endpoint or bridge a gap on the same scanline.
use super::{mix, visible, Raster};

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

    fn draw(self, x: isize, y: isize, out: &mut [u32]) {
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
                let w = if k == 0 {
                    total as u32 - side
                } else if k as f32 * shift > 0. {
                    side
                } else {
                    0
                };
                // Retain RGB hidden beneath a transparent background.
                out[i] = if w == 0 {
                    self.src.pixels[i]
                } else {
                    super::keep_hidden(self.src.pixels[i], mix(self.paper, self.ink, w))
                };
            }
        }
    }
}

pub(super) fn render(src: Raster<'_>, starts: &[Start], out: &mut [u32]) {
    let Some(paper) = src.paper else {
        return;
    };
    for &Start { index, vertical } in starts {
        let strip = Strip {
            src,
            ink: visible(src.pixels[index]),
            paper,
            vertical,
        };
        let (x, y) = ((index % src.width) as isize, (index / src.width) as isize);
        let (x, y) = if vertical { (y, x) } else { (x, y) };
        strip.draw(x, y, out);
    }
}
