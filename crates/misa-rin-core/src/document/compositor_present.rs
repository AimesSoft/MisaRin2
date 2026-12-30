//! Incremental dirty-rect presentation compositing for straight RGBA8 and premultiplied BGRA8.

use super::*;

impl LiveDocument {
    /// Incrementally update BOTH `composite_cache_rgba` (straight RGBA8) and
    /// `composite_cache_bgra_premul` (premultiplied BGRA8) in a single fused pass
    /// using the three-tier `Below / Active / Above` cache, fast integer Normal compositing,
    /// and multi-core row-stripe parallelism for large dirty rectangles.
    pub fn ensure_composite_cache_rgba(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        let required = w.saturating_mul(h).saturating_mul(4);

        let rect = if self.composite_cache_rgba.len() != required
            || self.composite_cache_bgra_premul.len() != required
        {
            self.composite_cache_rgba.resize(required, 0);
            self.composite_cache_bgra_premul.resize(required, 0);
            Some((0u32, 0u32, self.width, self.height))
        } else if self.composite_dirty {
            Some((0u32, 0u32, self.width, self.height))
        } else {
            self.dirty_rect
        };

        let Some((rx0, ry0, rx1, ry1)) = rect else {
            return;
        };

        let x0 = (rx0 as usize).min(w);
        let y0 = (ry0 as usize).min(h);
        let x1 = (rx1 as usize).min(w);
        let y1 = (ry1 as usize).min(h);

        if x0 < x1 && y0 < y1 {
            // 若存在正在 3D 代理绘制中的图层，仅在脏矩形内用 G-Buffer 即时合成实时预览缓冲。
            let dirty_u32 = (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32);
            for l in &mut self.layers {
                if let Some(s3d) = l.scene_3d.as_deref_mut() {
                    if let (Some(gb), Some(proxy)) =
                        (s3d.gbuffer.as_ref(), s3d.active_proxy.as_deref_mut())
                    {
                        composite_stroke_proxy_with_gbuffer(
                            gb,
                            l.pixels.as_slice(),
                            proxy.mode,
                            Some(proxy.other_below_paint.as_slice()),
                            Some(proxy.other_above_paint.as_slice()),
                            s3d.paint_width,
                            s3d.paint_height,
                            &s3d.params,
                            &mut proxy.preview_argb,
                            Some(dirty_u32),
                        );
                    }
                }
            }

            let dirty_w = x1 - x0;
            let dirty_h = y1 - y0;
            let use_parallel = parallel_dirty_region(dirty_w, dirty_h);
            let row_stride = w * 4;

            // Check whether any active preview targets a non-selected layer or multiple layers (fallback to full walk).
            let preview_on_other_layer = self.layer_adjust_preview.as_ref().is_some_and(|adj| {
                adj.layer_ids.len() > 1 || adj.layer_id != self.selected_layer_id
            }) || self
                .active_text_preview
                .as_ref()
                .and_then(|tp| tp.editing_layer_id.as_deref())
                .is_some_and(|id| id != self.selected_layer_id)
                || self.layers.iter().any(|l| {
                    l.id != self.selected_layer_id
                        && l.scene_3d
                            .as_ref()
                            .is_some_and(|s| s.active_proxy.is_some())
                });

            let shared_on_other_layer = self
                .shared_brush
                .as_ref()
                .is_some_and(|s| s.layer_id != self.selected_layer_id);
            let tier_active_idx = if preview_on_other_layer || shared_on_other_layer {
                None
            } else {
                self.ensure_tier_cache()
            };

            if let Some(active_idx) = tier_active_idx {
                let doc_w = self.width;
                let doc_h = self.height;
                let active_visible = self.layers[active_idx].visible;
                let active_layer_prep = if active_visible {
                    Some(Self::build_prepared_layer(
                        &self.active_text_preview,
                        &self.layer_adjust_preview,
                        doc_w,
                        doc_h,
                        &self.layers[active_idx],
                        self.shared_brush.as_ref(),
                    ))
                } else {
                    None
                };
                let new_text_prep = self
                    .active_text_preview
                    .as_ref()
                    .filter(|tp| tp.editing_layer_id.is_none())
                    .map(|tp| PreparedLayer {
                        opacity_u8: 255,
                        clipping_mask: false,
                        blend_mode: CanvasLayerBlendMode::Normal,
                        source: LayerPixelSource::TextBitmap {
                            bitmap: &tp.bitmap,
                            left: tp.bitmap.left + tp.drag_dx,
                            top: tp.bitmap.top + tp.drag_dy,
                        },
                    });

                let below_argb = self.tier_cache.below_argb.as_slice();
                let below_clip = self.tier_cache.below_clip_alpha.as_slice();
                let above_argb = self.tier_cache.above_argb.as_deref();
                let above_exact = self.tier_cache.above_needs_exact_walk;

                if !above_exact {
                    // Select the ordinary top paint layer once per update. It has
                    // no overlays or clipping consumers, so the cached background
                    // and the direct pixels suffice for both display formats.
                    let normal = match &active_layer_prep {
                        Some(PreparedLayer {
                            opacity_u8: 255,
                            clipping_mask: false,
                            blend_mode: CanvasLayerBlendMode::Normal,
                            source: LayerPixelSource::Direct(pixels),
                        }) if above_argb.is_none()
                            && new_text_prep.is_none()
                            && pixels.len() >= w * h =>
                        {
                            Some(*pixels)
                        }
                        _ => None,
                    };
                    let rgba_slice =
                        &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                    let bgra_slice =
                        &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                    let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                        let row_start = y * w;
                        if let Some(top) = normal {
                            let range = (row_start + x0)..(row_start + x1);
                            let bytes = x0 * 4..x1 * 4;
                            for (((&src, &dst), rgba), bgra) in top[range.clone()]
                                .iter()
                                .zip(&below_argb[range])
                                .zip(rgba_row[bytes.clone()].chunks_exact_mut(4))
                                .zip(bgra_row[bytes].chunks_exact_mut(4))
                            {
                                write_rgba_and_bgra_premul(
                                    rgba,
                                    bgra,
                                    blend_normal_fast_argb(dst, src),
                                );
                            }
                            return;
                        }
                        let yi = y as i32;
                        for x in x0..x1 {
                            let idx = row_start + x;
                            let mut color = below_argb[idx];
                            let mut clip = below_clip[idx];
                            if let Some(ref al) = active_layer_prep {
                                (color, clip) =
                                    composite_single_layer(al, x as i32, yi, idx, color, clip);
                            }
                            if let Some(ref tp) = new_text_prep {
                                (color, _) =
                                    composite_single_layer(tp, x as i32, yi, idx, color, clip);
                            }
                            if let Some(above) = above_argb {
                                let top_px = above[idx];
                                if (top_px >> 24) != 0 {
                                    color = if (color >> 24) == 0 {
                                        top_px
                                    } else {
                                        blend_normal_fast_argb(color, top_px)
                                    };
                                }
                            }
                            let off = x * 4;
                            write_rgba_and_bgra_premul(
                                &mut rgba_row[off..off + 4],
                                &mut bgra_row[off..off + 4],
                                color,
                            );
                        }
                    };

                    #[cfg(not(target_family = "wasm"))]
                    if use_parallel {
                        let stripe_rows = 16usize;
                        let stripe_bytes = row_stride * stripe_rows;
                        rgba_slice
                            .par_chunks_mut(stripe_bytes)
                            .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                            .enumerate()
                            .for_each(|(si, (rc, bc))| {
                                let y_start = y0 + si * stripe_rows;
                                for (ry, (rr, br)) in rc
                                    .chunks_exact_mut(row_stride)
                                    .zip(bc.chunks_exact_mut(row_stride))
                                    .enumerate()
                                {
                                    run_row(y_start + ry, rr, br);
                                }
                            });
                    } else {
                        for (ry, (rr, br)) in rgba_slice
                            .chunks_exact_mut(row_stride)
                            .zip(bgra_slice.chunks_exact_mut(row_stride))
                            .enumerate()
                        {
                            run_row(y0 + ry, rr, br);
                        }
                    }
                    #[cfg(target_family = "wasm")]
                    {
                        let _ = use_parallel;
                        for (ry, (rr, br)) in rgba_slice
                            .chunks_exact_mut(row_stride)
                            .zip(bgra_slice.chunks_exact_mut(row_stride))
                            .enumerate()
                        {
                            run_row(y0 + ry, rr, br);
                        }
                    }
                } else {
                    // Above stack contains clipping masks or non-Normal blend modes:
                    // still reuse `below_argb` / `below_clip_alpha` and walk from `active_idx` upward.
                    let mut tail: Vec<PreparedLayer<'_>> =
                        Vec::with_capacity(self.layers.len() - active_idx + 1);
                    if let Some(al) = active_layer_prep {
                        tail.push(al);
                    }
                    if let Some(tp) = new_text_prep {
                        tail.push(tp);
                    }
                    for l in &self.layers[active_idx + 1..] {
                        if l.visible {
                            tail.push(Self::build_prepared_layer(
                                &self.active_text_preview,
                                &self.layer_adjust_preview,
                                doc_w,
                                doc_h,
                                l,
                                None,
                            ));
                        }
                    }
                    let rgba_slice =
                        &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                    let bgra_slice =
                        &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                    let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                        let row_start = y * w;
                        let yi = y as i32;
                        for x in x0..x1 {
                            let idx = row_start + x;
                            let (color, _) = composite_layers_step(
                                &tail,
                                x as i32,
                                yi,
                                idx,
                                below_argb[idx],
                                below_clip[idx],
                            );
                            let off = x * 4;
                            write_rgba_and_bgra_premul(
                                &mut rgba_row[off..off + 4],
                                &mut bgra_row[off..off + 4],
                                color,
                            );
                        }
                    };

                    #[cfg(not(target_family = "wasm"))]
                    if use_parallel {
                        let stripe_rows = 16usize;
                        let stripe_bytes = row_stride * stripe_rows;
                        rgba_slice
                            .par_chunks_mut(stripe_bytes)
                            .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                            .enumerate()
                            .for_each(|(si, (rc, bc))| {
                                let y_start = y0 + si * stripe_rows;
                                for (ry, (rr, br)) in rc
                                    .chunks_exact_mut(row_stride)
                                    .zip(bc.chunks_exact_mut(row_stride))
                                    .enumerate()
                                {
                                    run_row(y_start + ry, rr, br);
                                }
                            });
                    } else {
                        for (ry, (rr, br)) in rgba_slice
                            .chunks_exact_mut(row_stride)
                            .zip(bgra_slice.chunks_exact_mut(row_stride))
                            .enumerate()
                        {
                            run_row(y0 + ry, rr, br);
                        }
                    }
                    #[cfg(target_family = "wasm")]
                    for (ry, (rr, br)) in rgba_slice
                        .chunks_exact_mut(row_stride)
                        .zip(bgra_slice.chunks_exact_mut(row_stride))
                        .enumerate()
                    {
                        run_row(y0 + ry, rr, br);
                    }
                }
            } else if self.has_groups() {
                let nodes = Self::prepared_visible_nodes_from(
                    &self.layers,
                    &self.selected_layer_id,
                    false,
                    &self.active_text_preview,
                    &self.layer_adjust_preview,
                    self.width,
                    self.height,
                    self.shared_brush.as_ref(),
                );
                let rgba_slice = &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                let bgra_slice =
                    &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                    let row_start = y * w;
                    let yi = y as i32;
                    for x in x0..x1 {
                        let idx = row_start + x;
                        let px = composite_nodes_pixel_argb(&nodes, x as i32, yi, idx);
                        let off = x * 4;
                        write_rgba_and_bgra_premul(
                            &mut rgba_row[off..off + 4],
                            &mut bgra_row[off..off + 4],
                            px,
                        );
                    }
                };

                #[cfg(not(target_family = "wasm"))]
                if use_parallel {
                    let stripe_rows = 16usize;
                    let stripe_bytes = row_stride * stripe_rows;
                    rgba_slice
                        .par_chunks_mut(stripe_bytes)
                        .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                        .enumerate()
                        .for_each(|(si, (rc, bc))| {
                            let y_start = y0 + si * stripe_rows;
                            for (ry, (rr, br)) in rc
                                .chunks_exact_mut(row_stride)
                                .zip(bc.chunks_exact_mut(row_stride))
                                .enumerate()
                            {
                                run_row(y_start + ry, rr, br);
                            }
                        });
                } else {
                    for (ry, (rr, br)) in rgba_slice
                        .chunks_exact_mut(row_stride)
                        .zip(bgra_slice.chunks_exact_mut(row_stride))
                        .enumerate()
                    {
                        run_row(y0 + ry, rr, br);
                    }
                }
                #[cfg(target_family = "wasm")]
                for (ry, (rr, br)) in rgba_slice
                    .chunks_exact_mut(row_stride)
                    .zip(bgra_slice.chunks_exact_mut(row_stride))
                    .enumerate()
                {
                    run_row(y0 + ry, rr, br);
                }
            } else {
                let prepared = Self::prepared_visible_layers_from(
                    &self.layers,
                    &self.selected_layer_id,
                    &self.active_text_preview,
                    &self.layer_adjust_preview,
                    self.width,
                    self.height,
                    self.shared_brush.as_ref(),
                );
                let rgba_slice = &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                let bgra_slice =
                    &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                    let row_start = y * w;
                    let yi = y as i32;
                    for x in x0..x1 {
                        let idx = row_start + x;
                        let px = composite_pixel_argb(&prepared, x as i32, yi, idx);
                        let off = x * 4;
                        write_rgba_and_bgra_premul(
                            &mut rgba_row[off..off + 4],
                            &mut bgra_row[off..off + 4],
                            px,
                        );
                    }
                };

                #[cfg(not(target_family = "wasm"))]
                if use_parallel {
                    let stripe_rows = 16usize;
                    let stripe_bytes = row_stride * stripe_rows;
                    rgba_slice
                        .par_chunks_mut(stripe_bytes)
                        .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                        .enumerate()
                        .for_each(|(si, (rc, bc))| {
                            let y_start = y0 + si * stripe_rows;
                            for (ry, (rr, br)) in rc
                                .chunks_exact_mut(row_stride)
                                .zip(bc.chunks_exact_mut(row_stride))
                                .enumerate()
                            {
                                run_row(y_start + ry, rr, br);
                            }
                        });
                } else {
                    for (ry, (rr, br)) in rgba_slice
                        .chunks_exact_mut(row_stride)
                        .zip(bgra_slice.chunks_exact_mut(row_stride))
                        .enumerate()
                    {
                        run_row(y0 + ry, rr, br);
                    }
                }
                #[cfg(target_family = "wasm")]
                for (ry, (rr, br)) in rgba_slice
                    .chunks_exact_mut(row_stride)
                    .zip(bgra_slice.chunks_exact_mut(row_stride))
                    .enumerate()
                {
                    run_row(y0 + ry, rr, br);
                }
            }
        }

        self.composite_dirty = false;
        self.dirty_rect = None;
    }

    /// Copy the latest composited RGBA8 pixels directly into `out_buf` without allocating an
    /// intermediate `Vec<u8>`, optionally applying horizontal mirror and B&W proof in-place.
    pub fn write_composite_rgba_into(
        &mut self,
        out_buf: &mut [u8],
        apply_view_proof: bool,
    ) -> usize {
        self.ensure_composite_cache_rgba();
        let copy_len = self.composite_cache_rgba.len().min(out_buf.len());
        out_buf[..copy_len].copy_from_slice(&self.composite_cache_rgba[..copy_len]);
        if apply_view_proof && copy_len == self.composite_cache_rgba.len() {
            if self.mirror_preview {
                flip_rgba_horizontal_in_place(
                    &mut out_buf[..copy_len],
                    self.width as usize,
                    self.height as usize,
                );
            }
            if self.black_white_preview {
                for px in out_buf[..copy_len].chunks_exact_mut(4) {
                    // Integer BT.601 approximation (77/256, 150/256, 29/256) avoids float overhead at 120Hz.
                    let luma = ((77u32 * px[0] as u32
                        + 150u32 * px[1] as u32
                        + 29u32 * px[2] as u32
                        + 128)
                        >> 8) as u8;
                    px[0] = luma;
                    px[1] = luma;
                    px[2] = luma;
                }
            }
        }
        copy_len
    }

    /// Incrementally composite and export either the accumulated `present_dirty_rect` or the
    /// full canvas as tightly packed Premultiplied BGRA8 (`stride = rw * 4`) into `out_buf`.
    ///
    /// Return status codes:
    /// - `0`: no pixel change pending (`present_dirty_rect` is empty and not `force_full`)
    /// - `1`: localized dirty rectangle written (`[x..x+rw) × [y..y+rh)`), `present_dirty_rect` cleared
    /// - `2`: full canvas written (`(0, 0, width, height)`), `present_dirty_rect` & `present_full_dirty` cleared
    /// - `< 0`: `-(required_bytes as i32)` when `out_buf` is `None` or smaller than `rw * rh * 4`
    ///   (dirty state is preserved so the caller can resize and retry).
    pub fn write_dirty_bgra_premul_into(
        &mut self,
        out_buf: Option<&mut [u8]>,
        force_full: bool,
    ) -> (i32, u32, u32, u32, u32, u32, u32) {
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return (0, 0, 0, 0, 0, 0, 0);
        }

        let is_full = force_full || self.present_full_dirty;
        let raw_rect = if is_full {
            Some((0u32, 0u32, w, h))
        } else {
            self.present_dirty_rect
        };
        let Some((rx0, ry0, rx1, ry1)) = raw_rect else {
            return (0, w, h, 0, 0, 0, 0);
        };

        let sx0 = rx0.min(w);
        let sy0 = ry0.min(h);
        let sx1 = rx1.min(w);
        let sy1 = ry1.min(h);
        if sx0 >= sx1 || sy0 >= sy1 {
            self.present_dirty_rect = None;
            self.present_full_dirty = false;
            return (0, w, h, 0, 0, 0, 0);
        }

        // Map unmirrored source rect to presented (possibly horizontally mirrored) coordinates.
        let (dx0, dx1) = if self.mirror_preview {
            (w - sx1, w - sx0)
        } else {
            (sx0, sx1)
        };
        let rw = dx1 - dx0;
        let rh = sy1 - sy0;
        let required = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);

        let Some(dst) = out_buf else {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        };
        if dst.len() < required {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        }

        // Composite only the pending dirty region in `composite_cache_rgba` & `composite_cache_bgra_premul`.
        self.ensure_composite_cache_rgba();
        let full_w = w as usize;
        let full_stride = full_w * 4;
        let row_bytes = (rw as usize) * 4;
        let mirror = self.mirror_preview;
        let bw = self.black_white_preview;

        if !mirror && !bw {
            // Zero-conversion fast path: copy directly from persistent premultiplied BGRA8 cache.
            let bgra_cache = &self.composite_cache_bgra_premul;
            if dx0 == 0 && rw == w {
                let src_start = (sy0 as usize) * full_stride;
                dst[..required].copy_from_slice(&bgra_cache[src_start..src_start + required]);
            } else {
                let x_byte_off = (dx0 as usize) * 4;
                for row in 0..(rh as usize) {
                    let src_off = (sy0 as usize + row) * full_stride + x_byte_off;
                    let dst_off = row * row_bytes;
                    dst[dst_off..dst_off + row_bytes]
                        .copy_from_slice(&bgra_cache[src_off..src_off + row_bytes]);
                }
            }
        } else if mirror && !bw {
            // Mirrored fast path: reverse premultiplied BGRA8 pixels directly without re-premultiplying.
            let bgra_cache = &self.composite_cache_bgra_premul;
            for row in 0..(rh as usize) {
                let y = sy0 as usize + row;
                let dst_row = row * row_bytes;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = full_w - 1 - dst_x;
                    let s_off = (src_row_base + src_x) * 4;
                    let d_off = dst_row + col * 4;
                    dst[d_off..d_off + 4].copy_from_slice(&bgra_cache[s_off..s_off + 4]);
                }
            }
        } else {
            let cache = &self.composite_cache_rgba;
            let convert_row = |row: usize, dst_row_slice: &mut [u8]| {
                let y = sy0 as usize + row;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = if mirror { full_w - 1 - dst_x } else { dst_x };
                    let s_off = (src_row_base + src_x) * 4;
                    let r = cache[s_off];
                    let g = cache[s_off + 1];
                    let b = cache[s_off + 2];
                    let a = cache[s_off + 3];
                    let luma = ((77u32 * r as u32 + 150u32 * g as u32 + 29u32 * b as u32 + 128)
                        >> 8) as u8;
                    let d_off = col * 4;
                    if a == 255 {
                        dst_row_slice[d_off] = luma;
                        dst_row_slice[d_off + 1] = luma;
                        dst_row_slice[d_off + 2] = luma;
                        dst_row_slice[d_off + 3] = 255;
                    } else if a == 0 {
                        dst_row_slice[d_off] = 0;
                        dst_row_slice[d_off + 1] = 0;
                        dst_row_slice[d_off + 2] = 0;
                        dst_row_slice[d_off + 3] = 0;
                    } else {
                        let pl = div_255_round(luma as u32 * a as u32) as u8;
                        dst_row_slice[d_off] = pl;
                        dst_row_slice[d_off + 1] = pl;
                        dst_row_slice[d_off + 2] = pl;
                        dst_row_slice[d_off + 3] = a;
                    }
                }
            };
            #[cfg(not(target_family = "wasm"))]
            if parallel_dirty_region(rw as usize, rh as usize) {
                dst[..required]
                    .par_chunks_exact_mut(row_bytes)
                    .enumerate()
                    .for_each(|(row, dst_row_slice)| convert_row(row, dst_row_slice));
            } else {
                for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate()
                {
                    convert_row(row, dst_row_slice);
                }
            }
            #[cfg(target_family = "wasm")]
            for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate() {
                convert_row(row, dst_row_slice);
            }
        }

        let status = if is_full || (dx0 == 0 && sy0 == 0 && rw == w && rh == h) {
            2
        } else {
            1
        };
        self.present_dirty_rect = None;
        self.present_full_dirty = false;
        (status, w, h, dx0, sy0, rw, rh)
    }

    /// Incrementally composite and export either the accumulated `present_dirty_rect` or the
    /// full canvas as tightly packed Straight RGBA8 (`stride = rw * 4`) into `out_buf`.
    ///
    /// Return status codes:
    /// - `0`: no pixel change pending (`present_dirty_rect` is empty and not `force_full`)
    /// - `1`: localized dirty rectangle written (`[x..x+rw) × [y..y+rh)`), `present_dirty_rect` cleared
    /// - `2`: full canvas written (`(0, 0, width, height)`), `present_dirty_rect` & `present_full_dirty` cleared
    /// - `< 0`: `-(required_bytes as i32)` when `out_buf` is `None` or smaller than `rw * rh * 4`
    ///   (dirty state is preserved so the caller can resize and retry).
    pub fn write_dirty_rgba_into(
        &mut self,
        out_buf: Option<&mut [u8]>,
        force_full: bool,
    ) -> (i32, u32, u32, u32, u32, u32, u32) {
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return (0, 0, 0, 0, 0, 0, 0);
        }

        let is_full = force_full || self.present_full_dirty;
        let raw_rect = if is_full {
            Some((0u32, 0u32, w, h))
        } else {
            self.present_dirty_rect
        };
        let Some((rx0, ry0, rx1, ry1)) = raw_rect else {
            return (0, w, h, 0, 0, 0, 0);
        };

        let sx0 = rx0.min(w);
        let sy0 = ry0.min(h);
        let sx1 = rx1.min(w);
        let sy1 = ry1.min(h);
        if sx0 >= sx1 || sy0 >= sy1 {
            self.present_dirty_rect = None;
            self.present_full_dirty = false;
            return (0, w, h, 0, 0, 0, 0);
        }

        // Map unmirrored source rect to presented (possibly horizontally mirrored) coordinates.
        let (dx0, dx1) = if self.mirror_preview {
            (w - sx1, w - sx0)
        } else {
            (sx0, sx1)
        };
        let rw = dx1 - dx0;
        let rh = sy1 - sy0;
        let required = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);

        let Some(dst) = out_buf else {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        };
        if dst.len() < required {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        }

        // Composite only the pending dirty region in `composite_cache_rgba`.
        self.ensure_composite_cache_rgba();
        let full_w = w as usize;
        let full_stride = full_w * 4;
        let row_bytes = (rw as usize) * 4;
        let mirror = self.mirror_preview;
        let bw = self.black_white_preview;
        let cache = &self.composite_cache_rgba;

        if !mirror && !bw {
            // Zero-conversion fast path: copy tightly packed rows straight from RGBA8 cache.
            if dx0 == 0 && rw == w {
                let src_start = (sy0 as usize) * full_stride;
                dst[..required].copy_from_slice(&cache[src_start..src_start + required]);
            } else {
                let x_byte_off = (dx0 as usize) * 4;
                for row in 0..(rh as usize) {
                    let src_off = (sy0 as usize + row) * full_stride + x_byte_off;
                    let dst_off = row * row_bytes;
                    dst[dst_off..dst_off + row_bytes]
                        .copy_from_slice(&cache[src_off..src_off + row_bytes]);
                }
            }
        } else if mirror && !bw {
            // Mirrored fast path: reverse Straight RGBA8 pixels row-by-row.
            for row in 0..(rh as usize) {
                let y = sy0 as usize + row;
                let dst_row = row * row_bytes;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = full_w - 1 - dst_x;
                    let s_off = (src_row_base + src_x) * 4;
                    let d_off = dst_row + col * 4;
                    dst[d_off..d_off + 4].copy_from_slice(&cache[s_off..s_off + 4]);
                }
            }
        } else {
            let convert_row = |row: usize, dst_row_slice: &mut [u8]| {
                let y = sy0 as usize + row;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = if mirror { full_w - 1 - dst_x } else { dst_x };
                    let s_off = (src_row_base + src_x) * 4;
                    let r = cache[s_off];
                    let g = cache[s_off + 1];
                    let b = cache[s_off + 2];
                    let a = cache[s_off + 3];
                    let luma = ((77u32 * r as u32 + 150u32 * g as u32 + 29u32 * b as u32 + 128)
                        >> 8) as u8;
                    let d_off = col * 4;
                    dst_row_slice[d_off] = luma;
                    dst_row_slice[d_off + 1] = luma;
                    dst_row_slice[d_off + 2] = luma;
                    dst_row_slice[d_off + 3] = a;
                }
            };
            #[cfg(not(target_family = "wasm"))]
            if parallel_dirty_region(rw as usize, rh as usize) {
                dst[..required]
                    .par_chunks_exact_mut(row_bytes)
                    .enumerate()
                    .for_each(|(row, dst_row_slice)| convert_row(row, dst_row_slice));
            } else {
                for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate()
                {
                    convert_row(row, dst_row_slice);
                }
            }
            #[cfg(target_family = "wasm")]
            for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate() {
                convert_row(row, dst_row_slice);
            }
        }

        let status = if is_full || (dx0 == 0 && sy0 == 0 && rw == w && rh == h) {
            2
        } else {
            1
        };
        self.present_dirty_rect = None;
        self.present_full_dirty = false;
        (status, w, h, dx0, sy0, rw, rh)
    }

    pub fn ensure_composite_rgba(&mut self, apply_view_proof: bool) -> Vec<u8> {
        self.ensure_composite_cache_rgba();
        let mut out = vec![0u8; self.composite_cache_rgba.len()];
        self.write_composite_rgba_into(&mut out, apply_view_proof);
        out
    }
}
