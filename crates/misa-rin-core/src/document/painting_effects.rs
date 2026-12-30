//! Hollow stroke rendering, splatter spray, halftone spray, and scatter particles.

use super::*;

impl LiveDocument {
    /// Render a hollow stroke (`hollow_enabled == true`) using a two-pass outer-stroke +
    /// inner-erase pipeline over `points`.
    ///
    /// When `restore_tile_undo` is true (incremental interactive strokes), previously dirtied tiles
    /// are restored from `tile_undo_recorder` before expanding to new tiles and re-rendering the
    /// stroke so overlapping interior areas remain cleanly hollowed without leaving artifacts.
    #[allow(clippy::too_many_arguments)]
    pub fn render_hollow_stroke_points(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        restore_tile_undo: bool,
    ) -> bool {
        self.render_hollow_stroke_points_ex(
            layer_id,
            points,
            color_argb,
            params,
            custom_mask,
            restore_tile_undo,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_hollow_stroke_points_ex(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        restore_tile_undo: bool,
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
        if w == 0 || h == 0 {
            return false;
        }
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
            false,
            assets,
            (!extra_mask_slices.is_empty()).then_some(extra_mask_slices.as_slice()),
        );

        let restored_rect = if restore_tile_undo {
            self.restore_tile_undo_in_place()
        } else {
            None
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);

        let effective_color = apply_flow_to_argb(color_argb, params.flow);
        let ratio = params.hollow_ratio.clamp(0.0, 0.98);
        let inner_points: Vec<StampPoint> = points
            .iter()
            .map(|p| StampPoint {
                radius: (p.radius * ratio).max(0.35),
                ..*p
            })
            .collect();
        let cm = custom_mask.map(|(cw, ch, d)| (*cw, *ch, d.as_slice()));

        let ok = if params.hollow_erase_occluded_parts {
            let sel = surface.clip(&self.selection_mask);
            let erase_extras = BrushRenderExtras {
                alpha_lock,
                ..BrushRenderExtras::default()
            };
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            let pass1 = cpu_brush_draw_points_ex(
                pixels,
                w,
                h,
                points,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                false,
                true,
                cm,
                sel,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &extras,
            );
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            let pass2 = cpu_brush_draw_points_ex(
                pixels,
                w,
                h,
                &inner_points,
                0xFFFF_FFFF,
                params.shape,
                params.antialias_level,
                softness,
                true,
                true,
                cm,
                sel,
                false,
                10.0,
                0.6,
                45.0,
                0.0,
                0,
                &erase_extras,
            );
            pass1 || pass2
        } else {
            let bw = (rx1 - rx0) as u32;
            let bh = (ry1 - ry0) as u32;
            let off_x = rx0 as f32;
            let off_y = ry0 as f32;
            let local_outer: Vec<StampPoint> = points
                .iter()
                .map(|p| StampPoint {
                    x: p.x - off_x,
                    y: p.y - off_y,
                    ..*p
                })
                .collect();
            let local_inner: Vec<StampPoint> = inner_points
                .iter()
                .map(|p| StampPoint {
                    x: p.x - off_x,
                    y: p.y - off_y,
                    ..*p
                })
                .collect();
            let sel_sub: Option<Vec<u8>> = surface.clip(&self.selection_mask).map(|mask| {
                let mut sub = vec![0u8; (bw as usize) * (bh as usize)];
                let cw = w as usize;
                let bw_u = bw as usize;
                for ly in 0..(bh as usize) {
                    let gy = ry0 as usize + ly;
                    let src_start = gy * cw + (rx0 as usize);
                    let dst_start = ly * bw_u;
                    sub[dst_start..dst_start + bw_u]
                        .copy_from_slice(&mask[src_start..src_start + bw_u]);
                }
                sub
            });
            let sel_ref = sel_sub.as_deref();
            let mut scratch = vec![0u32; (bw as usize) * (bh as usize)];
            let scratch_extras = BrushRenderExtras {
                blend_mode: 0,
                alpha_lock: false,
                masked_brush: extras.masked_brush,
                pattern: extras.pattern.map(|mut p| {
                    p.offset_x += off_x;
                    p.offset_y += off_y;
                    p
                }),
                rgba_tip: extras.rgba_tip,
                extra_masks: extras.extra_masks,
                frame_selection_mode: extras.frame_selection_mode,
            };
            let pass1 = cpu_brush_draw_points_ex(
                &mut scratch,
                bw,
                bh,
                &local_outer,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                false,
                true,
                cm,
                sel_ref,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &scratch_extras,
            );
            let default_extras = BrushRenderExtras::default();
            let _ = cpu_brush_draw_points_ex(
                &mut scratch,
                bw,
                bh,
                &local_inner,
                0xFFFF_FFFF,
                params.shape,
                params.antialias_level,
                softness,
                true,
                true,
                cm,
                None,
                false,
                10.0,
                0.6,
                45.0,
                0.0,
                0,
                &default_extras,
            );
            if pass1 {
                let mut pixels = surface.target(
                    &mut self.shared_brush,
                    &mut self.layers,
                    &mut self.selection_brush,
                    self.brush_preview.is_some(),
                );
                let cw = w as usize;
                let bw_u = bw as usize;
                for ly in 0..(bh as usize) {
                    let gy = ry0 as usize + ly;
                    let row_dst = gy * cw + (rx0 as usize);
                    let row_src = ly * bw_u;
                    let row = pixels.row(gy, cw);
                    for lx in 0..bw_u {
                        let s = scratch[row_src + lx];
                        let sa = (s >> 24) & 0xff;
                        if sa != 0 {
                            let dst_idx = row_dst + lx;
                            row[rx0 as usize + lx] = blend_brush_pixel(
                                row[rx0 as usize + lx],
                                s,
                                (sa as f32) / 255.0,
                                extras.blend_mode,
                                dst_idx,
                                alpha_lock,
                            );
                        }
                    }
                }
            }
            pass1
        };

        let (mut dirty_x0, mut dirty_y0, mut dirty_x1, mut dirty_y1) = (rx0, ry0, rx1, ry1);
        if let Some((tx0, ty0, tx1, ty1)) = restored_rect {
            if tx0 < tx1 && ty0 < ty1 {
                dirty_x0 = dirty_x0.min(tx0);
                dirty_y0 = dirty_y0.min(ty0);
                dirty_x1 = dirty_x1.max(tx1);
                dirty_y1 = dirty_y1.max(ty1);
            }
        }
        let BrushSurface::Layer(idx) = surface else {
            self.sync_selection_brush((dirty_x0, dirty_y0, dirty_x1, dirty_y1));
            return ok;
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if params.hollow_erase_occluded_parts {
            self.layers[idx].content_bbox_dirty = true;
        } else if !alpha_lock && (effective_color >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, dirty_x0, dirty_y0, dirty_x1, dirty_y1, true);
        ok
    }

    /// Convenience helper for single-shot tools (`CurvePen`, `Shape`, `PerspectivePen`, `Shift+Click`):
    /// dispatches to hollow two-pass rendering when hollow stroke is active, otherwise regular `draw_brush_points`.
    pub fn draw_brush_points_with_hollow(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
    ) -> bool {
        self.draw_brush_points_with_hollow_ex(
            layer_id,
            points,
            color_argb,
            params,
            erase,
            custom_mask,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_points_with_hollow_ex(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if params.is_hollow_active(erase) {
            self.render_hollow_stroke_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                custom_mask,
                false,
                assets,
            )
        } else {
            self.draw_brush_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                erase,
                custom_mask,
                assets,
            )
        }
    }

    pub fn draw_spray_particles(
        &mut self,
        layer_id: &str,
        points: Vec<f32>,
        color_argb: u32,
        softness: f32,
        erase: bool,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        if self.layers[idx].locked || points.len() < 4 {
            return false;
        }
        let alpha_lock = self.layers[idx].alpha_lock;
        let soft = softness.clamp(0.0, 1.0);
        let w = self.width;
        let h = self.height;
        let sel_info = self.active_selection_clip_info();
        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for chunk in points.chunks_exact(4) {
            let (px, py, raw_r) = (chunk[0], chunk[1], chunk[2]);
            if px.is_finite() && py.is_finite() && raw_r.is_finite() && raw_r > 0.0 {
                let pr = raw_r.max(0.5);
                let edge = 3.5f32.max(pr * soft);
                let pad = pr + edge + 2.0;
                let Some((px0, py0, px1, py1)) =
                    clip_canvas_f32_bounds(w, h, px - pad, py - pad, px + pad, py + pad)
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
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);
        let sel = self.selection_mask.as_deref().map(|m| m.as_slice());
        let ok = {
            let pixels = self.layers[idx].pixels_mut_raw();
            cpu_brush_draw_spray_ex(
                pixels, w, h, &points, color_argb, 0, 1, softness, erase, true, sel, 0, alpha_lock,
            )
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !erase && !alpha_lock && (color_argb >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }

    /// Draw halftone screentone airbrush dabs using the stroke's tile-backed 16-bit intensity buffer.
    pub fn draw_spray_halftone(
        &mut self,
        layer_id: &str,
        points: Vec<f32>,
        color_argb: u32,
        params: misa_rin_engine::api::spray_scatter::SprayHalftoneParams,
        erase: bool,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        if self.layers[idx].locked || points.len() < 4 {
            return false;
        }
        let alpha_lock = self.layers[idx].alpha_lock;
        let w = self.width;
        let h = self.height;
        let sel_info = self.active_selection_clip_info();
        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for chunk in points.chunks_exact(4) {
            let (px, py, raw_r) = (chunk[0], chunk[1], chunk[2]);
            if px.is_finite() && py.is_finite() && raw_r.is_finite() && raw_r > 0.0 {
                let pad = raw_r.max(0.5) + 2.0;
                let Some((px0, py0, px1, py1)) =
                    clip_canvas_f32_bounds(w, h, px - pad, py - pad, px + pad, py + pad)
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
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);
        let sel = self.selection_mask.as_deref().map(|m| m.as_slice());
        let ok = if self
            .tile_undo_recorder
            .as_ref()
            .is_some_and(|rec| rec.layer_id == layer_id && rec.width == w && rec.height == h)
        {
            let rec = self.tile_undo_recorder.as_mut().unwrap();
            rec.ensure_wash_alpha16_tiles();
            let pixels = self.layers[idx].pixels_mut_raw();
            misa_rin_engine::api::spray_scatter::cpu_brush_draw_spray_halftone_ex(
                pixels, w, h, &points, color_argb, params, erase, sel, alpha_lock, rec,
            )
        } else {
            let pixels = self.layers[idx].pixels_mut_raw();
            let mut flat =
                misa_rin_engine::cpu_brush::FlatBrushWashStore::from_pixels(pixels, w, h);
            misa_rin_engine::api::spray_scatter::cpu_brush_draw_spray_halftone_ex(
                pixels, w, h, &points, color_argb, params, erase, sel, alpha_lock, &mut flat,
            )
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !erase && !alpha_lock && (color_argb >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }

    /// Draw multi-variant scatter particles (Circle or Botanical Leaf) with per-particle rotation,
    /// aspect ratio, opacity, and color jitter.
    pub fn draw_scatter_particles(
        &mut self,
        layer_id: &str,
        particles: &[misa_rin_engine::api::spray_scatter::ScatterParticle],
        kind: misa_rin_engine::api::spray_scatter::ScatterTextureKind,
        erase: bool,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        if self.layers[idx].locked || particles.is_empty() {
            return false;
        }
        let alpha_lock = self.layers[idx].alpha_lock;
        let w = self.width;
        let h = self.height;
        let sel_info = self.active_selection_clip_info();
        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for p in particles {
            if p.x.is_finite() && p.y.is_finite() && p.radius.is_finite() && p.radius > 0.0 {
                let pad = p.radius.max(0.5) + 2.0;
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
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);
        let sel = self.selection_mask.as_deref().map(|m| m.as_slice());
        let ok = {
            let pixels = self.layers[idx].pixels_mut_raw();
            misa_rin_engine::api::spray_scatter::cpu_brush_draw_scatter_ex(
                pixels, w, h, particles, kind, erase, sel, alpha_lock,
            )
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !erase && !alpha_lock {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }
}
