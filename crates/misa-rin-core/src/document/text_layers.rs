//! Horizontal/vertical manga text layout, rasterization, live preview, and hit-testing.

use super::*;

/// Real-pixel live preview state for an active manga text editing/creation session.
#[derive(Clone)]
pub struct ActiveTextPreview {
    /// Existing layer id when re-editing an existing text layer; `None` when creating a new one.
    pub editing_layer_id: Option<String>,
    /// Original `RinTextData` before edits (for lossless Esc cancel / rollback).
    pub original_data: Option<RinTextData>,
    /// Rasterized RGBA8 bitmap of the current text draft.
    pub bitmap: RenderedTextBitmap,
    /// Interactive pointer drag offset applied on top of `bitmap.left / top` without re-rasterizing.
    pub drag_dx: i32,
    pub drag_dy: i32,
    /// Previously dirtied canvas rectangle as half-open `(x0, y0, x1, y1)`.
    pub dirty_bounds: Option<(i32, i32, i32, i32)>,
}

impl LiveDocument {
    // -------------------------------------------------------------------------
    // Manga Horizontal / Vertical Text Layer Rendering & Real-Pixel Live Preview
    // -------------------------------------------------------------------------

    pub fn to_creative_text_data(data: &RinTextData) -> CreativeTextData {
        CreativeTextData {
            text: data.text.clone(),
            origin_x: data.origin_x,
            origin_y: data.origin_y,
            font_size: data.font_size,
            font_family: data.font_family.clone(),
            color: argb_to_rgba_arr(data.color),
            line_height: data.line_height,
            letter_spacing: data.letter_spacing,
            max_width: data.max_width,
            align: match data.align {
                RinTextAlign::Center => CreativeTextAlign::Center,
                RinTextAlign::Right | RinTextAlign::End => CreativeTextAlign::Right,
                _ => CreativeTextAlign::Left,
            },
            orientation: match data.orientation {
                RinTextOrientation::Horizontal => CreativeTextOrientation::Horizontal,
                RinTextOrientation::Vertical => CreativeTextOrientation::Vertical,
            },
            antialias: data.antialias,
            stroke_enabled: data.stroke_enabled,
            stroke_width: data.stroke_width,
            stroke_color: argb_to_rgba_arr(data.stroke_color),
            bold: data.bold,
            italic: data.italic,
            underline: data.underline,
            strikethrough: data.strikethrough,
            rotation_deg: data.rotation_deg,
            box_height: data.box_height,
        }
    }

    pub fn rasterize_text_bitmap(
        text_engine: &mut TextEngine,
        data: &RinTextData,
    ) -> Result<RenderedTextBitmap, String> {
        let creative_data = Self::to_creative_text_data(data);
        text_engine
            .rasterize(&creative_data)
            .map_err(|e| e.to_string())
    }

    pub fn rasterize_text_with_geometry(
        text_engine: &mut TextEngine,
        data: &RinTextData,
    ) -> Result<(RenderedTextBitmap, TextLayoutGeometry), String> {
        let creative_data = Self::to_creative_text_data(data);
        text_engine
            .rasterize_with_geometry(&creative_data)
            .map_err(|e| e.to_string())
    }

    pub fn layout_text_geometry(
        text_engine: &mut TextEngine,
        data: &RinTextData,
    ) -> TextLayoutGeometry {
        let creative_data = Self::to_creative_text_data(data);
        text_engine.layout_geometry(&creative_data)
    }

    /// Replace `active_text_preview` and dirty only `old_bounds ∪ new_bounds`.
    pub fn set_active_text_preview(&mut self, mut preview: Option<ActiveTextPreview>) {
        let old_rect = self
            .active_text_preview
            .as_ref()
            .and_then(|p| p.dirty_bounds);
        let old_edit_id = self
            .active_text_preview
            .as_ref()
            .and_then(|p| p.editing_layer_id.clone());
        let new_rect = preview.as_mut().and_then(|p| {
            let rect = text_bitmap_dirty_rect(&p.bitmap, p.drag_dx, p.drag_dy);
            p.dirty_bounds = rect;
            rect
        });
        let new_edit_id = preview.as_ref().and_then(|p| p.editing_layer_id.clone());
        let old_layer_bounds = old_edit_id
            .as_deref()
            .and_then(|id| self.layers.iter().find(|l| l.id == id))
            .and_then(|l| self.non_transparent_bounds(&l.pixels))
            .map(|r| {
                (
                    r.left.floor() as i32 - 2,
                    r.top.floor() as i32 - 2,
                    r.right.ceil() as i32 + 2,
                    r.bottom.ceil() as i32 + 2,
                )
            });
        let new_layer_bounds = new_edit_id
            .as_deref()
            .and_then(|id| self.layers.iter().find(|l| l.id == id))
            .and_then(|l| self.non_transparent_bounds(&l.pixels))
            .map(|r| {
                (
                    r.left.floor() as i32 - 2,
                    r.top.floor() as i32 - 2,
                    r.right.ceil() as i32 + 2,
                    r.bottom.ceil() as i32 + 2,
                )
            });

        self.active_text_preview = preview;

        let mut dirty = union_i32_rect(old_rect, new_rect);
        if old_edit_id != new_edit_id {
            dirty = union_i32_rect(dirty, old_layer_bounds);
            dirty = union_i32_rect(dirty, new_layer_bounds);
        }
        if let Some((x0, y0, x1, y1)) = dirty {
            self.mark_changed_rect(x0, y0, x1, y1, false);
        } else {
            self.mark_overlay_changed();
        }
    }

    /// Translate the active live text preview without re-rasterizing glyphs.
    pub fn offset_active_text_preview(&mut self, drag_dx: i32, drag_dy: i32) -> bool {
        let Some(tp) = self.active_text_preview.as_mut() else {
            return false;
        };
        if tp.drag_dx == drag_dx && tp.drag_dy == drag_dy {
            return false;
        }
        let old_rect = tp.dirty_bounds;
        tp.drag_dx = drag_dx;
        tp.drag_dy = drag_dy;
        let new_rect = text_bitmap_dirty_rect(&tp.bitmap, drag_dx, drag_dy);
        tp.dirty_bounds = new_rect;
        if let Some((x0, y0, x1, y1)) = union_i32_rect(old_rect, new_rect) {
            self.mark_changed_rect(x0, y0, x1, y1, false);
        } else {
            self.mark_overlay_changed();
        }
        true
    }

    /// Return the actual rasterized bounding box of `active_text_preview` expanded by `pad` pixels.
    pub fn active_text_preview_bounds(&self, pad: f64) -> Option<Rect2D> {
        let tp = self.active_text_preview.as_ref()?;
        if tp.bitmap.width == 0 || tp.bitmap.height == 0 {
            return None;
        }
        let left = (tp.bitmap.left + tp.drag_dx) as f64 - pad;
        let top = (tp.bitmap.top + tp.drag_dy) as f64 - pad;
        let right = (tp.bitmap.left + tp.drag_dx + tp.bitmap.width as i32) as f64 + pad;
        let bottom = (tp.bitmap.top + tp.drag_dy + tp.bitmap.height as i32) as f64 + pad;
        Some(Rect2D {
            left,
            top,
            right,
            bottom,
        })
    }

    /// Write an already-rasterized `RenderedTextBitmap` into `layer_id` and store `data`.
    pub fn write_rendered_text_into_layer(
        &mut self,
        layer_id: &str,
        rendered: &RenderedTextBitmap,
        drag_dx: i32,
        drag_dy: i32,
        data: RinTextData,
    ) -> Result<(), String> {
        let Some(idx) = self.layer_index(layer_id) else {
            return Err("未找到目标文本图层".to_string());
        };
        let old_bounds = self
            .non_transparent_bounds(&self.layers[idx].pixels)
            .map(|r| {
                (
                    r.left.floor() as i32 - 2,
                    r.top.floor() as i32 - 2,
                    r.right.ceil() as i32 + 2,
                    r.bottom.ceil() as i32 + 2,
                )
            });
        let w = self.width as usize;
        let h = self.height as usize;
        let mut pixels = vec![0u32; w * h];
        let bw = rendered.width as usize;
        let bh = rendered.height as usize;
        let base_left = rendered.left + drag_dx;
        let base_top = rendered.top + drag_dy;
        for y in 0..bh {
            let cy = base_top + y as i32;
            if cy < 0 || cy >= self.height as i32 {
                continue;
            }
            for x in 0..bw {
                let cx = base_left + x as i32;
                if cx < 0 || cx >= self.width as i32 {
                    continue;
                }
                let off = (y * bw + x) * 4;
                let a = rendered.pixels[off + 3] as u32;
                if a == 0 {
                    continue;
                }
                let r = rendered.pixels[off] as u32;
                let g = rendered.pixels[off + 1] as u32;
                let b = rendered.pixels[off + 2] as u32;
                pixels[(cy as usize) * w + (cx as usize)] = (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
        self.layers[idx].set_pixels_owned(pixels);
        self.layers[idx].overflow = None;
        self.layers[idx].text_box_size = Some((
            rendered.bounds_width.max(1.0),
            rendered.bounds_height.max(1.0),
        ));
        self.layers[idx].text = Some(data);
        self.layers[idx].thumb_dirty = true;
        let new_bounds = text_bitmap_dirty_rect(rendered, drag_dx, drag_dy);
        if let Some((x0, y0, x1, y1)) = union_i32_rect(old_bounds, new_bounds) {
            self.mark_layer_changed_rect(layer_id, x0, y0, x1, y1, true);
        } else {
            self.mark_changed(true);
        }
        Ok(())
    }

    pub fn render_text_into_layer(
        &mut self,
        text_engine: &mut TextEngine,
        layer_id: &str,
        data: RinTextData,
    ) -> Result<(), String> {
        let rendered = Self::rasterize_text_bitmap(text_engine, &data)?;
        self.write_rendered_text_into_layer(layer_id, &rendered, 0, 0, data)
    }

    /// Compute `(origin_x, origin_y, box_width, box_height, rotation_deg)` for a text layer.
    pub(super) fn text_layer_local_box(
        &self,
        layer: &LiveLayer,
    ) -> Option<(f64, f64, f64, f64, f64)> {
        let td = layer.text.as_ref()?;
        let rot = if td.rotation_deg.is_finite() {
            td.rotation_deg as f64
        } else {
            0.0
        };
        let ox = td.origin_x as f64;
        let oy = td.origin_y as f64;
        let explicit_w = td
            .max_width
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v as f64);
        let explicit_h = td
            .box_height
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v as f64);

        if let Some((cw, ch)) = layer.text_box_size {
            let bw = (cw as f64).max(explicit_w.unwrap_or(1.0)).max(1.0);
            let bh = (ch as f64).max(explicit_h.unwrap_or(1.0)).max(1.0);
            return Some((ox, oy, bw, bh, rot));
        }

        if rot.abs() < 1e-4 {
            if let Some(b) = self.non_transparent_bounds(&layer.pixels) {
                if explicit_w.is_none() && explicit_h.is_none() {
                    return Some((b.left, b.top, b.width().max(1.0), b.height().max(1.0), 0.0));
                }
                let est_w = explicit_w.unwrap_or_else(|| (b.right - ox).max(b.width()));
                let est_h = explicit_h.unwrap_or_else(|| (b.bottom - oy).max(b.height()));
                let left = ox.min(b.left);
                let top = oy.min(b.top);
                let right = (ox + est_w).max(b.right);
                let bottom = (oy + est_h).max(b.bottom);
                return Some((
                    left,
                    top,
                    (right - left).max(1.0),
                    (bottom - top).max(1.0),
                    0.0,
                ));
            }
        }

        let lines: Vec<&str> = td.text.split('\n').collect();
        let line_count = lines.len().max(1) as f64;
        let max_chars = lines
            .iter()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(1)
            .max(1) as f64;
        let fs = (td.font_size as f64).clamp(6.0, 1000.0);
        let lh = (td.line_height as f64).clamp(0.5, 3.0);
        let (est_w, est_h) = match td.orientation {
            RinTextOrientation::Horizontal => {
                (max_chars * fs * 0.75 + 12.0, line_count * fs * lh + 8.0)
            }
            RinTextOrientation::Vertical => {
                (line_count * fs * lh + 12.0, max_chars * fs * 1.05 + 8.0)
            }
        };
        let bw = explicit_w.unwrap_or(est_w).max(1.0);
        let bh = explicit_h.unwrap_or(est_h).max(1.0);
        Some((ox, oy, bw, bh, rot))
    }

    /// Return the 4 canvas-space corners (clockwise TL, TR, BR, BL) of an editable text layer,
    /// accurately accounting for rotation and area text box dimensions.
    pub fn text_layer_corners(&self, layer: &LiveLayer) -> Option<[[f64; 2]; 4]> {
        let (ox, oy, bw, bh, rot) = self.text_layer_local_box(layer)?;
        if rot.abs() < 1e-4 {
            return Some([[ox, oy], [ox + bw, oy], [ox + bw, oy + bh], [ox, oy + bh]]);
        }
        let cx = ox + bw * 0.5;
        let cy = oy + bh * 0.5;
        let (sin, cos) = rot.to_radians().sin_cos();
        let rot_pt = |lx: f64, ly: f64| -> [f64; 2] {
            let dx = lx - bw * 0.5;
            let dy = ly - bh * 0.5;
            [cx + dx * cos - dy * sin, cy + dx * sin + dy * cos]
        };
        Some([
            rot_pt(0.0, 0.0),
            rot_pt(bw, 0.0),
            rot_pt(bw, bh),
            rot_pt(0.0, bh),
        ])
    }

    /// Compute the interactive AABB bounding box for a text layer (union of rotated corner AABB
    /// and non-transparent pixel bounds with 4px padding).
    pub fn text_layer_bounds(&self, layer: &LiveLayer) -> Option<Rect2D> {
        let corners = self.text_layer_corners(layer)?;
        let mut left = corners[0][0];
        let mut right = corners[0][0];
        let mut top = corners[0][1];
        let mut bottom = corners[0][1];
        for c in &corners[1..] {
            left = left.min(c[0]);
            right = right.max(c[0]);
            top = top.min(c[1]);
            bottom = bottom.max(c[1]);
        }
        if let Some(pb) = self.non_transparent_bounds(&layer.pixels) {
            left = left.min(pb.left);
            top = top.min(pb.top);
            right = right.max(pb.right);
            bottom = bottom.max(pb.bottom);
        }
        Some(Rect2D {
            left: left - 4.0,
            top: top - 4.0,
            right: right + 4.0,
            bottom: bottom + 4.0,
        })
    }

    pub(super) fn hit_test_text_layer_exact(&self, layer: &LiveLayer, pos: Point2) -> bool {
        let Some(aabb) = self.text_layer_bounds(layer) else {
            return false;
        };
        if pos.x < aabb.left || pos.x > aabb.right || pos.y < aabb.top || pos.y > aabb.bottom {
            return false;
        }
        let Some((ox, oy, bw, bh, rot)) = self.text_layer_local_box(layer) else {
            return false;
        };
        if rot.abs() < 1e-4 {
            return true;
        }
        // Inverse-rotate canvas point into local box space for exact rotated hit-testing.
        let cx = ox + bw * 0.5;
        let cy = oy + bh * 0.5;
        let rx = pos.x - cx;
        let ry = pos.y - cy;
        let (sin, cos) = rot.to_radians().sin_cos();
        let lx = bw * 0.5 + rx * cos + ry * sin;
        let ly = bh * 0.5 - rx * sin + ry * cos;
        lx >= -4.0 && lx <= bw + 4.0 && ly >= -4.0 && ly <= bh + 4.0
    }

    /// Hit-test visible, unlocked text layers from top to bottom at `pos`.
    pub fn hit_test_text_layer(&self, pos: Point2) -> Option<String> {
        for layer in self.layers.iter().rev() {
            if !layer.visible || layer.locked || layer.text.is_none() {
                continue;
            }
            if self.hit_test_text_layer_exact(layer, pos) {
                return Some(layer.id.clone());
            }
        }
        None
    }

    /// Hit-test all visible text layers (including locked ones) from top to bottom at `pos`,
    /// returning `(layer_id, locked)` so callers can notify the user when clicking a locked text layer.
    pub fn hit_test_text_layer_any(&self, pos: Point2) -> Option<(String, bool)> {
        for layer in self.layers.iter().rev() {
            if !layer.visible || layer.text.is_none() {
                continue;
            }
            if self.hit_test_text_layer_exact(layer, pos) {
                return Some((layer.id.clone(), layer.locked));
            }
        }
        None
    }
}

fn text_bitmap_dirty_rect(
    bitmap: &RenderedTextBitmap,
    drag_dx: i32,
    drag_dy: i32,
) -> Option<(i32, i32, i32, i32)> {
    if bitmap.width == 0 || bitmap.height == 0 {
        return None;
    }
    let left = bitmap.left + drag_dx - 2;
    let top = bitmap.top + drag_dy - 2;
    let right = bitmap.left + drag_dx + bitmap.width as i32 + 2;
    let bottom = bitmap.top + drag_dy + bitmap.height as i32 + 2;
    Some((left, top, right, bottom))
}
