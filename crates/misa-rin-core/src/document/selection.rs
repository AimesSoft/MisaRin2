//! Selection mask cache, contours, magic wand, selection geometry, and clipboard copy.

use super::*;

/// Shared by the normal selection and color-range preview. A new contour set
/// gets a process-wide identity even when the mask was edited in place or restored.
#[derive(Default)]
pub(crate) struct SelectionContours {
    pub generation: u64,
    pub polygons: Vec<Vec<[u32; 2]>>,
    pub edge_count: usize,
    pub threshold: u8,
    pub fill_rects: std::sync::OnceLock<Vec<[u32; 4]>>,
}

impl SelectionContours {
    pub(super) fn new(polygons: Vec<Vec<[u32; 2]>>, threshold: u8) -> Arc<Self> {
        // The low bit identifies the version with selection fill enabled.
        static NEXT: AtomicU64 = AtomicU64::new(2);
        Arc::new(Self {
            generation: NEXT.fetch_add(2, Ordering::Relaxed),
            edge_count: polygons.iter().map(Vec::len).sum(),
            polygons,
            threshold,
            fill_rects: std::sync::OnceLock::new(),
        })
    }
}

/// Lazily computed, persisted cache for selection bounding box & marching-ants polygons.
pub(super) struct SelectionCache {
    pub(super) state_dirty: bool,
    pub(super) polygons_dirty: bool,
    pub(super) mask_key: (usize, usize, usize),
    pub(super) state: SelectionState,
    pub(super) contours: Arc<SelectionContours>,
}

impl Default for SelectionCache {
    fn default() -> Self {
        Self {
            state_dirty: true,
            polygons_dirty: true,
            mask_key: (0, 0, 0),
            state: SelectionState {
                has_selection: false,
                bounds_x: 0,
                bounds_y: 0,
                bounds_w: 0,
                bounds_h: 0,
            },
            contours: Arc::default(),
        }
    }
}

impl SelectionCache {
    #[inline]
    pub(super) fn sync_mask_key(&mut self, selection_mask: Option<&Arc<Vec<u8>>>) {
        let key = selection_mask.map_or((0, 0, 0), |m| {
            (Arc::as_ptr(m) as usize, m.as_ptr() as usize, m.len())
        });
        if self.mask_key != key {
            self.mask_key = key;
            self.state_dirty = true;
            self.polygons_dirty = true;
        }
    }
}

/// Shape kind for `SelectionPreviewOverlay`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionPreviewKind {
    Rectangle,
    Ellipse,
    Polygon,
    Lasso,
}

impl From<SelectionShape> for SelectionPreviewKind {
    fn from(shape: SelectionShape) -> Self {
        match shape {
            SelectionShape::Rectangle => Self::Rectangle,
            SelectionShape::Ellipse => Self::Ellipse,
            SelectionShape::Polygon => Self::Polygon,
        }
    }
}

/// Live preview overlay for interactive Selection dragging / polygon / freehand lasso.
#[derive(Clone, Debug)]
pub struct SelectionPreviewOverlay {
    pub shape: SelectionPreviewKind,
    pub additive: bool,
    pub subtract: bool,
    pub fill: bool,
    pub start: Point2,
    pub end: Point2,
    pub closed: bool,
    pub points: Vec<Point2>,
    pub hover: Option<Point2>,
}

/// Cropped selection bitmap and its top-left origin inside the source document.
#[derive(Clone, Debug)]
pub(crate) struct CopiedSelection {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl LiveDocument {
    /// Execute magic wand selection using `misa_rin_engine::api::bucket_fill::magic_wand_mask`.
    pub fn apply_magic_wand(
        &mut self,
        start_x: i32,
        start_y: i32,
        tolerance: i32,
        additive: bool,
        history_limit: usize,
    ) -> bool {
        let comp = self.composite_argb();
        let Some(mut mask) = magic_wand_mask(
            self.width as i32,
            self.height as i32,
            comp,
            start_x,
            start_y,
            tolerance.clamp(0, 255),
            None,
        ) else {
            return false;
        };
        let before_mask = self.selection_mask.clone();
        self.push_selection_undo(before_mask, history_limit);
        // The flood search returns binary membership. Preserve any partially
        // selected pixels outside its result when adding to a painted mask.
        let existing = self
            .selection_mask
            .as_deref()
            .filter(|previous| additive && previous.len() == mask.len());
        for (i, v) in mask.iter_mut().enumerate() {
            if *v != 0 {
                *v = 255;
            } else if let Some(previous) = existing {
                *v = previous[i];
            }
        }
        self.selection_mask = Some(Arc::new(mask));
        self.invalidate_selection_cache();
        self.mark_overlay_changed();
        true
    }

    /// Rasterize the active Photoshop-style VectorPen path into the canvas selection mask.
    pub fn vector_pen_to_selection(&mut self, additive: bool, history_limit: usize) -> bool {
        if self.vector_pen.anchors.len() < 3 {
            return false;
        }
        let mut temp = self.vector_pen.clone();
        temp.closed = true;
        let poly = temp.sample_path_points(1.5);
        if poly.len() < 3 {
            return false;
        }
        let before_mask = self.selection_mask.clone();
        self.push_selection_undo(before_mask, history_limit);
        self.set_selection_polygon(&poly, additive)
    }

    // -------------------------------------------------------------------------
    // Selection Helpers (Arc-backed mask + cached bounds & marching-ants polygons)
    // -------------------------------------------------------------------------

    pub(crate) fn select_all(&mut self, history_limit: usize) -> bool {
        let len = self.width as usize * self.height as usize;
        if len == 0
            || self
                .selection_mask
                .as_deref()
                .is_some_and(|mask| mask.len() == len && mask.iter().all(|&v| v == 255))
        {
            return false;
        }
        self.push_selection_undo(self.selection_mask.clone(), history_limit);
        self.set_selection_mask_owned(Some(vec![255; len]));
        self.mark_overlay_changed();
        true
    }

    pub(crate) fn invert_selection(&mut self, history_limit: usize) -> bool {
        let len = self.width as usize * self.height as usize;
        if len == 0 {
            return false;
        }
        let next = match self.selection_mask.as_deref() {
            None => Some(vec![255; len]),
            Some(mask) if mask.iter().all(|&v| v == 255) => None,
            Some(mask) => Some(mask.iter().map(|&v| 255 - v).collect()),
        };
        self.push_selection_undo(self.selection_mask.clone(), history_limit);
        self.set_selection_mask_owned(next);
        self.mark_overlay_changed();
        true
    }

    pub(crate) fn fill_layer_selection(&mut self, idx: usize, color: u32) {
        let layer = &mut self.layers[idx];
        let source = layer.transform_source.clone();
        let pixels = layer.pixels_mut();
        if let Some(mask) = self.selection_mask.as_deref() {
            for (px, &coverage) in pixels.iter_mut().zip(mask) {
                *px = mix_selected_argb(*px, color, coverage);
            }
            if let Some(source) = source {
                layer.retain_masked_edit(&source, mask, self.width, self.height);
            }
        } else {
            pixels.fill(color);
        }
        layer.overflow = None;
        layer.text = None;
        layer.text_box_size = None;
        layer.thumb_dirty = true;
    }

    /// Copy the active layer (or visible descendants when a group layer is selected),
    /// masked by `selection_mask` and cropped tightly to the active selection bounds.
    /// When no selection is active, exports the full canvas dimensions at `(0, 0)`.
    pub(crate) fn copy_selected_region(&mut self) -> Option<CopiedSelection> {
        self.finish_3d_previews();
        let sel_idx = self.selected_layer_index()?;
        let layer = &self.layers[sel_idx];
        let cw = self.width as usize;
        let ch = self.height as usize;
        if cw == 0 || ch == 0 {
            return None;
        }

        // Resolve source pixels: either the active raster/text/3D layer or a composite of
        // visible non-group descendants when the active selection is a layer group.
        let group_buf: Option<Vec<u32>> = if layer.is_group {
            let group_id = layer.id.as_str();
            let prepared: Vec<PreparedLayer<'_>> = self
                .layers
                .iter()
                .enumerate()
                .filter(|(i, l)| !l.is_group && l.visible && self.is_descendant_of(*i, group_id))
                .map(|(_, l)| {
                    Self::build_prepared_layer(
                        &self.active_text_preview,
                        &self.layer_adjust_preview,
                        self.width,
                        self.height,
                        l,
                        None,
                    )
                })
                .collect();
            let mut buf = vec![0u32; cw * ch];
            if !prepared.is_empty() {
                for y in 0..ch {
                    let row = y * cw;
                    let yi = y as i32;
                    for x in 0..cw {
                        let idx = row + x;
                        buf[idx] = composite_layers_step(&prepared, x as i32, yi, idx, 0, 0).0;
                    }
                }
            }
            Some(buf)
        } else {
            None
        };
        let src_pixels: &[u32] = group_buf.as_deref().unwrap_or(&layer.pixels);

        if let Some(mask) = self.selection_mask.as_deref() {
            let state = self.selection_state();
            if state.has_selection && state.bounds_w > 0 && state.bounds_h > 0 {
                let x0 = (state.bounds_x.max(0) as usize).min(cw - 1);
                let y0 = (state.bounds_y.max(0) as usize).min(ch - 1);
                let bw = (state.bounds_w as usize).min(cw - x0).max(1);
                let bh = (state.bounds_h as usize).min(ch - y0).max(1);
                let mut cropped = vec![0u32; bw * bh];
                for y in 0..bh {
                    let src_row = (y0 + y) * cw + x0;
                    let dst_row = y * bw;
                    for x in 0..bw {
                        let idx = src_row + x;
                        let px = src_pixels.get(idx).copied().unwrap_or(0);
                        let cov = mask.get(idx).copied().unwrap_or(0);
                        cropped[dst_row + x] = mix_selected_argb(0, px, cov);
                    }
                }
                return Some(CopiedSelection {
                    origin_x: x0 as i32,
                    origin_y: y0 as i32,
                    width: bw as u32,
                    height: bh as u32,
                    pixels: cropped,
                });
            }
        }

        Some(CopiedSelection {
            origin_x: 0,
            origin_y: 0,
            width: self.width,
            height: self.height,
            pixels: src_pixels.to_vec(),
        })
    }

    pub(super) fn selection_preview_region(&self) -> Option<(u32, u32, u32, u32)> {
        self.free_transform
            .as_ref()
            .and_then(LiveTransformBackup::selection_region)
            .or_else(|| {
                let selection = self.layer_adjust_preview.as_ref()?.selection.as_ref()?;
                Some(selection.region().unwrap_or_default())
            })
    }

    pub fn selection_state(&self) -> SelectionState {
        let mut cache = self
            .selection_cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        cache.sync_mask_key(self.selection_mask.as_ref());
        if !cache.state_dirty {
            return cache.state.clone();
        }
        let state = if let Some(mask) = self.selection_mask.as_deref() {
            let w = self.width as usize;
            let h = self.height as usize;
            let mut min_x = w;
            let mut min_y = h;
            let mut max_x = 0usize;
            let mut max_y = 0usize;
            let mut any = false;
            let (l, t, r, b) =
                self.selection_preview_region()
                    .unwrap_or((0, 0, self.width, self.height));
            for y in t as usize..b as usize {
                let start = y * w + l as usize;
                let end = (y * w + r as usize).min(mask.len());
                if start >= end {
                    break;
                }
                let row = &mask[start..end];
                if let Some(first) = row.iter().position(|&v| v != 0) {
                    let last = row.iter().rposition(|&v| v != 0).unwrap();
                    any = true;
                    min_x = min_x.min(l as usize + first);
                    max_x = max_x.max(l as usize + last);
                    min_y = min_y.min(y);
                    max_y = y;
                }
            }
            if !any {
                SelectionState {
                    has_selection: false,
                    bounds_x: 0,
                    bounds_y: 0,
                    bounds_w: 0,
                    bounds_h: 0,
                }
            } else {
                SelectionState {
                    has_selection: true,
                    bounds_x: min_x as i64,
                    bounds_y: min_y as i64,
                    bounds_w: (max_x - min_x + 1) as i64,
                    bounds_h: (max_y - min_y + 1) as i64,
                }
            }
        } else {
            SelectionState {
                has_selection: false,
                bounds_x: 0,
                bounds_y: 0,
                bounds_w: 0,
                bounds_h: 0,
            }
        };
        cache.state = state.clone();
        cache.state_dirty = false;
        state
    }

    pub fn selection_ant_polygons(&self) -> Vec<Vec<[u32; 2]>> {
        self.selection_contours().polygons.clone()
    }

    pub(super) fn selection_contours(&self) -> Arc<SelectionContours> {
        let mut cache = self
            .selection_cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        cache.sync_mask_key(self.selection_mask.as_ref());
        if cache.polygons_dirty {
            cache.contours = self
                .selection_mask
                .as_deref()
                .map_or_else(Arc::default, |mask| {
                    if let Some(rect) = self.selection_preview_region() {
                        color_range::ant_polygons_in_rect(mask, self.width, rect)
                    } else {
                        color_range::ant_polygons_from_soft_mask(mask, self.width)
                    }
                });
            cache.polygons_dirty = false;
        }
        Arc::clone(&cache.contours)
    }

    pub fn is_point_inside_selection(&self, pos: Point2) -> bool {
        let Some(mask) = self.selection_mask.as_deref() else {
            return true;
        };
        let x = pos.x.floor() as i32;
        let y = pos.y.floor() as i32;
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return false;
        }
        mask.get((y as usize) * (self.width as usize) + (x as usize))
            .copied()
            .unwrap_or(0)
            != 0
    }

    pub fn prune_empty_selection_mask(&mut self) {
        let is_empty = self
            .selection_mask
            .as_ref()
            .map(|m| m.iter().all(|&b| b == 0))
            .unwrap_or(false);
        if is_empty {
            self.selection_mask = None;
            self.invalidate_selection_cache();
            self.mark_overlay_changed();
        }
    }

    pub fn set_selection_rect(&mut self, a: Point2, b: Point2, ellipse: bool, additive: bool) {
        let w = self.width as usize;
        let h = self.height as usize;
        if w == 0 || h == 0 {
            return;
        }
        let mut mask = if additive {
            self.selection_mask
                .as_deref()
                .cloned()
                .unwrap_or_else(|| vec![0u8; w * h])
        } else {
            vec![0u8; w * h]
        };
        let left = a.x.min(b.x);
        let right = a.x.max(b.x);
        let top = a.y.min(b.y);
        let bottom = a.y.max(b.y);
        if right < 0.0 || bottom < 0.0 || left >= w as f64 || top >= h as f64 {
            if !additive {
                self.set_selection_mask_owned(None);
                self.mark_overlay_changed();
            }
            return;
        }
        let min_x = (left.floor() as i32).clamp(0, w as i32 - 1) as usize;
        let max_x = (right.ceil() as i32).clamp(0, w as i32 - 1) as usize;
        let min_y = (top.floor() as i32).clamp(0, h as i32 - 1) as usize;
        let max_y = (bottom.ceil() as i32).clamp(0, h as i32 - 1) as usize;
        let cx = (left + right) * 0.5;
        let cy = (top + bottom) * 0.5;
        let rx = ((right - left) * 0.5).max(0.5);
        let ry = ((bottom - top) * 0.5).max(0.5);

        let mut any = false;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if ellipse {
                    let nx = (x as f64 + 0.5 - cx) / rx;
                    let ny = (y as f64 + 0.5 - cy) / ry;
                    if nx * nx + ny * ny > 1.0 {
                        continue;
                    }
                }
                mask[y * w + x] = 255;
                any = true;
            }
        }
        if any || additive {
            self.set_selection_mask_owned(Some(mask));
        } else {
            self.set_selection_mask_owned(None);
        }
        self.mark_overlay_changed();
    }

    /// Rasterize a closed polygon into the selection mask using scanline even-odd fill.
    pub fn set_selection_polygon(&mut self, points: &[Point2], additive: bool) -> bool {
        let w = self.width as usize;
        let h = self.height as usize;
        if w == 0 || h == 0 || points.len() < 3 {
            return false;
        }
        let mut mask = if additive {
            self.selection_mask
                .as_deref()
                .cloned()
                .unwrap_or_else(|| vec![0u8; w * h])
        } else {
            vec![0u8; w * h]
        };

        let mut any = false;
        Self::selection_polygon_spans(points, w, h, |span| {
            mask[span].fill(255);
            any = true;
        });

        if any || additive {
            self.set_selection_mask_owned(Some(mask));
        } else {
            self.set_selection_mask_owned(None);
        }
        self.mark_overlay_changed();
        any
    }

    pub(crate) fn subtract_selection_polygon(
        &mut self,
        points: &[Point2],
        history_limit: usize,
    ) -> bool {
        let Some(before) = self.selection_mask.clone() else {
            return false;
        };
        if points.len() < 3 || self.width == 0 || self.height == 0 {
            return false;
        }
        let mut mask = None;
        Self::selection_polygon_spans(points, self.width as usize, self.height as usize, |span| {
            if before[span.clone()].iter().any(|&alpha| alpha != 0) {
                mask.get_or_insert_with(|| (*before).clone())[span].fill(0);
            }
        });
        let Some(mask) = mask else {
            return false;
        };
        self.push_selection_undo(Some(before), history_limit);
        self.set_selection_mask_owned(mask.iter().any(|&alpha| alpha != 0).then_some(mask));
        self.mark_overlay_changed();
        true
    }

    fn selection_polygon_spans(
        points: &[Point2],
        w: usize,
        h: usize,
        mut visit: impl FnMut(std::ops::RangeInclusive<usize>),
    ) {
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in points {
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
        let y0 = (min_y.floor() as i32).clamp(0, h as i32 - 1) as usize;
        let y1 = (max_y.ceil() as i32).clamp(0, h as i32 - 1) as usize;
        polygon_spans(points, y0..=y1, |y, a, b| {
            let x_start = a.floor().max(0.0) as i32;
            let x_end = b.ceil().min(w as f64 - 1.0) as i32;
            if x_start <= x_end {
                let row = y * w;
                visit(row + x_start as usize..=row + x_end as usize);
            }
        });
    }

    // -------------------------------------------------------------------------
    // All 12 Layer Filters & Color Range (live preview + commit/cancel)
    // -------------------------------------------------------------------------

    pub(super) fn ink_source(&self, pixels: &Arc<Vec<u32>>) -> Arc<Vec<u32>> {
        self.softened_layers
            .iter()
            .rev()
            .find(|s| s.output.as_ptr() == Arc::as_ptr(pixels))
            .and_then(|s| s.input.upgrade())
            .unwrap_or_else(|| Arc::clone(pixels))
    }
}
