//! Bucket fill, parametric shapes, curve pen, vector pen stroke/fill, and polygon scanlines.

use super::*;

/// Live preview overlay for interactive Shape dragging.
#[derive(Clone, Debug)]
pub struct ShapePreviewOverlay {
    pub variant: ShapeVariant,
    pub filled: bool,
    pub start: Point2,
    pub end: Point2,
    pub stroke_width: f64,
    pub color_argb: u32,
    pub points: Vec<Point2>,
}

/// Live preview overlay for 2-click PerspectivePen alignment.
#[derive(Clone, Debug)]
pub struct PerspectivePenPreview {
    pub anchor: Point2,
    pub target: Point2,
    pub snapped: Point2,
    pub valid: bool,
}

/// Interactive locked-region bucket fill preview session (Plan B: press to lock region,
/// drag to adjust plaid angle/tile size at 60fps, release to commit 1 Undo step or cancel losslessly).
pub struct DocumentBucketPreview {
    pub layer_id: String,
    pub region: LockedBucketRegion,
    pub original_pixels: Arc<Vec<u32>>,
    pub original_overflow: Option<LayerOverflowBuffer>,
    pub original_content_bbox: Option<(u32, u32, u32, u32)>,
    pub original_content_bbox_dirty: bool,
    pub alpha_lock: bool,
    pub has_visible_change: bool,
}

/// Interactive quadratic Bézier state for 1:1 original MisaRin CurvePen workflow.
#[derive(Clone, Debug, Default)]
pub struct CurvePenInteractiveState {
    pub anchor: Option<Point2>,
    pub pending_end: Option<Point2>,
    pub drag_origin: Option<Point2>,
    pub drag_delta: Point2,
    pub control_point: Option<Point2>,
    pub preview_points: Vec<Point2>,
    pub placing_segment: bool,
    pub last_commit_ms: Option<f64>,
    pub last_commit_pos: Option<Point2>,
}

impl LiveDocument {
    /// Execute solid bucket fill using `misa_rin_engine::api::bucket_fill::flood_fill_patch_with_pattern`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_bucket_fill(
        &mut self,
        start_x: i32,
        start_y: i32,
        fill_color_argb: u32,
        tolerance: i32,
        fill_gap: i32,
        antialias_level: i32,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
        history_limit: usize,
    ) -> bool {
        self.apply_bucket_fill_with_pattern(
            start_x,
            start_y,
            fill_color_argb,
            tolerance,
            fill_gap,
            antialias_level,
            sample_all_layers,
            contiguous,
            swallow_color_line,
            swallow_mode,
            BucketPattern::SOLID,
            history_limit,
        )
    }

    /// Execute bucket fill with an optional procedural texture pattern (Solid / Screentone / MangaGrid).
    #[allow(clippy::too_many_arguments)]
    pub fn apply_bucket_fill_with_pattern(
        &mut self,
        start_x: i32,
        start_y: i32,
        fill_color_argb: u32,
        tolerance: i32,
        fill_gap: i32,
        antialias_level: i32,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
        pattern: BucketPattern,
        history_limit: usize,
    ) -> bool {
        let Some(idx) = self.selected_layer_index() else {
            return false;
        };
        if self.layers[idx].locked {
            return false;
        }
        let is_3d_layer = self.layers[idx].scene_3d.is_some();
        let layer_id = self.layers[idx].id.clone();
        if is_3d_layer {
            if self.layers[idx]
                .scene_3d
                .as_ref()
                .is_some_and(|s| s.missing_asset || s.asset.is_none())
            {
                return false;
            }
        }
        let swallow_colors = if swallow_color_line {
            Some(match swallow_mode {
                SwallowColorLineMode::All => vec![0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF],
                SwallowColorLineMode::Red => vec![0xFFFF_0000],
                SwallowColorLineMode::Green => vec![0xFF00_FF00],
                SwallowColorLineMode::Blue => vec![0xFF00_00FF],
            })
        } else {
            None
        };

        // 3D 图层无 2D 选区时，直接在 UV 自绘贴图空间执行泛洪填充，
        // 让整颗模型（正面/侧面/背面/耳朵/脖子）零接缝全覆盖换肤，且避免被 3D 光照阴影打断。
        if is_3d_layer && self.selection_mask.is_none() {
            let doc_w = self.width;
            let doc_h = self.height;
            if start_x < 0 || start_y < 0 || (start_x as u32) >= doc_w || (start_y as u32) >= doc_h
            {
                return false;
            }
            let uv_fill_prep = {
                let Some(s3d) = self.layers[idx].scene_3d.as_deref_mut() else {
                    return false;
                };
                if s3d
                    .gbuffer
                    .as_ref()
                    .is_none_or(|g| g.surface.primitives.is_empty())
                {
                    let _ = s3d.render_full(doc_w, doc_h);
                }
                let Some(gb) = s3d.gbuffer.as_ref() else {
                    return false;
                };
                let hit_uv = gb.get(start_x as u32, start_y as u32).and_then(|g| {
                    if g.hit == 0 {
                        return None;
                    }
                    if g.is_outline == 0 {
                        return Some((g.u, g.v));
                    }
                    // 恰好点在描边像素上：在 3x3 邻域找最近的模型表面像素
                    let mut best: Option<(i32, f32, f32)> = None;
                    for dy in -1..=1i32 {
                        for dx in -1..=1i32 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = start_x + dx;
                            let ny = start_y + dy;
                            if nx < 0 || ny < 0 {
                                continue;
                            }
                            if let Some(ng) = gb.get(nx as u32, ny as u32) {
                                if ng.hit != 0 && ng.is_outline == 0 {
                                    let dist2 = dx * dx + dy * dy;
                                    if best.is_none_or(|(bd, _, _)| dist2 < bd) {
                                        best = Some((dist2, ng.u, ng.v));
                                    }
                                }
                            }
                        }
                    }
                    best.map(|(_, u, v)| (u, v))
                });
                let Some((hit_u, hit_v)) = hit_uv else {
                    return false;
                };
                let Some(sub_idx) = s3d.active_sublayer_index() else {
                    return false;
                };
                let paint_w = s3d.paint_width;
                let paint_h = s3d.paint_height;
                if paint_w == 0 || paint_h == 0 {
                    return false;
                }
                // 与 scene3d::sample_argb_bilinear_premul 完全一致的 UV 坐标换算
                let uu = hit_u.rem_euclid(1.0);
                let vv = hit_v.rem_euclid(1.0);
                let uv_x = (uu * (paint_w - 1).max(1) as f32)
                    .round()
                    .clamp(0.0, (paint_w - 1) as f32) as i32;
                let uv_y = (vv * (paint_h - 1).max(1) as f32)
                    .round()
                    .clamp(0.0, (paint_h - 1) as f32) as i32;
                let sublayer_pixels = (*s3d.paint_layers[sub_idx].pixels).clone();
                let sample_pixels = if sample_all_layers {
                    Some((*s3d.composited_paint).clone())
                } else {
                    None
                };
                (
                    sub_idx,
                    paint_w,
                    paint_h,
                    uv_x,
                    uv_y,
                    sublayer_pixels,
                    sample_pixels,
                )
            };

            let (sub_idx, paint_w, paint_h, uv_x, uv_y, sublayer_pixels, sample_pixels) =
                uv_fill_prep;
            let patch = flood_fill_patch_with_pattern(
                paint_w as i32,
                paint_h as i32,
                sublayer_pixels,
                sample_pixels,
                uv_x,
                uv_y,
                fill_color_argb,
                None,
                contiguous,
                tolerance.clamp(0, 255),
                fill_gap.clamp(0, 64),
                None,
                swallow_colors,
                antialias_level.clamp(0, 9),
                pattern,
            );
            if patch.width <= 0 || patch.height <= 0 || patch.pixels.is_empty() {
                return false;
            }
            let alpha_lock = self.layers[idx].alpha_lock;
            let pw = paint_w as usize;
            let ph = paint_h as usize;
            if alpha_lock {
                let cur_uv = self.layers[idx]
                    .scene_3d
                    .as_deref()
                    .map(|s| s.paint_layers[sub_idx].pixels.as_slice())
                    .unwrap_or(&[]);
                let mut would_change = false;
                'alpha_check: for py in 0..patch.height as usize {
                    let cy = patch.top + py as i32;
                    if cy < 0 || cy >= ph as i32 {
                        continue;
                    }
                    for px in 0..patch.width as usize {
                        let cx = patch.left + px as i32;
                        if cx < 0 || cx >= pw as i32 {
                            continue;
                        }
                        let di = (cy as usize) * pw + (cx as usize);
                        let dst = cur_uv[di];
                        let dst_a = dst & 0xFF00_0000;
                        if dst_a == 0 {
                            continue;
                        }
                        let src = patch.pixels[py * (patch.width as usize) + px];
                        let next = if (src >> 24) == 0 {
                            dst
                        } else {
                            dst_a | (src & 0x00FF_FFFF)
                        };
                        if next != dst {
                            would_change = true;
                            break 'alpha_check;
                        }
                    }
                }
                if !would_change {
                    return false;
                }
            }

            self.push_undo(history_limit);
            if let Some(s3d) = self.layers[idx].scene_3d.as_deref_mut() {
                let dst_uv = Arc::make_mut(&mut s3d.paint_layers[sub_idx].pixels);
                for py in 0..patch.height as usize {
                    let cy = patch.top + py as i32;
                    if cy < 0 || cy >= ph as i32 {
                        continue;
                    }
                    for px in 0..patch.width as usize {
                        let cx = patch.left + px as i32;
                        if cx < 0 || cx >= pw as i32 {
                            continue;
                        }
                        let di = (cy as usize) * pw + (cx as usize);
                        let src = patch.pixels[py * (patch.width as usize) + px];
                        if alpha_lock {
                            let dst_a = dst_uv[di] & 0xFF00_0000;
                            if dst_a == 0 {
                                continue;
                            }
                            if (src >> 24) != 0 {
                                dst_uv[di] = dst_a | (src & 0x00FF_FFFF);
                            }
                        } else {
                            dst_uv[di] = src;
                        }
                    }
                }
            }
            self.layers[idx].overflow = None;
            return self.recomposite_3d_layer_paint(&layer_id, true);
        }

        let sample_pixels = if sample_all_layers {
            Some(self.composite_argb())
        } else if is_3d_layer {
            // 3D 图层在存在 2D 选区时走代理投影路径，基于激活自绘子层的无光照投影判定边界
            let w = self.width;
            let h = self.height;
            let mut unlit = vec![0u32; (w as usize).saturating_mul(h as usize)];
            if let Some(s3d) = self.layers[idx].scene_3d.as_deref_mut() {
                if s3d
                    .gbuffer
                    .as_ref()
                    .is_none_or(|g| g.surface.primitives.is_empty())
                {
                    let _ = s3d.render_full(w, h);
                }
                if let (Some(gb), Some(sub_idx)) =
                    (s3d.gbuffer.as_ref(), s3d.active_sublayer_index())
                {
                    project_paint_sublayer_unlit_to_canvas(
                        gb,
                        s3d.paint_layers[sub_idx].pixels.as_slice(),
                        s3d.paint_width,
                        s3d.paint_height,
                        &mut unlit,
                    );
                }
            }
            Some(unlit)
        } else {
            None
        };

        let is_erase = (fill_color_argb >> 24) == 0;
        let alpha_lock = self.layers[idx].alpha_lock;
        if alpha_lock && is_erase {
            return false;
        }
        if is_3d_layer {
            let mode = if is_erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        }

        let pattern_is_solid = pattern.is_solid();
        let patch = flood_fill_patch_with_pattern(
            self.width as i32,
            self.height as i32,
            self.layers[idx].pixels.to_vec(),
            sample_pixels,
            start_x,
            start_y,
            fill_color_argb,
            None,
            contiguous,
            tolerance.clamp(0, 255),
            fill_gap.clamp(0, 64),
            self.selection_mask.as_deref().map(|m| m.to_vec()),
            swallow_colors,
            antialias_level.clamp(0, 9),
            pattern,
        );
        if patch.width <= 0 || patch.height <= 0 || patch.pixels.is_empty() {
            if is_3d_layer {
                self.cancel_3d_stroke_proxy(&layer_id);
            }
            return false;
        }
        let w = self.width as usize;
        let selection = self
            .selection_mask
            .as_deref()
            .filter(|mask| mask.len() == self.layers[idx].pixels.len());
        if alpha_lock {
            let cur_pixels = self.layers[idx].pixels.as_slice();
            let mut would_change = false;
            'alpha_check: for py in 0..patch.height as usize {
                let cy = patch.top + py as i32;
                if cy < 0 || cy >= self.height as i32 {
                    continue;
                }
                for px in 0..patch.width as usize {
                    let cx = patch.left + px as i32;
                    if cx < 0 || cx >= self.width as i32 {
                        continue;
                    }
                    let i = cy as usize * w + cx as usize;
                    let dst = cur_pixels[i];
                    let dst_a = dst & 0xFF00_0000;
                    if dst_a == 0 {
                        continue;
                    }
                    let src = patch.pixels[py * patch.width as usize + px];
                    let locked = if (src >> 24) == 0 {
                        dst
                    } else {
                        dst_a | (src & 0x00FF_FFFF)
                    };
                    let next = match selection {
                        Some(mask) => mix_selected_argb(dst, locked, mask[i]),
                        None => locked,
                    };
                    if next != dst {
                        would_change = true;
                        break 'alpha_check;
                    }
                }
            }
            if !would_change {
                if is_3d_layer {
                    self.cancel_3d_stroke_proxy(&layer_id);
                }
                return false;
            }
        }
        let preserve_ink = !is_3d_layer && self.layers[idx].transform_source.is_some();
        if preserve_ink {
            self.begin_tile_undo(&layer_id, history_limit);
            self.record_tile_undo_rect(
                &layer_id,
                patch.left,
                patch.top,
                patch.left + patch.width,
                patch.top + patch.height,
            );
            if contiguous
                && pattern_is_solid
                && !sample_all_layers
                && !alpha_lock
                && !swallow_color_line
                && fill_gap == 0
                && antialias_level == 0
                && self.selection_mask.is_none()
                && let Some(rec) = &mut self.tile_undo_recorder
            {
                rec.capture.flood_from = self.layers[idx]
                    .pixels
                    .get(start_y as usize * w + start_x as usize)
                    .copied();
            }
        } else if !is_3d_layer {
            self.push_undo(history_limit);
        }
        let dst_pixels = self.layers[idx].pixels_mut();
        // Flood connectivity uses nonzero membership. Apply coverage once,
        // after any expansion or antialiasing of the fill.
        let selection = self
            .selection_mask
            .as_deref()
            .filter(|mask| mask.len() == dst_pixels.len());
        for py in 0..patch.height as usize {
            let cy = patch.top + py as i32;
            if cy < 0 || cy >= self.height as i32 {
                continue;
            }
            for px in 0..patch.width as usize {
                let cx = patch.left + px as i32;
                if cx < 0 || cx >= self.width as i32 {
                    continue;
                }
                let i = cy as usize * w + cx as usize;
                let fill = patch.pixels[py * patch.width as usize + px];
                let fill = if alpha_lock {
                    let dst = dst_pixels[i];
                    let dst_a = dst & 0xFF00_0000;
                    if dst_a == 0 || (fill >> 24) == 0 {
                        dst
                    } else {
                        dst_a | (fill & 0x00FF_FFFF)
                    }
                } else {
                    fill
                };
                dst_pixels[i] = match selection {
                    Some(mask) => mix_selected_argb(dst_pixels[i], fill, mask[i]),
                    None => fill,
                };
            }
        }
        if is_3d_layer {
            let px0 = patch.left.max(0) as u32;
            let py0 = patch.top.max(0) as u32;
            let px1 = (patch.left + patch.width).clamp(0, self.width as i32) as u32;
            let py1 = (patch.top + patch.height).clamp(0, self.height as i32) as u32;
            let dirty = if px0 < px1 && py0 < py1 {
                Some((px0, py0, px1 - px0, py1 - py0))
            } else {
                None
            };
            return self.commit_3d_stroke_proxy(&layer_id, dirty, history_limit);
        }
        if preserve_ink {
            self.commit_tile_undo(history_limit);
        }
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        self.mark_changed_rect(
            patch.left,
            patch.top,
            patch.left + patch.width,
            patch.top + patch.height,
            true,
        );
        true
    }

    /// Phase 1 of Plan B interactive bucket fill: lock flood-fill connectivity region on the
    /// active regular raster layer, zero-copy backup original pixels, and render the initial preview.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_locked_bucket_preview(
        &mut self,
        start_x: i32,
        start_y: i32,
        fill_color_argb: u32,
        tolerance: i32,
        fill_gap: i32,
        antialias_level: i32,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
        pattern: BucketPattern,
    ) -> Option<DocumentBucketPreview> {
        let idx = self.selected_layer_index()?;
        let layer = &self.layers[idx];
        if layer.is_group
            || self.is_effective_locked(idx)
            || layer.text.is_some()
            || layer.scene_3d.is_some()
        {
            return None;
        }
        let alpha_lock = layer.alpha_lock;
        let is_erase = (fill_color_argb >> 24) == 0;
        if alpha_lock && is_erase {
            return None;
        }
        if start_x < 0
            || start_y < 0
            || (start_x as u32) >= self.width
            || (start_y as u32) >= self.height
        {
            return None;
        }

        let layer_id = layer.id.clone();
        let original_pixels = Arc::clone(&*layer.pixels);
        let original_overflow = layer.overflow.clone();
        let original_content_bbox = layer.content_bbox;
        let original_content_bbox_dirty = layer.content_bbox_dirty;

        let sample_pixels = if sample_all_layers {
            Some(self.composite_argb())
        } else {
            None
        };
        let swallow_colors = if swallow_color_line {
            Some(match swallow_mode {
                SwallowColorLineMode::All => vec![0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF],
                SwallowColorLineMode::Red => vec![0xFFFF_0000],
                SwallowColorLineMode::Green => vec![0xFF00_FF00],
                SwallowColorLineMode::Blue => vec![0xFF00_00FF],
            })
        } else {
            None
        };

        let region = compute_locked_bucket_region(
            self.width as i32,
            self.height as i32,
            original_pixels.as_ref().clone(),
            sample_pixels,
            start_x,
            start_y,
            fill_color_argb,
            None,
            contiguous,
            tolerance.clamp(0, 255),
            fill_gap.clamp(0, 64),
            self.selection_mask.as_deref().map(|m| m.to_vec()),
            swallow_colors,
            antialias_level.clamp(0, 9),
            pattern.clone(),
        )?;

        let mut preview = DocumentBucketPreview {
            layer_id,
            region,
            original_pixels,
            original_overflow,
            original_content_bbox,
            original_content_bbox_dirty,
            alpha_lock,
            has_visible_change: false,
        };
        self.update_locked_bucket_preview(&mut preview, fill_color_argb, pattern);
        Some(preview)
    }

    /// Phase 2 of Plan B interactive bucket fill: restore only `region.bounds()` from `original_pixels`
    /// and re-shade with the updated pattern/angle/tile_size in place (no full-canvas allocations).
    pub fn update_locked_bucket_preview(
        &mut self,
        preview: &mut DocumentBucketPreview,
        fill_color_argb: u32,
        pattern: BucketPattern,
    ) -> bool {
        let Some(idx) = self.layer_index(&preview.layer_id) else {
            return false;
        };
        let bounds = preview.region.bounds();
        if bounds.width <= 0 || bounds.height <= 0 {
            return false;
        }
        let Some((bx0, by0, bx1, by1)) = clip_canvas_rect(
            self.width,
            self.height,
            bounds.left,
            bounds.top,
            bounds.left.saturating_add(bounds.width),
            bounds.top.saturating_add(bounds.height),
        ) else {
            return false;
        };

        let w = self.width as usize;
        let h = self.height as usize;
        let orig = preview.original_pixels.as_slice();
        if orig.len() < w.saturating_mul(h) {
            return false;
        }

        let patch = preview.region.render_patch(fill_color_argb, pattern);
        let alpha_lock = preview.alpha_lock;
        let selection = self
            .selection_mask
            .as_deref()
            .filter(|mask| mask.len() == w.saturating_mul(h));

        let dst_pixels = self.layers[idx].pixels_mut();
        if dst_pixels.len() < w.saturating_mul(h) {
            return false;
        }

        // Restore only the locked region bounding box from the untouched baseline pixels.
        let copy_w = (bx1 - bx0) as usize;
        for cy in by0..by1 {
            let row_start = (cy as usize) * w + (bx0 as usize);
            dst_pixels[row_start..row_start + copy_w]
                .copy_from_slice(&orig[row_start..row_start + copy_w]);
        }

        let mut any_changed = false;
        if let Some(patch) = patch {
            let pw = patch.width.max(0) as usize;
            let ph = patch.height.max(0) as usize;
            if pw > 0 && ph > 0 && patch.pixels.len() >= pw.saturating_mul(ph) {
                for py in 0..ph {
                    let cy = patch.top + py as i32;
                    if cy < 0 || cy >= self.height as i32 {
                        continue;
                    }
                    let row_off = (cy as usize) * w;
                    let patch_row = py * pw;
                    for px in 0..pw {
                        let cx = patch.left + px as i32;
                        if cx < 0 || cx >= self.width as i32 {
                            continue;
                        }
                        let i = row_off + cx as usize;
                        let base_px = orig[i];
                        let raw_fill = patch.pixels[patch_row + px];
                        let fill = if alpha_lock {
                            let dst_a = base_px & 0xFF00_0000;
                            if dst_a == 0 || (raw_fill >> 24) == 0 {
                                base_px
                            } else {
                                dst_a | (raw_fill & 0x00FF_FFFF)
                            }
                        } else {
                            raw_fill
                        };
                        let next = match selection {
                            Some(mask) => mix_selected_argb(base_px, fill, mask[i]),
                            None => fill,
                        };
                        if next != base_px {
                            any_changed = true;
                        }
                        dst_pixels[i] = next;
                    }
                }
            }
        }

        preview.has_visible_change = any_changed;
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        self.mark_changed_rect(bx0, by0, bx1, by1, false);
        true
    }

    /// Phase 3a of Plan B interactive bucket fill: commit preview into a single Undo step.
    /// If no pixels visibly changed, restores cleanly without pushing history or dirtying the doc.
    pub fn commit_locked_bucket_preview(
        &mut self,
        preview: DocumentBucketPreview,
        history_limit: usize,
    ) -> bool {
        if !preview.has_visible_change {
            self.cancel_locked_bucket_preview(preview);
            return false;
        }
        let Some(idx) = self.layer_index(&preview.layer_id) else {
            return false;
        };
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let mut pre_snap = self.capture_snapshot();
        if let Some(layer_hist) = pre_snap
            .layers
            .iter_mut()
            .find(|l| l.id == preview.layer_id)
        {
            layer_hist.pixels = LayerPixels::from(Arc::clone(&preview.original_pixels));
            layer_hist.overflow = preview.original_overflow.clone();
        }
        self.push_history_entry(HistoryEntry::Full(pre_snap), history_limit);

        let bounds = preview.region.bounds();
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        self.mark_changed_rect(
            bounds.left,
            bounds.top,
            bounds.left.saturating_add(bounds.width),
            bounds.top.saturating_add(bounds.height),
            true,
        );
        self.sync_dirty_from_revision();
        true
    }

    /// Phase 3b of Plan B interactive bucket fill: restore untouched pixels without touching Undo/Redo.
    pub fn cancel_locked_bucket_preview(&mut self, preview: DocumentBucketPreview) -> bool {
        let Some(idx) = self.layer_index(&preview.layer_id) else {
            return false;
        };
        let bounds = preview.region.bounds();
        self.layers[idx].set_pixels_arc(preview.original_pixels);
        self.layers[idx].overflow = preview.original_overflow;
        self.layers[idx].content_bbox = preview.original_content_bbox;
        self.layers[idx].content_bbox_dirty = preview.original_content_bbox_dirty;
        self.layers[idx].thumb_dirty = true;
        self.mark_changed_rect(
            bounds.left,
            bounds.top,
            bounds.left.saturating_add(bounds.width),
            bounds.top.saturating_add(bounds.height),
            false,
        );
        self.sync_dirty_from_revision();
        true
    }

    /// Draw a shape (`rectangle` / `ellipse` / `triangle` / `line`, filled or stroked).
    #[allow(clippy::too_many_arguments)]
    pub fn apply_shape(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
        start: Point2,
        end: Point2,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        shift_constrained: bool,
        history_limit: usize,
    ) -> bool {
        let Some((layer_id, is_3d_layer, missing_3d)) = self
            .selected_layer()
            .filter(|l| !l.locked && l.text.is_none())
            .map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        let creative_variant = match variant {
            ShapeVariant::Rectangle => ShapeToolVariant::Rectangle,
            ShapeVariant::Ellipse => ShapeToolVariant::Ellipse,
            ShapeVariant::Triangle => ShapeToolVariant::Triangle,
            ShapeVariant::Line => ShapeToolVariant::Line,
        };
        let effective_end = if shift_constrained {
            ShapeGenerator::apply_shift_constraint(start, end, creative_variant)
        } else {
            end
        };
        let check_pts =
            ShapeGenerator::build_stroke_points(start, effective_end, creative_variant, false);
        if check_pts.len() < 2 {
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        if filled && variant != ShapeVariant::Line {
            let poly =
                ShapeGenerator::build_fill_polygon(start, effective_end, creative_variant, false);
            if poly.len() >= 3 {
                let mut verts = Vec::with_capacity(poly.len() * 2);
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for p in poly {
                    min_x = min_x.min(p.x);
                    min_y = min_y.min(p.y);
                    max_x = max_x.max(p.x);
                    max_y = max_y.max(p.y);
                    verts.push(p.x as f32);
                    verts.push(p.y as f32);
                }
                if let Some(idx) = self.layer_index(&layer_id) {
                    let pad = (stroke_width * 0.5).ceil() as i32 + 4;
                    let clipped = if min_x <= max_x && min_y <= max_y {
                        self.clip_rect_to_active_selection(
                            min_x.floor() as i32 - pad,
                            min_y.floor() as i32 - pad,
                            max_x.ceil() as i32 + pad + 1,
                            max_y.ceil() as i32 + pad + 1,
                        )
                    } else {
                        None
                    };
                    let Some((ux0, uy0, ux1, uy1)) = clipped else {
                        if is_3d_layer {
                            self.cancel_3d_stroke_proxy(&layer_id);
                        } else {
                            self.tile_undo_recorder = None;
                        }
                        return false;
                    };
                    if !is_3d_layer {
                        self.record_tile_undo_rect(&layer_id, ux0, uy0, ux1, uy1);
                    }
                    let w = self.width;
                    let h = self.height;
                    let (sel_ptr, sel_len) = match self.selection_mask.as_deref() {
                        Some(mask) => (mask.as_ptr(), mask.len()),
                        None => (std::ptr::null(), 0),
                    };
                    let ok = {
                        let pixels = self.layers[idx].pixels_mut();
                        cpu_brush_fill_polygon(
                            pixels.as_mut_ptr(),
                            pixels.len(),
                            w,
                            h,
                            verts.as_ptr(),
                            verts.len(),
                            (stroke_width * 0.5).max(0.5) as f32,
                            color_argb,
                            preset.antialias_level.clamp(0, 9) as u32,
                            (1.0 - preset.hardness).clamp(0.0, 1.0) as f32,
                            u8::from(erase),
                            sel_ptr,
                            sel_len,
                        ) != 0
                    };
                    if is_3d_layer {
                        if ok {
                            return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
                        } else {
                            self.cancel_3d_stroke_proxy(&layer_id);
                            return false;
                        }
                    }
                    self.layers[idx].overflow = None;
                    self.layers[idx].thumb_dirty = true;
                    if ok {
                        let _ = self.commit_tile_undo(history_limit);
                        self.mark_layer_changed_rect(&layer_id, ux0, uy0, ux1, uy1, true);
                    } else {
                        self.tile_undo_recorder = None;
                    }
                    return ok;
                }
            }
        }
        let max_seg = (stroke_width * 0.5).clamp(2.0, 6.0);
        let pts = ShapeGenerator::densify_polyline(&check_pts, max_seg);
        let radius = (stroke_width * 0.5).max(0.5) as f32;
        let params = BrushDrawParams::from_preset(preset);
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        for (i, seg) in pts.windows(2).enumerate() {
            if params.scatter == 0. {
                self.record_ink_segment(&layer_id, seg[0], seg[1], radius, radius, None);
            }
            cpu_brush_sample_segment_points_with_residual(
                &mut batch,
                seg[0].x as f32,
                seg[0].y as f32,
                seg[1].x as f32,
                seg[1].y as f32,
                radius,
                radius,
                params.shape,
                i == 0,
                params.random_rotation,
                params.smooth_rotation,
                (i as u32).wrapping_add(1),
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                None,
                &mut residual,
            );
        }
        let drew =
            self.draw_brush_points_with_hollow(&layer_id, &batch, color_argb, params, erase, None);
        if is_3d_layer {
            if drew {
                return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
            } else {
                self.cancel_3d_stroke_proxy(&layer_id);
                return false;
            }
        }
        self.commit_tile_undo(history_limit) && drew
    }

    /// Stroke the active CurvePenPath onto the selected layer.
    pub fn commit_curve_pen(
        &mut self,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if self.curve_pen.len() < 2 {
            self.curve_pen.clear();
            return false;
        }
        let Some((layer_id, is_3d_layer, missing_3d)) =
            self.selected_layer().filter(|l| !l.locked).map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        let bounds = CanvasBounds::new(self.width as f64, self.height as f64);
        let sampled = self.curve_pen.sample_path(Some(bounds));
        if sampled.len() < 2 {
            self.curve_pen.clear();
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        let base_r = (stroke_width * 0.5).max(0.5);
        let params = BrushDrawParams::from_preset(preset);
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        for (i, pair) in sampled.windows(2).enumerate() {
            let r0 = (base_r * pair[0].pressure.clamp(0.0, 1.0)).max(0.02) as f32;
            let r1 = (base_r * pair[1].pressure.clamp(0.0, 1.0)).max(0.02) as f32;
            if params.scatter == 0. {
                self.record_ink_segment(
                    &layer_id,
                    pair[0].position,
                    pair[1].position,
                    r0,
                    r1,
                    None,
                );
            }
            cpu_brush_sample_segment_points_with_residual(
                &mut batch,
                pair[0].position.x as f32,
                pair[0].position.y as f32,
                pair[1].position.x as f32,
                pair[1].position.y as f32,
                r0,
                r1,
                params.shape,
                i == 0,
                params.random_rotation,
                params.smooth_rotation,
                (i as u32).wrapping_add(1),
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                None,
                &mut residual,
            );
        }
        let drew =
            self.draw_brush_points_with_hollow(&layer_id, &batch, color_argb, params, erase, None);
        self.curve_pen.clear();
        if is_3d_layer {
            if drew {
                return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
            } else {
                self.cancel_3d_stroke_proxy(&layer_id);
                return false;
            }
        }
        self.commit_tile_undo(history_limit) && drew
    }

    /// Stroke the active Photoshop-style VectorPen cubic Bézier path onto the selected layer.
    pub fn stroke_vector_pen_path(
        &mut self,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if self.vector_pen.anchors.len() < 2 {
            return false;
        }
        let step = (stroke_width * 0.25).clamp(1.0, 3.0);
        let pts = self.vector_pen.sample_path_points(step);
        self.stroke_polyline_points(&pts, stroke_width, color_argb, preset, erase, history_limit)
    }

    /// Stroke an arbitrary sampled polyline onto the selected layer (shared by VectorPen and Actions replay).
    pub fn stroke_polyline_points(
        &mut self,
        pts: &[Point2],
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if pts.len() < 2 {
            return false;
        }
        let Some((layer_id, is_3d_layer, missing_3d)) = self
            .selected_layer()
            .filter(|l| !l.locked && l.text.is_none())
            .map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        let radius = (stroke_width * 0.5).max(0.5) as f32;
        let params = BrushDrawParams::from_preset(preset);
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        for (i, seg) in pts.windows(2).enumerate() {
            if params.scatter == 0. {
                self.record_ink_segment(&layer_id, seg[0], seg[1], radius, radius, None);
            }
            cpu_brush_sample_segment_points_with_residual(
                &mut batch,
                seg[0].x as f32,
                seg[0].y as f32,
                seg[1].x as f32,
                seg[1].y as f32,
                radius,
                radius,
                params.shape,
                i == 0,
                params.random_rotation,
                params.smooth_rotation,
                (i as u32).wrapping_add(1),
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                None,
                &mut residual,
            );
        }
        let drew =
            self.draw_brush_points_with_hollow(&layer_id, &batch, color_argb, params, erase, None);
        if is_3d_layer {
            if drew {
                return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
            } else {
                self.cancel_3d_stroke_proxy(&layer_id);
                return false;
            }
        }
        self.commit_tile_undo(history_limit) && drew
    }

    /// Fill the active Photoshop-style VectorPen cubic Bézier path onto the selected layer.
    pub fn fill_vector_pen_path(
        &mut self,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if self.vector_pen.anchors.len() < 3 {
            return false;
        }
        let mut temp = self.vector_pen.clone();
        temp.closed = true;
        let poly = temp.sample_path_points(1.5);
        self.fill_polygon_points(
            &poly,
            stroke_width,
            color_argb,
            preset,
            erase,
            history_limit,
        )
    }

    /// Fill an arbitrary sampled polygon onto the selected layer (shared by VectorPen and Actions replay).
    pub fn fill_polygon_points(
        &mut self,
        poly: &[Point2],
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if poly.len() < 3 {
            return false;
        }
        let Some((layer_id, is_3d_layer, missing_3d)) = self
            .selected_layer()
            .filter(|l| !l.locked && l.text.is_none())
            .map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        let mut verts = Vec::with_capacity(poly.len() * 2);
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in poly {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
            verts.push(p.x as f32);
            verts.push(p.y as f32);
        }
        if let Some(idx) = self.layer_index(&layer_id) {
            let pad = (stroke_width * 0.5).ceil() as i32 + 4;
            let clipped = if min_x <= max_x && min_y <= max_y {
                self.clip_rect_to_active_selection(
                    min_x.floor() as i32 - pad,
                    min_y.floor() as i32 - pad,
                    max_x.ceil() as i32 + pad + 1,
                    max_y.ceil() as i32 + pad + 1,
                )
            } else {
                None
            };
            let Some((ux0, uy0, ux1, uy1)) = clipped else {
                if is_3d_layer {
                    self.cancel_3d_stroke_proxy(&layer_id);
                } else {
                    self.tile_undo_recorder = None;
                }
                return false;
            };
            if !is_3d_layer {
                self.record_tile_undo_rect(&layer_id, ux0, uy0, ux1, uy1);
            }
            let w = self.width;
            let h = self.height;
            let (sel_ptr, sel_len) = match self.selection_mask.as_deref() {
                Some(mask) => (mask.as_ptr(), mask.len()),
                None => (std::ptr::null(), 0),
            };
            let ok = {
                let pixels = self.layers[idx].pixels_mut();
                cpu_brush_fill_polygon(
                    pixels.as_mut_ptr(),
                    pixels.len(),
                    w,
                    h,
                    verts.as_ptr(),
                    verts.len(),
                    (stroke_width * 0.5).max(0.5) as f32,
                    color_argb,
                    preset.antialias_level.clamp(0, 9) as u32,
                    (1.0 - preset.hardness).clamp(0.0, 1.0) as f32,
                    u8::from(erase),
                    sel_ptr,
                    sel_len,
                ) != 0
            };
            if is_3d_layer {
                if ok {
                    return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
                } else {
                    self.cancel_3d_stroke_proxy(&layer_id);
                    return false;
                }
            }
            self.layers[idx].overflow = None;
            self.layers[idx].thumb_dirty = true;
            if ok {
                let _ = self.commit_tile_undo(history_limit);
                self.mark_layer_changed_rect(&layer_id, ux0, uy0, ux1, uy1, true);
            } else {
                self.tile_undo_recorder = None;
            }
            return ok;
        }
        self.tile_undo_recorder = None;
        false
    }

    pub fn curve_pen_add(&mut self, x: f64, y: f64, pressure: f64) {
        self.curve_pen.add_point(CurveControlPoint::with_pressure(
            Point2::new(x, y),
            pressure,
        ));
        self.mark_overlay_changed();
    }

    /// Number of active curve-pen points for UI enablement (Escape / disconnect button).
    /// Interactive `CurvePen` strokes each quadratic segment immediately on pointer-up
    /// without populating legacy `curve_pen` (`CatmullRom`), so report active anchor state.
    pub fn active_curve_point_count(&self) -> i64 {
        if !self.curve_pen.is_empty() {
            self.curve_pen.len() as i64
        } else if self.curve_pen_state.placing_segment {
            2
        } else if self.curve_pen_state.anchor.is_some() {
            1
        } else {
            0
        }
    }
}

/// Intersect pixel-centre scanlines with a closed path, using even-odd winding.
/// Selection and fill share the geometry but have different rounding rules.
pub(super) fn polygon_spans(
    points: &[Point2],
    rows: impl Iterator<Item = usize>,
    mut emit: impl FnMut(usize, f64, f64),
) {
    let n = points.len();
    let mut intersections = Vec::with_capacity(n);

    for y in rows {
        let sy = y as f64 + 0.5;
        intersections.clear();
        for i in 0..n {
            let a = points[i];
            let b = points[(i + 1) % n];
            if (a.y <= sy && b.y > sy) || (b.y <= sy && a.y > sy) {
                let t = (sy - a.y) / (b.y - a.y);
                intersections.push(a.x + t * (b.x - a.x));
            }
        }
        if intersections.len() < 2 {
            continue;
        }
        intersections.sort_by(|a, b| a.total_cmp(b));
        for pair in intersections.chunks_exact(2) {
            emit(y, pair[0], pair[1]);
        }
    }
}
