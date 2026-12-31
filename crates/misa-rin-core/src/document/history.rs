//! Undo/Redo history data model, tile/metadata deltas, and snapshot restoration.

use std::collections::HashSet;

use misa_rin_formats::preferences::HISTORY_LIMIT_AUTO;

use super::history_budget::{AutoHistoryBudget, auto_history_budget_for_canvas};
use super::*;

/// Tile edge length (in pixels) for incremental pixel-stroke undo deltas (64×64 = 16 KB/tile).
pub const UNDO_TILE_SIZE: u32 = 64;

#[derive(Clone)]
pub struct SavedTile {
    pub tx: u32,
    pub ty: u32,
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u32>,
}

#[derive(Clone)]
pub struct PixelTileDelta {
    pub layer_id: String,
    pub width: u32,
    pub height: u32,
    pub tiles: Vec<SavedTile>,
    pub content_bbox: Option<(u32, u32, u32, u32)>,
    pub content_bbox_dirty: bool,
    pub overflow: Option<LayerOverflowBuffer>,
    pub transform_source: Option<Arc<TransformSource>>,
    pub revision: u64,
}

/// Lightweight non-pixel metadata snapshot of a layer for zero-copy Undo/Redo.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerMetaSnapshot {
    pub name: String,
    pub visible: bool,
    pub opacity: f64,
    pub locked: bool,
    pub alpha_lock: bool,
    pub clipping_mask: bool,
    pub blend_mode: BlendMode,
}

/// Single layer metadata item inside a `LayerMetaDelta` batch.
#[derive(Clone, Debug)]
pub struct LayerMetaItem {
    pub layer_id: String,
    pub meta: LayerMetaSnapshot,
}

/// Bidirectional lightweight delta for layer metadata edits (visibility, opacity, blend mode, clipping, name, lock).
/// Supports both single-layer and multi-selected batch edits as one atomic undo step.
#[derive(Clone, Debug)]
pub struct LayerMetaDelta {
    pub items: Vec<LayerMetaItem>,
    pub revision: u64,
}

/// Bidirectional lightweight delta for selection mask edits (`select_all`, `deselect`, `invert_selection`, etc.).
#[derive(Clone)]
pub struct SelectionDelta {
    pub selection_mask: Option<Arc<Vec<u8>>>,
    pub revision: u64,
}

/// Bidirectional lightweight delta for perspective ruler edits (mode, visibility, horizon, vanishing points, reset).
#[derive(Clone, Debug)]
pub struct PerspectiveDelta {
    pub guide: PerspectiveGuide,
    pub revision: u64,
}

/// Compare two `PerspectiveGuide` states ignoring transient drag/snap-lock fields.
pub fn perspective_guide_eq(a: &PerspectiveGuide, b: &PerspectiveGuide) -> bool {
    let pt_eq = |p: Point2, q: Point2| (p.x - q.x).abs() <= 1e-6 && (p.y - q.y).abs() <= 1e-6;
    let opt_pt_eq = |p: Option<Point2>, q: Option<Point2>| match (p, q) {
        (Some(p), Some(q)) => pt_eq(p, q),
        (None, None) => true,
        _ => false,
    };
    a.mode == b.mode
        && a.enabled == b.enabled
        && a.visible == b.visible
        && (a.horizon_y - b.horizon_y).abs() <= 1e-6
        && pt_eq(a.vp1, b.vp1)
        && opt_pt_eq(a.vp2, b.vp2)
        && opt_pt_eq(a.vp3, b.vp3)
        && (a.snap_angle_tolerance_degrees - b.snap_angle_tolerance_degrees).abs() <= 1e-6
}

/// Return a sanitized clone of `PerspectiveGuide` with transient drag/lock handles cleared.
pub fn sanitize_perspective_guide(guide: &PerspectiveGuide) -> PerspectiveGuide {
    let mut g = guide.clone();
    g.pointer_up();
    g.reset_lock();
    g
}

#[derive(Clone)]
pub enum HistoryEntry {
    Full(HistorySnapshot),
    PixelTiles(PixelTileDelta),
    LayerMeta(LayerMetaDelta),
    Selection(SelectionDelta),
    Perspective(PerspectiveDelta),
    Scene3dMeta(Scene3dMetaDelta),
    Scene3dPaintTiles(Scene3dPaintTileDelta),
}

#[derive(Clone)]
pub struct HistorySnapshot {
    /// The active path follows the change of coordinates on a document crop only.
    pub(super) crop_path: Option<Box<VectorPenState>>,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<LayerHistoryData>,
    pub selected_layer_id: String,
    pub selected_layer_ids: Vec<String>,
    pub layer_selection_anchor_id: Option<String>,
    pub selection_mask: Option<Arc<Vec<u8>>>,
    pub perspective: PerspectiveGuide,
    pub revision: u64,
}

#[derive(Clone)]
pub struct LayerHistoryData {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f64,
    pub locked: bool,
    pub alpha_lock: bool,
    pub clipping_mask: bool,
    pub blend_mode: BlendMode,
    pub is_group: bool,
    pub parent_id: Option<String>,
    pub expanded: bool,
    pub pixels: LayerPixels,
    pub overflow: Option<LayerOverflowBuffer>,
    pub text: Option<RinTextData>,
    pub text_box_size: Option<(f32, f32)>,
    pub scene_3d: Option<Box<Scene3dLayerState>>,
    pub vector_strokes: Option<Arc<Vec<Vec<[f32; 2]>>>>,
    pub transform_source: Option<Arc<TransformSource>>,
}

impl LiveDocument {
    // -------------------------------------------------------------------------
    // Undo / Redo History
    // -------------------------------------------------------------------------

    #[inline]
    pub(super) fn alloc_history_revision(&mut self) -> u64 {
        let rev = self.next_history_revision;
        self.next_history_revision = self.next_history_revision.wrapping_add(1).max(1);
        rev
    }

    #[inline]
    pub fn sync_dirty_from_revision(&mut self) {
        self.dirty = self.saved_history_revision != Some(self.history_revision);
    }

    /// Record the current history revision as saved/clean (`dirty = false`).
    pub fn mark_saved(&mut self) {
        self.saved_history_revision = Some(self.history_revision);
        self.dirty = false;
    }

    /// Record pixel / mask `Arc` pointers currently owned by the active document so history
    /// memory accounting only charges allocations retained exclusively by undo/redo entries.
    fn record_live_history_ptrs(&self, seen: &mut HashSet<usize>) {
        for layer in &self.layers {
            layer.pixels.record_seen(seen);
            if let Some(ov) = &layer.overflow {
                seen.insert(Arc::as_ptr(&ov.pixels) as usize);
            }
            if let Some(ts) = &layer.transform_source {
                ts.record_seen(seen);
            }
            if let Some(s3d) = &layer.scene_3d {
                seen.insert(Arc::as_ptr(&s3d.composited_paint) as usize);
                for sub in &s3d.paint_layers {
                    seen.insert(Arc::as_ptr(&sub.pixels) as usize);
                }
            }
        }
        if let Some(mask) = &self.selection_mask {
            seen.insert(Arc::as_ptr(mask) as usize);
        }
    }

    /// Estimate additional RAM retained by a single `HistoryEntry`, deduplicating shared `Arc`
    /// buffers against `seen`.
    fn account_history_entry_bytes(entry: &HistoryEntry, seen: &mut HashSet<usize>) -> usize {
        const META_ENTRY_OVERHEAD: usize = 1024;
        match entry {
            HistoryEntry::Full(snap) => {
                let mut total = META_ENTRY_OVERHEAD;
                for layer in &snap.layers {
                    total += layer.pixels.account_memory(seen);
                    if let Some(ov) = &layer.overflow {
                        let ptr = Arc::as_ptr(&ov.pixels) as usize;
                        if seen.insert(ptr) {
                            total += ov.pixels.len() * std::mem::size_of::<u32>();
                        }
                    }
                    if let Some(ts) = &layer.transform_source {
                        total += ts.account_memory(seen);
                    }
                    if let Some(s3d) = &layer.scene_3d {
                        let comp_ptr = Arc::as_ptr(&s3d.composited_paint) as usize;
                        if seen.insert(comp_ptr) {
                            total += s3d.composited_paint.len() * std::mem::size_of::<u32>();
                        }
                        for sub in &s3d.paint_layers {
                            let sub_ptr = Arc::as_ptr(&sub.pixels) as usize;
                            if seen.insert(sub_ptr) {
                                total += sub.pixels.len() * std::mem::size_of::<u32>();
                            }
                        }
                    }
                }
                if let Some(mask) = &snap.selection_mask {
                    let ptr = Arc::as_ptr(mask) as usize;
                    if seen.insert(ptr) {
                        total += mask.len();
                    }
                }
                total
            }
            HistoryEntry::PixelTiles(delta) => {
                let mut total = META_ENTRY_OVERHEAD;
                for tile in &delta.tiles {
                    total += tile.pixels.len() * std::mem::size_of::<u32>();
                }
                if let Some(ov) = &delta.overflow {
                    let ptr = Arc::as_ptr(&ov.pixels) as usize;
                    if seen.insert(ptr) {
                        total += ov.pixels.len() * std::mem::size_of::<u32>();
                    }
                }
                if let Some(ts) = &delta.transform_source {
                    total += ts.account_memory(seen);
                }
                total
            }
            HistoryEntry::Selection(delta) => {
                let mut total = META_ENTRY_OVERHEAD;
                if let Some(mask) = &delta.selection_mask {
                    let ptr = Arc::as_ptr(mask) as usize;
                    if seen.insert(ptr) {
                        total += mask.len();
                    }
                }
                total
            }
            HistoryEntry::Scene3dPaintTiles(delta) => {
                let tile_bytes: usize = delta
                    .tiles
                    .iter()
                    .map(|t| t.pixels.len() * std::mem::size_of::<u32>())
                    .sum();
                META_ENTRY_OVERHEAD + tile_bytes
            }
            HistoryEntry::LayerMeta(_)
            | HistoryEntry::Perspective(_)
            | HistoryEntry::Scene3dMeta(_) => META_ENTRY_OVERHEAD,
        }
    }

    /// Estimate total extra RAM currently retained by this document's undo + redo stacks.
    pub fn history_extra_memory_bytes(&self) -> usize {
        let mut seen = HashSet::new();
        self.record_live_history_ptrs(&mut seen);
        let undo_bytes: usize = self
            .undo_stack
            .iter()
            .rev()
            .map(|e| Self::account_history_entry_bytes(e, &mut seen))
            .sum();
        let redo_bytes: usize = self
            .redo_stack
            .iter()
            .rev()
            .map(|e| Self::account_history_entry_bytes(e, &mut seen))
            .sum();
        undo_bytes.saturating_add(redo_bytes)
    }

    /// Trim `undo_stack` using the dual-gate automatic budget (step ceiling + byte ceiling,
    /// keeping at least `budget.min_steps` recent entries).
    pub fn trim_undo_stack_with_budget(&mut self, budget: AutoHistoryBudget) {
        while self.undo_stack.len() > budget.max_steps {
            self.undo_stack.pop_front();
        }
        if self.undo_stack.len() <= budget.min_steps {
            return;
        }
        let mut seen = HashSet::new();
        self.record_live_history_ptrs(&mut seen);
        let mut used_bytes = 0usize;
        let mut keep = 0usize;
        for entry in self.undo_stack.iter().rev() {
            let entry_bytes = Self::account_history_entry_bytes(entry, &mut seen);
            if keep >= budget.min_steps && used_bytes.saturating_add(entry_bytes) > budget.max_bytes
            {
                break;
            }
            used_bytes = used_bytes.saturating_add(entry_bytes);
            keep += 1;
        }
        let excess = self.undo_stack.len().saturating_sub(keep);
        for _ in 0..excess {
            self.undo_stack.pop_front();
        }
    }

    /// Trim `redo_stack` using the dual-gate automatic budget.
    fn trim_redo_stack_with_budget(&mut self, budget: AutoHistoryBudget) {
        if self.redo_stack.len() > budget.max_steps {
            let excess = self.redo_stack.len() - budget.max_steps;
            self.redo_stack.drain(0..excess);
        }
        if self.redo_stack.len() <= budget.min_steps {
            return;
        }
        let mut seen = HashSet::new();
        self.record_live_history_ptrs(&mut seen);
        let mut used_bytes = 0usize;
        let mut keep = 0usize;
        for entry in self.redo_stack.iter().rev() {
            let entry_bytes = Self::account_history_entry_bytes(entry, &mut seen);
            if keep >= budget.min_steps && used_bytes.saturating_add(entry_bytes) > budget.max_bytes
            {
                break;
            }
            used_bytes = used_bytes.saturating_add(entry_bytes);
            keep += 1;
        }
        let excess = self.redo_stack.len().saturating_sub(keep);
        if excess > 0 {
            self.redo_stack.drain(0..excess);
        }
    }

    /// Trim both `undo_stack` and `redo_stack` together against a single byte budget,
    /// prioritizing `undo_stack` first and then allocating remaining headroom to `redo_stack`.
    pub fn trim_history_with_budget(&mut self, budget: AutoHistoryBudget) {
        while self.undo_stack.len() > budget.max_steps {
            self.undo_stack.pop_front();
        }
        if self.redo_stack.len() > budget.max_steps {
            let excess = self.redo_stack.len() - budget.max_steps;
            self.redo_stack.drain(0..excess);
        }
        let mut seen = HashSet::new();
        self.record_live_history_ptrs(&mut seen);
        let mut used_bytes = 0usize;
        let mut keep_undo = 0usize;
        for entry in self.undo_stack.iter().rev() {
            let entry_bytes = Self::account_history_entry_bytes(entry, &mut seen);
            if keep_undo >= budget.min_steps
                && used_bytes.saturating_add(entry_bytes) > budget.max_bytes
            {
                break;
            }
            used_bytes = used_bytes.saturating_add(entry_bytes);
            keep_undo += 1;
        }
        let undo_excess = self.undo_stack.len().saturating_sub(keep_undo);
        for _ in 0..undo_excess {
            self.undo_stack.pop_front();
        }

        let mut keep_redo = 0usize;
        for entry in self.redo_stack.iter().rev() {
            let entry_bytes = Self::account_history_entry_bytes(entry, &mut seen);
            if used_bytes.saturating_add(entry_bytes) > budget.max_bytes {
                break;
            }
            used_bytes = used_bytes.saturating_add(entry_bytes);
            keep_redo += 1;
        }
        let redo_excess = self.redo_stack.len().saturating_sub(keep_redo);
        if redo_excess > 0 {
            self.redo_stack.drain(0..redo_excess);
        }
    }

    /// Immediately trim existing undo/redo stacks to match a new `history_limit`.
    /// When `history_limit == 0` (`HISTORY_LIMIT_AUTO`), applies the dynamic RAM + canvas budget.
    pub fn trim_history(&mut self, history_limit: usize) {
        if history_limit == HISTORY_LIMIT_AUTO as usize {
            let budget = auto_history_budget_for_canvas(self.width, self.height);
            self.trim_history_with_budget(budget);
            return;
        }
        let limit = history_limit.clamp(5, 200);
        while self.undo_stack.len() > limit {
            self.undo_stack.pop_front();
        }
        if self.redo_stack.len() > limit {
            let excess = self.redo_stack.len() - limit;
            self.redo_stack.drain(0..excess);
        }
    }

    pub(super) fn push_history_entry(&mut self, entry: HistoryEntry, history_limit: usize) {
        self.history_revision = self.alloc_history_revision();
        self.undo_stack.push_back(entry);
        self.redo_stack.clear();
        if history_limit == HISTORY_LIMIT_AUTO as usize {
            let budget = auto_history_budget_for_canvas(self.width, self.height);
            self.trim_undo_stack_with_budget(budget);
        } else {
            let limit = history_limit.clamp(5, 200);
            while self.undo_stack.len() > limit {
                self.undo_stack.pop_front();
            }
        }
        self.sync_dirty_from_revision();
    }

    pub fn capture_snapshot(&self) -> HistorySnapshot {
        HistorySnapshot {
            width: self.width,
            crop_path: None,
            height: self.height,
            layers: self
                .layers
                .iter()
                .map(|l| LayerHistoryData {
                    id: l.id.clone(),
                    name: l.name.clone(),
                    visible: l.visible,
                    opacity: l.opacity,
                    locked: l.locked,
                    alpha_lock: l.alpha_lock,
                    clipping_mask: l.clipping_mask,
                    blend_mode: l.blend_mode.clone(),
                    is_group: l.is_group,
                    parent_id: l.parent_id.clone(),
                    expanded: l.expanded,
                    pixels: match &self.shared_brush {
                        Some(s) if s.painted && s.layer_id == l.id => {
                            let mut pixels = s.source.to_vec();
                            SharedBrush::write_rows(&s.rows, &mut pixels, self.width as usize);
                            Arc::new(pixels).into()
                        }
                        _ => l.pixels.clone(),
                    },
                    overflow: l.overflow.clone(),
                    text: l.text.clone(),
                    text_box_size: l.text_box_size,
                    scene_3d: l.scene_3d.as_ref().map(|s| Box::new(s.clone_for_history())),
                    vector_strokes: l.vector_strokes.clone(),
                    transform_source: l.transform_source.clone(),
                })
                .collect(),
            selected_layer_id: self.selected_layer_id.clone(),
            selected_layer_ids: self.effective_selected_layer_ids(),
            layer_selection_anchor_id: self.layer_selection_anchor_id.clone(),
            selection_mask: self.selection_mask.clone(),
            perspective: sanitize_perspective_guide(&self.perspective),
            revision: self.history_revision,
        }
    }

    pub fn push_undo(&mut self, history_limit: usize) {
        // Rasterize, duplicate and merge snapshot the layers before consuming their pixels.
        self.finish_3d_previews();
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        // A structural undo entry can otherwise pin a full working image
        // after switching to the new layer. Share its immutable tiles too.
        if self.shared_brush.is_none() && self.active_stroke.is_none() {
            let (w, h) = (self.width, self.height);
            if let Some(layer) = self.selected_layer_mut()
                && !layer.is_group
                && layer.scene_3d.is_none()
            {
                layer.pixels.compact(w, h);
            }
        }
        let snap = self.capture_snapshot();
        self.push_history_entry(HistoryEntry::Full(snap), history_limit);
    }

    /// Push a lightweight layer metadata delta onto `undo_stack` without cloning pixel buffers.
    pub fn push_layer_meta_undo(
        &mut self,
        layer_id: &str,
        before_meta: LayerMetaSnapshot,
        history_limit: usize,
    ) {
        self.push_layers_meta_undo(
            vec![LayerMetaItem {
                layer_id: layer_id.to_string(),
                meta: before_meta,
            }],
            history_limit,
        );
    }

    /// Push a batched lightweight layer metadata delta for one or more layers as a single undo step.
    pub fn push_layers_meta_undo(&mut self, items: Vec<LayerMetaItem>, history_limit: usize) {
        if items.is_empty() {
            return;
        }
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let delta = LayerMetaDelta {
            items,
            revision: self.history_revision,
        };
        self.push_history_entry(HistoryEntry::LayerMeta(delta), history_limit);
    }

    /// Push a lightweight selection mask delta onto `undo_stack`.
    pub fn push_selection_undo(&mut self, before_mask: Option<Arc<Vec<u8>>>, history_limit: usize) {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let delta = SelectionDelta {
            selection_mask: before_mask,
            revision: self.history_revision,
        };
        self.push_history_entry(HistoryEntry::Selection(delta), history_limit);
    }

    /// Push a lightweight perspective guide delta onto `undo_stack`.
    pub fn push_perspective_undo(&mut self, before_guide: PerspectiveGuide, history_limit: usize) {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let delta = PerspectiveDelta {
            guide: sanitize_perspective_guide(&before_guide),
            revision: self.history_revision,
        };
        self.push_history_entry(HistoryEntry::Perspective(delta), history_limit);
    }

    /// Push a lightweight 3D metadata / camera / sublayer-stack delta onto `undo_stack`.
    pub fn push_scene3d_meta_undo(
        &mut self,
        layer_id: String,
        before: Scene3dMetaSnapshot,
        history_limit: usize,
    ) {
        let delta = Scene3dMetaDelta {
            layer_id,
            meta: before,
            revision: self.history_revision,
        };
        self.push_history_entry(HistoryEntry::Scene3dMeta(delta), history_limit);
    }

    /// Push an incremental 64×64 UV paint-tile delta onto `undo_stack`.
    pub fn push_scene3d_paint_tiles_undo(
        &mut self,
        mut delta: Scene3dPaintTileDelta,
        history_limit: usize,
    ) {
        if delta.tiles.is_empty() {
            return;
        }
        delta.revision = self.history_revision;
        self.push_history_entry(HistoryEntry::Scene3dPaintTiles(delta), history_limit);
    }

    /// In-place swap a `PixelTileDelta` with the target layer's pixels and mark only the
    /// union dirty rect of the touched tiles (`< 0.2ms`, keeping `Arc::strong_count == 1`).
    /// Returns `Err(delta)` untouched if the target layer is missing or dimensions mismatch
    /// so callers never silently swallow a history entry.
    pub(super) fn apply_tile_delta(
        &mut self,
        mut delta: PixelTileDelta,
    ) -> Result<PixelTileDelta, PixelTileDelta> {
        if delta.width != self.width || delta.height != self.height {
            return Err(delta);
        }
        let Some(idx) = self.layer_index(&delta.layer_id) else {
            return Err(delta);
        };
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        if self.layers[idx].pixels.len() < canvas_w.saturating_mul(canvas_h) {
            return Err(delta);
        }
        let mut damage = Damage::default();
        let previous_gen = self.layers[idx].pixel_gen;
        {
            let current = self.layers[idx].transform_source.take();
            let layer_pixels = self.layers[idx].pixels_mut_raw();
            for tile in &mut delta.tiles {
                let px0 = tile.tx * UNDO_TILE_SIZE;
                let py0 = tile.ty * UNDO_TILE_SIZE;
                if px0 >= self.width || py0 >= self.height {
                    continue;
                }
                let tw = tile.w.min(self.width - px0) as usize;
                let th = tile.h.min(self.height - py0) as usize;
                damage.add((px0, py0, px0 + tw as u32, py0 + th as u32));
                let tile_stride = tile.w as usize;
                for row in 0..th {
                    let dst_start = (py0 as usize + row) * canvas_w + (px0 as usize);
                    let tile_start = row * tile_stride;
                    layer_pixels[dst_start..dst_start + tw]
                        .swap_with_slice(&mut tile.pixels[tile_start..tile_start + tw]);
                }
            }
            self.layers[idx].transform_source =
                std::mem::replace(&mut delta.transform_source, current);
        }
        if let Some(field) = self.liquify.as_mut() {
            // The newer node identifies this stroke in either direction.
            field.swap_history(
                self.history_revision.max(delta.revision),
                previous_gen,
                self.layers[idx].pixel_gen,
            );
        }
        std::mem::swap(&mut self.layers[idx].content_bbox, &mut delta.content_bbox);
        std::mem::swap(
            &mut self.layers[idx].content_bbox_dirty,
            &mut delta.content_bbox_dirty,
        );
        std::mem::swap(&mut self.layers[idx].overflow, &mut delta.overflow);
        std::mem::swap(&mut self.history_revision, &mut delta.revision);
        self.layers[idx].thumb_dirty = true;

        let had_overlay_preview = self.selection_preview.take().is_some()
            || !self.polygon_selection_points.is_empty()
            || self.shape_preview.take().is_some()
            || self.perspective_pen_preview.take().is_some()
            || self.layer_adjust_preview.take().is_some()
            || self.active_text_preview.take().is_some();
        self.polygon_selection_points.clear();
        if had_overlay_preview {
            self.overlay_revision = self.overlay_revision.saturating_add(1);
        }

        self.mark_layer_regions(&delta.layer_id, &damage, false);
        self.sync_dirty_from_revision();
        Ok(delta)
    }

    /// In-place swap a lightweight `LayerMetaDelta` (single or batch) without cloning pixel buffers.
    pub(super) fn apply_layer_meta_delta(
        &mut self,
        mut delta: LayerMetaDelta,
    ) -> Result<LayerMetaDelta, LayerMetaDelta> {
        if delta.items.is_empty() {
            return Err(delta);
        }
        let mut indices = Vec::with_capacity(delta.items.len());
        for item in &delta.items {
            let Some(idx) = self.layer_index(&item.layer_id) else {
                return Err(delta);
            };
            indices.push(idx);
        }
        let mut any_opacity_changed = false;
        let mut any_visual_changed = false;
        for (item, idx) in delta.items.iter_mut().zip(indices.into_iter()) {
            let opacity_changed = (self.layers[idx].opacity - item.meta.opacity).abs() > 1e-6;
            let visible_changed = self.layers[idx].visible != item.meta.visible;
            let clipping_changed = self.layers[idx].clipping_mask != item.meta.clipping_mask;
            let blend_changed = self.layers[idx].blend_mode != item.meta.blend_mode;
            any_opacity_changed |= opacity_changed;
            any_visual_changed |= visible_changed || clipping_changed || blend_changed;

            std::mem::swap(&mut self.layers[idx].name, &mut item.meta.name);
            std::mem::swap(&mut self.layers[idx].visible, &mut item.meta.visible);
            std::mem::swap(&mut self.layers[idx].opacity, &mut item.meta.opacity);
            std::mem::swap(&mut self.layers[idx].locked, &mut item.meta.locked);
            std::mem::swap(&mut self.layers[idx].alpha_lock, &mut item.meta.alpha_lock);
            std::mem::swap(
                &mut self.layers[idx].clipping_mask,
                &mut item.meta.clipping_mask,
            );
            std::mem::swap(&mut self.layers[idx].blend_mode, &mut item.meta.blend_mode);
        }
        std::mem::swap(&mut self.history_revision, &mut delta.revision);

        if any_visual_changed || (any_opacity_changed && delta.items.len() > 1) {
            self.mark_changed(false);
        } else if any_opacity_changed {
            self.mark_layer_opacity_changed(&delta.items[0].layer_id, false);
        } else {
            self.revision = self.revision.saturating_add(1);
            self.updated_at_micros = now_micros();
        }
        self.sync_dirty_from_revision();
        Ok(delta)
    }

    /// In-place swap a lightweight `SelectionDelta` and refresh selection cache + overlay.
    pub(super) fn apply_selection_delta(&mut self, mut delta: SelectionDelta) -> SelectionDelta {
        std::mem::swap(&mut self.selection_mask, &mut delta.selection_mask);
        std::mem::swap(&mut self.history_revision, &mut delta.revision);
        self.invalidate_selection_cache();
        self.selection_preview = None;
        self.polygon_selection_points.clear();
        self.polygon_last_tap_ms = None;
        self.polygon_last_tap_pos = None;
        self.mark_overlay_changed();
        self.sync_dirty_from_revision();
        delta
    }

    /// In-place swap a lightweight `PerspectiveDelta` and refresh overlay.
    pub(super) fn apply_perspective_delta(
        &mut self,
        mut delta: PerspectiveDelta,
    ) -> PerspectiveDelta {
        std::mem::swap(&mut self.perspective, &mut delta.guide);
        self.perspective.pointer_up();
        self.perspective.reset_lock();
        delta.guide.pointer_up();
        delta.guide.reset_lock();
        self.perspective_pen_preview = None;
        std::mem::swap(&mut self.history_revision, &mut delta.revision);
        self.mark_overlay_changed();
        self.sync_dirty_from_revision();
        delta
    }

    /// In-place swap a `Scene3dMetaDelta` (camera/lighting/shading/guide/sublayer stack) and re-render.
    pub(super) fn apply_scene3d_meta_delta(
        &mut self,
        mut delta: Scene3dMetaDelta,
    ) -> Result<Scene3dMetaDelta, Scene3dMetaDelta> {
        let Some(idx) = self.layer_index(&delta.layer_id) else {
            return Err(delta);
        };
        if self.layers[idx].scene_3d.is_none() {
            return Err(delta);
        }
        let doc_w = self.width;
        let doc_h = self.height;
        let dirty_rect = {
            let layer = &mut self.layers[idx];
            let s3d = layer.scene_3d.as_deref_mut().unwrap();
            s3d.active_proxy = None;
            let old_bbox = s3d
                .last_rendered_bbox
                .or_else(|| s3d.gbuffer.as_ref().map(|g| g.bbox));
            let scene_graph_changed = s3d.show_parent_figure_head
                != delta.meta.show_parent_figure_head
                || s3d.head_attach_transform != delta.meta.head_attach_transform
                || s3d.extra_nodes.len() != delta.meta.extra_nodes.len()
                || s3d
                    .extra_nodes
                    .iter()
                    .zip(delta.meta.extra_nodes.iter())
                    .any(|(a, b)| {
                        a.record.id != b.record.id
                            || a.record.visible != b.record.visible
                            || a.record.attach_anchor != b.record.attach_anchor
                            || a.record.transform != b.record.transform
                            || a.record.parent_id != b.record.parent_id
                            || a.record.body_pose_json != b.record.body_pose_json
                    });
            let asset_changed = s3d.asset_id != delta.meta.asset_id
                || s3d.plugin_id != delta.meta.plugin_id
                || s3d.asset_rel_path != delta.meta.asset_rel_path
                || s3d.asset_sha256 != delta.meta.asset_sha256
                || s3d.missing_asset != delta.meta.missing_asset;
            let need_gbuffer = asset_changed
                || scene_graph_changed
                || params_require_gbuffer_rebuild(&s3d.params, &delta.meta.params);
            let paint_stack_changed = s3d.paint_layers.len() != delta.meta.paint_layers.len()
                || s3d
                    .paint_layers
                    .iter()
                    .zip(delta.meta.paint_layers.iter())
                    .any(|(a, b)| {
                        a.id != b.id
                            || a.visible != b.visible
                            || (a.opacity - b.opacity).abs() > 1e-5
                            || !Arc::ptr_eq(&a.pixels, &b.pixels)
                    });

            std::mem::swap(&mut s3d.asset_id, &mut delta.meta.asset_id);
            std::mem::swap(&mut s3d.plugin_id, &mut delta.meta.plugin_id);
            std::mem::swap(&mut s3d.asset_rel_path, &mut delta.meta.asset_rel_path);
            std::mem::swap(&mut s3d.asset_sha256, &mut delta.meta.asset_sha256);
            std::mem::swap(
                &mut s3d.asset_display_name,
                &mut delta.meta.asset_display_name,
            );
            std::mem::swap(&mut s3d.embedded_glb, &mut delta.meta.embedded_glb);
            std::mem::swap(
                &mut s3d.embedded_meta_json,
                &mut delta.meta.embedded_meta_json,
            );
            std::mem::swap(&mut s3d.asset, &mut delta.meta.asset);
            std::mem::swap(&mut s3d.missing_asset, &mut delta.meta.missing_asset);
            std::mem::swap(&mut s3d.params, &mut delta.meta.params);
            std::mem::swap(&mut s3d.paint_layers, &mut delta.meta.paint_layers);
            std::mem::swap(
                &mut s3d.active_paint_layer_id,
                &mut delta.meta.active_paint_layer_id,
            );
            std::mem::swap(&mut s3d.extra_nodes, &mut delta.meta.extra_nodes);
            std::mem::swap(
                &mut s3d.show_parent_figure_head,
                &mut delta.meta.show_parent_figure_head,
            );
            std::mem::swap(
                &mut s3d.head_attach_transform,
                &mut delta.meta.head_attach_transform,
            );
            s3d.ensure_valid_active_sublayer();

            if paint_stack_changed {
                s3d.recomposite_paint_layers(None);
            }

            let new_bbox = if !s3d.missing_asset {
                if need_gbuffer || s3d.gbuffer.is_none() {
                    if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                        layer.pixels = Arc::new(rendered).into();
                        layer.pixel_gen = alloc_pixel_gen();
                        layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                            Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                        } else {
                            None
                        };
                        layer.content_bbox_dirty = false;
                        Some(bbox)
                    } else {
                        old_bbox
                    }
                } else {
                    let pixels = Arc::make_mut(&mut layer.pixels);
                    layer.pixel_gen = alloc_pixel_gen();
                    s3d.recomposite_from_gbuffer(pixels, None)
                }
            } else {
                old_bbox
            };
            layer.thumb_dirty = true;
            union_xywh(old_bbox, new_bbox)
        };

        std::mem::swap(&mut self.history_revision, &mut delta.revision);
        if let Some((x, y, w, h)) = dirty_rect {
            self.mark_layer_changed_rect(
                &delta.layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                false,
            );
        } else {
            self.revision = self.revision.saturating_add(1);
            self.updated_at_micros = now_micros();
        }
        self.sync_dirty_from_revision();
        Ok(delta)
    }

    /// In-place swap a 64×64 UV paint-tile delta on a 3D layer's paint sublayer and recomposite
    /// the 3D layer from its cached G-Buffer in microseconds.
    pub(super) fn apply_scene3d_paint_tile_delta(
        &mut self,
        mut delta: Scene3dPaintTileDelta,
    ) -> Result<Scene3dPaintTileDelta, Scene3dPaintTileDelta> {
        let Some(idx) = self.layer_index(&delta.layer_id) else {
            return Err(delta);
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let dirty_canvas = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return Err(delta);
            };
            s3d.active_proxy = None;
            let Some(sub_idx) = s3d
                .paint_layers
                .iter()
                .position(|p| p.id == delta.sublayer_id)
            else {
                return Err(delta);
            };
            if s3d.paint_layers[sub_idx].width != delta.width
                || s3d.paint_layers[sub_idx].height != delta.height
            {
                return Err(delta);
            }
            let pw = delta.width;
            let ph = delta.height;
            let stride = pw as usize;
            let mut ux0 = pw;
            let mut uy0 = ph;
            let mut ux1 = 0u32;
            let mut uy1 = 0u32;
            {
                let sub_pixels = Arc::make_mut(&mut s3d.paint_layers[sub_idx].pixels);
                if sub_pixels.len() < (pw as usize).saturating_mul(ph as usize) {
                    return Err(delta);
                }
                for tile in &mut delta.tiles {
                    let px0 = tile.tx * UNDO_TILE_SIZE;
                    let py0 = tile.ty * UNDO_TILE_SIZE;
                    if px0 >= pw || py0 >= ph {
                        continue;
                    }
                    let tw = tile.w.min(pw - px0) as usize;
                    let th = tile.h.min(ph - py0) as usize;
                    ux0 = ux0.min(px0);
                    uy0 = uy0.min(py0);
                    ux1 = ux1.max(px0 + tw as u32);
                    uy1 = uy1.max(py0 + th as u32);
                    let tile_stride = tile.w as usize;
                    for row in 0..th {
                        let dst_start = (py0 as usize + row) * stride + (px0 as usize);
                        let tile_start = row * tile_stride;
                        sub_pixels[dst_start..dst_start + tw]
                            .swap_with_slice(&mut tile.pixels[tile_start..tile_start + tw]);
                    }
                }
            }
            if ux0 < ux1 && uy0 < uy1 {
                s3d.recomposite_paint_layers(Some((ux0, uy0, ux1 - ux0, uy1 - uy0)));
            }
            let canvas_rect = if !s3d.missing_asset {
                if s3d.gbuffer.is_some() {
                    let pixels = Arc::make_mut(&mut layer.pixels);
                    layer.pixel_gen = alloc_pixel_gen();
                    s3d.recomposite_from_gbuffer(pixels, None)
                } else if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                    layer.pixels = Arc::new(rendered).into();
                    layer.pixel_gen = alloc_pixel_gen();
                    layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                        Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                    } else {
                        None
                    };
                    layer.content_bbox_dirty = false;
                    Some(bbox)
                } else {
                    None
                }
            } else {
                None
            };
            layer.thumb_dirty = true;
            canvas_rect
        };

        std::mem::swap(&mut self.history_revision, &mut delta.revision);
        if let Some((x, y, w, h)) = dirty_canvas {
            self.mark_layer_changed_rect(
                &delta.layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                false,
            );
        } else {
            self.mark_changed(false);
        }
        self.sync_dirty_from_revision();
        Ok(delta)
    }

    pub fn restore_snapshot(&mut self, snap: HistorySnapshot) {
        self.finish_liquify();
        self.shared_brush = None;
        self.tile_undo_recorder = None;
        let dim_changed = self.width != snap.width || self.height != snap.height;
        self.width = snap.width;
        self.height = snap.height;
        if dim_changed {
            self.view_auto_fitted = false;
            crate::native_bridge::bump_viewport_revision();
        }
        self.layers = snap
            .layers
            .into_iter()
            .map(|l| LiveLayer {
                id: l.id,
                name: l.name,
                visible: l.visible,
                opacity: l.opacity,
                locked: l.locked,
                alpha_lock: l.alpha_lock,
                clipping_mask: l.clipping_mask,
                blend_mode: l.blend_mode.clone(),
                is_group: l.is_group,
                parent_id: l.parent_id,
                expanded: l.expanded,
                pixels: l.pixels,
                overflow: l.overflow,
                text: l.text,
                text_box_size: l.text_box_size,
                scene_3d: l.scene_3d,
                vector_strokes: l.vector_strokes,
                transform_source: l.transform_source,
                thumbnail_url: mem_images::blank_placeholder(),
                thumb_dirty: !l.is_group,
                content_bbox: None,
                content_bbox_dirty: !l.is_group,
                pixel_gen: alloc_pixel_gen(),
            })
            .collect();
        self.selected_layer_id = snap.selected_layer_id;
        self.selected_layer_ids = snap.selected_layer_ids;
        self.layer_selection_anchor_id = snap.layer_selection_anchor_id;
        self.normalize_layer_hierarchy();
        self.normalize_layer_selection();
        self.selection_mask = snap.selection_mask;
        if let Some(path) = snap.crop_path {
            self.vector_pen = *path;
        }
        self.perspective = sanitize_perspective_guide(&snap.perspective);
        self.history_revision = snap.revision;
        self.invalidate_selection_cache();
        self.overlay_revision = self.overlay_revision.saturating_add(1);
        self.selection_preview = None;
        self.polygon_selection_points.clear();
        self.shape_preview = None;
        self.perspective_pen_preview = None;
        self.filter_backup = None;
        self.color_range = None;
        self.free_transform = None;
        self.layer_adjust_preview = None;
        self.active_text_preview = None;
        self.mark_changed(false);
        self.sync_dirty_from_revision();
    }

    /// Roll back the most recent entry on `undo_stack` in-place WITHOUT pushing onto `redo_stack`.
    /// Used when cancelling an in-progress gesture that had already pushed a snapshot so the
    /// cancelled gesture never pollutes `redo_stack`.
    pub fn rollback_last_undo(&mut self) -> bool {
        if self.tile_undo_recorder.is_some() {
            let _ = self.cancel_tile_undo();
        }
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        match prev {
            HistoryEntry::Full(snap) => {
                self.restore_snapshot(snap);
                true
            }
            HistoryEntry::PixelTiles(delta) => match self.apply_tile_delta(delta) {
                Ok(_) => true,
                Err(unapplied) => {
                    self.undo_stack
                        .push_back(HistoryEntry::PixelTiles(unapplied));
                    false
                }
            },
            HistoryEntry::LayerMeta(delta) => match self.apply_layer_meta_delta(delta) {
                Ok(_) => true,
                Err(unapplied) => {
                    self.undo_stack
                        .push_back(HistoryEntry::LayerMeta(unapplied));
                    false
                }
            },
            HistoryEntry::Selection(delta) => {
                let _ = self.apply_selection_delta(delta);
                true
            }
            HistoryEntry::Perspective(delta) => {
                let _ = self.apply_perspective_delta(delta);
                true
            }
            HistoryEntry::Scene3dMeta(delta) => match self.apply_scene3d_meta_delta(delta) {
                Ok(_) => true,
                Err(unapplied) => {
                    self.undo_stack
                        .push_back(HistoryEntry::Scene3dMeta(unapplied));
                    false
                }
            },
            HistoryEntry::Scene3dPaintTiles(delta) => {
                match self.apply_scene3d_paint_tile_delta(delta) {
                    Ok(_) => true,
                    Err(unapplied) => {
                        self.undo_stack
                            .push_back(HistoryEntry::Scene3dPaintTiles(unapplied));
                        false
                    }
                }
            }
        }
    }

    pub fn undo(&mut self, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        if self.filter_backup.is_some() {
            return self.cancel_filter();
        }
        if self.free_transform.is_some() {
            return self.cancel_free_transform();
        }
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        let redo_entry = match prev {
            HistoryEntry::Full(snap) => {
                let mut current = self.capture_snapshot();
                if snap.crop_path.is_some() {
                    current.crop_path = Some(Box::new(self.vector_pen.clone()));
                }
                self.restore_snapshot(snap);
                HistoryEntry::Full(current)
            }
            HistoryEntry::PixelTiles(delta) => match self.apply_tile_delta(delta) {
                Ok(swapped) => HistoryEntry::PixelTiles(swapped),
                Err(unapplied) => {
                    self.undo_stack
                        .push_back(HistoryEntry::PixelTiles(unapplied));
                    return false;
                }
            },
            HistoryEntry::LayerMeta(delta) => match self.apply_layer_meta_delta(delta) {
                Ok(swapped) => HistoryEntry::LayerMeta(swapped),
                Err(unapplied) => {
                    self.undo_stack
                        .push_back(HistoryEntry::LayerMeta(unapplied));
                    return false;
                }
            },
            HistoryEntry::Selection(delta) => {
                let swapped = self.apply_selection_delta(delta);
                HistoryEntry::Selection(swapped)
            }
            HistoryEntry::Perspective(delta) => {
                let swapped = self.apply_perspective_delta(delta);
                HistoryEntry::Perspective(swapped)
            }
            HistoryEntry::Scene3dMeta(delta) => match self.apply_scene3d_meta_delta(delta) {
                Ok(swapped) => HistoryEntry::Scene3dMeta(swapped),
                Err(unapplied) => {
                    self.undo_stack
                        .push_back(HistoryEntry::Scene3dMeta(unapplied));
                    return false;
                }
            },
            HistoryEntry::Scene3dPaintTiles(delta) => {
                match self.apply_scene3d_paint_tile_delta(delta) {
                    Ok(swapped) => HistoryEntry::Scene3dPaintTiles(swapped),
                    Err(unapplied) => {
                        self.undo_stack
                            .push_back(HistoryEntry::Scene3dPaintTiles(unapplied));
                        return false;
                    }
                }
            }
        };
        self.redo_stack.push(redo_entry);
        if history_limit == HISTORY_LIMIT_AUTO as usize {
            let budget = auto_history_budget_for_canvas(self.width, self.height);
            self.trim_redo_stack_with_budget(budget);
        } else {
            let limit = history_limit.clamp(5, 200);
            if self.redo_stack.len() > limit {
                let excess = self.redo_stack.len() - limit;
                self.redo_stack.drain(0..excess);
            }
        }
        true
    }

    pub fn redo(&mut self, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            // Cancel any stray uncommitted tile recorder instead of committing (which would wipe redo_stack).
            let _ = self.cancel_tile_undo();
        }
        if self.filter_backup.is_some() || self.free_transform.is_some() {
            return false;
        }
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let undo_entry = match next {
            HistoryEntry::Full(snap) => {
                let mut current = self.capture_snapshot();
                if snap.crop_path.is_some() {
                    current.crop_path = Some(Box::new(self.vector_pen.clone()));
                }
                self.restore_snapshot(snap);
                HistoryEntry::Full(current)
            }
            HistoryEntry::PixelTiles(delta) => match self.apply_tile_delta(delta) {
                Ok(swapped) => HistoryEntry::PixelTiles(swapped),
                Err(unapplied) => {
                    self.redo_stack.push(HistoryEntry::PixelTiles(unapplied));
                    return false;
                }
            },
            HistoryEntry::LayerMeta(delta) => match self.apply_layer_meta_delta(delta) {
                Ok(swapped) => HistoryEntry::LayerMeta(swapped),
                Err(unapplied) => {
                    self.redo_stack.push(HistoryEntry::LayerMeta(unapplied));
                    return false;
                }
            },
            HistoryEntry::Selection(delta) => {
                let swapped = self.apply_selection_delta(delta);
                HistoryEntry::Selection(swapped)
            }
            HistoryEntry::Perspective(delta) => {
                let swapped = self.apply_perspective_delta(delta);
                HistoryEntry::Perspective(swapped)
            }
            HistoryEntry::Scene3dMeta(delta) => match self.apply_scene3d_meta_delta(delta) {
                Ok(swapped) => HistoryEntry::Scene3dMeta(swapped),
                Err(unapplied) => {
                    self.redo_stack.push(HistoryEntry::Scene3dMeta(unapplied));
                    return false;
                }
            },
            HistoryEntry::Scene3dPaintTiles(delta) => {
                match self.apply_scene3d_paint_tile_delta(delta) {
                    Ok(swapped) => HistoryEntry::Scene3dPaintTiles(swapped),
                    Err(unapplied) => {
                        self.redo_stack
                            .push(HistoryEntry::Scene3dPaintTiles(unapplied));
                        return false;
                    }
                }
            }
        };
        self.undo_stack.push_back(undo_entry);
        if history_limit == HISTORY_LIMIT_AUTO as usize {
            let budget = auto_history_budget_for_canvas(self.width, self.height);
            self.trim_undo_stack_with_budget(budget);
        } else {
            let limit = history_limit.clamp(5, 200);
            while self.undo_stack.len() > limit {
                self.undo_stack.pop_front();
            }
        }
        true
    }
}
