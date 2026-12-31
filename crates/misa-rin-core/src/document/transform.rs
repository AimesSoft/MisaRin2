//! Free transform operates in document coordinates. A layer retains both
//! its editable paint and the exact untransformed raster. Previews are
//! disposable projections of that source and never inputs to a later drag.

use super::*;
use misa_rin_creative::Affine2D;

mod crop;
pub(crate) use crop::CropSpec;
mod edits;
mod ink;
mod raster;
mod selection;
mod storage;

use ink::Painting;
pub(super) use ink::{Capture, finish_edit};
use raster::{Analysis, Raster, Target};
pub(super) use selection::SelectionMove;
use selection::{ActiveSelection, SelectionEdit};

/// Active 10-handle free transform backup & state.
#[derive(Clone)]
pub struct LiveTransformBackup {
    pub layer_id: String,
    pub original_pixels: Arc<Vec<u32>>,
    pub original_overflow: Option<LayerOverflowBuffer>,
    pub original_text: Option<RinTextData>,
    pub original_text_box_size: Option<(f32, f32)>,
    pub state: FreeTransformState,
    source: TransformSource,
    original_source: Option<Arc<TransformSource>>,
    selection: Option<SelectionEdit>,
    original_vectors: Option<Arc<Vec<Vec<[f32; 2]>>>>,
    analysis: Analysis,
    rendered: Affine2D,
    /// Half-open pixel bounds `(x0, y0, x1, y1)` dirtied by the latest transform preview.
    pub last_dirty_bounds: Option<(u32, u32, u32, u32)>,
}

/// Maps coordinates in the last edited drawing to document coordinates.
/// Cloning for undo shares the exact pixels and the brush history.
#[derive(Clone)]
pub struct TransformSource {
    pose: Affine2D,
    frame: Option<Arc<Frame>>,
    painting: Option<Arc<Painting>>,
    active_selection: Option<Arc<ActiveSelection>>,
}

struct Frame {
    raster: Raster,
    bounds: Rect2D,
    // After an edit the cached pixels may cover only the visible part.
    // The drawing still contains the rest, even across save/reopen.
    clipped: bool,
}

fn normalized(mut m: Affine2D) -> Affine2D {
    // Cancel floating-point drift after compositions such as 30°,20°,-50°.
    for v in [&mut m.a, &mut m.b, &mut m.c, &mut m.d, &mut m.tx, &mut m.ty] {
        if (*v - v.round()).abs() < 1e-9 {
            *v = v.round()
        }
    }
    m
}

fn validate_placement(m: Affine2D, rect: Rect2D) -> Result<(), String> {
    let b = map_rect(m, rect);
    if m.try_invert().is_none()
        || ![
            m.a, m.b, m.c, m.d, m.tx, m.ty, b.left, b.top, b.right, b.bottom,
        ]
        .into_iter()
        .all(|n| n.abs() < 1e12)
    {
        return Err("变换超出可用坐标范围".to_string());
    }
    Ok(())
}

fn grid_map(mut m: Affine2D) -> Option<Affine2D> {
    let axial = m.a.abs() == 1. && m.d.abs() == 1. && m.b == 0. && m.c == 0.;
    let swapped = m.b.abs() == 1. && m.c.abs() == 1. && m.a == 0. && m.d == 0.;
    if !(axial || swapped) {
        return None;
    }
    let half = |x: f64| swapped && (x.fract().abs() - 0.5).abs() < 1e-9;
    if !(m.tx.fract() == 0. || half(m.tx)) || !(m.ty.fract() == 0. || half(m.ty)) {
        return None;
    }
    // Half-cell pivots always choose the upper neighbour. Adding an
    // integer offset must not flip the tie through floating-point drift.
    m.tx = m.tx.ceil();
    m.ty = m.ty.ceil();
    Some(m)
}

fn map_rect(m: Affine2D, rect: Rect2D) -> Rect2D {
    let center = m.transform_point(rect.center());
    let width = m.a.abs() * rect.width() + m.c.abs() * rect.height();
    let height = m.b.abs() * rect.width() + m.d.abs() * rect.height();
    Rect2D::from_ltwh(
        center.x - width * 0.5,
        center.y - height * 0.5,
        width,
        height,
    )
}

fn union(a: Rect2D, b: Rect2D) -> Rect2D {
    Rect2D {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

fn outside(rect: Rect2D, w: u32, h: u32) -> bool {
    rect.left < 0. || rect.top < 0. || rect.right > w as f64 || rect.bottom > h as f64
}

fn projection_bounds(m: Affine2D, bounds: Rect2D) -> (i64, i64, i64, i64) {
    let rect = map_rect(m, bounds);
    // The interpolation fringe is half a source pixel, even after
    // magnification. Do not truncate it to two screen pixels.
    let dx = 2. + (m.a.abs() + m.c.abs()) * 0.5;
    let dy = 2. + (m.b.abs() + m.d.abs()) * 0.5;
    (
        (rect.left - dx).floor() as i64,
        (rect.top - dy).floor() as i64,
        (rect.right + dx).ceil() as i64,
        (rect.bottom + dy).ceil() as i64,
    )
}

fn footprint(m: Affine2D, bounds: Rect2D, w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let (l, t, r, b) = projection_bounds(m, bounds);
    let x0 = l.clamp(0, w as i64) as u32;
    let y0 = t.clamp(0, h as i64) as u32;
    let x1 = r.clamp(0, w as i64) as u32;
    let y1 = b.clamp(0, h as i64) as u32;
    (x0 < x1 && y0 < y1).then_some((x0, y0, x1, y1))
}

impl TransformSource {
    // Pasting a large image or opening a positioned bitmap can put ink
    // outside the page before the very first transform. The visible layer
    // alone would already be a cropped input. Reuse the decoded pixels.
    pub(crate) fn from_positioned_bitmap<P: Into<Arc<Vec<u32>>>>(
        pixels: impl FnOnce() -> P,
        (w, h): (u32, u32),
        (x, y): (i32, i32),
        (cw, ch): (u32, u32),
    ) -> Option<Arc<Self>> {
        if w == 0
            || h == 0
            || w > 16000
            || h > 16000
            || (x >= 0 && y >= 0 && x as u32 + w <= cw && y as u32 + h <= ch)
        {
            return None;
        }
        let mut raster = Raster::canvas(pixels().into(), w, h);
        if raster.pixels.len() != w as usize * h as usize {
            return None;
        }
        raster.x = x;
        raster.y = y;
        let bounds = raster.bounds().filter(|&r| outside(r, cw, ch))?;
        raster.trim(bounds);
        Some(Arc::new(Self {
            pose: Affine2D::IDENTITY,
            frame: Some(Arc::new(Frame {
                raster,
                bounds,
                clipped: false,
            })),
            painting: None,
            active_selection: None,
        }))
    }

    fn prepare(layer: &LiveLayer, w: u32, h: u32) -> Self {
        let mut source = layer.transform_source.as_deref().cloned().unwrap_or(Self {
            pose: Affine2D::IDENTITY,
            frame: None,
            painting: None,
            active_selection: None,
        });
        if source.frame.is_none() {
            let mut raster = layer
                .overflow
                .as_ref()
                .map(Raster::from_overflow)
                .unwrap_or_else(|| Raster::canvas(Arc::clone(&layer.pixels), w, h));
            let mut bounds = raster.bounds();
            let hidden = source.painting.as_ref().and_then(|p| p.hidden);
            if let Some(rect) = hidden {
                bounds = Some(bounds.map_or(rect, |v| union(v, rect)));
            } else if let Some(rect) = bounds {
                raster.trim(rect);
            }
            let bounds = bounds.unwrap_or_else(|| {
                let bw = (w as f64 * 0.5).max(1.);
                let bh = (h as f64 * 0.5).max(1.);
                Rect2D::from_ltwh((w as f64 - bw) * 0.5, (h as f64 - bh) * 0.5, bw, bh)
            });
            source.frame = Some(Arc::new(Frame {
                raster,
                bounds,
                clipped: hidden.is_some(),
            }));
        }
        source
    }

    pub(super) fn bounds(&self) -> Option<Rect2D> {
        // Derive the pivot from the same original rectangle for every
        // gesture. A tight bounding box of the rotated pixels would drift.
        let b = map_rect(self.pose, self.frame.as_ref()?.bounds);
        // Handles have a one-pixel minimum size. Extend about the pivot
        // equally on both sides when the actual drawing is smaller.
        let c = b.center();
        let w = b.width().max(1.);
        let h = b.height().max(1.);
        Some(Rect2D::from_ltwh(c.x - 0.5 * w, c.y - 0.5 * h, w, h))
    }

    fn footprint(&self, m: Affine2D, w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
        footprint(m, self.frame.as_ref()?.bounds, w, h)
    }

    pub(super) fn project_to_canvas(&self, w: u32, h: u32) -> Vec<u32> {
        let mut pixels = vec![0; w as usize * h as usize];
        let mut target = Target {
            page: None,
            pixels: &mut pixels,
            w: w as usize,
            h: h as usize,
            rect: (0, 0, w, h),
        };
        self.render(&mut target, self.pose, &Analysis::default());
        pixels
    }

    fn render(&self, target: &mut Target<'_>, pose: Affine2D, analysis: &Analysis) {
        let frame = self.frame.as_ref().unwrap();
        let exact = grid_map(pose).is_some();
        if let Some(scene) = &self.painting {
            if !exact || frame.clipped {
                scene.render(target, pose, analysis);
            }
            if !exact {
                return;
            }
        }
        frame.raster.draw(target, pose, analysis);
    }
}

impl LiveTransformBackup {
    /// Every nonzero byte in the live mask is inside the current projection.
    /// An off-page placement has an empty region, distinct from a layer turn.
    pub(super) fn selection_region(&self) -> Option<(u32, u32, u32, u32)> {
        self.selection.as_ref()?;
        Some(self.last_dirty_bounds.unwrap_or_default())
    }

    fn delta(&self) -> Affine2D {
        let b = self.state.bounds;
        normalized(
            self.state
                .matrix()
                .mul(Affine2D::translation(-b.left, -b.top)),
        )
    }

    fn pose(&self) -> Affine2D {
        normalized(self.delta().mul(self.source.pose))
    }
}

impl LiveDocument {
    // Capture the immutable source only after pending brush pixels and
    // their undo tiles have been committed, for both tools.
    pub(super) fn finish_paint_before_transform(&mut self) {
        if self.brush_preview.is_some() {
            self.end_brush_preview();
        }
        if let Some(rec) = self.tile_undo_recorder.as_ref()
            && !rec.layer_id.is_empty()
        {
            self.commit_tile_undo(rec.history_limit);
        }
    }

    pub fn begin_free_transform(&mut self) -> Result<FreeTransformViewState, String> {
        if self.layer_adjust_preview.is_some() {
            return Err("请先结束当前的移动".to_string());
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        let idx = self
            .selected_layer_index()
            .ok_or_else(|| "当前没有选中的图层".to_string())?;
        let layer = &self.layers[idx];
        if self.is_effective_locked(idx) {
            return Err("当前图层已锁定，无法自由变换".to_string());
        }
        if layer.is_group {
            return Err("请选择组内的绘画图层进行自由变换".to_string());
        }
        self.finish_paint_before_transform();
        let layer = &self.layers[idx];
        let (selection, source) = if let Some(mask) = &self.selection_mask {
            let (edit, source) = SelectionEdit::begin(self, layer, mask)?;
            (Some(edit), source)
        } else {
            (
                None,
                TransformSource::prepare(layer, self.width, self.height),
            )
        };
        let state = FreeTransformState::new(source.bounds().unwrap());
        let view = free_transform_to_view(&state, true);
        let last_dirty_bounds = source.footprint(source.pose, self.width, self.height);
        self.free_transform = Some(LiveTransformBackup {
            layer_id: layer.id.clone(),
            original_pixels: Arc::clone(&layer.pixels),
            original_overflow: layer.overflow.clone(),
            original_text: layer.text.clone(),
            original_text_box_size: layer.text_box_size,
            original_source: layer.transform_source.clone(),
            selection,
            original_vectors: layer.vector_strokes.clone(),
            source,
            analysis: Analysis::default(),
            state,
            last_dirty_bounds,
            rendered: Affine2D::IDENTITY,
        });
        self.mark_overlay_changed();
        Ok(view)
    }

    pub fn reset_free_transform(&mut self) -> Result<FreeTransformViewState, String> {
        let Some(ft) = self.free_transform.as_mut() else {
            return Err("未处于自由变换模式".to_string());
        };
        ft.state.reset();
        self.refresh_free_transform()
    }

    pub fn update_free_transform(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<FreeTransformViewState, String> {
        let Some(ft) = self.free_transform.as_mut() else {
            return Err("未处于自由变换模式".to_string());
        };
        if ![translate_x, translate_y, scale_x, scale_y, rotation_deg]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err("无效的自由变换参数".to_string());
        }
        let previous = ft.state.clone();
        ft.state.translation = Point2::new(translate_x, translate_y);
        ft.state.scale_x =
            scale_x.clamp(FreeTransformState::MIN_SCALE, FreeTransformState::MAX_SCALE);
        ft.state.scale_y =
            scale_y.clamp(FreeTransformState::MIN_SCALE, FreeTransformState::MAX_SCALE);
        ft.state.rotation = rotation_deg.to_radians();
        if let Err(e) = validate_placement(ft.pose(), ft.source.frame.as_ref().unwrap().bounds) {
            ft.state = previous;
            return Err(e);
        }
        self.refresh_free_transform()
    }

    fn refresh_free_transform(&mut self) -> Result<FreeTransformViewState, String> {
        let ft = self.free_transform.as_ref().unwrap();
        let idx = self
            .layer_index(&ft.layer_id)
            .ok_or_else(|| "变换图层已不存在".to_string())?;
        let ft = self.free_transform.as_mut().unwrap();
        let view = free_transform_to_view(&ft.state, true);
        let delta = ft.delta();
        if delta == ft.rendered {
            self.mark_overlay_changed();
            return Ok(view);
        }
        let pose = ft.pose();
        validate_placement(pose, ft.source.frame.as_ref().unwrap().bounds)?;
        let w = self.width as usize;
        let h = self.height as usize;
        let next = ft.source.footprint(pose, self.width, self.height);
        let dirty = union_u32_bbox(ft.last_dirty_bounds, next);
        let layer = &mut self.layers[idx];
        if delta == Affine2D::IDENTITY {
            layer.set_pixels_arc(ft.original_pixels.clone());
            layer.overflow = ft.original_overflow.clone();
            layer.transform_source = ft.original_source.clone();
            layer.vector_strokes = ft.original_vectors.clone();
            if let Some(edit) = &ft.selection {
                self.selection_mask = Some(edit.original.clone());
            }
        } else if let Some(edit) = &mut ft.selection {
            edit.preview(
                layer.pixels_arc_mut(),
                &mut self.selection_mask,
                (self.width, self.height),
                pose,
                ft.last_dirty_bounds,
                next,
                &ft.analysis,
            );
            edit.place(
                layer,
                self.selection_mask.as_ref().unwrap(),
                (self.width, self.height),
                pose,
            );
        } else {
            let original = &ft.source.frame.as_ref().unwrap().raster;
            if pose == Affine2D::IDENTITY
                && (original.w, original.h, original.x, original.y) == (w, h, 0, 0)
            {
                // Keep every byte, including RGB hidden under alpha zero.
                layer.set_pixels_arc(original.pixels.clone());
            } else {
                // Clear only the prior footprint. Never use a previous frame as
                // input. This is also the final frame on Enter or action replay.
                if Arc::strong_count(&layer.pixels) > 1 {
                    layer.set_pixels_owned(vec![0; w * h]);
                } else if let Some((x, y, r, b)) = ft.last_dirty_bounds {
                    let pixels = layer.pixels_mut();
                    for row in pixels[y as usize * w..b as usize * w].chunks_exact_mut(w) {
                        row[x as usize..r as usize].fill(0);
                    }
                }
                if let Some(rect) = next {
                    let mut target = Target {
                        page: None,
                        pixels: layer.pixels_mut(),
                        w,
                        h,
                        rect,
                    };
                    ft.source.render(&mut target, pose, &ft.analysis);
                }
            }
            layer.overflow = None;
            layer.transform_source = Some(Arc::new(TransformSource {
                pose,
                active_selection: None,
                ..ft.source.clone()
            }));
            layer.vector_strokes = ft.original_vectors.as_ref().map(|paths| {
                Arc::new(
                    paths
                        .iter()
                        .map(|p| {
                            p.iter()
                                .map(|&[x, y]| {
                                    let pos = delta.transform_point(Point2::new(x as _, y as _));
                                    [pos.x as f32, pos.y as f32]
                                })
                                .collect()
                        })
                        .collect(),
                )
            });
        }
        layer.thumb_dirty = true;
        let selected = ft.selection.is_some();
        let id = ft.layer_id.clone();
        ft.last_dirty_bounds = next;
        ft.rendered = delta;
        if selected {
            self.invalidate_selection_cache();
            self.mark_overlay_changed();
        }
        if let Some((x, y, r, b)) = dirty {
            self.mark_layer_changed_rect(&id, x as _, y as _, r as _, b as _, false);
        } else {
            self.mark_overlay_changed();
        }
        Ok(view)
    }

    pub fn apply_free_transform(&mut self, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let Some(ft) = self.free_transform.as_ref() else {
            return false;
        };
        if ft.delta() == Affine2D::IDENTITY {
            self.cancel_free_transform();
            return false;
        }
        if ft.rendered != ft.delta() && self.refresh_free_transform().is_err() {
            self.cancel_free_transform();
            return false;
        }
        let ft = self.free_transform.take().unwrap();
        let Some(idx) = self.layer_index(&ft.layer_id) else {
            return false;
        };
        self.layers[idx].text = None;
        self.layers[idx].text_box_size = None;
        let mut pre = self.capture_snapshot();
        if let Some(edit) = ft.selection {
            pre.selection_mask = Some(edit.original);
            self.prune_empty_selection_mask();
        }
        let old = &mut pre.layers[idx];
        old.pixels = ft.original_pixels.into();
        old.overflow = ft.original_overflow;
        old.text = ft.original_text;
        old.text_box_size = ft.original_text_box_size;
        old.transform_source = ft.original_source;
        old.vector_strokes = ft.original_vectors;
        self.push_history_entry(HistoryEntry::Full(pre), history_limit);
        self.mark_overlay_changed();
        if self.selected_layer_id == ft.layer_id {
            self.mark_active_layer_changed(true);
        } else {
            self.mark_changed(true);
        }
        self.sync_dirty_from_revision();
        true
    }

    pub fn cancel_free_transform(&mut self) -> bool {
        let Some(ft) = self.free_transform.take() else {
            return false;
        };
        if let Some(edit) = ft.selection {
            self.set_selection_mask_arc(Some(edit.original));
        }
        if let Some(idx) = self.layer_index(&ft.layer_id) {
            let layer = &mut self.layers[idx];
            layer.set_pixels_arc(ft.original_pixels);
            layer.overflow = ft.original_overflow;
            layer.text = ft.original_text;
            layer.text_box_size = ft.original_text_box_size;
            layer.transform_source = ft.original_source;
            layer.vector_strokes = ft.original_vectors;
            layer.thumb_dirty = true;
        }
        self.mark_overlay_changed();
        self.mark_changed(false);
        self.sync_dirty_from_revision();
        true
    }
}

// When the move tool can expose off-page ink, project a canvas-sized window
// of the same source. Never allocate the enclosing rectangle of a 64x zoom.
#[derive(Clone)]
pub(super) struct MoveWindow {
    pub layer_id: String,
    pub pixels: Arc<Vec<u32>>,
    source: TransformSource,
    analysis: Analysis,
}
impl std::fmt::Debug for MoveWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MoveWindow")
            .field("layer_id", &self.layer_id)
            .finish_non_exhaustive()
    }
}
impl MoveWindow {
    pub fn new(layer: &LiveLayer, w: u32, h: u32) -> Option<Self> {
        let source = layer.transform_source.as_ref()?;
        if layer.overflow.is_some()
            || !(source.bounds().is_some_and(|r| outside(r, w, h))
                || source.painting.as_ref().is_some_and(|p| p.hidden.is_some()))
        {
            return None;
        }
        Some(Self {
            layer_id: layer.id.clone(),
            pixels: Arc::clone(&layer.pixels),
            source: TransformSource::prepare(layer, w, h),
            analysis: Analysis::default(),
        })
    }

    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        let b = self.source.bounds().unwrap();
        (
            b.left.floor() as _,
            b.top.floor() as _,
            b.right.ceil() as _,
            b.bottom.ceil() as _,
        )
    }

    pub fn update(&mut self, dx: i32, dy: i32, w: u32, h: u32) {
        if Arc::get_mut(&mut self.pixels).is_none() {
            self.pixels = Arc::new(vec![0; w as usize * h as usize]);
        }
        let pixels = Arc::get_mut(&mut self.pixels).unwrap();
        pixels.fill(0);
        let mut target = Target {
            page: None,
            w: w as usize,
            h: h as usize,
            rect: (0, 0, w, h),
            pixels,
        };
        let pose = Affine2D::translation(dx as f64, dy as f64).mul(self.source.pose);
        self.source
            .render(&mut target, normalized(pose), &self.analysis);
    }
}

impl TransformSource {
    pub(super) fn record_seen(&self, seen: &mut std::collections::HashSet<usize>) {
        if let Some(frame) = &self.frame {
            seen.insert(Arc::as_ptr(&frame.raster.pixels) as usize);
        }
    }

    pub(super) fn account_memory(&self, seen: &mut std::collections::HashSet<usize>) -> usize {
        if let Some(frame) = &self.frame {
            let ptr = Arc::as_ptr(&frame.raster.pixels) as usize;
            if seen.insert(ptr) {
                return frame.raster.pixels.len() * std::mem::size_of::<u32>();
            }
        }
        0
    }
}

impl LiveLayer {
    /// A legacy bitmap can leave the page through the move tool or a
    /// canvas size change before its first free transform. Keep the same
    /// source that would have been created by a positioned import.
    pub(super) fn translated_source(
        &self,
        size: (u32, u32),
        dest: (u32, u32),
        (dx, dy): (i32, i32),
        crop: bool,
    ) -> Option<Arc<TransformSource>> {
        if self.transform_source.is_some() || crop {
            return self.placed_source(
                size.0,
                size.1,
                Affine2D::translation(dx as f64, dy as f64),
                crop,
            );
        }
        if self.text.is_some() || self.scene_3d.is_some() {
            return None;
        }
        if let Some(buf) = self.overflow.as_ref() {
            TransformSource::from_positioned_bitmap(
                || buf.pixels.clone(),
                (buf.width, buf.height),
                (
                    buf.origin_x.saturating_add(dx),
                    buf.origin_y.saturating_add(dy),
                ),
                dest,
            )
        } else {
            TransformSource::from_positioned_bitmap(
                || Arc::clone(&self.pixels),
                size,
                (dx, dy),
                dest,
            )
        }
    }

    pub(super) fn placed_source(
        &self,
        w: u32,
        h: u32,
        delta: Affine2D,
        crop: bool,
    ) -> Option<Arc<TransformSource>> {
        self.transform_source.as_ref()?;
        let mut source = TransformSource::prepare(self, w, h);
        if crop && source.bounds().is_some_and(|r| outside(r, w, h)) {
            return None;
        }
        source.active_selection = None;
        source.pose = normalized(delta.mul(source.pose));
        if crop && source.bounds().is_some_and(|r| outside(r, w, h)) {
            return None;
        }
        Some(Arc::new(source))
    }
}
