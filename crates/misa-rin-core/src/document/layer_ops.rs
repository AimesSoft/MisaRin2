//! Canvas geometry transforms (rotate/flip/resize) and layer/selection drag adjust preview.

use super::*;

/// Drag preview. Whole layers use offsets. A selection has its own projected pixels.
#[derive(Clone, Debug)]
pub struct LayerAdjustPreview {
    /// Primary layer id (also used for single-layer tier-cache fast path).
    pub layer_id: String,
    /// All participating layer ids (always non-empty).
    pub layer_ids: Vec<String>,
    pub dx: i32,
    pub dy: i32,
    /// Original layer bounds or selection footprint, half-open `(x0, y0, x1, y1)`.
    pub content_bounds: Option<(i32, i32, i32, i32)>,
    /// Previously dirtied canvas rectangle as half-open `(x0, y0, x1, y1)`.
    pub last_dirty_rect: Option<(i32, i32, i32, i32)>,
    pub crop_outside: bool,
    windows: Vec<transform::MoveWindow>,
    pub(super) selection: Option<Box<transform::SelectionMove>>,
}

impl LayerAdjustPreview {
    pub(crate) fn moves_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub(super) fn projected_pixels(&self, layer_id: &str) -> Option<&[u32]> {
        if let Some(selection) = &self.selection {
            return (self.layer_id == layer_id).then(|| selection.pixels());
        }
        self.windows
            .iter()
            .find(|v| v.layer_id == layer_id)
            .map(|v| v.pixels.as_slice())
    }

    #[inline]
    pub fn contains_layer(&self, layer_id: &str) -> bool {
        self.layer_ids.iter().any(|id| id == layer_id)
    }
}

impl LiveDocument {
    // -------------------------------------------------------------------------
    // Free Transform (10-Handle) & Canvas Geometry
    // -------------------------------------------------------------------------

    /// Tight half-open `(x0, y0, x1, y1)` bounding box of non-transparent pixels
    /// in an arbitrary `width x height` ARGB buffer, in its own pixel coordinates.
    pub(super) fn non_transparent_bounds_wh(
        pixels: &[u32],
        width: u32,
        height: u32,
    ) -> Option<(i32, i32, i32, i32)> {
        let w = width as usize;
        let h = height as usize;
        let expected = w.checked_mul(h)?;
        if w == 0 || h == 0 || pixels.len() < expected {
            return None;
        }
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut any = false;
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                if (pixels[row + x] >> 24) != 0 {
                    any = true;
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                }
            }
        }
        any.then(|| {
            let x0 = i32::try_from(min_x).unwrap_or(i32::MAX);
            let y0 = i32::try_from(min_y).unwrap_or(i32::MAX);
            let x1 = i32::try_from(max_x).unwrap_or(i32::MAX).saturating_add(1);
            let y1 = i32::try_from(max_y).unwrap_or(i32::MAX).saturating_add(1);
            (x0, y0, x1, y1)
        })
    }

    /// Compute tight bounding box of non-transparent pixels (`alpha > 0`) in a layer.
    pub fn non_transparent_bounds(&self, pixels: &[u32]) -> Option<Rect2D> {
        let (x0, y0, x1, y1) = Self::non_transparent_bounds_wh(pixels, self.width, self.height)?;
        Some(Rect2D::from_ltwh(
            x0 as f64,
            y0 as f64,
            (x1 - x0) as f64,
            (y1 - y0) as f64,
        ))
    }

    pub fn rotate_90(&mut self, clockwise: bool, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let old_w = self.width as usize;
        let old_h = self.height as usize;
        let new_w = old_h;
        let new_h = old_w;
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                if clockwise {
                    misa_rin_creative::Affine2D {
                        a: 0.,
                        b: 1.,
                        c: -1.,
                        d: 0.,
                        tx: self.height as f64,
                        ty: 0.,
                    }
                } else {
                    misa_rin_creative::Affine2D {
                        a: 0.,
                        b: -1.,
                        c: 1.,
                        d: 0.,
                        tx: 0.,
                        ty: self.width as f64,
                    }
                },
                false,
            );
            let mut next = vec![0u32; new_w * new_h];
            for y in 0..old_h {
                for x in 0..old_w {
                    let px = layer.pixels[y * old_w + x];
                    let (nx, ny) = if clockwise {
                        (old_h - 1 - y, x)
                    } else {
                        (y, old_w - 1 - x)
                    };
                    next[ny * new_w + nx] = px;
                }
            }
            layer.set_pixels_owned(next);
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        self.width = new_w as u32;
        self.height = new_h as u32;
        self.view_auto_fitted = false;
        self.set_selection_mask_owned(None);
        crate::native_bridge::bump_viewport_revision();
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn rotate_180(&mut self, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                misa_rin_creative::Affine2D {
                    a: -1.,
                    b: 0.,
                    c: 0.,
                    d: -1.,
                    tx: self.width as f64,
                    ty: self.height as f64,
                },
                false,
            );
            layer.pixels_mut().reverse();
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        if let Some(mask_arc) = self.selection_mask.as_mut() {
            Arc::make_mut(mask_arc).reverse();
            self.invalidate_selection_cache();
        }
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn flip_horizontal(&mut self, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let w = self.width as usize;
        let h = self.height as usize;
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                misa_rin_creative::Affine2D {
                    a: -1.,
                    b: 0.,
                    c: 0.,
                    d: 1.,
                    tx: self.width as f64,
                    ty: 0.,
                },
                false,
            );
            let pixels = layer.pixels_mut();
            for y in 0..h {
                pixels[y * w..(y + 1) * w].reverse();
            }
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        if let Some(mask_arc) = self.selection_mask.as_mut() {
            let mask = Arc::make_mut(mask_arc);
            for y in 0..h {
                mask[y * w..(y + 1) * w].reverse();
            }
            self.invalidate_selection_cache();
        }
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn flip_vertical(&mut self, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let w = self.width as usize;
        let h = self.height as usize;
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                misa_rin_creative::Affine2D {
                    a: 1.,
                    b: 0.,
                    c: 0.,
                    d: -1.,
                    tx: 0.,
                    ty: self.height as f64,
                },
                false,
            );
            let mut next = vec![0u32; w * h];
            for y in 0..h {
                let src_row = (h - 1 - y) * w;
                next[y * w..(y + 1) * w].copy_from_slice(&layer.pixels[src_row..src_row + w]);
            }
            layer.set_pixels_owned(next);
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        if let Some(mask_arc) = self.selection_mask.as_mut() {
            let mask = Arc::make_mut(mask_arc);
            let mut next = vec![0u8; w * h];
            for y in 0..h {
                let src_row = (h - 1 - y) * w;
                next[y * w..(y + 1) * w].copy_from_slice(&mask[src_row..src_row + w]);
            }
            *mask = next;
            self.invalidate_selection_cache();
        }
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn resize_image(
        &mut self,
        new_width: u32,
        new_height: u32,
        resample: ResampleMode,
        history_limit: usize,
    ) -> Result<(), String> {
        let nw = new_width.clamp(1, 16000);
        let nh = new_height.clamp(1, 16000);
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let filter = match resample {
            ResampleMode::Nearest => ResampleFilter::Nearest,
            ResampleMode::Bilinear => ResampleFilter::Bilinear,
        };
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let rgba = argb_to_rgba(&layer.pixels);
            let resized = resize_rgba(&rgba, self.width, self.height, nw, nh, filter)
                .map_err(|e| e.to_string())?;
            layer.set_pixels_owned(rgba_to_argb(&resized));
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        self.width = nw;
        self.height = nh;
        self.view_auto_fitted = false;
        self.set_selection_mask_owned(None);
        crate::native_bridge::bump_viewport_revision();
        self.mark_changed(true);
        self.refresh_thumbnails();
        Ok(())
    }

    pub fn resize_canvas(
        &mut self,
        new_width: u32,
        new_height: u32,
        anchor: CanvasAnchor,
        history_limit: usize,
    ) {
        let nw = new_width.clamp(1, 16000) as i32;
        let nh = new_height.clamp(1, 16000) as i32;
        let ow = self.width as i32;
        let oh = self.height as i32;
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);

        let dx = match anchor {
            CanvasAnchor::TopLeft | CanvasAnchor::MiddleLeft | CanvasAnchor::BottomLeft => 0,
            CanvasAnchor::TopCenter | CanvasAnchor::Center | CanvasAnchor::BottomCenter => {
                (nw - ow) / 2
            }
            CanvasAnchor::TopRight | CanvasAnchor::MiddleRight | CanvasAnchor::BottomRight => {
                nw - ow
            }
        };
        let dy = match anchor {
            CanvasAnchor::TopLeft | CanvasAnchor::TopCenter | CanvasAnchor::TopRight => 0,
            CanvasAnchor::MiddleLeft | CanvasAnchor::Center | CanvasAnchor::MiddleRight => {
                (nh - oh) / 2
            }
            CanvasAnchor::BottomLeft | CanvasAnchor::BottomCenter | CanvasAnchor::BottomRight => {
                nh - oh
            }
        };

        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            if let Some(source) = layer.translated_source(
                (self.width, self.height),
                (nw as u32, nh as u32),
                (dx, dy),
                false,
            ) {
                layer.set_pixels_owned(source.project_to_canvas(nw as u32, nh as u32));
                layer.transform_source = Some(source);
                layer.overflow = None;
                layer.thumb_dirty = true;
                continue;
            }
            let mut next = vec![0u32; (nw as usize) * (nh as usize)];
            for y in 0..oh {
                let ny = y + dy;
                if ny < 0 || ny >= nh {
                    continue;
                }
                for x in 0..ow {
                    let nx = x + dx;
                    if nx < 0 || nx >= nw {
                        continue;
                    }
                    next[(ny as usize) * (nw as usize) + (nx as usize)] =
                        layer.pixels[(y as usize) * (ow as usize) + (x as usize)];
                }
            }
            layer.set_pixels_owned(next);
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        self.width = nw as u32;
        self.height = nh as u32;
        self.view_auto_fitted = false;
        self.set_selection_mask_owned(None);
        crate::native_bridge::bump_viewport_revision();
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    // -------------------------------------------------------------------------
    // Layer and selection move previews
    // -------------------------------------------------------------------------

    /// Start a move on the active selection or on a single layer.
    pub fn begin_layer_adjust_preview(&mut self, layer_id: &str, crop_outside: bool) -> bool {
        self.begin_layers_adjust_preview(&[layer_id.to_string()], crop_outside)
    }

    /// A pixel selection always targets the current paint layer, even when
    /// several layers are highlighted. An empty lift must never move a layer.
    pub fn begin_layers_adjust_preview(
        &mut self,
        layer_ids: &[String],
        crop_outside: bool,
    ) -> bool {
        if self.layer_adjust_preview.is_some() || self.free_transform.is_some() {
            return false;
        }
        if self.selection_mask.is_none() {
            return self.begin_whole_layers_adjust_preview(layer_ids, crop_outside);
        }
        let Some(idx) = self.selected_layer_index() else {
            return false;
        };
        let layer = &self.layers[idx];
        if !layer_ids.contains(&layer.id)
            || layer.is_group
            || self.is_effective_locked(idx)
            || layer.scene_3d.is_some()
            || layer.text.is_some()
        {
            return false;
        }
        self.finish_paint_before_transform();
        let layer = &self.layers[idx];
        let Some(selection) = transform::SelectionMove::begin(self, layer) else {
            return false;
        };
        let bounds = selection.dirty_rect();
        self.layer_adjust_preview = Some(LayerAdjustPreview {
            layer_id: layer.id.clone(),
            layer_ids: vec![layer.id.clone()],
            dx: 0,
            dy: 0,
            content_bounds: bounds,
            last_dirty_rect: bounds,
            crop_outside,
            windows: Vec::new(),
            selection: Some(Box::new(selection)),
        });
        true
    }

    pub(crate) fn begin_whole_layers_adjust_preview(
        &mut self,
        layer_ids: &[String],
        crop_outside: bool,
    ) -> bool {
        let expanded_ids = self.expand_selection_to_leaf_layer_ids(layer_ids);
        let mut valid_ids = Vec::new();
        let mut windows = Vec::new();
        let mut union_bounds: Option<(i32, i32, i32, i32)> = None;
        for id in &expanded_ids {
            if valid_ids.iter().any(|existing| existing == id) {
                continue;
            }
            let Some(idx) = self.layer_index(id) else {
                continue;
            };
            if self.layers[idx].is_group
                || self.is_effective_locked(idx)
                || self.layers[idx].scene_3d.is_some()
            {
                continue;
            }
            let bounds = if !crop_outside {
                if let Some(window) =
                    transform::MoveWindow::new(&self.layers[idx], self.width, self.height)
                {
                    let bounds = window.bounds();
                    windows.push(window);
                    Some(bounds)
                } else if let Some(ov) = self.layers[idx].overflow.as_ref() {
                    // Use the tight non-transparent bounds inside the overflow
                    // buffer (translated by its origin) instead of the whole
                    // buffer rectangle. Committing a move promotes the canvas
                    // into a full-canvas overflow buffer, so marking the whole
                    // buffer dirty would re-composite the entire canvas on
                    // every subsequent drag frame.
                    Self::non_transparent_bounds_wh(&ov.pixels, ov.width, ov.height).map(
                        |(x0, y0, x1, y1)| {
                            (
                                x0.saturating_add(ov.origin_x),
                                y0.saturating_add(ov.origin_y),
                                x1.saturating_add(ov.origin_x),
                                y1.saturating_add(ov.origin_y),
                            )
                        },
                    )
                } else {
                    self.non_transparent_bounds(&self.layers[idx].pixels)
                        .map(|r| {
                            (
                                r.left.floor() as i32,
                                r.top.floor() as i32,
                                r.right.ceil() as i32,
                                r.bottom.ceil() as i32,
                            )
                        })
                }
            } else {
                self.non_transparent_bounds(&self.layers[idx].pixels)
                    .map(|r| {
                        (
                            r.left.floor() as i32,
                            r.top.floor() as i32,
                            r.right.ceil() as i32,
                            r.bottom.ceil() as i32,
                        )
                    })
            };
            union_bounds = union_i32_rect(union_bounds, bounds);
            valid_ids.push(id.clone());
        }
        let Some(primary_id) = valid_ids.first().cloned() else {
            return false;
        };
        if valid_ids.len() > 1 {
            self.invalidate_tier_cache();
        }
        self.layer_adjust_preview = Some(LayerAdjustPreview {
            layer_id: primary_id,
            layer_ids: valid_ids,
            dx: 0,
            dy: 0,
            content_bounds: union_bounds,
            last_dirty_rect: union_bounds,
            crop_outside,
            windows,
            selection: None,
        });
        true
    }

    /// Update the move and mark only the union of its old and new footprints dirty.
    pub fn update_layer_adjust_preview(&mut self, dx: i32, dy: i32) -> bool {
        let Some(prev) = self.layer_adjust_preview.as_mut() else {
            return false;
        };
        if prev.dx == dx && prev.dy == dy {
            return false;
        }
        let multi = prev.layer_ids.len() > 1;
        let layer_id = prev.layer_id.clone();
        let old_rect = prev.last_dirty_rect;
        let new_rect = if let Some(selection) = &mut prev.selection {
            selection.update(&mut self.selection_mask, (self.width, self.height), dx, dy);
            selection.dirty_rect()
        } else {
            for window in &mut prev.windows {
                window.update(dx, dy, self.width, self.height);
            }
            prev.content_bounds.map(|(x0, y0, x1, y1)| {
                (
                    x0.saturating_add(dx),
                    y0.saturating_add(dy),
                    x1.saturating_add(dx),
                    y1.saturating_add(dy),
                )
            })
        };
        prev.dx = dx;
        prev.dy = dy;
        prev.last_dirty_rect = new_rect;
        if prev.moves_selection() {
            self.invalidate_selection_cache();
            self.mark_overlay_changed();
        }

        match union_i32_rect(old_rect, new_rect) {
            Some((ux0, uy0, ux1, uy1)) => {
                if multi {
                    self.invalidate_tier_cache();
                }
                self.mark_layer_changed_rect(&layer_id, ux0, uy0, ux1, uy1, false);
            }
            None => {
                // Empty transparent layers: nothing visible moves.
                self.mark_overlay_changed();
            }
        }
        true
    }

    /// Cancel the move, restoring the original outline as well as the canvas.
    pub fn cancel_layer_adjust_preview(&mut self) -> bool {
        let Some(prev) = self.layer_adjust_preview.take() else {
            return false;
        };
        if prev.dx != 0 || prev.dy != 0 {
            if let Some(selection) = &prev.selection {
                self.set_selection_mask_arc(Some(selection.original_mask()));
            }
            if let Some((ux0, uy0, ux1, uy1)) =
                union_i32_rect(prev.last_dirty_rect, prev.content_bounds)
            {
                if prev.layer_ids.len() > 1 {
                    self.invalidate_tier_cache();
                }
                self.mark_layer_changed_rect(&prev.layer_id, ux0, uy0, ux1, uy1, false);
            } else {
                self.mark_overlay_changed();
            }
        }
        self.sync_dirty_from_revision();
        true
    }

    /// Commit a non-zero `LayerAdjust` preview once on pointer-up across all participating layers:
    /// pushes 1 clean Undo snapshot, writes translated pixels & overflow once per layer,
    /// translates editable text metadata (`layer.text.origin_x/y`), and marks `thumb_dirty`.
    pub fn commit_layer_adjust_preview(&mut self, history_limit: usize) -> bool {
        let Some(prev) = self.layer_adjust_preview.take() else {
            return false;
        };
        if prev.dx == 0 && prev.dy == 0 {
            return false;
        }
        if let Some(selection) = prev.selection {
            let target = self
                .layer_index(&prev.layer_id)
                .filter(|&i| !self.is_effective_locked(i) && selection.is_current(&self.layers[i]));
            let (Some(idx), Some(mask)) = (target, self.selection_mask.clone()) else {
                self.set_selection_mask_arc(Some(selection.original_mask()));
                self.mark_changed(false);
                return false;
            };
            let mut before = self.capture_snapshot();
            before.selection_mask = Some(selection.original_mask());
            self.push_history_entry(HistoryEntry::Full(before), history_limit);
            let crop = prev.crop_outside.then(|| self.selection_state());
            selection.commit(
                &mut self.layers[idx],
                (self.width, self.height),
                crop,
                &mask,
            );
            self.prune_empty_selection_mask();
            if let Some((l, t, r, b)) = union_i32_rect(prev.content_bounds, prev.last_dirty_rect) {
                self.mark_layer_changed_rect(&prev.layer_id, l, t, r, b, true);
            }
            self.mark_overlay_changed();
            return true;
        }
        let target_indices: Vec<usize> = prev
            .layer_ids
            .iter()
            .filter_map(|id| self.layer_index(id))
            .filter(|&idx| !self.layers[idx].locked && self.layers[idx].scene_3d.is_none())
            .collect();
        if target_indices.is_empty() {
            return false;
        }
        // Push 1 clean pre-move snapshot before mutating pixels, overflow, or text origin.
        self.push_undo(history_limit);

        let w = self.width as i32;
        let h = self.height as i32;
        let dx = prev.dx;
        let dy = prev.dy;

        for idx in target_indices {
            let size = (self.width, self.height);
            let source =
                self.layers[idx].translated_source(size, size, (dx, dy), prev.crop_outside);
            if let Some(window) = prev
                .windows
                .iter()
                .find(|v| v.layer_id == self.layers[idx].id)
            {
                self.layers[idx].set_pixels_arc(window.pixels.clone());
                self.layers[idx].transform_source = source;
                self.layers[idx].overflow = None;
                self.layers[idx].thumb_dirty = true;
                continue;
            }
            let mut moved = vec![0u32; (w as usize) * (h as usize)];

            if !prev.crop_outside {
                let ov = self.layers[idx]
                    .overflow
                    .clone()
                    .unwrap_or(LayerOverflowBuffer {
                        origin_x: 0,
                        origin_y: 0,
                        width: self.width,
                        height: self.height,
                        pixels: Arc::clone(&self.layers[idx].pixels),
                    });
                let new_ox = ov.origin_x.saturating_add(dx);
                let new_oy = ov.origin_y.saturating_add(dy);
                let ow = ov.width as i32;
                let oh = ov.height as i32;
                for y in 0..oh {
                    let Some(ny) = y.checked_add(new_oy) else {
                        continue;
                    };
                    if ny < 0 || ny >= h {
                        continue;
                    }
                    let src_row = (y as usize) * (ow as usize);
                    let dst_row = (ny as usize) * (w as usize);
                    for x in 0..ow {
                        let Some(nx) = x.checked_add(new_ox) else {
                            continue;
                        };
                        if nx < 0 || nx >= w {
                            continue;
                        }
                        moved[dst_row + (nx as usize)] = ov.pixels[src_row + (x as usize)];
                    }
                }
                self.layers[idx].set_pixels_owned(moved);
                self.layers[idx].overflow = Some(LayerOverflowBuffer {
                    origin_x: new_ox,
                    origin_y: new_oy,
                    width: ov.width,
                    height: ov.height,
                    pixels: ov.pixels,
                });
            } else {
                let src = Arc::clone(&self.layers[idx].pixels);
                for y in 0..h {
                    let Some(ny) = y.checked_add(dy) else {
                        continue;
                    };
                    if ny < 0 || ny >= h {
                        continue;
                    }
                    let src_row = (y as usize) * (w as usize);
                    let dst_row = (ny as usize) * (w as usize);
                    for x in 0..w {
                        let Some(nx) = x.checked_add(dx) else {
                            continue;
                        };
                        if nx < 0 || nx >= w {
                            continue;
                        }
                        moved[dst_row + (nx as usize)] = src[src_row + (x as usize)];
                    }
                }
                self.layers[idx].set_pixels_owned(moved);
                self.layers[idx].overflow = None;
            }

            self.layers[idx].transform_source = source;
            if let Some(td) = self.layers[idx].text.as_mut() {
                td.origin_x += dx as f32;
                td.origin_y += dy as f32;
            }
            self.layers[idx].thumb_dirty = true;
        }
        if prev.layer_ids.len() > 1 {
            if let Some((ux0, uy0, ux1, uy1)) =
                union_i32_rect(prev.last_dirty_rect, prev.content_bounds)
            {
                self.invalidate_tier_cache();
                self.mark_changed_rect(ux0, uy0, ux1, uy1, true);
            } else {
                self.mark_overlay_changed();
                self.dirty = true;
            }
        } else if let Some((ux0, uy0, ux1, uy1)) =
            union_i32_rect(prev.last_dirty_rect, prev.content_bounds)
        {
            self.mark_layer_changed_rect(&prev.layer_id, ux0, uy0, ux1, uy1, true);
        } else {
            // Fully transparent layer / overflow: nothing visible changed, so avoid
            // triggering a full-canvas composite invalidation.
            self.mark_overlay_changed();
            self.dirty = true;
        }
        true
    }
}
