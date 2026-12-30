//! Three-tier (`Below / Active / Above`) composite cache, pixel blending kernels, and sampling.

use super::*;

#[cfg(not(target_family = "wasm"))]
mod gpu;

/// Three-tier active-layer composite cache (`Below / Active / Above`).
///
/// Rebuilt lazily when the active layer selection, layer stack ordering, or non-active layers
/// change; preserved across opacity tweaks, layer-adjust drag previews, free-transform previews,
/// filter previews, and live text previews on the active layer.
#[derive(Default)]
pub(super) struct ThreeTierCompositeCache {
    #[cfg(not(target_family = "wasm"))]
    gpu: Option<gpu::Stack>,
    pub(super) valid: bool,
    pub(super) active_layer_id: String,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) below_argb: Vec<u32>,
    pub(super) below_opaque: bool,
    pub(super) group_prefix: Option<usize>,
    pub(super) below_clip_alpha: Vec<u8>,
    /// Pre-composited visible layers strictly above `active_layer_id` when they are all
    /// `Normal` blend mode and do not clip to `active_layer_id`.
    pub(super) above_argb: Option<Vec<u32>>,
    pub(super) has_above_layers: bool,
    /// True when `active_layer_id` sits below a clipping mask chain or non-normal above stack,
    /// in which case `below_argb` + `below_clip_alpha` still accelerates compositing from `active` upward.
    pub(super) above_needs_exact_walk: bool,
}

impl LiveDocument {
    // -------------------------------------------------------------------------
    // Compositing (3-Tier Below/Active/Above Cache + Fast Integer Normal Path)
    // -------------------------------------------------------------------------

    pub(super) fn build_prepared_layer<'a>(
        active_text_preview: &'a Option<ActiveTextPreview>,
        layer_adjust_preview: &'a Option<LayerAdjustPreview>,
        width: u32,
        height: u32,
        l: &'a LiveLayer,
        shared: Option<&'a SharedBrush>,
    ) -> PreparedLayer<'a> {
        let source = if let Some(s) = shared.filter(|s| s.layer_id == l.id) {
            LayerPixelSource::Rows {
                pixels: &s.source,
                rows: &s.rows,
            }
        } else if let Some(proxy) = l.scene_3d.as_ref().and_then(|s| s.active_proxy.as_deref()) {
            LayerPixelSource::Direct(proxy.preview_argb.as_slice())
        } else if let Some(pixels) = layer_adjust_preview
            .as_ref()
            .and_then(|adj| adj.projected_pixels(&l.id))
        {
            LayerPixelSource::Direct(pixels)
        } else if let Some(tp) = active_text_preview.as_ref() {
            if tp.editing_layer_id.as_deref() == Some(l.id.as_str()) {
                LayerPixelSource::TextBitmap {
                    bitmap: &tp.bitmap,
                    left: tp.bitmap.left + tp.drag_dx,
                    top: tp.bitmap.top + tp.drag_dy,
                }
            } else if let Some(adj) = layer_adjust_preview.as_ref() {
                if adj.contains_layer(&l.id) {
                    LayerPixelSource::AdjustOffset {
                        pixels: l.pixels.as_slice(),
                        overflow: l.overflow.as_ref(),
                        dx: adj.dx,
                        dy: adj.dy,
                        crop_outside: adj.crop_outside,
                        canvas_w: width as i32,
                        canvas_h: height as i32,
                    }
                } else {
                    LayerPixelSource::from_layer(l, width, height)
                }
            } else {
                LayerPixelSource::from_layer(l, width, height)
            }
        } else if let Some(adj) = layer_adjust_preview.as_ref() {
            if adj.contains_layer(&l.id) {
                LayerPixelSource::AdjustOffset {
                    pixels: l.pixels.as_slice(),
                    overflow: l.overflow.as_ref(),
                    dx: adj.dx,
                    dy: adj.dy,
                    crop_outside: adj.crop_outside,
                    canvas_w: width as i32,
                    canvas_h: height as i32,
                }
            } else {
                LayerPixelSource::from_layer(l, width, height)
            }
        } else {
            LayerPixelSource::from_layer(l, width, height)
        };

        PreparedLayer {
            opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
            clipping_mask: l.clipping_mask,
            blend_mode: blend_to_rin(l.blend_mode.clone()),
            source,
        }
    }

    pub(super) fn prepared_visible_layers_from<'a>(
        layers: &'a [LiveLayer],
        selected_layer_id: &str,
        active_text_preview: &'a Option<ActiveTextPreview>,
        layer_adjust_preview: &'a Option<LayerAdjustPreview>,
        width: u32,
        height: u32,
        shared: Option<&'a SharedBrush>,
    ) -> Vec<PreparedLayer<'a>> {
        let mut out = Vec::with_capacity(layers.len() + 1);
        let new_text_preview = active_text_preview
            .as_ref()
            .filter(|tp| tp.editing_layer_id.is_none());
        let mut inserted_new_text = false;
        for l in layers {
            if l.visible {
                out.push(Self::build_prepared_layer(
                    active_text_preview,
                    layer_adjust_preview,
                    width,
                    height,
                    l,
                    shared,
                ));
            }
            if !inserted_new_text && l.id == selected_layer_id {
                if let Some(tp) = new_text_preview {
                    out.push(PreparedLayer {
                        opacity_u8: 255,
                        clipping_mask: false,
                        blend_mode: CanvasLayerBlendMode::Normal,
                        source: LayerPixelSource::TextBitmap {
                            bitmap: &tp.bitmap,
                            left: tp.bitmap.left + tp.drag_dx,
                            top: tp.bitmap.top + tp.drag_dy,
                        },
                    });
                    inserted_new_text = true;
                }
            }
        }
        if !inserted_new_text {
            if let Some(tp) = new_text_preview {
                out.push(PreparedLayer {
                    opacity_u8: 255,
                    clipping_mask: false,
                    blend_mode: CanvasLayerBlendMode::Normal,
                    source: LayerPixelSource::TextBitmap {
                        bitmap: &tp.bitmap,
                        left: tp.bitmap.left + tp.drag_dx,
                        top: tp.bitmap.top + tp.drag_dy,
                    },
                });
            }
        }
        out
    }

    pub(super) fn prepared_visible_layers(&self) -> Vec<PreparedLayer<'_>> {
        Self::prepared_visible_layers_from(
            &self.layers,
            &self.selected_layer_id,
            &self.active_text_preview,
            &self.layer_adjust_preview,
            self.width,
            self.height,
            self.shared_brush.as_ref(),
        )
    }

    pub(super) fn prepared_visible_nodes_from<'a>(
        layers: impl IntoIterator<Item = &'a LiveLayer> + Clone,
        selected_layer_id: &str,
        skip_selected: bool,
        active_text_preview: &'a Option<ActiveTextPreview>,
        layer_adjust_preview: &'a Option<LayerAdjustPreview>,
        width: u32,
        height: u32,
        shared: Option<&'a SharedBrush>,
    ) -> Vec<PreparedNode<'a>> {
        let new_text_preview = active_text_preview
            .as_ref()
            .filter(|tp| tp.editing_layer_id.is_none());
        let mut inserted_new_text = false;

        fn build_children<'a>(
            layers: impl IntoIterator<Item = &'a LiveLayer> + Clone,
            parent_id: Option<&str>,
            selected_layer_id: &str,
            skip_selected: bool,
            active_text_preview: &'a Option<ActiveTextPreview>,
            new_text_preview: Option<&'a ActiveTextPreview>,
            inserted_new_text: &mut bool,
            layer_adjust_preview: &'a Option<LayerAdjustPreview>,
            width: u32,
            height: u32,
            shared: Option<&'a SharedBrush>,
        ) -> Vec<PreparedNode<'a>> {
            let mut out = Vec::new();
            for l in layers.clone() {
                if l.parent_id.as_deref() != parent_id
                    || (skip_selected && l.id == selected_layer_id)
                {
                    continue;
                }
                if l.visible {
                    if l.is_group {
                        let children = build_children(
                            layers.clone(),
                            Some(l.id.as_str()),
                            selected_layer_id,
                            skip_selected,
                            active_text_preview,
                            new_text_preview,
                            inserted_new_text,
                            layer_adjust_preview,
                            width,
                            height,
                            shared,
                        );
                        let blend_mode = blend_to_rin(l.blend_mode.clone());
                        out.push(PreparedNode::Group {
                            opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
                            clipping_mask: l.clipping_mask,
                            pass_through: blend_mode == CanvasLayerBlendMode::PassThrough,
                            blend_mode: if blend_mode == CanvasLayerBlendMode::PassThrough {
                                CanvasLayerBlendMode::Normal
                            } else {
                                blend_mode
                            },
                            children,
                        });
                    } else {
                        out.push(PreparedNode::Leaf(LiveDocument::build_prepared_layer(
                            active_text_preview,
                            layer_adjust_preview,
                            width,
                            height,
                            l,
                            shared,
                        )));
                    }
                }
                if !*inserted_new_text && l.id == selected_layer_id {
                    if let Some(tp) = new_text_preview {
                        out.push(PreparedNode::Leaf(PreparedLayer {
                            opacity_u8: 255,
                            clipping_mask: false,
                            blend_mode: CanvasLayerBlendMode::Normal,
                            source: LayerPixelSource::TextBitmap {
                                bitmap: &tp.bitmap,
                                left: tp.bitmap.left + tp.drag_dx,
                                top: tp.bitmap.top + tp.drag_dy,
                            },
                        }));
                        *inserted_new_text = true;
                    }
                }
            }
            out
        }

        let mut roots = build_children(
            layers,
            None,
            selected_layer_id,
            skip_selected,
            active_text_preview,
            new_text_preview,
            &mut inserted_new_text,
            layer_adjust_preview,
            width,
            height,
            shared,
        );
        if !inserted_new_text {
            if let Some(tp) = new_text_preview {
                roots.push(PreparedNode::Leaf(PreparedLayer {
                    opacity_u8: 255,
                    clipping_mask: false,
                    blend_mode: CanvasLayerBlendMode::Normal,
                    source: LayerPixelSource::TextBitmap {
                        bitmap: &tp.bitmap,
                        left: tp.bitmap.left + tp.drag_dx,
                        top: tp.bitmap.top + tp.drag_dy,
                    },
                }));
            }
        }
        roots
    }

    pub(super) fn prepared_visible_nodes(&self) -> Vec<PreparedNode<'_>> {
        Self::prepared_visible_nodes_from(
            &self.layers,
            &self.selected_layer_id,
            false,
            &self.active_text_preview,
            &self.layer_adjust_preview,
            self.width,
            self.height,
            self.shared_brush.as_ref(),
        )
    }

    /// Ensure the `Below / Active / Above` three-tier composite cache is valid for `selected_layer_id`.
    /// Returns the index of `selected_layer_id` if the tier cache is ready to use.
    pub(super) fn ensure_tier_cache(&mut self) -> Option<usize> {
        if self.has_groups() {
            #[cfg(not(target_family = "wasm"))]
            {
                self.tier_cache.gpu = None;
            }
            return None;
        }
        let active_idx = self.selected_layer_index()?;
        let w = self.width as usize;
        let h = self.height as usize;
        let pixel_count = w.saturating_mul(h);
        if pixel_count == 0 {
            return None;
        }
        // Only engage tier caching when there is at least one other layer to amortize.
        if self.layers.len() < 2 {
            #[cfg(not(target_family = "wasm"))]
            {
                self.tier_cache.gpu = None;
            }
            self.tier_cache.valid = false;
            return None;
        }
        let active_id = &self.selected_layer_id;
        if self.tier_cache.valid
            && self.tier_cache.group_prefix.is_none()
            && self.tier_cache.active_layer_id == *active_id
            && self.tier_cache.width == self.width
            && self.tier_cache.height == self.height
            && self.tier_cache.below_argb.len() == pixel_count
            && self.tier_cache.below_clip_alpha.len() == pixel_count
        {
            return Some(active_idx);
        }

        #[cfg(not(target_family = "wasm"))]
        {
            self.tier_cache.gpu = None;
        }
        // Build `below` cache for layers `[0..active_idx)`.
        let below_prepared: Vec<PreparedLayer<'_>> = self.layers[..active_idx]
            .iter()
            .filter(|l| l.visible)
            .map(|l| PreparedLayer {
                opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
                clipping_mask: l.clipping_mask,
                blend_mode: blend_to_rin(l.blend_mode.clone()),
                source: LayerPixelSource::from_layer(l, self.width, self.height),
            })
            .collect();

        self.tier_cache.below_argb.resize(pixel_count, 0);
        self.tier_cache.below_clip_alpha.resize(pixel_count, 0);
        if below_prepared.is_empty() {
            self.tier_cache.below_argb.fill(0);
            self.tier_cache.below_clip_alpha.fill(0);
        } else if below_prepared.len() == 1
            && !below_prepared[0].clipping_mask
            && below_prepared[0].opacity_u8 == 255
            && matches!(below_prepared[0].source, LayerPixelSource::Direct(_))
        {
            // Fast memcpy for single opaque-opacity background layer below.
            if let LayerPixelSource::Direct(src) = below_prepared[0].source {
                let copy_n = src.len().min(pixel_count);
                self.tier_cache.below_argb[..copy_n].copy_from_slice(&src[..copy_n]);
                for i in 0..copy_n {
                    self.tier_cache.below_clip_alpha[i] = ((src[i] >> 24) & 0xff) as u8;
                }
                if copy_n < pixel_count {
                    self.tier_cache.below_argb[copy_n..].fill(0);
                    self.tier_cache.below_clip_alpha[copy_n..].fill(0);
                }
            }
        } else {
            #[cfg(not(target_family = "wasm"))]
            if pixel_count > COMPOSITE_PARALLEL_PIXEL_THRESHOLD && h >= 16 {
                let stripe_rows = 16usize;
                let stripe_px = w * stripe_rows;
                let below_argb = &mut self.tier_cache.below_argb[..pixel_count];
                let below_clip = &mut self.tier_cache.below_clip_alpha[..pixel_count];
                below_argb
                    .par_chunks_mut(stripe_px)
                    .zip(below_clip.par_chunks_mut(stripe_px))
                    .enumerate()
                    .for_each(|(si, (c_chunk, a_chunk))| {
                        let y_start = si * stripe_rows;
                        let rows = c_chunk.len() / w;
                        for ry in 0..rows {
                            let y = y_start + ry;
                            let row_off = ry * w;
                            let full_row = y * w;
                            let yi = y as i32;
                            for x in 0..w {
                                let (c, clip) = composite_layers_step(
                                    &below_prepared,
                                    x as i32,
                                    yi,
                                    full_row + x,
                                    0,
                                    0,
                                );
                                c_chunk[row_off + x] = c;
                                a_chunk[row_off + x] = clip;
                            }
                        }
                    });
            } else {
                for y in 0..h {
                    let row = y * w;
                    for x in 0..w {
                        let idx = row + x;
                        let (c, clip) =
                            composite_layers_step(&below_prepared, x as i32, y as i32, idx, 0, 0);
                        self.tier_cache.below_argb[idx] = c;
                        self.tier_cache.below_clip_alpha[idx] = clip;
                    }
                }
            }
            #[cfg(target_family = "wasm")]
            for y in 0..h {
                let row = y * w;
                for x in 0..w {
                    let idx = row + x;
                    let (c, clip) =
                        composite_layers_step(&below_prepared, x as i32, y as i32, idx, 0, 0);
                    self.tier_cache.below_argb[idx] = c;
                    self.tier_cache.below_clip_alpha[idx] = clip;
                }
            }
        }

        self.tier_cache.group_prefix = None;
        self.tier_cache.below_opaque = self.tier_cache.below_argb.iter().all(|&p| p >> 24 == 255);
        // Build `above` cache for visible layers `(active_idx + 1..)` when safe.
        let above_prepared: Vec<PreparedLayer<'_>> = self.layers[active_idx + 1..]
            .iter()
            .filter(|l| l.visible)
            .map(|l| PreparedLayer {
                opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
                clipping_mask: l.clipping_mask,
                blend_mode: blend_to_rin(l.blend_mode.clone()),
                source: LayerPixelSource::from_layer(l, self.width, self.height),
            })
            .collect();

        self.tier_cache.has_above_layers = !above_prepared.is_empty();
        let can_precomposite_above = !above_prepared.is_empty()
            && above_prepared
                .iter()
                .all(|l| l.blend_mode == CanvasLayerBlendMode::Normal && !l.clipping_mask);

        if above_prepared.is_empty() {
            self.tier_cache.above_argb = None;
            self.tier_cache.above_needs_exact_walk = false;
        } else if can_precomposite_above {
            let mut above_buf = self
                .tier_cache
                .above_argb
                .take()
                .unwrap_or_else(|| vec![0u32; pixel_count]);
            above_buf.resize(pixel_count, 0);
            #[cfg(not(target_family = "wasm"))]
            if pixel_count > COMPOSITE_PARALLEL_PIXEL_THRESHOLD && h >= 16 {
                let stripe_rows = 16usize;
                let stripe_px = w * stripe_rows;
                above_buf[..pixel_count]
                    .par_chunks_mut(stripe_px)
                    .enumerate()
                    .for_each(|(si, c_chunk)| {
                        let y_start = si * stripe_rows;
                        let rows = c_chunk.len() / w;
                        for ry in 0..rows {
                            let y = y_start + ry;
                            let row_off = ry * w;
                            let full_row = y * w;
                            let yi = y as i32;
                            for x in 0..w {
                                let (c, _) = composite_layers_step(
                                    &above_prepared,
                                    x as i32,
                                    yi,
                                    full_row + x,
                                    0,
                                    0,
                                );
                                c_chunk[row_off + x] = c;
                            }
                        }
                    });
            } else {
                for y in 0..h {
                    let row = y * w;
                    for x in 0..w {
                        let idx = row + x;
                        let (c, _) =
                            composite_layers_step(&above_prepared, x as i32, y as i32, idx, 0, 0);
                        above_buf[idx] = c;
                    }
                }
            }
            #[cfg(target_family = "wasm")]
            for y in 0..h {
                let row = y * w;
                for x in 0..w {
                    let idx = row + x;
                    let (c, _) =
                        composite_layers_step(&above_prepared, x as i32, y as i32, idx, 0, 0);
                    above_buf[idx] = c;
                }
            }
            self.tier_cache.above_argb = Some(above_buf);
            self.tier_cache.above_needs_exact_walk = false;
        } else {
            self.tier_cache.above_argb = None;
            self.tier_cache.above_needs_exact_walk = true;
        }

        self.tier_cache.active_layer_id = self.selected_layer_id.clone();
        self.tier_cache.width = self.width;
        self.tier_cache.height = self.height;
        self.tier_cache.valid = true;
        Some(active_idx)
    }

    pub fn composite_argb(&self) -> Vec<u32> {
        self.composite_argb_region(0, 0, self.width as usize, self.height as usize)
    }

    pub(super) fn composite_argb_region(
        &self,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
    ) -> Vec<u32> {
        let mut composite = Vec::with_capacity((x1 - x0) * (y1 - y0));
        if self.has_groups() {
            let nodes = self.prepared_visible_nodes();
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * self.width as usize + x;
                    composite.push(composite_nodes_pixel_argb(&nodes, x as i32, y as i32, idx));
                }
            }
        } else {
            let prepared = self.prepared_visible_layers();
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * self.width as usize + x;
                    composite.push(composite_pixel_argb(&prepared, x as i32, y as i32, idx));
                }
            }
        }
        composite
    }

    pub fn sample_composite_argb(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        if self.has_groups() {
            let nodes = self.prepared_visible_nodes();
            Some(composite_nodes_pixel_argb(&nodes, x, y, idx))
        } else {
            let prepared = self.prepared_visible_layers();
            Some(composite_pixel_argb(&prepared, x, y, idx))
        }
    }

    /// Sample the raw, unblended pixel color (`0xFFRRGGBB`, or `0` if transparent / out of bounds)
    /// directly from the active visible layer—ignoring blend mode, layer opacity, clipping mask,
    /// and underlying layers. If the active layer is hidden or transparent at `(x, y)`, falls back
    /// from top to bottom through the remaining visible layers.
    ///
    /// Note: `LiveLayer.pixels`, 3D proxy `preview_argb`, and `ActiveTextPreview.bitmap` all store
    /// straight (unpremultiplied) RGB channels, so masking `raw & 0x00FF_FFFF` recovers the exact
    /// original layer color without unpremultiplication drift.
    pub fn sample_raw_layer_argb(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        if let Some(tp) = self
            .active_text_preview
            .as_ref()
            .filter(|tp| tp.editing_layer_id.is_none())
        {
            let raw = LayerPixelSource::TextBitmap {
                bitmap: &tp.bitmap,
                left: tp.bitmap.left + tp.drag_dx,
                top: tp.bitmap.top + tp.drag_dy,
            }
            .sample(x, y, idx);
            if ((raw >> 24) & 0xff) > 0 {
                return 0xFF00_0000 | (raw & 0x00FF_FFFF);
            }
        }
        let selected_idx = self.selected_layer_index();
        if let Some(active_idx) = selected_idx {
            if let Some(layer) = self.layers.get(active_idx) {
                if !layer.is_group && self.is_effective_visible(active_idx) {
                    let prepared = Self::build_prepared_layer(
                        &self.active_text_preview,
                        &self.layer_adjust_preview,
                        self.width,
                        self.height,
                        layer,
                        self.shared_brush.as_ref(),
                    );
                    let raw = prepared.source.sample(x, y, idx);
                    if ((raw >> 24) & 0xff) > 0 {
                        return 0xFF00_0000 | (raw & 0x00FF_FFFF);
                    }
                }
            }
        }
        for (i, layer) in self.layers.iter().enumerate().rev() {
            if Some(i) == selected_idx || layer.is_group || !self.is_effective_visible(i) {
                continue;
            }
            let prepared = Self::build_prepared_layer(
                &self.active_text_preview,
                &self.layer_adjust_preview,
                self.width,
                self.height,
                layer,
                self.shared_brush.as_ref(),
            );
            let raw = prepared.source.sample(x, y, idx);
            if ((raw >> 24) & 0xff) > 0 {
                return 0xFF00_0000 | (raw & 0x00FF_FFFF);
            }
        }
        0
    }

    /// Sample eyedropper ARGB at `(x, y)`.
    /// - `ignore_layer_effects == false`: composites all visible layers (`sample_composite_argb`).
    /// - `ignore_layer_effects == true`: reads raw unblended layer color (`sample_raw_layer_argb`).
    pub fn sample_eyedropper_argb(&self, x: i32, y: i32, ignore_layer_effects: bool) -> u32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        if ignore_layer_effects {
            self.sample_raw_layer_argb(x, y)
        } else {
            self.sample_composite_argb(x, y).unwrap_or(0)
        }
    }

    // -------------------------------------------------------------------------
    // Pixel Painting Helpers (calling misa-rin-engine CPU brush / spray / bucket)
    // -------------------------------------------------------------------------
}

pub(super) enum LayerPixelSource<'a> {
    Sparse(&'a sparse_pixels::Tiles),
    Direct(&'a [u32]),
    Rows {
        pixels: &'a [u32],
        rows: &'a [Vec<u32>],
    },
    AdjustOffset {
        pixels: &'a [u32],
        overflow: Option<&'a LayerOverflowBuffer>,
        dx: i32,
        dy: i32,
        crop_outside: bool,
        canvas_w: i32,
        canvas_h: i32,
    },
    TextBitmap {
        bitmap: &'a RenderedTextBitmap,
        left: i32,
        top: i32,
    },
}

impl<'a> LayerPixelSource<'a> {
    #[inline]
    pub(super) fn sample(&self, x: i32, y: i32, index: usize) -> u32 {
        match *self {
            LayerPixelSource::Sparse(t) => t.pixel(x as usize, y as usize),
            LayerPixelSource::Direct(pixels) => pixels.get(index).copied().unwrap_or(0),
            LayerPixelSource::Rows { pixels, rows } => rows
                .get(y as usize)
                .and_then(|row| row.get(x as usize))
                .or_else(|| pixels.get(index))
                .copied()
                .unwrap_or(0),
            LayerPixelSource::AdjustOffset {
                pixels,
                overflow,
                dx,
                dy,
                crop_outside,
                canvas_w,
                canvas_h,
            } => {
                if !crop_outside {
                    if let Some(ov) = overflow {
                        let sx = x - dx - ov.origin_x;
                        let sy = y - dy - ov.origin_y;
                        if sx >= 0 && sy >= 0 && sx < ov.width as i32 && sy < ov.height as i32 {
                            return ov
                                .pixels
                                .get((sy as usize) * (ov.width as usize) + (sx as usize))
                                .copied()
                                .unwrap_or(0);
                        }
                        return 0;
                    }
                }
                let sx = x - dx;
                let sy = y - dy;
                if sx >= 0 && sy >= 0 && sx < canvas_w && sy < canvas_h {
                    pixels
                        .get((sy as usize) * (canvas_w as usize) + (sx as usize))
                        .copied()
                        .unwrap_or(0)
                } else {
                    0
                }
            }
            LayerPixelSource::TextBitmap { bitmap, left, top } => {
                let lx = x - left;
                let ly = y - top;
                if lx < 0 || ly < 0 || lx >= bitmap.width as i32 || ly >= bitmap.height as i32 {
                    return 0;
                }
                let off = ((ly as usize) * (bitmap.width as usize) + (lx as usize)) * 4;
                let a = bitmap.pixels[off + 3] as u32;
                if a == 0 {
                    return 0;
                }
                let r = bitmap.pixels[off] as u32;
                let g = bitmap.pixels[off + 1] as u32;
                let b = bitmap.pixels[off + 2] as u32;
                (a << 24) | (r << 16) | (g << 8) | b
            }
        }
    }
}

pub(super) struct PreparedLayer<'a> {
    pub(super) opacity_u8: u32,
    pub(super) clipping_mask: bool,
    pub(super) blend_mode: CanvasLayerBlendMode,
    pub(super) source: LayerPixelSource<'a>,
}

/// Fast exact integer division by 255 with rounding (`(x + 127) / 255` for all `x <= 255 * 255`).
#[inline(always)]
pub(super) fn div_255_round(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

/// Write straight RGBA8 and premultiplied BGRA8 simultaneously for a single ARGB pixel.
#[inline(always)]
pub(super) fn write_rgba_and_bgra_premul(rgba_slot: &mut [u8], bgra_slot: &mut [u8], color: u32) {
    let r = ((color >> 16) & 0xff) as u8;
    let g = ((color >> 8) & 0xff) as u8;
    let b = (color & 0xff) as u8;
    let a = ((color >> 24) & 0xff) as u8;
    rgba_slot[0] = r;
    rgba_slot[1] = g;
    rgba_slot[2] = b;
    rgba_slot[3] = a;
    if a == 255 {
        bgra_slot[0] = b;
        bgra_slot[1] = g;
        bgra_slot[2] = r;
        bgra_slot[3] = 255;
    } else if a == 0 {
        bgra_slot[0] = 0;
        bgra_slot[1] = 0;
        bgra_slot[2] = 0;
        bgra_slot[3] = 0;
    } else {
        let a32 = a as u32;
        bgra_slot[0] = div_255_round(b as u32 * a32) as u8;
        bgra_slot[1] = div_255_round(g as u32 * a32) as u8;
        bgra_slot[2] = div_255_round(r as u32 * a32) as u8;
        bgra_slot[3] = a;
    }
}

/// Fast pure-integer `Normal` (Porter-Duff Source-Over) blending for ARGB (`0xAARRGGBB`) pixels,
/// avoiding per-pixel `f64` conversion while keeping rounding precision within 0–1 LSB.
#[inline(always)]
pub(super) fn blend_normal_fast_argb(dst: u32, src: u32) -> u32 {
    let sa = (src >> 24) & 0xff;
    if sa == 0 {
        return dst;
    }
    let da = (dst >> 24) & 0xff;
    if sa == 255 || da == 0 {
        return src;
    }
    let inv_sa = 255 - sa;
    if da == 255 {
        let sr = (src >> 16) & 0xff;
        let sg = (src >> 8) & 0xff;
        let sb = src & 0xff;
        let dr = (dst >> 16) & 0xff;
        let dg = (dst >> 8) & 0xff;
        let db = dst & 0xff;
        let r = div_255_round(sr * sa + dr * inv_sa);
        let g = div_255_round(sg * sa + dg * inv_sa);
        let b = div_255_round(sb * sa + db * inv_sa);
        return 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }
    let da_eff = div_255_round(da * inv_sa);
    let out_a = sa + da_eff;
    if out_a == 0 {
        return 0;
    }
    let sr = (src >> 16) & 0xff;
    let sg = (src >> 8) & 0xff;
    let sb = src & 0xff;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let half = out_a >> 1;
    let r = ((sr * sa + dr * da_eff + half) / out_a).min(255);
    let g = ((sg * sa + dg * da_eff + half) / out_a).min(255);
    let b = ((sb * sa + db * da_eff + half) / out_a).min(255);
    (out_a.min(255) << 24) | (r << 16) | (g << 8) | b
}

#[inline(always)]
pub(super) fn composite_single_layer(
    layer: &PreparedLayer<'_>,
    x: i32,
    y: i32,
    index: usize,
    color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    if layer.opacity_u8 == 0 {
        if !layer.clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    let src = layer.source.sample(x, y, index);
    let src_a = (src >> 24) & 0xff;
    if !layer.clipping_mask && src_a == 0 {
        clip_mask = 0;
    }
    if src_a == 0 {
        return (color, clip_mask);
    }
    let mut effective_a = if layer.opacity_u8 == 255 {
        src_a
    } else {
        div_255_round(src_a * layer.opacity_u8)
    };
    if layer.clipping_mask {
        if clip_mask == 0 {
            return (color, clip_mask);
        }
        effective_a = div_255_round(effective_a * clip_mask as u32);
    }
    if effective_a == 0 {
        if !layer.clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    if !layer.clipping_mask {
        clip_mask = effective_a as u8;
    }
    let effective_color = (effective_a << 24) | (src & 0x00FF_FFFF);
    let out_color = if (color >> 24) == 0 {
        effective_color
    } else if layer.blend_mode == CanvasLayerBlendMode::Normal {
        blend_normal_fast_argb(color, effective_color)
    } else {
        blend_argb(color, effective_color, layer.blend_mode, index)
    };
    (out_color, clip_mask)
}

#[inline]
pub(super) fn composite_layers_step(
    layers: &[PreparedLayer<'_>],
    x: i32,
    y: i32,
    index: usize,
    mut color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    for layer in layers {
        (color, clip_mask) = composite_single_layer(layer, x, y, index, color, clip_mask);
    }
    (color, clip_mask)
}

#[inline]
pub(super) fn composite_pixel_argb(
    layers: &[PreparedLayer<'_>],
    x: i32,
    y: i32,
    index: usize,
) -> u32 {
    composite_layers_step(layers, x, y, index, 0, 0).0
}

pub(super) enum PreparedNode<'a> {
    Leaf(PreparedLayer<'a>),
    Group {
        opacity_u8: u32,
        clipping_mask: bool,
        blend_mode: CanvasLayerBlendMode,
        pass_through: bool,
        children: Vec<PreparedNode<'a>>,
    },
}

#[inline(always)]
fn lerp_premul_argb_u8(dst: u32, src: u32, factor_u8: u32) -> u32 {
    if factor_u8 == 0 {
        return dst;
    }
    if factor_u8 >= 255 {
        return src;
    }
    let inv = 255 - factor_u8;
    let da = (dst >> 24) & 0xff;
    let sa = (src >> 24) & 0xff;
    let out_a = div_255_round(da * inv + sa * factor_u8);
    if out_a == 0 {
        return 0;
    }
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let sr = (src >> 16) & 0xff;
    let sg = (src >> 8) & 0xff;
    let sb = src & 0xff;

    let r_num = dr * da * inv + sr * sa * factor_u8;
    let g_num = dg * da * inv + sg * sa * factor_u8;
    let b_num = db * da * inv + sb * sa * factor_u8;
    let denom = out_a * 255;
    let half = denom >> 1;
    let r = ((r_num + half) / denom).min(255);
    let g = ((g_num + half) / denom).min(255);
    let b = ((b_num + half) / denom).min(255);
    (out_a.min(255) << 24) | (r << 16) | (g << 8) | b
}

#[inline(always)]
fn composite_argb_pixel_onto(
    src: u32,
    opacity_u8: u32,
    clipping_mask: bool,
    blend_mode: CanvasLayerBlendMode,
    index: usize,
    color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    if opacity_u8 == 0 {
        if !clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    let src_a = (src >> 24) & 0xff;
    if !clipping_mask && src_a == 0 {
        clip_mask = 0;
    }
    if src_a == 0 {
        return (color, clip_mask);
    }
    let mut effective_a = if opacity_u8 == 255 {
        src_a
    } else {
        div_255_round(src_a * opacity_u8)
    };
    if clipping_mask {
        if clip_mask == 0 {
            return (color, clip_mask);
        }
        effective_a = div_255_round(effective_a * clip_mask as u32);
    }
    if effective_a == 0 {
        if !clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    if !clipping_mask {
        clip_mask = effective_a as u8;
    }
    let effective_color = (effective_a << 24) | (src & 0x00FF_FFFF);
    let out_color = if (color >> 24) == 0 {
        effective_color
    } else if blend_mode == CanvasLayerBlendMode::Normal
        || blend_mode == CanvasLayerBlendMode::PassThrough
    {
        blend_normal_fast_argb(color, effective_color)
    } else {
        blend_argb(color, effective_color, blend_mode, index)
    };
    (out_color, clip_mask)
}

pub(super) fn composite_nodes_step(
    nodes: &[PreparedNode<'_>],
    x: i32,
    y: i32,
    index: usize,
    mut color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    for node in nodes {
        match node {
            PreparedNode::Leaf(layer) => {
                (color, clip_mask) = composite_single_layer(layer, x, y, index, color, clip_mask);
            }
            PreparedNode::Group {
                opacity_u8,
                clipping_mask,
                blend_mode,
                pass_through,
                children,
            } => {
                if *opacity_u8 == 0 || children.is_empty() {
                    if !*clipping_mask {
                        clip_mask = 0;
                    }
                    continue;
                }
                if *pass_through {
                    if *opacity_u8 == 255 && !*clipping_mask {
                        (color, clip_mask) =
                            composite_nodes_step(children, x, y, index, color, clip_mask);
                    } else {
                        let mask_u8 = if *clipping_mask {
                            if clip_mask == 0 {
                                continue;
                            }
                            div_255_round(*opacity_u8 * clip_mask as u32)
                        } else {
                            *opacity_u8
                        };
                        let (g_color, _) =
                            composite_nodes_step(children, x, y, index, color, clip_mask);
                        color = lerp_premul_argb_u8(color, g_color, mask_u8);
                        if !*clipping_mask {
                            clip_mask = ((g_color >> 24) & 0xff) as u8;
                        }
                    }
                } else {
                    let (group_px, _) = composite_nodes_step(children, x, y, index, 0, 0);
                    (color, clip_mask) = composite_argb_pixel_onto(
                        group_px,
                        *opacity_u8,
                        *clipping_mask,
                        *blend_mode,
                        index,
                        color,
                        clip_mask,
                    );
                }
            }
        }
    }
    (color, clip_mask)
}

#[inline]
pub(super) fn composite_nodes_pixel_argb(
    nodes: &[PreparedNode<'_>],
    x: i32,
    y: i32,
    index: usize,
) -> u32 {
    composite_nodes_step(nodes, x, y, index, 0, 0).0
}

/// Resolve the active layer's position in the *prepared* tree, not the flat
/// layer vector. A fully passing group can be opened without changing the
/// incoming color/clip. Keep isolated and partly opaque groups intact.
pub(super) fn group_prefix_len(
    layers: &[LiveLayer],
    active: &str,
    nodes: &mut Vec<PreparedNode<'_>>,
) -> usize {
    let Some(mut layer) = layers.iter().find(|l| l.id == active) else {
        return 0;
    };
    let mut path = Vec::new();
    loop {
        if !layer.visible || path.len() > 64 {
            return 0;
        }
        path.push(
            layers
                .iter()
                .take_while(|l| l.id != layer.id)
                .filter(|l| l.visible && l.parent_id == layer.parent_id)
                .count(),
        );
        let Some(parent) = &layer.parent_id else {
            break;
        };
        let Some(next) = layers.iter().find(|l| &l.id == parent) else {
            return 0;
        };
        layer = next;
    }
    let mut at = 0;
    while let Some(i) = path.pop() {
        at += i;
        if path.is_empty() {
            break;
        }
        let Some(PreparedNode::Group {
            children,
            pass_through: true,
            opacity_u8: 255,
            clipping_mask: false,
            ..
        }) = nodes.get_mut(at)
        else {
            break;
        };
        if children.is_empty() {
            break;
        }
        let children = std::mem::take(children);
        nodes.splice(at..=at, children);
    }
    at.min(nodes.len())
}

impl ThreeTierCompositeCache {
    /// Cache the cumulative background, including pass-through blending and
    /// the previous clipping alpha, never a pass-through group in isolation.
    pub(super) fn prepare_prefix(
        &mut self,
        active: &str,
        w: u32,
        h: u32,
        prefix: &[PreparedNode<'_>],
    ) {
        if self.valid
            && self.group_prefix == Some(prefix.len())
            && self.active_layer_id == active
            && self.width == w
            && self.height == h
        {
            return;
        }
        self.above_argb = None;
        self.width = w;
        self.height = h;
        self.active_layer_id = active.to_owned();
        self.group_prefix = Some(prefix.len());
        let w = w as usize;
        let len = w * h as usize;
        self.below_argb.resize(len, 0);
        self.below_clip_alpha.resize(len, 0);
        let row = |(y, (color, clip)): (usize, (&mut [u32], &mut [u8]))| {
            for (x, (c, a)) in color.iter_mut().zip(clip).enumerate() {
                (*c, *a) = composite_nodes_step(prefix, x as i32, y as i32, y * w + x, 0, 0);
            }
        };
        #[cfg(not(target_family = "wasm"))]
        if len > COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
            self.below_argb
                .par_chunks_mut(w)
                .zip(self.below_clip_alpha.par_chunks_mut(w))
                .enumerate()
                .for_each(row);
            self.valid = true;
            return;
        }
        self.below_argb
            .chunks_mut(w)
            .zip(self.below_clip_alpha.chunks_mut(w))
            .enumerate()
            .for_each(row);
        self.valid = true;
    }
}

impl<'a> LayerPixelSource<'a> {
    fn from_layer(l: &'a LiveLayer, w: u32, h: u32) -> Self {
        if let Some(t) = l.pixels.tiles(w, h) {
            Self::Sparse(t)
        } else {
            Self::Direct(l.pixels.as_slice())
        }
    }
}
