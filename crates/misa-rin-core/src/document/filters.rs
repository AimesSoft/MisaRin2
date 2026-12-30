//! Live layer filter session lifecycle, fast downsampled preview, and 12-filter pixel kernels.

use super::*;
/// The ink may already have been softened. Retain its exact original
/// footprint while both buffers are still available through undo history.
/// Weak links neither pin the buffers nor match a later edit (copy-on-write).
pub(super) struct SoftenedLayer {
    pub(super) output: Weak<Vec<u32>>,
    pub(super) input: Weak<Vec<u32>>,
}

/// Active filter live-preview backup.
#[derive(Clone)]
pub struct LiveFilterBackup {
    pub layer_id: String,
    /// The contour belongs to this session, including its immutable upper layers.
    pub(crate) edges: Option<Arc<EdgeSofteningPreview>>,
    pub original_pixels: Arc<Vec<u32>>,
    pub original_overflow: Option<LayerOverflowBuffer>,
    pub original_source: Option<Arc<TransformSource>>,
    pub original_text: Option<RinTextData>,
    pub original_text_box_size: Option<(f32, f32)>,
    /// Cached tight non-transparent bounding box `(x0, y0, x1, y1)` of `original_pixels`.
    pub original_content_bbox: Option<(u32, u32, u32, u32)>,
    pub session: FilterSessionState,
    /// Generation id of the latest filter preview pixels currently written into the layer.
    pub applied_generation: u64,
    /// True only when the layer currently holds the 100% full-resolution exact result for `applied_generation`.
    pub preview_is_full_res: bool,
}

impl LiveDocument {
    /// Initialize a live-filter session and lossless backup WITHOUT running the filter synchronously.
    /// Callers driving an async preview worker (`CoreState::begin_filter_async`) schedule the first
    /// preview frame immediately off-thread; synchronous callers can use `begin_filter`.
    pub fn begin_filter_session(&mut self, kind: FilterKind) -> Result<FilterSessionState, String> {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        let w = self.width;
        let h = self.height;
        let sel_idx = self
            .selected_layer_index()
            .ok_or_else(|| "当前没有选中的图层".to_string())?;
        if self.layers[sel_idx].locked {
            return Err("当前图层已锁定，无法应用滤镜".to_string());
        }
        let original_content_bbox = self.layers[sel_idx].ensure_content_bbox(w, h);
        let layer = &self.layers[sel_idx];
        let orig = Arc::clone(&layer.pixels);
        let orig_overflow = layer.overflow.clone();
        let orig_text = layer.text.clone();
        let orig_text_box_size = layer.text_box_size;
        let layer_id = layer.id.clone();

        let current_colors = if kind == FilterKind::ColorRange {
            let pixel_count = (w as u64).saturating_mul(h as u64);
            if pixel_count <= 640 * 640 {
                let orig_rgba = argb_to_rgba(&orig);
                count_layer_colors(Some(&orig_rgba), None).max(1) as i64
            } else {
                // Fast bounded sample for instant dialog-free open on large canvases;
                // the background full-res pass updates the exact color count automatically.
                let longest = w.max(h).max(1);
                let scale = 512.0 / (longest as f64);
                let dw = ((w as f64 * scale).round() as u32).max(16).min(w);
                let dh = ((h as f64 * scale).round() as u32).max(16).min(h);
                let sampled = resample_argb_bilinear(&orig, w, h, dw, dh);
                let sampled_rgba = argb_to_rgba(&sampled);
                count_layer_colors(Some(&sampled_rgba), None).max(1) as i64
            }
        } else {
            1
        };

        let mut session = FilterSessionState {
            active: true,
            kind,
            edge_softening_level: 1,
            line_narrow_px: DEFAULT_MORPHOLOGY_RADIUS_PX,
            fill_expand_px: DEFAULT_MORPHOLOGY_RADIUS_PX,
            gaussian_blur_radius: 4.0,
            leak_removal_px: 2,
            hue: 0.0,
            saturation: 0.0,
            lightness: 0.0,
            brightness: 0.0,
            contrast: 0.0,
            bw_black: 0.0,
            bw_white: 100.0,
            bw_midtone: 0.0,
            binarize_threshold: 128,
            color_range_current_colors: current_colors,
            color_range_target_colors: current_colors.clamp(1, 256),
            is_preview_pending: false,
        };
        let is_identity = filter_is_identity(&session);
        session.is_preview_pending = !is_identity;

        // Only unmasked, normal layers can occlude the colour below independently
        // of that colour. Capture references here, build the mask on first render.
        let edges = (session.kind == FilterKind::EdgeSoftening).then(|| {
            let overlays = self.layers[sel_idx + 1..]
                .iter()
                .filter(|l| {
                    l.visible
                        && l.opacity >= 1.0
                        && !l.clipping_mask
                        && l.blend_mode == BlendMode::Normal
                })
                .map(|l| self.ink_source(&l.pixels))
                .collect();
            Arc::new(EdgeSofteningPreview::new(Arc::clone(&orig), w, h).with_overlays(overlays))
        });
        self.filter_backup = Some(LiveFilterBackup {
            layer_id,
            edges,
            original_pixels: orig,
            original_source: self.layers[sel_idx].transform_source.clone(),
            original_overflow: orig_overflow,
            original_text: orig_text,
            original_text_box_size: orig_text_box_size,
            original_content_bbox,
            session: session.clone(),
            applied_generation: 0,
            preview_is_full_res: is_identity,
        });
        Ok(session)
    }

    pub fn begin_filter(&mut self, kind: FilterKind) -> Result<FilterSessionState, String> {
        let session = self.begin_filter_session(kind)?;
        if !filter_is_identity(&session) {
            return self.preview_filter(&session);
        }
        Ok(session)
    }

    pub fn preview_filter(
        &mut self,
        session: &FilterSessionState,
    ) -> Result<FilterSessionState, String> {
        let Some(backup) = self.filter_backup.as_ref() else {
            return Err("未处于滤镜预览状态".to_string());
        };
        let layer_id = backup.layer_id.clone();
        let (merged, updated_color_count) = compute_layer_filter_preview(
            &backup.original_pixels,
            self.width,
            self.height,
            session,
            backup.original_content_bbox,
            self.selection_mask.as_deref().map(Vec::as_slice),
            backup.edges.as_deref(),
        );

        let mut next_session = session.clone();
        next_session.active = true;
        next_session.is_preview_pending = false;
        if let Some(updated_colors) = updated_color_count {
            next_session.color_range_current_colors = updated_colors;
        }

        if let Some(idx) = self.layer_index(&layer_id) {
            self.layers[idx].set_pixels_owned(merged);
            self.layers[idx].overflow = None;
            self.layers[idx].thumb_dirty = true;
        }
        if let Some(b) = self.filter_backup.as_mut() {
            b.session = next_session.clone();
            b.preview_is_full_res = true;
        }
        if self.selected_layer_id == layer_id {
            self.mark_active_layer_changed(false);
        } else {
            self.mark_changed(false);
        }
        Ok(next_session)
    }

    /// Write a background-computed filter preview frame into the target layer after validating
    /// that the live filter session is still active on the same layer.
    pub fn apply_async_filter_preview(
        &mut self,
        layer_id: &str,
        pixels: Vec<u32>,
        color_range_current: Option<i64>,
        generation: u64,
        is_full_res: bool,
    ) -> bool {
        let Some(backup) = self.filter_backup.as_ref() else {
            return false;
        };
        if backup.layer_id != layer_id {
            return false;
        }
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        self.layers[idx].set_pixels_owned(pixels);
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if let Some(b) = self.filter_backup.as_mut() {
            b.applied_generation = generation;
            b.preview_is_full_res = is_full_res;
            b.session.is_preview_pending = !is_full_res;
            if let Some(updated_colors) = color_range_current {
                b.session.color_range_current_colors = updated_colors;
            }
        }
        if self.selected_layer_id == layer_id {
            self.mark_active_layer_changed(false);
        } else {
            self.mark_changed(false);
        }
        true
    }

    /// Guarantee that the active filter layer contains the 100% full-resolution exact output
    /// for the latest parameters before `commit_filter` pushes the history entry.
    pub fn ensure_filter_full_res_before_commit(&mut self, expected_generation: u64) {
        let Some(backup) = self.filter_backup.as_ref() else {
            return;
        };
        if backup.preview_is_full_res && backup.applied_generation == expected_generation {
            return;
        }
        let layer_id = backup.layer_id.clone();
        if filter_is_identity(&backup.session) {
            if let Some(idx) = self.layer_index(&layer_id) {
                self.layers[idx].set_pixels_arc(Arc::clone(&backup.original_pixels));
                self.layers[idx].overflow = None;
                self.layers[idx].thumb_dirty = true;
            }
            if let Some(b) = self.filter_backup.as_mut() {
                b.applied_generation = expected_generation;
                b.preview_is_full_res = true;
                b.session.is_preview_pending = false;
            }
            return;
        }
        let (merged, updated_color_count) = compute_layer_filter_preview(
            &backup.original_pixels,
            self.width,
            self.height,
            &backup.session,
            backup.original_content_bbox,
            self.selection_mask.as_deref().map(Vec::as_slice),
            backup.edges.as_deref(),
        );
        if let Some(idx) = self.layer_index(&layer_id) {
            self.layers[idx].set_pixels_owned(merged);
            self.layers[idx].overflow = None;
            self.layers[idx].thumb_dirty = true;
        }
        if let Some(b) = self.filter_backup.as_mut() {
            b.applied_generation = expected_generation;
            b.preview_is_full_res = true;
            b.session.is_preview_pending = false;
            if let Some(updated_colors) = updated_color_count {
                b.session.color_range_current_colors = updated_colors;
            }
        }
    }

    pub fn commit_filter(&mut self, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let Some(backup) = self.filter_backup.take() else {
            return false;
        };
        #[cfg(not(target_family = "wasm"))]
        super::gpu_pixels::finish_slider(&backup.original_pixels);
        if let Some(idx) = self.layer_index(&backup.layer_id) {
            if backup.session.kind == FilterKind::EdgeSoftening
                && backup.session.edge_softening_level > 0
                && self.selection_mask.is_none()
            {
                self.softened_layers
                    .retain(|s| s.output.strong_count() != 0 && s.input.strong_count() != 0);
                self.softened_layers.push(SoftenedLayer {
                    output: Arc::downgrade(&self.layers[idx].pixels),
                    input: Arc::downgrade(&self.ink_source(&backup.original_pixels)),
                });
            }
            if filter_is_identity(&backup.session) {
                self.layers[idx].transform_source = backup.original_source.clone();
                self.layers[idx].overflow = backup.original_overflow.clone();
            } else {
                if let Some(source) = &backup.original_source {
                    self.layers[idx].retain_filtered_page(
                        source,
                        self.selection_mask.as_deref().map(Vec::as_slice),
                        self.width,
                        self.height,
                    );
                }
                self.layers[idx].overflow = None;
            }
            self.layers[idx].text = None;
            self.layers[idx].text_box_size = None;
            self.layers[idx].thumb_dirty = true;
        }
        // Save the complete pre-filter state (including overflow & text metadata) into undo stack.
        let mut pre_snap = self.capture_snapshot();
        if let Some(l) = pre_snap.layers.iter_mut().find(|l| l.id == backup.layer_id) {
            l.pixels = backup.original_pixels.into();
            l.transform_source = backup.original_source;
            l.overflow = backup.original_overflow;
            l.text = backup.original_text;
            l.text_box_size = backup.original_text_box_size;
        }
        self.push_history_entry(HistoryEntry::Full(pre_snap), history_limit);
        self.mark_changed(true);
        self.sync_dirty_from_revision();
        true
    }

    pub fn cancel_filter(&mut self) -> bool {
        let Some(backup) = self.filter_backup.take() else {
            return false;
        };
        #[cfg(not(target_family = "wasm"))]
        super::gpu_pixels::finish_slider(&backup.original_pixels);
        if let Some(idx) = self.layer_index(&backup.layer_id) {
            self.layers[idx].set_pixels_arc(backup.original_pixels);
            self.layers[idx].transform_source = backup.original_source;
            self.layers[idx].overflow = backup.original_overflow;
            self.layers[idx].text = backup.original_text;
            self.layers[idx].text_box_size = backup.original_text_box_size;
            self.layers[idx].thumb_dirty = true;
        }
        self.mark_changed(false);
        self.sync_dirty_from_revision();
        true
    }
}

// =============================================================================
// Filter Execution Helper (all 12 layer filters)
// =============================================================================

#[inline]
fn filter_round_channel(value: f32) -> u8 {
    let i = value.round() as i32;
    if i <= 0 {
        0
    } else if i >= 255 {
        255
    } else {
        i as u8
    }
}

#[inline]
fn filter_rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let mut hue = if delta <= 0.0 {
        0.0
    } else if (max - rf).abs() < f32::EPSILON {
        60.0 * (((gf - bf) / delta) % 6.0)
    } else if (max - gf).abs() < f32::EPSILON {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    if hue < 0.0 {
        hue += 360.0;
    }
    let saturation = if max <= 0.0 { 0.0 } else { delta / max };
    (hue, saturation, max)
}

#[inline]
fn filter_hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    if s <= 0.0 {
        let value = filter_round_channel(v * 255.0);
        return (value, value, value);
    }
    let hh = (h % 360.0 + 360.0) % 360.0;
    let c = v * s;
    let x = c * (1.0 - ((hh / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if hh < 60.0 {
        (c, x, 0.0)
    } else if hh < 120.0 {
        (x, c, 0.0)
    } else if hh < 180.0 {
        (0.0, c, x)
    } else if hh < 240.0 {
        (0.0, x, c)
    } else if hh < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        filter_round_channel((r1 + m) * 255.0),
        filter_round_channel((g1 + m) * 255.0),
        filter_round_channel((b1 + m) * 255.0),
    )
}

#[inline]
fn filter_scan_paper_pixel(
    r: u8,
    g: u8,
    b: u8,
    tone_mapping_enabled: bool,
    black_norm: f32,
    inv_range: f32,
    gamma: f32,
) -> u32 {
    const WHITE_MAX: i32 = 190;
    const WHITE_DELTA: i32 = 90;
    const COLOR_DIST_SQ: i32 = 180 * 180;
    const BLACK_DIST_SQ: i32 = 320 * 320;

    let max_channel = r.max(g).max(b) as i32;
    let min_channel = r.min(g).min(b) as i32;
    let delta = max_channel - min_channel;
    if tone_mapping_enabled {
        let luminance = (r as f32 * 0.299 + g as f32 * 0.587 + b as f32 * 0.114) / 255.0;
        let mut normalized = ((luminance - black_norm) * inv_range).clamp(0.0, 1.0);
        normalized = normalized.powf(gamma).clamp(0.0, 1.0);
        let gray = filter_round_channel(normalized * 255.0) as i32;
        if gray >= WHITE_MAX && delta <= WHITE_DELTA {
            return 0;
        }
    } else if max_channel >= WHITE_MAX && delta <= WHITE_DELTA {
        return 0;
    }

    let r2 = r as i32 * r as i32;
    let g2 = g as i32 * g as i32;
    let b2 = b as i32 * b as i32;
    let dr = 255 - r as i32;
    let dg = 255 - g as i32;
    let db = 255 - b as i32;

    let dist_red = dr * dr + g2 + b2;
    let dist_green = r2 + dg * dg + b2;
    let dist_blue = r2 + g2 + db * db;
    let mut min_dist = dist_red;
    let mut mapped = 0xFFFF_0000u32;
    if dist_green < min_dist {
        min_dist = dist_green;
        mapped = 0xFF00_FF00;
    }
    if dist_blue < min_dist {
        min_dist = dist_blue;
        mapped = 0xFF00_00FF;
    }
    if min_dist <= COLOR_DIST_SQ {
        return mapped;
    }
    let dist_black = r2 + g2 + b2;
    if dist_black <= BLACK_DIST_SQ {
        return 0xFF00_0000;
    }
    0
}

/// Region hint for per-pixel filters whose output is invariant on transparent (`alpha == 0`) pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterRegion {
    Full,
    Empty,
    Rect(u32, u32, u32, u32),
}

impl FilterRegion {
    pub fn from_content_bbox(bbox: Option<(u32, u32, u32, u32)>) -> Self {
        match bbox {
            Some((x0, y0, x1, y1)) if x0 < x1 && y0 < y1 => Self::Rect(x0, y0, x1, y1),
            _ => Self::Empty,
        }
    }
}

/// Returns `true` when the given filter parameters are an exact no-op (identity transform).
pub fn filter_is_identity(session: &FilterSessionState) -> bool {
    match session.kind {
        FilterKind::HueSaturation => {
            session.hue.abs() <= 1e-6
                && session.saturation.abs() <= 1e-6
                && session.lightness.abs() <= 1e-6
        }
        FilterKind::BrightnessContrast => {
            session.brightness.abs() <= 1e-6 && session.contrast.abs() <= 1e-6
        }
        FilterKind::GaussianBlur => session.gaussian_blur_radius <= 1e-6,
        FilterKind::EdgeSoftening => session.edge_softening_level <= 0,
        FilterKind::LineNarrow => session.line_narrow_px <= 0.0,
        FilterKind::FillExpand => session.fill_expand_px <= 0.0,
        FilterKind::LeakRemoval => session.leak_removal_px <= 0,
        FilterKind::BlackWhite
        | FilterKind::Binarize
        | FilterKind::ScanPaperDrawing
        | FilterKind::Invert
        | FilterKind::ColorRange => false,
    }
}

fn supports_downsampled_preview(session: &FilterSessionState) -> bool {
    // Resampling alone can remove a thin stroke or overwhelm a subpixel adjustment.
    // Keep the original grid for fine adjustments and all edge softening levels.
    match session.kind {
        FilterKind::LineNarrow => session.line_narrow_px > 1.0,
        FilterKind::FillExpand => session.fill_expand_px > 1.0,
        FilterKind::GaussianBlur | FilterKind::LeakRemoval | FilterKind::ColorRange => true,
        _ => false,
    }
}

/// Decide whether a heavy spatial/quantization filter should render a fast downsampled first-stage
/// preview before the 100% full-resolution refinement pass.
pub fn filter_fast_preview_dimensions(
    width: u32,
    height: u32,
    session: &FilterSessionState,
) -> Option<(u32, u32)> {
    if !supports_downsampled_preview(session) || filter_is_identity(session) {
        return None;
    }
    if width < 64 || height < 64 {
        return None;
    }
    let pixel_count = (width as u64).saturating_mul(height as u64);
    let longest = width.max(height);
    let large_canvas = pixel_count > 640 * 640 || longest > 768;
    let large_blur_radius = session.kind == FilterKind::GaussianBlur
        && session.gaussian_blur_radius > 16.0
        && longest > 256;
    if !large_canvas && !large_blur_radius {
        return None;
    }
    let target_max_side: u32 = if large_canvas {
        768
    } else {
        (longest / 2).clamp(128, 512)
    };
    if longest <= target_max_side {
        return None;
    }
    let scale = (target_max_side as f64) / (longest as f64);
    let dw = ((width as f64 * scale).round() as u32).max(16).min(width);
    let dh = ((height as f64 * scale).round() as u32).max(16).min(height);
    if dw >= width && dh >= height {
        return None;
    }
    Some((dw, dh))
}

fn scaled_filter_session(session: &FilterSessionState, scale: f64) -> FilterSessionState {
    let mut s = session.clone();
    match s.kind {
        FilterKind::GaussianBlur => {
            if s.gaussian_blur_radius > 0.0 {
                s.gaussian_blur_radius = (s.gaussian_blur_radius * scale).max(0.5);
            }
        }
        FilterKind::LineNarrow => s.line_narrow_px *= scale,
        FilterKind::FillExpand => s.fill_expand_px *= scale,
        FilterKind::LeakRemoval => {
            if s.leak_removal_px > 0 {
                s.leak_removal_px = ((s.leak_removal_px as f64) * scale).round().max(1.0) as i64;
            }
        }
        _ => {}
    }
    s
}

/// Premultiplied-alpha bilinear ARGB8888 resampler used by the two-stage fast filter preview.
pub fn resample_argb_bilinear(
    src: &[u32],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u32> {
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if dw == 0 || dh == 0 {
        return Vec::new();
    }
    if sw == 0 || sh == 0 || src.len() < sw * sh {
        return vec![0u32; dw * dh];
    }
    if sw == dw && sh == dh {
        return src[..sw * sh].to_vec();
    }

    let mut x0_lut = Vec::with_capacity(dw);
    let mut x1_lut = Vec::with_capacity(dw);
    let mut wx_lut = Vec::with_capacity(dw);
    let x_ratio = (sw as f32) / (dw as f32);
    let max_sx = (sw - 1) as f32;
    for x in 0..dw {
        let fx = ((x as f32 + 0.5) * x_ratio - 0.5).clamp(0.0, max_sx);
        let x0 = fx.floor() as usize;
        let x1 = (x0 + 1).min(sw - 1);
        x0_lut.push(x0);
        x1_lut.push(x1);
        wx_lut.push(fx - x0 as f32);
    }

    let y_ratio = (sh as f32) / (dh as f32);
    let max_sy = (sh - 1) as f32;
    let mut out = vec![0u32; dw * dh];

    let process_row = |y: usize, dst_row: &mut [u32]| {
        let fy = ((y as f32 + 0.5) * y_ratio - 0.5).clamp(0.0, max_sy);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f32;
        let inv_wy = 1.0 - wy;
        let row0 = &src[y0 * sw..(y0 + 1) * sw];
        let row1 = &src[y1 * sw..(y1 + 1) * sw];
        for x in 0..dw {
            let x0 = x0_lut[x];
            let x1 = x1_lut[x];
            let p00 = row0[x0];
            let p10 = row0[x1];
            let p01 = row1[x0];
            let p11 = row1[x1];
            if (p00 | p10 | p01 | p11) == 0 {
                dst_row[x] = 0;
                continue;
            }
            let wx = wx_lut[x];
            let inv_wx = 1.0 - wx;
            let w00 = inv_wx * inv_wy;
            let w10 = wx * inv_wy;
            let w01 = inv_wx * wy;
            let w11 = wx * wy;

            let a00 = ((p00 >> 24) & 0xff) as f32;
            let a10 = ((p10 >> 24) & 0xff) as f32;
            let a01 = ((p01 >> 24) & 0xff) as f32;
            let a11 = ((p11 >> 24) & 0xff) as f32;
            let out_a = w00 * a00 + w10 * a10 + w01 * a01 + w11 * a11;
            if out_a <= 0.5 {
                dst_row[x] = 0;
                continue;
            }
            let inv_a = 1.0 / out_a;
            let wa00 = w00 * a00;
            let wa10 = w10 * a10;
            let wa01 = w01 * a01;
            let wa11 = w11 * a11;
            let r = (wa00 * (((p00 >> 16) & 0xff) as f32)
                + wa10 * (((p10 >> 16) & 0xff) as f32)
                + wa01 * (((p01 >> 16) & 0xff) as f32)
                + wa11 * (((p11 >> 16) & 0xff) as f32))
                * inv_a;
            let g = (wa00 * (((p00 >> 8) & 0xff) as f32)
                + wa10 * (((p10 >> 8) & 0xff) as f32)
                + wa01 * (((p01 >> 8) & 0xff) as f32)
                + wa11 * (((p11 >> 8) & 0xff) as f32))
                * inv_a;
            let b = (wa00 * ((p00 & 0xff) as f32)
                + wa10 * ((p10 & 0xff) as f32)
                + wa01 * ((p01 & 0xff) as f32)
                + wa11 * ((p11 & 0xff) as f32))
                * inv_a;
            let oa = filter_round_channel(out_a) as u32;
            let or = filter_round_channel(r) as u32;
            let og = filter_round_channel(g) as u32;
            let ob = filter_round_channel(b) as u32;
            dst_row[x] = (oa << 24) | (or << 16) | (og << 8) | ob;
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        if dw * dh >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
            out.par_chunks_exact_mut(dw)
                .enumerate()
                .for_each(|(y, row)| process_row(y, row));
            return out;
        }
    }
    for (y, row) in out.chunks_exact_mut(dw).enumerate() {
        process_row(y, row);
    }
    out
}

/// Interpolate in premultiplied space so partial fills on a transparent layer
/// retain their RGB and partial clears reduce alpha without darkening the edge.
#[inline]
pub(crate) fn mix_selected_argb(before: u32, after: u32, coverage: u8) -> u32 {
    if coverage == 0 || before == after {
        return before;
    }
    if coverage == 255 {
        return after;
    }
    let m = u32::from(coverage);
    let w0 = (before >> 24) * (255 - m);
    let w1 = (after >> 24) * m;
    let sum = w0 + w1;
    let alpha = div_255_round(sum);
    if alpha == 0 {
        return 0;
    }
    let channel = |shift: u32| {
        (((before >> shift) & 255) * w0 + ((after >> shift) & 255) * w1 + sum / 2) / sum
    };
    (alpha << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Merge filtered ARGB pixels with `orig` under an optional byte selection mask (parallel on native).
pub fn merge_filtered_with_selection(
    orig: &[u32],
    filtered: Vec<u32>,
    width: u32,
    mask: Option<&[u8]>,
) -> Vec<u32> {
    let Some(mask) = mask else {
        return filtered;
    };
    let len = orig.len().min(filtered.len()).min(mask.len());
    let mut merged = orig.to_vec();
    let merge = |offset: usize, pixels: &mut [u32]| {
        for ((px, &v), &coverage) in pixels
            .iter_mut()
            .zip(&filtered[offset..])
            .zip(&mask[offset..])
        {
            *px = mix_selected_argb(*px, v, coverage);
        }
    };
    #[cfg(not(target_family = "wasm"))]
    {
        if len >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
            let row_w = (width as usize).max(1);
            let chunk_len = row_w * ((4096 / row_w).max(1));
            merged[..len]
                .par_chunks_mut(chunk_len)
                .enumerate()
                .for_each(|(ci, dst_chunk)| merge(ci * chunk_len, dst_chunk));
            return merged;
        }
    }
    merge(0, &mut merged[..len]);
    merged
}

fn map_argb_region_parallel<F>(
    src: &[u32],
    width: u32,
    height: u32,
    region: FilterRegion,
    selection_mask: Option<&[u8]>,
    f: F,
) -> Vec<u32>
where
    F: Fn(u32) -> u32 + Sync,
{
    let w = width as usize;
    let h = height as usize;
    if src.is_empty() || w == 0 || h == 0 {
        return src.to_vec();
    }
    let apply_masked = |px: u32, coverage: u8| {
        if coverage == 0 {
            px
        } else {
            mix_selected_argb(px, f(px), coverage)
        }
    };
    match region {
        FilterRegion::Empty => src.to_vec(),
        FilterRegion::Rect(rx0, ry0, rx1, ry1) if src.len() >= w * h => {
            let x0 = (rx0 as usize).min(w);
            let y0 = (ry0 as usize).min(h);
            let x1 = (rx1 as usize).min(w);
            let y1 = (ry1 as usize).min(h);
            if x0 >= x1 || y0 >= y1 {
                return src.to_vec();
            }
            let mut out = src.to_vec();
            let bbox_pixels = (x1 - x0) * (y1 - y0);
            let slice_start = y0 * w;
            let slice_end = y1 * w;
            let dst_band = &mut out[slice_start..slice_end];

            let apply_row = |rel_y: usize, row: &mut [u32]| {
                let row_base = (y0 + rel_y) * w;
                if let Some(mask) = selection_mask {
                    if let Some(m_row) = mask.get(row_base + x0..) {
                        for (px, &coverage) in row[x0..x1].iter_mut().zip(m_row) {
                            *px = apply_masked(*px, coverage);
                        }
                    }
                } else {
                    for px in &mut row[x0..x1] {
                        *px = f(*px);
                    }
                }
            };

            #[cfg(not(target_family = "wasm"))]
            {
                if bbox_pixels >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
                    let rows_per_chunk = (4096 / (x1 - x0).max(1)).max(1);
                    let chunk_len = w * rows_per_chunk;
                    dst_band
                        .par_chunks_mut(chunk_len)
                        .enumerate()
                        .for_each(|(ci, chunk)| {
                            let base_rel_y = ci * rows_per_chunk;
                            for (ry, row) in chunk.chunks_exact_mut(w).enumerate() {
                                apply_row(base_rel_y + ry, row);
                            }
                        });
                    return out;
                }
            }
            for (rel_y, row) in dst_band.chunks_exact_mut(w).enumerate() {
                apply_row(rel_y, row);
            }
            out
        }
        _ => {
            let mut out = vec![0u32; src.len()];
            let row_w = w.max(1);
            #[cfg(not(target_family = "wasm"))]
            {
                if src.len() >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
                    let rows_per_chunk = (4096 / row_w).max(1);
                    let chunk_len = row_w * rows_per_chunk;
                    out.par_chunks_mut(chunk_len)
                        .zip(src.par_chunks(chunk_len))
                        .enumerate()
                        .for_each(|(ci, (dst_chunk, src_chunk))| {
                            if let Some(mask) = selection_mask {
                                let base = ci * chunk_len;
                                if let Some(m_slice) = mask.get(base..base + dst_chunk.len()) {
                                    for ((d, &s), &mv) in dst_chunk
                                        .iter_mut()
                                        .zip(src_chunk.iter())
                                        .zip(m_slice.iter())
                                    {
                                        *d = apply_masked(s, mv);
                                    }
                                } else {
                                    for (off, (d, &s)) in
                                        dst_chunk.iter_mut().zip(src_chunk.iter()).enumerate()
                                    {
                                        let coverage = mask.get(base + off).copied().unwrap_or(0);
                                        *d = apply_masked(s, coverage);
                                    }
                                }
                            } else {
                                for (d, &s) in dst_chunk.iter_mut().zip(src_chunk.iter()) {
                                    *d = f(s);
                                }
                            }
                        });
                    return out;
                }
            }
            if let Some(mask) = selection_mask {
                for (i, (d, &s)) in out.iter_mut().zip(src.iter()).enumerate() {
                    *d = apply_masked(s, mask.get(i).copied().unwrap_or(0));
                }
            } else {
                for (d, &s) in out.iter_mut().zip(src.iter()) {
                    *d = f(s);
                }
            }
            out
        }
    }
}

#[inline]
pub(super) fn adjust_hsv(px: u32, session: &FilterSessionState) -> u32 {
    let hue_delta = session.hue as f32;
    let sat_delta = (session.saturation as f32) / 100.0;
    let val_delta = (session.lightness as f32) / 100.0;
    let a = px & 0xFF00_0000;
    if a == 0 {
        return px;
    }
    let r = ((px >> 16) & 0xff) as u8;
    let g = ((px >> 8) & 0xff) as u8;
    let b = (px & 0xff) as u8;
    let (mut hue, mut sat, mut val) = filter_rgb_to_hsv(r, g, b);
    hue = (hue + hue_delta) % 360.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    sat = (sat + sat_delta).clamp(0.0, 1.0);
    val = (val + val_delta).clamp(0.0, 1.0);
    let (nr, ng, nb) = filter_hsv_to_rgb(hue, sat, val);
    a | ((nr as u32) << 16) | ((ng as u32) << 8) | (nb as u32)
}

pub(super) fn brightness_lut(session: &FilterSessionState) -> [u8; 256] {
    let brightness_offset = (session.brightness as f32) / 100.0 * 255.0;
    let contrast_factor = (1.0 + (session.contrast as f32) / 100.0).max(0.0);
    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let adjusted =
            ((i as f32 - 128.0) * contrast_factor + 128.0 + brightness_offset).clamp(0.0, 255.0);
        *slot = filter_round_channel(adjusted);
    }
    lut
}

/// Apply a filter with optional `FilterRegion` (`content_bbox`) acceleration and optional
/// selection mask fusion, returning `(result_argb, optional_color_range_count)`.
pub fn apply_filter_pixels_with_meta(
    src_argb: &[u32],
    width: u32,
    height: u32,
    session: &FilterSessionState,
    region: FilterRegion,
    selection_mask: Option<&[u8]>,
) -> (Vec<u32>, Option<i64>) {
    #[cfg(not(target_family = "wasm"))]
    if let Some(pixels) = super::gpu_pixels::filter(src_argb, width, height, session, region, None)
    {
        return (
            merge_filtered_with_selection(src_argb, pixels, width, selection_mask),
            None,
        );
    }
    apply_filter_cpu(src_argb, width, height, session, region, selection_mask)
}

pub(super) fn apply_filter_cpu(
    src_argb: &[u32],
    width: u32,
    height: u32,
    session: &FilterSessionState,
    region: FilterRegion,
    selection_mask: Option<&[u8]>,
) -> (Vec<u32>, Option<i64>) {
    match session.kind {
        FilterKind::HueSaturation => {
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    adjust_hsv(px, session)
                });
            (out, None)
        }
        FilterKind::BrightnessContrast => {
            let lut = brightness_lut(session);
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let a = px & 0xFF00_0000;
                    if a == 0 {
                        return px;
                    }
                    let nr = lut[((px >> 16) & 0xff) as usize];
                    let ng = lut[((px >> 8) & 0xff) as usize];
                    let nb = lut[(px & 0xff) as usize];
                    a | ((nr as u32) << 16) | ((ng as u32) << 8) | (nb as u32)
                });
            (out, None)
        }
        FilterKind::BlackWhite => {
            let black = (session.bw_black as f32).clamp(0.0, 100.0) / 100.0;
            let white = (session.bw_white as f32).clamp(0.0, 100.0) / 100.0;
            let safe_white = (black + (1.0 / 100.0)).max(white);
            let inv_range = 1.0 / (safe_white - black).max(0.0001);
            let gamma = 2.0_f32.powf((session.bw_midtone as f32) / 100.0);
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let a = px & 0xFF00_0000;
                    if a == 0 {
                        return px;
                    }
                    let r = ((px >> 16) & 0xff) as f32;
                    let g = ((px >> 8) & 0xff) as f32;
                    let b = (px & 0xff) as f32;
                    let luminance = (r * 0.299 + g * 0.587 + b * 0.114) / 255.0;
                    let mut normalized = ((luminance - black) * inv_range).clamp(0.0, 1.0);
                    normalized = normalized.powf(gamma).clamp(0.0, 1.0);
                    let gray = filter_round_channel(normalized * 255.0) as u32;
                    a | (gray << 16) | (gray << 8) | gray
                });
            (out, None)
        }
        FilterKind::Binarize => {
            let threshold = session.binarize_threshold.clamp(0, 255) as u8;
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let alpha = ((px >> 24) & 0xff) as u8;
                    if alpha == 0 {
                        return px;
                    }
                    if alpha >= threshold {
                        0xFF00_0000 | (px & 0x00FF_FFFF)
                    } else {
                        0
                    }
                });
            (out, None)
        }
        FilterKind::ScanPaperDrawing => {
            let black_point = session.bw_black as f32;
            let white_point = session.bw_white as f32;
            let mid_tone = session.bw_midtone as f32;
            let tone_mapping_enabled = black_point.abs() > 1e-6
                || (white_point - 100.0).abs() > 1e-6
                || mid_tone.abs() > 1e-6;
            let black_norm = black_point.clamp(0.0, 100.0) / 100.0;
            let white_norm = white_point.clamp(0.0, 100.0) / 100.0;
            let safe_white = (black_norm + (1.0 / 100.0)).max(white_norm);
            let inv_range = 1.0 / (safe_white - black_norm).max(0.0001);
            let gamma = 2.0_f32.powf(mid_tone.clamp(-100.0, 100.0) / 100.0);
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    if (px >> 24) == 0 {
                        return px;
                    }
                    let r = ((px >> 16) & 0xff) as u8;
                    let g = ((px >> 8) & 0xff) as u8;
                    let b = (px & 0xff) as u8;
                    filter_scan_paper_pixel(
                        r,
                        g,
                        b,
                        tone_mapping_enabled,
                        black_norm,
                        inv_range,
                        gamma,
                    )
                });
            (out, None)
        }
        FilterKind::Invert => {
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let a = px & 0xFF00_0000;
                    if a == 0 {
                        px
                    } else {
                        a | ((!px) & 0x00FF_FFFF)
                    }
                });
            (out, None)
        }
        FilterKind::EdgeSoftening => {
            let level = session.edge_softening_level.clamp(0, 9) as u32;
            let filtered = antialias_argb(src_argb, width, height, level);
            (
                merge_filtered_with_selection(src_argb, filtered, width, selection_mask),
                None,
            )
        }
        FilterKind::ColorRange => {
            let rgba = argb_to_rgba(src_argb);
            let target = session.color_range_target_colors.clamp(1, 256) as usize;
            let res = reduce_color_range(Some(&rgba), None, target);
            let (filtered, color_count) = match res.bitmap {
                Some(b) => {
                    let count = count_layer_colors(Some(&b), None) as i64;
                    (rgba_to_argb(&b), Some(count))
                }
                None => (
                    src_argb.to_vec(),
                    Some(count_layer_colors(Some(&rgba), None) as i64),
                ),
            };
            (
                merge_filtered_with_selection(src_argb, filtered, width, selection_mask),
                color_count,
            )
        }
        FilterKind::GaussianBlur
        | FilterKind::LeakRemoval
        | FilterKind::LineNarrow
        | FilterKind::FillExpand => {
            let rgba = argb_to_rgba(src_argb);
            let (filter_type, p0, p1, p2, p3) = match session.kind {
                FilterKind::GaussianBlur => (
                    3u32,
                    session.gaussian_blur_radius.clamp(0.0, 1000.0) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                FilterKind::LeakRemoval => (
                    4u32,
                    session.leak_removal_px.clamp(0, 20) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                FilterKind::LineNarrow => (
                    5u32,
                    session.line_narrow_px.clamp(0.0, 20.0) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                FilterKind::FillExpand => (
                    6u32,
                    session.fill_expand_px.clamp(0.0, 20.0) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                _ => unreachable!(),
            };
            let res = cpu_filters_apply_filter_rgba_bytes(
                rgba,
                width,
                height,
                filter_type,
                p0,
                p1,
                p2,
                p3,
            );
            let filtered = rgba_to_argb(&res.pixels);
            (
                merge_filtered_with_selection(src_argb, filtered, width, selection_mask),
                None,
            )
        }
    }
}

/// Stage-1 fast downsampled preview for heavy spatial/quantization filters on large canvases.
pub fn compute_filter_fast_preview(
    orig: &[u32],
    width: u32,
    height: u32,
    preview_w: u32,
    preview_h: u32,
    session: &FilterSessionState,
    selection_mask: Option<&[u8]>,
) -> (Vec<u32>, Option<i64>) {
    let scale = (preview_w as f64) / (width.max(1) as f64);
    let scaled_session = scaled_filter_session(session, scale);
    let down = resample_argb_bilinear(orig, width, height, preview_w, preview_h);
    let (filtered_down, color_count) = apply_filter_pixels_with_meta(
        &down,
        preview_w,
        preview_h,
        &scaled_session,
        FilterRegion::Full,
        None,
    );
    let upscaled = resample_argb_bilinear(&filtered_down, preview_w, preview_h, width, height);
    let merged = merge_filtered_with_selection(orig, upscaled, width, selection_mask);
    (merged, color_count)
}

/// Shared by the preview worker, synchronous preview, and immediate commit.
pub(crate) fn compute_layer_filter_preview(
    orig: &Arc<Vec<u32>>,
    width: u32,
    height: u32,
    session: &FilterSessionState,
    content_bbox: Option<(u32, u32, u32, u32)>,
    selection_mask: Option<&[u8]>,
    edges: Option<&EdgeSofteningPreview>,
) -> (Vec<u32>, Option<i64>) {
    if let Some(edges) = edges
        .filter(|e| session.kind == FilterKind::EdgeSoftening && e.matches(orig, width, height))
    {
        let level = session.edge_softening_level.clamp(0, 9) as u32;
        let filtered = edges.render(level);
        return (
            merge_filtered_with_selection(orig, filtered, width, selection_mask),
            None,
        );
    }
    let region = FilterRegion::from_content_bbox(content_bbox);
    #[cfg(not(target_family = "wasm"))]
    if let Some(pixels) =
        super::gpu_pixels::filter(orig, width, height, session, region, Some(orig))
    {
        return (
            merge_filtered_with_selection(orig, pixels, width, selection_mask),
            None,
        );
    }
    apply_filter_cpu(orig, width, height, session, region, selection_mask)
}

/// 100% full-resolution exact filter evaluation (with `content_bbox` acceleration for per-pixel filters).
pub fn compute_filter_full_preview(
    orig: &[u32],
    width: u32,
    height: u32,
    session: &FilterSessionState,
    content_bbox: Option<(u32, u32, u32, u32)>,
    selection_mask: Option<&[u8]>,
) -> (Vec<u32>, Option<i64>) {
    let region = FilterRegion::from_content_bbox(content_bbox);
    apply_filter_pixels_with_meta(orig, width, height, session, region, selection_mask)
}

pub fn apply_filter_pixels(
    src_argb: &[u32],
    width: u32,
    height: u32,
    session: &FilterSessionState,
) -> Vec<u32> {
    apply_filter_pixels_with_meta(src_argb, width, height, session, FilterRegion::Full, None).0
}
