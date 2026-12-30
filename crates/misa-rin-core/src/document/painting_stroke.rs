//! Direct brush stamp, segment, dab, smudge, and polyline stroke rasterization.

use super::*;

impl LiveDocument {
    /// Return the active selection mask and its cached bounding rectangle `[x0, x1) × [y0, y1)`
    /// when a non-empty selection is active, `Some(None)` when a selection mask exists but has no
    /// selected pixels, or `None` when no selection is active.
    pub(super) fn active_selection_clip_info(
        &self,
    ) -> Option<Option<(&[u8], (i32, i32, i32, i32))>> {
        let mask = self.selection_mask.as_deref()?;
        let canvas_len = (self.width as usize).saturating_mul(self.height as usize);
        if mask.len() < canvas_len {
            return Some(None);
        }
        let state = self.selection_state();
        if !state.has_selection {
            return Some(None);
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let sx0 = (state.bounds_x as i32).clamp(0, w);
        let sy0 = (state.bounds_y as i32).clamp(0, h);
        let sx1 = ((state.bounds_x + state.bounds_w) as i32).clamp(0, w);
        let sy1 = ((state.bounds_y + state.bounds_h) as i32).clamp(0, h);
        if sx0 >= sx1 || sy0 >= sy1 {
            return Some(None);
        }
        Some(Some((mask.as_slice(), (sx0, sy0, sx1, sy1))))
    }

    /// Clip `[rx0, rx1) × [ry0, ry1)` against `selection_mask` (when active) and return the
    /// tightened bounding rect containing at least one selected pixel (`mask[i] != 0`), or `None`
    /// if no pixel inside the rect is selected.
    pub(super) fn clip_rect_to_selection_info(
        canvas_w: usize,
        canvas_h: usize,
        sel_info: Option<Option<(&[u8], (i32, i32, i32, i32))>>,
        rx0: i32,
        ry0: i32,
        rx1: i32,
        ry1: i32,
        existing_union: Option<(i32, i32, i32, i32)>,
    ) -> Option<(i32, i32, i32, i32)> {
        let w = canvas_w as i32;
        let h = canvas_h as i32;
        let cx0 = rx0.clamp(0, w);
        let cy0 = ry0.clamp(0, h);
        let cx1 = rx1.clamp(0, w);
        let cy1 = ry1.clamp(0, h);
        if cx0 >= cx1 || cy0 >= cy1 {
            return None;
        }
        let Some(active) = sel_info else {
            return Some((cx0, cy0, cx1, cy1));
        };
        let Some((mask, (sx0, sy0, sx1, sy1))) = active else {
            return None;
        };
        let ix0 = cx0.max(sx0);
        let iy0 = cy0.max(sy0);
        let ix1 = cx1.min(sx1);
        let iy1 = cy1.min(sy1);
        if ix0 >= ix1 || iy0 >= iy1 {
            return None;
        }
        if let Some((ux0, uy0, ux1, uy1)) = existing_union
            && ix0 >= ux0
            && iy0 >= uy0
            && ix1 <= ux1
            && iy1 <= uy1
        {
            return Some((ux0, uy0, ux1, uy1));
        }
        let mut min_x = ix1;
        let mut min_y = iy1;
        let mut max_x = ix0;
        let mut max_y = iy0;
        let mut any = false;
        for y in (iy0 as usize)..(iy1 as usize) {
            let row = &mask[y * canvas_w + (ix0 as usize)..y * canvas_w + (ix1 as usize)];
            if let Some(first) = row.iter().position(|&b| b != 0) {
                let last = row.iter().rposition(|&b| b != 0).unwrap_or(first);
                let gx0 = ix0 + first as i32;
                let gx1 = ix0 + last as i32 + 1;
                if !any {
                    min_y = y as i32;
                    min_x = gx0;
                    max_x = gx1;
                    any = true;
                } else {
                    if gx0 < min_x {
                        min_x = gx0;
                    }
                    if gx1 > max_x {
                        max_x = gx1;
                    }
                }
                max_y = y as i32 + 1;
            }
        }
        any.then_some((min_x, min_y, max_x, max_y))
    }

    pub(super) fn clip_rect_to_active_selection(
        &self,
        rx0: i32,
        ry0: i32,
        rx1: i32,
        ry1: i32,
    ) -> Option<(i32, i32, i32, i32)> {
        Self::clip_rect_to_selection_info(
            self.width as usize,
            self.height as usize,
            self.active_selection_clip_info(),
            rx0,
            ry0,
            rx1,
            ry1,
            None,
        )
    }

    pub fn draw_brush_stamp(
        &mut self,
        layer_id: &str,
        x: f32,
        y: f32,
        radius: f32,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_stamp_params(
            layer_id,
            x,
            y,
            radius,
            color_argb,
            BrushDrawParams::from_preset(preset),
            erase,
            custom_mask,
            seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_stamp_params(
        &mut self,
        layer_id: &str,
        x: f32,
        y: f32,
        radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_stamp_params_ex(
            layer_id,
            x,
            y,
            radius,
            color_argb,
            params,
            erase,
            custom_mask,
            seed,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_stamp_params_ex(
        &mut self,
        layer_id: &str,
        x: f32,
        y: f32,
        radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        let pt = cpu_brush_single_stamp_point(
            x,
            y,
            radius.max(0.02),
            params.shape,
            params.random_rotation,
            seed,
            params.rotation_jitter,
            params.snap_to_pixel,
            custom_mask.is_some(),
        );
        self.draw_brush_points_ex(
            layer_id,
            &[pt],
            color_argb,
            params,
            erase,
            custom_mask,
            assets,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_segment(
        &mut self,
        layer_id: &str,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        start_radius: f32,
        end_radius: f32,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        include_start: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_segment_params(
            layer_id,
            ax,
            ay,
            bx,
            by,
            start_radius,
            end_radius,
            color_argb,
            BrushDrawParams::from_preset(preset),
            erase,
            include_start,
            custom_mask,
            seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_segment_params(
        &mut self,
        layer_id: &str,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        start_radius: f32,
        end_radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        include_start: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_segment_params_ex(
            layer_id,
            ax,
            ay,
            bx,
            by,
            start_radius,
            end_radius,
            color_argb,
            params,
            erase,
            include_start,
            custom_mask,
            seed,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_segment_params_ex(
        &mut self,
        layer_id: &str,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        start_radius: f32,
        end_radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        include_start: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        let cm_dims = custom_mask.map(|(cw, ch, _)| (*cw, *ch));
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        cpu_brush_sample_segment_points_with_residual(
            &mut batch,
            ax,
            ay,
            bx,
            by,
            start_radius.max(0.02),
            end_radius.max(0.02),
            params.shape,
            include_start,
            params.random_rotation,
            params.smooth_rotation,
            seed,
            params.rotation_jitter,
            params.spacing,
            params.scatter,
            params.snap_to_pixel,
            cm_dims,
            &mut residual,
        );
        if batch.is_empty() {
            return true;
        }
        self.draw_brush_points_ex(
            layer_id,
            &batch,
            color_argb,
            params,
            erase,
            custom_mask,
            assets,
        )
    }

    /// Rasterize a batch of evaluated brush dabs using 16-bit Wash alpha-darken mode
    /// (when `params.paint_mode == Wash && !params.snap_to_pixel`) or BuildUp mode.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_dabs(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
    ) -> bool {
        self.draw_brush_dabs_ex(
            layer_id,
            dabs,
            color_argb,
            params,
            erase,
            custom_mask,
            None,
            BrushRenderAssets::default(),
        )
    }

    /// Extended brush dab rasterizer with per-dab HSV colors, 27 blend modes, Alpha Lock,
    /// Masked Brush dual tip, Pattern paper texture, `.gih` multi-frame tips, RGBA tips, and Color Smudge.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_dabs_ex(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        dab_colors: Option<&[u32]>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        self.draw_brush_dabs_ex_with_smudge(
            layer_id,
            dabs,
            color_argb,
            params,
            erase,
            custom_mask,
            dab_colors,
            assets,
            None,
        )
    }

    /// Extended brush dab rasterizer with optional persistent `SmudgeStrokeState` across batches.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_dabs_ex_with_smudge(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        dab_colors: Option<&[u32]>,
        assets: BrushRenderAssets<'_>,
        smudge_state: Option<&mut SmudgeStrokeState>,
    ) -> bool {
        if dabs.is_empty() {
            return false;
        }
        let Some(surface) = self.brush_surface(layer_id) else {
            return false;
        };
        if surface.layer(&self.layers).is_some_and(|l| l.locked) {
            return false;
        }
        let w = self.width;
        let h = self.height;
        let softness = params.softness();
        let sel_info = match surface {
            BrushSurface::Selection => None,
            BrushSurface::Layer(_) => self.active_selection_clip_info(),
        };

        let mut canvas_rect: Option<(i32, i32, i32, i32)> = None;
        let mut write_rect: Option<(i32, i32, i32, i32)> = None;
        for d in dabs {
            if !d.x.is_finite() || !d.y.is_finite() || !d.diameter.is_finite() || d.diameter <= 0.0
            {
                continue;
            }
            let r = (d.diameter * 0.5).max(0.5);
            // Wash, non-elliptical and smudge tips can feather beyond the preset's nominal softness.
            let fade = if d.hfade.is_finite() && d.vfade.is_finite() {
                softness.max((1.0 - d.hfade.min(d.vfade)).clamp(0.0, 1.0))
            } else {
                softness
            };
            let edge = 3.5f32.max(r * fade);
            let pad = r + edge + 2.0;
            let Some((px0, py0, px1, py1)) =
                clip_canvas_f32_bounds(w, h, d.x - pad, d.y - pad, d.x + pad, d.y + pad)
            else {
                continue;
            };
            canvas_rect = Some(match canvas_rect {
                Some((rx0, ry0, rx1, ry1)) => {
                    (rx0.min(px0), ry0.min(py0), rx1.max(px1), ry1.max(py1))
                }
                None => (px0, py0, px1, py1),
            });
            if let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                w as usize, h as usize, sel_info, px0, py0, px1, py1, write_rect,
            ) {
                write_rect = Some(match write_rect {
                    Some((ux0, uy0, ux1, uy1)) => {
                        (ux0.min(sx0), uy0.min(sy0), ux1.max(sx1), uy1.max(sy1))
                    }
                    None => (sx0, sy0, sx1, sy1),
                });
            }
        }
        let Some((ux0, uy0, ux1, uy1)) = write_rect else {
            return false;
        };
        let (rx0, ry0, rx1, ry1) = canvas_rect.unwrap_or((ux0, uy0, ux1, uy1));
        let effective_erase = erase || params.is_eraser;
        self.update_brush_target(layer_id);
        let alpha_lock = surface.layer(&self.layers).is_some_and(|l| l.alpha_lock);
        let extra_mask_slices: Vec<(u32, u32, &[u8])> = assets
            .extra_masks
            .map(|frames| {
                frames
                    .iter()
                    .map(|(fw, fh, data)| (*fw, *fh, data.as_slice()))
                    .collect()
            })
            .unwrap_or_default();
        let extras = params.to_render_extras(
            alpha_lock,
            effective_erase,
            assets,
            (!extra_mask_slices.is_empty()).then_some(extra_mask_slices.as_slice()),
        );
        self.record_tile_undo_rect(layer_id, ux0, uy0, ux1, uy1);

        if let Some(rec) = &mut self.tile_undo_recorder
            && rec.layer_id == layer_id
            && !layer_id.is_empty()
            && self.brush_preview.is_none()
        {
            let masked = custom_mask.is_some()
                || assets.rgba_tip.is_some()
                || !extra_mask_slices.is_empty()
                || alpha_lock
                || dab_colors.is_some();
            rec.capture.record(
                params,
                color_argb,
                effective_erase,
                masked,
                dabs.iter().map(transform::Capture::dab),
            );
        }

        let overlay_backdrop = if params.smudge_enabled && !effective_erase && params.smudge_overlay
        {
            // Freeze the same visible layers for this entire batch. Include a
            // one-texel halo for the bilinear neighbours at the brush edge.
            let x0 = rx0.saturating_sub(1).clamp(0, w as i32) as usize;
            let y0 = ry0.saturating_sub(1).clamp(0, h as i32) as usize;
            let x1 = rx1.saturating_add(1).clamp(0, w as i32) as usize;
            let y1 = ry1.saturating_add(1).clamp(0, h as i32) as usize;
            let patch = self.composite_argb_region(x0, y0, x1, y1);
            Some(move |x: usize, y: usize| patch[(y - y0) * (x1 - x0) + (x - x0)])
        } else {
            None
        };

        let cm = custom_mask.map(|(cw, ch, d)| (*cw, *ch, d.as_slice()));
        let sel = surface.clip(&self.selection_mask);
        let use_wash = params.use_wash_mode();

        let ok =
            if params.smudge_enabled && !effective_erase {
                let mut local_smudge = SmudgeStrokeState::default();
                let state_ref = smudge_state.unwrap_or(&mut local_smudge);
                let smudge_params = SmudgeBrushParams {
                    smudge_rate: params.smudge_rate,
                    color_rate: params.color_rate,
                    dulling: params.smudge_dulling,
                    overlay: params.smudge_overlay,
                };
                let pixels = surface.target(
                    &mut self.shared_brush,
                    &mut self.layers,
                    &mut self.selection_brush,
                    self.brush_preview.is_some(),
                );
                cpu_brush_draw_smudge_ex(
                    pixels,
                    w,
                    h,
                    dabs,
                    color_argb,
                    params.opacity,
                    params.shape,
                    params.antialias_level,
                    cm,
                    sel,
                    &extras,
                    smudge_params,
                    overlay_backdrop,
                    state_ref,
                )
            } else if use_wash {
                if self.tile_undo_recorder.as_ref().is_some_and(|rec| {
                    rec.layer_id == layer_id && rec.width == w && rec.height == h
                }) {
                    let rec = self.tile_undo_recorder.as_mut().unwrap();
                    rec.ensure_wash_alpha16_tiles();
                    let pixels = surface.target(
                        &mut self.shared_brush,
                        &mut self.layers,
                        &mut self.selection_brush,
                        self.brush_preview.is_some(),
                    );
                    cpu_brush_draw_dabs_wash_ex(
                        pixels,
                        w,
                        h,
                        dabs,
                        color_argb,
                        params.opacity,
                        params.shape,
                        params.antialias_level,
                        effective_erase,
                        params.creamy_alpha_darken,
                        cm,
                        sel,
                        params.screentone_enabled,
                        params.screentone_spacing,
                        params.screentone_dot_size,
                        params.screentone_rotation,
                        params.screentone_softness,
                        params.screentone_shape,
                        dab_colors,
                        &extras,
                        rec,
                    )
                } else {
                    let BrushSurface::Layer(idx) = surface else {
                        return false;
                    };
                    let pixels = self.layers[idx].pixels_mut_raw();
                    let mut flat = FlatBrushWashStore::from_pixels(pixels, w, h);
                    cpu_brush_draw_dabs_wash_ex(
                        pixels,
                        w,
                        h,
                        dabs,
                        color_argb,
                        params.opacity,
                        params.shape,
                        params.antialias_level,
                        effective_erase,
                        params.creamy_alpha_darken,
                        cm,
                        sel,
                        params.screentone_enabled,
                        params.screentone_spacing,
                        params.screentone_dot_size,
                        params.screentone_rotation,
                        params.screentone_softness,
                        params.screentone_shape,
                        dab_colors,
                        &extras,
                        &mut flat,
                    )
                }
            } else {
                let pixels = surface.target(
                    &mut self.shared_brush,
                    &mut self.layers,
                    &mut self.selection_brush,
                    self.brush_preview.is_some(),
                );
                cpu_brush_draw_dabs_buildup_ex(
                    pixels,
                    w,
                    h,
                    dabs,
                    color_argb,
                    params.opacity,
                    params.shape,
                    params.antialias_level,
                    effective_erase,
                    cm,
                    sel,
                    params.screentone_enabled,
                    params.screentone_spacing,
                    params.screentone_dot_size,
                    params.screentone_rotation,
                    params.screentone_softness,
                    params.screentone_shape,
                    dab_colors,
                    &extras,
                )
            };
        let BrushSurface::Layer(idx) = surface else {
            self.sync_selection_brush((ux0, uy0, ux1, uy1));
            return ok;
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !effective_erase
            && !alpha_lock
            && ((color_argb >> 24) != 0 || params.smudge_enabled)
            && params.opacity > 0.0
        {
            self.layers[idx].expand_content_bbox(ux0, uy0, ux1, uy1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, ux0, uy0, ux1, uy1, true);
        ok
    }

    /// Rasterize a pre-sampled batch of `StampPoint`s in ONE single brush pass, ONE tile-undo
    /// backup check, and ONE `mark_layer_changed_rect` call.
    pub fn draw_brush_points(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
    ) -> bool {
        self.draw_brush_points_ex(
            layer_id,
            points,
            color_argb,
            params,
            erase,
            custom_mask,
            BrushRenderAssets::default(),
        )
    }

    /// Extended `StampPoint` batch rasterizer supporting 27 blend modes, Alpha Lock,
    /// Masked Brush dual tip, and Pattern paper texture.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_points_ex(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if points.is_empty() {
            return false;
        }
        let Some(surface) = self.brush_surface(layer_id) else {
            return false;
        };
        if surface.layer(&self.layers).is_some_and(|l| l.locked) {
            return false;
        }
        let w = self.width;
        let h = self.height;
        let softness = params.softness();
        let sel_info = match surface {
            BrushSurface::Selection => None,
            BrushSurface::Layer(_) => self.active_selection_clip_info(),
        };

        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for p in points {
            if !p.x.is_finite() || !p.y.is_finite() || !p.radius.is_finite() || p.radius <= 0.0 {
                continue;
            }
            let r = p.radius.max(0.5);
            let edge = 3.5f32.max(r * softness);
            let pad = r + edge + 2.0;
            let Some((px0, py0, px1, py1)) =
                clip_canvas_f32_bounds(w, h, p.x - pad, p.y - pad, p.x + pad, p.y + pad)
            else {
                continue;
            };
            let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                w as usize,
                h as usize,
                sel_info,
                px0,
                py0,
                px1,
                py1,
                clipped_rect,
            ) else {
                continue;
            };
            clipped_rect = Some(match clipped_rect {
                Some((rx0, ry0, rx1, ry1)) => {
                    (rx0.min(sx0), ry0.min(sy0), rx1.max(sx1), ry1.max(sy1))
                }
                None => (sx0, sy0, sx1, sy1),
            });
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        let effective_erase = erase || params.is_eraser;
        self.update_brush_target(layer_id);
        let alpha_lock = surface.layer(&self.layers).is_some_and(|l| l.alpha_lock);
        let extra_mask_slices: Vec<(u32, u32, &[u8])> = assets
            .extra_masks
            .map(|frames| {
                frames
                    .iter()
                    .map(|(fw, fh, data)| (*fw, *fh, data.as_slice()))
                    .collect()
            })
            .unwrap_or_default();
        let extras = params.to_render_extras(
            alpha_lock,
            effective_erase,
            assets,
            (!extra_mask_slices.is_empty()).then_some(extra_mask_slices.as_slice()),
        );
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);

        let effective_color = apply_flow_to_argb(color_argb, params.flow);
        if let Some(rec) = &mut self.tile_undo_recorder
            && rec.layer_id == layer_id
            && !layer_id.is_empty()
            && self.brush_preview.is_none()
        {
            let masked = custom_mask.is_some()
                || assets.rgba_tip.is_some()
                || !extra_mask_slices.is_empty()
                || alpha_lock;
            rec.capture.record(
                // The StampPoint kernel uses a single hardness and the
                // effective colour already contains the applied flow.
                BrushDrawParams {
                    hfade: params.hardness,
                    vfade: params.hardness,
                    opacity: 1.,
                    ..params
                },
                effective_color,
                effective_erase,
                masked,
                points.iter().map(transform::Capture::point),
            );
        }
        let cm = custom_mask.map(|(cw, ch, d)| (*cw, *ch, d.as_slice()));
        let sel = surface.clip(&self.selection_mask);
        let use_wash = params.use_wash_mode();

        let ok = if use_wash
            && self
                .tile_undo_recorder
                .as_ref()
                .is_some_and(|rec| rec.layer_id == layer_id && rec.width == w && rec.height == h)
        {
            let rec = self.tile_undo_recorder.as_mut().unwrap();
            rec.ensure_wash_tiles();
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            cpu_brush_draw_points_wash_ex(
                pixels,
                w,
                h,
                points,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                effective_erase,
                cm,
                sel,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &extras,
                rec,
            )
        } else {
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            cpu_brush_draw_points_ex(
                pixels,
                w,
                h,
                points,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                effective_erase,
                !use_wash,
                cm,
                sel,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &extras,
            )
        };
        let BrushSurface::Layer(idx) = surface else {
            self.sync_selection_brush((rx0, ry0, rx1, ry1));
            return ok;
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !effective_erase && !alpha_lock && (effective_color >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }
}
