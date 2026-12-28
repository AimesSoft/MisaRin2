//! The standalone smudge tool. A wet nib exchanges paint with its surroundings
//! even when travelling parallel to a hard edge. Each symmetry copy carries its
//! own ink, but all copies reuse the same local sampling and output buffers.

use super::{LiveDocument, Point2, clip_canvas_f32_bounds, mix_selected_argb};
use glam::{UVec4, Vec4};
use misa_rin_engine::brush_math::pixel_rand01;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

#[derive(Default)]
pub(crate) struct MarkerStroke {
    ink: Vec<Option<Vec4>>,
    patch: PaintPatch,
    output: Vec<u32>,
}

// Store (r*a, g*a, b*a, a) so hidden RGB cannot tint a translucent stroke.
// The integral image can wrap, but the four-corner difference is exact for
// each sample: (2 * 128 + 1)^2 * 255^2 < 2^32.
const MAX_SAMPLE_RADIUS: i32 = 128;

#[inline]
fn premultiplied(pixel: u32) -> UVec4 {
    let [a, r, g, b] = pixel.to_be_bytes().map(u32::from);
    UVec4::new(r * a, g * a, b * a, a)
}

#[inline]
fn blend(before: u32, paint: Vec4, flow: f32, alpha_lock: bool) -> u32 {
    let mixed = premultiplied(before).as_vec4().lerp(paint, flow);
    let alpha = if alpha_lock {
        before >> 24
    } else {
        mixed.w.round() as u32
    };
    if alpha == 0 {
        return if before >> 24 == 0 { before } else { 0 };
    }
    if mixed.w <= 0.0 {
        return before;
    }
    let color = (mixed / mixed.w).round().as_uvec4();
    (alpha << 24) | (color.x << 16) | (color.y << 8) | color.z
}

#[derive(Default)]
struct PaintPatch {
    sums: Vec<UVec4>,
    pitch: usize,
    x0: i32,
    y0: i32,
    width: i32,
    height: i32,
}

impl PaintPatch {
    // Build once per dab before writing any pixels. Sampling three differently
    // sized neighbourhoods per pixel then costs the same for every nib size.
    fn read(&mut self, src: &[u32], stride: usize, bounds: (i32, i32, i32, i32)) {
        let (x0, y0, x1, y1) = bounds;
        self.x0 = x0;
        self.y0 = y0;
        self.width = x1 - x0;
        self.height = y1 - y0;
        let pitch = self.width as usize + 1;
        self.pitch = pitch;
        self.sums
            .resize((self.height as usize + 1) * pitch, UVec4::ZERO);
        self.sums[..pitch].fill(UVec4::ZERO);
        for (row, y) in (y0..y1).enumerate() {
            let start = y as usize * stride + x0 as usize;
            let (above, rest) = self.sums[row * pitch..].split_at_mut(pitch);
            let out = &mut rest[..pitch];
            out[0] = UVec4::ZERO;
            let mut sum = UVec4::ZERO;
            for (i, &px) in src[start..start + pitch - 1].iter().enumerate() {
                sum = sum.wrapping_add(premultiplied(px));
                out[i + 1] = sum.wrapping_add(above[i + 1]);
            }
        }
    }

    #[inline]
    fn mean(&self, x: i32, y: i32, r: i32) -> Vec4 {
        let r = r.min(MAX_SAMPLE_RADIUS);
        let x = x - self.x0;
        let y = y - self.y0;
        // If only the rim of the nib touches the canvas, the nearest painted
        // row/column supplies the pickup. Outside the canvas is not clear ink.
        let x0 = (x - r).clamp(0, self.width - 1);
        let y0 = (y - r).clamp(0, self.height - 1);
        let x1 = (x + r + 1).clamp(1, self.width);
        let y1 = (y + r + 1).clamp(1, self.height);
        let at = |x: i32, y: i32| self.sums[y as usize * self.pitch + x as usize];
        let sum = at(x1, y1)
            .wrapping_sub(at(x0, y1))
            .wrapping_sub(at(x1, y0))
            .wrapping_add(at(x0, y0));
        sum.as_vec4() / ((x1 - x0) * (y1 - y0)) as f32
    }
}

// Fixed fine and broad variations across the nib. Keeping these in tip space
// makes streaks follow the hand, while the paper grain stays on the canvas.
static FIBRES: [f32; 1451] = {
    let mut noise = [0.0; 1451];
    let mut state = 2701_u32;
    let mut i = 0;
    while i < noise.len() {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        noise[i] = state as f32 / 4294967296.0 - 0.5;
        i += 1;
    }
    noise
};

#[inline]
fn fibre(u: f32) -> f32 {
    0.64 * FIBRES[(1200.0 + u).round() as usize]
        + 0.88 * FIBRES[(600.0 + u / 3.0).round() as usize]
        + 0.26 * (0.56 * u).sin()
}

impl MarkerStroke {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply(
        &mut self,
        doc: &mut LiveDocument,
        layer_id: &str,
        copy: usize,
        prev: Point2,
        curr: Point2,
        radius: f64,
        strength: f64,
        softness: f64,
    ) -> bool {
        let Some(idx) = doc.layer_index(layer_id) else {
            return false;
        };
        let delta = curr.sub(prev);
        let distance = delta.length();
        if doc.layers[idx].locked || strength <= 0.0 || distance < 1e-4 || !distance.is_finite() {
            return false;
        }
        let r = radius.clamp(2.0, 250.0) as f32;
        let (cx, cy) = (curr.x as f32, curr.y as f32);
        let Some((left, top, right, bottom)) =
            clip_canvas_f32_bounds(doc.width, doc.height, cx - r, cy - r, cx + r, cy + r)
        else {
            self.set_ink(doc, copy, None);
            return false;
        };
        let Some((x0, y0, x1, y1)) = doc.clip_rect_to_active_selection(left, top, right, bottom)
        else {
            self.set_ink(doc, copy, None);
            return false;
        };

        let layer = &doc.layers[idx];
        let stride = doc.width as usize;
        let selection = doc.selection_mask.as_deref();
        let scale = r / 36.0;
        let padding = (22.0 * scale).ceil() as i32;
        let bounds = (
            (left - padding).max(0),
            (top - padding).max(0),
            (right + padding).min(doc.width as i32),
            (bottom + padding).min(doc.height as i32),
        );
        self.patch.read(&layer.pixels, stride, bounds);
        let patch = &self.patch;
        let pickup_r = (20.0 * scale).round() as i32;
        let pickup = patch.mean(cx.round() as i32, cy.round() as i32, pickup_r);
        let initial = self.ink.get(copy).copied().flatten().unwrap_or_else(|| {
            if distance > f64::from(r) {
                pickup
            } else {
                patch.mean(prev.x.round() as i32, prev.y.round() as i32, pickup_r)
            }
        });
        let ink = initial.lerp(pickup, 0.31);
        let ux = (delta.x / distance) as f32;
        let uy = (delta.y / distance) as f32;
        let drag_x = (ux * 6.0 * scale).round() as i32;
        let drag_y = (uy * 6.0 * scale).round() as i32;
        let near_r = (8.0 * scale).round() as i32;
        let drag_r = (11.0 * scale).round() as i32;
        // Anchor the existing controls at the swatch's 42% strength and 78% softness.
        let rate = strength.clamp(0.0, 1.0) as f32 * (0.48 / 0.42);
        let feather = softness.clamp(0.0, 1.0) as f32 * (0.46 / 0.78);
        let width = (x1 - x0) as usize;
        self.output.resize(width * (y1 - y0) as usize, 0);
        let render_row = |(index, row): (usize, &mut [u32])| {
            let y = y0 + index as i32;
            let start = y as usize * stride + x0 as usize;
            row.copy_from_slice(&layer.pixels[start..start + width]);
            let oy = y as f32 - cy;
            let mut changed = false;
            for (i, px) in row.iter_mut().enumerate() {
                let x = x0 + i as i32;
                let ox = x as f32 - cx;
                let d2 = ox * ox + oy * oy;
                if d2 >= r * r || (layer.alpha_lock && *px >> 24 == 0) {
                    continue;
                }
                let coverage = selection.map_or(255, |mask| mask[start + i]);
                if coverage == 0 {
                    continue;
                }
                let f = fibre(oy * ux - ox * uy);
                let grain = pixel_rand01(x as u32, y as u32, 2701) - 0.5;
                let edge = if feather > 0.0 {
                    ((1.0 - d2.sqrt() / r + 0.04 * f + 0.024 * grain) / feather).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let flow =
                    (rate * edge * edge * (3.0 - 2.0 * edge) * (1.0 + 0.39 * f + 0.22 * grain))
                        .min(1.0);
                let near = patch.mean(x, y, near_r);
                let wide = patch.mean(x, y, ((17.0 + 4.0 * f) * scale).round() as i32);
                let dragged = patch.mean(x - drag_x, y - drag_y, drag_r);
                let held = 0.19 + 0.135 * f + 0.044 * grain;
                let paint = near * 0.33 + wide * (0.45 - held) + dragged * 0.22 + ink * held;
                let after = blend(*px, paint, flow, layer.alpha_lock);
                let out = mix_selected_argb(*px, after, coverage);
                changed |= out != *px;
                *px = out;
            }
            changed
        };
        // All samples come from the pre-dab patch. Only large tips benefit
        // from splitting rows, and every row must run even after a change.
        let render = |output: &mut [u32]| {
            #[cfg(not(target_family = "wasm"))]
            if output.len() >= super::COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
                return output
                    .par_chunks_exact_mut(width)
                    .enumerate()
                    .map(render_row)
                    .reduce(|| false, |a, b| a | b);
            }
            output
                .chunks_exact_mut(width)
                .enumerate()
                .map(render_row)
                .fold(false, |a, b| a | b)
        };
        let changed = render(&mut self.output);
        self.set_ink(doc, copy, Some(ink));
        if !changed {
            return false;
        }
        doc.record_tile_undo_rect(layer_id, x0, y0, x1, y1);
        let layer = &mut doc.layers[idx];
        let dst = layer.pixels_mut();
        for (row, y) in self.output.chunks_exact(width).zip(y0..y1) {
            let start = y as usize * stride + x0 as usize;
            dst[start..start + width].copy_from_slice(row);
        }
        layer.overflow = None;
        layer.thumb_dirty = true;
        doc.mark_layer_changed_rect(layer_id, x0, y0, x1, y1, true);
        true
    }

    fn set_ink(&mut self, doc: &LiveDocument, copy: usize, ink: Option<Vec4>) {
        // The preview borrows the nib for one partial dab. Only full dabs
        // and the final lift can change what the nib carries.
        if !doc.in_brush_preview() {
            if self.ink.len() <= copy {
                self.ink.resize(copy + 1, None);
            }
            self.ink[copy] = ink;
        }
    }
}

impl LiveDocument {
    /// Isolated smudge dab for callers without a live pointer session.
    pub fn apply_smudge_dab(
        &mut self,
        layer_id: &str,
        prev: Point2,
        curr: Point2,
        radius: f64,
        strength: f64,
        softness: f64,
    ) -> bool {
        MarkerStroke::default().apply(self, layer_id, 0, prev, curr, radius, strength, softness)
    }
}
