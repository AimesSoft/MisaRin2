use bern_gpui::gpui;
use std::collections::BTreeMap;
use std::sync::Arc;

#[path = "compositor/source.rs"]
mod source;

pub(super) use source::SourceCanvasCache;
use source::{
    MAX_MIP_LEVEL, MipSamplePlan, mip_view_for, resolve_mip_sample_plan,
};
#[cfg(test)]
use source::{MipView, mip_lod_levels};

/// Maximum pixel dimension along either axis for the CPU viewport composite
/// `RenderImage`, keeping memory bounded and pan/zoom/brush redraws fluid.
const MAX_COMPOSITE_DIM: u32 = 2048;

/// Exact parity with `canvas.gtk.rs::resolve_canvas_filter_tier`:
/// - `0`: Nearest
/// - `1`: Bilinear
/// - `2`: Mip-filtered Bilinear (smooth downscale)
pub(super) fn resolve_canvas_filter_tier(
    mode: i64,
    effective_scale: f64,
    cw: u32,
    ch: u32,
    rotation_deg: f64,
) -> u8 {
    if mode == 2 {
        return 0;
    }
    let rot_rem = ((rotation_deg % 90.0) + 90.0) % 90.0;
    let is_orthogonal = rot_rem < 0.05 || rot_rem > 89.95;
    let is_exact_one_to_one = is_orthogonal && (effective_scale - 1.0).abs() < 0.01;
    if mode == 0 && cw.max(ch) <= 512 {
        return 0;
    }
    if effective_scale >= 2.0 {
        return 0;
    }
    if is_exact_one_to_one {
        return 0;
    }
    if effective_scale < 1.0 {
        return 2;
    }
    1
}

/// Maximum output dimension of a single cached viewport tile.
///
/// 128px tiles keep dirty active-drawing uploads four times smaller than
/// 256px tiles while still covering a 4K-viewport-sized output in ~120 sprites.
const TILE_SIZE: u32 = 128;

/// Bounded tile retention. Keeping recently exposed tiles beyond the visible
/// ring prevents back-and-forth pans from evicting and re-rasterizing the same
/// edge column on every swing, while still capping CPU+GPU cache memory.
const MAX_CACHED_TILES: usize = 256;

#[cfg(test)]
fn mark_dirty_tile_flags(
    flags: &mut [bool],
    cols: u32,
    rows: u32,
    sx0: u32,
    sy0: u32,
    sx1: u32,
    sy1: u32,
) {
    if cols == 0 || rows == 0 || sx0 >= sx1 || sy0 >= sy1 {
        return;
    }
    let col0 = (sx0 / TILE_SIZE).min(cols - 1) as usize;
    let row0 = (sy0 / TILE_SIZE).min(rows - 1) as usize;
    let col1 = (sx1.saturating_sub(1) / TILE_SIZE).min(cols - 1) as usize;
    let row1 = (sy1.saturating_sub(1) / TILE_SIZE).min(rows - 1) as usize;
    for row in row0..=row1 {
        for col in col0..=col1 {
            if let Some(flag) = flags.get_mut(row * cols as usize + col) {
                *flag = true;
            }
        }
    }
}

/// Pixel dimensions of the CPU viewport composite for a logical paint area.
/// High-DPI or large viewports are uniformly capped to `MAX_COMPOSITE_DIM`, so
/// the effective output scale can be lower than the window scale factor.
pub(super) fn composite_output_dimensions(
    paint_w: f64,
    paint_h: f64,
    scale_factor: f64,
) -> (u32, u32) {
    let raw_w = (paint_w * scale_factor).round().max(1.0);
    let raw_h = (paint_h * scale_factor).round().max(1.0);
    let cap_scale = if raw_w.max(raw_h) > MAX_COMPOSITE_DIM as f64 {
        MAX_COMPOSITE_DIM as f64 / raw_w.max(raw_h)
    } else {
        1.0
    };
    let out_w = (raw_w * cap_scale)
        .round()
        .clamp(1.0, MAX_COMPOSITE_DIM as f64) as u32;
    let out_h = (raw_h * cap_scale)
        .round()
        .clamp(1.0, MAX_COMPOSITE_DIM as f64) as u32;
    (out_w, out_h)
}

/// Map an output-pixel rectangle from the cached composite back into logical
/// paint-area coordinates using the effective per-axis output scale.
/// Width/height are derived from adjacent `f32` boundaries so neighboring tiles
/// share an exact seam under fractional HiDPI or `MAX_COMPOSITE_DIM` capping.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn logical_rect_for_output_rect(
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    paint_w: f64,
    paint_h: f64,
    out_w: u32,
    out_h: u32,
) -> (f32, f32, f32, f32) {
    logical_rect_for_local_output_rect(
        x as i64, y as i64, w, h, paint_w, paint_h, out_w, out_h, 0.0, 0.0,
    )
}

/// Map a signed local-output rectangle plus pan translation into screen-space
/// logical paint coordinates. Adding `pan_x` / `pan_y` in `f64` before casting
/// tile boundaries to `f32` ensures adjacent tiles share bit-identical edges
/// with zero 1-ULP hairline seams.
#[allow(clippy::too_many_arguments)]
fn logical_rect_for_local_output_rect(
    x: i64,
    y: i64,
    w: u32,
    h: u32,
    paint_w: f64,
    paint_h: f64,
    out_w: u32,
    out_h: u32,
    pan_x: f64,
    pan_y: f64,
) -> (f32, f32, f32, f32) {
    let scale_x = out_w as f64 / paint_w.max(1.0);
    let scale_y = out_h as f64 / paint_h.max(1.0);
    let x0 = (x as f64 / scale_x + pan_x) as f32;
    let y0 = (y as f64 / scale_y + pan_y) as f32;
    let x1 = ((x as f64 + w as f64) / scale_x + pan_x) as f32;
    let y1 = ((y as f64 + h as f64) / scale_y + pan_y) as f32;
    (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// Unclamped dirty rectangle in output pixels. Used for the pan-independent
/// local tile cache, where tiles can extend to negative local coordinates.
fn dirty_local_output_rect(
    p: &CompositeParams,
    out_w: u32,
    out_h: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<(i64, i64, i64, i64)> {
    if rw == 0 || rh == 0 {
        return None;
    }
    let cw = p.canvas_w.max(1) as f64;
    let ch = p.canvas_h.max(1) as f64;
    let z = p.zoom.max(0.05);
    let center_x = p.paint_w * 0.5 + p.pan_x;
    let center_y = p.paint_h * 0.5 + p.pan_y;
    let (rot_sin, rot_cos) = p.rotation_deg.to_radians().sin_cos();
    let dpr_x = out_w as f64 / p.paint_w.max(1.0);
    let dpr_y = out_h as f64 / p.paint_h.max(1.0);

    let canvas_margin = 1.5;
    let x0_c = (rx as f64 - canvas_margin).max(0.0);
    let y0_c = (ry as f64 - canvas_margin).max(0.0);
    let x1_c = (rx as f64 + rw as f64 + canvas_margin).min(cw);
    let y1_c = (ry as f64 + rh as f64 + canvas_margin).min(ch);
    let corners = [(x0_c, y0_c), (x1_c, y0_c), (x1_c, y1_c), (x0_c, y1_c)];
    let mut min_bx = f64::INFINITY;
    let mut min_by = f64::INFINITY;
    let mut max_bx = f64::NEG_INFINITY;
    let mut max_by = f64::NEG_INFINITY;
    for (px, py) in corners {
        let ox = (px - cw * 0.5) * z;
        let oy = (py - ch * 0.5) * z;
        let lx = center_x + (ox * rot_cos - oy * rot_sin);
        let ly = center_y + (ox * rot_sin + oy * rot_cos);
        let bx = lx * dpr_x;
        let by = ly * dpr_y;
        min_bx = min_bx.min(bx);
        min_by = min_by.min(by);
        max_bx = max_bx.max(bx);
        max_by = max_by.max(by);
    }
    let screen_margin = 4.0;
    let sx0 = (min_bx.floor() - screen_margin) as i64;
    let sy0 = (min_by.floor() - screen_margin) as i64;
    let sx1 = (max_bx.ceil() + screen_margin) as i64;
    let sy1 = (max_by.ceil() + screen_margin) as i64;
    if sx0 >= sx1 || sy0 >= sy1 {
        return None;
    }
    Some((sx0, sy0, sx1, sy1))
}

#[cfg(test)]
fn dirty_output_rect(
    p: &CompositeParams,
    out_w: u32,
    out_h: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<(u32, u32, u32, u32)> {
    let (sx0, sy0, sx1, sy1) = dirty_local_output_rect(p, out_w, out_h, rx, ry, rw, rh)?;
    let sx0 = sx0.clamp(0, out_w as i64) as u32;
    let sy0 = sy0.clamp(0, out_h as i64) as u32;
    let sx1 = sx1.clamp(0, out_w as i64) as u32;
    let sy1 = sy1.clamp(0, out_h as i64) as u32;
    if sx0 >= sx1 || sy0 >= sy1 {
        return None;
    }
    Some((sx0, sy0, sx1, sy1))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewportBaseKey {
    out_w: u32,
    out_h: u32,
    paint_w_bits: u64,
    paint_h_bits: u64,
    canvas_w: u32,
    canvas_h: u32,
    has_pixels: bool,
    zoom_bits: u64,
    rot_bits: u64,
    show_pixel_grid: bool,
    filter_mode: i64,
    is_dark: bool,
    backdrop_rgb: u32,
    paper_border_rgb: u32,
}

#[derive(Clone, Copy)]
pub(super) struct CompositeParams {
    pub(super) paint_w: f64,
    pub(super) paint_h: f64,
    pub(super) scale_factor: f64,
    pub(super) canvas_w: u32,
    pub(super) canvas_h: u32,
    pub(super) zoom: f64,
    pub(super) pan_x: f64,
    pub(super) pan_y: f64,
    pub(super) rotation_deg: f64,
    pub(super) show_pixel_grid: bool,
    pub(super) filter_mode: i64,
    pub(super) is_dark: bool,
    pub(super) backdrop_rgb: u32,
    pub(super) paper_border_rgb: u32,
}

pub(super) struct PaintTile {
    /// Screen-space logical bounds relative to the paintable canvas origin.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) image: Arc<gpui::RenderImage>,
}

/// GPU source-space canvas frame. All zoom/pan scaling happens in GPUI's
/// shader from cached mip-level source textures, so pure zoom frames do no CPU
/// rasterization and no texture uploads.
pub(super) struct GpuFrame {
    pub(super) image: Arc<gpui::RenderImage>,
    pub(super) nearest: bool,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) backdrop_rgb: u32,
    pub(super) paper_border_rgb: u32,
    pub(super) is_dark: bool,
}

pub(super) enum CanvasFrame {
    Cpu(Vec<PaintTile>),
    Gpu(GpuFrame),
}

#[derive(Default)]
struct GpuCanvasCache {
    width: u32,
    height: u32,
    checked: bool,
    checked_rev: u64,
    opaque: bool,
    /// Upper bound learned when the GPU atlas rejects an oversized texture;
    /// dimensions `>= rejected_max_dim` fall back directly to tiled CPU output.
    rejected_max_dim: Option<u32>,
    /// Mip levels are built and uploaded lazily, one level at a time, in a
    /// zero-heap fixed array; each slot tracks the source pixel revision it
    /// was built from so editing pixels only rebuilds the visible level.
    levels: [Option<Arc<gpui::RenderImage>>; MAX_MIP_LEVEL + 1],
    level_revs: [u64; MAX_MIP_LEVEL + 1],
}

impl GpuCanvasCache {
    fn clear_levels(&mut self, window: &mut gpui::Window) {
        for (slot, rev) in self.levels.iter_mut().zip(self.level_revs.iter_mut()) {
            if let Some(image) = slot.take() {
                let _ = window.drop_image(image);
            }
            *rev = 0;
        }
    }

    fn matches_dims(&self, source: &SourceCanvasCache) -> bool {
        self.width == source.width && self.height == source.height
    }

    fn level_is_current(&self, source: &SourceCanvasCache, level: usize) -> bool {
        level < self.levels.len()
            && self.matches_dims(source)
            && self.checked
            && self.checked_rev == source.last_pixel_rev
            && self.opaque
            && self.levels[level].is_some()
            && self.level_revs[level] == source.last_pixel_rev
    }
}

fn viewport_base_key(source: &SourceCanvasCache, p: &CompositeParams) -> ViewportBaseKey {
    let (out_w, out_h) = composite_output_dimensions(p.paint_w, p.paint_h, p.scale_factor);
    let z = p.zoom.max(0.05);
    ViewportBaseKey {
        out_w,
        out_h,
        paint_w_bits: p.paint_w.to_bits(),
        paint_h_bits: p.paint_h.to_bits(),
        canvas_w: p.canvas_w.max(1),
        canvas_h: p.canvas_h.max(1),
        has_pixels: source.has_pixels,
        zoom_bits: z.to_bits(),
        rot_bits: p.rotation_deg.to_bits(),
        show_pixel_grid: p.show_pixel_grid,
        filter_mode: p.filter_mode,
        is_dark: p.is_dark,
        backdrop_rgb: p.backdrop_rgb,
        paper_border_rgb: p.paper_border_rgb,
    }
}

/// Keep using the already-warm CPU tile cache instead of switching to the GPU
/// path only while there is still a pending dirty update for the exact same
/// view (e.g. incremental brush-stroke or live-filter tile updates). Once
/// `dirty_pending` is false (such as after pen-up), allow switching back to the
/// GPU path to lazily build the visible mip level instead of pinning idle/pan
/// frames to CPU tiles indefinitely.
fn should_prefer_cpu(cache_valid: bool, has_tiles: bool, dirty_pending: bool) -> bool {
    cache_valid && has_tiles && dirty_pending
}

fn choose_gpu_mip_level(tier: u8, effective_scale: f64, width: u32, height: u32) -> usize {
    if tier == 0 || width < 2 || height < 2 {
        return 0;
    }
    if tier == 2 && effective_scale > 0.0 && effective_scale < 1.0 {
        let lod = -effective_scale.log2();
        return (lod.round().max(0.0) as usize).min(MAX_MIP_LEVEL);
    }
    0
}

/// Visible local output tile range for a pan-independent tile cache. The
/// screen always covers `out_w x out_h` output pixels; with pan the local
/// coordinates visible on screen are shifted by `-pan * effective_dpr`.
fn visible_local_tile_range(
    p: &CompositeParams,
    out_w: u32,
    out_h: u32,
) -> Option<(i64, i64, i64, i64)> {
    if out_w == 0
        || out_h == 0
        || !p.paint_w.is_finite()
        || !p.paint_h.is_finite()
        || !p.pan_x.is_finite()
        || !p.pan_y.is_finite()
    {
        return None;
    }
    let dpr_x = out_w as f64 / p.paint_w.max(1.0);
    let dpr_y = out_h as f64 / p.paint_h.max(1.0);
    let x0 = -p.pan_x * dpr_x;
    let y0 = -p.pan_y * dpr_y;
    let x1 = x0 + out_w as f64;
    let y1 = y0 + out_h as f64;
    let max_coord = (i64::MAX / 2) as f64;
    if !x0.is_finite()
        || !y0.is_finite()
        || !x1.is_finite()
        || !y1.is_finite()
        || x0.abs() > max_coord
        || y0.abs() > max_coord
        || x1.abs() > max_coord
        || y1.abs() > max_coord
    {
        return None;
    }
    let tile = TILE_SIZE as i64;
    let col0 = (x0.floor() as i64).div_euclid(tile);
    let row0 = (y0.floor() as i64).div_euclid(tile);
    let col1 = (x1.ceil() as i64).saturating_sub(1).div_euclid(tile);
    let row1 = (y1.ceil() as i64).saturating_sub(1).div_euclid(tile);
    if col0 > col1 || row0 > row1 {
        return None;
    }
    Some((col0, row0, col1, row1))
}

fn evict_lru_entries<V>(
    tiles: &mut BTreeMap<(i64, i64), V>,
    visible_count: usize,
    generation: u64,
    last_used_of: impl Fn(&V) -> u64,
    mut on_evict: impl FnMut(V),
) {
    let max_cached = MAX_CACHED_TILES.max(visible_count.saturating_add(16));
    while tiles.len() > max_cached {
        let Some(oldest_key) = tiles
            .iter()
            .filter(|(_, tile)| last_used_of(tile) < generation)
            .min_by_key(|(_, tile)| last_used_of(tile))
            .map(|(key, _)| *key)
        else {
            break;
        };
        if let Some(tile) = tiles.remove(&oldest_key) {
            on_evict(tile);
        }
    }
}

struct CachedTile {
    col: i64,
    row: i64,
    /// Persistent locally-composited pixels for this tile in pan-independent
    /// local output coordinates so panning only translates the cached image.
    buf: Vec<u8>,
    image: Arc<gpui::RenderImage>,
    /// Monotonic frame usage stamp for bounded LRU retention.
    last_used: u64,
}

/// Tiled CPU viewport compositor producing cached opaque Straight BGRA8
/// `Arc<gpui::RenderImage>` tiles for the paintable canvas viewport.
///
/// Tiles are composited in a pan-independent local output space (always as if
/// `pan == 0`) and only translated on screen. Panning therefore never
/// re-rasterizes or re-uploads tiles: it merely draws the cached images at a
/// shifted position, lazily compositing only newly exposed local tiles.
/// Stroke updates still repaint and upload only cached tiles intersecting the
/// dirty canvas rectangle. Replaced tiles are dropped from the GPUI sprite
/// atlas via `window.drop_image`.
pub(super) struct ViewportCompositor {
    base_key: Option<ViewportBaseKey>,
    tiles: BTreeMap<(i64, i64), CachedTile>,
    generation: u64,
    gpu: GpuCanvasCache,
}

impl ViewportCompositor {
    pub(super) fn new() -> Self {
        Self {
            base_key: None,
            tiles: BTreeMap::new(),
            generation: 0,
            gpu: GpuCanvasCache::default(),
        }
    }

    fn drop_all_tiles(&mut self, window: &mut gpui::Window) {
        for (_, tile) in std::mem::take(&mut self.tiles) {
            let _ = window.drop_image(tile.image);
        }
    }

    fn drop_gpu_levels(&mut self, window: &mut gpui::Window) {
        self.gpu.clear_levels(window);
        self.gpu.checked = false;
        self.gpu.opaque = false;
    }

    /// Build a full-quality canvas frame. Opaque, unrotated, non-grid views use
    /// lazily cached source-space mip textures drawn by the GPU (zoom/pan only
    /// changes sprite bounds). Other views fall back to the tiled CPU compositor.
    pub(super) fn render_frame(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        allow_gpu: bool,
        window: &mut gpui::Window,
    ) -> CanvasFrame {
        let dirty = source.take_dirty();
        let large_enough = p.paint_w >= 1.0 && p.paint_h >= 1.0;
        let max_dim = p
            .canvas_w
            .max(p.canvas_h)
            .max(source.width.max(source.height));
        let under_rejected_limit = self
            .gpu
            .rejected_max_dim
            .is_none_or(|limit| max_dim < limit);
        let viewport_key = large_enough.then(|| viewport_base_key(source, p));
        let cpu_cache_valid = viewport_key.as_ref() == self.base_key.as_ref();
        // When warm CPU tiles already exist for the exact same view and there is
        // still a pending dirty update (e.g. pointer-up final dirty rect right
        // after a brush stroke or live filter preview at fixed zoom), update
        // only the dirty CPU tiles incrementally. Once dirty is cleared and
        // active drawing has ended (`allow_gpu == true`), switch back to GPU.
        let keep_warm_cpu_tiles =
            should_prefer_cpu(cpu_cache_valid, !self.tiles.is_empty(), dirty.is_some());
        let gpu_eligible = allow_gpu
            && !keep_warm_cpu_tiles
            && under_rejected_limit
            && large_enough
            && p.rotation_deg.abs() < 1e-6
            && !(p.show_pixel_grid && p.zoom.max(0.05) >= 4.0)
            && p.canvas_w > 0
            && p.canvas_h > 0
            && p.canvas_w <= 8192
            && p.canvas_h <= 8192
            && source.has_pixels
            && source.width > 0
            && source.height > 0
            && source.width <= 8192
            && source.height <= 8192;
        if gpu_eligible {
            let effective_scale = p.zoom.max(0.05) * p.scale_factor.max(1.0);
            let tier = resolve_canvas_filter_tier(
                p.filter_mode,
                effective_scale,
                p.canvas_w,
                p.canvas_h,
                p.rotation_deg,
            );
            let level = choose_gpu_mip_level(tier, effective_scale, source.width, source.height);
            if let Some(frame) = self.ensure_gpu_frame(source, p, tier, level, window) {
                if dirty.is_some() || !cpu_cache_valid {
                    // Source pixels or viewport changed while the CPU tile cache
                    // was bypassed; drop stale tiles so they are rebuilt cleanly
                    // if CPU compositing is needed again.
                    self.base_key = None;
                    self.drop_all_tiles(window);
                }
                return CanvasFrame::Gpu(frame);
            }
        }
        CanvasFrame::Cpu(self.ensure_tiles_with_dirty(source, p, window, dirty))
    }

    /// Record a GPU atlas allocation failure for `dim` and release cached GPU
    /// textures so subsequent frames fall back cleanly to tiled CPU output.
    pub(super) fn mark_gpu_upload_failed(&mut self, dim: u32, window: &mut gpui::Window) {
        self.drop_gpu_levels(window);
        self.gpu.rejected_max_dim = Some(match self.gpu.rejected_max_dim {
            Some(prev) => prev.min(dim),
            None => dim,
        });
    }

    fn ensure_gpu_frame(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        tier: u8,
        level: usize,
        window: &mut gpui::Window,
    ) -> Option<GpuFrame> {
        let rev = source.last_pixel_rev;
        if !self.gpu.matches_dims(source) {
            self.gpu.clear_levels(window);
            self.gpu.width = source.width;
            self.gpu.height = source.height;
            self.gpu.checked = false;
            self.gpu.opaque = false;
        }
        if !self.gpu.checked || self.gpu.checked_rev != rev {
            self.gpu.clear_levels(window);
            self.gpu.checked = true;
            self.gpu.checked_rev = rev;
            let opaque = source.bgra_premul.chunks_exact(4).all(|px| px[3] == 255);
            self.gpu.opaque = opaque;
            if !opaque {
                return None;
            }
        }
        if !self.gpu.opaque {
            return None;
        }
        if level >= self.gpu.levels.len() {
            return None;
        }
        if !self.gpu.level_is_current(source, level) {
            let built = if level == 0 {
                Some((source.width, source.height, source.bgra_premul.clone()))
            } else {
                source
                    .ensure_mip_level(level)
                    .map(|(w, h, bytes)| (w, h, bytes.to_vec()))
            };
            let Some((w, h, bytes)) = built else {
                self.gpu.opaque = false;
                self.gpu.clear_levels(window);
                return None;
            };
            let Some(image) = bern_gpui::bgra_render_image(w, h, bytes) else {
                self.mark_gpu_upload_failed(w.max(h), window);
                return None;
            };
            if let Some(old) = self.gpu.levels[level].replace(image) {
                let _ = window.drop_image(old);
            }
            self.gpu.level_revs[level] = rev;
        }
        let image = self.gpu.levels[level].as_ref()?.clone();
        let nearest = tier == 0;
        let z = p.zoom.max(0.05);
        let w = p.canvas_w as f64 * z;
        let h = p.canvas_h as f64 * z;
        let x = p.paint_w * 0.5 + p.pan_x - w * 0.5;
        let y = p.paint_h * 0.5 + p.pan_y - h * 0.5;
        Some(GpuFrame {
            image,
            nearest,
            x: x as f32,
            y: y as f32,
            w: w as f32,
            h: h as f32,
            backdrop_rgb: p.backdrop_rgb,
            paper_border_rgb: p.paper_border_rgb,
            is_dark: p.is_dark,
        })
    }

    pub(super) fn ensure_tiles(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        window: &mut gpui::Window,
    ) -> Vec<PaintTile> {
        let dirty = source.take_dirty();
        self.ensure_tiles_with_dirty(source, p, window, dirty)
    }

    fn ensure_tiles_with_dirty(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        window: &mut gpui::Window,
        dirty: Option<(Option<(u32, u32, u32, u32)>, bool)>,
    ) -> Vec<PaintTile> {
        if p.paint_w < 1.0 || p.paint_h < 1.0 {
            return Vec::new();
        }
        let (out_w, out_h) = composite_output_dimensions(p.paint_w, p.paint_h, p.scale_factor);
        let local_p = CompositeParams {
            pan_x: 0.0,
            pan_y: 0.0,
            ..*p
        };

        let base_key = viewport_base_key(source, p);

        Self::prepare_mip_levels(source, &local_p, out_w, out_h);

        if self.base_key != Some(base_key) {
            self.drop_all_tiles(window);
            self.base_key = Some(base_key);
        } else if let Some((rect, full)) = dirty {
            if full {
                self.drop_all_tiles(window);
            } else if let Some((rx, ry, rw, rh)) = rect {
                // Dirty rects are mapped in the same pan-independent local
                // output space used to rasterize the cache.
                let dirty_rect = dirty_local_output_rect(&local_p, out_w, out_h, rx, ry, rw, rh);
                if let Some((dx0, dy0, dx1, dy1)) = dirty_rect {
                    let mut upload_failed = false;
                    for tile in self.tiles.values_mut() {
                        let tx0 = tile.col * TILE_SIZE as i64;
                        let ty0 = tile.row * TILE_SIZE as i64;
                        let tx1 = tx0 + TILE_SIZE as i64;
                        let ty1 = ty0 + TILE_SIZE as i64;
                        let ix0 = dx0.max(tx0);
                        let iy0 = dy0.max(ty0);
                        let ix1 = dx1.min(tx1);
                        let iy1 = dy1.min(ty1);
                        if ix0 >= ix1 || iy0 >= iy1 {
                            continue;
                        }
                        let region = (
                            (ix0 - tx0) as u32,
                            (iy0 - ty0) as u32,
                            (ix1 - ix0) as u32,
                            (iy1 - iy0) as u32,
                        );
                        Self::render_tile_region_shared(
                            source,
                            &local_p,
                            out_w,
                            out_h,
                            tx0,
                            ty0,
                            TILE_SIZE,
                            TILE_SIZE,
                            &mut tile.buf,
                            region,
                            false,
                        );
                        let Some(image) =
                            bern_gpui::bgra_render_image(TILE_SIZE, TILE_SIZE, tile.buf.clone())
                        else {
                            upload_failed = true;
                            continue;
                        };
                        let old = std::mem::replace(&mut tile.image, image);
                        let _ = window.drop_image(old);
                    }
                    if upload_failed {
                        self.base_key = None;
                    }
                }
            }
        }

        let Some((col0, row0, col1, row1)) = visible_local_tile_range(p, out_w, out_h) else {
            return Vec::new();
        };
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;

        let mut missing = Vec::new();
        for row in row0..=row1 {
            for col in col0..=col1 {
                if !self.tiles.contains_key(&(col, row)) {
                    missing.push((col, row));
                }
            }
        }
        if !missing.is_empty() {
            let rendered = Self::render_missing_tiles(source, &local_p, out_w, out_h, &missing);
            for (col, row, buf) in rendered {
                let Some(image) = bern_gpui::bgra_render_image(TILE_SIZE, TILE_SIZE, buf.clone())
                else {
                    self.base_key = None;
                    continue;
                };
                self.tiles.insert(
                    (col, row),
                    CachedTile {
                        col,
                        row,
                        buf,
                        image,
                        last_used: generation,
                    },
                );
            }
        }

        let visible_cols = col1.saturating_sub(col0).saturating_add(1).max(0) as usize;
        let visible_rows = row1.saturating_sub(row0).saturating_add(1).max(0) as usize;
        let visible_count = visible_cols.saturating_mul(visible_rows);
        let mut out = Vec::with_capacity(visible_count);
        for row in row0..=row1 {
            for col in col0..=col1 {
                let Some(tile) = self.tiles.get_mut(&(col, row)) else {
                    continue;
                };
                tile.last_used = generation;
                let tx0 = col * TILE_SIZE as i64;
                let ty0 = row * TILE_SIZE as i64;
                let (x, y, w, h) = logical_rect_for_local_output_rect(
                    tx0, ty0, TILE_SIZE, TILE_SIZE, p.paint_w, p.paint_h, out_w, out_h, p.pan_x,
                    p.pan_y,
                );
                out.push(PaintTile {
                    x,
                    y,
                    w,
                    h,
                    image: Arc::clone(&tile.image),
                });
            }
        }

        evict_lru_entries(
            &mut self.tiles,
            visible_count,
            generation,
            |tile| tile.last_used,
            |tile| {
                let _ = window.drop_image(tile.image);
            },
        );

        out
    }

    #[allow(clippy::too_many_arguments)]
    fn render_missing_tile(
        source: &SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        col: i64,
        row: i64,
    ) -> (i64, i64, Vec<u8>) {
        let tx0 = col * TILE_SIZE as i64;
        let ty0 = row * TILE_SIZE as i64;
        let mut buf = vec![0u8; (TILE_SIZE * TILE_SIZE * 4) as usize];
        Self::render_tile_region_shared(
            source,
            p,
            out_w,
            out_h,
            tx0,
            ty0,
            TILE_SIZE,
            TILE_SIZE,
            &mut buf,
            (0, 0, TILE_SIZE, TILE_SIZE),
            true,
        );
        (col, row, buf)
    }

    fn render_missing_tiles(
        source: &SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        missing: &[(i64, i64)],
    ) -> Vec<(i64, i64, Vec<u8>)> {
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(missing.len())
            .min(16)
            .max(1);
        if workers <= 1 {
            return missing
                .iter()
                .map(|&(col, row)| Self::render_missing_tile(source, p, out_w, out_h, col, row))
                .collect();
        }

        let chunk_size = missing.len().div_ceil(workers);
        let mut slots: Vec<Option<(i64, i64, Vec<u8>)>> =
            (0..missing.len()).map(|_| None).collect();
        std::thread::scope(|scope| {
            for (tiles, slot_chunk) in missing.chunks(chunk_size).zip(slots.chunks_mut(chunk_size))
            {
                scope.spawn(move || {
                    for (&(col, row), slot) in tiles.iter().zip(slot_chunk.iter_mut()) {
                        *slot = Some(Self::render_missing_tile(source, p, out_w, out_h, col, row));
                    }
                });
            }
        });
        slots.into_iter().flatten().collect()
    }

    fn prepare_mip_levels(
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
    ) {
        if !source.has_pixels || p.paint_w < 1.0 || p.paint_h < 1.0 {
            return;
        }
        let z = p.zoom.max(0.05);
        let dpr_x = out_w as f64 / p.paint_w.max(1.0);
        let dpr_y = out_h as f64 / p.paint_h.max(1.0);
        let effective_scale = z * dpr_x.max(dpr_y);
        let tier = resolve_canvas_filter_tier(
            p.filter_mode,
            effective_scale,
            p.canvas_w.max(1),
            p.canvas_h.max(1),
            p.rotation_deg,
        );
        if tier == 2 && effective_scale > 0.0 && effective_scale < 1.0 {
            let candidate = resolve_mip_sample_plan(effective_scale);
            let needed = candidate.secondary_level.unwrap_or(candidate.primary_level);
            if needed > 0 {
                let _ = source.ensure_mip_level(needed);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tile_region(
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        tx: i64,
        ty: i64,
        tw: u32,
        th: u32,
        buf: &mut [u8],
        region: (u32, u32, u32, u32),
        fill_backdrop: bool,
    ) {
        Self::prepare_mip_levels(source, p, out_w, out_h);
        Self::render_tile_region_shared(
            source,
            p,
            out_w,
            out_h,
            tx,
            ty,
            tw,
            th,
            buf,
            region,
            fill_backdrop,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tile_region_shared(
        source: &SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        tx: i64,
        ty: i64,
        tw: u32,
        th: u32,
        buf: &mut [u8],
        region: (u32, u32, u32, u32),
        fill_backdrop: bool,
    ) {
        let tile_w_us = tw as usize;
        let tile_h_us = th as usize;

        // 1. Backdrop & border colors resolved from the active canvas chrome.
        // `backdrop_rgb` / `paper_border_rgb` are packed 0xRRGGBB.
        let backdrop_bgra: [u8; 4] = [
            (p.backdrop_rgb & 0xFF) as u8,
            ((p.backdrop_rgb >> 8) & 0xFF) as u8,
            ((p.backdrop_rgb >> 16) & 0xFF) as u8,
            255,
        ];
        let border_bgra: [u8; 4] = [
            (p.paper_border_rgb & 0xFF) as u8,
            ((p.paper_border_rgb >> 8) & 0xFF) as u8,
            ((p.paper_border_rgb >> 16) & 0xFF) as u8,
            255,
        ];

        // Fast row-based backdrop fill for new/rebuilt tiles. Partial updates
        // retain the already composited pixels outside the dirty region.
        let row_bytes = tile_w_us * 4;
        if fill_backdrop {
            for px in buf[..row_bytes].chunks_exact_mut(4) {
                px.copy_from_slice(&backdrop_bgra);
            }
            for row in 1..tile_h_us {
                let dst_start = row * row_bytes;
                let (first, rest) = buf.split_at_mut(dst_start);
                rest[..row_bytes].copy_from_slice(&first[..row_bytes]);
            }
        }

        let cw = p.canvas_w.max(1) as f64;
        let ch = p.canvas_h.max(1) as f64;
        let z = p.zoom.max(0.05);
        let inv_z = 1.0 / z;

        // Paint-local center (buffer (0,0) maps to view (RULER_SIZE, RULER_SIZE))
        let center_x = p.paint_w * 0.5 + p.pan_x;
        let center_y = p.paint_h * 0.5 + p.pan_y;
        let (rot_sin, rot_cos) = p.rotation_deg.to_radians().sin_cos();

        let dpr_x = out_w as f64 / p.paint_w.max(1.0);
        let dpr_y = out_h as f64 / p.paint_h.max(1.0);
        let inv_dpr_x = 1.0 / dpr_x;
        let inv_dpr_y = 1.0 / dpr_y;

        // Compute screen-space AABB of canvas + shadow + border in output buffer pixels
        let pad_logical = 6.0;
        let pad_c = pad_logical * inv_z;
        let corners_c = [
            (-pad_c, -pad_c),
            (cw + pad_c, -pad_c),
            (cw + pad_c, ch + pad_c + 3.0 * inv_z),
            (-pad_c, ch + pad_c + 3.0 * inv_z),
        ];
        let mut min_bx = f64::INFINITY;
        let mut min_by = f64::INFINITY;
        let mut max_bx = f64::NEG_INFINITY;
        let mut max_by = f64::NEG_INFINITY;
        for (px, py) in corners_c {
            let ox = (px - cw * 0.5) * z;
            let oy = (py - ch * 0.5) * z;
            let lx = center_x + (ox * rot_cos - oy * rot_sin);
            let ly = center_y + (ox * rot_sin + oy * rot_cos);
            let bx = lx * dpr_x;
            let by = ly * dpr_y;
            min_bx = min_bx.min(bx);
            min_by = min_by.min(by);
            max_bx = max_bx.max(bx);
            max_by = max_by.max(by);
        }
        let (rx, ry, rw, rh) = region;
        let region_x0 = tx.saturating_add(rx as i64);
        let region_y0 = ty.saturating_add(ry as i64);
        let region_x1 = region_x0
            .saturating_add(rw as i64)
            .min(tx.saturating_add(tw as i64));
        let region_y1 = region_y0
            .saturating_add(rh as i64)
            .min(ty.saturating_add(th as i64));
        let x0 = (min_bx.floor() as i64).clamp(region_x0, region_x1);
        let y0 = (min_by.floor() as i64).clamp(region_y0, region_y1);
        let x1 = (max_bx.ceil() as i64).clamp(region_x0, region_x1);
        let y1 = (max_by.ceil() as i64).clamp(region_y0, region_y1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        // Select filter tier & optional mip level for crisp downscaling
        let effective_scale = z * dpr_x.max(dpr_y);
        let tier = resolve_canvas_filter_tier(
            p.filter_mode,
            effective_scale,
            p.canvas_w.max(1),
            p.canvas_h.max(1),
            p.rotation_deg,
        );
        let mut plan = MipSamplePlan {
            primary_level: 0,
            secondary_level: None,
            hi_weight: 0,
        };
        if tier == 2 && source.has_pixels && effective_scale > 0.0 && effective_scale < 1.0 {
            let candidate = resolve_mip_sample_plan(effective_scale);
            let needed = candidate.secondary_level.unwrap_or(candidate.primary_level);
            if needed == 0 || source.mips.len() >= needed {
                plan = candidate;
            }
        }
        let primary = mip_view_for(source, plan.primary_level, cw, ch);
        let secondary = plan
            .secondary_level
            .and_then(|level| mip_view_for(source, level, cw, ch));
        let use_bilinear = tier != 0;
        let hi_weight = plan.hi_weight;
        let lo_weight = 256 - hi_weight;

        // Precompute shadow, checker, grid, and border constants
        let pad1 = 4.0 * inv_z;
        let pad2 = 1.5 * inv_z;
        let off_y = 2.5 * inv_z;
        let shadow_keep1: u32 = if p.is_dark { 199 } else { 240 }; // ~ (1 - 0.22) * 255 / (1 - 0.06) * 255
        let shadow_keep2: u32 = if p.is_dark { 168 } else { 230 }; // ~ (1 - 0.34) * 255 / (1 - 0.10) * 255

        let tile_c = (12.0 * inv_z).ceil().max(4.0);
        let inv_tile_c = 1.0 / tile_c;
        let checker_a: [u8; 3] = [245, 242, 242]; // BGRA light (0.95, 0.95, 0.96)
        let checker_b: [u8; 3] = [217, 209, 209]; // BGRA gray  (0.82, 0.82, 0.85)

        let draw_grid = p.show_pixel_grid && z >= 4.0;
        let grid_line_w = inv_z / dpr_x.min(dpr_y).max(0.01);
        let half_cw = cw * 0.5;
        let half_ch = ch * 0.5;
        let border_half = 0.5 * inv_z;

        // Incremental inverse-affine derivatives per output pixel
        let dcx_dx = (rot_cos * inv_z) * inv_dpr_x;
        let dcy_dx = (-rot_sin * inv_z) * inv_dpr_x;
        let dcx_dy = (rot_sin * inv_z) * inv_dpr_y;
        let dcy_dy = (rot_cos * inv_z) * inv_dpr_y;

        let start_lx = (x0 as f64 + 0.5) * inv_dpr_x - center_x;
        let start_ly = (y0 as f64 + 0.5) * inv_dpr_y - center_y;
        let mut row_cx = (start_lx * rot_cos + start_ly * rot_sin) * inv_z + half_cw;
        let mut row_cy = (-start_lx * rot_sin + start_ly * rot_cos) * inv_z + half_ch;
        let checker_at = |x: f64, y: f64| -> [u8; 3] {
            let cell_x = (x * inv_tile_c).floor() as i32;
            let cell_y = (y * inv_tile_c).floor() as i32;
            if ((cell_x + cell_y) & 1) == 0 {
                checker_a
            } else {
                checker_b
            }
        };

        for by in y0..y1 {
            let mut cx = row_cx;
            let mut cy = row_cy;
            let row_off = (by - ty) as usize * row_bytes;

            for bx in x0..x1 {
                let mut col = [backdrop_bgra[0], backdrop_bgra[1], backdrop_bgra[2]];

                // 2-layer paper shadow outside/behind canvas
                let in_canvas = cx >= 0.0 && cx <= cw && cy >= 0.0 && cy <= ch;
                if !in_canvas {
                    if cx >= -pad1
                        && cx <= cw + pad1
                        && cy >= -pad1 + off_y
                        && cy <= ch + pad1 + off_y
                    {
                        col[0] = ((col[0] as u32 * shadow_keep1) >> 8) as u8;
                        col[1] = ((col[1] as u32 * shadow_keep1) >> 8) as u8;
                        col[2] = ((col[2] as u32 * shadow_keep1) >> 8) as u8;
                    }
                    if cx >= -pad2
                        && cx <= cw + pad2
                        && cy >= -pad2 + off_y * 0.5
                        && cy <= ch + pad2 + off_y * 0.5
                    {
                        col[0] = ((col[0] as u32 * shadow_keep2) >> 8) as u8;
                        col[1] = ((col[1] as u32 * shadow_keep2) >> 8) as u8;
                        col[2] = ((col[2] as u32 * shadow_keep2) >> 8) as u8;
                    }
                } else {
                    if let Some(primary) = primary.as_ref() {
                        let (sb, sg, sr, sa) = if use_bilinear {
                            let (b0, g0, r0, a0) = primary.sample_bilinear(cx, cy);
                            if let Some(secondary) = secondary.as_ref() {
                                let (b1, g1, r1, a1) = secondary.sample_bilinear(cx, cy);
                                (
                                    (b0 * lo_weight + b1 * hi_weight + 128) >> 8,
                                    (g0 * lo_weight + g1 * hi_weight + 128) >> 8,
                                    (r0 * lo_weight + r1 * hi_weight + 128) >> 8,
                                    (a0 * lo_weight + a1 * hi_weight + 128) >> 8,
                                )
                            } else {
                                (b0, g0, r0, a0)
                            }
                        } else {
                            primary.sample_nearest(cx, cy)
                        };

                        // Premultiplied BGRA8 source over opaque checkerboard
                        if sa >= 255 {
                            col = [sb.min(255) as u8, sg.min(255) as u8, sr.min(255) as u8];
                        } else if sa == 0 {
                            col = checker_at(cx, cy);
                        } else {
                            let chk = checker_at(cx, cy);
                            let inv_a = 255 - sa;
                            col[0] = (((chk[0] as u32 * inv_a + 127) / 255) + sb).min(255) as u8;
                            col[1] = (((chk[1] as u32 * inv_a + 127) / 255) + sg).min(255) as u8;
                            col[2] = (((chk[2] as u32 * inv_a + 127) / 255) + sr).min(255) as u8;
                        }
                    } else {
                        col = checker_at(cx, cy);
                    }

                    // 1-physical-pixel grid when zoomed >= 4x
                    if draw_grid {
                        let fx = cx - cx.floor();
                        let fy = cy - cy.floor();
                        let on_x = cx >= 0.5 && cx <= cw - 0.5 && fx < grid_line_w;
                        let on_y = cy >= 0.5 && cy <= ch - 0.5 && fy < grid_line_w;
                        if on_x || on_y {
                            // Blend 35% of RGB(0.5, 0.5, 0.55) => BGR(140, 128, 128)
                            col[0] = ((col[0] as u32 * 166 + 140 * 89 + 127) >> 8) as u8;
                            col[1] = ((col[1] as u32 * 166 + 128 * 89 + 127) >> 8) as u8;
                            col[2] = ((col[2] as u32 * 166 + 128 * 89 + 127) >> 8) as u8;
                        }
                    }
                }

                // 1-logical-pixel canvas outer border
                let qx = (cx - half_cw).abs() - half_cw;
                let qy = (cy - half_ch).abs() - half_ch;
                let dist_edge = qx.max(qy);
                if dist_edge.abs() <= border_half && qx <= border_half && qy <= border_half {
                    col = [border_bgra[0], border_bgra[1], border_bgra[2]];
                }

                let dst = row_off + (bx - tx) as usize * 4;
                buf[dst] = col[0];
                buf[dst + 1] = col[1];
                buf[dst + 2] = col[2];
                buf[dst + 3] = 255;

                cx += dcx_dx;
                cy += dcy_dx;
            }

            row_cx += dcx_dy;
            row_cy += dcy_dy;
        }
    }
}

#[cfg(test)]
#[path = "compositor/tests.rs"]
mod tests;
