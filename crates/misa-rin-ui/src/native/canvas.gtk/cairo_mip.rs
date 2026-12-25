// Cached box-filtered mip chain for downscaled Cairo fallback canvas rendering.
// Cairo's `Filter::Good` rebuilds its own pyramid on every paint once the source
// surface is dirty, which costs tens of milliseconds per frame during strokes.
// Keeping our own chain lets us paint with cheap `Bilinear` sampling instead.

use bern_gtk::gtk::cairo;

/// Largest cached mip level kept for qualitative canvas downscaling (1/16).
pub(super) const MAX_CANVAS_MIP_LEVEL: u32 = 4;

pub(super) fn canvas_mip_dim(len: u32, level: u32) -> u32 {
    if level >= 32 {
        return 1;
    }
    let step = 1u32 << level;
    len.max(1).div_ceil(step).max(1)
}

/// Box-filter `src` region into `dst` at exactly 0.5 scale. Cairo's bilinear
/// sampling at 0.5 lands between the 2x2 taps, so this is a cheap box downsample
/// without the pyramid rebuild cost of `cairo::Filter::Good`.
pub(super) fn downsample_canvas_half(
    src: &cairo::ImageSurface,
    dst: &cairo::ImageSurface,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> bool {
    if w == 0 || h == 0 {
        return true;
    }
    let dx = x / 2;
    let dy = y / 2;
    let dw = x.saturating_add(w).div_ceil(2).saturating_sub(dx);
    let dh = y.saturating_add(h).div_ceil(2).saturating_sub(dy);
    if dw == 0 || dh == 0 {
        return true;
    }
    let Ok(cr) = cairo::Context::new(dst) else {
        return false;
    };
    // Clip in destination pixel space so odd source edges still cover whole
    // destination pixels; clipping in scaled source space leaves the last edge
    // pixel partially covered and makes incremental updates blend with old data.
    cr.rectangle(dx as f64, dy as f64, dw as f64, dh as f64);
    cr.clip();
    cr.scale(0.5, 0.5);
    let pattern = cairo::SurfacePattern::create(src);
    pattern.set_extend(cairo::Extend::Pad);
    pattern.set_filter(cairo::Filter::Bilinear);
    cr.set_operator(cairo::Operator::Source);
    cr.set_source(&pattern).is_ok() && cr.paint().is_ok()
}

/// Incremental Cairo mip-chain cache (`chain[i]` = 1/(2^(i+1)) of the canvas).
pub(super) struct CanvasMipCache {
    chain: Vec<cairo::ImageSurface>,
    src_w: u32,
    src_h: u32,
    invalid: bool,
    dirty: Option<(u32, u32, u32, u32)>,
}

impl Default for CanvasMipCache {
    fn default() -> Self {
        Self::new()
    }
}

impl CanvasMipCache {
    pub(super) fn new() -> Self {
        Self {
            chain: Vec::new(),
            src_w: 0,
            src_h: 0,
            invalid: true,
            dirty: None,
        }
    }

    /// Drop all cached mip surfaces and reset dimensions.
    pub(super) fn clear(&mut self) {
        self.chain.clear();
        self.src_w = 0;
        self.src_h = 0;
        self.invalid = true;
        self.dirty = None;
    }

    /// Mark the entire mip chain as stale so the next `ensure_level` rebuilds it.
    pub(super) fn invalidate(&mut self) {
        self.invalid = true;
        self.dirty = None;
    }

    /// Record a freshly uploaded canvas region (or a full canvas repaint) for mip upkeep.
    pub(super) fn mark_dirty(&mut self, rect: Option<(u32, u32, u32, u32)>) {
        match rect {
            None => self.invalidate(),
            Some((x, y, w, h)) => {
                if self.invalid || w == 0 || h == 0 {
                    return;
                }
                self.dirty = Some(match self.dirty {
                    None => (x, y, w, h),
                    Some((ox, oy, ow, oh)) => {
                        let x0 = ox.min(x);
                        let y0 = oy.min(y);
                        let x1 = ox.saturating_add(ow).max(x.saturating_add(w));
                        let y1 = oy.saturating_add(oh).max(y.saturating_add(h));
                        (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
                    }
                });
            }
        }
    }

    /// Return the cached mip surface for `level`, reusing existing levels whenever
    /// possible, incrementally updating dirty regions across all existing levels,
    /// and extending deeper levels from the deepest already-synced level.
    pub(super) fn ensure_level(
        &mut self,
        src: &cairo::ImageSurface,
        src_w: u32,
        src_h: u32,
        level: u32,
    ) -> Option<cairo::ImageSurface> {
        let level = level.min(MAX_CANVAS_MIP_LEVEL);
        if level == 0 || src_w == 0 || src_h == 0 {
            return None;
        }
        let target_len = level as usize;
        let size_changed = self.src_w != src_w || self.src_h != src_h;

        if size_changed || self.invalid || self.chain.is_empty() {
            // Release old surfaces before allocating new ones to avoid a 2x peak on large canvases.
            self.chain.clear();
            self.src_w = src_w;
            self.src_h = src_h;
            self.dirty = None;
            if !self.extend_chain(src, src_w, src_h, target_len) {
                self.clear();
                return None;
            }
            self.invalid = false;
        } else {
            // 1. Flush any accumulated partial dirty region across all already-allocated levels
            //    so every level in `self.chain` stays strictly in sync with `src`.
            if let Some(rect) = self.dirty.take() {
                if !self.update_existing_chain(src, rect) {
                    self.chain.clear();
                    self.src_w = src_w;
                    self.src_h = src_h;
                    if !self.extend_chain(src, src_w, src_h, target_len) {
                        self.clear();
                        return None;
                    }
                    self.invalid = false;
                    return self.chain.get(target_len - 1).cloned();
                }
            }

            // 2. If `level <= self.chain.len()`, reuse the cached surface directly.
            // 3. If `level > self.chain.len()`, keep existing levels `0..old_len` and
            //    build only the missing deeper levels `old_len..target_len`.
            if target_len > self.chain.len() && !self.extend_chain(src, src_w, src_h, target_len) {
                return None;
            }
        }

        self.chain.get(target_len - 1).cloned()
    }

    fn extend_chain(
        &mut self,
        src: &cairo::ImageSurface,
        src_w: u32,
        src_h: u32,
        target_len: usize,
    ) -> bool {
        if target_len > self.chain.capacity() {
            self.chain.reserve(target_len - self.chain.len());
        }
        let start_level = self.chain.len() as u32 + 1;
        for l in start_level..=target_len as u32 {
            let mw = canvas_mip_dim(src_w, l);
            let mh = canvas_mip_dim(src_h, l);
            let Ok(dst) = cairo::ImageSurface::create(cairo::Format::ARgb32, mw as i32, mh as i32)
            else {
                return false;
            };
            let pw = canvas_mip_dim(src_w, l - 1);
            let ph = canvas_mip_dim(src_h, l - 1);
            let prev = self.chain.last().unwrap_or(src);
            if !downsample_canvas_half(prev, &dst, 0, 0, pw, ph) {
                return false;
            }
            self.chain.push(dst);
        }
        true
    }

    fn update_existing_chain(
        &mut self,
        src: &cairo::ImageSurface,
        rect: (u32, u32, u32, u32),
    ) -> bool {
        let existing_levels = self.chain.len() as u32;
        if existing_levels == 0 {
            return true;
        }
        let mut cur = rect;
        let mut prev_w = self.src_w;
        let mut prev_h = self.src_h;
        for l in 1..=existing_levels {
            let idx = (l - 1) as usize;
            let x0 = (cur.0 & !1).min(prev_w);
            let y0 = (cur.1 & !1).min(prev_h);
            let x1 = (cur.0.saturating_add(cur.2).saturating_add(1) & !1).min(prev_w);
            let y1 = (cur.1.saturating_add(cur.3).saturating_add(1) & !1).min(prev_h);
            if x1 <= x0 || y1 <= y0 {
                return true;
            }
            let prev_surface = if idx == 0 { src } else { &self.chain[idx - 1] };
            let dst_surface = &self.chain[idx];
            if !downsample_canvas_half(prev_surface, dst_surface, x0, y0, x1 - x0, y1 - y0) {
                return false;
            }
            // Use ceil division: a dirty rect ending on an odd edge touches the
            // half-covered last pixel of the next mip level, which must be
            // propagated to deeper levels as well.
            let dx = x0 / 2;
            let dy = y0 / 2;
            let dw = x1.div_ceil(2).saturating_sub(dx);
            let dh = y1.div_ceil(2).saturating_sub(dy);
            cur = (dx, dy, dw, dh);
            prev_w = canvas_mip_dim(self.src_w, l);
            prev_h = canvas_mip_dim(self.src_h, l);
        }
        true
    }
}

#[cfg(test)]
mod mip_tests {
    use super::*;

    fn make_surface(w: u32, h: u32) -> cairo::ImageSurface {
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, w as i32, h as i32).unwrap();
        write_pattern(&mut surface, 0);
        surface
    }

    fn write_pattern(surface: &mut cairo::ImageSurface, seed: u32) {
        let w = surface.width() as usize;
        let h = surface.height() as usize;
        let stride = surface.stride() as usize;
        let mut data = surface.data().unwrap();
        for y in 0..h {
            for x in 0..w {
                let off = y * stride + x * 4;
                let x = x as u32;
                let y = y as u32;
                data[off] = ((x * 37 + y * 17 + seed * 11) % 256) as u8;
                data[off + 1] = ((x * 13 + y * 53 + seed * 7) % 256) as u8;
                data[off + 2] = ((x * 7 + y * 29 + seed * 5) % 256) as u8;
                data[off + 3] = 255;
            }
        }
        drop(data);
        surface.mark_dirty();
    }

    fn mutate_rect(surface: &mut cairo::ImageSurface, x: u32, y: u32, w: u32, h: u32, seed: u32) {
        let stride = surface.stride() as usize;
        let mut data = surface.data().unwrap();
        for yy in y..y + h {
            for xx in x..x + w {
                let off = yy as usize * stride + xx as usize * 4;
                data[off] = ((xx * 31 + yy * 19 + seed * 13) % 256) as u8;
                data[off + 1] = ((xx * 43 + yy * 11 + seed * 17) % 256) as u8;
                data[off + 2] = ((xx * 23 + yy * 47 + seed * 19) % 256) as u8;
                data[off + 3] = 255;
            }
        }
        drop(data);
        surface.mark_dirty_rectangle(x as i32, y as i32, w as i32, h as i32);
    }

    fn mutate_rect_premul_alpha(
        surface: &mut cairo::ImageSurface,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        alpha: u8,
        seed: u32,
    ) {
        let stride = surface.stride() as usize;
        let mut data = surface.data().unwrap();
        let a = u32::from(alpha).max(1);
        for yy in y..y + h {
            for xx in x..x + w {
                let off = yy as usize * stride + xx as usize * 4;
                // Premultiplied BGRA8 (on little-endian ARgb32): every channel <= alpha.
                let b = ((xx * 29 + yy * 13 + seed * 7) % (a + 1)) as u8;
                let g = ((xx * 17 + yy * 41 + seed * 11) % (a + 1)) as u8;
                let r = ((xx * 37 + yy * 7 + seed * 19) % (a + 1)) as u8;
                data[off] = b;
                data[off + 1] = g;
                data[off + 2] = r;
                data[off + 3] = alpha;
            }
        }
        drop(data);
        surface.mark_dirty_rectangle(x as i32, y as i32, w as i32, h as i32);
    }

    fn clear_rect(surface: &mut cairo::ImageSurface, x: u32, y: u32, w: u32, h: u32) {
        let stride = surface.stride() as usize;
        let mut data = surface.data().unwrap();
        for yy in y..y + h {
            for xx in x..x + w {
                let off = yy as usize * stride + xx as usize * 4;
                data[off..off + 4].fill(0);
            }
        }
        drop(data);
        surface.mark_dirty_rectangle(x as i32, y as i32, w as i32, h as i32);
    }

    fn surface_pixels(surface: &cairo::ImageSurface) -> Vec<u8> {
        let w = surface.width();
        let h = surface.height();
        let mut copy = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = cairo::Context::new(&copy).unwrap();
            let _ = cr.set_source_surface(surface, 0.0, 0.0);
            let _ = cr.paint();
        }
        let w = w as usize;
        let h = h as usize;
        let stride = copy.stride() as usize;
        let data = copy.data().unwrap();
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            out.extend_from_slice(&data[y * stride..y * stride + w * 4]);
        }
        out
    }

    fn copy_surface(surface: &cairo::ImageSurface) -> cairo::ImageSurface {
        let w = surface.width();
        let h = surface.height();
        let dst = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = cairo::Context::new(&dst).unwrap();
            let _ = cr.set_source_surface(surface, 0.0, 0.0);
            let _ = cr.paint();
        }
        dst
    }

    #[test]
    fn mip_dimensions_handle_odd_and_tiny_sizes() {
        assert_eq!(canvas_mip_dim(17, 1), 9);
        assert_eq!(canvas_mip_dim(17, 2), 5);
        assert_eq!(canvas_mip_dim(17, 3), 3);
        assert_eq!(canvas_mip_dim(17, 4), 2);
        assert_eq!(canvas_mip_dim(1, 4), 1);
    }

    #[test]
    fn incremental_mip_update_matches_full_rebuild() {
        let (w, h) = (17u32, 13u32);
        let mut source = make_surface(w, h);
        let mut cache = CanvasMipCache::new();
        let level = 4;
        let initial = cache.ensure_level(&source, w, h, level).unwrap();
        let initial_pixels = surface_pixels(&initial);

        let edits = [(3u32, 2u32, 5u32, 4u32), (10, 7, 1, 1), (0, 11, 17, 2)];
        for (idx, (x, y, rw, rh)) in edits.into_iter().enumerate() {
            mutate_rect(&mut source, x, y, rw, rh, idx as u32 + 1);
            cache.mark_dirty(Some((x, y, rw, rh)));
        }
        let updated = cache.ensure_level(&source, w, h, level).unwrap();
        let updated_pixels = surface_pixels(&updated);

        let source_copy = copy_surface(&source);
        let mut fresh = CanvasMipCache::new();
        let rebuilt = fresh.ensure_level(&source_copy, w, h, level).unwrap();
        assert_eq!(updated_pixels, surface_pixels(&rebuilt));
        assert_ne!(updated_pixels, initial_pixels);
    }

    #[test]
    fn incremental_mip_update_clears_transparent_erasures() {
        let (w, h) = (16u32, 12u32);
        let mut source = make_surface(w, h);
        let mut cache = CanvasMipCache::new();
        let level = 3;
        let before = cache.ensure_level(&source, w, h, level).unwrap();
        let before_pixels = surface_pixels(&before);

        clear_rect(&mut source, 4, 4, 4, 4);
        cache.mark_dirty(Some((4, 4, 4, 4)));
        let updated = cache.ensure_level(&source, w, h, level).unwrap();
        let updated_pixels = surface_pixels(&updated);

        let source_copy = copy_surface(&source);
        let mut fresh = CanvasMipCache::new();
        let rebuilt = fresh.ensure_level(&source_copy, w, h, level).unwrap();
        assert_eq!(updated_pixels, surface_pixels(&rebuilt));
        assert_ne!(updated_pixels, before_pixels);
    }

    #[test]
    fn full_dirty_rebuild_refreshes_all_mip_levels() {
        let (w, h) = (19u32, 11u32);
        let mut source = make_surface(w, h);
        let mut cache = CanvasMipCache::new();
        let level = 3;
        let before = cache.ensure_level(&source, w, h, level).unwrap();
        let before_pixels = surface_pixels(&before);

        mutate_rect(&mut source, 0, 0, w, h, 9);
        cache.mark_dirty(None);
        let after = cache.ensure_level(&source, w, h, level).unwrap();
        let after_pixels = surface_pixels(&after);
        assert_ne!(before_pixels, after_pixels);
        assert_eq!(after.width(), canvas_mip_dim(w, level) as i32);
        assert_eq!(after.height(), canvas_mip_dim(h, level) as i32);
    }

    #[test]
    fn multi_frame_incremental_updates_match_full_rebuild_at_every_level() {
        let (w, h) = (35u32, 29u32);
        let mut source = make_surface(w, h);
        let mut cache = CanvasMipCache::new();
        let _ = cache.ensure_level(&source, w, h, 4).unwrap();

        let frames: &[(u32, u32, u32, u32, u32)] = &[
            (1, 1, 3, 5, 1),
            (32, 0, 3, 4, 2),
            (15, 14, 7, 6, 3),
            (0, 26, 9, 3, 4),
            (29, 24, 6, 5, 1),
        ];

        for (idx, &(x, y, rw, rh, query_level)) in frames.iter().enumerate() {
            mutate_rect(&mut source, x, y, rw, rh, idx as u32 + 10);
            cache.mark_dirty(Some((x, y, rw, rh)));
            let _ = cache.ensure_level(&source, w, h, query_level).unwrap();
        }

        let source_copy = copy_surface(&source);
        let mut fresh = CanvasMipCache::new();
        let _ = fresh.ensure_level(&source_copy, w, h, 4).unwrap();

        for level in 1..=4 {
            let inc_mip = cache.ensure_level(&source, w, h, level).unwrap();
            let fresh_mip = fresh.ensure_level(&source_copy, w, h, level).unwrap();
            assert_eq!(
                surface_pixels(&inc_mip),
                surface_pixels(&fresh_mip),
                "mip level {level} drifted after multi-frame incremental updates"
            );
        }
    }

    #[test]
    fn semitransparent_premultiplied_alpha_and_erasure_match_full_rebuild() {
        let (w, h) = (21u32, 17u32);
        let mut source = make_surface(w, h);
        mutate_rect_premul_alpha(&mut source, 0, 0, w, h, 128, 1);

        let mut cache = CanvasMipCache::new();
        let _ = cache.ensure_level(&source, w, h, 4).unwrap();

        // Stroke with semi-transparent premultiplied pixels across odd boundaries.
        mutate_rect_premul_alpha(&mut source, 3, 5, 9, 7, 128, 4);
        cache.mark_dirty(Some((3, 5, 9, 7)));
        let _ = cache.ensure_level(&source, w, h, 2).unwrap();

        // Erase part of the semi-transparent stroke back to transparent.
        clear_rect(&mut source, 5, 6, 5, 5);
        cache.mark_dirty(Some((5, 6, 5, 5)));

        let source_copy = copy_surface(&source);
        let mut fresh = CanvasMipCache::new();
        let _ = fresh.ensure_level(&source_copy, w, h, 4).unwrap();

        for level in 1..=4 {
            let inc_mip = cache.ensure_level(&source, w, h, level).unwrap();
            let fresh_mip = fresh.ensure_level(&source_copy, w, h, level).unwrap();
            assert_eq!(
                surface_pixels(&inc_mip),
                surface_pixels(&fresh_mip),
                "mip level {level} mismatch on premultiplied alpha + erasure"
            );
        }
    }

    #[test]
    fn level_switching_reuses_existing_surfaces_and_extends_incrementally() {
        let (w, h) = (33u32, 25u32);
        let mut source = make_surface(w, h);
        let mut cache = CanvasMipCache::new();

        // Build levels 1..=3 initially.
        let l3_initial = cache.ensure_level(&source, w, h, 3).unwrap();
        let l1_initial = cache.ensure_level(&source, w, h, 1).unwrap();
        let l2_initial = cache.ensure_level(&source, w, h, 2).unwrap();
        let ptr_l1 = l1_initial.to_raw_none();
        let ptr_l2 = l2_initial.to_raw_none();
        let ptr_l3 = l3_initial.to_raw_none();

        // Dirty a region while zoomed to level 1: existing levels 1..=3 must be reused in place.
        mutate_rect(&mut source, 7, 5, 9, 8, 5);
        cache.mark_dirty(Some((7, 5, 9, 8)));
        let l1_after_edit = cache.ensure_level(&source, w, h, 1).unwrap();
        assert_eq!(l1_after_edit.to_raw_none(), ptr_l1);

        // Request deeper level 4: levels 1..=3 must still be reused, with only level 4 appended.
        let l4_extended = cache.ensure_level(&source, w, h, 4).unwrap();
        assert_eq!(
            cache.ensure_level(&source, w, h, 1).unwrap().to_raw_none(),
            ptr_l1
        );
        assert_eq!(
            cache.ensure_level(&source, w, h, 2).unwrap().to_raw_none(),
            ptr_l2
        );
        assert_eq!(
            cache.ensure_level(&source, w, h, 3).unwrap().to_raw_none(),
            ptr_l3
        );

        let source_copy = copy_surface(&source);
        let mut fresh = CanvasMipCache::new();
        let _ = fresh.ensure_level(&source_copy, w, h, 4).unwrap();

        for level in 1..=4 {
            let cached = cache.ensure_level(&source, w, h, level).unwrap();
            let rebuilt = fresh.ensure_level(&source_copy, w, h, level).unwrap();
            assert_eq!(
                surface_pixels(&cached),
                surface_pixels(&rebuilt),
                "mip level {level} pixel mismatch after level switching"
            );
        }
        assert_eq!(l4_extended.width(), canvas_mip_dim(w, 4) as i32);
        assert_eq!(l4_extended.height(), canvas_mip_dim(h, 4) as i32);
    }

    #[test]
    fn resize_clears_old_chain_and_rebuilds_for_new_dimensions() {
        let (w1, h1) = (32u32, 24u32);
        let src1 = make_surface(w1, h1);
        let mut cache = CanvasMipCache::new();
        let old_l3 = cache.ensure_level(&src1, w1, h1, 3).unwrap();
        let old_ptr = old_l3.to_raw_none();
        assert_eq!(old_l3.width(), canvas_mip_dim(w1, 3) as i32);
        assert_eq!(old_l3.height(), canvas_mip_dim(h1, 3) as i32);

        // Switch to a different canvas size and request a shallower level (2).
        let (w2, h2) = (21u32, 19u32);
        let mut src2 = make_surface(w2, h2);
        write_pattern(&mut src2, 7);

        let new_l2 = cache.ensure_level(&src2, w2, h2, 2).unwrap();
        assert_ne!(new_l2.to_raw_none(), old_ptr);
        assert_eq!(cache.chain.len(), 2);
        assert_eq!(new_l2.width(), canvas_mip_dim(w2, 2) as i32);
        assert_eq!(new_l2.height(), canvas_mip_dim(h2, 2) as i32);

        let src2_copy = copy_surface(&src2);
        let mut fresh = CanvasMipCache::new();
        let rebuilt_l2 = fresh.ensure_level(&src2_copy, w2, h2, 2).unwrap();
        assert_eq!(surface_pixels(&new_l2), surface_pixels(&rebuilt_l2));
    }
}
