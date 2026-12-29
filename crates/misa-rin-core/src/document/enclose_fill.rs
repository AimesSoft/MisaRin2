//! A temporary lasso only bounds the search. Never install it as a selection:
//! an existing feathered selection clips the final colour exactly once.
use super::{LiveDocument, Point2, Scene3dProxyMode, mix_selected_argb};
use misa_rin_engine::api::bucket_fill::{
    CrossFill, CrossReference, EncloseOptions, EncloseTarget, enclose_fill_patch,
};
use misa_rin_formats::preferences::{EncloseFillPreferences, EncloseMode};

fn options(settings: EncloseFillPreferences) -> EncloseOptions {
    EncloseOptions {
        target: settings.target,
        tolerance: settings.tolerance,
        gap: settings.gap,
        expand: settings.expand,
        antialias: settings.antialias,
        canvas_edge: settings.canvas_edge,
    }
}

struct Scope {
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    mask: Vec<u8>,
}

impl Scope {
    fn from_path(points: &[Point2], w: usize, h: usize, margin: usize) -> Option<Self> {
        if points.len() < 3 || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return None;
        }
        let (mut min, mut max) = (points[0], points[0]);
        for p in points {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        if max.x - min.x < 1. || max.y - min.y < 1. {
            return None;
        }
        let left = (min.x.floor() as usize).saturating_sub(margin);
        let top = (min.y.floor() as usize).saturating_sub(margin);
        let right = (max.x.ceil() as usize).saturating_add(margin).min(w);
        let bottom = (max.y.ceil() as usize).saturating_add(margin).min(h);
        if left >= right || top >= bottom {
            return None;
        }
        let (width, height) = (right - left, bottom - top);
        let mut mask = vec![0; width * height];
        let mut any = false;
        super::polygon_spans(points, top..bottom, |y, a, b| {
            let x0 = ((a - 0.5).ceil() as usize).clamp(left, right);
            let x1 = ((b - 0.5).ceil() as usize).clamp(left, right);
            if x0 < x1 {
                let row = (y - top) * width;
                mask[row + (x0 - left)..row + (x1 - left)].fill(255);
                any = true;
            }
        });
        any.then_some(Self {
            left,
            top,
            width,
            height,
            mask,
        })
    }

    fn crop(&self, pixels: &[u32], stride: usize) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.mask.len());
        for y in self.top..self.top + self.height {
            let start = y * stride + self.left;
            out.extend_from_slice(&pixels[start..start + self.width]);
        }
        out
    }
}

fn sample_mask(
    mask: &mut [u8],
    width: usize,
    nodes: &[super::PreparedNode<'_>],
    accepts: impl Fn(u32) -> bool + Sync,
) {
    let sample = |(i, p): (usize, &mut u8)| {
        let c = super::composite_nodes_pixel_argb(nodes, (i % width) as i32, (i / width) as i32, i);
        *p = u8::from(accepts(c));
    };
    #[cfg(not(target_family = "wasm"))]
    {
        use rayon::prelude::*;
        mask.par_iter_mut()
            .enumerate()
            .with_min_len(32768)
            .for_each(sample);
    }
    #[cfg(target_family = "wasm")]
    mask.iter_mut().enumerate().for_each(sample);
}

impl LiveDocument {
    /// Prefer the visible linework above the paint layer. Sampling a coloured
    /// flat below it as well would make every prefilled region look like ink.
    pub(crate) fn prepare_cross_fill(
        &mut self,
        settings: EncloseFillPreferences,
    ) -> Option<Box<CrossFill>> {
        let idx = self.selected_layer_index()?;
        let layer = &self.layers[idx];
        if layer.is_group || self.is_effective_locked(idx) || layer.text.is_some() {
            return None;
        }
        let width = self.width as usize;
        let opts = EncloseOptions {
            target: EncloseTarget::WhiteOrTransparent,
            ..options(settings)
        };
        let mut paper = vec![1; layer.pixels.len()];
        let mut sample_reference = |layers: &[super::LiveLayer]| {
            let nodes = Self::prepared_visible_nodes_from(
                layers,
                &layer.id,
                true,
                &self.active_text_preview,
                &self.layer_adjust_preview,
                self.width,
                self.height,
                self.shared_brush.as_ref(),
            );
            if nodes.is_empty() {
                return false;
            }
            sample_mask(&mut paper, width, &nodes, |c| opts.accepts(c));
            paper.contains(&0)
        };
        // Above the ink, fall back to the full composite excluding the paint
        // layer. With no reference ink at all, protect strokes on this layer.
        let reference = if settings.all_layers && sample_reference(&self.layers[idx + 1..]) {
            CrossReference::Above
        } else if settings.all_layers && idx > 0 && sample_reference(&self.layers) {
            CrossReference::Below
        } else {
            for (m, &px) in paper.iter_mut().zip(layer.pixels.iter()) {
                *m = u8::from(opts.accepts(px));
            }
            CrossReference::Current
        };
        let flat = if reference == CrossReference::Above && settings.ignore_exterior {
            // Keep group headers above the destination for visibility and
            // opacity, but never include the line art's own antialiased edges.
            let layers = self.layers[..=idx]
                .iter()
                .chain(self.layers[idx + 1..].iter().filter(|l| l.is_group));
            let nodes = Self::prepared_visible_nodes_from(
                layers,
                &layer.id,
                false,
                &self.active_text_preview,
                &self.layer_adjust_preview,
                self.width,
                self.height,
                self.shared_brush.as_ref(),
            );
            // The ink tolerance must not erase a pale flat. Transparent and
            // white paper alone supply no additional boundary.
            let mut mask = vec![0; paper.len()];
            sample_mask(&mut mask, width, &nodes, |c| {
                c >> 24 != 0 && c & 0xffffff != 0xffffff
            });
            (mask.contains(&1) && mask.contains(&0)).then_some(mask)
        } else {
            None
        };
        self.cross_fill_cache
            .start_with_flat(
                width,
                paper,
                opts,
                settings.ignore_exterior,
                reference,
                flat,
            )
            .map(Box::new)
    }

    pub fn apply_enclose_fill(
        &mut self,
        points: &[Point2],
        color: u32,
        settings: EncloseFillPreferences,
        history_limit: usize,
    ) -> bool {
        let cross = if settings.mode == EncloseMode::Cross {
            let Some(&first) = points.first() else {
                return false;
            };
            let Some(mut cross) = self.prepare_cross_fill(settings) else {
                return false;
            };
            let mut prev = first;
            for p in points {
                cross.extend([prev.x, prev.y], [p.x, p.y]);
                prev = *p;
            }
            Some(cross)
        } else {
            None
        };
        self.commit_enclose_fill(points, color, settings, history_limit, cross)
    }

    pub(crate) fn commit_enclose_fill(
        &mut self,
        points: &[Point2],
        color: u32,
        settings: EncloseFillPreferences,
        history_limit: usize,
        cross: Option<Box<CrossFill>>,
    ) -> bool {
        let Some(idx) = self.selected_layer_index() else {
            return false;
        };
        let layer = &self.layers[idx];
        if layer.is_group || self.is_effective_locked(idx) || layer.text.is_some() {
            return false;
        }
        if layer.alpha_lock && color >> 24 == 0 {
            return false;
        }
        let id = layer.id.clone();
        let projected = layer.scene_3d.is_some();
        let stride = self.width as usize;
        let scope = if settings.mode == EncloseMode::Enclose {
            // Gap prediction can inspect ten more pixels along a stroke
            // beyond the gap itself. Retain that context outside the lasso.
            let margin = if settings.gap == 0 {
                3
            } else {
                usize::from(settings.gap.min(64)) + 12
            };
            let Some(scope) = Scope::from_path(points, stride, self.height as usize, margin) else {
                return false;
            };
            Some(scope)
        } else {
            if cross.as_ref().and_then(|c| c.bounds()).is_none() {
                return false;
            }
            None
        };
        // A 3D proxy replaces the active pixels. Capture its reference first.
        let projected_reference = scope.as_ref().filter(|_| projected).map(|s| {
            if settings.all_layers {
                self.composite_argb_region(s.left, s.top, s.left + s.width, s.top + s.height)
            } else {
                s.crop(&layer.pixels, stride)
            }
        });
        if projected && !self.begin_3d_stroke_proxy(&id, Scene3dProxyMode::Overlay) {
            return false;
        }

        let (left, top, width) = scope
            .as_ref()
            .map_or((0, 0, stride), |s| (s.left, s.top, s.width));
        let dst = &self.layers[idx].pixels;
        let mut patch = if let Some(scope) = scope {
            // Group headers follow their children, so the upper slice retains
            // the parent chain needed to honour group visibility and opacity.
            let nodes_from = |start: usize| {
                Self::prepared_visible_nodes_from(
                    &self.layers[start..],
                    &id,
                    false,
                    &self.active_text_preview,
                    &self.layer_adjust_preview,
                    self.width,
                    self.height,
                    self.shared_brush.as_ref(),
                )
            };
            let sample = |nodes: &[super::PreparedNode<'_>], i: usize| {
                let x = left + i % width;
                let y = top + i / width;
                super::composite_nodes_pixel_argb(nodes, x as i32, y as i32, y * stride + x)
            };
            let above = nodes_from(idx + 1);
            let paper = EncloseOptions {
                target: EncloseTarget::WhiteOrTransparent,
                ..options(settings)
            };
            let ink_above = |i| !paper.accepts(sample(&above, i));
            // Ignore lower flats when the lasso actually covers upper ink.
            // Include existing paint on the destination as a barrier. White-only
            // mode still needs the visible white backing below a transparent layer.
            let reference = if projected || !settings.all_layers {
                projected_reference
            } else if idx > 0
                && settings.target != EncloseTarget::White
                && !above.is_empty()
                && scope
                    .mask
                    .iter()
                    .enumerate()
                    .any(|(i, &m)| m != 0 && ink_above(i))
            {
                let nodes = nodes_from(idx);
                Some((0..scope.mask.len()).map(|i| sample(&nodes, i)).collect())
            } else {
                Some(self.composite_argb_region(left, top, left + width, top + scope.height))
            };
            enclose_fill_patch(
                width,
                scope.crop(dst, stride),
                reference.as_deref(),
                &scope.mask,
                color,
                options(settings),
                ink_above,
            )
        } else {
            cross.unwrap().into_patch(dst, color)
        };
        let x = left + patch.left as usize;
        let y = top + patch.top as usize;
        let w = patch.width as usize;
        let h = patch.height as usize;
        let layer = &self.layers[idx];
        let mut changed = w != 0 && h != 0;
        if changed && (layer.alpha_lock || self.selection_mask.is_some()) {
            changed = false;
            for (dy, row) in patch.pixels.chunks_exact_mut(w).enumerate() {
                let offset = (y + dy) * stride + x;
                for (dx, px) in row.iter_mut().enumerate() {
                    let i = offset + dx;
                    let old = layer.pixels[i];
                    if layer.alpha_lock {
                        *px = if old >> 24 == 0 {
                            old
                        } else {
                            (old & 0xff00_0000) | (*px & 0x00ff_ffff)
                        };
                    }
                    if let Some(mask) = &self.selection_mask {
                        *px = mix_selected_argb(old, *px, mask[i]);
                    }
                    changed |= old != *px;
                }
            }
        }
        if !changed {
            if projected {
                self.cancel_3d_stroke_proxy(&id);
            }
            return false;
        }
        let (x0, y0, x1, y1) = (x as i32, y as i32, (x + w) as i32, (y + h) as i32);
        if !projected {
            self.begin_tile_undo(&id, history_limit);
            self.record_tile_undo_rect(&id, x0, y0, x1, y1);
        }
        let dst = self.layers[idx].pixels_mut();
        for (dy, row) in patch.pixels.chunks_exact(w).enumerate() {
            let offset = (y + dy) * stride + x;
            dst[offset..offset + w].copy_from_slice(row);
        }
        if projected {
            return self.commit_3d_stroke_proxy(
                &id,
                Some((x as u32, y as u32, w as u32, h as u32)),
                history_limit,
            );
        }
        self.layers[idx].thumb_dirty = true;
        self.commit_tile_undo(history_limit);
        self.mark_layer_changed_rect(&id, x0, y0, x1, y1, true);
        true
    }
}
