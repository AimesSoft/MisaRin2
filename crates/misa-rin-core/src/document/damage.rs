//! A bounded set of half-open canvas rectangles. Keep the union alongside it
//! for readers that require a single, tightly packed frame.
use super::*;
pub(super) type Region = (u32, u32, u32, u32);
const LIMIT: usize = 16;
#[derive(Default, Clone, Copy)]
pub(super) struct Damage {
    rects: [Region; LIMIT],
    len: usize,
}
fn area(r: Region) -> u64 {
    u64::from(r.2 - r.0) * u64::from(r.3 - r.1)
}
fn union(a: Region, b: Region) -> Region {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}
impl Damage {
    pub(super) fn add_brush_rect(
        &mut self,
        w: u32,
        h: u32,
        selection: Option<Option<(&[u8], (i32, i32, i32, i32))>>,
        r: (i32, i32, i32, i32),
    ) {
        let (x, y, x1, y1) = r;
        // Only a single recorded region can prove this footprint is covered.
        // An overall bounding box may contain untouched gaps.
        if selection.is_some()
            && self.rects().iter().any(|&(a, b, c, d)| {
                x >= a as i32 && y >= b as i32 && x1 <= c as i32 && y1 <= d as i32
            })
        {
            return;
        }
        if let Some((a, b, c, d)) = LiveDocument::clip_rect_to_selection_info(
            w as usize, h as usize, selection, x, y, x1, y1, None,
        ) {
            self.add((a as u32, b as u32, c as u32, d as u32));
        }
    }

    pub(super) fn brush_bounds(&self) -> Option<(i32, i32, i32, i32)> {
        self.bounds()
            .map(|(x, y, x1, y1)| (x as i32, y as i32, x1 as i32, y1 as i32))
    }

    pub(super) fn rects(&self) -> &[Region] {
        &self.rects[..self.len]
    }
    pub(super) fn bounds(&self) -> Option<Region> {
        self.rects().iter().copied().reduce(union)
    }
    pub(super) fn clear(&mut self) {
        self.len = 0;
    }
    pub(super) fn add(&mut self, mut r: Region) {
        if r.0 >= r.2 || r.1 >= r.3 {
            return;
        }
        let mut i = 0;
        while i < self.len {
            let old = self.rects[i];
            let merged = union(old, r);
            // Coalesce nearby dabs. Distant mirror copies must not include the gap.
            if area(merged) * 4 <= (area(old) + area(r)) * 5 {
                self.len -= 1;
                self.rects[i] = self.rects[self.len];
                r = merged;
                i = 0;
            } else {
                i += 1;
            }
        }
        if self.len == LIMIT {
            // Bound the cost even on long, scattered or radial strokes.
            let best = (0..LIMIT)
                .min_by_key(|&i| area(union(self.rects[i], r)) - area(self.rects[i]))
                .unwrap();
            self.rects[best] = union(self.rects[best], r);
        } else {
            self.rects[self.len] = r;
            self.len += 1;
        }
    }
    pub(super) fn extend(&mut self, other: &Damage) {
        for &r in other.rects() {
            self.add(r);
        }
    }
}

#[derive(Default)]
pub(super) struct Updates {
    pub(super) draw: Damage,
    pub(super) present: Damage,
    pub(super) reduced: Damage,
    pub(super) slow_frames: u8,
    pub(super) fast_frames: u8,
}

impl LiveDocument {
    pub(super) fn record_region_tiles(&mut self, id: &str, regions: &Damage) {
        for &(x, y, x1, y1) in regions.rects() {
            self.record_tile_undo_rect(id, x as i32, y as i32, x1 as i32, y1 as i32);
        }
    }

    pub(super) fn mark_layer_regions(
        &mut self,
        layer_id: &str,
        regions: &Damage,
        mark_dirty: bool,
    ) {
        if self.selected_layer_id != layer_id {
            self.invalidate_tier_cache();
        }
        for &(x, y, x1, y1) in regions.rects() {
            self.mark_dirty_rect(x as i32, y as i32, x1 as i32, y1 as i32);
        }
        if !self.in_brush_preview() {
            self.revision = self.revision.saturating_add(1);
            self.updated_at_micros = now_micros();
            self.dirty |= mark_dirty;
        }
    }

    // Only the display cache may carry a decimated preview. Never count its
    // correction as a new edit or as new timelapse content.
    pub(crate) fn finish_reduced_preview(&mut self) {
        self.updates.fast_frames = 0;
        self.updates.slow_frames = 0;
        let pending = std::mem::take(&mut self.updates.reduced);
        if let Some(r) = pending.bounds() {
            self.updates.draw.extend(&pending);
            self.updates.present.extend(&pending);
            self.dirty_rect = union_u32_bbox(self.dirty_rect, Some(r));
            self.present_dirty_rect = union_u32_bbox(self.present_dirty_rect, Some(r));
            self.pixel_revision = self.pixel_revision.saturating_add(1);
            crate::native_bridge::bump_pixel_revision();
        }
    }
}

impl Updates {
    // Two consecutive missed 60 Hz budgets to enter. Four inexpensive
    // half-resolution samples to retry full precision without oscillation.
    pub(super) fn observe_composite(&mut self, micros: u128, step: usize) {
        if step == 1 {
            self.slow_frames = if micros > 16_667 {
                self.slow_frames.saturating_add(1)
            } else {
                0
            };
            self.fast_frames = 0;
        } else {
            self.fast_frames = if micros < 3_000 {
                self.fast_frames.saturating_add(1)
            } else {
                0
            };
            if self.fast_frames >= 4 {
                self.slow_frames = 0;
            }
        }
    }
}
