//! A sparse inverse deformation map shared by liquify and grab. Only the
//! coordinates are advected. Every frame samples the original layer exactly
//! once, even after lifting the pen or changing the deformation mode.
use super::{
    LiveDocument, LiveLayer, Point2, UNDO_TILE_SIZE, clip_canvas_f32_bounds, mix_selected_argb,
};
use glam::{Vec2, Vec4};
use misa_rin_formats::preferences::LiquifyMode;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

#[cfg(not(target_family = "wasm"))]
mod gpu;
mod grab;

const TILE: usize = UNDO_TILE_SIZE as usize;
// The GPU asks for a CPU resample with this hidden-RGB value. An unchanged
// original containing the same value is simply sampled again verbatim.
const RECHECK_PIXEL: u32 = 1;

#[derive(Clone)]
pub(super) struct Tile {
    source: Arc<[u32]>,
    offsets: Box<[Vec2]>,
}

// Retain only the first version of a touched tile in each stroke. The same
// swap handles discarded frame tails, cancelled strokes, undo and redo.
pub(super) type Patch = BTreeMap<usize, Option<Arc<Tile>>>;

pub(super) struct Field {
    layer: String,
    generation: u64,
    alpha_lock: bool,
    width: usize,
    height: usize,
    cols: usize,
    tiles: Vec<Option<Arc<Tile>>>,
    history: VecDeque<(u64, Patch)>,
    buffer: Vec<Sample>,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    offset: Vec2,
    pixel: u32,
}

impl Field {
    fn new(layer: &LiveLayer, width: usize, height: usize) -> Self {
        let cols = width.div_ceil(TILE);
        Self {
            layer: layer.id.clone(),
            generation: layer.pixel_gen,
            alpha_lock: layer.alpha_lock,
            width,
            height,
            cols,
            tiles: vec![None; cols * height.div_ceil(TILE)],
            history: VecDeque::new(),
            buffer: Vec::new(),
        }
    }

    fn valid(&self, layer: &LiveLayer, width: usize, height: usize) -> bool {
        self.generation == layer.pixel_gen
            && self.layer == layer.id
            && self.width == width
            && self.height == height
            && self.alpha_lock == layer.alpha_lock
    }

    pub(super) fn remember(&mut self, before: u64, after: u64, patch: Patch, limit: usize) {
        // Revisions increase monotonically, even on a new branch after undo.
        self.history.retain(|(rev, _)| *rev <= before);
        self.history.push_back((after, patch));
        let max_len = if limit == misa_rin_formats::preferences::HISTORY_LIMIT_AUTO as usize {
            super::history_budget::AUTO_HISTORY_MAX_STEPS
        } else {
            limit.clamp(5, 200)
        };
        while self.history.len() > max_len {
            self.history.pop_front();
        }
    }

    pub(super) fn rollback(&mut self, patch: &mut Patch, generation: u64) {
        for (i, saved) in patch {
            std::mem::swap(&mut self.tiles[*i], saved);
        }
        self.generation = generation;
    }

    pub(super) fn swap_history(&mut self, revision: u64, old_gen: u64, new_gen: u64) {
        if self.generation != old_gen {
            return;
        }
        if let Some((_, patch)) = self.history.iter_mut().find(|(rev, _)| *rev == revision) {
            for (i, saved) in patch {
                std::mem::swap(&mut self.tiles[*i], saved);
            }
            self.generation = new_gen;
        }
    }

    #[inline]
    fn tile(&self, x: usize, y: usize) -> Option<&Tile> {
        self.tiles[y / TILE * self.cols + x / TILE].as_deref()
    }

    #[inline]
    fn offset(&self, x: usize, y: usize) -> Vec2 {
        self.tile(x, y)
            .map_or(Vec2::ZERO, |t| t.offsets[y % TILE * TILE + x % TILE])
    }

    #[inline]
    fn original(&self, pixels: &[u32], x: usize, y: usize) -> u32 {
        match self.tile(x, y) {
            Some(t) => t.source[y % TILE * TILE + x % TILE],
            None => pixels[y * self.width + x],
        }
    }

    #[inline]
    fn max_position(&self) -> Vec2 {
        Vec2::new((self.width - 1) as f32, (self.height - 1) as f32)
    }

    #[inline]
    fn advect(&self, pos: Vec2, prior: Vec2, delta: Vec2) -> Vec2 {
        if delta == Vec2::ZERO {
            return prior;
        }
        let at = (pos + delta).clamp(Vec2::ZERO, self.max_position());
        (at - pos) + self.interpolate_offset(at)
    }

    #[inline]
    fn interpolate_offset(&self, p: Vec2) -> Vec2 {
        let x = p.x as usize;
        let y = p.y as usize;
        let x1 = (x + 1).min(self.width - 1);
        let y1 = (y + 1).min(self.height - 1);
        let tx = p.x - x as f32;
        let ty = p.y - y as f32;
        let a = self.offset(x, y).lerp(self.offset(x1, y), tx);
        let b = self.offset(x, y1).lerp(self.offset(x1, y1), tx);
        a.lerp(b, ty)
    }

    #[inline]
    fn sample(&self, pixels: &[u32], p: Vec2) -> u32 {
        let x = p.x as usize;
        let y = p.y as usize;
        let tx = p.x - x as f32;
        let ty = p.y - y as f32;
        if tx == 0.0 && ty == 0.0 {
            return self.original(pixels, x, y);
        }

        // Most 4x4 footprints lie on a single tile. Border taps clamp to the
        // image, never the edge of a tile or the edge of a dirty rectangle.
        let inside = x % TILE >= 1
            && x % TILE < TILE - 2
            && y % TILE >= 1
            && y % TILE < TILE - 2
            && x + 2 < self.width
            && y + 2 < self.height;
        let rows = if inside {
            let (src, stride, start) = match self.tile(x, y) {
                Some(t) => (&*t.source, TILE, (y % TILE - 1) * TILE + x % TILE - 1),
                None => (pixels, self.width, (y - 1) * self.width + x - 1),
            };
            std::array::from_fn(|j| {
                let i = start + j * stride;
                cubic_row([src[i], src[i + 1], src[i + 2], src[i + 3]], tx)
            })
        } else {
            std::array::from_fn(|j| {
                let sy = (y + j).saturating_sub(1).min(self.height - 1);
                cubic_row(
                    std::array::from_fn(|i| {
                        let sx = (x + i).saturating_sub(1).min(self.width - 1);
                        self.original(pixels, sx, sy)
                    }),
                    tx,
                )
            })
        };
        let c = cubic(rows, ty);
        if c.w < 0.5 {
            return 0;
        }
        let rgb = (c / c.w).round().as_uvec4();
        u32::from_be_bytes([
            c.w.round() as u8,
            rgb.x.min(255) as u8,
            rgb.y.min(255) as u8,
            rgb.z.min(255) as u8,
        ])
    }

    // Install the new map only after every read has finished. In particular,
    // a leftward push and a rightward push must not depend on scan order.
    fn install(
        &mut self,
        pixels: &[u32],
        bounds: [usize; 4],
        samples: &[Sample],
        mut patch: Option<&mut Patch>,
    ) {
        let [x0, y0, x1, y1] = bounds;
        for ty in y0 / TILE..y1.div_ceil(TILE) {
            for tx in x0 / TILE..x1.div_ceil(TILE) {
                let i = ty * self.cols + tx;
                let left = tx * TILE;
                let top = ty * TILE;
                let slot = &mut self.tiles[i];
                if let Some(old) = patch.as_deref_mut() {
                    old.entry(i).or_insert_with(|| slot.clone());
                }
                let tile = slot.get_or_insert_with(|| {
                    let mut source = vec![0; TILE * TILE];
                    let w = TILE.min(self.width - left);
                    for y in 0..TILE.min(self.height - top) {
                        let k = (top + y) * self.width + left;
                        source[y * TILE..y * TILE + w].copy_from_slice(&pixels[k..k + w]);
                    }
                    Arc::new(Tile {
                        source: source.into(),
                        offsets: vec![Vec2::ZERO; TILE * TILE].into_boxed_slice(),
                    })
                });
                let tile = Arc::make_mut(tile);
                let x = x0.max(left);
                let len = (left + TILE).min(x1) - x;
                for y in y0.max(top)..y1.min(top + TILE) {
                    let a = (y - y0) * (x1 - x0) + x - x0;
                    let b = (y - top) * TILE + x - left;
                    for (dst, s) in tile.offsets[b..b + len]
                        .iter_mut()
                        .zip(&samples[a..a + len])
                    {
                        *dst = s.offset;
                    }
                }
            }
        }
    }
}

// Bounded Catmull-Rom in premultiplied space. Limit each pass to its two
// central samples to prevent halos and ringing along high-contrast ink.
#[inline]
fn cubic([a, b, c, d]: [Vec4; 4], t: f32) -> Vec4 {
    let x = (c - a) + ((a * 2.0 - b * 5.0 + c * 4.0 - d) + ((b - c) * 3.0 + d - a) * t) * t;
    (b + x * (0.5 * t)).clamp(b.min(c), b.max(c))
}

#[inline]
fn cubic_row(row: [u32; 4], t: f32) -> Vec4 {
    let color = |argb: u32| {
        let [a, r, g, b] = argb.to_be_bytes().map(f32::from);
        Vec4::new(r * a, g * a, b * a, a)
    };
    if row[1] == row[2] || t == 0.0 {
        return color(row[1]);
    }
    cubic(row.map(color), t)
}

pub(crate) struct Dab {
    pub mode: LiquifyMode,
    pub previous: Point2,
    pub center: Point2,
    pub radius: f64,
    pub strength: f64,
    pub softness: f64,
    pub mix: f64,
    pub has_symmetry: bool,
}

trait Deformation: Sync {
    #[cfg(not(target_family = "wasm"))]
    fn as_warp(&self) -> Option<&Warp> {
        None
    }

    fn transform(&self, field: &Field, pos: Vec2, prior: Vec2) -> Vec2;

    fn bands(&self, bounds: [usize; 4]) -> Vec<[usize; 4]> {
        vec![bounds]
    }
}

struct Warp {
    mode: LiquifyMode,
    center: Vec2,
    delta: Vec2,
    inv_r2: f32,
    strength: f32,
    softness: f32,
}

impl Warp {
    #[inline]
    fn falloff(&self, local: Vec2) -> f32 {
        let t = (1.0 - local.length_squared() * self.inv_r2).max(0.0);
        self.strength * t * (1.0 + self.softness * (t * t - 1.0))
    }
}

impl Deformation for Warp {
    #[cfg(not(target_family = "wasm"))]
    fn as_warp(&self) -> Option<&Warp> {
        Some(self)
    }

    #[inline]
    fn transform(&self, field: &Field, pos: Vec2, prior: Vec2) -> Vec2 {
        let q = pos - self.center;
        let w = self.falloff(q);
        // Carry the prior inverse map along the inverse of this dab. The
        // midpoint correction makes short back-and-forth moves nearly inverse.
        let delta = match self.mode {
            LiquifyMode::Push => {
                let mid = q + self.delta * (0.5 * (w - 1.0));
                self.delta * self.falloff(mid)
            }
            LiquifyMode::Restore => {
                if w == 0.0 {
                    return prior;
                }
                let offset = prior * (1.0 - 2.0 * w).max(0.0);
                return if offset.length_squared() < 1e-6 {
                    Vec2::ZERO
                } else {
                    offset
                };
            }
            LiquifyMode::Expand => -q * (0.23 * w),
            LiquifyMode::Pinch => q * (0.23 * w),
            LiquifyMode::TwirlClockwise | LiquifyMode::TwirlCounterclockwise => {
                let sign = if self.mode == LiquifyMode::TwirlClockwise {
                    -1.0
                } else {
                    1.0
                };
                let (s, c) = (sign * 0.48 * w).sin_cos();
                q * (c - 1.0) + Vec2::new(-q.y, q.x) * s
            }
        };
        field.advect(pos, prior, delta)
    }
}

impl LiveDocument {
    /// End the live map. Layer pixels already hold the complete visible result.
    pub(crate) fn finish_liquify(&mut self) {
        self.liquify = None;
    }

    /// Compatibility entry point for the original push-only command.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_liquify_dab(
        &mut self,
        layer_id: &str,
        previous: Point2,
        center: Point2,
        radius: f64,
        strength: f64,
        softness: f64,
        mix: f64,
    ) -> bool {
        self.apply_liquify(
            layer_id,
            Dab {
                mode: LiquifyMode::Push,
                previous,
                center,
                radius,
                strength,
                softness,
                mix,
                has_symmetry: false,
            },
        )
    }

    pub(crate) fn apply_liquify(&mut self, layer_id: &str, dab: Dab) -> bool {
        if !dab.previous.is_finite()
            || !dab.radius.is_finite()
            || !dab.center.is_finite()
            || !dab.strength.is_finite()
            || !dab.softness.is_finite()
            || dab.strength <= 0.0
        {
            return false;
        }
        let center = Vec2::new(dab.center.x as f32, dab.center.y as f32);
        let delta = Vec2::new(
            (dab.previous.x - dab.center.x) as f32,
            (dab.previous.y - dab.center.y) as f32,
        );
        let r = dab.radius.clamp(2.0, 250.0) as f32;
        let distance = delta.length();
        if !distance.is_finite() || (distance < 0.0001 && dab.mode == LiquifyMode::Push) {
            return false;
        }
        // A tap applies one radial dab. A shorter sub-spacing drag contributes
        // only its own length, independent of the number of pointer packets.
        let amount = if dab.mode == LiquifyMode::Push || distance < 0.0001 {
            1.0
        } else {
            (distance / (0.18 * r).max(1.0)).min(1.0)
        };
        let margin = if dab.mode == LiquifyMode::Push {
            r + distance.min(r) * 0.5
        } else {
            r
        };
        let warp = Warp {
            mode: dab.mode,
            center,
            delta,
            inv_r2: 1.0 / (r * r),
            strength: dab.strength.min(1.0) as f32 * amount,
            softness: dab.softness.clamp(0.0, 1.0) as f32,
        };
        let restore = dab.mode == LiquifyMode::Restore;
        // Only old scripts can explicitly request an original-color blend.
        let mix = if restore {
            0
        } else {
            (dab.mix.clamp(0.0, 1.0) * 127.5).round() as u8
        };
        self.render_deformation(
            layer_id,
            [center - margin, center + margin],
            dab.has_symmetry,
            restore,
            mix,
            warp,
        )
    }

    // Both tools transform coordinates, then sample the same original ink.
    // No transient grab frame can become the input to the following frame.
    fn render_deformation(
        &mut self,
        layer_id: &str,
        [lo, hi]: [Vec2; 2],
        has_symmetry: bool,
        restore: bool,
        mix: u8,
        warp: impl Deformation,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let layer = &self.layers[idx];
        let (width, height) = (self.width as usize, self.height as usize);
        if self.is_effective_locked(idx) || layer.is_group || layer.pixels.len() < width * height {
            return false;
        }
        let Some((x0, y0, x1, y1)) =
            clip_canvas_f32_bounds(self.width, self.height, lo.x, lo.y, hi.x, hi.y)
                .and_then(|(l, t, r, b)| self.clip_rect_to_active_selection(l, t, r, b))
        else {
            return false;
        };
        let bounds = [x0 as usize, y0 as usize, x1 as usize, y1 as usize];
        let bands = warp.bands(bounds);
        let area = bands
            .iter()
            .map(|[l, t, r, b]| (r - l) * (b - t))
            .sum::<usize>();
        if area == 0 {
            return false;
        }
        let field = self
            .liquify
            .take()
            .filter(|f| f.valid(layer, width, height));
        if field.is_none() && restore {
            return false;
        }
        let mut field = field.unwrap_or_else(|| Box::new(Field::new(layer, width, height)));
        let mut output = std::mem::take(&mut field.buffer);
        output.resize(area, Sample::default());
        let pixels = layer.pixels.as_slice();
        #[cfg(not(target_family = "wasm"))]
        let accelerated = area >= 131_072
            && bands.len() == 1
            && warp.as_warp().is_some_and(|brush| {
                gpu::ready() && gpu::deform(&field, pixels, bounds, brush, &mut output).is_some()
            });
        #[cfg(target_family = "wasm")]
        let accelerated = false;
        let mut remaining = output.as_mut_slice();
        let mut rows = Vec::with_capacity((y1 - y0) as usize);
        for &[l, t, r, b] in &bands {
            let (samples, rest) = remaining.split_at_mut((r - l) * (b - t));
            remaining = rest;
            for (y, row) in (t..b).zip(samples.chunks_exact_mut(r - l)) {
                rows.push((l, y, row));
            }
        }
        let selection = self.selection_mask.as_deref();
        let row = |(left, y, out): (usize, usize, &mut [Sample])| {
            let mut changed = false;
            for (x, s) in (left..).zip(out) {
                let k = y * width + x;
                let before = pixels[k];
                let prior = field.offset(x, y);
                let projected = *s;
                *s = Sample {
                    offset: prior,
                    pixel: before,
                };
                let coverage = selection.map_or(255, |mask| mask.get(k).copied().unwrap_or(0));
                if coverage == 0 || (field.alpha_lock && before >> 24 == 0) {
                    continue;
                }
                let p = Vec2::new(x as f32, y as f32);
                let offset = if accelerated {
                    projected.offset
                } else {
                    warp.transform(&field, p, prior)
                };
                if offset == prior {
                    continue;
                }
                let mut color = if accelerated && projected.pixel != RECHECK_PIXEL {
                    projected.pixel
                } else {
                    let at = (p + offset).clamp(Vec2::ZERO, field.max_position());
                    field.sample(pixels, at)
                };
                if field.alpha_lock {
                    if color >> 24 == 0 {
                        continue;
                    }
                    color = (before & 0xff00_0000) | (color & 0xffffff);
                }
                if mix > 0 {
                    color = mix_selected_argb(color, field.original(pixels, x, y), mix);
                }
                s.offset = offset;
                // Apply soft selection coverage once to the clean source.
                // Repeated dabs must not slowly paint through a feathered mask.
                s.pixel = if coverage == 255 {
                    color
                } else {
                    mix_selected_argb(field.original(pixels, x, y), color, coverage)
                };
                changed |= before != s.pixel;
            }
            changed
        };
        // Finish every read against the same map before installing any band.
        #[cfg(not(target_family = "wasm"))]
        let changed = if area >= 32_768 {
            rows.into_par_iter().map(row).reduce(|| false, |a, b| a | b)
        } else {
            rows.into_iter().map(row).fold(false, |a, b| a | b)
        };
        #[cfg(target_family = "wasm")]
        let changed = rows.into_iter().map(row).fold(false, |a, b| a | b);

        if changed {
            // A single preview is discarded after presentation. With symmetry
            // a later copy may still need the map from the preceding copy.
            let store_offsets = !self.in_brush_preview() || has_symmetry;
            for &[l, t, r, b] in &bands {
                self.record_tile_undo_rect(layer_id, l as i32, t as i32, r as i32, b as i32);
            }
            let layer = &mut self.layers[idx];
            if store_offsets {
                let mut remaining = output.as_slice();
                for &bounds @ [l, t, r, b] in &bands {
                    let (samples, rest) = remaining.split_at((r - l) * (b - t));
                    remaining = rest;
                    let patch = self.tile_undo_recorder.as_mut().map(|rec| &mut rec.liquify);
                    field.install(&layer.pixels, bounds, samples, patch);
                }
            }
            let dst = layer.pixels_mut();
            let mut remaining = output.as_slice();
            for [l, t, r, b] in bands {
                let (samples, rest) = remaining.split_at((r - l) * (b - t));
                remaining = rest;
                for (y, src) in (t..b).zip(samples.chunks_exact(r - l)) {
                    for (px, s) in dst[y * width + l..y * width + r].iter_mut().zip(src) {
                        *px = s.pixel;
                    }
                }
            }
            if store_offsets {
                field.generation = layer.pixel_gen;
            }
            layer.overflow = None;
            layer.thumb_dirty = true;
            self.mark_layer_changed_rect(layer_id, x0, y0, x1, y1, true);
        }
        field.buffer = output;
        self.liquify = Some(field);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liquify_preserves_ink_hue_at_transparent_edges_and_partial_tiles() {
        // Blue is hidden under alpha 0. The edge spans tiles 0 and 1 on
        // a short final row. A half-pixel sample must stay red.
        let mut doc = LiveDocument::new("liquify", 67, 3, 0);
        let id = doc.selected_layer_id.clone();
        for row in doc
            .selected_layer_mut()
            .unwrap()
            .pixels_mut()
            .chunks_exact_mut(67)
        {
            row[..64].fill(0xffff_0000);
            row[64..].fill(0x0000_00ff);
        }
        for at in [64.0, 64.5, 65.0] {
            assert!(doc.apply_liquify_dab(
                &id,
                Point2::new(at - 0.5, 1.0),
                Point2::new(at, 1.0),
                12.,
                1.,
                0.5,
                0.,
            ));
            let pixels = &doc.selected_layer().unwrap().pixels;
            if at == 64.0 {
                assert_eq!(pixels[67 + 64], 0x80ff_0000);
            }
            assert!(
                pixels
                    .iter()
                    .filter(|p| *p >> 24 != 0)
                    .all(|p| p & 0xff_ffff == 0xff_0000)
            );
        }
    }

    #[test]
    fn liquify_solid_color_and_empty_restore_do_not_create_undo_entries() {
        let mut doc = LiveDocument::new("no-op", 256, 256, 0);
        let id = doc.selected_layer_id.clone();
        doc.selected_layer_mut()
            .unwrap()
            .pixels_mut()
            .fill(0xff01_9688);
        let generation = doc.selected_layer().unwrap().pixel_gen;
        assert!(doc.begin_tile_undo(&id, 10));
        assert!(!doc.apply_liquify(
            &id,
            Dab {
                mode: LiquifyMode::Restore,
                previous: Point2::new(80., 80.),
                center: Point2::new(80., 80.),
                radius: 20.,
                strength: 1.,
                softness: 0.4,
                mix: 0.,
                has_symmetry: false,
            }
        ));
        assert!(!doc.apply_liquify_dab(
            &id,
            Point2::new(10., 10.),
            Point2::new(12., 12.),
            30.,
            0.7,
            0.5,
            0.
        ));
        assert!(!doc.commit_tile_undo(10));
        assert!(doc.undo_stack.is_empty());
        assert_eq!(doc.selected_layer().unwrap().pixel_gen, generation);
        assert!(
            doc.liquify
                .as_ref()
                .unwrap()
                .tiles
                .iter()
                .all(Option::is_none)
        );
    }

    #[test]
    fn liquify_feathered_mask_does_not_accumulate_color_with_each_dab() {
        let mut doc = LiveDocument::new("coverage", 16, 1, 0);
        let id = doc.selected_layer_id.clone();
        let row = doc.selected_layer_mut().unwrap().pixels_mut();
        row[..8].fill(0xffff_0000);
        row[8..].fill(0xff00_00ff);
        doc.set_selection_mask_owned(Some(vec![128; 16]));
        for x in 8..12 {
            let x = x as f64;
            assert!(doc.apply_liquify_dab(
                &id,
                Point2::new(x - 1., 0.),
                Point2::new(x, 0.),
                8.,
                1.,
                0.,
                0.
            ));
            assert_eq!(doc.selected_layer().unwrap().pixels[8], 0xff80_007f);
        }
    }

    #[test]
    fn liquify_samples_across_tile_boundaries_from_the_original() {
        let mut doc = LiveDocument::new("gradient", 384, 137, 0);
        let id = doc.selected_layer_id.clone();
        for row in doc
            .selected_layer_mut()
            .unwrap()
            .pixels_mut()
            .chunks_exact_mut(384)
        {
            for (x, p) in row.iter_mut().enumerate() {
                *p = if x == 56 { 0xff00_0000 } else { 0xffff_ffff };
            }
        }
        for i in 0..10 {
            let x = 56. + (i * 10) as f64;
            assert!(doc.begin_tile_undo(&id, 10));
            assert!(doc.apply_liquify_dab(
                &id,
                Point2::new(x, 64.),
                Point2::new(x + 10., 64.),
                64.,
                1.,
                0.5,
                0.
            ));
            assert!(doc.commit_tile_undo(10));
            assert_eq!(
                doc.selected_layer().unwrap().pixels[64 * 384 + 66 + i * 10],
                0xff00_0000
            );
        }
        let f = doc.liquify.as_ref().unwrap();
        assert!(f.tiles.iter().any(Option::is_none));
        for _ in 0..10 {
            assert!(doc.undo(10));
        }
        assert!(
            doc.liquify
                .as_ref()
                .unwrap()
                .tiles
                .iter()
                .all(Option::is_none)
        );
        for _ in 0..10 {
            assert!(doc.redo(10));
        }
        assert_eq!(
            doc.selected_layer().unwrap().pixels[64 * 384 + 156],
            0xff00_0000
        );
    }
}
