//! In a bucket-filled drawing an opaque stroke on a higher layer often
//! hides a strip of transparent pixels or paint belonging to the other face.
//! Neither is a sample of the visible boundary of this face.
use super::{visible, Raster};
use std::sync::Arc;

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

const AXES: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Open,
    Contact,
    Gap,
    Ink,
    Behind,
}
use Cell::*;

pub(super) struct Guide(Vec<Cell>);

fn neighbors(i: usize, w: usize, h: usize, r: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    (y.saturating_sub(r)..=(y + r).min(h - 1))
        .flat_map(move |row| row * w + x.saturating_sub(r)..=row * w + (x + r).min(w - 1))
}

// A translucent flat tint or gradual shadow is not independently opaque.
// Include pencil hairlines whose antialias ramp never reaches full opacity.
fn has_stroke(layer: &[u32], w: usize, h: usize) -> bool {
    if layer.iter().any(|&p| p >> 24 == 255) {
        return true;
    }
    layer.iter().enumerate().any(|(i, &p)| {
        let a = p >> 24;
        a >= 64
            && neighbors(i, w, h, 1).any(|j| {
                let other = layer[j] >> 24;
                other > 0 && other + 24 <= a
            })
    })
}

// The inward falloff of a broad pencil tip, plus the last footprint tap.
fn ray(
    x: usize,
    y: usize,
    dx: i32,
    dy: i32,
    w: usize,
    h: usize,
) -> impl Iterator<Item = (usize, u32)> {
    (1..=super::wide::RADIUS + 1).map_while(move |step| {
        let u = x.wrapping_add_signed((step * dx) as isize);
        let v = y.wrapping_add_signed((step * dy) as isize);
        if u >= w || v >= h {
            return None;
        }
        Some((v * w + u, (step * step * (dx * dx + dy * dy)) as u32))
    })
}

impl Guide {
    pub(super) fn new(overlays: &[Arc<Vec<u32>>], pixels: &[u32], w: usize, h: usize) -> Self {
        let mut cells = Vec::new();
        for layer in overlays {
            if layer.len() != pixels.len()
                || !layer.iter().any(|&p| p >> 24 == 0)
                || !has_stroke(layer, w, h)
            {
                continue;
            }
            cells.resize(pixels.len(), Open);
            for (i, &p) in layer.iter().enumerate() {
                let a = p >> 24;
                // A softened line can have a very light shoulder over an
                // unpainted slot. Its fringe over solid paint is still paint.
                if a >= 72
                    || a != 0
                        && pixels[i] >> 24 == 0
                        && (a >= 32 || neighbors(i, w, h, 2).any(|j| layer[j] >> 24 >= a + 8))
                {
                    cells[i] = Behind;
                }
            }
        }
        if cells.is_empty() {
            return Self(cells);
        }
        // Include the second ring reached by fine tips and wider footprints.
        for i in 0..cells.len() {
            if matches!(cells[i], Ink | Behind)
                && neighbors(i, w, h, 1).any(|j| matches!(cells[j], Open | Contact))
            {
                for j in neighbors(i, w, h, 2) {
                    cells[j] = match cells[j] {
                        Behind => Ink,
                        Open => Contact,
                        c => c,
                    };
                }
            }
        }
        // Trace only rays starting at visible paint into a continuous
        // unpainted strip. A broad tip can uncover much more of that strip
        // than a thin line, even when the ink is currently hard.
        for i in 0..cells.len() {
            if cells[i] != Contact || pixels[i] >> 24 != 255 {
                continue;
            }
            for (dx, dy) in AXES.into_iter().flat_map(|(dx, dy)| [(dx, dy), (-dx, -dy)]) {
                for (j, _) in ray(i % w, i / w, dx, dy, w, h) {
                    if !matches!(cells[j], Ink | Behind) || pixels[j] >> 24 != 0 {
                        break;
                    }
                    cells[j] = Ink;
                }
            }
        }
        // A pinhole or a one-pixel slit beside ink is not a second contour.
        // Keep the opening, without letting its zero alpha leak into paint.
        for i in 0..cells.len() {
            if cells[i] == Contact && pixels[i] >> 24 == 0 {
                let open = |j: usize| !matches!(cells[j], Ink | Behind) && pixels[j] >> 24 == 0;
                let (x, y) = (i % w, i / w);
                let area = (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|yy| {
                    yy != y
                        && (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|xx| {
                            xx != x && open(y * w + xx) && open(yy * w + x) && open(yy * w + xx)
                        })
                });
                if !area {
                    cells[i] = Gap;
                }
            }
        }
        for i in 0..cells.len() {
            if cells[i] == Gap {
                for j in neighbors(i, w, h, 1) {
                    if cells[j] == Open {
                        cells[j] = Contact;
                    }
                }
            }
        }
        Self(cells)
    }

    #[inline]
    pub(super) fn active(&self, i: usize) -> bool {
        !self.0.is_empty() && !matches!(self.0[i], Open | Behind)
    }

    // A diagonal step also crosses ink if both routes around the corner
    // are occluded. Use the same symmetric rule for the higher strengths.
    #[inline]
    pub(super) fn blocked(&self, i: usize, j: usize, u: usize, v: usize) -> bool {
        let cut = |k| matches!(self.0[k], Ink | Gap);
        !self.0.is_empty() && (cut(i) || cut(j) || cut(u) && cut(v))
    }

    pub(super) fn reconstruct(&self, src: Raster<'_>, out: &mut [u32]) {
        if self.0.is_empty() {
            return;
        }
        let w = src.width;
        let row = |(y, dst): (usize, &mut [u32])| {
            for (x, q) in dst.iter_mut().enumerate() {
                let i = y * w + x;
                let p = src.pixels[i];
                *q = match self.0[i] {
                    Open | Behind => continue,
                    Gap => p,
                    Ink if p >> 24 == 0 => self.underpaint(src, x, y).unwrap_or(p),
                    Ink => p,
                    Contact => src.estimate::<false>(x, y, |dx, dy| {
                        let u = x.saturating_add_signed(dx as isize).min(w - 1);
                        let v = y.saturating_add_signed(dy as isize).min(src.height - 1);
                        let j = v * w + u;
                        if self.blocked(i, j, y * w + u, v * w + x) {
                            visible(p)
                        } else {
                            visible(src.pixels[j])
                        }
                    }),
                };
            }
        };
        #[cfg(not(target_family = "wasm"))]
        if out.len() >= 65536 {
            out.par_chunks_mut(w).enumerate().for_each(row);
            return;
        }
        out.chunks_mut(w).enumerate().for_each(row);
    }

    // Behind a stroke, extend the nearest opaque faces far enough to keep
    // the lower layer continuous even if the ink itself is softened later.
    // At the outer silhouette, the empty side wins ties unless paint is
    // present on both sides. Never use the RGB of an upper layer.
    fn underpaint(&self, src: Raster<'_>, x: usize, y: usize) -> Option<u32> {
        let sample = |dx, dy| {
            ray(x, y, dx, dy, src.width, src.height)
                .find(|&(j, _)| !matches!(self.0[j], Ink | Behind | Gap))
                .map(|(j, d2)| (src.pixels[j], d2))
        };
        let mut rgb = [0u32; 3];
        let mut total = 0;
        let (mut paint, mut outside) = (u32::MAX, u32::MAX);
        let mut bracket = false;
        let mut samples = 0;
        for (dx, dy) in AXES {
            let pair = [sample(dx, dy), sample(-dx, -dy)];
            bracket |= pair.iter().all(|s| s.is_some_and(|(p, _)| p >> 24 == 255));
            for (p, d2) in pair.into_iter().flatten() {
                if p >> 24 != 255 {
                    outside = outside.min(d2);
                    continue;
                }
                samples += 1;
                paint = paint.min(d2);
                let weight = (65536 / (d2 * d2)).max(1);
                total += weight;
                for (k, c) in rgb.iter_mut().enumerate() {
                    *c += weight * ((p >> (8 * k)) & 255);
                }
            }
        }
        if samples < 2 || paint > outside || paint == outside && !bracket {
            return None;
        }
        let [b, g, r] = rgb.map(|n| (n + total / 2) / total);
        Some(0xff00_0000 | r << 16 | g << 8 | b)
    }
}
