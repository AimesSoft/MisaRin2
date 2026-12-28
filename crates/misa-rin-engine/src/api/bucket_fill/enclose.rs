//! Enclose and fill. The lasso identifies exits, not walls. Analyse the
//! original reference (including the halo outside the stroke) before clipping
//! the result to the lasso. An existing document selection clips only writes.
use super::{
    antialias, distance, edge, export_patch, gap, has_neighbor, neighbors, swallow::Guides,
    FloodFillPatch, INTERIOR,
};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum EncloseTarget {
    #[default]
    WhiteOrTransparent = 0,
    Transparent = 1,
    White = 2,
}

#[derive(Debug, Clone, Copy)]
pub struct EncloseOptions {
    pub target: EncloseTarget,
    pub tolerance: u8,
    pub gap: u8,
    pub expand: i8,
    pub antialias: u8,
    pub canvas_edge: bool,
}

impl EncloseOptions {
    pub fn accepts(self, pixel: u32) -> bool {
        let transparent = (pixel >> 24) as u8 <= self.tolerance;
        match self.target {
            EncloseTarget::WhiteOrTransparent => {
                transparent || distance(pixel, u32::MAX) <= self.tolerance
            }
            EncloseTarget::Transparent => transparent,
            EncloseTarget::White => distance(pixel, u32::MAX) <= self.tolerance,
        }
    }
}

/// All buffers use the same compact rectangle. It must contain a margin
/// around the lasso except where clipped by the actual canvas. Any non-zero
/// scope value is inside. Coverage from a pre-existing selection is applied
/// by the document after this function returns. For a composite reference,
/// `ink_above` reports whether a local pixel is covered by a higher layer.
/// Never cover a lower layer's line when painting from above.
pub fn enclose_fill_patch(
    width: usize,
    pixels: Vec<u32>,
    reference: Option<&[u32]>,
    scope: &[u8],
    color: u32,
    options: EncloseOptions,
    ink_above: impl Fn(usize) -> bool,
) -> FloodFillPatch {
    let len = pixels.len();
    if width == 0
        || len == 0
        || len % width != 0
        || scope.len() != len
        || reference.is_some_and(|r| r.len() != len)
    {
        return FloodFillPatch::empty();
    }
    let height = len / width;
    let samples = reference.unwrap_or(&pixels);
    let mut paper: Vec<u8> = samples
        .iter()
        .map(|&p| u8::from(options.accepts(p)))
        .collect();
    if !paper.contains(&0) || !paper.contains(&1) {
        return FloodFillPatch::empty();
    }
    let mut mask = paper.clone();
    let lasso_exits = (0..len).filter(|&i| {
        if scope[i] != 0 || paper[i] == 0 {
            return false;
        }
        let mut adjacent = false;
        neighbors(i, width, len, |j| adjacent |= scope[j] != 0);
        adjacent
    });
    let exits = canvas_exits(&paper, width, options.canvas_edge);
    gap::enclosed(
        &mut mask,
        width,
        height,
        usize::from(options.gap.min(64)),
        lasso_exits.chain(exits),
    );
    for (m, &s) in mask.iter_mut().zip(scope) {
        *m &= u8::from(s != 0);
    }
    if !mask.contains(&1) {
        return FloodFillPatch::empty();
    }

    // Keep internal ink backed by a single flat even when the reference
    // layer is later hidden. Never copy reference pigment onto the target.
    if let Some(samples) = reference {
        // White or transparent paper excluded by the target is still paper.
        // A stroke below the active layer must also stop the underpaint.
        let both = EncloseOptions {
            target: EncloseTarget::WhiteOrTransparent,
            ..options
        };
        for (i, p) in paper.iter_mut().enumerate() {
            if *p == 0 && (both.accepts(samples[i]) || !ink_above(i)) {
                *p = 1;
            }
        }
        // A hole in a solid background has no opposite side to a stroke.
        // Backing all the way to the lasso would paint the entire backdrop.
        if paper.iter().zip(&mask).any(|(&p, &m)| p != 0 && m == 0) {
            back_ink(&mut mask, &paper, width);
        }
    }
    if options.expand != 0 {
        resize(&mut mask, width, options.expand.clamp(-16, 16));
    }
    paint_mask(width, pixels, mask, Some(scope), color, options, false)
}

pub(super) fn canvas_exits(paper: &[u8], width: usize, canvas_edge: bool) -> Vec<usize> {
    let len = paper.len();
    let height = len / width;
    let mut exits = Vec::new();
    // A real canvas edge can close clipped shapes. A stretch of blank
    // paper connected to a corner still belongs to the background.
    for (start, step, length) in [
        (0, 1, width),
        (len - width, 1, width),
        (0, width, height),
        (width - 1, width, height),
    ] {
        let line = (0..length).map(|k| start + step * k);
        if canvas_edge {
            exits.extend(line.clone().take_while(|&i| paper[i] != 0));
            exits.extend(line.rev().take_while(|&i| paper[i] != 0));
        } else {
            exits.extend(line);
        }
    }
    exits
}

pub(super) fn paint_mask(
    width: usize,
    mut pixels: Vec<u32>,
    mut mask: Vec<u8>,
    scope: Option<&[u8]>,
    color: u32,
    options: EncloseOptions,
    replace_flat: bool,
) -> FloodFillPatch {
    let height = pixels.len() / width;
    // A composite can contain ink above a blank layer. Only the actual
    // destination determines whether an antialiased stroke needs its old
    // backing replaced. Reuse the bucket's ramp tracing on that layer.
    let mut transparent = false;
    let mut white = false;
    let mut has_ink = false;
    for (i, m) in mask.iter_mut().enumerate() {
        let px = pixels[i];
        if *m != 0
            && scope.is_none_or(|s| s[i] != 0)
            && (replace_flat || px >> 24 == 0 || options.accepts(px))
        {
            *m = INTERIOR;
            white |= px >> 24 == 255;
            transparent |= px >> 24 == 0;
        } else {
            *m = 0;
            has_ink |= px != 0 && px != u32::MAX;
        }
    }
    if !replace_flat && has_ink && options.expand >= 0 {
        let guides = Guides {
            colors: &[],
            pixels: &pixels,
            samples: &pixels,
            start: 0,
            selection: scope,
        };
        for (needed, base) in [(transparent, 0), (white, u32::MAX)] {
            if needed {
                edge::Boundary {
                    width,
                    height,
                    samples: &pixels,
                    selection: scope,
                    base,
                    tolerance: options.tolerance,
                }
                .trace(&mut mask, &guides);
            }
        }
    }

    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (i, px) in pixels.iter_mut().enumerate() {
        let next = match mask[i] {
            0 => continue,
            INTERIOR if options.antialias > 0 && has_neighbor(&mask, width, i, 0) => {
                let coverage = antialias::coverage(&mask, width, height, i, options.antialias);
                edge::mix(*px, color, coverage.into())
            }
            INTERIOR => color,
            ink => edge::underpaint(*px, if *px >> 24 == 255 { u32::MAX } else { 0 }, color, ink),
        };
        if next != *px {
            *px = next;
            let (x, y) = (i % width, i / width);
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
    }
    export_patch(
        width,
        &pixels,
        left as i32,
        top as i32,
        right as i32,
        bottom as i32,
    )
}

// Assign ink to the closest side. A dividing line between two interior
// regions belongs entirely to the flat. A contour stops at its centre.
pub(super) fn back_ink(mask: &mut [u8], paper: &[u8], width: usize) {
    let mut queue = VecDeque::new();
    for (i, &passable) in paper.iter().enumerate() {
        if passable == 0 && has_neighbor(paper, width, i, 1) {
            queue.push_back(i);
        }
    }
    // Store the first wave separately from interior cells until every
    // boundary pixel is classified, avoiding a scan-direction bias.
    for &i in &queue {
        mask[i] = if has_neighbor(mask, width, i, 1) {
            3
        } else {
            2
        };
    }
    while let Some(i) = queue.pop_front() {
        neighbors(i, width, mask.len(), |j| {
            if paper[j] == 0 && mask[j] == 0 {
                mask[j] = mask[i];
                queue.push_back(j);
            }
        });
    }
    for v in mask {
        *v &= 1;
    }
}

// Propagate only the contour. Negative offsets run the same operation
// in the complement, so shrinkage does not cut off the canvas border.
pub(super) fn resize(mask: &mut [u8], width: usize, amount: i8) {
    let source = u8::from(amount > 0);
    let mut queue = VecDeque::new();
    for i in 0..mask.len() {
        if mask[i] != source && has_neighbor(mask, width, i, source) {
            queue.push_back(i);
        }
    }
    for &i in &queue {
        mask[i] = source;
    }
    for _ in 1..amount.unsigned_abs() {
        for _ in 0..queue.len() {
            let i = queue.pop_front().unwrap();
            neighbors(i, width, mask.len(), |j| {
                if mask[j] != source {
                    mask[j] = source;
                    queue.push_back(j);
                }
            });
        }
    }
}
