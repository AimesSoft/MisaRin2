//! An open centre line picks entire regions. The reference and predicted seams
//! are fixed for one gesture, so the preview and final fill use the same cells.
use super::{enclose, gap, EncloseOptions, FloodFillPatch};
use std::sync::Arc;

/// Which side of the paint layer supplies the boundaries for this stroke.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CrossReference {
    Current,
    Above,
    Below,
}

type Bounds = (u32, u32, u32, u32);

pub struct CrossFill {
    width: usize,
    paper: Arc<Vec<u8>>,
    parent: Vec<u8>,
    selected: Vec<u8>,
    adjusted: Option<Vec<u8>>,
    bounds: Option<Bounds>,
    options: EncloseOptions,
    reference: CrossReference,
}

/// Reuse the predicted seams while filling different colours under the same lines.
/// Compare the actual wall map so changes to layer groups, opacity or selection
/// of the reference never rely on a fragile document revision heuristic.
#[derive(Default)]
pub struct CrossFillCache {
    key: (usize, u8, Option<bool>),
    paper: Arc<Vec<u8>>,
    parent: Vec<u8>,
}

impl CrossFillCache {
    /// `paper` is a binary map of the reference (0 ink, 1 paper). When the
    /// ink is separate the destination may already contain arbitrary flat colours.
    pub fn start(
        &mut self,
        width: usize,
        paper: Vec<u8>,
        options: EncloseOptions,
        ignore_exterior: bool,
        reference: CrossReference,
    ) -> Option<CrossFill> {
        self.start_with_flat(width, paper, options, ignore_exterior, reference, None)
    }

    /// A nonzero flat pixel marks visible paint under the line art. Apply it
    /// to the stroke's private map so edits, undo and visibility changes never
    /// reuse a stale silhouette or invalidate the expensive ink prediction.
    pub fn start_with_flat(
        &mut self,
        width: usize,
        paper: Vec<u8>,
        options: EncloseOptions,
        ignore_exterior: bool,
        reference: CrossReference,
        flat: Option<Vec<u8>>,
    ) -> Option<CrossFill> {
        let len = paper.len();
        if width == 0
            || len == 0
            || len % width != 0
            || flat.as_ref().is_some_and(|f| f.len() != len)
            || !paper.contains(&1)
            || (ignore_exterior && !paper.contains(&0))
        {
            return None;
        }
        let key = (
            width,
            options.gap.min(64),
            ignore_exterior.then_some(options.canvas_edge),
        );
        if key != self.key || paper != *self.paper {
            self.key = key;
            self.parent = gap::open_partition(&paper, width, len / width, key.1 as usize);
            if ignore_exterior {
                let exits = enclose::canvas_exits(&paper, width, options.canvas_edge);
                gap::visit(&paper, width, &mut self.parent, exits, |_| {});
            }
            self.paper = Arc::new(paper);
        }
        let mut parent = self.parent.clone();
        if ignore_exterior && reference == CrossReference::Above {
            if let Some(flat) = flat {
                let exits = enclose::canvas_exits(&self.paper, width, options.canvas_edge);
                gap::recover_flats(&self.paper, width, &mut parent, flat, &exits);
            }
        }
        Some(CrossFill {
            width,
            paper: Arc::clone(&self.paper),
            parent,
            selected: vec![0; len],
            bounds: None,
            options,
            reference,
            adjusted: None,
        })
    }
}

impl CrossFill {
    /// Returns the half-open bounds of newly reached regions only.
    pub fn extend(&mut self, from: [f64; 2], to: [f64; 2]) -> Option<Bounds> {
        let width = self.width;
        let mut seeds = Vec::new();
        walk_segment(width, self.paper.len() / width, from, to, |i| {
            if self.paper[i] != 0 && self.selected[i] == 0 {
                seeds.push(i);
            }
        });
        let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
        gap::visit(&self.paper, width, &mut self.parent, seeds, |i| {
            self.selected[i] = 255;
            let (x, y) = ((i % width) as u32, (i / width) as u32);
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
        });
        if left >= right {
            return None;
        }
        // At the default offset the selected paper already is the preview.
        // Otherwise recompute only when a new cell was actually reached.
        if self.options.expand != 0 {
            let mut preview = self.adjusted.take().unwrap_or_default();
            preview.clone_from(&self.selected);
            self.prepare_mask(&mut preview);
            for (m, &paper) in preview.iter_mut().zip(self.paper.iter()) {
                *m = (*m & paper) * 255;
            }
            self.adjusted = Some(preview);
            let pad = self.options.expand.clamp(0, 16) as u32;
            left = left.saturating_sub(pad);
            top = top.saturating_sub(pad);
            right = (right + pad).min(width as u32);
            bottom = (bottom + pad).min((self.paper.len() / width) as u32);
        }
        let (x0, y0, x1, y1) = self.bounds.unwrap_or((left, top, right, bottom));
        self.bounds = Some((x0.min(left), y0.min(top), x1.max(right), y1.max(bottom)));
        Some((left, top, right, bottom))
    }

    pub fn mask(&self) -> &[u8] {
        self.adjusted.as_deref().unwrap_or(&self.selected)
    }

    pub fn bounds(&self) -> Option<Bounds> {
        self.bounds
    }

    fn prepare_mask(&self, mask: &mut [u8]) {
        for m in mask.iter_mut() {
            *m &= 1;
        }
        if self.reference == CrossReference::Above
            && self
                .paper
                .iter()
                .zip(&*mask)
                .any(|(&p, &m)| p != 0 && m == 0)
        {
            enclose::back_ink(mask, &self.paper, self.width);
        }
        if self.options.expand != 0 {
            enclose::resize(mask, self.width, self.options.expand.clamp(-16, 16));
            if self.reference != CrossReference::Above {
                for (m, &p) in mask.iter_mut().zip(self.paper.iter()) {
                    *m &= p;
                }
            }
        }
    }

    pub fn into_patch(mut self, pixels: &[u32], color: u32) -> FloodFillPatch {
        if self.bounds.is_none() || pixels.len() != self.selected.len() {
            return FloodFillPatch::empty();
        }
        self.adjusted = None;
        self.parent = Vec::new();
        let mut mask = std::mem::take(&mut self.selected);
        self.prepare_mask(&mut mask);
        let width = self.width;
        let separate = self.reference != CrossReference::Current;
        let options = self.options;
        drop(self);
        if !separate {
            return enclose::paint_mask(width, pixels.to_vec(), mask, None, color, options, false);
        }

        // Backing and expansion can change the bounds. Copy only the affected
        // part of the flat plus a rim for contour antialiasing.
        let (mut l, mut t, mut r, mut b) = (width, pixels.len() / width, 0, 0);
        for (y, row) in mask.chunks_exact(width).enumerate() {
            if let Some(x) = row.iter().position(|&m| m != 0) {
                l = l.min(x);
                r = r.max(row.iter().rposition(|&m| m != 0).unwrap() + 1);
                t = t.min(y);
                b = y + 1;
            }
        }
        if l >= r {
            return FloodFillPatch::empty();
        }
        l = l.saturating_sub(2);
        t = t.saturating_sub(2);
        r = (r + 2).min(width);
        b = (b + 2).min(pixels.len() / width);
        let mut dst = Vec::with_capacity((r - l) * (b - t));
        for y in t..b {
            let range = y * width + l..y * width + r;
            dst.extend_from_slice(&pixels[range.clone()]);
            mask.copy_within(range, (y - t) * (r - l));
        }
        mask.truncate(dst.len());
        let mut patch = enclose::paint_mask(r - l, dst, mask, None, color, options, true);
        if patch.width > 0 {
            patch.left += l as i32;
            patch.top += t as i32;
        }
        patch
    }
}

// Clip before stepping so off-canvas input cannot create phantom strokes along
// an edge. Visit every cell intersected by the centre line, skipping side cells
// that are only touched at an exact corner.
fn walk_segment(width: usize, height: usize, a: [f64; 2], b: [f64; 2], mut hit: impl FnMut(usize)) {
    let delta = [b[0] - a[0], b[1] - a[1]];
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for (axis, extent) in [width, height].into_iter().enumerate() {
        let (v, d, size) = (a[axis], delta[axis], extent as f64);
        if !v.is_finite() || !d.is_finite() || v.min(b[axis]) >= size || v.max(b[axis]) < 0. {
            return;
        }
        if d != 0. {
            let (lo, hi) = (-v / d, (size - v) / d);
            start = start.max(lo.min(hi));
            end = end.min(lo.max(hi));
        }
    }
    if start > end {
        return;
    }
    let cell = |axis: usize, t: f64, extent: usize| {
        ((a[axis] + t * delta[axis]).floor() as usize).min(extent - 1)
    };
    let (mut x, mut y) = (cell(0, start, width), cell(1, start, height));
    let (tx, ty) = (cell(0, end, width), cell(1, end, height));
    let [dx, dy] = delta;
    loop {
        hit(y * width + x);
        if (x, y) == (tx, ty) {
            break;
        }
        let next = |c: usize, target: usize, origin: f64, step: f64| {
            if c == target {
                f64::INFINITY
            } else {
                ((c + usize::from(step > 0.)) as f64 - origin) / step
            }
        };
        let u = next(x, tx, a[0], dx);
        let v = next(y, ty, a[1], dy);
        if u <= v {
            x = if x < tx { x + 1 } else { x - 1 };
        }
        if v <= u {
            y = if y < ty { y + 1 } else { y - 1 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::walk_segment;

    #[test]
    fn centre_line_clips_without_hitting_neighbouring_corners() {
        let walk = |a, b| {
            let mut v = Vec::new();
            walk_segment(5, 5, a, b, |i| v.push(i));
            v
        };
        assert_eq!(walk([0.2, 0.2], [4.7, 4.7]), [0, 6, 12, 18, 24]);
        assert_eq!(walk([4.7, 4.7], [0.2, 0.2]), [24, 18, 12, 6, 0]);
        assert_eq!(walk([0.5, 0.9], [2.5, 1.1]), [0, 1, 6, 7]);
        assert_eq!(walk([3.1, 30.], [3.1, -9.]), [23, 18, 13, 8, 3]);
        assert!(walk([-1., -1.], [-1., 99.]).is_empty());
        assert!(walk([f64::INFINITY, 0.], [2., 2.]).is_empty());
    }
}
