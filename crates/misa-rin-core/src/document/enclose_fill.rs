//! A temporary lasso only bounds the search. Never install it as a selection:
//! an existing feathered selection clips the final colour exactly once.
use super::{LiveDocument, Point2, Scene3dProxyMode, mix_selected_argb};
use misa_rin_engine::api::bucket_fill::{EncloseOptions, enclose_fill_patch};
use misa_rin_formats::preferences::EncloseFillPreferences;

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

impl LiveDocument {
    pub fn apply_enclose_fill(
        &mut self,
        points: &[Point2],
        color: u32,
        settings: EncloseFillPreferences,
        history_limit: usize,
    ) -> bool {
        let Some(idx) = self.selected_layer_index() else {
            return false;
        };
        let layer = &self.layers[idx];
        if layer.is_group || self.is_effective_locked(idx) || layer.text.is_some() {
            return false;
        }
        let id = layer.id.clone();
        let projected = layer.scene_3d.is_some();
        let stride = self.width as usize;
        let margin = usize::from(settings.gap.min(64)).div_ceil(2).max(2) + 1;
        let Some(scope) = Scope::from_path(points, stride, self.height as usize, margin) else {
            return false;
        };
        let reference = if settings.all_layers {
            Some(self.composite_argb_region(
                scope.left,
                scope.top,
                scope.left + scope.width,
                scope.top + scope.height,
            ))
        } else if projected {
            Some(scope.crop(&layer.pixels, stride))
        } else {
            None
        };
        if projected && !self.begin_3d_stroke_proxy(&id, Scene3dProxyMode::Overlay) {
            return false;
        }

        // Sample upper layers only at potential ink pixels. An empty layer
        // above the destination must not make ink below it safe to cover.
        // Group headers follow their children, so the upper slice retains
        // the parent chain needed to honour group visibility and opacity.
        let above = Self::prepared_visible_nodes_from(
            &self.layers[idx + 1..],
            &id,
            &self.active_text_preview,
            &self.layer_adjust_preview,
            self.width,
            self.height,
            self.shared_brush.as_ref(),
        );
        let mut patch = enclose_fill_patch(
            scope.width,
            scope.crop(&self.layers[idx].pixels, stride),
            reference.as_deref(),
            &scope.mask,
            color,
            EncloseOptions {
                target: settings.target,
                tolerance: settings.tolerance,
                gap: settings.gap,
                expand: settings.expand,
                antialias: settings.antialias,
                canvas_edge: settings.canvas_edge,
            },
            |i| {
                let x = scope.left + i % scope.width;
                let y = scope.top + i / scope.width;
                super::composite_nodes_pixel_argb(&above, x as i32, y as i32, y * stride + x) >> 24
                    != 0
            },
        );
        let x = scope.left + patch.left as usize;
        let y = scope.top + patch.top as usize;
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
