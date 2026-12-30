//! Incremental compositing. BGRA is the native presentation surface.
//! Allocate straight RGBA only for callers that need it (e.g. recording).
use super::compositor::{composite_nodes_step, group_prefix_len};
use super::damage::Region;
use super::*;

struct Patch<'a> {
    width: usize,
    rect: Region,
    step: usize,
    rgba: &'a mut [u8],
    bgra: &'a mut [u8],
}

impl Patch<'_> {
    fn paint(&mut self, sample: impl Fn(usize, usize, usize) -> u32 + Sync) {
        let (x0, y0, x1, y1) = self.rect;
        let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
        let w = self.width;
        let stride = w * 4;
        let step = self.step;
        let run = |y: usize, b: &mut [u8], r: &mut [u8]| {
            let y = y0 + y * step;
            if step > 1 {
                // Only decimate inside a dirty patch. Copy the first sampled
                // row to the rest of each block, including a short final block.
                let (first, others) = b.split_at_mut(stride);
                let first = &mut first[x0 * 4..x1 * 4];
                for (i, block) in first.chunks_mut(step * 4).enumerate() {
                    let x = x0 + i * step;
                    let mut bgra = [0; 4];
                    let mut rgba = [0; 4];
                    write_rgba_and_bgra_premul(&mut rgba, &mut bgra, sample(x, y, y * w + x));
                    if !r.is_empty() {
                        let start = x * 4;
                        for p in r[start..start + block.len()].chunks_exact_mut(4) {
                            p.copy_from_slice(&rgba);
                        }
                    }
                    for p in block.chunks_exact_mut(4) {
                        p.copy_from_slice(&bgra);
                    }
                }
                for row in others.chunks_exact_mut(stride) {
                    row[x0 * 4..x1 * 4].copy_from_slice(first);
                }
                if !r.is_empty() {
                    let (first, others) = r.split_at_mut(stride);
                    for row in others.chunks_exact_mut(stride) {
                        row[x0 * 4..x1 * 4].copy_from_slice(&first[x0 * 4..x1 * 4]);
                    }
                }
                return;
            }
            let b = &mut b[x0 * 4..x1 * 4];
            if r.is_empty() {
                for (x, slot) in (x0..x1).zip(b.chunks_exact_mut(4)) {
                    write_rgba_and_bgra_premul(&mut [0; 4], slot, sample(x, y, y * w + x));
                }
            } else {
                for ((x, slot), rgba) in (x0..x1)
                    .zip(b.chunks_exact_mut(4))
                    .zip(r[x0 * 4..x1 * 4].chunks_exact_mut(4))
                {
                    write_rgba_and_bgra_premul(rgba, slot, sample(x, y, y * w + x));
                }
            }
        };
        let b = &mut self.bgra[y0 * stride..y1 * stride];
        let r = if self.rgba.is_empty() {
            &mut [][..]
        } else {
            &mut self.rgba[y0 * stride..y1 * stride]
        };
        #[cfg(not(target_family = "wasm"))]
        if parallel_dirty_region(x1 - x0, y1 - y0) {
            if r.is_empty() {
                b.par_chunks_mut(stride * step)
                    .enumerate()
                    .with_min_len(16)
                    .for_each(|(y, b)| run(y, b, &mut []));
            } else {
                b.par_chunks_mut(stride * step)
                    .zip(r.par_chunks_mut(stride * step))
                    .enumerate()
                    .with_min_len(16)
                    .for_each(|(y, (b, r))| run(y, b, r));
            }
            return;
        }
        let mut rows = r.chunks_mut(stride * step);
        for (y, b) in b.chunks_mut(stride * step).enumerate() {
            run(y, b, rows.next().unwrap_or(&mut []));
        }
    }
}

#[inline(always)]
fn over_opaque(dst: u32, src: u32, a: u32) -> u32 {
    let channel =
        |shift: u32| div_255_round(((src >> shift) & 255) * a + ((dst >> shift) & 255) * (255 - a));
    0xff000000 | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

impl LiveDocument {
    pub fn ensure_composite_cache_rgba(&mut self) {
        if !self.updates.reduced.rects().is_empty() {
            self.finish_reduced_preview();
        }
        self.update_cache(true, 1);
    }

    pub(crate) fn ensure_display_cache(&mut self) {
        if !self.updates.reduced.rects().is_empty() {
            self.finish_reduced_preview();
        }
        self.update_cache(false, 1);
    }

    // Estimate overload from completed incremental display composites only.
    // Full redraws, proofs and file/recording reads always use native pixels.
    fn preview_step(&mut self, full: bool) -> usize {
        let drawing = !full
            && !self.composite_dirty
            && !self.black_white_preview
            && self.tile_undo_recorder.is_some()
            && (self.active_stroke.is_some() || self.in_brush_preview())
            && !self.layers.iter().any(|l| l.scene_3d.is_some());
        let area = self
            .updates
            .draw
            .rects()
            .iter()
            .map(|&(x, y, x1, y1)| u64::from(x1 - x) * u64::from(y1 - y))
            .sum::<u64>();
        if !drawing || area < 128 * 1024 || self.updates.slow_frames < 2 {
            if !drawing || !self.updates.reduced.rects().is_empty() {
                self.finish_reduced_preview();
            }
            return 1;
        }
        2
    }

    fn update_display(&mut self, step: usize, straight: bool) {
        if self.black_white_preview {
            self.ensure_composite_cache_rgba();
            return;
        }
        let timed = self.tile_undo_recorder.is_some()
            && !self.composite_dirty
            && !self.present_full_dirty
            && self.dirty_rect.is_some()
            && (!straight || !self.composite_cache_rgba.is_empty());
        let start = timed.then(crate::clock::MonotonicInstant::now);
        self.update_cache(straight, step);
        if let Some(start) = start {
            self.updates
                .observe_composite(start.elapsed().as_micros(), step);
        }
    }

    fn update_cache(&mut self, straight: bool, step: usize) {
        let required = self.width as usize * self.height as usize * 4;
        let allocate_rgba = straight || !self.composite_cache_rgba.is_empty();
        let rebuild = self.composite_dirty
            || self.composite_cache_bgra_premul.len() != required
            || (allocate_rgba && self.composite_cache_rgba.len() != required);
        let mut changes = std::mem::take(&mut self.updates.draw);
        if rebuild {
            if !self.tier_cache.valid {
                self.compact_inactive_layers();
            }
            if allocate_rgba {
                self.composite_cache_rgba.resize(required, 0);
            }
            self.composite_cache_bgra_premul.resize(required, 0);
            changes.clear();
            changes.add((0, 0, self.width, self.height));
        } else if changes.bounds() != self.dirty_rect {
            changes.clear();
            if let Some(rect) = self.dirty_rect {
                changes.add(rect);
            }
        }
        for &rect in changes.rects() {
            self.render_patch(rect, step);
        }
        if step > 1 {
            self.updates.reduced.extend(&changes);
        }
        self.composite_dirty = false;
        self.dirty_rect = None;
    }

    fn render_patch(&mut self, (rx0, ry0, rx1, ry1): Region, step: usize) {
        let w = self.width as usize;
        let h = self.height as usize;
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

            let grouped = self.has_groups();
            let mut patch = Patch {
                width: w,
                rect: (rx0, ry0, rx1.min(self.width), ry1.min(self.height)),
                step,
                rgba: &mut self.composite_cache_rgba,
                bgra: &mut self.composite_cache_bgra_premul,
            };
            if let Some(active_idx) = tier_active_idx {
                let active = &self.layers[active_idx];
                let active_layer = active.visible.then(|| {
                    Self::build_prepared_layer(
                        &self.active_text_preview,
                        &self.layer_adjust_preview,
                        self.width,
                        self.height,
                        active,
                        self.shared_brush.as_ref(),
                    )
                });
                let text = self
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
                #[cfg(not(target_family = "wasm"))]
                let can_use_gpu = step == 1 && active_layer.is_some() && text.is_none();
                if self.tier_cache.above_needs_exact_walk {
                    let mut tail: Vec<_> = active_layer.into_iter().chain(text).collect();
                    for l in &self.layers[active_idx + 1..] {
                        if l.visible {
                            tail.push(Self::build_prepared_layer(
                                &self.active_text_preview,
                                &self.layer_adjust_preview,
                                self.width,
                                self.height,
                                l,
                                None,
                            ));
                        }
                    }
                    #[cfg(not(target_family = "wasm"))]
                    if can_use_gpu
                        && let Some((layer, upper)) = tail.split_first()
                        && self
                            .tier_cache
                            .compose_gpu(layer, upper, patch.rect, patch.bgra, patch.rgba)
                            .is_some()
                    {
                        return;
                    }
                    let below = &self.tier_cache.below_argb;
                    let clip = &self.tier_cache.below_clip_alpha;
                    patch.paint(|x, y, i| {
                        composite_layers_step(&tail, x as i32, y as i32, i, below[i], clip[i]).0
                    });
                    return;
                }
                #[cfg(not(target_family = "wasm"))]
                if can_use_gpu
                    && let Some(layer) = &active_layer
                    && self
                        .tier_cache
                        .compose_gpu(layer, &[], patch.rect, patch.bgra, patch.rgba)
                        .is_some()
                {
                    return;
                }
                let below = &self.tier_cache.below_argb;
                let clip = &self.tier_cache.below_clip_alpha;
                let above = self.tier_cache.above_argb.as_deref();
                if let Some(PreparedLayer {
                    opacity_u8,
                    clipping_mask: false,
                    blend_mode: CanvasLayerBlendMode::Normal,
                    source: LayerPixelSource::Direct(pixels),
                }) = &active_layer
                    && above.is_none()
                    && text.is_none()
                    && pixels.len() >= w * h
                    && (self.tier_cache.below_opaque || *opacity_u8 == 255)
                {
                    let opacity = *opacity_u8;
                    if !self.tier_cache.below_opaque {
                        patch.paint(|_, _, i| blend_normal_fast_argb(below[i], pixels[i]));
                    } else if opacity == 255 {
                        patch.paint(|_, _, i| over_opaque(below[i], pixels[i], pixels[i] >> 24));
                    } else {
                        patch.paint(|_, _, i| {
                            let src = pixels[i];
                            over_opaque(below[i], src, div_255_round((src >> 24) * opacity))
                        });
                    }
                    return;
                }
                patch.paint(|x, y, i| {
                    let (mut color, mut alpha) = (below[i], clip[i]);
                    if let Some(layer) = &active_layer {
                        (color, alpha) =
                            composite_single_layer(layer, x as i32, y as i32, i, color, alpha);
                    }
                    if let Some(t) = &text {
                        color = composite_single_layer(t, x as i32, y as i32, i, color, alpha).0;
                    }
                    if let Some(above) = above
                        && above[i] >> 24 != 0
                    {
                        color = blend_normal_fast_argb(color, above[i]);
                    }
                    color
                });
            } else if grouped {
                let mut nodes = Self::prepared_visible_nodes_from(
                    &self.layers,
                    &self.selected_layer_id,
                    false,
                    &self.active_text_preview,
                    &self.layer_adjust_preview,
                    self.width,
                    self.height,
                    self.shared_brush.as_ref(),
                );
                let prefix = if preview_on_other_layer
                    || shared_on_other_layer
                    || self.active_text_preview.is_some()
                {
                    0
                } else {
                    group_prefix_len(&self.layers, &self.selected_layer_id, &mut nodes)
                };
                if prefix == 0 {
                    patch
                        .paint(|x, y, i| composite_nodes_pixel_argb(&nodes, x as i32, y as i32, i));
                } else {
                    self.tier_cache.prepare_prefix(
                        &self.selected_layer_id,
                        self.width,
                        self.height,
                        &nodes[..prefix],
                    );
                    let cache = &self.tier_cache;
                    patch.paint(|x, y, i| {
                        composite_nodes_step(
                            &nodes[prefix..],
                            x as i32,
                            y as i32,
                            i,
                            cache.below_argb[i],
                            cache.below_clip_alpha[i],
                        )
                        .0
                    });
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
                patch.paint(|x, y, i| composite_pixel_argb(&prepared, x as i32, y as i32, i));
            }
        }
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

    /// Pack disjoint regions in one pull. A failed capacity check must not
    /// consume a stroke preview. Proof modes use the existing one-rect path.
    pub(super) fn try_pack_bgra(
        &mut self,
        output: Option<&mut [u8]>,
        rects: &mut [[u32; 4]],
    ) -> Option<i32> {
        if self.present_full_dirty || self.black_white_preview || self.mirror_preview {
            return None;
        }
        if self.updates.present.rects().len() < 2 && self.updates.reduced.rects().is_empty() {
            return None;
        }
        let step = self.preview_step(false);
        let regions = self.updates.present;
        let parts = regions.rects();
        if parts.len() < 2
            || parts.len() > rects.len()
            || regions.bounds() != self.present_dirty_rect
        {
            return None;
        }
        let (x, y, x1, y1) = regions.bounds()?;
        if x1 > self.width || y1 > self.height {
            return None;
        }
        let bytes = |r: Region| (r.2 - r.0) as usize * (r.3 - r.1) as usize * 4;
        let total: usize = parts.iter().copied().map(bytes).sum();
        // Require a useful saving before paying for extra texture uploads.
        if total + 4096 * parts.len() >= bytes((x, y, x1, y1)) {
            return None;
        }
        let Some(dst) = output.filter(|out| out.len() >= total) else {
            return Some(-(total.min(i32::MAX as usize) as i32));
        };
        self.update_display(step, false);
        let stride = self.width as usize * 4;
        let mut offset = 0;
        for (desc, &r) in rects.iter_mut().zip(parts) {
            let (x, y, x1, y1) = r;
            *desc = [x, y, x1 - x, y1 - y];
            let n = (x1 - x) as usize * 4;
            for row in y..y1 {
                let start = row as usize * stride + x as usize * 4;
                dst[offset..offset + n]
                    .copy_from_slice(&self.composite_cache_bgra_premul[start..start + n]);
                offset += n;
            }
        }
        self.updates.present.clear();
        self.present_dirty_rect = None;
        Some(parts.len() as i32)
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
        let step = self.preview_step(is_full);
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
            self.updates.present.clear();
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

        self.update_display(step, false);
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
        self.updates.present.clear();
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
        let step = self.preview_step(is_full || self.composite_cache_rgba.is_empty());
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
            self.updates.present.clear();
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

        self.update_display(step, true);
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
        self.updates.present.clear();
        self.present_dirty_rect = None;
        self.present_full_dirty = false;
        (status, w, h, dx0, sy0, rw, rh)
    }

    pub fn ensure_composite_rgba(&mut self, apply_view_proof: bool) -> Vec<u8> {
        // Unproofed copies feed clipboard PNG, reference cards and MC bake textures.
        if !apply_view_proof {
            self.finish_3d_previews();
        }
        self.ensure_composite_cache_rgba();
        let mut out = vec![0u8; self.composite_cache_rgba.len()];
        self.write_composite_rgba_into(&mut out, apply_view_proof);
        out
    }
}
