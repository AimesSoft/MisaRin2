//! Large, lightly painted layers use immutable 64 × 64 tiles between edits.
//! The working layer still offers contiguous, copy-on-write rows to tools.
//! A legacy slice read can expand a layer, but a cold layer and snapshots
//! share the tiles and do not retain each other's expanded copy.
use super::*;
use std::collections::HashSet;
use std::ops::{Deref, DerefMut};
use std::sync::OnceLock;

const SIDE: usize = 64;
const TILE: usize = SIDE * SIDE;
const MIN_PIXELS: usize = 512 * 512;

#[derive(Debug)]
pub(super) struct Tiles {
    width: usize,
    height: usize,
    cols: usize,
    data: Vec<Option<Box<[u32]>>>,
}
impl Tiles {
    fn encode(src: &[u32], width: usize, height: usize) -> Option<Self> {
        if src.len() < MIN_PIXELS || src.len() != width * height {
            return None;
        }
        let cols = width.div_ceil(SIDE);
        let rows = height.div_ceil(SIDE);
        // Reject dense layers before allocating any pixel tiles. A zero
        // alpha alone is insufficient: edits may expose hidden RGB later.
        let limit = src.len() / (2 * TILE);
        let mut occupied = Vec::new();
        for ty in 0..rows {
            for tx in 0..cols {
                let x = tx * SIDE;
                let y = ty * SIDE;
                let n = (width - x).min(SIDE);
                let end = (y + SIDE).min(height);
                if (y..end).any(|row| {
                    let start = row * width + x;
                    src[start..start + n].iter().any(|&p| p != 0)
                }) {
                    occupied.push((tx, ty));
                    if occupied.len() > limit {
                        return None;
                    }
                }
            }
        }
        let mut data = vec![None; cols * rows];
        for (tx, ty) in occupied {
            let mut tile = vec![0; TILE].into_boxed_slice();
            let n = (width - tx * SIDE).min(SIDE);
            for (dy, row) in tile
                .chunks_exact_mut(SIDE)
                .take(height - ty * SIDE)
                .enumerate()
            {
                let start = (ty * SIDE + dy) * width + tx * SIDE;
                row[..n].copy_from_slice(&src[start..start + n]);
            }
            data[ty * cols + tx] = Some(tile);
        }
        Some(Self {
            width,
            height,
            cols,
            data,
        })
    }

    #[inline]
    pub(super) fn pixel(&self, x: usize, y: usize) -> u32 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        self.data[(y / SIDE) * self.cols + x / SIDE]
            .as_ref()
            .map_or(0, |tile| tile[(y % SIDE) * SIDE + x % SIDE])
    }

    pub(super) fn memory_bytes(&self) -> usize {
        let dir_bytes = self.data.len() * std::mem::size_of::<Option<Box<[u32]>>>();
        let tile_bytes: usize = self
            .data
            .iter()
            .filter_map(|t| t.as_ref())
            .map(|t| t.len() * std::mem::size_of::<u32>())
            .sum();
        dir_bytes + tile_bytes
    }

    pub(super) fn row(&self, y: usize, dst: &mut [u32]) {
        let offset = (y % SIDE) * SIDE;
        for (i, out) in dst.chunks_mut(SIDE).enumerate() {
            if let Some(tile) = &self.data[(y / SIDE) * self.cols + i] {
                out.copy_from_slice(&tile[offset..offset + out.len()]);
            } else {
                out.fill(0);
            }
        }
    }
    fn expand(&self) -> Arc<Vec<u32>> {
        let mut pixels = vec![0; self.width * self.height];
        for (i, tile) in self.data.iter().enumerate() {
            let Some(tile) = tile else { continue };
            let x = i % self.cols * SIDE;
            let y = i / self.cols * SIDE;
            let n = (self.width - x).min(SIDE);
            for (dy, row) in tile.chunks_exact(SIDE).take(self.height - y).enumerate() {
                let start = (y + dy) * self.width + x;
                pixels[start..start + n].copy_from_slice(&row[..n]);
            }
        }
        Arc::new(pixels)
    }
}

/// ARGB pixels. Mutable access always detaches from immutable tiles first.
#[derive(Debug)]
pub struct LayerPixels(Storage);
#[derive(Debug)]
enum Storage {
    Flat {
        pixels: Arc<Vec<u32>>,
        checked: bool,
    },
    Sparse {
        tiles: Arc<Tiles>,
        flat: OnceLock<Arc<Vec<u32>>>,
    },
}
impl From<Arc<Vec<u32>>> for LayerPixels {
    fn from(pixels: Arc<Vec<u32>>) -> Self {
        Self(Storage::Flat {
            pixels,
            checked: false,
        })
    }
}
impl Clone for LayerPixels {
    fn clone(&self) -> Self {
        Self(match &self.0 {
            Storage::Flat { pixels, checked } => Storage::Flat {
                pixels: pixels.clone(),
                checked: *checked,
            },
            Storage::Sparse { tiles, .. } => Storage::Sparse {
                tiles: tiles.clone(),
                flat: OnceLock::new(),
            },
        })
    }
}
impl PartialEq for LayerPixels {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
impl Deref for LayerPixels {
    type Target = Arc<Vec<u32>>;
    fn deref(&self) -> &Self::Target {
        match &self.0 {
            Storage::Flat { pixels, .. } => pixels,
            Storage::Sparse { tiles, flat } => flat.get_or_init(|| tiles.expand()),
        }
    }
}
impl DerefMut for LayerPixels {
    fn deref_mut(&mut self) -> &mut Self::Target {
        if let Storage::Sparse { tiles, flat } = &mut self.0 {
            *self = flat.take().unwrap_or_else(|| tiles.expand()).into();
        }
        let Storage::Flat { pixels, checked } = &mut self.0 else {
            unreachable!()
        };
        *checked = false;
        pixels
    }
}
impl LayerPixels {
    /// Register currently held pixel buffer pointers as already live (so history accounting
    /// does not charge shared `Arc` buffers retained by the active document).
    pub(super) fn record_seen(&self, seen: &mut HashSet<usize>) {
        match &self.0 {
            Storage::Flat { pixels, .. } => {
                seen.insert(Arc::as_ptr(pixels) as usize);
            }
            Storage::Sparse { tiles, flat } => {
                seen.insert(Arc::as_ptr(tiles) as usize);
                if let Some(expanded) = flat.get() {
                    seen.insert(Arc::as_ptr(expanded) as usize);
                }
            }
        }
    }

    /// Estimate additional RAM owned by this `LayerPixels` without expanding sparse tiles,
    /// deduplicating shared `Arc` buffers against `seen`.
    pub(super) fn account_memory(&self, seen: &mut HashSet<usize>) -> usize {
        match &self.0 {
            Storage::Flat { pixels, .. } => {
                let ptr = Arc::as_ptr(pixels) as usize;
                if seen.insert(ptr) {
                    pixels.len() * std::mem::size_of::<u32>()
                } else {
                    0
                }
            }
            Storage::Sparse { tiles, flat } => {
                let mut total = 0usize;
                let tiles_ptr = Arc::as_ptr(tiles) as usize;
                if seen.insert(tiles_ptr) {
                    total += tiles.memory_bytes();
                }
                if let Some(expanded) = flat.get() {
                    let flat_ptr = Arc::as_ptr(expanded) as usize;
                    if seen.insert(flat_ptr) {
                        total += expanded.len() * std::mem::size_of::<u32>();
                    }
                }
                total
            }
        }
    }

    /// A shared tile directory alone never needs a speculative full-size copy.
    pub(super) fn existing_flat(&self) -> Option<&Arc<Vec<u32>>> {
        match &self.0 {
            Storage::Flat { pixels, .. } => Some(pixels),
            Storage::Sparse { flat, .. } => flat.get(),
        }
    }

    pub fn len(&self) -> usize {
        match &self.0 {
            Storage::Sparse { tiles, .. } => tiles.width * tiles.height,
            Storage::Flat { pixels, .. } => pixels.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn compact(&mut self, w: u32, h: u32) {
        match &mut self.0 {
            Storage::Sparse { flat, .. } => {
                flat.take();
            }
            Storage::Flat { pixels, checked } => {
                if *checked {
                    return;
                }
                *checked = true;
                if let Some(tiles) = Tiles::encode(pixels, w as usize, h as usize) {
                    self.0 = Storage::Sparse {
                        tiles: Arc::new(tiles),
                        flat: OnceLock::new(),
                    };
                }
            }
        }
    }
    pub(super) fn tiles(&self, w: u32, h: u32) -> Option<&Tiles> {
        match &self.0 {
            Storage::Sparse { tiles, .. }
                if tiles.width == w as usize && tiles.height == h as usize =>
            {
                Some(tiles)
            }
            _ => None,
        }
    }
    pub(super) fn rgba(&self, w: u32, h: u32) -> Vec<u8> {
        let Some(tiles) = self.tiles(w, h) else {
            return argb_to_rgba(self);
        };
        let mut out = vec![0; w as usize * h as usize * 4];
        let mut row = vec![0; w as usize];
        for (y, dst) in out.chunks_exact_mut(w as usize * 4).enumerate() {
            tiles.row(y, &mut row);
            for (slot, &argb) in dst.chunks_exact_mut(4).zip(&row) {
                slot.copy_from_slice(&argb_to_rgba_arr(argb));
            }
        }
        out
    }
}
impl LiveDocument {
    pub(super) fn compact_inactive_layers(&mut self) {
        if self.active_stroke.is_some()
            || self.tile_undo_recorder.is_some()
            || self.shared_brush.is_some()
        {
            return;
        }
        for layer in &mut self.layers {
            if !layer.is_group && layer.scene_3d.is_none() && layer.id != self.selected_layer_id {
                layer.pixels.compact(self.width, self.height);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cold_pixels_survive_edges_snapshots_thumbnails_and_legacy_slices() {
        let (w, h) = (1031, 517);
        let mut raw = vec![0; w * h];
        raw[0] = 0x00123456;
        raw[64 * w + 65] = 0x84123456;
        raw[w * h - 1] = 0xffab1234;
        let mut pixels = LayerPixels::from(Arc::new(raw.clone()));
        pixels.compact(w as u32, h as u32);
        let old = pixels.clone();
        let tiles = pixels.tiles(w as u32, h as u32).unwrap();
        assert_eq!(tiles.data.iter().flatten().count(), 3);
        assert_eq!(
            pixels.thumbnail(w as u32, h as u32),
            sample_argb_raw_nearest(&raw, w as u32, h as u32, LAYER_THUMB_MAX_SIDE)
        );
        assert_eq!(pixels.rgba(w as u32, h as u32), argb_to_rgba(&raw));
        assert!(matches!(&pixels.0,Storage::Sparse{flat,..} if flat.get().is_none()));
        assert_eq!(pixels.as_slice(), raw);
        Arc::make_mut(&mut pixels)[0] = 42;
        assert_eq!(old.as_slice(), raw);
        assert_eq!(pixels[0], 42);
        assert!(pixels.tiles(w as u32, h as u32).is_none());
        let mut full = LayerPixels::from(Arc::new(vec![0xffaabbcc; w * h]));
        full.compact(w as u32, h as u32);
        assert!(matches!(full.0, Storage::Flat { checked: true, .. }));
    }
}
