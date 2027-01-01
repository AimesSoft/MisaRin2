//! Live painting document model: multi-layer RGBA/ARGB pixel buffers, 27 blend modes,
//! undo/redo history stack, selection mask, free transform, live filter sessions,
//! perspective ruler, curve pen, pixel brush/eraser/spray/smudge/liquify/bucket/magic-wand,
//! geometry transforms, manga text rasterization, and `.rin` serialization.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// Process-wide strictly monotonic non-zero pixel generation counter so restored snapshots
/// never reset `pixel_gen` to `0` and collide with in-flight async thumbnail workers.
static NEXT_LAYER_PIXEL_GEN: AtomicU64 = AtomicU64::new(1);

#[inline]
pub(crate) fn alloc_pixel_gen() -> u64 {
    let g = NEXT_LAYER_PIXEL_GEN.fetch_add(1, Ordering::Relaxed);
    if g == 0 {
        NEXT_LAYER_PIXEL_GEN.fetch_add(1, Ordering::Relaxed).max(1)
    } else {
        g
    }
}

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

const COMPOSITE_PARALLEL_PIXEL_THRESHOLD: usize = 32_768;
pub(crate) const DEFAULT_MORPHOLOGY_RADIUS_PX: f64 = 0.10;

// A frame waits synchronously for these rows. A brush preview often crosses
// 32K pixels mid-stroke, where waking Rayon workers can cost more than the
// entire composite. Keep small patches local, including the proof pass.
// Full layer-cache builds and filters have separate scheduling decisions.
#[cfg(not(target_family = "wasm"))]
fn parallel_dirty_region(width: usize, height: usize) -> bool {
    const MIN_PIXELS: usize = 128 * 1024;
    height >= 32 && width.saturating_mul(height) > MIN_PIXELS
}

use bern::media::MediaSource;
use misa_rin_creative::{
    CanvasBounds, CanvasTextAlign as CreativeTextAlign, CanvasTextData as CreativeTextData,
    CanvasTextOrientation as CreativeTextOrientation, CurveControlPoint, CurveInterpolationMode,
    CurvePenPath, FreeTransformState, PerspectiveGuide,
    PerspectiveGuideMode as CreativePerspectiveMode, Point2, Rect2D, RenderedTextBitmap,
    Scene3dProxyMode, ShapeGenerator, ShapeToolVariant, SplatterSprayEngine, SplatterSpraySettings,
    StrokeStabilizer, TextEngine, TextLayoutGeometry, VirtualPressure,
    bake_screen_proxy_to_paint_sublayer, composite_paint_sublayers,
    composite_stroke_proxy_with_gbuffer, compute_perspective_guide_from_camera,
    project_paint_sublayer_unlit_to_canvas,
};
use misa_rin_engine::{
    api::{
        bucket_fill::{
            BucketPattern, LockedBucketRegion, compute_locked_bucket_region,
            flood_fill_patch_with_pattern, magic_wand_mask,
        },
        cpu_filters::{EdgeSofteningPreview, antialias_argb, cpu_filters_apply_filter_rgba_bytes},
    },
    blend::blend_brush_pixel,
    brush_math::{StrokePaintMode, StrokeSpeedSmoother},
    cpu_brush::{
        BrushDab, BrushRenderExtras, BrushTarget, BrushWashTileStore, FlatBrushWashStore,
        MaskedBrushTip, PatternTexture, SmudgeBrushParams, SmudgeStrokeState, StampPoint,
        WashTileStore, cpu_brush_draw_dabs_buildup_ex, cpu_brush_draw_dabs_wash_ex,
        cpu_brush_draw_points_ex, cpu_brush_draw_points_wash_ex, cpu_brush_draw_smudge_ex,
        cpu_brush_draw_spray_ex, cpu_brush_fill_polygon,
        cpu_brush_sample_segment_points_with_residual, cpu_brush_single_stamp_point,
    },
};
use misa_rin_formats::{
    blend::{argb_to_rgba, blend_argb, build_layer_argb, rgba_to_argb},
    brush_library::{BrushDynamics, BrushPreset},
    color_range::{count_layer_colors, reduce_color_range},
    export::{ResampleFilter, resize_rgba},
    rin::{
        CanvasCreationLogic, CanvasLayerBlendMode, CanvasLayerData, CanvasSettings,
        CanvasTextAlign as RinTextAlign, CanvasTextData as RinTextData,
        CanvasTextOrientation as RinTextOrientation, PerspectiveGuideMode as RinPerspectiveMode,
        PerspectiveGuideState, PointF, ProjectDocument, generate_layer_id, generate_project_id,
        now_micros,
    },
};
use misa_rin_protocol::misarin::{
    BlendMode, CanvasAnchor, FilterKind, FilterSessionState, FreeTransformViewState, LayerSummary,
    PerspectiveMode, PerspectiveState, ResampleMode, SelectionShape, SelectionState, ShapeVariant,
    SwallowColorLineMode, SymmetryMode, SymmetryState, TextAlign, TextOrientation,
};

use crate::mem_images;
use crate::scene3d_layer::{
    Active3dStrokeProxy, Scene3dLayerState, Scene3dMetaDelta, Scene3dMetaSnapshot,
    Scene3dPaintTileDelta, extract_changed_uv_tiles, params_require_gbuffer_rebuild, union_xywh,
};
use crate::vector_pen::VectorPenState;

pub(crate) mod color_range;
mod enclose_fill;
mod liquify;
pub(crate) use liquify::Dab as LiquifyDab;
mod marker_smudge;
mod selection_brush;
mod selection_display;
mod transform;
use selection_brush::{BrushSurface, SelectionBrush};
pub(crate) use transform::CropSpec;
pub use transform::{LiveTransformBackup, TransformSource};

mod compositor;
mod compositor_present;
mod damage;
mod fill_and_vector;
mod filters;
#[cfg(not(target_family = "wasm"))]
mod gpu_pixels;
mod history;
pub mod history_budget;
mod layer_ops;
mod layer_tree;
mod painting_effects;
mod painting_params;
mod painting_stroke;
mod persistence;
mod scene3d;
mod selection;
mod sparse_pixels;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_incremental;
mod text_layers;
mod thumbnails;
mod tile_pool;
mod tile_undo;

use damage::{Damage, Updates};
pub use sparse_pixels::LayerPixels;

use compositor::{
    LayerPixelSource, PreparedLayer, PreparedNode, ThreeTierCompositeCache, blend_normal_fast_argb,
    composite_layers_step, composite_nodes_pixel_argb, composite_pixel_argb,
    composite_single_layer, div_255_round, write_rgba_and_bgra_premul,
};
use fill_and_vector::polygon_spans;
pub use fill_and_vector::{
    CurvePenInteractiveState, DocumentBucketPreview, PerspectivePenPreview, ShapePreviewOverlay,
};
use filters::SoftenedLayer;
pub use filters::{
    FilterRegion, LiveFilterBackup, apply_filter_pixels, apply_filter_pixels_with_meta,
    compute_filter_fast_preview, compute_filter_full_preview, filter_fast_preview_dimensions,
    filter_is_identity, merge_filtered_with_selection, resample_argb_bilinear,
};
pub(crate) use filters::{compute_layer_filter_preview, mix_selected_argb};
pub use history::{
    HistoryEntry, HistorySnapshot, LayerHistoryData, LayerMetaDelta, LayerMetaItem,
    LayerMetaSnapshot, PerspectiveDelta, PixelTileDelta, SavedTile, SelectionDelta, UNDO_TILE_SIZE,
    perspective_guide_eq, sanitize_perspective_guide,
};
pub use layer_ops::LayerAdjustPreview;
pub use painting_params::{
    ActiveStrokeSession, BrushDrawParams, BrushRenderAssets, default_spray_settings,
    expand_brush_dabs_with_symmetry, expand_scatter_particles_with_symmetry,
    expand_spray_particles_with_symmetry, expand_stamp_points_with_symmetry,
    symmetry_extra_copies_with_rot, symmetry_guide_lines, symmetry_transform_points,
};
pub use persistence::{
    argb_to_rgba_arr, blend_from_rin, blend_to_rin, free_transform_to_view, text_align_from_rin,
    text_align_to_rin, text_orientation_from_rin, text_orientation_to_rin,
};
use selection::SelectionCache;
pub(crate) use selection::SelectionContours;
pub use selection::{SelectionPreviewKind, SelectionPreviewOverlay};
pub use text_layers::ActiveTextPreview;
#[cfg(test)]
pub(crate) use thumbnails::sample_argb_raw_nearest;
pub(crate) use thumbnails::{
    LAYER_THUMB_CHECKER_CELL, LAYER_THUMB_MAX_SIDE, NAV_THUMB_CHECKER_CELL, NAV_THUMB_MAX_SIDE,
    PROJECT_PREVIEW_MAX_SIDE, render_fallback_thumbnail_from_raw, sample_rgba_raw_nearest,
    thumbnail_dimensions_nearest,
};
#[cfg(test)]
use thumbnails::{
    finalize_sampled_rgba_thumbnail, render_argb_thumbnail_rgba, render_rgba_thumbnail_rgba,
    sample_rgba_thumbnail_strided,
};
#[cfg(not(target_family = "wasm"))]
pub(crate) use tile_undo::BrushCopy;
pub use tile_undo::StrokeTileRecorder;
use tile_undo::{BrushPreview, SharedBrush, restore_brush_tile};

/// Clip a half-open integer rectangle to the canvas `[0, w) × [0, h)`.
/// Returns `None` when the rectangle has no overlap with the canvas.
fn clip_canvas_rect(
    w: u32,
    h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
) -> Option<(i32, i32, i32, i32)> {
    let max_x = i32::try_from(w).unwrap_or(i32::MAX);
    let max_y = i32::try_from(h).unwrap_or(i32::MAX);
    let cx0 = x0.clamp(0, max_x);
    let cy0 = y0.clamp(0, max_y);
    let cx1 = x1.clamp(0, max_x);
    let cy1 = y1.clamp(0, max_y);
    if cx0 < cx1 && cy0 < cy1 {
        Some((cx0, cy0, cx1, cy1))
    } else {
        None
    }
}

/// Convert inclusive floating-point bounds `[min_x, max_x] × [min_y, max_y]` to a
/// half-open integer rectangle clipped to `[0, w) × [0, h)`.
/// Returns `None` when the canvas is empty, any bound is non-finite, or the bounds
/// do not intersect the canvas.
fn clip_canvas_f32_bounds(
    w: u32,
    h: u32,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Option<(i32, i32, i32, i32)> {
    if w == 0
        || h == 0
        || !min_x.is_finite()
        || !min_y.is_finite()
        || !max_x.is_finite()
        || !max_y.is_finite()
    {
        return None;
    }
    let rx0 = min_x.floor() as i32;
    let ry0 = min_y.floor() as i32;
    let rx1 = (max_x.ceil() as i32).saturating_add(1);
    let ry1 = (max_y.ceil() as i32).saturating_add(1);
    clip_canvas_rect(w, h, rx0, ry0, rx1, ry1)
}

/// Non-destructive off-canvas pixel buffer preserved when `layer_adjust_crop_outside` is false.
#[derive(Clone)]
pub struct LayerOverflowBuffer {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<Vec<u32>>,
}

/// A single live bitmap (or editable text) layer in ARGB (`0xAARRGGBB`) format.
#[derive(Clone)]
pub struct LiveLayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f64,
    pub locked: bool,
    pub alpha_lock: bool,
    pub clipping_mask: bool,
    pub blend_mode: BlendMode,
    /// True when this node is a layer group (folder) rather than a pixel layer.
    pub is_group: bool,
    /// Optional parent group layer ID (`None` means root level).
    pub parent_id: Option<String>,
    /// UI expand/collapse state for layer groups (always `true` for leaf layers).
    pub expanded: bool,
    /// Copy-on-write ARGB8888. Sparse layers expose the same logical pixel count.
    pub pixels: LayerPixels,
    /// Optional non-destructive pixel buffer retained across `LayerAdjust` moves when crop-outside is off.
    pub overflow: Option<LayerOverflowBuffer>,
    /// Optional editable manga text payload.
    pub text: Option<RinTextData>,
    /// Cached logical layout box `(width, height)` recorded when text was rasterized.
    pub text_box_size: Option<(f32, f32)>,
    /// Optional universal 3D layer runtime state (GLB asset, G-Buffer, UV paint sublayers).
    pub scene_3d: Option<Box<Scene3dLayerState>>,
    /// Optional vector line polylines (e.g. from 3D G-Buffer LT conversion), in canvas pixel coordinates.
    pub vector_strokes: Option<Arc<Vec<Vec<[f32; 2]>>>>,
    pub transform_source: Option<Arc<TransformSource>>,
    pub thumbnail_url: MediaSource,
    pub thumb_dirty: bool,
    /// Conservative half-open bounding box `(x0, y0, x1, y1)` of non-transparent pixels (`alpha > 0`).
    /// `None` means completely transparent when `!content_bbox_dirty`.
    pub content_bbox: Option<(u32, u32, u32, u32)>,
    /// True when pixel edits invalidated `content_bbox` and require a lazy recomputation on demand.
    pub content_bbox_dirty: bool,
    /// Monotonic generation bumped on every pixel edit so background thumbnail workers can
    /// verify staleness without retaining an `Arc<Vec<u32>>` clone.
    pub pixel_gen: u64,
}

impl LiveLayer {
    pub fn blank(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            id: generate_layer_id(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            alpha_lock: false,
            clipping_mask: false,
            blend_mode: BlendMode::Normal,
            is_group: false,
            parent_id: None,
            expanded: true,
            pixels: Arc::new(vec![0u32; (width as usize) * (height as usize)]).into(),
            overflow: None,
            text: None,
            text_box_size: None,
            scene_3d: None,
            vector_strokes: None,
            transform_source: None,
            thumbnail_url: mem_images::blank_placeholder(),
            thumb_dirty: true,
            content_bbox: None,
            content_bbox_dirty: false,
            pixel_gen: alloc_pixel_gen(),
        }
    }

    pub fn new_group(name: impl Into<String>) -> Self {
        Self {
            id: generate_layer_id(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            alpha_lock: false,
            clipping_mask: false,
            blend_mode: BlendMode::PassThrough,
            is_group: true,
            parent_id: None,
            expanded: true,
            pixels: Arc::new(Vec::new()).into(),
            overflow: None,
            text: None,
            text_box_size: None,
            scene_3d: None,
            vector_strokes: None,
            transform_source: None,
            thumbnail_url: mem_images::blank_placeholder(),
            thumb_dirty: false,
            content_bbox: None,
            content_bbox_dirty: false,
            pixel_gen: alloc_pixel_gen(),
        }
    }

    /// Snapshot lightweight non-pixel layer metadata for delta-based Undo/Redo.
    pub fn meta_snapshot(&self) -> LayerMetaSnapshot {
        LayerMetaSnapshot {
            name: self.name.clone(),
            visible: self.visible,
            opacity: self.opacity,
            locked: self.locked,
            alpha_lock: self.alpha_lock,
            clipping_mask: self.clipping_mask,
            blend_mode: self.blend_mode.clone(),
        }
    }

    pub fn filled(name: impl Into<String>, width: u32, height: u32, fill_argb: u32) -> Self {
        let mut layer = Self::blank(name, width, height);
        layer.pixels_mut_raw().fill(fill_argb);
        layer.content_bbox = if (fill_argb >> 24) != 0 && width > 0 && height > 0 {
            Some((0, 0, width, height))
        } else {
            None
        };
        layer.content_bbox_dirty = false;
        layer
    }

    #[inline]
    pub fn pixels_mut(&mut self) -> &mut Vec<u32> {
        Arc::make_mut(self.pixels_arc_mut())
    }

    fn pixels_arc_mut(&mut self) -> &mut Arc<Vec<u32>> {
        self.content_bbox_dirty = true;
        self.transform_source = None;
        self.pixel_gen = alloc_pixel_gen();
        &mut self.pixels
    }

    /// Mutable access to pixels without invalidating `content_bbox`.
    /// Caller MUST call `expand_content_bbox(...)` for additive edits (or leave unchanged for erase).
    #[inline]
    pub(crate) fn pixels_mut_raw(&mut self) -> &mut Vec<u32> {
        self.transform_source = None;
        self.pixel_gen = alloc_pixel_gen();
        Arc::make_mut(&mut self.pixels)
    }

    #[inline]
    pub fn take_pixels_owned(&mut self) -> Vec<u32> {
        self.content_bbox_dirty = true;
        self.transform_source = None;
        self.pixel_gen = alloc_pixel_gen();
        std::mem::take(Arc::make_mut(&mut self.pixels))
    }

    #[inline]
    pub fn set_pixels_owned(&mut self, pixels: Vec<u32>) {
        self.content_bbox_dirty = true;
        self.transform_source = None;
        self.pixel_gen = alloc_pixel_gen();
        self.pixels = Arc::new(pixels).into();
    }

    #[inline]
    pub fn set_pixels_arc(&mut self, pixels: Arc<Vec<u32>>) {
        self.content_bbox_dirty = true;
        self.transform_source = None;
        self.pixel_gen = alloc_pixel_gen();
        self.pixels = pixels.into();
    }

    /// O(1) conservative expansion of `content_bbox` after a localized additive draw.
    #[inline]
    pub fn expand_content_bbox(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        width: u32,
        height: u32,
    ) {
        if self.content_bbox_dirty || width == 0 || height == 0 {
            return;
        }
        let w = width as i32;
        let h = height as i32;
        let cx0 = x0.clamp(0, w) as u32;
        let cy0 = y0.clamp(0, h) as u32;
        let cx1 = x1.clamp(0, w) as u32;
        let cy1 = y1.clamp(0, h) as u32;
        if cx0 >= cx1 || cy0 >= cy1 {
            return;
        }
        self.content_bbox = match self.content_bbox {
            Some((ax0, ay0, ax1, ay1)) => {
                Some((ax0.min(cx0), ay0.min(cy0), ax1.max(cx1), ay1.max(cy1)))
            }
            None => Some((cx0, cy0, cx1, cy1)),
        };
    }

    /// Return the tight (or conservatively expanded) non-transparent pixel bounding box
    /// `(x0, y0, x1, y1)`, lazily scanning `pixels` only when `content_bbox_dirty` is set.
    pub fn ensure_content_bbox(&mut self, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
        if !self.content_bbox_dirty {
            return self.content_bbox;
        }
        let w = width as usize;
        let h = height as usize;
        if w == 0 || h == 0 || self.pixels.len() < w * h {
            self.content_bbox = None;
            self.content_bbox_dirty = false;
            return None;
        }
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut found = false;
        let slice = &self.pixels[..w * h];
        for (y, row) in slice.chunks_exact(w).enumerate() {
            if let Some(first_x) = row.iter().position(|&px| (px >> 24) != 0) {
                let last_x = row
                    .iter()
                    .rposition(|&px| (px >> 24) != 0)
                    .unwrap_or(first_x);
                if !found {
                    min_y = y;
                    found = true;
                }
                max_y = y;
                if first_x < min_x {
                    min_x = first_x;
                }
                if last_x > max_x {
                    max_x = last_x;
                }
            }
        }
        self.content_bbox = if found {
            Some((
                min_x as u32,
                min_y as u32,
                (max_x + 1) as u32,
                (max_y + 1) as u32,
            ))
        } else {
            None
        };
        self.content_bbox_dirty = false;
        self.content_bbox
    }
}

/// Floating reference image card with raw RGBA pixels (for eyedropper sampling).
#[derive(Clone)]
pub struct LiveReferenceCard {
    pub id: String,
    pub title: String,
    pub img_width: u32,
    pub img_height: u32,
    pub revision: u64,
    pub rgba: Vec<u8>,
    pub image_url: MediaSource,
    /// Optional live source document id for canvas-linked reference cards (`add_reference_from_canvas`).
    /// `None` for static imported images or snapshots frozen after their source document closed.
    pub source_doc_id: Option<String>,
    pub pos_x: f64,
    pub pos_y: f64,
    pub width: f64,
    pub height: f64,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
}

/// The pressure source belongs to one contact. Keep the last raw reading
/// when a tablet temporarily loses proximity during a stroke.
pub(crate) enum PressureSource {
    Constant,
    Stylus(f64),
    Virtual(VirtualPressure),
}

impl PressureSource {
    pub(crate) fn enabled(&self) -> bool {
        !matches!(self, Self::Constant)
    }
}

/// Snapshot saved on `Eyedropper` pointer-down so `POINTER_CANCEL` can cleanly
/// restore color, eraser mode, recent colors, and active text draft state.
#[derive(Clone, Debug)]
pub struct EyedropperCancelSnapshot {
    pub primary_color: u32,
    pub primary_hue_deg: f64,
    pub eraser_mode: bool,
    pub recent_colors_argb: Vec<u32>,
    pub status_notice: String,
    pub text_draft_snapshot: Option<crate::text_editor::TextDraftSnapshot>,
    pub text_undo_len: usize,
}

/// Deferred single-finger (`DEVICE_TOUCH`) action captured at `POINTER_DOWN` and
/// committed only on non-cancelled `POINTER_UP`, ensuring `POINTER_CANCEL`
/// (e.g. a second finger landing for pinch/pan/rotate) has zero side effects.
#[derive(Clone, Debug)]
pub enum PendingTouchAction {
    Bucket {
        down_pos: Point2,
        max_move_dist: f64,
    },
    MagicWand {
        down_pos: Point2,
        max_move_dist: f64,
        additive: bool,
    },
    PolygonTap {
        modifiers: u32,
        prev_preview: Option<SelectionPreviewOverlay>,
    },
    PerspectivePenTap {
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        prev_preview: Option<PerspectivePenPreview>,
    },
    CurvePenFirstTap {
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
    },
    CurvePenFinishChain,
    TextInteriorTap {
        down_pos: Point2,
        shift: bool,
        moved: bool,
    },
    TextLayerTap {
        down_pos: Point2,
        hit_id: String,
        is_locked: bool,
        moved: bool,
    },
    TextBlankTap {
        down_pos: Point2,
        moved: bool,
    },
    TextLayerGuard {
        down_pos: Point2,
    },
    BrushShiftLine {
        layer_id: String,
        anchor: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        is_3d_layer: bool,
    },
}

/// Complete live document inside a workspace tab.
pub struct LiveDocument {
    pub id: String,
    pub title: String,
    pub path: Option<String>,
    pub width: u32,
    pub height: u32,
    pub background_color: u32,
    pub created_at_micros: i64,
    pub updated_at_micros: i64,
    pub dirty: bool,
    pub layers: Vec<LiveLayer>,
    pub selected_layer_id: String,
    pub selected_layer_ids: Vec<String>,
    pub layer_selection_anchor_id: Option<String>,
    /// Per-pixel coverage, 0 outside and 255 fully selected. None means no clipping.
    pub selection_mask: Option<Arc<Vec<u8>>>,
    selection_cache: Mutex<SelectionCache>,
    pub selection_preview: Option<SelectionPreviewOverlay>,
    pub polygon_selection_points: Vec<Point2>,
    pub polygon_selection_additive: bool,
    pub polygon_last_tap_ms: Option<f64>,
    pub polygon_last_tap_pos: Option<Point2>,
    pub shape_preview: Option<ShapePreviewOverlay>,
    pub perspective_pen_preview: Option<PerspectivePenPreview>,
    pub curve_pen_state: CurvePenInteractiveState,
    pub vector_pen: VectorPenState,
    pub last_brush_anchor: Option<Point2>,
    pub undo_stack: VecDeque<HistoryEntry>,
    pub redo_stack: Vec<HistoryEntry>,
    pub tile_undo_recorder: Option<StrokeTileRecorder>,
    brush_preview: Option<BrushPreview>,
    liquify: Option<Box<liquify::Field>>,
    selection_brush: Option<SelectionBrush>,
    pub(crate) cross_fill_cache: misa_rin_engine::api::bucket_fill::CrossFillCache,
    shared_brush: Option<SharedBrush>,
    #[cfg(not(target_family = "wasm"))]
    pending_copy: std::sync::Weak<BrushCopy>,
    /// Unique revision id of the document's current history node.
    pub history_revision: u64,
    /// History revision corresponding to the last saved/opened clean state.
    pub saved_history_revision: Option<u64>,
    /// Strictly monotonic counter for allocating unique history node revisions across branches.
    next_history_revision: u64,
    pub view_zoom: f64,
    pub view_pan_x: f64,
    pub view_pan_y: f64,
    pub view_rotation_deg: f64,
    pub view_auto_fitted: bool,
    pub view_user_adjusted: bool,
    pub pixel_grid_visible: bool,
    pub black_white_preview: bool,
    pub mirror_preview: bool,
    pub tile_preview: bool,
    pub navigator_thumbnail_url: MediaSource,
    pub perspective: PerspectiveGuide,
    pub curve_pen: CurvePenPath,
    pub filter_backup: Option<LiveFilterBackup>,
    softened_layers: Vec<SoftenedLayer>,
    pub(crate) color_range: Option<color_range::ColorRangeRuntime>,
    pub free_transform: Option<LiveTransformBackup>,
    pub layer_adjust_preview: Option<LayerAdjustPreview>,
    pub active_text_preview: Option<ActiveTextPreview>,
    pub active_stroke: Option<ActiveStrokeSession>,
    pub composite_cache_rgba: Vec<u8>,
    /// Persistent premultiplied BGRA8 cache updated in the same pass as `composite_cache_rgba`
    /// so `write_dirty_bgra_premul_into` becomes a direct memcpy when no proof filter is active.
    pub composite_cache_bgra_premul: Vec<u8>,
    tier_cache: ThreeTierCompositeCache,
    updates: Updates,
    pub composite_dirty: bool,
    /// Half-open dirty rectangle `(x0, y0, x1, y1)` for incremental partial compositing.
    pub dirty_rect: Option<(u32, u32, u32, u32)>,
    /// Permanent changes since the last recording sample. A presenter may
    /// consume the composite dirty rectangle many times between two samples.
    pub(crate) recording_dirty_rect: Option<(u32, u32, u32, u32)>,
    /// Accumulated half-open dirty rectangle `(x0, y0, x1, y1)` pending GPU present upload.
    pub present_dirty_rect: Option<(u32, u32, u32, u32)>,
    /// True when the GPU presenter needs a full-canvas upload (first frame, resize, proof toggle, tab switch).
    pub present_full_dirty: bool,
    /// Monotonic counter incremented ONLY when composited pixel appearance changes (not pan/zoom/rotate/hover).
    pub pixel_revision: u64,
    /// Monotonic counter incremented whenever composited pixel/layer content actually changes
    /// (excludes presenter-only redraws such as tab switches or view-proof toggles).
    pub(crate) thumb_content_revision: u64,
    /// Last `thumb_content_revision` reflected into `navigator_thumbnail_url`.
    pub(crate) thumb_synced_revision: u64,
    /// Last stale thumbnail signature scheduled into `ThumbDebouncer`.
    pub(crate) thumb_scheduled_signature: u64,
    /// Monotonic counter incremented when document-owned canvas overlay data changes
    /// (selection, free transform, perspective guide, curve pen, shape/text previews).
    pub overlay_revision: u64,
    pub revision: u64,
}

impl LiveDocument {
    pub fn new(title: impl Into<String>, width: u32, height: u32, background_color: u32) -> Self {
        let locale = bern::platform::ui_language();
        Self::new_localized(title, width, height, background_color, &locale)
    }

    pub fn new_localized(
        title: impl Into<String>,
        width: u32,
        height: u32,
        background_color: u32,
        locale_tag: &str,
    ) -> Self {
        let mut doc = Self::blank_document(title, width, height, background_color, locale_tag);
        doc.normalize_layer_hierarchy();
        doc.refresh_thumbnails();
        doc
    }

    // A preview must not publish thumbnails, join a project or signal input.
    #[cfg(target_family = "wasm")]
    pub(crate) fn prepare_brush_preview() {
        let mut doc = Self::blank_document("", 32, 32, 0xffff_ffff, "en");
        let layer = doc.selected_layer_id.clone();
        let mut rgba = [0; 32 * 32 * 4];
        doc.write_dirty_rgba_into(Some(&mut rgba), false);
        if doc.begin_tile_undo(&layer, 1) && doc.begin_brush_preview(&layer, false) {
            let params = BrushDrawParams::from_preset(&BrushPreset::default());
            let dab = BrushDab::simple_circle(16.0, 16.0, 6.0);
            doc.draw_brush_dabs(&layer, &[dab], 0xff00_0000, params, false, None);
            doc.write_dirty_rgba_into(Some(&mut rgba), false);
            doc.end_brush_preview();
        }
    }

    fn blank_document(
        title: impl Into<String>,
        width: u32,
        height: u32,
        background_color: u32,
        locale_tag: &str,
    ) -> Self {
        let width = width.clamp(1, 16000);
        let height = height.clamp(1, 16000);
        // Promote 24-bit non-zero RGB colors (missing alpha byte) to opaque ARGB while
        // preserving explicit 0x0000_0000 (transparent canvas).
        let background_color =
            if (background_color >> 24) == 0 && (background_color & 0x00FF_FFFF) != 0 {
                0xFF00_0000 | background_color
            } else {
                background_color
            };
        let now = now_micros();
        let bg = LiveLayer::filled(
            crate::i18n::default_background_layer_name(locale_tag),
            width,
            height,
            background_color,
        );
        let top = LiveLayer::blank(
            crate::i18n::default_layer_name(locale_tag, 2),
            width,
            height,
        );
        let selected_layer_id = top.id.clone();

        Self {
            id: generate_project_id(),
            title: title.into(),
            path: None,
            width,
            height,
            background_color,
            created_at_micros: now,
            updated_at_micros: now,
            dirty: false,
            layers: vec![bg, top],
            selected_layer_ids: vec![selected_layer_id.clone()],
            layer_selection_anchor_id: Some(selected_layer_id.clone()),
            selected_layer_id,
            selection_mask: None,
            selection_cache: Mutex::new(SelectionCache::default()),
            selection_preview: None,
            polygon_selection_points: Vec::new(),
            polygon_selection_additive: false,
            polygon_last_tap_ms: None,
            polygon_last_tap_pos: None,
            shape_preview: None,
            perspective_pen_preview: None,
            curve_pen_state: CurvePenInteractiveState::default(),
            vector_pen: VectorPenState::default(),
            last_brush_anchor: None,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            tile_undo_recorder: None,
            brush_preview: None,
            liquify: None,
            selection_brush: None,
            cross_fill_cache: Default::default(),
            shared_brush: None,
            #[cfg(not(target_family = "wasm"))]
            pending_copy: std::sync::Weak::new(),
            history_revision: 0,
            saved_history_revision: Some(0),
            next_history_revision: 1,
            view_zoom: 1.0,
            view_pan_x: 0.0,
            view_pan_y: 0.0,
            view_rotation_deg: 0.0,
            view_auto_fitted: false,
            view_user_adjusted: false,
            pixel_grid_visible: false,
            black_white_preview: false,
            mirror_preview: false,
            tile_preview: false,
            navigator_thumbnail_url: mem_images::blank_placeholder(),
            perspective: PerspectiveGuide::defaults(width as f64, height as f64),
            curve_pen: CurvePenPath::new(CurveInterpolationMode::CatmullRom),
            filter_backup: None,
            softened_layers: Vec::new(),
            color_range: None,
            free_transform: None,
            layer_adjust_preview: None,
            active_text_preview: None,
            active_stroke: None,
            composite_cache_rgba: Vec::new(),
            composite_cache_bgra_premul: Vec::new(),
            tier_cache: ThreeTierCompositeCache::default(),
            updates: Updates::default(),
            composite_dirty: true,
            dirty_rect: Some((0, 0, width, height)),
            recording_dirty_rect: Some((0, 0, width, height)),
            present_dirty_rect: Some((0, 0, width, height)),
            present_full_dirty: true,
            pixel_revision: 1,
            thumb_content_revision: 1,
            thumb_synced_revision: 0,
            thumb_scheduled_signature: 0,
            overlay_revision: 1,
            revision: 1,
        }
    }

    /// Mark the entire canvas dirty for full recomposition and full GPU present upload.
    pub fn mark_full_dirty(&mut self) {
        self.updates = Updates::default();
        self.composite_dirty = true;
        self.dirty_rect = Some((0, 0, self.width, self.height));
        self.recording_dirty_rect = self.dirty_rect;
        self.present_dirty_rect = Some((0, 0, self.width, self.height));
        self.present_full_dirty = true;
        self.pixel_revision = self.pixel_revision.saturating_add(1);
        self.thumb_content_revision = self.thumb_content_revision.saturating_add(1);
        crate::native_bridge::bump_pixel_revision();
    }

    /// Returns `true` when either the composited navigator thumbnail or any non-group layer
    /// thumbnail is stale relative to the document's latest pixel/layer content.
    #[inline]
    pub fn has_pending_thumbnail_update(&self) -> bool {
        self.thumb_content_revision != self.thumb_synced_revision
            || self.layers.iter().any(|l| !l.is_group && l.thumb_dirty)
    }

    /// Lightweight fingerprint of the current stale thumbnail state so repeated hover/idle
    /// checks do not reset the debounce timer while still coalescing new pixel edits.
    #[inline]
    pub(crate) fn thumb_dirty_signature(&self) -> u64 {
        let mut sig = self
            .thumb_content_revision
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for layer in &self.layers {
            if !layer.is_group && layer.thumb_dirty {
                sig = sig.rotate_left(7) ^ layer.pixel_gen.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            }
        }
        sig
    }

    /// Invalidate the three-tier (`Below / Active / Above`) composite cache.
    #[inline]
    pub fn invalidate_tier_cache(&mut self) {
        self.tier_cache.valid = false;
    }

    /// Invalidate cached selection bounds and marching-ants polygons.
    #[inline]
    pub fn invalidate_selection_cache(&self) {
        let mut cache = self
            .selection_cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        cache.state_dirty = true;
        cache.polygons_dirty = true;
    }

    /// Replace `selection_mask` with an owned `Vec<u8>` (or `None`) and invalidate selection caches.
    pub fn set_selection_mask_owned(&mut self, mask: Option<Vec<u8>>) {
        self.selection_mask = mask.map(Arc::new);
        self.invalidate_selection_cache();
        self.overlay_revision = self.overlay_revision.saturating_add(1);
    }

    /// Replace `selection_mask` with a shared `Arc<Vec<u8>>` and invalidate selection caches.
    pub fn set_selection_mask_arc(&mut self, mask: Option<Arc<Vec<u8>>>) {
        self.selection_mask = mask;
        self.invalidate_selection_cache();
        self.overlay_revision = self.overlay_revision.saturating_add(1);
    }

    /// Force the GPU presenter to pull a full-canvas frame (e.g. view proof toggle or tab switch)
    /// without discarding the underlying layer composite cache.
    pub fn mark_present_full_dirty(&mut self) {
        self.updates.present.clear();
        self.present_dirty_rect = Some((0, 0, self.width, self.height));
        self.present_full_dirty = true;
        self.pixel_revision = self.pixel_revision.saturating_add(1);
        crate::native_bridge::bump_pixel_revision();
    }

    /// Clip `[x0, x1) × [y0, y1)` to canvas bounds and union into `dirty_rect` and
    /// `present_dirty_rect` without marking the entire canvas dirty.
    pub fn mark_dirty_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let w = self.width as i32;
        let h = self.height as i32;
        let cx0 = x0.clamp(0, w) as u32;
        let cy0 = y0.clamp(0, h) as u32;
        let cx1 = x1.clamp(0, w) as u32;
        let cy1 = y1.clamp(0, h) as u32;
        if cx0 >= cx1 || cy0 >= cy1 {
            return;
        }
        let union = |cur: Option<(u32, u32, u32, u32)>| match cur {
            Some((ax0, ay0, ax1, ay1)) => {
                Some((ax0.min(cx0), ay0.min(cy0), ax1.max(cx1), ay1.max(cy1)))
            }
            None => Some((cx0, cy0, cx1, cy1)),
        };
        let rect = (cx0, cy0, cx1, cy1);
        if !self.composite_dirty {
            self.updates.draw.add(rect);
        }
        if !self.present_full_dirty {
            self.updates.present.add(rect);
        }
        self.dirty_rect = union(self.dirty_rect);
        self.present_dirty_rect = union(self.present_dirty_rect);
        if let Some(preview) = self.brush_preview.as_mut() {
            preview.regions.add(rect);
            preview.bounds = Some(match preview.bounds {
                Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
                None => (x0, y0, x1, y1),
            });
            return;
        }
        self.recording_dirty_rect = union(self.recording_dirty_rect);
        self.pixel_revision = self.pixel_revision.saturating_add(1);
        self.thumb_content_revision = self.thumb_content_revision.saturating_add(1);
        crate::native_bridge::bump_pixel_revision();
    }

    /// Record a localized pixel change on the active layer in `[x0, x1) × [y0, y1)`
    /// while preserving the three-tier composite cache.
    pub fn mark_changed_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, mark_dirty: bool) {
        self.mark_dirty_rect(x0, y0, x1, y1);
        if self.brush_preview.is_some() {
            return;
        }
        self.revision = self.revision.saturating_add(1);
        self.updated_at_micros = now_micros();
        if mark_dirty {
            self.dirty = true;
        }
    }

    /// Record a localized pixel change on `layer_id`: preserves the three-tier cache when
    /// editing the selected layer and invalidates it otherwise.
    pub fn mark_layer_changed_rect(
        &mut self,
        layer_id: &str,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        mark_dirty: bool,
    ) {
        if self.selected_layer_id != layer_id {
            self.invalidate_tier_cache();
        }
        self.mark_changed_rect(x0, y0, x1, y1, mark_dirty);
    }

    /// Record a full-canvas change restricted to the currently selected layer (e.g. opacity
    /// adjustment or filter preview) while keeping the `Below / Above` tier cache intact.
    pub fn mark_active_layer_changed(&mut self, mark_dirty: bool) {
        self.mark_full_dirty();
        self.revision = self.revision.saturating_add(1);
        self.updated_at_micros = now_micros();
        if mark_dirty {
            self.dirty = true;
        }
    }

    /// Whether a visible layer with `clipping_mask == true` immediately follows `idx`
    /// (directly among its siblings, or after enclosing visible `PassThrough` ancestors),
    /// so changing `idx`'s `clip_mask` output can affect pixels outside `idx`'s own bounds.
    fn has_visible_clipped_sibling_above(&self, idx: usize) -> bool {
        let mut cur_idx = idx;
        let mut guard = 0usize;
        while guard < 64 {
            guard += 1;
            let parent_id = self.layers[cur_idx].parent_id.as_deref();
            for sibling in &self.layers[cur_idx + 1..] {
                if sibling.parent_id.as_deref() != parent_id || !sibling.visible {
                    continue;
                }
                if sibling.clipping_mask {
                    return true;
                }
                break;
            }
            let Some(pid) = parent_id else {
                break;
            };
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            if !self.layers[pidx].visible
                || !self.layers[pidx].is_group
                || self.layers[pidx].blend_mode != BlendMode::PassThrough
            {
                break;
            }
            cur_idx = pidx;
        }
        false
    }

    /// Record an opacity change on `layer_id` using its non-transparent `content_bbox`
    /// (or the union of visible descendant `content_bbox`es for a layer group) so
    /// non-fullscreen layers and groups only re-composite their tight content rectangle
    /// instead of marking the entire canvas dirty.
    pub fn mark_layer_opacity_changed(&mut self, layer_id: &str, mark_dirty: bool) {
        let Some(idx) = self.layer_index(layer_id) else {
            return;
        };
        let is_selected = self.selected_layer_id == layer_id;
        let is_group = self.layers[idx].is_group;
        let affected_indices = self.subtree_indices(idx);

        let has_preview_on_layer =
            affected_indices.iter().any(|&i| {
                let cid = self.layers[i].id.as_str();
                self.layer_adjust_preview.as_ref().is_some_and(|adj| {
                    adj.layer_id == cid || adj.layer_ids.iter().any(|id| id == cid)
                }) || self.active_text_preview.as_ref().is_some_and(|tp| {
                    tp.editing_layer_id.as_deref() == Some(cid)
                        || (tp.editing_layer_id.is_none()
                            && is_group
                            && i != idx
                            && self.selected_layer_id == cid)
                }) || self.layers[i]
                    .scene_3d
                    .as_ref()
                    .is_some_and(|s| s.active_proxy.is_some())
                    || self
                        .shared_brush
                        .as_ref()
                        .is_some_and(|sb| sb.layer_id == cid)
            }) || (is_group
                && self.layers[idx].blend_mode == BlendMode::PassThrough
                && self.has_visible_clipped_sibling_above(idx));

        if has_preview_on_layer {
            if is_selected {
                self.mark_active_layer_changed(mark_dirty);
            } else {
                self.mark_changed(mark_dirty);
            }
            return;
        }

        let w = self.width;
        let h = self.height;
        let bbox = if is_group {
            if self.is_effective_visible(idx) {
                let mut union_bbox: Option<(u32, u32, u32, u32)> = None;
                for c_idx in affected_indices {
                    if c_idx == idx
                        || self.layers[c_idx].is_group
                        || !self.is_effective_visible(c_idx)
                    {
                        continue;
                    }
                    if let Some((cx0, cy0, cx1, cy1)) = self.layers[c_idx].ensure_content_bbox(w, h)
                    {
                        union_bbox = match union_bbox {
                            Some((ax0, ay0, ax1, ay1)) => {
                                Some((ax0.min(cx0), ay0.min(cy0), ax1.max(cx1), ay1.max(cy1)))
                            }
                            None => Some((cx0, cy0, cx1, cy1)),
                        };
                    }
                }
                union_bbox
            } else {
                None
            }
        } else {
            self.layers[idx].ensure_content_bbox(w, h)
        };
        if !is_selected {
            self.invalidate_tier_cache();
        }
        if let Some((x0, y0, x1, y1)) = bbox {
            self.mark_changed_rect(x0 as i32, y0 as i32, x1 as i32, y1 as i32, mark_dirty);
        } else {
            self.revision = self.revision.saturating_add(1);
            self.updated_at_micros = now_micros();
            if mark_dirty {
                self.dirty = true;
            }
        }
    }

    /// O(1) check whether any document-owned dynamic canvas overlay is currently active
    /// (selection mask/preview, visible perspective guide, perspective pen preview,
    /// free transform, curve pen, or shape preview).
    #[inline]
    pub fn has_active_document_overlay(&self) -> bool {
        self.selection_mask.is_some()
            || self.selection_preview.is_some()
            || !self.polygon_selection_points.is_empty()
            || (self.perspective.visible && self.perspective.mode != CreativePerspectiveMode::Off)
            || self.perspective_pen_preview.is_some()
            || self.free_transform.is_some()
            || !self.curve_pen.points().is_empty()
            || self.curve_pen_state.anchor.is_some()
            || self.curve_pen_state.placing_segment
            || !self.vector_pen.is_empty()
            || self.shape_preview.is_some()
    }

    /// Record an overlay-only change (selection mask, perspective guide, curve pen)
    /// without invalidating the composited pixel cache.
    pub fn mark_overlay_changed(&mut self) {
        self.overlay_revision = self.overlay_revision.saturating_add(1);
        self.revision = self.revision.saturating_add(1);
        self.updated_at_micros = now_micros();
    }

    pub fn mark_changed(&mut self, mark_dirty: bool) {
        self.invalidate_tier_cache();
        self.mark_full_dirty();
        self.revision = self.revision.saturating_add(1);
        self.updated_at_micros = now_micros();
        if mark_dirty {
            self.dirty = true;
        }
    }

    pub fn selected_layer_index(&self) -> Option<usize> {
        self.layers
            .iter()
            .position(|l| l.id == self.selected_layer_id)
    }

    pub fn layer_index(&self, layer_id: &str) -> Option<usize> {
        self.layers.iter().position(|l| l.id == layer_id)
    }

    pub fn selected_layer(&self) -> Option<&LiveLayer> {
        self.selected_layer_index().and_then(|i| self.layers.get(i))
    }

    pub fn selected_layer_mut(&mut self) -> Option<&mut LiveLayer> {
        let idx = self.selected_layer_index()?;
        self.layers.get_mut(idx)
    }
}

fn apply_flow_to_argb(argb: u32, flow: f64) -> u32 {
    let a = ((argb >> 24) & 0xff) as f64;
    let na = (a * flow.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u32;
    (na << 24) | (argb & 0x00FF_FFFF)
}

#[allow(dead_code)]
#[inline]
fn blend_argb_over(dst: u32, src: u32) -> u32 {
    let sa = (src >> 24) & 0xff;
    if sa == 0 {
        return dst;
    }
    if sa == 255 {
        return src;
    }
    let da = (dst >> 24) & 0xff;
    if da == 0 {
        return src;
    }
    let sa_f = sa as f32 / 255.0;
    let da_f = da as f32 / 255.0;
    let inv_sa = 1.0 - sa_f;
    let out_a = sa_f + da_f * inv_sa;
    if out_a <= 1e-6 {
        return 0;
    }
    let blend_c = |sc: u32, dc: u32| -> u32 {
        let num = (sc as f32) * sa_f + (dc as f32) * da_f * inv_sa;
        (num / out_a).round().clamp(0.0, 255.0) as u32
    };
    let oa = (out_a * 255.0).round().clamp(0.0, 255.0) as u32;
    let or = blend_c((src >> 16) & 0xff, (dst >> 16) & 0xff);
    let og = blend_c((src >> 8) & 0xff, (dst >> 8) & 0xff);
    let ob = blend_c(src & 0xff, dst & 0xff);
    (oa << 24) | (or << 16) | (og << 8) | ob
}

fn union_u32_bbox(
    a: Option<(u32, u32, u32, u32)>,
    b: Option<(u32, u32, u32, u32)>,
) -> Option<(u32, u32, u32, u32)> {
    match (a, b) {
        (Some((ax0, ay0, ax1, ay1)), Some((bx0, by0, bx1, by1))) => {
            Some((ax0.min(bx0), ay0.min(by0), ax1.max(bx1), ay1.max(by1)))
        }
        (Some(r), None) | (None, Some(r)) => Some(r),
        (None, None) => None,
    }
}

fn union_i32_rect(
    a: Option<(i32, i32, i32, i32)>,
    b: Option<(i32, i32, i32, i32)>,
) -> Option<(i32, i32, i32, i32)> {
    match (a, b) {
        (Some((ax0, ay0, ax1, ay1)), Some((bx0, by0, bx1, by1))) => {
            Some((ax0.min(bx0), ay0.min(by0), ax1.max(bx1), ay1.max(by1)))
        }
        (Some(r), None) | (None, Some(r)) => Some(r),
        (None, None) => None,
    }
}

fn flip_rgba_horizontal_in_place(rgba: &mut [u8], w: usize, h: usize) {
    for y in 0..h {
        let row = y * w;
        for x in 0..w / 2 {
            let a = (row + x) * 4;
            let b = (row + (w - 1 - x)) * 4;
            for c in 0..4 {
                rgba.swap(a + c, b + c);
            }
        }
    }
}
