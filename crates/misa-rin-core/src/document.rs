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
        bucket_fill::{BucketPattern, flood_fill_patch_with_pattern, magic_wand_mask},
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
pub use transform::{LiveTransformBackup, TransformSource};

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
    /// Copy-on-write full-canvas ARGB8888 (`0xAARRGGBB`), length = `width * height` (empty for group layers).
    pub pixels: Arc<Vec<u32>>,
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
            pixels: Arc::new(vec![0u32; (width as usize) * (height as usize)]),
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
            pixels: Arc::new(Vec::new()),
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
        if let Some(existing) = Arc::get_mut(&mut self.pixels) {
            *existing = pixels;
        } else {
            self.pixels = Arc::new(pixels);
        }
    }

    #[inline]
    pub fn set_pixels_arc(&mut self, pixels: Arc<Vec<u32>>) {
        self.content_bbox_dirty = true;
        self.transform_source = None;
        self.pixel_gen = alloc_pixel_gen();
        self.pixels = pixels;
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

/// Lightweight `Copy` rasterization parameters extracted from `BrushPreset` so
/// high-frequency `POINTER_MOVE` paths never heap-clone preset strings.
#[derive(Clone, Copy, Debug)]
pub struct BrushDrawParams {
    pub shape: u32,
    pub spacing: f32,
    pub hardness: f32,
    pub flow: f64,
    pub scatter: f32,
    pub random_rotation: bool,
    pub smooth_rotation: bool,
    pub rotation_jitter: f32,
    pub antialias_level: u32,
    pub hollow_enabled: bool,
    pub hollow_ratio: f32,
    pub hollow_erase_occluded_parts: bool,
    pub snap_to_pixel: bool,
    pub screentone_enabled: bool,
    pub screentone_spacing: f32,
    pub screentone_dot_size: f32,
    pub screentone_rotation: f32,
    pub screentone_softness: f32,
    pub screentone_shape: u32,
    pub ratio: f32,
    pub hfade: f32,
    pub vfade: f32,
    pub spikes: u32,
    pub density: f32,
    pub randomness: f32,
    pub use_auto_spacing: bool,
    pub auto_spacing_coeff: f32,
    pub isotropic_spacing: bool,
    pub paint_mode: StrokePaintMode,
    pub creamy_alpha_darken: bool,
    pub opacity: f32,
    pub blend_mode: u8,
    pub masked_brush_enabled: bool,
    pub masked_brush_shape: u32,
    pub masked_brush_size_scale: f32,
    pub masked_brush_hardness: f32,
    pub masked_brush_ratio: f32,
    pub masked_brush_rotation_rad: f32,
    pub masked_brush_rotation_jitter: f32,
    pub masked_brush_scatter: f32,
    pub masked_brush_blend_mode: u32,
    pub masked_brush_opacity: f32,
    pub pattern_enabled: bool,
    pub pattern_scale: f32,
    pub pattern_strength: f32,
    pub pattern_mode: u32,
    pub pattern_invert: bool,
    pub color_dynamics_enabled: bool,
    pub hue_jitter: f32,
    pub saturation_jitter: f32,
    pub value_jitter: f32,
    pub is_eraser: bool,
    pub smudge_enabled: bool,
    pub smudge_rate: f32,
    pub color_rate: f32,
    pub smudge_dulling: bool,
    pub smudge_overlay: bool,
}

/// Optional borrowed texture/mask assets attached to a brush rasterization call.
#[derive(Clone, Copy, Debug, Default)]
pub struct BrushRenderAssets<'a> {
    pub masked_custom_mask: Option<(u32, u32, &'a [u8])>,
    pub pattern_raster: Option<(u32, u32, &'a [u8])>,
    pub rgba_tip: Option<(u32, u32, &'a [u32])>,
    pub extra_masks: Option<&'a [(u32, u32, Vec<u8>)]>,
    pub frame_selection_mode: u32,
}

impl BrushDrawParams {
    #[inline]
    pub fn from_preset(preset: &BrushPreset) -> Self {
        Self::from_preset_with_aa(preset, preset.antialias_level.clamp(0, 9) as u32)
    }

    #[inline]
    pub fn from_preset_with_aa(preset: &BrushPreset, antialias_level: u32) -> Self {
        Self {
            shape: preset.shape as u32,
            spacing: preset.spacing.clamp(0.02, 2.5) as f32,
            hardness: preset.hardness.clamp(0.0, 1.0) as f32,
            flow: preset.flow,
            scatter: preset.scatter.clamp(0.0, 1.0) as f32,
            random_rotation: preset.random_rotation,
            smooth_rotation: preset.smooth_rotation,
            rotation_jitter: preset.rotation_jitter as f32,
            antialias_level: antialias_level.min(9),
            hollow_enabled: preset.hollow_enabled,
            hollow_ratio: preset.hollow_ratio.clamp(0.0, 1.0) as f32,
            hollow_erase_occluded_parts: preset.hollow_erase_occluded_parts,
            snap_to_pixel: preset.snap_to_pixel,
            screentone_enabled: preset.screentone_enabled,
            screentone_spacing: preset.screentone_spacing as f32,
            screentone_dot_size: preset.screentone_dot_size as f32,
            screentone_rotation: preset.screentone_rotation as f32,
            screentone_softness: preset.screentone_softness as f32,
            screentone_shape: preset.screentone_shape as u32,
            ratio: preset.ratio.clamp(0.01, 1.0) as f32,
            hfade: preset.hfade.clamp(0.0, 1.0) as f32,
            vfade: preset.vfade.clamp(0.0, 1.0) as f32,
            spikes: preset.spikes.clamp(2, 20),
            density: preset.density.clamp(0.0, 1.0) as f32,
            randomness: preset.randomness.clamp(0.0, 1.0) as f32,
            use_auto_spacing: preset.use_auto_spacing,
            auto_spacing_coeff: preset.auto_spacing_coeff.clamp(0.05, 5.0) as f32,
            isotropic_spacing: preset.isotropic_spacing,
            paint_mode: StrokePaintMode::from_u32(preset.paint_mode),
            creamy_alpha_darken: preset.creamy_alpha_darken,
            opacity: preset.opacity.clamp(0.0, 1.0) as f32,
            blend_mode: (preset.blend_mode as u8).min(26),
            masked_brush_enabled: preset.masked_brush_enabled,
            masked_brush_shape: preset.masked_brush_shape as u32,
            masked_brush_size_scale: preset.masked_brush_size_scale.clamp(0.05, 4.0) as f32,
            masked_brush_hardness: preset.masked_brush_hardness.clamp(0.0, 1.0) as f32,
            masked_brush_ratio: preset.masked_brush_ratio.clamp(0.01, 1.0) as f32,
            masked_brush_rotation_rad: preset
                .masked_brush_rotation
                .clamp(-180.0, 180.0)
                .to_radians() as f32,
            masked_brush_rotation_jitter: preset.masked_brush_rotation_jitter.clamp(0.0, 1.0)
                as f32,
            masked_brush_scatter: preset.masked_brush_scatter.clamp(0.0, 2.0) as f32,
            masked_brush_blend_mode: preset.masked_brush_blend_mode.min(3),
            masked_brush_opacity: preset.masked_brush_opacity.clamp(0.0, 1.0) as f32,
            pattern_enabled: preset.pattern_enabled,
            pattern_scale: preset.pattern_scale.clamp(0.1, 10.0) as f32,
            pattern_strength: preset.pattern_strength.clamp(0.0, 1.0) as f32,
            pattern_mode: preset.pattern_mode.min(2),
            pattern_invert: preset.pattern_invert,
            color_dynamics_enabled: preset.color_dynamics_enabled,
            hue_jitter: preset.hue_jitter.clamp(0.0, 1.0) as f32,
            saturation_jitter: preset.saturation_jitter.clamp(0.0, 1.0) as f32,
            value_jitter: preset.value_jitter.clamp(0.0, 1.0) as f32,
            is_eraser: preset.is_eraser,
            smudge_enabled: preset.smudge_enabled,
            smudge_rate: preset.smudge_rate.clamp(0.0, 1.0) as f32,
            color_rate: preset.color_rate.clamp(0.0, 1.0) as f32,
            smudge_dulling: preset.smudge_dulling,
            smudge_overlay: preset.smudge_overlay,
        }
    }

    #[inline]
    pub fn to_render_extras<'a>(
        &self,
        alpha_lock: bool,
        effective_erase: bool,
        assets: BrushRenderAssets<'a>,
        extra_masks_slices: Option<&'a [(u32, u32, &'a [u8])]>,
    ) -> BrushRenderExtras<'a> {
        let masked_brush = if self.masked_brush_enabled {
            Some(MaskedBrushTip {
                shape: self.masked_brush_shape,
                custom_mask: assets.masked_custom_mask,
                size_scale: self.masked_brush_size_scale,
                hardness: self.masked_brush_hardness,
                ratio: self.masked_brush_ratio,
                rotation_rad: self.masked_brush_rotation_rad,
                rotation_jitter: self.masked_brush_rotation_jitter,
                scatter: self.masked_brush_scatter,
                blend_mode: self.masked_brush_blend_mode,
                opacity: self.masked_brush_opacity,
            })
        } else {
            None
        };
        let pattern = if self.pattern_enabled {
            assets
                .pattern_raster
                .map(|(width, height, gray)| PatternTexture {
                    width,
                    height,
                    gray,
                    scale: self.pattern_scale,
                    strength: self.pattern_strength,
                    mode: self.pattern_mode,
                    invert: self.pattern_invert,
                    offset_x: 0.0,
                    offset_y: 0.0,
                })
        } else {
            None
        };
        BrushRenderExtras {
            blend_mode: if effective_erase { 0 } else { self.blend_mode },
            alpha_lock,
            masked_brush,
            pattern,
            rgba_tip: if effective_erase {
                None
            } else {
                assets.rgba_tip
            },
            extra_masks: extra_masks_slices,
            frame_selection_mode: assets.frame_selection_mode,
        }
    }

    #[inline]
    pub fn softness(&self) -> f32 {
        (1.0 - self.hardness).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn is_hollow_active(&self, erase: bool) -> bool {
        !(erase || self.is_eraser) && self.hollow_enabled && self.hollow_ratio > 0.0001
    }

    #[inline]
    pub fn use_wash_mode(&self) -> bool {
        !self.snap_to_pixel && self.paint_mode == StrokePaintMode::Wash
    }
}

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

// A snapshot may still hold the selected layer. Keep the first dabs in
// independent rows while a worker copies the backing store. Only this stroke
// owns the rows. The worker never locks the document or sees provisional ink.
#[cfg(not(target_family = "wasm"))]
pub(crate) struct BrushCopy {
    // A spare must not keep the original layer shared after a snapshot ends.
    source: std::sync::Weak<Vec<u32>>,
    scheduled: std::sync::atomic::AtomicBool,
    #[cfg(target_os = "windows")]
    finishing: std::sync::atomic::AtomicBool,
    ready: std::sync::OnceLock<Mutex<Vec<u32>>>,
}

#[cfg(not(target_family = "wasm"))]
impl BrushCopy {
    fn start(self: &Arc<Self>) {
        if !self.scheduled.swap(true, Ordering::Relaxed) {
            let worker = Arc::downgrade(self);
            rayon::spawn(move || {
                if let Some(worker) = worker.upgrade() {
                    worker.prepare();
                }
            });
        }
    }

    fn prepare(&self) {
        let Some(source) = self.source.upgrade() else {
            return; // The original layer was discarded before the task ran.
        };
        self.ready.get_or_init(|| {
            #[cfg(target_os = "windows")]
            let pixels = windows_brush_copy::copy(&source, &self.finishing);
            #[cfg(not(target_os = "windows"))]
            let pixels = source.to_vec();
            Mutex::new(pixels)
        });
    }
}

// A fast tap can end while a shared layer is still being copied. Do not
// change process priority or leave a Rayon worker with a different policy.
#[cfg(target_os = "windows")]
mod windows_brush_copy {
    use rayon::prelude::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    // processthreadsapi.h: ThreadPowerThrottling in THREAD_INFORMATION_CLASS
    // and the v1 layout of THREAD_POWER_THROTTLING_STATE.
    const POWER_THROTTLING: i32 = 3;
    const EXECUTION_SPEED: u32 = 1;
    #[repr(C)]
    struct Power {
        version: u32,
        control: u32,
        state: u32,
    }
    const SIZE: u32 = std::mem::size_of::<Power>() as u32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadInformation(thread: isize, class: i32, data: *mut Power, size: u32) -> i32;
        fn SetThreadInformation(thread: isize, class: i32, data: *const Power, size: u32) -> i32;
    }

    struct Restore(Power);
    impl Drop for Restore {
        fn drop(&mut self) {
            // SAFETY: the guard is local to the chunk, including during unwind.
            unsafe {
                SetThreadInformation(GetCurrentThread(), POWER_THROTTLING, &self.0, SIZE);
            }
        }
    }

    fn request_speed() -> Option<Restore> {
        let mut policy = Power {
            version: 1,
            control: 0,
            state: 0,
        };
        // SAFETY: the pseudo-handle is for the current worker and both
        // buffers have the declared size. Older systems may reject the call.
        unsafe {
            let thread = GetCurrentThread();
            if GetThreadInformation(thread, POWER_THROTTLING, &mut policy, SIZE) == 0
                || policy.control & EXECUTION_SPEED != 0
            {
                return None; // Respect an explicit policy in either direction.
            }
            let high = Power {
                control: policy.control | EXECUTION_SPEED,
                state: policy.state & !EXECUTION_SPEED,
                ..policy
            };
            (SetThreadInformation(thread, POWER_THROTTLING, &high, SIZE) != 0)
                .then(|| Restore(policy))
        }
    }

    pub(super) fn copy(src: &[u32], finishing: &AtomicBool) -> Vec<u32> {
        // Four chunks leave bandwidth for the ink and presentation threads.
        // For layers of 64 MiB and up, check once per STEP pixels whether a
        // tap has ended and commit is waiting for the remaining pixels.
        const LARGE: usize = 16_777_216;
        const STEP: usize = 524_288;
        const MIN_CHUNK: usize = 131_072;
        let chunk = src.len().div_ceil(4).max(MIN_CHUNK);
        let mut result = Vec::with_capacity(src.len());
        result.spare_capacity_mut()[..src.len()]
            .par_chunks_mut(chunk)
            .zip_eq(src.par_chunks(chunk))
            .for_each(|(dst, data)| {
                if src.len() < LARGE {
                    dst.write_copy_of_slice(data);
                    return;
                }
                let _restore = request_speed();
                let mut offset = 0;
                // This is just a scheduling hint. OnceLock publishes the data.
                while offset < data.len() && !finishing.load(Ordering::Relaxed) {
                    let end = (offset + STEP).min(data.len());
                    dst[offset..end].write_copy_of_slice(&data[offset..end]);
                    offset = end;
                }
                if offset < data.len() {
                    let part = (data.len() - offset).div_ceil(4).max(MIN_CHUNK);
                    dst[offset..]
                        .par_chunks_mut(part)
                        .zip_eq(data[offset..].par_chunks(part))
                        .for_each(|(out, pixels)| {
                            let _restore = request_speed();
                            out.write_copy_of_slice(pixels);
                        });
                }
            });
        // SAFETY: the paired chunks and disjoint prefix/suffix cover all
        // src.len() slots. A panicking task cannot reach set_len.
        unsafe { result.set_len(src.len()) };
        result
    }
}

struct SharedBrush {
    layer_id: String,
    source: Arc<Vec<u32>>,
    rows: Vec<Vec<u32>>,
    #[cfg(not(target_family = "wasm"))]
    copy: Arc<BrushCopy>,
    painted: bool,
}

impl SharedBrush {
    fn target<'a>(
        shared: &'a mut Option<Self>,
        layer: &'a mut LiveLayer,
        preview: bool,
    ) -> BrushTarget<'a> {
        if let Some(s) = shared.as_mut().filter(|s| s.layer_id == layer.id) {
            s.painted |= !preview;
            layer.pixel_gen = alloc_pixel_gen();
            BrushTarget::Rows {
                source: &s.source,
                rows: &mut s.rows,
            }
        } else {
            BrushTarget::Direct(layer.pixels_mut_raw())
        }
    }

    fn can_merge(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        {
            self.copy.ready.get().is_some()
        }
        #[cfg(target_family = "wasm")]
        {
            // No worker on the web. Do not detach on a preview. Bound the
            // extra rows by merging on the next permanent batch of dabs.
            self.painted
        }
    }

    fn write_rows(rows: &[Vec<u32>], pixels: &mut [u32], width: usize) {
        for (y, row) in rows.iter().enumerate() {
            if !row.is_empty() {
                pixels[y * width..(y + 1) * width].copy_from_slice(row);
            }
        }
    }
}

fn restore_brush_tile(target: &mut BrushTarget<'_>, width: usize, tile: &SavedTile) {
    let x = (tile.tx * UNDO_TILE_SIZE) as usize;
    let y = (tile.ty * UNDO_TILE_SIZE) as usize;
    for (row, src) in tile.pixels.chunks_exact(tile.w as usize).enumerate() {
        if let BrushTarget::Rows { rows, .. } | BrushTarget::TransparentRows(rows) = target
            && rows[y + row].is_empty()
        {
            // This row still reads directly from the pre-stroke snapshot.
            continue;
        }
        target.row(y + row, width)[x..x + src.len()].copy_from_slice(src);
    }
}

// A presentation-only fork of the active stroke recorder. Only tiles touched by
// the revisable tail copy pixels and Wash state. The main recorder stays intact.
struct BrushPreview {
    base: StrokeTileRecorder,
    restore: Vec<SavedTile>,
    surface: BrushSurface,
    had_mask: bool,
    content_bbox: Option<(u32, u32, u32, u32)>,
    bbox_dirty: bool,
    overflow: Option<LayerOverflowBuffer>,
    thumb_dirty: bool,
    pixel_gen: u64,
    bounds: Option<(i32, i32, i32, i32)>,
}

/// Active per-stroke 64×64 tile recorder. Captures each modified tile's original pixels
/// lazily before its first write, keeping `LiveLayer::pixels`'s `Arc::strong_count` at 1
/// throughout the entire stroke so `POINTER_DOWN` / `POINTER_MOVE` never deep-copy the full layer.
pub struct StrokeTileRecorder {
    pub layer_id: String,
    pub width: u32,
    pub height: u32,
    pub tiles_x: u32,
    pub tiles: Vec<SavedTile>,
    liquify: liquify::Patch,
    recorded_bits: Vec<u64>,
    /// Flat lookup `[ty * tiles_x + tx] -> index in `tiles` / `wash_coverage``, or `u32::MAX`.
    tile_indices: Vec<u32>,
    /// Lazily populated per-tile max coverage (`0..=255`) for legacy Wash mode.
    wash_coverage: Vec<Vec<u8>>,
    /// Lazily populated 16-bit temporary stroke-layer alpha (`0..=65535`) for Wash alpha-darken mode.
    wash_alpha16: Vec<Vec<u16>>,
    /// Running smoothed opacity ceiling across incremental dabs of this stroke.
    wash_average_opacity: f32,
    pub before_content_bbox: Option<(u32, u32, u32, u32)>,
    pub before_content_bbox_dirty: bool,
    pub before_overflow: Option<LayerOverflowBuffer>,
    before_source: Option<Arc<TransformSource>>,
    capture: transform::Capture,
    history_limit: usize,
}

impl StrokeTileRecorder {
    fn new(
        layer_id: String,
        width: u32,
        height: u32,
        before_content_bbox: Option<(u32, u32, u32, u32)>,
        before_content_bbox_dirty: bool,
        before_overflow: Option<LayerOverflowBuffer>,
    ) -> Self {
        let tiles_x = width.div_ceil(UNDO_TILE_SIZE).max(1);
        let tiles_y = height.div_ceil(UNDO_TILE_SIZE).max(1);
        let total_tiles = (tiles_x as usize).saturating_mul(tiles_y as usize);
        let words = total_tiles.div_ceil(64).max(1);
        Self {
            layer_id,
            width,
            height,
            tiles_x,
            tiles: Vec::with_capacity(16),
            liquify: Default::default(),
            recorded_bits: vec![0u64; words],
            tile_indices: vec![u32::MAX; total_tiles],
            wash_coverage: Vec::new(),
            wash_alpha16: Vec::new(),
            wash_average_opacity: 0.0,
            before_content_bbox,
            before_content_bbox_dirty,
            before_overflow,
            before_source: None,
            capture: transform::Capture::default(),
            history_limit: 0,
        }
    }

    #[inline]
    fn mark_if_unrecorded(&mut self, tx: u32, ty: u32) -> bool {
        let idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        let word = idx >> 6;
        let bit = 1u64 << (idx & 63);
        if word >= self.recorded_bits.len() {
            return false;
        }
        if (self.recorded_bits[word] & bit) != 0 {
            return false;
        }
        self.recorded_bits[word] |= bit;
        true
    }

    #[inline]
    fn set_tile_slot(&mut self, tx: u32, ty: u32, slot: u32) {
        let idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        if let Some(entry) = self.tile_indices.get_mut(idx) {
            *entry = slot;
        }
    }

    fn ensure_wash_tiles(&mut self) {
        if self.wash_coverage.len() < self.tiles.len() {
            self.wash_coverage
                .reserve(self.tiles.len() - self.wash_coverage.len());
            for tile in &self.tiles[self.wash_coverage.len()..] {
                self.wash_coverage.push(vec![0u8; tile.pixels.len()]);
            }
        }
    }

    fn ensure_wash_alpha16_tiles(&mut self) {
        if self.wash_alpha16.len() < self.tiles.len() {
            self.wash_alpha16
                .reserve(self.tiles.len() - self.wash_alpha16.len());
            for tile in &self.tiles[self.wash_alpha16.len()..] {
                self.wash_alpha16.push(vec![0u16; tile.pixels.len()]);
            }
        }
    }

    fn clear_wash_tiles(&mut self) {
        for cov in &mut self.wash_coverage {
            cov.fill(0);
        }
        for a16 in &mut self.wash_alpha16 {
            a16.fill(0);
        }
        self.wash_average_opacity = 0.0;
    }
}

impl BrushWashTileStore for StrokeTileRecorder {
    #[inline]
    fn tile_size(&self) -> u32 {
        UNDO_TILE_SIZE
    }

    #[inline]
    fn average_opacity_mut(&mut self) -> &mut f32 {
        &mut self.wash_average_opacity
    }

    #[inline]
    fn tile_row_alpha16_mut(
        &mut self,
        tx: u32,
        ty: u32,
        ly: usize,
    ) -> Option<(&[u32], &mut [u16])> {
        let grid_idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        let slot = *self.tile_indices.get(grid_idx)?;
        if slot == u32::MAX {
            return None;
        }
        let slot_u = slot as usize;
        let tile = self.tiles.get(slot_u)?;
        let a16 = self.wash_alpha16.get_mut(slot_u)?;
        let tw = tile.w as usize;
        let row_off = ly.saturating_mul(tw);
        if row_off + tw > tile.pixels.len() || row_off + tw > a16.len() {
            return None;
        }
        Some((
            &tile.pixels[row_off..row_off + tw],
            &mut a16[row_off..row_off + tw],
        ))
    }
}

impl WashTileStore for StrokeTileRecorder {
    #[inline]
    fn tile_size(&self) -> u32 {
        UNDO_TILE_SIZE
    }

    #[inline]
    fn tile_row_mut(&mut self, tx: u32, ty: u32, ly: usize) -> Option<(&[u32], &mut [u8])> {
        let grid_idx = (ty as usize)
            .saturating_mul(self.tiles_x as usize)
            .saturating_add(tx as usize);
        let slot = *self.tile_indices.get(grid_idx)?;
        if slot == u32::MAX {
            return None;
        }
        let slot_u = slot as usize;
        let tile = self.tiles.get(slot_u)?;
        let cov = self.wash_coverage.get_mut(slot_u)?;
        let tw = tile.w as usize;
        let row_off = ly.saturating_mul(tw);
        if row_off + tw > tile.pixels.len() || row_off + tw > cov.len() {
            return None;
        }
        Some((
            &tile.pixels[row_off..row_off + tw],
            &mut cov[row_off..row_off + tw],
        ))
    }
}

#[derive(Clone)]
pub struct HistorySnapshot {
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
    pub pixels: Arc<Vec<u32>>,
    pub overflow: Option<LayerOverflowBuffer>,
    pub text: Option<RinTextData>,
    pub text_box_size: Option<(f32, f32)>,
    pub scene_3d: Option<Box<Scene3dLayerState>>,
    pub vector_strokes: Option<Arc<Vec<Vec<[f32; 2]>>>>,
    pub transform_source: Option<Arc<TransformSource>>,
}

/// Drag preview. Whole layers use offsets. A selection has its own projected pixels.
#[derive(Clone, Debug)]
pub struct LayerAdjustPreview {
    /// Primary layer id (also used for single-layer tier-cache fast path).
    pub layer_id: String,
    /// All participating layer ids (always non-empty).
    pub layer_ids: Vec<String>,
    pub dx: i32,
    pub dy: i32,
    /// Original layer bounds or selection footprint, half-open `(x0, y0, x1, y1)`.
    pub content_bounds: Option<(i32, i32, i32, i32)>,
    /// Previously dirtied canvas rectangle as half-open `(x0, y0, x1, y1)`.
    pub last_dirty_rect: Option<(i32, i32, i32, i32)>,
    pub crop_outside: bool,
    windows: Vec<transform::MoveWindow>,
    selection: Option<Box<transform::SelectionMove>>,
}

impl LayerAdjustPreview {
    pub(crate) fn moves_selection(&self) -> bool {
        self.selection.is_some()
    }

    fn projected_pixels(&self, layer_id: &str) -> Option<&[u32]> {
        if let Some(selection) = &self.selection {
            return (self.layer_id == layer_id).then(|| selection.pixels());
        }
        self.windows
            .iter()
            .find(|v| v.layer_id == layer_id)
            .map(|v| v.pixels.as_slice())
    }

    #[inline]
    pub fn contains_layer(&self, layer_id: &str) -> bool {
        self.layer_ids.iter().any(|id| id == layer_id)
    }
}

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

/// Three-tier active-layer composite cache (`Below / Active / Above`).
///
/// Rebuilt lazily when the active layer selection, layer stack ordering, or non-active layers
/// change; preserved across opacity tweaks, layer-adjust drag previews, free-transform previews,
/// filter previews, and live text previews on the active layer.
#[derive(Default)]
struct ThreeTierCompositeCache {
    valid: bool,
    active_layer_id: String,
    width: u32,
    height: u32,
    below_argb: Vec<u32>,
    below_clip_alpha: Vec<u8>,
    /// Pre-composited visible layers strictly above `active_layer_id` when they are all
    /// `Normal` blend mode and do not clip to `active_layer_id`.
    above_argb: Option<Vec<u32>>,
    has_above_layers: bool,
    /// True when `active_layer_id` sits below a clipping mask chain or non-normal above stack,
    /// in which case `below_argb` + `below_clip_alpha` still accelerates compositing from `active` upward.
    above_needs_exact_walk: bool,
}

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
    fn new(polygons: Vec<Vec<[u32; 2]>>, threshold: u8) -> Arc<Self> {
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
struct SelectionCache {
    state_dirty: bool,
    polygons_dirty: bool,
    mask_key: (usize, usize, usize),
    state: SelectionState,
    contours: Arc<SelectionContours>,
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
    fn sync_mask_key(&mut self, selection_mask: Option<&Arc<Vec<u8>>>) {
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

/// The ink may already have been softened. Retain its exact original
/// footprint while both buffers are still available through undo history.
/// Weak links neither pin the buffers nor match a later edit (copy-on-write).
struct SoftenedLayer {
    output: Weak<Vec<u32>>,
    input: Weak<Vec<u32>>,
}

/// Active filter live-preview backup.
#[derive(Clone)]
pub struct LiveFilterBackup {
    pub layer_id: String,
    /// The contour belongs to this session, including its immutable upper layers.
    pub(crate) edges: Option<Arc<EdgeSofteningPreview>>,
    pub original_pixels: Arc<Vec<u32>>,
    pub original_overflow: Option<LayerOverflowBuffer>,
    pub original_source: Option<Arc<TransformSource>>,
    pub original_text: Option<RinTextData>,
    pub original_text_box_size: Option<(f32, f32)>,
    /// Cached tight non-transparent bounding box `(x0, y0, x1, y1)` of `original_pixels`.
    pub original_content_bbox: Option<(u32, u32, u32, u32)>,
    pub session: FilterSessionState,
    /// Generation id of the latest filter preview pixels currently written into the layer.
    pub applied_generation: u64,
    /// True only when the layer currently holds the 100% full-resolution exact result for `applied_generation`.
    pub preview_is_full_res: bool,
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
    pub fill: bool,
    pub start: Point2,
    pub end: Point2,
    pub closed: bool,
    pub points: Vec<Point2>,
    pub hover: Option<Point2>,
}

/// Live preview overlay for interactive Shape dragging.
#[derive(Clone, Debug)]
pub struct ShapePreviewOverlay {
    pub variant: ShapeVariant,
    pub filled: bool,
    pub start: Point2,
    pub end: Point2,
    pub stroke_width: f64,
    pub color_argb: u32,
    pub points: Vec<Point2>,
}

/// Live preview overlay for 2-click PerspectivePen alignment.
#[derive(Clone, Debug)]
pub struct PerspectivePenPreview {
    pub anchor: Point2,
    pub target: Point2,
    pub snapped: Point2,
    pub valid: bool,
}

/// Interactive quadratic Bézier state for 1:1 original MisaRin CurvePen workflow.
#[derive(Clone, Debug, Default)]
pub struct CurvePenInteractiveState {
    pub anchor: Option<Point2>,
    pub pending_end: Option<Point2>,
    pub drag_origin: Option<Point2>,
    pub drag_delta: Point2,
    pub control_point: Option<Point2>,
    pub preview_points: Vec<Point2>,
    pub placing_segment: bool,
    pub last_commit_ms: Option<f64>,
    pub last_commit_pos: Option<Point2>,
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

/// Active interactive pointer stroke session (used by `native_bridge`).
pub struct ActiveStrokeSession {
    pub layer_id: String,
    pub is_erase: bool,
    pub is_freehand_paint: bool,
    pub last_point: Point2,
    pub last_radius: f32,
    pub last_timestamp_ms: f64,
    pub(crate) pressure_source: PressureSource,
    pub prev_control_point: Point2,
    pub prev_control_radius: f32,
    pub has_curve_control: bool,
    pub custom_mask: Option<(u32, u32, Vec<u8>)>,
    pub custom_rgba_tip: Option<(u32, u32, Vec<u32>)>,
    pub custom_extra_masks: Vec<(u32, u32, Vec<u8>)>,
    pub custom_frame_selection_mode: u32,
    pub masked_custom_mask: Option<(u32, u32, Vec<u8>)>,
    pub pattern_raster: Option<(u32, u32, Vec<u8>)>,
    pub smudge_state: SmudgeStrokeState,
    pub(crate) marker: Option<Box<marker_smudge::MarkerStroke>>,
    pub(crate) liquify: Option<misa_rin_formats::preferences::LiquifyOptions>,
    /// A grab stays pinned to drag_origin. Retain the device so keyboard
    /// cancellation follows the same path as a cancelled pointer event.
    pub(crate) grab_device: Option<u32>,
    pub stroke_color_argb: u32,
    pub base_radius: f64,
    pub anchor_point: Point2,
    pub pending_start_stamp: bool,
    pub start_raw_pressure: f64,
    pub smoothed_stylus_pressure: Option<f64>,
    pub(crate) streamline: Option<crate::core_state::LiveStreamline>,
    pub pre_stroke_pixels: Option<Arc<Vec<u32>>>,
    pub scratch_stamp_points: Vec<StampPoint>,
    pub hollow_stamp_points: Vec<StampPoint>,
    pub(crate) defer_hollow: bool,
    pub brush_dynamics: BrushDynamics,
    pub speed_smoother: StrokeSpeedSmoother,
    pub scratch_dabs: Vec<BrushDab>,
    pub scratch_colors: Vec<u32>,
    pub last_tilt_x: f64,
    pub last_tilt_y: f64,
    pub last_barrel_rotation_deg: f64,
    pub last_mapped_pressure: f64,
    pub last_drawing_speed: f64,
    pub last_drawing_angle: f64,
    pub stroke_distance_px: f64,
    pub dab_index: u32,
    pub fuzzy_stroke: f64,
    pub stabilizer: StrokeStabilizer,
    pub spray_engine: SplatterSprayEngine,
    pub spray_active: bool,
    pub scatter_active: bool,
    pub spray_last_tick_ms: f64,
    pub spray_emission_accum: f64,
    pub spray_last_pressure: f64,
    pub stroke_residual: f64,
    pub drag_origin: Point2,
    pub rotate_anchor_angle: Option<f64>,
    pub selection_additive_drag: bool,
    pub(crate) enclose_settings: Option<misa_rin_formats::preferences::EncloseFillPreferences>,
    pub(crate) cross_fill: Option<Box<misa_rin_engine::api::bucket_fill::CrossFill>>,
    pub selection_pen_erase: bool,
    pub polygon_points: Vec<Point2>,
    pub layer_drag_backup: Option<Arc<Vec<u32>>>,
    pub overflow_backup: Option<LayerOverflowBuffer>,
    pub layer_drag_dx: i32,
    pub layer_drag_dy: i32,
    pub text_drag_offset: Point2,
    pub text_drag_moved: bool,
    pub history_pushed: bool,
    pub tile_undo_active: bool,
    pub seed: u32,
    pub eyedropper_backup: Option<EyedropperCancelSnapshot>,
    pub vector_pen_backup: Option<VectorPenState>,
    pub pending_touch_action: Option<PendingTouchAction>,
    pub intersect_eraser_active: bool,
    pub intersect_eraser_points: Vec<misa_rin_engine::api::intersect_eraser::IntersectErasePoint>,
}

impl ActiveStrokeSession {
    /// These tools consume live contacts and render their own tips. They
    /// never use the pen preset to predict the virtual pressure window.
    pub(crate) fn uses_direct_input(&self) -> bool {
        self.marker.is_some()
            || self.liquify.is_some()
            || self.spray_active
            || self.scatter_active
    }

    /// Hollow rendering restores and repaints the whole stroke. Between two
    /// observable frames, only the last pair of outer/inner passes survives.
    /// A nested span leaves the flush to the preview or release that owns it.
    pub(crate) fn begin_hollow_batch(&mut self, params: BrushDrawParams) -> Option<usize> {
        if self.defer_hollow || !self.tile_undo_active || !params.is_hollow_active(self.is_erase) {
            return None;
        }
        self.defer_hollow = true;
        Some(self.hollow_stamp_points.len())
    }

    #[inline]
    pub fn brush_assets(&self) -> BrushRenderAssets<'_> {
        BrushRenderAssets {
            masked_custom_mask: self
                .masked_custom_mask
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            pattern_raster: self
                .pattern_raster
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            rgba_tip: self
                .custom_rgba_tip
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            extra_masks: (!self.custom_extra_masks.is_empty())
                .then_some(self.custom_extra_masks.as_slice()),
            frame_selection_mode: self.custom_frame_selection_mode,
        }
    }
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

    pub fn from_project_document(project: ProjectDocument) -> Self {
        let locale = bern::platform::ui_language();
        Self::from_project_document_localized(project, &locale)
    }

    pub fn from_project_document_localized(project: ProjectDocument, locale_tag: &str) -> Self {
        Self::from_project_document_with_resolver(project, locale_tag, &mut |_, _| None)
    }

    pub fn from_project_document_with_resolver<F>(
        project: ProjectDocument,
        locale_tag: &str,
        resolve_plugin_file: &mut F,
    ) -> Self
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        let width = (project.settings.width.round() as i64).clamp(1, 16000) as u32;
        let height = (project.settings.height.round() as i64).clamp(1, 16000) as u32;
        let mut layers = Vec::with_capacity(project.layers.len().max(1));
        for layer_data in project.layers {
            let mut pixels = build_layer_argb(&layer_data, width as usize, height as usize);
            let transform_source = if layer_data.is_group || layer_data.scene_3d.is_some() {
                None
            } else {
                TransformSource::from_layer_data(&layer_data, width, height)
            };
            let mut content_bbox = None;
            let mut content_bbox_dirty = true;
            let scene_3d = layer_data.scene_3d.map(|s3d_data| {
                let mut s3d = Scene3dLayerState::from_rin_data(s3d_data, resolve_plugin_file);
                if !s3d.missing_asset {
                    if let Some((rendered, bbox)) = s3d.render_full(width, height) {
                        pixels = rendered;
                        if bbox.2 > 0 && bbox.3 > 0 {
                            content_bbox = Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3));
                            content_bbox_dirty = false;
                        } else {
                            content_bbox = None;
                            content_bbox_dirty = false;
                        }
                    }
                }
                Box::new(s3d)
            });
            let is_group = layer_data.is_group;
            let parent_id = layer_data.parent_id;
            let expanded = layer_data.expanded;
            layers.push(LiveLayer {
                id: if layer_data.id.is_empty() {
                    generate_layer_id()
                } else {
                    layer_data.id
                },
                name: layer_data.name,
                visible: layer_data.visible,
                opacity: (layer_data.opacity as f64).clamp(0.0, 1.0),
                locked: layer_data.locked,
                alpha_lock: layer_data.alpha_lock,
                clipping_mask: layer_data.clipping_mask,
                blend_mode: blend_from_rin(layer_data.blend_mode),
                is_group,
                parent_id,
                expanded,
                pixels: if is_group {
                    Arc::new(Vec::new())
                } else {
                    Arc::new(pixels)
                },
                overflow: None,
                text: if is_group { None } else { layer_data.text },
                text_box_size: None,
                scene_3d: if is_group { None } else { scene_3d },
                vector_strokes: None,
                transform_source,
                thumbnail_url: mem_images::blank_placeholder(),
                thumb_dirty: !is_group,
                content_bbox: if is_group { None } else { content_bbox },
                content_bbox_dirty: if is_group { false } else { content_bbox_dirty },
                pixel_gen: alloc_pixel_gen(),
            });
        }
        if layers.is_empty() {
            layers.push(LiveLayer::filled(
                crate::i18n::default_background_layer_name(locale_tag),
                width,
                height,
                project.settings.background_color,
            ));
        }
        let selected_layer_id = layers.last().unwrap().id.clone();

        let mut perspective = PerspectiveGuide::defaults(width as f64, height as f64);
        if let Some(pg) = project.perspective_guide {
            perspective.mode = match pg.mode {
                RinPerspectiveMode::Off => CreativePerspectiveMode::Off,
                RinPerspectiveMode::OnePoint => CreativePerspectiveMode::OnePoint,
                RinPerspectiveMode::TwoPoint => CreativePerspectiveMode::TwoPoint,
                RinPerspectiveMode::ThreePoint => CreativePerspectiveMode::ThreePoint,
            };
            perspective.enabled = pg.enabled;
            perspective.visible = pg.visible;
            perspective.horizon_y = pg.horizon_y as f64;
            perspective.vp1 = Point2::new(pg.vp1.x as f64, pg.vp1.y as f64);
            perspective.vp2 = pg.vp2.map(|p| Point2::new(p.x as f64, p.y as f64));
            perspective.vp3 = pg.vp3.map(|p| Point2::new(p.x as f64, p.y as f64));
            perspective.snap_angle_tolerance_degrees = pg.snap_angle_tolerance_degrees as f64;
        }

        let mut doc = Self {
            id: if project.id.is_empty() {
                generate_project_id()
            } else {
                project.id
            },
            title: project.name,
            path: project.path,
            width,
            height,
            background_color: project.settings.background_color,
            created_at_micros: project.created_at_micros,
            updated_at_micros: project.updated_at_micros,
            dirty: false,
            layers,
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
            perspective,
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
        };
        doc.normalize_layer_hierarchy();
        doc.refresh_thumbnails();
        doc
    }

    pub fn to_project_document(&mut self) -> ProjectDocument {
        self.project_document(true)
    }

    /// File exporters consume only the visible layers. Skip encoding the
    /// editable source, especially when it extends far beyond the canvas.
    pub(crate) fn export_document_view(&mut self) -> ProjectDocument {
        self.project_document(false)
    }

    fn project_document(&mut self, editable: bool) -> ProjectDocument {
        if self.shared_brush.as_ref().is_some_and(|s| s.painted) {
            self.finish_shared_brush();
        }
        let comp_rgba = self.ensure_composite_rgba(false).to_vec();
        let (preview_w, preview_h) =
            thumbnail_dimensions_nearest(self.width, self.height, PROJECT_PREVIEW_MAX_SIDE);
        let preview_bytes = misa_rin_formats::export::resize_rgba(
            &comp_rgba,
            self.width,
            self.height,
            preview_w,
            preview_h,
            ResampleFilter::Nearest,
        )
        .ok()
        .and_then(|small| {
            misa_rin_formats::export::encode_png_rgba(&small, preview_w, preview_h).ok()
        });

        let pending = editable.then(|| self.pending_ink_snapshot()).flatten();
        let layers = self
            .layers
            .iter()
            .map(|l| pending.as_ref().filter(|p| p.id == l.id).unwrap_or(l))
            .map(|l| CanvasLayerData {
                id: l.id.clone(),
                name: l.name.clone(),
                visible: l.visible,
                opacity: l.opacity as f32,
                locked: l.locked,
                alpha_lock: l.alpha_lock,
                clipping_mask: l.clipping_mask,
                blend_mode: blend_to_rin(l.blend_mode.clone()),
                fill_color: None,
                bitmap: if l.is_group {
                    None
                } else {
                    Some(argb_to_rgba(&l.pixels))
                },
                bitmap_width: if l.is_group { None } else { Some(self.width) },
                bitmap_height: if l.is_group { None } else { Some(self.height) },
                bitmap_left: if l.is_group { None } else { Some(0) },
                bitmap_top: if l.is_group { None } else { Some(0) },
                text: l.text.clone(),
                scene_3d: l.scene_3d.as_ref().map(|s| s.to_rin_data()),
                transform_source: l
                    .transform_source
                    .as_ref()
                    .filter(|_| editable)
                    .map(|s| s.encode(self.width, self.height)),
                is_group: l.is_group,
                parent_id: l.parent_id.clone(),
                expanded: l.expanded,
            })
            .collect();

        let perspective_guide = Some(PerspectiveGuideState {
            mode: match self.perspective.mode {
                CreativePerspectiveMode::Off => RinPerspectiveMode::Off,
                CreativePerspectiveMode::OnePoint => RinPerspectiveMode::OnePoint,
                CreativePerspectiveMode::TwoPoint => RinPerspectiveMode::TwoPoint,
                CreativePerspectiveMode::ThreePoint => RinPerspectiveMode::ThreePoint,
            },
            enabled: self.perspective.enabled,
            visible: self.perspective.visible,
            horizon_y: self.perspective.horizon_y as f32,
            vp1: PointF::new(self.perspective.vp1.x as f32, self.perspective.vp1.y as f32),
            vp2: self
                .perspective
                .vp2
                .map(|p| PointF::new(p.x as f32, p.y as f32)),
            vp3: self
                .perspective
                .vp3
                .map(|p| PointF::new(p.x as f32, p.y as f32)),
            snap_angle_tolerance_degrees: self.perspective.snap_angle_tolerance_degrees as f32,
        });

        ProjectDocument {
            id: self.id.clone(),
            name: self.title.clone(),
            settings: CanvasSettings {
                width: self.width as f32,
                height: self.height as f32,
                background_color: self.background_color,
                creation_logic: CanvasCreationLogic::MultiThread,
            },
            created_at_micros: self.created_at_micros,
            updated_at_micros: now_micros(),
            layers,
            preview_bytes,
            path: self.path.clone(),
            perspective_guide,
            timelapse_bundle: None,
        }
    }

    /// Mark the entire canvas dirty for full recomposition and full GPU present upload.
    pub fn mark_full_dirty(&mut self) {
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
        self.dirty_rect = union(self.dirty_rect);
        self.present_dirty_rect = union(self.present_dirty_rect);
        if let Some(preview) = self.brush_preview.as_mut() {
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

    /// Record an opacity change on `layer_id` using its non-transparent `content_bbox`
    /// so non-fullscreen layers only re-composite their tight content rectangle instead of
    /// marking the entire canvas dirty.
    pub fn mark_layer_opacity_changed(&mut self, layer_id: &str, mark_dirty: bool) {
        let Some(idx) = self.layer_index(layer_id) else {
            return;
        };
        let has_preview_on_layer = self
            .layer_adjust_preview
            .as_ref()
            .is_some_and(|adj| adj.layer_id == layer_id)
            || self
                .active_text_preview
                .as_ref()
                .and_then(|tp| tp.editing_layer_id.as_deref())
                .is_some_and(|id| id == layer_id);
        let is_selected = self.selected_layer_id == layer_id;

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
        let bbox = self.layers[idx].ensure_content_bbox(w, h);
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

    // -------------------------------------------------------------------------
    // Undo / Redo History
    // -------------------------------------------------------------------------

    #[inline]
    fn alloc_history_revision(&mut self) -> u64 {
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

    /// Immediately trim existing undo/redo stacks to match a new `history_limit`.
    pub fn trim_history(&mut self, history_limit: usize) {
        let limit = history_limit.clamp(5, 200);
        while self.undo_stack.len() > limit {
            self.undo_stack.pop_front();
        }
        if self.redo_stack.len() > limit {
            let excess = self.redo_stack.len() - limit;
            self.redo_stack.drain(0..excess);
        }
    }

    fn push_history_entry(&mut self, entry: HistoryEntry, history_limit: usize) {
        let limit = history_limit.clamp(5, 200);
        self.history_revision = self.alloc_history_revision();
        self.undo_stack.push_back(entry);
        while self.undo_stack.len() > limit {
            self.undo_stack.pop_front();
        }
        self.redo_stack.clear();
        self.sync_dirty_from_revision();
    }

    pub fn capture_snapshot(&self) -> HistorySnapshot {
        HistorySnapshot {
            width: self.width,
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
                            Arc::new(pixels)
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
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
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

    fn shared_brush_source(&self) -> Option<Arc<Vec<u32>>> {
        let layer = self.selected_layer()?;
        if Arc::strong_count(&layer.pixels) <= 1
            || layer.pixels.len() < 1024 * 1024
            || layer.pixels.len() != self.width as usize * self.height as usize
            || !layer.visible
            || layer.locked
            || layer.scene_3d.is_some()
            || layer.text.is_some()
            || self.layer_adjust_preview.is_some()
            || self.active_text_preview.is_some()
        {
            return None;
        }
        Some(layer.pixels.clone())
    }

    #[cfg(not(target_family = "wasm"))]
    fn brush_copy(&mut self, pixels: &Arc<Vec<u32>>) -> Arc<BrushCopy> {
        // Cancellations, hovers and a new stroke can share an in-flight copy.
        // Keep a weak reference on the document so it cannot retain a spare.
        let source = Arc::downgrade(pixels);
        let copy = self
            .pending_copy
            .upgrade()
            .filter(|c| c.source.ptr_eq(&source))
            .unwrap_or_else(|| {
                Arc::new(BrushCopy {
                    source,
                    scheduled: std::sync::atomic::AtomicBool::new(false),
                    #[cfg(target_os = "windows")]
                    finishing: std::sync::atomic::AtomicBool::new(false),
                    ready: std::sync::OnceLock::new(),
                })
            });
        self.pending_copy = Arc::downgrade(&copy);
        copy
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn hover_brush_copy(&mut self) -> Option<Arc<BrushCopy>> {
        // A very large shared layer can take longer to detach than a quick
        // tap lasts. Never speculate on small, unique or mobile canvases.
        let size = self.width as u64 * self.height as u64;
        if !cfg!(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "linux"
        )) || !(16_777_216..=33_554_432).contains(&size)
            || self.active_stroke.is_some()
        {
            return None;
        }
        let pixels = self.shared_brush_source()?;
        let copy = self.brush_copy(&pixels);
        copy.start();
        Some(copy)
    }

    pub(crate) fn prepare_shared_brush(&mut self, layer_id: &str) {
        if self.selected_layer_id != layer_id {
            return;
        }
        let Some(source) = self.shared_brush_source() else {
            return;
        };
        self.shared_brush = Some(SharedBrush {
            layer_id: layer_id.to_owned(),
            rows: vec![Vec::new(); self.height as usize],
            #[cfg(not(target_family = "wasm"))]
            copy: self.brush_copy(&source),
            source,
            painted: false,
        });
    }

    // Finish the first frame before workers compete with the brush for
    // memory bandwidth. No timer or additional input packet is required.
    pub(crate) fn start_shared_copy(&self) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(shared) = &self.shared_brush {
            shared.copy.start();
        }
    }

    fn update_brush_target(&mut self, layer_id: &str) {
        if let Some(shared) = &self.shared_brush
            && (shared.layer_id != layer_id
                || (self.brush_preview.is_none() && shared.painted && shared.can_merge()))
        {
            self.finish_shared_brush();
        }
    }

    // A normal move never waits. Commit and non-brush operations must see a
    // complete, immutable layer, including all dabs already painted.
    fn finish_shared_brush(&mut self) {
        let Some(shared) = self.shared_brush.take() else {
            return;
        };
        if !shared.painted {
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.pending_copy = std::sync::Weak::new();
        }
        let Some(layer) = self.layers.iter_mut().find(|l| l.id == shared.layer_id) else {
            return;
        };
        if !Arc::ptr_eq(&layer.pixels, &shared.source) {
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            // Only a consumer that needs the entire layer can increase the
            // copy's parallelism. Moving the pen never waits on this hint.
            #[cfg(target_os = "windows")]
            if shared.copy.ready.get().is_none() {
                shared.copy.finishing.store(true, Ordering::Relaxed);
            }
            // Never occupy the last pool thread waiting on a queued copy.
            if !shared.copy.scheduled.load(Ordering::Relaxed) {
                // Offline action replay can complete before a display pull.
                shared.copy.prepare();
            }
            let mut pixels =
                if rayon::current_thread_index().is_some() && shared.copy.ready.get().is_none() {
                    shared.source.to_vec()
                } else {
                    std::mem::take(&mut *shared.copy.ready.wait().lock().unwrap())
                };
            SharedBrush::write_rows(&shared.rows, &mut pixels, self.width as usize);
            layer.pixels = Arc::new(pixels);
        }
        #[cfg(target_family = "wasm")]
        {
            // The snapshot might already be gone. Reuse the backing store
            // whenever this document is now its only owner.
            drop(shared.source);
            let pixels = Arc::make_mut(&mut layer.pixels);
            SharedBrush::write_rows(&shared.rows, pixels, self.width as usize);
        }
    }

    /// Begin incremental 64×64 tile-delta undo recording for a localized pixel stroke on `layer_id`.
    /// Does NOT clone `layer.pixels`, keeping `Arc::strong_count == 1` across consecutive strokes.
    pub fn begin_tile_undo(&mut self, layer_id: &str, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let layer = &self.layers[idx];
        let mut rec = StrokeTileRecorder::new(
            layer.id.clone(),
            self.width,
            self.height,
            layer.content_bbox,
            layer.content_bbox_dirty,
            layer.overflow.clone(),
        );
        rec.before_source = layer.transform_source.clone();
        rec.history_limit = history_limit;
        self.tile_undo_recorder = Some(rec);
        true
    }

    /// Lazily snapshot any unrecorded 64×64 tiles overlapping `[x0, x1) × [y0, y1)` BEFORE pixel writes.
    pub fn record_tile_undo_rect(&mut self, layer_id: &str, x0: i32, y0: i32, x1: i32, y1: i32) {
        let Some(rec) = self.tile_undo_recorder.as_mut() else {
            return;
        };
        if rec.layer_id != layer_id || rec.width != self.width || rec.height != self.height {
            return;
        }
        let w = self.width as i32;
        let h = self.height as i32;
        if w <= 0 || h <= 0 {
            return;
        }
        let cx0 = x0.clamp(0, w);
        let cy0 = y0.clamp(0, h);
        let cx1 = x1.clamp(0, w);
        let cy1 = y1.clamp(0, h);
        if cx0 >= cx1 || cy0 >= cy1 {
            return;
        }
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        let layer_pixels = self
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .map(|l| l.pixels.as_slice());
        let rows = if let Some(selection) = self.selection_brush.as_ref() {
            Some(&selection.rows)
        } else {
            if layer_pixels.is_none_or(|pixels| pixels.len() < canvas_w.saturating_mul(canvas_h)) {
                return;
            }
            self.shared_brush
                .as_ref()
                .filter(|s| s.layer_id == layer_id)
                .map(|s| &s.rows)
        };
        let tx0 = (cx0 as u32) / UNDO_TILE_SIZE;
        let tx1 = ((cx1 as u32) - 1) / UNDO_TILE_SIZE;
        let ty0 = (cy0 as u32) / UNDO_TILE_SIZE;
        let ty1 = ((cy1 as u32) - 1) / UNDO_TILE_SIZE;

        for ty in ty0..=ty1 {
            let py0 = ty * UNDO_TILE_SIZE;
            let th = (self.height - py0).min(UNDO_TILE_SIZE);
            for tx in tx0..=tx1 {
                if !rec.mark_if_unrecorded(tx, ty) {
                    continue;
                }
                let px0 = tx * UNDO_TILE_SIZE;
                let tw = (self.width - px0).min(UNDO_TILE_SIZE);
                let tw_u = tw as usize;
                let th_u = th as usize;
                let mut tile_px = vec![0u32; tw_u * th_u];
                for row in 0..th_u {
                    let y = py0 as usize + row;
                    let src = match rows {
                        Some(rows) if !rows[y].is_empty() => rows[y].as_slice(),
                        _ => match layer_pixels {
                            Some(pixels) => &pixels[y * canvas_w..(y + 1) * canvas_w],
                            None => continue, // untouched selection stroke row is transparent
                        },
                    };
                    let dst_start = row * tw_u;
                    tile_px[dst_start..dst_start + tw_u]
                        .copy_from_slice(&src[px0 as usize..px0 as usize + tw_u]);
                }
                let slot = rec.tiles.len() as u32;
                rec.set_tile_slot(tx, ty, slot);
                let current = SavedTile {
                    tx,
                    ty,
                    w: tw,
                    h: th,
                    pixels: tile_px,
                };
                if let Some(preview) = self.brush_preview.as_mut() {
                    let base = &preview.base;
                    let index = base.tile_indices[(ty * base.tiles_x + tx) as usize] as usize;
                    // Wash uses the pre-stroke color plus accumulated coverage.
                    // Seed both from the stable stroke wherever the two overlap.
                    let original = base.tiles.get(index).unwrap_or(&current).clone();
                    if !base.wash_coverage.is_empty() {
                        rec.wash_coverage.push(
                            base.wash_coverage
                                .get(index)
                                .cloned()
                                .unwrap_or_else(|| vec![0; current.pixels.len()]),
                        );
                    }
                    if !base.wash_alpha16.is_empty() {
                        rec.wash_alpha16.push(
                            base.wash_alpha16
                                .get(index)
                                .cloned()
                                .unwrap_or_else(|| vec![0; current.pixels.len()]),
                        );
                    }
                    preview.restore.push(current);
                    rec.tiles.push(original);
                } else {
                    rec.tiles.push(current);
                }
            }
        }
    }

    pub(crate) fn in_brush_preview(&self) -> bool {
        self.brush_preview.is_some()
    }

    pub(crate) fn begin_brush_preview(&mut self, layer_id: &str, hollow: bool) -> bool {
        let Some(surface) = self.brush_surface(layer_id) else {
            return false;
        };
        let Some(base) = self.tile_undo_recorder.take() else {
            return false;
        };
        if base.layer_id != layer_id || (base.width, base.height) != (self.width, self.height) {
            self.tile_undo_recorder = Some(base);
            return false;
        }
        let layer = surface.layer(&self.layers);
        let mut temp = StrokeTileRecorder::new(
            layer_id.to_owned(),
            self.width,
            self.height,
            base.before_content_bbox,
            base.before_content_bbox_dirty,
            base.before_overflow.clone(),
        );
        temp.wash_average_opacity = base.wash_average_opacity;
        // The hollow brush restores the complete pre-stroke footprint before
        // its outer/inner passes. Prime that footprint in the fork as well.
        let hollow_tiles: Vec<_> = if hollow {
            base.tiles.iter().map(|t| (t.tx, t.ty)).collect()
        } else {
            Vec::new()
        };
        self.tile_undo_recorder = Some(temp);
        self.brush_preview = Some(BrushPreview {
            base,
            restore: Vec::new(),
            surface,
            had_mask: self.selection_mask.is_some(),
            content_bbox: layer.and_then(|l| l.content_bbox),
            bbox_dirty: layer.is_some_and(|l| l.content_bbox_dirty),
            overflow: layer.and_then(|l| l.overflow.clone()),
            thumb_dirty: layer.is_some_and(|l| l.thumb_dirty),
            pixel_gen: layer.map_or(0, |l| l.pixel_gen),
            bounds: None,
        });
        for (tx, ty) in hollow_tiles {
            let x = (tx * UNDO_TILE_SIZE) as i32;
            let y = (ty * UNDO_TILE_SIZE) as i32;
            self.record_tile_undo_rect(layer_id, x, y, x + 1, y + 1);
        }
        true
    }

    pub(crate) fn end_brush_preview(&mut self) {
        // The next composite/present must also erase the OLD tail, including
        // on a reversal, cancel or release where the new dirty area is smaller.
        let preview = self.brush_preview.as_ref().unwrap();
        let surface = preview.surface;
        if !preview.restore.is_empty() {
            let mut target = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                true,
            );
            for tile in &preview.restore {
                restore_brush_tile(&mut target, self.width as usize, tile);
            }
        }
        if let Some(rect) = preview.bounds {
            match surface {
                BrushSurface::Selection => self.sync_selection_brush(rect),
                BrushSurface::Layer(_) => self.mark_dirty_rect(rect.0, rect.1, rect.2, rect.3),
            }
        }
        let preview = self.brush_preview.take().unwrap();
        if let Some(rec) = self.tile_undo_recorder.as_mut()
            && !rec.liquify.is_empty()
            && let Some(field) = self.liquify.as_mut()
        {
            field.rollback(&mut rec.liquify, preview.pixel_gen);
        }
        self.tile_undo_recorder = Some(preview.base);
        let BrushSurface::Layer(idx) = surface else {
            if !preview.had_mask {
                self.selection_mask = None;
            }
            return;
        };
        let layer = &mut self.layers[idx];
        layer.content_bbox = preview.content_bbox;
        layer.content_bbox_dirty = preview.bbox_dirty;
        layer.overflow = preview.overflow;
        layer.thumb_dirty = preview.thumb_dirty;
        layer.pixel_gen = preview.pixel_gen;
        layer.transform_source = self
            .tile_undo_recorder
            .as_ref()
            .and_then(|rec| rec.before_source.clone());
        if layer.id != self.selected_layer_id {
            self.invalidate_tier_cache();
        }
    }

    /// 在 `begin_brush_preview` 临时预览缓冲上绘制「擦除交叉线条」实时轨迹提示（半透明珊瑚红），
    /// 合成后由 `end_brush_preview` 无损还原。
    pub(crate) fn paint_intersect_eraser_preview(
        &mut self,
        layer_id: &str,
        stroke: &[misa_rin_engine::api::intersect_eraser::IntersectErasePoint],
    ) {
        if stroke.is_empty() || self.brush_preview.is_none() {
            return;
        }
        let Some(surface) = self.brush_surface(layer_id) else {
            return;
        };
        let w = self.width as i32;
        let h = self.height as i32;
        if w <= 0 || h <= 0 {
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for pt in stroke {
            let r = pt.radius.max(1.0) + 1.5;
            min_x = min_x.min(pt.x - r);
            min_y = min_y.min(pt.y - r);
            max_x = max_x.max(pt.x + r);
            max_y = max_y.max(pt.y + r);
        }
        let x0 = (min_x.floor() as i32).clamp(0, w);
        let y0 = (min_y.floor() as i32).clamp(0, h);
        let x1 = (max_x.ceil() as i32).clamp(0, w);
        let y1 = (max_y.ceil() as i32).clamp(0, h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        // 先记录待写区域瓦片，确保 `end_brush_preview` 100% 精确还原
        self.record_tile_undo_rect(layer_id, x0, y0, x1, y1);
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        {
            let mut target = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                true,
            );
            if !target.fits(canvas_w.saturating_mul(canvas_h), self.height) {
                return;
            }
            // 半透明珊瑚红提示色 (R=244, G=63, B=94, base alpha = 0.42)
            const SRC_R: f32 = 244.0;
            const SRC_G: f32 = 63.0;
            const SRC_B: f32 = 94.0;
            const MAX_A: f32 = 0.42;

            for y in (y0 as usize)..(y1 as usize) {
                let py = y as f32 + 0.5;
                let row = target.row(y, canvas_w);
                for x in (x0 as usize)..(x1 as usize) {
                    let px = x as f32 + 0.5;
                    let mut min_sd = f32::INFINITY;
                    if stroke.len() == 1 {
                        let p = stroke[0];
                        min_sd = (px - p.x).hypot(py - p.y) - p.radius.max(1.0);
                    } else {
                        for win in stroke.windows(2) {
                            let a = win[0];
                            let b = win[1];
                            let abx = b.x - a.x;
                            let aby = b.y - a.y;
                            let len2 = abx * abx + aby * aby;
                            let t = if len2 > 1e-6 {
                                (((px - a.x) * abx + (py - a.y) * aby) / len2).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let cx = a.x + abx * t;
                            let cy = a.y + aby * t;
                            let r = (a.radius + (b.radius - a.radius) * t).max(1.0);
                            let sd = (px - cx).hypot(py - cy) - r;
                            if sd < min_sd {
                                min_sd = sd;
                            }
                        }
                    }
                    if min_sd >= 1.0 {
                        continue;
                    }
                    let edge_cov = ((1.0 - min_sd) * 0.5).clamp(0.0, 1.0);
                    let sa = MAX_A * edge_cov;
                    if sa <= 1e-4 {
                        continue;
                    }
                    let dst = row[x];
                    let da = ((dst >> 24) as f32) / 255.0;
                    let dr = ((dst >> 16) & 0xFF) as f32;
                    let dg = ((dst >> 8) & 0xFF) as f32;
                    let db = (dst & 0xFF) as f32;
                    let out_a = sa + da * (1.0 - sa);
                    if out_a <= 1e-5 {
                        continue;
                    }
                    let inv_out = 1.0 / out_a;
                    let or = ((SRC_R * sa + dr * da * (1.0 - sa)) * inv_out)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    let og = ((SRC_G * sa + dg * da * (1.0 - sa)) * inv_out)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    let ob = ((SRC_B * sa + db * da * (1.0 - sa)) * inv_out)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    let oa = (out_a * 255.0).round().clamp(0.0, 255.0) as u32;
                    row[x] = (oa << 24) | (or << 16) | (og << 8) | ob;
                }
            }
        }
        self.mark_layer_changed_rect(layer_id, x0, y0, x1, y1, false);
    }

    /// 松手后执行「擦除交叉线条」：只读规划待改像素 -> 精准备份 64×64 瓦片 -> 原子写回图层。
    pub(crate) fn apply_intersect_eraser_stroke(
        &mut self,
        layer_id: &str,
        stroke: &[misa_rin_engine::api::intersect_eraser::IntersectErasePoint],
    ) -> misa_rin_engine::api::intersect_eraser::IntersectEraseResult {
        if self.brush_preview.is_some() {
            self.end_brush_preview();
        }
        self.finish_shared_brush();
        let Some(idx) = self.layer_index(layer_id) else {
            return misa_rin_engine::api::intersect_eraser::IntersectEraseResult::default();
        };
        let alpha_lock = self.layers[idx].alpha_lock;
        if alpha_lock || stroke.is_empty() {
            return misa_rin_engine::api::intersect_eraser::IntersectEraseResult::default();
        }
        let sel_mask = self.selection_mask.as_deref().map(Vec::as_slice);
        let plan = misa_rin_engine::api::intersect_eraser::plan_intersecting_lines_erase(
            self.layers[idx].pixels.as_slice(),
            self.width,
            self.height,
            stroke,
            sel_mask,
            alpha_lock,
        );
        let Some((x0, y0, x1, y1)) = plan.result.dirty_rect else {
            return plan.result;
        };
        if plan.changes.is_empty() {
            return plan.result;
        }
        // 在写入前对紧凑脏矩形惰性快照 64×64 Undo 瓦片
        self.record_tile_undo_rect(layer_id, x0 as i32, y0 as i32, x1 as i32, y1 as i32);
        {
            let dst = self.layers[idx].pixels_mut_raw();
            for (pidx, new_px) in plan.changes {
                if pidx < dst.len() {
                    dst[pidx] = new_px;
                }
            }
        }
        self.mark_layer_changed_rect(layer_id, x0 as i32, y0 as i32, x1 as i32, y1 as i32, true);
        plan.result
    }

    /// Restore the active stroke's backed-up tiles in-place WITHOUT closing `tile_undo_recorder`.
    /// Returns the union pixel bounding box `(x0, y0, x1, y1)` covering every restored 64×64 tile
    /// so callers can merge it into dirty-rect invalidation (preventing stale vertical tile-edge
    /// artifacts in composite/present caches).
    pub fn restore_tile_undo_in_place(&mut self) -> Option<(i32, i32, i32, i32)> {
        let Some(rec) = self.tile_undo_recorder.as_ref() else {
            return None;
        };
        if rec.width != self.width || rec.height != self.height {
            return None;
        }
        let surface = self.brush_surface(&rec.layer_id)?;
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        let mut ux0 = self.width;
        let mut uy0 = self.height;
        let mut ux1 = 0u32;
        let mut uy1 = 0u32;
        {
            let mut target = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            if !target.fits(canvas_w.saturating_mul(canvas_h), self.height) {
                return None;
            }
            for tile in &rec.tiles {
                let px0 = tile.tx * UNDO_TILE_SIZE;
                let py0 = tile.ty * UNDO_TILE_SIZE;
                ux0 = ux0.min(px0);
                uy0 = uy0.min(py0);
                ux1 = ux1.max(px0 + tile.w);
                uy1 = uy1.max(py0 + tile.h);
                restore_brush_tile(&mut target, canvas_w, tile);
            }
        }
        if let BrushSurface::Layer(idx) = surface {
            self.layers[idx].content_bbox = rec.before_content_bbox;
            self.layers[idx].content_bbox_dirty = rec.before_content_bbox_dirty;
            self.layers[idx].overflow = rec.before_overflow.clone();
            self.layers[idx].thumb_dirty = true;
        }
        if let Some(rec_mut) = self.tile_undo_recorder.as_mut() {
            rec_mut.clear_wash_tiles();
            rec_mut.capture = transform::Capture::default();
        }
        if ux0 < ux1 && uy0 < uy1 {
            Some((ux0 as i32, uy0 as i32, ux1 as i32, uy1 as i32))
        } else {
            Some((0, 0, 0, 0))
        }
    }

    /// Commit the active `StrokeTileRecorder` onto `undo_stack` as `HistoryEntry::PixelTiles`.
    pub fn commit_tile_undo(&mut self, history_limit: usize) -> bool {
        if self.painting_selection() {
            return self.finish_selection_brush(Some(history_limit));
        }
        self.finish_shared_brush();
        let Some(mut rec) = self.tile_undo_recorder.take() else {
            return false;
        };
        if rec.tiles.is_empty() {
            return false;
        }
        if let Some(idx) = self.layer_index(&rec.layer_id) {
            let capture = std::mem::take(&mut rec.capture);
            transform::finish_edit(
                &mut self.layers[idx],
                &rec,
                capture,
                self.selection_mask.as_deref().map(Vec::as_slice),
            );
        }
        let delta = PixelTileDelta {
            layer_id: rec.layer_id,
            width: rec.width,
            height: rec.height,
            tiles: rec.tiles,
            content_bbox: rec.before_content_bbox,
            content_bbox_dirty: rec.before_content_bbox_dirty,
            overflow: rec.before_overflow,
            transform_source: rec.before_source,
            revision: self.history_revision,
        };
        let before = self.history_revision;
        self.push_history_entry(HistoryEntry::PixelTiles(delta), history_limit);
        if !rec.liquify.is_empty()
            && let Some(field) = self.liquify.as_mut()
        {
            field.remember(before, self.history_revision, rec.liquify, history_limit);
        }
        true
    }

    /// Cancel the active `StrokeTileRecorder`, restoring every modified tile in-place without
    /// pushing to `undo_stack` or `redo_stack`.
    pub fn cancel_tile_undo(&mut self) -> bool {
        if self.painting_selection() {
            return self.finish_selection_brush(None);
        }
        let Some(mut rec) = self.tile_undo_recorder.take() else {
            return false;
        };
        // Unmerged rows were never written to the layer. Drop them, but
        // invalidate the same footprint and restore the layer metadata.
        let pending = self.shared_brush.take().is_some();
        if rec.tiles.is_empty() || rec.width != self.width || rec.height != self.height {
            self.sync_dirty_from_revision();
            return false;
        }
        let Some(idx) = self.layers.iter().position(|l| l.id == rec.layer_id) else {
            self.sync_dirty_from_revision();
            return false;
        };
        let canvas_w = self.width as usize;
        let canvas_h = self.height as usize;
        let mut ux0 = self.width;
        let mut uy0 = self.height;
        let mut ux1 = 0u32;
        let mut uy1 = 0u32;
        {
            let layer = &mut self.layers[idx];
            let mut dst = if pending {
                None
            } else {
                Some(layer.pixels_mut_raw())
            };
            if dst
                .as_ref()
                .is_some_and(|p| p.len() < canvas_w.saturating_mul(canvas_h))
            {
                self.sync_dirty_from_revision();
                return false;
            }
            for tile in &rec.tiles {
                let px0 = tile.tx * UNDO_TILE_SIZE;
                let py0 = tile.ty * UNDO_TILE_SIZE;
                ux0 = ux0.min(px0);
                uy0 = uy0.min(py0);
                ux1 = ux1.max(px0 + tile.w);
                uy1 = uy1.max(py0 + tile.h);
                let Some(dst) = dst.as_deref_mut() else {
                    continue;
                };
                let tw = tile.w as usize;
                let th = tile.h as usize;
                for row in 0..th {
                    let dst_start = (py0 as usize + row) * canvas_w + (px0 as usize);
                    let src_start = row * tw;
                    dst[dst_start..dst_start + tw]
                        .copy_from_slice(&tile.pixels[src_start..src_start + tw]);
                }
            }
        }
        if !rec.liquify.is_empty()
            && let Some(field) = self.liquify.as_mut()
        {
            field.rollback(&mut rec.liquify, self.layers[idx].pixel_gen);
        }
        self.layers[idx].content_bbox = rec.before_content_bbox;
        self.layers[idx].content_bbox_dirty = rec.before_content_bbox_dirty;
        self.layers[idx].overflow = rec.before_overflow;
        self.layers[idx].transform_source = rec.before_source;
        self.layers[idx].thumb_dirty = true;
        if ux0 < ux1 && uy0 < uy1 {
            self.mark_layer_changed_rect(
                &rec.layer_id,
                ux0 as i32,
                uy0 as i32,
                ux1 as i32,
                uy1 as i32,
                false,
            );
        }
        self.sync_dirty_from_revision();
        true
    }

    /// Return the union canvas bounding rectangle `(x, y, w, h)` of all 64×64 tiles touched in the
    /// active `StrokeTileRecorder`. Used by 3D stroke proxy commit to localize UV projection baking.
    pub fn tile_undo_dirty_canvas_rect(&self) -> Option<(u32, u32, u32, u32)> {
        let rec = self.tile_undo_recorder.as_ref()?;
        if rec.tiles.is_empty() {
            return None;
        }
        let mut x0 = self.width;
        let mut y0 = self.height;
        let mut x1 = 0u32;
        let mut y1 = 0u32;
        for t in &rec.tiles {
            let px0 = t.tx * UNDO_TILE_SIZE;
            let py0 = t.ty * UNDO_TILE_SIZE;
            x0 = x0.min(px0);
            y0 = y0.min(py0);
            x1 = x1.max(px0.saturating_add(t.w).min(self.width));
            y1 = y1.max(py0.saturating_add(t.h).min(self.height));
        }
        if x0 < x1 && y0 < y1 {
            Some((x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }

    /// Discard the active `StrokeTileRecorder` WITHOUT restoring pixels and WITHOUT pushing a 2D
    /// `PixelTiles` undo entry (used when committing a 3D stroke proxy whose undo lives in
    /// `HistoryEntry::Scene3dPaintTiles`).
    pub fn discard_tile_undo(&mut self) {
        if self.brush_preview.is_some() {
            self.end_brush_preview();
        }
        self.finish_shared_brush();
        self.selection_brush = None;
        self.tile_undo_recorder = None;
        self.finish_liquify();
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
    fn apply_tile_delta(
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
        let mut ux0 = self.width;
        let mut uy0 = self.height;
        let mut ux1 = 0u32;
        let mut uy1 = 0u32;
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
                ux0 = ux0.min(px0);
                uy0 = uy0.min(py0);
                ux1 = ux1.max(px0 + tw as u32);
                uy1 = uy1.max(py0 + th as u32);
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

        if ux0 < ux1 && uy0 < uy1 {
            self.mark_layer_changed_rect(
                &delta.layer_id,
                ux0 as i32,
                uy0 as i32,
                ux1 as i32,
                uy1 as i32,
                false,
            );
        } else {
            self.revision = self.revision.saturating_add(1);
            self.updated_at_micros = now_micros();
        }
        self.sync_dirty_from_revision();
        Ok(delta)
    }

    /// In-place swap a lightweight `LayerMetaDelta` (single or batch) without cloning pixel buffers.
    fn apply_layer_meta_delta(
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
    fn apply_selection_delta(&mut self, mut delta: SelectionDelta) -> SelectionDelta {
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
    fn apply_perspective_delta(&mut self, mut delta: PerspectiveDelta) -> PerspectiveDelta {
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
    fn apply_scene3d_meta_delta(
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
                        layer.pixels = Arc::new(rendered);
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
    fn apply_scene3d_paint_tile_delta(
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
                    layer.pixels = Arc::new(rendered);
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

    // -------------------------------------------------------------------------
    // Universal 3D Layer Runtime Operations & Screen-Space Stroke Proxy
    // -------------------------------------------------------------------------

    /// 尝试解析文档中所有缺资产或未建 G-Buffer 的 3D 图层，返回本次成功恢复的图层数。
    pub fn resolve_scene3d_assets<F>(&mut self, resolve_plugin_file: &mut F) -> usize
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        let doc_w = self.width;
        let doc_h = self.height;
        let mut resolved = 0usize;
        for layer in &mut self.layers {
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                continue;
            };
            let was_missing = s3d.missing_asset || s3d.gbuffer.is_none();
            if was_missing && s3d.try_resolve_asset(resolve_plugin_file) {
                if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                    layer.pixels = Arc::new(rendered);
                    layer.pixel_gen = alloc_pixel_gen();
                    layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                        Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                    } else {
                        None
                    };
                    layer.content_bbox_dirty = false;
                    layer.thumb_dirty = true;
                    resolved += 1;
                }
            }
        }
        if resolved > 0 {
            self.mark_changed(false);
        }
        resolved
    }

    /// 在当前选中图层上方插入一个通用 3D 图层并渲染首帧（压入 Full Undo）。
    pub fn insert_3d_layer(
        &mut self,
        name: impl Into<String>,
        mut state: Scene3dLayerState,
        history_limit: usize,
    ) -> String {
        self.push_undo(history_limit);
        let doc_w = self.width;
        let doc_h = self.height;
        let mut layer = LiveLayer::blank(name, doc_w, doc_h);
        if let Some((rendered, bbox)) = state.render_full(doc_w, doc_h) {
            layer.pixels = Arc::new(rendered);
            layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
            } else {
                None
            };
            layer.content_bbox_dirty = false;
        }
        layer.scene_3d = Some(Box::new(state));
        layer.thumb_dirty = true;
        let new_id = layer.id.clone();
        let insert_pos = self
            .selected_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.layers.len());
        self.layers.insert(insert_pos, layer);
        self.selected_layer_id = new_id.clone();
        self.mark_changed(true);
        new_id
    }

    /// 在指定 3D 图层上方一次性原子插入 LT 转换生成的「3D 网点阴影」与「3D 线稿（矢量）」图层（单条 Undo）。
    /// 返回 `(line_layer_id, tone_layer_id)`。
    pub fn insert_scene3d_lt_layers_above(
        &mut self,
        source_layer_id: &str,
        line_layer_name: String,
        line_pixels: Vec<u32>,
        vector_strokes: Option<Vec<Vec<[f32; 2]>>>,
        tone_layer: Option<(String, Vec<u32>)>,
        history_limit: usize,
    ) -> Option<(String, Option<String>)> {
        let base_idx = self.layer_index(source_layer_id)?;
        let doc_w = self.width;
        let doc_h = self.height;
        let expected = (doc_w as usize).saturating_mul(doc_h as usize);
        if expected == 0 || line_pixels.len() < expected {
            return None;
        }
        self.push_undo(history_limit);

        let mut insert_at = base_idx + 1;
        let mut tone_id = None;
        if let Some((tone_name, tone_px)) = tone_layer {
            if tone_px.len() >= expected {
                let mut tlayer = LiveLayer::blank(tone_name, doc_w, doc_h);
                tlayer.pixels = Arc::new(tone_px);
                tlayer.content_bbox_dirty = true;
                tlayer.ensure_content_bbox(doc_w, doc_h);
                tlayer.thumb_dirty = true;
                tone_id = Some(tlayer.id.clone());
                self.layers.insert(insert_at, tlayer);
                insert_at += 1;
            }
        }

        let mut llayer = LiveLayer::blank(line_layer_name, doc_w, doc_h);
        llayer.pixels = Arc::new(line_pixels);
        llayer.vector_strokes = vector_strokes.map(Arc::new);
        llayer.content_bbox_dirty = true;
        llayer.ensure_content_bbox(doc_w, doc_h);
        llayer.thumb_dirty = true;
        let line_id = llayer.id.clone();
        self.layers.insert(insert_at, llayer);
        self.selected_layer_id = line_id.clone();
        self.mark_changed(true);
        Some((line_id, tone_id))
    }

    /// 完整重渲染指定 3D 图层（当相机/光照/描边/参考线/视角形变变化时调用），并返回前后 bbox 并集。
    pub fn rerender_3d_layer_full(&mut self, layer_id: &str, bump_dirty: bool) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let dirty = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            if s3d.missing_asset {
                return false;
            }
            let old_bbox = s3d
                .last_rendered_bbox
                .or_else(|| s3d.gbuffer.as_ref().map(|g| g.bbox));
            let Some((rendered, new_bbox)) = s3d.render_full(doc_w, doc_h) else {
                return false;
            };
            layer.pixels = Arc::new(rendered);
            layer.pixel_gen = alloc_pixel_gen();
            layer.content_bbox = if new_bbox.2 > 0 && new_bbox.3 > 0 {
                Some((
                    new_bbox.0,
                    new_bbox.1,
                    new_bbox.0 + new_bbox.2,
                    new_bbox.1 + new_bbox.3,
                ))
            } else {
                None
            };
            layer.content_bbox_dirty = false;
            layer.thumb_dirty = true;
            union_xywh(old_bbox, Some(new_bbox))
        };
        if let Some((x, y, w, h)) = dirty {
            self.mark_layer_changed_rect(
                layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                bump_dirty,
            );
        } else {
            self.mark_changed(bump_dirty);
        }
        true
    }

    /// 交互拖拽快速重渲染指定 3D 图层：原地复用 `layer.pixels` 与 `depth_scratch`，
    /// 跳过 G-Buffer 与 `TransformedSurfaceCache` 构建，仅标脏前后 bbox 并集。
    pub fn rerender_3d_layer_interactive(&mut self, layer_id: &str, bump_dirty: bool) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let expected_len = (doc_w as usize).saturating_mul(doc_h as usize);
        if expected_len == 0 {
            return false;
        }
        let dirty = {
            let layer = &mut self.layers[idx];
            let content_prev = layer.content_bbox.and_then(|(x0, y0, x1, y1)| {
                if x1 > x0 && y1 > y0 {
                    Some((x0, y0, x1 - x0, y1 - y0))
                } else {
                    None
                }
            });
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            if s3d.missing_asset {
                return false;
            }
            let pixels = Arc::make_mut(&mut layer.pixels);
            let fallback_prev = if pixels.len() != expected_len {
                pixels.clear();
                pixels.resize(expected_len, 0);
                None
            } else {
                content_prev.or(Some((0, 0, doc_w, doc_h)))
            };
            let Some((old_bbox, new_bbox)) =
                s3d.render_interactive_into(doc_w, doc_h, fallback_prev, pixels)
            else {
                return false;
            };
            layer.pixel_gen = alloc_pixel_gen();
            layer.content_bbox = if new_bbox.2 > 0 && new_bbox.3 > 0 {
                Some((
                    new_bbox.0,
                    new_bbox.1,
                    new_bbox.0 + new_bbox.2,
                    new_bbox.1 + new_bbox.3,
                ))
            } else {
                None
            };
            layer.content_bbox_dirty = false;
            layer.thumb_dirty = true;
            union_xywh(old_bbox, Some(new_bbox))
        };
        if let Some((x, y, w, h)) = dirty {
            self.mark_layer_changed_rect(
                layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                bump_dirty,
            );
        } else {
            self.mark_changed(bump_dirty);
        }
        true
    }

    /// 仅重合成指定 3D 图层的自绘子层栈并走 G-Buffer 微秒级刷新画布像素。
    pub fn recomposite_3d_layer_paint(&mut self, layer_id: &str, bump_dirty: bool) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let dirty = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            if s3d.missing_asset {
                return false;
            }
            s3d.recomposite_paint_layers(None);
            let rect = if s3d.gbuffer.is_some() {
                let pixels = Arc::make_mut(&mut layer.pixels);
                layer.pixel_gen = alloc_pixel_gen();
                s3d.recomposite_from_gbuffer(pixels, None)
            } else if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                layer.pixels = Arc::new(rendered);
                layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                    Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                } else {
                    None
                };
                layer.content_bbox_dirty = false;
                Some(bbox)
            } else {
                None
            };
            layer.thumb_dirty = true;
            rect
        };
        if let Some((x, y, w, h)) = dirty {
            self.mark_layer_changed_rect(
                layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                bump_dirty,
            );
        } else {
            self.mark_changed(bump_dirty);
        }
        true
    }

    /// 从当前选中 3D 图层的相机一键生成/同步 MisaRin2 透视尺并设为可见与启用（入 Undo 栈）。
    pub fn sync_perspective_from_active_3d(&mut self, history_limit: usize) -> Result<u8, String> {
        let Some(layer) = self.selected_layer() else {
            return Err("当前没有选中图层".to_string());
        };
        let Some(s3d) = layer.scene_3d.as_deref() else {
            return Err("当前选中图层不是 3D 图层".to_string());
        };
        let synced =
            compute_perspective_guide_from_camera(&s3d.params.camera, self.width, self.height);
        let before = sanitize_perspective_guide(&self.perspective);
        self.perspective.mode = match synced.mode {
            1 => CreativePerspectiveMode::OnePoint,
            2 => CreativePerspectiveMode::TwoPoint,
            _ => CreativePerspectiveMode::ThreePoint,
        };
        self.perspective.horizon_y = synced.horizon_y;
        self.perspective.vp1 = Point2::new(synced.vp1.0, synced.vp1.1);
        self.perspective.vp2 = synced.vp2.map(|(x, y)| Point2::new(x, y));
        self.perspective.vp3 = synced.vp3.map(|(x, y)| Point2::new(x, y));
        self.perspective.visible = true;
        self.perspective.enabled = true;
        self.perspective.reset_lock();
        self.push_perspective_undo(before, history_limit);
        self.mark_overlay_changed();
        Ok(synced.mode)
    }

    /// 栅格化指定 3D 图层为普通像素图层（保留当前渲染像素，移除 `scene_3d`，压入 Full Undo）。
    pub fn rasterize_3d_layer(
        &mut self,
        layer_id: &str,
        history_limit: usize,
    ) -> Result<(), String> {
        let Some(idx) = self.layer_index(layer_id) else {
            return Err("未找到目标图层".to_string());
        };
        if self.layers[idx].scene_3d.is_none() {
            return Err("目标图层不是 3D 图层".to_string());
        }
        if self.layers[idx].locked {
            return Err("图层已锁定，无法栅格化".to_string());
        }
        self.push_undo(history_limit);
        if let Some(layer) = self.layers.get_mut(idx) {
            if let Some(s3d) = layer.scene_3d.as_deref_mut() {
                if let Some(proxy) = s3d.active_proxy.take() {
                    layer.pixels = proxy.saved_rendered_pixels;
                    layer.pixel_gen = alloc_pixel_gen();
                }
            }
            layer.scene_3d = None;
            layer.thumb_dirty = true;
        }
        self.mark_changed(true);
        Ok(())
    }

    /// 检查指定图层是否处于活动 3D 屏幕空间代理绘制状态。
    pub fn has_active_3d_stroke_proxy(&self, layer_id: &str) -> bool {
        self.layer_index(layer_id)
            .and_then(|i| self.layers[i].scene_3d.as_deref())
            .is_some_and(|s| s.active_proxy.is_some())
    }

    /// 启动 3D 图层落笔屏幕空间代理绘制会话：
    /// - `Overlay`：将 `layer.pixels` 替换为透明临时画布，原有激活子层并入 `other_below_paint`；
    /// - `Replace`：将激活自绘子层无光照投影写入 `layer.pixels` 并保存 `proxy_base_argb`。
    pub fn begin_3d_stroke_proxy(&mut self, layer_id: &str, mode: Scene3dProxyMode) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let canvas_len = (doc_w as usize).saturating_mul(doc_h as usize);
        if canvas_len == 0 {
            return false;
        }

        let layer = &mut self.layers[idx];
        let Some(s3d) = layer.scene_3d.as_deref_mut() else {
            return false;
        };
        if s3d.missing_asset || s3d.asset.is_none() {
            return false;
        }
        if s3d.active_proxy.is_some() {
            return true;
        }
        if s3d
            .gbuffer
            .as_ref()
            .is_none_or(|g| g.surface.primitives.is_empty())
        {
            if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                layer.pixels = Arc::new(rendered);
                layer.pixel_gen = alloc_pixel_gen();
                layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                    Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                } else {
                    None
                };
                layer.content_bbox_dirty = false;
            }
        }
        let Some(gb) = s3d.gbuffer.clone() else {
            return false;
        };
        s3d.ensure_valid_active_sublayer();
        let Some(active_idx) = s3d.active_sublayer_index() else {
            return false;
        };
        if s3d.paint_layers[active_idx].locked || s3d.paint_layers[active_idx].base_locked {
            return false;
        }
        let pw = s3d.paint_width;
        let ph = s3d.paint_height;
        let sublayer_id = s3d.paint_layers[active_idx].id.clone();

        let mut other_below_paint = Vec::new();
        let mut other_above_paint = Vec::new();
        let saved_rendered_pixels = layer.pixels.clone();
        let preview_argb = (*saved_rendered_pixels).clone();

        let (proxy_pixels, proxy_base_argb) = match mode {
            Scene3dProxyMode::Overlay => {
                composite_paint_sublayers(
                    &s3d.paint_layers[0..=active_idx],
                    pw,
                    ph,
                    None,
                    &mut other_below_paint,
                );
                composite_paint_sublayers(
                    &s3d.paint_layers[(active_idx + 1)..],
                    pw,
                    ph,
                    None,
                    &mut other_above_paint,
                );
                (vec![0u32; canvas_len], None)
            }
            Scene3dProxyMode::Replace => {
                composite_paint_sublayers(
                    &s3d.paint_layers[0..active_idx],
                    pw,
                    ph,
                    None,
                    &mut other_below_paint,
                );
                composite_paint_sublayers(
                    &s3d.paint_layers[(active_idx + 1)..],
                    pw,
                    ph,
                    None,
                    &mut other_above_paint,
                );
                let mut unlit = vec![0u32; canvas_len];
                project_paint_sublayer_unlit_to_canvas(
                    &gb,
                    s3d.paint_layers[active_idx].pixels.as_slice(),
                    pw,
                    ph,
                    &mut unlit,
                );
                let base = unlit.clone();
                (unlit, Some(base))
            }
        };

        layer.pixels = Arc::new(proxy_pixels);
        layer.content_bbox = None;
        layer.content_bbox_dirty = true;
        s3d.active_proxy = Some(Box::new(Active3dStrokeProxy {
            mode,
            sublayer_id,
            saved_rendered_pixels,
            other_below_paint,
            other_above_paint,
            proxy_base_argb,
            preview_argb,
        }));
        true
    }

    /// 抬笔/提交 3D 代理笔划：
    /// 1. 将 `layer.pixels` 中的屏幕空间代理笔划回投到激活 UV 自绘子层（含 3D 模型空间对称 `symmetry_x`）；
    /// 2. 提取实际改动的 64×64 UV 瓦片压入 `HistoryEntry::Scene3dPaintTiles`；
    /// 3. 局部重合成 `composited_paint`，用 G-Buffer 微秒级刷新 `layer.pixels` 并标脏。
    pub fn commit_3d_stroke_proxy(
        &mut self,
        layer_id: &str,
        dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
        history_limit: usize,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let (tile_delta_opt, refresh_rect) = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            let Some(proxy) = s3d.active_proxy.take() else {
                return false;
            };
            let proxy_argb = std::mem::replace(&mut layer.pixels, proxy.saved_rendered_pixels);
            let Some(gb) = s3d.gbuffer.clone() else {
                return false;
            };
            let Some(sub_idx) = s3d
                .paint_layers
                .iter()
                .position(|p| p.id == proxy.sublayer_id)
                .or_else(|| s3d.active_sublayer_index())
            else {
                return false;
            };
            if s3d.paint_layers[sub_idx].locked || s3d.paint_layers[sub_idx].base_locked {
                return false;
            }
            let pw = s3d.paint_width;
            let ph = s3d.paint_height;
            let sublayer_id = s3d.paint_layers[sub_idx].id.clone();
            let symmetry_x = s3d.params.symmetry_x;

            let before_sub_pixels = s3d.paint_layers[sub_idx].pixels.clone();
            let uv_dirty = {
                let target = Arc::make_mut(&mut s3d.paint_layers[sub_idx].pixels);
                bake_screen_proxy_to_paint_sublayer(
                    &gb,
                    proxy_argb.as_slice(),
                    proxy.proxy_base_argb.as_deref(),
                    proxy.mode,
                    dirty_canvas_rect.or(Some(gb.bbox)),
                    symmetry_x,
                    target,
                    pw,
                    ph,
                )
            };

            let tiles = if let Some(uv_rect) = uv_dirty {
                extract_changed_uv_tiles(
                    before_sub_pixels.as_slice(),
                    s3d.paint_layers[sub_idx].pixels.as_slice(),
                    pw,
                    ph,
                    uv_rect,
                )
            } else {
                Vec::new()
            };
            drop(before_sub_pixels);

            if !tiles.is_empty() {
                if let Some(uv_rect) = uv_dirty {
                    s3d.recomposite_paint_layers(Some(uv_rect));
                } else {
                    s3d.recomposite_paint_layers(None);
                }
                let pixels = Arc::make_mut(&mut layer.pixels);
                layer.pixel_gen = alloc_pixel_gen();
                let rect = s3d.recomposite_from_gbuffer(pixels, Some(gb.bbox));
                layer.content_bbox = if gb.bbox.2 > 0 && gb.bbox.3 > 0 {
                    Some((
                        gb.bbox.0,
                        gb.bbox.1,
                        gb.bbox.0 + gb.bbox.2,
                        gb.bbox.1 + gb.bbox.3,
                    ))
                } else {
                    None
                };
                layer.content_bbox_dirty = false;
                layer.thumb_dirty = true;
                (
                    Some(Scene3dPaintTileDelta {
                        layer_id: layer_id.to_string(),
                        sublayer_id,
                        width: pw,
                        height: ph,
                        tiles,
                        revision: 0,
                    }),
                    rect.or(Some(gb.bbox)),
                )
            } else {
                // 笔划未落在模型上或未产生像素变化：已还原原渲染像素
                (None, dirty_canvas_rect.or(Some(gb.bbox)))
            }
        };

        let committed = if let Some(delta) = tile_delta_opt {
            self.push_scene3d_paint_tiles_undo(delta, history_limit);
            true
        } else {
            false
        };
        if let Some((x, y, w, h)) = refresh_rect {
            if w > 0 && h > 0 {
                self.mark_layer_changed_rect(
                    layer_id,
                    x as i32,
                    y as i32,
                    (x + w) as i32,
                    (y + h) as i32,
                    committed,
                );
            }
        }
        committed
    }

    /// 取消进行中的 3D 代理笔划，无损恢复落笔前的渲染帧像素。
    pub fn cancel_3d_stroke_proxy(&mut self, layer_id: &str) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let refresh_rect = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            let Some(proxy) = s3d.active_proxy.take() else {
                return false;
            };
            layer.pixels = proxy.saved_rendered_pixels;
            layer.pixel_gen = alloc_pixel_gen();
            layer.thumb_dirty = true;
            s3d.gbuffer.as_ref().map(|g| g.bbox)
        };
        if let Some((x, y, w, h)) = refresh_rect {
            if w > 0 && h > 0 {
                self.mark_layer_changed_rect(
                    layer_id,
                    x as i32,
                    y as i32,
                    (x + w) as i32,
                    (y + h) as i32,
                    false,
                );
            }
        } else {
            self.mark_changed(false);
        }
        true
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
        let limit = history_limit.clamp(5, 200);
        let redo_entry = match prev {
            HistoryEntry::Full(snap) => {
                let current = self.capture_snapshot();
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
        if self.redo_stack.len() > limit {
            let excess = self.redo_stack.len() - limit;
            self.redo_stack.drain(0..excess);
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
        let limit = history_limit.clamp(5, 200);
        let undo_entry = match next {
            HistoryEntry::Full(snap) => {
                let current = self.capture_snapshot();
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
        while self.undo_stack.len() > limit {
            self.undo_stack.pop_front();
        }
        true
    }

    // -------------------------------------------------------------------------
    // Compositing (3-Tier Below/Active/Above Cache + Fast Integer Normal Path)
    // -------------------------------------------------------------------------

    fn build_prepared_layer<'a>(
        active_text_preview: &'a Option<ActiveTextPreview>,
        layer_adjust_preview: &'a Option<LayerAdjustPreview>,
        width: u32,
        height: u32,
        l: &'a LiveLayer,
        shared: Option<&'a SharedBrush>,
    ) -> PreparedLayer<'a> {
        let source = if let Some(s) = shared.filter(|s| s.layer_id == l.id) {
            LayerPixelSource::Rows {
                pixels: &s.source,
                rows: &s.rows,
            }
        } else if let Some(proxy) = l.scene_3d.as_ref().and_then(|s| s.active_proxy.as_deref()) {
            LayerPixelSource::Direct(proxy.preview_argb.as_slice())
        } else if let Some(pixels) = layer_adjust_preview
            .as_ref()
            .and_then(|adj| adj.projected_pixels(&l.id))
        {
            LayerPixelSource::Direct(pixels)
        } else if let Some(tp) = active_text_preview.as_ref() {
            if tp.editing_layer_id.as_deref() == Some(l.id.as_str()) {
                LayerPixelSource::TextBitmap {
                    bitmap: &tp.bitmap,
                    left: tp.bitmap.left + tp.drag_dx,
                    top: tp.bitmap.top + tp.drag_dy,
                }
            } else if let Some(adj) = layer_adjust_preview.as_ref() {
                if adj.contains_layer(&l.id) {
                    LayerPixelSource::AdjustOffset {
                        pixels: l.pixels.as_slice(),
                        overflow: l.overflow.as_ref(),
                        dx: adj.dx,
                        dy: adj.dy,
                        crop_outside: adj.crop_outside,
                        canvas_w: width as i32,
                        canvas_h: height as i32,
                    }
                } else {
                    LayerPixelSource::Direct(l.pixels.as_slice())
                }
            } else {
                LayerPixelSource::Direct(l.pixels.as_slice())
            }
        } else if let Some(adj) = layer_adjust_preview.as_ref() {
            if adj.contains_layer(&l.id) {
                LayerPixelSource::AdjustOffset {
                    pixels: l.pixels.as_slice(),
                    overflow: l.overflow.as_ref(),
                    dx: adj.dx,
                    dy: adj.dy,
                    crop_outside: adj.crop_outside,
                    canvas_w: width as i32,
                    canvas_h: height as i32,
                }
            } else {
                LayerPixelSource::Direct(l.pixels.as_slice())
            }
        } else {
            LayerPixelSource::Direct(l.pixels.as_slice())
        };

        PreparedLayer {
            opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
            clipping_mask: l.clipping_mask,
            blend_mode: blend_to_rin(l.blend_mode.clone()),
            source,
        }
    }

    fn prepared_visible_layers_from<'a>(
        layers: &'a [LiveLayer],
        selected_layer_id: &str,
        active_text_preview: &'a Option<ActiveTextPreview>,
        layer_adjust_preview: &'a Option<LayerAdjustPreview>,
        width: u32,
        height: u32,
        shared: Option<&'a SharedBrush>,
    ) -> Vec<PreparedLayer<'a>> {
        let mut out = Vec::with_capacity(layers.len() + 1);
        let new_text_preview = active_text_preview
            .as_ref()
            .filter(|tp| tp.editing_layer_id.is_none());
        let mut inserted_new_text = false;
        for l in layers {
            if l.visible {
                out.push(Self::build_prepared_layer(
                    active_text_preview,
                    layer_adjust_preview,
                    width,
                    height,
                    l,
                    shared,
                ));
            }
            if !inserted_new_text && l.id == selected_layer_id {
                if let Some(tp) = new_text_preview {
                    out.push(PreparedLayer {
                        opacity_u8: 255,
                        clipping_mask: false,
                        blend_mode: CanvasLayerBlendMode::Normal,
                        source: LayerPixelSource::TextBitmap {
                            bitmap: &tp.bitmap,
                            left: tp.bitmap.left + tp.drag_dx,
                            top: tp.bitmap.top + tp.drag_dy,
                        },
                    });
                    inserted_new_text = true;
                }
            }
        }
        if !inserted_new_text {
            if let Some(tp) = new_text_preview {
                out.push(PreparedLayer {
                    opacity_u8: 255,
                    clipping_mask: false,
                    blend_mode: CanvasLayerBlendMode::Normal,
                    source: LayerPixelSource::TextBitmap {
                        bitmap: &tp.bitmap,
                        left: tp.bitmap.left + tp.drag_dx,
                        top: tp.bitmap.top + tp.drag_dy,
                    },
                });
            }
        }
        out
    }

    fn prepared_visible_layers(&self) -> Vec<PreparedLayer<'_>> {
        Self::prepared_visible_layers_from(
            &self.layers,
            &self.selected_layer_id,
            &self.active_text_preview,
            &self.layer_adjust_preview,
            self.width,
            self.height,
            self.shared_brush.as_ref(),
        )
    }

    fn prepared_visible_nodes_from<'a>(
        layers: impl IntoIterator<Item = &'a LiveLayer> + Clone,
        selected_layer_id: &str,
        skip_selected: bool,
        active_text_preview: &'a Option<ActiveTextPreview>,
        layer_adjust_preview: &'a Option<LayerAdjustPreview>,
        width: u32,
        height: u32,
        shared: Option<&'a SharedBrush>,
    ) -> Vec<PreparedNode<'a>> {
        let new_text_preview = active_text_preview
            .as_ref()
            .filter(|tp| tp.editing_layer_id.is_none());
        let mut inserted_new_text = false;

        fn build_children<'a>(
            layers: impl IntoIterator<Item = &'a LiveLayer> + Clone,
            parent_id: Option<&str>,
            selected_layer_id: &str,
            skip_selected: bool,
            active_text_preview: &'a Option<ActiveTextPreview>,
            new_text_preview: Option<&'a ActiveTextPreview>,
            inserted_new_text: &mut bool,
            layer_adjust_preview: &'a Option<LayerAdjustPreview>,
            width: u32,
            height: u32,
            shared: Option<&'a SharedBrush>,
        ) -> Vec<PreparedNode<'a>> {
            let mut out = Vec::new();
            for l in layers.clone() {
                if l.parent_id.as_deref() != parent_id
                    || (skip_selected && l.id == selected_layer_id)
                {
                    continue;
                }
                if l.visible {
                    if l.is_group {
                        let children = build_children(
                            layers.clone(),
                            Some(l.id.as_str()),
                            selected_layer_id,
                            skip_selected,
                            active_text_preview,
                            new_text_preview,
                            inserted_new_text,
                            layer_adjust_preview,
                            width,
                            height,
                            shared,
                        );
                        let blend_mode = blend_to_rin(l.blend_mode.clone());
                        out.push(PreparedNode::Group {
                            opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
                            clipping_mask: l.clipping_mask,
                            pass_through: blend_mode == CanvasLayerBlendMode::PassThrough,
                            blend_mode: if blend_mode == CanvasLayerBlendMode::PassThrough {
                                CanvasLayerBlendMode::Normal
                            } else {
                                blend_mode
                            },
                            children,
                        });
                    } else {
                        out.push(PreparedNode::Leaf(LiveDocument::build_prepared_layer(
                            active_text_preview,
                            layer_adjust_preview,
                            width,
                            height,
                            l,
                            shared,
                        )));
                    }
                }
                if !*inserted_new_text && l.id == selected_layer_id {
                    if let Some(tp) = new_text_preview {
                        out.push(PreparedNode::Leaf(PreparedLayer {
                            opacity_u8: 255,
                            clipping_mask: false,
                            blend_mode: CanvasLayerBlendMode::Normal,
                            source: LayerPixelSource::TextBitmap {
                                bitmap: &tp.bitmap,
                                left: tp.bitmap.left + tp.drag_dx,
                                top: tp.bitmap.top + tp.drag_dy,
                            },
                        }));
                        *inserted_new_text = true;
                    }
                }
            }
            out
        }

        let mut roots = build_children(
            layers,
            None,
            selected_layer_id,
            skip_selected,
            active_text_preview,
            new_text_preview,
            &mut inserted_new_text,
            layer_adjust_preview,
            width,
            height,
            shared,
        );
        if !inserted_new_text {
            if let Some(tp) = new_text_preview {
                roots.push(PreparedNode::Leaf(PreparedLayer {
                    opacity_u8: 255,
                    clipping_mask: false,
                    blend_mode: CanvasLayerBlendMode::Normal,
                    source: LayerPixelSource::TextBitmap {
                        bitmap: &tp.bitmap,
                        left: tp.bitmap.left + tp.drag_dx,
                        top: tp.bitmap.top + tp.drag_dy,
                    },
                }));
            }
        }
        roots
    }

    fn prepared_visible_nodes(&self) -> Vec<PreparedNode<'_>> {
        Self::prepared_visible_nodes_from(
            &self.layers,
            &self.selected_layer_id,
            false,
            &self.active_text_preview,
            &self.layer_adjust_preview,
            self.width,
            self.height,
            self.shared_brush.as_ref(),
        )
    }

    /// Ensure the `Below / Active / Above` three-tier composite cache is valid for `selected_layer_id`.
    /// Returns the index of `selected_layer_id` if the tier cache is ready to use.
    fn ensure_tier_cache(&mut self) -> Option<usize> {
        if self.has_groups() {
            self.tier_cache.valid = false;
            return None;
        }
        let active_idx = self.selected_layer_index()?;
        let w = self.width as usize;
        let h = self.height as usize;
        let pixel_count = w.saturating_mul(h);
        if pixel_count == 0 {
            return None;
        }
        // Only engage tier caching when there is at least one other layer to amortize.
        if self.layers.len() < 2 {
            self.tier_cache.valid = false;
            return None;
        }
        let active_id = &self.selected_layer_id;
        if self.tier_cache.valid
            && self.tier_cache.active_layer_id == *active_id
            && self.tier_cache.width == self.width
            && self.tier_cache.height == self.height
            && self.tier_cache.below_argb.len() == pixel_count
            && self.tier_cache.below_clip_alpha.len() == pixel_count
        {
            return Some(active_idx);
        }

        // Build `below` cache for layers `[0..active_idx)`.
        let below_prepared: Vec<PreparedLayer<'_>> = self.layers[..active_idx]
            .iter()
            .filter(|l| l.visible)
            .map(|l| PreparedLayer {
                opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
                clipping_mask: l.clipping_mask,
                blend_mode: blend_to_rin(l.blend_mode.clone()),
                source: LayerPixelSource::Direct(l.pixels.as_slice()),
            })
            .collect();

        self.tier_cache.below_argb.resize(pixel_count, 0);
        self.tier_cache.below_clip_alpha.resize(pixel_count, 0);
        if below_prepared.is_empty() {
            self.tier_cache.below_argb.fill(0);
            self.tier_cache.below_clip_alpha.fill(0);
        } else if below_prepared.len() == 1
            && !below_prepared[0].clipping_mask
            && below_prepared[0].opacity_u8 == 255
        {
            // Fast memcpy for single opaque-opacity background layer below.
            if let LayerPixelSource::Direct(src) = below_prepared[0].source {
                let copy_n = src.len().min(pixel_count);
                self.tier_cache.below_argb[..copy_n].copy_from_slice(&src[..copy_n]);
                for i in 0..copy_n {
                    self.tier_cache.below_clip_alpha[i] = ((src[i] >> 24) & 0xff) as u8;
                }
                if copy_n < pixel_count {
                    self.tier_cache.below_argb[copy_n..].fill(0);
                    self.tier_cache.below_clip_alpha[copy_n..].fill(0);
                }
            }
        } else {
            #[cfg(not(target_family = "wasm"))]
            if pixel_count > COMPOSITE_PARALLEL_PIXEL_THRESHOLD && h >= 16 {
                let stripe_rows = 16usize;
                let stripe_px = w * stripe_rows;
                let below_argb = &mut self.tier_cache.below_argb[..pixel_count];
                let below_clip = &mut self.tier_cache.below_clip_alpha[..pixel_count];
                below_argb
                    .par_chunks_mut(stripe_px)
                    .zip(below_clip.par_chunks_mut(stripe_px))
                    .enumerate()
                    .for_each(|(si, (c_chunk, a_chunk))| {
                        let y_start = si * stripe_rows;
                        let rows = c_chunk.len() / w;
                        for ry in 0..rows {
                            let y = y_start + ry;
                            let row_off = ry * w;
                            let full_row = y * w;
                            let yi = y as i32;
                            for x in 0..w {
                                let (c, clip) = composite_layers_step(
                                    &below_prepared,
                                    x as i32,
                                    yi,
                                    full_row + x,
                                    0,
                                    0,
                                );
                                c_chunk[row_off + x] = c;
                                a_chunk[row_off + x] = clip;
                            }
                        }
                    });
            } else {
                for y in 0..h {
                    let row = y * w;
                    for x in 0..w {
                        let idx = row + x;
                        let (c, clip) =
                            composite_layers_step(&below_prepared, x as i32, y as i32, idx, 0, 0);
                        self.tier_cache.below_argb[idx] = c;
                        self.tier_cache.below_clip_alpha[idx] = clip;
                    }
                }
            }
            #[cfg(target_family = "wasm")]
            for y in 0..h {
                let row = y * w;
                for x in 0..w {
                    let idx = row + x;
                    let (c, clip) =
                        composite_layers_step(&below_prepared, x as i32, y as i32, idx, 0, 0);
                    self.tier_cache.below_argb[idx] = c;
                    self.tier_cache.below_clip_alpha[idx] = clip;
                }
            }
        }

        // Build `above` cache for visible layers `(active_idx + 1..)` when safe.
        let above_prepared: Vec<PreparedLayer<'_>> = self.layers[active_idx + 1..]
            .iter()
            .filter(|l| l.visible)
            .map(|l| PreparedLayer {
                opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32,
                clipping_mask: l.clipping_mask,
                blend_mode: blend_to_rin(l.blend_mode.clone()),
                source: LayerPixelSource::Direct(l.pixels.as_slice()),
            })
            .collect();

        self.tier_cache.has_above_layers = !above_prepared.is_empty();
        let can_precomposite_above = !above_prepared.is_empty()
            && above_prepared
                .iter()
                .all(|l| l.blend_mode == CanvasLayerBlendMode::Normal && !l.clipping_mask);

        if above_prepared.is_empty() {
            self.tier_cache.above_argb = None;
            self.tier_cache.above_needs_exact_walk = false;
        } else if can_precomposite_above {
            let mut above_buf = self
                .tier_cache
                .above_argb
                .take()
                .unwrap_or_else(|| vec![0u32; pixel_count]);
            above_buf.resize(pixel_count, 0);
            #[cfg(not(target_family = "wasm"))]
            if pixel_count > COMPOSITE_PARALLEL_PIXEL_THRESHOLD && h >= 16 {
                let stripe_rows = 16usize;
                let stripe_px = w * stripe_rows;
                above_buf[..pixel_count]
                    .par_chunks_mut(stripe_px)
                    .enumerate()
                    .for_each(|(si, c_chunk)| {
                        let y_start = si * stripe_rows;
                        let rows = c_chunk.len() / w;
                        for ry in 0..rows {
                            let y = y_start + ry;
                            let row_off = ry * w;
                            let full_row = y * w;
                            let yi = y as i32;
                            for x in 0..w {
                                let (c, _) = composite_layers_step(
                                    &above_prepared,
                                    x as i32,
                                    yi,
                                    full_row + x,
                                    0,
                                    0,
                                );
                                c_chunk[row_off + x] = c;
                            }
                        }
                    });
            } else {
                for y in 0..h {
                    let row = y * w;
                    for x in 0..w {
                        let idx = row + x;
                        let (c, _) =
                            composite_layers_step(&above_prepared, x as i32, y as i32, idx, 0, 0);
                        above_buf[idx] = c;
                    }
                }
            }
            #[cfg(target_family = "wasm")]
            for y in 0..h {
                let row = y * w;
                for x in 0..w {
                    let idx = row + x;
                    let (c, _) =
                        composite_layers_step(&above_prepared, x as i32, y as i32, idx, 0, 0);
                    above_buf[idx] = c;
                }
            }
            self.tier_cache.above_argb = Some(above_buf);
            self.tier_cache.above_needs_exact_walk = false;
        } else {
            self.tier_cache.above_argb = None;
            self.tier_cache.above_needs_exact_walk = true;
        }

        self.tier_cache.active_layer_id = self.selected_layer_id.clone();
        self.tier_cache.width = self.width;
        self.tier_cache.height = self.height;
        self.tier_cache.valid = true;
        Some(active_idx)
    }

    pub fn composite_argb(&self) -> Vec<u32> {
        self.composite_argb_region(0, 0, self.width as usize, self.height as usize)
    }

    fn composite_argb_region(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<u32> {
        let mut composite = Vec::with_capacity((x1 - x0) * (y1 - y0));
        if self.has_groups() {
            let nodes = self.prepared_visible_nodes();
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * self.width as usize + x;
                    composite.push(composite_nodes_pixel_argb(&nodes, x as i32, y as i32, idx));
                }
            }
        } else {
            let prepared = self.prepared_visible_layers();
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * self.width as usize + x;
                    composite.push(composite_pixel_argb(&prepared, x as i32, y as i32, idx));
                }
            }
        }
        composite
    }

    /// Incrementally update BOTH `composite_cache_rgba` (straight RGBA8) and
    /// `composite_cache_bgra_premul` (premultiplied BGRA8) in a single fused pass
    /// using the three-tier `Below / Active / Above` cache, fast integer Normal compositing,
    /// and multi-core row-stripe parallelism for large dirty rectangles.
    pub fn ensure_composite_cache_rgba(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        let required = w.saturating_mul(h).saturating_mul(4);

        let rect = if self.composite_cache_rgba.len() != required
            || self.composite_cache_bgra_premul.len() != required
        {
            self.composite_cache_rgba.resize(required, 0);
            self.composite_cache_bgra_premul.resize(required, 0);
            Some((0u32, 0u32, self.width, self.height))
        } else if self.composite_dirty {
            Some((0u32, 0u32, self.width, self.height))
        } else {
            self.dirty_rect
        };

        let Some((rx0, ry0, rx1, ry1)) = rect else {
            return;
        };

        let x0 = (rx0 as usize).min(w);
        let y0 = (ry0 as usize).min(h);
        let x1 = (rx1 as usize).min(w);
        let y1 = (ry1 as usize).min(h);

        if x0 < x1 && y0 < y1 {
            // 若存在正在 3D 代理绘制中的图层，仅在脏矩形内用 G-Buffer 即时合成实时预览缓冲。
            let dirty_u32 = (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32);
            for l in &mut self.layers {
                if let Some(s3d) = l.scene_3d.as_deref_mut() {
                    if let (Some(gb), Some(proxy)) =
                        (s3d.gbuffer.as_ref(), s3d.active_proxy.as_deref_mut())
                    {
                        composite_stroke_proxy_with_gbuffer(
                            gb,
                            l.pixels.as_slice(),
                            proxy.mode,
                            Some(proxy.other_below_paint.as_slice()),
                            Some(proxy.other_above_paint.as_slice()),
                            s3d.paint_width,
                            s3d.paint_height,
                            &s3d.params,
                            &mut proxy.preview_argb,
                            Some(dirty_u32),
                        );
                    }
                }
            }

            let dirty_w = x1 - x0;
            let dirty_h = y1 - y0;
            let use_parallel = parallel_dirty_region(dirty_w, dirty_h);
            let row_stride = w * 4;

            // Check whether any active preview targets a non-selected layer or multiple layers (fallback to full walk).
            let preview_on_other_layer = self.layer_adjust_preview.as_ref().is_some_and(|adj| {
                adj.layer_ids.len() > 1 || adj.layer_id != self.selected_layer_id
            }) || self
                .active_text_preview
                .as_ref()
                .and_then(|tp| tp.editing_layer_id.as_deref())
                .is_some_and(|id| id != self.selected_layer_id)
                || self.layers.iter().any(|l| {
                    l.id != self.selected_layer_id
                        && l.scene_3d
                            .as_ref()
                            .is_some_and(|s| s.active_proxy.is_some())
                });

            let shared_on_other_layer = self
                .shared_brush
                .as_ref()
                .is_some_and(|s| s.layer_id != self.selected_layer_id);
            let tier_active_idx = if preview_on_other_layer || shared_on_other_layer {
                None
            } else {
                self.ensure_tier_cache()
            };

            if let Some(active_idx) = tier_active_idx {
                let doc_w = self.width;
                let doc_h = self.height;
                let active_visible = self.layers[active_idx].visible;
                let active_layer_prep = if active_visible {
                    Some(Self::build_prepared_layer(
                        &self.active_text_preview,
                        &self.layer_adjust_preview,
                        doc_w,
                        doc_h,
                        &self.layers[active_idx],
                        self.shared_brush.as_ref(),
                    ))
                } else {
                    None
                };
                let new_text_prep = self
                    .active_text_preview
                    .as_ref()
                    .filter(|tp| tp.editing_layer_id.is_none())
                    .map(|tp| PreparedLayer {
                        opacity_u8: 255,
                        clipping_mask: false,
                        blend_mode: CanvasLayerBlendMode::Normal,
                        source: LayerPixelSource::TextBitmap {
                            bitmap: &tp.bitmap,
                            left: tp.bitmap.left + tp.drag_dx,
                            top: tp.bitmap.top + tp.drag_dy,
                        },
                    });

                let below_argb = self.tier_cache.below_argb.as_slice();
                let below_clip = self.tier_cache.below_clip_alpha.as_slice();
                let above_argb = self.tier_cache.above_argb.as_deref();
                let above_exact = self.tier_cache.above_needs_exact_walk;

                if !above_exact {
                    // Select the ordinary top paint layer once per update. It has
                    // no overlays or clipping consumers, so the cached background
                    // and the direct pixels suffice for both display formats.
                    let normal = match &active_layer_prep {
                        Some(PreparedLayer {
                            opacity_u8: 255,
                            clipping_mask: false,
                            blend_mode: CanvasLayerBlendMode::Normal,
                            source: LayerPixelSource::Direct(pixels),
                        }) if above_argb.is_none()
                            && new_text_prep.is_none()
                            && pixels.len() >= w * h =>
                        {
                            Some(*pixels)
                        }
                        _ => None,
                    };
                    let rgba_slice =
                        &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                    let bgra_slice =
                        &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                    let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                        let row_start = y * w;
                        if let Some(top) = normal {
                            let range = (row_start + x0)..(row_start + x1);
                            let bytes = x0 * 4..x1 * 4;
                            for (((&src, &dst), rgba), bgra) in top[range.clone()]
                                .iter()
                                .zip(&below_argb[range])
                                .zip(rgba_row[bytes.clone()].chunks_exact_mut(4))
                                .zip(bgra_row[bytes].chunks_exact_mut(4))
                            {
                                write_rgba_and_bgra_premul(
                                    rgba,
                                    bgra,
                                    blend_normal_fast_argb(dst, src),
                                );
                            }
                            return;
                        }
                        let yi = y as i32;
                        for x in x0..x1 {
                            let idx = row_start + x;
                            let mut color = below_argb[idx];
                            let mut clip = below_clip[idx];
                            if let Some(ref al) = active_layer_prep {
                                (color, clip) =
                                    composite_single_layer(al, x as i32, yi, idx, color, clip);
                            }
                            if let Some(ref tp) = new_text_prep {
                                (color, _) =
                                    composite_single_layer(tp, x as i32, yi, idx, color, clip);
                            }
                            if let Some(above) = above_argb {
                                let top_px = above[idx];
                                if (top_px >> 24) != 0 {
                                    color = if (color >> 24) == 0 {
                                        top_px
                                    } else {
                                        blend_normal_fast_argb(color, top_px)
                                    };
                                }
                            }
                            let off = x * 4;
                            write_rgba_and_bgra_premul(
                                &mut rgba_row[off..off + 4],
                                &mut bgra_row[off..off + 4],
                                color,
                            );
                        }
                    };

                    #[cfg(not(target_family = "wasm"))]
                    if use_parallel {
                        let stripe_rows = 16usize;
                        let stripe_bytes = row_stride * stripe_rows;
                        rgba_slice
                            .par_chunks_mut(stripe_bytes)
                            .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                            .enumerate()
                            .for_each(|(si, (rc, bc))| {
                                let y_start = y0 + si * stripe_rows;
                                for (ry, (rr, br)) in rc
                                    .chunks_exact_mut(row_stride)
                                    .zip(bc.chunks_exact_mut(row_stride))
                                    .enumerate()
                                {
                                    run_row(y_start + ry, rr, br);
                                }
                            });
                    } else {
                        for (ry, (rr, br)) in rgba_slice
                            .chunks_exact_mut(row_stride)
                            .zip(bgra_slice.chunks_exact_mut(row_stride))
                            .enumerate()
                        {
                            run_row(y0 + ry, rr, br);
                        }
                    }
                    #[cfg(target_family = "wasm")]
                    {
                        let _ = use_parallel;
                        for (ry, (rr, br)) in rgba_slice
                            .chunks_exact_mut(row_stride)
                            .zip(bgra_slice.chunks_exact_mut(row_stride))
                            .enumerate()
                        {
                            run_row(y0 + ry, rr, br);
                        }
                    }
                } else {
                    // Above stack contains clipping masks or non-Normal blend modes:
                    // still reuse `below_argb` / `below_clip_alpha` and walk from `active_idx` upward.
                    let mut tail: Vec<PreparedLayer<'_>> =
                        Vec::with_capacity(self.layers.len() - active_idx + 1);
                    if let Some(al) = active_layer_prep {
                        tail.push(al);
                    }
                    if let Some(tp) = new_text_prep {
                        tail.push(tp);
                    }
                    for l in &self.layers[active_idx + 1..] {
                        if l.visible {
                            tail.push(Self::build_prepared_layer(
                                &self.active_text_preview,
                                &self.layer_adjust_preview,
                                doc_w,
                                doc_h,
                                l,
                                None,
                            ));
                        }
                    }
                    let rgba_slice =
                        &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                    let bgra_slice =
                        &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                    let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                        let row_start = y * w;
                        let yi = y as i32;
                        for x in x0..x1 {
                            let idx = row_start + x;
                            let (color, _) = composite_layers_step(
                                &tail,
                                x as i32,
                                yi,
                                idx,
                                below_argb[idx],
                                below_clip[idx],
                            );
                            let off = x * 4;
                            write_rgba_and_bgra_premul(
                                &mut rgba_row[off..off + 4],
                                &mut bgra_row[off..off + 4],
                                color,
                            );
                        }
                    };

                    #[cfg(not(target_family = "wasm"))]
                    if use_parallel {
                        let stripe_rows = 16usize;
                        let stripe_bytes = row_stride * stripe_rows;
                        rgba_slice
                            .par_chunks_mut(stripe_bytes)
                            .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                            .enumerate()
                            .for_each(|(si, (rc, bc))| {
                                let y_start = y0 + si * stripe_rows;
                                for (ry, (rr, br)) in rc
                                    .chunks_exact_mut(row_stride)
                                    .zip(bc.chunks_exact_mut(row_stride))
                                    .enumerate()
                                {
                                    run_row(y_start + ry, rr, br);
                                }
                            });
                    } else {
                        for (ry, (rr, br)) in rgba_slice
                            .chunks_exact_mut(row_stride)
                            .zip(bgra_slice.chunks_exact_mut(row_stride))
                            .enumerate()
                        {
                            run_row(y0 + ry, rr, br);
                        }
                    }
                    #[cfg(target_family = "wasm")]
                    for (ry, (rr, br)) in rgba_slice
                        .chunks_exact_mut(row_stride)
                        .zip(bgra_slice.chunks_exact_mut(row_stride))
                        .enumerate()
                    {
                        run_row(y0 + ry, rr, br);
                    }
                }
            } else if self.has_groups() {
                let nodes = Self::prepared_visible_nodes_from(
                    &self.layers,
                    &self.selected_layer_id,
                    false,
                    &self.active_text_preview,
                    &self.layer_adjust_preview,
                    self.width,
                    self.height,
                    self.shared_brush.as_ref(),
                );
                let rgba_slice = &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                let bgra_slice =
                    &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                    let row_start = y * w;
                    let yi = y as i32;
                    for x in x0..x1 {
                        let idx = row_start + x;
                        let px = composite_nodes_pixel_argb(&nodes, x as i32, yi, idx);
                        let off = x * 4;
                        write_rgba_and_bgra_premul(
                            &mut rgba_row[off..off + 4],
                            &mut bgra_row[off..off + 4],
                            px,
                        );
                    }
                };

                #[cfg(not(target_family = "wasm"))]
                if use_parallel {
                    let stripe_rows = 16usize;
                    let stripe_bytes = row_stride * stripe_rows;
                    rgba_slice
                        .par_chunks_mut(stripe_bytes)
                        .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                        .enumerate()
                        .for_each(|(si, (rc, bc))| {
                            let y_start = y0 + si * stripe_rows;
                            for (ry, (rr, br)) in rc
                                .chunks_exact_mut(row_stride)
                                .zip(bc.chunks_exact_mut(row_stride))
                                .enumerate()
                            {
                                run_row(y_start + ry, rr, br);
                            }
                        });
                } else {
                    for (ry, (rr, br)) in rgba_slice
                        .chunks_exact_mut(row_stride)
                        .zip(bgra_slice.chunks_exact_mut(row_stride))
                        .enumerate()
                    {
                        run_row(y0 + ry, rr, br);
                    }
                }
                #[cfg(target_family = "wasm")]
                for (ry, (rr, br)) in rgba_slice
                    .chunks_exact_mut(row_stride)
                    .zip(bgra_slice.chunks_exact_mut(row_stride))
                    .enumerate()
                {
                    run_row(y0 + ry, rr, br);
                }
            } else {
                let prepared = Self::prepared_visible_layers_from(
                    &self.layers,
                    &self.selected_layer_id,
                    &self.active_text_preview,
                    &self.layer_adjust_preview,
                    self.width,
                    self.height,
                    self.shared_brush.as_ref(),
                );
                let rgba_slice = &mut self.composite_cache_rgba[y0 * row_stride..y1 * row_stride];
                let bgra_slice =
                    &mut self.composite_cache_bgra_premul[y0 * row_stride..y1 * row_stride];
                let run_row = |y: usize, rgba_row: &mut [u8], bgra_row: &mut [u8]| {
                    let row_start = y * w;
                    let yi = y as i32;
                    for x in x0..x1 {
                        let idx = row_start + x;
                        let px = composite_pixel_argb(&prepared, x as i32, yi, idx);
                        let off = x * 4;
                        write_rgba_and_bgra_premul(
                            &mut rgba_row[off..off + 4],
                            &mut bgra_row[off..off + 4],
                            px,
                        );
                    }
                };

                #[cfg(not(target_family = "wasm"))]
                if use_parallel {
                    let stripe_rows = 16usize;
                    let stripe_bytes = row_stride * stripe_rows;
                    rgba_slice
                        .par_chunks_mut(stripe_bytes)
                        .zip(bgra_slice.par_chunks_mut(stripe_bytes))
                        .enumerate()
                        .for_each(|(si, (rc, bc))| {
                            let y_start = y0 + si * stripe_rows;
                            for (ry, (rr, br)) in rc
                                .chunks_exact_mut(row_stride)
                                .zip(bc.chunks_exact_mut(row_stride))
                                .enumerate()
                            {
                                run_row(y_start + ry, rr, br);
                            }
                        });
                } else {
                    for (ry, (rr, br)) in rgba_slice
                        .chunks_exact_mut(row_stride)
                        .zip(bgra_slice.chunks_exact_mut(row_stride))
                        .enumerate()
                    {
                        run_row(y0 + ry, rr, br);
                    }
                }
                #[cfg(target_family = "wasm")]
                for (ry, (rr, br)) in rgba_slice
                    .chunks_exact_mut(row_stride)
                    .zip(bgra_slice.chunks_exact_mut(row_stride))
                    .enumerate()
                {
                    run_row(y0 + ry, rr, br);
                }
            }
        }

        self.composite_dirty = false;
        self.dirty_rect = None;
    }

    /// Copy the latest composited RGBA8 pixels directly into `out_buf` without allocating an
    /// intermediate `Vec<u8>`, optionally applying horizontal mirror and B&W proof in-place.
    pub fn write_composite_rgba_into(
        &mut self,
        out_buf: &mut [u8],
        apply_view_proof: bool,
    ) -> usize {
        self.ensure_composite_cache_rgba();
        let copy_len = self.composite_cache_rgba.len().min(out_buf.len());
        out_buf[..copy_len].copy_from_slice(&self.composite_cache_rgba[..copy_len]);
        if apply_view_proof && copy_len == self.composite_cache_rgba.len() {
            if self.mirror_preview {
                flip_rgba_horizontal_in_place(
                    &mut out_buf[..copy_len],
                    self.width as usize,
                    self.height as usize,
                );
            }
            if self.black_white_preview {
                for px in out_buf[..copy_len].chunks_exact_mut(4) {
                    // Integer BT.601 approximation (77/256, 150/256, 29/256) avoids float overhead at 120Hz.
                    let luma = ((77u32 * px[0] as u32
                        + 150u32 * px[1] as u32
                        + 29u32 * px[2] as u32
                        + 128)
                        >> 8) as u8;
                    px[0] = luma;
                    px[1] = luma;
                    px[2] = luma;
                }
            }
        }
        copy_len
    }

    /// Incrementally composite and export either the accumulated `present_dirty_rect` or the
    /// full canvas as tightly packed Premultiplied BGRA8 (`stride = rw * 4`) into `out_buf`.
    ///
    /// Return status codes:
    /// - `0`: no pixel change pending (`present_dirty_rect` is empty and not `force_full`)
    /// - `1`: localized dirty rectangle written (`[x..x+rw) × [y..y+rh)`), `present_dirty_rect` cleared
    /// - `2`: full canvas written (`(0, 0, width, height)`), `present_dirty_rect` & `present_full_dirty` cleared
    /// - `< 0`: `-(required_bytes as i32)` when `out_buf` is `None` or smaller than `rw * rh * 4`
    ///   (dirty state is preserved so the caller can resize and retry).
    pub fn write_dirty_bgra_premul_into(
        &mut self,
        out_buf: Option<&mut [u8]>,
        force_full: bool,
    ) -> (i32, u32, u32, u32, u32, u32, u32) {
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return (0, 0, 0, 0, 0, 0, 0);
        }

        let is_full = force_full || self.present_full_dirty;
        let raw_rect = if is_full {
            Some((0u32, 0u32, w, h))
        } else {
            self.present_dirty_rect
        };
        let Some((rx0, ry0, rx1, ry1)) = raw_rect else {
            return (0, w, h, 0, 0, 0, 0);
        };

        let sx0 = rx0.min(w);
        let sy0 = ry0.min(h);
        let sx1 = rx1.min(w);
        let sy1 = ry1.min(h);
        if sx0 >= sx1 || sy0 >= sy1 {
            self.present_dirty_rect = None;
            self.present_full_dirty = false;
            return (0, w, h, 0, 0, 0, 0);
        }

        // Map unmirrored source rect to presented (possibly horizontally mirrored) coordinates.
        let (dx0, dx1) = if self.mirror_preview {
            (w - sx1, w - sx0)
        } else {
            (sx0, sx1)
        };
        let rw = dx1 - dx0;
        let rh = sy1 - sy0;
        let required = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);

        let Some(dst) = out_buf else {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        };
        if dst.len() < required {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        }

        // Composite only the pending dirty region in `composite_cache_rgba` & `composite_cache_bgra_premul`.
        self.ensure_composite_cache_rgba();
        let full_w = w as usize;
        let full_stride = full_w * 4;
        let row_bytes = (rw as usize) * 4;
        let mirror = self.mirror_preview;
        let bw = self.black_white_preview;

        if !mirror && !bw {
            // Zero-conversion fast path: copy directly from persistent premultiplied BGRA8 cache.
            let bgra_cache = &self.composite_cache_bgra_premul;
            if dx0 == 0 && rw == w {
                let src_start = (sy0 as usize) * full_stride;
                dst[..required].copy_from_slice(&bgra_cache[src_start..src_start + required]);
            } else {
                let x_byte_off = (dx0 as usize) * 4;
                for row in 0..(rh as usize) {
                    let src_off = (sy0 as usize + row) * full_stride + x_byte_off;
                    let dst_off = row * row_bytes;
                    dst[dst_off..dst_off + row_bytes]
                        .copy_from_slice(&bgra_cache[src_off..src_off + row_bytes]);
                }
            }
        } else if mirror && !bw {
            // Mirrored fast path: reverse premultiplied BGRA8 pixels directly without re-premultiplying.
            let bgra_cache = &self.composite_cache_bgra_premul;
            for row in 0..(rh as usize) {
                let y = sy0 as usize + row;
                let dst_row = row * row_bytes;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = full_w - 1 - dst_x;
                    let s_off = (src_row_base + src_x) * 4;
                    let d_off = dst_row + col * 4;
                    dst[d_off..d_off + 4].copy_from_slice(&bgra_cache[s_off..s_off + 4]);
                }
            }
        } else {
            let cache = &self.composite_cache_rgba;
            let convert_row = |row: usize, dst_row_slice: &mut [u8]| {
                let y = sy0 as usize + row;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = if mirror { full_w - 1 - dst_x } else { dst_x };
                    let s_off = (src_row_base + src_x) * 4;
                    let r = cache[s_off];
                    let g = cache[s_off + 1];
                    let b = cache[s_off + 2];
                    let a = cache[s_off + 3];
                    let luma = ((77u32 * r as u32 + 150u32 * g as u32 + 29u32 * b as u32 + 128)
                        >> 8) as u8;
                    let d_off = col * 4;
                    if a == 255 {
                        dst_row_slice[d_off] = luma;
                        dst_row_slice[d_off + 1] = luma;
                        dst_row_slice[d_off + 2] = luma;
                        dst_row_slice[d_off + 3] = 255;
                    } else if a == 0 {
                        dst_row_slice[d_off] = 0;
                        dst_row_slice[d_off + 1] = 0;
                        dst_row_slice[d_off + 2] = 0;
                        dst_row_slice[d_off + 3] = 0;
                    } else {
                        let pl = div_255_round(luma as u32 * a as u32) as u8;
                        dst_row_slice[d_off] = pl;
                        dst_row_slice[d_off + 1] = pl;
                        dst_row_slice[d_off + 2] = pl;
                        dst_row_slice[d_off + 3] = a;
                    }
                }
            };
            #[cfg(not(target_family = "wasm"))]
            if parallel_dirty_region(rw as usize, rh as usize) {
                dst[..required]
                    .par_chunks_exact_mut(row_bytes)
                    .enumerate()
                    .for_each(|(row, dst_row_slice)| convert_row(row, dst_row_slice));
            } else {
                for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate()
                {
                    convert_row(row, dst_row_slice);
                }
            }
            #[cfg(target_family = "wasm")]
            for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate() {
                convert_row(row, dst_row_slice);
            }
        }

        let status = if is_full || (dx0 == 0 && sy0 == 0 && rw == w && rh == h) {
            2
        } else {
            1
        };
        self.present_dirty_rect = None;
        self.present_full_dirty = false;
        (status, w, h, dx0, sy0, rw, rh)
    }

    /// Incrementally composite and export either the accumulated `present_dirty_rect` or the
    /// full canvas as tightly packed Straight RGBA8 (`stride = rw * 4`) into `out_buf`.
    ///
    /// Return status codes:
    /// - `0`: no pixel change pending (`present_dirty_rect` is empty and not `force_full`)
    /// - `1`: localized dirty rectangle written (`[x..x+rw) × [y..y+rh)`), `present_dirty_rect` cleared
    /// - `2`: full canvas written (`(0, 0, width, height)`), `present_dirty_rect` & `present_full_dirty` cleared
    /// - `< 0`: `-(required_bytes as i32)` when `out_buf` is `None` or smaller than `rw * rh * 4`
    ///   (dirty state is preserved so the caller can resize and retry).
    pub fn write_dirty_rgba_into(
        &mut self,
        out_buf: Option<&mut [u8]>,
        force_full: bool,
    ) -> (i32, u32, u32, u32, u32, u32, u32) {
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return (0, 0, 0, 0, 0, 0, 0);
        }

        let is_full = force_full || self.present_full_dirty;
        let raw_rect = if is_full {
            Some((0u32, 0u32, w, h))
        } else {
            self.present_dirty_rect
        };
        let Some((rx0, ry0, rx1, ry1)) = raw_rect else {
            return (0, w, h, 0, 0, 0, 0);
        };

        let sx0 = rx0.min(w);
        let sy0 = ry0.min(h);
        let sx1 = rx1.min(w);
        let sy1 = ry1.min(h);
        if sx0 >= sx1 || sy0 >= sy1 {
            self.present_dirty_rect = None;
            self.present_full_dirty = false;
            return (0, w, h, 0, 0, 0, 0);
        }

        // Map unmirrored source rect to presented (possibly horizontally mirrored) coordinates.
        let (dx0, dx1) = if self.mirror_preview {
            (w - sx1, w - sx0)
        } else {
            (sx0, sx1)
        };
        let rw = dx1 - dx0;
        let rh = sy1 - sy0;
        let required = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);

        let Some(dst) = out_buf else {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        };
        if dst.len() < required {
            return (
                -(required.min(i32::MAX as usize) as i32),
                w,
                h,
                dx0,
                sy0,
                rw,
                rh,
            );
        }

        // Composite only the pending dirty region in `composite_cache_rgba`.
        self.ensure_composite_cache_rgba();
        let full_w = w as usize;
        let full_stride = full_w * 4;
        let row_bytes = (rw as usize) * 4;
        let mirror = self.mirror_preview;
        let bw = self.black_white_preview;
        let cache = &self.composite_cache_rgba;

        if !mirror && !bw {
            // Zero-conversion fast path: copy tightly packed rows straight from RGBA8 cache.
            if dx0 == 0 && rw == w {
                let src_start = (sy0 as usize) * full_stride;
                dst[..required].copy_from_slice(&cache[src_start..src_start + required]);
            } else {
                let x_byte_off = (dx0 as usize) * 4;
                for row in 0..(rh as usize) {
                    let src_off = (sy0 as usize + row) * full_stride + x_byte_off;
                    let dst_off = row * row_bytes;
                    dst[dst_off..dst_off + row_bytes]
                        .copy_from_slice(&cache[src_off..src_off + row_bytes]);
                }
            }
        } else if mirror && !bw {
            // Mirrored fast path: reverse Straight RGBA8 pixels row-by-row.
            for row in 0..(rh as usize) {
                let y = sy0 as usize + row;
                let dst_row = row * row_bytes;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = full_w - 1 - dst_x;
                    let s_off = (src_row_base + src_x) * 4;
                    let d_off = dst_row + col * 4;
                    dst[d_off..d_off + 4].copy_from_slice(&cache[s_off..s_off + 4]);
                }
            }
        } else {
            let convert_row = |row: usize, dst_row_slice: &mut [u8]| {
                let y = sy0 as usize + row;
                let src_row_base = y * full_w;
                for col in 0..(rw as usize) {
                    let dst_x = dx0 as usize + col;
                    let src_x = if mirror { full_w - 1 - dst_x } else { dst_x };
                    let s_off = (src_row_base + src_x) * 4;
                    let r = cache[s_off];
                    let g = cache[s_off + 1];
                    let b = cache[s_off + 2];
                    let a = cache[s_off + 3];
                    let luma = ((77u32 * r as u32 + 150u32 * g as u32 + 29u32 * b as u32 + 128)
                        >> 8) as u8;
                    let d_off = col * 4;
                    dst_row_slice[d_off] = luma;
                    dst_row_slice[d_off + 1] = luma;
                    dst_row_slice[d_off + 2] = luma;
                    dst_row_slice[d_off + 3] = a;
                }
            };
            #[cfg(not(target_family = "wasm"))]
            if parallel_dirty_region(rw as usize, rh as usize) {
                dst[..required]
                    .par_chunks_exact_mut(row_bytes)
                    .enumerate()
                    .for_each(|(row, dst_row_slice)| convert_row(row, dst_row_slice));
            } else {
                for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate()
                {
                    convert_row(row, dst_row_slice);
                }
            }
            #[cfg(target_family = "wasm")]
            for (row, dst_row_slice) in dst[..required].chunks_exact_mut(row_bytes).enumerate() {
                convert_row(row, dst_row_slice);
            }
        }

        let status = if is_full || (dx0 == 0 && sy0 == 0 && rw == w && rh == h) {
            2
        } else {
            1
        };
        self.present_dirty_rect = None;
        self.present_full_dirty = false;
        (status, w, h, dx0, sy0, rw, rh)
    }

    pub fn ensure_composite_rgba(&mut self, apply_view_proof: bool) -> Vec<u8> {
        self.ensure_composite_cache_rgba();
        let mut out = vec![0u8; self.composite_cache_rgba.len()];
        self.write_composite_rgba_into(&mut out, apply_view_proof);
        out
    }

    /// Immediately render and publish a single layer's thumbnail so newly created blank
    /// transparent layers display a bright checkerboard immediately instead of flashing
    /// a 1×1 placeholder until the async debounce fires.
    pub fn refresh_layer_thumbnail(&mut self, idx: usize) {
        let Some(layer) = self.layers.get_mut(idx) else {
            return;
        };
        if layer.is_group {
            layer.thumb_dirty = false;
            return;
        }
        let (raw_w, raw_h, raw_rgba) =
            sample_argb_raw_nearest(&layer.pixels, self.width, self.height, LAYER_THUMB_MAX_SIDE);
        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
            &raw_rgba,
            raw_w,
            raw_h,
            LAYER_THUMB_MAX_SIDE,
            LAYER_THUMB_CHECKER_CELL,
        );
        layer.thumbnail_url = mem_images::put_pixel_thumbnail(
            &format!("layer/{}/{}", self.id, layer.id),
            &raw_rgba,
            raw_w,
            raw_h,
            &fb_rgba,
            fb_w,
            fb_h,
        );
        layer.thumb_dirty = false;
    }

    pub fn refresh_thumbnails(&mut self) {
        let w = self.width;
        let h = self.height;
        let doc_id = self.id.clone();
        for layer in &mut self.layers {
            if layer.is_group {
                layer.thumb_dirty = false;
                continue;
            }
            if layer.thumb_dirty {
                let (raw_w, raw_h, raw_rgba) =
                    sample_argb_raw_nearest(&layer.pixels, w, h, LAYER_THUMB_MAX_SIDE);
                let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    LAYER_THUMB_MAX_SIDE,
                    LAYER_THUMB_CHECKER_CELL,
                );
                layer.thumbnail_url = mem_images::put_pixel_thumbnail(
                    &format!("layer/{doc_id}/{}", layer.id),
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    &fb_rgba,
                    fb_w,
                    fb_h,
                );
                layer.thumb_dirty = false;
            }
        }
        self.ensure_composite_cache_rgba();
        let (raw_w, raw_h, raw_rgba) =
            sample_rgba_raw_nearest(&self.composite_cache_rgba, w, h, NAV_THUMB_MAX_SIDE);
        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
            &raw_rgba,
            raw_w,
            raw_h,
            NAV_THUMB_MAX_SIDE,
            NAV_THUMB_CHECKER_CELL,
        );
        self.navigator_thumbnail_url = mem_images::put_pixel_thumbnail(
            &format!("navigator/{doc_id}"),
            &raw_rgba,
            raw_w,
            raw_h,
            &fb_rgba,
            fb_w,
            fb_h,
        );
        self.thumb_synced_revision = self.thumb_content_revision;
        self.thumb_scheduled_signature = self.thumb_dirty_signature();
    }

    pub fn sample_composite_argb(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        if self.has_groups() {
            let nodes = self.prepared_visible_nodes();
            Some(composite_nodes_pixel_argb(&nodes, x, y, idx))
        } else {
            let prepared = self.prepared_visible_layers();
            Some(composite_pixel_argb(&prepared, x, y, idx))
        }
    }

    /// Sample the raw, unblended pixel color (`0xFFRRGGBB`, or `0` if transparent / out of bounds)
    /// directly from the active visible layer—ignoring blend mode, layer opacity, clipping mask,
    /// and underlying layers. If the active layer is hidden or transparent at `(x, y)`, falls back
    /// from top to bottom through the remaining visible layers.
    ///
    /// Note: `LiveLayer.pixels`, 3D proxy `preview_argb`, and `ActiveTextPreview.bitmap` all store
    /// straight (unpremultiplied) RGB channels, so masking `raw & 0x00FF_FFFF` recovers the exact
    /// original layer color without unpremultiplication drift.
    pub fn sample_raw_layer_argb(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        if let Some(tp) = self
            .active_text_preview
            .as_ref()
            .filter(|tp| tp.editing_layer_id.is_none())
        {
            let raw = LayerPixelSource::TextBitmap {
                bitmap: &tp.bitmap,
                left: tp.bitmap.left + tp.drag_dx,
                top: tp.bitmap.top + tp.drag_dy,
            }
            .sample(x, y, idx);
            if ((raw >> 24) & 0xff) > 0 {
                return 0xFF00_0000 | (raw & 0x00FF_FFFF);
            }
        }
        let selected_idx = self.selected_layer_index();
        if let Some(active_idx) = selected_idx {
            if let Some(layer) = self.layers.get(active_idx) {
                if !layer.is_group && self.is_effective_visible(active_idx) {
                    let prepared = Self::build_prepared_layer(
                        &self.active_text_preview,
                        &self.layer_adjust_preview,
                        self.width,
                        self.height,
                        layer,
                        self.shared_brush.as_ref(),
                    );
                    let raw = prepared.source.sample(x, y, idx);
                    if ((raw >> 24) & 0xff) > 0 {
                        return 0xFF00_0000 | (raw & 0x00FF_FFFF);
                    }
                }
            }
        }
        for (i, layer) in self.layers.iter().enumerate().rev() {
            if Some(i) == selected_idx || layer.is_group || !self.is_effective_visible(i) {
                continue;
            }
            let prepared = Self::build_prepared_layer(
                &self.active_text_preview,
                &self.layer_adjust_preview,
                self.width,
                self.height,
                layer,
                self.shared_brush.as_ref(),
            );
            let raw = prepared.source.sample(x, y, idx);
            if ((raw >> 24) & 0xff) > 0 {
                return 0xFF00_0000 | (raw & 0x00FF_FFFF);
            }
        }
        0
    }

    /// Sample eyedropper ARGB at `(x, y)`.
    /// - `ignore_layer_effects == false`: composites all visible layers (`sample_composite_argb`).
    /// - `ignore_layer_effects == true`: reads raw unblended layer color (`sample_raw_layer_argb`).
    pub fn sample_eyedropper_argb(&self, x: i32, y: i32, ignore_layer_effects: bool) -> u32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        if ignore_layer_effects {
            self.sample_raw_layer_argb(x, y)
        } else {
            self.sample_composite_argb(x, y).unwrap_or(0)
        }
    }

    // -------------------------------------------------------------------------
    // Pixel Painting Helpers (calling misa-rin-engine CPU brush / spray / bucket)
    // -------------------------------------------------------------------------

    /// Return the active selection mask and its cached bounding rectangle `[x0, x1) × [y0, y1)`
    /// when a non-empty selection is active, `Some(None)` when a selection mask exists but has no
    /// selected pixels, or `None` when no selection is active.
    fn active_selection_clip_info(&self) -> Option<Option<(&[u8], (i32, i32, i32, i32))>> {
        let mask = self.selection_mask.as_deref()?;
        let canvas_len = (self.width as usize).saturating_mul(self.height as usize);
        if mask.len() < canvas_len {
            return Some(None);
        }
        let state = self.selection_state();
        if !state.has_selection {
            return Some(None);
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let sx0 = (state.bounds_x as i32).clamp(0, w);
        let sy0 = (state.bounds_y as i32).clamp(0, h);
        let sx1 = ((state.bounds_x + state.bounds_w) as i32).clamp(0, w);
        let sy1 = ((state.bounds_y + state.bounds_h) as i32).clamp(0, h);
        if sx0 >= sx1 || sy0 >= sy1 {
            return Some(None);
        }
        Some(Some((mask.as_slice(), (sx0, sy0, sx1, sy1))))
    }

    /// Clip `[rx0, rx1) × [ry0, ry1)` against `selection_mask` (when active) and return the
    /// tightened bounding rect containing at least one selected pixel (`mask[i] != 0`), or `None`
    /// if no pixel inside the rect is selected.
    fn clip_rect_to_selection_info(
        canvas_w: usize,
        canvas_h: usize,
        sel_info: Option<Option<(&[u8], (i32, i32, i32, i32))>>,
        rx0: i32,
        ry0: i32,
        rx1: i32,
        ry1: i32,
        existing_union: Option<(i32, i32, i32, i32)>,
    ) -> Option<(i32, i32, i32, i32)> {
        let w = canvas_w as i32;
        let h = canvas_h as i32;
        let cx0 = rx0.clamp(0, w);
        let cy0 = ry0.clamp(0, h);
        let cx1 = rx1.clamp(0, w);
        let cy1 = ry1.clamp(0, h);
        if cx0 >= cx1 || cy0 >= cy1 {
            return None;
        }
        let Some(active) = sel_info else {
            return Some((cx0, cy0, cx1, cy1));
        };
        let Some((mask, (sx0, sy0, sx1, sy1))) = active else {
            return None;
        };
        let ix0 = cx0.max(sx0);
        let iy0 = cy0.max(sy0);
        let ix1 = cx1.min(sx1);
        let iy1 = cy1.min(sy1);
        if ix0 >= ix1 || iy0 >= iy1 {
            return None;
        }
        if let Some((ux0, uy0, ux1, uy1)) = existing_union
            && ix0 >= ux0
            && iy0 >= uy0
            && ix1 <= ux1
            && iy1 <= uy1
        {
            return Some((ux0, uy0, ux1, uy1));
        }
        let mut min_x = ix1;
        let mut min_y = iy1;
        let mut max_x = ix0;
        let mut max_y = iy0;
        let mut any = false;
        for y in (iy0 as usize)..(iy1 as usize) {
            let row = &mask[y * canvas_w + (ix0 as usize)..y * canvas_w + (ix1 as usize)];
            if let Some(first) = row.iter().position(|&b| b != 0) {
                let last = row.iter().rposition(|&b| b != 0).unwrap_or(first);
                let gx0 = ix0 + first as i32;
                let gx1 = ix0 + last as i32 + 1;
                if !any {
                    min_y = y as i32;
                    min_x = gx0;
                    max_x = gx1;
                    any = true;
                } else {
                    if gx0 < min_x {
                        min_x = gx0;
                    }
                    if gx1 > max_x {
                        max_x = gx1;
                    }
                }
                max_y = y as i32 + 1;
            }
        }
        any.then_some((min_x, min_y, max_x, max_y))
    }

    fn clip_rect_to_active_selection(
        &self,
        rx0: i32,
        ry0: i32,
        rx1: i32,
        ry1: i32,
    ) -> Option<(i32, i32, i32, i32)> {
        Self::clip_rect_to_selection_info(
            self.width as usize,
            self.height as usize,
            self.active_selection_clip_info(),
            rx0,
            ry0,
            rx1,
            ry1,
            None,
        )
    }

    pub fn draw_brush_stamp(
        &mut self,
        layer_id: &str,
        x: f32,
        y: f32,
        radius: f32,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_stamp_params(
            layer_id,
            x,
            y,
            radius,
            color_argb,
            BrushDrawParams::from_preset(preset),
            erase,
            custom_mask,
            seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_stamp_params(
        &mut self,
        layer_id: &str,
        x: f32,
        y: f32,
        radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_stamp_params_ex(
            layer_id,
            x,
            y,
            radius,
            color_argb,
            params,
            erase,
            custom_mask,
            seed,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_stamp_params_ex(
        &mut self,
        layer_id: &str,
        x: f32,
        y: f32,
        radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        let pt = cpu_brush_single_stamp_point(
            x,
            y,
            radius.max(0.02),
            params.shape,
            params.random_rotation,
            seed,
            params.rotation_jitter,
            params.snap_to_pixel,
            custom_mask.is_some(),
        );
        self.draw_brush_points_ex(
            layer_id,
            &[pt],
            color_argb,
            params,
            erase,
            custom_mask,
            assets,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_segment(
        &mut self,
        layer_id: &str,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        start_radius: f32,
        end_radius: f32,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        include_start: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_segment_params(
            layer_id,
            ax,
            ay,
            bx,
            by,
            start_radius,
            end_radius,
            color_argb,
            BrushDrawParams::from_preset(preset),
            erase,
            include_start,
            custom_mask,
            seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_segment_params(
        &mut self,
        layer_id: &str,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        start_radius: f32,
        end_radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        include_start: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
    ) -> bool {
        self.draw_brush_segment_params_ex(
            layer_id,
            ax,
            ay,
            bx,
            by,
            start_radius,
            end_radius,
            color_argb,
            params,
            erase,
            include_start,
            custom_mask,
            seed,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_segment_params_ex(
        &mut self,
        layer_id: &str,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        start_radius: f32,
        end_radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        include_start: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        let cm_dims = custom_mask.map(|(cw, ch, _)| (*cw, *ch));
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        cpu_brush_sample_segment_points_with_residual(
            &mut batch,
            ax,
            ay,
            bx,
            by,
            start_radius.max(0.02),
            end_radius.max(0.02),
            params.shape,
            include_start,
            params.random_rotation,
            params.smooth_rotation,
            seed,
            params.rotation_jitter,
            params.spacing,
            params.scatter,
            params.snap_to_pixel,
            cm_dims,
            &mut residual,
        );
        if batch.is_empty() {
            return true;
        }
        self.draw_brush_points_ex(
            layer_id,
            &batch,
            color_argb,
            params,
            erase,
            custom_mask,
            assets,
        )
    }

    /// Rasterize a batch of evaluated brush dabs using 16-bit Wash alpha-darken mode
    /// (when `params.paint_mode == Wash && !params.snap_to_pixel`) or BuildUp mode.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_dabs(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
    ) -> bool {
        self.draw_brush_dabs_ex(
            layer_id,
            dabs,
            color_argb,
            params,
            erase,
            custom_mask,
            None,
            BrushRenderAssets::default(),
        )
    }

    /// Extended brush dab rasterizer with per-dab HSV colors, 27 blend modes, Alpha Lock,
    /// Masked Brush dual tip, Pattern paper texture, `.gih` multi-frame tips, RGBA tips, and Color Smudge.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_dabs_ex(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        dab_colors: Option<&[u32]>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        self.draw_brush_dabs_ex_with_smudge(
            layer_id,
            dabs,
            color_argb,
            params,
            erase,
            custom_mask,
            dab_colors,
            assets,
            None,
        )
    }

    /// Extended brush dab rasterizer with optional persistent `SmudgeStrokeState` across batches.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_dabs_ex_with_smudge(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        dab_colors: Option<&[u32]>,
        assets: BrushRenderAssets<'_>,
        smudge_state: Option<&mut SmudgeStrokeState>,
    ) -> bool {
        if dabs.is_empty() {
            return false;
        }
        let Some(surface) = self.brush_surface(layer_id) else {
            return false;
        };
        if surface.layer(&self.layers).is_some_and(|l| l.locked) {
            return false;
        }
        let w = self.width;
        let h = self.height;
        let softness = params.softness();
        let sel_info = match surface {
            BrushSurface::Selection => None,
            BrushSurface::Layer(_) => self.active_selection_clip_info(),
        };

        let mut canvas_rect: Option<(i32, i32, i32, i32)> = None;
        let mut write_rect: Option<(i32, i32, i32, i32)> = None;
        for d in dabs {
            if !d.x.is_finite() || !d.y.is_finite() || !d.diameter.is_finite() || d.diameter <= 0.0
            {
                continue;
            }
            let r = (d.diameter * 0.5).max(0.5);
            // Wash, non-elliptical and smudge tips can feather beyond the preset's nominal softness.
            let fade = if d.hfade.is_finite() && d.vfade.is_finite() {
                softness.max((1.0 - d.hfade.min(d.vfade)).clamp(0.0, 1.0))
            } else {
                softness
            };
            let edge = 3.5f32.max(r * fade);
            let pad = r + edge + 2.0;
            let Some((px0, py0, px1, py1)) =
                clip_canvas_f32_bounds(w, h, d.x - pad, d.y - pad, d.x + pad, d.y + pad)
            else {
                continue;
            };
            canvas_rect = Some(match canvas_rect {
                Some((rx0, ry0, rx1, ry1)) => {
                    (rx0.min(px0), ry0.min(py0), rx1.max(px1), ry1.max(py1))
                }
                None => (px0, py0, px1, py1),
            });
            if let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                w as usize, h as usize, sel_info, px0, py0, px1, py1, write_rect,
            ) {
                write_rect = Some(match write_rect {
                    Some((ux0, uy0, ux1, uy1)) => {
                        (ux0.min(sx0), uy0.min(sy0), ux1.max(sx1), uy1.max(sy1))
                    }
                    None => (sx0, sy0, sx1, sy1),
                });
            }
        }
        let Some((ux0, uy0, ux1, uy1)) = write_rect else {
            return false;
        };
        let (rx0, ry0, rx1, ry1) = canvas_rect.unwrap_or((ux0, uy0, ux1, uy1));
        let effective_erase = erase || params.is_eraser;
        self.update_brush_target(layer_id);
        let alpha_lock = surface.layer(&self.layers).is_some_and(|l| l.alpha_lock);
        let extra_mask_slices: Vec<(u32, u32, &[u8])> = assets
            .extra_masks
            .map(|frames| {
                frames
                    .iter()
                    .map(|(fw, fh, data)| (*fw, *fh, data.as_slice()))
                    .collect()
            })
            .unwrap_or_default();
        let extras = params.to_render_extras(
            alpha_lock,
            effective_erase,
            assets,
            (!extra_mask_slices.is_empty()).then_some(extra_mask_slices.as_slice()),
        );
        self.record_tile_undo_rect(layer_id, ux0, uy0, ux1, uy1);

        if let Some(rec) = &mut self.tile_undo_recorder
            && rec.layer_id == layer_id
            && !layer_id.is_empty()
            && self.brush_preview.is_none()
        {
            let masked = custom_mask.is_some()
                || assets.rgba_tip.is_some()
                || !extra_mask_slices.is_empty()
                || alpha_lock
                || dab_colors.is_some();
            rec.capture.record(
                params,
                color_argb,
                effective_erase,
                masked,
                dabs.iter().map(transform::Capture::dab),
            );
        }

        let overlay_backdrop = if params.smudge_enabled && !effective_erase && params.smudge_overlay
        {
            // Freeze the same visible layers for this entire batch. Include a
            // one-texel halo for the bilinear neighbours at the brush edge.
            let x0 = rx0.saturating_sub(1).clamp(0, w as i32) as usize;
            let y0 = ry0.saturating_sub(1).clamp(0, h as i32) as usize;
            let x1 = rx1.saturating_add(1).clamp(0, w as i32) as usize;
            let y1 = ry1.saturating_add(1).clamp(0, h as i32) as usize;
            let patch = self.composite_argb_region(x0, y0, x1, y1);
            Some(move |x: usize, y: usize| patch[(y - y0) * (x1 - x0) + (x - x0)])
        } else {
            None
        };

        let cm = custom_mask.map(|(cw, ch, d)| (*cw, *ch, d.as_slice()));
        let sel = surface.clip(&self.selection_mask);
        let use_wash = params.use_wash_mode();

        let ok =
            if params.smudge_enabled && !effective_erase {
                let mut local_smudge = SmudgeStrokeState::default();
                let state_ref = smudge_state.unwrap_or(&mut local_smudge);
                let smudge_params = SmudgeBrushParams {
                    smudge_rate: params.smudge_rate,
                    color_rate: params.color_rate,
                    dulling: params.smudge_dulling,
                    overlay: params.smudge_overlay,
                };
                let pixels = surface.target(
                    &mut self.shared_brush,
                    &mut self.layers,
                    &mut self.selection_brush,
                    self.brush_preview.is_some(),
                );
                cpu_brush_draw_smudge_ex(
                    pixels,
                    w,
                    h,
                    dabs,
                    color_argb,
                    params.opacity,
                    params.shape,
                    params.antialias_level,
                    cm,
                    sel,
                    &extras,
                    smudge_params,
                    overlay_backdrop,
                    state_ref,
                )
            } else if use_wash {
                if self.tile_undo_recorder.as_ref().is_some_and(|rec| {
                    rec.layer_id == layer_id && rec.width == w && rec.height == h
                }) {
                    let rec = self.tile_undo_recorder.as_mut().unwrap();
                    rec.ensure_wash_alpha16_tiles();
                    let pixels = surface.target(
                        &mut self.shared_brush,
                        &mut self.layers,
                        &mut self.selection_brush,
                        self.brush_preview.is_some(),
                    );
                    cpu_brush_draw_dabs_wash_ex(
                        pixels,
                        w,
                        h,
                        dabs,
                        color_argb,
                        params.opacity,
                        params.shape,
                        params.antialias_level,
                        effective_erase,
                        params.creamy_alpha_darken,
                        cm,
                        sel,
                        params.screentone_enabled,
                        params.screentone_spacing,
                        params.screentone_dot_size,
                        params.screentone_rotation,
                        params.screentone_softness,
                        params.screentone_shape,
                        dab_colors,
                        &extras,
                        rec,
                    )
                } else {
                    let BrushSurface::Layer(idx) = surface else {
                        return false;
                    };
                    let pixels = self.layers[idx].pixels_mut_raw();
                    let mut flat = FlatBrushWashStore::from_pixels(pixels, w, h);
                    cpu_brush_draw_dabs_wash_ex(
                        pixels,
                        w,
                        h,
                        dabs,
                        color_argb,
                        params.opacity,
                        params.shape,
                        params.antialias_level,
                        effective_erase,
                        params.creamy_alpha_darken,
                        cm,
                        sel,
                        params.screentone_enabled,
                        params.screentone_spacing,
                        params.screentone_dot_size,
                        params.screentone_rotation,
                        params.screentone_softness,
                        params.screentone_shape,
                        dab_colors,
                        &extras,
                        &mut flat,
                    )
                }
            } else {
                let pixels = surface.target(
                    &mut self.shared_brush,
                    &mut self.layers,
                    &mut self.selection_brush,
                    self.brush_preview.is_some(),
                );
                cpu_brush_draw_dabs_buildup_ex(
                    pixels,
                    w,
                    h,
                    dabs,
                    color_argb,
                    params.opacity,
                    params.shape,
                    params.antialias_level,
                    effective_erase,
                    cm,
                    sel,
                    params.screentone_enabled,
                    params.screentone_spacing,
                    params.screentone_dot_size,
                    params.screentone_rotation,
                    params.screentone_softness,
                    params.screentone_shape,
                    dab_colors,
                    &extras,
                )
            };
        let BrushSurface::Layer(idx) = surface else {
            self.sync_selection_brush((ux0, uy0, ux1, uy1));
            return ok;
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !effective_erase
            && !alpha_lock
            && ((color_argb >> 24) != 0 || params.smudge_enabled)
            && params.opacity > 0.0
        {
            self.layers[idx].expand_content_bbox(ux0, uy0, ux1, uy1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, ux0, uy0, ux1, uy1, true);
        ok
    }

    /// Rasterize a pre-sampled batch of `StampPoint`s in ONE single brush pass, ONE tile-undo
    /// backup check, and ONE `mark_layer_changed_rect` call.
    pub fn draw_brush_points(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
    ) -> bool {
        self.draw_brush_points_ex(
            layer_id,
            points,
            color_argb,
            params,
            erase,
            custom_mask,
            BrushRenderAssets::default(),
        )
    }

    /// Extended `StampPoint` batch rasterizer supporting 27 blend modes, Alpha Lock,
    /// Masked Brush dual tip, and Pattern paper texture.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_points_ex(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if points.is_empty() {
            return false;
        }
        let Some(surface) = self.brush_surface(layer_id) else {
            return false;
        };
        if surface.layer(&self.layers).is_some_and(|l| l.locked) {
            return false;
        }
        let w = self.width;
        let h = self.height;
        let softness = params.softness();
        let sel_info = match surface {
            BrushSurface::Selection => None,
            BrushSurface::Layer(_) => self.active_selection_clip_info(),
        };

        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for p in points {
            if !p.x.is_finite() || !p.y.is_finite() || !p.radius.is_finite() || p.radius <= 0.0 {
                continue;
            }
            let r = p.radius.max(0.5);
            let edge = 3.5f32.max(r * softness);
            let pad = r + edge + 2.0;
            let Some((px0, py0, px1, py1)) =
                clip_canvas_f32_bounds(w, h, p.x - pad, p.y - pad, p.x + pad, p.y + pad)
            else {
                continue;
            };
            let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                w as usize,
                h as usize,
                sel_info,
                px0,
                py0,
                px1,
                py1,
                clipped_rect,
            ) else {
                continue;
            };
            clipped_rect = Some(match clipped_rect {
                Some((rx0, ry0, rx1, ry1)) => {
                    (rx0.min(sx0), ry0.min(sy0), rx1.max(sx1), ry1.max(sy1))
                }
                None => (sx0, sy0, sx1, sy1),
            });
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        let effective_erase = erase || params.is_eraser;
        self.update_brush_target(layer_id);
        let alpha_lock = surface.layer(&self.layers).is_some_and(|l| l.alpha_lock);
        let extra_mask_slices: Vec<(u32, u32, &[u8])> = assets
            .extra_masks
            .map(|frames| {
                frames
                    .iter()
                    .map(|(fw, fh, data)| (*fw, *fh, data.as_slice()))
                    .collect()
            })
            .unwrap_or_default();
        let extras = params.to_render_extras(
            alpha_lock,
            effective_erase,
            assets,
            (!extra_mask_slices.is_empty()).then_some(extra_mask_slices.as_slice()),
        );
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);

        let effective_color = apply_flow_to_argb(color_argb, params.flow);
        if let Some(rec) = &mut self.tile_undo_recorder
            && rec.layer_id == layer_id
            && !layer_id.is_empty()
            && self.brush_preview.is_none()
        {
            let masked = custom_mask.is_some()
                || assets.rgba_tip.is_some()
                || !extra_mask_slices.is_empty()
                || alpha_lock;
            rec.capture.record(
                // The StampPoint kernel uses a single hardness and the
                // effective colour already contains the applied flow.
                BrushDrawParams {
                    hfade: params.hardness,
                    vfade: params.hardness,
                    opacity: 1.,
                    ..params
                },
                effective_color,
                effective_erase,
                masked,
                points.iter().map(transform::Capture::point),
            );
        }
        let cm = custom_mask.map(|(cw, ch, d)| (*cw, *ch, d.as_slice()));
        let sel = surface.clip(&self.selection_mask);
        let use_wash = params.use_wash_mode();

        let ok = if use_wash
            && self
                .tile_undo_recorder
                .as_ref()
                .is_some_and(|rec| rec.layer_id == layer_id && rec.width == w && rec.height == h)
        {
            let rec = self.tile_undo_recorder.as_mut().unwrap();
            rec.ensure_wash_tiles();
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            cpu_brush_draw_points_wash_ex(
                pixels,
                w,
                h,
                points,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                effective_erase,
                cm,
                sel,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &extras,
                rec,
            )
        } else {
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            cpu_brush_draw_points_ex(
                pixels,
                w,
                h,
                points,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                effective_erase,
                !use_wash,
                cm,
                sel,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &extras,
            )
        };
        let BrushSurface::Layer(idx) = surface else {
            self.sync_selection_brush((rx0, ry0, rx1, ry1));
            return ok;
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !effective_erase && !alpha_lock && (effective_color >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }

    /// Render a hollow stroke (`hollow_enabled == true`) using a two-pass outer-stroke +
    /// inner-erase pipeline over `points`.
    ///
    /// When `restore_tile_undo` is true (incremental interactive strokes), previously dirtied tiles
    /// are restored from `tile_undo_recorder` before expanding to new tiles and re-rendering the
    /// stroke so overlapping interior areas remain cleanly hollowed without leaving artifacts.
    #[allow(clippy::too_many_arguments)]
    pub fn render_hollow_stroke_points(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        restore_tile_undo: bool,
    ) -> bool {
        self.render_hollow_stroke_points_ex(
            layer_id,
            points,
            color_argb,
            params,
            custom_mask,
            restore_tile_undo,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_hollow_stroke_points_ex(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        restore_tile_undo: bool,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if points.is_empty() {
            return false;
        }
        let Some(surface) = self.brush_surface(layer_id) else {
            return false;
        };
        if surface.layer(&self.layers).is_some_and(|l| l.locked) {
            return false;
        }
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return false;
        }
        let softness = params.softness();
        let sel_info = match surface {
            BrushSurface::Selection => None,
            BrushSurface::Layer(_) => self.active_selection_clip_info(),
        };
        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for p in points {
            if !p.x.is_finite() || !p.y.is_finite() || !p.radius.is_finite() || p.radius <= 0.0 {
                continue;
            }
            let r = p.radius.max(0.5);
            let edge = 3.5f32.max(r * softness);
            let pad = r + edge + 2.0;
            let Some((px0, py0, px1, py1)) =
                clip_canvas_f32_bounds(w, h, p.x - pad, p.y - pad, p.x + pad, p.y + pad)
            else {
                continue;
            };
            let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                w as usize,
                h as usize,
                sel_info,
                px0,
                py0,
                px1,
                py1,
                clipped_rect,
            ) else {
                continue;
            };
            clipped_rect = Some(match clipped_rect {
                Some((rx0, ry0, rx1, ry1)) => {
                    (rx0.min(sx0), ry0.min(sy0), rx1.max(sx1), ry1.max(sy1))
                }
                None => (sx0, sy0, sx1, sy1),
            });
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        self.update_brush_target(layer_id);
        let alpha_lock = surface.layer(&self.layers).is_some_and(|l| l.alpha_lock);
        let extra_mask_slices: Vec<(u32, u32, &[u8])> = assets
            .extra_masks
            .map(|frames| {
                frames
                    .iter()
                    .map(|(fw, fh, data)| (*fw, *fh, data.as_slice()))
                    .collect()
            })
            .unwrap_or_default();
        let extras = params.to_render_extras(
            alpha_lock,
            false,
            assets,
            (!extra_mask_slices.is_empty()).then_some(extra_mask_slices.as_slice()),
        );

        let restored_rect = if restore_tile_undo {
            self.restore_tile_undo_in_place()
        } else {
            None
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);

        let effective_color = apply_flow_to_argb(color_argb, params.flow);
        let ratio = params.hollow_ratio.clamp(0.0, 0.98);
        let inner_points: Vec<StampPoint> = points
            .iter()
            .map(|p| StampPoint {
                radius: (p.radius * ratio).max(0.35),
                ..*p
            })
            .collect();
        let cm = custom_mask.map(|(cw, ch, d)| (*cw, *ch, d.as_slice()));

        let ok = if params.hollow_erase_occluded_parts {
            let sel = surface.clip(&self.selection_mask);
            let erase_extras = BrushRenderExtras {
                alpha_lock,
                ..BrushRenderExtras::default()
            };
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            let pass1 = cpu_brush_draw_points_ex(
                pixels,
                w,
                h,
                points,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                false,
                true,
                cm,
                sel,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &extras,
            );
            let pixels = surface.target(
                &mut self.shared_brush,
                &mut self.layers,
                &mut self.selection_brush,
                self.brush_preview.is_some(),
            );
            let pass2 = cpu_brush_draw_points_ex(
                pixels,
                w,
                h,
                &inner_points,
                0xFFFF_FFFF,
                params.shape,
                params.antialias_level,
                softness,
                true,
                true,
                cm,
                sel,
                false,
                10.0,
                0.6,
                45.0,
                0.0,
                0,
                &erase_extras,
            );
            pass1 || pass2
        } else {
            let bw = (rx1 - rx0) as u32;
            let bh = (ry1 - ry0) as u32;
            let off_x = rx0 as f32;
            let off_y = ry0 as f32;
            let local_outer: Vec<StampPoint> = points
                .iter()
                .map(|p| StampPoint {
                    x: p.x - off_x,
                    y: p.y - off_y,
                    ..*p
                })
                .collect();
            let local_inner: Vec<StampPoint> = inner_points
                .iter()
                .map(|p| StampPoint {
                    x: p.x - off_x,
                    y: p.y - off_y,
                    ..*p
                })
                .collect();
            let sel_sub: Option<Vec<u8>> = surface.clip(&self.selection_mask).map(|mask| {
                let mut sub = vec![0u8; (bw as usize) * (bh as usize)];
                let cw = w as usize;
                let bw_u = bw as usize;
                for ly in 0..(bh as usize) {
                    let gy = ry0 as usize + ly;
                    let src_start = gy * cw + (rx0 as usize);
                    let dst_start = ly * bw_u;
                    sub[dst_start..dst_start + bw_u]
                        .copy_from_slice(&mask[src_start..src_start + bw_u]);
                }
                sub
            });
            let sel_ref = sel_sub.as_deref();
            let mut scratch = vec![0u32; (bw as usize) * (bh as usize)];
            let scratch_extras = BrushRenderExtras {
                blend_mode: 0,
                alpha_lock: false,
                masked_brush: extras.masked_brush,
                pattern: extras.pattern.map(|mut p| {
                    p.offset_x += off_x;
                    p.offset_y += off_y;
                    p
                }),
                rgba_tip: extras.rgba_tip,
                extra_masks: extras.extra_masks,
                frame_selection_mode: extras.frame_selection_mode,
            };
            let pass1 = cpu_brush_draw_points_ex(
                &mut scratch,
                bw,
                bh,
                &local_outer,
                effective_color,
                params.shape,
                params.antialias_level,
                softness,
                false,
                true,
                cm,
                sel_ref,
                params.screentone_enabled,
                params.screentone_spacing,
                params.screentone_dot_size,
                params.screentone_rotation,
                params.screentone_softness,
                params.screentone_shape,
                &scratch_extras,
            );
            let default_extras = BrushRenderExtras::default();
            let _ = cpu_brush_draw_points_ex(
                &mut scratch,
                bw,
                bh,
                &local_inner,
                0xFFFF_FFFF,
                params.shape,
                params.antialias_level,
                softness,
                true,
                true,
                cm,
                None,
                false,
                10.0,
                0.6,
                45.0,
                0.0,
                0,
                &default_extras,
            );
            if pass1 {
                let mut pixels = surface.target(
                    &mut self.shared_brush,
                    &mut self.layers,
                    &mut self.selection_brush,
                    self.brush_preview.is_some(),
                );
                let cw = w as usize;
                let bw_u = bw as usize;
                for ly in 0..(bh as usize) {
                    let gy = ry0 as usize + ly;
                    let row_dst = gy * cw + (rx0 as usize);
                    let row_src = ly * bw_u;
                    let row = pixels.row(gy, cw);
                    for lx in 0..bw_u {
                        let s = scratch[row_src + lx];
                        let sa = (s >> 24) & 0xff;
                        if sa != 0 {
                            let dst_idx = row_dst + lx;
                            row[rx0 as usize + lx] = blend_brush_pixel(
                                row[rx0 as usize + lx],
                                s,
                                (sa as f32) / 255.0,
                                extras.blend_mode,
                                dst_idx,
                                alpha_lock,
                            );
                        }
                    }
                }
            }
            pass1
        };

        let (mut dirty_x0, mut dirty_y0, mut dirty_x1, mut dirty_y1) = (rx0, ry0, rx1, ry1);
        if let Some((tx0, ty0, tx1, ty1)) = restored_rect {
            if tx0 < tx1 && ty0 < ty1 {
                dirty_x0 = dirty_x0.min(tx0);
                dirty_y0 = dirty_y0.min(ty0);
                dirty_x1 = dirty_x1.max(tx1);
                dirty_y1 = dirty_y1.max(ty1);
            }
        }
        let BrushSurface::Layer(idx) = surface else {
            self.sync_selection_brush((dirty_x0, dirty_y0, dirty_x1, dirty_y1));
            return ok;
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if params.hollow_erase_occluded_parts {
            self.layers[idx].content_bbox_dirty = true;
        } else if !alpha_lock && (effective_color >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, dirty_x0, dirty_y0, dirty_x1, dirty_y1, true);
        ok
    }

    /// Convenience helper for single-shot tools (`CurvePen`, `Shape`, `PerspectivePen`, `Shift+Click`):
    /// dispatches to hollow two-pass rendering when hollow stroke is active, otherwise regular `draw_brush_points`.
    pub fn draw_brush_points_with_hollow(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
    ) -> bool {
        self.draw_brush_points_with_hollow_ex(
            layer_id,
            points,
            color_argb,
            params,
            erase,
            custom_mask,
            BrushRenderAssets::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_brush_points_with_hollow_ex(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if params.is_hollow_active(erase) {
            self.render_hollow_stroke_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                custom_mask,
                false,
                assets,
            )
        } else {
            self.draw_brush_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                erase,
                custom_mask,
                assets,
            )
        }
    }

    pub fn draw_spray_particles(
        &mut self,
        layer_id: &str,
        points: Vec<f32>,
        color_argb: u32,
        softness: f32,
        erase: bool,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        if self.layers[idx].locked || points.len() < 4 {
            return false;
        }
        let alpha_lock = self.layers[idx].alpha_lock;
        let soft = softness.clamp(0.0, 1.0);
        let w = self.width;
        let h = self.height;
        let sel_info = self.active_selection_clip_info();
        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for chunk in points.chunks_exact(4) {
            let (px, py, raw_r) = (chunk[0], chunk[1], chunk[2]);
            if px.is_finite() && py.is_finite() && raw_r.is_finite() && raw_r > 0.0 {
                let pr = raw_r.max(0.5);
                let edge = 3.5f32.max(pr * soft);
                let pad = pr + edge + 2.0;
                let Some((px0, py0, px1, py1)) =
                    clip_canvas_f32_bounds(w, h, px - pad, py - pad, px + pad, py + pad)
                else {
                    continue;
                };
                let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                    w as usize,
                    h as usize,
                    sel_info,
                    px0,
                    py0,
                    px1,
                    py1,
                    clipped_rect,
                ) else {
                    continue;
                };
                clipped_rect = Some(match clipped_rect {
                    Some((rx0, ry0, rx1, ry1)) => {
                        (rx0.min(sx0), ry0.min(sy0), rx1.max(sx1), ry1.max(sy1))
                    }
                    None => (sx0, sy0, sx1, sy1),
                });
            }
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);
        let sel = self.selection_mask.as_deref().map(|m| m.as_slice());
        let ok = {
            let pixels = self.layers[idx].pixels_mut_raw();
            cpu_brush_draw_spray_ex(
                pixels, w, h, &points, color_argb, 0, 1, softness, erase, true, sel, 0, alpha_lock,
            )
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !erase && !alpha_lock && (color_argb >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }

    /// Draw halftone screentone airbrush dabs using the stroke's tile-backed 16-bit intensity buffer.
    pub fn draw_spray_halftone(
        &mut self,
        layer_id: &str,
        points: Vec<f32>,
        color_argb: u32,
        params: misa_rin_engine::api::spray_scatter::SprayHalftoneParams,
        erase: bool,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        if self.layers[idx].locked || points.len() < 4 {
            return false;
        }
        let alpha_lock = self.layers[idx].alpha_lock;
        let w = self.width;
        let h = self.height;
        let sel_info = self.active_selection_clip_info();
        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for chunk in points.chunks_exact(4) {
            let (px, py, raw_r) = (chunk[0], chunk[1], chunk[2]);
            if px.is_finite() && py.is_finite() && raw_r.is_finite() && raw_r > 0.0 {
                let pad = raw_r.max(0.5) + 2.0;
                let Some((px0, py0, px1, py1)) =
                    clip_canvas_f32_bounds(w, h, px - pad, py - pad, px + pad, py + pad)
                else {
                    continue;
                };
                let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                    w as usize,
                    h as usize,
                    sel_info,
                    px0,
                    py0,
                    px1,
                    py1,
                    clipped_rect,
                ) else {
                    continue;
                };
                clipped_rect = Some(match clipped_rect {
                    Some((rx0, ry0, rx1, ry1)) => {
                        (rx0.min(sx0), ry0.min(sy0), rx1.max(sx1), ry1.max(sy1))
                    }
                    None => (sx0, sy0, sx1, sy1),
                });
            }
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);
        let sel = self.selection_mask.as_deref().map(|m| m.as_slice());
        let ok = if self
            .tile_undo_recorder
            .as_ref()
            .is_some_and(|rec| rec.layer_id == layer_id && rec.width == w && rec.height == h)
        {
            let rec = self.tile_undo_recorder.as_mut().unwrap();
            rec.ensure_wash_alpha16_tiles();
            let pixels = self.layers[idx].pixels_mut_raw();
            misa_rin_engine::api::spray_scatter::cpu_brush_draw_spray_halftone_ex(
                pixels, w, h, &points, color_argb, params, erase, sel, alpha_lock, rec,
            )
        } else {
            let pixels = self.layers[idx].pixels_mut_raw();
            let mut flat = misa_rin_engine::cpu_brush::FlatBrushWashStore::from_pixels(pixels, w, h);
            misa_rin_engine::api::spray_scatter::cpu_brush_draw_spray_halftone_ex(
                pixels, w, h, &points, color_argb, params, erase, sel, alpha_lock, &mut flat,
            )
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !erase && !alpha_lock && (color_argb >> 24) != 0 {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }

    /// Draw multi-variant scatter particles (Circle or Botanical Leaf) with per-particle rotation,
    /// aspect ratio, opacity, and color jitter.
    pub fn draw_scatter_particles(
        &mut self,
        layer_id: &str,
        particles: &[misa_rin_engine::api::spray_scatter::ScatterParticle],
        kind: misa_rin_engine::api::spray_scatter::ScatterTextureKind,
        erase: bool,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        if self.layers[idx].locked || particles.is_empty() {
            return false;
        }
        let alpha_lock = self.layers[idx].alpha_lock;
        let w = self.width;
        let h = self.height;
        let sel_info = self.active_selection_clip_info();
        let mut clipped_rect: Option<(i32, i32, i32, i32)> = None;
        for p in particles {
            if p.x.is_finite() && p.y.is_finite() && p.radius.is_finite() && p.radius > 0.0 {
                let pad = p.radius.max(0.5) + 2.0;
                let Some((px0, py0, px1, py1)) =
                    clip_canvas_f32_bounds(w, h, p.x - pad, p.y - pad, p.x + pad, p.y + pad)
                else {
                    continue;
                };
                let Some((sx0, sy0, sx1, sy1)) = Self::clip_rect_to_selection_info(
                    w as usize,
                    h as usize,
                    sel_info,
                    px0,
                    py0,
                    px1,
                    py1,
                    clipped_rect,
                ) else {
                    continue;
                };
                clipped_rect = Some(match clipped_rect {
                    Some((rx0, ry0, rx1, ry1)) => {
                        (rx0.min(sx0), ry0.min(sy0), rx1.max(sx1), ry1.max(sy1))
                    }
                    None => (sx0, sy0, sx1, sy1),
                });
            }
        }
        let Some((rx0, ry0, rx1, ry1)) = clipped_rect else {
            return false;
        };
        self.record_tile_undo_rect(layer_id, rx0, ry0, rx1, ry1);
        let sel = self.selection_mask.as_deref().map(|m| m.as_slice());
        let ok = {
            let pixels = self.layers[idx].pixels_mut_raw();
            misa_rin_engine::api::spray_scatter::cpu_brush_draw_scatter_ex(
                pixels, w, h, particles, kind, erase, sel, alpha_lock,
            )
        };
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if !erase && !alpha_lock {
            self.layers[idx].expand_content_bbox(rx0, ry0, rx1, ry1, w, h);
        }
        self.mark_layer_changed_rect(layer_id, rx0, ry0, rx1, ry1, true);
        ok
    }

    /// Execute solid bucket fill using `misa_rin_engine::api::bucket_fill::flood_fill_patch_with_pattern`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_bucket_fill(
        &mut self,
        start_x: i32,
        start_y: i32,
        fill_color_argb: u32,
        tolerance: i32,
        fill_gap: i32,
        antialias_level: i32,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
        history_limit: usize,
    ) -> bool {
        self.apply_bucket_fill_with_pattern(
            start_x,
            start_y,
            fill_color_argb,
            tolerance,
            fill_gap,
            antialias_level,
            sample_all_layers,
            contiguous,
            swallow_color_line,
            swallow_mode,
            BucketPattern::SOLID,
            history_limit,
        )
    }

    /// Execute bucket fill with an optional procedural texture pattern (Solid / Screentone / MangaGrid).
    #[allow(clippy::too_many_arguments)]
    pub fn apply_bucket_fill_with_pattern(
        &mut self,
        start_x: i32,
        start_y: i32,
        fill_color_argb: u32,
        tolerance: i32,
        fill_gap: i32,
        antialias_level: i32,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
        pattern: BucketPattern,
        history_limit: usize,
    ) -> bool {
        let Some(idx) = self.selected_layer_index() else {
            return false;
        };
        if self.layers[idx].locked {
            return false;
        }
        let is_3d_layer = self.layers[idx].scene_3d.is_some();
        let layer_id = self.layers[idx].id.clone();
        if is_3d_layer {
            if self.layers[idx]
                .scene_3d
                .as_ref()
                .is_some_and(|s| s.missing_asset || s.asset.is_none())
            {
                return false;
            }
        }
        let swallow_colors = if swallow_color_line {
            Some(match swallow_mode {
                SwallowColorLineMode::All => vec![0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF],
                SwallowColorLineMode::Red => vec![0xFFFF_0000],
                SwallowColorLineMode::Green => vec![0xFF00_FF00],
                SwallowColorLineMode::Blue => vec![0xFF00_00FF],
            })
        } else {
            None
        };

        // 3D 图层无 2D 选区时，直接在 UV 自绘贴图空间执行泛洪填充，
        // 让整颗模型（正面/侧面/背面/耳朵/脖子）零接缝全覆盖换肤，且避免被 3D 光照阴影打断。
        if is_3d_layer && self.selection_mask.is_none() {
            let doc_w = self.width;
            let doc_h = self.height;
            if start_x < 0 || start_y < 0 || (start_x as u32) >= doc_w || (start_y as u32) >= doc_h
            {
                return false;
            }
            let uv_fill_prep = {
                let Some(s3d) = self.layers[idx].scene_3d.as_deref_mut() else {
                    return false;
                };
                if s3d
                    .gbuffer
                    .as_ref()
                    .is_none_or(|g| g.surface.primitives.is_empty())
                {
                    let _ = s3d.render_full(doc_w, doc_h);
                }
                let Some(gb) = s3d.gbuffer.as_ref() else {
                    return false;
                };
                let hit_uv = gb.get(start_x as u32, start_y as u32).and_then(|g| {
                    if g.hit == 0 {
                        return None;
                    }
                    if g.is_outline == 0 {
                        return Some((g.u, g.v));
                    }
                    // 恰好点在描边像素上：在 3x3 邻域找最近的模型表面像素
                    let mut best: Option<(i32, f32, f32)> = None;
                    for dy in -1..=1i32 {
                        for dx in -1..=1i32 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = start_x + dx;
                            let ny = start_y + dy;
                            if nx < 0 || ny < 0 {
                                continue;
                            }
                            if let Some(ng) = gb.get(nx as u32, ny as u32) {
                                if ng.hit != 0 && ng.is_outline == 0 {
                                    let dist2 = dx * dx + dy * dy;
                                    if best.is_none_or(|(bd, _, _)| dist2 < bd) {
                                        best = Some((dist2, ng.u, ng.v));
                                    }
                                }
                            }
                        }
                    }
                    best.map(|(_, u, v)| (u, v))
                });
                let Some((hit_u, hit_v)) = hit_uv else {
                    return false;
                };
                let Some(sub_idx) = s3d.active_sublayer_index() else {
                    return false;
                };
                let paint_w = s3d.paint_width;
                let paint_h = s3d.paint_height;
                if paint_w == 0 || paint_h == 0 {
                    return false;
                }
                // 与 scene3d::sample_argb_bilinear_premul 完全一致的 UV 坐标换算
                let uu = hit_u.rem_euclid(1.0);
                let vv = hit_v.rem_euclid(1.0);
                let uv_x = (uu * (paint_w - 1).max(1) as f32)
                    .round()
                    .clamp(0.0, (paint_w - 1) as f32) as i32;
                let uv_y = (vv * (paint_h - 1).max(1) as f32)
                    .round()
                    .clamp(0.0, (paint_h - 1) as f32) as i32;
                let sublayer_pixels = (*s3d.paint_layers[sub_idx].pixels).clone();
                let sample_pixels = if sample_all_layers {
                    Some((*s3d.composited_paint).clone())
                } else {
                    None
                };
                (
                    sub_idx,
                    paint_w,
                    paint_h,
                    uv_x,
                    uv_y,
                    sublayer_pixels,
                    sample_pixels,
                )
            };

            let (sub_idx, paint_w, paint_h, uv_x, uv_y, sublayer_pixels, sample_pixels) =
                uv_fill_prep;
            let patch = flood_fill_patch_with_pattern(
                paint_w as i32,
                paint_h as i32,
                sublayer_pixels,
                sample_pixels,
                uv_x,
                uv_y,
                fill_color_argb,
                None,
                contiguous,
                tolerance.clamp(0, 255),
                fill_gap.clamp(0, 64),
                None,
                swallow_colors,
                antialias_level.clamp(0, 9),
                pattern,
            );
            if patch.width <= 0 || patch.height <= 0 || patch.pixels.is_empty() {
                return false;
            }
            let alpha_lock = self.layers[idx].alpha_lock;
            let pw = paint_w as usize;
            let ph = paint_h as usize;
            if alpha_lock {
                let cur_uv = self.layers[idx]
                    .scene_3d
                    .as_deref()
                    .map(|s| s.paint_layers[sub_idx].pixels.as_slice())
                    .unwrap_or(&[]);
                let mut would_change = false;
                'alpha_check: for py in 0..patch.height as usize {
                    let cy = patch.top + py as i32;
                    if cy < 0 || cy >= ph as i32 {
                        continue;
                    }
                    for px in 0..patch.width as usize {
                        let cx = patch.left + px as i32;
                        if cx < 0 || cx >= pw as i32 {
                            continue;
                        }
                        let di = (cy as usize) * pw + (cx as usize);
                        let dst = cur_uv[di];
                        let dst_a = dst & 0xFF00_0000;
                        if dst_a == 0 {
                            continue;
                        }
                        let src = patch.pixels[py * (patch.width as usize) + px];
                        let next = if (src >> 24) == 0 {
                            dst
                        } else {
                            dst_a | (src & 0x00FF_FFFF)
                        };
                        if next != dst {
                            would_change = true;
                            break 'alpha_check;
                        }
                    }
                }
                if !would_change {
                    return false;
                }
            }

            self.push_undo(history_limit);
            if let Some(s3d) = self.layers[idx].scene_3d.as_deref_mut() {
                let dst_uv = Arc::make_mut(&mut s3d.paint_layers[sub_idx].pixels);
                for py in 0..patch.height as usize {
                    let cy = patch.top + py as i32;
                    if cy < 0 || cy >= ph as i32 {
                        continue;
                    }
                    for px in 0..patch.width as usize {
                        let cx = patch.left + px as i32;
                        if cx < 0 || cx >= pw as i32 {
                            continue;
                        }
                        let di = (cy as usize) * pw + (cx as usize);
                        let src = patch.pixels[py * (patch.width as usize) + px];
                        if alpha_lock {
                            let dst_a = dst_uv[di] & 0xFF00_0000;
                            if dst_a == 0 {
                                continue;
                            }
                            if (src >> 24) != 0 {
                                dst_uv[di] = dst_a | (src & 0x00FF_FFFF);
                            }
                        } else {
                            dst_uv[di] = src;
                        }
                    }
                }
            }
            self.layers[idx].overflow = None;
            return self.recomposite_3d_layer_paint(&layer_id, true);
        }

        let sample_pixels = if sample_all_layers {
            Some(self.composite_argb())
        } else if is_3d_layer {
            // 3D 图层在存在 2D 选区时走代理投影路径，基于激活自绘子层的无光照投影判定边界
            let w = self.width;
            let h = self.height;
            let mut unlit = vec![0u32; (w as usize).saturating_mul(h as usize)];
            if let Some(s3d) = self.layers[idx].scene_3d.as_deref_mut() {
                if s3d
                    .gbuffer
                    .as_ref()
                    .is_none_or(|g| g.surface.primitives.is_empty())
                {
                    let _ = s3d.render_full(w, h);
                }
                if let (Some(gb), Some(sub_idx)) =
                    (s3d.gbuffer.as_ref(), s3d.active_sublayer_index())
                {
                    project_paint_sublayer_unlit_to_canvas(
                        gb,
                        s3d.paint_layers[sub_idx].pixels.as_slice(),
                        s3d.paint_width,
                        s3d.paint_height,
                        &mut unlit,
                    );
                }
            }
            Some(unlit)
        } else {
            None
        };

        let is_erase = (fill_color_argb >> 24) == 0;
        let alpha_lock = self.layers[idx].alpha_lock;
        if alpha_lock && is_erase {
            return false;
        }
        if is_3d_layer {
            let mode = if is_erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        }

        let patch = flood_fill_patch_with_pattern(
            self.width as i32,
            self.height as i32,
            (*self.layers[idx].pixels).clone(),
            sample_pixels,
            start_x,
            start_y,
            fill_color_argb,
            None,
            contiguous,
            tolerance.clamp(0, 255),
            fill_gap.clamp(0, 64),
            self.selection_mask.as_deref().map(|m| m.to_vec()),
            swallow_colors,
            antialias_level.clamp(0, 9),
            pattern,
        );
        if patch.width <= 0 || patch.height <= 0 || patch.pixels.is_empty() {
            if is_3d_layer {
                self.cancel_3d_stroke_proxy(&layer_id);
            }
            return false;
        }
        let w = self.width as usize;
        let selection = self
            .selection_mask
            .as_deref()
            .filter(|mask| mask.len() == self.layers[idx].pixels.len());
        if alpha_lock {
            let cur_pixels = self.layers[idx].pixels.as_slice();
            let mut would_change = false;
            'alpha_check: for py in 0..patch.height as usize {
                let cy = patch.top + py as i32;
                if cy < 0 || cy >= self.height as i32 {
                    continue;
                }
                for px in 0..patch.width as usize {
                    let cx = patch.left + px as i32;
                    if cx < 0 || cx >= self.width as i32 {
                        continue;
                    }
                    let i = cy as usize * w + cx as usize;
                    let dst = cur_pixels[i];
                    let dst_a = dst & 0xFF00_0000;
                    if dst_a == 0 {
                        continue;
                    }
                    let src = patch.pixels[py * patch.width as usize + px];
                    let locked = if (src >> 24) == 0 {
                        dst
                    } else {
                        dst_a | (src & 0x00FF_FFFF)
                    };
                    let next = match selection {
                        Some(mask) => mix_selected_argb(dst, locked, mask[i]),
                        None => locked,
                    };
                    if next != dst {
                        would_change = true;
                        break 'alpha_check;
                    }
                }
            }
            if !would_change {
                if is_3d_layer {
                    self.cancel_3d_stroke_proxy(&layer_id);
                }
                return false;
            }
        }
        let preserve_ink = !is_3d_layer && self.layers[idx].transform_source.is_some();
        if preserve_ink {
            self.begin_tile_undo(&layer_id, history_limit);
            self.record_tile_undo_rect(
                &layer_id,
                patch.left,
                patch.top,
                patch.left + patch.width,
                patch.top + patch.height,
            );
            if contiguous
                && pattern.is_solid()
                && !sample_all_layers
                && !alpha_lock
                && !swallow_color_line
                && fill_gap == 0
                && antialias_level == 0
                && self.selection_mask.is_none()
                && let Some(rec) = &mut self.tile_undo_recorder
            {
                rec.capture.flood_from = self.layers[idx]
                    .pixels
                    .get(start_y as usize * w + start_x as usize)
                    .copied();
            }
        } else if !is_3d_layer {
            self.push_undo(history_limit);
        }
        let dst_pixels = self.layers[idx].pixels_mut();
        // Flood connectivity uses nonzero membership. Apply coverage once,
        // after any expansion or antialiasing of the fill.
        let selection = self
            .selection_mask
            .as_deref()
            .filter(|mask| mask.len() == dst_pixels.len());
        for py in 0..patch.height as usize {
            let cy = patch.top + py as i32;
            if cy < 0 || cy >= self.height as i32 {
                continue;
            }
            for px in 0..patch.width as usize {
                let cx = patch.left + px as i32;
                if cx < 0 || cx >= self.width as i32 {
                    continue;
                }
                let i = cy as usize * w + cx as usize;
                let fill = patch.pixels[py * patch.width as usize + px];
                let fill = if alpha_lock {
                    let dst = dst_pixels[i];
                    let dst_a = dst & 0xFF00_0000;
                    if dst_a == 0 || (fill >> 24) == 0 {
                        dst
                    } else {
                        dst_a | (fill & 0x00FF_FFFF)
                    }
                } else {
                    fill
                };
                dst_pixels[i] = match selection {
                    Some(mask) => mix_selected_argb(dst_pixels[i], fill, mask[i]),
                    None => fill,
                };
            }
        }
        if is_3d_layer {
            let px0 = patch.left.max(0) as u32;
            let py0 = patch.top.max(0) as u32;
            let px1 = (patch.left + patch.width).clamp(0, self.width as i32) as u32;
            let py1 = (patch.top + patch.height).clamp(0, self.height as i32) as u32;
            let dirty = if px0 < px1 && py0 < py1 {
                Some((px0, py0, px1 - px0, py1 - py0))
            } else {
                None
            };
            return self.commit_3d_stroke_proxy(&layer_id, dirty, history_limit);
        }
        if preserve_ink {
            self.commit_tile_undo(history_limit);
        }
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        self.mark_changed_rect(
            patch.left,
            patch.top,
            patch.left + patch.width,
            patch.top + patch.height,
            true,
        );
        true
    }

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

    /// Draw a shape (`rectangle` / `ellipse` / `triangle` / `line`, filled or stroked).
    #[allow(clippy::too_many_arguments)]
    pub fn apply_shape(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
        start: Point2,
        end: Point2,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        shift_constrained: bool,
        history_limit: usize,
    ) -> bool {
        let Some((layer_id, is_3d_layer, missing_3d)) = self
            .selected_layer()
            .filter(|l| !l.locked && l.text.is_none())
            .map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        let creative_variant = match variant {
            ShapeVariant::Rectangle => ShapeToolVariant::Rectangle,
            ShapeVariant::Ellipse => ShapeToolVariant::Ellipse,
            ShapeVariant::Triangle => ShapeToolVariant::Triangle,
            ShapeVariant::Line => ShapeToolVariant::Line,
        };
        let effective_end = if shift_constrained {
            ShapeGenerator::apply_shift_constraint(start, end, creative_variant)
        } else {
            end
        };
        let check_pts =
            ShapeGenerator::build_stroke_points(start, effective_end, creative_variant, false);
        if check_pts.len() < 2 {
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        if filled && variant != ShapeVariant::Line {
            let poly =
                ShapeGenerator::build_fill_polygon(start, effective_end, creative_variant, false);
            if poly.len() >= 3 {
                let mut verts = Vec::with_capacity(poly.len() * 2);
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for p in poly {
                    min_x = min_x.min(p.x);
                    min_y = min_y.min(p.y);
                    max_x = max_x.max(p.x);
                    max_y = max_y.max(p.y);
                    verts.push(p.x as f32);
                    verts.push(p.y as f32);
                }
                if let Some(idx) = self.layer_index(&layer_id) {
                    let pad = (stroke_width * 0.5).ceil() as i32 + 4;
                    let clipped = if min_x <= max_x && min_y <= max_y {
                        self.clip_rect_to_active_selection(
                            min_x.floor() as i32 - pad,
                            min_y.floor() as i32 - pad,
                            max_x.ceil() as i32 + pad + 1,
                            max_y.ceil() as i32 + pad + 1,
                        )
                    } else {
                        None
                    };
                    let Some((ux0, uy0, ux1, uy1)) = clipped else {
                        if is_3d_layer {
                            self.cancel_3d_stroke_proxy(&layer_id);
                        } else {
                            self.tile_undo_recorder = None;
                        }
                        return false;
                    };
                    if !is_3d_layer {
                        self.record_tile_undo_rect(&layer_id, ux0, uy0, ux1, uy1);
                    }
                    let w = self.width;
                    let h = self.height;
                    let (sel_ptr, sel_len) = match self.selection_mask.as_deref() {
                        Some(mask) => (mask.as_ptr(), mask.len()),
                        None => (std::ptr::null(), 0),
                    };
                    let ok = {
                        let pixels = self.layers[idx].pixels_mut();
                        cpu_brush_fill_polygon(
                            pixels.as_mut_ptr(),
                            pixels.len(),
                            w,
                            h,
                            verts.as_ptr(),
                            verts.len(),
                            (stroke_width * 0.5).max(0.5) as f32,
                            color_argb,
                            preset.antialias_level.clamp(0, 9) as u32,
                            (1.0 - preset.hardness).clamp(0.0, 1.0) as f32,
                            u8::from(erase),
                            sel_ptr,
                            sel_len,
                        ) != 0
                    };
                    if is_3d_layer {
                        if ok {
                            return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
                        } else {
                            self.cancel_3d_stroke_proxy(&layer_id);
                            return false;
                        }
                    }
                    self.layers[idx].overflow = None;
                    self.layers[idx].thumb_dirty = true;
                    if ok {
                        let _ = self.commit_tile_undo(history_limit);
                        self.mark_layer_changed_rect(&layer_id, ux0, uy0, ux1, uy1, true);
                    } else {
                        self.tile_undo_recorder = None;
                    }
                    return ok;
                }
            }
        }
        let max_seg = (stroke_width * 0.5).clamp(2.0, 6.0);
        let pts = ShapeGenerator::densify_polyline(&check_pts, max_seg);
        let radius = (stroke_width * 0.5).max(0.5) as f32;
        let params = BrushDrawParams::from_preset(preset);
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        for (i, seg) in pts.windows(2).enumerate() {
            if params.scatter == 0. {
                self.record_ink_segment(&layer_id, seg[0], seg[1], radius, radius, None);
            }
            cpu_brush_sample_segment_points_with_residual(
                &mut batch,
                seg[0].x as f32,
                seg[0].y as f32,
                seg[1].x as f32,
                seg[1].y as f32,
                radius,
                radius,
                params.shape,
                i == 0,
                params.random_rotation,
                params.smooth_rotation,
                (i as u32).wrapping_add(1),
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                None,
                &mut residual,
            );
        }
        let drew =
            self.draw_brush_points_with_hollow(&layer_id, &batch, color_argb, params, erase, None);
        if is_3d_layer {
            if drew {
                return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
            } else {
                self.cancel_3d_stroke_proxy(&layer_id);
                return false;
            }
        }
        self.commit_tile_undo(history_limit) && drew
    }

    /// Stroke the active CurvePenPath onto the selected layer.
    pub fn commit_curve_pen(
        &mut self,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if self.curve_pen.len() < 2 {
            self.curve_pen.clear();
            return false;
        }
        let Some((layer_id, is_3d_layer, missing_3d)) =
            self.selected_layer().filter(|l| !l.locked).map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        let bounds = CanvasBounds::new(self.width as f64, self.height as f64);
        let sampled = self.curve_pen.sample_path(Some(bounds));
        if sampled.len() < 2 {
            self.curve_pen.clear();
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        let base_r = (stroke_width * 0.5).max(0.5);
        let params = BrushDrawParams::from_preset(preset);
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        for (i, pair) in sampled.windows(2).enumerate() {
            let r0 = (base_r * pair[0].pressure.clamp(0.0, 1.0)).max(0.02) as f32;
            let r1 = (base_r * pair[1].pressure.clamp(0.0, 1.0)).max(0.02) as f32;
            if params.scatter == 0. {
                self.record_ink_segment(
                    &layer_id,
                    pair[0].position,
                    pair[1].position,
                    r0,
                    r1,
                    None,
                );
            }
            cpu_brush_sample_segment_points_with_residual(
                &mut batch,
                pair[0].position.x as f32,
                pair[0].position.y as f32,
                pair[1].position.x as f32,
                pair[1].position.y as f32,
                r0,
                r1,
                params.shape,
                i == 0,
                params.random_rotation,
                params.smooth_rotation,
                (i as u32).wrapping_add(1),
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                None,
                &mut residual,
            );
        }
        let drew =
            self.draw_brush_points_with_hollow(&layer_id, &batch, color_argb, params, erase, None);
        self.curve_pen.clear();
        if is_3d_layer {
            if drew {
                return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
            } else {
                self.cancel_3d_stroke_proxy(&layer_id);
                return false;
            }
        }
        self.commit_tile_undo(history_limit) && drew
    }

    /// Stroke the active Photoshop-style VectorPen cubic Bézier path onto the selected layer.
    pub fn stroke_vector_pen_path(
        &mut self,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if self.vector_pen.anchors.len() < 2 {
            return false;
        }
        let step = (stroke_width * 0.25).clamp(1.0, 3.0);
        let pts = self.vector_pen.sample_path_points(step);
        self.stroke_polyline_points(&pts, stroke_width, color_argb, preset, erase, history_limit)
    }

    /// Stroke an arbitrary sampled polyline onto the selected layer (shared by VectorPen and Actions replay).
    pub fn stroke_polyline_points(
        &mut self,
        pts: &[Point2],
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if pts.len() < 2 {
            return false;
        }
        let Some((layer_id, is_3d_layer, missing_3d)) = self
            .selected_layer()
            .filter(|l| !l.locked && l.text.is_none())
            .map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        let radius = (stroke_width * 0.5).max(0.5) as f32;
        let params = BrushDrawParams::from_preset(preset);
        let mut batch = Vec::new();
        let mut residual = 0.0f32;
        for (i, seg) in pts.windows(2).enumerate() {
            if params.scatter == 0. {
                self.record_ink_segment(&layer_id, seg[0], seg[1], radius, radius, None);
            }
            cpu_brush_sample_segment_points_with_residual(
                &mut batch,
                seg[0].x as f32,
                seg[0].y as f32,
                seg[1].x as f32,
                seg[1].y as f32,
                radius,
                radius,
                params.shape,
                i == 0,
                params.random_rotation,
                params.smooth_rotation,
                (i as u32).wrapping_add(1),
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                None,
                &mut residual,
            );
        }
        let drew =
            self.draw_brush_points_with_hollow(&layer_id, &batch, color_argb, params, erase, None);
        if is_3d_layer {
            if drew {
                return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
            } else {
                self.cancel_3d_stroke_proxy(&layer_id);
                return false;
            }
        }
        self.commit_tile_undo(history_limit) && drew
    }

    /// Fill the active Photoshop-style VectorPen cubic Bézier path onto the selected layer.
    pub fn fill_vector_pen_path(
        &mut self,
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if self.vector_pen.anchors.len() < 3 {
            return false;
        }
        let mut temp = self.vector_pen.clone();
        temp.closed = true;
        let poly = temp.sample_path_points(1.5);
        self.fill_polygon_points(
            &poly,
            stroke_width,
            color_argb,
            preset,
            erase,
            history_limit,
        )
    }

    /// Fill an arbitrary sampled polygon onto the selected layer (shared by VectorPen and Actions replay).
    pub fn fill_polygon_points(
        &mut self,
        poly: &[Point2],
        stroke_width: f64,
        color_argb: u32,
        preset: &BrushPreset,
        erase: bool,
        history_limit: usize,
    ) -> bool {
        if poly.len() < 3 {
            return false;
        }
        let Some((layer_id, is_3d_layer, missing_3d)) = self
            .selected_layer()
            .filter(|l| !l.locked && l.text.is_none())
            .map(|l| {
                (
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                )
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }
        if is_3d_layer {
            let mode = if erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        } else {
            self.begin_tile_undo(&layer_id, history_limit);
        }
        let mut verts = Vec::with_capacity(poly.len() * 2);
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in poly {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
            verts.push(p.x as f32);
            verts.push(p.y as f32);
        }
        if let Some(idx) = self.layer_index(&layer_id) {
            let pad = (stroke_width * 0.5).ceil() as i32 + 4;
            let clipped = if min_x <= max_x && min_y <= max_y {
                self.clip_rect_to_active_selection(
                    min_x.floor() as i32 - pad,
                    min_y.floor() as i32 - pad,
                    max_x.ceil() as i32 + pad + 1,
                    max_y.ceil() as i32 + pad + 1,
                )
            } else {
                None
            };
            let Some((ux0, uy0, ux1, uy1)) = clipped else {
                if is_3d_layer {
                    self.cancel_3d_stroke_proxy(&layer_id);
                } else {
                    self.tile_undo_recorder = None;
                }
                return false;
            };
            if !is_3d_layer {
                self.record_tile_undo_rect(&layer_id, ux0, uy0, ux1, uy1);
            }
            let w = self.width;
            let h = self.height;
            let (sel_ptr, sel_len) = match self.selection_mask.as_deref() {
                Some(mask) => (mask.as_ptr(), mask.len()),
                None => (std::ptr::null(), 0),
            };
            let ok = {
                let pixels = self.layers[idx].pixels_mut();
                cpu_brush_fill_polygon(
                    pixels.as_mut_ptr(),
                    pixels.len(),
                    w,
                    h,
                    verts.as_ptr(),
                    verts.len(),
                    (stroke_width * 0.5).max(0.5) as f32,
                    color_argb,
                    preset.antialias_level.clamp(0, 9) as u32,
                    (1.0 - preset.hardness).clamp(0.0, 1.0) as f32,
                    u8::from(erase),
                    sel_ptr,
                    sel_len,
                ) != 0
            };
            if is_3d_layer {
                if ok {
                    return self.commit_3d_stroke_proxy(&layer_id, None, history_limit);
                } else {
                    self.cancel_3d_stroke_proxy(&layer_id);
                    return false;
                }
            }
            self.layers[idx].overflow = None;
            self.layers[idx].thumb_dirty = true;
            if ok {
                let _ = self.commit_tile_undo(history_limit);
                self.mark_layer_changed_rect(&layer_id, ux0, uy0, ux1, uy1, true);
            } else {
                self.tile_undo_recorder = None;
            }
            return ok;
        }
        self.tile_undo_recorder = None;
        false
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
    pub(crate) fn copy_selected_region(&self) -> Option<CopiedSelection> {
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

    fn selection_preview_region(&self) -> Option<(u32, u32, u32, u32)> {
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

    fn selection_contours(&self) -> Arc<SelectionContours> {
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

        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in points {
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
        let y0 = (min_y.floor() as i32).clamp(0, h as i32 - 1) as usize;
        let y1 = (max_y.ceil() as i32).clamp(0, h as i32 - 1) as usize;
        let mut any = false;
        polygon_spans(points, y0..=y1, |y, a, b| {
            let x_start = a.floor().max(0.0) as i32;
            let x_end = b.ceil().min(w as f64 - 1.0) as i32;
            if x_start <= x_end {
                let row = y * w;
                mask[row + x_start as usize..=row + x_end as usize].fill(255);
                any = true;
            }
        });

        if any || additive {
            self.set_selection_mask_owned(Some(mask));
        } else {
            self.set_selection_mask_owned(None);
        }
        self.mark_overlay_changed();
        any
    }

    // -------------------------------------------------------------------------
    // All 12 Layer Filters & Color Range (live preview + commit/cancel)
    // -------------------------------------------------------------------------

    fn ink_source(&self, pixels: &Arc<Vec<u32>>) -> Arc<Vec<u32>> {
        self.softened_layers
            .iter()
            .rev()
            .find(|s| s.output.as_ptr() == Arc::as_ptr(pixels))
            .and_then(|s| s.input.upgrade())
            .unwrap_or_else(|| Arc::clone(pixels))
    }

    /// Initialize a live-filter session and lossless backup WITHOUT running the filter synchronously.
    /// Callers driving an async preview worker (`CoreState::begin_filter_async`) schedule the first
    /// preview frame immediately off-thread; synchronous callers can use `begin_filter`.
    pub fn begin_filter_session(&mut self, kind: FilterKind) -> Result<FilterSessionState, String> {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        let w = self.width;
        let h = self.height;
        let sel_idx = self
            .selected_layer_index()
            .ok_or_else(|| "当前没有选中的图层".to_string())?;
        if self.layers[sel_idx].locked {
            return Err("当前图层已锁定，无法应用滤镜".to_string());
        }
        let original_content_bbox = self.layers[sel_idx].ensure_content_bbox(w, h);
        let layer = &self.layers[sel_idx];
        let orig = layer.pixels.clone();
        let orig_overflow = layer.overflow.clone();
        let orig_text = layer.text.clone();
        let orig_text_box_size = layer.text_box_size;
        let layer_id = layer.id.clone();

        let current_colors = if kind == FilterKind::ColorRange {
            let pixel_count = (w as u64).saturating_mul(h as u64);
            if pixel_count <= 640 * 640 {
                let orig_rgba = argb_to_rgba(&orig);
                count_layer_colors(Some(&orig_rgba), None).max(1) as i64
            } else {
                // Fast bounded sample for instant dialog-free open on large canvases;
                // the background full-res pass updates the exact color count automatically.
                let longest = w.max(h).max(1);
                let scale = 512.0 / (longest as f64);
                let dw = ((w as f64 * scale).round() as u32).max(16).min(w);
                let dh = ((h as f64 * scale).round() as u32).max(16).min(h);
                let sampled = resample_argb_bilinear(&orig, w, h, dw, dh);
                let sampled_rgba = argb_to_rgba(&sampled);
                count_layer_colors(Some(&sampled_rgba), None).max(1) as i64
            }
        } else {
            1
        };

        let mut session = FilterSessionState {
            active: true,
            kind,
            edge_softening_level: 1,
            line_narrow_px: DEFAULT_MORPHOLOGY_RADIUS_PX,
            fill_expand_px: DEFAULT_MORPHOLOGY_RADIUS_PX,
            gaussian_blur_radius: 4.0,
            leak_removal_px: 2,
            hue: 0.0,
            saturation: 0.0,
            lightness: 0.0,
            brightness: 0.0,
            contrast: 0.0,
            bw_black: 0.0,
            bw_white: 100.0,
            bw_midtone: 0.0,
            binarize_threshold: 128,
            color_range_current_colors: current_colors,
            color_range_target_colors: current_colors.clamp(1, 256),
            is_preview_pending: false,
        };
        let is_identity = filter_is_identity(&session);
        session.is_preview_pending = !is_identity;

        // Only unmasked, normal layers can occlude the colour below independently
        // of that colour. Capture references here, build the mask on first render.
        let edges = (session.kind == FilterKind::EdgeSoftening).then(|| {
            let overlays = self.layers[sel_idx + 1..]
                .iter()
                .filter(|l| {
                    l.visible
                        && l.opacity >= 1.0
                        && !l.clipping_mask
                        && l.blend_mode == BlendMode::Normal
                })
                .map(|l| self.ink_source(&l.pixels))
                .collect();
            Arc::new(EdgeSofteningPreview::new(Arc::clone(&orig), w, h).with_overlays(overlays))
        });
        self.filter_backup = Some(LiveFilterBackup {
            layer_id,
            edges,
            original_pixels: orig,
            original_source: self.layers[sel_idx].transform_source.clone(),
            original_overflow: orig_overflow,
            original_text: orig_text,
            original_text_box_size: orig_text_box_size,
            original_content_bbox,
            session: session.clone(),
            applied_generation: 0,
            preview_is_full_res: is_identity,
        });
        Ok(session)
    }

    pub fn begin_filter(&mut self, kind: FilterKind) -> Result<FilterSessionState, String> {
        let session = self.begin_filter_session(kind)?;
        if !filter_is_identity(&session) {
            return self.preview_filter(&session);
        }
        Ok(session)
    }

    pub fn preview_filter(
        &mut self,
        session: &FilterSessionState,
    ) -> Result<FilterSessionState, String> {
        let Some(backup) = self.filter_backup.as_ref() else {
            return Err("未处于滤镜预览状态".to_string());
        };
        let layer_id = backup.layer_id.clone();
        let (merged, updated_color_count) = compute_layer_filter_preview(
            &backup.original_pixels,
            self.width,
            self.height,
            session,
            backup.original_content_bbox,
            self.selection_mask.as_deref().map(Vec::as_slice),
            backup.edges.as_deref(),
        );

        let mut next_session = session.clone();
        next_session.active = true;
        next_session.is_preview_pending = false;
        if let Some(updated_colors) = updated_color_count {
            next_session.color_range_current_colors = updated_colors;
        }

        if let Some(idx) = self.layer_index(&layer_id) {
            self.layers[idx].set_pixels_owned(merged);
            self.layers[idx].overflow = None;
            self.layers[idx].thumb_dirty = true;
        }
        if let Some(b) = self.filter_backup.as_mut() {
            b.session = next_session.clone();
            b.preview_is_full_res = true;
        }
        if self.selected_layer_id == layer_id {
            self.mark_active_layer_changed(false);
        } else {
            self.mark_changed(false);
        }
        Ok(next_session)
    }

    /// Write a background-computed filter preview frame into the target layer after validating
    /// that the live filter session is still active on the same layer.
    pub fn apply_async_filter_preview(
        &mut self,
        layer_id: &str,
        pixels: Vec<u32>,
        color_range_current: Option<i64>,
        generation: u64,
        is_full_res: bool,
    ) -> bool {
        let Some(backup) = self.filter_backup.as_ref() else {
            return false;
        };
        if backup.layer_id != layer_id {
            return false;
        }
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        self.layers[idx].set_pixels_owned(pixels);
        self.layers[idx].overflow = None;
        self.layers[idx].thumb_dirty = true;
        if let Some(b) = self.filter_backup.as_mut() {
            b.applied_generation = generation;
            b.preview_is_full_res = is_full_res;
            b.session.is_preview_pending = !is_full_res;
            if let Some(updated_colors) = color_range_current {
                b.session.color_range_current_colors = updated_colors;
            }
        }
        if self.selected_layer_id == layer_id {
            self.mark_active_layer_changed(false);
        } else {
            self.mark_changed(false);
        }
        true
    }

    /// Guarantee that the active filter layer contains the 100% full-resolution exact output
    /// for the latest parameters before `commit_filter` pushes the history entry.
    pub fn ensure_filter_full_res_before_commit(&mut self, expected_generation: u64) {
        let Some(backup) = self.filter_backup.as_ref() else {
            return;
        };
        if backup.preview_is_full_res && backup.applied_generation == expected_generation {
            return;
        }
        let layer_id = backup.layer_id.clone();
        if filter_is_identity(&backup.session) {
            if let Some(idx) = self.layer_index(&layer_id) {
                self.layers[idx].set_pixels_arc(Arc::clone(&backup.original_pixels));
                self.layers[idx].overflow = None;
                self.layers[idx].thumb_dirty = true;
            }
            if let Some(b) = self.filter_backup.as_mut() {
                b.applied_generation = expected_generation;
                b.preview_is_full_res = true;
                b.session.is_preview_pending = false;
            }
            return;
        }
        let (merged, updated_color_count) = compute_layer_filter_preview(
            &backup.original_pixels,
            self.width,
            self.height,
            &backup.session,
            backup.original_content_bbox,
            self.selection_mask.as_deref().map(Vec::as_slice),
            backup.edges.as_deref(),
        );
        if let Some(idx) = self.layer_index(&layer_id) {
            self.layers[idx].set_pixels_owned(merged);
            self.layers[idx].overflow = None;
            self.layers[idx].thumb_dirty = true;
        }
        if let Some(b) = self.filter_backup.as_mut() {
            b.applied_generation = expected_generation;
            b.preview_is_full_res = true;
            b.session.is_preview_pending = false;
            if let Some(updated_colors) = updated_color_count {
                b.session.color_range_current_colors = updated_colors;
            }
        }
    }

    pub fn commit_filter(&mut self, history_limit: usize) -> bool {
        if self.tile_undo_recorder.is_some() {
            let _ = self.commit_tile_undo(history_limit);
        }
        let Some(backup) = self.filter_backup.take() else {
            return false;
        };
        if let Some(idx) = self.layer_index(&backup.layer_id) {
            if backup.session.kind == FilterKind::EdgeSoftening
                && backup.session.edge_softening_level > 0
                && self.selection_mask.is_none()
            {
                self.softened_layers
                    .retain(|s| s.output.strong_count() != 0 && s.input.strong_count() != 0);
                self.softened_layers.push(SoftenedLayer {
                    output: Arc::downgrade(&self.layers[idx].pixels),
                    input: Arc::downgrade(&self.ink_source(&backup.original_pixels)),
                });
            }
            if filter_is_identity(&backup.session) {
                self.layers[idx].transform_source = backup.original_source.clone();
                self.layers[idx].overflow = backup.original_overflow.clone();
            } else {
                if let Some(source) = &backup.original_source {
                    self.layers[idx].retain_filtered_page(
                        source,
                        self.selection_mask.as_deref().map(Vec::as_slice),
                        self.width,
                        self.height,
                    );
                }
                self.layers[idx].overflow = None;
            }
            self.layers[idx].text = None;
            self.layers[idx].text_box_size = None;
            self.layers[idx].thumb_dirty = true;
        }
        // Save the complete pre-filter state (including overflow & text metadata) into undo stack.
        let mut pre_snap = self.capture_snapshot();
        if let Some(l) = pre_snap.layers.iter_mut().find(|l| l.id == backup.layer_id) {
            l.pixels = backup.original_pixels;
            l.transform_source = backup.original_source;
            l.overflow = backup.original_overflow;
            l.text = backup.original_text;
            l.text_box_size = backup.original_text_box_size;
        }
        self.push_history_entry(HistoryEntry::Full(pre_snap), history_limit);
        self.mark_changed(true);
        self.sync_dirty_from_revision();
        true
    }

    pub fn cancel_filter(&mut self) -> bool {
        let Some(backup) = self.filter_backup.take() else {
            return false;
        };
        if let Some(idx) = self.layer_index(&backup.layer_id) {
            self.layers[idx].set_pixels_arc(backup.original_pixels);
            self.layers[idx].transform_source = backup.original_source;
            self.layers[idx].overflow = backup.original_overflow;
            self.layers[idx].text = backup.original_text;
            self.layers[idx].text_box_size = backup.original_text_box_size;
            self.layers[idx].thumb_dirty = true;
        }
        self.mark_changed(false);
        self.sync_dirty_from_revision();
        true
    }

    // -------------------------------------------------------------------------
    // Free Transform (10-Handle) & Canvas Geometry
    // -------------------------------------------------------------------------

    /// Tight half-open `(x0, y0, x1, y1)` bounding box of non-transparent pixels
    /// in an arbitrary `width x height` ARGB buffer, in its own pixel coordinates.
    fn non_transparent_bounds_wh(
        pixels: &[u32],
        width: u32,
        height: u32,
    ) -> Option<(i32, i32, i32, i32)> {
        let w = width as usize;
        let h = height as usize;
        let expected = w.checked_mul(h)?;
        if w == 0 || h == 0 || pixels.len() < expected {
            return None;
        }
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut any = false;
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                if (pixels[row + x] >> 24) != 0 {
                    any = true;
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                }
            }
        }
        any.then(|| {
            let x0 = i32::try_from(min_x).unwrap_or(i32::MAX);
            let y0 = i32::try_from(min_y).unwrap_or(i32::MAX);
            let x1 = i32::try_from(max_x).unwrap_or(i32::MAX).saturating_add(1);
            let y1 = i32::try_from(max_y).unwrap_or(i32::MAX).saturating_add(1);
            (x0, y0, x1, y1)
        })
    }

    /// Compute tight bounding box of non-transparent pixels (`alpha > 0`) in a layer.
    pub fn non_transparent_bounds(&self, pixels: &[u32]) -> Option<Rect2D> {
        let (x0, y0, x1, y1) = Self::non_transparent_bounds_wh(pixels, self.width, self.height)?;
        Some(Rect2D::from_ltwh(
            x0 as f64,
            y0 as f64,
            (x1 - x0) as f64,
            (y1 - y0) as f64,
        ))
    }

    pub fn rotate_90(&mut self, clockwise: bool, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let old_w = self.width as usize;
        let old_h = self.height as usize;
        let new_w = old_h;
        let new_h = old_w;
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                if clockwise {
                    misa_rin_creative::Affine2D {
                        a: 0.,
                        b: 1.,
                        c: -1.,
                        d: 0.,
                        tx: self.height as f64,
                        ty: 0.,
                    }
                } else {
                    misa_rin_creative::Affine2D {
                        a: 0.,
                        b: -1.,
                        c: 1.,
                        d: 0.,
                        tx: 0.,
                        ty: self.width as f64,
                    }
                },
                false,
            );
            let mut next = vec![0u32; new_w * new_h];
            for y in 0..old_h {
                for x in 0..old_w {
                    let px = layer.pixels[y * old_w + x];
                    let (nx, ny) = if clockwise {
                        (old_h - 1 - y, x)
                    } else {
                        (y, old_w - 1 - x)
                    };
                    next[ny * new_w + nx] = px;
                }
            }
            layer.set_pixels_owned(next);
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        self.width = new_w as u32;
        self.height = new_h as u32;
        self.view_auto_fitted = false;
        self.set_selection_mask_owned(None);
        crate::native_bridge::bump_viewport_revision();
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn rotate_180(&mut self, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                misa_rin_creative::Affine2D {
                    a: -1.,
                    b: 0.,
                    c: 0.,
                    d: -1.,
                    tx: self.width as f64,
                    ty: self.height as f64,
                },
                false,
            );
            layer.pixels_mut().reverse();
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        if let Some(mask_arc) = self.selection_mask.as_mut() {
            Arc::make_mut(mask_arc).reverse();
            self.invalidate_selection_cache();
        }
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn flip_horizontal(&mut self, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let w = self.width as usize;
        let h = self.height as usize;
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                misa_rin_creative::Affine2D {
                    a: -1.,
                    b: 0.,
                    c: 0.,
                    d: 1.,
                    tx: self.width as f64,
                    ty: 0.,
                },
                false,
            );
            let pixels = layer.pixels_mut();
            for y in 0..h {
                pixels[y * w..(y + 1) * w].reverse();
            }
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        if let Some(mask_arc) = self.selection_mask.as_mut() {
            let mask = Arc::make_mut(mask_arc);
            for y in 0..h {
                mask[y * w..(y + 1) * w].reverse();
            }
            self.invalidate_selection_cache();
        }
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn flip_vertical(&mut self, history_limit: usize) {
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let w = self.width as usize;
        let h = self.height as usize;
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let source = layer.placed_source(
                self.width,
                self.height,
                misa_rin_creative::Affine2D {
                    a: 1.,
                    b: 0.,
                    c: 0.,
                    d: -1.,
                    tx: 0.,
                    ty: self.height as f64,
                },
                false,
            );
            let mut next = vec![0u32; w * h];
            for y in 0..h {
                let src_row = (h - 1 - y) * w;
                next[y * w..(y + 1) * w].copy_from_slice(&layer.pixels[src_row..src_row + w]);
            }
            layer.set_pixels_owned(next);
            layer.transform_source = source;
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        if let Some(mask_arc) = self.selection_mask.as_mut() {
            let mask = Arc::make_mut(mask_arc);
            let mut next = vec![0u8; w * h];
            for y in 0..h {
                let src_row = (h - 1 - y) * w;
                next[y * w..(y + 1) * w].copy_from_slice(&mask[src_row..src_row + w]);
            }
            *mask = next;
            self.invalidate_selection_cache();
        }
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    pub fn resize_image(
        &mut self,
        new_width: u32,
        new_height: u32,
        resample: ResampleMode,
        history_limit: usize,
    ) -> Result<(), String> {
        let nw = new_width.clamp(1, 16000);
        let nh = new_height.clamp(1, 16000);
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);
        let filter = match resample {
            ResampleMode::Nearest => ResampleFilter::Nearest,
            ResampleMode::Bilinear => ResampleFilter::Bilinear,
        };
        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            let rgba = argb_to_rgba(&layer.pixels);
            let resized = resize_rgba(&rgba, self.width, self.height, nw, nh, filter)
                .map_err(|e| e.to_string())?;
            layer.set_pixels_owned(rgba_to_argb(&resized));
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        self.width = nw;
        self.height = nh;
        self.view_auto_fitted = false;
        self.set_selection_mask_owned(None);
        crate::native_bridge::bump_viewport_revision();
        self.mark_changed(true);
        self.refresh_thumbnails();
        Ok(())
    }

    pub fn resize_canvas(
        &mut self,
        new_width: u32,
        new_height: u32,
        anchor: CanvasAnchor,
        history_limit: usize,
    ) {
        let nw = new_width.clamp(1, 16000) as i32;
        let nh = new_height.clamp(1, 16000) as i32;
        let ow = self.width as i32;
        let oh = self.height as i32;
        if self.filter_backup.is_some() {
            self.cancel_filter();
        }
        if self.free_transform.is_some() {
            self.cancel_free_transform();
        }
        if self.layer_adjust_preview.is_some() {
            self.cancel_layer_adjust_preview();
        }
        self.push_undo(history_limit);

        let dx = match anchor {
            CanvasAnchor::TopLeft | CanvasAnchor::MiddleLeft | CanvasAnchor::BottomLeft => 0,
            CanvasAnchor::TopCenter | CanvasAnchor::Center | CanvasAnchor::BottomCenter => {
                (nw - ow) / 2
            }
            CanvasAnchor::TopRight | CanvasAnchor::MiddleRight | CanvasAnchor::BottomRight => {
                nw - ow
            }
        };
        let dy = match anchor {
            CanvasAnchor::TopLeft | CanvasAnchor::TopCenter | CanvasAnchor::TopRight => 0,
            CanvasAnchor::MiddleLeft | CanvasAnchor::Center | CanvasAnchor::MiddleRight => {
                (nh - oh) / 2
            }
            CanvasAnchor::BottomLeft | CanvasAnchor::BottomCenter | CanvasAnchor::BottomRight => {
                nh - oh
            }
        };

        for layer in &mut self.layers {
            if layer.is_group {
                continue;
            }
            if let Some(source) = layer.translated_source(
                (self.width, self.height),
                (nw as u32, nh as u32),
                (dx, dy),
                false,
            ) {
                layer.set_pixels_owned(source.project_to_canvas(nw as u32, nh as u32));
                layer.transform_source = Some(source);
                layer.overflow = None;
                layer.thumb_dirty = true;
                continue;
            }
            let mut next = vec![0u32; (nw as usize) * (nh as usize)];
            for y in 0..oh {
                let ny = y + dy;
                if ny < 0 || ny >= nh {
                    continue;
                }
                for x in 0..ow {
                    let nx = x + dx;
                    if nx < 0 || nx >= nw {
                        continue;
                    }
                    next[(ny as usize) * (nw as usize) + (nx as usize)] =
                        layer.pixels[(y as usize) * (ow as usize) + (x as usize)];
                }
            }
            layer.set_pixels_owned(next);
            layer.overflow = None;
            layer.thumb_dirty = true;
        }
        self.width = nw as u32;
        self.height = nh as u32;
        self.view_auto_fitted = false;
        self.set_selection_mask_owned(None);
        crate::native_bridge::bump_viewport_revision();
        self.mark_changed(true);
        self.refresh_thumbnails();
    }

    // -------------------------------------------------------------------------
    // Layer and selection move previews
    // -------------------------------------------------------------------------

    /// Start a move on the active selection or on a single layer.
    pub fn begin_layer_adjust_preview(&mut self, layer_id: &str, crop_outside: bool) -> bool {
        self.begin_layers_adjust_preview(&[layer_id.to_string()], crop_outside)
    }

    /// A pixel selection always targets the current paint layer, even when
    /// several layers are highlighted. An empty lift must never move a layer.
    pub fn begin_layers_adjust_preview(
        &mut self,
        layer_ids: &[String],
        crop_outside: bool,
    ) -> bool {
        if self.layer_adjust_preview.is_some() || self.free_transform.is_some() {
            return false;
        }
        if self.selection_mask.is_none() {
            return self.begin_whole_layers_adjust_preview(layer_ids, crop_outside);
        }
        let Some(idx) = self.selected_layer_index() else {
            return false;
        };
        let layer = &self.layers[idx];
        if !layer_ids.contains(&layer.id)
            || layer.is_group
            || self.is_effective_locked(idx)
            || layer.scene_3d.is_some()
            || layer.text.is_some()
        {
            return false;
        }
        self.finish_paint_before_transform();
        let layer = &self.layers[idx];
        let Some(selection) = transform::SelectionMove::begin(self, layer) else {
            return false;
        };
        let bounds = selection.dirty_rect();
        self.layer_adjust_preview = Some(LayerAdjustPreview {
            layer_id: layer.id.clone(),
            layer_ids: vec![layer.id.clone()],
            dx: 0,
            dy: 0,
            content_bounds: bounds,
            last_dirty_rect: bounds,
            crop_outside,
            windows: Vec::new(),
            selection: Some(Box::new(selection)),
        });
        true
    }

    pub(crate) fn begin_whole_layers_adjust_preview(
        &mut self,
        layer_ids: &[String],
        crop_outside: bool,
    ) -> bool {
        let expanded_ids = self.expand_selection_to_leaf_layer_ids(layer_ids);
        let mut valid_ids = Vec::new();
        let mut windows = Vec::new();
        let mut union_bounds: Option<(i32, i32, i32, i32)> = None;
        for id in &expanded_ids {
            if valid_ids.iter().any(|existing| existing == id) {
                continue;
            }
            let Some(idx) = self.layer_index(id) else {
                continue;
            };
            if self.layers[idx].is_group
                || self.is_effective_locked(idx)
                || self.layers[idx].scene_3d.is_some()
            {
                continue;
            }
            let bounds = if !crop_outside {
                if let Some(window) =
                    transform::MoveWindow::new(&self.layers[idx], self.width, self.height)
                {
                    let bounds = window.bounds();
                    windows.push(window);
                    Some(bounds)
                } else if let Some(ov) = self.layers[idx].overflow.as_ref() {
                    // Use the tight non-transparent bounds inside the overflow
                    // buffer (translated by its origin) instead of the whole
                    // buffer rectangle. Committing a move promotes the canvas
                    // into a full-canvas overflow buffer, so marking the whole
                    // buffer dirty would re-composite the entire canvas on
                    // every subsequent drag frame.
                    Self::non_transparent_bounds_wh(&ov.pixels, ov.width, ov.height).map(
                        |(x0, y0, x1, y1)| {
                            (
                                x0.saturating_add(ov.origin_x),
                                y0.saturating_add(ov.origin_y),
                                x1.saturating_add(ov.origin_x),
                                y1.saturating_add(ov.origin_y),
                            )
                        },
                    )
                } else {
                    self.non_transparent_bounds(&self.layers[idx].pixels)
                        .map(|r| {
                            (
                                r.left.floor() as i32,
                                r.top.floor() as i32,
                                r.right.ceil() as i32,
                                r.bottom.ceil() as i32,
                            )
                        })
                }
            } else {
                self.non_transparent_bounds(&self.layers[idx].pixels)
                    .map(|r| {
                        (
                            r.left.floor() as i32,
                            r.top.floor() as i32,
                            r.right.ceil() as i32,
                            r.bottom.ceil() as i32,
                        )
                    })
            };
            union_bounds = union_i32_rect(union_bounds, bounds);
            valid_ids.push(id.clone());
        }
        let Some(primary_id) = valid_ids.first().cloned() else {
            return false;
        };
        if valid_ids.len() > 1 {
            self.invalidate_tier_cache();
        }
        self.layer_adjust_preview = Some(LayerAdjustPreview {
            layer_id: primary_id,
            layer_ids: valid_ids,
            dx: 0,
            dy: 0,
            content_bounds: union_bounds,
            last_dirty_rect: union_bounds,
            crop_outside,
            windows,
            selection: None,
        });
        true
    }

    /// Update the move and mark only the union of its old and new footprints dirty.
    pub fn update_layer_adjust_preview(&mut self, dx: i32, dy: i32) -> bool {
        let Some(prev) = self.layer_adjust_preview.as_mut() else {
            return false;
        };
        if prev.dx == dx && prev.dy == dy {
            return false;
        }
        let multi = prev.layer_ids.len() > 1;
        let layer_id = prev.layer_id.clone();
        let old_rect = prev.last_dirty_rect;
        let new_rect = if let Some(selection) = &mut prev.selection {
            selection.update(&mut self.selection_mask, (self.width, self.height), dx, dy);
            selection.dirty_rect()
        } else {
            for window in &mut prev.windows {
                window.update(dx, dy, self.width, self.height);
            }
            prev.content_bounds.map(|(x0, y0, x1, y1)| {
                (
                    x0.saturating_add(dx),
                    y0.saturating_add(dy),
                    x1.saturating_add(dx),
                    y1.saturating_add(dy),
                )
            })
        };
        prev.dx = dx;
        prev.dy = dy;
        prev.last_dirty_rect = new_rect;
        if prev.moves_selection() {
            self.invalidate_selection_cache();
            self.mark_overlay_changed();
        }

        match union_i32_rect(old_rect, new_rect) {
            Some((ux0, uy0, ux1, uy1)) => {
                if multi {
                    self.invalidate_tier_cache();
                }
                self.mark_layer_changed_rect(&layer_id, ux0, uy0, ux1, uy1, false);
            }
            None => {
                // Empty transparent layers: nothing visible moves.
                self.mark_overlay_changed();
            }
        }
        true
    }

    /// Cancel the move, restoring the original outline as well as the canvas.
    pub fn cancel_layer_adjust_preview(&mut self) -> bool {
        let Some(prev) = self.layer_adjust_preview.take() else {
            return false;
        };
        if prev.dx != 0 || prev.dy != 0 {
            if let Some(selection) = &prev.selection {
                self.set_selection_mask_arc(Some(selection.original_mask()));
            }
            if let Some((ux0, uy0, ux1, uy1)) =
                union_i32_rect(prev.last_dirty_rect, prev.content_bounds)
            {
                if prev.layer_ids.len() > 1 {
                    self.invalidate_tier_cache();
                }
                self.mark_layer_changed_rect(&prev.layer_id, ux0, uy0, ux1, uy1, false);
            } else {
                self.mark_overlay_changed();
            }
        }
        self.sync_dirty_from_revision();
        true
    }

    /// Commit a non-zero `LayerAdjust` preview once on pointer-up across all participating layers:
    /// pushes 1 clean Undo snapshot, writes translated pixels & overflow once per layer,
    /// translates editable text metadata (`layer.text.origin_x/y`), and marks `thumb_dirty`.
    pub fn commit_layer_adjust_preview(&mut self, history_limit: usize) -> bool {
        let Some(prev) = self.layer_adjust_preview.take() else {
            return false;
        };
        if prev.dx == 0 && prev.dy == 0 {
            return false;
        }
        if let Some(selection) = prev.selection {
            let target = self
                .layer_index(&prev.layer_id)
                .filter(|&i| !self.is_effective_locked(i) && selection.is_current(&self.layers[i]));
            let (Some(idx), Some(mask)) = (target, self.selection_mask.clone()) else {
                self.set_selection_mask_arc(Some(selection.original_mask()));
                self.mark_changed(false);
                return false;
            };
            let mut before = self.capture_snapshot();
            before.selection_mask = Some(selection.original_mask());
            self.push_history_entry(HistoryEntry::Full(before), history_limit);
            let crop = prev.crop_outside.then(|| self.selection_state());
            selection.commit(
                &mut self.layers[idx],
                (self.width, self.height),
                crop,
                &mask,
            );
            self.prune_empty_selection_mask();
            if let Some((l, t, r, b)) = union_i32_rect(prev.content_bounds, prev.last_dirty_rect) {
                self.mark_layer_changed_rect(&prev.layer_id, l, t, r, b, true);
            }
            self.mark_overlay_changed();
            return true;
        }
        let target_indices: Vec<usize> = prev
            .layer_ids
            .iter()
            .filter_map(|id| self.layer_index(id))
            .filter(|&idx| !self.layers[idx].locked && self.layers[idx].scene_3d.is_none())
            .collect();
        if target_indices.is_empty() {
            return false;
        }
        // Push 1 clean pre-move snapshot before mutating pixels, overflow, or text origin.
        self.push_undo(history_limit);

        let w = self.width as i32;
        let h = self.height as i32;
        let dx = prev.dx;
        let dy = prev.dy;

        for idx in target_indices {
            let size = (self.width, self.height);
            let source =
                self.layers[idx].translated_source(size, size, (dx, dy), prev.crop_outside);
            if let Some(window) = prev
                .windows
                .iter()
                .find(|v| v.layer_id == self.layers[idx].id)
            {
                self.layers[idx].set_pixels_arc(window.pixels.clone());
                self.layers[idx].transform_source = source;
                self.layers[idx].overflow = None;
                self.layers[idx].thumb_dirty = true;
                continue;
            }
            let mut moved = vec![0u32; (w as usize) * (h as usize)];

            if !prev.crop_outside {
                let ov = self.layers[idx]
                    .overflow
                    .clone()
                    .unwrap_or(LayerOverflowBuffer {
                        origin_x: 0,
                        origin_y: 0,
                        width: self.width,
                        height: self.height,
                        pixels: self.layers[idx].pixels.clone(),
                    });
                let new_ox = ov.origin_x.saturating_add(dx);
                let new_oy = ov.origin_y.saturating_add(dy);
                let ow = ov.width as i32;
                let oh = ov.height as i32;
                for y in 0..oh {
                    let Some(ny) = y.checked_add(new_oy) else {
                        continue;
                    };
                    if ny < 0 || ny >= h {
                        continue;
                    }
                    let src_row = (y as usize) * (ow as usize);
                    let dst_row = (ny as usize) * (w as usize);
                    for x in 0..ow {
                        let Some(nx) = x.checked_add(new_ox) else {
                            continue;
                        };
                        if nx < 0 || nx >= w {
                            continue;
                        }
                        moved[dst_row + (nx as usize)] = ov.pixels[src_row + (x as usize)];
                    }
                }
                self.layers[idx].set_pixels_owned(moved);
                self.layers[idx].overflow = Some(LayerOverflowBuffer {
                    origin_x: new_ox,
                    origin_y: new_oy,
                    width: ov.width,
                    height: ov.height,
                    pixels: ov.pixels,
                });
            } else {
                let src = self.layers[idx].pixels.clone();
                for y in 0..h {
                    let Some(ny) = y.checked_add(dy) else {
                        continue;
                    };
                    if ny < 0 || ny >= h {
                        continue;
                    }
                    let src_row = (y as usize) * (w as usize);
                    let dst_row = (ny as usize) * (w as usize);
                    for x in 0..w {
                        let Some(nx) = x.checked_add(dx) else {
                            continue;
                        };
                        if nx < 0 || nx >= w {
                            continue;
                        }
                        moved[dst_row + (nx as usize)] = src[src_row + (x as usize)];
                    }
                }
                self.layers[idx].set_pixels_owned(moved);
                self.layers[idx].overflow = None;
            }

            self.layers[idx].transform_source = source;
            if let Some(td) = self.layers[idx].text.as_mut() {
                td.origin_x += dx as f32;
                td.origin_y += dy as f32;
            }
            self.layers[idx].thumb_dirty = true;
        }
        if prev.layer_ids.len() > 1 {
            if let Some((ux0, uy0, ux1, uy1)) =
                union_i32_rect(prev.last_dirty_rect, prev.content_bounds)
            {
                self.invalidate_tier_cache();
                self.mark_changed_rect(ux0, uy0, ux1, uy1, true);
            } else {
                self.mark_overlay_changed();
                self.dirty = true;
            }
        } else if let Some((ux0, uy0, ux1, uy1)) =
            union_i32_rect(prev.last_dirty_rect, prev.content_bounds)
        {
            self.mark_layer_changed_rect(&prev.layer_id, ux0, uy0, ux1, uy1, true);
        } else {
            // Fully transparent layer / overflow: nothing visible changed, so avoid
            // triggering a full-canvas composite invalidation.
            self.mark_overlay_changed();
            self.dirty = true;
        }
        true
    }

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
    fn text_layer_local_box(&self, layer: &LiveLayer) -> Option<(f64, f64, f64, f64, f64)> {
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

    fn hit_test_text_layer_exact(&self, layer: &LiveLayer, pos: Point2) -> bool {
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

    // -------------------------------------------------------------------------
    // Layer Grouping Hierarchy & Multi-Selection Helpers
    // -------------------------------------------------------------------------

    pub fn has_groups(&self) -> bool {
        self.layers.iter().any(|l| l.is_group)
    }

    pub fn layer_depth(&self, idx: usize) -> usize {
        let mut depth = 0usize;
        let mut cur = self.layers.get(idx).and_then(|l| l.parent_id.as_deref());
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            depth += 1;
            cur = self.layers[pidx].parent_id.as_deref();
        }
        depth
    }

    pub fn is_effective_visible(&self, idx: usize) -> bool {
        let Some(layer) = self.layers.get(idx) else {
            return false;
        };
        if !layer.visible {
            return false;
        }
        let mut cur = layer.parent_id.as_deref();
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            if !self.layers[pidx].visible {
                return false;
            }
            cur = self.layers[pidx].parent_id.as_deref();
        }
        true
    }

    pub fn is_effective_locked(&self, idx: usize) -> bool {
        let Some(layer) = self.layers.get(idx) else {
            return true;
        };
        if layer.locked {
            return true;
        }
        let mut cur = layer.parent_id.as_deref();
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            if self.layers[pidx].locked {
                return true;
            }
            cur = self.layers[pidx].parent_id.as_deref();
        }
        false
    }

    pub fn is_hidden_by_collapsed_ancestor(&self, idx: usize) -> bool {
        let mut cur = self.layers.get(idx).and_then(|l| l.parent_id.as_deref());
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            if self.layers[pidx].is_group && !self.layers[pidx].expanded {
                return true;
            }
            cur = self.layers[pidx].parent_id.as_deref();
        }
        false
    }

    pub fn is_descendant_of(&self, idx: usize, ancestor_id: &str) -> bool {
        let mut cur = self.layers.get(idx).and_then(|l| l.parent_id.as_deref());
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if pid == ancestor_id {
                return true;
            }
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            cur = self.layers[pidx].parent_id.as_deref();
        }
        false
    }

    /// Indices in `self.layers` belonging to `idx`'s subtree (just `idx` for leaf layers,
    /// or all descendants + `idx` in bottom-to-top document order for group layers).
    pub fn subtree_indices(&self, idx: usize) -> Vec<usize> {
        let Some(layer) = self.layers.get(idx) else {
            return Vec::new();
        };
        if !layer.is_group {
            return vec![idx];
        }
        let gid = layer.id.as_str();
        let mut out = Vec::new();
        for (i, _) in self.layers.iter().enumerate() {
            if i == idx || self.is_descendant_of(i, gid) {
                out.push(i);
            }
        }
        out
    }

    /// Number of direct + nested non-group child layers inside a group.
    pub fn group_child_count(&self, group_id: &str) -> usize {
        self.layers
            .iter()
            .enumerate()
            .filter(|&(i, l)| !l.is_group && self.is_descendant_of(i, group_id))
            .count()
    }

    /// Expand a set of selected layer/group IDs into unique bottom-to-top non-group leaf IDs.
    pub fn expand_selection_to_leaf_layer_ids(&self, ids: &[String]) -> Vec<String> {
        let mut selected_set = std::collections::HashSet::<&str>::new();
        for id in ids {
            selected_set.insert(id.as_str());
        }
        let mut out = Vec::new();
        for l in &self.layers {
            if l.is_group {
                continue;
            }
            let mut included = selected_set.contains(l.id.as_str());
            if !included {
                let mut cur = l.parent_id.as_deref();
                let mut guard = 0usize;
                while let Some(pid) = cur {
                    if selected_set.contains(pid) {
                        included = true;
                        break;
                    }
                    if guard > 64 {
                        break;
                    }
                    guard += 1;
                    cur = self
                        .layer_index(pid)
                        .and_then(|pidx| self.layers[pidx].parent_id.as_deref());
                }
            }
            if included {
                out.push(l.id.clone());
            }
        }
        out
    }

    /// Expand a set of layer/group IDs into all affected indices (including full subtrees of groups)
    /// in bottom-to-top document order.
    pub fn expand_selection_to_subtree_indices(&self, ids: &[String]) -> Vec<usize> {
        let mut selected_set = std::collections::HashSet::<&str>::new();
        for id in ids {
            selected_set.insert(id.as_str());
        }
        let mut out = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            let mut included = selected_set.contains(l.id.as_str());
            if !included {
                let mut cur = l.parent_id.as_deref();
                let mut guard = 0usize;
                while let Some(pid) = cur {
                    if selected_set.contains(pid) {
                        included = true;
                        break;
                    }
                    if guard > 64 {
                        break;
                    }
                    guard += 1;
                    cur = self
                        .layer_index(pid)
                        .and_then(|pidx| self.layers[pidx].parent_id.as_deref());
                }
            }
            if included {
                out.push(i);
            }
        }
        out
    }

    /// Filter selected IDs down to top-most roots (omitting any item whose ancestor is also selected).
    pub fn top_level_selected_ids(&self, ids: &[String]) -> Vec<String> {
        let set: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut out = Vec::new();
        for l in &self.layers {
            if !set.contains(l.id.as_str()) {
                continue;
            }
            let mut has_selected_ancestor = false;
            let mut cur = l.parent_id.as_deref();
            let mut guard = 0usize;
            while let Some(pid) = cur {
                if set.contains(pid) {
                    has_selected_ancestor = true;
                    break;
                }
                if guard > 64 {
                    break;
                }
                guard += 1;
                cur = self
                    .layer_index(pid)
                    .and_then(|pidx| self.layers[pidx].parent_id.as_deref());
            }
            if !has_selected_ancestor {
                out.push(l.id.clone());
            }
        }
        out
    }

    /// Visible layer indices in top-to-bottom UI order (skipping descendants of collapsed groups).
    pub fn visible_panel_indices(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.layers.len());
        for i in (0..self.layers.len()).rev() {
            if !self.is_hidden_by_collapsed_ancestor(i) {
                out.push(i);
            }
        }
        out
    }

    /// Enforce tree invariants:
    /// 1. Every `parent_id` points to an existing `is_group == true` node with no cycles.
    /// 2. Every group's descendants occupy a contiguous slice directly below the group header
    ///    in bottom-to-top `self.layers` order.
    pub fn normalize_layer_hierarchy(&mut self) {
        if !self.has_groups() {
            for l in &mut self.layers {
                l.parent_id = None;
                l.expanded = true;
            }
            return;
        }

        let group_ids: std::collections::HashSet<String> = self
            .layers
            .iter()
            .filter(|l| l.is_group)
            .map(|l| l.id.clone())
            .collect();

        // Clear invalid or self-referential parent_id references.
        for l in &mut self.layers {
            if !l.is_group {
                l.expanded = true;
            }
            if let Some(ref pid) = l.parent_id {
                if pid == &l.id || !group_ids.contains(pid) {
                    l.parent_id = None;
                }
            }
        }

        // Break any cycles.
        for i in 0..self.layers.len() {
            let mut visited = std::collections::HashSet::<String>::new();
            visited.insert(self.layers[i].id.clone());
            let mut cur = self.layers[i].parent_id.clone();
            let mut has_cycle = false;
            while let Some(pid) = cur {
                if !visited.insert(pid.clone()) {
                    has_cycle = true;
                    break;
                }
                cur = self
                    .layer_index(&pid)
                    .and_then(|pidx| self.layers[pidx].parent_id.clone());
            }
            if has_cycle {
                self.layers[i].parent_id = None;
            }
        }

        // Rebuild contiguous bottom-to-top order stably: for each parent level,
        // emit children recursively immediately before their group header.
        let mut old_layers = std::mem::take(&mut self.layers);
        let mut by_parent: std::collections::HashMap<Option<String>, Vec<usize>> =
            std::collections::HashMap::new();
        for (i, l) in old_layers.iter().enumerate() {
            by_parent.entry(l.parent_id.clone()).or_default().push(i);
        }
        let mut ordered_indices = Vec::with_capacity(old_layers.len());
        fn emit(
            parent: Option<&str>,
            old_layers: &[LiveLayer],
            by_parent: &std::collections::HashMap<Option<String>, Vec<usize>>,
            out: &mut Vec<usize>,
        ) {
            let key = parent.map(str::to_string);
            let Some(children) = by_parent.get(&key) else {
                return;
            };
            for &idx in children {
                if old_layers[idx].is_group {
                    emit(Some(old_layers[idx].id.as_str()), old_layers, by_parent, out);
                }
                out.push(idx);
            }
        }
        emit(None, &old_layers, &by_parent, &mut ordered_indices);

        let mut slots: Vec<Option<LiveLayer>> = old_layers.drain(..).map(Some).collect();
        let mut rebuilt = Vec::with_capacity(slots.len());
        for idx in ordered_indices {
            if let Some(layer) = slots[idx].take() {
                rebuilt.push(layer);
            }
        }
        // Append any unreachable safety stragglers at root.
        for maybe in slots {
            if let Some(mut layer) = maybe {
                layer.parent_id = None;
                rebuilt.push(layer);
            }
        }
        self.layers = rebuilt;
    }

    /// Add `layer_id` to the current multi-selection without clearing previously selected layers.
    pub fn select_layer_add(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let mut eff = self.effective_selected_layer_ids();
        let prev_primary = self.selected_layer_id.clone();
        let already = eff.iter().any(|id| id == layer_id);
        if !already {
            eff.push(layer_id.to_string());
        }
        self.selected_layer_id = layer_id.to_string();
        self.selected_layer_ids = eff;
        self.normalize_layer_selection();
        self.layer_selection_anchor_id = Some(layer_id.to_string());
        if self.selected_layer_id != prev_primary {
            self.invalidate_tier_cache();
        }
        !already || self.selected_layer_id != prev_primary
    }

    /// Mark `layer_id` as the first (start anchor) layer for range multi-selection.
    pub fn select_layer_as_first(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let prev_primary = self.selected_layer_id.clone();
        let prev_ids = self.effective_selected_layer_ids();
        let prev_anchor = self.layer_selection_anchor_id.clone();
        self.selected_layer_id = layer_id.to_string();
        self.selected_layer_ids = vec![layer_id.to_string()];
        self.layer_selection_anchor_id = Some(layer_id.to_string());
        if self.selected_layer_id != prev_primary {
            self.invalidate_tier_cache();
        }
        prev_primary != layer_id
            || prev_ids.len() != 1
            || prev_ids[0] != layer_id
            || prev_anchor.as_deref() != Some(layer_id)
    }

    /// Mark `layer_id` as the last layer for range multi-selection, selecting the contiguous
    /// visible range between the current first (anchor) layer and `layer_id`.
    pub fn select_layer_as_last(&mut self, layer_id: &str) -> bool {
        self.range_select_layer(layer_id)
    }

    /// Remove `layer_id` from the current multi-selection (always keeps at least one selected layer).
    pub fn deselect_layer(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let mut eff = self.effective_selected_layer_ids();
        if eff.len() <= 1 {
            return false;
        }
        let Some(pos) = eff.iter().position(|id| id == layer_id) else {
            return false;
        };
        let prev_primary = self.selected_layer_id.clone();
        eff.remove(pos);
        if self.selected_layer_id == layer_id {
            self.selected_layer_id = eff.last().cloned().unwrap_or_default();
        }
        self.selected_layer_ids = eff;
        if self.layer_selection_anchor_id.as_deref() == Some(layer_id) {
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        }
        if self.selected_layer_id != prev_primary {
            self.invalidate_tier_cache();
        }
        true
    }

    /// Effective selected layer IDs in bottom-to-top document order.
    /// Self-heals if `selected_layer_id` was reassigned directly by legacy code paths.
    pub fn effective_selected_layer_ids(&self) -> Vec<String> {
        if self.layers.is_empty() {
            return Vec::new();
        }
        let primary_valid = self.layer_index(&self.selected_layer_id).is_some();
        let primary_id = if primary_valid {
            self.selected_layer_id.as_str()
        } else {
            self.layers.last().unwrap().id.as_str()
        };
        let contains_primary = self.selected_layer_ids.iter().any(|id| id == primary_id);
        if !contains_primary {
            return vec![primary_id.to_string()];
        }
        let mut out = Vec::with_capacity(self.selected_layer_ids.len().max(1));
        for l in &self.layers {
            if self.selected_layer_ids.iter().any(|id| id == &l.id) {
                out.push(l.id.clone());
            }
        }
        if out.is_empty() {
            out.push(primary_id.to_string());
        }
        out
    }

    pub fn is_layer_selected(&self, layer_id: &str) -> bool {
        if layer_id == self.selected_layer_id {
            return self.layer_index(layer_id).is_some();
        }
        let primary_in_list = self
            .selected_layer_ids
            .iter()
            .any(|id| id == &self.selected_layer_id);
        if !primary_in_list {
            return false;
        }
        self.selected_layer_ids.iter().any(|id| id == layer_id)
            && self.layer_index(layer_id).is_some()
    }

    pub fn normalize_layer_selection(&mut self) {
        if self.layers.is_empty() {
            self.selected_layer_id.clear();
            self.selected_layer_ids.clear();
            self.layer_selection_anchor_id = None;
            return;
        }
        if self.layer_index(&self.selected_layer_id).is_none() {
            self.selected_layer_id = self.layers.last().unwrap().id.clone();
        }
        let eff = self.effective_selected_layer_ids();
        self.selected_layer_ids = eff;
        if let Some(anchor) = self.layer_selection_anchor_id.as_deref() {
            if self.layer_index(anchor).is_none() {
                self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
            }
        } else {
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        }
    }

    /// Replace selection with a single layer and reset the range-selection anchor.
    pub fn set_single_selected_layer(&mut self, layer_id: String) -> bool {
        if self.layer_index(&layer_id).is_none() {
            return false;
        }
        let eff = self.effective_selected_layer_ids();
        let changed = self.selected_layer_id != layer_id || eff.len() != 1 || eff[0] != layer_id;
        let primary_changed = self.selected_layer_id != layer_id;
        self.selected_layer_id = layer_id.clone();
        self.selected_layer_ids = vec![layer_id.clone()];
        self.layer_selection_anchor_id = Some(layer_id);
        if primary_changed {
            self.invalidate_tier_cache();
        }
        changed
    }

    /// Cmd/Ctrl+click: toggle `layer_id` in/out of the multi-selection.
    pub fn toggle_selected_layer(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let mut eff = self.effective_selected_layer_ids();
        let prev_primary = self.selected_layer_id.clone();
        if let Some(pos) = eff.iter().position(|id| id == layer_id) {
            if eff.len() <= 1 {
                // Always keep at least one selected layer.
                self.selected_layer_ids = eff;
                self.layer_selection_anchor_id = Some(layer_id.to_string());
                return false;
            }
            eff.remove(pos);
            if self.selected_layer_id == layer_id {
                self.selected_layer_id = eff.last().cloned().unwrap_or_default();
            }
            self.selected_layer_ids = eff;
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        } else {
            eff.push(layer_id.to_string());
            self.selected_layer_id = layer_id.to_string();
            self.selected_layer_ids = eff;
            self.normalize_layer_selection();
            self.layer_selection_anchor_id = Some(layer_id.to_string());
        }
        if self.selected_layer_id != prev_primary {
            self.invalidate_tier_cache();
        }
        true
    }

    /// Shift+click / "Select as Last": select the contiguous visible range between anchor and `layer_id`.
    pub fn range_select_layer(&mut self, layer_id: &str) -> bool {
        let Some(target_idx) = self.layer_index(layer_id) else {
            return false;
        };
        self.normalize_layer_selection();
        let anchor_id = self
            .layer_selection_anchor_id
            .clone()
            .filter(|id| self.layer_index(id).is_some())
            .unwrap_or_else(|| self.selected_layer_id.clone());
        let anchor_idx = self.layer_index(&anchor_id).unwrap_or(target_idx);

        // Prefer contiguous visible panel rows when both endpoints are visible so collapsed
        // groups are selected cleanly as a single row without exposing hidden children.
        let visible = self.visible_panel_indices();
        let next_ids: Vec<String> = if let (Some(a_pos), Some(t_pos)) = (
            visible.iter().position(|&idx| idx == anchor_idx),
            visible.iter().position(|&idx| idx == target_idx),
        ) {
            let lo = a_pos.min(t_pos);
            let hi = a_pos.max(t_pos);
            let chosen: std::collections::HashSet<usize> =
                visible[lo..=hi].iter().copied().collect();
            self.layers
                .iter()
                .enumerate()
                .filter(|(i, _)| chosen.contains(i))
                .map(|(_, l)| l.id.clone())
                .collect()
        } else {
            let lo = anchor_idx.min(target_idx);
            let hi = anchor_idx.max(target_idx);
            self.layers[lo..=hi].iter().map(|l| l.id.clone()).collect()
        };

        let changed = self.selected_layer_ids != next_ids || self.selected_layer_id != layer_id;
        let primary_changed = self.selected_layer_id != layer_id;
        self.selected_layer_ids = next_ids;
        self.selected_layer_id = layer_id.to_string();
        self.layer_selection_anchor_id = Some(anchor_id);
        if primary_changed {
            self.invalidate_tier_cache();
        }
        changed
    }

    /// Select all visible layers in the document.
    pub fn select_all_layers(&mut self) -> bool {
        if self.layers.is_empty() {
            return false;
        }
        let visible_set: std::collections::HashSet<usize> =
            self.visible_panel_indices().into_iter().collect();
        let all_ids: Vec<String> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(i, _)| visible_set.contains(i))
            .map(|(_, l)| l.id.clone())
            .collect();
        let eff = self.effective_selected_layer_ids();
        let changed = eff != all_ids;
        self.selected_layer_ids = all_ids;
        if self.layer_index(&self.selected_layer_id).is_none()
            || !self
                .selected_layer_ids
                .iter()
                .any(|id| id == &self.selected_layer_id)
        {
            self.selected_layer_id = self
                .selected_layer_ids
                .last()
                .cloned()
                .unwrap_or_else(|| self.layers.last().unwrap().id.clone());
            self.invalidate_tier_cache();
        }
        if self.layer_selection_anchor_id.is_none() {
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        }
        changed
    }

    /// Collapse multi-layer selection down to only the primary active layer.
    pub fn deselect_multi_layers(&mut self) -> bool {
        self.normalize_layer_selection();
        if self.selected_layer_ids.len() <= 1 {
            return false;
        }
        let id = self.selected_layer_id.clone();
        self.selected_layer_ids = vec![id.clone()];
        self.layer_selection_anchor_id = Some(id);
        true
    }

    /// Move or extend selection vertically along visible panel rows
    /// (`delta > 0` up in UI, `delta < 0` down in UI).
    pub fn step_layer_selection(&mut self, delta: i64, extend: bool) -> bool {
        if self.layers.is_empty() || delta == 0 {
            return false;
        }
        self.normalize_layer_selection();
        let visible = self.visible_panel_indices();
        if visible.is_empty() {
            return false;
        }
        let cur_doc_idx = self
            .layer_index(&self.selected_layer_id)
            .unwrap_or(self.layers.len() - 1);
        let cur_vis_pos = visible
            .iter()
            .position(|&idx| idx == cur_doc_idx)
            .unwrap_or(0) as i64;
        // `visible` is top-to-bottom, so moving up (`delta > 0`) decrements visual index.
        let next_vis_pos = (cur_vis_pos - delta).clamp(0, (visible.len() - 1) as i64) as usize;
        let target_id = self.layers[visible[next_vis_pos]].id.clone();
        if extend {
            self.range_select_layer(&target_id)
        } else {
            self.set_single_selected_layer(target_id)
        }
    }

    /// Export visible layer summaries in top-to-bottom UI order (topmost layer first),
    /// matching standard layer-stack panels while keeping internal `self.layers`
    /// ordered bottom-to-top for compositing.
    pub fn layer_summaries(&self) -> Vec<LayerSummary> {
        let selected_ids = self.effective_selected_layer_ids();
        let anchor_id = self.layer_selection_anchor_id.as_deref();
        let visible_indices = self.visible_panel_indices();
        visible_indices
            .into_iter()
            .enumerate()
            .map(|(stack_index, doc_idx)| {
                let l = &self.layers[doc_idx];
                LayerSummary {
                    stack_index: stack_index as i64,
                    id: l.id.clone(),
                    name: l.name.clone(),
                    visible: l.visible,
                    effective_visible: self.is_effective_visible(doc_idx),
                    opacity: l.opacity,
                    opacity_pct: (l.opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
                    locked: l.locked,
                    effective_locked: self.is_effective_locked(doc_idx),
                    alpha_lock: l.alpha_lock,
                    clipping_mask: l.clipping_mask,
                    blend_mode: l.blend_mode.clone(),
                    is_group: l.is_group,
                    expanded: l.expanded,
                    depth: self.layer_depth(doc_idx) as i64,
                    child_count: if l.is_group {
                        self.group_child_count(&l.id) as i64
                    } else {
                        0
                    },
                    parent_id: l.parent_id.clone().unwrap_or_default(),
                    is_text: l.text.is_some(),
                    is_3d: l.scene_3d.is_some(),
                    is_vector: l.vector_strokes.is_some(),
                    vector_stroke_count: l
                        .vector_strokes
                        .as_ref()
                        .map(|v| v.len() as i64)
                        .unwrap_or(0),
                    scene3d_missing_asset: l.scene_3d.as_ref().is_some_and(|s| s.missing_asset),
                    selected: selected_ids.iter().any(|id| id == &l.id),
                    is_selection_first: anchor_id == Some(l.id.as_str()),
                    thumbnail_url: l.thumbnail_url.clone(),
                }
            })
            .collect()
    }

    pub fn perspective_state(&self) -> PerspectiveState {
        let canvas_h = (self.height.max(1)) as f64;
        let norm_horizon =
            ((self.perspective.horizon_y / canvas_h).clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
        let vp2 = self.perspective.vp2.unwrap_or(Point2::new(
            self.width as f64 * 0.75,
            self.perspective.horizon_y,
        ));
        let vp3 = self.perspective.vp3.unwrap_or(Point2::new(
            self.width as f64 * 0.5,
            self.height as f64 * -0.4,
        ));
        PerspectiveState {
            mode: match self.perspective.mode {
                CreativePerspectiveMode::Off => PerspectiveMode::Off,
                CreativePerspectiveMode::OnePoint => PerspectiveMode::OnePoint,
                CreativePerspectiveMode::TwoPoint => PerspectiveMode::TwoPoint,
                CreativePerspectiveMode::ThreePoint => PerspectiveMode::ThreePoint,
            },
            enabled: self.perspective.enabled,
            visible: self.perspective.visible,
            horizon_y: if norm_horizon == 0.0 {
                0.0
            } else {
                norm_horizon
            },
            vp1_x: self.perspective.vp1.x,
            vp1_y: self.perspective.vp1.y,
            vp2_x: vp2.x,
            vp2_y: vp2.y,
            vp3_x: vp3.x,
            vp3_y: vp3.y,
            snap_tolerance_deg: self.perspective.snap_angle_tolerance_degrees,
        }
    }

    pub fn free_transform_view(&self) -> FreeTransformViewState {
        match self.free_transform.as_ref() {
            Some(ft) => free_transform_to_view(&ft.state, true),
            None => FreeTransformViewState {
                active: false,
                translate_x: 0.0,
                translate_y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 0.0,
                active_handle: String::new(),
            },
        }
    }

    pub fn curve_pen_add(&mut self, x: f64, y: f64, pressure: f64) {
        self.curve_pen.add_point(CurveControlPoint::with_pressure(
            Point2::new(x, y),
            pressure,
        ));
        self.mark_overlay_changed();
    }

    /// Number of active curve-pen points for UI enablement (Escape / disconnect button).
    /// Interactive `CurvePen` strokes each quadratic segment immediately on pointer-up
    /// without populating legacy `curve_pen` (`CatmullRom`), so report active anchor state.
    pub fn active_curve_point_count(&self) -> i64 {
        if !self.curve_pen.is_empty() {
            self.curve_pen.len() as i64
        } else if self.curve_pen_state.placing_segment {
            2
        } else if self.curve_pen_state.anchor.is_some() {
            1
        } else {
            0
        }
    }
}

enum LayerPixelSource<'a> {
    Direct(&'a [u32]),
    Rows {
        pixels: &'a [u32],
        rows: &'a [Vec<u32>],
    },
    AdjustOffset {
        pixels: &'a [u32],
        overflow: Option<&'a LayerOverflowBuffer>,
        dx: i32,
        dy: i32,
        crop_outside: bool,
        canvas_w: i32,
        canvas_h: i32,
    },
    TextBitmap {
        bitmap: &'a RenderedTextBitmap,
        left: i32,
        top: i32,
    },
}

impl<'a> LayerPixelSource<'a> {
    #[inline]
    fn sample(&self, x: i32, y: i32, index: usize) -> u32 {
        match *self {
            LayerPixelSource::Direct(pixels) => pixels.get(index).copied().unwrap_or(0),
            LayerPixelSource::Rows { pixels, rows } => rows
                .get(y as usize)
                .and_then(|row| row.get(x as usize))
                .or_else(|| pixels.get(index))
                .copied()
                .unwrap_or(0),
            LayerPixelSource::AdjustOffset {
                pixels,
                overflow,
                dx,
                dy,
                crop_outside,
                canvas_w,
                canvas_h,
            } => {
                if !crop_outside {
                    if let Some(ov) = overflow {
                        let sx = x - dx - ov.origin_x;
                        let sy = y - dy - ov.origin_y;
                        if sx >= 0 && sy >= 0 && sx < ov.width as i32 && sy < ov.height as i32 {
                            return ov
                                .pixels
                                .get((sy as usize) * (ov.width as usize) + (sx as usize))
                                .copied()
                                .unwrap_or(0);
                        }
                        return 0;
                    }
                }
                let sx = x - dx;
                let sy = y - dy;
                if sx >= 0 && sy >= 0 && sx < canvas_w && sy < canvas_h {
                    pixels
                        .get((sy as usize) * (canvas_w as usize) + (sx as usize))
                        .copied()
                        .unwrap_or(0)
                } else {
                    0
                }
            }
            LayerPixelSource::TextBitmap { bitmap, left, top } => {
                let lx = x - left;
                let ly = y - top;
                if lx < 0 || ly < 0 || lx >= bitmap.width as i32 || ly >= bitmap.height as i32 {
                    return 0;
                }
                let off = ((ly as usize) * (bitmap.width as usize) + (lx as usize)) * 4;
                let a = bitmap.pixels[off + 3] as u32;
                if a == 0 {
                    return 0;
                }
                let r = bitmap.pixels[off] as u32;
                let g = bitmap.pixels[off + 1] as u32;
                let b = bitmap.pixels[off + 2] as u32;
                (a << 24) | (r << 16) | (g << 8) | b
            }
        }
    }
}

struct PreparedLayer<'a> {
    opacity_u8: u32,
    clipping_mask: bool,
    blend_mode: CanvasLayerBlendMode,
    source: LayerPixelSource<'a>,
}

/// Fast exact integer division by 255 with rounding (`(x + 127) / 255` for all `x <= 255 * 255`).
#[inline(always)]
fn div_255_round(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

/// Write straight RGBA8 and premultiplied BGRA8 simultaneously for a single ARGB pixel.
#[inline(always)]
fn write_rgba_and_bgra_premul(rgba_slot: &mut [u8], bgra_slot: &mut [u8], color: u32) {
    let r = ((color >> 16) & 0xff) as u8;
    let g = ((color >> 8) & 0xff) as u8;
    let b = (color & 0xff) as u8;
    let a = ((color >> 24) & 0xff) as u8;
    rgba_slot[0] = r;
    rgba_slot[1] = g;
    rgba_slot[2] = b;
    rgba_slot[3] = a;
    if a == 255 {
        bgra_slot[0] = b;
        bgra_slot[1] = g;
        bgra_slot[2] = r;
        bgra_slot[3] = 255;
    } else if a == 0 {
        bgra_slot[0] = 0;
        bgra_slot[1] = 0;
        bgra_slot[2] = 0;
        bgra_slot[3] = 0;
    } else {
        let a32 = a as u32;
        bgra_slot[0] = div_255_round(b as u32 * a32) as u8;
        bgra_slot[1] = div_255_round(g as u32 * a32) as u8;
        bgra_slot[2] = div_255_round(r as u32 * a32) as u8;
        bgra_slot[3] = a;
    }
}

/// Fast pure-integer `Normal` (Porter-Duff Source-Over) blending for ARGB (`0xAARRGGBB`) pixels,
/// avoiding per-pixel `f64` conversion while keeping rounding precision within 0–1 LSB.
#[inline(always)]
fn blend_normal_fast_argb(dst: u32, src: u32) -> u32 {
    let sa = (src >> 24) & 0xff;
    if sa == 0 {
        return dst;
    }
    let da = (dst >> 24) & 0xff;
    if sa == 255 || da == 0 {
        return src;
    }
    let inv_sa = 255 - sa;
    if da == 255 {
        let sr = (src >> 16) & 0xff;
        let sg = (src >> 8) & 0xff;
        let sb = src & 0xff;
        let dr = (dst >> 16) & 0xff;
        let dg = (dst >> 8) & 0xff;
        let db = dst & 0xff;
        let r = div_255_round(sr * sa + dr * inv_sa);
        let g = div_255_round(sg * sa + dg * inv_sa);
        let b = div_255_round(sb * sa + db * inv_sa);
        return 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }
    let da_eff = div_255_round(da * inv_sa);
    let out_a = sa + da_eff;
    if out_a == 0 {
        return 0;
    }
    let sr = (src >> 16) & 0xff;
    let sg = (src >> 8) & 0xff;
    let sb = src & 0xff;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let half = out_a >> 1;
    let r = ((sr * sa + dr * da_eff + half) / out_a).min(255);
    let g = ((sg * sa + dg * da_eff + half) / out_a).min(255);
    let b = ((sb * sa + db * da_eff + half) / out_a).min(255);
    (out_a.min(255) << 24) | (r << 16) | (g << 8) | b
}

#[inline(always)]
fn composite_single_layer(
    layer: &PreparedLayer<'_>,
    x: i32,
    y: i32,
    index: usize,
    color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    if layer.opacity_u8 == 0 {
        if !layer.clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    let src = layer.source.sample(x, y, index);
    let src_a = (src >> 24) & 0xff;
    if !layer.clipping_mask && src_a == 0 {
        clip_mask = 0;
    }
    if src_a == 0 {
        return (color, clip_mask);
    }
    let mut effective_a = if layer.opacity_u8 == 255 {
        src_a
    } else {
        div_255_round(src_a * layer.opacity_u8)
    };
    if layer.clipping_mask {
        if clip_mask == 0 {
            return (color, clip_mask);
        }
        effective_a = div_255_round(effective_a * clip_mask as u32);
    }
    if effective_a == 0 {
        if !layer.clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    if !layer.clipping_mask {
        clip_mask = effective_a as u8;
    }
    let effective_color = (effective_a << 24) | (src & 0x00FF_FFFF);
    let out_color = if (color >> 24) == 0 {
        effective_color
    } else if layer.blend_mode == CanvasLayerBlendMode::Normal {
        blend_normal_fast_argb(color, effective_color)
    } else {
        blend_argb(color, effective_color, layer.blend_mode, index)
    };
    (out_color, clip_mask)
}

#[inline]
fn composite_layers_step(
    layers: &[PreparedLayer<'_>],
    x: i32,
    y: i32,
    index: usize,
    mut color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    for layer in layers {
        (color, clip_mask) = composite_single_layer(layer, x, y, index, color, clip_mask);
    }
    (color, clip_mask)
}

#[inline]
fn composite_pixel_argb(layers: &[PreparedLayer<'_>], x: i32, y: i32, index: usize) -> u32 {
    composite_layers_step(layers, x, y, index, 0, 0).0
}

enum PreparedNode<'a> {
    Leaf(PreparedLayer<'a>),
    Group {
        opacity_u8: u32,
        clipping_mask: bool,
        blend_mode: CanvasLayerBlendMode,
        pass_through: bool,
        children: Vec<PreparedNode<'a>>,
    },
}

#[inline(always)]
fn lerp_premul_argb_u8(dst: u32, src: u32, factor_u8: u32) -> u32 {
    if factor_u8 == 0 {
        return dst;
    }
    if factor_u8 >= 255 {
        return src;
    }
    let inv = 255 - factor_u8;
    let da = (dst >> 24) & 0xff;
    let sa = (src >> 24) & 0xff;
    let out_a = div_255_round(da * inv + sa * factor_u8);
    if out_a == 0 {
        return 0;
    }
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let sr = (src >> 16) & 0xff;
    let sg = (src >> 8) & 0xff;
    let sb = src & 0xff;

    let r_num = dr * da * inv + sr * sa * factor_u8;
    let g_num = dg * da * inv + sg * sa * factor_u8;
    let b_num = db * da * inv + sb * sa * factor_u8;
    let denom = out_a * 255;
    let half = denom >> 1;
    let r = ((r_num + half) / denom).min(255);
    let g = ((g_num + half) / denom).min(255);
    let b = ((b_num + half) / denom).min(255);
    (out_a.min(255) << 24) | (r << 16) | (g << 8) | b
}

#[inline(always)]
fn composite_argb_pixel_onto(
    src: u32,
    opacity_u8: u32,
    clipping_mask: bool,
    blend_mode: CanvasLayerBlendMode,
    index: usize,
    color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    if opacity_u8 == 0 {
        if !clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    let src_a = (src >> 24) & 0xff;
    if !clipping_mask && src_a == 0 {
        clip_mask = 0;
    }
    if src_a == 0 {
        return (color, clip_mask);
    }
    let mut effective_a = if opacity_u8 == 255 {
        src_a
    } else {
        div_255_round(src_a * opacity_u8)
    };
    if clipping_mask {
        if clip_mask == 0 {
            return (color, clip_mask);
        }
        effective_a = div_255_round(effective_a * clip_mask as u32);
    }
    if effective_a == 0 {
        if !clipping_mask {
            clip_mask = 0;
        }
        return (color, clip_mask);
    }
    if !clipping_mask {
        clip_mask = effective_a as u8;
    }
    let effective_color = (effective_a << 24) | (src & 0x00FF_FFFF);
    let out_color = if (color >> 24) == 0 {
        effective_color
    } else if blend_mode == CanvasLayerBlendMode::Normal
        || blend_mode == CanvasLayerBlendMode::PassThrough
    {
        blend_normal_fast_argb(color, effective_color)
    } else {
        blend_argb(color, effective_color, blend_mode, index)
    };
    (out_color, clip_mask)
}

fn composite_nodes_step(
    nodes: &[PreparedNode<'_>],
    x: i32,
    y: i32,
    index: usize,
    mut color: u32,
    mut clip_mask: u8,
) -> (u32, u8) {
    for node in nodes {
        match node {
            PreparedNode::Leaf(layer) => {
                (color, clip_mask) = composite_single_layer(layer, x, y, index, color, clip_mask);
            }
            PreparedNode::Group {
                opacity_u8,
                clipping_mask,
                blend_mode,
                pass_through,
                children,
            } => {
                if *opacity_u8 == 0 || children.is_empty() {
                    if !*clipping_mask {
                        clip_mask = 0;
                    }
                    continue;
                }
                if *pass_through {
                    if *opacity_u8 == 255 && !*clipping_mask {
                        (color, clip_mask) =
                            composite_nodes_step(children, x, y, index, color, clip_mask);
                    } else {
                        let mask_u8 = if *clipping_mask {
                            if clip_mask == 0 {
                                continue;
                            }
                            div_255_round(*opacity_u8 * clip_mask as u32)
                        } else {
                            *opacity_u8
                        };
                        let (g_color, _) =
                            composite_nodes_step(children, x, y, index, color, clip_mask);
                        color = lerp_premul_argb_u8(color, g_color, mask_u8);
                        if !*clipping_mask {
                            clip_mask = ((g_color >> 24) & 0xff) as u8;
                        }
                    }
                } else {
                    let (group_px, _) = composite_nodes_step(children, x, y, index, 0, 0);
                    (color, clip_mask) = composite_argb_pixel_onto(
                        group_px,
                        *opacity_u8,
                        *clipping_mask,
                        *blend_mode,
                        index,
                        color,
                        clip_mask,
                    );
                }
            }
        }
    }
    (color, clip_mask)
}

#[inline]
fn composite_nodes_pixel_argb(
    nodes: &[PreparedNode<'_>],
    x: i32,
    y: i32,
    index: usize,
) -> u32 {
    composite_nodes_step(nodes, x, y, index, 0, 0).0
}

// =============================================================================
// Filter Execution Helper (all 12 layer filters)
// =============================================================================

#[inline]
fn filter_round_channel(value: f32) -> u8 {
    let i = value.round() as i32;
    if i <= 0 {
        0
    } else if i >= 255 {
        255
    } else {
        i as u8
    }
}

#[inline]
fn filter_rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let mut hue = if delta <= 0.0 {
        0.0
    } else if (max - rf).abs() < f32::EPSILON {
        60.0 * (((gf - bf) / delta) % 6.0)
    } else if (max - gf).abs() < f32::EPSILON {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    if hue < 0.0 {
        hue += 360.0;
    }
    let saturation = if max <= 0.0 { 0.0 } else { delta / max };
    (hue, saturation, max)
}

#[inline]
fn filter_hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    if s <= 0.0 {
        let value = filter_round_channel(v * 255.0);
        return (value, value, value);
    }
    let hh = (h % 360.0 + 360.0) % 360.0;
    let c = v * s;
    let x = c * (1.0 - ((hh / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if hh < 60.0 {
        (c, x, 0.0)
    } else if hh < 120.0 {
        (x, c, 0.0)
    } else if hh < 180.0 {
        (0.0, c, x)
    } else if hh < 240.0 {
        (0.0, x, c)
    } else if hh < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        filter_round_channel((r1 + m) * 255.0),
        filter_round_channel((g1 + m) * 255.0),
        filter_round_channel((b1 + m) * 255.0),
    )
}

#[inline]
fn filter_scan_paper_pixel(
    r: u8,
    g: u8,
    b: u8,
    tone_mapping_enabled: bool,
    black_norm: f32,
    inv_range: f32,
    gamma: f32,
) -> u32 {
    const WHITE_MAX: i32 = 190;
    const WHITE_DELTA: i32 = 90;
    const COLOR_DIST_SQ: i32 = 180 * 180;
    const BLACK_DIST_SQ: i32 = 320 * 320;

    let max_channel = r.max(g).max(b) as i32;
    let min_channel = r.min(g).min(b) as i32;
    let delta = max_channel - min_channel;
    if tone_mapping_enabled {
        let luminance = (r as f32 * 0.299 + g as f32 * 0.587 + b as f32 * 0.114) / 255.0;
        let mut normalized = ((luminance - black_norm) * inv_range).clamp(0.0, 1.0);
        normalized = normalized.powf(gamma).clamp(0.0, 1.0);
        let gray = filter_round_channel(normalized * 255.0) as i32;
        if gray >= WHITE_MAX && delta <= WHITE_DELTA {
            return 0;
        }
    } else if max_channel >= WHITE_MAX && delta <= WHITE_DELTA {
        return 0;
    }

    let r2 = r as i32 * r as i32;
    let g2 = g as i32 * g as i32;
    let b2 = b as i32 * b as i32;
    let dr = 255 - r as i32;
    let dg = 255 - g as i32;
    let db = 255 - b as i32;

    let dist_red = dr * dr + g2 + b2;
    let dist_green = r2 + dg * dg + b2;
    let dist_blue = r2 + g2 + db * db;
    let mut min_dist = dist_red;
    let mut mapped = 0xFFFF_0000u32;
    if dist_green < min_dist {
        min_dist = dist_green;
        mapped = 0xFF00_FF00;
    }
    if dist_blue < min_dist {
        min_dist = dist_blue;
        mapped = 0xFF00_00FF;
    }
    if min_dist <= COLOR_DIST_SQ {
        return mapped;
    }
    let dist_black = r2 + g2 + b2;
    if dist_black <= BLACK_DIST_SQ {
        return 0xFF00_0000;
    }
    0
}

/// Intersect pixel-centre scanlines with a closed path, using even-odd winding.
/// Selection and fill share the geometry but have different rounding rules.
fn polygon_spans(
    points: &[Point2],
    rows: impl Iterator<Item = usize>,
    mut emit: impl FnMut(usize, f64, f64),
) {
    let n = points.len();
    let mut intersections = Vec::with_capacity(n);

    for y in rows {
        let sy = y as f64 + 0.5;
        intersections.clear();
        for i in 0..n {
            let a = points[i];
            let b = points[(i + 1) % n];
            if (a.y <= sy && b.y > sy) || (b.y <= sy && a.y > sy) {
                let t = (sy - a.y) / (b.y - a.y);
                intersections.push(a.x + t * (b.x - a.x));
            }
        }
        if intersections.len() < 2 {
            continue;
        }
        intersections.sort_by(|a, b| a.total_cmp(b));
        for pair in intersections.chunks_exact(2) {
            emit(y, pair[0], pair[1]);
        }
    }
}

/// Region hint for per-pixel filters whose output is invariant on transparent (`alpha == 0`) pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterRegion {
    Full,
    Empty,
    Rect(u32, u32, u32, u32),
}

impl FilterRegion {
    pub fn from_content_bbox(bbox: Option<(u32, u32, u32, u32)>) -> Self {
        match bbox {
            Some((x0, y0, x1, y1)) if x0 < x1 && y0 < y1 => Self::Rect(x0, y0, x1, y1),
            _ => Self::Empty,
        }
    }
}

/// Returns `true` when the given filter parameters are an exact no-op (identity transform).
pub fn filter_is_identity(session: &FilterSessionState) -> bool {
    match session.kind {
        FilterKind::HueSaturation => {
            session.hue.abs() <= 1e-6
                && session.saturation.abs() <= 1e-6
                && session.lightness.abs() <= 1e-6
        }
        FilterKind::BrightnessContrast => {
            session.brightness.abs() <= 1e-6 && session.contrast.abs() <= 1e-6
        }
        FilterKind::GaussianBlur => session.gaussian_blur_radius <= 1e-6,
        FilterKind::EdgeSoftening => session.edge_softening_level <= 0,
        FilterKind::LineNarrow => session.line_narrow_px <= 0.0,
        FilterKind::FillExpand => session.fill_expand_px <= 0.0,
        FilterKind::LeakRemoval => session.leak_removal_px <= 0,
        FilterKind::BlackWhite
        | FilterKind::Binarize
        | FilterKind::ScanPaperDrawing
        | FilterKind::Invert
        | FilterKind::ColorRange => false,
    }
}

fn supports_downsampled_preview(session: &FilterSessionState) -> bool {
    // Resampling alone can remove a thin stroke or overwhelm a subpixel adjustment.
    // Keep the original grid for fine adjustments and all edge softening levels.
    match session.kind {
        FilterKind::LineNarrow => session.line_narrow_px > 1.0,
        FilterKind::FillExpand => session.fill_expand_px > 1.0,
        FilterKind::GaussianBlur | FilterKind::LeakRemoval | FilterKind::ColorRange => true,
        _ => false,
    }
}

/// Decide whether a heavy spatial/quantization filter should render a fast downsampled first-stage
/// preview before the 100% full-resolution refinement pass.
pub fn filter_fast_preview_dimensions(
    width: u32,
    height: u32,
    session: &FilterSessionState,
) -> Option<(u32, u32)> {
    if !supports_downsampled_preview(session) || filter_is_identity(session) {
        return None;
    }
    if width < 64 || height < 64 {
        return None;
    }
    let pixel_count = (width as u64).saturating_mul(height as u64);
    let longest = width.max(height);
    let large_canvas = pixel_count > 640 * 640 || longest > 768;
    let large_blur_radius = session.kind == FilterKind::GaussianBlur
        && session.gaussian_blur_radius > 16.0
        && longest > 256;
    if !large_canvas && !large_blur_radius {
        return None;
    }
    let target_max_side: u32 = if large_canvas {
        768
    } else {
        (longest / 2).clamp(128, 512)
    };
    if longest <= target_max_side {
        return None;
    }
    let scale = (target_max_side as f64) / (longest as f64);
    let dw = ((width as f64 * scale).round() as u32).max(16).min(width);
    let dh = ((height as f64 * scale).round() as u32).max(16).min(height);
    if dw >= width && dh >= height {
        return None;
    }
    Some((dw, dh))
}

fn scaled_filter_session(session: &FilterSessionState, scale: f64) -> FilterSessionState {
    let mut s = session.clone();
    match s.kind {
        FilterKind::GaussianBlur => {
            if s.gaussian_blur_radius > 0.0 {
                s.gaussian_blur_radius = (s.gaussian_blur_radius * scale).max(0.5);
            }
        }
        FilterKind::LineNarrow => s.line_narrow_px *= scale,
        FilterKind::FillExpand => s.fill_expand_px *= scale,
        FilterKind::LeakRemoval => {
            if s.leak_removal_px > 0 {
                s.leak_removal_px = ((s.leak_removal_px as f64) * scale).round().max(1.0) as i64;
            }
        }
        _ => {}
    }
    s
}

/// Premultiplied-alpha bilinear ARGB8888 resampler used by the two-stage fast filter preview.
pub fn resample_argb_bilinear(
    src: &[u32],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u32> {
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if dw == 0 || dh == 0 {
        return Vec::new();
    }
    if sw == 0 || sh == 0 || src.len() < sw * sh {
        return vec![0u32; dw * dh];
    }
    if sw == dw && sh == dh {
        return src[..sw * sh].to_vec();
    }

    let mut x0_lut = Vec::with_capacity(dw);
    let mut x1_lut = Vec::with_capacity(dw);
    let mut wx_lut = Vec::with_capacity(dw);
    let x_ratio = (sw as f32) / (dw as f32);
    let max_sx = (sw - 1) as f32;
    for x in 0..dw {
        let fx = ((x as f32 + 0.5) * x_ratio - 0.5).clamp(0.0, max_sx);
        let x0 = fx.floor() as usize;
        let x1 = (x0 + 1).min(sw - 1);
        x0_lut.push(x0);
        x1_lut.push(x1);
        wx_lut.push(fx - x0 as f32);
    }

    let y_ratio = (sh as f32) / (dh as f32);
    let max_sy = (sh - 1) as f32;
    let mut out = vec![0u32; dw * dh];

    let process_row = |y: usize, dst_row: &mut [u32]| {
        let fy = ((y as f32 + 0.5) * y_ratio - 0.5).clamp(0.0, max_sy);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f32;
        let inv_wy = 1.0 - wy;
        let row0 = &src[y0 * sw..(y0 + 1) * sw];
        let row1 = &src[y1 * sw..(y1 + 1) * sw];
        for x in 0..dw {
            let x0 = x0_lut[x];
            let x1 = x1_lut[x];
            let p00 = row0[x0];
            let p10 = row0[x1];
            let p01 = row1[x0];
            let p11 = row1[x1];
            if (p00 | p10 | p01 | p11) == 0 {
                dst_row[x] = 0;
                continue;
            }
            let wx = wx_lut[x];
            let inv_wx = 1.0 - wx;
            let w00 = inv_wx * inv_wy;
            let w10 = wx * inv_wy;
            let w01 = inv_wx * wy;
            let w11 = wx * wy;

            let a00 = ((p00 >> 24) & 0xff) as f32;
            let a10 = ((p10 >> 24) & 0xff) as f32;
            let a01 = ((p01 >> 24) & 0xff) as f32;
            let a11 = ((p11 >> 24) & 0xff) as f32;
            let out_a = w00 * a00 + w10 * a10 + w01 * a01 + w11 * a11;
            if out_a <= 0.5 {
                dst_row[x] = 0;
                continue;
            }
            let inv_a = 1.0 / out_a;
            let wa00 = w00 * a00;
            let wa10 = w10 * a10;
            let wa01 = w01 * a01;
            let wa11 = w11 * a11;
            let r = (wa00 * (((p00 >> 16) & 0xff) as f32)
                + wa10 * (((p10 >> 16) & 0xff) as f32)
                + wa01 * (((p01 >> 16) & 0xff) as f32)
                + wa11 * (((p11 >> 16) & 0xff) as f32))
                * inv_a;
            let g = (wa00 * (((p00 >> 8) & 0xff) as f32)
                + wa10 * (((p10 >> 8) & 0xff) as f32)
                + wa01 * (((p01 >> 8) & 0xff) as f32)
                + wa11 * (((p11 >> 8) & 0xff) as f32))
                * inv_a;
            let b = (wa00 * ((p00 & 0xff) as f32)
                + wa10 * ((p10 & 0xff) as f32)
                + wa01 * ((p01 & 0xff) as f32)
                + wa11 * ((p11 & 0xff) as f32))
                * inv_a;
            let oa = filter_round_channel(out_a) as u32;
            let or = filter_round_channel(r) as u32;
            let og = filter_round_channel(g) as u32;
            let ob = filter_round_channel(b) as u32;
            dst_row[x] = (oa << 24) | (or << 16) | (og << 8) | ob;
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        if dw * dh >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
            out.par_chunks_exact_mut(dw)
                .enumerate()
                .for_each(|(y, row)| process_row(y, row));
            return out;
        }
    }
    for (y, row) in out.chunks_exact_mut(dw).enumerate() {
        process_row(y, row);
    }
    out
}

/// Interpolate in premultiplied space so partial fills on a transparent layer
/// retain their RGB and partial clears reduce alpha without darkening the edge.
#[inline]
pub(crate) fn mix_selected_argb(before: u32, after: u32, coverage: u8) -> u32 {
    if coverage == 0 || before == after {
        return before;
    }
    if coverage == 255 {
        return after;
    }
    let m = u32::from(coverage);
    let w0 = (before >> 24) * (255 - m);
    let w1 = (after >> 24) * m;
    let sum = w0 + w1;
    let alpha = div_255_round(sum);
    if alpha == 0 {
        return 0;
    }
    let channel = |shift: u32| {
        (((before >> shift) & 255) * w0 + ((after >> shift) & 255) * w1 + sum / 2) / sum
    };
    (alpha << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Merge filtered ARGB pixels with `orig` under an optional byte selection mask (parallel on native).
pub fn merge_filtered_with_selection(
    orig: &[u32],
    filtered: Vec<u32>,
    width: u32,
    mask: Option<&[u8]>,
) -> Vec<u32> {
    let Some(mask) = mask else {
        return filtered;
    };
    let len = orig.len().min(filtered.len()).min(mask.len());
    let mut merged = orig.to_vec();
    let merge = |offset: usize, pixels: &mut [u32]| {
        for ((px, &v), &coverage) in pixels
            .iter_mut()
            .zip(&filtered[offset..])
            .zip(&mask[offset..])
        {
            *px = mix_selected_argb(*px, v, coverage);
        }
    };
    #[cfg(not(target_family = "wasm"))]
    {
        if len >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
            let row_w = (width as usize).max(1);
            let chunk_len = row_w * ((4096 / row_w).max(1));
            merged[..len]
                .par_chunks_mut(chunk_len)
                .enumerate()
                .for_each(|(ci, dst_chunk)| merge(ci * chunk_len, dst_chunk));
            return merged;
        }
    }
    merge(0, &mut merged[..len]);
    merged
}

fn map_argb_region_parallel<F>(
    src: &[u32],
    width: u32,
    height: u32,
    region: FilterRegion,
    selection_mask: Option<&[u8]>,
    f: F,
) -> Vec<u32>
where
    F: Fn(u32) -> u32 + Sync,
{
    let w = width as usize;
    let h = height as usize;
    if src.is_empty() || w == 0 || h == 0 {
        return src.to_vec();
    }
    let apply_masked = |px: u32, coverage: u8| {
        if coverage == 0 {
            px
        } else {
            mix_selected_argb(px, f(px), coverage)
        }
    };
    match region {
        FilterRegion::Empty => src.to_vec(),
        FilterRegion::Rect(rx0, ry0, rx1, ry1) if src.len() >= w * h => {
            let x0 = (rx0 as usize).min(w);
            let y0 = (ry0 as usize).min(h);
            let x1 = (rx1 as usize).min(w);
            let y1 = (ry1 as usize).min(h);
            if x0 >= x1 || y0 >= y1 {
                return src.to_vec();
            }
            let mut out = src.to_vec();
            let bbox_pixels = (x1 - x0) * (y1 - y0);
            let slice_start = y0 * w;
            let slice_end = y1 * w;
            let dst_band = &mut out[slice_start..slice_end];

            let apply_row = |rel_y: usize, row: &mut [u32]| {
                let row_base = (y0 + rel_y) * w;
                if let Some(mask) = selection_mask {
                    if let Some(m_row) = mask.get(row_base + x0..) {
                        for (px, &coverage) in row[x0..x1].iter_mut().zip(m_row) {
                            *px = apply_masked(*px, coverage);
                        }
                    }
                } else {
                    for px in &mut row[x0..x1] {
                        *px = f(*px);
                    }
                }
            };

            #[cfg(not(target_family = "wasm"))]
            {
                if bbox_pixels >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
                    let rows_per_chunk = (4096 / (x1 - x0).max(1)).max(1);
                    let chunk_len = w * rows_per_chunk;
                    dst_band
                        .par_chunks_mut(chunk_len)
                        .enumerate()
                        .for_each(|(ci, chunk)| {
                            let base_rel_y = ci * rows_per_chunk;
                            for (ry, row) in chunk.chunks_exact_mut(w).enumerate() {
                                apply_row(base_rel_y + ry, row);
                            }
                        });
                    return out;
                }
            }
            for (rel_y, row) in dst_band.chunks_exact_mut(w).enumerate() {
                apply_row(rel_y, row);
            }
            out
        }
        _ => {
            let mut out = vec![0u32; src.len()];
            let row_w = w.max(1);
            #[cfg(not(target_family = "wasm"))]
            {
                if src.len() >= COMPOSITE_PARALLEL_PIXEL_THRESHOLD {
                    let rows_per_chunk = (4096 / row_w).max(1);
                    let chunk_len = row_w * rows_per_chunk;
                    out.par_chunks_mut(chunk_len)
                        .zip(src.par_chunks(chunk_len))
                        .enumerate()
                        .for_each(|(ci, (dst_chunk, src_chunk))| {
                            if let Some(mask) = selection_mask {
                                let base = ci * chunk_len;
                                if let Some(m_slice) = mask.get(base..base + dst_chunk.len()) {
                                    for ((d, &s), &mv) in dst_chunk
                                        .iter_mut()
                                        .zip(src_chunk.iter())
                                        .zip(m_slice.iter())
                                    {
                                        *d = apply_masked(s, mv);
                                    }
                                } else {
                                    for (off, (d, &s)) in
                                        dst_chunk.iter_mut().zip(src_chunk.iter()).enumerate()
                                    {
                                        let coverage = mask.get(base + off).copied().unwrap_or(0);
                                        *d = apply_masked(s, coverage);
                                    }
                                }
                            } else {
                                for (d, &s) in dst_chunk.iter_mut().zip(src_chunk.iter()) {
                                    *d = f(s);
                                }
                            }
                        });
                    return out;
                }
            }
            if let Some(mask) = selection_mask {
                for (i, (d, &s)) in out.iter_mut().zip(src.iter()).enumerate() {
                    *d = apply_masked(s, mask.get(i).copied().unwrap_or(0));
                }
            } else {
                for (d, &s) in out.iter_mut().zip(src.iter()) {
                    *d = f(s);
                }
            }
            out
        }
    }
}

/// Apply a filter with optional `FilterRegion` (`content_bbox`) acceleration and optional
/// selection mask fusion, returning `(result_argb, optional_color_range_count)`.
pub fn apply_filter_pixels_with_meta(
    src_argb: &[u32],
    width: u32,
    height: u32,
    session: &FilterSessionState,
    region: FilterRegion,
    selection_mask: Option<&[u8]>,
) -> (Vec<u32>, Option<i64>) {
    match session.kind {
        FilterKind::HueSaturation => {
            let hue_delta = session.hue as f32;
            let sat_delta = (session.saturation as f32) / 100.0;
            let val_delta = (session.lightness as f32) / 100.0;
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let a = px & 0xFF00_0000;
                    if a == 0 {
                        return px;
                    }
                    let r = ((px >> 16) & 0xff) as u8;
                    let g = ((px >> 8) & 0xff) as u8;
                    let b = (px & 0xff) as u8;
                    let (mut hue, mut sat, mut val) = filter_rgb_to_hsv(r, g, b);
                    hue = (hue + hue_delta) % 360.0;
                    if hue < 0.0 {
                        hue += 360.0;
                    }
                    sat = (sat + sat_delta).clamp(0.0, 1.0);
                    val = (val + val_delta).clamp(0.0, 1.0);
                    let (nr, ng, nb) = filter_hsv_to_rgb(hue, sat, val);
                    a | ((nr as u32) << 16) | ((ng as u32) << 8) | (nb as u32)
                });
            (out, None)
        }
        FilterKind::BrightnessContrast => {
            let brightness_offset = (session.brightness as f32) / 100.0 * 255.0;
            let contrast_factor = (1.0 + (session.contrast as f32) / 100.0).max(0.0);
            let mut lut = [0u8; 256];
            for (i, slot) in lut.iter_mut().enumerate() {
                let adjusted = ((i as f32 - 128.0) * contrast_factor + 128.0 + brightness_offset)
                    .clamp(0.0, 255.0);
                *slot = filter_round_channel(adjusted);
            }
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let a = px & 0xFF00_0000;
                    if a == 0 {
                        return px;
                    }
                    let nr = lut[((px >> 16) & 0xff) as usize];
                    let ng = lut[((px >> 8) & 0xff) as usize];
                    let nb = lut[(px & 0xff) as usize];
                    a | ((nr as u32) << 16) | ((ng as u32) << 8) | (nb as u32)
                });
            (out, None)
        }
        FilterKind::BlackWhite => {
            let black = (session.bw_black as f32).clamp(0.0, 100.0) / 100.0;
            let white = (session.bw_white as f32).clamp(0.0, 100.0) / 100.0;
            let safe_white = (black + (1.0 / 100.0)).max(white);
            let inv_range = 1.0 / (safe_white - black).max(0.0001);
            let gamma = 2.0_f32.powf((session.bw_midtone as f32) / 100.0);
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let a = px & 0xFF00_0000;
                    if a == 0 {
                        return px;
                    }
                    let r = ((px >> 16) & 0xff) as f32;
                    let g = ((px >> 8) & 0xff) as f32;
                    let b = (px & 0xff) as f32;
                    let luminance = (r * 0.299 + g * 0.587 + b * 0.114) / 255.0;
                    let mut normalized = ((luminance - black) * inv_range).clamp(0.0, 1.0);
                    normalized = normalized.powf(gamma).clamp(0.0, 1.0);
                    let gray = filter_round_channel(normalized * 255.0) as u32;
                    a | (gray << 16) | (gray << 8) | gray
                });
            (out, None)
        }
        FilterKind::Binarize => {
            let threshold = session.binarize_threshold.clamp(0, 255) as u8;
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let alpha = ((px >> 24) & 0xff) as u8;
                    if alpha == 0 {
                        return px;
                    }
                    if alpha >= threshold {
                        0xFF00_0000 | (px & 0x00FF_FFFF)
                    } else {
                        0
                    }
                });
            (out, None)
        }
        FilterKind::ScanPaperDrawing => {
            let black_point = session.bw_black as f32;
            let white_point = session.bw_white as f32;
            let mid_tone = session.bw_midtone as f32;
            let tone_mapping_enabled = black_point.abs() > 1e-6
                || (white_point - 100.0).abs() > 1e-6
                || mid_tone.abs() > 1e-6;
            let black_norm = black_point.clamp(0.0, 100.0) / 100.0;
            let white_norm = white_point.clamp(0.0, 100.0) / 100.0;
            let safe_white = (black_norm + (1.0 / 100.0)).max(white_norm);
            let inv_range = 1.0 / (safe_white - black_norm).max(0.0001);
            let gamma = 2.0_f32.powf(mid_tone.clamp(-100.0, 100.0) / 100.0);
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    if (px >> 24) == 0 {
                        return px;
                    }
                    let r = ((px >> 16) & 0xff) as u8;
                    let g = ((px >> 8) & 0xff) as u8;
                    let b = (px & 0xff) as u8;
                    filter_scan_paper_pixel(
                        r,
                        g,
                        b,
                        tone_mapping_enabled,
                        black_norm,
                        inv_range,
                        gamma,
                    )
                });
            (out, None)
        }
        FilterKind::Invert => {
            let out =
                map_argb_region_parallel(src_argb, width, height, region, selection_mask, |px| {
                    let a = px & 0xFF00_0000;
                    if a == 0 {
                        px
                    } else {
                        a | ((!px) & 0x00FF_FFFF)
                    }
                });
            (out, None)
        }
        FilterKind::EdgeSoftening => {
            let level = session.edge_softening_level.clamp(0, 9) as u32;
            let filtered = antialias_argb(src_argb, width, height, level);
            (
                merge_filtered_with_selection(src_argb, filtered, width, selection_mask),
                None,
            )
        }
        FilterKind::ColorRange => {
            let rgba = argb_to_rgba(src_argb);
            let target = session.color_range_target_colors.clamp(1, 256) as usize;
            let res = reduce_color_range(Some(&rgba), None, target);
            let (filtered, color_count) = match res.bitmap {
                Some(b) => {
                    let count = count_layer_colors(Some(&b), None) as i64;
                    (rgba_to_argb(&b), Some(count))
                }
                None => (
                    src_argb.to_vec(),
                    Some(count_layer_colors(Some(&rgba), None) as i64),
                ),
            };
            (
                merge_filtered_with_selection(src_argb, filtered, width, selection_mask),
                color_count,
            )
        }
        FilterKind::GaussianBlur
        | FilterKind::LeakRemoval
        | FilterKind::LineNarrow
        | FilterKind::FillExpand => {
            let rgba = argb_to_rgba(src_argb);
            let (filter_type, p0, p1, p2, p3) = match session.kind {
                FilterKind::GaussianBlur => (
                    3u32,
                    session.gaussian_blur_radius.clamp(0.0, 1000.0) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                FilterKind::LeakRemoval => (
                    4u32,
                    session.leak_removal_px.clamp(0, 20) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                FilterKind::LineNarrow => (
                    5u32,
                    session.line_narrow_px.clamp(0.0, 20.0) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                FilterKind::FillExpand => (
                    6u32,
                    session.fill_expand_px.clamp(0.0, 20.0) as f32,
                    0.0,
                    0.0,
                    0.0,
                ),
                _ => unreachable!(),
            };
            let res = cpu_filters_apply_filter_rgba_bytes(
                rgba,
                width,
                height,
                filter_type,
                p0,
                p1,
                p2,
                p3,
            );
            let filtered = rgba_to_argb(&res.pixels);
            (
                merge_filtered_with_selection(src_argb, filtered, width, selection_mask),
                None,
            )
        }
    }
}

/// Stage-1 fast downsampled preview for heavy spatial/quantization filters on large canvases.
pub fn compute_filter_fast_preview(
    orig: &[u32],
    width: u32,
    height: u32,
    preview_w: u32,
    preview_h: u32,
    session: &FilterSessionState,
    selection_mask: Option<&[u8]>,
) -> (Vec<u32>, Option<i64>) {
    let scale = (preview_w as f64) / (width.max(1) as f64);
    let scaled_session = scaled_filter_session(session, scale);
    let down = resample_argb_bilinear(orig, width, height, preview_w, preview_h);
    let (filtered_down, color_count) = apply_filter_pixels_with_meta(
        &down,
        preview_w,
        preview_h,
        &scaled_session,
        FilterRegion::Full,
        None,
    );
    let upscaled = resample_argb_bilinear(&filtered_down, preview_w, preview_h, width, height);
    let merged = merge_filtered_with_selection(orig, upscaled, width, selection_mask);
    (merged, color_count)
}

/// Shared by the preview worker, synchronous preview, and immediate commit.
pub(crate) fn compute_layer_filter_preview(
    orig: &Arc<Vec<u32>>,
    width: u32,
    height: u32,
    session: &FilterSessionState,
    content_bbox: Option<(u32, u32, u32, u32)>,
    selection_mask: Option<&[u8]>,
    edges: Option<&EdgeSofteningPreview>,
) -> (Vec<u32>, Option<i64>) {
    if let Some(edges) = edges
        .filter(|e| session.kind == FilterKind::EdgeSoftening && e.matches(orig, width, height))
    {
        let level = session.edge_softening_level.clamp(0, 9) as u32;
        let filtered = edges.render(level);
        return (
            merge_filtered_with_selection(orig, filtered, width, selection_mask),
            None,
        );
    }
    compute_filter_full_preview(orig, width, height, session, content_bbox, selection_mask)
}

/// 100% full-resolution exact filter evaluation (with `content_bbox` acceleration for per-pixel filters).
pub fn compute_filter_full_preview(
    orig: &[u32],
    width: u32,
    height: u32,
    session: &FilterSessionState,
    content_bbox: Option<(u32, u32, u32, u32)>,
    selection_mask: Option<&[u8]>,
) -> (Vec<u32>, Option<i64>) {
    let region = FilterRegion::from_content_bbox(content_bbox);
    apply_filter_pixels_with_meta(orig, width, height, session, region, selection_mask)
}

pub fn apply_filter_pixels(
    src_argb: &[u32],
    width: u32,
    height: u32,
    session: &FilterSessionState,
) -> Vec<u32> {
    apply_filter_pixels_with_meta(src_argb, width, height, session, FilterRegion::Full, None).0
}

// =============================================================================
// Conversions & Math Helpers
// =============================================================================

pub fn blend_to_rin(mode: BlendMode) -> CanvasLayerBlendMode {
    match mode {
        BlendMode::Normal => CanvasLayerBlendMode::Normal,
        BlendMode::PassThrough => CanvasLayerBlendMode::PassThrough,
        BlendMode::Multiply => CanvasLayerBlendMode::Multiply,
        BlendMode::Dissolve => CanvasLayerBlendMode::Dissolve,
        BlendMode::Darken => CanvasLayerBlendMode::Darken,
        BlendMode::ColorBurn => CanvasLayerBlendMode::ColorBurn,
        BlendMode::LinearBurn => CanvasLayerBlendMode::LinearBurn,
        BlendMode::DarkerColor => CanvasLayerBlendMode::DarkerColor,
        BlendMode::Lighten => CanvasLayerBlendMode::Lighten,
        BlendMode::Screen => CanvasLayerBlendMode::Screen,
        BlendMode::ColorDodge => CanvasLayerBlendMode::ColorDodge,
        BlendMode::LinearDodge => CanvasLayerBlendMode::LinearDodge,
        BlendMode::LighterColor => CanvasLayerBlendMode::LighterColor,
        BlendMode::Overlay => CanvasLayerBlendMode::Overlay,
        BlendMode::SoftLight => CanvasLayerBlendMode::SoftLight,
        BlendMode::HardLight => CanvasLayerBlendMode::HardLight,
        BlendMode::VividLight => CanvasLayerBlendMode::VividLight,
        BlendMode::LinearLight => CanvasLayerBlendMode::LinearLight,
        BlendMode::PinLight => CanvasLayerBlendMode::PinLight,
        BlendMode::HardMix => CanvasLayerBlendMode::HardMix,
        BlendMode::Difference => CanvasLayerBlendMode::Difference,
        BlendMode::Exclusion => CanvasLayerBlendMode::Exclusion,
        BlendMode::Subtract => CanvasLayerBlendMode::Subtract,
        BlendMode::Divide => CanvasLayerBlendMode::Divide,
        BlendMode::Hue => CanvasLayerBlendMode::Hue,
        BlendMode::Saturation => CanvasLayerBlendMode::Saturation,
        BlendMode::Color => CanvasLayerBlendMode::Color,
        BlendMode::Luminosity => CanvasLayerBlendMode::Luminosity,
    }
}

pub fn blend_from_rin(mode: CanvasLayerBlendMode) -> BlendMode {
    match mode {
        CanvasLayerBlendMode::Normal => BlendMode::Normal,
        CanvasLayerBlendMode::PassThrough => BlendMode::PassThrough,
        CanvasLayerBlendMode::Multiply => BlendMode::Multiply,
        CanvasLayerBlendMode::Dissolve => BlendMode::Dissolve,
        CanvasLayerBlendMode::Darken => BlendMode::Darken,
        CanvasLayerBlendMode::ColorBurn => BlendMode::ColorBurn,
        CanvasLayerBlendMode::LinearBurn => BlendMode::LinearBurn,
        CanvasLayerBlendMode::DarkerColor => BlendMode::DarkerColor,
        CanvasLayerBlendMode::Lighten => BlendMode::Lighten,
        CanvasLayerBlendMode::Screen => BlendMode::Screen,
        CanvasLayerBlendMode::ColorDodge => BlendMode::ColorDodge,
        CanvasLayerBlendMode::LinearDodge => BlendMode::LinearDodge,
        CanvasLayerBlendMode::LighterColor => BlendMode::LighterColor,
        CanvasLayerBlendMode::Overlay => BlendMode::Overlay,
        CanvasLayerBlendMode::SoftLight => BlendMode::SoftLight,
        CanvasLayerBlendMode::HardLight => BlendMode::HardLight,
        CanvasLayerBlendMode::VividLight => BlendMode::VividLight,
        CanvasLayerBlendMode::LinearLight => BlendMode::LinearLight,
        CanvasLayerBlendMode::PinLight => BlendMode::PinLight,
        CanvasLayerBlendMode::HardMix => BlendMode::HardMix,
        CanvasLayerBlendMode::Difference => BlendMode::Difference,
        CanvasLayerBlendMode::Exclusion => BlendMode::Exclusion,
        CanvasLayerBlendMode::Subtract => BlendMode::Subtract,
        CanvasLayerBlendMode::Divide => BlendMode::Divide,
        CanvasLayerBlendMode::Hue => BlendMode::Hue,
        CanvasLayerBlendMode::Saturation => BlendMode::Saturation,
        CanvasLayerBlendMode::Color => BlendMode::Color,
        CanvasLayerBlendMode::Luminosity => BlendMode::Luminosity,
    }
}

pub fn text_align_to_rin(a: TextAlign) -> RinTextAlign {
    match a {
        TextAlign::Left => RinTextAlign::Left,
        TextAlign::Center => RinTextAlign::Center,
        TextAlign::Right => RinTextAlign::Right,
    }
}

pub fn text_align_from_rin(a: RinTextAlign) -> TextAlign {
    match a {
        RinTextAlign::Center => TextAlign::Center,
        RinTextAlign::Right | RinTextAlign::End => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

pub fn text_orientation_to_rin(o: TextOrientation) -> RinTextOrientation {
    match o {
        TextOrientation::Horizontal => RinTextOrientation::Horizontal,
        TextOrientation::Vertical => RinTextOrientation::Vertical,
    }
}

pub fn text_orientation_from_rin(o: RinTextOrientation) -> TextOrientation {
    match o {
        RinTextOrientation::Horizontal => TextOrientation::Horizontal,
        RinTextOrientation::Vertical => TextOrientation::Vertical,
    }
}

pub fn free_transform_to_view(ft: &FreeTransformState, active: bool) -> FreeTransformViewState {
    FreeTransformViewState {
        active,
        translate_x: ft.translation.x,
        translate_y: ft.translation.y,
        scale_x: ft.scale_x,
        scale_y: ft.scale_y,
        rotation_deg: ft.rotation.to_degrees(),
        active_handle: ft
            .active_handle()
            .map(|h| format!("{h:?}"))
            .unwrap_or_default(),
    }
}

pub fn argb_to_rgba_arr(argb: u32) -> [u8; 4] {
    [
        ((argb >> 16) & 0xff) as u8,
        ((argb >> 8) & 0xff) as u8,
        (argb & 0xff) as u8,
        ((argb >> 24) & 0xff) as u8,
    ]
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

pub fn default_spray_settings(size: f64) -> SplatterSpraySettings {
    SplatterSpraySettings {
        diameter: size.clamp(1.0, 5000.0),
        ..SplatterSpraySettings::default()
    }
}

pub(crate) const LAYER_THUMB_MAX_SIDE: u32 = 128;
pub(crate) const NAV_THUMB_MAX_SIDE: u32 = 512;
pub(crate) const PROJECT_PREVIEW_MAX_SIDE: u32 = 256;

/// Compute crisp nearest-neighbor thumbnail dimensions for `(src_w, src_h)` against `target_max_side`:
/// - When `src_max > target_max_side`: downscale proportionally so the longest side equals `target_max_side` (min 1px).
/// - When `src_max < target_max_side`: integer-upscale by `scale = (target_max_side / src_max).max(1)` so small
///   pixel-art canvases (e.g. 16×16 / 32×32 / 64×64) stay razor-sharp on HiDPI displays without system bilinear blur.
pub(crate) fn thumbnail_dimensions_nearest(
    src_w: u32,
    src_h: u32,
    target_max_side: u32,
) -> (u32, u32) {
    let sw = src_w.max(1);
    let sh = src_h.max(1);
    let target_max_side = target_max_side.max(1);
    let src_max = sw.max(sh);
    if src_max > target_max_side {
        let scale = target_max_side as f64 / src_max as f64;
        (
            ((sw as f64 * scale).round() as u32).max(1),
            ((sh as f64 * scale).round() as u32).max(1),
        )
    } else if src_max < target_max_side {
        let scale = (target_max_side / src_max).max(1);
        (sw.saturating_mul(scale), sh.saturating_mul(scale))
    } else {
        (sw, sh)
    }
}

pub(crate) const LAYER_THUMB_CHECKER_CELL: u32 = 16;
pub(crate) const NAV_THUMB_CHECKER_CELL: u32 = 16;

#[inline]
fn effective_checker_cell(dst_w: u32, dst_h: u32, checker_cell: u32) -> u32 {
    checker_cell.min((dst_w.min(dst_h) / 2).max(2)).max(2)
}

#[inline]
fn blend_over_transparent_checker(
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    x: u32,
    y: u32,
    cell: u32,
) -> [u8; 4] {
    let cell = cell.max(2);
    let checker_light = ((x / cell) + (y / cell)) & 1 == 0;
    let (bg_r, bg_g, bg_b) = if checker_light {
        (252.0, 252.0, 252.0)
    } else {
        (200.0, 200.0, 206.0)
    };
    let alpha = (a / 255.0).clamp(0.0, 1.0);
    let inv = 1.0 - alpha;
    [
        (r * alpha + bg_r * inv).round().clamp(0.0, 255.0) as u8,
        (g * alpha + bg_g * inv).round().clamp(0.0, 255.0) as u8,
        (b * alpha + bg_b * inv).round().clamp(0.0, 255.0) as u8,
        255,
    ]
}

fn apply_thumbnail_border(rgba: &mut [u8], w: u32, h: u32) {
    let w_us = w as usize;
    let h_us = h as usize;
    if w_us < 2 || h_us < 2 || rgba.len() < w_us * h_us * 4 {
        return;
    }
    const BORDER: [u8; 4] = [62, 62, 72, 255];
    for x in 0..w_us {
        let top = x * 4;
        rgba[top..top + 4].copy_from_slice(&BORDER);
        let bot = ((h_us - 1) * w_us + x) * 4;
        rgba[bot..bot + 4].copy_from_slice(&BORDER);
    }
    for y in 0..h_us {
        let left = (y * w_us) * 4;
        rgba[left..left + 4].copy_from_slice(&BORDER);
        let right = (y * w_us + (w_us - 1)) * 4;
        rgba[right..right + 4].copy_from_slice(&BORDER);
    }
}

/// Nearest-neighbor sample ARGB layer pixels into an opaque framed RGBA8 thumbnail
/// (integer-upscaled for small canvases, composited over a bright gray-white transparency
/// checkerboard with a crisp 1px border).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn render_argb_thumbnail_rgba(
    pixels: &[u32],
    src_w: u32,
    src_h: u32,
    max_side: u32,
    checker_cell: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let cell = effective_checker_cell(dst_w, dst_h, checker_cell);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || pixels.len() < sw * sh {
        for y in 0..dh {
            for x in 0..dw {
                let px =
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell);
                let idx = (y * dw + x) * 4;
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
        apply_thumbnail_border(&mut out, dst_w, dst_h);
        return (dst_w, dst_h, out);
    }

    let sw64 = sw as u64;
    let sh64 = sh as u64;
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let mut x_map: Vec<usize> = Vec::with_capacity(dw);
    for x in 0..dw {
        let sx = ((((x as u64) * 2 + 1) * sw64) / (dw64 * 2)) as usize;
        x_map.push(sx.min(sw - 1));
    }

    for y in 0..dh {
        let sy = ((((y as u64) * 2 + 1) * sh64) / (dh64 * 2)) as usize;
        let src_row = sy.min(sh - 1) * sw;
        let dst_row = y * dw * 4;
        for (x, &sx) in x_map.iter().enumerate() {
            let p = pixels[src_row + sx];
            let a = ((p >> 24) & 0xff) as u8;
            let idx = dst_row + x * 4;
            if a == 255 {
                out[idx] = ((p >> 16) & 0xff) as u8;
                out[idx + 1] = ((p >> 8) & 0xff) as u8;
                out[idx + 2] = (p & 0xff) as u8;
                out[idx + 3] = 255;
            } else {
                let px = if a == 0 {
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell)
                } else {
                    blend_over_transparent_checker(
                        ((p >> 16) & 0xff) as f64,
                        ((p >> 8) & 0xff) as f64,
                        (p & 0xff) as f64,
                        a as f64,
                        x as u32,
                        y as u32,
                        cell,
                    )
                };
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
    }
    apply_thumbnail_border(&mut out, dst_w, dst_h);
    (dst_w, dst_h, out)
}

/// Nearest-neighbor sample composited RGBA8 pixels into an opaque framed RGBA8 thumbnail
/// for the Navigator panel (integer-upscaled for small canvases).
pub(crate) fn render_rgba_thumbnail_rgba(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_side: u32,
    checker_cell: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let cell = effective_checker_cell(dst_w, dst_h, checker_cell);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || src_rgba.len() < sw * sh * 4 {
        for y in 0..dh {
            for x in 0..dw {
                let px =
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell);
                let idx = (y * dw + x) * 4;
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
        apply_thumbnail_border(&mut out, dst_w, dst_h);
        return (dst_w, dst_h, out);
    }

    let sw64 = sw as u64;
    let sh64 = sh as u64;
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let mut x_map: Vec<usize> = Vec::with_capacity(dw);
    for x in 0..dw {
        let sx = ((((x as u64) * 2 + 1) * sw64) / (dw64 * 2)) as usize;
        x_map.push(sx.min(sw - 1) * 4);
    }

    for y in 0..dh {
        let sy = ((((y as u64) * 2 + 1) * sh64) / (dh64 * 2)) as usize;
        let src_row = sy.min(sh - 1) * sw * 4;
        let dst_row = y * dw * 4;
        for (x, &sx_off) in x_map.iter().enumerate() {
            let s = src_row + sx_off;
            let a = src_rgba[s + 3];
            let idx = dst_row + x * 4;
            if a == 255 {
                out[idx..idx + 4].copy_from_slice(&src_rgba[s..s + 4]);
            } else {
                let px = if a == 0 {
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell)
                } else {
                    blend_over_transparent_checker(
                        src_rgba[s] as f64,
                        src_rgba[s + 1] as f64,
                        src_rgba[s + 2] as f64,
                        a as f64,
                        x as u32,
                        y as u32,
                        cell,
                    )
                };
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
    }
    apply_thumbnail_border(&mut out, dst_w, dst_h);
    (dst_w, dst_h, out)
}

/// Ultra-fast nearest-neighbor strided sampling of composited RGBA8 into a target thumbnail grid
/// (supports both proportional downscale and integer upscale for small pixel canvases) so
/// background thumbnail workers never clone the full 8–32MB composite buffer under lock.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn sample_rgba_thumbnail_strided(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut sampled = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || src_rgba.len() < sw * sh * 4 {
        return (dst_w, dst_h, sampled);
    }
    let sw64 = sw as u64;
    let sh64 = sh as u64;
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let mut x_map: Vec<usize> = Vec::with_capacity(dw);
    for x in 0..dw {
        let sx = ((((x as u64) * 2 + 1) * sw64) / (dw64 * 2)) as usize;
        x_map.push(sx.min(sw - 1) * 4);
    }
    for y in 0..dh {
        let sy = ((((y as u64) * 2 + 1) * sh64) / (dh64 * 2)) as usize;
        let src_row = sy.min(sh - 1) * sw * 4;
        let dst_row = y * dw * 4;
        for (x, &sx_off) in x_map.iter().enumerate() {
            let s = src_row + sx_off;
            let d = dst_row + x * 4;
            sampled[d..d + 4].copy_from_slice(&src_rgba[s..s + 4]);
        }
    }
    (dst_w, dst_h, sampled)
}

/// Compute raw thumbnail dimensions that strictly downscale large canvases (`src_max > max_side`)
/// and NEVER upscale small pixel-art canvases (`src_max <= max_side`).
#[inline]
fn raw_thumbnail_dimensions_nearest(src_w: u32, src_h: u32, max_side: u32) -> (u32, u32) {
    let sw = src_w.max(1);
    let sh = src_h.max(1);
    let max_side = max_side.max(1);
    let src_max = sw.max(sh);
    if src_max > max_side {
        let scale = max_side as f64 / src_max as f64;
        (
            ((sw as f64 * scale).round() as u32).max(1),
            ((sh as f64 * scale).round() as u32).max(1),
        )
    } else {
        (sw, sh)
    }
}

struct BoxSpan {
    start: usize,
    end: usize,
    w_first: u64,
    w_last: u64,
}

/// Precompute exact rational 1D box-filter spans mapping `[0..dst_len)` onto `[0..src_len)`.
/// Each span covers source indices `start..=end` with integer weights scaled by `dst_len`:
/// - `start` has weight `w_first`
/// - interior indices `(start + 1)..end` each have weight `dst_len`
/// - `end` (when `end > start`) has weight `w_last`
/// The sum of weights for every destination index is identically `src_len`.
fn build_box_spans(src_len: usize, dst_len: usize) -> Vec<BoxSpan> {
    let sw = src_len as u64;
    let dw = dst_len as u64;
    let mut spans = Vec::with_capacity(dst_len);
    for d in 0..dst_len {
        let p0 = (d as u64) * sw;
        let p1 = ((d + 1) as u64) * sw;
        let start = (p0 / dw) as usize;
        let end = ((p1 - 1) / dw) as usize;
        if start == end {
            spans.push(BoxSpan {
                start,
                end,
                w_first: p1 - p0,
                w_last: 0,
            });
        } else {
            let w_first = ((start as u64) + 1) * dw - p0;
            let w_last = p1 - (end as u64) * dw;
            spans.push(BoxSpan {
                start,
                end,
                w_first,
                w_last,
            });
        }
    }
    spans
}

/// Raw RGBA8 thumbnail sampler from straight ARGB32 layer pixels:
/// - Small canvases (`src_w.max(src_h) <= max_side`, `dw == sw && dh == sh`): exact 1:1 copy
///   (preserves razor-sharp pixel art with zero interpolation).
/// - Large canvases (`dw < sw || dh < sh`): exact premultiplied-alpha Box/Area averaging filter
///   so 1px fine lines remain continuous without broken gaps or alpha fringing.
/// - Preserves full straight Alpha channel without baking any checkerboard or border.
pub(crate) fn sample_argb_raw_nearest(
    pixels: &[u32],
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = raw_thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || pixels.len() < sw * sh {
        return (dst_w, dst_h, out);
    }
    if dw == sw && dh == sh {
        for (i, &p) in pixels[..sw * sh].iter().enumerate() {
            let off = i * 4;
            out[off] = ((p >> 16) & 0xff) as u8;
            out[off + 1] = ((p >> 8) & 0xff) as u8;
            out[off + 2] = (p & 0xff) as u8;
            out[off + 3] = ((p >> 24) & 0xff) as u8;
        }
        return (dst_w, dst_h, out);
    }

    let x_spans = build_box_spans(sw, dw);
    let y_spans = build_box_spans(sh, dh);
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let total_w = (sw as u64) * (sh as u64);
    let half_total_w = total_w / 2;

    let mut acc_r = vec![0u64; dw];
    let mut acc_g = vec![0u64; dw];
    let mut acc_b = vec![0u64; dw];
    let mut acc_a = vec![0u64; dw];

    for (dy, ys) in y_spans.iter().enumerate() {
        acc_r.fill(0);
        acc_g.fill(0);
        acc_b.fill(0);
        acc_a.fill(0);

        for sy in ys.start..=ys.end {
            let wy = if sy == ys.start {
                ys.w_first
            } else if sy == ys.end {
                ys.w_last
            } else {
                dh64
            };
            let src_row = &pixels[sy * sw..(sy + 1) * sw];
            for (dx, xs) in x_spans.iter().enumerate() {
                let mut hr = 0u64;
                let mut hg = 0u64;
                let mut hb = 0u64;
                let mut ha = 0u64;

                let p0 = src_row[xs.start];
                let a0 = ((p0 >> 24) & 0xff) as u64;
                if a0 != 0 {
                    let wa = a0 * xs.w_first;
                    hr += (((p0 >> 16) & 0xff) as u64) * wa;
                    hg += (((p0 >> 8) & 0xff) as u64) * wa;
                    hb += ((p0 & 0xff) as u64) * wa;
                    ha += wa;
                }

                if xs.end > xs.start {
                    if xs.end > xs.start + 1 {
                        let mut mr = 0u64;
                        let mut mg = 0u64;
                        let mut mb = 0u64;
                        let mut ma = 0u64;
                        for &p in &src_row[(xs.start + 1)..xs.end] {
                            let a = ((p >> 24) & 0xff) as u64;
                            if a != 0 {
                                mr += (((p >> 16) & 0xff) as u64) * a;
                                mg += (((p >> 8) & 0xff) as u64) * a;
                                mb += ((p & 0xff) as u64) * a;
                                ma += a;
                            }
                        }
                        hr += mr * dw64;
                        hg += mg * dw64;
                        hb += mb * dw64;
                        ha += ma * dw64;
                    }
                    let p1 = src_row[xs.end];
                    let a1 = ((p1 >> 24) & 0xff) as u64;
                    if a1 != 0 {
                        let wa = a1 * xs.w_last;
                        hr += (((p1 >> 16) & 0xff) as u64) * wa;
                        hg += (((p1 >> 8) & 0xff) as u64) * wa;
                        hb += ((p1 & 0xff) as u64) * wa;
                        ha += wa;
                    }
                }

                acc_r[dx] += hr * wy;
                acc_g[dx] += hg * wy;
                acc_b[dx] += hb * wy;
                acc_a[dx] += ha * wy;
            }
        }

        let dst_row = dy * dw * 4;
        for dx in 0..dw {
            let sum_a = acc_a[dx];
            let out_a = ((sum_a + half_total_w) / total_w).min(255) as u8;
            let off = dst_row + dx * 4;
            if out_a == 0 || sum_a == 0 {
                out[off] = 0;
                out[off + 1] = 0;
                out[off + 2] = 0;
                out[off + 3] = 0;
            } else {
                let half_a = sum_a / 2;
                out[off] = ((acc_r[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 1] = ((acc_g[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 2] = ((acc_b[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 3] = out_a;
            }
        }
    }
    (dst_w, dst_h, out)
}

/// Raw RGBA8 thumbnail sampler from composited straight RGBA8 pixels:
/// - Small canvases (`src_w.max(src_h) <= max_side`, `dw == sw && dh == sh`): exact 1:1 copy
///   (preserves razor-sharp pixel art with zero interpolation).
/// - Large canvases (`dw < sw || dh < sh`): exact premultiplied-alpha Box/Area averaging filter
///   so 1px fine lines remain continuous without broken gaps or alpha fringing.
/// - Preserves full straight Alpha channel without baking any checkerboard or border.
pub(crate) fn sample_rgba_raw_nearest(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = raw_thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if sw == 0 || sh == 0 || src_rgba.len() < sw * sh * 4 {
        return (dst_w, dst_h, vec![0u8; dw * dh * 4]);
    }
    if dw == sw && dh == sh {
        return (dst_w, dst_h, src_rgba[..sw * sh * 4].to_vec());
    }

    let mut out = vec![0u8; dw * dh * 4];
    let x_spans = build_box_spans(sw, dw);
    let y_spans = build_box_spans(sh, dh);
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let total_w = (sw as u64) * (sh as u64);
    let half_total_w = total_w / 2;

    let mut acc_r = vec![0u64; dw];
    let mut acc_g = vec![0u64; dw];
    let mut acc_b = vec![0u64; dw];
    let mut acc_a = vec![0u64; dw];

    for (dy, ys) in y_spans.iter().enumerate() {
        acc_r.fill(0);
        acc_g.fill(0);
        acc_b.fill(0);
        acc_a.fill(0);

        for sy in ys.start..=ys.end {
            let wy = if sy == ys.start {
                ys.w_first
            } else if sy == ys.end {
                ys.w_last
            } else {
                dh64
            };
            let src_row = &src_rgba[sy * sw * 4..(sy + 1) * sw * 4];
            for (dx, xs) in x_spans.iter().enumerate() {
                let mut hr = 0u64;
                let mut hg = 0u64;
                let mut hb = 0u64;
                let mut ha = 0u64;

                let o0 = xs.start * 4;
                let a0 = src_row[o0 + 3] as u64;
                if a0 != 0 {
                    let wa = a0 * xs.w_first;
                    hr += (src_row[o0] as u64) * wa;
                    hg += (src_row[o0 + 1] as u64) * wa;
                    hb += (src_row[o0 + 2] as u64) * wa;
                    ha += wa;
                }

                if xs.end > xs.start {
                    if xs.end > xs.start + 1 {
                        let mut mr = 0u64;
                        let mut mg = 0u64;
                        let mut mb = 0u64;
                        let mut ma = 0u64;
                        let mid = &src_row[(xs.start + 1) * 4..xs.end * 4];
                        for px in mid.chunks_exact(4) {
                            let a = px[3] as u64;
                            if a != 0 {
                                mr += (px[0] as u64) * a;
                                mg += (px[1] as u64) * a;
                                mb += (px[2] as u64) * a;
                                ma += a;
                            }
                        }
                        hr += mr * dw64;
                        hg += mg * dw64;
                        hb += mb * dw64;
                        ha += ma * dw64;
                    }
                    let o1 = xs.end * 4;
                    let a1 = src_row[o1 + 3] as u64;
                    if a1 != 0 {
                        let wa = a1 * xs.w_last;
                        hr += (src_row[o1] as u64) * wa;
                        hg += (src_row[o1 + 1] as u64) * wa;
                        hb += (src_row[o1 + 2] as u64) * wa;
                        ha += wa;
                    }
                }

                acc_r[dx] += hr * wy;
                acc_g[dx] += hg * wy;
                acc_b[dx] += hb * wy;
                acc_a[dx] += ha * wy;
            }
        }

        let dst_row = dy * dw * 4;
        for dx in 0..dw {
            let sum_a = acc_a[dx];
            let out_a = ((sum_a + half_total_w) / total_w).min(255) as u8;
            let off = dst_row + dx * 4;
            if out_a == 0 || sum_a == 0 {
                out[off] = 0;
                out[off + 1] = 0;
                out[off + 2] = 0;
                out[off + 3] = 0;
            } else {
                let half_a = sum_a / 2;
                out[off] = ((acc_r[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 1] = ((acc_g[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 2] = ((acc_b[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 3] = out_a;
            }
        }
    }
    (dst_w, dst_h, out)
}

/// Build an opaque framed fallback thumbnail (checkerboard + 1px border, integer-upscaled for
/// small pixel art) directly from pre-sampled raw RGBA pixels without re-reading the full canvas.
pub(crate) fn render_fallback_thumbnail_from_raw(
    raw_rgba: &[u8],
    raw_w: u32,
    raw_h: u32,
    max_side: u32,
    checker_cell: u32,
) -> (u32, u32, Vec<u8>) {
    let (fb_w, fb_h) = thumbnail_dimensions_nearest(raw_w, raw_h, max_side);
    if fb_w == raw_w && fb_h == raw_h {
        let mut fb_rgba = raw_rgba.to_vec();
        finalize_sampled_rgba_thumbnail(&mut fb_rgba, fb_w, fb_h, checker_cell);
        (fb_w, fb_h, fb_rgba)
    } else {
        render_rgba_thumbnail_rgba(raw_rgba, raw_w, raw_h, max_side, checker_cell)
    }
}

/// Composite bright transparency checkerboard + 1px crisp border onto a pre-sampled thumbnail grid
/// completely outside any `CoreState` lock.
pub(crate) fn finalize_sampled_rgba_thumbnail(
    sampled: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    checker_cell: u32,
) {
    let cell = effective_checker_cell(dst_w, dst_h, checker_cell);
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if sampled.len() < dw * dh * 4 {
        return;
    }
    for y in 0..dh {
        let row = y * dw * 4;
        for x in 0..dw {
            let off = row + x * 4;
            let a = sampled[off + 3];
            if a == 255 {
                continue;
            }
            let px = blend_over_transparent_checker(
                sampled[off] as f64,
                sampled[off + 1] as f64,
                sampled[off + 2] as f64,
                a as f64,
                x as u32,
                y as u32,
                cell,
            );
            sampled[off..off + 4].copy_from_slice(&px);
        }
    }
    apply_thumbnail_border(sampled, dst_w, dst_h);
}

// =============================================================================
// Symmetry Painting Geometry Helpers
// =============================================================================

/// Return all transformed symmetry points `[original, replica_1, ...]` for `pt`.
pub fn symmetry_transform_points(pt: Point2, sym: &SymmetryState) -> Vec<Point2> {
    if !sym.enabled || sym.mode == SymmetryMode::Off {
        return vec![pt];
    }
    let ax = sym.axis_x;
    let ay = sym.axis_y;
    match sym.mode {
        SymmetryMode::Off => vec![pt],
        SymmetryMode::Vertical => vec![pt, Point2::new(2.0 * ax - pt.x, pt.y)],
        SymmetryMode::Horizontal => vec![pt, Point2::new(pt.x, 2.0 * ay - pt.y)],
        SymmetryMode::Both => vec![
            pt,
            Point2::new(2.0 * ax - pt.x, pt.y),
            Point2::new(pt.x, 2.0 * ay - pt.y),
            Point2::new(2.0 * ax - pt.x, 2.0 * ay - pt.y),
        ],
        SymmetryMode::Radial => {
            let n = sym.radial_count.clamp(2, 16) as usize;
            let mut out = Vec::with_capacity(n);
            out.push(pt);
            let dx = pt.x - ax;
            let dy = pt.y - ay;
            let step = std::f64::consts::TAU / (n as f64);
            for k in 1..n {
                let (s, c) = (step * (k as f64)).sin_cos();
                out.push(Point2::new(ax + dx * c - dy * s, ay + dx * s + dy * c));
            }
            out
        }
    }
}

/// Return the extra (non-original) symmetry copies `(x, y, rot_sin, rot_cos)` for a dab/stamp.
#[inline]
pub fn symmetry_extra_copies_with_rot(
    x: f32,
    y: f32,
    rot_sin: f32,
    rot_cos: f32,
    sym: &SymmetryState,
) -> Vec<(f32, f32, f32, f32)> {
    if !sym.enabled || sym.mode == SymmetryMode::Off {
        return Vec::new();
    }
    let ax = sym.axis_x as f32;
    let ay = sym.axis_y as f32;
    match sym.mode {
        SymmetryMode::Off => Vec::new(),
        SymmetryMode::Vertical => vec![(2.0 * ax - x, y, -rot_sin, rot_cos)],
        SymmetryMode::Horizontal => vec![(x, 2.0 * ay - y, -rot_sin, rot_cos)],
        SymmetryMode::Both => vec![
            (2.0 * ax - x, y, -rot_sin, rot_cos),
            (x, 2.0 * ay - y, -rot_sin, rot_cos),
            (2.0 * ax - x, 2.0 * ay - y, -rot_sin, -rot_cos),
        ],
        SymmetryMode::Radial => {
            let n = sym.radial_count.clamp(2, 16) as usize;
            let mut out = Vec::with_capacity(n.saturating_sub(1));
            let dx = x - ax;
            let dy = y - ay;
            let step = std::f64::consts::TAU / (n as f64);
            for k in 1..n {
                let (s64, c64) = (step * (k as f64)).sin_cos();
                let s = s64 as f32;
                let c = c64 as f32;
                let nx = ax + dx * c - dy * s;
                let ny = ay + dx * s + dy * c;
                let n_sin = rot_sin * c + rot_cos * s;
                let n_cos = rot_cos * c - rot_sin * s;
                out.push((nx, ny, n_sin, n_cos));
            }
            out
        }
    }
}

/// Expand a batch of `BrushDab`s (and optional per-dab HSV colors) across all active symmetry axes
/// so every copy composites together in a single Wash/BuildUp pass under one `StrokeTileRecorder`.
pub fn expand_brush_dabs_with_symmetry(
    dabs: &[BrushDab],
    dab_colors: Option<&[u32]>,
    sym: &SymmetryState,
) -> (Vec<BrushDab>, Option<Vec<u32>>) {
    let copies_per_dab = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_dab <= 1 {
        return (dabs.to_vec(), dab_colors.map(|c| c.to_vec()));
    }
    let mut out_dabs = Vec::with_capacity(dabs.len() * copies_per_dab);
    let mut out_colors = dab_colors.map(|_| Vec::with_capacity(dabs.len() * copies_per_dab));
    for (idx, d) in dabs.iter().enumerate() {
        out_dabs.push(*d);
        let col = dab_colors.and_then(|cs| cs.get(idx).copied());
        if let (Some(oc), Some(c)) = (out_colors.as_mut(), col) {
            oc.push(c);
        }
        for (nx, ny, n_sin, n_cos) in
            symmetry_extra_copies_with_rot(d.x, d.y, d.rot_sin, d.rot_cos, sym)
        {
            out_dabs.push(BrushDab {
                x: nx,
                y: ny,
                rot_sin: n_sin,
                rot_cos: n_cos,
                ..*d
            });
            if let (Some(oc), Some(c)) = (out_colors.as_mut(), col) {
                oc.push(c);
            }
        }
    }
    (out_dabs, out_colors)
}

/// Expand a batch of `StampPoint`s across all active symmetry axes.
pub fn expand_stamp_points_with_symmetry(
    points: &[StampPoint],
    sym: &SymmetryState,
) -> Vec<StampPoint> {
    let copies_per_pt = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_pt <= 1 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * copies_per_pt);
    for p in points {
        out.push(*p);
        for (nx, ny, n_sin, n_cos) in
            symmetry_extra_copies_with_rot(p.x, p.y, p.rot_sin, p.rot_cos, sym)
        {
            out.push(StampPoint {
                x: nx,
                y: ny,
                rot_sin: n_sin,
                rot_cos: n_cos,
                ..*p
            });
        }
    }
    out
}

/// Expand packed spray particle tuples `(x, y, r, opacity)` across all active symmetry axes.
pub fn expand_spray_particles_with_symmetry(points: &[f32], sym: &SymmetryState) -> Vec<f32> {
    let copies_per_pt = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_pt <= 1 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * copies_per_pt);
    for chunk in points.chunks_exact(4) {
        let (x, y, r, op) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        out.extend_from_slice(&[x, y, r, op]);
        for (nx, ny, _, _) in symmetry_extra_copies_with_rot(x, y, 0.0, 1.0, sym) {
            out.extend_from_slice(&[nx, ny, r, op]);
        }
    }
    out
}

pub fn expand_scatter_particles_with_symmetry(
    particles: &[misa_rin_engine::api::spray_scatter::ScatterParticle],
    sym: &SymmetryState,
) -> Vec<misa_rin_engine::api::spray_scatter::ScatterParticle> {
    let copies_per_pt = match sym.mode {
        SymmetryMode::Off => 1,
        SymmetryMode::Vertical | SymmetryMode::Horizontal => 2,
        SymmetryMode::Both => 4,
        SymmetryMode::Radial => sym.radial_count.clamp(2, 16) as usize,
    };
    if !sym.enabled || copies_per_pt <= 1 {
        return particles.to_vec();
    }
    let mut out = Vec::with_capacity(particles.len() * copies_per_pt);
    for &p in particles {
        out.push(p);
        let (sin_r, cos_r) = p.rotation_rad.sin_cos();
        for (nx, ny, nsin, ncos) in symmetry_extra_copies_with_rot(p.x, p.y, sin_r, cos_r, sym) {
            let mut copy = p;
            copy.x = nx;
            copy.y = ny;
            copy.rotation_rad = nsin.atan2(ncos);
            out.push(copy);
        }
    }
    out
}

/// Generate overlay guide line segments `(x0, y0, x1, y1)` clipped/extended to canvas bounds.
pub fn symmetry_guide_lines(
    sym: &SymmetryState,
    canvas_w: f64,
    canvas_h: f64,
) -> Vec<(f64, f64, f64, f64)> {
    if !sym.enabled || !sym.visible || sym.mode == SymmetryMode::Off {
        return Vec::new();
    }
    let w = canvas_w.max(1.0);
    let h = canvas_h.max(1.0);
    let ax = sym.axis_x;
    let ay = sym.axis_y;
    match sym.mode {
        SymmetryMode::Off => Vec::new(),
        SymmetryMode::Vertical => vec![(ax, 0.0, ax, h)],
        SymmetryMode::Horizontal => vec![(0.0, ay, w, ay)],
        SymmetryMode::Both => vec![(ax, 0.0, ax, h), (0.0, ay, w, ay)],
        SymmetryMode::Radial => {
            let n = sym.radial_count.clamp(2, 16) as usize;
            let mut lines = Vec::with_capacity(n);
            let fallback_len = w.hypot(h) + ax.abs() + ay.abs();
            let inside_box = ax >= 0.0 && ax <= w && ay >= 0.0 && ay <= h;
            let step = std::f64::consts::TAU / (n as f64);
            for k in 0..n {
                let angle = -std::f64::consts::FRAC_PI_2 + step * (k as f64);
                let (dy, dx) = angle.sin_cos();
                let t_hit = if inside_box {
                    let mut t_min = f64::INFINITY;
                    if dx > 1e-9 {
                        t_min = t_min.min((w - ax) / dx);
                    } else if dx < -1e-9 {
                        t_min = t_min.min((0.0 - ax) / dx);
                    }
                    if dy > 1e-9 {
                        t_min = t_min.min((h - ay) / dy);
                    } else if dy < -1e-9 {
                        t_min = t_min.min((0.0 - ay) / dy);
                    }
                    if t_min.is_finite() && t_min >= 0.0 {
                        t_min
                    } else {
                        fallback_len
                    }
                } else {
                    fallback_len
                };
                lines.push((ax, ay, ax + dx * t_hit, ay + dy * t_hit));
            }
            lines
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    #[test]
    fn hover_copy_tracks_the_selected_shared_pixels_without_pinning_them() {
        // Queue the worker until all pointer and snapshot transitions are done.
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap();
        let discarded = pool.install(|| {
            let mut doc = LiveDocument::new("hover", 4096, 4096, 0);
            assert!(doc.hover_brush_copy().is_none());
            let original = doc.layers[1].pixels.clone();
            let revision = doc.pixel_revision;
            let spare = doc.hover_brush_copy().unwrap();
            assert!(Arc::ptr_eq(&spare, &doc.hover_brush_copy().unwrap()));
            assert!(spare.ready.get().is_none());
            assert_eq!(Arc::strong_count(&original), 2);
            assert_eq!(doc.pixel_revision, revision);
            assert!(doc.shared_brush.is_none());

            doc.selected_layer_id = doc.layers[0].id.clone();
            let background = doc.layers[0].pixels.clone();
            let other = doc.hover_brush_copy().unwrap();
            assert!(!Arc::ptr_eq(&spare, &other));
            assert!(Arc::ptr_eq(&background, &other.source.upgrade().unwrap()));
            drop(background);
            drop(other);
            doc.selected_layer_id = doc.layers[1].id.clone();
            drop(original);
            assert!(doc.hover_brush_copy().is_none());
            let data = doc.layers[1].pixels.as_ptr();
            doc.layers[1].pixels_mut_raw()[0] = 0xff66_7788;
            assert_eq!(data, doc.layers[1].pixels.as_ptr());
            assert!(spare.source.upgrade().is_none());
            spare
        });
        // Explicitly try the abandoned job too, even if it has not run yet.
        discarded.prepare();
        assert!(discarded.ready.get().is_none());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn shared_brush_copy_preserves_odd_tails_and_transparent_rgb_at_commit() {
        use std::sync::atomic::AtomicBool;

        // No full-sized chunk divides this layer evenly. Include nonzero
        // color under zero alpha, which must survive a later undo.
        let source: Vec<_> = (0..16_777_217u32)
            .map(|i| i.wrapping_mul(0x91f1_742d))
            .collect();
        assert!(source.iter().any(|&p| p != 0 && p >> 24 == 0));
        for finishing in [false, true] {
            let mut result = windows_brush_copy::copy(&source, &AtomicBool::new(finishing));
            assert!(result == source);
            result[16_777_216] ^= 1;
            assert_ne!(source[16_777_216], result[16_777_216]);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn a_prepared_brush_copy_is_reusable_only_for_the_same_snapshot() {
        let mut doc = LiveDocument::new("copy", 1024, 1024, 0);
        let id = doc.selected_layer_id.clone();
        let snapshot = doc.layers[1].pixels.clone();
        let copy = doc.brush_copy(&snapshot);
        copy.prepare();
        doc.prepare_shared_brush(&id);
        let shared = doc.shared_brush.as_mut().unwrap();
        assert!(Arc::ptr_eq(&copy, &shared.copy));
        shared.rows[100] = vec![0xff00_1234; 1024];
        shared.painted = true;
        doc.finish_shared_brush();
        assert_eq!(doc.layers[1].pixels[102400], 0xff00_1234);
        assert_eq!(snapshot[102400], 0);
        let next = doc.layers[1].pixels.clone();
        let fresh = doc.brush_copy(&next);
        assert!(!Arc::ptr_eq(&copy, &fresh));
        assert!(Arc::ptr_eq(&next, &fresh.source.upgrade().unwrap()));
        assert!(fresh.ready.get().is_none());
    }

    #[test]
    fn top_normal_layer_matches_generic_cached_composition_in_both_formats() {
        let (w, h) = (257, 73);
        let mut doc = LiveDocument::new("normal", w, h, 0);
        for (i, pixel) in doc.layers[0].pixels_mut().iter_mut().enumerate() {
            *pixel = (i as u32).wrapping_mul(0x91f1_742d);
        }
        doc.invalidate_tier_cache();
        doc.mark_full_dirty();
        doc.ensure_composite_cache_rgba();
        assert!(doc.tier_cache.valid);
        for (x0, y0, x1, y1) in [(0, 0, w, h), (13, 9, 170, 37), (w - 1, h - 1, w, h)] {
            let pixels = doc.layers[1].pixels_mut_raw();
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * w + x) as usize;
                    pixels[i] ^= ((i + 1) as u32).wrapping_mul(0xd94b_5ac1);
                }
            }
            doc.mark_dirty_rect(x0 as i32, y0 as i32, x1 as i32, y1 as i32);
            doc.ensure_composite_cache_rgba();
            let layer =
                LiveDocument::build_prepared_layer(&None, &None, w, h, &doc.layers[1], None);
            // The cached path preserves RGB hidden under a transparent base.
            for (i, &background) in doc.tier_cache.below_argb.iter().enumerate() {
                let (argb, _) = composite_single_layer(
                    &layer,
                    (i as u32 % w) as i32,
                    (i as u32 / w) as i32,
                    i,
                    background,
                    doc.tier_cache.below_clip_alpha[i],
                );
                let (mut rgba, mut bgra) = ([0; 4], [0; 4]);
                write_rgba_and_bgra_premul(&mut rgba, &mut bgra, argb);
                let at = i * 4..i * 4 + 4;
                assert_eq!(doc.composite_cache_rgba[at.clone()], rgba, "RGBA at {i}");
                assert_eq!(doc.composite_cache_bgra_premul[at], bgra, "BGRA at {i}");
            }
        }
    }

    #[test]
    fn brush_sized_dirty_regions_stay_local_and_match_full_presentation() {
        assert!(!parallel_dirty_region(360, 100));
        assert!(!parallel_dirty_region(512, 256));
        assert!(parallel_dirty_region(512, 257));
        assert!(parallel_dirty_region(1920, 1080));

        let mut doc = LiveDocument::new("dirty-stripes", 640, 360, 0x0000_0000);
        doc.mirror_preview = true;
        doc.black_white_preview = true;
        let mut full = vec![0; 640 * 360 * 4];
        assert_eq!(
            doc.write_dirty_bgra_premul_into(Some(&mut full), false).0,
            2
        );
        for (w, h, color) in [(360, 100, 0x8060_A0FF), (512, 257, 0xD090_4030)] {
            for y in 12..12 + h {
                let row = y * 640 + 17;
                doc.layers[1].pixels_mut()[row..row + w].fill(color);
            }
            doc.mark_dirty_rect(17, 12, 17 + w as i32, 12 + h as i32);
            let mut patch = vec![0; w * h * 4];
            let (status, _, _, x, y, rw, rh) =
                doc.write_dirty_bgra_premul_into(Some(&mut patch), false);
            assert_eq!((status, rw as usize, rh as usize), (1, w, h));
            assert!(patch.iter().any(|&byte| byte != 0));
            doc.mark_full_dirty();
            assert_eq!(doc.write_dirty_bgra_premul_into(Some(&mut full), true).0, 2);
            for (i, row) in patch.chunks_exact(w * 4).enumerate() {
                let offset = ((y as usize + i) * 640 + x as usize) * 4;
                assert_eq!(row, &full[offset..offset + row.len()]);
            }
        }
    }

    #[test]
    fn dirty_rect_partial_composite_matches_full_and_is_sub_2ms_at_1080p() {
        // 1. Pixel-exact equivalence with multi-layer blend modes, opacity, clipping mask,
        //    brush stamp, brush segment, eraser, spray, smudge, and liquify.
        let mut doc = LiveDocument::new("dirty-rect-parity", 256, 192, 0xFFFF_FBF5);
        let paint_layer_id = doc.layers[1].id.clone();

        // Add a clipped Multiply layer on top of layer 2.
        let mut clipped = LiveLayer::blank("正片叠底剪贴层", 256, 192);
        clipped.blend_mode = BlendMode::Multiply;
        clipped.opacity = 0.72;
        clipped.clipping_mask = true;
        for y in 40..140 {
            for x in 30..200 {
                clipped.pixels_mut()[y * 256 + x] = 0xE044_88CC;
            }
        }
        doc.layers.push(clipped);
        doc.mark_changed(false);
        doc.ensure_composite_cache_rgba();
        assert!(!doc.composite_dirty);
        assert!(doc.dirty_rect.is_none());

        let preset = BrushPreset::default();

        // Draw stamp -> segment -> eraser -> spray -> smudge -> liquify (all partial dirty rects)
        assert!(doc.draw_brush_stamp(
            &paint_layer_id,
            60.0,
            70.0,
            10.0,
            0xFFE8_3848,
            &preset,
            false,
            None,
            1,
        ));
        assert!(
            !doc.composite_dirty,
            "draw_brush_stamp must not trigger full composite_dirty"
        );
        assert!(doc.dirty_rect.is_some());
        doc.ensure_composite_cache_rgba();

        assert!(doc.draw_brush_segment(
            &paint_layer_id,
            60.0,
            70.0,
            165.0,
            110.0,
            10.0,
            14.0,
            0xFF22_66EE,
            &preset,
            false,
            false,
            None,
            2,
        ));
        assert!(
            !doc.composite_dirty,
            "draw_brush_segment must not trigger full composite_dirty"
        );
        doc.ensure_composite_cache_rgba();

        assert!(doc.draw_brush_segment(
            &paint_layer_id,
            90.0,
            80.0,
            120.0,
            95.0,
            6.0,
            6.0,
            0xFFFF_FFFF,
            &preset,
            true,
            true,
            None,
            3,
        ));
        assert!(
            !doc.composite_dirty,
            "eraser segment must not trigger full composite_dirty"
        );
        doc.ensure_composite_cache_rgba();

        assert!(doc.draw_spray_particles(
            &paint_layer_id,
            vec![
                180.0, 60.0, 5.0, 1.0, 190.0, 68.0, 7.0, 0.8, 175.0, 75.0, 4.0, 0.9
            ],
            0xFF10_AA55,
            0.5,
            false,
        ));
        assert!(!doc.composite_dirty);
        doc.ensure_composite_cache_rgba();

        assert!(doc.apply_smudge_dab(
            &paint_layer_id,
            Point2::new(70.0, 75.0),
            Point2::new(82.0, 82.0),
            12.0,
            0.5,
            0.6,
        ));
        assert!(!doc.composite_dirty);
        doc.ensure_composite_cache_rgba();

        assert!(doc.apply_liquify_dab(
            &paint_layer_id,
            Point2::new(140.0, 100.0),
            Point2::new(152.0, 104.0),
            14.0,
            0.45,
            0.6,
            0.25,
        ));
        assert!(!doc.composite_dirty);
        doc.ensure_composite_cache_rgba();

        let partial_rgba = doc.composite_cache_rgba.clone();
        let full_rgba = argb_to_rgba(&doc.composite_argb());
        assert_eq!(
            partial_rgba, full_rgba,
            "局部脏矩形合成结果必须与全图合成逐像素 100% 一致"
        );

        // 2. Performance benchmark on a full 1920x1080 canvas:
        //    single 10px brush stroke partial recomposition must be well under 2ms.
        let mut hd_doc = LiveDocument::new("1080p-perf", 1920, 1080, 0xFFFF_FFFF);
        let hd_layer_id = hd_doc.layers[1].id.clone();
        hd_doc.ensure_composite_cache_rgba();

        let mut total_us = 0u128;
        let iters = 20u32;
        for i in 0..iters {
            let x0 = 200.0 + (i as f32) * 12.0;
            let y0 = 300.0 + ((i as f32) * 0.3).sin() * 20.0;
            let x1 = x0 + 12.0;
            let y1 = 300.0 + (((i + 1) as f32) * 0.3).sin() * 20.0;
            assert!(hd_doc.draw_brush_segment(
                &hd_layer_id,
                x0,
                y0,
                x1,
                y1,
                5.0,
                5.0,
                0xFF11_1111,
                &preset,
                false,
                false,
                None,
                i + 10,
            ));
            assert!(!hd_doc.composite_dirty);
            let t0 = Instant::now();
            hd_doc.ensure_composite_cache_rgba();
            total_us += t0.elapsed().as_micros();
        }
        let avg_ms = (total_us as f64) / (iters as f64) / 1000.0;
        eprintln!("[dirty_rect_perf] 1920x1080 10px brush partial composite avg = {avg_ms:.4} ms");
        assert!(
            avg_ms < 2.0,
            "单次局部脏矩形合成耗时应 < 2ms，实际 = {avg_ms:.4} ms"
        );

        // Also verify pixel-exact parity on the 1920x1080 document after 20 partial strokes.
        let hd_full_rgba = argb_to_rgba(&hd_doc.composite_argb());
        assert_eq!(
            hd_doc.composite_cache_rgba, hd_full_rgba,
            "1920x1080 多次局部脏矩形合成后应与全图合成逐像素一致"
        );
    }

    #[test]
    fn thumbnails_encode_white_navigator_and_framed_layer_previews() {
        let doc = LiveDocument::new("thumb-check", 1920, 1080, 0xFFFF_FFFF);

        // Navigator thumbnail: 512x288 PNG, crisp 1px darkroom border, pure white interior.
        let nav_bytes = bern::files::read_served(&doc.navigator_thumbnail_url.url)
            .expect("navigator thumbnail must be served");
        let nav_img = image::load_from_memory(&nav_bytes)
            .expect("valid navigator PNG")
            .to_rgba8();
        assert_eq!(nav_img.dimensions(), (512, 288));
        assert_eq!(
            nav_img.get_pixel(0, 0).0,
            [62, 62, 72, 255],
            "1px darkroom border"
        );
        assert_eq!(
            nav_img.get_pixel(256, 144).0,
            [255, 255, 255, 255],
            "opaque white canvas center"
        );

        // Background layer thumbnail: 128x72 PNG, crisp border + white interior.
        let bg_bytes = bern::files::read_served(&doc.layers[0].thumbnail_url.url)
            .expect("background layer thumbnail must be served");
        let bg_img = image::load_from_memory(&bg_bytes)
            .expect("valid bg layer PNG")
            .to_rgba8();
        assert_eq!(bg_img.dimensions(), (128, 72));
        assert_eq!(bg_img.get_pixel(0, 0).0, [62, 62, 72, 255]);
        assert_eq!(bg_img.get_pixel(64, 36).0, [255, 255, 255, 255]);

        // Blank transparent layer thumbnail: bright gray-white checkerboard + border (never dark/black).
        let top_bytes = bern::files::read_served(&doc.layers[1].thumbnail_url.url)
            .expect("top layer thumbnail must be served");
        let top_img = image::load_from_memory(&top_bytes)
            .expect("valid top layer PNG")
            .to_rgba8();
        assert_eq!(top_img.dimensions(), (128, 72));
        assert_eq!(top_img.get_pixel(0, 0).0, [62, 62, 72, 255]);
        let light_px = top_img.get_pixel(2, 2).0;
        let dark_px = top_img.get_pixel(2 + LAYER_THUMB_CHECKER_CELL, 2).0;
        assert_eq!(
            light_px[3], 255,
            "transparent layer thumbnail must be opaque checkerboard"
        );
        assert_eq!(
            dark_px[3], 255,
            "transparent layer thumbnail must be opaque checkerboard"
        );
        assert!(
            light_px[0] >= 240 && light_px[1] >= 240 && light_px[2] >= 240,
            "light checker cell must be bright white-gray, got {light_px:?}"
        );
        assert!(
            (180..=220).contains(&dark_px[0])
                && (180..=220).contains(&dark_px[1])
                && (180..=220).contains(&dark_px[2]),
            "dark checker cell must be crisp light-gray (180..=220), got {dark_px:?}"
        );
        assert!(
            light_px[0].saturating_sub(dark_px[0]) >= 35,
            "checker cells must have strong contrast (>= 35), got light={light_px:?}, dark={dark_px:?}"
        );

        // Small canvas (16x16) integer-upscales 8x -> 128x128 with crisp checkerboard cells & 1px border.
        let tiny_doc = LiveDocument::new("tiny-thumb", 16, 16, 0x0000_0000);
        let tiny_bytes = bern::files::read_served(&tiny_doc.layers[1].thumbnail_url.url)
            .expect("tiny layer thumbnail must be served");
        let tiny_img = image::load_from_memory(&tiny_bytes)
            .expect("valid tiny PNG")
            .to_rgba8();
        assert_eq!(tiny_img.dimensions(), (128, 128));
        assert_ne!(
            tiny_img.get_pixel(2, 2).0,
            tiny_img.get_pixel(2 + LAYER_THUMB_CHECKER_CELL, 2).0,
            "16x16 canvas upscaled to 128x128 must show crisp alternating checkerboard cells"
        );
    }

    #[test]
    fn cow_snapshot_shares_unmodified_layers_and_exports_dirty_bgra_rect() {
        let mut doc = LiveDocument::new("cow-bgra-test", 256, 256, 0xFFFF_FFFF);
        let paint_id = doc.layers[1].id.clone();

        // First pull must export full frame (status == 2) in premultiplied BGRA8.
        let mut buf = vec![0u8; 256 * 256 * 4];
        let (st0, w, h, x, y, rw, rh) = doc.write_dirty_bgra_premul_into(Some(&mut buf), false);
        assert_eq!((st0, w, h, x, y, rw, rh), (2, 256, 256, 0, 0, 256, 256));
        // Second pull without pixel edits must return 0 (no change).
        let (st1, ..) = doc.write_dirty_bgra_premul_into(Some(&mut buf), false);
        assert_eq!(st1, 0);

        // Capture COW snapshot: both layers share Arc buffers with snapshot (zero copy!).
        let snap = doc.capture_snapshot();
        assert!(Arc::ptr_eq(&doc.layers[0].pixels, &snap.layers[0].pixels));
        assert!(Arc::ptr_eq(&doc.layers[1].pixels, &snap.layers[1].pixels));

        // Draw a small localized brush stamp on layer 1:
        // - Layer 0 (unmodified) remains shared with snapshot!
        // - Layer 1 detaches via Arc::make_mut.
        // - Dirty BGRA export returns status == 1 with localized sub-rect < full canvas.
        let preset = BrushPreset::default();
        let prev_pix_rev = doc.pixel_revision;
        assert!(doc.draw_brush_stamp(
            &paint_id,
            100.0,
            120.0,
            6.0,
            0xFF20_60E0,
            &preset,
            false,
            None,
            7,
        ));
        assert!(doc.pixel_revision > prev_pix_rev);
        assert!(Arc::ptr_eq(&doc.layers[0].pixels, &snap.layers[0].pixels));
        assert!(!Arc::ptr_eq(&doc.layers[1].pixels, &snap.layers[1].pixels));

        let (st2, _, _, dx, dy, drw, drh) = doc.write_dirty_bgra_premul_into(Some(&mut buf), false);
        assert_eq!(
            st2, 1,
            "localized brush stamp must export partial dirty rect"
        );
        assert!(
            drw < 64 && drh < 64,
            "dirty rect should stay localized ({drw}x{drh})"
        );
        assert!(dx <= 100 && dx + drw > 100 && dy <= 120 && dy + drh > 120);

        // Verify premultiplied BGRA channel ordering at the stamp center (B=0xE0, G=0x60, R=0x20, A=0xFF).
        let lx = (100 - dx) as usize;
        let ly = (120 - dy) as usize;
        let off = (ly * drw as usize + lx) * 4;
        assert_eq!(buf[off + 3], 255);
        assert!(
            buf[off] > buf[off + 2],
            "BGRA blue channel should exceed red for #2060E0"
        );
    }

    #[test]
    fn exports_dirty_straight_rgba_with_mirror_bw_and_retry() {
        let mut doc = LiveDocument::new("dirty-rgba-test", 128, 96, 0xFFFF_FFFF);
        let paint_id = doc.layers[1].id.clone();

        // Undersized buffer returns negative required bytes and preserves dirty state.
        let mut tiny = vec![0u8; 16];
        let (st_short, w, h, x, y, rw, rh) = doc.write_dirty_rgba_into(Some(&mut tiny), false);
        assert_eq!(st_short, -((128 * 96 * 4) as i32));
        assert_eq!((w, h, x, y, rw, rh), (128, 96, 0, 0, 128, 96));

        // Retry with full buffer succeeds with status == 2, then returns 0 on idle pull.
        let mut buf = vec![0u8; 128 * 96 * 4];
        let (st_full, ..) = doc.write_dirty_rgba_into(Some(&mut buf), false);
        assert_eq!(st_full, 2);
        assert_eq!(doc.write_dirty_rgba_into(Some(&mut buf), false).0, 0);

        // Localized straight RGBA8 dirty rect at (30, 40) with R=0xE0, G=0x60, B=0x20, A=0xFF.
        let preset = BrushPreset::default();
        assert!(doc.draw_brush_stamp(
            &paint_id,
            30.0,
            40.0,
            6.0,
            0xFFE0_6020,
            &preset,
            false,
            None,
            11,
        ));
        let (st_local, _, _, dx, dy, drw, drh) = doc.write_dirty_rgba_into(Some(&mut buf), false);
        assert_eq!(st_local, 1);
        assert!(drw < 48 && drh < 48);
        assert!(dx <= 30 && dx + drw > 30 && dy <= 40 && dy + drh > 40);
        let off = (((40 - dy) as usize) * drw as usize + ((30 - dx) as usize)) * 4;
        assert!(
            buf[off] > buf[off + 2],
            "Straight RGBA red channel must exceed blue for #E06020"
        );
        assert_eq!(buf[off + 3], 255);

        // Mirror preview flips dirty rect x-coordinates and horizontal pixels.
        doc.mirror_preview = true;
        assert!(doc.draw_brush_stamp(
            &paint_id,
            20.0,
            50.0,
            6.0,
            0xFF10_C040,
            &preset,
            false,
            None,
            12,
        ));
        let (st_mir, _, _, mdx, mdy, mrw, mrh) = doc.write_dirty_rgba_into(Some(&mut buf), false);
        assert_eq!(st_mir, 1);
        let mirrored_x = 128 - 1 - 20;
        assert!(mdx <= mirrored_x && mdx + mrw > mirrored_x && mdy <= 50 && mdy + mrh > 50);
        let moff = (((50 - mdy) as usize) * mrw as usize + ((mirrored_x - mdx) as usize)) * 4;
        assert!(
            buf[moff + 1] > buf[moff],
            "Mirrored RGBA green channel must land at mirrored x"
        );

        // Black & white preview converts RGB to luma while keeping Straight RGBA8 alpha.
        doc.black_white_preview = true;
        let (st_bw, _, _, _, _, bw_w, bw_h) = doc.write_dirty_rgba_into(Some(&mut buf), true);
        assert_eq!((st_bw, bw_w, bw_h), (2, 128, 96));
        let bw_off = (50 * 128 + mirrored_x as usize) * 4;
        assert_eq!(buf[bw_off], buf[bw_off + 1]);
        assert_eq!(buf[bw_off + 1], buf[bw_off + 2]);
        assert_eq!(buf[bw_off + 3], 255);
    }

    #[test]
    fn nearest_thumbnails_preserve_exact_hard_edge_colors_without_bilinear_blending() {
        const COL_A_ARGB: u32 = 0xFF12_34E8;
        const COL_B_ARGB: u32 = 0xFFE8_C010;
        const COL_A_RGBA: [u8; 4] = [0x12, 0x34, 0xE8, 0xFF];
        const COL_B_RGBA: [u8; 4] = [0xE8, 0xC0, 0x10, 0xFF];
        const BORDER: [u8; 4] = [62, 62, 72, 255];

        // 1. 64×64 hard-edge checkerboard + alternating stripe canvas.
        let w = 64u32;
        let h = 64u32;
        let mut doc = LiveDocument::new("nearest-64", w, h, COL_A_ARGB);
        {
            let px = doc.layers[0].pixels_mut();
            for y in 0..h as usize {
                for x in 0..w as usize {
                    // Top half: 1px checkerboard; bottom half: 1px vertical stripes.
                    let is_b = if y < 32 { (x + y) & 1 == 1 } else { x & 1 == 1 };
                    px[y * w as usize + x] = if is_b { COL_B_ARGB } else { COL_A_ARGB };
                }
            }
        }
        doc.layers[0].thumb_dirty = true;
        doc.mark_changed(false);
        doc.ensure_composite_cache_rgba();

        // Navigator thumbnail: 64×64 -> integer 8× upscale -> 512×512.
        let (nw, nh, nav_rgba) = render_rgba_thumbnail_rgba(
            &doc.composite_cache_rgba,
            w,
            h,
            NAV_THUMB_MAX_SIDE,
            NAV_THUMB_CHECKER_CELL,
        );
        assert_eq!((nw, nh), (512, 512));
        for y in 0..nh as usize {
            for x in 0..nw as usize {
                let off = (y * nw as usize + x) * 4;
                let got = [
                    nav_rgba[off],
                    nav_rgba[off + 1],
                    nav_rgba[off + 2],
                    nav_rgba[off + 3],
                ];
                if x == 0 || y == 0 || x == nw as usize - 1 || y == nh as usize - 1 {
                    assert_eq!(got, BORDER, "border pixel mismatch at ({x}, {y})");
                } else {
                    let sx = x / 8;
                    let sy = y / 8;
                    let is_b = if sy < 32 {
                        (sx + sy) & 1 == 1
                    } else {
                        sx & 1 == 1
                    };
                    let expected = if is_b { COL_B_RGBA } else { COL_A_RGBA };
                    assert_eq!(
                        got, expected,
                        "navigator thumbnail pixel ({x},{y}) must match exact nearest color without interpolation"
                    );
                }
            }
        }

        // Strided async worker path must match synchronous render_rgba_thumbnail_rgba byte-for-byte.
        let (sw_nav, sh_nav, mut strided_nav) =
            sample_rgba_thumbnail_strided(&doc.composite_cache_rgba, w, h, NAV_THUMB_MAX_SIDE);
        finalize_sampled_rgba_thumbnail(&mut strided_nav, sw_nav, sh_nav, NAV_THUMB_CHECKER_CELL);
        assert_eq!((sw_nav, sh_nav), (512, 512));
        assert_eq!(strided_nav, nav_rgba);

        // Layer thumbnail: 64×64 -> integer 2× upscale -> 128×128.
        let (lw, lh, layer_rgba) = render_argb_thumbnail_rgba(
            &doc.layers[0].pixels,
            w,
            h,
            LAYER_THUMB_MAX_SIDE,
            LAYER_THUMB_CHECKER_CELL,
        );
        assert_eq!((lw, lh), (128, 128));
        for y in 0..lh as usize {
            for x in 0..lw as usize {
                let off = (y * lw as usize + x) * 4;
                let got = [
                    layer_rgba[off],
                    layer_rgba[off + 1],
                    layer_rgba[off + 2],
                    layer_rgba[off + 3],
                ];
                if x == 0 || y == 0 || x == lw as usize - 1 || y == lh as usize - 1 {
                    assert_eq!(got, BORDER, "layer thumb border mismatch at ({x}, {y})");
                } else {
                    let sx = x / 2;
                    let sy = y / 2;
                    let is_b = if sy < 32 {
                        (sx + sy) & 1 == 1
                    } else {
                        sx & 1 == 1
                    };
                    let expected = if is_b { COL_B_RGBA } else { COL_A_RGBA };
                    assert_eq!(
                        got, expected,
                        "layer thumbnail pixel ({x},{y}) must match exact nearest color without interpolation"
                    );
                }
            }
        }

        // 2. Project document preview for 64×64 upscales 4× to 256×256 with zero blended pixels.
        let proj = doc.to_project_document();
        let preview_png = proj.preview_bytes.expect("project preview png must exist");
        let decoded = image::load_from_memory(&preview_png)
            .expect("decode project preview png")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (256, 256));
        for (x, y, px) in decoded.enumerate_pixels() {
            assert!(
                px.0 == COL_A_RGBA || px.0 == COL_B_RGBA,
                "project preview pixel ({x},{y})={:?} has unexpected blended color",
                px.0
            );
        }

        // 3. Non-square large canvas (512×128) keeps exact aspect ratio (256×64) in project preview
        //    and has zero blended colors in nearest downscale.
        let mut wide = LiveDocument::new("wide-512x128", 512, 128, COL_A_ARGB);
        {
            let px = wide.layers[0].pixels_mut();
            for y in 0..128usize {
                for x in 0..512usize {
                    px[y * 512 + x] = if (x / 4 + y / 4) & 1 == 1 {
                        COL_B_ARGB
                    } else {
                        COL_A_ARGB
                    };
                }
            }
        }
        wide.mark_changed(false);
        let wide_proj = wide.to_project_document();
        let wide_dec = image::load_from_memory(&wide_proj.preview_bytes.expect("wide preview png"))
            .expect("decode wide preview png")
            .to_rgba8();
        assert_eq!(wide_dec.dimensions(), (256, 64));
        for (x, y, px) in wide_dec.enumerate_pixels() {
            assert!(
                px.0 == COL_A_RGBA || px.0 == COL_B_RGBA,
                "wide preview pixel ({x},{y})={:?} has unexpected blended color",
                px.0
            );
        }

        // 4. `refresh_thumbnails` publishes un-upscaled 64×64 raw RGBA into `mem_images::by_url_rgba`
        //    (preserving alpha with no checkerboard/border), and downscales 512×128 -> 256×64 / 128×32.
        doc.layers[0].thumb_dirty = true;
        doc.refresh_thumbnails();
        let (nav_rw, nav_rh, nav_raw) = mem_images::read_raw_rgba(&doc.navigator_thumbnail_url.url)
            .expect("navigator raw RGBA cached");
        assert_eq!((nav_rw, nav_rh), (64, 64));
        assert_eq!(&nav_raw[0..4], &COL_A_RGBA);
        let (layer_rw, layer_rh, layer_raw) =
            mem_images::read_raw_rgba(&doc.layers[0].thumbnail_url.url)
                .expect("layer raw RGBA cached");
        assert_eq!((layer_rw, layer_rh), (64, 64));
        assert_eq!(&layer_raw[0..4], &COL_A_RGBA);
        // Transparent layer keeps alpha=0 in raw RGBA (no baked checkerboard).
        let (trw, trh, traw) = mem_images::read_raw_rgba(&doc.layers[1].thumbnail_url.url)
            .expect("transparent layer raw RGBA cached");
        assert_eq!((trw, trh), (64, 64));
        assert_eq!(&traw[0..4], &[0, 0, 0, 0]);
        // Large 512×128 downscales proportionally without upscaling or interpolation.
        let (dw, dh, draw) =
            sample_argb_raw_nearest(&wide.layers[0].pixels, 512, 128, LAYER_THUMB_MAX_SIDE);
        assert_eq!((dw, dh), (128, 32));
        for px in draw.chunks_exact(4) {
            assert!(px == COL_A_RGBA || px == COL_B_RGBA);
        }
    }

    #[test]
    fn downscale_thumbnails_preserve_1px_fine_lines_and_keep_small_pixel_art_exact() {
        // 1. 2048×2048 white opaque canvas with 1px black horizontal line (y = 1001, which
        //    strictly misses nearest-neighbor row hits `4*k + 2`) and 1px black diagonal (x == y).
        let w = 2048u32;
        let h = 2048u32;
        let mut white_rgba = vec![255u8; (w as usize) * (h as usize) * 4];
        let horiz_y = 1001usize;
        for x in 0..w as usize {
            let off_h = (horiz_y * w as usize + x) * 4;
            white_rgba[off_h] = 0;
            white_rgba[off_h + 1] = 0;
            white_rgba[off_h + 2] = 0;
            white_rgba[off_h + 3] = 255;

            let off_d = (x * w as usize + x) * 4;
            white_rgba[off_d] = 0;
            white_rgba[off_d + 1] = 0;
            white_rgba[off_d + 2] = 0;
            white_rgba[off_d + 3] = 255;
        }

        let (nw, nh, nav_white) = sample_rgba_raw_nearest(&white_rgba, w, h, NAV_THUMB_MAX_SIDE);
        assert_eq!((nw, nh), (512, 512));
        let mapped_y = horiz_y / 4;
        for x in 0..nw as usize {
            let off_h = (mapped_y * nw as usize + x) * 4;
            assert_eq!(nav_white[off_h + 3], 255);
            assert!(
                nav_white[off_h] < 220 && nav_white[off_h + 1] < 220 && nav_white[off_h + 2] < 220,
                "horizontal 1px line broke at x={x}: {:?}",
                &nav_white[off_h..off_h + 4]
            );

            let off_d = (x * nw as usize + x) * 4;
            assert_eq!(nav_white[off_d + 3], 255);
            assert!(
                nav_white[off_d] < 220 && nav_white[off_d + 1] < 220 && nav_white[off_d + 2] < 220,
                "diagonal 1px line broke at ({x},{x}): {:?}",
                &nav_white[off_d..off_d + 4]
            );
        }

        // 2. 2048×2048 transparent canvas with 1px pure red horizontal & diagonal lines:
        //    must stay continuous in both navigator (512) and layer (128) thumbnails with
        //    pure straight red (255, 0, 0) and zero black/white halo fringing.
        let mut trans_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut trans_argb = vec![0u32; (w as usize) * (h as usize)];
        for x in 0..w as usize {
            let off_h = (horiz_y * w as usize + x) * 4;
            trans_rgba[off_h..off_h + 4].copy_from_slice(&[255, 0, 0, 255]);
            trans_argb[horiz_y * w as usize + x] = 0xFFFF0000;

            let off_d = (x * w as usize + x) * 4;
            trans_rgba[off_d..off_d + 4].copy_from_slice(&[255, 0, 0, 255]);
            trans_argb[x * w as usize + x] = 0xFFFF0000;
        }

        let (tnw, tnh, nav_trans) = sample_rgba_raw_nearest(&trans_rgba, w, h, NAV_THUMB_MAX_SIDE);
        assert_eq!((tnw, tnh), (512, 512));
        for x in 0..tnw as usize {
            let off_h = (mapped_y * tnw as usize + x) * 4;
            assert!(
                nav_trans[off_h + 3] > 0,
                "transparent horizontal 1px line vanished at x={x}"
            );
            assert_eq!(
                &nav_trans[off_h..off_h + 3],
                &[255, 0, 0],
                "premultiplied box filter must not fringe straight RGB at x={x}"
            );

            let off_d = (x * tnw as usize + x) * 4;
            assert!(
                nav_trans[off_d + 3] > 0,
                "transparent diagonal 1px line vanished at ({x},{x})"
            );
            assert_eq!(&nav_trans[off_d..off_d + 3], &[255, 0, 0]);
        }

        let (tlw, tlh, layer_trans) =
            sample_argb_raw_nearest(&trans_argb, w, h, LAYER_THUMB_MAX_SIDE);
        assert_eq!((tlw, tlh), (128, 128));
        let mapped_layer_y = horiz_y / 16;
        for x in 0..tlw as usize {
            let off_h = (mapped_layer_y * tlw as usize + x) * 4;
            assert!(
                layer_trans[off_h + 3] > 0,
                "layer thumbnail horizontal 1px line vanished at x={x}"
            );
            assert_eq!(&layer_trans[off_h..off_h + 3], &[255, 0, 0]);

            let off_d = (x * tlw as usize + x) * 4;
            assert!(
                layer_trans[off_d + 3] > 0,
                "layer thumbnail diagonal 1px line vanished at ({x},{x})"
            );
            assert_eq!(&layer_trans[off_d..off_d + 3], &[255, 0, 0]);
        }

        // 3. Non-integer downscale (1000×1000 -> 512×512) preserves 1px line continuously.
        let nw_src = 1000u32;
        let mut non_int_rgba = vec![255u8; (nw_src as usize) * (nw_src as usize) * 4];
        for x in 0..nw_src as usize {
            let off_d = (x * nw_src as usize + x) * 4;
            non_int_rgba[off_d] = 0;
            non_int_rgba[off_d + 1] = 0;
            non_int_rgba[off_d + 2] = 0;
            non_int_rgba[off_d + 3] = 255;
        }
        let (niw, nih, ni_out) =
            sample_rgba_raw_nearest(&non_int_rgba, nw_src, nw_src, NAV_THUMB_MAX_SIDE);
        assert_eq!((niw, nih), (512, 512));
        for d in 0..niw as usize {
            let off = (d * niw as usize + d) * 4;
            assert!(
                ni_out[off] < 240,
                "non-integer downscale diagonal broke at ({d},{d}): {:?}",
                &ni_out[off..off + 4]
            );
        }

        // 4. 16×16 small pixel-art canvas stays exact 1:1 with zero blurring.
        let mut small_rgba = vec![0u8; 16 * 16 * 4];
        let mut small_argb = vec![0u32; 16 * 16];
        for y in 0..16usize {
            for x in 0..16usize {
                let idx = y * 16 + x;
                let (r, g, b, a) = if (x + y) & 1 == 0 {
                    (20u8, 40u8, 220u8, 255u8)
                } else {
                    (240u8, 210u8, 30u8, 128u8)
                };
                small_rgba[idx * 4..idx * 4 + 4].copy_from_slice(&[r, g, b, a]);
                small_argb[idx] =
                    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            }
        }
        let (srw, srh, s_rgba_out) =
            sample_rgba_raw_nearest(&small_rgba, 16, 16, NAV_THUMB_MAX_SIDE);
        assert_eq!((srw, srh), (16, 16));
        assert_eq!(s_rgba_out, small_rgba);
        let (slw, slh, s_argb_out) =
            sample_argb_raw_nearest(&small_argb, 16, 16, LAYER_THUMB_MAX_SIDE);
        assert_eq!((slw, slh), (16, 16));
        assert_eq!(s_argb_out, small_rgba);
    }

    #[test]
    fn clip_canvas_rect_and_f32_bounds_handle_edge_cases() {
        // Empty canvas dimensions always clip to None.
        assert_eq!(clip_canvas_rect(0, 100, 0, 0, 10, 10), None);
        assert_eq!(clip_canvas_rect(100, 0, 0, 0, 10, 10), None);
        assert_eq!(clip_canvas_f32_bounds(0, 100, 0.0, 0.0, 10.0, 10.0), None);
        assert_eq!(clip_canvas_f32_bounds(100, 0, 0.0, 0.0, 10.0, 10.0), None);

        // Width/height above i32::MAX must not wrap negative and panic in clamp.
        assert_eq!(
            clip_canvas_rect(u32::MAX, 100, -5, 10, 200, 50),
            Some((0, 10, 200, 50))
        );
        assert_eq!(
            clip_canvas_rect(100, u32::MAX, 5, -10, 50, 200),
            Some((5, 0, 50, 200))
        );

        // Negative coordinates completely outside vs partially intersecting.
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, -50.0, -40.0, -10.0, -5.0),
            None
        );
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, -10.0, -5.0, 5.2, 4.1),
            Some((0, 0, 7, 6))
        );

        // Boundary-tangent cases: outside edges clip to None; interior edge pixels remain included.
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, -5.0, 10.0, -1.0, 20.0),
            None
        );
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, 100.0, 10.0, 105.0, 20.0),
            None
        );
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, 0.0, 0.0, 0.0, 0.0),
            Some((0, 0, 1, 1))
        );
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, 99.0, 79.0, 99.0, 79.0),
            Some((99, 79, 100, 80))
        );

        // Huge finite coordinates (3e9 > i32::MAX) must saturate cleanly without overflow panic.
        assert_eq!(clip_canvas_f32_bounds(100, 80, 3e9, 0.0, 3e9, 10.0), None);
        assert_eq!(clip_canvas_f32_bounds(100, 80, -3e9, 0.0, -3e9, 10.0), None);
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, -3e9, -3e9, 3e9, 3e9),
            Some((0, 0, 100, 80))
        );

        // Non-finite inputs (NaN / +Inf / -Inf) must return None.
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, f32::NAN, 0.0, 10.0, 10.0),
            None
        );
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, 0.0, 0.0, f32::INFINITY, 10.0),
            None
        );
        assert_eq!(
            clip_canvas_f32_bounds(100, 80, f32::NEG_INFINITY, 0.0, 10.0, 10.0),
            None
        );
    }

    #[test]
    fn finish_shared_brush_unpainted_skips_layer_clone() {
        let mut doc = LiveDocument::new("unpainted", 1024, 1024, 0);
        let id = doc.selected_layer_id.clone();
        let snapshot = doc.layers[1].pixels.clone();
        doc.prepare_shared_brush(&id);
        assert!(doc.shared_brush.is_some());
        #[cfg(not(target_family = "wasm"))]
        let copy = doc.shared_brush.as_ref().unwrap().copy.clone();
        doc.finish_shared_brush();
        assert!(doc.shared_brush.is_none());
        assert!(Arc::ptr_eq(&doc.layers[1].pixels, &snapshot));
        #[cfg(not(target_family = "wasm"))]
        assert!(copy.ready.get().is_none());
    }

    #[test]
    fn eyedropper_ignore_layer_effects_samples_raw_layer_and_fallbacks() {
        // Start with transparent background so we can also test fully transparent sampling.
        let mut doc = LiveDocument::new("eyedropper_raw", 8, 8, 0x0000_0000);
        // Layer 0 (bottom): warm base color at (1, 1) and (2, 2); transparent elsewhere.
        let base_color = 0xFF80_B0E0u32;
        {
            let px = doc.layers[0].pixels_mut();
            px[1 * 8 + 1] = base_color;
            px[2 * 8 + 2] = 0x8033_6699; // semi-transparent straight pixel
        }
        doc.layers[0].blend_mode = BlendMode::Multiply;
        doc.layers[0].opacity = 0.4;

        // Layer 1 (top, active): Multiply + 50% opacity + vivid coral raw pixel at (1, 1),
        // transparent at (2, 2) and (5, 5), and clipped pixel at (3, 3) where base is transparent.
        let active_raw_rgb = 0x00E0_6040u32;
        let active_pixel = 0xC000_0000 | active_raw_rgb; // straight ARGB with partial pixel alpha
        doc.layers[1].blend_mode = BlendMode::Multiply;
        doc.layers[1].opacity = 0.5;
        {
            let px = doc.layers[1].pixels_mut();
            px[1 * 8 + 1] = active_pixel;
            px[3 * 8 + 3] = 0xFF12_3456;
        }
        let active_id = doc.layers[1].id.clone();
        doc.selected_layer_id = active_id;

        // 1) At (1, 1): composite is darkened by Multiply + 50% opacity over base_color,
        //    whereas ignore_layer_effects=true returns the exact raw unblended active layer RGB.
        let composite = doc.sample_eyedropper_argb(1, 1, false);
        let raw = doc.sample_eyedropper_argb(1, 1, true);
        assert_eq!(raw, 0xFF00_0000 | active_raw_rgb);
        assert_ne!(composite & 0x00FF_FFFF, active_raw_rgb);
        let comp_r = (composite >> 16) & 0xff;
        let raw_r = (raw >> 16) & 0xff;
        assert!(
            comp_r < raw_r,
            "Multiply composite red ({comp_r}) should be darker than raw red ({raw_r})"
        );

        // 2) Clipping mask on active layer over transparent base at (3, 3):
        //    composite yields 0 (clipped out), ignore_layer_effects=true still returns raw RGB.
        doc.layers[1].clipping_mask = true;
        assert_eq!(doc.sample_eyedropper_argb(3, 3, false), 0);
        assert_eq!(doc.sample_eyedropper_argb(3, 3, true), 0xFF12_3456);
        doc.layers[1].clipping_mask = false;

        // 3) At (2, 2): active layer is transparent -> falls back to lower visible layer raw RGB
        //    (ignoring its Multiply blend mode & 0.4 opacity & straight pixel alpha).
        assert_eq!(doc.sample_eyedropper_argb(2, 2, true), 0xFF33_6699);

        // 4) When active layer is hidden, (1, 1) falls back to lower visible layer raw RGB.
        doc.layers[1].visible = false;
        assert_eq!(doc.sample_eyedropper_argb(1, 1, true), base_color);
        doc.layers[1].visible = true;

        // 5) At (5, 5): all visible layers are transparent -> returns 0.
        assert_eq!(doc.sample_eyedropper_argb(5, 5, true), 0);
        assert_eq!(doc.sample_eyedropper_argb(5, 5, false), 0);

        // 6) Out-of-bounds returns 0 safely.
        assert_eq!(doc.sample_raw_layer_argb(-1, 0), 0);
        assert_eq!(doc.sample_raw_layer_argb(8, 0), 0);
        assert_eq!(doc.sample_eyedropper_argb(0, 99, true), 0);
    }

    #[test]
    fn layer_adjust_transparent_overflow_commit_avoids_full_canvas_dirty() {
        let mut doc = LiveDocument::new("layer_adjust_transparent", 64, 64, 0xFFFF_FFFF);
        let layer_id = doc.selected_layer_id.clone();
        doc.selected_layer_mut().unwrap().overflow = Some(LayerOverflowBuffer {
            origin_x: -10,
            origin_y: -10,
            width: 64,
            height: 64,
            pixels: Arc::new(vec![0u32; 64 * 64]),
        });
        doc.ensure_composite_cache_rgba();
        let pixel_rev_before = doc.pixel_revision;

        assert!(doc.begin_layer_adjust_preview(&layer_id, false));
        assert_eq!(
            doc.layer_adjust_preview.as_ref().unwrap().content_bounds,
            None
        );
        assert!(doc.update_layer_adjust_preview(12, -8));
        assert_eq!(doc.pixel_revision, pixel_rev_before);

        assert!(doc.commit_layer_adjust_preview(16));
        assert_eq!(
            doc.pixel_revision, pixel_rev_before,
            "committing a transparent overflow move must not invalidate the full canvas pixel cache"
        );
        assert!(doc.dirty);
        let ov = doc.selected_layer().unwrap().overflow.as_ref().unwrap();
        assert_eq!((ov.origin_x, ov.origin_y), (2, -18));

        // Checked multiplication prevents overflow panic on huge dimensions.
        assert_eq!(
            LiveDocument::non_transparent_bounds_wh(&[], u32::MAX, u32::MAX),
            None
        );
    }

    #[test]
    fn layer_adjust_negative_overflow_drag_back_restores_pixels_with_tight_bounds() {
        let mut doc = LiveDocument::new("layer_adjust_negative", 64, 64, 0xFFFF_FFFF);
        let layer_id = doc.selected_layer_id.clone();
        let red = 0xFFE0_2020u32;
        {
            let px = doc.selected_layer_mut().unwrap().pixels_mut();
            for y in 4..12 {
                for x in 6..14 {
                    px[y * 64 + x] = red;
                }
            }
        }
        doc.mark_changed(false);
        doc.ensure_composite_cache_rgba();

        // 1. Drag completely off-canvas into negative coordinates and commit.
        assert!(doc.begin_layer_adjust_preview(&layer_id, false));
        assert_eq!(
            doc.layer_adjust_preview.as_ref().unwrap().content_bounds,
            Some((6, 4, 14, 12))
        );
        assert!(doc.update_layer_adjust_preview(-20, -16));
        assert!(doc.commit_layer_adjust_preview(16));
        assert!(
            doc.selected_layer().unwrap().pixels.iter().all(|&p| p == 0),
            "all pixels should be off-canvas after negative drag"
        );

        // 2. Drag back into the canvas: tight bounds must start at negative overflow coords.
        assert!(doc.begin_layer_adjust_preview(&layer_id, false));
        assert_eq!(
            doc.layer_adjust_preview.as_ref().unwrap().content_bounds,
            Some((-14, -12, -6, -4))
        );
        assert!(doc.update_layer_adjust_preview(24, 20));
        assert_eq!(
            doc.layer_adjust_preview.as_ref().unwrap().last_dirty_rect,
            Some((10, 8, 18, 16))
        );
        assert!(doc.commit_layer_adjust_preview(16));

        let layer = doc.selected_layer().unwrap();
        assert_eq!(layer.pixels[8 * 64 + 10], red);
        assert_eq!(layer.pixels[15 * 64 + 17], red);
        assert_eq!(layer.pixels[7 * 64 + 10], 0);
        assert_eq!(layer.pixels[16 * 64 + 10], 0);
    }
}
