//! A one-cell break in a straight stroke is part of the design. Recover
//! facing caps from the original stamps, including their actual widths.
//! Reserve the strip between them while rasterizing. No existing ink is
//! erased, and nearby dots or strokes of another colour are unaffected.
use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(super) struct AxisRun {
    vertical: bool,
    track: i32,
    first: i32,
    last: i32,
}

impl AxisRun {
    pub(super) fn detect(s: Style, tips: &[Tip]) -> Option<Self> {
        if s.erase || !s.connect || tips.len() < 2 {
            return None;
        }
        let a = tips.first()?;
        let b = tips.last()?;
        let vertical = (a.y - b.y).abs() > (a.x - b.x).abs();
        let axes = |d: &Tip| {
            if vertical {
                (d.y as f64, d.x as f64)
            } else {
                (d.x as f64, d.y as f64)
            }
        };
        let (start, cross) = axes(a);
        let (end, _) = axes(b);
        if (end - start).abs() < 2. {
            return None;
        }
        let track = cross.floor();
        let offset = track + 0.5 - cross;
        let mut first = i32::MAX;
        let mut last = i32::MIN;
        let mut prev = start;
        for tip in tips {
            let (u, v) = axes(tip);
            // Decoding constructs the cached geometry before validating
            // the entire record. Bound the integer conversion here too.
            if !tip.valid()
                || (v - cross).abs() > 1e-4
                || (u - prev) * (end - start) < -1e-4
                || (u - prev).abs() > (2. * tip.radius as f64).max(1.5)
            {
                return None;
            }
            prev = u;
            let r = if s.shape == 2 {
                pixel::half_side(tip.radius)
            } else {
                ((tip.radius as f64).powi(2) - offset * offset)
                    .max(0.)
                    .sqrt()
            };
            // Hard coverage uses sample centres strictly inside the tip.
            let left = (u - r - 0.5).floor() as i32 + 1;
            let right = (u + r - 0.5).ceil() as i32 - 1;
            if left <= right {
                first = first.min(left);
                last = last.max(right);
            }
        }
        (last as i64 - first as i64 >= 2).then_some(Self {
            vertical,
            track: track as i32,
            first,
            last,
        })
    }
}

type GapKey = (u32, bool, i32, i32);
#[derive(Default)]
pub(super) struct Breaks(HashMap<GapKey, u8>);

impl Breaks {
    // Batches split at 64 marks. Pair ends across that storage boundary
    // only if they were drawn in the same document coordinate system.
    pub(super) fn collect(group: &[Batch], m: Affine2D) -> Self {
        let mut gaps = Self::default();
        if grid_map(m).is_some() {
            return gaps;
        }
        for mark in group.iter().flat_map(|b| b.marks.iter()) {
            let Mark::Brush(stroke) = &**mark else {
                continue;
            };
            let Some(run) = stroke.axis else { continue };
            let key = |gap| (stroke.style.color, run.vertical, run.track, gap);
            *gaps.0.entry(key(run.first - 1)).or_default() |= 1;
            *gaps.0.entry(key(run.last + 1)).or_default() |= 2;
        }
        gaps
    }

    pub(super) fn clip(&self, stroke: &Stroke, mut page: Rect2D, inverse: Affine2D) -> Rect2D {
        let Some(run) = stroke.axis else { return page };
        if self.0.is_empty() {
            return page;
        }
        let (a, b, low, high) = if run.vertical {
            (inverse.b, inverse.d, &mut page.top, &mut page.bottom)
        } else {
            (inverse.a, inverse.c, &mut page.left, &mut page.right)
        };
        if a.hypot(b) > 1. + 1e-8 {
            return page;
        }
        let paired = |gap| {
            self.0
                .get(&(stroke.style.color, run.vertical, run.track, gap))
                == Some(&3)
        };
        // Project the half-width of a target cell onto the source axis.
        // The two half-open intervals must be separated by at least one
        // whole projected cell to prevent even a corner-to-corner weld.
        let half = (a.abs() + b.abs()) * 0.5;
        if paired(run.first - 1) {
            *low = low.max(run.first as f64 - 0.5 + half);
        }
        if paired(run.last + 1) {
            *high = high.min(run.last as f64 + 1.5 - half);
        }
        page
    }
}
