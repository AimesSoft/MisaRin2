//! Shared copy-on-write brush backing, reversible brush preview, and 64x64 tile stroke undo.

use super::*;
// A snapshot may still hold the selected layer. Keep the first dabs in
// independent rows while a worker copies the backing store. Only this stroke
// owns the rows. The worker never locks the document or sees provisional ink.
#[cfg(not(target_family = "wasm"))]
pub(crate) struct BrushCopy {
    // A spare must not keep the original layer shared after a snapshot ends.
    pub(super) source: std::sync::Weak<Vec<u32>>,
    pub(super) scheduled: std::sync::atomic::AtomicBool,
    #[cfg(target_os = "windows")]
    pub(super) finishing: std::sync::atomic::AtomicBool,
    pub(super) ready: std::sync::OnceLock<Mutex<Vec<u32>>>,
}

#[cfg(not(target_family = "wasm"))]
impl BrushCopy {
    pub(super) fn start(self: &Arc<Self>) {
        if !self.scheduled.swap(true, Ordering::Relaxed) {
            let worker = Arc::downgrade(self);
            rayon::spawn(move || {
                if let Some(worker) = worker.upgrade() {
                    worker.prepare();
                }
            });
        }
    }

    pub(super) fn prepare(&self) {
        let Some(source) = self.source.upgrade() else {
            return; // The original layer was discarded before the task ran.
        };
        self.ready.get_or_init(|| {
            #[cfg(target_os = "windows")]
            let pixels = windows_brush_copy::copy(&source, &self.finishing);
            #[cfg(not(target_os = "windows"))]
            let pixels = source.to_vec();
            Mutex::new(pixels)
        });
    }
}

// A fast tap can end while a shared layer is still being copied. Do not
// change process priority or leave a Rayon worker with a different policy.
#[cfg(target_os = "windows")]
mod windows_brush_copy {
    use rayon::prelude::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    // processthreadsapi.h: ThreadPowerThrottling in THREAD_INFORMATION_CLASS
    // and the v1 layout of THREAD_POWER_THROTTLING_STATE.
    const POWER_THROTTLING: i32 = 3;
    const EXECUTION_SPEED: u32 = 1;
    #[repr(C)]
    struct Power {
        version: u32,
        control: u32,
        state: u32,
    }
    const SIZE: u32 = std::mem::size_of::<Power>() as u32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadInformation(thread: isize, class: i32, data: *mut Power, size: u32) -> i32;
        fn SetThreadInformation(thread: isize, class: i32, data: *const Power, size: u32) -> i32;
    }

    struct Restore(Power);
    impl Drop for Restore {
        fn drop(&mut self) {
            // SAFETY: the guard is local to the chunk, including during unwind.
            unsafe {
                SetThreadInformation(GetCurrentThread(), POWER_THROTTLING, &self.0, SIZE);
            }
        }
    }

    fn request_speed() -> Option<Restore> {
        let mut policy = Power {
            version: 1,
            control: 0,
            state: 0,
        };
        // SAFETY: the pseudo-handle is for the current worker and both
        // buffers have the declared size. Older systems may reject the call.
        unsafe {
            let thread = GetCurrentThread();
            if GetThreadInformation(thread, POWER_THROTTLING, &mut policy, SIZE) == 0
                || policy.control & EXECUTION_SPEED != 0
            {
                return None; // Respect an explicit policy in either direction.
            }
            let high = Power {
                control: policy.control | EXECUTION_SPEED,
                state: policy.state & !EXECUTION_SPEED,
                ..policy
            };
            (SetThreadInformation(thread, POWER_THROTTLING, &high, SIZE) != 0)
                .then(|| Restore(policy))
        }
    }

    pub(super) fn copy(src: &[u32], finishing: &AtomicBool) -> Vec<u32> {
        // Four chunks leave bandwidth for the ink and presentation threads.
        // For layers of 64 MiB and up, check once per STEP pixels whether a
        // tap has ended and commit is waiting for the remaining pixels.
        const LARGE: usize = 16_777_216;
        const STEP: usize = 524_288;
        const MIN_CHUNK: usize = 131_072;
        let chunk = src.len().div_ceil(4).max(MIN_CHUNK);
        let mut result = Vec::with_capacity(src.len());
        result.spare_capacity_mut()[..src.len()]
            .par_chunks_mut(chunk)
            .zip_eq(src.par_chunks(chunk))
            .for_each(|(dst, data)| {
                if src.len() < LARGE {
                    dst.write_copy_of_slice(data);
                    return;
                }
                let _restore = request_speed();
                let mut offset = 0;
                // This is just a scheduling hint. OnceLock publishes the data.
                while offset < data.len() && !finishing.load(Ordering::Relaxed) {
                    let end = (offset + STEP).min(data.len());
                    dst[offset..end].write_copy_of_slice(&data[offset..end]);
                    offset = end;
                }
                if offset < data.len() {
                    let part = (data.len() - offset).div_ceil(4).max(MIN_CHUNK);
                    dst[offset..]
                        .par_chunks_mut(part)
                        .zip_eq(data[offset..].par_chunks(part))
                        .for_each(|(out, pixels)| {
                            let _restore = request_speed();
                            out.write_copy_of_slice(pixels);
                        });
                }
            });
        // SAFETY: the paired chunks and disjoint prefix/suffix cover all
        // src.len() slots. A panicking task cannot reach set_len.
        unsafe { result.set_len(src.len()) };
        result
    }
}

pub(super) struct SharedBrush {
    pub(super) layer_id: String,
    pub(super) source: Arc<Vec<u32>>,
    pub(super) rows: Vec<Vec<u32>>,
    #[cfg(not(target_family = "wasm"))]
    pub(super) copy: Arc<BrushCopy>,
    pub(super) painted: bool,
}

impl SharedBrush {
    pub(super) fn target<'a>(
        shared: &'a mut Option<Self>,
        layer: &'a mut LiveLayer,
        preview: bool,
    ) -> BrushTarget<'a> {
        if let Some(s) = shared.as_mut().filter(|s| s.layer_id == layer.id) {
            s.painted |= !preview;
            layer.pixel_gen = alloc_pixel_gen();
            BrushTarget::Rows {
                source: &s.source,
                rows: &mut s.rows,
            }
        } else {
            BrushTarget::Direct(layer.pixels_mut_raw())
        }
    }

    pub(super) fn can_merge(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        {
            self.copy.ready.get().is_some()
        }
        #[cfg(target_family = "wasm")]
        {
            // No worker on the web. Do not detach on a preview. Bound the
            // extra rows by merging on the next permanent batch of dabs.
            self.painted
        }
    }

    pub(super) fn write_rows(rows: &[Vec<u32>], pixels: &mut [u32], width: usize) {
        for (y, row) in rows.iter().enumerate() {
            if !row.is_empty() {
                pixels[y * width..(y + 1) * width].copy_from_slice(row);
            }
        }
    }
}

pub(super) fn restore_brush_tile(target: &mut BrushTarget<'_>, width: usize, tile: &SavedTile) {
    let x = (tile.tx * UNDO_TILE_SIZE) as usize;
    let y = (tile.ty * UNDO_TILE_SIZE) as usize;
    for (row, src) in tile.pixels.chunks_exact(tile.w as usize).enumerate() {
        if let BrushTarget::Rows { rows, .. } | BrushTarget::TransparentRows(rows) = target
            && rows[y + row].is_empty()
        {
            // This row still reads directly from the pre-stroke snapshot.
            continue;
        }
        target.row(y + row, width)[x..x + src.len()].copy_from_slice(src);
    }
}

// A presentation-only fork of the active stroke recorder. Only tiles touched by
// the revisable tail copy pixels and Wash state. The main recorder stays intact.
pub(super) struct BrushPreview {
    pub(super) base: StrokeTileRecorder,
    pub(super) restore: Vec<SavedTile>,
    pub(super) regions: Damage,
    pub(super) surface: BrushSurface,
    pub(super) had_mask: bool,
    pub(super) content_bbox: Option<(u32, u32, u32, u32)>,
    pub(super) bbox_dirty: bool,
    pub(super) overflow: Option<LayerOverflowBuffer>,
    pub(super) thumb_dirty: bool,
    pub(super) pixel_gen: u64,
    pub(super) bounds: Option<(i32, i32, i32, i32)>,
}

/// Active per-stroke 64×64 tile recorder. Captures each modified tile's original pixels
/// lazily before its first write, keeping `LiveLayer::pixels`'s `Arc::strong_count` at 1
/// throughout the entire stroke so `POINTER_DOWN` / `POINTER_MOVE` never deep-copy the full layer.
pub struct StrokeTileRecorder {
    pub layer_id: String,
    pub width: u32,
    pub height: u32,
    pub tiles_x: u32,
    pub tiles: Vec<SavedTile>,
    pub(super) liquify: liquify::Patch,
    pub(super) recorded_bits: Vec<u64>,
    /// Flat lookup `[ty * tiles_x + tx] -> index in `tiles` / `wash_coverage``, or `u32::MAX`.
    pub(super) tile_indices: Vec<u32>,
    /// Lazily populated per-tile max coverage (`0..=255`) for legacy Wash mode.
    pub(super) wash_coverage: Vec<Vec<u8>>,
    /// Lazily populated 16-bit temporary stroke-layer alpha (`0..=65535`) for Wash alpha-darken mode.
    pub(super) wash_alpha16: Vec<Vec<u16>>,
    /// Running smoothed opacity ceiling across incremental dabs of this stroke.
    pub(super) wash_average_opacity: f32,
    pub before_content_bbox: Option<(u32, u32, u32, u32)>,
    pub before_content_bbox_dirty: bool,
    pub before_overflow: Option<LayerOverflowBuffer>,
    pub(super) before_source: Option<Arc<TransformSource>>,
    pub(super) capture: transform::Capture,
    pub(super) history_limit: usize,
}

impl StrokeTileRecorder {
    pub(super) fn new(
        layer_id: String,
        width: u32,
        height: u32,
        before_content_bbox: Option<(u32, u32, u32, u32)>,
        before_content_bbox_dirty: bool,
        before_overflow: Option<LayerOverflowBuffer>,
    ) -> Self {
        let tiles_x = width.div_ceil(UNDO_TILE_SIZE).max(1);
        let tiles_y = height.div_ceil(UNDO_TILE_SIZE).max(1);
        let total_tiles = (tiles_x as usize).saturating_mul(tiles_y as usize);
        let words = total_tiles.div_ceil(64).max(1);
        Self {
            layer_id,
            width,
            height,
            tiles_x,
            tiles: Vec::with_capacity(16),
            liquify: Default::default(),
            recorded_bits: vec![0u64; words],
            tile_indices: vec![u32::MAX; total_tiles],
            wash_coverage: Vec::new(),
            wash_alpha16: Vec::new(),
            wash_average_opacity: 0.0,
            before_content_bbox,
            before_content_bbox_dirty,
            before_overflow,
            before_source: None,
            capture: transform::Capture::default(),
            history_limit: 0,
        }
    }

    #[inline]
    pub(super) fn mark_if_unrecorded(&mut self, tx: u32, ty: u32) -> bool {
        let idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        let word = idx >> 6;
        let bit = 1u64 << (idx & 63);
        if word >= self.recorded_bits.len() {
            return false;
        }
        if (self.recorded_bits[word] & bit) != 0 {
            return false;
        }
        self.recorded_bits[word] |= bit;
        true
    }

    #[inline]
    pub(super) fn set_tile_slot(&mut self, tx: u32, ty: u32, slot: u32) {
        let idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        if let Some(entry) = self.tile_indices.get_mut(idx) {
            *entry = slot;
        }
    }

    pub(super) fn ensure_wash_tiles(&mut self) {
        if self.wash_coverage.len() < self.tiles.len() {
            self.wash_coverage
                .reserve(self.tiles.len() - self.wash_coverage.len());
            for tile in &self.tiles[self.wash_coverage.len()..] {
                self.wash_coverage.push(tile_pool::mask(tile.pixels.len()));
            }
        }
    }

    pub(super) fn ensure_wash_alpha16_tiles(&mut self) {
        if self.wash_alpha16.len() < self.tiles.len() {
            self.wash_alpha16
                .reserve(self.tiles.len() - self.wash_alpha16.len());
            for tile in &self.tiles[self.wash_alpha16.len()..] {
                self.wash_alpha16.push(tile_pool::alpha(tile.pixels.len()));
            }
        }
    }

    pub(super) fn clear_wash_tiles(&mut self) {
        for cov in &mut self.wash_coverage {
            cov.fill(0);
        }
        for a16 in &mut self.wash_alpha16 {
            a16.fill(0);
        }
        self.wash_average_opacity = 0.0;
    }
}

impl BrushWashTileStore for StrokeTileRecorder {
    #[inline]
    fn tile_size(&self) -> u32 {
        UNDO_TILE_SIZE
    }

    #[inline]
    fn average_opacity_mut(&mut self) -> &mut f32 {
        &mut self.wash_average_opacity
    }

    #[inline]
    fn tile_row_alpha16_mut(
        &mut self,
        tx: u32,
        ty: u32,
        ly: usize,
    ) -> Option<(&[u32], &mut [u16])> {
        let grid_idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        let slot = *self.tile_indices.get(grid_idx)?;
        if slot == u32::MAX {
            return None;
        }
        let slot_u = slot as usize;
        let tile = self.tiles.get(slot_u)?;
        let a16 = self.wash_alpha16.get_mut(slot_u)?;
        let tw = tile.w as usize;
        let row_off = ly.saturating_mul(tw);
        if row_off + tw > tile.pixels.len() || row_off + tw > a16.len() {
            return None;
        }
        Some((
            &tile.pixels[row_off..row_off + tw],
            &mut a16[row_off..row_off + tw],
        ))
    }
}

impl WashTileStore for StrokeTileRecorder {
    #[inline]
    fn tile_size(&self) -> u32 {
        UNDO_TILE_SIZE
    }

    #[inline]
    fn tile_row_mut(&mut self, tx: u32, ty: u32, ly: usize) -> Option<(&[u32], &mut [u8])> {
        let grid_idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        let slot = *self.tile_indices.get(grid_idx)?;
        if slot == u32::MAX {
            return None;
        }
        let slot_u = slot as usize;
        let tile = self.tiles.get(slot_u)?;
        let cov = self.wash_coverage.get_mut(slot_u)?;
        let tw = tile.w as usize;
        let row_off = ly.saturating_mul(tw);
        if row_off + tw > tile.pixels.len() || row_off + tw > cov.len() {
            return None;
        }
        Some((
            &tile.pixels[row_off..row_off + tw],
            &mut cov[row_off..row_off + tw],
        ))
    }
}

impl LiveDocument {
    pub(super) fn shared_brush_source(&self) -> Option<Arc<Vec<u32>>> {
        let layer = self.selected_layer()?;
        let pixels = layer.pixels.existing_flat()?;
        if Arc::strong_count(pixels) <= 1
            || pixels.len() < 1024 * 1024
            || pixels.len() != self.width as usize * self.height as usize
            || !layer.visible
            || layer.locked
            || layer.scene_3d.is_some()
            || layer.text.is_some()
            || self.layer_adjust_preview.is_some()
            || self.active_text_preview.is_some()
        {
            return None;
        }
        Some(Arc::clone(pixels))
    }

    #[cfg(not(target_family = "wasm"))]
    pub(super) fn brush_copy(&mut self, pixels: &Arc<Vec<u32>>) -> Arc<BrushCopy> {
        // Cancellations, hovers and a new stroke can share an in-flight copy.
        // Keep a weak reference on the document so it cannot retain a spare.
        let source = Arc::downgrade(pixels);
        let copy = self
            .pending_copy
            .upgrade()
            .filter(|c| c.source.ptr_eq(&source))
            .unwrap_or_else(|| {
                Arc::new(BrushCopy {
                    source,
                    scheduled: std::sync::atomic::AtomicBool::new(false),
                    #[cfg(target_os = "windows")]
                    finishing: std::sync::atomic::AtomicBool::new(false),
                    ready: std::sync::OnceLock::new(),
                })
            });
        self.pending_copy = Arc::downgrade(&copy);
        copy
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn hover_brush_copy(&mut self) -> Option<Arc<BrushCopy>> {
        // A very large shared layer can take longer to detach than a quick
        // tap lasts. Never speculate on small, unique or mobile canvases.
        let size = self.width as u64 * self.height as u64;
        if !cfg!(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "linux"
        )) || !(16_777_216..=33_554_432).contains(&size)
            || self.active_stroke.is_some()
        {
            return None;
        }
        let pixels = self.shared_brush_source()?;
        let copy = self.brush_copy(&pixels);
        copy.start();
        Some(copy)
    }

    pub(crate) fn prepare_shared_brush(&mut self, layer_id: &str) {
        if self.selected_layer_id != layer_id {
            return;
        }
        let Some(source) = self.shared_brush_source() else {
            return;
        };
        self.shared_brush = Some(SharedBrush {
            layer_id: layer_id.to_owned(),
            rows: vec![Vec::new(); self.height as usize],
            #[cfg(not(target_family = "wasm"))]
            copy: self.brush_copy(&source),
            source,
            painted: false,
        });
    }

    // Finish the first frame before workers compete with the brush for
    // memory bandwidth. No timer or additional input packet is required.
    pub(crate) fn start_shared_copy(&self) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(shared) = &self.shared_brush {
            shared.copy.start();
        }
    }

    pub(super) fn update_brush_target(&mut self, layer_id: &str) {
        if let Some(shared) = &self.shared_brush
            && (shared.layer_id != layer_id
                || (self.brush_preview.is_none() && shared.painted && shared.can_merge()))
        {
            self.finish_shared_brush();
        }
    }

    // A normal move never waits. Commit and non-brush operations must see a
    // complete, immutable layer, including all dabs already painted.
    pub(super) fn finish_shared_brush(&mut self) {
        let Some(shared) = self.shared_brush.take() else {
            return;
        };
        if !shared.painted {
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.pending_copy = std::sync::Weak::new();
        }
        let Some(layer) = self.layers.iter_mut().find(|l| l.id == shared.layer_id) else {
            return;
        };
        if !Arc::ptr_eq(&layer.pixels, &shared.source) {
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            // Only a consumer that needs the entire layer can increase the
            // copy's parallelism. Moving the pen never waits on this hint.
            #[cfg(target_os = "windows")]
            if shared.copy.ready.get().is_none() {
                shared.copy.finishing.store(true, Ordering::Relaxed);
            }
            // Never occupy the last pool thread waiting on a queued copy.
            if !shared.copy.scheduled.load(Ordering::Relaxed) {
                // Offline action replay can complete before a display pull.
                shared.copy.prepare();
            }
            let mut pixels =
                if rayon::current_thread_index().is_some() && shared.copy.ready.get().is_none() {
                    shared.source.to_vec()
                } else {
                    std::mem::take(&mut *shared.copy.ready.wait().lock().unwrap())
                };
            SharedBrush::write_rows(&shared.rows, &mut pixels, self.width as usize);
            layer.pixels = Arc::new(pixels).into();
        }
        #[cfg(target_family = "wasm")]
        {
            // The snapshot might already be gone. Reuse the backing store
            // whenever this document is now its only owner.
            drop(shared.source);
            let pixels = Arc::make_mut(&mut layer.pixels);
            SharedBrush::write_rows(&shared.rows, pixels, self.width as usize);
        }
    }

    /// Begin incremental 64×64 tile-delta undo recording for a localized pixel stroke on `layer_id`.
    /// Does NOT clone `layer.pixels`, keeping `Arc::strong_count == 1` across consecutive strokes.
    pub fn begin_tile_undo(&mut self, layer_id: &str, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let layer = &self.layers[idx];
        let mut rec = StrokeTileRecorder::new(
            layer.id.clone(),
            self.width,
            self.height,
            layer.content_bbox,
            layer.content_bbox_dirty,
            layer.overflow.clone(),
        );
        rec.before_source = layer.transform_source.clone();
        rec.history_limit = history_limit;
        self.tile_undo_recorder = Some(rec);
        true
    }

    /// Lazily snapshot any unrecorded 64×64 tiles overlapping `[x0, x1) × [y0, y1)` BEFORE pixel writes.
    pub fn record_tile_undo_rect(&mut self, layer_id: &str, x0: i32, y0: i32, x1: i32, y1: i32) {
        let Some(rec) = self.tile_undo_recorder.as_mut() else {
            return;
        };
        if rec.layer_id != layer_id || rec.width != self.width || rec.height != self.height {
            return;
        }
        let w = self.width as i32;
        let h = self.height as i32;
        if w <= 0 || h <= 0 {
            return;
        }
        let cx0 = x0.clamp(0, w);
        let cy0 = y0.clamp(0, h);
        let cx1 = x1.clamp(0, w);
        let cy1 = y1.clamp(0, h);
        if cx0 >= cx1 || cy0 >= cy1 {
            return;
        }
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        let layer_pixels = self
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .map(|l| l.pixels.as_slice());
        let rows = if let Some(selection) = self.selection_brush.as_ref() {
            Some(&selection.rows)
        } else {
            if layer_pixels.is_none_or(|pixels| pixels.len() < canvas_w.saturating_mul(canvas_h)) {
                return;
            }
            self.shared_brush
                .as_ref()
                .filter(|s| s.layer_id == layer_id)
                .map(|s| &s.rows)
        };
        let tx0 = (cx0 as u32) / UNDO_TILE_SIZE;
        let tx1 = ((cx1 as u32) - 1) / UNDO_TILE_SIZE;
        let ty0 = (cy0 as u32) / UNDO_TILE_SIZE;
        let ty1 = ((cy1 as u32) - 1) / UNDO_TILE_SIZE;

        for ty in ty0..=ty1 {
            let py0 = ty * UNDO_TILE_SIZE;
            let th = (self.height - py0).min(UNDO_TILE_SIZE);
            for tx in tx0..=tx1 {
                if !rec.mark_if_unrecorded(tx, ty) {
                    continue;
                }
                let px0 = tx * UNDO_TILE_SIZE;
                let tw = (self.width - px0).min(UNDO_TILE_SIZE);
                let tw_u = tw as usize;
                let th_u = th as usize;
                let mut tile_px = tile_pool::pixels(tw_u * th_u);
                for row in 0..th_u {
                    let y = py0 as usize + row;
                    let src = match rows {
                        Some(rows) if !rows[y].is_empty() => rows[y].as_slice(),
                        _ => match layer_pixels {
                            Some(pixels) => &pixels[y * canvas_w..(y + 1) * canvas_w],
                            None => continue, // untouched selection stroke row is transparent
                        },
                    };
                    let dst_start = row * tw_u;
                    tile_px[dst_start..dst_start + tw_u]
                        .copy_from_slice(&src[px0 as usize..px0 as usize + tw_u]);
                }
                let slot = rec.tiles.len() as u32;
                rec.set_tile_slot(tx, ty, slot);
                let current = SavedTile {
                    tx,
                    ty,
                    w: tw,
                    h: th,
                    pixels: tile_px,
                };
                if let Some(preview) = self.brush_preview.as_mut() {
                    let base = &preview.base;
                    let index = base.tile_indices[(ty * base.tiles_x + tx) as usize] as usize;
                    // Wash uses the pre-stroke color plus accumulated coverage.
                    // Seed both from the stable stroke wherever the two overlap.
                    let original = base.tiles.get(index).unwrap_or(&current).preview_copy();
                    if !base.wash_coverage.is_empty() {
                        let mut saved = tile_pool::mask(current.pixels.len());
                        if let Some(previous) = base.wash_coverage.get(index) {
                            saved.copy_from_slice(previous);
                        }
                        rec.wash_coverage.push(saved);
                    }
                    if !base.wash_alpha16.is_empty() {
                        let mut saved = tile_pool::alpha(current.pixels.len());
                        if let Some(previous) = base.wash_alpha16.get(index) {
                            saved.copy_from_slice(previous);
                        }
                        rec.wash_alpha16.push(saved);
                    }
                    preview.restore.push(current);
                    rec.tiles.push(original);
                } else {
                    rec.tiles.push(current);
                }
            }
        }
    }

    pub(crate) fn in_brush_preview(&self) -> bool {
        self.brush_preview.is_some()
    }

    pub(crate) fn begin_brush_preview(&mut self, layer_id: &str, hollow: bool) -> bool {
        let Some(surface) = self.brush_surface(layer_id) else {
            return false;
        };
        let Some(base) = self.tile_undo_recorder.take() else {
            return false;
        };
        if base.layer_id != layer_id || (base.width, base.height) != (self.width, self.height) {
            self.tile_undo_recorder = Some(base);
            return false;
        }
        let layer = surface.layer(&self.layers);
        let mut temp = StrokeTileRecorder::new(
            layer_id.to_owned(),
            self.width,
            self.height,
            base.before_content_bbox,
            base.before_content_bbox_dirty,
            base.before_overflow.clone(),
        );
        temp.wash_average_opacity = base.wash_average_opacity;
        // The hollow brush restores the complete pre-stroke footprint before
        // its outer/inner passes. Prime that footprint in the fork as well.
        let hollow_tiles: Vec<_> = if hollow {
            base.tiles.iter().map(|t| (t.tx, t.ty)).collect()
        } else {
            Vec::new()
        };
        self.tile_undo_recorder = Some(temp);
        self.brush_preview = Some(BrushPreview {
            base,
            restore: Vec::new(),
            regions: Damage::default(),
            surface,
            had_mask: self.selection_mask.is_some(),
            content_bbox: layer.and_then(|l| l.content_bbox),
            bbox_dirty: layer.is_some_and(|l| l.content_bbox_dirty),
            overflow: layer.and_then(|l| l.overflow.clone()),
            thumb_dirty: layer.is_some_and(|l| l.thumb_dirty),
            pixel_gen: layer.map_or(0, |l| l.pixel_gen),
            bounds: None,
        });
        for (tx, ty) in hollow_tiles {
            let x = (tx * UNDO_TILE_SIZE) as i32;
            let y = (ty * UNDO_TILE_SIZE) as i32;
            self.record_tile_undo_rect(layer_id, x, y, x + 1, y + 1);
        }
        true
    }

    pub(crate) fn end_brush_preview(&mut self) {
        // The next composite/present must also erase the OLD tail, including
        // on a reversal, cancel or release where the new dirty area is smaller.
        let preview = self.brush_preview.as_ref().unwrap();
        let surface = preview.surface;
        if !preview.restore.is_empty() {
            let mut target = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                true,
            );
            for tile in &preview.restore {
                restore_brush_tile(&mut target, self.width as usize, tile);
            }
        }
        if let Some(rect) = preview.bounds {
            match surface {
                BrushSurface::Selection => self.sync_selection_brush(rect),
                BrushSurface::Layer(_) => {
                    let regions = preview.regions;
                    for &(x, y, x1, y1) in regions.rects() {
                        self.mark_dirty_rect(x as i32, y as i32, x1 as i32, y1 as i32);
                    }
                }
            }
        }
        let preview = self.brush_preview.take().unwrap();
        if let Some(rec) = self.tile_undo_recorder.as_mut()
            && !rec.liquify.is_empty()
            && let Some(field) = self.liquify.as_mut()
        {
            field.rollback(&mut rec.liquify, preview.pixel_gen);
        }
        if let Some(rec) = &mut self.tile_undo_recorder {
            tile_pool::recycle(&mut rec.wash_coverage, &mut rec.wash_alpha16);
        }
        self.tile_undo_recorder = Some(preview.base);
        let BrushSurface::Layer(idx) = surface else {
            if !preview.had_mask {
                self.selection_mask = None;
            }
            return;
        };
        let layer = &mut self.layers[idx];
        layer.content_bbox = preview.content_bbox;
        layer.content_bbox_dirty = preview.bbox_dirty;
        layer.overflow = preview.overflow;
        layer.thumb_dirty = preview.thumb_dirty;
        layer.pixel_gen = preview.pixel_gen;
        layer.transform_source = self
            .tile_undo_recorder
            .as_ref()
            .and_then(|rec| rec.before_source.clone());
        if layer.id != self.selected_layer_id {
            self.invalidate_tier_cache();
        }
    }

    /// 在 `begin_brush_preview` 临时预览缓冲上绘制「擦除交叉线条」实时轨迹提示（半透明珊瑚红），
    /// 合成后由 `end_brush_preview` 无损还原。
    pub(crate) fn paint_intersect_eraser_preview(
        &mut self,
        layer_id: &str,
        stroke: &[misa_rin_engine::api::intersect_eraser::IntersectErasePoint],
    ) {
        if stroke.is_empty() || self.brush_preview.is_none() {
            return;
        }
        let Some(surface) = self.brush_surface(layer_id) else {
            return;
        };
        let w = self.width as i32;
        let h = self.height as i32;
        if w <= 0 || h <= 0 {
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for pt in stroke {
            let r = pt.radius.max(1.0) + 1.5;
            min_x = min_x.min(pt.x - r);
            min_y = min_y.min(pt.y - r);
            max_x = max_x.max(pt.x + r);
            max_y = max_y.max(pt.y + r);
        }
        let x0 = (min_x.floor() as i32).clamp(0, w);
        let y0 = (min_y.floor() as i32).clamp(0, h);
        let x1 = (max_x.ceil() as i32).clamp(0, w);
        let y1 = (max_y.ceil() as i32).clamp(0, h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        // 先记录待写区域瓦片，确保 `end_brush_preview` 100% 精确还原
        self.record_tile_undo_rect(layer_id, x0, y0, x1, y1);
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        {
            let mut target = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                true,
            );
            if !target.fits(canvas_w.saturating_mul(canvas_h), self.height) {
                return;
            }
            // 半透明珊瑚红提示色 (R=244, G=63, B=94, base alpha = 0.42)
            const SRC_R: f32 = 244.0;
            const SRC_G: f32 = 63.0;
            const SRC_B: f32 = 94.0;
            const MAX_A: f32 = 0.42;

            for y in (y0 as usize)..(y1 as usize) {
                let py = y as f32 + 0.5;
                let row = target.row(y, canvas_w);
                for x in (x0 as usize)..(x1 as usize) {
                    let px = x as f32 + 0.5;
                    let mut min_sd = f32::INFINITY;
                    if stroke.len() == 1 {
                        let p = stroke[0];
                        min_sd = (px - p.x).hypot(py - p.y) - p.radius.max(1.0);
                    } else {
                        for win in stroke.windows(2) {
                            let a = win[0];
                            let b = win[1];
                            let abx = b.x - a.x;
                            let aby = b.y - a.y;
                            let len2 = abx * abx + aby * aby;
                            let t = if len2 > 1e-6 {
                                (((px - a.x) * abx + (py - a.y) * aby) / len2).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let cx = a.x + abx * t;
                            let cy = a.y + aby * t;
                            let r = (a.radius + (b.radius - a.radius) * t).max(1.0);
                            let sd = (px - cx).hypot(py - cy) - r;
                            if sd < min_sd {
                                min_sd = sd;
                            }
                        }
                    }
                    if min_sd >= 1.0 {
                        continue;
                    }
                    let edge_cov = ((1.0 - min_sd) * 0.5).clamp(0.0, 1.0);
                    let sa = MAX_A * edge_cov;
                    if sa <= 1e-4 {
                        continue;
                    }
                    let dst = row[x];
                    let da = ((dst >> 24) as f32) / 255.0;
                    let dr = ((dst >> 16) & 0xFF) as f32;
                    let dg = ((dst >> 8) & 0xFF) as f32;
                    let db = (dst & 0xFF) as f32;
                    let out_a = sa + da * (1.0 - sa);
                    if out_a <= 1e-5 {
                        continue;
                    }
                    let inv_out = 1.0 / out_a;
                    let or = ((SRC_R * sa + dr * da * (1.0 - sa)) * inv_out)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    let og = ((SRC_G * sa + dg * da * (1.0 - sa)) * inv_out)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    let ob = ((SRC_B * sa + db * da * (1.0 - sa)) * inv_out)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    let oa = (out_a * 255.0).round().clamp(0.0, 255.0) as u32;
                    row[x] = (oa << 24) | (or << 16) | (og << 8) | ob;
                }
            }
        }
        self.mark_layer_changed_rect(layer_id, x0, y0, x1, y1, false);
    }

    /// 松手后执行「擦除交叉线条」：只读规划待改像素 -> 精准备份 64×64 瓦片 -> 原子写回图层。
    pub(crate) fn apply_intersect_eraser_stroke(
        &mut self,
        layer_id: &str,
        stroke: &[misa_rin_engine::api::intersect_eraser::IntersectErasePoint],
    ) -> misa_rin_engine::api::intersect_eraser::IntersectEraseResult {
        if self.brush_preview.is_some() {
            self.end_brush_preview();
        }
        self.finish_shared_brush();
        let Some(idx) = self.layer_index(layer_id) else {
            return misa_rin_engine::api::intersect_eraser::IntersectEraseResult::default();
        };
        let alpha_lock = self.layers[idx].alpha_lock;
        if alpha_lock || stroke.is_empty() {
            return misa_rin_engine::api::intersect_eraser::IntersectEraseResult::default();
        }
        let sel_mask = self.selection_mask.as_deref().map(Vec::as_slice);
        let plan = misa_rin_engine::api::intersect_eraser::plan_intersecting_lines_erase(
            self.layers[idx].pixels.as_slice(),
            self.width,
            self.height,
            stroke,
            sel_mask,
            alpha_lock,
        );
        let Some((x0, y0, x1, y1)) = plan.result.dirty_rect else {
            return plan.result;
        };
        if plan.changes.is_empty() {
            return plan.result;
        }
        // 在写入前对紧凑脏矩形惰性快照 64×64 Undo 瓦片
        self.record_tile_undo_rect(layer_id, x0 as i32, y0 as i32, x1 as i32, y1 as i32);
        {
            let dst = self.layers[idx].pixels_mut_raw();
            for (pidx, new_px) in plan.changes {
                if pidx < dst.len() {
                    dst[pidx] = new_px;
                }
            }
        }
        self.mark_layer_changed_rect(layer_id, x0 as i32, y0 as i32, x1 as i32, y1 as i32, true);
        plan.result
    }

    /// Restore the active stroke's backed-up tiles in-place WITHOUT closing `tile_undo_recorder`.
    /// Returns the union pixel bounding box `(x0, y0, x1, y1)` covering every restored 64×64 tile
    /// so callers can merge it into dirty-rect invalidation (preventing stale vertical tile-edge
    /// artifacts in composite/present caches).
    pub fn restore_tile_undo_in_place(&mut self) -> Option<(i32, i32, i32, i32)> {
        let Some(rec) = self.tile_undo_recorder.as_ref() else {
            return None;
        };
        if rec.width != self.width || rec.height != self.height {
            return None;
        }
        let surface = self.brush_surface(&rec.layer_id)?;
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        let mut ux0 = self.width;
        let mut uy0 = self.height;
        let mut ux1 = 0u32;
        let mut uy1 = 0u32;
        {
            let mut target = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            if !target.fits(canvas_w.saturating_mul(canvas_h), self.height) {
                return None;
            }
            for tile in &rec.tiles {
                let px0 = tile.tx * UNDO_TILE_SIZE;
                let py0 = tile.ty * UNDO_TILE_SIZE;
                ux0 = ux0.min(px0);
                uy0 = uy0.min(py0);
                ux1 = ux1.max(px0 + tile.w);
                uy1 = uy1.max(py0 + tile.h);
                restore_brush_tile(&mut target, canvas_w, tile);
            }
        }
        if let BrushSurface::Layer(idx) = surface {
            self.layers[idx].content_bbox = rec.before_content_bbox;
            self.layers[idx].content_bbox_dirty = rec.before_content_bbox_dirty;
            self.layers[idx].overflow = rec.before_overflow.clone();
            self.layers[idx].thumb_dirty = true;
        }
        if let Some(rec_mut) = self.tile_undo_recorder.as_mut() {
            rec_mut.clear_wash_tiles();
            rec_mut.capture = transform::Capture::default();
        }
        if ux0 < ux1 && uy0 < uy1 {
            Some((ux0 as i32, uy0 as i32, ux1 as i32, uy1 as i32))
        } else {
            Some((0, 0, 0, 0))
        }
    }

    /// Commit the active `StrokeTileRecorder` onto `undo_stack` as `HistoryEntry::PixelTiles`.
    pub fn commit_tile_undo(&mut self, history_limit: usize) -> bool {
        self.finish_reduced_preview();
        if self.painting_selection() {
            return self.finish_selection_brush(Some(history_limit));
        }
        self.finish_shared_brush();
        let Some(mut rec) = self.tile_undo_recorder.take() else {
            return false;
        };
        if rec.tiles.is_empty() {
            return false;
        }
        if let Some(idx) = self.layer_index(&rec.layer_id) {
            let capture = std::mem::take(&mut rec.capture);
            transform::finish_edit(
                &mut self.layers[idx],
                &rec,
                capture,
                self.selection_mask.as_deref().map(Vec::as_slice),
            );
        }
        tile_pool::recycle(&mut rec.wash_coverage, &mut rec.wash_alpha16);
        let delta = PixelTileDelta {
            layer_id: rec.layer_id,
            width: rec.width,
            height: rec.height,
            tiles: rec.tiles,
            content_bbox: rec.before_content_bbox,
            content_bbox_dirty: rec.before_content_bbox_dirty,
            overflow: rec.before_overflow,
            transform_source: rec.before_source,
            revision: self.history_revision,
        };
        let before = self.history_revision;
        self.push_history_entry(HistoryEntry::PixelTiles(delta), history_limit);
        if !rec.liquify.is_empty()
            && let Some(field) = self.liquify.as_mut()
        {
            field.remember(before, self.history_revision, rec.liquify, history_limit);
        }
        true
    }

    /// Cancel the active `StrokeTileRecorder`, restoring every modified tile in-place without
    /// pushing to `undo_stack` or `redo_stack`.
    pub fn cancel_tile_undo(&mut self) -> bool {
        self.finish_reduced_preview();
        if self.painting_selection() {
            return self.finish_selection_brush(None);
        }
        let Some(mut rec) = self.tile_undo_recorder.take() else {
            return false;
        };
        // Unmerged rows were never written to the layer. Drop them, but
        // invalidate the same footprint and restore the layer metadata.
        let pending = self.shared_brush.take().is_some();
        if rec.tiles.is_empty() || rec.width != self.width || rec.height != self.height {
            self.sync_dirty_from_revision();
            return false;
        }
        let Some(idx) = self.layers.iter().position(|l| l.id == rec.layer_id) else {
            self.sync_dirty_from_revision();
            return false;
        };
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        let mut damage = Damage::default();
        {
            let layer = &mut self.layers[idx];
            let mut dst = if pending {
                None
            } else {
                Some(layer.pixels_mut_raw())
            };
            if dst
                .as_ref()
                .is_some_and(|p| p.len() < canvas_w.saturating_mul(canvas_h))
            {
                self.sync_dirty_from_revision();
                return false;
            }
            for tile in &rec.tiles {
                let px0 = tile.tx * UNDO_TILE_SIZE;
                let py0 = tile.ty * UNDO_TILE_SIZE;
                damage.add((px0, py0, px0 + tile.w, py0 + tile.h));
                let Some(dst) = dst.as_deref_mut() else {
                    continue;
                };
                let tw = tile.w as usize;
                let th = tile.h as usize;
                for row in 0..th {
                    let dst_start = (py0 as usize + row) * canvas_w + (px0 as usize);
                    let src_start = row * tw;
                    dst[dst_start..dst_start + tw]
                        .copy_from_slice(&tile.pixels[src_start..src_start + tw]);
                }
            }
        }
        if !rec.liquify.is_empty()
            && let Some(field) = self.liquify.as_mut()
        {
            field.rollback(&mut rec.liquify, self.layers[idx].pixel_gen);
        }
        self.layers[idx].content_bbox = rec.before_content_bbox;
        self.layers[idx].content_bbox_dirty = rec.before_content_bbox_dirty;
        self.layers[idx].overflow = rec.before_overflow;
        self.layers[idx].transform_source = rec.before_source;
        self.layers[idx].thumb_dirty = true;
        if !damage.rects().is_empty() {
            self.mark_layer_regions(&rec.layer_id, &damage, false);
        }
        tile_pool::recycle(&mut rec.wash_coverage, &mut rec.wash_alpha16);
        self.sync_dirty_from_revision();
        true
    }

    /// Return the union canvas bounding rectangle `(x, y, w, h)` of all 64×64 tiles touched in the
    /// active `StrokeTileRecorder`. Used by 3D stroke proxy commit to localize UV projection baking.
    pub fn tile_undo_dirty_canvas_rect(&self) -> Option<(u32, u32, u32, u32)> {
        let rec = self.tile_undo_recorder.as_ref()?;
        if rec.tiles.is_empty() {
            return None;
        }
        let mut x0 = self.width;
        let mut y0 = self.height;
        let mut x1 = 0u32;
        let mut y1 = 0u32;
        for t in &rec.tiles {
            let px0 = t.tx * UNDO_TILE_SIZE;
            let py0 = t.ty * UNDO_TILE_SIZE;
            x0 = x0.min(px0);
            y0 = y0.min(py0);
            x1 = x1.max(px0.saturating_add(t.w).min(self.width));
            y1 = y1.max(py0.saturating_add(t.h).min(self.height));
        }
        if x0 < x1 && y0 < y1 {
            Some((x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }

    /// Discard the active `StrokeTileRecorder` WITHOUT restoring pixels and WITHOUT pushing a 2D
    /// `PixelTiles` undo entry (used when committing a 3D stroke proxy whose undo lives in
    /// `HistoryEntry::Scene3dPaintTiles`).
    pub fn discard_tile_undo(&mut self) {
        self.finish_reduced_preview();
        if self.brush_preview.is_some() {
            self.end_brush_preview();
        }
        self.finish_shared_brush();
        self.selection_brush = None;
        self.tile_undo_recorder = None;
        self.finish_liquify();
    }
}
