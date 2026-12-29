//! Raster-only edits and solid bucket fills in a retained drawing.
use super::*;

pub(super) struct Run {
    pub x: u32,
    pub y: u32,
    pub pixels: Vec<u32>,
}

#[derive(Clone, Copy)]
pub(super) struct Span {
    pub x: u32,
    pub y: u32,
    pub len: u32,
}

impl Span {
    // Stitch adjacent pieces of the same row across undo tile boundaries.
    // Keep every real gap. Both saved selections and fills use these runs.
    pub fn merged(mut spans: Vec<Self>) -> Vec<Self> {
        spans.sort_unstable_by_key(|s| (s.y, s.x));
        spans.dedup_by(|next, prev| {
            if prev.y == next.y && prev.x + prev.len == next.x {
                prev.len += next.len;
                true
            } else {
                false
            }
        });
        spans
    }

    fn rect(self) -> Rect2D {
        Rect2D::from_ltwh(self.x as _, self.y as _, self.len as _, 1.)
    }

    // A long rotated row can have a huge bounding box. Clip each scanline
    // to the row's two parallel edges before iterating over actual samples.
    fn project(
        self,
        m: Affine2D,
        inv: Affine2D,
        clip: (u32, u32, u32, u32),
        mut pixel: impl FnMut(usize, usize, usize),
    ) {
        let rect = map_rect(m, self.rect());
        let (left, top, right, bottom) = clip;
        let x_min = left.max(rect.left.floor() as u32);
        let x_max = right.min(rect.right.ceil() as u32);
        if x_min >= x_max {
            return;
        }
        let row = self.y as f64;
        for y in top.max(rect.top.floor() as u32)..bottom.min(rect.bottom.ceil() as u32) {
            let q = inv.transform_point(Point2::new(0.5, y as f64 + 0.5));
            let (lo, hi) = if inv.b.abs() > 1e-12 {
                let a = (row - q.y) / inv.b;
                let b = (row + 1. - q.y) / inv.b;
                (
                    x_min.max(a.min(b).floor() as u32),
                    x_max.min((a.max(b).floor() + 1.) as u32),
                )
            } else {
                (x_min, x_max)
            };
            for x in lo..hi {
                let v = q.y + x as f64 * inv.b;
                let u = q.x + x as f64 * inv.a - self.x as f64;
                if v >= row && v < row + 1. && u >= 0. && u < self.len as f64 {
                    pixel(x as usize, y as usize, u as usize);
                }
            }
        }
    }
}

pub(super) fn draw_runs(target: &mut Target<'_>, m: Affine2D, runs: &[Run]) {
    let Some(inv) = m.try_invert() else { return };
    for run in runs {
        let span = Span {
            x: run.x,
            y: run.y,
            len: run.pixels.len() as u32,
        };
        span.project(m, inv, target.rect, |x, y, u| {
            target.pixels[y * target.w + x] = run.pixels[u];
        });
    }
}

/// A solid contiguous fill belongs to a face of the drawing. Preserve
/// both colours and the actual set of changed pixels. Sampling the latter
/// alone would paint *over* a line snapped to a different pixel after a
/// rotation. Reconcile only a narrow fringe with the rerendered boundary.
pub(super) struct Fill {
    pub from: u32,
    pub to: u32,
    pub spans: Vec<Span>,
}

impl Fill {
    pub fn from_runs(from: u32, runs: &[Run]) -> Option<Self> {
        let to = *runs.first()?.pixels.first()?;
        if runs.iter().any(|r| r.pixels.iter().any(|&p| p != to)) {
            return None;
        }
        let spans: Vec<_> = runs
            .iter()
            .map(|r| Span {
                x: r.x,
                y: r.y,
                len: r.pixels.len() as u32,
            })
            .collect();
        Some(Self {
            from,
            to,
            spans: Span::merged(spans),
        })
    }

    pub fn valid(&self, w: u32, h: u32) -> bool {
        self.from != self.to
            && !self.spans.is_empty()
            && self
                .spans
                .iter()
                .all(|s| s.x < w && s.y < h && s.len > 0 && s.len <= w - s.x)
    }

    pub fn draw(&self, target: &mut Target<'_>, m: Affine2D, width: u32, height: u32) {
        let Some(inv) = m.try_invert() else { return };
        let Some(b) = self.spans.iter().map(|s| s.rect()).reduce(union) else {
            return;
        };
        let rect = map_rect(m, b);
        let (l, t, r, b) = target.rect;
        let margin = (m.a.hypot(m.b).max(m.c.hypot(m.d)).ceil() + 1.).clamp(2., 64.) as usize;
        let x0 = l.max((rect.left - margin as f64).floor() as u32) as usize;
        let y0 = t.max((rect.top - margin as f64).floor() as u32) as usize;
        let x1 = r.min((rect.right + margin as f64).ceil() as u32) as usize;
        let y1 = b.min((rect.bottom + margin as f64).ceil() as u32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let w = x1 - x0;
        let h = y1 - y0;
        let mut mask = vec![0u8; w * h];
        let matches = |c: u32| c == self.from || (c | self.from) >> 24 == 0;
        for &span in &self.spans {
            span.project(m, inv, target.rect, |x, y, _| {
                if matches(target.pixels[y * target.w + x]) {
                    mask[(y - y0) * w + x - x0] = 1;
                }
            });
        }
        // Grow from the projected face, never diagonally through a corner
        // or across a redrawn line. The original page is also a boundary.
        let mut front = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if mask[i] == 0 {
                    continue;
                }
                target.pixels[(y + y0) * target.w + x + x0] = self.to;
                if (x > 0 && mask[i - 1] == 0)
                    || (x + 1 < w && mask[i + 1] == 0)
                    || (y > 0 && mask[i - w] == 0)
                    || (y + 1 < h && mask[i + w] == 0)
                {
                    front.push(i);
                }
            }
        }
        let mut next = Vec::new();
        for _ in 0..margin {
            if front.is_empty() {
                break;
            }
            for i in front.drain(..) {
                let (x, y) = (i % w, i / w);
                let mut try_paint = |j: usize| {
                    if mask[j] != 0 {
                        return;
                    }
                    mask[j] = 1;
                    let (x, y) = (x0 + j % w, y0 + j / w);
                    let dst = &mut target.pixels[y * target.w + x];
                    if !matches(*dst) {
                        return;
                    }
                    let q = inv.transform_point(Point2::new(x as f64 + 0.5, y as f64 + 0.5));
                    if (0.0..width as f64).contains(&q.x) && (0.0..height as f64).contains(&q.y) {
                        *dst = self.to;
                        next.push(j);
                    }
                };
                if x > 0 {
                    try_paint(i - 1)
                }
                if x + 1 < w {
                    try_paint(i + 1)
                }
                if y > 0 {
                    try_paint(i - w)
                }
                if y + 1 < h {
                    try_paint(i + w)
                }
            }
            std::mem::swap(&mut front, &mut next);
        }
    }
}
