//! Shared in-process core state backing both `MisaRinEngine` (Bern commands) and
//! `native_bridge` (120Hz `NativeView` pointer/gesture/composite/overlay FFI).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
#[cfg(not(target_family = "wasm"))]
use std::sync::Condvar;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use bern::CommandError;
use bern::resources::Resources;

use misa_rin_creative::{
    CanvasBounds, CurvePenPath, PerspectiveGuide, PerspectiveGuideMode as CreativePerspectiveMode,
    Point2, Rect2D, RenderedTextBitmap, Scene3dProxyMode, ShapeGenerator, ShapeToolVariant,
    SplatterSprayEngine, StrokeStabilizer, TextEngine, TextHandleKind, TextLayoutGeometry,
    VirtualPressure, apply_stylus_pressure_curve, next_char_offset, next_word_offset,
    prev_char_offset, prev_word_offset, utf8_offset_to_utf16, utf16_offset_to_utf8, word_bounds_at,
};
#[cfg(target_family = "wasm")]
use misa_rin_creative::{GpuPathTraceScenePacket, ProgressiveBakeSession};
#[cfg(not(target_family = "wasm"))]
use misa_rin_creative::{GpuPathTracerContext, gpu_pathtracer::gpu_safe_batch_spp};
use misa_rin_engine::{
    brush_math::{
        MIN_DISTANCE_SPACING, StrokeSampleInfo, StrokeSpeedSmoother, apply_hsv_jitter,
        directional_spacing, normalize_barrel_rotation_deg, pixel_rand01,
    },
    cpu_brush::{
        BrushDab, SmudgeStrokeState, StampPoint, cpu_brush_sample_segment_points_with_residual,
        cpu_brush_single_stamp_point,
    },
};
#[cfg(not(target_family = "wasm"))]
use misa_rin_formats::rin::ProjectSummary;
use misa_rin_formats::{
    PresetExternalResources,
    blend::{argb_to_rgba, rgba_to_argb},
    brush_library::{BrushLibrary, BrushPackageCodec, BrushPreset, BrushShape},
    convert_kpp_bytes_to_mrb_with_resources, convert_myb_bytes_to_mrb,
    export::encode_png_rgba,
    import_kpp_bundle_bytes,
    palette::{
        PALETTE_LIBRARY_VERSION, PaletteColor, PaletteLibrary, StoredPaletteCard,
        StoredPaletteSwatch, default_builtin_palette_library, parse_palette_library_json,
        serialize_palette_library_json,
    },
    pattern_library::BrushPatternLibrary,
    preferences::{
        AppPreferences, AppearanceTuning, BucketSwallowColorLineMode,
        CanvasFilterMode as PrefCanvasFilterMode, DarkThemeTone as PrefDarkThemeTone,
        ExitConfirmMode as PrefExitConfirmMode, LocaleOverride, PenStrokeSliderRange,
        SprayMode as PrefSprayMode, ThemeMode as PrefThemeMode, WorkspaceLayoutPreference,
        round_ratio, round_stroke_width, round_stroke_width_clamped,
    },
    project_store::ProjectStore,
    rin::{CanvasTextData as RinTextData, generate_layer_id, generate_project_id},
};
use misa_rin_protocol::misarin::{
    AnimePoseBakeResolution, AnimePoseCameraPreset, AnimePoseLightingPreset, AnimePoseState,
    AppLocale, AppThemeMode, BakeAtmosphere, BakeGroundMaterial, BakePreset, BakeQuality,
    BakeResolution, BedrockActionsModalState, BedrockBakeState, BedrockModelKind, BedrockState,
    BedrockViewMode, BitmapExportFormat, BrushPatternInfo, BrushPresetInfo, BrushShapeInfo,
    BrushShapeKind, CanvasFilterMode, CanvasTool, ColorPickerMode, ColorState, Cube3dTextState,
    CubeExportFormat, CubeMaterialFace, DarkThemeTone, DialogKind, ExitConfirmMode,
    ExportDialogState, ExportModeKind, FilterKind, FilterSessionState, FloatingCardActionState,
    FloatingCardState, HandRefState, NamedOption, NewCanvasCategory, NewCanvasPresetItem,
    NewCanvasState, OptionalFeaturesState, PaletteCardInfo, PaletteSwatchInfo, PencilAction,
    PerfMetrics, PluginModalFieldKind, PluginModalFieldState, PluginModalState, PreferenceItemId,
    PreferencesState, PreferencesTab, ProjectRecordInfo, ReferenceCardInfo, RenderDiag,
    ResampleMode, SelectionPenMode, SelectionShape, ShapeVariant, SprayMode, State,
    StrokeSliderRange, StylusTelemetry, SwallowColorLineMode, SymmetryMode, SymmetryState,
    TextAlign, TextLayerGuardState, TextOrientation, TextToolState, ToolSettings, VectorPenMode,
    ViewTransformState, WorkspaceLayout, WorkspacePanelsState, WorkspaceTabSummary,
};
use serde_json::{Value, json};

#[cfg(not(target_family = "wasm"))]
use crate::document::{compute_filter_fast_preview, filter_fast_preview_dimensions};
use crate::{
    anime_pose_host::{
        ANIME_POSE_PLUGIN_ID, ANIME_POSE_STUDIO_VIEWPORT_ID, AnimePoseCardScene, AnimePoseHost,
        format_sun_time_label, render_params_for_card, render_params_from_state_with_pose,
        round_deg_1dp, round_slider_2dp, to_creative_camera_preset, to_creative_hand_pose,
    },
    bedrock_host::{BedrockHost, default_bedrock_bake_state, resolve_bake_dimensions},
    clock::MonotonicInstant,
    cube3d_host::{Cube3dHost, default_cube_object, get_face_slot},
    document::{
        ActiveStrokeSession, ActiveTextPreview, BrushDrawParams, BrushRenderAssets,
        CurvePenInteractiveState, LAYER_THUMB_CHECKER_CELL, LAYER_THUMB_MAX_SIDE,
        LayerOverflowBuffer, LiveDocument, LiveLayer, LiveReferenceCard, NAV_THUMB_CHECKER_CELL,
        NAV_THUMB_MAX_SIDE, PerspectivePenPreview, PressureSource, SelectionPreviewOverlay,
        ShapePreviewOverlay, blend_from_rin, blend_to_rin, compute_filter_full_preview,
        default_spray_settings, expand_brush_dabs_with_symmetry,
        expand_spray_particles_with_symmetry, expand_stamp_points_with_symmetry,
        filter_is_identity, perspective_guide_eq, render_fallback_thumbnail_from_raw,
        sample_argb_raw_nearest, sample_rgba_raw_nearest, sanitize_perspective_guide,
        symmetry_guide_lines, symmetry_transform_points, text_align_from_rin, text_align_to_rin,
        text_orientation_from_rin, text_orientation_to_rin,
    },
    file_io,
    handref_host::{
        HANDREF_CARD_VIEWPORT_PREFIX, HANDREF_PLUGIN_ID, HANDREF_STUDIO_VIEWPORT_ID,
        HandRefCardScene, HandRefHost, default_handref_state_localized,
    },
    mem_images,
    plugin_manager::{
        PendingBrushPackageImport, PluginManager, count_brushes_in_bundle_zip,
        default_plugin_modal_state, extract_first_kpp_from_bundle_zip, is_valid_plugin_id,
        sanitize_brush_pack_id,
    },
    plugin_store::sha256_hex,
    scene3d_layer::{
        Scene3dCameraDragSession, Scene3dGizmoDragSession, Scene3dMetaSnapshot,
        compute_scene3d_gizmo_overlay, empty_active_scene3d_state, gizmo_mode_to_str,
        hit_test_scene3d_gizmo, scan_scene3d_templates,
    },
    text_editor::{
        TEXT_ACTION_BACKSPACE, TEXT_ACTION_CANCEL, TEXT_ACTION_COMMIT,
        TEXT_ACTION_DECREASE_FONT_SIZE, TEXT_ACTION_DECREASE_LETTER_SPACING,
        TEXT_ACTION_DECREASE_LINE_HEIGHT, TEXT_ACTION_DELETE, TEXT_ACTION_DOC_END,
        TEXT_ACTION_DOC_START, TEXT_ACTION_DOWN, TEXT_ACTION_END, TEXT_ACTION_HOME,
        TEXT_ACTION_INCREASE_FONT_SIZE, TEXT_ACTION_INCREASE_LETTER_SPACING,
        TEXT_ACTION_INCREASE_LINE_HEIGHT, TEXT_ACTION_LEFT, TEXT_ACTION_NEWLINE, TEXT_ACTION_REDO,
        TEXT_ACTION_RIGHT, TEXT_ACTION_SELECT_ALL, TEXT_ACTION_TAB, TEXT_ACTION_TOGGLE_BOLD,
        TEXT_ACTION_TOGGLE_ITALIC, TEXT_ACTION_TOGGLE_STRIKETHROUGH, TEXT_ACTION_TOGGLE_UNDERLINE,
        TEXT_ACTION_UNDO, TEXT_ACTION_UP, TextBoxHit, TextDraftSnapshot, TextEditorState,
        TextPointerMode, handle_kind_str, is_corner_handle, normalize_rotation_deg,
        resize_anchor_local, solve_origin_for_fixed_anchor,
    },
};

/// Opens or activates the desktop multi-instance borderless OS utility window for a floating card.
/// On mobile / Web targets, floating cards fall back to the canvas-embedded overlay.
pub(crate) fn open_desktop_floating_card_window(card_id: &str) {
    #[cfg(not(any(target_os = "ios", target_os = "android", target_arch = "wasm32")))]
    {
        if !card_id.is_empty() {
            bern::window::open_keyed("floating_3d_window", card_id);
        }
    }
    #[cfg(any(target_os = "ios", target_os = "android", target_arch = "wasm32"))]
    {
        let _ = card_id;
    }
}

/// Closes the desktop multi-instance borderless OS utility window for a floating card.
pub(crate) fn close_desktop_floating_card_window(card_id: &str) {
    #[cfg(not(any(target_os = "ios", target_os = "android", target_arch = "wasm32")))]
    {
        if !card_id.is_empty() {
            bern::window::close_keyed("floating_3d_window", card_id);
        }
    }
    #[cfg(any(target_os = "ios", target_os = "android", target_arch = "wasm32"))]
    {
        let _ = card_id;
    }
}

// Pointer & gesture FFI constants shared with native_bridge.
pub const POINTER_DOWN: u32 = 0;
pub const POINTER_MOVE: u32 = 1;
pub const POINTER_UP: u32 = 2;
pub const POINTER_CANCEL: u32 = 3;
pub const POINTER_HOVER: u32 = 4;

pub const DEVICE_MOUSE: u32 = 0;
pub const DEVICE_STYLUS: u32 = 1;
pub const DEVICE_TOUCH: u32 = 2;
pub const DEVICE_STYLUS_ERASER: u32 = 3;

pub const MOD_SHIFT: u32 = 1;
pub const MOD_ALT: u32 = 2;
pub const MOD_CTRL: u32 = 4;
pub const MOD_META: u32 = 8;
pub const MOD_SPACE: u32 = 16;
pub const MOD_SECONDARY: u32 = 32;
pub const MOD_APPLE_HOST: u32 = 64;

pub const GESTURE_PINCH_PAN_ROTATE: u32 = 0;
pub const GESTURE_TWO_FINGER_TAP_UNDO: u32 = 1;
pub const GESTURE_TWO_FINGER_FLICK_RESET: u32 = 2;
pub const GESTURE_PENCIL_DOUBLE_TAP: u32 = 3;
pub const GESTURE_THREE_FINGER_TAP_REDO: u32 = 4;
pub const GESTURE_PENCIL_SQUEEZE: u32 = 5;

pub const PENCIL_INTERACTION_DOUBLE_TAP: u32 = 0;
pub const PENCIL_INTERACTION_SQUEEZE: u32 = 1;

pub const PENCIL_PHASE_BEGAN: u32 = 0;
pub const PENCIL_PHASE_CHANGED: u32 = 1;
pub const PENCIL_PHASE_ENDED: u32 = 2;
pub const PENCIL_PHASE_CANCELLED: u32 = 3;

pub const PENCIL_ACTION_DEFAULT: u32 = 0;
pub const PENCIL_ACTION_SWITCH_ERASER: u32 = 1;
pub const PENCIL_ACTION_SWITCH_PREVIOUS: u32 = 2;
pub const PENCIL_ACTION_TOGGLE_BRUSH_WHEEL: u32 = 3;
pub const PENCIL_ACTION_TOGGLE_COLOR_PANEL: u32 = 4;
pub const PENCIL_ACTION_UNDO: u32 = 5;
pub const PENCIL_ACTION_EYEDROPPER: u32 = 6;
pub const PENCIL_ACTION_IGNORE: u32 = 7;

/// Convert stylus altitude (`0°` = flat on screen, `90°` = vertical) and azimuth (`0°..360°`)
/// in degrees to normalized tilt `(tilt_x, tilt_y)` in `[-1.0, 1.0]`.
#[inline]
pub fn altitude_azimuth_to_tilt(altitude_deg: f64, azimuth_deg: f64) -> (f64, f64) {
    if !altitude_deg.is_finite() {
        return (0.0, 0.0);
    }
    let alt_rad = altitude_deg.clamp(0.0, 90.0).to_radians();
    let az_rad = if azimuth_deg.is_finite() {
        azimuth_deg.to_radians()
    } else {
        0.0
    };
    let cos_alt = alt_rad.cos();
    (
        (cos_alt * az_rad.cos()).clamp(-1.0, 1.0),
        (cos_alt * az_rad.sin()).clamp(-1.0, 1.0),
    )
}

/// Convert normalized stylus tilt `(tilt_x, tilt_y)` in `[-1.0, 1.0]` back into
/// `(altitude_deg, azimuth_deg)` (`altitude_deg` in `[0.0, 90.0]`, `azimuth_deg` in `[0.0, 360.0)`).
#[inline]
pub fn tilt_to_altitude_azimuth(tilt_x: f64, tilt_y: f64) -> (f64, f64) {
    let tx = if tilt_x.is_finite() {
        tilt_x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let ty = if tilt_y.is_finite() {
        tilt_y.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let mag = tx.hypot(ty).clamp(0.0, 1.0);
    let altitude_deg = mag.acos().to_degrees().clamp(0.0, 90.0);
    let azimuth_deg = if mag <= 1e-6 {
        0.0
    } else {
        let wrapped = ty.atan2(tx).to_degrees().rem_euclid(360.0);
        if wrapped >= 360.0 { 0.0 } else { wrapped }
    };
    (altitude_deg, azimuth_deg)
}

#[inline]
fn pointer_kind_name(kind: u32) -> &'static str {
    match kind {
        POINTER_DOWN => "down",
        POINTER_MOVE => "move",
        POINTER_UP => "up",
        POINTER_CANCEL => "cancel",
        POINTER_HOVER => "hover",
        _ => "unknown",
    }
}

#[inline]
fn device_type_name(device_type: u32) -> &'static str {
    match device_type {
        DEVICE_MOUSE => "mouse",
        DEVICE_STYLUS => "stylus",
        DEVICE_TOUCH => "touch",
        DEVICE_STYLUS_ERASER => "stylus_eraser",
        _ => "unknown",
    }
}

/// Internal clipboard buffer holding copied/cut ARGB pixels.
#[derive(Clone)]
pub struct ClipboardPixels {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

// =============================================================================
// Process-Wide Debounced Preference Disk Saver (500ms)
// =============================================================================

#[cfg(not(target_family = "wasm"))]
struct PendingPrefWrite {
    prefs: AppPreferences,
    tuning: AppearanceTuning,
    deadline: MonotonicInstant,
}

#[cfg(not(target_family = "wasm"))]
struct PrefDebouncer {
    pending: Mutex<HashMap<PathBuf, PendingPrefWrite>>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
static PREF_DEBOUNCER: OnceLock<Arc<PrefDebouncer>> = OnceLock::new();

#[cfg(not(target_family = "wasm"))]
fn pref_debouncer() -> &'static Arc<PrefDebouncer> {
    PREF_DEBOUNCER.get_or_init(|| {
        let debouncer = Arc::new(PrefDebouncer {
            pending: Mutex::new(HashMap::new()),
            cv: Condvar::new(),
        });
        let worker = Arc::clone(&debouncer);
        let _ = std::thread::Builder::new()
            .name("misarin-pref-saver".into())
            .spawn(move || {
                loop {
                    let ready: Vec<(PathBuf, AppPreferences, AppearanceTuning)> = {
                        let mut guard = worker
                            .pending
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.is_empty() {
                                guard = worker
                                    .cv
                                    .wait(guard)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                continue;
                            }
                            let now = MonotonicInstant::now();
                            let next_deadline = guard
                                .values()
                                .map(|item| item.deadline)
                                .min()
                                .unwrap_or(now);
                            if next_deadline > now {
                                let wait_dur = next_deadline.saturating_duration_since(now);
                                let (g, _) = worker
                                    .cv
                                    .wait_timeout(guard, wait_dur)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                                continue;
                            }
                            let due_keys: Vec<PathBuf> = guard
                                .iter()
                                .filter(|(_, item)| item.deadline <= now)
                                .map(|(k, _)| k.clone())
                                .collect();
                            let mut out = Vec::with_capacity(due_keys.len());
                            for k in due_keys {
                                if let Some(entry) = guard.remove(&k) {
                                    out.push((k, entry.prefs, entry.tuning));
                                }
                            }
                            break out;
                        }
                    };
                    for (path, prefs, tuning) in ready {
                        let _ = prefs.save_to_path(&path);
                        tuning.save_companion_best_effort(&path);
                    }
                }
            });
        debouncer
    })
}

#[cfg(not(target_family = "wasm"))]
pub fn enqueue_preferences_save(path: PathBuf, prefs: AppPreferences, tuning: AppearanceTuning) {
    let d = pref_debouncer();
    {
        let mut guard = d
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.insert(
            path,
            PendingPrefWrite {
                prefs,
                tuning,
                deadline: MonotonicInstant::now() + Duration::from_millis(500),
            },
        );
    }
    d.cv.notify_one();
}

#[cfg(not(target_family = "wasm"))]
pub fn flush_preferences_for_path(path: &Path) {
    let Some(d) = PREF_DEBOUNCER.get() else {
        return;
    };
    let entry = {
        let mut guard = d
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.remove(path)
    };
    if let Some(item) = entry {
        let _ = item.prefs.save_to_path(path);
        item.tuning.save_companion_best_effort(path);
    }
}

/// One-time migration for browser `localStorage` preferences that persisted the
/// temporary `1.85` default curve from an earlier build before the linear default.
pub fn migrate_legacy_wasm_stylus_curve(curve: f64) -> f64 {
    if (curve - 1.85).abs() <= 0.06 {
        1.0
    } else {
        curve
    }
}

#[cfg(target_family = "wasm")]
const WASM_STYLUS_CURVE_MIGRATION_KEY: &str = "prefs_migrated_linear_curve_v1";

#[cfg(target_family = "wasm")]
const WASM_PREFERENCES_STORAGE_KEY: &str = "app_preferences.rinconfig";

#[cfg(target_family = "wasm")]
const WASM_APPEARANCE_TUNING_STORAGE_KEY: &str = "appearance_tuning.json";

#[cfg(target_family = "wasm")]
pub fn enqueue_preferences_save(
    _path: PathBuf,
    prefs: AppPreferences,
    mut tuning: AppearanceTuning,
) {
    let store = bern::storage::Store::host();
    let _ = store.write(WASM_PREFERENCES_STORAGE_KEY, &prefs.encode());
    tuning.sanitize();
    if let Ok(json) = serde_json::to_vec(&tuning) {
        let _ = store.write(WASM_APPEARANCE_TUNING_STORAGE_KEY, &json);
    }
}

#[cfg(target_family = "wasm")]
pub fn flush_preferences_for_path(_path: &Path) {}

// =============================================================================
// Per-Engine Background Debounced Thumbnail & Latest-Wins 3D Preview Workers
// =============================================================================

#[cfg(not(target_family = "wasm"))]
struct ThumbScheduleState {
    deadline: Option<MonotonicInstant>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct ThumbDebouncer {
    state: Mutex<ThumbScheduleState>,
    cv: Condvar,
    stroke_active: Arc<AtomicBool>,
}

#[cfg(not(target_family = "wasm"))]
impl ThumbDebouncer {
    fn new() -> Arc<Self> {
        let debouncer = Arc::new(Self {
            state: Mutex::new(ThumbScheduleState {
                deadline: None,
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
            stroke_active: Arc::new(AtomicBool::new(false)),
        });
        let worker = Arc::clone(&debouncer);
        let _ = std::thread::Builder::new()
            .name("misarin-thumb-worker".into())
            .spawn(move || {
                let mut last_deferred_rev: u64 = 0;
                let mut defer_retries: u32 = 0;
                loop {
                    let core_arc = {
                        let mut guard = worker
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            let Some(deadline) = guard.deadline else {
                                guard = worker
                                    .cv
                                    .wait(guard)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                continue;
                            };
                            let now = MonotonicInstant::now();
                            if deadline > now {
                                let wait = deadline.saturating_duration_since(now);
                                let (g, _) = worker
                                    .cv
                                    .wait_timeout(guard, wait)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                                continue;
                            }
                            // Never touch CoreState, clone layer.pixels, render thumbnails, or
                            // wake WinUI 3 while the user is actively stroking/dragging!
                            if worker.stroke_active.load(Ordering::Acquire) {
                                guard.deadline =
                                    Some(MonotonicInstant::now() + Duration::from_millis(250));
                                continue;
                            }
                            guard.deadline = None;
                            break guard.core.upgrade();
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    // Hold CoreState lock strictly < 0.1ms:
                    // - Abort & defer 250ms immediately if an active stroke/drag is in progress
                    //   so `layer.pixels` Arc::strong_count NEVER gets bumped to 2 mid-stroke!
                    // - Navigator thumbnail: NEVER call `ensure_composite_cache_rgba()` or clone
                    //   the 8–32MB full buffer under lock!
                    let snapshot = {
                        let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        let doc = guard.active_doc();
                        if worker.stroke_active.load(Ordering::Acquire)
                            || doc.active_stroke.is_some()
                            || doc.layer_adjust_preview.is_some()
                            || doc
                                .filter_backup
                                .as_ref()
                                .is_some_and(|b| b.session.is_preview_pending)
                        {
                            None
                        } else {
                            let doc_id = doc.id.clone();
                            let w = doc.width;
                            let h = doc.height;
                            let pix_rev = doc.pixel_revision;
                            let dirty_layers: Vec<(String, u64, Arc<Vec<u32>>)> = doc
                                .layers
                                .iter()
                                .filter(|l| l.thumb_dirty)
                                .map(|l| (l.id.clone(), l.pixel_gen, l.pixels.clone()))
                                .collect();
                            let required =
                                (w as usize).saturating_mul(h as usize).saturating_mul(4);
                            let nav_sample = if !doc.composite_dirty
                                && doc.dirty_rect.is_none()
                                && !doc.composite_cache_rgba.is_empty()
                                && doc.composite_cache_rgba.len() >= required
                            {
                                Some(sample_rgba_raw_nearest(
                                    &doc.composite_cache_rgba,
                                    w,
                                    h,
                                    NAV_THUMB_MAX_SIDE,
                                ))
                            } else {
                                None
                            };
                            let nav_dirty = nav_sample.is_none();
                            Some((doc_id, w, h, pix_rev, dirty_layers, nav_sample, nav_dirty))
                        }
                    };
                    let Some((doc_id, w, h, pix_rev, dirty_layers, nav_sample, nav_dirty)) =
                        snapshot
                    else {
                        let mut guard = worker
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        if guard.deadline.is_none() {
                            guard.deadline =
                                Some(MonotonicInstant::now() + Duration::from_millis(250));
                        }
                        continue;
                    };

                    // Render thumbnails & PNG encode completely outside the CoreState lock!
                    // Drop each `pixels_arc` immediately after rasterizing its thumbnail so
                    // `Arc::strong_count` returns to 1 as fast as possible.
                    let mut rendered_layers = Vec::with_capacity(dirty_layers.len());
                    for (layer_id, orig_pixel_gen, pixels_arc) in dirty_layers {
                        let (raw_w, raw_h, raw_rgba) =
                            sample_argb_raw_nearest(&pixels_arc, w, h, LAYER_THUMB_MAX_SIDE);
                        drop(pixels_arc);
                        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            LAYER_THUMB_MAX_SIDE,
                            LAYER_THUMB_CHECKER_CELL,
                        );
                        let url = mem_images::put_pixel_thumbnail(
                            &format!("layer/{doc_id}/{layer_id}"),
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            &fb_rgba,
                            fb_w,
                            fb_h,
                        );
                        rendered_layers.push((layer_id, orig_pixel_gen, url));
                    }
                    let nav_url = nav_sample.map(|(raw_w, raw_h, raw_rgba)| {
                        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            NAV_THUMB_MAX_SIDE,
                            NAV_THUMB_CHECKER_CELL,
                        );
                        mem_images::put_pixel_thumbnail(
                            &format!("navigator/{doc_id}"),
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            &fb_rgba,
                            fb_w,
                            fb_h,
                        )
                    });

                    let mut should_wake = false;
                    let mut deferred_for_stroke = false;
                    if !rendered_layers.is_empty() || nav_url.is_some() {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        let stroke_busy = worker.stroke_active.load(Ordering::Acquire)
                            || guard.active_doc().active_stroke.is_some();
                        if let Some(doc) = guard.documents.iter_mut().find(|d| d.id == doc_id) {
                            for (layer_id, orig_pixel_gen, url) in rendered_layers {
                                if let Some(layer) =
                                    doc.layers.iter_mut().find(|l| l.id == layer_id)
                                {
                                    layer.thumbnail_url = url;
                                    if layer.pixel_gen == orig_pixel_gen {
                                        layer.thumb_dirty = false;
                                    }
                                }
                            }
                            if let Some(url) = nav_url {
                                doc.navigator_thumbnail_url = url;
                            }
                            if stroke_busy {
                                deferred_for_stroke = true;
                            } else {
                                should_wake = true;
                            }
                        }
                        if should_wake {
                            guard.bridge_mutated = true;
                        }
                        if !stroke_busy {
                            guard.schedule_live_bedrock_texture_sync_if_needed();
                        }
                    } else {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        let stroke_busy = worker.stroke_active.load(Ordering::Acquire)
                            || guard.active_doc().active_stroke.is_some();
                        if !stroke_busy {
                            guard.schedule_live_bedrock_texture_sync_if_needed();
                        }
                    }
                    if should_wake && !worker.stroke_active.load(Ordering::Acquire) {
                        crate::native_bridge::wake_ui();
                    } else if deferred_for_stroke {
                        let mut guard = worker
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        if guard.deadline.is_none() {
                            guard.deadline =
                                Some(MonotonicInstant::now() + Duration::from_millis(250));
                        }
                    }

                    if nav_dirty {
                        if pix_rev != last_deferred_rev {
                            last_deferred_rev = pix_rev;
                            defer_retries = 0;
                        }
                        if defer_retries < 4 {
                            defer_retries += 1;
                            let mut guard = worker
                                .state
                                .lock()
                                .unwrap_or_else(|poison| poison.into_inner());
                            if guard.deadline.is_none() {
                                guard.deadline =
                                    Some(MonotonicInstant::now() + Duration::from_millis(250));
                            }
                        }
                    } else {
                        defer_retries = 0;
                    }
                }
            });
        debouncer
    }

    pub(crate) fn set_stroke_active(&self, active: bool) {
        self.stroke_active.store(active, Ordering::Release);
    }

    pub(crate) fn is_stroke_active(&self) -> bool {
        self.stroke_active.load(Ordering::Acquire)
    }

    fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    fn schedule(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.deadline = Some(MonotonicInstant::now() + Duration::from_millis(180));
        }
        self.cv.notify_one();
    }

    fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct ThumbDebouncer {
    pending: AtomicBool,
    stroke_active: Arc<AtomicBool>,
}

#[cfg(target_family = "wasm")]
impl ThumbDebouncer {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            pending: AtomicBool::new(false),
            stroke_active: Arc::new(AtomicBool::new(false)),
        })
    }

    pub(crate) fn set_stroke_active(&self, active: bool) {
        self.stroke_active.store(active, Ordering::Release);
    }

    pub(crate) fn is_stroke_active(&self) -> bool {
        self.stroke_active.load(Ordering::Acquire)
    }

    fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    fn schedule(&self) {
        self.pending.store(true, Ordering::Release);
    }

    pub(crate) fn take_pending(&self) -> bool {
        self.pending.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn mark_pending(&self) {
        self.pending.store(true, Ordering::Release);
    }

    fn shutdown(&self) {}
}

/// Live per-card Minecraft Bedrock 3D scene handle stored inside `CoreState`.
#[derive(Clone)]
pub struct BedrockCardScene {
    pub card_id: String,
    pub viewport_id: String,
    pub model_kind: BedrockModelKind,
    pub model_name: String,
    pub custom_mesh: Option<Arc<misa_rin_creative::BedrockModelMesh>>,
    pub animation_name: String,
    pub anim_time_sec: f64,
    pub playing: bool,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub zoom: f64,
    pub view_mode: BedrockViewMode,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub render_gen: u64,
    pub auto_sync_canvas: bool,
}

#[cfg(not(target_family = "wasm"))]
#[derive(Clone)]
enum BedrockRenderTarget {
    LegacyPreview,
    FloatingCard { card_id: String },
    ActionsModal,
}

#[cfg(not(target_family = "wasm"))]
struct BedrockRenderJob {
    target: BedrockRenderTarget,
    viewport_id: String,
    width: u32,
    height: u32,
    host: BedrockHost,
    model_kind: BedrockModelKind,
    custom_mesh: Option<Arc<misa_rin_creative::BedrockModelMesh>>,
    active_animation: String,
    anim_time_sec: f64,
    yaw_deg: f64,
    pitch_deg: f64,
    zoom: f64,
    view_mode: BedrockViewMode,
    doc_id: String,
    doc_rev: u64,
    skin_w: u32,
    skin_h: u32,
    skin_rgba: Arc<Vec<u8>>,
    generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct BedrockWorkerState {
    latest_by_viewport: HashMap<String, BedrockRenderJob>,
    order: VecDeque<String>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct BedrockAsyncWorker {
    state: Mutex<BedrockWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl BedrockAsyncWorker {
    fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(BedrockWorkerState {
                latest_by_viewport: HashMap::new(),
                order: VecDeque::new(),
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-bedrock-3d".into())
            .spawn(move || {
                const ANIM_FRAME_INTERVAL: Duration = Duration::from_micros(16_667);
                let mut last_anim_tick = std::time::Instant::now();
                let mut anim_was_active = false;
                loop {
                    let (job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(vp_key) = guard.order.pop_front() {
                                if let Some(job) = guard.latest_by_viewport.remove(&vp_key) {
                                    break (job, guard.core.upgrade());
                                }
                                continue;
                            }
                            let core_opt = guard.core.upgrade();
                            // Release bg.state lock before locking CoreState to keep lock order
                            // strictly CoreState -> BedrockWorkerState.
                            drop(guard);

                            let mut anim_jobs: Vec<BedrockRenderJob> = Vec::new();
                            let mut has_active_anim = false;
                            if let Some(ref core_arc) = core_opt {
                                let mut cguard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let actions_dynamic = cguard.active_dialog
                                    == DialogKind::BedrockActions
                                    && !cguard
                                        .bedrock_actions_state
                                        .selected_animation
                                        .trim()
                                        .is_empty()
                                    && cguard.bedrock_state.animations.iter().any(|a| {
                                        a.name == cguard.bedrock_actions_state.selected_animation
                                            && a.is_dynamic
                                    });
                                let any_card_playing = cguard
                                    .bedrock_scenes
                                    .values()
                                    .any(|s| s.playing && !s.animation_name.trim().is_empty());
                                has_active_anim = any_card_playing || actions_dynamic;
                                if has_active_anim {
                                    let now = std::time::Instant::now();
                                    let elapsed = if anim_was_active {
                                        now.saturating_duration_since(last_anim_tick)
                                    } else {
                                        last_anim_tick = now;
                                        anim_was_active = true;
                                        Duration::ZERO
                                    };
                                    if elapsed >= ANIM_FRAME_INTERVAL {
                                        let dt = elapsed.as_secs_f64().clamp(0.0, 0.1);
                                        last_anim_tick = now;
                                        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) =
                                            cguard.cached_bedrock_skin_texture();
                                        let host = cguard.bedrock_host.clone();
                                        let playing_ids: Vec<String> = cguard
                                            .bedrock_scenes
                                            .iter()
                                            .filter(|(_, s)| {
                                                s.playing && !s.animation_name.trim().is_empty()
                                            })
                                            .map(|(id, _)| id.clone())
                                            .collect();
                                        for card_id in playing_ids {
                                            if let Some(scene) =
                                                cguard.bedrock_scenes.get_mut(&card_id)
                                            {
                                                scene.anim_time_sec =
                                                    (scene.anim_time_sec + dt).max(0.0);
                                                scene.render_gen = scene.render_gen.wrapping_add(1);
                                                anim_jobs.push(BedrockRenderJob {
                                                    target: BedrockRenderTarget::FloatingCard {
                                                        card_id,
                                                    },
                                                    viewport_id: scene.viewport_id.clone(),
                                                    width: scene.viewport_width.clamp(64, 1600),
                                                    height: scene.viewport_height.clamp(64, 1600),
                                                    host: host.clone(),
                                                    model_kind: scene.model_kind.clone(),
                                                    custom_mesh: scene.custom_mesh.clone(),
                                                    active_animation: scene.animation_name.clone(),
                                                    anim_time_sec: scene.anim_time_sec,
                                                    yaw_deg: scene.yaw_deg,
                                                    pitch_deg: scene.pitch_deg,
                                                    zoom: scene.zoom,
                                                    view_mode: scene.view_mode.clone(),
                                                    doc_id: doc_id.clone(),
                                                    doc_rev,
                                                    skin_w,
                                                    skin_h,
                                                    skin_rgba: Arc::clone(&skin_rgba),
                                                    generation: scene.render_gen,
                                                });
                                            }
                                        }
                                        if actions_dynamic {
                                            cguard.bedrock_actions_anim_time_sec =
                                                (cguard.bedrock_actions_anim_time_sec + dt)
                                                    .max(0.0);
                                            cguard.bedrock_actions_gen =
                                                cguard.bedrock_actions_gen.wrapping_add(1);
                                            let card_id =
                                                cguard.bedrock_actions_state.card_id.clone();
                                            let (model_kind, custom_mesh) = cguard
                                                .bedrock_scenes
                                                .get(&card_id)
                                                .map(|s| {
                                                    (s.model_kind.clone(), s.custom_mesh.clone())
                                                })
                                                .unwrap_or_else(|| {
                                                    (cguard.bedrock_state.model_kind.clone(), None)
                                                });
                                            anim_jobs.push(BedrockRenderJob {
                                                target: BedrockRenderTarget::ActionsModal,
                                                viewport_id: "bedrock:actions".to_string(),
                                                width: cguard
                                                    .bedrock_actions_viewport_w
                                                    .clamp(128, 1280),
                                                height: cguard
                                                    .bedrock_actions_viewport_h
                                                    .clamp(128, 1280),
                                                host,
                                                model_kind,
                                                custom_mesh,
                                                active_animation: cguard
                                                    .bedrock_actions_state
                                                    .selected_animation
                                                    .clone(),
                                                anim_time_sec: cguard.bedrock_actions_anim_time_sec,
                                                yaw_deg: cguard.bedrock_actions_yaw_deg,
                                                pitch_deg: cguard.bedrock_actions_pitch_deg,
                                                zoom: cguard.bedrock_actions_zoom,
                                                view_mode: BedrockViewMode::Single,
                                                doc_id,
                                                doc_rev,
                                                skin_w,
                                                skin_h,
                                                skin_rgba,
                                                generation: cguard.bedrock_actions_gen,
                                            });
                                        }
                                    }
                                } else {
                                    anim_was_active = false;
                                }
                            } else {
                                anim_was_active = false;
                            }

                            guard = bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                            if guard.shutdown {
                                return;
                            }
                            if !anim_jobs.is_empty() {
                                for job in anim_jobs {
                                    let key = job.viewport_id.clone();
                                    if !guard.latest_by_viewport.contains_key(&key) {
                                        guard.latest_by_viewport.insert(key.clone(), job);
                                        guard.order.push_back(key);
                                    }
                                }
                                continue;
                            }
                            if !guard.order.is_empty() {
                                continue;
                            }
                            if has_active_anim {
                                let wait_dur = ANIM_FRAME_INTERVAL
                                    .saturating_sub(last_anim_tick.elapsed())
                                    .max(Duration::from_millis(1));
                                let (g, _) = bg
                                    .cv
                                    .wait_timeout(guard, wait_dur)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                            } else {
                                guard = bg
                                    .cv
                                    .wait(guard)
                                    .unwrap_or_else(|poison| poison.into_inner());
                            }
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    let Ok((rw, rh, rgba)) = job.host.render_preview_rgba_with_mesh(
                        job.model_kind,
                        job.custom_mesh.as_deref(),
                        &job.active_animation,
                        job.anim_time_sec,
                        job.yaw_deg,
                        job.pitch_deg,
                        job.zoom,
                        job.view_mode,
                        &job.skin_rgba,
                        job.skin_w,
                        job.skin_h,
                        job.width,
                        job.height,
                    ) else {
                        continue;
                    };
                    // Publish immediately to the zero-copy native 3D viewport store with zero PNG delay.
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        &job.viewport_id,
                        rw,
                        rh,
                        rgba,
                    );
                    let mut should_wake = false;
                    match &job.target {
                        BedrockRenderTarget::LegacyPreview => {
                            let is_current = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                guard.bedrock_preview_gen == job.generation
                            };
                            if is_current {
                                let png =
                                    crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                        .and_then(|frame| {
                                            encode_png_rgba(&frame.rgba, frame.width, frame.height)
                                                .ok()
                                        });
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.bedrock_preview_gen == job.generation {
                                    if let Some(png) = png {
                                        guard.bedrock_state.preview_url =
                                            mem_images::put_png("bedrock/preview", png);
                                    }
                                    guard.bedrock_preview_doc_id = job.doc_id;
                                    guard.bedrock_preview_doc_revision = job.doc_rev;
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                        }
                        BedrockRenderTarget::FloatingCard { card_id } => {
                            // Only encode fallback PNG and wake the Bern UI tree on the very first
                            // frame; all subsequent orbit/zoom/animation frames bypass PNG & wake_ui.
                            let need_init_ui = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let is_current = guard
                                    .bedrock_scenes
                                    .get(card_id)
                                    .is_some_and(|s| s.render_gen == job.generation);
                                is_current
                                    && guard
                                        .floating_cards
                                        .iter()
                                        .find(|c| &c.id == card_id)
                                        .is_some_and(|c| {
                                            c.viewport_revision == 0
                                                || mem_images::is_blank_placeholder(&c.viewport_url)
                                        })
                            };
                            if need_init_ui {
                                let png =
                                    crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                        .and_then(|frame| {
                                            encode_png_rgba(&frame.rgba, frame.width, frame.height)
                                                .ok()
                                        });
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let is_current = guard
                                    .bedrock_scenes
                                    .get(card_id)
                                    .is_some_and(|s| s.render_gen == job.generation);
                                if is_current {
                                    let url = png.map(|bytes| {
                                        mem_images::put_png(
                                            &format!("vp3d/{}", job.viewport_id),
                                            bytes,
                                        )
                                    });
                                    if let Some(card) =
                                        guard.floating_cards.iter_mut().find(|c| &c.id == card_id)
                                    {
                                        card.viewport_revision = vp_rev as i64;
                                        if let Some(u) = url {
                                            card.viewport_url = u;
                                        }
                                        guard.bridge_mutated = true;
                                        should_wake = true;
                                    }
                                }
                            }
                        }
                        BedrockRenderTarget::ActionsModal => {
                            let need_init_ui = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                guard.bedrock_actions_gen == job.generation
                                    && (guard.bedrock_actions_state.viewport_revision == 0
                                        || mem_images::is_blank_placeholder(
                                            &guard.bedrock_actions_state.preview_url,
                                        ))
                            };
                            if need_init_ui {
                                let png =
                                    crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                        .and_then(|frame| {
                                            encode_png_rgba(&frame.rgba, frame.width, frame.height)
                                                .ok()
                                        });
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.bedrock_actions_gen == job.generation {
                                    guard.bedrock_actions_state.viewport_revision = vp_rev as i64;
                                    if let Some(bytes) = png {
                                        guard.bedrock_actions_state.preview_url =
                                            mem_images::put_png("bedrock/actions_preview", bytes);
                                    }
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                        }
                    }
                    if should_wake {
                        crate::native_bridge::wake_ui();
                    }
                }
            });
        worker
    }

    fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    fn enqueue(&self, job: BedrockRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let key = job.viewport_id.clone();
            let already_queued = guard.latest_by_viewport.contains_key(&key);
            guard.latest_by_viewport.insert(key.clone(), job);
            if !already_queued {
                guard.order.push_back(key);
            }
        }
        self.cv.notify_one();
    }

    fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct BedrockAsyncWorker;

#[cfg(target_family = "wasm")]
impl BedrockAsyncWorker {
    fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    fn shutdown(&self) {}
}

#[cfg(not(target_family = "wasm"))]
struct Cube3dRenderJob {
    host: Cube3dHost,
    state: Cube3dTextState,
    width: u32,
    height: u32,
    generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct Cube3dWorkerState {
    latest: Option<Cube3dRenderJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct Cube3dAsyncWorker {
    state: Mutex<Cube3dWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl Cube3dAsyncWorker {
    fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(Cube3dWorkerState {
                latest: None,
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-cube3d".into())
            .spawn(move || {
                loop {
                    let (mut job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.latest.take() {
                                break (job, guard.core.upgrade());
                            }
                            guard = bg
                                .cv
                                .wait(guard)
                                .unwrap_or_else(|poison| poison.into_inner());
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    let Ok((rw, rh, rgba)) = job
                        .host
                        .render_preview_rgba(&job.state, job.width, job.height)
                    else {
                        continue;
                    };
                    // Publish immediately to the zero-copy native 3D viewport store before any fallback PNG work.
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        "cube3d:preview",
                        rw,
                        rh,
                        rgba,
                    );
                    let need_init_ui = {
                        let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        guard.cube3d_preview_gen == job.generation
                            && (guard.cube3d_state.viewport_revision == 0
                                || mem_images::is_blank_placeholder(
                                    &guard.cube3d_state.preview_url,
                                ))
                    };
                    if need_init_ui {
                        let png = crate::native_bridge::read_viewport3d_frame("cube3d:preview")
                            .and_then(|frame| {
                                encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                            });
                        let mut should_wake = false;
                        {
                            let mut guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            if guard.cube3d_preview_gen == job.generation {
                                guard.cube3d_state.viewport_revision = vp_rev as i64;
                                if let Some(png) = png {
                                    guard.cube3d_state.preview_url =
                                        mem_images::put_png("cube3d/preview", png);
                                }
                                guard.bridge_mutated = true;
                                should_wake = true;
                            }
                        }
                        if should_wake {
                            crate::native_bridge::wake_ui();
                        }
                    }
                }
            });
        worker
    }

    fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    fn enqueue(&self, job: Cube3dRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest = Some(job);
        }
        self.cv.notify_one();
    }

    fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct Cube3dAsyncWorker;

#[cfg(target_family = "wasm")]
impl Cube3dAsyncWorker {
    fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    fn shutdown(&self) {}
}

#[cfg(not(target_family = "wasm"))]
struct AnimePoseRenderJob {
    viewport_id: String,
    card_id: Option<String>,
    asset: Arc<misa_rin_creative::AnimePoseAsset>,
    params: misa_rin_creative::AnimePoseRenderParams,
    ref_overlay: Option<(Arc<Vec<u8>>, u32, u32, f32)>,
    gizmo_overlay: Option<misa_rin_creative::AnimePoseGizmoOverlay>,
    width: u32,
    height: u32,
    generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct AnimePoseWorkerState {
    latest_studio: Option<AnimePoseRenderJob>,
    latest_cards: HashMap<String, AnimePoseRenderJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct AnimePoseAsyncWorker {
    state: Mutex<AnimePoseWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl AnimePoseAsyncWorker {
    fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(AnimePoseWorkerState {
                latest_studio: None,
                latest_cards: HashMap::new(),
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-anime-pose".into())
            .spawn(move || {
                loop {
                    let (job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.latest_studio.take() {
                                break (job, guard.core.upgrade());
                            }
                            if let Some(first_key) = guard.latest_cards.keys().next().cloned() {
                                if let Some(job) = guard.latest_cards.remove(&first_key) {
                                    break (job, guard.core.upgrade());
                                }
                            }
                            guard = bg
                                .cv
                                .wait(guard)
                                .unwrap_or_else(|poison| poison.into_inner());
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    let rgba = if job.card_id.is_none() {
                        let ref_ov = job
                            .ref_overlay
                            .as_ref()
                            .map(|(buf, rw, rh, op)| (buf.as_slice(), *rw, *rh, *op));
                        misa_rin_creative::render_anime_pose_studio_rgba(
                            &job.asset,
                            &job.params,
                            job.width,
                            job.height,
                            ref_ov,
                            job.gizmo_overlay.as_ref(),
                        )
                    } else {
                        misa_rin_creative::render_anime_pose_rgba(
                            &job.asset,
                            &job.params,
                            job.width,
                            job.height,
                        )
                    };
                    // 立即写入零拷贝原生 3D 视口缓冲区，不阻塞命令线程、也无需在每次拖拽帧做 PNG 编码。
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        &job.viewport_id,
                        job.width,
                        job.height,
                        rgba,
                    );
                    if let Some(card_id) = job.card_id {
                        let need_init_ui = {
                            let guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.anime_pose_card_gens.get(&card_id).copied()
                                == Some(job.generation)
                                && guard
                                    .floating_cards
                                    .iter()
                                    .find(|c| c.id == card_id)
                                    .is_some_and(|c| {
                                        c.viewport_revision == 0
                                            || mem_images::is_blank_placeholder(&c.viewport_url)
                                    })
                        };
                        if need_init_ui {
                            let png = crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                .and_then(|frame| {
                                    encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                                });
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.anime_pose_card_gens.get(&card_id).copied()
                                    == Some(job.generation)
                                {
                                    if let Some(card) =
                                        guard.floating_cards.iter_mut().find(|c| c.id == card_id)
                                    {
                                        card.viewport_revision = vp_rev as i64;
                                        if let Some(png) = png {
                                            let slot = format!("vp3d/{}", job.viewport_id);
                                            card.viewport_url = mem_images::put_png(&slot, png);
                                        }
                                        guard.bridge_mutated = true;
                                        should_wake = true;
                                    }
                                }
                            }
                            if should_wake {
                                crate::native_bridge::wake_ui();
                            }
                        }
                    } else {
                        let need_init_ui = {
                            let guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.anime_pose_studio_gen == job.generation
                                && (guard.anime_pose_state.studio_viewport_revision == 0
                                    || mem_images::is_blank_placeholder(
                                        &guard.anime_pose_state.studio_viewport_url,
                                    ))
                        };
                        if need_init_ui {
                            let png = crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                .and_then(|frame| {
                                    encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                                });
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.anime_pose_studio_gen == job.generation {
                                    guard.anime_pose_state.studio_viewport_revision = vp_rev as i64;
                                    if let Some(png) = png {
                                        guard.anime_pose_state.studio_viewport_url =
                                            mem_images::put_png("vp3d/anime_pose_studio", png);
                                    }
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                            if should_wake {
                                crate::native_bridge::wake_ui();
                            }
                        }
                    }
                }
            });
        worker
    }

    fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    fn enqueue_studio(&self, job: AnimePoseRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest_studio = Some(job);
        }
        self.cv.notify_one();
    }

    fn enqueue_card(&self, card_id: String, job: AnimePoseRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest_cards.insert(card_id, job);
        }
        self.cv.notify_one();
    }

    fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct AnimePoseAsyncWorker;

#[cfg(target_family = "wasm")]
impl AnimePoseAsyncWorker {
    fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    fn shutdown(&self) {}
}

#[cfg(not(target_family = "wasm"))]
enum BedrockBakeJobKind {
    Preview { max_side: u32 },
    ExportPng { output_path: String },
    InsertToCanvas,
}

#[cfg(not(target_family = "wasm"))]
struct BedrockBakeRenderJob {
    kind: BedrockBakeJobKind,
    host: BedrockHost,
    model_kind: BedrockModelKind,
    custom_mesh: Option<Arc<misa_rin_creative::BedrockModelMesh>>,
    active_animation: String,
    anim_time_sec: f64,
    yaw_deg: f64,
    pitch_deg: f64,
    zoom: f64,
    view_mode: BedrockViewMode,
    bake: BedrockBakeState,
    skin_w: u32,
    skin_h: u32,
    skin_rgba: Arc<Vec<u8>>,
    generation: u64,
}

pub(crate) fn preview_target_samples_for_quality(quality: &BakeQuality) -> u32 {
    match quality {
        BakeQuality::Fast => 24,
        BakeQuality::Standard => 48,
        BakeQuality::Cinema => 64,
        BakeQuality::Ultra => 96,
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn gpu_preview_target_samples_for_quality(quality: &BakeQuality) -> u32 {
    match quality {
        BakeQuality::Fast => 32,
        BakeQuality::Standard => 64,
        BakeQuality::Cinema => 128,
        BakeQuality::Ultra => 192,
    }
}

#[cfg(not(target_family = "wasm"))]
fn ensure_worker_gpu_ctx(gpu_ctx: &mut Option<GpuPathTracerContext>, attempted: &mut bool) {
    if !*attempted {
        *attempted = true;
        if GpuPathTracerContext::is_available() {
            *gpu_ctx = GpuPathTracerContext::new();
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn render_bedrock_bake_job_rgba(
    job: &BedrockBakeRenderJob,
    gpu_ctx: &mut Option<GpuPathTracerContext>,
    gpu_ctx_init_attempted: &mut bool,
    preview_max_side: Option<u32>,
) -> Result<(u32, u32, Vec<u8>), String> {
    if job.bake.preset == BakePreset::Cycles {
        ensure_worker_gpu_ctx(gpu_ctx, gpu_ctx_init_attempted);
        if gpu_ctx.is_some() {
            let (target_w, target_h) = resolve_bake_dimensions(&job.bake, preview_max_side);
            let total_spp = if preview_max_side.is_some() {
                32
            } else {
                export_samples_for_quality(&job.bake.quality)
            };
            let mut session = job.host.create_progressive_bake_session(
                job.model_kind.clone(),
                job.custom_mesh.as_deref(),
                &job.active_animation,
                job.anim_time_sec,
                job.yaw_deg,
                job.pitch_deg,
                job.zoom,
                job.view_mode.clone(),
                &job.bake,
                &job.skin_rgba,
                job.skin_w,
                job.skin_h,
                target_w,
                target_h,
                true,
            )?;
            if session.sub_view_count() <= 1 {
                // 单视图按像素量遵循防 Windows TDR 分批上限（4K <= 8 spp，其余 <= 16 spp）
                let batch_cap = gpu_safe_batch_spp(target_w, target_h);
                let mut remaining = total_spp;
                while remaining > 0 {
                    let step = batch_cap.min(remaining);
                    session.render_samples_with_gpu(gpu_ctx, step, None);
                    remaining = remaining.saturating_sub(step);
                }
            } else {
                // 多视图内部对每一小格自动按防 TDR 分批，避免重复渲染各子格
                session.render_samples_with_gpu(gpu_ctx, total_spp, None);
            }
            return Ok(session.resolve_rgba());
        }
    }

    job.host.render_bake_rgba_with_mesh(
        job.model_kind.clone(),
        job.custom_mesh.as_deref(),
        &job.active_animation,
        job.anim_time_sec,
        job.yaw_deg,
        job.pitch_deg,
        job.zoom,
        job.view_mode.clone(),
        &job.bake,
        &job.skin_rgba,
        job.skin_w,
        job.skin_h,
        preview_max_side,
    )
}

pub(crate) fn export_samples_for_quality(quality: &BakeQuality) -> u32 {
    match quality {
        BakeQuality::Fast => 32,
        BakeQuality::Standard => 64,
        BakeQuality::Cinema => 128,
        BakeQuality::Ultra => 256,
    }
}

/// 将 5 套一键摄影氛围预设精确写入 `BedrockBakeState`。
pub fn apply_atmosphere_to_bake_state(bake: &mut BedrockBakeState, atmosphere: BakeAtmosphere) {
    bake.atmosphere = atmosphere.clone();
    bake.preset = BakePreset::Cycles;
    match atmosphere {
        BakeAtmosphere::DawnWater => {
            bake.time_hours = 6.6;
            bake.sun_azimuth_deg = 38.0;
            bake.show_sky = true;
            bake.show_clouds = true;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::WaterMirror;
            bake.cloud_coverage = 0.45;
            bake.atmosphere_density = 0.45;
            bake.surface_roughness = 0.40;
            bake.surface_clearcoat = 0.25;
            bake.surface_metallic = 0.0;
            bake.edge_bevel = 0.65;
            bake.bloom_strength = 0.35;
            bake.fov_deg = 38.0;
            bake.dof_aperture = 0.12;
            bake.brightness = 1.0;
            bake.contrast = 1.05;
        }
        BakeAtmosphere::SunsetClouds => {
            bake.time_hours = 17.55;
            bake.sun_azimuth_deg = -52.0;
            bake.show_sky = true;
            bake.show_clouds = true;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::WetReflective;
            bake.cloud_coverage = 0.68;
            bake.atmosphere_density = 0.58;
            bake.surface_roughness = 0.36;
            bake.surface_clearcoat = 0.30;
            bake.surface_metallic = 0.0;
            bake.edge_bevel = 0.70;
            bake.bloom_strength = 0.48;
            bake.fov_deg = 38.0;
            bake.dof_aperture = 0.14;
            bake.brightness = 1.02;
            bake.contrast = 1.08;
        }
        BakeAtmosphere::MoonlitNight => {
            bake.time_hours = 22.8;
            bake.sun_azimuth_deg = 135.0;
            bake.show_sky = true;
            bake.show_clouds = true;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::WaterMirror;
            bake.cloud_coverage = 0.28;
            bake.atmosphere_density = 0.35;
            bake.surface_roughness = 0.38;
            bake.surface_clearcoat = 0.28;
            bake.surface_metallic = 0.05;
            bake.edge_bevel = 0.70;
            bake.bloom_strength = 0.42;
            bake.fov_deg = 38.0;
            bake.dof_aperture = 0.12;
            bake.brightness = 1.08;
            bake.contrast = 1.05;
        }
        BakeAtmosphere::StudioFigure => {
            bake.time_hours = 12.0;
            bake.sun_azimuth_deg = 42.0;
            bake.show_sky = false;
            bake.show_clouds = false;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::StudioFloor;
            bake.cloud_coverage = 0.0;
            bake.atmosphere_density = 0.10;
            bake.surface_roughness = 0.30;
            bake.surface_clearcoat = 0.42;
            bake.surface_metallic = 0.04;
            bake.edge_bevel = 0.85;
            bake.bloom_strength = 0.22;
            bake.fov_deg = 34.0;
            bake.dof_aperture = 0.20;
            bake.brightness = 1.02;
            bake.contrast = 1.06;
        }
        BakeAtmosphere::TransparentCutout => {
            bake.time_hours = 10.5;
            bake.sun_azimuth_deg = 35.0;
            bake.show_sky = false;
            bake.show_clouds = false;
            bake.show_ground = true;
            bake.transparent_bg = true;
            bake.ground_material = BakeGroundMaterial::TransparentShadow;
            bake.cloud_coverage = 0.0;
            bake.atmosphere_density = 0.0;
            bake.surface_roughness = 0.42;
            bake.surface_clearcoat = 0.20;
            bake.surface_metallic = 0.0;
            bake.edge_bevel = 0.65;
            bake.bloom_strength = 0.12;
            bake.fov_deg = 36.0;
            bake.dof_aperture = 0.0;
            bake.brightness = 1.04;
            bake.contrast = 1.02;
        }
    }
}

#[cfg(not(target_family = "wasm"))]
struct BedrockBakeWorkerState {
    latest_preview: Option<BedrockBakeRenderJob>,
    actions_queue: VecDeque<BedrockBakeRenderJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
    preview_cancel: Option<Arc<AtomicBool>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct BedrockBakeAsyncWorker {
    state: Mutex<BedrockBakeWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl BedrockBakeAsyncWorker {
    fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(BedrockBakeWorkerState {
                latest_preview: None,
                actions_queue: VecDeque::new(),
                shutdown: false,
                core: Weak::new(),
                preview_cancel: None,
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-bedrock-bake".into())
            .spawn(move || {
                // 惰性初始化 Worker 独占原生 GPU 上下文（首次收到 Cycles 任务时才创建，不拖慢 App 启动）
                let mut gpu_ctx: Option<GpuPathTracerContext> = None;
                let mut gpu_ctx_init_attempted = false;
                loop {
                    let (job, core_arc, cancel_flag) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        guard.preview_cancel = None;
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.actions_queue.pop_front() {
                                break (job, guard.core.upgrade(), None);
                            }
                            if let Some(job) = guard.latest_preview.take() {
                                let cancel = Arc::new(AtomicBool::new(false));
                                guard.preview_cancel = Some(Arc::clone(&cancel));
                                break (job, guard.core.upgrade(), Some(cancel));
                            }
                            guard = bg
                                .cv
                                .wait(guard)
                                .unwrap_or_else(|poison| poison.into_inner());
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };

                    match job.kind {
                        BedrockBakeJobKind::Preview { max_side } => {
                            let cancel =
                                cancel_flag.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
                            if job.bake.preset == BakePreset::Cycles {
                                ensure_worker_gpu_ctx(&mut gpu_ctx, &mut gpu_ctx_init_attempted);
                                let use_gpu = gpu_ctx.is_some();
                                let preview_cap = if use_gpu { 1280 } else { 960 };
                                let (full_w, full_h) = resolve_bake_dimensions(
                                    &job.bake,
                                    Some(max_side.clamp(320, preview_cap)),
                                );
                                let target_spp = if use_gpu {
                                    gpu_preview_target_samples_for_quality(&job.bake.quality)
                                } else {
                                    preview_target_samples_for_quality(&job.bake.quality)
                                };

                                // 无 GPU 时保留半分辨率 1 spp 降噪快预草图；有原生 GPU 时直接全预览分辨率极速出图
                                if !use_gpu
                                    && full_w.max(full_h) >= 560
                                    && !cancel.load(Ordering::Relaxed)
                                {
                                    let fast_w = (full_w / 2).max(64);
                                    let fast_h = (full_h / 2).max(64);
                                    if let Ok(mut fast_session) =
                                        job.host.create_progressive_bake_session(
                                            job.model_kind.clone(),
                                            job.custom_mesh.as_deref(),
                                            &job.active_animation,
                                            job.anim_time_sec,
                                            job.yaw_deg,
                                            job.pitch_deg,
                                            job.zoom,
                                            job.view_mode.clone(),
                                            &job.bake,
                                            &job.skin_rgba,
                                            job.skin_w,
                                            job.skin_h,
                                            fast_w,
                                            fast_h,
                                            true,
                                        )
                                    {
                                        if fast_session.render_samples(1, Some(&cancel))
                                            && !cancel.load(Ordering::Relaxed)
                                        {
                                            let (fw, fh, frgba) = fast_session.resolve_rgba();
                                            if !cancel.load(Ordering::Relaxed) {
                                                let need_init_png = {
                                                    let guard =
                                                        core_arc.lock().unwrap_or_else(|poison| {
                                                            poison.into_inner()
                                                        });
                                                    guard.bedrock_bake_preview_gen == job.generation
                                                        && (guard
                                                            .bedrock_state
                                                            .bake
                                                            .viewport_revision
                                                            == 0
                                                            || mem_images::is_blank_placeholder(
                                                                &guard
                                                                    .bedrock_state
                                                                    .bake
                                                                    .last_baked_url,
                                                            ))
                                                };
                                                let init_png = if need_init_png {
                                                    encode_png_rgba(&frgba, fw, fh).ok()
                                                } else {
                                                    None
                                                };
                                                let vp_rev =
                                                    crate::native_bridge::publish_viewport3d_rgba(
                                                        "bedrock:bake",
                                                        fw,
                                                        fh,
                                                        frgba,
                                                    );
                                                let mut should_wake = false;
                                                {
                                                    let mut guard =
                                                        core_arc.lock().unwrap_or_else(|poison| {
                                                            poison.into_inner()
                                                        });
                                                    if guard.bedrock_bake_preview_gen
                                                        == job.generation
                                                    {
                                                        guard
                                                            .bedrock_state
                                                            .bake
                                                            .viewport_revision = vp_rev as i64;
                                                        guard.bedrock_state.bake.current_samples =
                                                            1;
                                                        guard.bedrock_state.bake.target_samples =
                                                            target_spp as i64;
                                                        guard.bedrock_state.bake.progressive_done =
                                                            false;
                                                        if let Some(png) = init_png {
                                                            guard
                                                                .bedrock_state
                                                                .bake
                                                                .last_baked_url =
                                                                mem_images::put_png(
                                                                    "bedrock/bake_preview",
                                                                    png,
                                                                );
                                                        }
                                                        guard.bridge_mutated = true;
                                                        should_wake = true;
                                                    }
                                                }
                                                if should_wake {
                                                    crate::native_bridge::wake_ui();
                                                }
                                            }
                                        }
                                    }
                                }

                                if cancel.load(Ordering::Relaxed) {
                                    continue;
                                }

                                // 渐进收敛阶段：全预览分辨率按递增批次采样并实时刷新视口与顶部进度徽章
                                let mut session = match job.host.create_progressive_bake_session(
                                    job.model_kind.clone(),
                                    job.custom_mesh.as_deref(),
                                    &job.active_animation,
                                    job.anim_time_sec,
                                    job.yaw_deg,
                                    job.pitch_deg,
                                    job.zoom,
                                    job.view_mode.clone(),
                                    &job.bake,
                                    &job.skin_rgba,
                                    job.skin_w,
                                    job.skin_h,
                                    full_w,
                                    full_h,
                                    true,
                                ) {
                                    Ok(s) => s,
                                    Err(err) => {
                                        let mut guard = core_arc
                                            .lock()
                                            .unwrap_or_else(|poison| poison.into_inner());
                                        guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                        guard.bridge_mutated = true;
                                        crate::native_bridge::wake_ui();
                                        continue;
                                    }
                                };

                                let gpu_batches = [2u32, 6, 16, 24, 32, 48];
                                let cpu_batches = [2u32, 6, 16, 24, 32, 32];
                                let batches = if use_gpu { &gpu_batches } else { &cpu_batches };
                                let tail_cap = if use_gpu { 48u32 } else { 32u32 };
                                let mut remaining = target_spp;
                                let mut batch_idx = 0usize;
                                while remaining > 0 {
                                    if cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let batch_cap =
                                        batches.get(batch_idx).copied().unwrap_or(tail_cap);
                                    batch_idx += 1;
                                    let step = batch_cap.min(remaining);
                                    let step_ok = if use_gpu {
                                        session.render_samples_with_gpu(
                                            &mut gpu_ctx,
                                            step,
                                            Some(&cancel),
                                        )
                                    } else {
                                        session.render_samples(step, Some(&cancel))
                                    };
                                    if !step_ok || cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    remaining = remaining.saturating_sub(step);
                                    let acc = session.accumulated_samples();
                                    let done = remaining == 0 || acc >= target_spp;
                                    let (bw, bh, rgba) = session.resolve_rgba();
                                    if cancel.load(Ordering::Relaxed) {
                                        break;
                                    }

                                    let need_png = {
                                        let guard = core_arc
                                            .lock()
                                            .unwrap_or_else(|poison| poison.into_inner());
                                        guard.bedrock_bake_preview_gen == job.generation
                                            && (done
                                                || guard.bedrock_state.bake.viewport_revision == 0
                                                || mem_images::is_blank_placeholder(
                                                    &guard.bedrock_state.bake.last_baked_url,
                                                ))
                                    };
                                    let png = if need_png {
                                        encode_png_rgba(&rgba, bw, bh).ok()
                                    } else {
                                        None
                                    };
                                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                        "bedrock:bake",
                                        bw,
                                        bh,
                                        rgba,
                                    );
                                    let mut should_wake = false;
                                    {
                                        let mut guard = core_arc
                                            .lock()
                                            .unwrap_or_else(|poison| poison.into_inner());
                                        if guard.bedrock_bake_preview_gen == job.generation {
                                            guard.bedrock_state.bake.viewport_revision =
                                                vp_rev as i64;
                                            guard.bedrock_state.bake.current_samples = acc as i64;
                                            guard.bedrock_state.bake.target_samples =
                                                target_spp as i64;
                                            guard.bedrock_state.bake.progressive_done = done;
                                            if let Some(png) = png {
                                                guard.bedrock_state.bake.last_baked_url =
                                                    mem_images::put_png(
                                                        "bedrock/bake_preview",
                                                        png,
                                                    );
                                            }
                                            guard.bridge_mutated = true;
                                            should_wake = true;
                                        }
                                    }
                                    if should_wake {
                                        crate::native_bridge::wake_ui();
                                    }
                                }
                                continue;
                            }

                            // Normal / Cinematic：单帧极速光栅化输出
                            let rendered = job.host.render_bake_rgba_with_mesh(
                                job.model_kind,
                                job.custom_mesh.as_deref(),
                                &job.active_animation,
                                job.anim_time_sec,
                                job.yaw_deg,
                                job.pitch_deg,
                                job.zoom,
                                job.view_mode,
                                &job.bake,
                                &job.skin_rgba,
                                job.skin_w,
                                job.skin_h,
                                Some(max_side),
                            );
                            let Ok((bw, bh, rgba)) = rendered else {
                                if let Err(err) = rendered {
                                    let mut guard = core_arc
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner());
                                    guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                    guard.bridge_mutated = true;
                                }
                                crate::native_bridge::wake_ui();
                                continue;
                            };
                            if cancel.load(Ordering::Relaxed) {
                                continue;
                            }
                            let is_latest_gen = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                guard.bedrock_bake_preview_gen == job.generation
                            };
                            let png = if is_latest_gen {
                                encode_png_rgba(&rgba, bw, bh).ok()
                            } else {
                                None
                            };
                            let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                "bedrock:bake",
                                bw,
                                bh,
                                rgba,
                            );
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.bedrock_bake_preview_gen == job.generation {
                                    guard.bedrock_state.bake.viewport_revision = vp_rev as i64;
                                    guard.bedrock_state.bake.current_samples = 1;
                                    guard.bedrock_state.bake.target_samples = 1;
                                    guard.bedrock_state.bake.progressive_done = true;
                                    if let Some(png) = png {
                                        guard.bedrock_state.bake.last_baked_url =
                                            mem_images::put_png("bedrock/bake_preview", png);
                                    }
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                            if should_wake {
                                crate::native_bridge::wake_ui();
                            }
                        }
                        BedrockBakeJobKind::ExportPng { ref output_path } => {
                            let rendered = render_bedrock_bake_job_rgba(
                                &job,
                                &mut gpu_ctx,
                                &mut gpu_ctx_init_attempted,
                                None,
                            );
                            let Ok((bw, bh, rgba)) = rendered else {
                                if let Err(err) = rendered {
                                    let mut guard = core_arc
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner());
                                    guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                    guard.bridge_mutated = true;
                                }
                                crate::native_bridge::wake_ui();
                                continue;
                            };
                            let Ok(png) = encode_png_rgba(&rgba, bw, bh) else {
                                continue;
                            };
                            let export_spp = if job.bake.preset == BakePreset::Cycles {
                                export_samples_for_quality(&job.bake.quality) as i64
                            } else {
                                1
                            };
                            let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                "bedrock:bake",
                                bw,
                                bh,
                                rgba,
                            );
                            let target = file_io::normalize_download_ext(output_path, "png");
                            let write_res = file_io::write_bytes(&target, &png);
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                match write_res {
                                    Ok(display) => {
                                        guard.bedrock_state.bake.viewport_revision = vp_rev as i64;
                                        guard.bedrock_state.bake.current_samples = export_spp;
                                        guard.bedrock_state.bake.target_samples = export_spp;
                                        guard.bedrock_state.bake.progressive_done = true;
                                        guard.bedrock_state.bake.last_baked_url =
                                            mem_images::put_png("bedrock/bake_export", png);
                                        guard.bedrock_state.bake.last_export_path =
                                            Some(if file_io::is_url_target(&target) {
                                                display.clone()
                                            } else {
                                                target
                                            });
                                        guard.status_notice =
                                            format!("已导出 Bedrock 烘焙图: {display}");
                                    }
                                    Err(err) => {
                                        guard.status_notice =
                                            format!("导出 Bedrock 烘焙图失败: {}", err.message);
                                    }
                                }
                                guard.bridge_mutated = true;
                            }
                            crate::native_bridge::wake_ui();
                        }
                        BedrockBakeJobKind::InsertToCanvas => {
                            let rendered = render_bedrock_bake_job_rgba(
                                &job,
                                &mut gpu_ctx,
                                &mut gpu_ctx_init_attempted,
                                None,
                            );
                            let Ok((bw, bh, rgba)) = rendered else {
                                if let Err(err) = rendered {
                                    let mut guard = core_arc
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner());
                                    guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                    guard.bridge_mutated = true;
                                }
                                crate::native_bridge::wake_ui();
                                continue;
                            };
                            let export_spp = if job.bake.preset == BakePreset::Cycles {
                                export_samples_for_quality(&job.bake.quality) as i64
                            } else {
                                1
                            };
                            let png = encode_png_rgba(&rgba, bw, bh).ok();
                            let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                "bedrock:bake",
                                bw,
                                bh,
                                rgba.clone(),
                            );
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let limit = guard.prefs.history_limit as usize;
                                let bake_layer_name = crate::i18n::bedrock_bake_layer_name(
                                    guard.effective_locale_tag(),
                                );
                                let bake_notice = crate::i18n::notice_inserted_to_layer(
                                    guard.effective_locale_tag(),
                                    bake_layer_name,
                                );
                                {
                                    let doc = guard.active_doc_mut();
                                    doc.push_undo(limit);
                                    let layer = make_layer_from_rgba(
                                        bake_layer_name,
                                        &rgba,
                                        bw,
                                        bh,
                                        doc.width,
                                        doc.height,
                                    );
                                    let id = layer.id.clone();
                                    doc.layers.push(layer);
                                    doc.selected_layer_id = id;
                                    doc.mark_changed(true);
                                }
                                guard.bedrock_state.bake.viewport_revision = vp_rev as i64;
                                guard.bedrock_state.bake.current_samples = export_spp;
                                guard.bedrock_state.bake.target_samples = export_spp;
                                guard.bedrock_state.bake.progressive_done = true;
                                if let Some(png) = png {
                                    guard.bedrock_state.bake.last_baked_url =
                                        mem_images::put_png("bedrock/bake_preview", png);
                                }
                                guard.schedule_thumbnail_refresh();
                                guard.status_notice = bake_notice;
                                guard.bridge_mutated = true;
                            }
                            crate::native_bridge::bump_pixel_revision();
                            crate::native_bridge::bump_revision();
                            crate::native_bridge::wake_ui();
                        }
                    }
                }
            });
        worker
    }

    fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    fn enqueue_preview(&self, job: BedrockBakeRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(cancel) = &guard.preview_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            guard.latest_preview = Some(job);
        }
        self.cv.notify_one();
    }

    fn enqueue_action(&self, job: BedrockBakeRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(cancel) = &guard.preview_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            guard.actions_queue.push_back(job);
        }
        self.cv.notify_one();
    }

    fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(cancel) = &guard.preview_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct WasmProgressiveBakeSession {
    pub target_samples: u32,
    pub session: ProgressiveBakeSession,
}

#[cfg(target_family = "wasm")]
pub(crate) struct BedrockBakeAsyncWorker;

#[cfg(target_family = "wasm")]
impl BedrockBakeAsyncWorker {
    fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    fn shutdown(&self) {}
}

#[cfg(not(target_family = "wasm"))]
struct FilterJob {
    doc_id: String,
    layer_id: String,
    width: u32,
    height: u32,
    original_pixels: Arc<Vec<u32>>,
    selection_mask: Option<Arc<Vec<u8>>>,
    content_bbox: Option<(u32, u32, u32, u32)>,
    session: FilterSessionState,
    generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct FilterWorkerState {
    latest: Option<FilterJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct FilterAsyncWorker {
    state: Mutex<FilterWorkerState>,
    cv: Condvar,
    generation: Arc<AtomicU64>,
}

#[cfg(not(target_family = "wasm"))]
impl FilterAsyncWorker {
    const TWO_STAGE_SETTLE_MS: u64 = 80;

    fn new(generation: Arc<AtomicU64>) -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(FilterWorkerState {
                latest: None,
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
            generation,
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-filter-worker".into())
            .spawn(move || {
                loop {
                    let (job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.latest.take() {
                                break (job, guard.core.upgrade());
                            }
                            guard = bg
                                .cv
                                .wait(guard)
                                .unwrap_or_else(|poison| poison.into_inner());
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    if bg.generation.load(Ordering::Acquire) != job.generation {
                        continue;
                    }

                    // Stage 1 (heavy spatial/quantization filters on large canvases):
                    // fast downsampled preview written back immediately for Photoshop-grade responsiveness.
                    if let Some((pw, ph)) =
                        filter_fast_preview_dimensions(job.width, job.height, &job.session)
                    {
                        let (fast_pixels, fast_colors) = compute_filter_fast_preview(
                            &job.original_pixels,
                            job.width,
                            job.height,
                            pw,
                            ph,
                            &job.session,
                            job.selection_mask.as_deref().map(Vec::as_slice),
                        );
                        if bg.generation.load(Ordering::Acquire) != job.generation {
                            continue;
                        }
                        let mut applied = false;
                        {
                            let mut guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            if bg.generation.load(Ordering::Acquire) == job.generation {
                                if let Some(doc) =
                                    guard.documents.iter_mut().find(|d| d.id == job.doc_id)
                                {
                                    if doc.apply_async_filter_preview(
                                        &job.layer_id,
                                        fast_pixels,
                                        fast_colors,
                                        job.generation,
                                        false,
                                    ) {
                                        guard.bridge_mutated = true;
                                        applied = true;
                                    }
                                }
                            }
                        }
                        if applied {
                            crate::native_bridge::bump_revision();
                            crate::native_bridge::wake_ui();
                        }

                        // Brief settle delay before running the 100% full-resolution refinement pass.
                        // Any newer drag event or cancel/commit wakes this wait immediately.
                        let deadline = MonotonicInstant::now()
                            + Duration::from_millis(Self::TWO_STAGE_SETTLE_MS);
                        let superseded = {
                            let mut guard =
                                bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                            loop {
                                if guard.shutdown {
                                    return;
                                }
                                if guard.latest.is_some()
                                    || bg.generation.load(Ordering::Acquire) != job.generation
                                {
                                    break true;
                                }
                                let now = MonotonicInstant::now();
                                if now >= deadline {
                                    break false;
                                }
                                let (g, _) = bg
                                    .cv
                                    .wait_timeout(guard, deadline.saturating_duration_since(now))
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                            }
                        };
                        if superseded {
                            continue;
                        }
                    }

                    if bg.generation.load(Ordering::Acquire) != job.generation {
                        continue;
                    }

                    // Stage 2 (or single-stage for per-pixel / small canvas filters):
                    // 100% full-resolution exact computation.
                    let (full_pixels, full_colors) = compute_filter_full_preview(
                        &job.original_pixels,
                        job.width,
                        job.height,
                        &job.session,
                        job.content_bbox,
                        job.selection_mask.as_deref().map(Vec::as_slice),
                    );
                    if bg.generation.load(Ordering::Acquire) != job.generation {
                        continue;
                    }
                    let mut applied = false;
                    {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        if bg.generation.load(Ordering::Acquire) == job.generation {
                            if let Some(doc) =
                                guard.documents.iter_mut().find(|d| d.id == job.doc_id)
                            {
                                if doc.apply_async_filter_preview(
                                    &job.layer_id,
                                    full_pixels,
                                    full_colors,
                                    job.generation,
                                    true,
                                ) {
                                    guard.bridge_mutated = true;
                                    applied = true;
                                }
                            }
                        }
                    }
                    if applied {
                        crate::native_bridge::bump_revision();
                        crate::native_bridge::wake_ui();
                    }
                }
            });
        worker
    }

    fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    fn enqueue(&self, job: FilterJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest = Some(job);
        }
        self.cv.notify_one();
    }

    fn invalidate(&self) -> u64 {
        let next = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest = None;
        }
        self.cv.notify_one();
        next
    }

    fn shutdown(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
            guard.latest = None;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct FilterAsyncWorker {
    generation: Arc<AtomicU64>,
}

#[cfg(target_family = "wasm")]
impl FilterAsyncWorker {
    fn new(generation: Arc<AtomicU64>) -> Arc<Self> {
        Arc::new(Self { generation })
    }

    fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    fn invalidate(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn shutdown(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}

/// Downsample an RGBA8 canvas buffer to fit inside `max_side × max_side` for fast 3D skin sampling.
fn downsample_rgba_max_side(src: &[u8], w: u32, h: u32, max_side: u32) -> (u32, u32, Vec<u8>) {
    if w == 0 || h == 0 || (w <= max_side && h <= max_side) {
        return (w, h, src.to_vec());
    }
    let scale = (max_side as f64) / (w.max(h) as f64);
    let dw = ((w as f64 * scale).round() as u32).max(1);
    let dh = ((h as f64 * scale).round() as u32).max(1);
    let mut out = vec![0u8; (dw as usize) * (dh as usize) * 4];
    let sw = w as usize;
    let sh = h as usize;
    for y in 0..(dh as usize) {
        let sy = ((y * sh) / (dh as usize)).min(sh - 1);
        for x in 0..(dw as usize) {
            let sx = ((x * sw) / (dw as usize)).min(sw - 1);
            let s_off = (sy * sw + sx) * 4;
            let d_off = (y * (dw as usize) + x) * 4;
            out[d_off..d_off + 4].copy_from_slice(&src[s_off..s_off + 4]);
        }
    }
    (dw, dh, out)
}

mod brush_resize;
mod handref;
mod streamline;
pub(crate) use streamline::LiveStreamline;

/// Sample point buffered by the 3-point cubic Bezier tangent smoother.
#[derive(Clone, Copy, Debug)]
struct CubicSmoothSample {
    pos: Point2,
    radius: f32,
    timestamp_ms: f64,
    pressure: f64,
    speed: f64,
    tilt_x: f64,
    tilt_y: f64,
    barrel_rotation_deg: f64,
}

/// Per-stroke interactive smoothing & timestamp continuity state owned by `CoreState`.
#[derive(Clone, Debug, Default)]
pub(crate) struct ActiveStrokeSmootherState {
    /// Smoothed last valid positive delta-time (ms) to avoid 16ms jumps on `raw_dt <= 0.0`.
    last_valid_dt_ms: f64,
    /// Monotonically advancing effective timestamp (ms) for stable cubic tangents.
    effective_ts_ms: f64,
    /// Last raw mouse position accepted past the spatial stair-step gate (`zoom >= 1.0`).
    last_accepted_raw_pos: Option<Point2>,
    /// Deferred mouse position suppressed below the stair-step threshold (flushed on `POINTER_UP`).
    pending_mouse_pos: Option<Point2>,
    /// 3-point cubic tangent state (`older -> previous -> current`).
    smooth_older: Option<CubicSmoothSample>,
    smooth_previous: Option<CubicSmoothSample>,
    smooth_prev_tangent: Point2,
    /// C1 monotone PCHIP radius slope (dr / ds) at `smooth_older` for kink-free width curves.
    smooth_prev_r_slope: f32,
    smooth_have_tangent: bool,
    /// True for `Pen` / `Eraser` when `!params.snap_to_pixel`.
    cubic_enabled: bool,
    /// True when the stroke originated from plain `DEVICE_MOUSE` without simulated pressure.
    is_mouse: bool,
    /// Fixed-alpha low-pass filter for raw mouse samples when zoomed out (`< 1:1`)
    /// with stabilizer disabled. Keeps tablet strokes untouched and avoids
    /// double-filtering when the stabilizer is active.
    mouse_filter_enabled: bool,
    mouse_filter_pos: Option<Point2>,
}

impl ActiveStrokeSmootherState {
    fn begin(&mut self, pos: Point2, radius: f32, cubic_enabled: bool, is_mouse: bool) {
        self.last_valid_dt_ms = 0.0;
        // Sub-tick interpolation produces fractional milliseconds. Keep the
        // fitting clock relative to pen-down: adding these to a system uptime
        // or wall clock would round identical packet sequences differently.
        self.effective_ts_ms = 0.0;
        self.last_accepted_raw_pos = Some(pos);
        self.pending_mouse_pos = None;
        self.smooth_older = None;
        self.smooth_previous = Some(CubicSmoothSample {
            pos,
            radius,
            timestamp_ms: self.effective_ts_ms,
            pressure: 1.0,
            speed: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            barrel_rotation_deg: 0.0,
        });
        self.smooth_prev_tangent = Point2::ZERO;
        self.smooth_prev_r_slope = 0.0;
        self.smooth_have_tangent = false;
        self.cubic_enabled = cubic_enabled;
        self.is_mouse = is_mouse;
        self.mouse_filter_enabled = false;
        self.mouse_filter_pos = None;
    }

    fn reset(&mut self) {
        self.last_valid_dt_ms = 0.0;
        self.effective_ts_ms = 0.0;
        self.last_accepted_raw_pos = None;
        self.pending_mouse_pos = None;
        self.smooth_older = None;
        self.smooth_previous = None;
        self.smooth_prev_tangent = Point2::ZERO;
        self.smooth_prev_r_slope = 0.0;
        self.smooth_have_tangent = false;
        self.cubic_enabled = false;
        self.is_mouse = false;
        self.mouse_filter_enabled = false;
        self.mouse_filter_pos = None;
    }

    fn enable_mouse_filter(&mut self) {
        // Seed on the first move instead of pointer-down so the live tip
        // reaches the first reported contact exactly, without a start-up lag.
        self.mouse_filter_enabled = true;
        self.mouse_filter_pos = None;
    }

    fn disable_mouse_filter(&mut self) {
        self.mouse_filter_enabled = false;
        self.mouse_filter_pos = None;
    }

    fn filter_mouse_position(&mut self, pos: Point2) -> Point2 {
        if !self.mouse_filter_enabled {
            return pos;
        }
        // Filtering starts from the second sample of the stroke. The first
        // move establishes the actual motion anchor at the raw contact, so
        // quick initial moves never trail behind the pointer.
        let Some(prev) = self.mouse_filter_pos else {
            self.mouse_filter_pos = Some(pos);
            return pos;
        };
        if !pos.x.is_finite() || !pos.y.is_finite() || !prev.x.is_finite() || !prev.y.is_finite() {
            self.mouse_filter_pos = Some(pos);
            return pos;
        }
        // Per-sample low-pass, independent of timestamps, zoom and raw step
        // size. Scaling alpha by step size turns quantized ticks into visible
        // waves; making it time-based breaks pixel-identical replay at a
        // different packet cadence. A fixed sample alpha smooths the dense
        // mouse path without either wobble.
        const MOUSE_FILTER_ALPHA: f64 = 0.55;
        let alpha = MOUSE_FILTER_ALPHA;
        let smoothed = Point2::new(
            prev.x + (pos.x - prev.x) * alpha,
            prev.y + (pos.y - prev.y) * alpha,
        );
        self.mouse_filter_pos = Some(smoothed);
        smoothed
    }
}

/// Fritsch-Carlson monotone-preserving C1 interior radius slope (`dr / ds`) across three samples.
#[inline]
fn pchip_radius_slope(r0: f32, r1: f32, r2: f32, h0: f32, h1: f32) -> f32 {
    if h0 <= 1.0e-4 || h1 <= 1.0e-4 {
        return 0.0;
    }
    let d0 = (r1 - r0) / h0;
    let d1 = (r2 - r1) / h1;
    if d0 * d1 <= 0.0 {
        return 0.0;
    }
    let w1 = 2.0 * h1 + h0;
    let w2 = h1 + 2.0 * h0;
    let denom = (w1 / d0) + (w2 / d1);
    if !denom.is_finite() || denom.abs() <= 1.0e-9 {
        0.0
    } else {
        (w1 + w2) / denom
    }
}

/// Clamp Hermite endpoint slopes to satisfy the Fritsch-Carlson strict monotonicity guarantee
/// (zero overshoot, zero negative dip, C1 smooth shoulder transitions).
#[inline]
fn clamp_monotone_hermite_slopes(r0: f32, r1: f32, h: f32, mut m0: f32, mut m1: f32) -> (f32, f32) {
    if h <= 1.0e-4 {
        return (0.0, 0.0);
    }
    let d = (r1 - r0) / h;
    if d.abs() <= 1.0e-6 {
        return (0.0, 0.0);
    }
    if m0 * d <= 0.0 {
        m0 = 0.0;
    }
    if m1 * d <= 0.0 {
        m1 = 0.0;
    }
    let a = m0 / d;
    let b = m1 / d;
    let mag_sq = a * a + b * b;
    if mag_sq > 9.0 {
        let tau = 3.0 / mag_sq.sqrt();
        m0 = tau * a * d;
        m1 = tau * b * d;
    }
    (m0, m1)
}

#[inline]
fn eval_cubic_hermite_radius(r0: f32, r1: f32, m0: f32, m1: f32, h: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    let r = h00 * r0 + h10 * (m0 * h) + h01 * r1 + h11 * (m1 * h);
    let lo = r0.min(r1);
    let hi = r0.max(r1);
    r.clamp(lo, hi)
}

#[inline]
fn cubic_tangent_between(a: CubicSmoothSample, b: CubicSmoothSample) -> Point2 {
    let dt_ms = (b.timestamp_ms - a.timestamp_ms).max(1.0);
    Point2::new((b.pos.x - a.pos.x) / dt_ms, (b.pos.y - a.pos.y) / dt_ms)
}

#[inline]
fn cubic_tangent_is_zero(t: Point2) -> bool {
    if !t.x.is_finite() || !t.y.is_finite() {
        return true;
    }
    t.x.abs() <= 1.0e-6 && t.y.abs() <= 1.0e-6
}

#[inline]
fn cubic_bezier_point(p0: Point2, p1: Point2, p2: Point2, p3: Point2, t: f64) -> Point2 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    Point2::new(
        uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y,
    )
}

fn cubic_bezier_length_approx(p0: Point2, p1: Point2, p2: Point2, p3: Point2) -> f64 {
    const STEPS: usize = 8;
    let mut length = 0.0;
    let mut prev = p0;
    for i in 1..=STEPS {
        let t = i as f64 / STEPS as f64;
        let curr = cubic_bezier_point(p0, p1, p2, p3, t);
        length += prev.distance(curr);
        prev = curr;
    }
    length
}

fn line_intersection_unbounded(a1: Point2, a2: Point2, b1: Point2, b2: Point2) -> Option<Point2> {
    let r = Point2::new(a2.x - a1.x, a2.y - a1.y);
    let s = Point2::new(b2.x - b1.x, b2.y - b1.y);
    let denom = r.x * s.y - r.y * s.x;
    if denom.abs() <= 1.0e-6 {
        return None;
    }
    let u = Point2::new(b1.x - a1.x, b1.y - a1.y);
    let t = (u.x * s.y - u.y * s.x) / denom;
    Some(Point2::new(a1.x + t * r.x, a1.y + t * r.y))
}

fn line_intersection_bounded(a1: Point2, a2: Point2, b1: Point2, b2: Point2) -> Option<Point2> {
    let r = Point2::new(a2.x - a1.x, a2.y - a1.y);
    let s = Point2::new(b2.x - b1.x, b2.y - b1.y);
    let denom = r.x * s.y - r.y * s.x;
    if denom.abs() <= 1.0e-6 {
        return None;
    }
    let u = Point2::new(b1.x - a1.x, b1.y - a1.y);
    let t = (u.x * s.y - u.y * s.x) / denom;
    let v = (u.x * r.y - u.y * r.x) / denom;
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&v) {
        return None;
    }
    Some(Point2::new(a1.x + t * r.x, a1.y + t * r.y))
}

fn point_on_line(start: Point2, end: Point2, length: f64) -> Point2 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= 1.0e-6 {
        return start;
    }
    let t = length / dist;
    Point2::new(start.x + dx * t, start.y + dy * t)
}

/// Velocity/length-damped cubic Bezier control handles from endpoint tangents.
fn bezier_controls_from_tangents(
    p0: Point2,
    p3: Point2,
    t1: Point2,
    t2: Point2,
) -> (Point2, Point2) {
    let seg_len = p0.distance(p3);
    let max_reach = (seg_len * 2.0).max(1.0);
    let control_dir1 = Point2::new(p0.x + t1.x, p0.y + t1.y);
    let control_dir2 = Point2::new(p3.x - t2.x, p3.y - t2.y);

    let (control_target1, control_target2) =
        if line_intersection_bounded(control_dir1, control_dir2, p0, p3).is_some() {
            let control_length = seg_len * 0.5;
            (
                point_on_line(p0, control_dir1, control_length),
                point_on_line(p3, control_dir2, control_length),
            )
        } else if let Some(intersection) =
            line_intersection_unbounded(p0, control_dir1, p3, control_dir2).filter(|p| {
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.distance(p0) <= max_reach
                    && p.distance(p3) <= max_reach
            })
        {
            (intersection, intersection)
        } else {
            let control_length = seg_len * 0.5;
            (
                point_on_line(p0, control_dir1, control_length),
                point_on_line(p3, control_dir2, control_length),
            )
        };

    let mut coeff = 0.8;
    let mut v1 = (t1.x * t1.x + t1.y * t1.y).sqrt();
    let mut v2 = (t2.x * t2.x + t2.y * t2.y).sqrt();
    if v1 <= 0.0 {
        v1 = 1.0e-6;
    }
    if v2 <= 0.0 {
        v2 = 1.0e-6;
    }
    let mut similarity = (v1 / v2).min(v2 / v1);
    if similarity < 0.5 {
        similarity = 0.5;
    }
    coeff *= 1.0 - (similarity - 0.8).max(0.0);

    if v1 > v2 {
        let control1 = Point2::new(
            p0.x * (1.0 - coeff) + control_target1.x * coeff,
            p0.y * (1.0 - coeff) + control_target1.y * coeff,
        );
        coeff *= similarity;
        let control2 = Point2::new(
            p3.x * (1.0 - coeff) + control_target2.x * coeff,
            p3.y * (1.0 - coeff) + control_target2.y * coeff,
        );
        (control1, control2)
    } else {
        let control2 = Point2::new(
            p3.x * (1.0 - coeff) + control_target2.x * coeff,
            p3.y * (1.0 - coeff) + control_target2.y * coeff,
        );
        coeff *= similarity;
        let control1 = Point2::new(
            p0.x * (1.0 - coeff) + control_target1.x * coeff,
            p0.y * (1.0 - coeff) + control_target1.y * coeff,
        );
        (control1, control2)
    }
}

/// Pending continuous layer-opacity drag transaction (committed as a single `LayerMetaDelta`).
#[derive(Clone, Debug)]
pub struct PendingOpacityTransaction {
    pub doc_id: String,
    pub layer_id: String,
    pub initial_items: Vec<crate::document::LayerMetaItem>,
}

/// Pending continuous perspective horizon or VP-handle drag transaction (committed as a single `PerspectiveDelta`).
#[derive(Clone, Debug)]
pub struct PendingPerspectiveTransaction {
    pub doc_id: String,
    pub initial_guide: PerspectiveGuide,
}

/// Pending continuous text-style / text-rotation drag transaction (committed as a single local `TextDraftSnapshot`).
#[derive(Clone, Debug)]
pub struct PendingTextDraftTransaction {
    pub initial_snapshot: TextDraftSnapshot,
}

/// Snapshot captured when opening the Preferences dialog so Cancel can roll back all edits.
#[derive(Clone)]
pub(crate) struct PreferencesSnapshot {
    pub prefs: AppPreferences,
    pub appearance_tuning: AppearanceTuning,
    pub shortcut_profile: crate::shortcuts::ShortcutProfile,
    pub perf_overlay_enabled: bool,
}

/// Monotonic wall-clock milliseconds relative to a process-wide epoch (works on native & WASM).
#[inline]
fn monotonic_now_ms() -> f64 {
    static EPOCH: OnceLock<MonotonicInstant> = OnceLock::new();
    EPOCH
        .get_or_init(MonotonicInstant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// Cursor-adjacent frozen HUD runtime state for editable text layer rasterization guard.
#[derive(Debug, Clone)]
pub struct TextLayerGuardRuntime {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub flipped_left: bool,
    pub layer_id: String,
    pub total_ms: f64,
    pub remaining_ms: f64,
    pub last_tick_ms: f64,
    pub hovered: bool,
    pub generation: u64,
}

/// Complete mutable core engine state shared between `MisaRinEngine` and `native_bridge`.
pub struct CoreState {
    pub assets_dir: PathBuf,
    pub user_data_dir: PathBuf,
    pub preferences_path: PathBuf,
    pub prefs: AppPreferences,
    pub appearance_tuning: AppearanceTuning,
    pub project_store: ProjectStore,
    pub brush_library: BrushLibrary,
    pub pattern_library: BrushPatternLibrary,
    pub text_engine: TextEngine,
    pub system_font_paths: HashMap<String, PathBuf>,
    pub bedrock_host: BedrockHost,
    pub anime_pose_host: AnimePoseHost,
    pub handref_host: HandRefHost,
    pub cube3d_host: Cube3dHost,

    pub documents: Vec<LiveDocument>,
    pub active_doc_index: usize,
    pub clipboard: Option<ClipboardPixels>,

    brush_resize: Option<brush_resize::BrushResize>,
    pub(crate) shortcut_profile: crate::shortcuts::ShortcutProfile,
    pub(crate) shortcut_offer: Option<(String, String)>,
    pub(crate) shortcut_conflict: String,
    pub(crate) shortcut_query: String,
    pub active_tool: CanvasTool,
    pub previous_tool: CanvasTool,
    pub previous_non_eraser_tool: CanvasTool,
    pub shape_variant: ShapeVariant,
    pub selection_shape: SelectionShape,
    pub selection_additive: bool,
    pub selection_pen_mode: SelectionPenMode,
    pub selection_pen_size: f64,
    pub vector_pen_mode: VectorPenMode,
    pub vector_pen_rubber_band: bool,
    pub vector_pen_auto_add_delete: bool,

    pub secondary_color_argb: u32,
    pub primary_hue_deg: f64,
    pub color_picker_mode: ColorPickerMode,
    pub recent_colors_argb: Vec<u32>,
    pub last_recent_drag_push: Option<MonotonicInstant>,
    pub(crate) palette_revision: i64,
    pub palette_cards: Vec<PaletteCardInfo>,
    pub active_palette_id: String,
    pub palette_extract_count: i64,
    pub palette_library_path: PathBuf,
    pub reference_cards: Vec<LiveReferenceCard>,
    pub active_reference_id: String,

    pub panels: WorkspacePanelsState,
    pub active_dialog: DialogKind,
    pub status_notice: String,
    pub external_ai_available: bool,
    pub external_ai_copy_notice: String,
    pub svg_raster_size_px: i64,
    pub pending_svg_path: Option<String>,

    pub brush_editor_draft: BrushPresetInfo,
    pub brush_editor_curve_channel: String,
    pub last_ui_language: String,
    pub brush_preview_cache: HashMap<u64, bern::media::MediaSource>,
    pub brush_preview_urls: HashMap<String, bern::media::MediaSource>,
    pub brush_active_preview_urls: HashMap<String, bern::media::MediaSource>,
    pub brush_tip_preview_urls: HashMap<String, bern::media::MediaSource>,
    pub brush_pattern_preview_urls: HashMap<String, bern::media::MediaSource>,
    pub symmetry: SymmetryState,
    pub text_tool: TextToolState,
    pub text_editor: TextEditorState,
    /// Cached `NamedOption` list for system fonts, rebuilt only on init or `refresh_system_fonts`.
    pub cached_font_items: Vec<NamedOption>,
    /// Cached `NamedOption` list for Cube 3D fonts, rebuilt only on init or TTF conversion.
    pub cached_cube3d_font_items: Vec<NamedOption>,
    /// Monotonic revision bumped whenever system or Cube 3D font lists change.
    pub fonts_revision: u64,
    pub bedrock_state: BedrockState,
    pub anime_pose_state: AnimePoseState,
    pub handref_state: HandRefState,
    /// Document id & revision captured in the latest `bedrock_state.preview_url`.
    pub bedrock_preview_doc_id: String,
    pub bedrock_preview_doc_revision: u64,
    /// Generation counter guarding async Bedrock preview writebacks against stale results.
    pub bedrock_preview_gen: u64,
    /// Generation counter guarding async Bedrock offline-bake preview writebacks against stale results.
    pub bedrock_bake_preview_gen: u64,
    pub cube3d_state: Cube3dTextState,
    /// Generation counter guarding async Cube 3D preview writebacks against stale results.
    pub cube3d_preview_gen: u64,
    pub new_canvas: NewCanvasState,
    pub new_canvas_aspect_ratio: f64,
    pub new_canvas_checker_key: (u32, u32),
    pub export_options: ExportDialogState,
    pub preferences_tab: PreferencesTab,
    pub preferences_search_query: String,
    pub highlighted_pref_item: PreferenceItemId,
    pub highlighted_shortcut_id: String,
    pub pref_highlight_seq: i64,
    pub(crate) preferences_snapshot: Option<PreferencesSnapshot>,
    pub stylus_diagnostics_log: Vec<String>,
    pub recent_projects: Vec<ProjectRecordInfo>,
    pub autosave_projects: Vec<ProjectRecordInfo>,
    pub cached_autosave_total_bytes: u64,
    /// Guard avoiding overlapping background project-list scans on dialog open.
    pub project_lists_refresh_in_flight: bool,

    pub hover_x: f64,
    pub hover_y: f64,
    pub hover_active: bool,
    pub hover_z: f64,
    pub hover_tilt_x: f64,
    pub hover_tilt_y: f64,
    pub hover_altitude_deg: f64,
    pub hover_azimuth_deg: f64,
    pub hover_barrel_rotation_deg: f64,
    pub stylus_last_kind: String,
    pub stylus_last_device: String,
    pub stylus_last_raw_pressure: f64,
    pub stylus_last_mapped_pressure: f64,
    pub stylus_last_tilt_x: f64,
    pub stylus_last_tilt_y: f64,
    pub stylus_last_altitude_deg: f64,
    pub stylus_last_azimuth_deg: f64,
    pub stylus_last_barrel_rotation_deg: f64,
    pub stylus_last_timestamp_ms: f64,
    pub stylus_sample_count: i64,
    pub stylus_last_interaction: String,
    pub stylus_squeeze_active: bool,
    pub apple_pencil_double_tap_action: PencilAction,
    pub apple_pencil_squeeze_action: PencilAction,
    pub apple_pencil_hover_preview_enabled: bool,
    /// Main canvas logical viewport width/height (including rulers) and ruler thickness in logical px.
    pub canvas_view_w: f64,
    pub canvas_view_h: f64,
    pub canvas_ruler_px: f64,
    canvas_viewport_explicit: bool,
    /// Most recent canvas-space pointer position observed via `POINTER_HOVER`.
    pub last_hover_canvas_pos: Option<Point2>,
    // Only one spare across all documents. Dropped on edits or tab changes.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) hover_copy: Option<Arc<crate::document::BrushCopy>>,
    /// Active cursor-adjacent text-layer rasterize guard HUD runtime state.
    pub text_layer_guard: Option<TextLayerGuardRuntime>,
    /// Monotonic generation counter for text-layer guard sessions.
    pub text_layer_guard_gen: u64,
    /// Last diameter actually handed to the native cursor cache.
    pub(crate) presented_cursor_diameter: Option<f64>,
    /// Layer id currently hovered under `CanvasTool::Text` while no text session is active.
    pub hover_text_layer_id: Option<String>,
    /// Origin recorded at the start of an active text drag so `drag_dx/dy` updates incrementally.
    pub text_drag_start_origin: Point2,
    pub last_eyedropper_wake_ms: f64,
    /// Time spent processing the latest paint event, excluding hover and navigation.
    pub last_stroke_latency_ms: Option<f64>,
    pub bridge_mutated: bool,
    /// Cached serialized runtime darkroom palette JSON (rebuilt only when `dark_brightness` changes).
    pub cached_runtime_palette_json: String,
    pub cached_runtime_palette_brightness: f64,
    /// Cached downsampled (max 512px) RGBA skin texture for Bedrock 3D preview (`doc_id`, `doc_rev`, `pixel_rev`, `w`, `h`, `rgba`).
    pub bedrock_cached_skin: Option<(String, u64, u64, u32, u32, Arc<Vec<u8>>)>,
    pub(crate) thumb_debouncer: Arc<ThumbDebouncer>,
    pub(crate) bedrock_worker: Arc<BedrockAsyncWorker>,
    pub(crate) bedrock_bake_worker: Arc<BedrockBakeAsyncWorker>,
    #[cfg(target_family = "wasm")]
    pub(crate) wasm_bake_session: Option<WasmProgressiveBakeSession>,
    pub(crate) cube3d_worker: Arc<Cube3dAsyncWorker>,
    pub(crate) anime_pose_worker: Arc<AnimePoseAsyncWorker>,
    pub(crate) anime_pose_studio_gen: u64,
    pub(crate) anime_pose_card_gens: HashMap<String, u64>,
    #[cfg(not(target_family = "wasm"))]
    pub(crate) anime_pose_dl_progress: Arc<std::sync::atomic::AtomicU32>,
    #[cfg(not(target_family = "wasm"))]
    pub(crate) anime_pose_dl_rx: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    #[cfg(not(target_family = "wasm"))]
    pub(crate) anime_pose_photo_rx:
        Option<std::sync::mpsc::Receiver<Result<misa_rin_creative::AnimeFittedPhotoPose, String>>>,
    pub(crate) handref_worker: Arc<handref::HandRefAsyncWorker>,
    pub(crate) handref_studio_gen: u64,
    pub(crate) handref_card_gens: HashMap<String, u64>,
    pub(crate) handref_cloth_settle_ticks: u32,
    #[cfg(not(target_family = "wasm"))]
    pub(crate) handref_photo_rx: Option<
        std::sync::mpsc::Receiver<
            Result<misa_rin_creative::handref::photo_pose::PhotoPoseResult, String>,
        >,
    >,
    #[cfg(not(target_family = "wasm"))]
    pub(crate) handref_dl_progress: Arc<std::sync::atomic::AtomicU32>,
    #[cfg(not(target_family = "wasm"))]
    pub(crate) handref_dl_rx: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    pub(crate) filter_generation: Arc<AtomicU64>,
    pub(crate) filter_worker: Arc<FilterAsyncWorker>,
    pub(crate) stroke_smoother: ActiveStrokeSmootherState,
    /// Active continuous layer-opacity slider drag transaction.
    pub pending_opacity_undo: Option<PendingOpacityTransaction>,
    /// Active continuous perspective horizon slider or VP-handle drag transaction.
    pub pending_perspective_undo: Option<PendingPerspectiveTransaction>,
    /// Active continuous text style/rotation slider drag transaction.
    pub pending_text_draft_undo: Option<PendingTextDraftTransaction>,
    /// 3D 图层画布悬浮条「旋转视角 / 绘制模式」开关。
    pub scene3d_orbit_mode: bool,
    /// 3D 图层画布悬浮条的详情/子层抽屉展开开关。
    pub scene3d_panel_expanded: bool,
    /// 当前正在进行的 3D 图层相机拖拽会话（`LayerAdjust` 或 `scene3d_orbit_mode`）。
    pub scene3d_camera_drag: Option<Scene3dCameraDragSession>,
    /// 挂起的 3D 图层交互渲染任务 `(doc_id, layer_id)`，在渲染线程拉取脏区前合并消费，
    /// 避免高频 `POINTER_MOVE` 在 UI 线程同步阻塞软光栅造成队列积压与松手延迟。
    pub pending_scene3d_interactive_render: Option<(String, String)>,
    /// 3D 相机滑块预览起始快照（`scene3d_preview_camera` -> `scene3d_commit_camera` 合并为单条 Undo）。
    pub scene3d_preview_initial_meta: Option<(String, Scene3dMetaSnapshot)>,
    /// V2 五官调节当前选中部位与左右侧。
    pub scene3d_selected_feature_part: misa_rin_creative::Scene3dFeaturePart,
    pub scene3d_selected_feature_side: misa_rin_creative::Scene3dFeatureSide,
    /// V2 四视图面板（All Sides View）开关、版本号与 4 格预览 URL。
    pub scene3d_quad_view_open: bool,
    pub scene3d_quad_view_version: i64,
    pub scene3d_quad_view_urls: [bern::media::MediaSource; 4],
    /// V2 画布 3D 操纵器（Gizmo）模式、当前激活轴与拖拽会话。
    pub scene3d_gizmo_mode: misa_rin_creative::Scene3dGizmoMode,
    pub scene3d_gizmo_active_axis: Option<char>,
    pub scene3d_gizmo_drag: Option<Scene3dGizmoDragSession>,
    /// V2 本地已保存角色模板库缓存列表。
    pub scene3d_templates: Vec<misa_rin_protocol::misarin::Scene3dTemplateSummary>,
    /// Photoshop-style Actions library, recorder, async playback & batch runtime.
    pub actions: crate::actions::ActionsRuntime,
    /// Dual-track canvas timelapse recording, live HUD preview & video export runtime.
    pub timelapse: crate::timelapse::TimelapseRuntime,
    /// External plugins manager & sandboxed JS runtime.
    pub plugins: PluginManager,
    /// Canvas-embedded draggable floating cards owned by external plugins.
    pub floating_cards: Vec<FloatingCardState>,
    /// Active generic declarative plugin modal state.
    pub plugin_modal: PluginModalState,
    /// Monotonic z-order counter for floating card stacking.
    pub next_card_z_order: i64,
    /// Monotonic sequence counter for auto-generated floating card ids.
    pub next_card_seq: u64,
    /// Multi-instance Bedrock 3D floating card scenes keyed by `card_id`.
    pub bedrock_scenes: HashMap<String, BedrockCardScene>,
    pub anime_pose_scenes: HashMap<String, AnimePoseCardScene>,
    pub anime_pose_studio_base_distance: f64,
    pub anime_pose_studio_target_y: f64,
    pub anime_pose_studio_viewport_w: u32,
    pub anime_pose_studio_viewport_h: u32,
    pub handref_scenes: HashMap<String, HandRefCardScene>,
    pub handref_studio_viewport_w: u32,
    pub handref_studio_viewport_h: u32,
    /// Bedrock pose/animation picker modal state & independent preview camera.
    pub bedrock_actions_state: BedrockActionsModalState,
    pub bedrock_actions_yaw_deg: f64,
    pub bedrock_actions_pitch_deg: f64,
    pub bedrock_actions_zoom: f64,
    pub bedrock_actions_anim_time_sec: f64,
    pub bedrock_actions_viewport_w: u32,
    pub bedrock_actions_viewport_h: u32,
    pub bedrock_actions_gen: u64,
    /// Bake viewport target dimensions & optional custom mesh synced from card.
    pub bedrock_bake_viewport_w: u32,
    pub bedrock_bake_viewport_h: u32,
    pub bedrock_bake_custom_mesh: Option<Arc<misa_rin_creative::BedrockModelMesh>>,
    /// Cube 3D interactive preview viewport dimensions.
    pub cube3d_viewport_w: u32,
    pub cube3d_viewport_h: u32,
    /// Last canvas `(doc_id, pixel_revision)` synced to live Bedrock 3D viewports.
    pub bedrock_synced_doc: (String, u64),
}

impl Drop for CoreState {
    fn drop(&mut self) {
        self.actions.flush_pending_recording_save();
        self.flush_preferences_sync();
        self.thumb_debouncer.shutdown();
        self.bedrock_worker.shutdown();
        self.bedrock_bake_worker.shutdown();
        self.cube3d_worker.shutdown();
        self.anime_pose_worker.shutdown();
        self.handref_worker.shutdown();
        self.filter_worker.shutdown();
    }
}

impl CoreState {
    pub fn initialize(user_root_override: Option<PathBuf>) -> Self {
        mem_images::ensure_registered();

        let assets_dir = discover_assets_dir();
        #[cfg(not(target_family = "wasm"))]
        let user_data_dir = user_root_override
            .or_else(bern::storage::data_dir)
            .unwrap_or_else(|| std::env::temp_dir().join("misarin2-runtime"));
        #[cfg(target_family = "wasm")]
        let user_data_dir = user_root_override
            .or_else(bern::storage::data_dir)
            .unwrap_or_else(|| PathBuf::from("misarin2-runtime"));
        #[cfg(not(target_family = "wasm"))]
        let _ = std::fs::create_dir_all(&user_data_dir);

        let preferences_path = user_data_dir.join("app_preferences.rinconfig");
        #[cfg(not(target_family = "wasm"))]
        let (prefs, appearance_tuning) = {
            flush_preferences_for_path(&preferences_path);
            let prefs = if preferences_path.is_file() {
                AppPreferences::load_from_path(&preferences_path).unwrap_or_default()
            } else {
                AppPreferences::default()
            };
            let appearance_tuning = AppearanceTuning::load_companion(&preferences_path);
            (prefs, appearance_tuning)
        };
        #[cfg(target_family = "wasm")]
        let (prefs, appearance_tuning) = {
            let store = bern::storage::Store::host();
            let mut prefs = store
                .read(WASM_PREFERENCES_STORAGE_KEY)
                .ok()
                .flatten()
                .map(|bytes| AppPreferences::decode(&bytes))
                .unwrap_or_default();
            if store
                .read(WASM_STYLUS_CURVE_MIGRATION_KEY)
                .ok()
                .flatten()
                .is_none()
            {
                let migrated = migrate_legacy_wasm_stylus_curve(prefs.stylus_pressure_curve);
                if (migrated - prefs.stylus_pressure_curve).abs() > 1e-6 {
                    prefs.stylus_pressure_curve = migrated;
                    let _ = store.write(WASM_PREFERENCES_STORAGE_KEY, &prefs.encode());
                }
                let _ = store.write(WASM_STYLUS_CURVE_MIGRATION_KEY, b"1");
            }
            let appearance_tuning = store
                .read(WASM_APPEARANCE_TUNING_STORAGE_KEY)
                .ok()
                .flatten()
                .and_then(|bytes| serde_json::from_slice::<AppearanceTuning>(&bytes).ok())
                .map(|mut t| {
                    t.sanitize();
                    t
                })
                .unwrap_or_default();
            (prefs, appearance_tuning)
        };
        let cached_runtime_palette_brightness = appearance_tuning.dark_brightness;
        let cached_runtime_palette_json = resolve_runtime_palette_json(
            appearance_tuning.use_system_dynamic_color,
            cached_runtime_palette_brightness,
        );

        let project_store =
            ProjectStore::new(user_data_dir.join("projects")).unwrap_or_else(|_| {
                #[cfg(not(target_family = "wasm"))]
                let fallback = std::env::temp_dir().join("misarin2-projects");
                #[cfg(target_family = "wasm")]
                let fallback = PathBuf::from("misarin2-projects");
                ProjectStore::new(fallback).expect("temp project store")
            });

        let init_locale: &'static str = match prefs.locale_override {
            Some(LocaleOverride::ZhCn) => "zh-Hans",
            Some(LocaleOverride::ZhTw) => "zh-Hant",
            Some(LocaleOverride::En) => "en",
            Some(LocaleOverride::Ja) => "ja",
            Some(LocaleOverride::Ko) => "ko",
            None => crate::i18n::Locale::from_tag(&bern::platform::ui_language()).tag(),
        };
        let default_w = u32::from(prefs.new_canvas_width).clamp(1, 16000);
        let default_h = u32::from(prefs.new_canvas_height).clamp(1, 16000);

        // Resolve file-backed brush resources alongside font discovery and
        // document allocation. Bern platform services stay on the calling thread.
        let load_brushes = || {
            #[allow(unused_mut)]
            let mut brush_library = BrushLibrary::load(
                &assets_dir.join("brushes"),
                &assets_dir.join("brush_shapes"),
                Some(&user_data_dir),
            )
            .unwrap_or_else(|_| {
                BrushLibrary::load(
                    &assets_dir.join("brushes"),
                    &assets_dir.join("brush_shapes"),
                    None,
                )
                .expect("builtin brush library")
            });
            #[cfg(target_family = "wasm")]
            {
                if let Ok(Some(bytes)) =
                    bern::storage::Store::host().read(WASM_BRUSH_LIBRARY_STORAGE_KEY)
                {
                    let _ = brush_library.apply_state_json(&bytes);
                }
            }
            brush_library
        };
        let load_patterns = || {
            let library = BrushPatternLibrary::load_from_dir(&user_data_dir.join("patterns"));
            let mut previews = HashMap::new();
            Self::register_pattern_previews(&library, &mut previews);
            (library, previews)
        };
        let new_document = || {
            let mut doc = LiveDocument::new_localized(
                crate::i18n::untitled_canvas_title(init_locale, 1),
                default_w,
                default_h,
                prefs.new_canvas_background_color,
                init_locale,
            );
            // Capture the initial recording in the same job as the canvas.
            // Its pixels and metadata are ready before the first input event.
            let res = crate::timelapse::resolution_from_u8(
                appearance_tuning.timelapse_default_resolution,
            );
            let mut timelapse = crate::timelapse::TimelapseRuntime::new(&user_data_dir, res);
            Self::ensure_doc_timelapse(&mut timelapse, &mut doc, &appearance_tuning);
            (doc, timelapse)
        };
        let load_fonts = || {
            // While the model worker opens the shared font database, request
            // the platform families on the engine's original thread.
            let host_fonts = bern::platform::system_fonts().unwrap_or_default();
            let mut text_engine = TextEngine::new_with_system_fonts();
            let (available_text_fonts, system_font_paths) =
                merge_system_fonts(&mut text_engine, host_fonts);
            let default_text_font = pick_default_text_font(&available_text_fonts);
            (
                text_engine,
                available_text_fonts,
                system_font_paths,
                default_text_font,
            )
        };

        // Plugin initialization captures the current Bern waker. Only the
        // independent asset snapshots should cross the thread boundary.
        let prepare_models = |plugins: &PluginManager| {
            let bedrock_vfs = plugins.plugin_assets_vfs("minecraft-bedrock-3d");
            let bedrock_dir = plugins.plugin_assets_dir("minecraft-bedrock-3d");
            let cube_vfs = plugins.plugin_assets_vfs("cube-3d-text");
            let cube_dir = plugins.plugin_assets_dir("cube-3d-text");
            let assets_dir = &assets_dir;
            move || {
                let bedrock_host = BedrockHost::load_with_plugin_assets(
                    assets_dir,
                    bedrock_dir.as_deref(),
                    bedrock_vfs.as_deref(),
                );
                let cube3d_host = Cube3dHost::load_with_plugin_assets(
                    assets_dir,
                    cube_dir.as_deref(),
                    cube_vfs,
                    true,
                );
                (bedrock_host, cube3d_host)
            }
        };

        #[cfg(not(target_family = "wasm"))]
        let (assets, (doc, timelapse), plugins, models, fonts) = std::thread::scope(|scope| {
            let assets = scope.spawn(|| rayon::join(load_brushes, load_patterns));
            let document = scope.spawn(new_document);
            let plugins = PluginManager::initialize(&user_data_dir);
            let models = scope.spawn(prepare_models(&plugins));
            let fonts = load_fonts();
            (
                assets.join().unwrap(),
                document.join().unwrap(),
                plugins,
                models.join().unwrap(),
                fonts,
            )
        });
        #[cfg(target_family = "wasm")]
        let (assets, (doc, timelapse), plugins, models, fonts) = {
            let plugins = PluginManager::initialize(&user_data_dir);
            let models = prepare_models(&plugins)();
            (
                (load_brushes(), load_patterns()),
                new_document(),
                plugins,
                models,
                load_fonts(),
            )
        };
        let (brush_library, (pattern_library, brush_pattern_preview_urls)) = assets;
        let (bedrock_host, cube3d_host) = models;
        let (text_engine, available_text_fonts, system_font_paths, default_text_font) = fonts;
        // Opening an anime card/studio owns loading the model and its morphs.
        // The painting workspace only needs the localized pose descriptors.
        let anime_pose_host = AnimePoseHost::new(&user_data_dir);
        let mut anime_pose_state =
            crate::anime_pose_host::default_anime_pose_state_localized(init_locale);
        anime_pose_state.studio_viewport_url = mem_images::blank_placeholder();
        anime_pose_host.sync_pose_and_selection_to_state(&mut anime_pose_state, init_locale);

        let handref_host = HandRefHost::new(&user_data_dir);
        let handref_models = handref_host.scan_models_status();
        let handref_state = default_handref_state_localized(
            &handref_models,
            handref_host.active_cloth_backend_name(),
            init_locale,
        );

        let sel_id = brush_library.selected_id().to_string();
        let brush_editor_draft = brush_library
            .presets()
            .iter()
            .find(|p| p.id == sel_id)
            .or_else(|| brush_library.presets().first())
            .map(|p| brush_preset_to_info(p, brush_library.is_built_in(&p.id)))
            .unwrap_or_else(|| brush_preset_to_info(&BrushPreset::default(), true));

        let bedrock_anim_infos = bedrock_host.animation_infos_localized(init_locale);
        let bedrock_default_anim = bedrock_host.default_animation_name();
        let bedrock_state = BedrockState {
            model_kind: BedrockModelKind::Steve,
            model_name: bedrock_host.model_display_name(BedrockModelKind::Steve),
            active_animation: bedrock_default_anim,
            animations: bedrock_anim_infos,
            playing: false,
            anim_time_sec: 0.0,
            yaw_deg: 25.0,
            pitch_deg: 12.0,
            zoom: 1.0,
            view_mode: BedrockViewMode::Single,
            preview_url: mem_images::blank_placeholder(),
            bake: {
                let mut bake = default_bedrock_bake_state();
                apply_atmosphere_to_bake_state(&mut bake, BakeAtmosphere::DawnWater);
                bake.quality = BakeQuality::Standard;
                bake.resolution = BakeResolution::FullHd;
                bake.viewport_id = "bedrock:bake".to_string();
                bake
            },
        };
        let bedrock_actions_state = BedrockActionsModalState {
            card_id: String::new(),
            viewport_id: "bedrock:actions".to_string(),
            viewport_revision: 0,
            preview_url: mem_images::blank_placeholder(),
            search: String::new(),
            category: "all".to_string(),
            selected_animation: String::new(),
            filtered_animations: bedrock_state.animations.clone(),
        };

        let initial_cube_text = "MisaRin";
        let cube_default_font = cube3d_host.default_font_id_for_text(initial_cube_text);
        let mut initial_cube_obj =
            default_cube_object("obj_1", initial_cube_text, &cube_default_font);
        if let Some(preset) = cube3d_host.get_material_preset("gradient_blue") {
            preset.apply_to_object(&mut initial_cube_obj);
        }
        let cube_available_fonts = cube3d_host.available_fonts();
        let cached_cube3d_font_items: Vec<NamedOption> = cube_available_fonts
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        let initial_face_slot = get_face_slot(&initial_cube_obj, &CubeMaterialFace::Front);
        let cube3d_state = Cube3dTextState {
            active_object: initial_cube_obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: initial_face_slot,
            objects: vec![initial_cube_obj],
            selected_object_id: "obj_1".to_string(),
            global_font_id: cube_default_font,
            available_fonts: cube_available_fonts,
            font_items: Vec::new(),
            material_presets: cube3d_host.material_preset_names(),
            selected_material_preset: "gradient_blue".to_string(),
            camera_yaw_deg: 18.0,
            camera_pitch_deg: 12.0,
            camera_zoom: 1.0,
            transparent_bg: true,
            ssaa_2x: true,
            trim_transparent: true,
            preview_url: mem_images::blank_placeholder(),
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
        };

        let panels = WorkspacePanelsState {
            layout: layout_from_pref(prefs.workspace_layout),
            left_panel_open: true,
            right_panel_open: true,
            color_panel_open: true,
            layer_panel_open: true,
            brush_panel_open: true,
            navigator_open: true,
            reference_panel_open: false,
            reference_open_revision: 0,
            palette_open_revision: 0,
            bedrock_panel_open: false,
            sai2_tool_panel_split: prefs.sai2_tool_panel_split,
            sai2_layer_panel_width_split: prefs.sai2_layer_panel_width_split,
            floating_color_panel_height: prefs.floating_color_panel_height.unwrap_or(280.0),
            sai2_color_panel_height: prefs.sai2_color_panel_height.unwrap_or(260.0),
            brush_wheel_open: false,
        };

        let nc_w = (prefs.new_canvas_width as i64).clamp(1, 16000);
        let nc_h = (prefs.new_canvas_height as i64).clamp(1, 16000);
        let nc_bg = prefs.new_canvas_background_color as i64;
        let (nc_px, nc_py, nc_pw, nc_ph, nc_meta) = compute_new_canvas_preview_metrics(nc_w, nc_h);
        let new_canvas = NewCanvasState {
            category: NewCanvasCategory::All,
            title: String::new(),
            width: nc_w,
            height: nc_h,
            background_argb: nc_bg,
            lock_aspect: false,
            clipboard_width: 0,
            clipboard_height: 0,
            selected_preset_id: match_new_canvas_preset_id(nc_w, nc_h, 0, 0),
            preview_x: nc_px,
            preview_y: nc_py,
            preview_width: nc_pw,
            preview_height: nc_ph,
            preview_meta: nc_meta,
            checker_preview_url: bern::media::MediaSource::new(String::new()),
            presets: Vec::new(),
        };
        let new_canvas_aspect_ratio = nc_w as f64 / nc_h as f64;

        let export_options = ExportDialogState {
            mode: ExportModeKind::Bitmap,
            bitmap_format: BitmapExportFormat::Png,
            width: default_w as i64,
            height: default_h as i64,
            scale: 1.0,
            resample: ResampleMode::Nearest,
            webp_lossless: false,
            webp_quality: 85,
            edge_softening_enabled: false,
            edge_softening_level: 2,
            vector_max_colors: 8,
            vector_simplify_epsilon: 1.2,
        };

        let cached_font_items: Vec<NamedOption> = available_text_fonts
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        let text_tool = TextToolState {
            session_active: false,
            session_seq: 0,
            editing_layer_id: None,
            text: String::new(),
            origin_x: (default_w as f64 * 0.1).round(),
            origin_y: (default_h as f64 * 0.1).round(),
            font_family: default_text_font,
            font_size: 48.0,
            line_height: 1.2,
            letter_spacing: 0.0,
            align: TextAlign::Left,
            orientation: TextOrientation::Horizontal,
            antialias: true,
            stroke_enabled: false,
            stroke_width: 2.0,
            stroke_color_argb: 0xFFFF_FFFFu32 as i64,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            rotation_deg: 0.0,
            box_width: None,
            box_height: None,
            is_box_mode: false,
            can_undo: false,
            can_redo: false,
            has_preedit: false,
            available_fonts: available_text_fonts,
            font_items: Vec::new(),
        };

        let init_prim = prefs.primary_color;
        let (init_ph, _, _) = rgb_to_hsv_f64(
            ((init_prim >> 16) & 0xff) as u8,
            ((init_prim >> 8) & 0xff) as u8,
            (init_prim & 0xff) as u8,
        );
        let actions = crate::actions::ActionsRuntime::load(&user_data_dir);
        let scene3d_templates = scan_scene3d_templates(&user_data_dir.join("scene3d_templates"));
        let palette_library_path = user_data_dir.join("palettes").join("palettes_library.json");
        let (palette_cards, active_palette_id) = load_palette_library_cards(&palette_library_path);
        let filter_generation = Arc::new(AtomicU64::new(0));
        let filter_worker = FilterAsyncWorker::new(Arc::clone(&filter_generation));
        let symmetry = SymmetryState {
            mode: SymmetryMode::Off,
            enabled: false,
            visible: true,
            axis_x: default_w as f64 * 0.5,
            axis_y: default_h as f64 * 0.5,
            radial_count: 6,
        };
        let mut core = Self {
            assets_dir,
            shortcut_profile: crate::shortcuts::ShortcutProfile::load(&user_data_dir),
            shortcut_offer: None,
            shortcut_conflict: String::new(),
            shortcut_query: String::new(),
            brush_resize: None,
            user_data_dir,
            preferences_path,
            prefs,
            appearance_tuning,
            project_store,
            brush_library,
            pattern_library,
            text_engine,
            system_font_paths,
            bedrock_host,
            anime_pose_host,
            handref_host,
            cube3d_host,
            documents: vec![doc],
            active_doc_index: 0,
            clipboard: None,
            active_tool: CanvasTool::Pen,
            previous_tool: CanvasTool::Pen,
            previous_non_eraser_tool: CanvasTool::Pen,
            shape_variant: ShapeVariant::Rectangle,
            selection_shape: SelectionShape::Rectangle,
            selection_additive: false,
            selection_pen_mode: SelectionPenMode::Add,
            selection_pen_size: 24.0,
            vector_pen_mode: VectorPenMode::Path,
            vector_pen_rubber_band: true,
            vector_pen_auto_add_delete: true,
            secondary_color_argb: 0xFFFF_FFFF,
            primary_hue_deg: init_ph,
            color_picker_mode: ColorPickerMode::Square,
            recent_colors_argb: vec![
                0xFF00_0000,
                0xFFFF_FFFF,
                0xFFFF_0000,
                0xFF00_00FF,
                0xFF00_FF00,
            ],
            last_recent_drag_push: None,
            palette_revision: 0,
            palette_cards,
            active_palette_id,
            palette_extract_count: 8,
            palette_library_path,
            reference_cards: Vec::new(),
            active_reference_id: String::new(),
            panels,
            active_dialog: if appearance_tuning.onboarding_completed {
                DialogKind::None
            } else {
                DialogKind::Onboarding
            },
            status_notice: String::new(),
            external_ai_available: bern::external_ai::available(),
            external_ai_copy_notice: String::new(),
            svg_raster_size_px: 1024,
            pending_svg_path: None,
            brush_editor_draft,
            brush_editor_curve_channel: "size".to_string(),
            last_ui_language: bern::platform::ui_language(),
            brush_preview_cache: HashMap::new(),
            brush_preview_urls: HashMap::new(),
            brush_active_preview_urls: HashMap::new(),
            brush_tip_preview_urls: HashMap::new(),
            brush_pattern_preview_urls,
            symmetry,
            text_tool,
            text_editor: TextEditorState::default(),
            cached_font_items,
            cached_cube3d_font_items,
            fonts_revision: 1,
            bedrock_state,
            anime_pose_state,
            handref_state,
            bedrock_preview_doc_id: String::new(),
            bedrock_preview_doc_revision: 0,
            bedrock_preview_gen: 0,
            bedrock_bake_preview_gen: 0,
            cube3d_state,
            cube3d_preview_gen: 0,
            new_canvas,
            new_canvas_aspect_ratio,
            new_canvas_checker_key: (0, 0),
            export_options,
            preferences_tab: PreferencesTab::General,
            preferences_search_query: String::new(),
            highlighted_pref_item: PreferenceItemId::None,
            highlighted_shortcut_id: String::new(),
            pref_highlight_seq: 0,
            preferences_snapshot: None,
            stylus_diagnostics_log: Vec::new(),
            recent_projects: Vec::new(),
            autosave_projects: Vec::new(),
            cached_autosave_total_bytes: 0,
            project_lists_refresh_in_flight: false,
            hover_x: 0.0,
            hover_y: 0.0,
            hover_active: false,
            hover_z: 0.0,
            hover_tilt_x: 0.0,
            hover_tilt_y: 0.0,
            hover_altitude_deg: 90.0,
            hover_azimuth_deg: 0.0,
            hover_barrel_rotation_deg: 0.0,
            stylus_last_kind: String::new(),
            stylus_last_device: String::new(),
            stylus_last_raw_pressure: 0.0,
            stylus_last_mapped_pressure: 0.0,
            stylus_last_tilt_x: 0.0,
            stylus_last_tilt_y: 0.0,
            stylus_last_altitude_deg: 90.0,
            stylus_last_azimuth_deg: 0.0,
            stylus_last_barrel_rotation_deg: 0.0,
            stylus_last_timestamp_ms: 0.0,
            stylus_sample_count: 0,
            stylus_last_interaction: String::new(),
            stylus_squeeze_active: false,
            apple_pencil_double_tap_action: PencilAction::SwitchEraser,
            apple_pencil_squeeze_action: PencilAction::ToggleBrushWheel,
            apple_pencil_hover_preview_enabled: true,
            canvas_view_w: 960.0,
            canvas_view_h: 640.0,
            canvas_ruler_px: 18.0,
            canvas_viewport_explicit: false,
            last_hover_canvas_pos: None,
            #[cfg(not(target_family = "wasm"))]
            hover_copy: None,
            text_layer_guard: None,
            text_layer_guard_gen: 0,
            presented_cursor_diameter: None,
            hover_text_layer_id: None,
            text_drag_start_origin: Point2::ZERO,
            last_eyedropper_wake_ms: -1000.0,
            last_stroke_latency_ms: None,
            bridge_mutated: false,
            cached_runtime_palette_json,
            cached_runtime_palette_brightness,
            bedrock_cached_skin: None,
            thumb_debouncer: ThumbDebouncer::new(),
            bedrock_worker: BedrockAsyncWorker::new(),
            bedrock_bake_worker: BedrockBakeAsyncWorker::new(),
            #[cfg(target_family = "wasm")]
            wasm_bake_session: None,
            cube3d_worker: Cube3dAsyncWorker::new(),
            anime_pose_worker: AnimePoseAsyncWorker::new(),
            anime_pose_studio_gen: 0,
            anime_pose_card_gens: HashMap::new(),
            #[cfg(not(target_family = "wasm"))]
            anime_pose_dl_progress: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            #[cfg(not(target_family = "wasm"))]
            anime_pose_dl_rx: None,
            #[cfg(not(target_family = "wasm"))]
            anime_pose_photo_rx: None,
            handref_worker: handref::HandRefAsyncWorker::new(),
            handref_studio_gen: 0,
            handref_card_gens: HashMap::new(),
            handref_cloth_settle_ticks: 0,
            #[cfg(not(target_family = "wasm"))]
            handref_photo_rx: None,
            #[cfg(not(target_family = "wasm"))]
            handref_dl_progress: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            #[cfg(not(target_family = "wasm"))]
            handref_dl_rx: None,
            filter_generation,
            filter_worker,
            stroke_smoother: ActiveStrokeSmootherState::default(),
            pending_opacity_undo: None,
            pending_perspective_undo: None,
            pending_text_draft_undo: None,
            scene3d_orbit_mode: false,
            scene3d_panel_expanded: false,
            scene3d_camera_drag: None,
            pending_scene3d_interactive_render: None,
            scene3d_preview_initial_meta: None,
            scene3d_selected_feature_part: misa_rin_creative::Scene3dFeaturePart::Head,
            scene3d_selected_feature_side: misa_rin_creative::Scene3dFeatureSide::Both,
            scene3d_quad_view_open: false,
            scene3d_quad_view_version: 0,
            scene3d_quad_view_urls: [
                mem_images::blank_placeholder(),
                mem_images::blank_placeholder(),
                mem_images::blank_placeholder(),
                mem_images::blank_placeholder(),
            ],
            scene3d_gizmo_mode: misa_rin_creative::Scene3dGizmoMode::None,
            scene3d_gizmo_active_axis: None,
            scene3d_gizmo_drag: None,
            scene3d_templates,
            actions,
            timelapse,
            plugins,
            floating_cards: Vec::new(),
            plugin_modal: default_plugin_modal_state(),
            next_card_z_order: 1,
            next_card_seq: 1,
            bedrock_scenes: HashMap::new(),
            anime_pose_scenes: HashMap::new(),
            anime_pose_studio_base_distance: 2.52,
            anime_pose_studio_target_y: 0.86,
            anime_pose_studio_viewport_w: 560,
            anime_pose_studio_viewport_h: 520,
            handref_scenes: HashMap::new(),
            handref_studio_viewport_w: 560,
            handref_studio_viewport_h: 520,
            bedrock_actions_state,
            bedrock_actions_yaw_deg: 25.0,
            bedrock_actions_pitch_deg: 12.0,
            bedrock_actions_zoom: 1.0,
            bedrock_actions_anim_time_sec: 0.0,
            bedrock_actions_viewport_w: 768,
            bedrock_actions_viewport_h: 768,
            bedrock_actions_gen: 0,
            bedrock_bake_viewport_w: 560,
            bedrock_bake_viewport_h: 420,
            bedrock_bake_custom_mesh: None,
            cube3d_viewport_w: 560,
            cube3d_viewport_h: 360,
            bedrock_synced_doc: (String::new(), 0),
        };
        let startup_locale = core.effective_locale_tag();
        core.plugins.set_locale(startup_locale);
        core.sync_brush_pack_plugins();
        core.sync_palette_pack_plugins();
        let active_id = core.brush_library.selected_id().to_string();
        core.sync_brush_editor_draft_from_id(&active_id);
        core.refresh_project_lists();
        // The 3D dialogs request their first preview from their normal render
        // workers when mounted, with the actual viewport and document.
        core
    }

    /// Ensure the active document is registered with the dual-track timelapse runtime
    /// and has an initial baseline frame captured when recording is enabled.
    pub fn ensure_active_doc_timelapse(&mut self) {
        Self::ensure_doc_timelapse(
            &mut self.timelapse,
            &mut self.documents[self.active_doc_index],
            &self.appearance_tuning,
        );
    }

    fn ensure_doc_timelapse(
        timelapse: &mut crate::timelapse::TimelapseRuntime,
        doc: &mut LiveDocument,
        tuning: &AppearanceTuning,
    ) {
        timelapse.ensure_doc_registered(
            &doc.id,
            tuning.timelapse_auto_record,
            crate::timelapse::resolution_from_u8(tuning.timelapse_default_resolution),
            tuning.timelapse_embed_in_rin,
        );
        let needs_baseline = timelapse
            .docs
            .get(&doc.id)
            .is_some_and(|m| m.recording_enabled && !m.initialized);
        if needs_baseline {
            let ts = (misa_rin_formats::rin::now_micros() / 1000).max(0) as u64;
            timelapse.capture_commit_frame(
                doc,
                0,
                None,
                Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Canvas,
                    "画布初始状态",
                    format!("{} × {}", doc.width, doc.height),
                    "canvas:init",
                )),
                true,
                ts,
            );
        }
    }

    /// Capture a committed timelapse frame for the active document (no-op if recording disabled).
    pub fn capture_active_timelapse_commit(
        &mut self,
        flags: u8,
        dirty_rect_hint: Option<(u32, u32, u32, u32)>,
        action: Option<misa_rin_formats::timelapse::TimelapseActionEvent>,
        include_thumb: bool,
    ) {
        self.ensure_active_doc_timelapse();
        let doc = &mut self.documents[self.active_doc_index];
        let ts = (misa_rin_formats::rin::now_micros() / 1000).max(0) as u64;
        self.timelapse
            .capture_commit_frame(doc, flags, dirty_rect_hint, action, include_thumb, ts);
    }

    /// Build a `.rin` `ProjectDocument` for saving the document at `index`, optionally embedding
    /// the timelapse bundle when `embed_in_rin` is enabled for that document.
    pub fn build_project_document_for_save_at(
        &mut self,
        index: usize,
    ) -> misa_rin_formats::rin::ProjectDocument {
        let mut proj = self.documents[index].to_project_document();
        let doc_id = proj.id.clone();
        proj.timelapse_bundle = self.timelapse.export_embedded_bundle(&doc_id);
        proj
    }

    /// Build a `.rin` `ProjectDocument` for saving, optionally embedding the timelapse bundle
    /// when `embed_in_rin` is enabled for the active document.
    pub fn build_project_document_for_save(&mut self) -> misa_rin_formats::rin::ProjectDocument {
        self.build_project_document_for_save_at(self.active_doc_index)
    }

    /// Whether closing or quitting the application should ask the user about unsaved content.
    pub fn should_confirm_exit(&self) -> bool {
        match self.appearance_tuning.exit_confirm_mode {
            PrefExitConfirmMode::Never => false,
            PrefExitConfirmMode::CurrentCanvas => self.active_doc().dirty,
            PrefExitConfirmMode::AllCanvases => self.documents.iter().any(|d| d.dirty),
        }
    }

    /// Localized heading displayed by the native close/quit confirmation dialog.
    pub fn exit_confirm_message(&self) -> String {
        let locale = self.effective_locale_tag();
        let (dirty_count, single_title) = match self.appearance_tuning.exit_confirm_mode {
            PrefExitConfirmMode::Never => (0, self.active_doc().title.as_str()),
            PrefExitConfirmMode::CurrentCanvas => {
                let doc = self.active_doc();
                (usize::from(doc.dirty), doc.title.as_str())
            }
            PrefExitConfirmMode::AllCanvases => {
                let mut count = 0usize;
                let mut first_dirty_title = self.active_doc().title.as_str();
                for d in &self.documents {
                    if d.dirty {
                        if count == 0 {
                            first_dirty_title = d.title.as_str();
                        }
                        count += 1;
                    }
                }
                (count, first_dirty_title)
            }
        };
        if dirty_count > 1 {
            match locale {
                "zh-Hant" => {
                    format!("有 {dirty_count} 個畫布存在未儲存的修改，退出前要全部儲存嗎？")
                }
                "en" => format!(
                    "You have {dirty_count} canvases with unsaved changes. Save all before quitting?"
                ),
                "ja" => format!(
                    "{dirty_count} 件のキャンバスに未保存の変更があります。終了前にすべて保存しますか？"
                ),
                "ko" => format!(
                    "저장되지 않은 캔버스가 {dirty_count}개 있습니다. 종료하기 전에 모두 저장하시겠습니까?"
                ),
                _ => format!("有 {dirty_count} 个画布存在未保存的修改，退出前要全部保存吗？"),
            }
        } else {
            match locale {
                "zh-Hant" => format!("畫布「{single_title}」有未儲存的修改，退出前要儲存嗎？"),
                "en" => format!("Save changes to \"{single_title}\" before quitting?"),
                "ja" => format!("終了する前に「{single_title}」の変更を保存しますか？"),
                "ko" => format!("종료하기 전에 \"{single_title}\"의 변경 사항을 저장하시겠습니까?"),
                _ => format!("画布“{single_title}”有未保存的修改，退出前要保存吗？"),
            }
        }
    }

    fn build_active_tool_timelapse_event(
        &self,
        tool: &CanvasTool,
        color_argb: u32,
    ) -> misa_rin_formats::timelapse::TimelapseActionEvent {
        let locale = self.effective_locale_tag();
        let preset = self.active_brush_preset();
        let brush_name = self.brush_library.display_name_for(&preset, locale);
        match tool {
            CanvasTool::Pen => crate::timelapse::make_tool_action_event(
                "画笔",
                Some(&brush_name),
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                &format!("tool:pen:{}", preset.id),
            ),
            CanvasTool::Eraser => crate::timelapse::make_tool_action_event(
                "橡皮擦",
                None,
                Some(self.prefs.eraser_stroke_width),
                None,
                "tool:eraser",
            ),
            CanvasTool::Spray => crate::timelapse::make_tool_action_event(
                "喷枪",
                None,
                Some(self.prefs.spray_stroke_width),
                Some(color_argb),
                "tool:spray",
            ),
            CanvasTool::Smudge => crate::timelapse::make_tool_action_event(
                "涂抹",
                None,
                Some(self.prefs.smudge_stroke_width),
                None,
                "tool:smudge",
            ),
            CanvasTool::Liquify => crate::timelapse::make_tool_action_event(
                "液化",
                None,
                Some(self.prefs.liquify_stroke_width),
                None,
                "tool:liquify",
            ),
            CanvasTool::CurvePen => crate::timelapse::make_tool_action_event(
                "曲线笔",
                Some(&brush_name),
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:curve_pen",
            ),
            CanvasTool::PerspectivePen => crate::timelapse::make_tool_action_event(
                "透视笔",
                Some(&brush_name),
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:perspective_pen",
            ),
            CanvasTool::Bucket => crate::timelapse::make_tool_action_event(
                "油漆桶填充",
                None,
                None,
                Some(color_argb),
                "tool:bucket",
            ),
            CanvasTool::Shape => crate::timelapse::make_tool_action_event(
                "绘制形状",
                None,
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:shape",
            ),
            CanvasTool::VectorPen => crate::timelapse::make_tool_action_event(
                "钢笔绘制",
                None,
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:vector_pen",
            ),
            CanvasTool::LayerAdjust => crate::timelapse::make_simple_action_event(
                misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
                "移动图层",
                "",
                "tool:layer_adjust",
            ),
            CanvasTool::Selection | CanvasTool::SelectionPen | CanvasTool::MagicWand => {
                crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Selection,
                    "编辑选区",
                    "",
                    "tool:selection",
                )
            }
            _ => crate::timelapse::make_tool_action_event(
                "绘制",
                None,
                None,
                Some(color_argb),
                "tool:draw",
            ),
        }
    }

    pub fn effective_locale_tag(&self) -> &'static str {
        if let Some(ov) = self.prefs.locale_override {
            return match ov {
                LocaleOverride::ZhCn => "zh-Hans",
                LocaleOverride::ZhTw => "zh-Hant",
                LocaleOverride::En => "en",
                LocaleOverride::Ja => "ja",
                LocaleOverride::Ko => "ko",
            };
        }
        let ui_lang = bern::platform::ui_language();
        if !ui_lang.trim().is_empty() {
            let norm = ui_lang.replace('-', "_").trim().to_ascii_lowercase();
            if norm.starts_with("zh_hant")
                || norm.starts_with("zh_tw")
                || norm.starts_with("zh_hk")
                || norm.starts_with("zh_mo")
            {
                return "zh-Hant";
            }
            if norm.starts_with("zh") {
                return "zh-Hans";
            }
            if norm.starts_with("ja") {
                return "ja";
            }
            if norm.starts_with("ko") {
                return "ko";
            }
            if norm.starts_with("en") {
                return "en";
            }
        }
        "zh-Hans"
    }

    pub fn brush_preview_color_argb(&self) -> u32 {
        match self.prefs.theme_mode {
            PrefThemeMode::Light => 0xFF1C_1C20,
            PrefThemeMode::Dark | PrefThemeMode::System => 0xFFEA_EAEA,
        }
    }

    pub fn brush_preview_active_color_argb(&self) -> u32 {
        match self.prefs.theme_mode {
            PrefThemeMode::Light => 0xFFEA_EAEA,
            PrefThemeMode::Dark | PrefThemeMode::System => 0xFF1C_1C20,
        }
    }

    pub fn save_brush_library_state_wasm_if_needed(&self) {
        #[cfg(target_family = "wasm")]
        if let Ok(bytes) = self.brush_library.export_state_json() {
            let _ = bern::storage::Store::host().write(WASM_BRUSH_LIBRARY_STORAGE_KEY, &bytes);
        }
    }

    pub fn refresh_brush_previews(&mut self) {
        const LIST_W: u32 = 240;
        const LIST_H: u32 = 48;
        const DRAFT_W: u32 = 520;
        const DRAFT_H: u32 = 160;
        const TIP_SIZE: u32 = 64;

        let color = self.brush_preview_color_argb();
        let active_color = self.brush_preview_active_color_argb();
        let presets: Vec<BrushPreset> = self.brush_library.presets().to_vec();
        let mut next_urls = HashMap::with_capacity(presets.len());
        let mut next_active_urls = HashMap::with_capacity(presets.len());
        for preset in &presets {
            let mut stroke = None;
            for (tint, slot, urls) in [
                (color, "brush_preview", &mut next_urls),
                (active_color, "brush_preview_active", &mut next_active_urls),
            ] {
                let h = crate::brush_preview::brush_preview_hash(preset, LIST_W, LIST_H, tint);
                let url = if let Some(cached) = self
                    .brush_preview_cache
                    .get(&h)
                    .filter(|m| mem_images::has_url(&m.url))
                {
                    cached.clone()
                } else {
                    let preview = Arc::clone(stroke.get_or_insert_with(|| {
                        Arc::new(crate::brush_preview::prepare_stroke(
                            preset,
                            self.brush_library.shape_library_mut(),
                            &self.pattern_library,
                        ))
                    }));
                    let media = mem_images::put_preview(
                        &format!("{slot}/{}", preset.id),
                        LIST_W,
                        LIST_H,
                        move || crate::brush_preview::render_stroke(&preview, LIST_W, LIST_H, tint),
                    );
                    self.brush_preview_cache.insert(h, media.clone());
                    media
                };
                urls.insert(preset.id.clone(), url);
            }
        }
        self.brush_preview_urls = next_urls;
        self.brush_active_preview_urls = next_active_urls;

        let shape_ids: Vec<String> = self
            .brush_library
            .shape_library()
            .shapes()
            .iter()
            .map(|s| s.id.clone())
            .collect();
        let mut next_tips = HashMap::with_capacity(shape_ids.len());
        for sid in &shape_ids {
            let mut key_hash: u64 = 0x71E9_2341_ABCD_5511;
            for b in sid.as_bytes() {
                key_hash ^= *b as u64;
                key_hash = key_hash.wrapping_mul(0x0000_0100_0000_01B3);
            }
            for b in color.to_le_bytes() {
                key_hash ^= b as u64;
                key_hash = key_hash.wrapping_mul(0x0000_0100_0000_01B3);
            }
            let url = if let Some(cached) = self
                .brush_preview_cache
                .get(&key_hash)
                .filter(|m| mem_images::has_url(&m.url))
            {
                cached.clone()
            } else {
                let asset = self
                    .brush_library
                    .shape_library_mut()
                    .tip_asset(sid, Some(128))
                    .ok()
                    .cloned();
                let slot = format!("brush_tip/{sid}");
                let id = sid.clone();
                let media = mem_images::put_preview(&slot, TIP_SIZE, TIP_SIZE, move || {
                    crate::brush_preview::render_tip(asset.as_deref(), &id, TIP_SIZE, color)
                });
                self.brush_preview_cache.insert(key_hash, media.clone());
                media
            };
            next_tips.insert(sid.clone(), url);
        }
        self.brush_tip_preview_urls = next_tips;

        // Refresh live large preview & is_modified flag on brush_editor_draft
        let draft_preset = brush_preset_from_info(&self.brush_editor_draft);
        let dh = crate::brush_preview::brush_preview_hash(&draft_preset, DRAFT_W, DRAFT_H, color);
        let draft_url = if let Some(cached) = self
            .brush_preview_cache
            .get(&dh)
            .filter(|m| mem_images::has_url(&m.url))
        {
            cached.clone()
        } else {
            let preview = crate::brush_preview::prepare_stroke(
                &draft_preset,
                self.brush_library.shape_library_mut(),
                &self.pattern_library,
            );
            let media =
                mem_images::put_preview("brush_draft_preview", DRAFT_W, DRAFT_H, move || {
                    crate::brush_preview::render_stroke(&preview, DRAFT_W, DRAFT_H, color)
                });
            self.brush_preview_cache.insert(dh, media.clone());
            media
        };
        self.brush_editor_draft.preview_url = draft_url;
        if let Some(active) = self
            .brush_active_preview_urls
            .get(&self.brush_editor_draft.id)
        {
            self.brush_editor_draft.active_preview_url = active.clone();
        }
        self.brush_editor_draft.is_modified =
            self.compute_draft_is_modified(&self.brush_editor_draft);
        self.refresh_brush_pattern_previews();
    }

    pub fn refresh_brush_pattern_previews(&mut self) {
        Self::register_pattern_previews(
            &self.pattern_library,
            &mut self.brush_pattern_preview_urls,
        );
    }

    fn register_pattern_previews(
        library: &BrushPatternLibrary,
        urls: &mut HashMap<String, bern::media::MediaSource>,
    ) {
        for def in library.definitions() {
            if !urls.contains_key(&def.id) {
                #[cfg(not(target_family = "wasm"))]
                if !def.is_builtin {
                    use misa_rin_formats::pattern_library::PATTERN_PREVIEW_SIZE as SIZE;
                    if let Some(asset) = library.asset(&def.id) {
                        let media = mem_images::put_preview(
                            &format!("pattern/{}", def.id),
                            SIZE,
                            SIZE,
                            move || asset.raster().map(|r| r.preview_rgba()).unwrap_or_default(),
                        );
                        urls.insert(def.id.clone(), media);
                    }
                    continue;
                }
                if let Some(data_url) = library.pattern_preview_data_url(&def.id) {
                    urls.insert(def.id.clone(), bern::media::MediaSource::new(data_url));
                }
            }
        }
    }

    /// Update a single brush dynamics curve channel on `brush_editor_draft` (all 11 channels)
    /// and refresh the live draft preview & `is_modified` state.
    pub fn set_brush_draft_curve_channel_curve(&mut self, channel: &str, curve: &str) -> bool {
        let trimmed = curve.trim();
        let c = if trimmed.is_empty() {
            "0,0;1,1;".to_string()
        } else {
            trimmed.to_string()
        };
        let d = &mut self.brush_editor_draft;
        match channel.trim() {
            "size" => d.size_curve = c,
            "opacity" => d.opacity_curve = c,
            "flow" => d.flow_curve = c,
            "softness" => d.softness_curve = c,
            "rotation" => d.rotation_curve = c,
            "ratio" => d.ratio_curve = c,
            "spacing" => d.spacing_curve = c,
            "scatter" => d.scatter_curve = c,
            "hue" => d.hue_curve = c,
            "saturation" => d.saturation_curve = c,
            "value" => d.value_curve = c,
            _ => return false,
        }
        self.refresh_brush_previews();
        true
    }

    /// Re-center the symmetry ruler axis on the active document's center.
    pub fn reset_symmetry_axis_to_active_doc(&mut self) {
        let (w, h) = {
            let doc = self.active_doc();
            (doc.width.max(1) as f64, doc.height.max(1) as f64)
        };
        self.symmetry.axis_x = w * 0.5;
        self.symmetry.axis_y = h * 0.5;
    }

    pub fn compute_draft_is_modified(&self, draft: &BrushPresetInfo) -> bool {
        let Some(saved) = self
            .brush_library
            .presets()
            .iter()
            .find(|p| p.id == draft.id)
        else {
            return true;
        };
        let locale = self.effective_locale_tag();
        let mut draft_preset = brush_preset_from_info(draft);
        if self.brush_library.is_name_localized(saved, locale)
            && draft.name == self.brush_library.display_name_for(saved, locale)
        {
            draft_preset.name = saved.name.clone();
        }
        let base_or_saved = self.brush_library.base_preset(&draft.id).unwrap_or(saved);
        !draft_preset.is_same_as(base_or_saved) || !draft_preset.is_same_as(saved)
    }

    pub fn sync_pack_brush_localizations(&mut self) {
        self.brush_library.clear_pack_localizations();
        for (pack_id, table) in self.plugins.collect_pack_brush_localizations() {
            self.brush_library.set_pack_localizations(&pack_id, table);
        }
    }

    pub fn refresh_for_locale_change(&mut self) {
        self.palette_revision += 1;
        let locale = self.effective_locale_tag();
        self.plugins.set_locale(locale);
        self.sync_pack_brush_localizations();

        let draft_id = self.brush_editor_draft.id.clone();
        if !self.brush_editor_draft.is_modified {
            self.sync_brush_editor_draft_from_id(&draft_id);
        } else {
            self.refresh_brush_previews();
        }

        self.bedrock_state.animations = self.bedrock_host.animation_infos_localized(locale);
        self.rebuild_filtered_bedrock_animations();

        self.anime_pose_state.poses = crate::anime_pose_host::builtin_pose_infos_localized(locale);
        self.anime_pose_state.hand_presets =
            crate::anime_pose_host::builtin_hand_pose_infos_localized(locale);
        self.anime_pose_state.bust_presets =
            crate::anime_pose_host::builtin_bust_preset_infos_localized(locale);
        self.anime_pose_host
            .sync_body_morphs_to_state(&mut self.anime_pose_state, locale);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, locale);
        if !self.anime_pose_state.is_custom_pose {
            self.anime_pose_state.pose_label = crate::anime_pose_host::anime_pose_label_localized(
                &self.anime_pose_state.pose_id,
                locale,
            );
        }
        self.anime_pose_state.sun_time_label =
            crate::anime_pose_host::format_sun_time_label_localized(
                self.anime_pose_state.sun_time_hours,
                locale,
            );

        for card in &mut self.floating_cards {
            for act in &mut card.actions {
                act.label = crate::i18n::floating_card_action_label(&act.id, &act.label, locale);
            }
            if card.plugin_id == "minecraft-bedrock-3d" {
                if let Some(scene) = self.bedrock_scenes.get(&card.id) {
                    card.title = match scene.model_kind {
                        BedrockModelKind::Steve => {
                            crate::i18n::bedrock_model_title("steve", locale).to_string()
                        }
                        BedrockModelKind::Alex => {
                            crate::i18n::bedrock_model_title("alex", locale).to_string()
                        }
                        BedrockModelKind::Cube => {
                            crate::i18n::bedrock_model_title("cube", locale).to_string()
                        }
                        BedrockModelKind::Custom => scene.model_name.clone(),
                    };
                    card.subtitle = if scene.animation_name.trim().is_empty() {
                        crate::i18n::bedrock_no_animation_label(locale).to_string()
                    } else {
                        crate::bedrock_host::resolve_bedrock_animation_display_name_localized(
                            &scene.animation_name,
                            locale,
                        )
                        .0
                    };
                }
            } else if card.plugin_id == ANIME_POSE_PLUGIN_ID {
                card.title = crate::i18n::anime_pose_card_title(locale).to_string();
                card.subtitle = self.anime_pose_state.pose_label.clone();
            }
        }
        self.refresh_handref_for_locale(locale);
    }

    pub fn brush_preset_to_info_localized(&self, p: &BrushPreset) -> BrushPresetInfo {
        let locale = self.effective_locale_tag();
        let is_builtin = self.brush_library.is_built_in(&p.id);
        let mut info = brush_preset_to_info(p, is_builtin);
        info.name = self.brush_library.display_name_for(p, locale);
        if let Some(pack_id) = p.pack_id.as_deref() {
            if let Some(localized_pack) = self.plugins.localized_pack_title(pack_id, locale) {
                info.pack_name = localized_pack;
            }
        }
        info.is_modified = self.brush_library.is_preset_modified(&p.id);
        if let Some(url) = self.brush_preview_urls.get(&p.id) {
            info.preview_url = url.clone();
        }
        if let Some(active_url) = self.brush_active_preview_urls.get(&p.id) {
            info.active_preview_url = active_url.clone();
        }
        info
    }

    pub fn sync_brush_editor_draft_from_id(&mut self, brush_id: &str) {
        if let Some(preset) = self
            .brush_library
            .presets()
            .iter()
            .find(|p| p.id == brush_id)
            .cloned()
        {
            let mut info = self.brush_preset_to_info_localized(&preset);
            info.is_modified = self.brush_library.is_preset_modified(&preset.id);
            self.brush_editor_draft = info;
            self.refresh_brush_previews();
        }
    }

    pub fn localized_palette_cards(&self) -> Vec<PaletteCardInfo> {
        self.palette_cards
            .iter()
            .map(|card| self.localized_palette_card(card))
            .collect()
    }

    pub(crate) fn localized_palette_card(&self, card: &PaletteCardInfo) -> PaletteCardInfo {
        let locale = self.effective_locale_tag();
        let mut cloned = card.clone();
        let pack_id = card.pack_id.trim();
        let sub_key = palette_card_pack_sub_key(&card.id, pack_id);
        let mut table = None;
        if card.is_builtin {
            cloned.name = crate::i18n::builtin_palette_card_name(&card.id, &card.name, locale);
            if matches!(
                card.id.as_str(),
                "builtin_basic" | "builtin_skin" | "builtin_cel_rgb"
            ) {
                for (idx, sw) in cloned.swatches.iter_mut().enumerate() {
                    sw.name =
                        crate::i18n::builtin_palette_swatch_name(&card.id, idx, &sw.name, locale);
                }
            }
        } else if !pack_id.is_empty() {
            if let Some(title) = self
                .plugins
                .localized_pack_palette_title(pack_id, sub_key, locale)
            {
                cloned.name = title;
            }
            table = self.plugins.palette_localizations(pack_id);
        }
        crate::palette_groups::populate(card, &mut cloned, table, sub_key, locale);
        cloned
    }

    pub fn active_doc(&self) -> &LiveDocument {
        &self.documents[self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1))]
    }

    pub fn active_doc_mut(&mut self) -> &mut LiveDocument {
        let idx = self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1));
        &mut self.documents[idx]
    }

    /// O(1) check whether any dynamic canvas overlay is active (selection, visible perspective
    /// guide, free transform, curve pen, shape preview, text preview, or text hover highlight).
    #[inline]
    pub fn has_active_overlay(&self) -> bool {
        let doc = self.active_doc();
        if doc.has_active_document_overlay() {
            return true;
        }
        if self.active_tool == CanvasTool::Text {
            if self.text_tool.session_active {
                return true;
            }
            if let Some(id) = self.hover_text_layer_id.as_deref() {
                if doc
                    .layers
                    .iter()
                    .any(|l| l.id == id && l.visible && !l.locked && l.text.is_some())
                {
                    return true;
                }
            }
        }
        false
    }

    /// O(1) check whether the continuous spray splatter tool is currently held down.
    #[inline]
    /// Build brush/tool fidelity metadata for action stroke recording.
    pub(crate) fn build_stroke_record_meta(
        &self,
        tool: &CanvasTool,
        override_smoothing_zero: bool,
    ) -> crate::actions::StrokeRecordMeta {
        let mut meta = crate::actions::StrokeRecordMeta::default();
        match tool {
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::CurvePen
            | CanvasTool::PerspectivePen => {
                meta.brush_id = Some(self.brush_library.selected_id().to_string());
                if override_smoothing_zero {
                    meta.stabilizer_strength = Some(0.0);
                    meta.streamline_strength = Some(0.0);
                } else {
                    meta.stabilizer_strength = Some(self.prefs.stroke_stabilizer_strength);
                    meta.stabilizer_curve = Some(StrokeStabilizer::CURVE_VERSION);
                    meta.streamline_strength = Some(if self.appearance_tuning.feature_streamline {
                        self.prefs.streamline_strength
                    } else {
                        0.0
                    });
                }
            }
            CanvasTool::Spray => {
                meta.spray_mode = Some(
                    match self.prefs.spray_mode {
                        PrefSprayMode::Smudge => "smudge",
                        PrefSprayMode::Splatter => "splatter",
                    }
                    .to_string(),
                );
            }
            CanvasTool::Smudge => {
                meta.smudge_strength = Some(self.prefs.smudge_strength);
                meta.smudge_softness = Some(self.prefs.smudge_softness);
            }
            CanvasTool::Liquify => {
                meta.liquify_strength = Some(self.prefs.liquify_strength);
                meta.liquify_softness = Some(self.prefs.liquify_softness);
                meta.liquify_mix = Some(self.prefs.liquify_mix);
            }
            _ => {}
        }
        meta
    }

    pub(crate) fn stroke_color_opacity(color_argb: u32) -> f64 {
        let a = (color_argb >> 24) & 0xFF;
        if a == 0 {
            1.0
        } else {
            (a as f64 / 255.0).clamp(0.0, 1.0)
        }
    }

    pub(crate) fn points_to_compact_json(pts: &[Point2]) -> String {
        let arr: Vec<[f64; 2]> = pts
            .iter()
            .map(|p| [(p.x * 100.0).round() / 100.0, (p.y * 100.0).round() / 100.0])
            .collect();
        serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn is_spraying(&self) -> bool {
        self.active_doc()
            .active_stroke
            .as_ref()
            .is_some_and(|s| s.spray_active)
    }

    pub fn active_brush_preset(&self) -> BrushPreset {
        let sel = self.brush_library.selected_id();
        self.brush_library
            .presets()
            .iter()
            .find(|p| p.id == sel)
            .cloned()
            .unwrap_or_default()
    }

    /// Active brush preset merged with the user's global `pen_antialias_level`.
    pub fn effective_brush_preset(&self) -> BrushPreset {
        let mut preset = self.active_brush_preset();
        preset.antialias_level = self.prefs.pen_antialias_level.clamp(0, 9) as i32;
        preset
    }

    /// Zero-allocation `Copy` brush rasterization parameters for hot pointer paths (`POINTER_MOVE`).
    pub fn effective_brush_draw_params(&self) -> BrushDrawParams {
        let sel = self.brush_library.selected_id();
        let aa = self.prefs.pen_antialias_level.clamp(0, 9) as u32;
        if let Some(preset) = self.brush_library.presets().iter().find(|p| p.id == sel) {
            BrushDrawParams::from_preset_with_aa(preset, aa)
        } else {
            let def = BrushPreset::default();
            BrushDrawParams::from_preset_with_aa(&def, aa)
        }
    }

    /// Return whether an active interactive stroke or drag is currently suspending background
    /// thumbnail work.
    pub fn is_stroke_active(&self) -> bool {
        self.thumb_debouncer.is_stroke_active()
    }

    /// Returns true only when an active freehand paint / selection-pen stroke is
    /// in progress (excluding brush resize, free transform, perspective/3D drags,
    /// eyedropper, and preview-based shape/selection/vector/curve/text tools).
    pub fn is_freehand_stroke_active(&self) -> bool {
        self.brush_resize.is_none()
            && self.scene3d_camera_drag.is_none()
            && self.scene3d_gizmo_drag.is_none()
            && self
                .active_doc()
                .free_transform
                .as_ref()
                .is_none_or(|ft| ft.state.active_handle().is_none())
            && self.active_doc().perspective.active_handle().is_none()
            && self
                .active_doc()
                .active_stroke
                .as_ref()
                .is_some_and(|s| s.is_freehand_paint)
    }

    /// Stable string identifier for `CanvasTool` exported in `overlay_json`.
    pub fn active_tool_id(tool: &CanvasTool) -> &'static str {
        match tool {
            CanvasTool::LayerAdjust => "layer_adjust",
            CanvasTool::Pen => "pen",
            CanvasTool::PerspectivePen => "perspective_pen",
            CanvasTool::Spray => "spray",
            CanvasTool::Smudge => "smudge",
            CanvasTool::Liquify => "liquify",
            CanvasTool::CurvePen => "curve_pen",
            CanvasTool::VectorPen => "vector_pen",
            CanvasTool::Shape => "shape",
            CanvasTool::Eraser => "eraser",
            CanvasTool::Bucket => "bucket",
            CanvasTool::MagicWand => "magic_wand",
            CanvasTool::Eyedropper => "eyedropper",
            CanvasTool::Selection => "selection",
            CanvasTool::SelectionPen => "selection_pen",
            CanvasTool::Text => "text",
            CanvasTool::Hand => "hand",
            CanvasTool::Rotate => "rotate",
        }
    }

    /// Semi-transparent `#8A2BE2` selection mask fill alpha matching MisaRin1:
    /// - Magic wand: `0x55 / 255` (~33.3%)
    /// - Selection pen: `0x33 / 255` (20.0%)
    /// - Other tools: `0.0` (marching ants only)
    pub fn selection_fill_alpha(tool: &CanvasTool) -> f64 {
        match tool {
            CanvasTool::MagicWand => 85.0 / 255.0,
            CanvasTool::SelectionPen => 51.0 / 255.0,
            _ => 0.0,
        }
    }

    /// Cursor style hint exported in `overlay_json` so native canvases only draw brush circles
    /// for brush-type tools and show native/tool-specific cursors for non-brush tools.
    pub fn cursor_kind_id(tool: &CanvasTool, free_transform_active: bool) -> &'static str {
        if free_transform_active {
            return "crosshair";
        }
        match tool {
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::Spray
            | CanvasTool::Smudge
            | CanvasTool::Liquify
            | CanvasTool::SelectionPen => "brush",
            CanvasTool::Hand | CanvasTool::LayerAdjust => "hand",
            CanvasTool::Rotate => "rotate",
            CanvasTool::Eyedropper => "eyedropper",
            CanvasTool::Bucket => "bucket",
            CanvasTool::MagicWand => "wand",
            CanvasTool::Text => "text",
            CanvasTool::Selection
            | CanvasTool::Shape
            | CanvasTool::PerspectivePen
            | CanvasTool::CurvePen
            | CanvasTool::VectorPen => "crosshair",
        }
    }

    /// Bind a `Weak<Mutex<CoreState>>` handle so background debounced thumbnail and latest-wins
    /// preview workers can write results back into this `CoreState` instance safely.
    pub fn attach_self_weak(&self, weak: Weak<Mutex<CoreState>>) {
        self.thumb_debouncer.attach_core(weak.clone());
        self.bedrock_worker.attach_core(weak.clone());
        self.bedrock_bake_worker.attach_core(weak.clone());
        self.cube3d_worker.attach_core(weak.clone());
        self.anime_pose_worker.attach_core(weak.clone());
        self.handref_worker.attach_core(weak.clone());
        self.filter_worker.attach_core(weak);
    }

    /// Schedule a 500ms debounced background disk write for preferences & companion tuning.
    pub fn save_preferences_best_effort(&self) {
        enqueue_preferences_save(
            self.preferences_path.clone(),
            self.prefs.clone(),
            self.appearance_tuning.clone(),
        );
    }

    /// Synchronously flush any pending debounced preferences write to disk (used on drop / save / reset).
    pub fn flush_preferences_sync(&self) {
        flush_preferences_for_path(&self.preferences_path);
    }

    /// Capture a rollback snapshot when entering Preferences if one is not already active.
    pub(crate) fn capture_preferences_snapshot_if_none(&mut self) {
        if self.preferences_snapshot.is_none() {
            self.preferences_snapshot = Some(PreferencesSnapshot {
                prefs: self.prefs.clone(),
                appearance_tuning: self.appearance_tuning.clone(),
                shortcut_profile: self.shortcut_profile.clone(),
                perf_overlay_enabled: self.prefs.show_fps_overlay,
            });
        }
    }

    /// Append a sanitized stylus diagnostic log entry (max 256 chars, capped at 64 entries).
    pub(crate) fn push_stylus_diagnostic(&mut self, raw_entry: &str) -> bool {
        const MAX_STYLUS_DIAG_ENTRIES: usize = 64;
        const MAX_STYLUS_DIAG_CHARS: usize = 256;

        let trimmed = raw_entry.trim();
        if trimmed.is_empty() {
            return false;
        }
        let mut normalized = String::with_capacity(trimmed.len().min(MAX_STYLUS_DIAG_CHARS));
        let mut char_count = 0usize;
        for ch in trimmed.chars() {
            if char_count >= MAX_STYLUS_DIAG_CHARS {
                break;
            }
            if matches!(ch, '\r' | '\n') {
                normalized.push(' ');
            } else {
                normalized.push(ch);
            }
            char_count += 1;
        }
        let entry = normalized.trim().to_string();
        if entry.is_empty() {
            return false;
        }
        self.stylus_diagnostics_log.push(entry);
        if self.stylus_diagnostics_log.len() > MAX_STYLUS_DIAG_ENTRIES {
            let overflow = self.stylus_diagnostics_log.len() - MAX_STYLUS_DIAG_ENTRIES;
            self.stylus_diagnostics_log.drain(0..overflow);
        }
        true
    }

    /// Schedule an asynchronous 180ms debounced layer & navigator thumbnail refresh.
    pub fn schedule_thumbnail_refresh(&self) {
        if self.actions.is_replaying {
            return;
        }
        self.thumb_debouncer.schedule();
    }

    /// Synchronously flush pending layer & navigator thumbnails on single-threaded WASM.
    #[cfg(target_family = "wasm")]
    pub(crate) fn flush_pending_thumbnails_sync(&mut self) -> bool {
        if !self.thumb_debouncer.take_pending() {
            return false;
        }
        if self.thumb_debouncer.is_stroke_active()
            || self.active_doc().active_stroke.is_some()
            || self.active_doc().layer_adjust_preview.is_some()
            || self
                .active_doc()
                .filter_backup
                .as_ref()
                .is_some_and(|b| b.session.is_preview_pending)
        {
            self.thumb_debouncer.mark_pending();
            return false;
        }
        let doc = self.active_doc_mut();
        let doc_id = doc.id.clone();
        let w = doc.width;
        let h = doc.height;
        let mut updated = false;
        for layer in &mut doc.layers {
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
                updated = true;
            }
        }
        let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if doc.composite_dirty
            || doc.dirty_rect.is_some()
            || doc.composite_cache_rgba.len() < required
        {
            doc.ensure_composite_cache_rgba();
        }
        if doc.composite_cache_rgba.len() >= required && w > 0 && h > 0 {
            let (raw_w, raw_h, raw_rgba) =
                sample_rgba_raw_nearest(&doc.composite_cache_rgba, w, h, NAV_THUMB_MAX_SIDE);
            let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                &raw_rgba,
                raw_w,
                raw_h,
                NAV_THUMB_MAX_SIDE,
                NAV_THUMB_CHECKER_CELL,
            );
            doc.navigator_thumbnail_url = mem_images::put_pixel_thumbnail(
                &format!("navigator/{doc_id}"),
                &raw_rgba,
                raw_w,
                raw_h,
                &fb_rgba,
                fb_w,
                fb_h,
            );
            updated = true;
        }
        updated
    }

    /// Rebuild cached runtime palette JSON whenever `use_system_dynamic_color` or `dark_brightness` changes.
    pub fn refresh_runtime_palette_cache(&mut self) {
        let b = self.appearance_tuning.dark_brightness;
        if self.appearance_tuning.use_system_dynamic_color {
            self.cached_runtime_palette_brightness = b;
            self.cached_runtime_palette_json.clear();
            return;
        }
        if (self.cached_runtime_palette_brightness - b).abs() > 1e-9
            || self.cached_runtime_palette_json.is_empty()
        {
            self.cached_runtime_palette_brightness = b;
            self.cached_runtime_palette_json = resolve_runtime_palette_json(false, b);
        }
    }

    /// Return the active `WindowSet(palette:)` JSON for the current appearance preferences.
    pub fn effective_runtime_palette_json(&self) -> String {
        if self.appearance_tuning.use_system_dynamic_color {
            return String::new();
        }
        if (self.cached_runtime_palette_brightness - self.appearance_tuning.dark_brightness).abs()
            <= 1e-9
            && !self.cached_runtime_palette_json.is_empty()
        {
            self.cached_runtime_palette_json.clone()
        } else {
            resolve_runtime_palette_json(false, self.appearance_tuning.dark_brightness)
        }
    }

    pub fn push_recent_color(&mut self, argb: u32) {
        self.last_recent_drag_push = None;
        self.recent_colors_argb.retain(|&c| c != argb);
        self.recent_colors_argb.insert(0, argb);
        self.recent_colors_argb.truncate(24);
    }

    /// Update recent colors during continuous HSV slider / wheel drags without flooding
    /// `recent_colors_argb` with intermediate drag frames: consecutive updates within 600ms
    /// replace slot 0 in place instead of pushing every frame and evicting prior swatches.
    pub fn push_recent_color_drag(&mut self, argb: u32) {
        let now = MonotonicInstant::now();
        if self.recent_colors_argb.first().copied() == Some(argb) {
            self.last_recent_drag_push = Some(now);
            return;
        }
        let within_drag_window = self
            .last_recent_drag_push
            .map(|t| now.duration_since(t) <= Duration::from_millis(600))
            .unwrap_or(false);
        self.last_recent_drag_push = Some(now);
        if within_drag_window && !self.recent_colors_argb.is_empty() {
            self.recent_colors_argb[0] = argb;
            let mut i = 1;
            while i < self.recent_colors_argb.len() {
                if self.recent_colors_argb[i] == argb {
                    self.recent_colors_argb.remove(i);
                } else {
                    i += 1;
                }
            }
        } else {
            self.recent_colors_argb.retain(|&c| c != argb);
            self.recent_colors_argb.insert(0, argb);
            self.recent_colors_argb.truncate(24);
        }
    }

    /// Update primary color without triggering text preview rebuild (internal helper when loading text layer).
    fn set_primary_color_quiet(&mut self, argb: u32) {
        self.prefs.primary_color = argb;
        let (h, s, v) = rgb_to_hsv_f64(
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
        );
        if s > 1e-4 && v > 1e-4 {
            self.primary_hue_deg = h;
        }
        self.push_recent_color(argb);
        self.save_preferences_best_effort();
    }

    pub fn set_primary_color(&mut self, argb: u32) {
        if self.text_tool.session_active && self.prefs.primary_color != argb {
            self.flush_pending_text_draft_transaction();
            let snap = self.capture_text_draft_snapshot();
            self.text_editor.push_undo_snapshot(snap);
        }
        self.set_primary_color_quiet(argb);
        if self.text_tool.session_active {
            self.rebuild_active_text_preview();
        }
    }

    /// Preview-update the primary color (e.g. while dragging the eyedropper over a reference image)
    /// without recording it into `recent_colors_argb` or flushing preferences to disk.
    pub fn set_primary_color_preview(&mut self, argb: u32) -> bool {
        let changed = self.prefs.primary_color != argb;
        self.prefs.primary_color = argb;
        let (h, s, v) = rgb_to_hsv_f64(
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
        );
        if s > 1e-4 && v > 1e-4 {
            self.primary_hue_deg = h;
        }
        if changed {
            if self.text_tool.session_active {
                self.rebuild_active_text_preview();
            }
            self.bridge_mutated = true;
        }
        changed
    }

    /// Resolve a reference image card by `card_id` (or fall back to `active_reference_id` when empty).
    pub fn resolve_reference_card(&self, card_id: &str) -> Option<&LiveReferenceCard> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return None;
        }
        self.reference_cards.iter().find(|c| c.id == target_id)
    }

    /// Mutably resolve a reference image card by `card_id` (or fall back to `active_reference_id` when empty).
    pub fn resolve_reference_card_mut(&mut self, card_id: &str) -> Option<&mut LiveReferenceCard> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.clone()
        } else {
            card_id.to_string()
        };
        if target_id.is_empty() {
            return None;
        }
        self.reference_cards.iter_mut().find(|c| c.id == target_id)
    }

    /// Synchronize the lock-free `HAS_LIVE_CANVAS_REF` bridge flag so pixel edits only bump
    /// `REF_BRIDGE_REVISION` when at least one live canvas-linked reference card is active.
    pub fn sync_live_canvas_ref_flag(&self) {
        let has_live = self.reference_cards.iter().any(|c| {
            c.source_doc_id
                .as_deref()
                .is_some_and(|doc_id| self.documents.iter().any(|d| d.id == doc_id))
        });
        crate::native_bridge::set_has_live_canvas_ref(has_live);
    }

    /// Resolve a reference image card's effective pixel dimensions (live source document dims if linked).
    pub fn resolve_reference_card_dims(&self, card_id: &str) -> Option<(u32, u32)> {
        let card = self.resolve_reference_card(card_id)?;
        if let Some(doc_id) = card.source_doc_id.as_deref() {
            if let Some(doc) = self.documents.iter().find(|d| d.id == doc_id) {
                return Some((doc.width, doc.height));
            }
        }
        Some((card.img_width, card.img_height))
    }

    /// Copy straight RGBA8 pixels for a reference card into `out_buf`.
    /// When the card is live-linked to an open source document, reads directly from the document's
    /// up-to-date composite cache with zero PNG encoding or redundant full-buffer clones.
    pub fn copy_reference_card_rgba_into(
        &mut self,
        card_id: &str,
        out_buf: &mut [u8],
    ) -> Result<(u32, u32, usize), (u32, u32, usize)> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return Ok((0, 0, 0));
        }
        let Some(card_idx) = self.reference_cards.iter().position(|c| c.id == target_id) else {
            return Ok((0, 0, 0));
        };
        let live_doc_idx = self.reference_cards[card_idx]
            .source_doc_id
            .as_deref()
            .and_then(|doc_id| self.documents.iter().position(|d| d.id == doc_id));

        if let Some(doc_idx) = live_doc_idx {
            let doc = &mut self.documents[doc_idx];
            let w = doc.width;
            let h = doc.height;
            let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
            if required == 0 {
                return Ok((0, 0, 0));
            }
            if out_buf.len() < required {
                return Err((w, h, required));
            }
            let written = doc.write_composite_rgba_into(&mut out_buf[..required], false);
            self.reference_cards[card_idx].img_width = w;
            self.reference_cards[card_idx].img_height = h;
            return Ok((w, h, written));
        }

        let card = &self.reference_cards[card_idx];
        let w = card.img_width;
        let h = card.img_height;
        let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if required == 0 || card.rgba.len() < required {
            return Ok((0, 0, 0));
        }
        if out_buf.len() < required {
            return Err((w, h, required));
        }
        out_buf[..required].copy_from_slice(&card.rgba[..required]);
        Ok((w, h, required))
    }

    /// Read straight RGBA8 pixels for a reference card into an owned `Vec<u8>`.
    pub fn read_reference_card_rgba_vec(&mut self, card_id: &str) -> Option<(u32, u32, Vec<u8>)> {
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return None;
        }
        let card_idx = self
            .reference_cards
            .iter()
            .position(|c| c.id == target_id)?;
        let live_doc_idx = self.reference_cards[card_idx]
            .source_doc_id
            .as_deref()
            .and_then(|doc_id| self.documents.iter().position(|d| d.id == doc_id));

        if let Some(doc_idx) = live_doc_idx {
            let doc = &mut self.documents[doc_idx];
            let w = doc.width;
            let h = doc.height;
            if w == 0 || h == 0 {
                return None;
            }
            let rgba = doc.ensure_composite_rgba(false);
            self.reference_cards[card_idx].img_width = w;
            self.reference_cards[card_idx].img_height = h;
            return Some((w, h, rgba));
        }

        let card = &self.reference_cards[card_idx];
        let w = card.img_width;
        let h = card.img_height;
        let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if required == 0 || card.rgba.len() < required {
            return None;
        }
        Some((w, h, card.rgba[..required].to_vec()))
    }

    /// Freeze any live canvas-linked reference cards pointing to `doc_id` before closing/replacing
    /// that document, persisting its last composited RGBA frame into the card so it stays intact.
    pub fn freeze_reference_cards_for_doc(&mut self, doc_id: &str) {
        let has_linked = self
            .reference_cards
            .iter()
            .any(|c| c.source_doc_id.as_deref() == Some(doc_id));
        if !has_linked {
            return;
        }
        let frozen_frame = self
            .documents
            .iter_mut()
            .find(|d| d.id == doc_id)
            .map(|doc| {
                let w = doc.width;
                let h = doc.height;
                let rgba = doc.ensure_composite_rgba(false);
                (w, h, rgba)
            });

        for card in &mut self.reference_cards {
            if card.source_doc_id.as_deref() == Some(doc_id) {
                if let Some((w, h, ref rgba)) = frozen_frame {
                    card.img_width = w;
                    card.img_height = h;
                    card.rgba = rgba.clone();
                    card.image_url =
                        mem_images::put_thumbnail(&format!("ref/{}", card.id), rgba, w, h, 512);
                }
                card.source_doc_id = None;
                card.revision = card.revision.saturating_add(1);
            }
        }
        self.sync_live_canvas_ref_flag();
        crate::native_bridge::bump_ref_revision();
    }

    /// Sample an opaque ARGB pixel (`0xFFRRGGBB`) from a reference image card at normalized `(u, v)` in `0..=1`.
    pub fn sample_reference_card_argb(&mut self, card_id: &str, u: f64, v: f64) -> Option<u32> {
        if !u.is_finite() || !v.is_finite() {
            return None;
        }
        let target_id = if card_id.is_empty() {
            self.active_reference_id.as_str()
        } else {
            card_id
        };
        if target_id.is_empty() {
            return None;
        }
        let card_idx = self
            .reference_cards
            .iter()
            .position(|c| c.id == target_id)?;
        let live_doc_idx = self.reference_cards[card_idx]
            .source_doc_id
            .as_deref()
            .and_then(|doc_id| self.documents.iter().position(|d| d.id == doc_id));

        if let Some(doc_idx) = live_doc_idx {
            let doc = &mut self.documents[doc_idx];
            if doc.width == 0 || doc.height == 0 {
                return None;
            }
            doc.ensure_composite_cache_rgba();
            let w = doc.width;
            let h = doc.height;
            let max_x = w.saturating_sub(1) as usize;
            let max_y = h.saturating_sub(1) as usize;
            let x = ((u.clamp(0.0, 1.0) * (w as f64)).floor() as usize).min(max_x);
            let y = ((v.clamp(0.0, 1.0) * (h as f64)).floor() as usize).min(max_y);
            let off = (y * w as usize + x) * 4;
            if off + 3 >= doc.composite_cache_rgba.len() {
                return None;
            }
            let r = doc.composite_cache_rgba[off] as u32;
            let g = doc.composite_cache_rgba[off + 1] as u32;
            let b = doc.composite_cache_rgba[off + 2] as u32;
            self.reference_cards[card_idx].img_width = w;
            self.reference_cards[card_idx].img_height = h;
            return Some(0xFF00_0000 | (r << 16) | (g << 8) | b);
        }

        let card = &self.reference_cards[card_idx];
        if card.img_width == 0 || card.img_height == 0 {
            return None;
        }
        let max_x = card.img_width.saturating_sub(1) as usize;
        let max_y = card.img_height.saturating_sub(1) as usize;
        let x = ((u.clamp(0.0, 1.0) * (card.img_width as f64)).floor() as usize).min(max_x);
        let y = ((v.clamp(0.0, 1.0) * (card.img_height as f64)).floor() as usize).min(max_y);
        let off = (y * card.img_width as usize + x) * 4;
        if off + 3 >= card.rgba.len() {
            return None;
        }
        let r = card.rgba[off] as u32;
        let g = card.rgba[off + 1] as u32;
        let b = card.rgba[off + 2] as u32;
        Some(0xFF00_0000 | (r << 16) | (g << 8) | b)
    }

    /// Update a reference card's viewport transform from the native viewer bridge.
    pub fn update_reference_card_view_bridge(
        &mut self,
        card_id: &str,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> bool {
        if !zoom.is_finite() || !pan_x.is_finite() || !pan_y.is_finite() {
            return false;
        }
        let clamped_zoom = zoom.clamp(REF_CARD_ZOOM_MIN, REF_CARD_ZOOM_MAX);
        let Some(card) = self.resolve_reference_card_mut(card_id) else {
            return false;
        };
        let changed = (card.zoom - clamped_zoom).abs() > 1e-6
            || (card.pan_x - pan_x).abs() > 1e-4
            || (card.pan_y - pan_y).abs() > 1e-4;
        if changed {
            card.zoom = clamped_zoom;
            card.pan_x = pan_x;
            card.pan_y = pan_y;
            self.bridge_mutated = true;
        }
        changed
    }

    /// Update primary color from continuous HSV sliders without flooding `recent_colors_argb`
    /// or re-running RGB->HSV conversion or text rasterization when the ARGB value is unchanged.
    pub fn set_primary_color_hsv_live(&mut self, h: f64, s: f64, v: f64, alpha: i64) {
        let h_norm = if h.is_finite() {
            h.rem_euclid(360.0)
        } else {
            self.primary_hue_deg
        };
        let s_clamped = if s.is_finite() {
            s.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let v_clamped = if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let a_u8 = alpha.clamp(0, 255) as u8;
        let argb = hsv_to_argb(h_norm, s_clamped, v_clamped, a_u8);
        self.primary_hue_deg = h_norm;
        let color_changed = argb != self.prefs.primary_color;
        if color_changed {
            self.prefs.primary_color = argb;
            self.push_recent_color_drag(argb);
            self.save_preferences_best_effort();
            if self.text_tool.session_active {
                self.rebuild_active_text_preview();
            }
        }
    }

    /// Update primary color directly from 120Hz native HSV color wheel interaction
    /// without blocking on disk preference serialization on every drag frame.
    pub fn set_primary_color_hsv_bridge(&mut self, h: f64, s: f64, v: f64) -> bool {
        if !h.is_finite() || !s.is_finite() || !v.is_finite() {
            return false;
        }
        let h_norm = h.rem_euclid(360.0);
        let s_clamped = s.clamp(0.0, 1.0);
        let v_clamped = v.clamp(0.0, 1.0);
        let alpha = ((self.prefs.primary_color >> 24) & 0xff).max(1) as u8;
        let argb = hsv_to_argb(h_norm, s_clamped, v_clamped, alpha);
        let hue_changed = (self.primary_hue_deg - h_norm).abs() > 1e-4;
        let color_changed = argb != self.prefs.primary_color;
        if !hue_changed && !color_changed {
            return false;
        }
        self.primary_hue_deg = h_norm;
        if color_changed {
            self.prefs.primary_color = argb;
            self.push_recent_color_drag(argb);
            if self.text_tool.session_active {
                self.rebuild_active_text_preview();
            }
        }
        self.bridge_mutated = true;
        true
    }

    // -------------------------------------------------------------------------
    // Live Manga Text Session State Machine (Photoshop-grade Canvas Editing)
    // -------------------------------------------------------------------------

    #[inline]
    pub fn is_text_editing_active(&self) -> bool {
        self.active_tool == CanvasTool::Text && self.text_tool.session_active
    }

    #[inline]
    pub fn sync_text_editing_flag(&self) {
        crate::native_bridge::sync_text_editing_flag_value(self.is_text_editing_active());
    }

    #[inline]
    pub fn active_text_drag_offset(&self) -> (f32, f32) {
        self.active_doc()
            .active_text_preview
            .as_ref()
            .map(|p| (p.drag_dx as f32, p.drag_dy as f32))
            .unwrap_or((0.0, 0.0))
    }

    pub fn current_text_data(&self) -> RinTextData {
        let max_width = if self.text_tool.is_box_mode {
            self.text_tool
                .box_width
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
        } else {
            None
        };
        let box_height = if self.text_tool.is_box_mode {
            self.text_tool
                .box_height
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
        } else {
            None
        };
        RinTextData {
            text: self.text_tool.text.clone(),
            origin_x: self.text_tool.origin_x as f32,
            origin_y: self.text_tool.origin_y as f32,
            font_size: self.text_tool.font_size.clamp(6.0, 1000.0) as f32,
            font_family: self.text_tool.font_family.clone(),
            color: self.prefs.primary_color,
            line_height: self.text_tool.line_height.clamp(0.5, 3.0) as f32,
            letter_spacing: self.text_tool.letter_spacing.clamp(-100.0, 200.0) as f32,
            max_width,
            align: text_align_to_rin(self.text_tool.align.clone()),
            orientation: text_orientation_to_rin(self.text_tool.orientation.clone()),
            antialias: self.text_tool.antialias,
            stroke_enabled: self.text_tool.stroke_enabled,
            stroke_width: self.text_tool.stroke_width.clamp(0.5, 20.0) as f32,
            stroke_color: self.text_tool.stroke_color_argb as u32,
            bold: self.text_tool.bold,
            italic: self.text_tool.italic,
            underline: self.text_tool.underline,
            strikethrough: self.text_tool.strikethrough,
            rotation_deg: normalize_rotation_deg(self.text_tool.rotation_deg) as f32,
            box_height,
        }
    }

    /// Build `RinTextData` containing live IME preedit text spliced at the active caret/selection.
    pub fn current_display_text_data(&self) -> RinTextData {
        let mut td = self.current_text_data();
        let (disp, _, _, _) = self.text_editor.display_text(&self.text_tool.text);
        td.text = disp;
        td
    }

    pub fn capture_text_draft_snapshot(&self) -> TextDraftSnapshot {
        TextDraftSnapshot {
            text: self.text_tool.text.clone(),
            cursor_byte: self.text_editor.cursor_byte,
            anchor_byte: self.text_editor.anchor_byte,
            origin_x: self.text_tool.origin_x,
            origin_y: self.text_tool.origin_y,
            font_family: self.text_tool.font_family.clone(),
            font_size: self.text_tool.font_size,
            line_height: self.text_tool.line_height,
            letter_spacing: self.text_tool.letter_spacing,
            align: self.text_tool.align.clone(),
            orientation: self.text_tool.orientation.clone(),
            antialias: self.text_tool.antialias,
            stroke_enabled: self.text_tool.stroke_enabled,
            stroke_color: self.text_tool.stroke_color_argb as u32,
            stroke_width: self.text_tool.stroke_width,
            color: self.prefs.primary_color,
            bold: self.text_tool.bold,
            italic: self.text_tool.italic,
            underline: self.text_tool.underline,
            strikethrough: self.text_tool.strikethrough,
            rotation_deg: self.text_tool.rotation_deg,
            box_width: self.text_tool.box_width,
            box_height: self.text_tool.box_height,
            is_box_mode: self.text_tool.is_box_mode,
        }
    }

    fn apply_text_draft_snapshot(&mut self, snap: TextDraftSnapshot) {
        self.text_tool.text = snap.text;
        self.text_tool.origin_x = snap.origin_x;
        self.text_tool.origin_y = snap.origin_y;
        self.text_tool.font_family = snap.font_family;
        self.text_tool.font_size = snap.font_size;
        self.text_tool.line_height = snap.line_height;
        self.text_tool.letter_spacing = snap.letter_spacing;
        self.text_tool.align = snap.align;
        self.text_tool.orientation = snap.orientation;
        self.text_tool.antialias = snap.antialias;
        self.text_tool.stroke_enabled = snap.stroke_enabled;
        self.text_tool.stroke_color_argb = snap.stroke_color as i64;
        self.text_tool.stroke_width = snap.stroke_width;
        self.text_tool.bold = snap.bold;
        self.text_tool.italic = snap.italic;
        self.text_tool.underline = snap.underline;
        self.text_tool.strikethrough = snap.strikethrough;
        self.text_tool.rotation_deg = snap.rotation_deg;
        self.text_tool.box_width = snap.box_width;
        self.text_tool.box_height = snap.box_height;
        self.text_tool.is_box_mode = snap.is_box_mode;
        self.set_primary_color_quiet(snap.color);
        self.text_editor.clear_preedit();
        self.text_editor.cursor_byte = snap.cursor_byte;
        self.text_editor.anchor_byte = snap.anchor_byte;
        self.text_editor.preferred_axis = None;
        self.text_editor.sync_bounds(&self.text_tool.text);
        self.text_editor.bump_caret_rev();
    }

    // -------------------------------------------------------------------------
    // Unified Property Drag Transactions & Cross-Layer Undo/Redo Coordinator
    // -------------------------------------------------------------------------

    /// Flush any pending continuous layer-opacity drag transaction into a single `LayerMetaDelta`.
    pub fn flush_pending_opacity_transaction(&mut self) -> bool {
        let Some(tx) = self.pending_opacity_undo.take() else {
            return false;
        };
        let limit = self.prefs.history_limit as usize;
        let Some(doc) = self.documents.iter_mut().find(|d| d.id == tx.doc_id) else {
            return false;
        };
        let mut changed_items = Vec::new();
        for item in tx.initial_items {
            if let Some(idx) = doc.layer_index(&item.layer_id) {
                if (doc.layers[idx].opacity - item.meta.opacity).abs() > 1e-6 {
                    changed_items.push(item);
                }
            }
        }
        if !changed_items.is_empty() {
            let multi = changed_items.len() > 1;
            let first_id = changed_items[0].layer_id.clone();
            doc.push_layers_meta_undo(changed_items, limit);
            if multi {
                doc.mark_changed(true);
            } else {
                doc.mark_layer_opacity_changed(&first_id, true);
            }
            doc.sync_dirty_from_revision();
            self.schedule_thumbnail_refresh();
            true
        } else {
            doc.sync_dirty_from_revision();
            false
        }
    }

    /// Flush any pending continuous perspective horizon / VP drag transaction into a single `PerspectiveDelta`.
    pub fn flush_pending_perspective_transaction(&mut self) -> bool {
        let Some(tx) = self.pending_perspective_undo.take() else {
            return false;
        };
        let limit = self.prefs.history_limit as usize;
        let Some(doc) = self.documents.iter_mut().find(|d| d.id == tx.doc_id) else {
            return false;
        };
        doc.perspective.pointer_up();
        if !perspective_guide_eq(&tx.initial_guide, &doc.perspective) {
            doc.push_perspective_undo(tx.initial_guide, limit);
            doc.mark_overlay_changed();
            true
        } else {
            doc.sync_dirty_from_revision();
            false
        }
    }

    /// Flush any pending continuous text style/rotation drag transaction into a single local `TextDraftSnapshot`.
    pub fn flush_pending_text_draft_transaction(&mut self) -> bool {
        let Some(tx) = self.pending_text_draft_undo.take() else {
            return false;
        };
        if !self.text_tool.session_active {
            return false;
        }
        let cur = self.capture_text_draft_snapshot();
        if tx.initial_snapshot != cur {
            self.text_editor.push_undo_snapshot(tx.initial_snapshot);
            true
        } else {
            false
        }
    }

    /// 消费挂起的 3D 交互渲染请求：以当前最新相机参数执行单帧无损快速光栅化并标脏前后 bbox 并集。
    pub fn flush_pending_scene3d_interactive_render(&mut self) -> bool {
        let Some((doc_id, layer_id)) = self.pending_scene3d_interactive_render.take() else {
            return false;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == doc_id) {
            doc.rerender_3d_layer_interactive(&layer_id, false)
        } else {
            false
        }
    }

    /// Flush all pending continuous property drag transactions so undo/redo or subsequent
    /// commands always observe a clean, finalized history state.
    pub fn flush_pending_property_transactions(&mut self) {
        let _ = self.flush_pending_scene3d_interactive_render();
        let _ = self.flush_pending_opacity_transaction();
        let _ = self.flush_pending_perspective_transaction();
        let _ = self.flush_pending_text_draft_transaction();
    }

    fn has_pending_changed_doc_transaction(&self, doc: &LiveDocument) -> bool {
        if let Some(tx) = self.pending_opacity_undo.as_ref() {
            if tx.doc_id == doc.id {
                for item in &tx.initial_items {
                    if let Some(idx) = doc.layer_index(&item.layer_id) {
                        if (doc.layers[idx].opacity - item.meta.opacity).abs() > 1e-6 {
                            return true;
                        }
                    }
                }
            }
        }
        if let Some(tx) = self.pending_perspective_undo.as_ref() {
            if tx.doc_id == doc.id && !perspective_guide_eq(&tx.initial_guide, &doc.perspective) {
                return true;
            }
        }
        false
    }

    fn has_pending_changed_text_transaction(&self) -> bool {
        if !self.text_tool.session_active {
            return false;
        }
        if let Some(tx) = self.pending_text_draft_undo.as_ref() {
            return tx.initial_snapshot != self.capture_text_draft_snapshot();
        }
        false
    }

    /// Cancel active modal/overlay canvas previews incompatible with whole-canvas geometry changes.
    pub fn cancel_incompatible_canvas_previews(&mut self) {
        if self.text_tool.session_active {
            let _ = self.commit_text_session();
        }
        if self.active_doc().filter_backup.is_some() {
            self.invalidate_filter_jobs();
            self.active_doc_mut().cancel_filter();
            if self.active_dialog == DialogKind::Filter {
                self.active_dialog = DialogKind::None;
            }
        }
        if self.active_doc().free_transform.is_some() {
            self.active_doc_mut().cancel_free_transform();
        }
        if self.active_doc().layer_adjust_preview.is_some() {
            let _ = self.active_doc_mut().cancel_layer_adjust_preview();
            self.active_doc_mut().active_stroke = None;
        }
    }

    /// Sync export options and auto-fit flag whenever undo/redo changes canvas pixel dimensions.
    pub fn sync_after_canvas_dimension_change(&mut self) {
        let (w, h) = {
            let doc = self.active_doc_mut();
            doc.view_auto_fitted = false;
            (doc.width as i64, doc.height as i64)
        };
        self.export_options.width = w;
        self.export_options.height = h;
    }

    /// Reset dangling interactive anchors (curve pen, Shift-line brush anchor, perspective pen preview)
    /// after history navigation so subsequent strokes never connect to undone geometry.
    pub fn reset_dangling_interaction_after_history(&mut self) {
        let doc = self.active_doc_mut();
        let had_curve = !doc.curve_pen.points().is_empty()
            || doc.curve_pen_state.anchor.is_some()
            || doc.curve_pen_state.placing_segment
            || doc.curve_pen_state.pending_end.is_some();
        let had_persp_preview = doc.perspective_pen_preview.is_some();
        doc.curve_pen.clear();
        doc.curve_pen_state = CurvePenInteractiveState::default();
        doc.last_brush_anchor = None;
        doc.perspective_pen_preview = None;
        doc.perspective.reset_lock();
        if had_curve || had_persp_preview {
            doc.mark_overlay_changed();
        }
    }

    /// Unified Undo coordinator used by `MisaRinEngine::undo`, multi-touch gestures, and `TEXT_ACTION_UNDO`.
    pub fn perform_undo(&mut self) -> bool {
        self.flush_pending_property_transactions();

        // 1. Active text editing session: perform local in-session text undo ONLY.
        if self.text_tool.session_active {
            if let Some(prev) = self.text_editor.undo_stack.pop() {
                let cur = self.capture_text_draft_snapshot();
                self.text_editor.redo_stack.push(cur);
                self.apply_text_draft_snapshot(prev);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                self.status_notice = "已撤销文本编辑".to_string();
                return true;
            }
            return false;
        }

        // 2. Active filter preview session: losslessly cancel preview without touching redo_stack.
        if self.active_doc().filter_backup.is_some() {
            self.invalidate_filter_jobs();
            self.active_doc_mut().cancel_filter();
            if self.active_dialog == DialogKind::Filter {
                self.active_dialog = DialogKind::None;
            }
            self.reset_dangling_interaction_after_history();
            self.schedule_thumbnail_refresh();
            self.status_notice = "已取消滤镜预览".to_string();
            return true;
        }

        // 3. Active free transform session: losslessly cancel transform without touching redo_stack.
        if self.active_doc().free_transform.is_some() {
            self.active_doc_mut().cancel_free_transform();
            self.reset_dangling_interaction_after_history();
            self.schedule_thumbnail_refresh();
            self.status_notice = "已取消自由变换".to_string();
            return true;
        }

        // 4. Active zero-copy layer adjust preview: commit if moved (so undo reverts the move), else cancel.
        let limit = self.prefs.history_limit as usize;
        if self.active_doc().layer_adjust_preview.is_some() {
            let moved = self
                .active_doc()
                .layer_adjust_preview
                .as_ref()
                .is_some_and(|p| p.dx != 0 || p.dy != 0);
            if moved {
                let _ = self.active_doc_mut().commit_layer_adjust_preview(limit);
            } else {
                let _ = self.active_doc_mut().cancel_layer_adjust_preview();
            }
            self.active_doc_mut().active_stroke = None;
        }

        // 5. Standard document undo.
        let old_dims = (self.active_doc().width, self.active_doc().height);
        let ok = self.active_doc_mut().undo(limit);
        if ok {
            let new_dims = (self.active_doc().width, self.active_doc().height);
            if new_dims != old_dims {
                self.sync_after_canvas_dimension_change();
            }
            self.reset_dangling_interaction_after_history();
            self.status_notice = "已撤销".to_string();
            self.capture_active_timelapse_commit(
                misa_rin_formats::timelapse::TL_FLAG_UNDO,
                None,
                Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Undo,
                    "撤销",
                    "",
                    "history:undo",
                )),
                true,
            );
            self.schedule_thumbnail_refresh();
        }
        ok
    }

    /// Unified Redo coordinator used by `MisaRinEngine::redo`, multi-touch gestures, and `TEXT_ACTION_REDO`.
    pub fn perform_redo(&mut self) -> bool {
        self.flush_pending_property_transactions();

        // 1. Active text editing session: perform local in-session text redo ONLY.
        if self.text_tool.session_active {
            if let Some(next) = self.text_editor.redo_stack.pop() {
                let cur = self.capture_text_draft_snapshot();
                self.text_editor.undo_stack.push(cur);
                self.apply_text_draft_snapshot(next);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                self.status_notice = "已重做文本编辑".to_string();
                return true;
            }
            return false;
        }

        // 2. Do not redo document history while an uncommitted filter or free transform preview is live.
        if self.active_doc().filter_backup.is_some() || self.active_doc().free_transform.is_some() {
            return false;
        }

        // 3. Active zero-copy layer adjust preview: cancel before redoing so redo_stack is preserved.
        if self.active_doc().layer_adjust_preview.is_some() {
            let _ = self.active_doc_mut().cancel_layer_adjust_preview();
            self.active_doc_mut().active_stroke = None;
        }

        // 4. Standard document redo.
        let limit = self.prefs.history_limit as usize;
        let old_dims = (self.active_doc().width, self.active_doc().height);
        let ok = self.active_doc_mut().redo(limit);
        if ok {
            let new_dims = (self.active_doc().width, self.active_doc().height);
            if new_dims != old_dims {
                self.sync_after_canvas_dimension_change();
            }
            self.reset_dangling_interaction_after_history();
            self.status_notice = "已重做".to_string();
            self.capture_active_timelapse_commit(
                misa_rin_formats::timelapse::TL_FLAG_REDO,
                None,
                Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Undo,
                    "重做",
                    "",
                    "history:redo",
                )),
                true,
            );
            self.schedule_thumbnail_refresh();
        }
        ok
    }

    /// Splice active IME preedit text into `self.text_tool.text` before commit or hard edit.
    fn commit_preedit_into_text(&mut self) -> bool {
        if !self.text_editor.has_preedit() {
            return false;
        }
        let preedit = std::mem::take(&mut self.text_editor.preedit_text);
        self.text_editor.preedit_sel_start = 0;
        self.text_editor.preedit_sel_end = 0;
        let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
        self.text_tool
            .text
            .replace_range(sel_start..sel_end, &preedit);
        let new_pos = sel_start + preedit.len();
        self.text_editor.cursor_byte = new_pos;
        self.text_editor.anchor_byte = new_pos;
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        true
    }

    /// Compact placeholder bounding box used when a new text session has empty text.
    pub fn text_placeholder_bounds(&self, pad: f64) -> Rect2D {
        if let Some(ref geom) = self.text_editor.geometry {
            let (dx, dy) = self.active_text_drag_offset();
            let corners = geom.box_corners_canvas();
            let mut left = (corners[0][0] + dx) as f64;
            let mut right = left;
            let mut top = (corners[0][1] + dy) as f64;
            let mut bottom = top;
            for c in &corners[1..] {
                left = left.min((c[0] + dx) as f64);
                right = right.max((c[0] + dx) as f64);
                top = top.min((c[1] + dy) as f64);
                bottom = bottom.max((c[1] + dy) as f64);
            }
            return Rect2D {
                left: left - pad,
                top: top - pad,
                right: right + pad,
                bottom: bottom + pad,
            };
        }
        let fs = self.text_tool.font_size.clamp(6.0, 1000.0);
        let lh = self.text_tool.line_height.clamp(0.5, 3.0);
        let (default_w, default_h) = match self.text_tool.orientation {
            TextOrientation::Horizontal => ((fs * 0.75).max(16.0), (fs * lh).max(16.0)),
            TextOrientation::Vertical => ((fs * lh).max(16.0), (fs * 1.05).max(16.0)),
        };
        let bw = if self.text_tool.is_box_mode {
            self.text_tool.box_width.unwrap_or(default_w).max(16.0)
        } else {
            default_w
        };
        let bh = if self.text_tool.is_box_mode {
            self.text_tool.box_height.unwrap_or(default_h).max(16.0)
        } else {
            default_h
        };
        Rect2D {
            left: self.text_tool.origin_x - pad,
            top: self.text_tool.origin_y - pad,
            right: self.text_tool.origin_x + bw + pad,
            bottom: self.text_tool.origin_y + bh + pad,
        }
    }

    /// Re-rasterize `text_tool` (including active IME preedit) into `active_doc.active_text_preview`
    /// and refresh `text_editor.geometry` for 1:1 WYSIWYG canvas compositing & interaction.
    pub fn rebuild_active_text_preview(&mut self) {
        if !self.text_tool.session_active {
            return;
        }
        self.text_editor.sync_bounds(&self.text_tool.text);
        let td = self.current_display_text_data();
        let editing_layer_id = self.text_tool.editing_layer_id.clone();
        let active_idx = self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1));

        let original_data = self.documents[active_idx]
            .active_text_preview
            .as_ref()
            .filter(|p| p.editing_layer_id == editing_layer_id)
            .and_then(|p| p.original_data.clone())
            .or_else(|| {
                editing_layer_id.as_deref().and_then(|id| {
                    self.documents[active_idx]
                        .layers
                        .iter()
                        .find(|l| l.id == id)
                        .and_then(|l| l.text.clone())
                })
            });

        let (bitmap, geometry) = if td.text.is_empty() {
            let geom = LiveDocument::layout_text_geometry(&mut self.text_engine, &td);
            let bmp = RenderedTextBitmap {
                width: 0,
                height: 0,
                left: td.origin_x.round() as i32,
                top: td.origin_y.round() as i32,
                baseline_y: geom.ascent,
                bounds_width: geom.box_width,
                bounds_height: geom.box_height,
                pixels: Vec::new(),
            };
            (bmp, geom)
        } else {
            match LiveDocument::rasterize_text_with_geometry(&mut self.text_engine, &td) {
                Ok((bmp, geom)) => (bmp, geom),
                Err(_) => {
                    let geom = LiveDocument::layout_text_geometry(&mut self.text_engine, &td);
                    let bmp = RenderedTextBitmap {
                        width: 0,
                        height: 0,
                        left: td.origin_x.round() as i32,
                        top: td.origin_y.round() as i32,
                        baseline_y: geom.ascent,
                        bounds_width: geom.box_width,
                        bounds_height: geom.box_height,
                        pixels: Vec::new(),
                    };
                    (bmp, geom)
                }
            }
        };

        self.text_editor.geometry = Some(geometry);
        self.documents[active_idx].set_active_text_preview(Some(ActiveTextPreview {
            editing_layer_id,
            original_data,
            bitmap,
            drag_dx: 0,
            drag_dy: 0,
            dirty_bounds: None,
        }));
        self.documents[active_idx].mark_overlay_changed();
        self.sync_text_editing_flag();
    }

    /// Ensure `text_editor.geometry` is populated whenever a session is active.
    fn ensure_text_geometry(&mut self) -> Option<TextLayoutGeometry> {
        if !self.text_tool.session_active {
            return None;
        }
        if self.text_editor.geometry.is_none() {
            let td = self.current_display_text_data();
            let geom = LiveDocument::layout_text_geometry(&mut self.text_engine, &td);
            self.text_editor.geometry = Some(geom);
        }
        self.text_editor.geometry.clone()
    }

    /// Begin live re-editing of an existing unlocked text layer (commits any previous session first
    /// and restores `td.color` into `prefs.primary_color`).
    pub fn begin_edit_text_layer(&mut self, layer_id: &str) -> Result<(), String> {
        if self.text_tool.session_active
            && self.text_tool.editing_layer_id.as_deref() != Some(layer_id)
        {
            let _ = self.commit_text_session();
        }
        let (layer_id_owned, td) = {
            let doc = self.active_doc();
            let layer = doc
                .layers
                .iter()
                .find(|l| l.id == layer_id)
                .ok_or_else(|| "未找到图层".to_string())?;
            if layer.locked {
                return Err("该文本图层已锁定，无法编辑".to_string());
            }
            let Some(ref td) = layer.text else {
                return Err("该图层不是可编辑文本图层".to_string());
            };
            (layer.id.clone(), td.clone())
        };

        self.text_tool.session_active = true;
        self.text_tool.session_seq = self.text_tool.session_seq.saturating_add(1);
        self.text_tool.editing_layer_id = Some(layer_id_owned.clone());
        self.text_tool.text = td.text.clone();
        self.text_tool.origin_x = td.origin_x as f64;
        self.text_tool.origin_y = td.origin_y as f64;
        self.text_tool.font_family = td.font_family.clone();
        self.text_tool.font_size = (td.font_size as f64).clamp(6.0, 1000.0);
        self.text_tool.line_height = (td.line_height as f64).clamp(0.5, 3.0);
        self.text_tool.letter_spacing = (td.letter_spacing as f64).clamp(-100.0, 200.0);
        self.text_tool.align = text_align_from_rin(td.align);
        self.text_tool.orientation = text_orientation_from_rin(td.orientation);
        self.text_tool.antialias = td.antialias;
        self.text_tool.stroke_enabled = td.stroke_enabled;
        self.text_tool.stroke_width = (td.stroke_width as f64).clamp(0.5, 20.0);
        self.text_tool.stroke_color_argb = td.stroke_color as i64;
        self.text_tool.bold = td.bold;
        self.text_tool.italic = td.italic;
        self.text_tool.underline = td.underline;
        self.text_tool.strikethrough = td.strikethrough;
        self.text_tool.rotation_deg = normalize_rotation_deg(td.rotation_deg as f64);
        self.text_tool.box_width = td
            .max_width
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v as f64);
        self.text_tool.box_height = td
            .box_height
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v as f64);
        self.text_tool.is_box_mode =
            self.text_tool.box_width.is_some() || self.text_tool.box_height.is_some();

        self.text_editor.reset_for_text(&self.text_tool.text, true);

        // Restore text layer's color back into the active primary color swatch.
        self.set_primary_color_quiet(td.color);

        self.hover_text_layer_id = None;
        self.active_doc_mut().selected_layer_id = layer_id_owned;
        self.active_doc_mut().invalidate_tier_cache();
        self.rebuild_active_text_preview();
        self.sync_text_editing_flag();
        Ok(())
    }

    /// Toggle active text tool between point text and area text box mode.
    pub fn toggle_text_box_mode(&mut self) -> bool {
        if self.text_tool.session_active {
            self.flush_pending_text_draft_transaction();
            let snap = self.capture_text_draft_snapshot();
            self.text_editor.push_undo_snapshot(snap);
        }
        if self.text_tool.is_box_mode {
            self.text_tool.is_box_mode = false;
            self.text_tool.box_width = None;
            self.text_tool.box_height = None;
        } else {
            let fs = self.text_tool.font_size.clamp(6.0, 1000.0);
            let (gw, gh) = self
                .text_editor
                .geometry
                .as_ref()
                .map(|g| (g.box_width as f64, g.box_height as f64))
                .unwrap_or((fs * 6.0, fs * 2.0));
            self.text_tool.is_box_mode = true;
            self.text_tool.box_width = Some(gw.max(fs * 2.0));
            self.text_tool.box_height = Some(gh.max(fs * 1.5));
        }
        if self.text_tool.session_active {
            self.rebuild_active_text_preview();
        }
        true
    }

    /// Commit the active text session onto the canvas:
    /// - Splices any active IME preedit into `text_tool.text` first so no characters are lost.
    /// - Empty text cancels silently (no layer created, no undo pushed, original layer intact).
    /// - Non-empty text pushes 1 clean Undo snapshot (capturing untouched pre-edit pixels),
    ///   commits the rasterized bitmap, ends the session, and schedules async thumbnail refresh.
    pub fn commit_text_session(&mut self) -> Result<bool, String> {
        if !self.text_tool.session_active {
            if self.active_doc().active_text_preview.is_some() {
                self.active_doc_mut().set_active_text_preview(None);
            }
            self.text_editor.geometry = None;
            self.text_editor.pointer_mode = TextPointerMode::Idle;
            self.sync_text_editing_flag();
            return Ok(false);
        }

        // Auto-merge pending IME preedit so direct commit / tool switch never drops composition text.
        let merged_preedit = self.commit_preedit_into_text();

        let edit_id_opt = self.text_tool.editing_layer_id.clone();
        let text_trimmed_empty = self.text_tool.text.trim().is_empty();
        self.text_tool.session_active = false;
        self.text_tool.editing_layer_id = None;
        self.hover_text_layer_id = None;
        self.pending_text_draft_undo = None;
        self.text_editor.reset_for_text("", false);
        self.text_editor.geometry = None;
        self.sync_text_editing_flag();

        if text_trimmed_empty {
            self.active_doc_mut().set_active_text_preview(None);
            self.active_doc_mut().mark_overlay_changed();
            return Ok(false);
        }

        let td = self.current_text_data();
        let limit = self.prefs.history_limit as usize;
        let active_idx = self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1));

        // Take preview BEFORE pushing undo so the underlying layer pixels are 100% clean pre-edit state!
        let taken_preview = self.documents[active_idx].active_text_preview.take();
        let (bitmap, drag_dx, drag_dy) = match taken_preview {
            Some(tp) if !merged_preedit && tp.bitmap.width > 0 && tp.bitmap.height > 0 => {
                (tp.bitmap, tp.drag_dx, tp.drag_dy)
            }
            _ => (
                LiveDocument::rasterize_text_bitmap(&mut self.text_engine, &td)?,
                0,
                0,
            ),
        };

        let locale = self.effective_locale_tag();
        let target_id = if let Some(edit_id) = edit_id_opt {
            if self.documents[active_idx].layer_index(&edit_id).is_some() {
                self.documents[active_idx].push_undo(limit);
                edit_id
            } else {
                let doc = &mut self.documents[active_idx];
                doc.push_undo(limit);
                let title_preview: String = td.text.chars().take(12).collect();
                let name = if title_preview.trim().is_empty() {
                    crate::i18n::text_layer_default_name(locale).to_string()
                } else {
                    crate::i18n::text_layer_titled_name(locale, &title_preview)
                };
                let layer = LiveLayer::blank(name, doc.width, doc.height);
                let id = layer.id.clone();
                let insert_at = doc
                    .selected_layer_index()
                    .map(|i| (i + 1).min(doc.layers.len()))
                    .unwrap_or(doc.layers.len());
                doc.layers.insert(insert_at, layer);
                doc.selected_layer_id = id.clone();
                doc.invalidate_tier_cache();
                id
            }
        } else {
            let doc = &mut self.documents[active_idx];
            doc.push_undo(limit);
            let title_preview: String = td.text.chars().take(12).collect();
            let name = if title_preview.trim().is_empty() {
                crate::i18n::text_layer_default_name(locale).to_string()
            } else {
                crate::i18n::text_layer_titled_name(locale, &title_preview)
            };
            let layer = LiveLayer::blank(name, doc.width, doc.height);
            let id = layer.id.clone();
            let insert_at = doc
                .selected_layer_index()
                .map(|i| (i + 1).min(doc.layers.len()))
                .unwrap_or(doc.layers.len());
            doc.layers.insert(insert_at, layer);
            doc.selected_layer_id = id.clone();
            doc.invalidate_tier_cache();
            id
        };

        let td_for_record = td.clone();
        self.documents[active_idx]
            .write_rendered_text_into_layer(&target_id, &bitmap, drag_dx, drag_dy, td)?;
        self.documents[active_idx].mark_overlay_changed();
        self.schedule_thumbnail_refresh();
        self.record_text_layer_step(&td_for_record);
        self.status_notice = "已渲染文本图层".to_string();
        Ok(true)
    }

    /// Cancel the active text session losslessly (Esc): clears `active_text_preview` so the
    /// untouched underlying layer pixels immediately reappear.
    pub fn cancel_text_session(&mut self) -> bool {
        let was_active =
            self.text_tool.session_active || self.active_doc().active_text_preview.is_some();
        self.text_tool.session_active = false;
        self.text_tool.editing_layer_id = None;
        self.text_tool.text.clear();
        self.hover_text_layer_id = None;
        self.pending_text_draft_undo = None;
        self.text_editor.reset_for_text("", false);
        self.text_editor.geometry = None;
        if self.active_doc().active_text_preview.is_some() {
            self.active_doc_mut().set_active_text_preview(None);
        }
        self.active_doc_mut().mark_overlay_changed();
        self.sync_text_editing_flag();
        was_active
    }

    // -------------------------------------------------------------------------
    // Direct Canvas Text Editing Operations (Bridge FFI & Keyboard/IME)
    // -------------------------------------------------------------------------

    /// Insert committed UTF-8 text (replaces active selection, clears IME preedit, records local undo).
    pub fn text_insert(&mut self, input: &str) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        let had_preedit = self.text_editor.has_preedit();
        if input.is_empty() && !had_preedit {
            return false;
        }
        self.flush_pending_text_draft_transaction();
        let snap = self.capture_text_draft_snapshot();
        self.text_editor.push_undo_snapshot(snap);
        self.text_editor.clear_preedit();
        let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
        self.text_tool.text.replace_range(sel_start..sel_end, input);
        let new_pos = sel_start + input.len();
        self.text_editor.cursor_byte = new_pos;
        self.text_editor.anchor_byte = new_pos;
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        self.rebuild_active_text_preview();
        self.bridge_mutated = true;
        true
    }

    /// Update IME preedit (marked text) and selection within preedit (in UTF-16 code units).
    pub fn text_set_preedit(
        &mut self,
        preedit: &str,
        sel_start_utf16: u32,
        sel_len_utf16: u32,
    ) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        if preedit.is_empty() {
            return self.text_clear_preedit();
        }
        let start_b = utf16_offset_to_utf8(preedit, sel_start_utf16 as usize);
        let end_b = utf16_offset_to_utf8(
            preedit,
            (sel_start_utf16 as usize).saturating_add(sel_len_utf16 as usize),
        );
        self.text_editor.preedit_text.clear();
        self.text_editor.preedit_text.push_str(preedit);
        self.text_editor.preedit_sel_start = start_b.min(end_b);
        self.text_editor.preedit_sel_end = start_b.max(end_b);
        self.text_editor.bump_caret_rev();
        self.rebuild_active_text_preview();
        self.bridge_mutated = true;
        true
    }

    /// Clear active IME preedit text without committing it.
    pub fn text_clear_preedit(&mut self) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        if !self.text_editor.clear_preedit() {
            return false;
        }
        self.text_editor.bump_caret_rev();
        self.rebuild_active_text_preview();
        self.bridge_mutated = true;
        true
    }

    /// Execute a cross-platform keyboard editing / navigation / style action (`TEXT_ACTION_*`).
    /// Returns `(changed, text_tool_state_changed)` so callers know whether to wake Bern UI.
    pub fn text_key_action(&mut self, action_code: u32, modifiers: u32) -> (bool, bool) {
        if !self.is_text_editing_active() {
            return (false, false);
        }
        self.text_editor.sync_bounds(&self.text_tool.text);

        let shift = (modifiers & MOD_SHIFT) != 0;
        let word_mod = (modifiers & (MOD_ALT | MOD_CTRL)) != 0;
        let cmd_mod = (modifiers & MOD_META) != 0;
        let vertical = self.text_tool.orientation == TextOrientation::Vertical;

        // Cancel: if IME preedit is active, cancel preedit ONLY without closing the text session.
        if action_code == TEXT_ACTION_CANCEL {
            if self.text_editor.has_preedit() {
                self.text_clear_preedit();
                return (true, true);
            }
            let closed = self.cancel_text_session();
            if closed {
                self.bridge_mutated = true;
            }
            return (closed, closed);
        }

        if action_code == TEXT_ACTION_COMMIT
            || (action_code == TEXT_ACTION_NEWLINE && (modifiers & (MOD_META | MOD_CTRL)) != 0)
        {
            let _ = self.commit_text_session();
            self.bridge_mutated = true;
            return (true, true);
        }

        self.flush_pending_text_draft_transaction();

        match action_code {
            // Navigation actions
            TEXT_ACTION_LEFT
            | TEXT_ACTION_RIGHT
            | TEXT_ACTION_UP
            | TEXT_ACTION_DOWN
            | TEXT_ACTION_HOME
            | TEXT_ACTION_END
            | TEXT_ACTION_DOC_START
            | TEXT_ACTION_DOC_END => {
                if self.text_editor.has_preedit() {
                    self.commit_preedit_into_text();
                    self.rebuild_active_text_preview();
                }
                let geom = self.ensure_text_geometry();
                let text = self.text_tool.text.as_str();
                let cur = self.text_editor.cursor_byte;
                let (sel_start, sel_end) = self.text_editor.selection_range(text);
                let has_sel = sel_start < sel_end;

                // Map visual arrows to inline (prev/next char) vs cross-line (prev/next line/column)
                let new_cursor = match action_code {
                    TEXT_ACTION_HOME => {
                        self.text_editor.preferred_axis = None;
                        geom.as_ref()
                            .map(|g| g.line_bounds_for_offset(cur).0)
                            .unwrap_or(0)
                    }
                    TEXT_ACTION_END => {
                        self.text_editor.preferred_axis = None;
                        geom.as_ref()
                            .map(|g| g.line_bounds_for_offset(cur).1)
                            .unwrap_or(text.len())
                    }
                    TEXT_ACTION_DOC_START => {
                        self.text_editor.preferred_axis = None;
                        0
                    }
                    TEXT_ACTION_DOC_END => {
                        self.text_editor.preferred_axis = None;
                        text.len()
                    }
                    TEXT_ACTION_LEFT if !vertical => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).0)
                                .unwrap_or(0)
                        } else if word_mod {
                            prev_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_start
                        } else {
                            prev_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_RIGHT if !vertical => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).1)
                                .unwrap_or(text.len())
                        } else if word_mod {
                            next_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_end
                        } else {
                            next_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_UP if !vertical => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            0
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, -1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            0
                        }
                    }
                    TEXT_ACTION_DOWN if !vertical => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            text.len()
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, 1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            text.len()
                        }
                    }
                    // Vertical manga text: Up/Down moves along column; Left moves to next column (+1), Right moves to previous column (-1).
                    TEXT_ACTION_UP => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).0)
                                .unwrap_or(0)
                        } else if word_mod {
                            prev_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_start
                        } else {
                            prev_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_DOWN => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).1)
                                .unwrap_or(text.len())
                        } else if word_mod {
                            next_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_end
                        } else {
                            next_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_LEFT => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            text.len()
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, 1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            text.len()
                        }
                    }
                    TEXT_ACTION_RIGHT => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            0
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, -1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            0
                        }
                    }
                    _ => cur,
                };

                let clamped =
                    TextEditorState::clamp_char_boundary(&self.text_tool.text, new_cursor);
                self.text_editor.cursor_byte = clamped;
                if !shift {
                    self.text_editor.anchor_byte = clamped;
                }
                self.text_editor.bump_caret_rev();
                self.active_doc_mut().mark_overlay_changed();
                (true, false)
            }

            TEXT_ACTION_SELECT_ALL => {
                if self.text_editor.has_preedit() {
                    self.commit_preedit_into_text();
                    self.rebuild_active_text_preview();
                }
                self.text_editor.anchor_byte = 0;
                self.text_editor.cursor_byte = self.text_tool.text.len();
                self.text_editor.preferred_axis = None;
                self.text_editor.bump_caret_rev();
                self.active_doc_mut().mark_overlay_changed();
                (true, false)
            }

            TEXT_ACTION_BACKSPACE => {
                if self.text_editor.has_preedit() {
                    self.text_clear_preedit();
                    return (true, true);
                }
                let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
                let del_start = if sel_start < sel_end {
                    sel_start
                } else if sel_start == 0 {
                    return (false, false);
                } else if cmd_mod {
                    self.ensure_text_geometry()
                        .map(|g| g.line_bounds_for_offset(sel_start).0)
                        .unwrap_or(0)
                } else if word_mod {
                    prev_word_offset(&self.text_tool.text, sel_start)
                } else {
                    prev_char_offset(&self.text_tool.text, sel_start)
                };
                if del_start >= sel_end {
                    return (false, false);
                }
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.text.replace_range(del_start..sel_end, "");
                self.text_editor.cursor_byte = del_start;
                self.text_editor.anchor_byte = del_start;
                self.text_editor.preferred_axis = None;
                self.text_editor.bump_caret_rev();
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_DELETE => {
                if self.text_editor.has_preedit() {
                    self.text_clear_preedit();
                    return (true, true);
                }
                let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
                let del_end = if sel_start < sel_end {
                    sel_end
                } else if sel_end >= self.text_tool.text.len() {
                    return (false, false);
                } else if word_mod {
                    next_word_offset(&self.text_tool.text, sel_end)
                } else {
                    next_char_offset(&self.text_tool.text, sel_end)
                };
                if del_end <= sel_start {
                    return (false, false);
                }
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.text.replace_range(sel_start..del_end, "");
                self.text_editor.cursor_byte = sel_start;
                self.text_editor.anchor_byte = sel_start;
                self.text_editor.preferred_axis = None;
                self.text_editor.bump_caret_rev();
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_NEWLINE => {
                let ok = self.text_insert("\n");
                (ok, ok)
            }

            TEXT_ACTION_TAB => {
                let ok = self.text_insert("\t");
                (ok, ok)
            }

            TEXT_ACTION_UNDO => {
                let ok = self.perform_undo();
                (ok, ok)
            }

            TEXT_ACTION_REDO => {
                let ok = self.perform_redo();
                (ok, ok)
            }

            TEXT_ACTION_TOGGLE_BOLD => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.bold = !self.text_tool.bold;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_TOGGLE_ITALIC => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.italic = !self.text_tool.italic;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_TOGGLE_UNDERLINE => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.underline = !self.text_tool.underline;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_TOGGLE_STRIKETHROUGH => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.strikethrough = !self.text_tool.strikethrough;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_INCREASE_FONT_SIZE | TEXT_ACTION_DECREASE_FONT_SIZE => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                let step = if shift { 10.0 } else { 2.0 };
                let delta = if action_code == TEXT_ACTION_INCREASE_FONT_SIZE {
                    step
                } else {
                    -step
                };
                self.text_tool.font_size = (self.text_tool.font_size + delta).clamp(6.0, 1000.0);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_INCREASE_LETTER_SPACING | TEXT_ACTION_DECREASE_LETTER_SPACING => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                let step = if shift { 5.0 } else { 1.0 };
                let delta = if action_code == TEXT_ACTION_INCREASE_LETTER_SPACING {
                    step
                } else {
                    -step
                };
                self.text_tool.letter_spacing =
                    (self.text_tool.letter_spacing + delta).clamp(-100.0, 200.0);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_INCREASE_LINE_HEIGHT | TEXT_ACTION_DECREASE_LINE_HEIGHT => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                let step = if shift { 0.2 } else { 0.05 };
                let delta = if action_code == TEXT_ACTION_INCREASE_LINE_HEIGHT {
                    step
                } else {
                    -step
                };
                self.text_tool.line_height =
                    ((self.text_tool.line_height + delta) * 100.0).round() / 100.0;
                self.text_tool.line_height = self.text_tool.line_height.clamp(0.5, 3.0);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            _ => (false, false),
        }
    }

    /// Multi-click selection in canvas text session:
    /// 1 = place caret (Shift extends selection), 2 = select word, 3 = select line/column, 4+ = select all.
    pub fn text_pointer_click(
        &mut self,
        canvas_x: f64,
        canvas_y: f64,
        click_count: u32,
        modifiers: u32,
    ) -> (bool, bool) {
        let mut wake_ui = false;
        if !self.is_text_editing_active() {
            if self.active_tool != CanvasTool::Text {
                return (false, false);
            }
            let pos = Point2::new(canvas_x, canvas_y);
            if let Some((hit_id, is_locked)) = self.active_doc().hit_test_text_layer_any(pos) {
                if is_locked {
                    self.status_notice = "该文本图层已锁定，无法编辑".to_string();
                    self.bridge_mutated = true;
                    return (true, true);
                }
                if self.begin_edit_text_layer(&hit_id).is_err() {
                    return (false, false);
                }
                self.bridge_mutated = true;
                wake_ui = true;
            } else {
                return (false, false);
            }
        }

        if self.text_editor.has_preedit() {
            self.commit_preedit_into_text();
            self.rebuild_active_text_preview();
            self.bridge_mutated = true;
            wake_ui = true;
        }

        let Some(geom) = self.ensure_text_geometry() else {
            return (wake_ui, wake_ui);
        };
        let (dx, dy) = self.active_text_drag_offset();
        let raw_off = geom.hit_test_canvas(canvas_x as f32 - dx, canvas_y as f32 - dy);
        let offset = TextEditorState::clamp_char_boundary(&self.text_tool.text, raw_off);

        match click_count {
            0 | 1 => {
                if (modifiers & MOD_SHIFT) != 0 {
                    self.text_editor.cursor_byte = offset;
                } else {
                    self.text_editor.anchor_byte = offset;
                    self.text_editor.cursor_byte = offset;
                }
            }
            2 => {
                let (s, e) = word_bounds_at(&self.text_tool.text, offset);
                self.text_editor.anchor_byte = s;
                self.text_editor.cursor_byte = e;
            }
            3 => {
                let (s, e) = geom.line_bounds_for_offset(offset);
                let s = TextEditorState::clamp_char_boundary(&self.text_tool.text, s);
                let e = TextEditorState::clamp_char_boundary(&self.text_tool.text, e);
                self.text_editor.anchor_byte = s;
                self.text_editor.cursor_byte = e;
            }
            _ => {
                self.text_editor.anchor_byte = 0;
                self.text_editor.cursor_byte = self.text_tool.text.len();
            }
        }
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        self.active_doc_mut().mark_overlay_changed();
        (true, wake_ui)
    }

    /// Copy (or cut when `cut == true`) the active text selection. Returns `None` if no selection.
    pub fn text_copy_selection(&mut self, cut: bool) -> (Option<String>, bool) {
        if !self.is_text_editing_active() {
            return (None, false);
        }
        if self.text_editor.has_preedit() {
            return (None, false);
        }
        let (s, e) = self.text_editor.selection_range(&self.text_tool.text);
        if s >= e {
            return (None, false);
        }
        let selected = self.text_tool.text[s..e].to_string();
        if cut {
            let snap = self.capture_text_draft_snapshot();
            self.text_editor.push_undo_snapshot(snap);
            self.text_tool.text.replace_range(s..e, "");
            self.text_editor.cursor_byte = s;
            self.text_editor.anchor_byte = s;
            self.text_editor.preferred_axis = None;
            self.text_editor.bump_caret_rev();
            self.rebuild_active_text_preview();
            self.bridge_mutated = true;
            (Some(selected), true)
        } else {
            (Some(selected), false)
        }
    }

    /// Return the current display text (including active IME preedit) when a session is active.
    pub fn text_get_display_content(&self) -> Option<String> {
        if !self.is_text_editing_active() {
            return None;
        }
        Some(self.text_editor.display_text(&self.text_tool.text).0)
    }

    /// Set active selection using UTF-16 code-unit `(loc, len)` offsets (used by macOS `NSTextInputClient` / Win32 TSF / Android InputConnection).
    pub fn text_set_selection_utf16(&mut self, loc: u32, len: u32) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        if self.text_editor.has_preedit() {
            self.text_editor.clear_preedit();
            self.rebuild_active_text_preview();
        }
        let start = utf16_offset_to_utf8(&self.text_tool.text, loc as usize);
        let end = utf16_offset_to_utf8(
            &self.text_tool.text,
            (loc as usize).saturating_add(len as usize),
        );
        self.text_editor.anchor_byte = start;
        self.text_editor.cursor_byte = end;
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        self.active_doc_mut().mark_overlay_changed();
        true
    }

    /// Query IME anchor segment (canvas space) and UTF-16 selected/marked ranges:
    /// `(x0, y0, x1, y1, sel_loc, sel_len, marked_loc, marked_len)`.
    pub fn text_get_ime_state(&mut self) -> Option<(f32, f32, f32, f32, u32, u32, u32, u32)> {
        if !self.is_text_editing_active() {
            return None;
        }
        let geom = self.ensure_text_geometry()?;
        let (dx, dy) = self.active_text_drag_offset();
        let (disp, caret_byte, sel_opt, preedit_opt) =
            self.text_editor.display_text(&self.text_tool.text);
        let (c0, c1) = geom.caret_segment_canvas(caret_byte);
        let (sel_loc, sel_len) = if let Some((s, e)) = sel_opt {
            let l0 = utf8_offset_to_utf16(&disp, s);
            let l1 = utf8_offset_to_utf16(&disp, e);
            (l0 as u32, l1.saturating_sub(l0) as u32)
        } else {
            let l0 = utf8_offset_to_utf16(&disp, caret_byte);
            (l0 as u32, 0u32)
        };
        let (marked_loc, marked_len) = if let Some((ps, pe)) = preedit_opt {
            let m0 = utf8_offset_to_utf16(&disp, ps);
            let m1 = utf8_offset_to_utf16(&disp, pe);
            (m0 as u32, m1.saturating_sub(m0) as u32)
        } else {
            (0u32, 0u32)
        };
        Some((
            c0[0] + dx,
            c0[1] + dy,
            c1[0] + dx,
            c1[1] + dy,
            sel_loc,
            sel_len,
            marked_loc,
            marked_len,
        ))
    }

    pub fn refresh_project_lists(&mut self) {
        let (recents, autosaves, total_bytes) = scan_project_lists(&self.project_store);
        if let Some(recents) = recents {
            self.recent_projects = recents;
        }
        if let Some(autosaves) = autosaves {
            self.autosave_projects = autosaves;
        }
        self.cached_autosave_total_bytes = total_bytes;
    }

    /// Re-query `bern::platform::system_fonts()` (merged with `fontdb` fallback)
    /// and update `text_tool.available_fonts`, `cached_font_items`, and `system_font_paths`.
    pub fn refresh_system_fonts(&mut self) {
        let (families, paths) = discover_system_fonts(&mut self.text_engine);
        self.system_font_paths = paths;
        self.cached_font_items = families
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        self.text_tool.available_fonts = families;
        self.text_tool.font_items.clear();
        self.fonts_revision = self.fonts_revision.wrapping_add(1);
        if self.text_tool.font_family.is_empty()
            || is_hidden_system_font_family(&self.text_tool.font_family)
        {
            let fallback = pick_default_text_font(&self.text_tool.available_fonts);
            if !fallback.is_empty() {
                self.text_tool.font_family = fallback;
            }
        }
    }

    /// Sync Cube 3D available font list & cached `NamedOption`s from `cube3d_host`.
    pub fn sync_cube3d_fonts(&mut self) {
        let fonts = self.cube3d_host.available_fonts();
        self.cached_cube3d_font_items = fonts
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        self.cube3d_state.available_fonts = fonts;
        self.cube3d_state.font_items.clear();
        self.fonts_revision = self.fonts_revision.wrapping_add(1);
    }

    /// Hot-reload 3D plugin hosts (`minecraft-bedrock-3d` & `cube-3d-text`) whenever
    /// plugins are installed, updated, refreshed, or uninstalled at runtime.
    pub fn reload_3d_plugin_hosts(&mut self) {
        let bedrock_vfs = self.plugins.plugin_assets_vfs("minecraft-bedrock-3d");
        self.bedrock_host = BedrockHost::load_with_plugin_assets(
            &self.assets_dir,
            self.plugins
                .plugin_assets_dir("minecraft-bedrock-3d")
                .as_deref(),
            bedrock_vfs.as_deref(),
        );
        self.bedrock_state.animations = self.bedrock_host.animation_infos().to_vec();
        self.bedrock_state.model_name = self
            .bedrock_host
            .model_display_name(self.bedrock_state.model_kind.clone());
        if self.bedrock_state.active_animation.is_empty()
            || !self
                .bedrock_state
                .animations
                .iter()
                .any(|a| a.name == self.bedrock_state.active_animation)
        {
            self.bedrock_state.active_animation = self.bedrock_host.default_animation_name();
        }
        self.bedrock_actions_state.filtered_animations = self.bedrock_state.animations.clone();

        let had_presets = self.cube3d_state.material_presets.len() > 1;
        self.cube3d_host = Cube3dHost::load_with_plugin_assets(
            &self.assets_dir,
            self.plugins.plugin_assets_dir("cube-3d-text").as_deref(),
            self.plugins.plugin_assets_vfs("cube-3d-text"),
            true,
        );
        self.reload_anime_pose_model();
        self.reload_handref_assets();
        self.sync_cube3d_fonts();
        self.cube3d_state.material_presets = self.cube3d_host.material_preset_names();
        if !had_presets {
            if let Some(preset) = self
                .cube3d_host
                .get_material_preset(&self.cube3d_state.selected_material_preset)
            {
                if let Some(first_obj) = self.cube3d_state.objects.first_mut() {
                    preset.apply_to_object(first_obj);
                    if self.cube3d_state.selected_object_id == first_obj.id {
                        self.cube3d_state.active_object = first_obj.clone();
                        self.cube3d_state.active_face_slot =
                            get_face_slot(first_obj, &self.cube3d_state.active_face);
                    }
                }
            }
        }
        for obj in &mut self.cube3d_state.objects {
            let resolved = self
                .cube3d_host
                .resolve_font_for_text(&obj.font_id, &obj.content);
            if !resolved.is_empty() && obj.font_id != resolved {
                obj.font_id = resolved;
            }
        }
        if let Some(active) = self
            .cube3d_state
            .objects
            .iter()
            .find(|o| o.id == self.cube3d_state.selected_object_id)
        {
            self.cube3d_state.active_object = active.clone();
            if self.cube3d_state.global_font_id.is_empty() {
                self.cube3d_state.global_font_id = active.font_id.clone();
            }
        }
    }

    /// Resolve a font argument (either a direct local `.ttf`/`.otf` path or a system
    /// font family name returned by `bern::platform::system_fonts()`) into a file path.
    pub fn resolve_system_font_path(&mut self, family_or_path: &str) -> Option<PathBuf> {
        let trimmed = family_or_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(p) = bern::files::file_path(trimmed) {
            if p.is_file() {
                return Some(p);
            }
        }
        let direct = PathBuf::from(trimmed);
        if direct.is_file() {
            return Some(direct);
        }
        if let Some(found) = self
            .system_font_paths
            .get(trimmed)
            .or_else(|| self.system_font_paths.get(&trimmed.to_lowercase()))
        {
            if found.is_file() {
                return Some(found.clone());
            }
        }
        // Retry once against live host `bern::platform::system_fonts()` in case fonts
        // were installed after initialization or services were installed later.
        self.refresh_system_fonts();
        self.system_font_paths
            .get(trimmed)
            .or_else(|| self.system_font_paths.get(&trimmed.to_lowercase()))
            .filter(|p| p.is_file())
            .cloned()
    }

    /// Return all known system fonts paired with their optional local font file paths.
    pub fn system_fonts_with_paths(&mut self) -> Vec<bern::platform::SystemFont> {
        if self.system_font_paths.is_empty() {
            self.refresh_system_fonts();
        }
        self.text_tool
            .available_fonts
            .iter()
            .map(|family| {
                let path = self
                    .system_font_paths
                    .get(family)
                    .or_else(|| self.system_font_paths.get(&family.to_lowercase()))
                    .map(|p| p.to_string_lossy().into_owned());
                bern::platform::SystemFont {
                    family: family.clone(),
                    path,
                }
            })
            .collect()
    }

    /// Reveal a recent/autosave project or local file path in the OS file manager
    /// via `bern::platform::reveal_in_file_manager`.
    pub fn reveal_project_in_file_manager(&mut self, path_or_id: &str) -> Result<(), CommandError> {
        let trimmed = path_or_id.trim();
        if trimmed.is_empty() {
            return Err(CommandError::invalid_params("项目路径为空"));
        }
        let resolved_raw = self
            .recent_projects
            .iter()
            .chain(self.autosave_projects.iter())
            .find(|rec| rec.id == trimmed || rec.path == trimmed)
            .map(|rec| rec.path.clone())
            .unwrap_or_else(|| trimmed.to_string());
        let resolved_path =
            bern::files::file_path(&resolved_raw).unwrap_or_else(|| PathBuf::from(&resolved_raw));
        let path_str = resolved_path.to_string_lossy().into_owned();
        bern::platform::reveal_in_file_manager(&path_str)?;
        self.status_notice = format!("已在文件管理器中定位: {path_str}");
        Ok(())
    }

    /// Obtain a cached downsampled (max 2048px) RGBA texture of the active canvas for Bedrock 3D
    /// real-time preview, rebuilding whenever `(doc.id, doc.revision, doc.pixel_revision)` changes.
    fn cached_bedrock_skin_texture(&mut self) -> (String, u64, u32, u32, Arc<Vec<u8>>) {
        let (doc_id, doc_rev, doc_pix_rev) = {
            let doc = self.active_doc();
            (doc.id.clone(), doc.revision, doc.pixel_revision)
        };
        if let Some((ref cid, crev, cpix, cw, ch, ref rgba)) = self.bedrock_cached_skin {
            if *cid == doc_id && crev == doc_rev && cpix == doc_pix_rev {
                return (doc_id, doc_rev, cw, ch, Arc::clone(rgba));
            }
        }
        let (w, h, rgba_arc) = {
            let doc = self.active_doc_mut();
            doc.ensure_composite_cache_rgba();
            let (dw, dh, down) =
                downsample_rgba_max_side(&doc.composite_cache_rgba, doc.width, doc.height, 2048);
            (dw, dh, Arc::new(down))
        };
        self.bedrock_cached_skin = Some((
            doc_id.clone(),
            doc_rev,
            doc_pix_rev,
            w,
            h,
            Arc::clone(&rgba_arc),
        ));
        (doc_id, doc_rev, w, h, rgba_arc)
    }

    pub fn refresh_bedrock_preview(&mut self) -> Result<(), String> {
        let (doc_id, doc_rev, w, h, rgba) = self.cached_bedrock_skin_texture();
        let (rw, rh, out_rgba) = self.bedrock_host.render_preview_rgba_result(
            self.bedrock_state.model_kind.clone(),
            &self.bedrock_state.active_animation,
            self.bedrock_state.anim_time_sec,
            self.bedrock_state.yaw_deg,
            self.bedrock_state.pitch_deg,
            self.bedrock_state.zoom,
            self.bedrock_state.view_mode.clone(),
            &rgba,
            w,
            h,
            256,
            256,
        )?;
        let png = encode_png_rgba(&out_rgba, rw, rh).map_err(|e| e.to_string())?;
        let _ = crate::native_bridge::publish_viewport3d_rgba("bedrock:preview", rw, rh, out_rgba);
        self.bedrock_state.preview_url = mem_images::put_png("bedrock/preview", png);
        self.bedrock_preview_doc_id = doc_id;
        self.bedrock_preview_doc_revision = doc_rev;
        self.bedrock_preview_gen = self.bedrock_preview_gen.wrapping_add(1);
        Ok(())
    }

    /// Enqueue a latest-wins background Bedrock 3D preview render (used by legacy preview & camera sliders).
    pub fn schedule_bedrock_camera_render(&mut self) {
        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
        self.bedrock_preview_gen = self.bedrock_preview_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, out_rgba)) = self.bedrock_host.render_preview_rgba_result(
                self.bedrock_state.model_kind.clone(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.view_mode.clone(),
                &skin_rgba,
                skin_w,
                skin_h,
                256,
                256,
            ) {
                let png = encode_png_rgba(&out_rgba, rw, rh).ok();
                let _ = crate::native_bridge::publish_viewport3d_rgba(
                    "bedrock:preview",
                    rw,
                    rh,
                    out_rgba,
                );
                if let Some(png) = png {
                    self.bedrock_state.preview_url = mem_images::put_png("bedrock/preview", png);
                }
                self.bedrock_preview_doc_id = doc_id;
                self.bedrock_preview_doc_revision = doc_rev;
                self.bridge_mutated = true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockRenderJob {
                target: BedrockRenderTarget::LegacyPreview,
                viewport_id: "bedrock:preview".to_string(),
                width: 256,
                height: 256,
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: None,
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.view_mode.clone(),
                doc_id,
                doc_rev,
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_preview_gen,
            };
            self.bedrock_worker.enqueue(job);
        }
    }

    /// Apply one of the 5 photography atmosphere presets and schedule a progressive preview refresh.
    pub fn apply_bedrock_bake_atmosphere(&mut self, atmosphere: BakeAtmosphere) {
        apply_atmosphere_to_bake_state(&mut self.bedrock_state.bake, atmosphere);
        self.schedule_bedrock_bake_preview();
    }

    /// Update physical studio parameters (strictly clamped) and schedule a progressive preview refresh.
    #[allow(clippy::too_many_arguments)]
    pub fn set_bedrock_bake_studio_params(
        &mut self,
        ground_material: BakeGroundMaterial,
        quality: BakeQuality,
        sun_azimuth_deg: f64,
        cloud_coverage: f64,
        atmosphere_density: f64,
        surface_roughness: f64,
        surface_clearcoat: f64,
        surface_metallic: f64,
        edge_bevel: f64,
        bloom_strength: f64,
        fov_deg: f64,
        dof_aperture: f64,
    ) {
        let finite_or = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
        let b = &mut self.bedrock_state.bake;
        b.ground_material = ground_material;
        b.quality = quality;
        b.sun_azimuth_deg = finite_or(sun_azimuth_deg, b.sun_azimuth_deg).clamp(-180.0, 180.0);
        b.cloud_coverage = finite_or(cloud_coverage, b.cloud_coverage).clamp(0.0, 1.0);
        b.atmosphere_density = finite_or(atmosphere_density, b.atmosphere_density).clamp(0.0, 1.0);
        b.surface_roughness = finite_or(surface_roughness, b.surface_roughness).clamp(0.05, 1.0);
        b.surface_clearcoat = finite_or(surface_clearcoat, b.surface_clearcoat).clamp(0.0, 1.0);
        b.surface_metallic = finite_or(surface_metallic, b.surface_metallic).clamp(0.0, 1.0);
        b.edge_bevel = finite_or(edge_bevel, b.edge_bevel).clamp(0.0, 1.0);
        b.bloom_strength = finite_or(bloom_strength, b.bloom_strength).clamp(0.0, 1.0);
        b.fov_deg = finite_or(fov_deg, b.fov_deg).clamp(18.0, 75.0);
        b.dof_aperture = finite_or(dof_aperture, b.dof_aperture).clamp(0.0, 1.0);
        self.schedule_bedrock_bake_preview();
    }

    /// Enqueue a latest-wins background Bedrock offline-bake preview render whenever a model is loaded.
    pub fn schedule_bedrock_bake_preview(&mut self) {
        if self.bedrock_state.model_kind != BedrockModelKind::Custom
            && !self
                .bedrock_host
                .has_model(self.bedrock_state.model_kind.clone())
        {
            return;
        }
        let (_doc_id, _doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
        self.bedrock_bake_preview_gen = self.bedrock_bake_preview_gen.wrapping_add(1);
        let target_spp = match self.bedrock_state.bake.preset {
            BakePreset::Cycles => {
                #[cfg(not(target_family = "wasm"))]
                {
                    if GpuPathTracerContext::is_available() {
                        gpu_preview_target_samples_for_quality(&self.bedrock_state.bake.quality)
                    } else {
                        preview_target_samples_for_quality(&self.bedrock_state.bake.quality)
                    }
                }
                #[cfg(target_family = "wasm")]
                {
                    preview_target_samples_for_quality(&self.bedrock_state.bake.quality)
                }
            }
            BakePreset::Normal | BakePreset::Cinematic => 1,
        };
        self.bedrock_state.bake.current_samples = 0;
        self.bedrock_state.bake.target_samples = target_spp as i64;
        self.bedrock_state.bake.progressive_done = false;
        let max_side = self
            .bedrock_bake_viewport_w
            .max(self.bedrock_bake_viewport_h)
            .clamp(256, 1280);
        #[cfg(target_family = "wasm")]
        {
            if self.bedrock_state.bake.preset == BakePreset::Cycles {
                let is_multi_view = self.bedrock_state.bake.view_mode != BedrockViewMode::Single;
                // 多视图在 WASM 下始终回退单线程 CPU 渐进渲染，将预览分辨率与采样数控制在流畅交互区间；
                // 单视图走 WebGPU，保持完整预览分辨率与目标采样数。
                let effective_max_side = if is_multi_view {
                    max_side.min(512)
                } else {
                    max_side
                };
                let total_spp = if is_multi_view {
                    target_spp.clamp(1, 16)
                } else {
                    target_spp.max(1)
                };
                let (target_w, target_h) =
                    resolve_bake_dimensions(&self.bedrock_state.bake, Some(effective_max_side));
                if let Ok(session) = self.bedrock_host.create_progressive_bake_session(
                    self.bedrock_state.model_kind.clone(),
                    self.bedrock_bake_custom_mesh.as_deref(),
                    &self.bedrock_state.active_animation,
                    self.bedrock_state.anim_time_sec,
                    self.bedrock_state.yaw_deg,
                    self.bedrock_state.pitch_deg,
                    self.bedrock_state.zoom,
                    self.bedrock_state.bake.view_mode.clone(),
                    &self.bedrock_state.bake,
                    &skin_rgba,
                    skin_w,
                    skin_h,
                    target_w,
                    target_h,
                    true,
                ) {
                    // 清除旧的 2D RGBA 残留帧（例如上次四视图/六视图的缓冲），避免切回单视图或二次打开弹窗时闪烁旧图。
                    crate::native_bridge::remove_viewport3d("bedrock:bake");
                    // 优先向 viewport_3d.web.js 推送 "MRPT" v1 二进制场景包驱动 WebGPU 渐进路径追踪；
                    // 绝不在主线程同步阻塞执行多 spp CPU 路径追踪。
                    let mut packet = GpuPathTraceScenePacket::from_session(&session);
                    packet.uniforms.total_samples = total_spp;
                    let blob = packet.to_binary_blob();
                    crate::native_bridge::publish_viewport3d_gpu_packet("bedrock:bake", blob);

                    // 将渐进会话暂存，仅在无 WebGPU / 回退 / 多视图时由 rAF 分帧调用 `step_wasm_bedrock_bake_cpu` 推进。
                    self.wasm_bake_session = Some(WasmProgressiveBakeSession {
                        target_samples: total_spp,
                        session,
                    });
                    self.bedrock_state.bake.current_samples = 0;
                    self.bedrock_state.bake.target_samples = total_spp as i64;
                    self.bedrock_state.bake.progressive_done = false;
                    self.bridge_mutated = true;
                }
            } else {
                // 非 Cycles 模式清除 WebGPU overlay 活跃态与渐进会话，回交 Canvas 2D 渲染
                self.wasm_bake_session = None;
                crate::native_bridge::publish_viewport3d_gpu_packet("bedrock:bake", vec![0u8; 4]);
                if let Ok((bw, bh, out_rgba)) = self.bedrock_host.render_bake_rgba_with_mesh(
                    self.bedrock_state.model_kind.clone(),
                    self.bedrock_bake_custom_mesh.as_deref(),
                    &self.bedrock_state.active_animation,
                    self.bedrock_state.anim_time_sec,
                    self.bedrock_state.yaw_deg,
                    self.bedrock_state.pitch_deg,
                    self.bedrock_state.zoom,
                    self.bedrock_state.bake.view_mode.clone(),
                    &self.bedrock_state.bake,
                    &skin_rgba,
                    skin_w,
                    skin_h,
                    Some(max_side),
                ) {
                    let png = encode_png_rgba(&out_rgba, bw, bh).ok();
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        "bedrock:bake",
                        bw,
                        bh,
                        out_rgba,
                    );
                    self.bedrock_state.bake.viewport_revision = vp_rev as i64;
                    self.bedrock_state.bake.current_samples = 1;
                    self.bedrock_state.bake.target_samples = 1;
                    self.bedrock_state.bake.progressive_done = true;
                    if let Some(png) = png {
                        self.bedrock_state.bake.last_baked_url =
                            mem_images::put_png("bedrock/bake_preview", png);
                    }
                    self.bridge_mutated = true;
                }
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockBakeRenderJob {
                kind: BedrockBakeJobKind::Preview { max_side },
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: self.bedrock_bake_custom_mesh.clone(),
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.bake.view_mode.clone(),
                bake: self.bedrock_state.bake.clone(),
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_bake_preview_gen,
            };
            self.bedrock_bake_worker.enqueue_preview(job);
        }
    }

    /// Step WASM progressive CPU fallback bake by a small batch of samples (called from rAF when WebGPU is inactive).
    #[cfg(target_family = "wasm")]
    pub fn step_wasm_bedrock_bake_cpu(&mut self, viewport_id: &str, max_samples: u32) -> bool {
        if viewport_id.trim() != "bedrock:bake" {
            return false;
        }
        if self.active_dialog != DialogKind::BedrockBake {
            self.wasm_bake_session = None;
            return false;
        }
        let Some(mut pending) = self.wasm_bake_session.take() else {
            return false;
        };
        // 若浏览器不支持 WebGPU（或 WebGPU 回退），避免单线程 CPU 在 1280px 高分辨率下卡死主线程：
        // 在首帧按需降采样到 <= 512px 与 <= 16 spp 的流畅 CPU 预览会话。
        if pending.session.accumulated_samples() == 0
            && pending.session.width().max(pending.session.height()) > 560
        {
            let (_doc_id, _doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
            let (cw, ch) = resolve_bake_dimensions(&self.bedrock_state.bake, Some(512));
            if let Ok(cpu_session) = self.bedrock_host.create_progressive_bake_session(
                self.bedrock_state.model_kind.clone(),
                self.bedrock_bake_custom_mesh.as_deref(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.bake.view_mode.clone(),
                &self.bedrock_state.bake,
                &skin_rgba,
                skin_w,
                skin_h,
                cw,
                ch,
                true,
            ) {
                pending.session = cpu_session;
                pending.target_samples = pending.target_samples.clamp(1, 16);
            }
        }
        let target_spp = pending.target_samples.max(1);
        let before = pending.session.accumulated_samples();
        if before >= target_spp {
            return false;
        }
        let batch = max_samples.clamp(1, 4).min(target_spp - before);
        pending.session.render_samples(batch, None);
        let cur = pending.session.accumulated_samples();
        let done = cur >= target_spp;
        let (bw, bh, out_rgba) = pending.session.resolve_rgba();
        let png = if before == 0 || done {
            encode_png_rgba(&out_rgba, bw, bh).ok()
        } else {
            None
        };
        let vp_rev =
            crate::native_bridge::publish_viewport3d_rgba("bedrock:bake", bw, bh, out_rgba);
        self.bedrock_state.bake.viewport_revision = vp_rev as i64;
        self.bedrock_state.bake.current_samples = cur as i64;
        self.bedrock_state.bake.target_samples = target_spp as i64;
        self.bedrock_state.bake.progressive_done = done;
        if let Some(png) = png {
            self.bedrock_state.bake.last_baked_url =
                mem_images::put_png("bedrock/bake_preview", png);
        }
        if done {
            if self.status_notice == "正在后台刷新 Bedrock 烘焙预览…" {
                self.status_notice.clear();
            }
        } else {
            self.wasm_bake_session = Some(pending);
        }
        self.bridge_mutated = true;
        true
    }

    /// Sync progressive sample progress reported by the browser WebGPU path tracer.
    #[cfg(target_family = "wasm")]
    pub fn report_wasm_bedrock_gpu_progress(
        &mut self,
        viewport_id: &str,
        current: u32,
        total: u32,
        done: bool,
    ) -> bool {
        if viewport_id.trim() != "bedrock:bake" {
            return false;
        }
        if self.active_dialog != DialogKind::BedrockBake {
            self.wasm_bake_session = None;
            return false;
        }
        // WebGPU has taken over single-view rendering; drop any unused CPU fallback buffers.
        self.wasm_bake_session = None;
        let tgt = total.max(1) as i64;
        let incoming_cur = (current.min(total.max(1))) as i64;
        let cur = if self.bedrock_state.bake.target_samples == tgt {
            self.bedrock_state.bake.current_samples.max(incoming_cur)
        } else {
            incoming_cur
        };
        let effective_done = done || cur >= tgt;
        let mut changed = false;
        if self.bedrock_state.bake.current_samples != cur {
            self.bedrock_state.bake.current_samples = cur;
            changed = true;
        }
        if self.bedrock_state.bake.target_samples != tgt {
            self.bedrock_state.bake.target_samples = tgt;
            changed = true;
        }
        if self.bedrock_state.bake.progressive_done != effective_done {
            self.bedrock_state.bake.progressive_done = effective_done;
            changed = true;
        }
        if (effective_done || cur > 0) && self.status_notice == "正在后台刷新 Bedrock 烘焙预览…"
        {
            self.status_notice.clear();
            changed = true;
        }
        if changed {
            self.bridge_mutated = true;
        }
        changed
    }

    /// Enqueue a full-resolution async Bedrock offline bake PNG export (never holds `CoreState` lock).
    pub fn schedule_bedrock_bake_export_png(&mut self, output_path: String) -> Result<(), String> {
        if output_path.trim().is_empty() {
            return Err("导出路径为空".to_string());
        }
        let (skin_w, skin_h, skin_rgba) = {
            let doc = self.active_doc_mut();
            (
                doc.width,
                doc.height,
                Arc::new(doc.ensure_composite_rgba(false)),
            )
        };
        self.bedrock_bake_preview_gen = self.bedrock_bake_preview_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            let (bw, bh, rgba) = self.bedrock_host.render_bake_rgba_with_mesh(
                self.bedrock_state.model_kind.clone(),
                self.bedrock_bake_custom_mesh.as_deref(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.bake.view_mode.clone(),
                &self.bedrock_state.bake,
                &skin_rgba,
                skin_w,
                skin_h,
                None,
            )?;
            let png = encode_png_rgba(&rgba, bw, bh).map_err(|e| e.to_string())?;
            let target = file_io::normalize_download_ext(&output_path, "png");
            let display = file_io::write_bytes(&target, &png).map_err(|e| e.message)?;
            let vp_rev =
                crate::native_bridge::publish_viewport3d_rgba("bedrock:bake", bw, bh, rgba);
            self.bedrock_state.bake.viewport_revision = vp_rev as i64;
            self.bedrock_state.bake.last_baked_url =
                mem_images::put_png("bedrock/bake_export", png);
            self.bedrock_state.bake.last_export_path = Some(if file_io::is_url_target(&target) {
                display.clone()
            } else {
                target
            });
            self.status_notice = format!("已导出 Bedrock 烘焙图: {display}");
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockBakeRenderJob {
                kind: BedrockBakeJobKind::ExportPng { output_path },
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: self.bedrock_bake_custom_mesh.clone(),
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.bake.view_mode.clone(),
                bake: self.bedrock_state.bake.clone(),
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_bake_preview_gen,
            };
            self.bedrock_bake_worker.enqueue_action(job);
            self.status_notice = "正在后台导出 Bedrock 烘焙 PNG…".to_string();
            Ok(())
        }
    }

    /// Enqueue a full-resolution async Bedrock offline bake and insert the result as a new layer on the active canvas.
    pub fn schedule_bedrock_bake_insert_to_canvas(&mut self) -> Result<(), String> {
        let (skin_w, skin_h, skin_rgba) = {
            let doc = self.active_doc_mut();
            (
                doc.width,
                doc.height,
                Arc::new(doc.ensure_composite_rgba(false)),
            )
        };
        self.bedrock_bake_preview_gen = self.bedrock_bake_preview_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            let (bw, bh, rgba) = self.bedrock_host.render_bake_rgba_with_mesh(
                self.bedrock_state.model_kind.clone(),
                self.bedrock_bake_custom_mesh.as_deref(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.bake.view_mode.clone(),
                &self.bedrock_state.bake,
                &skin_rgba,
                skin_w,
                skin_h,
                None,
            )?;
            let limit = self.prefs.history_limit as usize;
            {
                let doc = self.active_doc_mut();
                doc.push_undo(limit);
                let layer =
                    make_layer_from_rgba("Bedrock 3D 烘焙", &rgba, bw, bh, doc.width, doc.height);
                let id = layer.id.clone();
                doc.layers.push(layer);
                doc.selected_layer_id = id;
                doc.mark_changed(true);
            }
            let png = encode_png_rgba(&rgba, bw, bh).ok();
            let vp_rev =
                crate::native_bridge::publish_viewport3d_rgba("bedrock:bake", bw, bh, rgba);
            self.bedrock_state.bake.viewport_revision = vp_rev as i64;
            if let Some(png) = png {
                self.bedrock_state.bake.last_baked_url =
                    mem_images::put_png("bedrock/bake_preview", png);
            }
            self.schedule_thumbnail_refresh();
            self.status_notice = "已将 Bedrock 烘焙图插入画布图层".to_string();
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockBakeRenderJob {
                kind: BedrockBakeJobKind::InsertToCanvas,
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: self.bedrock_bake_custom_mesh.clone(),
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.bake.view_mode.clone(),
                bake: self.bedrock_state.bake.clone(),
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_bake_preview_gen,
            };
            self.bedrock_bake_worker.enqueue_action(job);
            self.status_notice = "正在后台烘焙并插入画布图层…".to_string();
            Ok(())
        }
    }

    pub fn refresh_cube3d_preview(&mut self) -> Result<(), String> {
        let w = self.cube3d_viewport_w.clamp(64, 1600);
        let h = self.cube3d_viewport_h.clamp(64, 1600);
        let (rw, rh, rgba) = self
            .cube3d_host
            .render_preview_rgba(&self.cube3d_state, w, h)?;
        let png = encode_png_rgba(&rgba, rw, rh).map_err(|e| e.to_string())?;
        let vp_rev = crate::native_bridge::publish_viewport3d_rgba("cube3d:preview", rw, rh, rgba);
        self.cube3d_state.viewport_revision = vp_rev as i64;
        self.cube3d_state.preview_url = mem_images::put_png("cube3d/preview", png);
        self.cube3d_preview_gen = self.cube3d_preview_gen.wrapping_add(1);
        Ok(())
    }

    /// Enqueue a latest-wins background Cube 3D Art Text preview render for any geometry, transform,
    /// material, text/font, export-flag, or camera adjustment.
    pub fn schedule_cube3d_render(&mut self) {
        self.cube3d_preview_gen = self.cube3d_preview_gen.wrapping_add(1);
        let w = self.cube3d_viewport_w.clamp(64, 1600);
        let h = self.cube3d_viewport_h.clamp(64, 1600);
        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, rgba)) =
                self.cube3d_host
                    .render_preview_rgba(&self.cube3d_state, w, h)
            {
                let png = encode_png_rgba(&rgba, rw, rh).ok();
                let vp_rev =
                    crate::native_bridge::publish_viewport3d_rgba("cube3d:preview", rw, rh, rgba);
                self.cube3d_state.viewport_revision = vp_rev as i64;
                if let Some(png) = png {
                    self.cube3d_state.preview_url = mem_images::put_png("cube3d/preview", png);
                }
                self.bridge_mutated = true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = Cube3dRenderJob {
                host: self.cube3d_host.clone(),
                state: self.cube3d_state.clone(),
                width: w,
                height: h,
                generation: self.cube3d_preview_gen,
            };
            self.cube3d_worker.enqueue(job);
        }
    }

    /// Alias kept for camera-slider callers; routes through the unified latest-wins Cube 3D worker.
    pub fn schedule_cube3d_camera_render(&mut self) {
        self.schedule_cube3d_render();
    }

    // -------------------------------------------------------------------------
    // Multi-Instance 3D Host Primitives, Floating Cards & Live Canvas Sync
    // -------------------------------------------------------------------------

    pub fn has_active_bedrock_viewports(&self) -> bool {
        !self.bedrock_scenes.is_empty()
            || self.active_dialog == DialogKind::BedrockActions
            || self.active_dialog == DialogKind::BedrockBake
    }

    /// Automatically refresh all live canvas-bound Bedrock 3D viewports whenever the active canvas changes.
    pub fn schedule_live_bedrock_texture_sync_if_needed(&mut self) {
        if !self.has_active_bedrock_viewports() {
            return;
        }
        let current_doc = {
            let doc = self.active_doc();
            (doc.id.clone(), doc.pixel_revision)
        };
        if current_doc == self.bedrock_synced_doc {
            return;
        }
        self.bedrock_synced_doc = current_doc;
        self.bedrock_cached_skin = None;

        let card_ids: Vec<String> = self
            .bedrock_scenes
            .iter()
            .filter(|(_, s)| s.auto_sync_canvas)
            .map(|(id, _)| id.clone())
            .collect();
        for card_id in card_ids {
            self.schedule_bedrock_card_render(&card_id);
        }
        if self.active_dialog == DialogKind::BedrockActions {
            self.schedule_bedrock_actions_render();
        }
        if self.active_dialog == DialogKind::BedrockBake {
            self.schedule_bedrock_bake_preview();
        }
    }

    pub fn schedule_bedrock_card_render(&mut self, card_id: &str) {
        let Some(scene_snapshot) = self.bedrock_scenes.get_mut(card_id).map(|scene| {
            scene.render_gen = scene.render_gen.wrapping_add(1);
            scene.clone()
        }) else {
            return;
        };
        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
        self.bedrock_synced_doc = (doc_id.clone(), self.active_doc().pixel_revision);

        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, rgba)) = self.bedrock_host.render_preview_rgba_with_mesh(
                scene_snapshot.model_kind.clone(),
                scene_snapshot.custom_mesh.as_deref(),
                &scene_snapshot.animation_name,
                scene_snapshot.anim_time_sec,
                scene_snapshot.yaw_deg,
                scene_snapshot.pitch_deg,
                scene_snapshot.zoom,
                scene_snapshot.view_mode.clone(),
                &skin_rgba,
                skin_w,
                skin_h,
                scene_snapshot.viewport_width,
                scene_snapshot.viewport_height,
            ) {
                let png = encode_png_rgba(&rgba, rw, rh).ok();
                let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                    &scene_snapshot.viewport_id,
                    rw,
                    rh,
                    rgba,
                );
                if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                    card.viewport_revision = vp_rev as i64;
                    if let Some(bytes) = png {
                        card.viewport_url = mem_images::put_png(
                            &format!("vp3d/{}", scene_snapshot.viewport_id),
                            bytes,
                        );
                    }
                    self.bridge_mutated = true;
                }
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockRenderJob {
                target: BedrockRenderTarget::FloatingCard {
                    card_id: card_id.to_string(),
                },
                viewport_id: scene_snapshot.viewport_id,
                width: scene_snapshot.viewport_width.clamp(64, 1600),
                height: scene_snapshot.viewport_height.clamp(64, 1600),
                host: self.bedrock_host.clone(),
                model_kind: scene_snapshot.model_kind,
                custom_mesh: scene_snapshot.custom_mesh,
                active_animation: scene_snapshot.animation_name,
                anim_time_sec: scene_snapshot.anim_time_sec,
                yaw_deg: scene_snapshot.yaw_deg,
                pitch_deg: scene_snapshot.pitch_deg,
                zoom: scene_snapshot.zoom,
                view_mode: scene_snapshot.view_mode,
                doc_id,
                doc_rev,
                skin_w,
                skin_h,
                skin_rgba,
                generation: scene_snapshot.render_gen,
            };
            self.bedrock_worker.enqueue(job);
        }
    }

    pub fn schedule_bedrock_actions_render(&mut self) {
        let card_id = self.bedrock_actions_state.card_id.clone();
        let (model_kind, custom_mesh) = self
            .bedrock_scenes
            .get(&card_id)
            .map(|s| (s.model_kind.clone(), s.custom_mesh.clone()))
            .unwrap_or_else(|| (self.bedrock_state.model_kind.clone(), None));
        let anim_name = self.bedrock_actions_state.selected_animation.clone();
        let anim_time = self.bedrock_actions_anim_time_sec;
        let yaw = self.bedrock_actions_yaw_deg;
        let pitch = self.bedrock_actions_pitch_deg;
        let zoom = self.bedrock_actions_zoom;
        let w = self.bedrock_actions_viewport_w.clamp(128, 1280);
        let h = self.bedrock_actions_viewport_h.clamp(128, 1280);
        self.bedrock_actions_gen = self.bedrock_actions_gen.wrapping_add(1);
        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();

        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, rgba)) = self.bedrock_host.render_preview_rgba_with_mesh(
                model_kind,
                custom_mesh.as_deref(),
                &anim_name,
                anim_time,
                yaw,
                pitch,
                zoom,
                BedrockViewMode::Single,
                &skin_rgba,
                skin_w,
                skin_h,
                w,
                h,
            ) {
                let png = encode_png_rgba(&rgba, rw, rh).ok();
                let vp_rev =
                    crate::native_bridge::publish_viewport3d_rgba("bedrock:actions", rw, rh, rgba);
                self.bedrock_actions_state.viewport_revision = vp_rev as i64;
                if let Some(bytes) = png {
                    self.bedrock_actions_state.preview_url =
                        mem_images::put_png("bedrock/actions_preview", bytes);
                }
                self.bridge_mutated = true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockRenderJob {
                target: BedrockRenderTarget::ActionsModal,
                viewport_id: "bedrock:actions".to_string(),
                width: w,
                height: h,
                host: self.bedrock_host.clone(),
                model_kind,
                custom_mesh,
                active_animation: anim_name,
                anim_time_sec: anim_time,
                yaw_deg: yaw,
                pitch_deg: pitch,
                zoom,
                view_mode: BedrockViewMode::Single,
                doc_id,
                doc_rev,
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_actions_gen,
            };
            self.bedrock_worker.enqueue(job);
        }
    }

    pub fn open_bedrock_floating_card(
        &mut self,
        model_kind: BedrockModelKind,
        import_json_path: &str,
    ) -> Result<String, String> {
        let mut effective_kind = model_kind;
        let mut custom_mesh = None;
        let model_name = if !import_json_path.trim().is_empty() {
            let trimmed = import_json_path.trim();
            let json_text = file_io::read_string(trimmed).map_err(|e| e.message)?;
            #[cfg(not(target_family = "wasm"))]
            let source_path = if file_io::is_url_target(trimmed) {
                bern::files::file_path(trimmed)
            } else {
                Some(PathBuf::from(trimmed))
            };
            #[cfg(target_family = "wasm")]
            let source_path: Option<PathBuf> = None;

            let (name, mesh) = self
                .bedrock_host
                .parse_custom_model_json_with_path(&json_text, source_path.as_deref())?;
            let _ = self
                .bedrock_host
                .import_custom_model_json_with_path(&json_text, source_path.as_deref());
            effective_kind = BedrockModelKind::Custom;
            custom_mesh = Some(mesh);
            name
        } else {
            self.bedrock_host.model_display_name(effective_kind.clone())
        };

        let seq = self.next_card_seq;
        self.next_card_seq = self.next_card_seq.wrapping_add(1);
        let card_id = format!("bedrock_card_{seq}");
        let viewport_id = format!("bedrock:card:{card_id}");

        let cascade = (self.floating_cards.len() % 8) as f64 * 28.0;
        let z = self.next_card_z_order;
        self.next_card_z_order += 1;

        let locale = self.effective_locale_tag();
        let view_mode = BedrockViewMode::Single;
        let actions = build_bedrock_card_actions_localized(&effective_kind, &view_mode, locale);
        let title = match effective_kind {
            BedrockModelKind::Steve => {
                crate::i18n::bedrock_model_title("steve", locale).to_string()
            }
            BedrockModelKind::Alex => crate::i18n::bedrock_model_title("alex", locale).to_string(),
            BedrockModelKind::Cube => crate::i18n::bedrock_model_title("cube", locale).to_string(),
            BedrockModelKind::Custom => model_name.clone(),
        };

        let scene = BedrockCardScene {
            card_id: card_id.clone(),
            viewport_id: viewport_id.clone(),
            model_kind: effective_kind.clone(),
            model_name: model_name.clone(),
            custom_mesh,
            animation_name: String::new(),
            anim_time_sec: 0.0,
            playing: false,
            yaw_deg: 25.0,
            pitch_deg: 12.0,
            zoom: 1.0,
            view_mode,
            viewport_width: 840,
            viewport_height: 756,
            render_gen: 0,
            auto_sync_canvas: true,
        };
        self.bedrock_scenes.insert(card_id.clone(), scene);

        self.floating_cards.push(FloatingCardState {
            id: card_id.clone(),
            plugin_id: "minecraft-bedrock-3d".to_string(),
            title,
            subtitle: crate::i18n::bedrock_no_animation_label(locale).to_string(),
            x: 28.0 + cascade,
            y: 28.0 + cascade,
            width: 420.0,
            height: 440.0,
            z_order: z,
            viewport_id,
            viewport_revision: 0,
            viewport_url: mem_images::blank_placeholder(),
            show_zoom_slider: true,
            zoom: 1.0,
            zoom_min: 0.35,
            zoom_max: 6.0,
            show_six_view_labels: false,
            actions,
        });

        self.schedule_bedrock_card_render(&card_id);
        open_desktop_floating_card_window(&card_id);
        Ok(card_id)
    }

    pub fn focus_floating_card(&mut self, card_id: &str) -> bool {
        let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) else {
            return false;
        };
        open_desktop_floating_card_window(card_id);
        if card.z_order + 1 == self.next_card_z_order {
            return false;
        }
        card.z_order = self.next_card_z_order;
        self.next_card_z_order += 1;
        true
    }

    pub fn move_floating_card(&mut self, card_id: &str, dx: f64, dy: f64) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) else {
            return false;
        };
        let next_x = (card.x + dx).clamp(-360.0, 8000.0);
        let next_y = (card.y + dy).clamp(0.0, 8000.0);
        if (next_x - card.x).abs() < 1e-6 && (next_y - card.y).abs() < 1e-6 {
            return false;
        }
        card.x = next_x;
        card.y = next_y;
        true
    }

    pub fn set_floating_card_zoom(&mut self, card_id: &str, zoom: f64) -> bool {
        if !zoom.is_finite() {
            return false;
        }
        let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) else {
            return false;
        };
        let min_z = card.zoom_min.max(0.05);
        let max_z = card.zoom_max.max(min_z);
        let clamped = zoom.clamp(min_z, max_z);
        card.zoom = clamped;
        if let Some(scene) = self.bedrock_scenes.get_mut(card_id) {
            scene.zoom = clamped;
            self.schedule_bedrock_card_render(card_id);
        }
        if let Some(scene) = self.anime_pose_scenes.get_mut(card_id) {
            scene.zoom = clamped;
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
        }
        let _ = self.handref_card_set_zoom(card_id, clamped);
        true
    }

    pub fn close_floating_card(&mut self, card_id: &str) -> bool {
        let Some(pos) = self.floating_cards.iter().position(|c| c.id == card_id) else {
            return false;
        };
        let removed = self.floating_cards.remove(pos);
        self.bedrock_scenes.remove(card_id);
        self.anime_pose_scenes.remove(card_id);
        if self.anime_pose_state.active_card_id == card_id {
            self.anime_pose_state.active_card_id.clear();
        }
        self.handref_scenes.remove(card_id);
        if self.handref_state.active_card_id == card_id {
            self.handref_state.active_card_id.clear();
        }
        if !removed.viewport_id.is_empty() {
            crate::native_bridge::remove_viewport3d(&removed.viewport_id);
            mem_images::remove_slot(&format!("vp3d/{}", removed.viewport_id));
        }
        if self.active_dialog == DialogKind::BedrockActions
            && self.bedrock_actions_state.card_id == card_id
        {
            self.active_dialog = DialogKind::None;
        }
        close_desktop_floating_card_window(card_id);
        true
    }

    pub fn cleanup_disabled_plugin(&mut self, plugin_id: &str) {
        let card_ids: Vec<String> = self
            .floating_cards
            .iter()
            .filter(|c| c.plugin_id == plugin_id)
            .map(|c| c.id.clone())
            .collect();
        for cid in card_ids {
            self.close_floating_card(&cid);
        }
        if self.plugin_modal.active && self.plugin_modal.plugin_id == plugin_id {
            if !self.plugin_modal.viewport_id.is_empty() {
                crate::native_bridge::remove_viewport3d(&self.plugin_modal.viewport_id);
            }
            self.plugin_modal = default_plugin_modal_state();
            if self.active_dialog == DialogKind::PluginModal {
                self.active_dialog = DialogKind::None;
            }
        }
        if plugin_id == "minecraft-bedrock-3d"
            && matches!(
                self.active_dialog,
                DialogKind::BedrockActions | DialogKind::BedrockBake
            )
        {
            self.active_dialog = DialogKind::None;
        }
        if plugin_id == ANIME_POSE_PLUGIN_ID && self.active_dialog == DialogKind::AnimePoseStudio {
            self.active_dialog = DialogKind::None;
        }
        if plugin_id == HANDREF_PLUGIN_ID && self.active_dialog == DialogKind::HandRefStudio {
            crate::native_bridge::remove_viewport3d(HANDREF_STUDIO_VIEWPORT_ID);
            self.active_dialog = DialogKind::None;
        }
        if plugin_id == "cube-3d-text" && self.active_dialog == DialogKind::Cube3dText {
            self.active_dialog = DialogKind::None;
        }
    }

    pub fn open_bedrock_actions_modal(&mut self, card_id: &str) -> Result<(), String> {
        let resolved_card_id = if card_id.trim().is_empty() {
            self.floating_cards
                .iter()
                .filter(|c| self.bedrock_scenes.contains_key(&c.id))
                .max_by_key(|c| c.z_order)
                .map(|c| c.id.clone())
                .unwrap_or_default()
        } else {
            card_id.trim().to_string()
        };

        let selected_anim = self
            .bedrock_scenes
            .get(&resolved_card_id)
            .map(|s| s.animation_name.clone())
            .unwrap_or_else(|| self.bedrock_state.active_animation.clone());

        self.bedrock_actions_state.card_id = resolved_card_id;
        self.bedrock_actions_state.viewport_id = "bedrock:actions".to_string();
        self.bedrock_actions_state.search.clear();
        self.bedrock_actions_state.category = "all".to_string();
        self.bedrock_actions_state.selected_animation = selected_anim;
        self.bedrock_actions_anim_time_sec = 0.0;
        self.rebuild_filtered_bedrock_animations();
        self.active_dialog = DialogKind::BedrockActions;
        self.schedule_bedrock_actions_render();
        Ok(())
    }

    pub fn rebuild_filtered_bedrock_animations(&mut self) {
        let needle = self.bedrock_actions_state.search.trim().to_lowercase();
        let cat = self
            .bedrock_actions_state
            .category
            .trim()
            .to_ascii_lowercase();
        self.bedrock_actions_state.filtered_animations = self
            .bedrock_state
            .animations
            .iter()
            .filter(|a| {
                let cat_ok = match cat.as_str() {
                    "static" => !a.is_dynamic,
                    "dynamic" => a.is_dynamic,
                    _ => true,
                };
                let search_ok = needle.is_empty()
                    || a.display_name.to_lowercase().contains(&needle)
                    || a.name.to_ascii_lowercase().contains(&needle);
                cat_ok && search_ok
            })
            .cloned()
            .collect();
    }

    pub fn sync_bedrock_bake_from_card(&mut self, card_id: &str) {
        let resolved = if card_id.trim().is_empty() {
            self.floating_cards
                .iter()
                .filter(|c| self.bedrock_scenes.contains_key(&c.id))
                .max_by_key(|c| c.z_order)
                .map(|c| c.id.clone())
        } else {
            Some(card_id.trim().to_string())
        };
        if let Some(cid) = resolved {
            if let Some(scene) = self.bedrock_scenes.get(&cid).cloned() {
                self.bedrock_state.model_kind = scene.model_kind;
                self.bedrock_state.model_name = scene.model_name;
                self.bedrock_state.active_animation = scene.animation_name;
                self.bedrock_state.anim_time_sec = scene.anim_time_sec;
                self.bedrock_state.yaw_deg = scene.yaw_deg;
                self.bedrock_state.pitch_deg = scene.pitch_deg;
                self.bedrock_state.zoom = scene.zoom;
                self.bedrock_state.view_mode = scene.view_mode.clone();
                self.bedrock_state.bake.card_id = cid;
                self.bedrock_state.bake.view_mode = scene.view_mode;
                self.bedrock_bake_custom_mesh = scene.custom_mesh;
            }
        }
        self.bedrock_state.bake.viewport_id = "bedrock:bake".to_string();
    }

    pub fn host3d_viewport_orbit(
        &mut self,
        viewport_id: &str,
        dyaw_deg: f64,
        dpitch_deg: f64,
    ) -> bool {
        if !dyaw_deg.is_finite() || !dpitch_deg.is_finite() {
            return false;
        }
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            self.cube3d_state.camera_yaw_deg += dyaw_deg;
            self.cube3d_state.camera_pitch_deg =
                (self.cube3d_state.camera_pitch_deg + dpitch_deg).clamp(-85.0, 85.0);
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            if self.bedrock_state.bake.view_mode == BedrockViewMode::SixView {
                return false;
            }
            self.bedrock_state.yaw_deg -= dyaw_deg;
            self.bedrock_state.pitch_deg =
                (self.bedrock_state.pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            self.schedule_bedrock_bake_preview();
            return true;
        }
        if vp == "bedrock:actions" {
            self.bedrock_actions_yaw_deg -= dyaw_deg;
            self.bedrock_actions_pitch_deg =
                (self.bedrock_actions_pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            self.schedule_bedrock_actions_render();
            return true;
        }
        if vp == "bedrock:preview" {
            if self.bedrock_state.view_mode == BedrockViewMode::SixView {
                return false;
            }
            self.bedrock_state.yaw_deg -= dyaw_deg;
            self.bedrock_state.pitch_deg =
                (self.bedrock_state.pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            self.schedule_bedrock_camera_render();
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            self.anime_pose_state.yaw_deg =
                (self.anime_pose_state.yaw_deg - dyaw_deg + 180.0).rem_euclid(360.0) - 180.0;
            self.anime_pose_state.pitch_deg =
                (self.anime_pose_state.pitch_deg - dpitch_deg).clamp(-76.0, 76.0);
            self.render_anime_pose_studio_now();
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            let subj = self.handref_state.subject.clone();
            self.handref_host.orbit_subject(&subj, dyaw_deg, dpitch_deg);
            self.render_handref_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_orbit(card_id, dyaw_deg, dpitch_deg);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            scene.yaw_deg = (scene.yaw_deg - dyaw_deg + 180.0).rem_euclid(360.0) - 180.0;
            scene.pitch_deg = (scene.pitch_deg - dpitch_deg).clamp(-76.0, 76.0);
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            if scene.view_mode == BedrockViewMode::SixView {
                return false;
            }
            scene.yaw_deg -= dyaw_deg;
            scene.pitch_deg = (scene.pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_zoom(&mut self, viewport_id: &str, factor: f64) -> bool {
        if !factor.is_finite() || factor <= 0.0 {
            return false;
        }
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            self.cube3d_state.camera_zoom =
                (self.cube3d_state.camera_zoom * factor).clamp(0.25, 6.0);
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            self.bedrock_state.zoom = (self.bedrock_state.zoom * factor).clamp(0.35, 6.0);
            self.schedule_bedrock_bake_preview();
            return true;
        }
        if vp == "bedrock:actions" {
            self.bedrock_actions_zoom = (self.bedrock_actions_zoom * factor).clamp(0.35, 6.0);
            self.schedule_bedrock_actions_render();
            return true;
        }
        if vp == "bedrock:preview" {
            self.bedrock_state.zoom = (self.bedrock_state.zoom * factor).clamp(0.35, 6.0);
            self.schedule_bedrock_camera_render();
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            self.anime_pose_state.zoom = (self.anime_pose_state.zoom * factor).clamp(0.4, 4.0);
            self.render_anime_pose_studio_now();
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            let subj = self.handref_state.subject.clone();
            self.handref_host.zoom_subject(&subj, factor);
            self.render_handref_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_zoom(card_id, factor);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            let next_zoom = (scene.zoom * factor).clamp(0.4, 4.0);
            scene.zoom = next_zoom;
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.zoom = next_zoom;
            }
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            let next_zoom = (scene.zoom * factor).clamp(0.35, 6.0);
            scene.zoom = next_zoom;
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.zoom = next_zoom;
            }
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_reset(&mut self, viewport_id: &str) -> bool {
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            self.cube3d_state.camera_yaw_deg = 18.0;
            self.cube3d_state.camera_pitch_deg = 12.0;
            self.cube3d_state.camera_zoom = 1.0;
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            self.bedrock_state.yaw_deg = 25.0;
            self.bedrock_state.pitch_deg = 12.0;
            self.bedrock_state.zoom = 1.0;
            self.schedule_bedrock_bake_preview();
            return true;
        }
        if vp == "bedrock:actions" {
            self.bedrock_actions_yaw_deg = 25.0;
            self.bedrock_actions_pitch_deg = 12.0;
            self.bedrock_actions_zoom = 1.0;
            self.schedule_bedrock_actions_render();
            return true;
        }
        if vp == "bedrock:preview" {
            self.bedrock_state.yaw_deg = 25.0;
            self.bedrock_state.pitch_deg = 12.0;
            self.bedrock_state.zoom = 1.0;
            self.schedule_bedrock_camera_render();
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            let preset = self.anime_pose_state.camera_preset.clone();
            self.anime_pose_set_camera_preset(preset);
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            let subj = self.handref_state.subject.clone();
            self.handref_host
                .reset_camera_for(&subj, self.handref_state.camera_fov_deg as f32);
            self.render_handref_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_reset_camera(card_id);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let cid = card_id.to_string();
            self.anime_pose_card_reset_camera(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            scene.yaw_deg = 25.0;
            scene.pitch_deg = 12.0;
            scene.zoom = 1.0;
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.zoom = 1.0;
            }
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_resize(&mut self, viewport_id: &str, width: u32, height: u32) -> bool {
        let w = width.clamp(64, 1600);
        let h = height.clamp(64, 1600);
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            if self.cube3d_viewport_w == w && self.cube3d_viewport_h == h {
                return false;
            }
            self.cube3d_viewport_w = w;
            self.cube3d_viewport_h = h;
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            if self.bedrock_bake_viewport_w == w && self.bedrock_bake_viewport_h == h {
                return false;
            }
            self.bedrock_bake_viewport_w = w;
            self.bedrock_bake_viewport_h = h;
            if self.active_dialog == DialogKind::BedrockBake {
                self.schedule_bedrock_bake_preview();
            }
            return true;
        }
        if vp == "bedrock:actions" {
            if self.bedrock_actions_viewport_w == w && self.bedrock_actions_viewport_h == h {
                return false;
            }
            self.bedrock_actions_viewport_w = w;
            self.bedrock_actions_viewport_h = h;
            if self.active_dialog == DialogKind::BedrockActions {
                self.schedule_bedrock_actions_render();
            }
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            if self.anime_pose_studio_viewport_w == w && self.anime_pose_studio_viewport_h == h {
                return false;
            }
            self.anime_pose_studio_viewport_w = w;
            self.anime_pose_studio_viewport_h = h;
            if self.active_dialog == DialogKind::AnimePoseStudio {
                self.render_anime_pose_studio_now();
            }
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            if self.handref_studio_viewport_w == w && self.handref_studio_viewport_h == h {
                return false;
            }
            self.handref_studio_viewport_w = w;
            self.handref_studio_viewport_h = h;
            if self.active_dialog == DialogKind::HandRefStudio {
                self.render_handref_studio_now();
            }
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_resize(card_id, w, h);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            if scene.viewport_width == w && scene.viewport_height == h {
                return false;
            }
            scene.viewport_width = w;
            scene.viewport_height = h;
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            if scene.viewport_width == w && scene.viewport_height == h {
                return false;
            }
            scene.viewport_width = w;
            scene.viewport_height = h;
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

    // -------------------------------------------------------------------------
    // Async Latest-Wins Live Filter Preview Pipeline
    // -------------------------------------------------------------------------

    /// Atomically invalidate any in-flight or queued background filter preview job.
    pub fn invalidate_filter_jobs(&self) -> u64 {
        self.filter_worker.invalidate()
    }

    /// Start a live-filter session and asynchronously schedule its initial preview frame.
    pub fn begin_filter_async(&mut self, kind: FilterKind) -> Result<(), String> {
        let generation = self.invalidate_filter_jobs();
        let session = self.active_doc_mut().begin_filter_session(kind)?;
        if filter_is_identity(&session) {
            if let Some(backup) = self.active_doc_mut().filter_backup.as_mut() {
                backup.applied_generation = generation;
                backup.preview_is_full_res = true;
                backup.session.is_preview_pending = false;
            }
            return Ok(());
        }
        self.enqueue_active_filter_job();
        Ok(())
    }

    /// Update live-filter parameters inside the main lock in O(1) and dispatch a latest-wins
    /// background render job without blocking the UI thread.
    pub fn schedule_filter_preview(
        &mut self,
        mut session: FilterSessionState,
    ) -> Result<(), String> {
        if self.active_doc().filter_backup.is_none() {
            return Err("未处于滤镜预览状态".to_string());
        }
        session.active = true;
        if filter_is_identity(&session) {
            let generation = self.invalidate_filter_jobs();
            session.is_preview_pending = false;
            let doc = self.active_doc_mut();
            if let Some(backup) = doc.filter_backup.as_mut() {
                let layer_id = backup.layer_id.clone();
                let orig = backup.original_pixels.clone();
                backup.session = session;
                backup.applied_generation = generation;
                backup.preview_is_full_res = true;
                if let Some(idx) = doc.layer_index(&layer_id) {
                    doc.layers[idx].set_pixels_arc(orig);
                    doc.layers[idx].overflow = None;
                    doc.layers[idx].thumb_dirty = true;
                }
                if doc.selected_layer_id == layer_id {
                    doc.mark_active_layer_changed(false);
                } else {
                    doc.mark_changed(false);
                }
            }
            return Ok(());
        }

        session.is_preview_pending = true;
        if let Some(backup) = self.active_doc_mut().filter_backup.as_mut() {
            backup.session = session;
            backup.preview_is_full_res = false;
        }
        self.enqueue_active_filter_job();
        Ok(())
    }

    /// Re-dispatch a background preview job if the newly active document has an unfinished filter.
    pub fn requeue_active_filter_if_pending(&mut self) {
        let needs_requeue = self
            .active_doc()
            .filter_backup
            .as_ref()
            .is_some_and(|b| !b.preview_is_full_res);
        if needs_requeue {
            if let Some(b) = self.active_doc_mut().filter_backup.as_mut() {
                b.session.is_preview_pending = true;
            }
            self.enqueue_active_filter_job();
        }
    }

    fn enqueue_active_filter_job(&mut self) {
        let next_gen = self.filter_generation.fetch_add(1, Ordering::AcqRel) + 1;
        #[cfg(target_family = "wasm")]
        {
            let (
                doc_id,
                layer_id,
                width,
                height,
                original_pixels,
                selection_mask,
                content_bbox,
                session,
            ) = {
                let doc = self.active_doc();
                let Some(backup) = doc.filter_backup.as_ref() else {
                    return;
                };
                (
                    doc.id.clone(),
                    backup.layer_id.clone(),
                    doc.width,
                    doc.height,
                    Arc::clone(&backup.original_pixels),
                    doc.selection_mask.clone(),
                    backup.original_content_bbox,
                    backup.session.clone(),
                )
            };
            let (full_pixels, full_colors) = compute_filter_full_preview(
                &original_pixels,
                width,
                height,
                &session,
                content_bbox,
                selection_mask.as_deref().map(Vec::as_slice),
            );
            if let Some(doc) = self.documents.iter_mut().find(|d| d.id == doc_id) {
                if doc.apply_async_filter_preview(
                    &layer_id,
                    full_pixels,
                    full_colors,
                    next_gen,
                    true,
                ) {
                    self.bridge_mutated = true;
                    crate::native_bridge::bump_revision();
                }
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let doc = self.active_doc();
            let Some(backup) = doc.filter_backup.as_ref() else {
                return;
            };
            let job = FilterJob {
                doc_id: doc.id.clone(),
                layer_id: backup.layer_id.clone(),
                width: doc.width,
                height: doc.height,
                original_pixels: Arc::clone(&backup.original_pixels),
                selection_mask: doc.selection_mask.clone(),
                content_bbox: backup.original_content_bbox,
                session: backup.session.clone(),
                generation: next_gen,
            };
            self.filter_worker.enqueue(job);
        }
    }

    /// Commit the active live-filter session, guaranteeing 100% full-resolution exact pixels even
    /// if the user clicks Confirm mid-drag before the background refinement pass finishes.
    pub fn commit_active_filter(&mut self) -> bool {
        if self.active_doc().filter_backup.is_none() {
            return false;
        }
        let expected_gen = self.filter_generation.load(Ordering::Acquire);
        self.invalidate_filter_jobs();
        let limit = self.prefs.history_limit as usize;
        let doc = self.active_doc_mut();
        doc.ensure_filter_full_res_before_commit(expected_gen);
        let committed = doc.commit_filter(limit);
        if committed {
            self.schedule_thumbnail_refresh();
        }
        committed
    }

    /// Cancel the active live-filter session, invalidating any in-flight preview jobs and
    /// losslessly restoring the original pixels, overflow, and text metadata.
    pub fn cancel_active_filter(&mut self) -> bool {
        self.invalidate_filter_jobs();
        let cancelled = self.active_doc_mut().cancel_filter();
        if cancelled {
            self.schedule_thumbnail_refresh();
        }
        cancelled
    }

    /// Return `true` when `bedrock_state.preview_url` is blank or behind the active canvas revision.
    pub fn bedrock_preview_needs_refresh(&self) -> bool {
        let doc = self.active_doc();
        mem_images::is_blank_placeholder(&self.bedrock_state.preview_url)
            || self.bedrock_preview_doc_id != doc.id
            || self.bedrock_preview_doc_revision != doc.revision
    }

    /// Return `true` when `cube3d_state.preview_url` has not yet been rendered.
    pub fn cube3d_preview_needs_refresh(&self) -> bool {
        mem_images::is_blank_placeholder(&self.cube3d_state.preview_url)
    }

    // -------------------------------------------------------------------------
    // NativeView Pointer & Gesture Event Handling
    // -------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> bool {
        self.handle_pointer_event_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            0.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_ext(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> bool {
        self.handle_pointer_event_with_wake_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rotation_deg,
            device_type,
            modifiers,
            timestamp_ms,
        )
        .0
    }

    /// Dispatch a pointer event and return `(canvas_or_state_changed, should_wake_ui)`.
    ///
    /// During `POINTER_MOVE` (active stroke dragging), `should_wake_ui` stays `false`
    /// except for UI-mutating tools like `Eyedropper`, preventing full Bern UI tree
    /// rebuilds from stalling high-frequency 120Hz/240Hz brush sampling.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_with_wake(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool) {
        self.handle_pointer_event_with_wake_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            0.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_with_wake_ext(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool) {
        let (changed, should_wake_ui, _) = self.handle_pointer_event_detailed_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rotation_deg,
            device_type,
            modifiers,
            timestamp_ms,
        );
        (changed, should_wake_ui)
    }

    /// Extended pointer handler returning `(changed, should_wake_ui, overlay_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_detailed(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool, bool) {
        self.handle_pointer_event_detailed_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            0.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    /// Extended pointer handler with stylus barrel rotation (`barrel_rotation_deg`)
    /// returning `(changed, should_wake_ui, overlay_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_detailed_ext(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool, bool) {
        self.handle_pointer_event_detailed_pencil(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rotation_deg,
            0.0,
            -1.0,
            -1.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    /// Full Apple Pencil & stylus pointer handler supporting hover height (`hover_z`),
    /// altitude/azimuth angles (`altitude_deg`, `azimuth_deg`), normalized barrel rotation,
    /// live telemetry, and hover-pose overlay invalidation.
    /// Returns `(changed, should_wake_ui, overlay_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_detailed_pencil(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool, bool) {
        // Ignore touch drawing when disabled (except view pan/hover).
        if device_type == DEVICE_TOUCH
            && !self.prefs.touch_drawing_enabled
            && !matches!(self.active_tool, CanvasTool::Hand | CanvasTool::Rotate)
        {
            return (false, false, false);
        }

        let barrel_rot = normalize_barrel_rotation_deg(barrel_rotation_deg);
        let mut tilt_x = if tilt_x.is_finite() {
            tilt_x.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let mut tilt_y = if tilt_y.is_finite() {
            tilt_y.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let has_altitude = altitude_deg.is_finite() && altitude_deg >= 0.0;
        let (eff_alt, eff_az) = if has_altitude {
            let alt = altitude_deg.clamp(0.0, 90.0);
            let az = if azimuth_deg.is_finite() {
                let wrapped = azimuth_deg.rem_euclid(360.0);
                if wrapped >= 360.0 { 0.0 } else { wrapped }
            } else {
                0.0
            };
            if tilt_x.abs() <= 1e-6 && tilt_y.abs() <= 1e-6 {
                let (dx, dy) = altitude_azimuth_to_tilt(alt, az);
                tilt_x = dx;
                tilt_y = dy;
            }
            (alt, az)
        } else {
            tilt_to_altitude_azimuth(tilt_x, tilt_y)
        };
        let eff_hover_z = if kind == POINTER_CANCEL {
            0.0
        } else if hover_z.is_finite() {
            hover_z.clamp(0.0, 1.0)
        } else {
            0.0
        };

        #[cfg(not(target_family = "wasm"))]
        let t0 = MonotonicInstant::now();
        #[cfg(target_family = "wasm")]
        let t0 = crate::clock::performance_now_ms();

        let prev_hover_active = self.hover_active;
        let prev_hover_x = self.hover_x;
        let prev_hover_y = self.hover_y;
        let prev_hover_z = self.hover_z;
        let prev_hover_tilt_x = self.hover_tilt_x;
        let prev_hover_tilt_y = self.hover_tilt_y;
        let prev_hover_alt = self.hover_altitude_deg;
        let prev_hover_az = self.hover_azimuth_deg;
        let prev_hover_roll = self.hover_barrel_rotation_deg;

        self.hover_x = x;
        self.hover_y = y;
        self.hover_active = kind != POINTER_CANCEL;
        if kind == POINTER_CANCEL {
            self.hover_z = 0.0;
        } else {
            self.hover_z = eff_hover_z;
            self.hover_tilt_x = tilt_x;
            self.hover_tilt_y = tilt_y;
            self.hover_altitude_deg = eff_alt;
            self.hover_azimuth_deg = eff_az;
            self.hover_barrel_rotation_deg = barrel_rot;
        }

        let hover_pose_changed = (self.hover_z - prev_hover_z).abs() > 1e-4
            || (self.hover_tilt_x - prev_hover_tilt_x).abs() > 1e-4
            || (self.hover_tilt_y - prev_hover_tilt_y).abs() > 1e-4
            || (self.hover_altitude_deg - prev_hover_alt).abs() > 1e-3
            || (self.hover_azimuth_deg - prev_hover_az).abs() > 1e-3
            || (self.hover_barrel_rotation_deg - prev_hover_roll).abs() > 1e-3
            || (matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
                && (prev_hover_active != self.hover_active
                    || (self.hover_x - prev_hover_x).abs() > 1e-4
                    || (self.hover_y - prev_hover_y).abs() > 1e-4));

        let raw_p_init = if kind == POINTER_HOVER || !pressure.is_finite() {
            0.0
        } else {
            pressure.clamp(0.0, 1.0)
        };
        let mapped_p_init = if kind == POINTER_HOVER {
            0.0
        } else if matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
            && self.prefs.stylus_pressure_enabled
        {
            self.map_pressure(raw_p_init)
        } else {
            raw_p_init
        };
        self.stylus_last_kind = pointer_kind_name(kind).to_string();
        self.stylus_last_device = device_type_name(device_type).to_string();
        self.stylus_last_raw_pressure = raw_p_init;
        self.stylus_last_mapped_pressure = mapped_p_init;
        self.stylus_last_tilt_x = tilt_x;
        self.stylus_last_tilt_y = tilt_y;
        self.stylus_last_altitude_deg = eff_alt;
        self.stylus_last_azimuth_deg = eff_az;
        self.stylus_last_barrel_rotation_deg = barrel_rot;
        self.stylus_last_timestamp_ms = if timestamp_ms.is_finite() {
            timestamp_ms
        } else {
            0.0
        };
        self.stylus_sample_count = self.stylus_sample_count.saturating_add(1);

        if let Some(result) =
            self.handle_brush_resize(kind, Point2::new(x, y), device_type, modifiers)
        {
            crate::native_bridge::sync_freehand_stroke_active_flag(
                self.is_freehand_stroke_active(),
            );
            return result;
        }

        // Log stylus diagnostics (capped at 64 entries) when stylus events arrive.
        if matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
            && matches!(kind, POINTER_DOWN | POINTER_UP)
        {
            let tag = if kind == POINTER_DOWN { "DOWN" } else { "UP" };
            let entry = if has_altitude || eff_hover_z > 1e-4 {
                format!(
                    "{tag} ({x:.1},{y:.1}) p={raw_p_init:.3} tilt=({tilt_x:.2},{tilt_y:.2}) alt={eff_alt:.1}° az={eff_az:.1}° roll={barrel_rot:.1}° t={timestamp_ms:.0}ms"
                )
            } else {
                format!(
                    "{tag} ({x:.1},{y:.1}) p={raw_p_init:.3} tilt=({tilt_x:.2},{tilt_y:.2}) roll={barrel_rot:.1}° t={timestamp_ms:.0}ms"
                )
            };
            self.push_stylus_diagnostic(&entry);
        }

        if kind == POINTER_HOVER {
            let pos = Point2::new(x, y);
            self.last_hover_canvas_pos = Some(pos);
            #[cfg(not(target_family = "wasm"))]
            {
                self.hover_copy =
                    if matches!(self.active_tool, CanvasTool::Pen | CanvasTool::Eraser)
                        && matches!(
                            device_type,
                            DEVICE_MOUSE | DEVICE_STYLUS | DEVICE_STYLUS_ERASER
                        )
                        && x >= 0.0
                        && y >= 0.0
                        && x < self.active_doc().width as f64
                        && y < self.active_doc().height as f64
                    {
                        self.active_doc_mut().hover_brush_copy()
                    } else {
                        None
                    };
            }
            let mut guard_unhovered = false;
            if let Some(g) = self.text_layer_guard.as_ref() {
                if g.hovered {
                    let (vx, vy) = self.canvas_to_view(pos);
                    let outside = vx < g.x - 6.0
                        || vx > g.x + g.width + 6.0
                        || vy < g.y - 6.0
                        || vy > g.y + g.height + 6.0;
                    if outside {
                        self.set_text_layer_guard_hovered(false);
                        self.bridge_mutated = true;
                        guard_unhovered = true;
                    }
                }
            }
            // Update rubber-band polygon selection preview while hovering.
            if self.active_tool == CanvasTool::Selection
                && self.selection_shape == SelectionShape::Polygon
                && !self.active_doc().polygon_selection_points.is_empty()
            {
                let pts = self.active_doc().polygon_selection_points.clone();
                let additive = self.active_doc().polygon_selection_additive;
                let start = pts[0];
                let mut preview_pts = pts.clone();
                preview_pts.push(pos);
                let doc = self.active_doc_mut();
                doc.selection_preview = Some(SelectionPreviewOverlay {
                    shape: SelectionShape::Polygon,
                    additive,
                    start,
                    end: pos,
                    closed: false,
                    points: preview_pts,
                    hover: Some(pos),
                });
                doc.mark_overlay_changed();
                return (true, guard_unhovered, true);
            }
            // Update 2-click PerspectivePen alignment preview while hovering.
            if self.active_tool == CanvasTool::PerspectivePen {
                if let Some(anchor) = self
                    .active_doc()
                    .perspective_pen_preview
                    .as_ref()
                    .map(|p| p.anchor)
                {
                    let snap = self.active_doc().perspective.preview_snap(anchor, pos);
                    let (snapped, valid) = match snap {
                        Some(res) => (res.snapped, res.within_tolerance),
                        None => (pos, false),
                    };
                    let doc = self.active_doc_mut();
                    doc.perspective_pen_preview = Some(PerspectivePenPreview {
                        anchor,
                        target: pos,
                        snapped,
                        valid,
                    });
                    doc.mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
            }
            // Update PS-style VectorPen hover cursor hints & rubber-band preview while hovering.
            if self.active_tool == CanvasTool::VectorPen {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let auto_add_delete = self.vector_pen_auto_add_delete;
                let changed = self.active_doc_mut().vector_pen.update_hover(
                    pos,
                    zoom,
                    modifiers,
                    auto_add_delete,
                );
                if changed {
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                if hover_pose_changed {
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                return (guard_unhovered, guard_unhovered, false);
            }
            // Active text session hover: resolve Photoshop-grade cursor (rotate / 8 resize handles / border move / interior ibeam or Cmd+move).
            if self.active_tool == CanvasTool::Text && self.text_tool.session_active {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let (dx, dy) = self.active_text_drag_offset();
                let new_cursor = self
                    .text_editor
                    .resolve_hover_cursor(pos, zoom, modifiers, dx, dy);
                if new_cursor != self.text_editor.hover_cursor {
                    self.text_editor.hover_cursor = new_cursor;
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                if hover_pose_changed {
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                return (guard_unhovered, guard_unhovered, false);
            }
            // Hover-highlight unlocked text layers when Text tool is idle (no active session).
            if self.active_tool == CanvasTool::Text && !self.text_tool.session_active {
                let hit = self.active_doc().hit_test_text_layer(pos);
                if hit != self.hover_text_layer_id {
                    self.hover_text_layer_id = hit;
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
            } else if self.hover_text_layer_id.is_some() {
                self.hover_text_layer_id = None;
                self.active_doc_mut().mark_overlay_changed();
                return (true, guard_unhovered, true);
            }
            if hover_pose_changed {
                self.active_doc_mut().mark_overlay_changed();
                return (true, guard_unhovered, true);
            }
            return (guard_unhovered, guard_unhovered, false);
        }

        // Temporary hold shortcuts:
        // - Space -> Hand (except while repositioning a VectorPen anchor during drag)
        // - Alt -> Eyedropper (disabled for VectorPen Convert Point, SelectionPen Add/Erase toggle,
        //   and 3D layer camera orbit/zoom mode where Alt adjusts camera distance)
        let vector_pen_dragging = self.active_tool == CanvasTool::VectorPen
            && self.active_doc().vector_pen.drag.is_some();
        let active_is_3d_layer = self
            .active_doc()
            .selected_layer()
            .is_some_and(|l| l.scene_3d.is_some());
        let scene3d_camera_mode = self.scene3d_camera_drag.is_some()
            || self.scene3d_gizmo_drag.is_some()
            || (active_is_3d_layer
                && (self.active_tool == CanvasTool::LayerAdjust
                    || (self.scene3d_orbit_mode
                        && !matches!(
                            self.active_tool,
                            CanvasTool::Hand
                                | CanvasTool::Rotate
                                | CanvasTool::Eyedropper
                                | CanvasTool::Selection
                                | CanvasTool::SelectionPen
                                | CanvasTool::MagicWand
                                | CanvasTool::Text
                        ))));
        let alt_reserved_by_tool = matches!(
            self.active_tool,
            CanvasTool::VectorPen | CanvasTool::SelectionPen
        ) || scene3d_camera_mode;
        let effective_tool = if (modifiers & MOD_SPACE) != 0 && !vector_pen_dragging {
            CanvasTool::Hand
        } else if (modifiers & MOD_ALT) != 0 && !alt_reserved_by_tool {
            CanvasTool::Eyedropper
        } else if device_type == DEVICE_STYLUS_ERASER {
            CanvasTool::Eraser
        } else {
            self.active_tool.clone()
        };

        let history_limit = self.prefs.history_limit as usize;
        let brush_params = self.effective_brush_draw_params();
        let primary_color = self.prefs.primary_color;
        let is_erase_tool = effective_tool == CanvasTool::Eraser
            || self.prefs.brush_tools_eraser_mode
            || (effective_tool == CanvasTool::Pen && brush_params.is_eraser);

        // Pressure source selection ends here. Keep the original pointer identity
        // for shortcuts, erasers and touch policy. Only the raw signal is replaced.
        let tool_supports_pressure = match effective_tool {
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::Spray
            | CanvasTool::Smudge
            | CanvasTool::Liquify => true,
            CanvasTool::SelectionPen => self.prefs.selection_pen_pressure_enabled,
            _ => false,
        };
        let hardware = tool_supports_pressure
            && matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
            && self.prefs.stylus_pressure_enabled;
        let mut contacts = Vec::new();
        let mut virtual_move = false;
        let mut raw_p = pressure.clamp(0.0, 1.0);
        let mut source = if hardware {
            PressureSource::Stylus(raw_p)
        } else {
            PressureSource::Constant
        };
        let mut uses_pressure = source.enabled();
        let mut promoted_start = None;
        if tool_supports_pressure && !(scene3d_camera_mode && (modifiers & MOD_SPACE) == 0) {
            let position = Point2::new(x, y);
            if kind == POINTER_DOWN
                && matches!(device_type, DEVICE_MOUSE | DEVICE_TOUCH)
                && self.appearance_tuning.feature_virtual_pressure
                && self.prefs.simulate_pen_pressure
            {
                source = PressureSource::Virtual(VirtualPressure::new(
                    position,
                    timestamp_ms,
                    self.active_doc().view_zoom,
                ));
                raw_p = 0.0;
                uses_pressure = true;
            } else if matches!(kind, POINTER_MOVE | POINTER_UP)
                && let Some(stroke) = self.active_doc_mut().active_stroke.as_mut()
            {
                if hardware {
                    if let PressureSource::Virtual(pen) = &mut stroke.pressure_source {
                        contacts = pen.take_contacts();
                    }
                    if !stroke.has_curve_control {
                        // XI2 can report zero at contact on a logical mouse,
                        // then identify the pen on its first nonzero sample.
                        // Don't move that later pressure back to the anchor.
                        promoted_start = match stroke.pressure_source {
                            PressureSource::Stylus(_) => None,
                            PressureSource::Constant if stroke.start_raw_pressure == 0.0 => {
                                Some(0.0)
                            }
                            _ => Some(raw_p),
                        };
                    }
                    stroke.pressure_source = PressureSource::Stylus(raw_p);
                } else {
                    match &mut stroke.pressure_source {
                        PressureSource::Virtual(pen) => {
                            (contacts, raw_p) =
                                pen.sample(position, timestamp_ms, kind == POINTER_UP);
                            virtual_move = kind == POINTER_MOVE;
                        }
                        PressureSource::Stylus(last) => {
                            raw_p = if kind == POINTER_UP { 0.0 } else { *last };
                        }
                        PressureSource::Constant => {}
                    }
                }
                uses_pressure = stroke.pressure_source.enabled();
            }
        }
        let mapped_pressure = if uses_pressure {
            self.map_pressure(raw_p)
        } else {
            1.0
        };
        self.stylus_last_raw_pressure = raw_p;
        self.stylus_last_mapped_pressure = if matches!(kind, POINTER_UP | POINTER_CANCEL) {
            if uses_pressure { mapped_pressure } else { 0.0 }
        } else {
            mapped_pressure
        };

        let is_eyedropper = effective_tool == CanvasTool::Eyedropper;
        let is_painting_tool_down = matches!(
            effective_tool,
            CanvasTool::Pen
                | CanvasTool::Eraser
                | CanvasTool::PerspectivePen
                | CanvasTool::Spray
                | CanvasTool::Smudge
                | CanvasTool::Liquify
                | CanvasTool::LayerAdjust
        );
        let is_viewport_tool = matches!(effective_tool, CanvasTool::Hand | CanvasTool::Rotate);
        let is_overlay_tool = matches!(
            effective_tool,
            CanvasTool::Selection
                | CanvasTool::SelectionPen
                | CanvasTool::Shape
                | CanvasTool::PerspectivePen
                | CanvasTool::CurvePen
                | CanvasTool::VectorPen
                | CanvasTool::Text
        ) || self.active_doc().free_transform.is_some()
            || self.active_doc().perspective.active_handle().is_some();

        let is_pure_paint_tool = matches!(
            effective_tool,
            CanvasTool::Pen
                | CanvasTool::Eraser
                | CanvasTool::Spray
                | CanvasTool::Smudge
                | CanvasTool::Liquify
                | CanvasTool::LayerAdjust
        ) && !is_overlay_tool;

        // Suspend background thumbnail worker during active stroke/drag to prevent
        // mid-stroke `Arc<Vec<u32>>` cloning & WinUI 3 `wake_ui()` stalls.
        if kind == POINTER_DOWN && is_painting_tool_down {
            self.thumb_debouncer.set_stroke_active(true);
        }

        let prev_overlay_rev = self.active_doc().overlay_revision;
        let prev_guard_gen = self.text_layer_guard_gen;
        let prev_actions_rev = self.actions.mutation_revision;
        let prev_history_rev = self.active_doc().history_revision;
        let prev_notice = if kind != POINTER_MOVE {
            Some(self.status_notice.clone())
        } else {
            None
        };
        // The virtual pen can release several finalized samples in one
        // packet. Replay each sample for pressure and recording, then paint
        // the combined hollow stroke before the next input transition.
        let hollow = if contacts.len() > 1 && brush_params.is_hollow_active(is_erase_tool) {
            self.active_doc_mut()
                .active_stroke
                .as_mut()
                .and_then(|s| s.begin_hollow_batch(brush_params))
        } else {
            None
        };
        let mut contact_changed = false;
        for sample in contacts {
            self.actions.push_stroke_capture_point(
                sample.position.x,
                sample.position.y,
                sample.pressure,
                0.0,
                0.0,
                sample.timestamp_ms,
            );
            contact_changed |=
                self.apply_virtual_contact(effective_tool.clone(), sample, brush_params);
        }
        if hollow.is_some()
            && let Some(mut session) = self.active_doc_mut().active_stroke.take()
        {
            self.finish_hollow_batch(&mut session, brush_params, hollow);
            self.active_doc_mut().active_stroke = Some(session);
        }
        let stroke_recordable_tool = matches!(
            effective_tool,
            CanvasTool::Pen
                | CanvasTool::Eraser
                | CanvasTool::Spray
                | CanvasTool::Smudge
                | CanvasTool::Liquify
                | CanvasTool::SelectionPen
        );
        // Recorded points re-enter as raw stylus samples on playback.
        let capture_pressure = if uses_pressure {
            raw_p
        } else {
            mapped_pressure
        };
        if self.actions.stroke_capture.is_some()
            && !virtual_move
            && (kind == POINTER_MOVE || (kind == POINTER_UP && uses_pressure))
        {
            self.actions.push_stroke_capture_point(
                x,
                y,
                capture_pressure,
                tilt_x,
                tilt_y,
                timestamp_ms,
            );
        } else if kind == POINTER_CANCEL {
            self.actions.cancel_stroke_capture();
        }

        let had_active_stroke_before_up =
            kind == POINTER_UP && self.active_doc().active_stroke.is_some();

        let changed = match kind {
            POINTER_DOWN => self.pointer_down_impl(
                effective_tool.clone(),
                Point2::new(x, y),
                mapped_pressure,
                raw_p,
                tilt_x,
                tilt_y,
                barrel_rot,
                source,
                device_type,
                modifiers,
                timestamp_ms,
                brush_params,
                primary_color,
                is_erase_tool,
                history_limit,
            ),
            POINTER_MOVE if virtual_move => {
                crate::native_bridge::bump_pixel_revision();
                true
            }
            POINTER_MOVE => self.pointer_move_impl(
                effective_tool.clone(),
                Point2::new(x, y),
                mapped_pressure,
                raw_p,
                tilt_x,
                tilt_y,
                barrel_rot,
                promoted_start,
                modifiers,
                timestamp_ms,
                brush_params,
                primary_color,
            ),
            POINTER_UP | POINTER_CANCEL => self.pointer_up_impl(
                effective_tool.clone(),
                Point2::new(x, y),
                mapped_pressure,
                timestamp_ms,
                modifiers,
                brush_params,
                primary_color,
                is_erase_tool,
                history_limit,
                kind == POINTER_CANCEL,
            ),
            _ => false,
        };

        if kind == POINTER_DOWN {
            if let Some(session) = self.active_doc_mut().active_stroke.as_mut() {
                session.is_freehand_paint = stroke_recordable_tool;
            }
        }

        // Start stroke capture ONLY after `pointer_down_impl` confirmed an active drawing stroke
        // (avoids false captures during Free Transform, perspective handle drags, 3D camera/gizmo
        // drags, locked/text layer rejections, or out-of-selection clicks).
        if kind == POINTER_DOWN && changed && self.active_doc().active_stroke.is_some() {
            let doc_id = self.active_doc().id.clone();
            self.timelapse
                .begin_stroke_tracking(&doc_id, x, y, timestamp_ms);
        }
        if kind == POINTER_DOWN
            && changed
            && stroke_recordable_tool
            && self.actions.is_tool_recording_active()
            && self.active_doc().active_stroke.is_some()
        {
            let stroke_size = match effective_tool {
                CanvasTool::Eraser => self.prefs.eraser_stroke_width,
                CanvasTool::Spray => self.prefs.spray_stroke_width,
                CanvasTool::Smudge => self.prefs.smudge_stroke_width,
                CanvasTool::Liquify => self.prefs.liquify_stroke_width,
                CanvasTool::SelectionPen => self.selection_pen_size,
                _ => self.prefs.pen_stroke_width,
            };
            let capture_erase = if effective_tool == CanvasTool::SelectionPen {
                self.active_doc()
                    .active_stroke
                    .as_ref()
                    .is_some_and(|s| s.selection_pen_erase)
            } else {
                is_erase_tool
            };
            let hardness = self.effective_brush_preset().hardness;
            let opacity = Self::stroke_color_opacity(primary_color);
            let meta = self.build_stroke_record_meta(&effective_tool, false);
            self.actions.begin_stroke_capture(
                effective_tool.clone(),
                primary_color,
                stroke_size,
                opacity,
                hardness,
                capture_erase,
                meta,
                misa_rin_formats::actions::RecordedStrokePoint {
                    x,
                    y,
                    pressure: capture_pressure,
                    tilt_x,
                    tilt_y,
                    dt_ms: 0.0,
                },
                timestamp_ms,
            );
        }

        let hover_cancel_cleared = kind == POINTER_CANCEL
            && (prev_hover_z > 1e-4
                || (matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
                    && prev_hover_active));
        if hover_cancel_cleared {
            self.active_doc_mut().mark_overlay_changed();
        }
        let changed = changed || contact_changed || hover_cancel_cleared;
        if kind == POINTER_UP {
            if changed && had_active_stroke_before_up {
                self.actions.finish_stroke_capture(Some(Point2::new(x, y)));
            } else {
                self.actions.cancel_stroke_capture();
            }
        }

        // Dual-track Timelapse capture:
        // - Mid-stroke: distance + time throttled dirty-rect incremental capture for smooth stroke growth.
        // - Commit (pointer up / instant pointer down commits): full commit frame + active layer 32x32 thumb.
        if changed && !self.actions.is_replaying {
            let is_mid_stroke_paint = kind == POINTER_MOVE
                && matches!(
                    effective_tool,
                    CanvasTool::Pen
                        | CanvasTool::Eraser
                        | CanvasTool::Spray
                        | CanvasTool::Smudge
                        | CanvasTool::Liquify
                )
                && self.active_doc().active_stroke.is_some();
            if is_mid_stroke_paint {
                let dirty_hint = self.active_doc().recording_dirty_rect;
                let evt = self.build_active_tool_timelapse_event(&effective_tool, primary_color);
                self.ensure_active_doc_timelapse();
                let doc = &mut self.documents[self.active_doc_index];
                self.timelapse.maybe_capture_mid_stroke(
                    doc,
                    x,
                    y,
                    timestamp_ms,
                    dirty_hint,
                    Some(evt),
                );
            } else if matches!(kind, POINTER_DOWN | POINTER_UP)
                && self.active_doc().history_revision != prev_history_rev
            {
                // The display may have already consumed the final move.
                let dirty_hint = self.active_doc().recording_dirty_rect;
                let evt = self.build_active_tool_timelapse_event(&effective_tool, primary_color);
                self.capture_active_timelapse_commit(0, dirty_hint, Some(evt), true);
            }
        }

        if kind != POINTER_MOVE {
            let active_now = self.active_doc().active_stroke.is_some()
                || self.active_doc().layer_adjust_preview.is_some()
                || self.scene3d_camera_drag.is_some()
                || self.scene3d_gizmo_drag.is_some();
            self.thumb_debouncer.set_stroke_active(active_now);
        }

        if is_pure_paint_tool && changed && matches!(kind, POINTER_DOWN | POINTER_MOVE | POINTER_UP)
        {
            #[cfg(not(target_family = "wasm"))]
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            #[cfg(target_family = "wasm")]
            let ms = crate::clock::performance_now_ms() - t0;
            self.last_stroke_latency_ms = Some(ms);
        }
        let notice_changed = prev_notice
            .as_deref()
            .is_some_and(|prev| prev != self.status_notice.as_str());
        let guard_changed = self.text_layer_guard_gen != prev_guard_gen;
        let actions_changed = self.actions.mutation_revision != prev_actions_rev;
        let should_wake_ui = match kind {
            POINTER_MOVE => {
                if changed && is_eyedropper {
                    let elapsed = (timestamp_ms - self.last_eyedropper_wake_ms).abs();
                    if elapsed >= 70.0 || self.last_eyedropper_wake_ms < 0.0 {
                        self.last_eyedropper_wake_ms = timestamp_ms;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            POINTER_DOWN => {
                if notice_changed || guard_changed || actions_changed {
                    true
                } else if changed && (is_painting_tool_down || is_viewport_tool) {
                    false
                } else {
                    changed
                }
            }
            POINTER_UP | POINTER_CANCEL => {
                if is_eyedropper {
                    self.last_eyedropper_wake_ms = timestamp_ms;
                    true
                } else {
                    changed || notice_changed || guard_changed || actions_changed
                }
            }
            _ => false,
        };
        let doc_overlay_bumped = self.active_doc().overlay_revision != prev_overlay_rev;
        let overlay_changed = if is_pure_paint_tool || is_viewport_tool {
            doc_overlay_bumped
        } else {
            changed && (kind != POINTER_MOVE || is_overlay_tool || doc_overlay_bumped)
        };
        if should_wake_ui {
            self.bridge_mutated = true;
        }
        crate::native_bridge::sync_freehand_stroke_active_flag(self.is_freehand_stroke_active());
        crate::native_bridge::sync_live_brush_cursor_diameter(self.live_brush_cursor_diameter());
        (changed, should_wake_ui, overlay_changed)
    }

    fn sample_eyedropper_at(&mut self, pos: Point2) -> bool {
        let Some(argb) = self
            .active_doc()
            .sample_composite_argb(pos.x.round() as i32, pos.y.round() as i32)
        else {
            return false;
        };
        let alpha = (argb >> 24) & 0xff;
        if alpha == 0 {
            self.prefs.brush_tools_eraser_mode = true;
            self.status_notice = "已吸取透明像素，切换为透明擦除模式".to_string();
            self.save_preferences_best_effort();
            return true;
        }
        self.prefs.brush_tools_eraser_mode = false;
        self.set_primary_color(0xFF00_0000 | (argb & 0x00FF_FFFF));
        true
    }

    fn constrain_square(start: Point2, current: Point2) -> Point2 {
        let dx = current.x - start.x;
        let dy = current.y - start.y;
        let side = dx.abs().max(dy.abs());
        if side <= 0.0 {
            return current;
        }
        let sx = if dx >= 0.0 { side } else { -side };
        let sy = if dy >= 0.0 { side } else { -side };
        Point2::new(start.x + sx, start.y + sy)
    }

    fn build_selection_preview_points(
        shape: &SelectionShape,
        start: Point2,
        end: Point2,
    ) -> Vec<Point2> {
        let left = start.x.min(end.x);
        let right = start.x.max(end.x);
        let top = start.y.min(end.y);
        let bottom = start.y.max(end.y);
        match shape {
            SelectionShape::Rectangle => vec![
                Point2::new(left, top),
                Point2::new(right, top),
                Point2::new(right, bottom),
                Point2::new(left, bottom),
                Point2::new(left, top),
            ],
            SelectionShape::Ellipse => {
                let cx = (left + right) * 0.5;
                let cy = (top + bottom) * 0.5;
                let rx = (right - left) * 0.5;
                let ry = (bottom - top) * 0.5;
                let segs = 64usize;
                let mut pts = Vec::with_capacity(segs + 1);
                for i in 0..=segs {
                    let t = (i as f64 / segs as f64) * std::f64::consts::TAU;
                    pts.push(Point2::new(cx + rx * t.cos(), cy + ry * t.sin()));
                }
                pts
            }
            SelectionShape::Polygon => vec![start, end],
        }
    }

    fn shape_variant_to_creative(v: &ShapeVariant) -> ShapeToolVariant {
        match v {
            ShapeVariant::Rectangle => ShapeToolVariant::Rectangle,
            ShapeVariant::Ellipse => ShapeToolVariant::Ellipse,
            ShapeVariant::Triangle => ShapeToolVariant::Triangle,
            ShapeVariant::Line => ShapeToolVariant::Line,
        }
    }

    fn build_new_stroke_session(
        &mut self,
        layer_id: String,
        is_erase: bool,
        start_pt: Point2,
        start_r: f32,
        base_radius: f64,
        timestamp_ms: f64,
        pressure_source: PressureSource,
        primary_color: u32,
        custom_mask: Option<(u32, u32, Vec<u8>)>,
        pre_stroke_pixels: Option<std::sync::Arc<Vec<u32>>>,
        layer_drag_backup: Option<std::sync::Arc<Vec<u32>>>,
        overflow_backup: Option<LayerOverflowBuffer>,
        history_pushed: bool,
    ) -> ActiveStrokeSession {
        let mut stabilizer = StrokeStabilizer::new();
        stabilizer.start(start_pt);
        let spray_engine = SplatterSprayEngine::new(
            default_spray_settings(self.prefs.spray_stroke_width),
            (timestamp_ms.to_bits() ^ 0x517C_C1B7_2722_0A95).max(1),
        );
        let brush_dynamics = self.effective_brush_preset().build_dynamics();
        let fuzzy_stroke = pixel_rand01(
            (timestamp_ms.to_bits() & 0xFFFF_FFFF) as u32,
            (timestamp_ms.to_bits() >> 32) as u32,
            0xA5A5_1357,
        ) as f64;
        ActiveStrokeSession {
            layer_id,
            is_erase,
            is_freehand_paint: false,
            last_point: start_pt,
            last_radius: start_r,
            last_timestamp_ms: timestamp_ms,
            pressure_source,
            prev_control_point: start_pt,
            prev_control_radius: start_r,
            has_curve_control: false,
            custom_mask,
            custom_rgba_tip: None,
            custom_extra_masks: Vec::new(),
            custom_frame_selection_mode: 0,
            masked_custom_mask: None,
            pattern_raster: None,
            smudge_state: SmudgeStrokeState::default(),
            stroke_color_argb: primary_color,
            base_radius,
            anchor_point: start_pt,
            pending_start_stamp: false,
            start_raw_pressure: 1.0,
            smoothed_stylus_pressure: None,
            streamline: None,
            pre_stroke_pixels,
            scratch_stamp_points: Vec::new(),
            hollow_stamp_points: Vec::new(),
            defer_hollow: false,
            brush_dynamics,
            speed_smoother: StrokeSpeedSmoother::new(),
            scratch_dabs: Vec::new(),
            scratch_colors: Vec::new(),
            last_tilt_x: 0.0,
            last_tilt_y: 0.0,
            last_barrel_rotation_deg: 0.0,
            last_mapped_pressure: 1.0,
            last_drawing_speed: 0.0,
            last_drawing_angle: 0.0,
            stroke_distance_px: 0.0,
            dab_index: 0,
            fuzzy_stroke,
            stabilizer,
            spray_engine,
            spray_active: false,
            spray_last_tick_ms: timestamp_ms,
            spray_emission_accum: 0.0,
            spray_last_pressure: 1.0,
            stroke_residual: 0.0,
            drag_origin: start_pt,
            rotate_anchor_angle: None,
            selection_additive_drag: false,
            selection_pen_erase: false,
            polygon_points: vec![start_pt],
            layer_drag_backup,
            overflow_backup,
            layer_drag_dx: 0,
            layer_drag_dy: 0,
            text_drag_offset: Point2::ZERO,
            text_drag_moved: false,
            history_pushed,
            tile_undo_active: false,
            seed: 1,
        }
    }

    fn draw_sampled_dabs(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
    ) -> bool {
        if session.scratch_dabs.is_empty() {
            return false;
        }
        if session.pressure_source.enabled() && self.active_doc().in_brush_preview() {
            // Apply after pressure dynamics so curvature, spacing, seeds and
            // the eventual recorded stroke still use the original diameter.
            let min_diameter = 2.0 * streamline::preview_tip_radius(params);
            for dab in &mut session.scratch_dabs {
                dab.diameter = dab.diameter.max(min_diameter);
            }
        }
        let dab_colors =
            (!session.scratch_colors.is_empty()).then_some(session.scratch_colors.as_slice());
        let mut smudge_state = std::mem::take(&mut session.smudge_state);
        let ok = self.draw_brush_dabs_sym(
            &session.layer_id,
            &session.scratch_dabs,
            dab_colors,
            session.stroke_color_argb,
            params,
            session.is_erase,
            session.custom_mask.as_ref(),
            session.brush_assets(),
            Some(&mut smudge_state),
        );
        session.smudge_state = smudge_state;
        ok
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_brush_dabs_sym(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        dab_colors: Option<&[u32]>,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
        smudge_state: Option<&mut SmudgeStrokeState>,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            self.active_doc_mut().draw_brush_dabs_ex_with_smudge(
                layer_id,
                dabs,
                color_argb,
                params,
                erase,
                custom_mask,
                dab_colors,
                assets,
                smudge_state,
            )
        } else {
            let (exp_dabs, exp_colors) =
                expand_brush_dabs_with_symmetry(dabs, dab_colors, &self.symmetry);
            self.active_doc_mut().draw_brush_dabs_ex_with_smudge(
                layer_id,
                &exp_dabs,
                color_argb,
                params,
                erase,
                custom_mask,
                exp_colors.as_deref(),
                assets,
                smudge_state,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_brush_points_sym(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            self.active_doc_mut().draw_brush_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                erase,
                custom_mask,
                assets,
            )
        } else {
            let exp_pts = expand_stamp_points_with_symmetry(points, &self.symmetry);
            self.active_doc_mut().draw_brush_points_ex(
                layer_id,
                &exp_pts,
                color_argb,
                params,
                erase,
                custom_mask,
                assets,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_hollow_stroke_points_sym(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        restore_tile_undo: bool,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            self.active_doc_mut().render_hollow_stroke_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                custom_mask,
                restore_tile_undo,
                assets,
            )
        } else {
            let exp_pts = expand_stamp_points_with_symmetry(points, &self.symmetry);
            self.active_doc_mut().render_hollow_stroke_points_ex(
                layer_id,
                &exp_pts,
                color_argb,
                params,
                custom_mask,
                restore_tile_undo,
                assets,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_brush_stamp_sym(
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
        self.draw_brush_points_sym(
            layer_id,
            &[pt],
            color_argb,
            params,
            erase,
            custom_mask,
            assets,
        )
    }

    fn draw_spray_particles_sym(
        &mut self,
        layer_id: &str,
        points: Vec<f32>,
        color_argb: u32,
        softness: f32,
        erase: bool,
    ) -> bool {
        let final_pts = if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            points
        } else {
            expand_spray_particles_with_symmetry(&points, &self.symmetry)
        };
        self.active_doc_mut()
            .draw_spray_particles(layer_id, final_pts, color_argb, softness, erase)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_smudge_dab_sym(
        &mut self,
        layer_id: &str,
        prev: Point2,
        curr: Point2,
        radius: f64,
        strength: f64,
        softness: f64,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            return self
                .active_doc_mut()
                .apply_smudge_dab(layer_id, prev, curr, radius, strength, softness);
        }
        let prevs = symmetry_transform_points(prev, &self.symmetry);
        let currs = symmetry_transform_points(curr, &self.symmetry);
        let mut ok = false;
        let doc = self.active_doc_mut();
        for (p, c) in prevs.into_iter().zip(currs.into_iter()) {
            ok |= doc.apply_smudge_dab(layer_id, p, c, radius, strength, softness);
        }
        ok
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_liquify_dab_sym(
        &mut self,
        layer_id: &str,
        prev: Point2,
        curr: Point2,
        radius: f64,
        strength: f64,
        softness: f64,
        mix: f64,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            return self
                .active_doc_mut()
                .apply_liquify_dab(layer_id, prev, curr, radius, strength, softness, mix);
        }
        let prevs = symmetry_transform_points(prev, &self.symmetry);
        let currs = symmetry_transform_points(curr, &self.symmetry);
        let mut ok = false;
        let doc = self.active_doc_mut();
        for (p, c) in prevs.into_iter().zip(currs.into_iter()) {
            ok |= doc.apply_liquify_dab(layer_id, p, c, radius, strength, softness, mix);
        }
        ok
    }

    /// Continuous spray particle emission tick for `SprayMode::Splatter` while holding pointer still.
    pub fn handle_spray_tick(&mut self, timestamp_ms: f64) -> bool {
        if spray_mode_from_pref(self.prefs.spray_mode) != SprayMode::Splatter {
            return false;
        }
        let Some(mut session) = self.active_doc_mut().active_stroke.take() else {
            return false;
        };
        if !session.spray_active {
            self.active_doc_mut().active_stroke = Some(session);
            return false;
        }
        let dt_ms = if timestamp_ms.is_finite() && session.spray_last_tick_ms.is_finite() {
            timestamp_ms - session.spray_last_tick_ms
        } else {
            16.0
        };
        if dt_ms <= 0.0 {
            self.active_doc_mut().active_stroke = Some(session);
            return false;
        }
        session.spray_last_tick_ms = timestamp_ms;
        // Clamp dt_sec to 50ms to prevent hitch-induced particle burst snowballs.
        let dt_sec = (dt_ms / 1000.0).clamp(0.0, 0.05);
        let rate =
            (self.prefs.spray_stroke_width.clamp(1.0, 5000.0) * 0.25 + 40.0).clamp(60.0, 600.0);
        let pressure = session.spray_last_pressure.clamp(0.02, 1.0);
        session.spray_emission_accum =
            (session.spray_emission_accum + rate * pressure * dt_sec).min(48.0);
        let count = (session.spray_emission_accum.floor() as usize).min(48);
        let mut drew = false;
        if count > 0 {
            session.spray_emission_accum = (session.spray_emission_accum - count as f64).max(0.0);
            let base_rgba = crate::document::argb_to_rgba_arr(session.stroke_color_argb);
            let particles = session.spray_engine.generate_particles(
                session.last_point,
                count,
                pressure,
                base_rgba,
                None,
            );
            let opacity_mul = Self::spray_splatter_opacity_scale(pressure);
            let mut pts = Vec::with_capacity(particles.len() * 4);
            for p in particles {
                pts.push(p.position.x as f32);
                pts.push(p.position.y as f32);
                pts.push(p.radius as f32);
                pts.push((p.opacity_scale * opacity_mul).clamp(0.0, 1.0) as f32);
            }
            if !pts.is_empty() {
                drew = self.draw_spray_particles_sym(
                    &session.layer_id,
                    pts,
                    session.stroke_color_argb,
                    0.0,
                    session.is_erase,
                );
            }
        }
        let dwell_pos = session.last_point;
        self.active_doc_mut().active_stroke = Some(session);
        if drew && self.actions.stroke_capture.is_some() {
            self.actions
                .push_spray_dwell_point(dwell_pos.x, dwell_pos.y, pressure, timestamp_ms);
        }
        drew
    }

    #[inline]
    fn scene3d_proxy_mode_for_tool(
        tool: &CanvasTool,
        is_erase: bool,
        smudge_enabled: bool,
    ) -> Scene3dProxyMode {
        if is_erase
            || matches!(
                tool,
                CanvasTool::Eraser | CanvasTool::Smudge | CanvasTool::Liquify
            )
            || (*tool == CanvasTool::Pen && smudge_enabled)
        {
            Scene3dProxyMode::Replace
        } else {
            Scene3dProxyMode::Overlay
        }
    }

    fn finish_stroke_undo_or_3d_proxy(
        &mut self,
        layer_id: &str,
        tile_undo_active: bool,
        history_limit: usize,
    ) {
        let doc = self.active_doc_mut();
        if doc.has_active_3d_stroke_proxy(layer_id) {
            let dirty = doc.tile_undo_dirty_canvas_rect();
            doc.discard_tile_undo();
            doc.commit_3d_stroke_proxy(layer_id, dirty, history_limit);
        } else if tile_undo_active {
            doc.commit_tile_undo(history_limit);
        }
    }

    fn cancel_stroke_undo_or_3d_proxy(
        &mut self,
        layer_id: &str,
        tile_undo_active: bool,
        history_pushed: bool,
    ) {
        let is_3d_proxy = self.active_doc().has_active_3d_stroke_proxy(layer_id);
        if is_3d_proxy {
            let doc = self.active_doc_mut();
            doc.discard_tile_undo();
            doc.cancel_3d_stroke_proxy(layer_id);
        } else if tile_undo_active {
            let _ = self.active_doc_mut().cancel_tile_undo();
        } else if history_pushed {
            if self.active_doc_mut().rollback_last_undo() {
                self.schedule_thumbnail_refresh();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pointer_down_impl(
        &mut self,
        tool: CanvasTool,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        pressure_source: PressureSource,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
    ) -> bool {
        self.flush_pending_property_transactions();

        // When Free Transform is active, route to its handles and block painting tools from bleeding through.
        if self.active_doc().free_transform.is_some()
            && !matches!(tool, CanvasTool::Hand | CanvasTool::Rotate)
        {
            let zoom = self.active_doc().view_zoom;
            if let Some(ft) = self.active_doc_mut().free_transform.as_mut() {
                if ft.state.begin_drag(pos, zoom).is_some() {
                    self.active_doc_mut().mark_overlay_changed();
                    return true;
                }
            }
            return false;
        }

        // Check perspective vanishing point drag if perspective guide is visible.
        if self.active_doc().perspective.visible
            && self.active_doc().perspective.mode != CreativePerspectiveMode::Off
            && !matches!(tool, CanvasTool::Hand | CanvasTool::Rotate)
        {
            let hit_r = 16.0 / self.active_doc().view_zoom.max(0.1);
            let before_guide = sanitize_perspective_guide(&self.active_doc().perspective);
            let doc_id = self.active_doc().id.clone();
            if self
                .active_doc_mut()
                .perspective
                .pointer_down(pos, hit_r)
                .is_some()
            {
                self.pending_perspective_undo = Some(PendingPerspectiveTransaction {
                    doc_id,
                    initial_guide: before_guide,
                });
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
        }

        // 3D 图层画布操纵器（Gizmo）手柄命中检测：支持 X/Y/Z 三轴非均匀缩放、单轴旋转与平移
        if self.scene3d_gizmo_mode != misa_rin_creative::Scene3dGizmoMode::None
            && !matches!(
                tool,
                CanvasTool::Hand | CanvasTool::Rotate | CanvasTool::Eyedropper
            )
        {
            let gizmo_hit = {
                let doc = self.active_doc();
                doc.selected_layer().filter(|l| !l.locked).and_then(|l| {
                    let s3d = l.scene_3d.as_deref()?;
                    let ov = compute_scene3d_gizmo_overlay(
                        s3d,
                        doc.width,
                        doc.height,
                        self.scene3d_gizmo_mode,
                        self.scene3d_gizmo_active_axis,
                    )?;
                    let (axis, dir) = hit_test_scene3d_gizmo(&ov, pos, doc.view_zoom)?;
                    Some((
                        l.id.clone(),
                        axis,
                        dir,
                        s3d.params.camera,
                        s3d.params.facial_features.head.scale_xyz,
                        s3d.meta_snapshot(),
                    ))
                })
            };
            if let Some((layer_id, axis, dir, initial_camera, initial_scale_xyz, initial_meta)) =
                gizmo_hit
            {
                self.scene3d_preview_initial_meta = None;
                self.scene3d_gizmo_active_axis = Some(axis);
                self.scene3d_gizmo_drag = Some(Scene3dGizmoDragSession {
                    layer_id,
                    mode: self.scene3d_gizmo_mode,
                    axis,
                    start_pos: pos,
                    last_pos: pos,
                    axis_dir_2d: dir,
                    initial_camera,
                    initial_scale_xyz,
                    initial_meta,
                    moved: false,
                });
                crate::native_bridge::sync_scene3d_camera_dragging_flag(true);
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
        }

        // 3D 图层相机操控：当活动图层是 3D 图层且（LayerAdjust 工具 或 悬浮条旋转模式）时接管拖拽
        let wants_scene3d_camera = self
            .active_doc()
            .selected_layer()
            .is_some_and(|l| l.scene_3d.is_some())
            && (tool == CanvasTool::LayerAdjust
                || (self.scene3d_orbit_mode
                    && !matches!(
                        tool,
                        CanvasTool::Hand
                            | CanvasTool::Rotate
                            | CanvasTool::Eyedropper
                            | CanvasTool::Selection
                            | CanvasTool::SelectionPen
                            | CanvasTool::MagicWand
                            | CanvasTool::Text
                    )));
        if wants_scene3d_camera {
            let Some((layer_id, locked)) = self
                .active_doc()
                .selected_layer()
                .map(|l| (l.id.clone(), l.locked))
            else {
                return false;
            };
            if locked {
                return false;
            }
            if self.guard_active_scene3d_missing() {
                return true;
            }
            self.scene3d_preview_initial_meta = None;
            let Some((initial_camera, initial_meta)) = self
                .active_doc()
                .layer_index(&layer_id)
                .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                .map(|s| (s.params.camera, s.meta_snapshot()))
            else {
                return false;
            };
            self.scene3d_camera_drag = Some(Scene3dCameraDragSession {
                layer_id,
                start_pos: pos,
                last_pos: pos,
                initial_camera,
                initial_meta,
                moved: false,
            });
            crate::native_bridge::sync_scene3d_camera_dragging_flag(true);
            return true;
        }

        // Browsers can compile WebAssembly one function at a time. Isolate the
        // other tool handlers so a pencil tap doesn't compile text or paths.
        // Each closure runs synchronously on the current input event.
        #[cfg_attr(target_family = "wasm", inline(never))]
        #[cfg_attr(not(target_family = "wasm"), inline(always))]
        fn run_tool_handler<T>(handle: impl FnOnce() -> T) -> T {
            handle()
        }

        match tool {
            CanvasTool::Hand => run_tool_handler(|| {
                let session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Rotate => run_tool_handler(|| {
                let (w, h) = (
                    self.active_doc().width as f64,
                    self.active_doc().height as f64,
                );
                let center = Point2::new(w * 0.5, h * 0.5);
                let mut session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                if pos.distance(center) >= 4.0 {
                    session.rotate_anchor_angle = Some((pos.y - center.y).atan2(pos.x - center.x));
                }
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Eyedropper => run_tool_handler(|| {
                let session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                self.sample_eyedropper_at(pos)
            }),
            CanvasTool::Bucket => run_tool_handler(|| {
                let Some((locked, is_text)) = self
                    .active_doc()
                    .selected_layer()
                    .map(|l| (l.locked, l.text.is_some()))
                else {
                    return false;
                };
                if locked {
                    return false;
                }
                if is_text {
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                if self.guard_active_scene3d_missing()
                    || self.guard_active_scene3d_sublayer_locked()
                {
                    return true;
                }
                if !self.active_doc().is_point_inside_selection(pos) {
                    return false;
                }
                let tol = self.prefs.bucket_tolerance as i32;
                let gap = self.prefs.bucket_fill_gap as i32;
                let aa = self.prefs.bucket_antialias_level as i32;
                let all_layers = self.prefs.bucket_sample_all_layers;
                let contiguous = self.prefs.bucket_contiguous;
                let swallow = self.prefs.bucket_swallow_color_line;
                let swallow_mode =
                    swallow_mode_from_pref(self.prefs.bucket_swallow_color_line_mode);
                let fx = pos.x.round() as i32;
                let fy = pos.y.round() as i32;
                let filled = self.active_doc_mut().apply_bucket_fill(
                    fx,
                    fy,
                    primary_color,
                    tol,
                    gap,
                    aa,
                    all_layers,
                    contiguous,
                    swallow,
                    swallow_mode,
                    history_limit,
                );
                if filled && self.actions.is_recording_active() {
                    self.actions.record_command(
                        "misarin.canvas_bucket_fill",
                        json!({
                            "x": fx as i64,
                            "y": fy as i64,
                            "tolerance": tol as i64,
                            "fill_gap": gap as i64,
                            "antialias_level": aa as i64,
                            "sample_all_layers": all_layers,
                            "contiguous": contiguous,
                            "swallow_color_line": swallow,
                        }),
                        Some(misa_rin_formats::actions::LayerTargetRef::Active),
                        "油漆桶填充",
                        format!("坐标 ({fx}, {fy}) · 容差 {tol}"),
                        vec![
                            format!("位置: ({fx}, {fy})"),
                            format!("容差: {tol}, 间隙闭合: {gap}, 抗锯齿: {aa}"),
                            format!("连续: {}, 取样全部图层: {}", contiguous, all_layers),
                        ],
                        false,
                    );
                }
                filled
            }),
            CanvasTool::MagicWand => run_tool_handler(|| {
                let tol = self.prefs.magic_wand_tolerance as i32;
                let additive = self.selection_additive || (modifiers & MOD_SHIFT) != 0;
                let wx = pos.x.round() as i32;
                let wy = pos.y.round() as i32;
                let ok =
                    self.active_doc_mut()
                        .apply_magic_wand(wx, wy, tol, additive, history_limit);
                if ok && self.actions.is_recording_active() {
                    self.actions.record_command(
                        "misarin.canvas_magic_wand",
                        json!({
                            "x": wx as i64,
                            "y": wy as i64,
                            "tolerance": tol as i64,
                            "additive": additive,
                        }),
                        None,
                        "魔棒选区",
                        format!("坐标 ({wx}, {wy}) · 容差 {tol}"),
                        vec![
                            format!("位置: ({wx}, {wy})"),
                            format!("容差: {tol}, 累加: {additive}"),
                        ],
                        false,
                    );
                }
                ok
            }),
            CanvasTool::PerspectivePen => run_tool_handler(|| {
                let perspective_active = self.active_doc().perspective.enabled
                    && self.active_doc().perspective.visible
                    && self.active_doc().perspective.mode != CreativePerspectiveMode::Off;
                if !perspective_active {
                    self.status_notice =
                        "请先开启透视辅助线（一点/两点/三点透视）后再使用透视笔".to_string();
                    let doc = self.active_doc_mut();
                    doc.perspective_pen_preview = None;
                    doc.mark_overlay_changed();
                    return true;
                }
                let Some((layer_id, locked, is_text)) = self
                    .active_doc()
                    .selected_layer()
                    .map(|l| (l.id.clone(), l.locked, l.text.is_some()))
                else {
                    return false;
                };
                if locked {
                    return false;
                }
                if is_text {
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                if self.guard_active_scene3d_missing()
                    || self.guard_active_scene3d_sublayer_locked()
                {
                    return true;
                }
                if !self.active_doc().is_point_inside_selection(pos) {
                    return false;
                }
                let existing_anchor = self
                    .active_doc()
                    .perspective_pen_preview
                    .as_ref()
                    .map(|p| p.anchor);
                match existing_anchor {
                    None => {
                        // 1st click: place start anchor only (no pixel stroke yet).
                        let doc = self.active_doc_mut();
                        doc.perspective_pen_preview = Some(PerspectivePenPreview {
                            anchor: pos,
                            target: pos,
                            snapped: pos,
                            valid: true,
                        });
                        doc.mark_overlay_changed();
                        true
                    }
                    Some(anchor) => {
                        let snap = self.active_doc().perspective.preview_snap(anchor, pos);
                        let (snapped, valid) = match snap {
                            Some(res) => (res.snapped, res.within_tolerance),
                            None => (pos, false),
                        };
                        if !valid {
                            self.status_notice =
                                "线段未对齐透视方向，请调整角度后再点击落笔".to_string();
                            let doc = self.active_doc_mut();
                            doc.perspective_pen_preview = Some(PerspectivePenPreview {
                                anchor,
                                target: pos,
                                snapped,
                                valid: false,
                            });
                            doc.mark_overlay_changed();
                            return true;
                        }
                        // 2nd click valid: commit full perspective-aligned line and clear anchor.
                        let base_r = ((self.prefs.pen_stroke_width * 0.5)
                            * pressure.clamp(0.05, 1.0))
                        .max(0.5) as f32;
                        let brush_tip = self.resolve_active_brush_tip();
                        let custom_mask = brush_tip.as_ref().map(|t| t.custom_mask.clone());
                        let masked_custom_mask = self.resolve_active_masked_brush_mask();
                        let pattern_raster = self.resolve_active_pattern_raster();
                        let assets = BrushRenderAssets {
                            masked_custom_mask: masked_custom_mask
                                .as_ref()
                                .map(|(w, h, d)| (*w, *h, d.as_slice())),
                            pattern_raster: pattern_raster
                                .as_ref()
                                .map(|(w, h, d)| (*w, *h, d.as_slice())),
                            rgba_tip: brush_tip
                                .as_ref()
                                .and_then(|t| t.rgba_tip.as_ref())
                                .map(|(w, h, d)| (*w, *h, d.as_slice())),
                            extra_masks: brush_tip
                                .as_ref()
                                .filter(|t| !t.extra_masks.is_empty())
                                .map(|t| t.extra_masks.as_slice()),
                            frame_selection_mode: brush_tip
                                .as_ref()
                                .map(|t| t.frame_selection_mode)
                                .unwrap_or(0),
                        };
                        let max_seg = (self.prefs.pen_stroke_width * 0.5).clamp(2.0, 6.0);
                        let pts = ShapeGenerator::densify_polyline(&[anchor, snapped], max_seg);
                        let is_3d_layer = self
                            .active_doc()
                            .layer_index(&layer_id)
                            .is_some_and(|i| self.active_doc().layers[i].scene_3d.is_some());
                        if is_3d_layer {
                            let mode = if is_erase {
                                Scene3dProxyMode::Replace
                            } else {
                                Scene3dProxyMode::Overlay
                            };
                            self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode);
                        }
                        self.active_doc_mut()
                            .begin_tile_undo(&layer_id, history_limit);
                        if pts.len() < 2 {
                            self.draw_brush_stamp_sym(
                                &layer_id,
                                anchor.x as f32,
                                anchor.y as f32,
                                base_r,
                                primary_color,
                                params,
                                is_erase,
                                custom_mask.as_ref(),
                                1,
                                assets,
                            );
                        } else {
                            let mut batch = Vec::new();
                            let mut residual = 0.0f32;
                            let cm_dims = custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
                            for (i, seg) in pts.windows(2).enumerate() {
                                cpu_brush_sample_segment_points_with_residual(
                                    &mut batch,
                                    seg[0].x as f32,
                                    seg[0].y as f32,
                                    seg[1].x as f32,
                                    seg[1].y as f32,
                                    base_r,
                                    base_r,
                                    params.shape,
                                    i == 0,
                                    params.random_rotation,
                                    params.smooth_rotation,
                                    (i as u32).wrapping_add(1),
                                    params.rotation_jitter,
                                    params.spacing,
                                    params.scatter,
                                    params.snap_to_pixel,
                                    cm_dims,
                                    &mut residual,
                                );
                            }
                            let end_step =
                                (base_r.abs().max(0.5) * 2.0 * params.spacing.clamp(0.02, 2.5))
                                    .max(0.35);
                            if params.is_hollow_active(is_erase) {
                                if residual >= (end_step * 0.25).min(0.5) {
                                    batch.push(StampPoint {
                                        x: snapped.x as f32,
                                        y: snapped.y as f32,
                                        radius: base_r,
                                        alpha: 1.0,
                                        rot_sin: 0.0,
                                        rot_cos: 1.0,
                                    });
                                }
                                self.render_hollow_stroke_points_sym(
                                    &layer_id,
                                    &batch,
                                    primary_color,
                                    params,
                                    custom_mask.as_ref(),
                                    false,
                                    assets,
                                );
                            } else {
                                self.draw_brush_points_sym(
                                    &layer_id,
                                    &batch,
                                    primary_color,
                                    params,
                                    is_erase,
                                    custom_mask.as_ref(),
                                    assets,
                                );
                                if residual >= (end_step * 0.25).min(0.5) {
                                    self.draw_brush_stamp_sym(
                                        &layer_id,
                                        snapped.x as f32,
                                        snapped.y as f32,
                                        base_r,
                                        primary_color,
                                        params,
                                        is_erase,
                                        custom_mask.as_ref(),
                                        (pts.len() as u32).wrapping_add(1),
                                        assets,
                                    );
                                }
                            }
                        }
                        self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
                        if self.actions.is_tool_recording_active() {
                            let rec_p = if pressure_source.enabled() {
                                raw_pressure.clamp(0.05, 1.0)
                            } else {
                                1.0
                            };
                            let hardness = self.effective_brush_preset().hardness;
                            let opacity = Self::stroke_color_opacity(primary_color);
                            let meta = self.build_stroke_record_meta(&CanvasTool::Pen, true);
                            self.actions.record_brush_stroke_with_meta(
                                &CanvasTool::Pen,
                                vec![
                                    misa_rin_formats::actions::RecordedStrokePoint {
                                        x: anchor.x,
                                        y: anchor.y,
                                        pressure: rec_p,
                                        tilt_x,
                                        tilt_y,
                                        dt_ms: 0.0,
                                    },
                                    misa_rin_formats::actions::RecordedStrokePoint {
                                        x: snapped.x,
                                        y: snapped.y,
                                        pressure: rec_p,
                                        tilt_x,
                                        tilt_y,
                                        dt_ms: 16.0,
                                    },
                                ],
                                primary_color,
                                self.prefs.pen_stroke_width,
                                opacity,
                                hardness,
                                is_erase,
                                meta,
                            );
                        }
                        let doc = self.active_doc_mut();
                        doc.perspective_pen_preview = None;
                        doc.last_brush_anchor = Some(snapped);
                        doc.mark_overlay_changed();
                        self.schedule_thumbnail_refresh();
                        true
                    }
                }
            }),
            CanvasTool::CurvePen => run_tool_handler(|| {
                // Cmd/Ctrl + click disconnects active anchor cleanly.
                if (modifiers & (MOD_META | MOD_CTRL)) != 0
                    && (self.active_doc().curve_pen_state.anchor.is_some()
                        || self.active_doc().curve_pen_state.placing_segment)
                {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state = CurvePenInteractiveState::default();
                    doc.curve_pen.clear();
                    doc.mark_overlay_changed();
                    self.status_notice = "已断开曲线笔锚点".to_string();
                    return true;
                }
                // Rapid double-click finishes the active curve chain without stamping or creating undo.
                let zoom = self.active_doc().view_zoom.max(0.25);
                let dbl_dist = 10.0 / zoom;
                let is_double_click = {
                    let cs = &self.active_doc().curve_pen_state;
                    cs.anchor.is_some()
                        && cs
                            .last_commit_ms
                            .is_some_and(|t| (timestamp_ms - t).abs() <= 320.0)
                        && cs
                            .last_commit_pos
                            .is_some_and(|p| p.distance(pos) <= dbl_dist)
                };
                if is_double_click {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state = CurvePenInteractiveState::default();
                    doc.curve_pen.clear();
                    doc.mark_overlay_changed();
                    self.status_notice = "已完成曲线落笔".to_string();
                    return true;
                }
                let Some((layer_id, locked, is_text)) = self
                    .active_doc()
                    .selected_layer()
                    .map(|l| (l.id.clone(), l.locked, l.text.is_some()))
                else {
                    return false;
                };
                if locked {
                    return false;
                }
                if is_text {
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                if self.guard_active_scene3d_missing()
                    || self.guard_active_scene3d_sublayer_locked()
                {
                    return true;
                }
                let current_anchor = self.active_doc().curve_pen_state.anchor;
                self.active_doc_mut().perspective.reset_lock();
                let snapped = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(pos, current_anchor);
                if !self.active_doc().is_point_inside_selection(snapped) {
                    return false;
                }
                let base_r = (self.prefs.pen_stroke_width * 0.5).max(0.5);
                let sim_p = self.appearance_tuning.feature_virtual_pressure
                    && self.prefs.simulate_pen_pressure;
                if current_anchor.is_none() {
                    // When virtual pressure is active, the curve must taper from 0 at the start tip;
                    // stamping an initial full-radius dot here would leave a large round blob at the start.
                    if !sim_p {
                        let custom_mask = self.resolve_active_custom_brush_mask();
                        let start_r = (base_r * pressure.clamp(0.05, 1.0)).max(0.5) as f32;
                        let is_3d_layer = self
                            .active_doc()
                            .layer_index(&layer_id)
                            .is_some_and(|i| self.active_doc().layers[i].scene_3d.is_some());
                        {
                            let doc = self.active_doc_mut();
                            if is_3d_layer {
                                let mode = if is_erase {
                                    Scene3dProxyMode::Replace
                                } else {
                                    Scene3dProxyMode::Overlay
                                };
                                doc.begin_3d_stroke_proxy(&layer_id, mode);
                            }
                            doc.begin_tile_undo(&layer_id, history_limit);
                            doc.draw_brush_stamp_params(
                                &layer_id,
                                snapped.x as f32,
                                snapped.y as f32,
                                start_r,
                                primary_color,
                                params,
                                is_erase,
                                custom_mask.as_ref(),
                                1,
                            );
                        }
                        self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
                        if self.actions.is_tool_recording_active() {
                            let rec_p = if pressure_source.enabled() {
                                raw_pressure.clamp(0.05, 1.0)
                            } else {
                                1.0
                            };
                            let hardness = self.effective_brush_preset().hardness;
                            let opacity = Self::stroke_color_opacity(primary_color);
                            let meta = self.build_stroke_record_meta(&CanvasTool::Pen, true);
                            self.actions.record_brush_stroke_with_meta(
                                &CanvasTool::Pen,
                                vec![misa_rin_formats::actions::RecordedStrokePoint {
                                    x: snapped.x,
                                    y: snapped.y,
                                    pressure: rec_p,
                                    tilt_x,
                                    tilt_y,
                                    dt_ms: 0.0,
                                }],
                                primary_color,
                                self.prefs.pen_stroke_width,
                                opacity,
                                hardness,
                                is_erase,
                                meta,
                            );
                        }
                    }
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state = CurvePenInteractiveState {
                        anchor: Some(snapped),
                        pending_end: None,
                        drag_origin: None,
                        drag_delta: Point2::ZERO,
                        control_point: None,
                        preview_points: Vec::new(),
                        placing_segment: false,
                        last_commit_ms: Some(timestamp_ms),
                        last_commit_pos: Some(pos),
                    };
                    doc.curve_pen.clear();
                    doc.mark_overlay_changed();
                    if !sim_p {
                        self.schedule_thumbnail_refresh();
                    }
                    return true;
                }
                // 2nd+ press: begin bending quadratic Bézier segment from anchor -> snapped.
                let start = current_anchor.unwrap();
                let ctrl =
                    CurvePenPath::compute_quadratic_control_point(start, snapped, Point2::ZERO);
                let bounds = CanvasBounds::new(
                    self.active_doc().width as f64,
                    self.active_doc().height as f64,
                );
                let sampled =
                    CurvePenPath::sample_quadratic_segment(start, ctrl, snapped, 2.5, Some(bounds));
                let preview_points: Vec<Point2> = sampled.iter().map(|s| s.position).collect();
                {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state.pending_end = Some(snapped);
                    doc.curve_pen_state.drag_origin = Some(snapped);
                    doc.curve_pen_state.drag_delta = Point2::ZERO;
                    doc.curve_pen_state.control_point = Some(ctrl);
                    doc.curve_pen_state.preview_points = preview_points;
                    doc.curve_pen_state.placing_segment = true;
                    doc.mark_overlay_changed();
                }
                let custom_mask = self.resolve_active_custom_brush_mask();
                let session = self.build_new_stroke_session(
                    layer_id,
                    is_erase,
                    snapped,
                    (base_r as f32).max(0.5),
                    base_r,
                    timestamp_ms,
                    pressure_source,
                    primary_color,
                    custom_mask,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::VectorPen => run_tool_handler(|| {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let auto_add_delete = self.vector_pen_auto_add_delete;
                let changed = self.active_doc_mut().vector_pen.pointer_down(
                    pos,
                    zoom,
                    modifiers,
                    auto_add_delete,
                );
                if changed {
                    self.active_doc_mut().mark_overlay_changed();
                }
                if self.active_doc().vector_pen.drag.is_some() {
                    let session = self.build_new_stroke_session(
                        String::new(),
                        false,
                        pos,
                        1.0,
                        1.0,
                        timestamp_ms,
                        PressureSource::Constant,
                        primary_color,
                        None,
                        None,
                        None,
                        None,
                        false,
                    );
                    self.active_doc_mut().active_stroke = Some(session);
                }
                changed
            }),
            CanvasTool::Selection => run_tool_handler(|| {
                if self.selection_shape == SelectionShape::Polygon {
                    const CLOSE_THRESH: f64 = 8.0;
                    const DOUBLE_TAP_MS: f64 = 300.0;
                    let is_double_tap = self
                        .active_doc()
                        .polygon_last_tap_ms
                        .map(|t| (timestamp_ms - t).abs() <= DOUBLE_TAP_MS)
                        .unwrap_or(false)
                        && self
                            .active_doc()
                            .polygon_last_tap_pos
                            .map(|p| p.distance(pos) <= CLOSE_THRESH)
                            .unwrap_or(false);
                    if self.active_doc().polygon_selection_points.is_empty() {
                        let additive = (self.selection_additive || (modifiers & MOD_SHIFT) != 0)
                            && self.active_doc().selection_mask.is_some();
                        let doc = self.active_doc_mut();
                        doc.polygon_selection_additive = additive;
                        doc.polygon_selection_points.push(pos);
                        doc.polygon_last_tap_ms = Some(timestamp_ms);
                        doc.polygon_last_tap_pos = Some(pos);
                        doc.selection_preview = Some(SelectionPreviewOverlay {
                            shape: SelectionShape::Polygon,
                            additive,
                            start: pos,
                            end: pos,
                            closed: false,
                            points: vec![pos],
                            hover: Some(pos),
                        });
                        doc.mark_overlay_changed();
                        return true;
                    }
                    let first = self.active_doc().polygon_selection_points[0];
                    let close_to_first = first.distance(pos) <= CLOSE_THRESH;
                    let count = self.active_doc().polygon_selection_points.len();
                    if (is_double_tap || close_to_first) && count >= 3 {
                        let mut pts = self.active_doc().polygon_selection_points.clone();
                        if !close_to_first
                            && pts.last().map(|p| p.distance(pos) > 1.0).unwrap_or(true)
                        {
                            pts.push(pos);
                        }
                        let additive = self.active_doc().polygon_selection_additive;
                        let doc = self.active_doc_mut();
                        doc.push_undo(history_limit);
                        doc.set_selection_polygon(&pts, additive);
                        doc.polygon_selection_points.clear();
                        doc.polygon_selection_additive = false;
                        doc.polygon_last_tap_ms = None;
                        doc.polygon_last_tap_pos = None;
                        doc.selection_preview = None;
                        doc.mark_overlay_changed();
                        if self.actions.is_recording_active() {
                            let coords: Vec<[f64; 2]> = pts.iter().map(|p| [p.x, p.y]).collect();
                            let points_json =
                                serde_json::to_string(&coords).unwrap_or_else(|_| "[]".to_string());
                            self.actions.record_command(
                                "misarin.canvas_select_polygon",
                                json!({
                                    "points_json": points_json,
                                    "additive": additive,
                                }),
                                None,
                                "多边形选区",
                                format!("{} 个顶点", pts.len()),
                                vec![format!("顶点数: {}, 累加: {additive}", pts.len())],
                                false,
                            );
                        }
                        return true;
                    }
                    let doc = self.active_doc_mut();
                    doc.polygon_selection_points.push(pos);
                    doc.polygon_last_tap_ms = Some(timestamp_ms);
                    doc.polygon_last_tap_pos = Some(pos);
                    let pts = doc.polygon_selection_points.clone();
                    let additive = doc.polygon_selection_additive;
                    doc.selection_preview = Some(SelectionPreviewOverlay {
                        shape: SelectionShape::Polygon,
                        additive,
                        start: pts[0],
                        end: pos,
                        closed: false,
                        points: pts,
                        hover: Some(pos),
                    });
                    doc.mark_overlay_changed();
                    return true;
                }

                // Rectangle / Ellipse selection: update ONLY `selection_preview` during drag.
                let additive = (self.selection_additive || (modifiers & MOD_SHIFT) != 0)
                    && self.active_doc().selection_mask.is_some();
                let shape = self.selection_shape.clone();
                let preview_pts = Self::build_selection_preview_points(&shape, pos, pos);
                {
                    let doc = self.active_doc_mut();
                    doc.selection_preview = Some(SelectionPreviewOverlay {
                        shape,
                        additive,
                        start: pos,
                        end: pos,
                        closed: true,
                        points: preview_pts,
                        hover: None,
                    });
                    doc.mark_overlay_changed();
                }
                let mut session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                session.selection_additive_drag = additive;
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::SelectionPen => run_tool_handler(|| {
                let erase = (self.selection_pen_mode == SelectionPenMode::Erase)
                    ^ ((modifiers & MOD_ALT) != 0);
                let base_r = (self.selection_pen_size * 0.5).max(0.5);
                let use_pressure =
                    self.prefs.selection_pen_pressure_enabled && pressure_source.enabled();
                let eff_p = if use_pressure {
                    pressure.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let pen_r = if use_pressure {
                    Self::selection_pen_radius_for_pressure(base_r, eff_p)
                } else {
                    base_r
                };
                let should_paint = !erase || self.active_doc().selection_mask.is_some();
                if should_paint {
                    let before_mask = self.active_doc().selection_mask.clone();
                    self.active_doc_mut()
                        .push_selection_undo(before_mask, history_limit);
                    self.active_doc_mut()
                        .paint_selection_circle(pos.x, pos.y, pen_r, erase);
                }
                let mut session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    pen_r as f32,
                    base_r,
                    timestamp_ms,
                    if self.prefs.selection_pen_pressure_enabled {
                        pressure_source
                    } else {
                        PressureSource::Constant
                    },
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    should_paint,
                );
                session.start_raw_pressure = raw_pressure.clamp(0.0, 1.0);
                session.last_mapped_pressure = eff_p;
                session.smoothed_stylus_pressure = use_pressure.then_some(eff_p);
                session.selection_pen_erase = erase;
                self.active_doc_mut().active_stroke = Some(session);
                should_paint
            }),
            CanvasTool::Text => run_tool_handler(|| {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let cmd_or_ctrl = (modifiers & (MOD_CTRL | MOD_META)) != 0;
                let shift = (modifiers & MOD_SHIFT) != 0;

                // Case 1: Active text session hit-testing (Rotate -> 8 Resize handles -> Border/Cmd+Interior Move -> Interior Caret/Select).
                if self.text_tool.session_active {
                    let geom_opt = self.ensure_text_geometry();
                    let (dx, dy) = self.active_text_drag_offset();
                    if let Some(geom) = geom_opt {
                        // 1a. Rotate handle
                        if let Some(handle) = self.text_editor.hit_test_handles(pos, zoom, dx, dy) {
                            if handle == TextHandleKind::Rotate {
                                self.text_editor.pointer_drag_initial_snapshot =
                                    Some(self.capture_text_draft_snapshot());
                                let c = geom
                                    .local_to_canvas(geom.box_width * 0.5, geom.box_height * 0.5);
                                let center = [(c[0] + dx) as f64, (c[1] + dy) as f64];
                                let start_angle = (pos.y - center[1]).atan2(pos.x - center[0]);
                                self.text_editor.pointer_mode = TextPointerMode::Rotating {
                                    center,
                                    start_angle_rad: start_angle,
                                    start_rotation_deg: self.text_tool.rotation_deg,
                                };
                                self.text_editor.hover_cursor = "rotate";
                                let session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                self.active_doc_mut().active_stroke = Some(session);
                                self.active_doc_mut().mark_overlay_changed();
                                return true;
                            }

                            // 1b. 8 resize handles
                            self.text_editor.pointer_drag_initial_snapshot =
                                Some(self.capture_text_draft_snapshot());
                            let bw = (geom.box_width as f64).max(1.0);
                            let bh = (geom.box_height as f64).max(1.0);
                            let anchor_local = resize_anchor_local(handle, bw, bh);
                            let ac = geom
                                .local_to_canvas(anchor_local[0] as f32, anchor_local[1] as f32);
                            let anchor_canvas = [(ac[0] + dx) as f64, (ac[1] + dy) as f64];
                            let is_corner = is_corner_handle(handle);
                            let scale_font = if !self.text_tool.is_box_mode {
                                is_corner
                            } else {
                                is_corner && cmd_or_ctrl
                            };
                            self.text_editor.pointer_mode = TextPointerMode::Resizing {
                                handle,
                                start_origin: Point2::new(
                                    self.text_tool.origin_x,
                                    self.text_tool.origin_y,
                                ),
                                start_box_w: bw,
                                start_box_h: bh,
                                start_font_size: self.text_tool.font_size.clamp(6.0, 1000.0),
                                start_rotation_deg: self.text_tool.rotation_deg,
                                start_is_box_mode: self.text_tool.is_box_mode,
                                start_box_width_opt: self.text_tool.box_width,
                                start_box_height_opt: self.text_tool.box_height,
                                anchor_local,
                                anchor_canvas,
                                scale_font,
                            };
                            self.text_editor.hover_cursor = crate::text_editor::cursor_for_handle(
                                handle,
                                self.text_tool.rotation_deg,
                            );
                            let session = self.build_new_stroke_session(
                                self.active_doc().selected_layer_id.clone(),
                                false,
                                pos,
                                1.0,
                                1.0,
                                timestamp_ms,
                                PressureSource::Constant,
                                primary_color,
                                None,
                                None,
                                None,
                                None,
                                false,
                            );
                            self.active_doc_mut().active_stroke = Some(session);
                            self.active_doc_mut().mark_overlay_changed();
                            return true;
                        }

                        // 1c & 1d. Border band or Interior hit
                        match self.text_editor.hit_test_box(pos, zoom, dx, dy) {
                            TextBoxHit::Border => {
                                self.text_editor.pointer_drag_initial_snapshot =
                                    Some(self.capture_text_draft_snapshot());
                                let start_origin =
                                    Point2::new(self.text_tool.origin_x, self.text_tool.origin_y);
                                self.text_drag_start_origin = start_origin;
                                self.text_editor.pointer_mode = TextPointerMode::Moving {
                                    start_pointer: pos,
                                    start_origin,
                                    moved: false,
                                };
                                self.text_editor.hover_cursor = "move";
                                let mut session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                session.text_drag_offset =
                                    Point2::new(start_origin.x - pos.x, start_origin.y - pos.y);
                                self.active_doc_mut().active_stroke = Some(session);
                                return true;
                            }
                            TextBoxHit::Interior if cmd_or_ctrl => {
                                self.text_editor.pointer_drag_initial_snapshot =
                                    Some(self.capture_text_draft_snapshot());
                                let start_origin =
                                    Point2::new(self.text_tool.origin_x, self.text_tool.origin_y);
                                self.text_drag_start_origin = start_origin;
                                self.text_editor.pointer_mode = TextPointerMode::Moving {
                                    start_pointer: pos,
                                    start_origin,
                                    moved: false,
                                };
                                self.text_editor.hover_cursor = "move";
                                let mut session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                session.text_drag_offset =
                                    Point2::new(start_origin.x - pos.x, start_origin.y - pos.y);
                                self.active_doc_mut().active_stroke = Some(session);
                                return true;
                            }
                            TextBoxHit::Interior => {
                                if self.text_editor.has_preedit() {
                                    self.commit_preedit_into_text();
                                    self.rebuild_active_text_preview();
                                }
                                let hit_geom = self.text_editor.geometry.as_ref().unwrap_or(&geom);
                                let raw_off =
                                    hit_geom.hit_test_canvas(pos.x as f32 - dx, pos.y as f32 - dy);
                                let offset = TextEditorState::clamp_char_boundary(
                                    &self.text_tool.text,
                                    raw_off,
                                );
                                if shift {
                                    self.text_editor.cursor_byte = offset;
                                } else {
                                    self.text_editor.anchor_byte = offset;
                                    self.text_editor.cursor_byte = offset;
                                }
                                self.text_editor.preferred_axis = None;
                                self.text_editor.bump_caret_rev();
                                self.text_editor.pointer_mode = TextPointerMode::Selecting;
                                self.text_editor.hover_cursor = "ibeam";
                                let session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                self.active_doc_mut().active_stroke = Some(session);
                                self.active_doc_mut().mark_overlay_changed();
                                return true;
                            }
                            TextBoxHit::Outside => {}
                        }
                    }
                }

                // Case 2: Hit-test existing visible text layers top-to-bottom (including locked check).
                if let Some((hit_id, is_locked)) = self.active_doc().hit_test_text_layer_any(pos) {
                    if is_locked {
                        self.status_notice = "该文本图层已锁定，无法编辑".to_string();
                        return true;
                    }
                    if let Err(err) = self.begin_edit_text_layer(&hit_id) {
                        self.status_notice = err;
                        return true;
                    }
                    // Immediately place caret at the clicked glyph and enter Selecting mode.
                    if let Some(geom) = self.ensure_text_geometry() {
                        let raw_off = geom.hit_test_canvas(pos.x as f32, pos.y as f32);
                        let offset =
                            TextEditorState::clamp_char_boundary(&self.text_tool.text, raw_off);
                        self.text_editor.anchor_byte = offset;
                        self.text_editor.cursor_byte = offset;
                        self.text_editor.preferred_axis = None;
                        self.text_editor.bump_caret_rev();
                    }
                    self.text_editor.pointer_mode = TextPointerMode::Selecting;
                    self.text_editor.hover_cursor = "ibeam";
                    let session = self.build_new_stroke_session(
                        self.active_doc().selected_layer_id.clone(),
                        false,
                        pos,
                        1.0,
                        1.0,
                        timestamp_ms,
                        PressureSource::Constant,
                        self.prefs.primary_color,
                        None,
                        None,
                        None,
                        None,
                        false,
                    );
                    self.active_doc_mut().active_stroke = Some(session);
                    self.active_doc_mut().mark_overlay_changed();
                    return true;
                }

                // Case 3: Clicked blank canvas -> commit previous session (silently cancels if empty),
                // open a fresh empty text session, and enter CreatingBox (point text on click, area box on drag).
                let _ = self.commit_text_session();
                self.text_tool.session_active = true;
                self.text_tool.session_seq = self.text_tool.session_seq.saturating_add(1);
                self.text_tool.editing_layer_id = None;
                self.text_tool.text.clear();
                self.text_tool.origin_x = pos.x;
                self.text_tool.origin_y = pos.y;
                self.text_tool.rotation_deg = 0.0;
                self.text_tool.box_width = None;
                self.text_tool.box_height = None;
                self.text_tool.is_box_mode = false;
                self.hover_text_layer_id = None;
                self.text_editor.reset_for_text("", false);
                self.text_editor.pointer_mode = TextPointerMode::CreatingBox {
                    start: pos,
                    current: pos,
                    is_box: false,
                };
                self.rebuild_active_text_preview();
                self.text_drag_start_origin = pos;
                let session = self.build_new_stroke_session(
                    self.active_doc().selected_layer_id.clone(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                self.sync_text_editing_flag();
                true
            }),
            CanvasTool::LayerAdjust => run_tool_handler(|| {
                let movable_ids: Vec<String> = {
                    let doc = self.active_doc();
                    doc.effective_selected_layer_ids()
                        .into_iter()
                        .filter(|id| {
                            doc.layer_index(id).is_some_and(|idx| {
                                !doc.layers[idx].locked && doc.layers[idx].scene_3d.is_none()
                            })
                        })
                        .collect()
                };
                if movable_ids.is_empty() {
                    return false;
                }
                let primary_id = movable_ids
                    .iter()
                    .find(|id| id.as_str() == self.active_doc().selected_layer_id.as_str())
                    .cloned()
                    .unwrap_or_else(|| movable_ids[0].clone());
                let crop_outside = self.prefs.layer_adjust_crop_outside;
                if !self
                    .active_doc_mut()
                    .begin_layers_adjust_preview(&movable_ids, crop_outside)
                {
                    return false;
                }
                // Zero-copy live preview: do NOT clone pixels or push undo until pointer-up!
                let session = self.build_new_stroke_session(
                    primary_id,
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Shape => run_tool_handler(|| {
                let Some((layer_id, locked, is_text)) = self
                    .active_doc()
                    .selected_layer()
                    .map(|l| (l.id.clone(), l.locked, l.text.is_some()))
                else {
                    return false;
                };
                if locked {
                    return false;
                }
                if is_text {
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                if self.guard_active_scene3d_missing()
                    || self.guard_active_scene3d_sublayer_locked()
                {
                    return true;
                }
                if !self.active_doc().is_point_inside_selection(pos) {
                    return false;
                }
                self.active_doc_mut().perspective.reset_lock();
                let variant = self.shape_variant.clone();
                let filled = self.prefs.shape_tool_fill_enabled;
                let width = self.prefs.pen_stroke_width;
                {
                    let doc = self.active_doc_mut();
                    doc.shape_preview = Some(ShapePreviewOverlay {
                        variant,
                        filled,
                        start: pos,
                        end: pos,
                        stroke_width: width,
                        color_argb: primary_color,
                        points: Vec::new(),
                    });
                    doc.mark_overlay_changed();
                }
                let session = self.build_new_stroke_session(
                    layer_id,
                    is_erase,
                    pos,
                    (width * 0.5).max(0.5) as f32,
                    (width * 0.5).max(0.5),
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::Spray
            | CanvasTool::Smudge
            | CanvasTool::Liquify => {
                let Some((layer_id, locked, is_text)) = self
                    .active_doc()
                    .selected_layer()
                    .map(|l| (l.id.clone(), l.locked, l.text.is_some()))
                else {
                    return false;
                };
                if locked {
                    return false;
                }
                if is_text {
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                if self.guard_active_scene3d_missing()
                    || self.guard_active_scene3d_sublayer_locked()
                {
                    return true;
                }
                let is_3d_layer = self
                    .active_doc()
                    .layer_index(&layer_id)
                    .is_some_and(|i| self.active_doc().layers[i].scene_3d.is_some());
                if !self.active_doc().is_point_inside_selection(pos) {
                    return false;
                }

                // Shift + click straight line from previous Pen/Eraser endpoint.
                if matches!(tool, CanvasTool::Pen | CanvasTool::Eraser)
                    && (modifiers & MOD_SHIFT) != 0
                    && let Some(anchor) = self.active_doc().last_brush_anchor
                {
                    return run_tool_handler(|| {
                        let base_diam = if tool == CanvasTool::Eraser {
                            self.prefs.eraser_stroke_width
                        } else {
                            self.prefs.pen_stroke_width
                        };
                        let r = ((base_diam * 0.5) * pressure.clamp(0.05, 1.0)).max(0.5) as f32;
                        let brush_tip = self.resolve_active_brush_tip();
                        let custom_mask = brush_tip.as_ref().map(|t| t.custom_mask.clone());
                        let masked_custom_mask = self.resolve_active_masked_brush_mask();
                        let pattern_raster = self.resolve_active_pattern_raster();
                        let assets = BrushRenderAssets {
                            masked_custom_mask: masked_custom_mask
                                .as_ref()
                                .map(|(w, h, d)| (*w, *h, d.as_slice())),
                            pattern_raster: pattern_raster
                                .as_ref()
                                .map(|(w, h, d)| (*w, *h, d.as_slice())),
                            rgba_tip: brush_tip
                                .as_ref()
                                .and_then(|t| t.rgba_tip.as_ref())
                                .map(|(w, h, d)| (*w, *h, d.as_slice())),
                            extra_masks: brush_tip
                                .as_ref()
                                .filter(|t| !t.extra_masks.is_empty())
                                .map(|t| t.extra_masks.as_slice()),
                            frame_selection_mode: brush_tip
                                .as_ref()
                                .map(|t| t.frame_selection_mode)
                                .unwrap_or(0),
                        };
                        let max_seg = (base_diam * 0.5).clamp(2.0, 6.0);
                        let pts = ShapeGenerator::densify_polyline(&[anchor, pos], max_seg);
                        if is_3d_layer {
                            let mode = Self::scene3d_proxy_mode_for_tool(
                                &tool,
                                is_erase,
                                params.smudge_enabled,
                            );
                            self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode);
                        }
                        self.active_doc_mut()
                            .begin_tile_undo(&layer_id, history_limit);
                        if pts.len() < 2 {
                            self.draw_brush_stamp_sym(
                                &layer_id,
                                pos.x as f32,
                                pos.y as f32,
                                r,
                                primary_color,
                                params,
                                is_erase,
                                custom_mask.as_ref(),
                                1,
                                assets,
                            );
                        } else {
                            let mut batch = Vec::new();
                            let mut residual = 0.0f32;
                            let cm_dims = custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
                            for (i, seg) in pts.windows(2).enumerate() {
                                cpu_brush_sample_segment_points_with_residual(
                                    &mut batch,
                                    seg[0].x as f32,
                                    seg[0].y as f32,
                                    seg[1].x as f32,
                                    seg[1].y as f32,
                                    r,
                                    r,
                                    params.shape,
                                    i == 0,
                                    params.random_rotation,
                                    params.smooth_rotation,
                                    (i as u32).wrapping_add(1),
                                    params.rotation_jitter,
                                    params.spacing,
                                    params.scatter,
                                    params.snap_to_pixel,
                                    cm_dims,
                                    &mut residual,
                                );
                            }
                            let end_step =
                                (r.abs().max(0.5) * 2.0 * params.spacing.clamp(0.02, 2.5))
                                    .max(0.35);
                            if params.is_hollow_active(is_erase) {
                                if residual >= (end_step * 0.25).min(0.5) {
                                    batch.push(StampPoint {
                                        x: pos.x as f32,
                                        y: pos.y as f32,
                                        radius: r,
                                        alpha: 1.0,
                                        rot_sin: 0.0,
                                        rot_cos: 1.0,
                                    });
                                }
                                self.render_hollow_stroke_points_sym(
                                    &layer_id,
                                    &batch,
                                    primary_color,
                                    params,
                                    custom_mask.as_ref(),
                                    false,
                                    assets,
                                );
                            } else {
                                self.draw_brush_points_sym(
                                    &layer_id,
                                    &batch,
                                    primary_color,
                                    params,
                                    is_erase,
                                    custom_mask.as_ref(),
                                    assets,
                                );
                                if residual >= (end_step * 0.25).min(0.5) {
                                    self.draw_brush_stamp_sym(
                                        &layer_id,
                                        pos.x as f32,
                                        pos.y as f32,
                                        r,
                                        primary_color,
                                        params,
                                        is_erase,
                                        custom_mask.as_ref(),
                                        (pts.len() as u32).wrapping_add(1),
                                        assets,
                                    );
                                }
                            }
                        }
                        self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
                        if self.actions.is_tool_recording_active() {
                            let rec_p = if pressure_source.enabled() {
                                raw_pressure.clamp(0.05, 1.0)
                            } else {
                                1.0
                            };
                            let hardness = self.effective_brush_preset().hardness;
                            let opacity = Self::stroke_color_opacity(primary_color);
                            let meta = self.build_stroke_record_meta(&tool, true);
                            self.actions.record_brush_stroke_with_meta(
                                &tool,
                                vec![
                                    misa_rin_formats::actions::RecordedStrokePoint {
                                        x: anchor.x,
                                        y: anchor.y,
                                        pressure: rec_p,
                                        tilt_x,
                                        tilt_y,
                                        dt_ms: 0.0,
                                    },
                                    misa_rin_formats::actions::RecordedStrokePoint {
                                        x: pos.x,
                                        y: pos.y,
                                        pressure: rec_p,
                                        tilt_x,
                                        tilt_y,
                                        dt_ms: 16.0,
                                    },
                                ],
                                primary_color,
                                base_diam,
                                opacity,
                                hardness,
                                is_erase,
                                meta,
                            );
                        }
                        self.active_doc_mut().last_brush_anchor = Some(pos);
                        self.schedule_thumbnail_refresh();
                        true
                    });
                }

                let base_diam = match tool {
                    CanvasTool::Eraser => self.prefs.eraser_stroke_width,
                    CanvasTool::Spray => self.prefs.spray_stroke_width,
                    CanvasTool::Smudge => self.prefs.smudge_stroke_width,
                    CanvasTool::Liquify => self.prefs.liquify_stroke_width,
                    _ => self.prefs.pen_stroke_width,
                };
                let base_radius = (base_diam * 0.5).max(0.5);
                let init_dynamics = self.effective_brush_preset().build_dynamics();
                let init_paint_info = StrokeSampleInfo {
                    pressure: pressure.clamp(0.0, 1.0),
                    drawing_speed: 0.0,
                    x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
                    y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
                    barrel_rotation_deg,
                    canvas_rotation_deg: self.active_doc().view_rotation_deg,
                    ..StrokeSampleInfo::default()
                };
                let uses_pressure = pressure_source.enabled();
                let start_r = if uses_pressure {
                    let size_mult = init_dynamics.eval_size(&init_paint_info);
                    (base_radius * size_mult).max(0.02) as f32
                } else {
                    base_radius.max(0.5) as f32
                };

                // 3D 图层落笔时无缝启用屏幕空间代理绘制，保证全笔刷 100% 兼容并抬笔精确回投到 UV 自绘子层
                if is_3d_layer {
                    let mode =
                        Self::scene3d_proxy_mode_for_tool(&tool, is_erase, params.smudge_enabled);
                    self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode);
                }
                // Start incremental 64×64 tile-delta undo instead of cloning the full 8–33MB layer!
                let tile_undo_started = self
                    .active_doc_mut()
                    .begin_tile_undo(&layer_id, history_limit);
                if tile_undo_started
                    && !is_3d_layer
                    && matches!(tool, CanvasTool::Pen | CanvasTool::Eraser)
                {
                    self.active_doc_mut().prepare_shared_brush(&layer_id);
                }
                #[cfg(not(target_family = "wasm"))]
                {
                    self.hover_copy = None;
                }
                self.active_doc_mut().perspective.reset_lock();

                let cached_brush_tip = if matches!(tool, CanvasTool::Pen | CanvasTool::Eraser) {
                    self.resolve_active_brush_tip()
                } else {
                    None
                };
                let (
                    cached_custom_mask,
                    cached_rgba_tip,
                    cached_extra_masks,
                    cached_frame_selection_mode,
                ) = match cached_brush_tip {
                    Some(tip) => (
                        Some(tip.custom_mask),
                        tip.rgba_tip,
                        tip.extra_masks,
                        tip.frame_selection_mode,
                    ),
                    None => (None, None, Vec::new(), 0),
                };
                let cached_masked_custom_mask =
                    if matches!(tool, CanvasTool::Pen | CanvasTool::Eraser) {
                        self.resolve_active_masked_brush_mask()
                    } else {
                        None
                    };
                let cached_pattern_raster = if matches!(tool, CanvasTool::Pen | CanvasTool::Eraser)
                {
                    self.resolve_active_pattern_raster()
                } else {
                    None
                };

                let mut session = self.build_new_stroke_session(
                    layer_id.clone(),
                    is_erase,
                    pos,
                    start_r,
                    base_radius,
                    timestamp_ms,
                    pressure_source,
                    primary_color,
                    cached_custom_mask,
                    None,
                    None,
                    None,
                    false,
                );
                session.custom_rgba_tip = cached_rgba_tip;
                session.custom_extra_masks = cached_extra_masks;
                session.custom_frame_selection_mode = cached_frame_selection_mode;
                session.masked_custom_mask = cached_masked_custom_mask;
                session.pattern_raster = cached_pattern_raster;
                session.tile_undo_active = tile_undo_started;
                let streamline = self
                    .actions
                    .replay_smoothing
                    .map(|(enabled, _)| enabled)
                    .unwrap_or(
                        self.appearance_tuning.feature_streamline
                            && self.prefs.streamline_strength > 0.0,
                    );
                if matches!(tool, CanvasTool::Pen | CanvasTool::Eraser) && streamline {
                    session.streamline = Some(LiveStreamline::new(self.active_doc().view_zoom));
                }
                session.last_tilt_x = tilt_x;
                session.last_tilt_y = tilt_y;
                session.last_barrel_rotation_deg = barrel_rotation_deg;
                session.last_mapped_pressure = pressure;
                let init_zoom = self.active_doc().view_zoom;
                session.last_drawing_speed =
                    session
                        .speed_smoother
                        .next_speed(pos.x * init_zoom, pos.y * init_zoom, 0.0);

                match tool {
                    CanvasTool::Pen | CanvasTool::Eraser => {
                        let is_plain_mouse = device_type == DEVICE_MOUSE && !uses_pressure;
                        self.stroke_smoother.begin(
                            pos,
                            start_r,
                            !params.snap_to_pixel,
                            is_plain_mouse,
                        );
                        // Only when the view minifies canvas content (< 1:1) and
                        // the user stabilizer is off: each whole logical screen
                        // pixel spans several canvas pixels, so raw mouse samples
                        // trace a visible staircase. At >= 1:1 the spatial
                        // stair-step gate handles Windows 150% DPI staircases.
                        if is_plain_mouse
                            && !params.snap_to_pixel
                            && session.streamline.is_none()
                            && self.prefs.stroke_stabilizer_strength <= 0.0001
                            && self.active_doc().view_zoom < 0.999
                        {
                            self.stroke_smoother.enable_mouse_filter();
                        }
                        if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                            prev.pressure = session.last_mapped_pressure;
                            prev.speed = session.last_drawing_speed;
                            prev.tilt_x = tilt_x;
                            prev.tilt_y = tilt_y;
                            prev.barrel_rotation_deg = barrel_rotation_deg;
                        }
                        session.start_raw_pressure = raw_pressure;
                        if uses_pressure {
                            // Display the first dab in the reversible preview immediately.
                            // Commit only when a move or lift confirms the initial pressure.
                            session.pending_start_stamp = true;
                            crate::native_bridge::bump_pixel_revision();
                            session.smoothed_stylus_pressure = Some(pressure.clamp(0.0, 1.0));
                            session
                                .stabilizer
                                .start_with_pressure(pos, pressure.clamp(0.0, 1.0));
                        } else {
                            self.commit_start_stamp_for_session(&mut session, start_r, params);
                        }
                    }
                    CanvasTool::Spray => {
                        let eff_p = if session.pressure_source.enabled() {
                            pressure.clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        session.last_mapped_pressure = eff_p;
                        session.smoothed_stylus_pressure =
                            session.pressure_source.enabled().then_some(eff_p);
                        session.spray_active = true;
                        session.spray_last_pressure = eff_p;
                        session.spray_last_tick_ms = timestamp_ms;
                        match spray_mode_from_pref(self.prefs.spray_mode) {
                            SprayMode::Smudge => {
                                // Soft airbrush: pressure modulates both radius and soft flow.
                                let base_r = (self.prefs.spray_stroke_width * 0.5).max(0.5);
                                let (r, opacity) =
                                    Self::spray_smudge_params_for_pressure(base_r, eff_p);
                                session.last_radius = r as f32;
                                self.draw_spray_particles_sym(
                                    &layer_id,
                                    vec![pos.x as f32, pos.y as f32, r as f32, opacity],
                                    primary_color,
                                    1.0,
                                    is_erase,
                                );
                            }
                            SprayMode::Splatter => {
                                let base_rgba = crate::document::argb_to_rgba_arr(primary_color);
                                session.last_radius =
                                    session.spray_engine.settings().radius_for_pressure(eff_p)
                                        as f32;
                                let count = Self::spray_splatter_count_for_pressure(24, eff_p);
                                let particles = session
                                    .spray_engine
                                    .generate_particles(pos, count, eff_p, base_rgba, None);
                                let opacity_mul = Self::spray_splatter_opacity_scale(eff_p);
                                let mut pts = Vec::with_capacity(particles.len() * 4);
                                for p in particles {
                                    pts.push(p.position.x as f32);
                                    pts.push(p.position.y as f32);
                                    pts.push(p.radius as f32);
                                    pts.push((p.opacity_scale * opacity_mul).clamp(0.0, 1.0) as f32);
                                }
                                self.draw_spray_particles_sym(
                                    &layer_id,
                                    pts,
                                    primary_color,
                                    0.0,
                                    is_erase,
                                );
                            }
                        }
                    }
                    CanvasTool::Smudge | CanvasTool::Liquify => {
                        let eff_p = if session.pressure_source.enabled() {
                            pressure.clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        session.last_mapped_pressure = eff_p;
                        session.smoothed_stylus_pressure =
                            session.pressure_source.enabled().then_some(eff_p);
                        session.last_radius = match tool {
                            CanvasTool::Smudge => {
                                let base_r = (self.prefs.smudge_stroke_width * 0.5).max(2.0);
                                Self::smudge_params_for_pressure(
                                    base_r,
                                    self.prefs.smudge_strength,
                                    eff_p,
                                )
                                .0 as f32
                            }
                            _ => {
                                let base_r = (self.prefs.liquify_stroke_width * 0.5).max(2.0);
                                Self::liquify_params_for_pressure(
                                    base_r,
                                    self.prefs.liquify_strength,
                                    self.prefs.liquify_mix,
                                    eff_p,
                                )
                                .0 as f32
                            }
                        };
                    }
                    _ => {}
                }

                self.active_doc_mut().active_stroke = Some(session);
                true
            }
        }
    }

    fn map_pressure(&self, raw: f64) -> f64 {
        apply_stylus_pressure_curve(raw, 0.0, 1.0, self.prefs.stylus_pressure_curve).unwrap_or(raw)
    }

    #[inline]
    fn selection_pen_radius_for_pressure(base_r: f64, pressure: f64) -> f64 {
        let p = pressure.clamp(0.0, 1.0);
        (base_r * (0.15 + 0.85 * p)).max(0.5)
    }

    #[inline]
    fn spray_smudge_params_for_pressure(base_r: f64, pressure: f64) -> (f64, f32) {
        let p = pressure.clamp(0.0, 1.0);
        let r = (base_r * (0.28 + 0.72 * p)).max(0.5);
        let opacity = (0.04 + 0.96 * p.powf(1.55)).clamp(0.0, 1.0) as f32;
        (r, opacity)
    }

    #[inline]
    fn spray_splatter_count_for_pressure(base_count: usize, pressure: f64) -> usize {
        if base_count == 0 {
            return 0;
        }
        let p = pressure.clamp(0.0, 1.0);
        ((base_count as f64) * (0.18 + 0.82 * p))
            .round()
            .clamp(1.0, base_count as f64) as usize
    }

    #[inline]
    fn spray_splatter_opacity_scale(pressure: f64) -> f64 {
        let p = pressure.clamp(0.0, 1.0);
        (0.18 + 0.82 * p.powf(1.25)).clamp(0.05, 1.0)
    }

    #[inline]
    fn smudge_params_for_pressure(base_r: f64, base_strength: f64, pressure: f64) -> (f64, f64) {
        let p = pressure.clamp(0.0, 1.0);
        let r = (base_r * (0.30 + 0.70 * p)).max(2.0);
        let strength = (base_strength * (0.04 + 0.96 * p.powf(1.6))).clamp(0.0, 1.0);
        (r, strength)
    }

    #[inline]
    fn liquify_params_for_pressure(
        base_r: f64,
        base_strength: f64,
        base_mix: f64,
        pressure: f64,
    ) -> (f64, f64, f64) {
        let p = pressure.clamp(0.0, 1.0);
        let r = (base_r * (0.30 + 0.70 * p)).max(2.0);
        let strength = (base_strength * (0.04 + 0.96 * p.powf(1.5))).clamp(0.0, 1.0);
        let mix = (base_mix * (0.15 + 0.85 * p)).clamp(0.0, 1.0);
        (r, strength, mix)
    }

    /// Distance-adaptive smoothing for non-Pen pressure tools (Spray, Smudge, Liquify, SelectionPen).
    /// Returns `(prev_pressure, curr_pressure)` for smooth per-segment interpolation.
    fn smooth_pressure_for_tool(
        session: &mut crate::document::ActiveStrokeSession,
        pos: Point2,
        pressure: f64,
        dt_ms: f64,
    ) -> (f64, f64) {
        if !session.pressure_source.enabled() {
            session.last_mapped_pressure = 1.0;
            return (1.0, 1.0);
        }
        let cur_p = pressure.clamp(0.0, 1.0);
        let prev_p = session
            .smoothed_stylus_pressure
            .unwrap_or(session.last_mapped_pressure.clamp(0.0, 1.0));
        let filtered_p = if let Some(prev) = session.smoothed_stylus_pressure {
            let step_dist = session.last_point.distance(pos).max(0.0);
            let drop = (prev - cur_p).max(0.0);
            let shock = ((drop - 0.10) / 0.28).clamp(0.0, 1.0);
            let lambda = 2.0 + (24.0 - 2.0) * shock;
            let alpha_dist = if step_dist > 0.05 {
                1.0 - (-step_dist / lambda).exp()
            } else {
                1.0 - (-dt_ms.max(1.0) / 6.0).exp()
            };
            let max_alpha = 0.96 - 0.36 * shock;
            let alpha = alpha_dist.clamp(0.25, max_alpha);
            (prev + (cur_p - prev) * alpha).clamp(0.0, 1.0)
        } else {
            cur_p
        };
        session.smoothed_stylus_pressure = Some(filtered_p);
        session.last_mapped_pressure = filtered_p;
        (prev_p, filtered_p)
    }

    fn apply_virtual_contact(
        &mut self,
        tool: CanvasTool,
        sample: misa_rin_creative::virtual_pressure::Contact,
        params: BrushDrawParams,
    ) -> bool {
        self.pointer_move_impl(
            tool,
            sample.position,
            self.map_pressure(sample.pressure),
            sample.pressure,
            0.0,
            0.0,
            0.0,
            None,
            0,
            sample.timestamp_ms,
            params,
            self.prefs.primary_color,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn pointer_move_impl(
        &mut self,
        tool: CanvasTool,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        promoted_start: Option<f64>,
        modifiers: u32,
        timestamp_ms: f64,
        params: BrushDrawParams,
        primary_color: u32,
    ) -> bool {
        // Active free transform handle drag.
        if let Some(ft) = self.active_doc().free_transform.as_ref() {
            if ft.state.active_handle().is_some() {
                let shift = (modifiers & MOD_SHIFT) != 0;
                let (tx, ty, sx, sy, rot) = {
                    let ft_mut = self.active_doc_mut().free_transform.as_mut().unwrap();
                    ft_mut.state.update_drag(pos, shift);
                    (
                        ft_mut.state.translation.x,
                        ft_mut.state.translation.y,
                        ft_mut.state.scale_x,
                        ft_mut.state.scale_y,
                        ft_mut.state.rotation.to_degrees(),
                    )
                };
                let _ = self
                    .active_doc_mut()
                    .update_free_transform(tx, ty, sx, sy, rot);
                return true;
            }
        }

        // Active perspective VP drag.
        if self.active_doc().perspective.active_handle().is_some() {
            self.active_doc_mut().perspective.pointer_move(pos);
            self.active_doc_mut().mark_overlay_changed();
            return true;
        }

        // Active 3D layer Gizmo axis drag (non-uniform scale / single-axis rotate / translate).
        if let Some(mut drag) = self.scene3d_gizmo_drag.take() {
            let total_dx = pos.x - drag.start_pos.x;
            let total_dy = pos.y - drag.start_pos.y;
            let step_dx = pos.x - drag.last_pos.x;
            let step_dy = pos.y - drag.last_pos.y;
            drag.last_pos = pos;
            let mut changed = false;
            if step_dx.abs() > 1e-4 || step_dy.abs() > 1e-4 {
                let view_zoom = self.active_doc().view_zoom.clamp(0.05, 16.0);
                let proj_total =
                    (total_dx * drag.axis_dir_2d[0] + total_dy * drag.axis_dir_2d[1]) * view_zoom;
                let axis_idx = match drag.axis {
                    'x' => 0,
                    'y' => 1,
                    _ => 2,
                };
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        match drag.mode {
                            misa_rin_creative::Scene3dGizmoMode::Scale => {
                                let factor = (1.0 + proj_total * 0.005).clamp(0.4, 2.2) as f32;
                                let next_s =
                                    (drag.initial_scale_xyz[axis_idx] * factor).clamp(0.4, 2.2);
                                s3d.params.facial_features.head.scale_xyz[axis_idx] = next_s;
                            }
                            misa_rin_creative::Scene3dGizmoMode::Rotate => {
                                let delta_deg = (proj_total * 0.35) as f32;
                                match drag.axis {
                                    'x' => {
                                        s3d.params.camera.pitch_deg =
                                            (drag.initial_camera.pitch_deg - delta_deg)
                                                .clamp(-84.0, 84.0);
                                    }
                                    'y' => {
                                        let mut yaw = drag.initial_camera.yaw_deg + delta_deg;
                                        while yaw > 180.0 {
                                            yaw -= 360.0;
                                        }
                                        while yaw < -180.0 {
                                            yaw += 360.0;
                                        }
                                        s3d.params.camera.yaw_deg = yaw;
                                    }
                                    _ => {
                                        s3d.params.camera.roll_deg =
                                            drag.initial_camera.roll_deg + delta_deg;
                                    }
                                }
                            }
                            misa_rin_creative::Scene3dGizmoMode::Translate => match drag.axis {
                                'x' => {
                                    s3d.params.camera.pan_x =
                                        drag.initial_camera.pan_x + total_dx as f32;
                                }
                                'y' => {
                                    s3d.params.camera.pan_y =
                                        drag.initial_camera.pan_y + total_dy as f32;
                                }
                                _ => {
                                    let factor = (1.0 - proj_total * 0.004).clamp(0.4, 2.5) as f32;
                                    s3d.params.camera.distance =
                                        (drag.initial_camera.distance * factor).clamp(0.45, 20.0);
                                }
                            },
                            misa_rin_creative::Scene3dGizmoMode::None => {}
                        }
                        drag.moved = true;
                        changed = true;
                    }
                }
                if changed {
                    let doc_id = self.active_doc().id.clone();
                    self.pending_scene3d_interactive_render = Some((doc_id, drag.layer_id.clone()));
                    let doc = self.active_doc_mut();
                    doc.pixel_revision = doc.pixel_revision.saturating_add(1);
                    doc.mark_overlay_changed();
                    crate::native_bridge::bump_pixel_revision();
                }
            }
            self.scene3d_gizmo_drag = Some(drag);
            return changed;
        }

        // Active 3D layer camera orbit / pan / zoom drag.
        if let Some(mut drag) = self.scene3d_camera_drag.take() {
            let ddx = pos.x - drag.last_pos.x;
            let ddy = pos.y - drag.last_pos.y;
            drag.last_pos = pos;
            let mut changed = false;
            if ddx.abs() > 1e-4 || ddy.abs() > 1e-4 {
                let view_zoom = self.active_doc().view_zoom.clamp(0.05, 16.0) as f32;
                let screen_dx = (ddx as f32) * view_zoom;
                let screen_dy = (ddy as f32) * view_zoom;
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        if (modifiers & MOD_SHIFT) != 0 {
                            s3d.params.camera.pan_x += ddx as f32;
                            s3d.params.camera.pan_y += ddy as f32;
                        } else if (modifiers & MOD_ALT) != 0 {
                            let factor = (1.0 + screen_dy * 0.005).clamp(0.5, 2.0);
                            s3d.params.camera.distance =
                                (s3d.params.camera.distance * factor).clamp(0.45, 20.0);
                        } else {
                            let mut yaw = s3d.params.camera.yaw_deg - screen_dx * 0.22;
                            while yaw > 180.0 {
                                yaw -= 360.0;
                            }
                            while yaw < -180.0 {
                                yaw += 360.0;
                            }
                            s3d.params.camera.yaw_deg = yaw;
                            s3d.params.camera.pitch_deg =
                                (s3d.params.camera.pitch_deg - screen_dy * 0.22).clamp(-84.0, 84.0);
                        }
                        drag.moved = true;
                        changed = true;
                    }
                }
                if changed {
                    let doc_id = self.active_doc().id.clone();
                    self.pending_scene3d_interactive_render = Some((doc_id, drag.layer_id.clone()));
                    // 仅推进 pixel_revision 唤醒渲染线程在下一 VSync 合并渲染最新相机视角，
                    // 彻底解耦 UI 线程输入与 3D 软光栅，消除队列积压与松手延迟。
                    let doc = self.active_doc_mut();
                    doc.pixel_revision = doc.pixel_revision.saturating_add(1);
                    crate::native_bridge::bump_pixel_revision();
                }
            }
            self.scene3d_camera_drag = Some(drag);
            return changed;
        }

        // PerspectivePen alignment preview updates even without an active_stroke session.
        if tool == CanvasTool::PerspectivePen {
            if let Some(anchor) = self
                .active_doc()
                .perspective_pen_preview
                .as_ref()
                .map(|p| p.anchor)
            {
                let snap = self.active_doc().perspective.preview_snap(anchor, pos);
                let (snapped, valid) = match snap {
                    Some(res) => (res.snapped, res.within_tolerance),
                    None => (pos, false),
                };
                let doc = self.active_doc_mut();
                doc.perspective_pen_preview = Some(PerspectivePenPreview {
                    anchor,
                    target: pos,
                    snapped,
                    valid,
                });
                doc.mark_overlay_changed();
                return true;
            }
            return false;
        }

        // Polygon selection rubber-band preview updates during move as well as hover.
        if tool == CanvasTool::Selection
            && self.selection_shape == SelectionShape::Polygon
            && !self.active_doc().polygon_selection_points.is_empty()
        {
            let pts = self.active_doc().polygon_selection_points.clone();
            let additive = self.active_doc().polygon_selection_additive;
            let mut preview_pts = pts.clone();
            preview_pts.push(pos);
            let doc = self.active_doc_mut();
            doc.selection_preview = Some(SelectionPreviewOverlay {
                shape: SelectionShape::Polygon,
                additive,
                start: pts[0],
                end: pos,
                closed: false,
                points: preview_pts,
                hover: Some(pos),
            });
            doc.mark_overlay_changed();
            return true;
        }

        let Some(mut session) = self.active_doc_mut().active_stroke.take() else {
            return false;
        };

        let changed = match tool {
            CanvasTool::Hand => {
                // Anchored residual projected to screen space via zoom & view rotation:
                // converges in 1 frame with zero (-1/z)^k positive feedback explosion.
                let doc = self.active_doc_mut();
                let dcx = pos.x - session.drag_origin.x;
                let dcy = pos.y - session.drag_origin.y;
                if dcx.is_finite() && dcy.is_finite() {
                    let z = doc.view_zoom.clamp(0.05, 64.0);
                    let (sin_r, cos_r) = doc.view_rotation_deg.to_radians().sin_cos();
                    let sx = (dcx * cos_r - dcy * sin_r) * z;
                    let sy = (dcx * sin_r + dcy * cos_r) * z;
                    if sx.is_finite() && sy.is_finite() {
                        doc.view_pan_x = (doc.view_pan_x + sx).clamp(-1e6, 1e6);
                        doc.view_pan_y = (doc.view_pan_y + sy).clamp(-1e6, 1e6);
                        doc.view_user_adjusted = true;
                    }
                }
                true
            }
            CanvasTool::Rotate => {
                // Anchored angle around canvas center: zero rotation feedback explosion.
                let doc = self.active_doc_mut();
                let center = Point2::new(doc.width as f64 * 0.5, doc.height as f64 * 0.5);
                if pos.distance(center) >= 4.0 {
                    let cur_angle = (pos.y - center.y).atan2(pos.x - center.x);
                    if let Some(anchor_angle) = session.rotate_anchor_angle {
                        let mut delta_rad = cur_angle - anchor_angle;
                        while delta_rad > std::f64::consts::PI {
                            delta_rad -= std::f64::consts::TAU;
                        }
                        while delta_rad <= -std::f64::consts::PI {
                            delta_rad += std::f64::consts::TAU;
                        }
                        if delta_rad.is_finite() {
                            let mut deg =
                                (doc.view_rotation_deg + delta_rad.to_degrees()).rem_euclid(360.0);
                            if deg > 180.0 {
                                deg -= 360.0;
                            }
                            doc.view_rotation_deg = deg;
                            doc.view_user_adjusted = true;
                        }
                    } else {
                        session.rotate_anchor_angle = Some(cur_angle);
                    }
                }
                true
            }
            CanvasTool::Pen | CanvasTool::Eraser => {
                // Dynamic stylus promotion: if pointerdown fell back to `DEVICE_MOUSE` (e.g.
                // Wayland/AppKit missed initial proximity) and pointermove now delivers real
                // stylus pressure, upgrade the active stroke cleanly instead of staying locked
                // at constant full-width mouse radius.
                if let Some(start_raw) = promoted_start
                    && !session.has_curve_control
                {
                    self.stroke_smoother.is_mouse = false;
                    self.stroke_smoother.pending_mouse_pos = None;
                    self.stroke_smoother.disable_mouse_filter();
                    let init_p = self.map_pressure(start_raw);
                    if let Some(first) = self
                        .actions
                        .stroke_capture
                        .as_mut()
                        .and_then(|capture| capture.points.first_mut())
                    {
                        first.pressure = start_raw;
                    }
                    session.smoothed_stylus_pressure = Some(init_p);
                    session
                        .stabilizer
                        .start_with_pressure(session.anchor_point, init_p);
                    if session.tile_undo_active {
                        if let Some((tx0, ty0, tx1, ty1)) =
                            self.active_doc_mut().restore_tile_undo_in_place()
                        {
                            if tx0 < tx1 && ty0 < ty1 {
                                self.active_doc_mut().mark_layer_changed_rect(
                                    &session.layer_id,
                                    tx0,
                                    ty0,
                                    tx1,
                                    ty1,
                                    true,
                                );
                            }
                        }
                        let upgrade_info = StrokeSampleInfo {
                            pressure: init_p,
                            drawing_speed: session.last_drawing_speed,
                            x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
                            y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
                            barrel_rotation_deg,
                            canvas_rotation_deg: self.active_doc().view_rotation_deg,
                            ..StrokeSampleInfo::default()
                        };
                        let upgraded_r = (session.base_radius
                            * session.brush_dynamics.eval_size(&upgrade_info))
                        .max(0.02) as f32;
                        session.last_radius = upgraded_r;
                        session.prev_control_radius = upgraded_r;
                        session.last_mapped_pressure = init_p;
                        session.start_raw_pressure = start_raw;
                        session.pending_start_stamp = true;
                        session.stroke_residual = 0.0;
                        if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                            prev.pressure = init_p;
                            prev.tilt_x = tilt_x;
                            prev.tilt_y = tilt_y;
                            prev.barrel_rotation_deg = barrel_rotation_deg;
                            prev.radius = upgraded_r;
                        }
                    }
                }

                // Spatial stair-step suppression for raw mouse input at zoom >= 1:1 when
                // stabilizer == 0 and brush is NOT snap_to_pixel (eliminates Windows 150% DPI
                // 0.67px 90-degree stairs). At zoom < 1:1, the per-sample low-pass filter below
                // takes over instead.
                let use_mouse_stair_filter = !self.stroke_smoother.mouse_filter_enabled
                    && session.streamline.is_none()
                    && self.stroke_smoother.cubic_enabled
                    && self.stroke_smoother.is_mouse
                    && self.prefs.stroke_stabilizer_strength <= 0.0001;
                if use_mouse_stair_filter {
                    let zoom = self.active_doc().view_zoom.clamp(0.05, 64.0);
                    let min_step = (1.5 / zoom).max(0.35);
                    if let Some(last_raw) = self.stroke_smoother.last_accepted_raw_pos
                        && pos.distance(last_raw) < min_step
                    {
                        self.stroke_smoother.pending_mouse_pos = Some(pos);
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    self.stroke_smoother.last_accepted_raw_pos = Some(pos);
                    self.stroke_smoother.pending_mouse_pos = None;
                }

                let filtered_pos = if self.stroke_smoother.mouse_filter_enabled
                    && self.prefs.stroke_stabilizer_strength <= 0.0001
                    && session.streamline.is_none()
                {
                    self.stroke_smoother.filter_mouse_position(pos)
                } else {
                    pos
                };

                let (stabilized, stab_pressure) = if session.pending_start_stamp
                    && filtered_pos.distance(session.anchor_point) < 0.05
                {
                    // Preserve live stationary pressure ramps without smoothing against
                    // a zero-pressure pointerdown placeholder.
                    (filtered_pos, pressure.clamp(0.0, 1.0))
                } else {
                    if session.pending_start_stamp
                        && (session.start_raw_pressure <= 0.001
                            || ((session.start_raw_pressure - 0.5).abs() < 0.015
                                && raw_pressure > 0.001
                                && raw_pressure < 0.48))
                    {
                        // Seed initial stabilizer pressure from the first real pressure sample
                        // rather than dragging a bogus 0.0 / 0.5 pointerdown placeholder.
                        session
                            .stabilizer
                            .start_with_pressure(session.anchor_point, pressure.clamp(0.0, 1.0));
                    }
                    session.stabilizer.filter_with_pressure_and_raw_strength(
                        filtered_pos,
                        pressure,
                        self.prefs.stroke_stabilizer_strength,
                    )
                };
                // Global perspective ruler snapping when perspective guide is active.
                let target = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(stabilized, Some(session.anchor_point));
                let raw_dt = timestamp_ms - session.last_timestamp_ms;
                let advanced = raw_dt.is_finite() && raw_dt > 0.05;
                if advanced {
                    session.last_timestamp_ms = timestamp_ms;
                }
                let dt = if let Some(line) = session.streamline.as_mut() {
                    line.packet_interval(raw_dt)
                } else if advanced {
                    let clamped = raw_dt.clamp(1.0, 140.0);
                    let prev_valid = self.stroke_smoother.last_valid_dt_ms;
                    self.stroke_smoother.last_valid_dt_ms = if prev_valid > 0.0 {
                        prev_valid * 0.7 + clamped * 0.3
                    } else {
                        clamped
                    };
                    clamped
                } else if self.stroke_smoother.last_valid_dt_ms > 0.0 {
                    self.stroke_smoother.last_valid_dt_ms.max(1.0)
                } else {
                    16.0
                };
                self.stroke_smoother.effective_ts_ms += dt;
                let sample_ts = self.stroke_smoother.effective_ts_ms;

                let view_zoom = self.active_doc().view_zoom;
                let canvas_rot = self.active_doc().view_rotation_deg;
                let cur_speed = session.speed_smoother.next_speed(
                    target.x * view_zoom,
                    target.y * view_zoom,
                    sample_ts,
                );
                let move_dx = target.x - session.prev_control_point.x;
                let move_dy = target.y - session.prev_control_point.y;
                let cur_angle = if move_dx * move_dx + move_dy * move_dy > 1e-6 {
                    move_dy.atan2(move_dx)
                } else {
                    session.last_drawing_angle
                };

                let (target_r, sample_pressure) = if session.pressure_source.enabled() {
                    let effective_p = if self.prefs.stroke_stabilizer_strength > 0.0001 {
                        // Stabilizer already smoothed position & pressure in lockstep.
                        session.smoothed_stylus_pressure = Some(stab_pressure);
                        stab_pressure
                    } else {
                        // Distance- & gradient-adaptive hardware pressure filter (distance-domain
                        // smoothing): stays ultra-responsive for normal continuous pressure curves while
                        // unfolding abrupt single-frame pressure cliffs (e.g. rapid flick / nib-switch
                        // rat-tail drops from 0.55 -> 0.02 in one 60Hz frame) into a smooth natural taper.
                        let cur_p = pressure.clamp(0.0, 1.0);
                        let filtered_p = if let Some(prev_p) = session.smoothed_stylus_pressure {
                            if session.pending_start_stamp
                                && (session.start_raw_pressure <= 0.001
                                    || ((session.start_raw_pressure - 0.5).abs() < 0.015
                                        && raw_pressure > 0.001
                                        && raw_pressure < 0.48))
                            {
                                // Seed directly from first real pressure sample rather than
                                // dragging a bogus 0.0 / 0.5 pointerdown placeholder.
                                cur_p
                            } else {
                                let step_dist =
                                    session.prev_control_point.distance(target).max(0.0);
                                // Engage shock unfolding only on abrupt single-frame descending cliff
                                // drops (e.g. rapid flick / nib-switch rat-tail drops) so rising
                                // pressure and delicate light-pressure handwriting stay crisp.
                                let drop = (prev_p - cur_p).max(0.0);
                                let shock = ((drop - 0.08) / 0.25).clamp(0.0, 1.0);
                                let shock_lambda = (session.base_radius * 2.4).clamp(20.0, 76.0);
                                let lambda = 2.5 + (shock_lambda - 2.5) * shock;
                                let alpha_dist = if step_dist > 0.05 {
                                    1.0 - (-step_dist / lambda).exp()
                                } else {
                                    1.0 - (-dt / 5.0).exp()
                                };
                                // Prevent single-frame cliff drops from slamming straight to the floor
                                // and dragging a long thin rat-tail across subsequent sparse frames.
                                let max_alpha = 0.98 - 0.42 * shock;
                                let alpha = alpha_dist.clamp(0.22, max_alpha);
                                (prev_p + (cur_p - prev_p) * alpha).clamp(0.0, 1.0)
                            }
                        } else {
                            cur_p
                        };
                        session.smoothed_stylus_pressure = Some(filtered_p);
                        filtered_p
                    };
                    let info = StrokeSampleInfo {
                        pressure: effective_p.clamp(0.0, 1.0),
                        drawing_speed: cur_speed,
                        x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
                        y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
                        drawing_angle_rad: cur_angle,
                        barrel_rotation_deg,
                        stroke_distance_px: session.stroke_distance_px,
                        dab_index: session.dab_index,
                        fuzzy_dab: 0.5,
                        fuzzy_stroke: session.fuzzy_stroke,
                        canvas_rotation_deg: canvas_rot,
                        ..StrokeSampleInfo::default()
                    };
                    let size_mult = session.brush_dynamics.eval_size(&info);
                    (
                        (session.base_radius * size_mult).max(0.02) as f32,
                        effective_p.clamp(0.0, 1.0),
                    )
                } else {
                    (session.base_radius.max(0.5) as f32, 1.0)
                };
                session.last_tilt_x = tilt_x;
                session.last_tilt_y = tilt_y;
                session.last_barrel_rotation_deg = barrel_rotation_deg;
                session.last_mapped_pressure = sample_pressure;
                session.last_drawing_speed = cur_speed;
                session.last_drawing_angle = cur_angle;

                // Resolve deferred stylus start dab once real movement / pressure arrives.
                if session.pending_start_stamp {
                    let dist_from_start = session.anchor_point.distance(target);
                    let start_was_half = (session.start_raw_pressure - 0.5).abs() < 0.015;
                    let is_w3c_placeholder_half =
                        start_was_half && raw_pressure > 0.001 && raw_pressure < 0.48;
                    let still_placeholder_half = start_was_half
                        && (raw_pressure - 0.5).abs() < 0.015
                        && dist_from_start < 4.0;
                    if dist_from_start < 0.05 || still_placeholder_half {
                        let contact_changed = raw_pressure > 0.001
                            && (raw_pressure > session.start_raw_pressure
                                || is_w3c_placeholder_half);
                        if contact_changed {
                            session.start_raw_pressure = raw_pressure;
                            if !self.active_doc().in_brush_preview()
                                && self.stroke_point_may_touch_canvas(
                                    &session,
                                    params,
                                    session.last_point,
                                    target_r.max(session.last_radius),
                                    0.0,
                                )
                            {
                                crate::native_bridge::bump_pixel_revision();
                            }
                            session.smoothed_stylus_pressure = Some(pressure.clamp(0.0, 1.0));
                            session.stabilizer.start_with_pressure(
                                session.anchor_point,
                                pressure.clamp(0.0, 1.0),
                            );
                            session.last_radius = target_r;
                            session.prev_control_radius = target_r;
                            if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                                prev.radius = target_r;
                                if session.streamline.is_some() {
                                    prev.pressure = sample_pressure;
                                }
                            }
                        }
                        self.active_doc_mut().active_stroke = Some(session);
                        return contact_changed;
                    }

                    let resolved_start_r = if session.start_raw_pressure <= 0.001 {
                        0.02f32
                    } else if is_w3c_placeholder_half {
                        (target_r * 0.5).max(0.02)
                    } else {
                        session.last_radius.max(0.02)
                    };
                    session.last_radius = resolved_start_r;
                    session.prev_control_radius = resolved_start_r;
                    if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                        prev.radius = resolved_start_r;
                        prev.pressure = if session.start_raw_pressure <= 0.001 {
                            0.0
                        } else if is_w3c_placeholder_half {
                            (sample_pressure * 0.5).clamp(0.0, 1.0)
                        } else if session.streamline.is_some() {
                            prev.pressure
                        } else {
                            sample_pressure
                        };
                        prev.speed = cur_speed;
                        prev.tilt_x = tilt_x;
                        prev.tilt_y = tilt_y;
                        prev.barrel_rotation_deg = barrel_rotation_deg;
                    }
                    session.pending_start_stamp = false;
                    if resolved_start_r > 0.05 {
                        self.commit_start_stamp_for_session(&mut session, resolved_start_r, params);
                    }
                }

                if !self.stroke_smoother.cubic_enabled && session.streamline.is_none() {
                    // Pixel-art (`snap_to_pixel`) brush: keep exact pixel grid with residual spacing,
                    // without cubic smoothing or subpixel blurring.
                    if target.distance(session.last_point) < 0.05 {
                        false
                    } else {
                        let start_pt = session.last_point;
                        let start_r = session.last_radius;
                        let ok = self.draw_segment_with_residual(
                            &mut session,
                            start_pt,
                            target,
                            start_r,
                            target_r,
                            params,
                        );
                        session.last_point = target;
                        session.last_radius = target_r;
                        session.prev_control_point = target;
                        session.prev_control_radius = target_r;
                        session.has_curve_control = true;
                        ok
                    }
                } else {
                    session.prev_control_point = target;
                    session.prev_control_radius = target_r;
                    let current = CubicSmoothSample {
                        pos: target,
                        radius: target_r,
                        timestamp_ms: sample_ts,
                        pressure: sample_pressure,
                        speed: cur_speed,
                        tilt_x,
                        tilt_y,
                        barrel_rotation_deg,
                    };
                    self.feed_stroke_sample(&mut session, current, params)
                }
            }
            CanvasTool::CurvePen => {
                if self.active_doc().curve_pen_state.placing_segment {
                    let anchor = self.active_doc().curve_pen_state.anchor;
                    let drag_origin = self.active_doc().curve_pen_state.drag_origin;
                    let pending_end = self.active_doc().curve_pen_state.pending_end;
                    if let (Some(start), Some(origin), Some(end)) =
                        (anchor, drag_origin, pending_end)
                    {
                        let snapped = self
                            .active_doc_mut()
                            .perspective
                            .snap_stroke_point(pos, Some(start));
                        let drag_delta = snapped.sub(origin);
                        let ctrl =
                            CurvePenPath::compute_quadratic_control_point(start, end, drag_delta);
                        let bounds = CanvasBounds::new(
                            self.active_doc().width as f64,
                            self.active_doc().height as f64,
                        );
                        let sampled = CurvePenPath::sample_quadratic_segment(
                            start,
                            ctrl,
                            end,
                            2.5,
                            Some(bounds),
                        );
                        let preview_points: Vec<Point2> =
                            sampled.iter().map(|s| s.position).collect();
                        let doc = self.active_doc_mut();
                        doc.curve_pen_state.drag_delta = drag_delta;
                        doc.curve_pen_state.control_point = Some(ctrl);
                        doc.curve_pen_state.preview_points = preview_points;
                        doc.mark_overlay_changed();
                        session.last_point = snapped;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            CanvasTool::VectorPen => {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let changed = self
                    .active_doc_mut()
                    .vector_pen
                    .pointer_move(pos, zoom, modifiers);
                if changed {
                    self.active_doc_mut().mark_overlay_changed();
                }
                session.last_point = pos;
                changed
            }
            CanvasTool::Spray => {
                let dt_ms = (timestamp_ms - session.last_timestamp_ms).max(1.0);
                let (prev_p, curr_p) =
                    Self::smooth_pressure_for_tool(&mut session, pos, pressure, dt_ms);
                session.last_timestamp_ms = timestamp_ms;
                session.spray_last_pressure = curr_p;
                match spray_mode_from_pref(self.prefs.spray_mode) {
                    SprayMode::Smudge => {
                        let base_r = (self.prefs.spray_stroke_width * 0.5).max(0.5);
                        let (curr_r, curr_opacity) =
                            Self::spray_smudge_params_for_pressure(base_r, curr_p);
                        session.last_radius = curr_r as f32;
                        let spacing = (curr_r * 0.28).clamp(0.45, (curr_r * 0.55).max(0.45));
                        let prev = session.last_point;
                        let delta = pos.sub(prev);
                        let dist = delta.length();
                        let mut ok = false;
                        if dist > 1e-4 {
                            let avail = session.stroke_residual + dist;
                            if avail < spacing {
                                session.stroke_residual = avail;
                                session.last_point = pos;
                            } else {
                                let unit = delta.scale(1.0 / dist);
                                let mut cursor = if session.stroke_residual <= 1e-4 {
                                    spacing
                                } else {
                                    spacing - session.stroke_residual
                                };
                                let mut pts = Vec::new();
                                while cursor <= dist {
                                    let t = (cursor / dist).clamp(0.0, 1.0);
                                    let sample = prev.add(unit.scale(cursor));
                                    let p_i = prev_p + (curr_p - prev_p) * t;
                                    let (r_i, op_i) =
                                        Self::spray_smudge_params_for_pressure(base_r, p_i);
                                    pts.push(sample.x as f32);
                                    pts.push(sample.y as f32);
                                    pts.push(r_i as f32);
                                    pts.push(op_i);
                                    cursor += spacing;
                                }
                                session.stroke_residual =
                                    (dist - (cursor - spacing)).clamp(0.0, spacing);
                                pts.push(pos.x as f32);
                                pts.push(pos.y as f32);
                                pts.push(curr_r as f32);
                                pts.push(curr_opacity);
                                ok = self.draw_spray_particles_sym(
                                    &session.layer_id,
                                    pts,
                                    primary_color,
                                    1.0,
                                    session.is_erase,
                                );
                                session.last_point = pos;
                            }
                        }
                        ok
                    }
                    SprayMode::Splatter => {
                        let base_r = (self.prefs.spray_stroke_width * 0.5).max(2.0);
                        let eff_r = session.spray_engine.settings().radius_for_pressure(curr_p);
                        session.last_radius = eff_r as f32;
                        let dist = pos.distance(session.last_point);
                        let step_dist = (eff_r.min(base_r) * 0.18).max(4.0);
                        session.stroke_residual += dist;
                        session.last_point = pos;
                        session.spray_last_tick_ms = timestamp_ms;
                        let mut ok = false;
                        if session.stroke_residual >= step_dist {
                            let bursts = ((session.stroke_residual / step_dist).floor() as usize)
                                .clamp(1, 3);
                            session.stroke_residual -= (bursts as f64) * step_dist;
                            if session.stroke_residual > step_dist {
                                session.stroke_residual = 0.0;
                            }
                            let raw_count = (bursts * 16).min(48);
                            let particle_count =
                                Self::spray_splatter_count_for_pressure(raw_count, curr_p);
                            let base_rgba = crate::document::argb_to_rgba_arr(primary_color);
                            let particles = session.spray_engine.generate_particles(
                                pos,
                                particle_count,
                                curr_p,
                                base_rgba,
                                None,
                            );
                            let opacity_mul = Self::spray_splatter_opacity_scale(curr_p);
                            let mut pts = Vec::with_capacity(particles.len() * 4);
                            for p in particles {
                                pts.push(p.position.x as f32);
                                pts.push(p.position.y as f32);
                                pts.push(p.radius as f32);
                                pts.push((p.opacity_scale * opacity_mul).clamp(0.0, 1.0) as f32);
                            }
                            if !pts.is_empty() {
                                ok = self.draw_spray_particles_sym(
                                    &session.layer_id,
                                    pts,
                                    primary_color,
                                    0.0,
                                    session.is_erase,
                                );
                            }
                        }
                        ok
                    }
                }
            }
            CanvasTool::Smudge => {
                let dt_ms = (timestamp_ms - session.last_timestamp_ms).max(1.0);
                let (prev_p, curr_p) =
                    Self::smooth_pressure_for_tool(&mut session, pos, pressure, dt_ms);
                session.last_timestamp_ms = timestamp_ms;
                let base_r = (self.prefs.smudge_stroke_width * 0.5).max(2.0);
                let base_strength = self.prefs.smudge_strength;
                let (curr_r, curr_strength) =
                    Self::smudge_params_for_pressure(base_r, base_strength, curr_p);
                session.last_radius = curr_r as f32;
                let softness = self.prefs.smudge_softness;
                let prev = session.last_point;
                let delta = pos.sub(prev);
                let dist = delta.length();
                let spacing = (curr_r * 0.14).max(1.5);
                let mut ok = false;
                if dist > 0.001 && curr_strength > 0.0001 {
                    let avail = session.stroke_residual + dist;
                    if avail < spacing {
                        session.stroke_residual = avail;
                        session.last_point = pos;
                    } else {
                        let steps = ((avail / spacing).floor() as usize).max(1);
                        let unit = delta.scale(1.0 / dist);
                        let mut cursor = spacing - session.stroke_residual;
                        let mut seg_start = prev;
                        for _ in 0..steps {
                            if cursor > dist + 0.001 {
                                break;
                            }
                            let c = cursor.min(dist);
                            let t = (c / dist).clamp(0.0, 1.0);
                            let p_i = prev_p + (curr_p - prev_p) * t;
                            let (r_i, strength_i) =
                                Self::smudge_params_for_pressure(base_r, base_strength, p_i);
                            let seg_end = prev.add(unit.scale(c));
                            ok |= self.apply_smudge_dab_sym(
                                &session.layer_id,
                                seg_start,
                                seg_end,
                                r_i,
                                strength_i,
                                softness,
                            );
                            seg_start = seg_end;
                            cursor += spacing;
                        }
                        session.stroke_residual =
                            (avail - (steps as f64) * spacing).clamp(0.0, spacing);
                        session.last_point = pos;
                    }
                }
                ok
            }
            CanvasTool::Liquify => {
                let dt_ms = (timestamp_ms - session.last_timestamp_ms).max(1.0);
                let (prev_p, curr_p) =
                    Self::smooth_pressure_for_tool(&mut session, pos, pressure, dt_ms);
                session.last_timestamp_ms = timestamp_ms;
                let base_r = (self.prefs.liquify_stroke_width * 0.5).max(2.0);
                let base_strength = self.prefs.liquify_strength;
                let softness = self.prefs.liquify_softness;
                let base_mix = self.prefs.liquify_mix;
                let (curr_r, curr_strength, _) =
                    Self::liquify_params_for_pressure(base_r, base_strength, base_mix, curr_p);
                session.last_radius = curr_r as f32;
                let prev = session.last_point;
                let delta = pos.sub(prev);
                let dist = delta.length();
                let spacing = (curr_r * 0.18).max(1.0);
                let mut ok = false;
                if dist > 0.001 && curr_strength > 0.0001 {
                    let avail = session.stroke_residual + dist;
                    if avail < spacing {
                        session.stroke_residual = avail;
                        session.last_point = pos;
                    } else {
                        let steps = ((avail / spacing).floor() as usize).max(1);
                        let unit = delta.scale(1.0 / dist);
                        let mut cursor = spacing - session.stroke_residual;
                        let mut seg_start = prev;
                        for _ in 0..steps {
                            if cursor > dist + 0.001 {
                                break;
                            }
                            let c = cursor.min(dist);
                            let t = (c / dist).clamp(0.0, 1.0);
                            let p_i = prev_p + (curr_p - prev_p) * t;
                            let (r_i, strength_i, mix_i) = Self::liquify_params_for_pressure(
                                base_r,
                                base_strength,
                                base_mix,
                                p_i,
                            );
                            let seg_end = prev.add(unit.scale(c));
                            ok |= self.apply_liquify_dab_sym(
                                &session.layer_id,
                                seg_start,
                                seg_end,
                                r_i,
                                strength_i,
                                softness,
                                mix_i,
                            );
                            seg_start = seg_end;
                            cursor += spacing;
                        }
                        session.stroke_residual =
                            (avail - (steps as f64) * spacing).clamp(0.0, spacing);
                        session.last_point = pos;
                    }
                }
                ok
            }
            CanvasTool::SelectionPen => {
                let erase = session.selection_pen_erase;
                let base_r = (self.selection_pen_size * 0.5).max(0.5);
                let dt_ms = (timestamp_ms - session.last_timestamp_ms).max(1.0);
                let (r0, r1) = if self.prefs.selection_pen_pressure_enabled
                    && session.pressure_source.enabled()
                {
                    let (prev_p, curr_p) =
                        Self::smooth_pressure_for_tool(&mut session, pos, pressure, dt_ms);
                    let r0 = if session.last_radius > 0.0 {
                        session.last_radius as f64
                    } else {
                        Self::selection_pen_radius_for_pressure(base_r, prev_p)
                    };
                    let r1 = Self::selection_pen_radius_for_pressure(base_r, curr_p);
                    (r0, r1)
                } else {
                    (base_r, base_r)
                };
                session.last_timestamp_ms = timestamp_ms;
                let changed = !erase || self.active_doc().selection_mask.is_some();
                if changed {
                    self.active_doc_mut().paint_selection_tapered_segment(
                        session.last_point,
                        pos,
                        r0,
                        r1,
                        erase,
                    );
                }
                session.last_point = pos;
                session.last_radius = r1 as f32;
                changed
            }
            CanvasTool::Selection => {
                // Only update `selection_preview` during drag; commit to `selection_mask` on pointer_up.
                let shift = (modifiers & MOD_SHIFT) != 0;
                let end = if shift
                    && matches!(
                        self.selection_shape,
                        SelectionShape::Rectangle | SelectionShape::Ellipse
                    ) {
                    Self::constrain_square(session.drag_origin, pos)
                } else {
                    pos
                };
                let shape = self.selection_shape.clone();
                let pts = Self::build_selection_preview_points(&shape, session.drag_origin, end);
                let doc = self.active_doc_mut();
                doc.selection_preview = Some(SelectionPreviewOverlay {
                    shape,
                    additive: session.selection_additive_drag,
                    start: session.drag_origin,
                    end,
                    closed: true,
                    points: pts,
                    hover: None,
                });
                doc.mark_overlay_changed();
                session.last_point = end;
                true
            }
            CanvasTool::LayerAdjust => {
                let dx = (pos.x - session.drag_origin.x).round() as i32;
                let dy = (pos.y - session.drag_origin.y).round() as i32;
                if dx == session.layer_drag_dx && dy == session.layer_drag_dy {
                    session.last_point = pos;
                    false
                } else {
                    session.layer_drag_dx = dx;
                    session.layer_drag_dy = dy;
                    session.last_point = pos;
                    self.active_doc_mut().update_layer_adjust_preview(dx, dy)
                }
            }
            CanvasTool::Shape => {
                let variant = self.shape_variant.clone();
                let creative_v = Self::shape_variant_to_creative(&variant);
                let shift = (modifiers & MOD_SHIFT) != 0;
                let mut end = if shift {
                    ShapeGenerator::apply_shift_constraint(session.drag_origin, pos, creative_v)
                } else {
                    pos
                };
                end = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(end, Some(session.drag_origin));
                let pts = ShapeGenerator::build_stroke_points(
                    session.drag_origin,
                    end,
                    creative_v,
                    false,
                );
                let filled = self.prefs.shape_tool_fill_enabled;
                let width = self.prefs.pen_stroke_width;
                let doc = self.active_doc_mut();
                doc.shape_preview = Some(ShapePreviewOverlay {
                    variant,
                    filled,
                    start: session.drag_origin,
                    end,
                    stroke_width: width,
                    color_argb: primary_color,
                    points: pts,
                });
                doc.mark_overlay_changed();
                session.last_point = end;
                true
            }
            CanvasTool::Text => {
                if !self.text_tool.session_active {
                    return false;
                }
                let zoom = self.active_doc().view_zoom.max(0.05);
                let shift = (modifiers & MOD_SHIFT) != 0;
                match self.text_editor.pointer_mode {
                    TextPointerMode::Moving {
                        start_pointer,
                        start_origin,
                        ..
                    } => {
                        let new_ox = start_origin.x + (pos.x - start_pointer.x);
                        let new_oy = start_origin.y + (pos.y - start_pointer.y);
                        if (new_ox - self.text_tool.origin_x).abs() > 0.1
                            || (new_oy - self.text_tool.origin_y).abs() > 0.1
                        {
                            self.text_tool.origin_x = new_ox;
                            self.text_tool.origin_y = new_oy;
                            self.text_editor.pointer_mode = TextPointerMode::Moving {
                                start_pointer,
                                start_origin,
                                moved: true,
                            };
                            session.text_drag_moved = true;
                            session.last_point = pos;
                            let drag_dx = (new_ox - start_origin.x).round() as i32;
                            let drag_dy = (new_oy - start_origin.y).round() as i32;
                            let doc = self.active_doc_mut();
                            let _ = doc.offset_active_text_preview(drag_dx, drag_dy);
                            doc.mark_overlay_changed();
                            true
                        } else {
                            false
                        }
                    }
                    TextPointerMode::Selecting => {
                        let (dx, dy) = self.active_text_drag_offset();
                        if let Some(geom) = self.text_editor.geometry.as_ref() {
                            let raw_off =
                                geom.hit_test_canvas(pos.x as f32 - dx, pos.y as f32 - dy);
                            let offset =
                                TextEditorState::clamp_char_boundary(&self.text_tool.text, raw_off);
                            if offset != self.text_editor.cursor_byte {
                                self.text_editor.cursor_byte = offset;
                                self.text_editor.preferred_axis = None;
                                self.text_editor.bump_caret_rev();
                                session.last_point = pos;
                                self.active_doc_mut().mark_overlay_changed();
                                return true;
                            }
                        }
                        false
                    }
                    TextPointerMode::CreatingBox { start, is_box, .. } => {
                        let threshold = 8.0 / zoom;
                        let now_box = is_box || start.distance(pos) > threshold;
                        self.text_editor.pointer_mode = TextPointerMode::CreatingBox {
                            start,
                            current: pos,
                            is_box: now_box,
                        };
                        session.last_point = pos;
                        if now_box {
                            self.active_doc_mut().mark_overlay_changed();
                            true
                        } else {
                            false
                        }
                    }
                    TextPointerMode::Rotating {
                        center,
                        start_angle_rad,
                        start_rotation_deg,
                    } => {
                        let angle = (pos.y - center[1]).atan2(pos.x - center[0]);
                        let delta_deg = (angle - start_angle_rad).to_degrees();
                        let mut deg = start_rotation_deg + delta_deg;
                        if shift {
                            deg = (deg / 15.0).round() * 15.0;
                        }
                        deg = normalize_rotation_deg(deg);
                        if (deg - self.text_tool.rotation_deg).abs() > 1e-3 {
                            self.text_tool.rotation_deg = deg;
                            session.last_point = pos;
                            self.rebuild_active_text_preview();
                            true
                        } else {
                            false
                        }
                    }
                    TextPointerMode::Resizing {
                        handle,
                        start_origin,
                        start_box_w,
                        start_box_h,
                        start_font_size,
                        start_rotation_deg,
                        start_is_box_mode,
                        start_box_width_opt,
                        start_box_height_opt,
                        anchor_canvas,
                        scale_font,
                        ..
                    } => {
                        // Inverse-rotate pointer into the starting box's local coordinate frame.
                        let lcx = start_box_w * 0.5;
                        let lcy = start_box_h * 0.5;
                        let rx = pos.x - (start_origin.x + lcx);
                        let ry = pos.y - (start_origin.y + lcy);
                        let (sin, cos) = start_rotation_deg.to_radians().sin_cos();
                        let px = lcx + rx * cos + ry * sin;
                        let py = lcy - rx * sin + ry * cos;

                        let min_dim = self.text_tool.font_size.clamp(6.0, 1000.0).max(12.0);
                        let new_w = match handle {
                            TextHandleKind::NorthWest
                            | TextHandleKind::West
                            | TextHandleKind::SouthWest => (start_box_w - px).max(min_dim),
                            TextHandleKind::NorthEast
                            | TextHandleKind::East
                            | TextHandleKind::SouthEast => px.max(min_dim),
                            _ => start_box_w,
                        };
                        let new_h = match handle {
                            TextHandleKind::NorthWest
                            | TextHandleKind::North
                            | TextHandleKind::NorthEast => (start_box_h - py).max(min_dim),
                            TextHandleKind::SouthWest
                            | TextHandleKind::South
                            | TextHandleKind::SouthEast => py.max(min_dim),
                            _ => start_box_h,
                        };

                        if scale_font {
                            let sx = new_w / start_box_w.max(1.0);
                            let sy = new_h / start_box_h.max(1.0);
                            let raw_scale = ((sx + sy) * 0.5).max(0.05);
                            let new_fs = (start_font_size * raw_scale).clamp(6.0, 1000.0);
                            let actual_scale = new_fs / start_font_size.max(1.0);
                            self.text_tool.font_size = new_fs;
                            if start_is_box_mode {
                                self.text_tool.is_box_mode = true;
                                self.text_tool.box_width =
                                    start_box_width_opt.map(|w| (w * actual_scale).max(16.0));
                                self.text_tool.box_height =
                                    start_box_height_opt.map(|h| (h * actual_scale).max(16.0));
                            }
                        } else {
                            self.text_tool.is_box_mode = true;
                            match handle {
                                TextHandleKind::East | TextHandleKind::West => {
                                    self.text_tool.box_width = Some(new_w.max(min_dim));
                                    self.text_tool.box_height = start_box_height_opt;
                                }
                                TextHandleKind::North | TextHandleKind::South => {
                                    self.text_tool.box_height = Some(new_h.max(min_dim));
                                    self.text_tool.box_width = start_box_width_opt;
                                }
                                _ => {
                                    self.text_tool.box_width = Some(new_w.max(min_dim));
                                    self.text_tool.box_height = Some(new_h.max(min_dim));
                                }
                            }
                        }

                        // Compute exact post-reflow box dimensions, then solve origin so opposite anchor stays pinned.
                        let td_probe = self.current_display_text_data();
                        let probe_geom =
                            LiveDocument::layout_text_geometry(&mut self.text_engine, &td_probe);
                        let actual_w = (probe_geom.box_width as f64).max(1.0);
                        let actual_h = (probe_geom.box_height as f64).max(1.0);
                        let new_anchor_local = resize_anchor_local(handle, actual_w, actual_h);
                        let (new_ox, new_oy) = solve_origin_for_fixed_anchor(
                            actual_w,
                            actual_h,
                            start_rotation_deg,
                            new_anchor_local[0],
                            new_anchor_local[1],
                            anchor_canvas,
                        );
                        self.text_tool.origin_x = new_ox;
                        self.text_tool.origin_y = new_oy;
                        session.last_point = pos;
                        self.rebuild_active_text_preview();
                        true
                    }
                    TextPointerMode::Idle => false,
                }
            }
            CanvasTool::Eyedropper => {
                session.last_point = pos;
                self.sample_eyedropper_at(pos)
            }
            _ => false,
        };

        self.active_doc_mut().active_stroke = Some(session);
        changed
    }

    #[allow(clippy::too_many_arguments)]
    fn pointer_up_impl(
        &mut self,
        tool: CanvasTool,
        pos: Point2,
        pressure: f64,
        timestamp_ms: f64,
        modifiers: u32,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
        cancelled: bool,
    ) -> bool {
        if let Some(ft) = self.active_doc_mut().free_transform.as_mut() {
            if ft.state.active_handle().is_some() {
                ft.state.end_drag();
                return true;
            }
        }
        if self.active_doc().perspective.active_handle().is_some() {
            self.active_doc_mut().perspective.pointer_up();
            if cancelled {
                if let Some(tx) = self.pending_perspective_undo.take() {
                    if let Some(doc) = self.documents.iter_mut().find(|d| d.id == tx.doc_id) {
                        doc.perspective = sanitize_perspective_guide(&tx.initial_guide);
                        doc.mark_overlay_changed();
                        doc.sync_dirty_from_revision();
                    }
                }
            } else {
                let _ = self.flush_pending_perspective_transaction();
            }
            return true;
        }
        if let Some(drag) = self.scene3d_gizmo_drag.take() {
            self.scene3d_gizmo_active_axis = None;
            self.pending_scene3d_interactive_render = None;
            crate::native_bridge::sync_scene3d_camera_dragging_flag(false);
            if cancelled {
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        s3d.params.camera = drag.initial_camera;
                        s3d.params.facial_features.head.scale_xyz = drag.initial_scale_xyz;
                    }
                }
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
            if drag.moved {
                let params_changed = self
                    .active_doc()
                    .layer_index(&drag.layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .is_some_and(|s| s.params != drag.initial_meta.params);
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                if params_changed {
                    self.active_doc_mut().push_scene3d_meta_undo(
                        drag.layer_id,
                        drag.initial_meta,
                        history_limit,
                    );
                    self.schedule_thumbnail_refresh();
                    self.maybe_refresh_scene3d_quad_view();
                }
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
            self.active_doc_mut().mark_overlay_changed();
            return false;
        }
        if let Some(drag) = self.scene3d_camera_drag.take() {
            self.pending_scene3d_interactive_render = None;
            crate::native_bridge::sync_scene3d_camera_dragging_flag(false);
            if cancelled {
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        s3d.params.camera = drag.initial_camera;
                    }
                }
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                return true;
            }
            if drag.moved {
                let camera_changed = self
                    .active_doc()
                    .layer_index(&drag.layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .is_some_and(|s| s.params.camera != drag.initial_camera);
                // 抬笔后重建完整 G-Buffer + TransformedSurfaceCache，确保抬笔后第一笔就能精准 3D 回投绘画
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                if camera_changed {
                    self.active_doc_mut().push_scene3d_meta_undo(
                        drag.layer_id,
                        drag.initial_meta,
                        history_limit,
                    );
                    self.schedule_thumbnail_refresh();
                    self.maybe_refresh_scene3d_quad_view();
                    return true;
                }
                return true;
            }
            return false;
        }
        if cancelled {
            if tool == CanvasTool::PerspectivePen
                && self.active_doc().perspective_pen_preview.is_some()
            {
                let doc = self.active_doc_mut();
                doc.perspective_pen_preview = None;
                doc.mark_overlay_changed();
                return true;
            }
            if tool == CanvasTool::Selection
                && self.selection_shape == SelectionShape::Polygon
                && !self.active_doc().polygon_selection_points.is_empty()
            {
                let doc = self.active_doc_mut();
                doc.polygon_selection_points.clear();
                doc.selection_preview = None;
                doc.mark_overlay_changed();
                return true;
            }
        }

        let Some(mut session) = self.active_doc_mut().active_stroke.take() else {
            return false;
        };

        if cancelled {
            // A short, very light stroke can have a visible wet tail before
            // its first undo tile exists. Invalidate that frame on cancel too.
            if session.pending_start_stamp
                || self.stroke_smoother.smooth_have_tangent
                || session.streamline.is_some()
                || matches!(session.pressure_source, PressureSource::Virtual(_))
            {
                crate::native_bridge::bump_pixel_revision();
            }
            self.stroke_smoother.reset();
            if tool == CanvasTool::Shape {
                let doc = self.active_doc_mut();
                doc.shape_preview = None;
                doc.perspective.reset_lock();
                doc.mark_overlay_changed();
                return true;
            }
            if tool == CanvasTool::Selection {
                let doc = self.active_doc_mut();
                doc.selection_preview = None;
                doc.mark_overlay_changed();
                return true;
            }
            if tool == CanvasTool::CurvePen {
                let doc = self.active_doc_mut();
                doc.curve_pen_state.pending_end = None;
                doc.curve_pen_state.drag_origin = None;
                doc.curve_pen_state.drag_delta = Point2::ZERO;
                doc.curve_pen_state.control_point = None;
                doc.curve_pen_state.preview_points.clear();
                doc.curve_pen_state.placing_segment = false;
                doc.curve_pen_state.last_commit_ms = None;
                doc.curve_pen_state.last_commit_pos = None;
                doc.perspective.reset_lock();
                doc.mark_overlay_changed();
                return true;
            }
            if tool == CanvasTool::VectorPen {
                let doc = self.active_doc_mut();
                if doc.vector_pen.cancel_drag() {
                    doc.mark_overlay_changed();
                }
                return true;
            }
            if tool == CanvasTool::LayerAdjust {
                let _ = self.active_doc_mut().cancel_layer_adjust_preview();
                return true;
            }
            if tool == CanvasTool::Text {
                self.text_editor.pointer_mode = TextPointerMode::Idle;
                if let Some(initial) = self.text_editor.pointer_drag_initial_snapshot.take() {
                    self.apply_text_draft_snapshot(initial);
                    if self.text_tool.session_active {
                        self.rebuild_active_text_preview();
                    }
                }
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
            self.cancel_stroke_undo_or_3d_proxy(
                &session.layer_id,
                session.tile_undo_active,
                session.history_pushed,
            );
            return true;
        }

        match tool {
            CanvasTool::Pen | CanvasTool::Eraser => {
                // On pointer-up, always target the true release point rather than
                // truncating 45% short through the low-pass EMA filter.
                let end_pt = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(pos, Some(session.anchor_point));

                let end_pressure = if session.pressure_source.enabled() {
                    pressure.clamp(0.0, 1.0)
                } else {
                    session.last_mapped_pressure
                };
                let end_r = if session.pressure_source.enabled() {
                    let end_info = StrokeSampleInfo {
                        pressure: end_pressure,
                        drawing_speed: session.last_drawing_speed,
                        x_tilt_deg: (session.last_tilt_x * 90.0).clamp(-60.0, 60.0),
                        y_tilt_deg: (session.last_tilt_y * 90.0).clamp(-60.0, 60.0),
                        drawing_angle_rad: session.last_drawing_angle,
                        stroke_distance_px: session.stroke_distance_px,
                        dab_index: session.dab_index,
                        fuzzy_dab: 0.5,
                        fuzzy_stroke: session.fuzzy_stroke,
                        canvas_rotation_deg: self.active_doc().view_rotation_deg,
                        ..StrokeSampleInfo::default()
                    };
                    (session.base_radius * session.brush_dynamics.eval_size(&end_info)).max(0.02)
                        as f32
                } else {
                    session.prev_control_radius.max(0.5)
                };

                let hollow = session.begin_hollow_batch(params);
                let mut stationary_tap_done = false;
                if session.pending_start_stamp {
                    if end_pt.distance(session.anchor_point) < 0.05 {
                        // A pressure-only contact can peak between the first and
                        // last event. Preserve it even without positional motion.
                        let tap_r = if end_pressure > session.last_mapped_pressure
                            || (session.start_raw_pressure <= 0.001 && end_pressure > 0.0)
                        {
                            session.last_mapped_pressure = end_pressure;
                            end_r
                        } else if session.start_raw_pressure > 0.001 {
                            session.last_radius
                        } else {
                            (session.base_radius * 0.25) as f32
                        };
                        session.pending_start_stamp = false;
                        self.stamp_initial_contact(&mut session, Some(tap_r), params);
                        stationary_tap_done = true;
                    } else {
                        // Ultra-fast flick (pointerdown -> pointerup without intermediate move):
                        // stamp the resolved start tip before drawing the single stroke segment.
                        let resolved_start_r = if session.start_raw_pressure <= 0.001 {
                            0.02f32
                        } else {
                            session.last_radius.max(0.02)
                        };
                        session.last_radius = resolved_start_r;
                        session.prev_control_radius = resolved_start_r;
                        if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                            prev.radius = resolved_start_r;
                        }
                        session.pending_start_stamp = false;
                        if resolved_start_r > 0.05 {
                            self.commit_start_stamp_for_session(
                                &mut session,
                                resolved_start_r,
                                params,
                            );
                        }
                    }
                }

                if stationary_tap_done {
                    // Single tap dot already stamped; no segment or exit tail to flush.
                } else if !self.stroke_smoother.cubic_enabled && session.streamline.is_none() {
                    // Pixel-art (`snap_to_pixel`) brush: finish straight segment and close tail.
                    if end_pt.distance(session.last_point) > 0.05 {
                        let start_pt = session.last_point;
                        let start_r = session.last_radius;
                        let seg_end_r = if session.pressure_source.enabled() {
                            end_r
                        } else {
                            start_r
                        };
                        let _ = self.draw_segment_with_residual(
                            &mut session,
                            start_pt,
                            end_pt,
                            start_r,
                            seg_end_r,
                            params,
                        );
                        session.last_point = end_pt;
                        session.last_radius = seg_end_r;
                    }
                } else {
                    let up_dt = timestamp_ms - session.last_timestamp_ms;
                    let dt_fallback = if let Some(line) = session.streamline.as_mut() {
                        if self.prefs.stroke_stabilizer_strength > 0.0001 {
                            line.steady_interval()
                        } else {
                            line.packet_interval(up_dt)
                        }
                    } else if self.stroke_smoother.last_valid_dt_ms > 0.0 {
                        self.stroke_smoother.last_valid_dt_ms.max(1.0)
                    } else {
                        16.0
                    };

                    // Flush any deferred mouse point suppressed by the stair-step gate so
                    // intermediate direction and tail endpoints are never dropped on pen-up.
                    if let Some(pending_raw) = self.stroke_smoother.pending_mouse_pos.take() {
                        let pending_pt = self
                            .active_doc_mut()
                            .perspective
                            .snap_stroke_point(pending_raw, Some(session.anchor_point));
                        let prev_pos = self
                            .stroke_smoother
                            .smooth_previous
                            .map(|s| s.pos)
                            .unwrap_or(session.last_point);
                        if pending_pt.distance(prev_pos) > 0.05
                            && end_pt.distance(pending_pt) > 0.25
                        {
                            self.stroke_smoother.effective_ts_ms += dt_fallback;
                            let sample = CubicSmoothSample {
                                pos: pending_pt,
                                radius: end_r,
                                timestamp_ms: self.stroke_smoother.effective_ts_ms,
                                pressure: session.last_mapped_pressure,
                                speed: session.last_drawing_speed,
                                tilt_x: session.last_tilt_x,
                                tilt_y: session.last_tilt_y,
                                barrel_rotation_deg: session.last_barrel_rotation_deg,
                            };
                            let _ = self.feed_stroke_sample(&mut session, sample, params);
                        }
                    }

                    // Include pressure-only contacts, even if the last move
                    // and lift share a position.
                    let previous = self.stroke_smoother.smooth_previous;
                    let moved =
                        end_pt.distance(previous.map_or(session.last_point, |p| p.pos)) > 0.05;
                    if moved
                        || (session.pressure_source.enabled()
                            && previous.is_some_and(|p| end_pressure > p.pressure))
                    {
                        self.stroke_smoother.effective_ts_ms += dt_fallback;
                        let sample = CubicSmoothSample {
                            pos: end_pt,
                            radius: end_r,
                            timestamp_ms: self.stroke_smoother.effective_ts_ms,
                            pressure: end_pressure,
                            speed: session.last_drawing_speed,
                            tilt_x: session.last_tilt_x,
                            tilt_y: session.last_tilt_y,
                            barrel_rotation_deg: session.last_barrel_rotation_deg,
                        };
                        let _ = self.feed_stroke_sample(&mut session, sample, params);
                        session.last_mapped_pressure = end_pressure;
                    }

                    // Emit the final cubic segment (`older -> prev`) on stroke completion.
                    if session.streamline.is_some() {
                        self.finish_streamline(&mut session, params);
                    } else {
                        let _ = self.finish_cubic_smoothing(&mut session, params);
                    }
                }

                if !stationary_tap_done {
                    // A final pressure increase at an unchanged position is a
                    // contact, even when spacing left no residual segment.
                    let pressed = session.pressure_source.enabled()
                        && end_pt.distance(session.last_point) < 0.05
                        && end_pressure > 0.0
                        && end_r > session.last_radius + 0.01;
                    if pressed {
                        session.last_mapped_pressure = end_pressure;
                        session.last_radius = end_r;
                    }
                    self.flush_stroke_end_stamp(&mut session, params, pressed);
                }
                self.finish_hollow_batch(&mut session, params, hollow);
                self.stroke_smoother.reset();
                self.finish_stroke_undo_or_3d_proxy(
                    &session.layer_id,
                    session.tile_undo_active,
                    history_limit,
                );
                let doc = self.active_doc_mut();
                doc.perspective.reset_lock();
                doc.last_brush_anchor = Some(session.last_point);
                self.schedule_thumbnail_refresh();
                true
            }
            CanvasTool::CurvePen => {
                self.active_doc_mut().perspective.reset_lock();
                let state = self.active_doc().curve_pen_state.clone();
                if !state.placing_segment {
                    return false;
                }
                let (Some(start), Some(end)) = (state.anchor, state.pending_end) else {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state.placing_segment = false;
                    doc.curve_pen_state.preview_points.clear();
                    doc.mark_overlay_changed();
                    return true;
                };
                let ctrl =
                    CurvePenPath::compute_quadratic_control_point(start, end, state.drag_delta);
                let bounds = CanvasBounds::new(
                    self.active_doc().width as f64,
                    self.active_doc().height as f64,
                );
                let width = self.prefs.pen_stroke_width;
                let sim_p = self.appearance_tuning.feature_virtual_pressure
                    && self.prefs.simulate_pen_pressure;
                let spacing = if sim_p {
                    (width * 0.15).clamp(0.75, 2.5)
                } else {
                    (width * 0.25).clamp(1.0, 4.0)
                };
                let sampled =
                    CurvePenPath::sample_quadratic_segment(start, ctrl, end, spacing, Some(bounds));
                let base_r = (width * 0.5).max(0.5);
                let layer_id = session.layer_id.clone();

                if sampled.len() >= 2 {
                    let brush_tip = self.resolve_active_brush_tip();
                    let masked_custom_mask = self.resolve_active_masked_brush_mask();
                    let pattern_raster = self.resolve_active_pattern_raster();
                    if let Some(tip) = brush_tip {
                        session.custom_mask = Some(tip.custom_mask);
                        session.custom_rgba_tip = tip.rgba_tip;
                        session.custom_extra_masks = tip.extra_masks;
                        session.custom_frame_selection_mode = tip.frame_selection_mode;
                    }
                    session.masked_custom_mask = masked_custom_mask;
                    session.pattern_raster = pattern_raster;
                    session.base_radius = base_r;
                    session.stroke_color_argb = primary_color;
                    session.is_erase = is_erase;
                    session.pressure_source = if sim_p {
                        PressureSource::Stylus(0.0)
                    } else {
                        PressureSource::Constant
                    };

                    let canvas_rot = self.active_doc().view_rotation_deg;
                    if sim_p {
                        let zero_info = StrokeSampleInfo {
                            pressure: 0.0,
                            canvas_rotation_deg: canvas_rot,
                            ..StrokeSampleInfo::default()
                        };
                        let full_info = StrokeSampleInfo {
                            pressure: 1.0,
                            canvas_rotation_deg: canvas_rot,
                            ..StrokeSampleInfo::default()
                        };
                        let size_responds = (session.brush_dynamics.eval_size(&full_info)
                            - session.brush_dynamics.eval_size(&zero_info))
                        .abs()
                            > 1e-4;
                        if !size_responds
                            && !session.brush_dynamics.opacity.enabled
                            && !session.brush_dynamics.flow.enabled
                        {
                            let mut fallback_preset = self.effective_brush_preset();
                            fallback_preset.size_dynamics_enabled = true;
                            fallback_preset.size_curve = "0,0;1,1;".to_string();
                            fallback_preset.size_sensor = "pressure".to_string();
                            session.brush_dynamics = fallback_preset.build_dynamics();
                        }
                    }

                    let min_r: f32 = if sim_p { 0.02 } else { 0.5 };
                    let sample_angles: Vec<f64> = (0..sampled.len())
                        .map(|idx| {
                            let cur = sampled[idx].position;
                            for next in &sampled[idx + 1..] {
                                let d = next.position.sub(cur);
                                if d.length_squared() > 1e-10 {
                                    return d.y.atan2(d.x);
                                }
                            }
                            for prev in sampled[..idx].iter().rev() {
                                let d = cur.sub(prev.position);
                                if d.length_squared() > 1e-10 {
                                    return d.y.atan2(d.x);
                                }
                            }
                            0.0
                        })
                        .collect();
                    let sample_eval: Vec<(f64, f32)> = sampled
                        .iter()
                        .zip(sample_angles.iter().copied())
                        .map(|(s, angle_rad)| {
                            if !sim_p {
                                (1.0, (base_r as f32).max(0.5))
                            } else {
                                let mp = self.map_pressure(s.pressure.clamp(0.0, 1.0));
                                let info = StrokeSampleInfo {
                                    pressure: mp,
                                    drawing_angle_rad: angle_rad,
                                    canvas_rotation_deg: canvas_rot,
                                    ..StrokeSampleInfo::default()
                                };
                                let r = ((base_r * session.brush_dynamics.eval_size(&info)) as f32)
                                    .max(min_r);
                                (mp, r)
                            }
                        })
                        .collect();

                    let is_3d_layer = self
                        .active_doc()
                        .layer_index(&layer_id)
                        .is_some_and(|i| self.active_doc().layers[i].scene_3d.is_some());
                    if is_3d_layer {
                        let mode = if is_erase {
                            Scene3dProxyMode::Replace
                        } else {
                            Scene3dProxyMode::Overlay
                        };
                        self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode);
                    }

                    let tile_undo_started = self
                        .active_doc_mut()
                        .begin_tile_undo(&layer_id, history_limit);
                    if tile_undo_started && !is_3d_layer {
                        self.active_doc_mut().prepare_shared_brush(&layer_id);
                    }

                    if !params.is_hollow_active(is_erase) && !params.snap_to_pixel {
                        session.scratch_dabs.clear();
                        session.scratch_colors.clear();
                        let mut residual = 0.0f32;
                        let (p_first, r_first) = sample_eval[0];
                        if !sim_p || r_first > 0.05 {
                            let (dab, dab_col) = make_brush_dab_for_session(
                                &mut session,
                                sampled[0].position.x as f32,
                                sampled[0].position.y as f32,
                                r_first * 2.0,
                                p_first,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                sample_angles[0],
                                canvas_rot,
                                params,
                                primary_color,
                            );
                            if dab.opacity * dab.flow > 1e-4 {
                                session.scratch_dabs.push(dab);
                                if let Some(col) = dab_col {
                                    session.scratch_colors.push(col);
                                }
                            }
                        }

                        for i in 0..sampled.len() - 1 {
                            let (p0, r0) = sample_eval[i];
                            let (p1, r1) = sample_eval[i + 1];
                            sample_brush_dabs_along_chord(
                                &mut session,
                                sampled[i].position.x as f32,
                                sampled[i].position.y as f32,
                                sampled[i + 1].position.x as f32,
                                sampled[i + 1].position.y as f32,
                                r0,
                                r1,
                                p0,
                                p1,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                canvas_rot,
                                params,
                                primary_color,
                                &mut residual,
                            );
                        }

                        let (p_last, last_r) = *sample_eval.last().unwrap();
                        if !sim_p || last_r > 0.05 {
                            let end_step = directional_spacing(
                                last_r * 2.0,
                                last_r * 2.0 * params.ratio,
                                params.use_auto_spacing,
                                params.auto_spacing_coeff,
                                params.spacing,
                                params.isotropic_spacing,
                                1.0,
                                1.0,
                                0.0,
                                0.0,
                                1.0,
                            );
                            if residual >= (end_step * 0.25).min(0.5)
                                || session.scratch_dabs.is_empty()
                            {
                                let last_pt = sampled.last().unwrap();
                                let last_angle = *sample_angles.last().unwrap_or(&0.0);
                                let (dab, dab_col) = make_brush_dab_for_session(
                                    &mut session,
                                    last_pt.position.x as f32,
                                    last_pt.position.y as f32,
                                    last_r * 2.0,
                                    p_last,
                                    0.0,
                                    0.0,
                                    0.0,
                                    0.0,
                                    last_angle,
                                    canvas_rot,
                                    params,
                                    primary_color,
                                );
                                if dab.opacity * dab.flow > 1e-4 {
                                    session.scratch_dabs.push(dab);
                                    if let Some(col) = dab_col {
                                        session.scratch_colors.push(col);
                                    }
                                }
                            }
                        } else if session.scratch_dabs.is_empty() {
                            let mid_idx = sampled.len() / 2;
                            let (p_mid, r_mid) = sample_eval[mid_idx];
                            let (dab, dab_col) = make_brush_dab_for_session(
                                &mut session,
                                sampled[mid_idx].position.x as f32,
                                sampled[mid_idx].position.y as f32,
                                r_mid.max(0.02) * 2.0,
                                p_mid,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                sample_angles[mid_idx],
                                canvas_rot,
                                params,
                                primary_color,
                            );
                            session.scratch_dabs.push(dab);
                            if let Some(col) = dab_col {
                                session.scratch_colors.push(col);
                            }
                        }

                        let _ = self.draw_sampled_dabs(&mut session, params);
                    } else {
                        let mut batch = Vec::new();
                        let mut residual = 0.0f32;
                        let cm_dims = session.custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
                        for (i, pair) in sampled.windows(2).enumerate() {
                            let (_, r0) = sample_eval[i];
                            let (_, r1) = sample_eval[i + 1];
                            let include_start = i == 0 && (!sim_p || r0 > 0.05);
                            cpu_brush_sample_segment_points_with_residual(
                                &mut batch,
                                pair[0].position.x as f32,
                                pair[0].position.y as f32,
                                pair[1].position.x as f32,
                                pair[1].position.y as f32,
                                r0,
                                r1,
                                params.shape,
                                include_start,
                                params.random_rotation,
                                params.smooth_rotation,
                                (i as u32).wrapping_add(1),
                                params.rotation_jitter,
                                params.spacing,
                                params.scatter,
                                params.snap_to_pixel,
                                cm_dims,
                                &mut residual,
                            );
                        }
                        let (_, last_r) = *sample_eval.last().unwrap();
                        let end_step =
                            (last_r.abs().max(min_r) * 2.0 * params.spacing.clamp(0.02, 2.5))
                                .max(0.25);
                        if (!sim_p || last_r > 0.05)
                            && (residual >= (end_step * 0.25).min(0.5) || batch.is_empty())
                            && let Some(last_pt) = sampled.last()
                        {
                            let pt = cpu_brush_single_stamp_point(
                                last_pt.position.x as f32,
                                last_pt.position.y as f32,
                                last_r.max(min_r),
                                params.shape,
                                params.random_rotation,
                                (sampled.len() as u32).wrapping_add(1),
                                params.rotation_jitter,
                                params.snap_to_pixel,
                                session.custom_mask.is_some(),
                            );
                            batch.push(pt);
                        }
                        if batch.is_empty() {
                            let mid_idx = sampled.len() / 2;
                            let (_, r_mid) = sample_eval[mid_idx];
                            batch.push(cpu_brush_single_stamp_point(
                                sampled[mid_idx].position.x as f32,
                                sampled[mid_idx].position.y as f32,
                                r_mid.max(min_r),
                                params.shape,
                                params.random_rotation,
                                1,
                                params.rotation_jitter,
                                params.snap_to_pixel,
                                session.custom_mask.is_some(),
                            ));
                        }
                        let assets = session.brush_assets();
                        let custom_mask_ref = session.custom_mask.as_ref();
                        if params.is_hollow_active(is_erase) {
                            self.render_hollow_stroke_points_sym(
                                &layer_id,
                                &batch,
                                primary_color,
                                params,
                                custom_mask_ref,
                                false,
                                assets,
                            );
                        } else {
                            self.draw_brush_points_sym(
                                &layer_id,
                                &batch,
                                primary_color,
                                params,
                                is_erase,
                                custom_mask_ref,
                                assets,
                            );
                        }
                    }
                    self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
                }

                if self.actions.is_tool_recording_active() && sampled.len() >= 2 {
                    let hardness = self.effective_brush_preset().hardness;
                    let opacity = Self::stroke_color_opacity(primary_color);
                    let meta = self.build_stroke_record_meta(&CanvasTool::Pen, true);
                    let rec_points: Vec<misa_rin_formats::actions::RecordedStrokePoint> = sampled
                        .iter()
                        .enumerate()
                        .map(|(idx, s)| misa_rin_formats::actions::RecordedStrokePoint {
                            x: s.position.x,
                            y: s.position.y,
                            pressure: if sim_p {
                                s.pressure.clamp(0.0, 1.0)
                            } else {
                                1.0
                            },
                            tilt_x: 0.0,
                            tilt_y: 0.0,
                            dt_ms: if idx == 0 { 0.0 } else { 4.0 },
                        })
                        .collect();
                    self.actions.record_brush_stroke_with_meta(
                        &CanvasTool::Pen,
                        rec_points,
                        primary_color,
                        width,
                        opacity,
                        hardness,
                        is_erase,
                        meta,
                    );
                }
                let doc = self.active_doc_mut();
                // Advance anchor to `end` for continuous multi-segment curve drawing.
                doc.curve_pen_state = CurvePenInteractiveState {
                    anchor: Some(end),
                    pending_end: None,
                    drag_origin: None,
                    drag_delta: Point2::ZERO,
                    control_point: None,
                    preview_points: Vec::new(),
                    placing_segment: false,
                    last_commit_ms: Some(timestamp_ms),
                    last_commit_pos: Some(pos),
                };
                doc.curve_pen.clear();
                doc.mark_overlay_changed();
                self.schedule_thumbnail_refresh();
                true
            }
            CanvasTool::VectorPen => {
                let outcome = self.active_doc_mut().vector_pen.pointer_up();
                if outcome.just_closed && self.vector_pen_mode == VectorPenMode::Shape {
                    let recorded_poly = if self.actions.is_recording_active() {
                        let mut temp = self.active_doc().vector_pen.clone();
                        temp.closed = true;
                        let poly = temp.sample_path_points(1.5);
                        if poly.len() >= 3 {
                            Some(Self::points_to_compact_json(&poly))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let preset = self.effective_brush_preset();
                    let brush_id = self.brush_library.selected_id().to_string();
                    let width = self.prefs.pen_stroke_width;
                    let color = self.prefs.primary_color;
                    let erase = self.prefs.brush_tools_eraser_mode;
                    let filled = self.active_doc_mut().fill_vector_pen_path(
                        width,
                        color,
                        &preset,
                        erase,
                        history_limit,
                    );
                    if filled {
                        if let Some(points_json) = recorded_poly {
                            self.actions.record_command(
                                "misarin.canvas_fill_polygon",
                                json!({
                                    "points_json": points_json,
                                    "stroke_width": width,
                                    "color_argb": color as i64,
                                    "brush_id": brush_id,
                                    "erase": erase,
                                }),
                                Some(misa_rin_formats::actions::LayerTargetRef::Active),
                                "填充钢笔形状",
                                format!("线宽 {:.1} px", width),
                                vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                                false,
                            );
                        }
                        self.active_doc_mut().vector_pen.clear();
                        self.schedule_thumbnail_refresh();
                    } else if self
                        .active_doc()
                        .selected_layer()
                        .is_some_and(|l| l.text.is_some())
                    {
                        self.trigger_text_layer_guard(Some(pos));
                    }
                }
                self.active_doc_mut().mark_overlay_changed();
                outcome.changed || outcome.just_closed
            }
            CanvasTool::SelectionPen => {
                if session.selection_pen_erase {
                    self.active_doc_mut().prune_empty_selection_mask();
                }
                true
            }
            CanvasTool::Selection => {
                let preview = self.active_doc_mut().selection_preview.take();
                let shift = (modifiers & MOD_SHIFT) != 0;
                let end = if shift
                    && matches!(
                        self.selection_shape,
                        SelectionShape::Rectangle | SelectionShape::Ellipse
                    ) {
                    Self::constrain_square(session.drag_origin, pos)
                } else {
                    preview.map(|p| p.end).unwrap_or(pos)
                };
                let additive = session.selection_additive_drag;
                let dx = (end.x - session.drag_origin.x).abs();
                let dy = (end.y - session.drag_origin.y).abs();
                if dx < 1.0 && dy < 1.0 {
                    if !additive && self.active_doc().selection_mask.is_some() {
                        let doc = self.active_doc_mut();
                        doc.push_undo(history_limit);
                        doc.set_selection_mask_owned(None);
                        doc.mark_overlay_changed();
                        if self.actions.is_recording_active() {
                            self.actions.record_command(
                                "misarin.deselect",
                                json!({}),
                                None,
                                "取消选择",
                                "清除当前选区",
                                vec!["选区: 无".to_string()],
                                false,
                            );
                        }
                    } else {
                        self.active_doc_mut().mark_overlay_changed();
                    }
                    return true;
                }
                let ellipse = self.selection_shape == SelectionShape::Ellipse;
                let doc = self.active_doc_mut();
                doc.push_undo(history_limit);
                doc.set_selection_rect(session.drag_origin, end, ellipse, additive);
                if self.actions.is_recording_active() {
                    self.actions.record_command(
                        "misarin.canvas_select_rect",
                        json!({
                            "x1": session.drag_origin.x,
                            "y1": session.drag_origin.y,
                            "x2": end.x,
                            "y2": end.y,
                            "ellipse": ellipse,
                            "additive": additive,
                        }),
                        None,
                        if ellipse {
                            "椭圆选区"
                        } else {
                            "矩形选区"
                        },
                        format!(
                            "({:.0}, {:.0}) → ({:.0}, {:.0})",
                            session.drag_origin.x, session.drag_origin.y, end.x, end.y
                        ),
                        vec![
                            format!(
                                "起点: ({:.1}, {:.1}), 终点: ({:.1}, {:.1})",
                                session.drag_origin.x, session.drag_origin.y, end.x, end.y
                            ),
                            format!(
                                "形状: {}, 累加: {additive}",
                                if ellipse { "椭圆" } else { "矩形" }
                            ),
                        ],
                        false,
                    );
                }
                true
            }
            CanvasTool::Shape => {
                let preview = self.active_doc_mut().shape_preview.take();
                let variant = self.shape_variant.clone();
                let creative_v = Self::shape_variant_to_creative(&variant);
                let shift = (modifiers & MOD_SHIFT) != 0;
                let mut end = if shift {
                    ShapeGenerator::apply_shift_constraint(session.drag_origin, pos, creative_v)
                } else {
                    preview.map(|p| p.end).unwrap_or(pos)
                };
                end = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(end, Some(session.drag_origin));
                self.active_doc_mut().perspective.reset_lock();
                let filled = self.prefs.shape_tool_fill_enabled;
                let width = self.prefs.pen_stroke_width;
                let preset = self.effective_brush_preset();
                let ok = self.active_doc_mut().apply_shape(
                    variant.clone(),
                    filled,
                    session.drag_origin,
                    end,
                    width,
                    primary_color,
                    &preset,
                    is_erase,
                    false,
                    history_limit,
                );
                self.active_doc_mut().mark_overlay_changed();
                if ok {
                    self.schedule_thumbnail_refresh();
                    if self.actions.is_recording_active() {
                        let v_name = crate::actions::shape_variant_name(&variant);
                        self.actions.record_command(
                            "misarin.canvas_draw_shape",
                            json!({
                                "variant": v_name,
                                "filled": filled,
                                "x1": session.drag_origin.x,
                                "y1": session.drag_origin.y,
                                "x2": end.x,
                                "y2": end.y,
                                "stroke_width": width,
                                "shift_constrained": shift,
                            }),
                            Some(misa_rin_formats::actions::LayerTargetRef::Active),
                            format!("绘制形状 ({v_name})"),
                            format!(
                                "({:.0}, {:.0}) → ({:.0}, {:.0})",
                                session.drag_origin.x, session.drag_origin.y, end.x, end.y
                            ),
                            vec![
                                format!("类型: {v_name}, 填充: {filled}, 线宽: {width:.1} px"),
                                format!(
                                    "区域: ({:.1}, {:.1}) → ({:.1}, {:.1})",
                                    session.drag_origin.x, session.drag_origin.y, end.x, end.y
                                ),
                            ],
                            false,
                        );
                    }
                }
                true
            }
            CanvasTool::LayerAdjust => {
                let adjust_info = self
                    .active_doc()
                    .layer_adjust_preview
                    .as_ref()
                    .map(|p| (p.dx, p.dy, p.crop_outside));
                let committed = self
                    .active_doc_mut()
                    .commit_layer_adjust_preview(history_limit);
                if committed {
                    self.schedule_thumbnail_refresh();
                    if let Some((dx, dy, crop_outside)) = adjust_info {
                        if self.actions.is_recording_active() {
                            self.actions.record_command(
                                "misarin.canvas_translate_layer",
                                json!({
                                    "dx": dx,
                                    "dy": dy,
                                    "crop_outside": crop_outside,
                                }),
                                Some(misa_rin_formats::actions::LayerTargetRef::Active),
                                "移动图层",
                                format!("偏移 ({dx}, {dy}) px"),
                                vec![
                                    format!("位移: dx={dx}, dy={dy}"),
                                    format!("裁切画布外: {crop_outside}"),
                                ],
                                false,
                            );
                        }
                    }
                }
                committed
            }
            CanvasTool::Text => {
                let mode = std::mem::take(&mut self.text_editor.pointer_mode);
                match mode {
                    TextPointerMode::Moving { moved, .. } => {
                        if moved || session.text_drag_moved {
                            let mut baked_dx = 0i32;
                            let mut baked_dy = 0i32;
                            {
                                let doc = self.active_doc_mut();
                                if let Some(tp) = doc.active_text_preview.as_mut() {
                                    if tp.drag_dx != 0 || tp.drag_dy != 0 {
                                        baked_dx = tp.drag_dx;
                                        baked_dy = tp.drag_dy;
                                        tp.bitmap.left += tp.drag_dx;
                                        tp.bitmap.top += tp.drag_dy;
                                        tp.drag_dx = 0;
                                        tp.drag_dy = 0;
                                    }
                                }
                            }
                            if let Some(geom) = self.text_editor.geometry.as_mut() {
                                if baked_dx != 0 || baked_dy != 0 {
                                    geom.origin_x = self.text_tool.origin_x as f32;
                                    geom.origin_y = self.text_tool.origin_y as f32;
                                }
                            }
                        }
                    }
                    TextPointerMode::CreatingBox {
                        start,
                        current,
                        is_box,
                    } => {
                        if !cancelled && is_box && self.text_tool.session_active {
                            let fs = self.text_tool.font_size.clamp(6.0, 1000.0);
                            let min_x = start.x.min(current.x);
                            let min_y = start.y.min(current.y);
                            let w = (current.x - start.x).abs();
                            let h = (current.y - start.y).abs();
                            self.text_tool.origin_x = min_x;
                            self.text_tool.origin_y = min_y;
                            self.text_tool.box_width = Some(w.max(fs * 2.0));
                            self.text_tool.box_height = Some(h.max(fs * 1.5));
                            self.text_tool.is_box_mode = true;
                            self.rebuild_active_text_preview();
                        }
                    }
                    TextPointerMode::Selecting
                    | TextPointerMode::Resizing { .. }
                    | TextPointerMode::Rotating { .. }
                    | TextPointerMode::Idle => {}
                }
                if let Some(initial) = self.text_editor.pointer_drag_initial_snapshot.take() {
                    if self.text_tool.session_active {
                        let current = self.capture_text_draft_snapshot();
                        if initial != current {
                            self.text_editor.push_undo_snapshot(initial);
                        }
                    }
                }
                self.active_doc_mut().mark_overlay_changed();
                true
            }
            CanvasTool::Eyedropper => {
                if !cancelled && self.actions.is_recording_active() {
                    let ex = pos.x.round() as i64;
                    let ey = pos.y.round() as i64;
                    self.actions.record_command(
                        "misarin.canvas_eyedropper",
                        json!({ "x": ex, "y": ey }),
                        None,
                        "吸管采色",
                        format!("取样坐标 ({ex}, {ey})"),
                        vec![format!("坐标: ({ex}, {ey})")],
                        false,
                    );
                }
                false
            }
            CanvasTool::Hand | CanvasTool::Rotate => false,
            _ => {
                self.finish_stroke_undo_or_3d_proxy(
                    &session.layer_id,
                    session.tile_undo_active,
                    history_limit,
                );
                self.schedule_thumbnail_refresh();
                true
            }
        }
    }

    fn render_session_hollow(
        &mut self,
        session: &ActiveStrokeSession,
        params: BrushDrawParams,
        restore: bool,
    ) -> bool {
        session.defer_hollow
            || self.render_hollow_stroke_points_sym(
                &session.layer_id,
                &session.hollow_stamp_points,
                session.stroke_color_argb,
                params,
                session.custom_mask.as_ref(),
                restore,
                session.brush_assets(),
            )
    }

    fn finish_hollow_batch(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
        start: Option<usize>,
    ) {
        let Some(start) = start else { return };
        session.defer_hollow = false;
        if session.hollow_stamp_points.len() > start {
            self.render_session_hollow(session, params, start != 0);
        }
    }

    fn commit_start_stamp_for_session(
        &mut self,
        session: &mut ActiveStrokeSession,
        radius: f32,
        params: BrushDrawParams,
    ) {
        let r = if session.pressure_source.enabled() {
            radius.max(0.02)
        } else {
            radius.max(0.25)
        };
        if params.is_hollow_active(session.is_erase) {
            session.hollow_stamp_points.push(StampPoint {
                x: session.anchor_point.x as f32,
                y: session.anchor_point.y as f32,
                radius: r,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            });
            self.render_session_hollow(session, params, false);
        } else if !params.snap_to_pixel {
            let canvas_rot = self.active_doc().view_rotation_deg;
            let (dab, dab_col) = make_brush_dab_for_session(
                session,
                session.anchor_point.x as f32,
                session.anchor_point.y as f32,
                r * 2.0,
                session.last_mapped_pressure,
                session.last_drawing_speed,
                session.last_tilt_x,
                session.last_tilt_y,
                session.last_barrel_rotation_deg,
                session.last_drawing_angle,
                canvas_rot,
                params,
                session.stroke_color_argb,
            );
            let single_col = dab_col.map(|c| [c]);
            let mut smudge_state = std::mem::take(&mut session.smudge_state);
            self.draw_brush_dabs_sym(
                &session.layer_id,
                &[dab],
                single_col.as_ref().map(|a| a.as_slice()),
                session.stroke_color_argb,
                params,
                session.is_erase,
                session.custom_mask.as_ref(),
                session.brush_assets(),
                Some(&mut smudge_state),
            );
            session.smudge_state = smudge_state;
        } else {
            self.draw_brush_stamp_sym(
                &session.layer_id,
                session.anchor_point.x as f32,
                session.anchor_point.y as f32,
                r,
                session.stroke_color_argb,
                params,
                session.is_erase,
                session.custom_mask.as_ref(),
                session.seed,
                session.brush_assets(),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_segment_with_residual(
        &mut self,
        session: &mut ActiveStrokeSession,
        p0: Point2,
        p1: Point2,
        r0: f32,
        r1: f32,
        params: BrushDrawParams,
    ) -> bool {
        let dist = p0.distance(p1);
        if !dist.is_finite() || dist <= 1.0e-4 {
            return false;
        }
        let subdivs = if (r0 - r1).abs() > 1.0 && dist > 2.0 {
            4usize
        } else {
            1usize
        };
        let min_r = if session.pressure_source.enabled() {
            0.02
        } else {
            0.25
        };
        if !params.is_hollow_active(session.is_erase) && !params.snap_to_pixel {
            let canvas_rot = self.active_doc().view_rotation_deg;
            session.scratch_dabs.clear();
            session.scratch_colors.clear();
            let mut residual = session.stroke_residual as f32;
            let mut cur_pt = p0;
            let mut cur_r = r0.max(min_r);
            for step_idx in 1..=subdivs {
                let t = step_idx as f64 / subdivs as f64;
                let next_pt = p0.lerp(p1, t);
                let next_r = (r0 + (r1 - r0) * t as f32).max(min_r);
                sample_brush_dabs_along_chord(
                    session,
                    cur_pt.x as f32,
                    cur_pt.y as f32,
                    next_pt.x as f32,
                    next_pt.y as f32,
                    cur_r,
                    next_r,
                    session.last_mapped_pressure,
                    session.last_mapped_pressure,
                    session.last_drawing_speed,
                    session.last_drawing_speed,
                    session.last_tilt_x,
                    session.last_tilt_x,
                    session.last_tilt_y,
                    session.last_tilt_y,
                    session.last_barrel_rotation_deg,
                    session.last_barrel_rotation_deg,
                    canvas_rot,
                    params,
                    session.stroke_color_argb,
                    &mut residual,
                );
                cur_pt = next_pt;
                cur_r = next_r;
            }
            session.stroke_residual = residual as f64;
            return self.draw_sampled_dabs(session, params);
        }
        session.scratch_stamp_points.clear();
        let cm_dims = session.custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
        let mut residual = session.stroke_residual as f32;
        let mut cur_pt = p0;
        let mut cur_r = r0;
        for step_idx in 1..=subdivs {
            let t = step_idx as f64 / subdivs as f64;
            let next_pt = p0.lerp(p1, t);
            let next_r = (r0 + (r1 - r0) * t as f32).max(min_r);
            session.seed = session.seed.wrapping_add(1);
            cpu_brush_sample_segment_points_with_residual(
                &mut session.scratch_stamp_points,
                cur_pt.x as f32,
                cur_pt.y as f32,
                next_pt.x as f32,
                next_pt.y as f32,
                cur_r,
                next_r,
                params.shape,
                false,
                params.random_rotation,
                params.smooth_rotation,
                session.seed,
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                cm_dims,
                &mut residual,
            );
            cur_pt = next_pt;
            cur_r = next_r;
        }
        session.stroke_residual = residual as f64;
        if session.scratch_stamp_points.is_empty() {
            return false;
        }
        self.commit_or_append_stroke_stamps(session, params)
    }

    fn commit_or_append_stroke_stamps(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
    ) -> bool {
        if params.is_hollow_active(session.is_erase) {
            session
                .hollow_stamp_points
                .extend_from_slice(&session.scratch_stamp_points);
            self.render_session_hollow(session, params, true)
        } else {
            self.draw_brush_points_sym(
                &session.layer_id,
                &session.scratch_stamp_points,
                session.stroke_color_argb,
                params,
                session.is_erase,
                session.custom_mask.as_ref(),
                session.brush_assets(),
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_cubic_bezier_with_residual(
        &mut self,
        session: &mut ActiveStrokeSession,
        p0: CubicSmoothSample,
        p1: CubicSmoothSample,
        tangent1: Point2,
        tangent2: Point2,
        r_slope0: f32,
        r_slope1: f32,
        params: BrushDrawParams,
    ) -> bool {
        let (c1, c2) = bezier_controls_from_tangents(p0.pos, p1.pos, tangent1, tangent2);
        self.draw_cubic_controls(session, p0, p1, c1, c2, Some((r_slope0, r_slope1)), params)
    }

    fn draw_cubic_controls(
        &mut self,
        session: &mut ActiveStrokeSession,
        p0: CubicSmoothSample,
        p1: CubicSmoothSample,
        c1: Point2,
        c2: Point2,
        radius_slopes: Option<(f32, f32)>,
        params: BrushDrawParams,
    ) -> bool {
        let length = cubic_bezier_length_approx(p0.pos, c1, c2, p1.pos);
        if !length.is_finite() || length <= 1.0e-4 {
            return false;
        }
        let max_r = p0.radius.abs().max(p1.radius.abs()).max(0.5);
        let approx_step = directional_spacing(
            max_r * 2.0,
            max_r * 2.0 * params.ratio,
            params.use_auto_spacing,
            params.auto_spacing_coeff,
            params.spacing,
            params.isotropic_spacing,
            1.0,
            1.0,
            0.0,
            0.0,
            1.0,
        );
        // Always tessellate the cubic Bezier into smooth sub-chords (min 4) and walk
        // exact arc-length spacing with `session.stroke_residual` (never degenerates to `steps = 1`).
        let chord_target = (approx_step * 0.5).clamp(0.5, 2.0) as f64;
        let subdivs = ((length / chord_target).ceil() as usize).clamp(4, 64);

        let seg_len_f32 = length as f32;
        let linear_slope = (p1.radius - p0.radius) / seg_len_f32;
        let (r_slope0, r_slope1) = radius_slopes.unwrap_or((linear_slope, linear_slope));
        let (m0, m1) =
            clamp_monotone_hermite_slopes(p0.radius, p1.radius, seg_len_f32, r_slope0, r_slope1);
        let min_r = if session.pressure_source.enabled() {
            0.02
        } else {
            0.25
        };

        if !params.is_hollow_active(session.is_erase) && !params.snap_to_pixel {
            let canvas_rot = self.active_doc().view_rotation_deg;
            session.scratch_dabs.clear();
            session.scratch_colors.clear();
            let mut residual = session.stroke_residual as f32;
            let mut cur_pt = p0.pos;
            let mut cur_r = p0.radius.max(min_r);
            let mut prev_t = 0.0f64;
            for i in 1..=subdivs {
                let t = i as f64 / subdivs as f64;
                let next_pt = cubic_bezier_point(p0.pos, c1, c2, p1.pos, t);
                let next_r =
                    eval_cubic_hermite_radius(p0.radius, p1.radius, m0, m1, seg_len_f32, t as f32)
                        .max(min_r);
                let pr0 = p0.pressure + (p1.pressure - p0.pressure) * prev_t;
                let pr1 = p0.pressure + (p1.pressure - p0.pressure) * t;
                let sp0 = p0.speed + (p1.speed - p0.speed) * prev_t;
                let sp1 = p0.speed + (p1.speed - p0.speed) * t;
                let tx0 = p0.tilt_x + (p1.tilt_x - p0.tilt_x) * prev_t;
                let tx1 = p0.tilt_x + (p1.tilt_x - p0.tilt_x) * t;
                let ty0 = p0.tilt_y + (p1.tilt_y - p0.tilt_y) * prev_t;
                let ty1 = p0.tilt_y + (p1.tilt_y - p0.tilt_y) * t;
                let br0 = p0.barrel_rotation_deg
                    + (p1.barrel_rotation_deg - p0.barrel_rotation_deg) * prev_t;
                let br1 =
                    p0.barrel_rotation_deg + (p1.barrel_rotation_deg - p0.barrel_rotation_deg) * t;
                sample_brush_dabs_along_chord(
                    session,
                    cur_pt.x as f32,
                    cur_pt.y as f32,
                    next_pt.x as f32,
                    next_pt.y as f32,
                    cur_r,
                    next_r,
                    pr0,
                    pr1,
                    sp0,
                    sp1,
                    tx0,
                    tx1,
                    ty0,
                    ty1,
                    br0,
                    br1,
                    canvas_rot,
                    params,
                    session.stroke_color_argb,
                    &mut residual,
                );
                cur_pt = next_pt;
                cur_r = next_r;
                prev_t = t;
            }
            session.stroke_residual = residual as f64;
            return self.draw_sampled_dabs(session, params);
        }

        session.scratch_stamp_points.clear();
        let cm_dims = session.custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
        let mut residual = session.stroke_residual as f32;
        let mut cur_pt = p0.pos;
        let mut cur_r = p0.radius.max(min_r);
        for i in 1..=subdivs {
            let t = i as f64 / subdivs as f64;
            let next_pt = cubic_bezier_point(p0.pos, c1, c2, p1.pos, t);
            let next_r =
                eval_cubic_hermite_radius(p0.radius, p1.radius, m0, m1, seg_len_f32, t as f32)
                    .max(min_r);
            session.seed = session.seed.wrapping_add(1);
            cpu_brush_sample_segment_points_with_residual(
                &mut session.scratch_stamp_points,
                cur_pt.x as f32,
                cur_pt.y as f32,
                next_pt.x as f32,
                next_pt.y as f32,
                cur_r,
                next_r,
                params.shape,
                false,
                params.random_rotation,
                params.smooth_rotation,
                session.seed,
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                cm_dims,
                &mut residual,
            );
            cur_pt = next_pt;
            cur_r = next_r;
        }
        session.stroke_residual = residual as f64;
        if session.scratch_stamp_points.is_empty() {
            return false;
        }
        self.commit_or_append_stroke_stamps(session, params)
    }

    /// Conservative check whether any point in `samples` (expanded by brush radius, feather,
    /// scatter, and caller margin such as Bezier control bulge or streamline prediction) can
    /// intersect the active document canvas `[0, w) × [0, h)`.
    fn stroke_samples_may_touch_canvas(
        &self,
        session: &ActiveStrokeSession,
        params: BrushDrawParams,
        samples: &[CubicSmoothSample],
        extra_margin: f64,
    ) -> bool {
        let doc = self.active_doc();
        if doc.width == 0 || doc.height == 0 {
            return false;
        }
        // Symmetry can mirror an off-canvas stroke back inside the canvas.
        if self.symmetry.enabled && self.symmetry.mode != SymmetryMode::Off {
            return true;
        }
        let w = doc.width as f64;
        let h = doc.height as f64;
        let scatter_mult = if session.brush_dynamics.scatter.enabled {
            (params.scatter.max(1.0) as f64) * 2.0
        } else {
            (params.scatter.max(0.0) as f64) * 2.0
        };
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut max_r = session.last_radius.max(0.5) as f64;
        let mut any_finite = false;
        for s in samples {
            if !s.pos.is_finite() {
                continue;
            }
            any_finite = true;
            min_x = min_x.min(s.pos.x);
            min_y = min_y.min(s.pos.y);
            max_x = max_x.max(s.pos.x);
            max_y = max_y.max(s.pos.y);
            if s.radius.is_finite() {
                max_r = max_r.max(s.radius as f64);
            }
        }
        if !any_finite {
            return false;
        }
        let pad = max_r * (2.0 + scatter_mult) + 6.0 + extra_margin.max(0.0);
        max_x + pad >= 0.0 && max_y + pad >= 0.0 && min_x - pad < w && min_y - pad < h
    }

    pub(super) fn stroke_point_may_touch_canvas(
        &self,
        session: &ActiveStrokeSession,
        params: BrushDrawParams,
        pos: Point2,
        radius: f32,
        extra_margin: f64,
    ) -> bool {
        let sample = CubicSmoothSample {
            pos,
            radius,
            timestamp_ms: 0.0,
            pressure: 0.0,
            speed: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            barrel_rotation_deg: 0.0,
        };
        self.stroke_samples_may_touch_canvas(session, params, &[sample], extra_margin)
    }

    fn feed_stroke_sample(
        &mut self,
        session: &mut ActiveStrokeSession,
        current: CubicSmoothSample,
        params: BrushDrawParams,
    ) -> bool {
        // A pressure increase at rest changes the endpoint of the buffered
        // span. Do not insert a second knot at the same position.
        if session.pressure_source.enabled()
            && let Some(last) = self.stroke_smoother.smooth_previous.as_mut()
            && current.pos.distance(last.pos) <= 0.05
        {
            if current.pressure > last.pressure {
                last.pressure = current.pressure;
                last.radius = current.radius;
                let updated = *last;
                if let Some(line) = session.streamline.as_mut() {
                    line.update_contact(updated);
                }
                if !self.active_doc().in_brush_preview() {
                    let may_touch = if let Some(line) = session.streamline.as_ref() {
                        line.may_touch_canvas(self, session, params)
                    } else if let Some(older) = self.stroke_smoother.smooth_older {
                        self.stroke_samples_may_touch_canvas(
                            session,
                            params,
                            &[older, updated],
                            older.pos.distance(updated.pos) / 3.0,
                        )
                    } else {
                        self.stroke_samples_may_touch_canvas(session, params, &[updated], 0.0)
                    };
                    if may_touch {
                        crate::native_bridge::bump_pixel_revision();
                    }
                }
                return true;
            }
            return false;
        }
        if session.streamline.is_some() {
            self.feed_streamline(session, current, params);
            return true;
        }
        let Some(prev) = self.stroke_smoother.smooth_previous else {
            self.stroke_smoother.smooth_previous = Some(current);
            return false;
        };
        if current.pos.distance(prev.pos) < 0.05 {
            return false;
        }
        if !self.stroke_smoother.smooth_have_tangent {
            self.stroke_smoother.smooth_prev_tangent = cubic_tangent_between(prev, current);
            let h0 = prev.pos.distance(current.pos) as f32;
            self.stroke_smoother.smooth_prev_r_slope = if h0 > 1.0e-4 {
                (current.radius - prev.radius) / h0
            } else {
                0.0
            };
            self.stroke_smoother.smooth_have_tangent = true;
            self.stroke_smoother.smooth_older = Some(prev);
            self.stroke_smoother.smooth_previous = Some(current);
            session.has_curve_control = true;
            if !self.active_doc().in_brush_preview()
                && self.stroke_samples_may_touch_canvas(
                    session,
                    params,
                    &[prev, current],
                    (h0 as f64) / 3.0,
                )
            {
                crate::native_bridge::bump_pixel_revision();
            }
            return true;
        }
        let Some(older) = self.stroke_smoother.smooth_older else {
            self.stroke_smoother.smooth_previous = Some(current);
            return false;
        };
        let prev_tangent = self.stroke_smoother.smooth_prev_tangent;
        let new_tangent = cubic_tangent_between(older, current);
        let h0 = older.pos.distance(prev.pos) as f32;
        let h1 = prev.pos.distance(current.pos) as f32;
        let prev_r_slope = self.stroke_smoother.smooth_prev_r_slope;
        let new_r_slope = pchip_radius_slope(older.radius, prev.radius, current.radius, h0, h1);
        let ok = if cubic_tangent_is_zero(new_tangent) || cubic_tangent_is_zero(prev_tangent) {
            self.draw_segment_with_residual(
                session,
                older.pos,
                prev.pos,
                older.radius,
                prev.radius,
                params,
            )
        } else {
            self.draw_cubic_bezier_with_residual(
                session,
                older,
                prev,
                prev_tangent,
                new_tangent,
                prev_r_slope,
                new_r_slope,
                params,
            )
        };
        session.last_point = prev.pos;
        session.last_radius = prev.radius;
        self.stroke_smoother.smooth_prev_tangent = new_tangent;
        self.stroke_smoother.smooth_prev_r_slope = new_r_slope;
        self.stroke_smoother.smooth_older = Some(prev);
        self.stroke_smoother.smooth_previous = Some(current);
        // The committed span can be shorter than the remaining dab spacing.
        // The pending cubic still has a new endpoint for this frame.
        if !ok
            && !self.active_doc().in_brush_preview()
            && self.stroke_samples_may_touch_canvas(
                session,
                params,
                &[older, prev, current],
                (h0.max(h1) as f64) / 3.0,
            )
        {
            crate::native_bridge::bump_pixel_revision();
        }
        true
    }

    fn finish_cubic_smoothing(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
    ) -> bool {
        if !self.stroke_smoother.smooth_have_tangent {
            return false;
        }
        let (Some(older), Some(prev)) = (
            self.stroke_smoother.smooth_older,
            self.stroke_smoother.smooth_previous,
        ) else {
            return false;
        };
        let prev_tangent = self.stroke_smoother.smooth_prev_tangent;
        let new_tangent = cubic_tangent_between(older, prev);
        let h0 = older.pos.distance(prev.pos) as f32;
        let prev_r_slope = self.stroke_smoother.smooth_prev_r_slope;
        let end_r_slope = if h0 > 1.0e-4 {
            (prev.radius - older.radius) / h0
        } else {
            0.0
        };
        let ok = if cubic_tangent_is_zero(new_tangent) || cubic_tangent_is_zero(prev_tangent) {
            self.draw_segment_with_residual(
                session,
                older.pos,
                prev.pos,
                older.radius,
                prev.radius,
                params,
            )
        } else {
            self.draw_cubic_bezier_with_residual(
                session,
                older,
                prev,
                prev_tangent,
                new_tangent,
                prev_r_slope,
                end_r_slope,
                params,
            )
        };
        session.last_point = prev.pos;
        session.last_radius = prev.radius;
        self.stroke_smoother.smooth_have_tangent = false;
        ok
    }

    fn flush_stroke_end_stamp(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
        force: bool,
    ) {
        let min_r = if session.pressure_source.enabled() {
            0.02
        } else {
            0.5
        };
        let r = session.last_radius.abs().max(min_r);
        let step = directional_spacing(
            r * 2.0,
            r * 2.0 * params.ratio,
            params.use_auto_spacing,
            params.auto_spacing_coeff,
            params.spacing,
            params.isotropic_spacing,
            1.0,
            1.0,
            0.0,
            0.0,
            1.0,
        ) as f64;
        let close_thresh = (step * 0.25).min(0.5);
        if force || session.stroke_residual >= close_thresh {
            session.seed = session.seed.wrapping_add(1);
            if params.is_hollow_active(session.is_erase) {
                session.hollow_stamp_points.push(StampPoint {
                    x: session.last_point.x as f32,
                    y: session.last_point.y as f32,
                    radius: r,
                    alpha: 1.0,
                    rot_sin: 0.0,
                    rot_cos: 1.0,
                });
                self.render_session_hollow(session, params, true);
            } else if !params.snap_to_pixel {
                let canvas_rot = self.active_doc().view_rotation_deg;
                let (dab, dab_col) = make_brush_dab_for_session(
                    session,
                    session.last_point.x as f32,
                    session.last_point.y as f32,
                    r * 2.0,
                    session.last_mapped_pressure,
                    session.last_drawing_speed,
                    session.last_tilt_x,
                    session.last_tilt_y,
                    session.last_barrel_rotation_deg,
                    session.last_drawing_angle,
                    canvas_rot,
                    params,
                    session.stroke_color_argb,
                );
                let single_col = dab_col.map(|c| [c]);
                let mut smudge_state = std::mem::take(&mut session.smudge_state);
                self.draw_brush_dabs_sym(
                    &session.layer_id,
                    &[dab],
                    single_col.as_ref().map(|a| a.as_slice()),
                    session.stroke_color_argb,
                    params,
                    session.is_erase,
                    session.custom_mask.as_ref(),
                    session.brush_assets(),
                    Some(&mut smudge_state),
                );
                session.smudge_state = smudge_state;
            } else {
                self.draw_brush_stamp_sym(
                    &session.layer_id,
                    session.last_point.x as f32,
                    session.last_point.y as f32,
                    r,
                    session.stroke_color_argb,
                    params,
                    session.is_erase,
                    session.custom_mask.as_ref(),
                    session.seed,
                    session.brush_assets(),
                );
            }
            session.stroke_residual = 0.0;
        }
    }

    /// Record the main canvas logical viewport size (including rulers) and ruler thickness.
    pub fn set_canvas_viewport(&mut self, view_w: f64, view_h: f64, ruler_px: f64) {
        if !view_w.is_finite() || !view_h.is_finite() || view_w <= 0.0 || view_h <= 0.0 {
            return;
        }
        self.canvas_view_w = view_w;
        self.canvas_view_h = view_h;
        if ruler_px.is_finite() && ruler_px >= 0.0 {
            self.canvas_ruler_px = ruler_px;
        }
        self.canvas_viewport_explicit = true;
    }

    /// Map a canvas-space point `(x, y)` to main canvas viewport logical coordinates,
    /// matching all five native/web hosts (rulers, mirror preview, zoom, pan, rotation).
    pub fn canvas_to_view(&self, pos: Point2) -> (f64, f64) {
        let doc = self.active_doc();
        let r = self.canvas_ruler_px;
        let paint_w = (self.canvas_view_w - r).max(1.0);
        let paint_h = (self.canvas_view_h - r).max(1.0);
        let lx = if doc.mirror_preview {
            doc.width as f64 - pos.x
        } else {
            pos.x
        };
        let ox = (lx - doc.width as f64 * 0.5) * doc.view_zoom;
        let oy = (pos.y - doc.height as f64 * 0.5) * doc.view_zoom;
        let rad = doc.view_rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let vx = r + paint_w * 0.5 + doc.view_pan_x + (ox * cos_r - oy * sin_r);
        let vy = r + paint_h * 0.5 + doc.view_pan_y + (ox * sin_r + oy * cos_r);
        (vx, vy)
    }

    /// Trigger the cursor-adjacent frozen text-layer guard HUD for the currently selected text layer.
    pub fn trigger_text_layer_guard(&mut self, canvas_pos: Option<Point2>) {
        let locale = self.effective_locale_tag();
        self.status_notice = crate::i18n::notice_text_layer_rasterize_required(locale).to_string();
        let Some(layer_id) = self
            .active_doc()
            .selected_layer()
            .filter(|l| l.text.is_some())
            .map(|l| l.id.clone())
        else {
            return;
        };
        self.trigger_text_layer_guard_for_layer(layer_id, canvas_pos);
    }

    /// Trigger the cursor-adjacent frozen text-layer guard HUD targeting a specific text layer id.
    pub fn trigger_text_layer_guard_for_layer(
        &mut self,
        layer_id: String,
        canvas_pos: Option<Point2>,
    ) {
        let locale = self.effective_locale_tag();
        self.status_notice = crate::i18n::notice_text_layer_rasterize_required(locale).to_string();
        let width = match locale {
            "en" => 264.0,
            "ko" => 256.0,
            "ja" => 240.0,
            _ => 216.0,
        };
        let height = 32.0;
        let gap = 16.0;
        let pad = 10.0;
        let r = self.canvas_ruler_px;

        let (cx, cy) = if let Some(pos) = canvas_pos.or(self.last_hover_canvas_pos) {
            self.canvas_to_view(pos)
        } else {
            (self.canvas_view_w * 0.5, self.canvas_view_h * 0.45)
        };

        let mut flipped_left = false;
        let mut left = cx + gap;
        if left + width + pad > self.canvas_view_w {
            flipped_left = true;
            left = (cx - gap - width).max(r + pad);
        }
        let min_left = r + pad;
        let max_left = (self.canvas_view_w - width - pad).max(min_left);
        left = left.clamp(min_left, max_left).round();

        let min_top = r + pad;
        let max_top = (self.canvas_view_h - height - pad).max(min_top);
        let top = (cy - height * 0.5).clamp(min_top, max_top).round();

        self.text_layer_guard_gen = self.text_layer_guard_gen.wrapping_add(1);
        let generation = self.text_layer_guard_gen;
        self.text_layer_guard = Some(TextLayerGuardRuntime {
            x: left,
            y: top,
            width,
            height,
            flipped_left,
            layer_id,
            total_ms: 3800.0,
            remaining_ms: 3800.0,
            last_tick_ms: monotonic_now_ms(),
            hovered: false,
            generation,
        });
        self.bridge_mutated = true;
        crate::native_bridge::start_text_layer_guard_ticker(generation);
    }

    /// Advance the countdown timer for the active text-layer guard HUD.
    /// Returns `true` if still visible, or `false` if absent, superseded, or just expired.
    pub fn tick_text_layer_guard(&mut self, expected_gen: Option<u64>) -> bool {
        let Some(g) = self.text_layer_guard.as_mut() else {
            return false;
        };
        if let Some(expected) = expected_gen {
            if g.generation != expected {
                return false;
            }
        }
        let now = monotonic_now_ms();
        let dt = (now - g.last_tick_ms).clamp(0.0, 250.0);
        g.last_tick_ms = now;
        if !g.hovered {
            g.remaining_ms = (g.remaining_ms - dt).max(0.0);
        }
        if g.remaining_ms <= 0.0 {
            self.text_layer_guard = None;
            return false;
        }
        true
    }

    /// Immediately dismiss the cursor-adjacent text-layer guard HUD.
    pub fn dismiss_text_layer_guard(&mut self) {
        self.text_layer_guard = None;
    }

    /// Dismiss the guard HUD if the active document's selected layer no longer matches it.
    pub fn dismiss_text_layer_guard_if_layer_changed(&mut self) {
        let selected_id = self.active_doc().selected_layer_id.as_str();
        if self
            .text_layer_guard
            .as_ref()
            .is_some_and(|g| g.layer_id != selected_id)
        {
            self.text_layer_guard = None;
        }
    }

    /// Pause/resume the text-layer guard countdown when the pointer enters/leaves the HUD.
    pub fn set_text_layer_guard_hovered(&mut self, hovered: bool) {
        let Some(g) = self.text_layer_guard.as_mut() else {
            return;
        };
        let was_hovered = g.hovered;
        g.hovered = hovered;
        g.last_tick_ms = monotonic_now_ms();
        if was_hovered && !hovered {
            g.remaining_ms = g.remaining_ms.max(1600.0);
        }
    }

    /// Automatically fit the active document centered inside `(view_w, view_h)` on first open
    /// or canvas dimension change, without overriding any user-initiated zoom/pan/rotate.
    pub fn fit_active_view_to_viewport(&mut self, view_w: f64, view_h: f64) -> bool {
        if !view_w.is_finite() || !view_h.is_finite() || view_w <= 64.0 || view_h <= 64.0 {
            return false;
        }
        let next_w = view_w + self.canvas_ruler_px;
        let next_h = view_h + self.canvas_ruler_px;
        if !self.canvas_viewport_explicit
            || (self.canvas_view_w - next_w).abs() > 0.5
            || (self.canvas_view_h - next_h).abs() > 0.5
        {
            self.canvas_view_w = next_w;
            self.canvas_view_h = next_h;
        }
        let doc = self.active_doc_mut();
        if doc.view_user_adjusted || doc.view_auto_fitted {
            return false;
        }
        if (doc.view_zoom - 1.0).abs() > 1e-4
            || doc.view_pan_x.abs() > 1e-4
            || doc.view_pan_y.abs() > 1e-4
            || doc.view_rotation_deg.abs() > 1e-4
        {
            doc.view_user_adjusted = true;
            return false;
        }
        let avail_w = (view_w - 64.0).max(64.0);
        let avail_h = (view_h - 64.0).max(64.0);
        let fit_zoom = (avail_w / (doc.width.max(1) as f64))
            .min(avail_h / (doc.height.max(1) as f64))
            .clamp(0.15, 1.0);
        doc.view_zoom = fit_zoom;
        doc.view_pan_x = 0.0;
        doc.view_pan_y = 0.0;
        doc.view_rotation_deg = 0.0;
        doc.view_auto_fitted = true;
        self.bridge_mutated = true;
        true
    }

    /// Handle multi-touch & Apple Pencil gestures from `native_bridge` (default focal point = center `(0, 0)`).
    pub fn handle_gesture(
        &mut self,
        kind: u32,
        scale: f64,
        rotation_rad: f64,
        dx: f64,
        dy: f64,
    ) -> bool {
        self.handle_gesture_at(kind, scale, rotation_rad, dx, dy, 0.0, 0.0)
    }

    /// Handle multi-touch / trackpad / mouse-wheel / screen-space Hand & Rotate gestures
    /// anchored at viewport-center-relative focal point `(focal_dx, focal_dy)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_gesture_at(
        &mut self,
        kind: u32,
        scale: f64,
        rotation_rad: f64,
        dx: f64,
        dy: f64,
        focal_dx: f64,
        focal_dy: f64,
    ) -> bool {
        let changed = match kind {
            GESTURE_PINCH_PAN_ROTATE => {
                let doc = self.active_doc_mut();
                let old_zoom = doc.view_zoom.max(0.05);
                let new_zoom = if scale.is_finite() && scale > 0.0 {
                    (old_zoom * scale).clamp(0.05, 64.0)
                } else {
                    old_zoom
                };
                let ratio = new_zoom / old_zoom;
                doc.view_zoom = new_zoom;

                let fx = if focal_dx.is_finite() { focal_dx } else { 0.0 };
                let fy = if focal_dy.is_finite() { focal_dy } else { 0.0 };
                let mut rx = doc.view_pan_x - fx;
                let mut ry = doc.view_pan_y - fy;

                if rotation_rad.is_finite() && rotation_rad.abs() > 1e-6 {
                    let (sin_r, cos_r) = rotation_rad.sin_cos();
                    let rrx = rx * cos_r - ry * sin_r;
                    let rry = rx * sin_r + ry * cos_r;
                    rx = rrx;
                    ry = rry;

                    let mut deg =
                        (doc.view_rotation_deg + rotation_rad.to_degrees()).rem_euclid(360.0);
                    if deg > 180.0 {
                        deg -= 360.0;
                    }
                    doc.view_rotation_deg = deg;
                }

                let pan_dx = if dx.is_finite() { dx } else { 0.0 };
                let pan_dy = if dy.is_finite() { dy } else { 0.0 };
                doc.view_pan_x = (fx + pan_dx + rx * ratio).clamp(-1e6, 1e6);
                doc.view_pan_y = (fy + pan_dy + ry * ratio).clamp(-1e6, 1e6);
                doc.view_user_adjusted = true;
                true
            }
            GESTURE_TWO_FINGER_TAP_UNDO => self.perform_undo(),
            GESTURE_THREE_FINGER_TAP_REDO => self.perform_redo(),
            GESTURE_TWO_FINGER_FLICK_RESET => {
                let doc = self.active_doc_mut();
                doc.view_zoom = 1.0;
                doc.view_pan_x = 0.0;
                doc.view_pan_y = 0.0;
                doc.view_rotation_deg = 0.0;
                doc.view_user_adjusted = true;
                self.status_notice = "视图已复位".to_string();
                true
            }
            GESTURE_PENCIL_DOUBLE_TAP => self.handle_pencil_interaction(
                PENCIL_INTERACTION_DOUBLE_TAP,
                PENCIL_PHASE_ENDED,
                PENCIL_ACTION_DEFAULT,
                false,
                self.hover_x,
                self.hover_y,
                self.hover_z,
                -1.0,
                -1.0,
                self.hover_barrel_rotation_deg,
            ),
            GESTURE_PENCIL_SQUEEZE => self.handle_pencil_interaction(
                PENCIL_INTERACTION_SQUEEZE,
                PENCIL_PHASE_ENDED,
                PENCIL_ACTION_DEFAULT,
                false,
                self.hover_x,
                self.hover_y,
                self.hover_z,
                -1.0,
                -1.0,
                self.hover_barrel_rotation_deg,
            ),
            _ => false,
        };
        if changed {
            let is_pure_pan = kind == GESTURE_PINCH_PAN_ROTATE
                && (scale - 1.0).abs() < 1e-6
                && rotation_rad.abs() < 1e-6;
            if !is_pure_pan {
                self.bridge_mutated = true;
            }
        }
        changed
    }

    /// Map a protocol `PencilAction` to its numeric FFI code.
    pub fn pencil_action_to_code(action: &PencilAction) -> u32 {
        match action {
            PencilAction::Default => PENCIL_ACTION_DEFAULT,
            PencilAction::SwitchEraser => PENCIL_ACTION_SWITCH_ERASER,
            PencilAction::SwitchPrevious => PENCIL_ACTION_SWITCH_PREVIOUS,
            PencilAction::ToggleBrushWheel => PENCIL_ACTION_TOGGLE_BRUSH_WHEEL,
            PencilAction::ToggleColorPanel => PENCIL_ACTION_TOGGLE_COLOR_PANEL,
            PencilAction::Undo => PENCIL_ACTION_UNDO,
            PencilAction::Eyedropper => PENCIL_ACTION_EYEDROPPER,
            PencilAction::Ignore => PENCIL_ACTION_IGNORE,
        }
    }

    /// Map a numeric FFI code to a protocol `PencilAction`.
    pub fn pencil_action_from_code(code: u32) -> PencilAction {
        match code {
            PENCIL_ACTION_SWITCH_ERASER => PencilAction::SwitchEraser,
            PENCIL_ACTION_SWITCH_PREVIOUS => PencilAction::SwitchPrevious,
            PENCIL_ACTION_TOGGLE_BRUSH_WHEEL => PencilAction::ToggleBrushWheel,
            PENCIL_ACTION_TOGGLE_COLOR_PANEL => PencilAction::ToggleColorPanel,
            PENCIL_ACTION_UNDO => PencilAction::Undo,
            PENCIL_ACTION_EYEDROPPER => PencilAction::Eyedropper,
            PENCIL_ACTION_IGNORE => PencilAction::Ignore,
            _ => PencilAction::Default,
        }
    }

    /// Handle Apple Pencil 2nd-gen Double-Tap and Apple Pencil Pro Squeeze interactions,
    /// optionally updating hover pose first.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pencil_interaction(
        &mut self,
        interaction_kind: u32,
        phase: u32,
        preferred_action: u32,
        has_hover_pose: bool,
        x: f64,
        y: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        barrel_rotation_deg: f64,
    ) -> bool {
        let kind_str = match interaction_kind {
            PENCIL_INTERACTION_DOUBLE_TAP => "double_tap",
            PENCIL_INTERACTION_SQUEEZE => "squeeze",
            _ => return false,
        };
        let phase_str = match phase {
            PENCIL_PHASE_BEGAN => "began",
            PENCIL_PHASE_CHANGED => "changed",
            PENCIL_PHASE_ENDED => "ended",
            PENCIL_PHASE_CANCELLED => "cancelled",
            _ => return false,
        };

        if has_hover_pose {
            if x.is_finite() && y.is_finite() {
                self.hover_x = x;
                self.hover_y = y;
                self.hover_active = true;
                self.last_hover_canvas_pos = Some(Point2::new(x, y));
            }
            if hover_z.is_finite() {
                self.hover_z = hover_z.clamp(0.0, 1.0);
            }
            if altitude_deg.is_finite() && altitude_deg >= 0.0 {
                let eff_alt = altitude_deg.clamp(0.0, 90.0);
                let eff_az = if azimuth_deg.is_finite() {
                    let wrapped = azimuth_deg.rem_euclid(360.0);
                    if wrapped >= 360.0 { 0.0 } else { wrapped }
                } else {
                    0.0
                };
                let (tx, ty) = altitude_azimuth_to_tilt(eff_alt, eff_az);
                self.hover_altitude_deg = eff_alt;
                self.hover_azimuth_deg = eff_az;
                self.hover_tilt_x = tx;
                self.hover_tilt_y = ty;
            }
            if barrel_rotation_deg.is_finite() {
                self.hover_barrel_rotation_deg = normalize_barrel_rotation_deg(barrel_rotation_deg);
            }
        }

        let explicit_action = Self::pencil_action_from_code(preferred_action);
        let resolved_action = match interaction_kind {
            PENCIL_INTERACTION_DOUBLE_TAP => {
                if explicit_action == PencilAction::Default {
                    match &self.apple_pencil_double_tap_action {
                        PencilAction::Default => PencilAction::SwitchEraser,
                        other => other.clone(),
                    }
                } else {
                    explicit_action
                }
            }
            PENCIL_INTERACTION_SQUEEZE => {
                if explicit_action == PencilAction::Default {
                    match &self.apple_pencil_squeeze_action {
                        PencilAction::Default => PencilAction::ToggleBrushWheel,
                        other => other.clone(),
                    }
                } else {
                    explicit_action
                }
            }
            _ => return false,
        };

        let should_execute = match interaction_kind {
            PENCIL_INTERACTION_DOUBLE_TAP => phase == PENCIL_PHASE_ENDED,
            PENCIL_INTERACTION_SQUEEZE => match phase {
                PENCIL_PHASE_BEGAN | PENCIL_PHASE_CHANGED => {
                    self.stylus_squeeze_active = true;
                    false
                }
                PENCIL_PHASE_ENDED => {
                    self.stylus_squeeze_active = false;
                    true
                }
                PENCIL_PHASE_CANCELLED => {
                    self.stylus_squeeze_active = false;
                    false
                }
                _ => false,
            },
            _ => false,
        };

        if should_execute {
            match resolved_action {
                PencilAction::Default | PencilAction::Ignore => {}
                PencilAction::SwitchEraser => {
                    if self.active_tool == CanvasTool::Eraser {
                        self.previous_tool = CanvasTool::Eraser;
                        self.active_tool = self.previous_non_eraser_tool.clone();
                    } else {
                        self.previous_tool = self.active_tool.clone();
                        self.previous_non_eraser_tool = self.active_tool.clone();
                        self.active_tool = CanvasTool::Eraser;
                    }
                }
                PencilAction::SwitchPrevious => {
                    if self.previous_tool != self.active_tool {
                        let next = self.previous_tool.clone();
                        self.previous_tool = self.active_tool.clone();
                        if next != CanvasTool::Eraser {
                            self.previous_non_eraser_tool = next.clone();
                        }
                        self.active_tool = next;
                    } else if self.active_tool == CanvasTool::Eraser {
                        self.previous_tool = CanvasTool::Eraser;
                        self.active_tool = self.previous_non_eraser_tool.clone();
                    } else {
                        self.previous_tool = self.active_tool.clone();
                        self.previous_non_eraser_tool = self.active_tool.clone();
                        self.active_tool = CanvasTool::Eraser;
                    }
                }
                PencilAction::ToggleBrushWheel => {
                    self.panels.brush_wheel_open = !self.panels.brush_wheel_open;
                }
                PencilAction::ToggleColorPanel => {
                    self.panels.color_panel_open = !self.panels.color_panel_open;
                }
                PencilAction::Undo => {
                    let _ = self.perform_undo();
                }
                PencilAction::Eyedropper => {
                    let doc_w = self.active_doc().width as f64;
                    let doc_h = self.active_doc().height as f64;
                    let in_bounds = has_hover_pose
                        && self.hover_x.is_finite()
                        && self.hover_y.is_finite()
                        && self.hover_x >= 0.0
                        && self.hover_y >= 0.0
                        && self.hover_x < doc_w
                        && self.hover_y < doc_h;
                    if in_bounds {
                        let _ = self.sample_eyedropper_at(Point2::new(self.hover_x, self.hover_y));
                    } else if self.active_tool != CanvasTool::Eyedropper {
                        self.previous_tool = self.active_tool.clone();
                        if self.active_tool != CanvasTool::Eraser {
                            self.previous_non_eraser_tool = self.active_tool.clone();
                        }
                        self.active_tool = CanvasTool::Eyedropper;
                    } else {
                        let next = self.previous_tool.clone();
                        self.previous_tool = CanvasTool::Eyedropper;
                        self.active_tool = next;
                    }
                }
            }
        }

        let action_str = match resolved_action {
            PencilAction::Default => "default",
            PencilAction::SwitchEraser => "switch_eraser",
            PencilAction::SwitchPrevious => "switch_previous",
            PencilAction::ToggleBrushWheel => "toggle_brush_wheel",
            PencilAction::ToggleColorPanel => "toggle_color_panel",
            PencilAction::Undo => "undo",
            PencilAction::Eyedropper => "eyedropper",
            PencilAction::Ignore => "ignore",
        };
        self.stylus_last_interaction = format!("{kind_str}:{phase_str}:{action_str}");
        let diag = if has_hover_pose {
            format!(
                "PENCIL {kind_str} {phase_str} -> {action_str} ({:.1},{:.1}) z={:.2} roll={:.1}°",
                self.hover_x, self.hover_y, self.hover_z, self.hover_barrel_rotation_deg
            )
        } else {
            format!("PENCIL {kind_str} {phase_str} -> {action_str}")
        };
        self.push_stylus_diagnostic(&diag);
        self.bridge_mutated = true;
        self.active_doc_mut().mark_overlay_changed();
        true
    }

    /// Build lightweight JSON overlay drawing instructions for 120Hz `NativeView` rendering:
    /// active tool & cursor kind, marching-ants polygons, live selection/shape/perspective-pen/curve/text
    /// previews, 1/2/3-point perspective lines & VP handles, free-transform 10-handle quad,
    /// brush cursor diameter, pixel grid step, and view matrix.
    pub fn build_overlay_json(&self) -> String {
        let doc = self.active_doc();
        let ants = doc.selection_ant_polygons();

        let perspective_lines: Vec<serde_json::Value> =
            if doc.perspective.visible && doc.perspective.mode != CreativePerspectiveMode::Off {
                doc.perspective
                    .generate_guide_lines(doc.width as f64, doc.height as f64)
                    .into_iter()
                    .map(|seg| {
                        json!({
                            "x0": seg.start.x,
                            "y0": seg.start.y,
                            "x1": seg.end.x,
                            "y1": seg.end.y,
                            "is_horizon": seg.is_horizon,
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            };

        let mut perspective_handles = Vec::new();
        if doc.perspective.visible && doc.perspective.mode != CreativePerspectiveMode::Off {
            perspective_handles
                .push(json!({"id": "vp1", "x": doc.perspective.vp1.x, "y": doc.perspective.vp1.y}));
            if doc.perspective.mode != CreativePerspectiveMode::OnePoint {
                if let Some(vp2) = doc.perspective.vp2 {
                    perspective_handles.push(json!({"id": "vp2", "x": vp2.x, "y": vp2.y}));
                }
            }
            if doc.perspective.mode == CreativePerspectiveMode::ThreePoint {
                if let Some(vp3) = doc.perspective.vp3 {
                    perspective_handles.push(json!({"id": "vp3", "x": vp3.x, "y": vp3.y}));
                }
            }
        }

        let free_transform = doc.free_transform.as_ref().map(|ft| {
            let corners = ft.state.corners();
            let rot_dist = ft.state.rotation_handle_distance(doc.view_zoom);
            let handles: Vec<serde_json::Value> = [
                misa_rin_creative::FreeTransformHandle::TopLeft,
                misa_rin_creative::FreeTransformHandle::Top,
                misa_rin_creative::FreeTransformHandle::TopRight,
                misa_rin_creative::FreeTransformHandle::Right,
                misa_rin_creative::FreeTransformHandle::BottomRight,
                misa_rin_creative::FreeTransformHandle::Bottom,
                misa_rin_creative::FreeTransformHandle::BottomLeft,
                misa_rin_creative::FreeTransformHandle::Left,
                misa_rin_creative::FreeTransformHandle::Rotation,
            ]
            .into_iter()
            .map(|h| {
                let pt = ft.state.handle_position(h, Some(rot_dist));
                json!({"kind": format!("{h:?}"), "x": pt.x, "y": pt.y})
            })
            .collect();
            json!({
                "active": true,
                "corners": corners.iter().map(|c| [c.x, c.y]).collect::<Vec<_>>(),
                "handles": handles,
            })
        });

        let curve_points: Vec<serde_json::Value> = doc
            .curve_pen
            .points()
            .iter()
            .map(|pt| json!({"x": pt.position.x, "y": pt.position.y, "pressure": pt.pressure}))
            .collect();

        let curve_pen = {
            let cs = &doc.curve_pen_state;
            let active = cs.anchor.is_some() || cs.placing_segment;
            json!({
                "active": active,
                "placing": cs.placing_segment,
                "anchor": cs.anchor.map(|p| [p.x, p.y]),
                "end": cs.pending_end.map(|p| [p.x, p.y]),
                "control": cs.control_point.map(|p| [p.x, p.y]),
                "preview_points": cs.preview_points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
            })
        };

        let vector_pen = doc.vector_pen.to_overlay_json(
            self.active_tool == CanvasTool::VectorPen,
            self.vector_pen_rubber_band,
        );

        let selection_preview = doc.selection_preview.as_ref().map(|sp| {
            let shape_str = match sp.shape {
                SelectionShape::Rectangle => "rectangle",
                SelectionShape::Ellipse => "ellipse",
                SelectionShape::Polygon => "polygon",
            };
            let min_x = sp.start.x.min(sp.end.x);
            let min_y = sp.start.y.min(sp.end.y);
            let max_x = sp.start.x.max(sp.end.x);
            let max_y = sp.start.y.max(sp.end.y);
            json!({
                "shape": shape_str,
                "additive": sp.additive,
                "closed": sp.closed,
                "bounds": [min_x, min_y, max_x, max_y],
                "points": sp.points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
                "hover": sp.hover.map(|p| [p.x, p.y]),
            })
        });

        let shape_preview = doc.shape_preview.as_ref().map(|sp| {
            let variant_str = match sp.variant {
                ShapeVariant::Rectangle => "rectangle",
                ShapeVariant::Ellipse => "ellipse",
                ShapeVariant::Triangle => "triangle",
                ShapeVariant::Line => "line",
            };
            json!({
                "variant": variant_str,
                "filled": sp.filled,
                "stroke_width": sp.stroke_width,
                "color_argb": sp.color_argb,
                "start": [sp.start.x, sp.start.y],
                "end": [sp.end.x, sp.end.y],
                "points": sp.points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
            })
        });

        let perspective_pen_preview = doc.perspective_pen_preview.as_ref().map(|pp| {
            json!({
                "anchor": [pp.anchor.x, pp.anchor.y],
                "target": [pp.target.x, pp.target.y],
                "snapped": [pp.snapped.x, pp.snapped.y],
                "valid": pp.valid,
            })
        });

        let text_preview = if self.active_tool == CanvasTool::Text && self.text_tool.session_active
        {
            let (drag_dx, drag_dy) = self.active_text_drag_offset();
            let bounds = doc
                .active_text_preview_bounds(3.0)
                .unwrap_or_else(|| self.text_placeholder_bounds(3.0));
            let zoom = doc.view_zoom.max(0.05);
            let rot_offset = TextEditorState::rotate_handle_offset_canvas(zoom);
            let (_, caret_byte, sel_opt, preedit_opt) =
                self.text_editor.display_text(&self.text_tool.text);

            let (corners, caret, selection_quads, preedit_underlines, handles) =
                if let Some(ref geom) = self.text_editor.geometry {
                    let c = geom.box_corners_canvas();
                    let corners: [[f32; 2]; 4] = [
                        [c[0][0] + drag_dx, c[0][1] + drag_dy],
                        [c[1][0] + drag_dx, c[1][1] + drag_dy],
                        [c[2][0] + drag_dx, c[2][1] + drag_dy],
                        [c[3][0] + drag_dx, c[3][1] + drag_dy],
                    ];
                    let (c0, c1) = geom.caret_segment_canvas(caret_byte);
                    let caret = [
                        [c0[0] + drag_dx, c0[1] + drag_dy],
                        [c1[0] + drag_dx, c1[1] + drag_dy],
                    ];
                    let selection_quads: Vec<[[f32; 2]; 4]> = sel_opt
                        .map(|(s, e)| {
                            geom.selection_quads_canvas(s, e)
                                .into_iter()
                                .map(|q| {
                                    [
                                        [q[0][0] + drag_dx, q[0][1] + drag_dy],
                                        [q[1][0] + drag_dx, q[1][1] + drag_dy],
                                        [q[2][0] + drag_dx, q[2][1] + drag_dy],
                                        [q[3][0] + drag_dx, q[3][1] + drag_dy],
                                    ]
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let preedit_underlines: Vec<[[f32; 2]; 2]> = preedit_opt
                        .map(|(ps, pe)| {
                            geom.preedit_underlines_canvas(ps, pe)
                                .into_iter()
                                .map(|(p0, p1)| {
                                    [
                                        [p0[0] + drag_dx, p0[1] + drag_dy],
                                        [p1[0] + drag_dx, p1[1] + drag_dy],
                                    ]
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let handles: Vec<serde_json::Value> = geom
                        .handles_canvas(rot_offset)
                        .into_iter()
                        .map(|h| {
                            json!({
                                "kind": handle_kind_str(h.kind),
                                "pos": [h.pos[0] + drag_dx, h.pos[1] + drag_dy],
                            })
                        })
                        .collect();
                    (corners, caret, selection_quads, preedit_underlines, handles)
                } else {
                    let corners = [
                        [bounds.left as f32, bounds.top as f32],
                        [bounds.right as f32, bounds.top as f32],
                        [bounds.right as f32, bounds.bottom as f32],
                        [bounds.left as f32, bounds.bottom as f32],
                    ];
                    let caret = [
                        [
                            self.text_tool.origin_x as f32,
                            self.text_tool.origin_y as f32,
                        ],
                        [
                            self.text_tool.origin_x as f32,
                            (self.text_tool.origin_y + self.text_tool.font_size) as f32,
                        ],
                    ];
                    (corners, caret, Vec::new(), Vec::new(), Vec::new())
                };

            let creating_box = match self.text_editor.pointer_mode {
                TextPointerMode::CreatingBox {
                    start,
                    current,
                    is_box: true,
                } => Some([
                    start.x.min(current.x),
                    start.y.min(current.y),
                    start.x.max(current.x),
                    start.y.max(current.y),
                ]),
                _ => None,
            };

            Some(json!({
                "active": true,
                "session_seq": self.text_tool.session_seq,
                "editing_layer_id": self.text_tool.editing_layer_id,
                "origin": [self.text_tool.origin_x, self.text_tool.origin_y],
                "bounds": [bounds.left, bounds.top, bounds.right, bounds.bottom],
                "corners": corners,
                "caret": caret,
                "selection_quads": selection_quads,
                "preedit_underlines": preedit_underlines,
                "handles": handles,
                "hover_cursor": self.text_editor.hover_cursor,
                "is_box_mode": self.text_tool.is_box_mode,
                "rotation_deg": self.text_tool.rotation_deg,
                "has_preedit": self.text_editor.has_preedit(),
                "has_selection": self.text_editor.has_selection(&self.text_tool.text),
                "creating_box": creating_box,
                "caret_rev": self.text_editor.caret_rev,
                "text": self.text_tool.text,
                "font_size": self.text_tool.font_size,
                "vertical": self.text_tool.orientation == TextOrientation::Vertical,
            }))
        } else {
            None
        };

        let text_hover = if self.active_tool == CanvasTool::Text && !self.text_tool.session_active {
            self.hover_text_layer_id
                .as_deref()
                .and_then(|id| doc.layers.iter().find(|l| l.id == id))
                .filter(|l| l.visible && !l.locked && l.text.is_some())
                .and_then(|layer| {
                    let b = doc.text_layer_bounds(layer)?;
                    let corners = doc.text_layer_corners(layer).unwrap_or([
                        [b.left, b.top],
                        [b.right, b.top],
                        [b.right, b.bottom],
                        [b.left, b.bottom],
                    ]);
                    Some(json!({
                        "layer_id": layer.id,
                        "bounds": [b.left, b.top, b.right, b.bottom],
                        "corners": corners,
                    }))
                })
        } else {
            None
        };

        let active_tool_str = Self::active_tool_id(&self.active_tool);
        let (cursor_center, cursor_diameter, resizing) = self.static_brush_cursor();
        let cursor_kind_str = if resizing {
            "brush"
        } else {
            Self::cursor_kind_id(&self.active_tool, doc.free_transform.is_some())
        };

        let sym_mode_str = match self.symmetry.mode {
            SymmetryMode::Off => "off",
            SymmetryMode::Vertical => "vertical",
            SymmetryMode::Horizontal => "horizontal",
            SymmetryMode::Both => "both",
            SymmetryMode::Radial => "radial",
        };
        let sym_visible = self.symmetry.enabled
            && self.symmetry.visible
            && self.symmetry.mode != SymmetryMode::Off;
        let sym_lines: Vec<serde_json::Value> = if sym_visible {
            symmetry_guide_lines(&self.symmetry, doc.width as f64, doc.height as f64)
                .into_iter()
                .map(|(x0, y0, x1, y1)| {
                    json!({
                        "x0": x0,
                        "y0": y0,
                        "x1": x1,
                        "y1": y1,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };

        let scene3d_gizmo = if self.scene3d_gizmo_mode != misa_rin_creative::Scene3dGizmoMode::None
        {
            doc.selected_layer().and_then(|l| {
                let s3d = l.scene_3d.as_deref()?;
                let ov = compute_scene3d_gizmo_overlay(
                    s3d,
                    doc.width,
                    doc.height,
                    self.scene3d_gizmo_mode,
                    self.scene3d_gizmo_active_axis,
                )?;
                Some(json!({
                    "active": true,
                    "mode": gizmo_mode_to_str(ov.mode),
                    "active_axis": ov.active_axis.map(|c| c.to_string()),
                    "center": ov.center,
                    "axes": {
                        "x": ov.x_end,
                        "y": ov.y_end,
                        "z": ov.z_end,
                    }
                }))
            })
        } else {
            None
        };

        json!({
            "doc_id": doc.id,
            "revision": doc.revision,
            "pixel_revision": doc.pixel_revision,
            "canvas_width": doc.width,
            "canvas_height": doc.height,
            "active_tool": active_tool_str,
            "cursor_kind": cursor_kind_str,
            "dark_canvas_bg_rgb": dark_canvas_bg_rgb(self.appearance_tuning.dark_brightness),
            "dark_ruler_bg_rgb": dark_ruler_bg_rgb(self.appearance_tuning.dark_brightness),
            "view": {
                "zoom": doc.view_zoom,
                "pan_x": doc.view_pan_x,
                "pan_y": doc.view_pan_y,
                "rotation_deg": doc.view_rotation_deg,
                "pixel_grid_visible": doc.pixel_grid_visible,
                "pixel_grid_step": if doc.pixel_grid_visible && doc.view_zoom >= 4.0 { 1.0 } else { 0.0 },
                "black_white_preview": doc.black_white_preview,
                "mirror_preview": doc.mirror_preview,
                "tile_preview": doc.tile_preview,
            },
            "cursor": {
                "visible": self.hover_active,
                "x": cursor_center.x,
                "y": cursor_center.y,
                "resizing": resizing,
                "diameter": cursor_diameter,
                "kind": cursor_kind_str,
                "hover_z": self.hover_z,
                "tilt_x": self.hover_tilt_x,
                "tilt_y": self.hover_tilt_y,
                "altitude_deg": self.hover_altitude_deg,
                "azimuth_deg": self.hover_azimuth_deg,
                "barrel_rotation_deg": self.hover_barrel_rotation_deg,
                "hover_preview_enabled": self.apple_pencil_hover_preview_enabled,
            },
            "selection_polygons": ants,
            "selection_fill_alpha": Self::selection_fill_alpha(&self.active_tool),
            "selection_preview": selection_preview,
            "shape_preview": shape_preview,
            "perspective": {
                "visible": doc.perspective.visible,
                "horizon_y": doc.perspective.horizon_y,
                "lines": perspective_lines,
                "handles": perspective_handles,
            },
            "symmetry": {
                "visible": sym_visible,
                "mode": sym_mode_str,
                "axisX": self.symmetry.axis_x,
                "axisY": self.symmetry.axis_y,
                "radialCount": self.symmetry.radial_count,
                "lines": sym_lines,
            },
            "perspective_pen_preview": perspective_pen_preview,
            "free_transform": free_transform,
            "curve_points": curve_points,
            "curve_pen": curve_pen,
            "vector_pen": vector_pen,
            "text_preview": text_preview,
            "text_hover": text_hover,
            "scene3d_gizmo": scene3d_gizmo,
        })
        .to_string()
    }

    fn resolve_active_brush_tip(&mut self) -> Option<ResolvedBrushTip> {
        let sel = self.brush_library.selected_id();
        let shape_id_owned = {
            let preset = self.brush_library.presets().iter().find(|p| p.id == sel);
            let shape_id = preset
                .and_then(|p| p.shape_id.as_deref())
                .or_else(|| preset.map(|p| p.shape.as_id()))
                .unwrap_or("circle");
            if matches!(shape_id, "circle" | "triangle" | "square" | "star") {
                return None;
            }
            shape_id.to_string()
        };
        let raster = self
            .brush_library
            .shape_library_mut()
            .load_raster(&shape_id_owned, Some(128))
            .ok()?;
        let packed0 = raster.packed_mask();
        let mut extra_masks = Vec::new();
        if !raster.extra_frames.is_empty() {
            extra_masks.push((raster.width, raster.height, packed0.clone()));
            for (fw, fh, fa, fs) in &raster.extra_frames {
                let n = fa.len().min(fs.len());
                let mut packed = Vec::with_capacity(n * 2);
                for i in 0..n {
                    packed.push(fa[i]);
                    packed.push(fs[i]);
                }
                extra_masks.push((*fw, *fh, packed));
            }
        }
        let rgba_tip = raster
            .rgba
            .as_ref()
            .map(|px| (raster.width, raster.height, px.clone()));
        Some(ResolvedBrushTip {
            custom_mask: (raster.width, raster.height, packed0),
            rgba_tip,
            extra_masks,
            frame_selection_mode: raster.frame_selection_mode,
        })
    }

    fn resolve_active_custom_brush_mask(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        self.resolve_active_brush_tip().map(|tip| tip.custom_mask)
    }

    fn resolve_active_masked_brush_mask(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let sel = self.brush_library.selected_id();
        let shape_id_owned = {
            let preset = self.brush_library.presets().iter().find(|p| p.id == sel)?;
            if !preset.masked_brush_enabled {
                return None;
            }
            let shape_id = preset.masked_brush_shape_id.as_deref()?;
            if matches!(shape_id, "" | "circle" | "triangle" | "square" | "star") {
                return None;
            }
            shape_id.to_string()
        };
        let raster = self
            .brush_library
            .shape_library_mut()
            .load_raster(&shape_id_owned, Some(128))
            .ok()?;
        Some((raster.width, raster.height, raster.packed_mask()))
    }

    fn resolve_active_pattern_raster(&self) -> Option<(u32, u32, Vec<u8>)> {
        let sel = self.brush_library.selected_id();
        let preset = self.brush_library.presets().iter().find(|p| p.id == sel)?;
        if !preset.pattern_enabled {
            return None;
        }
        let pid = preset.pattern_id.as_deref().unwrap_or("paper_fine");
        let raster = self
            .pattern_library
            .get_raster(pid)
            .or_else(|| self.pattern_library.get_raster("paper_fine"))?;
        Some((raster.width, raster.height, raster.gray.clone()))
    }

    fn import_mrb_bytes_with_pack(
        &mut self,
        bytes: &[u8],
        pack_tag: Option<(&str, &str)>,
    ) -> Result<BrushPreset, String> {
        if let Some((pack_id, pack_name)) = pack_tag {
            let mut pkg = BrushPackageCodec::decode(bytes).map_err(|e| e.to_string())?;
            pkg.preset.pack_id = Some(pack_id.to_string());
            pkg.preset.pack_name = Some(pack_name.to_string());
            let tagged_bytes = BrushPackageCodec::encode_with_masked_shape(
                &pkg.preset,
                pkg.shape_bytes.as_deref(),
                pkg.shape_file_name.as_deref(),
                pkg.shape_type,
                pkg.masked_shape_bytes.as_deref(),
                pkg.masked_shape_file_name.as_deref(),
                pkg.masked_shape_type,
                pkg.localizations.as_ref(),
                pkg.localization_file_name.as_deref(),
                true,
            )
            .map_err(|e| e.to_string())?;
            return self
                .brush_library
                .import_mrb_bytes(&tagged_bytes)
                .map_err(|e| e.to_string());
        }
        self.brush_library
            .import_mrb_bytes(bytes)
            .map_err(|e| e.to_string())
    }

    pub fn import_kpp_bytes_into_library(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
    ) -> Result<(BrushPreset, Vec<String>), String> {
        self.import_kpp_bytes_into_library_with_pack(bytes, file_name, extra_resources, None)
    }

    fn import_kpp_bytes_into_library_with_pack(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
        pack_tag: Option<(&str, &str)>,
    ) -> Result<(BrushPreset, Vec<String>), String> {
        let mut used_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        let mut used_names: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let res = convert_kpp_bytes_to_mrb_with_resources(
            bytes,
            file_name,
            extra_resources,
            &mut used_ids,
            &mut used_names,
        )?;
        let mut preset = self.import_mrb_bytes_with_pack(&res.package_bytes, pack_tag)?;
        if let Some((pat_name, pat_bytes)) = res.embedded_pattern_png {
            if let Ok(pat_def) = self
                .pattern_library
                .import_pattern_bytes(&pat_name, &pat_bytes)
            {
                preset.pattern_id = Some(pat_def.id);
                if let Ok(updated) = self.brush_library.save_preset(preset.clone()) {
                    preset = updated;
                }
            }
        }
        Ok((preset, res.warnings))
    }

    pub fn import_myb_bytes_into_library(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
    ) -> Result<BrushPreset, String> {
        self.import_myb_bytes_into_library_with_pack(bytes, file_name, None)
    }

    fn import_myb_bytes_into_library_with_pack(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
        pack_tag: Option<(&str, &str)>,
    ) -> Result<BrushPreset, String> {
        let mut used_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        let mut used_names: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let res = convert_myb_bytes_to_mrb(bytes, file_name, &mut used_ids, &mut used_names)?;
        self.import_mrb_bytes_with_pack(&res.package_bytes, pack_tag)
    }

    pub fn import_kpp_bundle_bytes_into_library(
        &mut self,
        bytes: &[u8],
        bundle_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
    ) -> Result<(Vec<BrushPreset>, usize, Vec<String>), String> {
        self.import_kpp_bundle_bytes_into_library_with_pack(
            bytes,
            bundle_name,
            extra_resources,
            None,
        )
    }

    fn import_kpp_bundle_bytes_into_library_with_pack(
        &mut self,
        bytes: &[u8],
        bundle_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
        pack_tag: Option<(&str, &str)>,
    ) -> Result<(Vec<BrushPreset>, usize, Vec<String>), String> {
        let mut used_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        let mut used_names: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let res = import_kpp_bundle_bytes(
            bytes,
            bundle_name,
            extra_resources,
            &mut used_ids,
            &mut used_names,
        )?;
        let mut patterns_imported = 0usize;
        let mut pattern_name_map: HashMap<String, String> = HashMap::new();
        for (pat_name, pat_bytes) in &res.patterns {
            if let Ok(pat_def) = self
                .pattern_library
                .import_pattern_bytes(pat_name, pat_bytes)
            {
                patterns_imported += 1;
                pattern_name_map.insert(pat_name.to_ascii_lowercase(), pat_def.id.clone());
                if let Some(stem) = Path::new(pat_name).file_stem().and_then(|s| s.to_str()) {
                    pattern_name_map.insert(stem.to_ascii_lowercase(), pat_def.id);
                }
            }
        }
        let mut imported = Vec::with_capacity(res.presets.len());
        for item in res.presets {
            let Ok(mut preset) = self.import_mrb_bytes_with_pack(&item.package_bytes, pack_tag)
            else {
                continue;
            };
            if let Some((pat_name, pat_bytes)) = item.embedded_pattern_png {
                let lower = pat_name.to_ascii_lowercase();
                let stem = Path::new(&pat_name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let resolved_pid = pattern_name_map
                    .get(&lower)
                    .or_else(|| pattern_name_map.get(&stem))
                    .cloned()
                    .or_else(|| {
                        self.pattern_library
                            .import_pattern_bytes(&pat_name, &pat_bytes)
                            .ok()
                            .map(|d| {
                                patterns_imported += 1;
                                pattern_name_map.insert(lower, d.id.clone());
                                if !stem.is_empty() {
                                    pattern_name_map.insert(stem, d.id.clone());
                                }
                                d.id
                            })
                    });
                if let Some(pid) = resolved_pid {
                    preset.pattern_id = Some(pid);
                    if let Ok(updated) = self.brush_library.save_preset(preset.clone()) {
                        preset = updated;
                    }
                }
            }
            imported.push(preset);
        }
        Ok((imported, patterns_imported, res.warnings))
    }

    pub fn import_pending_plugin_brushes(
        &mut self,
        pending: Vec<PendingBrushPackageImport>,
    ) -> usize {
        if pending.is_empty() {
            return 0;
        }
        let mut total_imported = 0usize;
        let mut any_patterns = false;
        let mut last_imported_id: Option<String> = None;
        let mut last_pack_title = String::new();

        for pkg in pending {
            let pack_tag = Some((pkg.plugin_id.as_str(), pkg.title.as_str()));
            // Replace any previously mounted presets from this same pack id before importing.
            let stale_ids: Vec<String> = self
                .brush_library
                .presets()
                .iter()
                .filter(|p| {
                    p.pack_id.as_deref() == Some(pkg.plugin_id.as_str())
                        && !self.brush_library.is_built_in(&p.id)
                })
                .map(|p| p.id.clone())
                .collect();
            for stale_id in stale_ids {
                let _ = self.brush_library.remove_preset(&stale_id);
            }

            last_pack_title = pkg.title.clone();
            let mut resources = PresetExternalResources::new();
            for (name, data) in &pkg.external_brushes {
                resources.insert_brush(name, data.clone());
            }
            for (name, data) in &pkg.external_patterns {
                resources.insert_pattern(name, data.clone());
                if self
                    .pattern_library
                    .import_pattern_bytes(name, data)
                    .is_ok()
                {
                    any_patterns = true;
                }
            }
            #[cfg(not(target_family = "wasm"))]
            resources.merge_from(env_external_brush_resources());

            for (rel_path, data) in &pkg.brush_files {
                let lower = rel_path.to_ascii_lowercase();
                let fname = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
                if lower.ends_with(".mrb") {
                    if let Ok(preset) = self.import_mrb_bytes_with_pack(data, pack_tag) {
                        last_imported_id = Some(preset.id);
                        total_imported += 1;
                    }
                } else if lower.ends_with(".kpp") {
                    if let Ok((preset, _)) = self.import_kpp_bytes_into_library_with_pack(
                        data,
                        Some(fname),
                        Some(&resources),
                        pack_tag,
                    ) {
                        if preset.pattern_enabled {
                            any_patterns = true;
                        }
                        last_imported_id = Some(preset.id);
                        total_imported += 1;
                    }
                } else if lower.ends_with(".bundle") {
                    if let Ok((presets, pat_cnt, _)) = self
                        .import_kpp_bundle_bytes_into_library_with_pack(
                            data,
                            Some(fname),
                            Some(&resources),
                            pack_tag,
                        )
                    {
                        if pat_cnt > 0 {
                            any_patterns = true;
                        }
                        if let Some(last) = presets.last() {
                            last_imported_id = Some(last.id.clone());
                        }
                        total_imported += presets.len();
                    }
                } else if lower.ends_with(".myb") {
                    if let Ok(preset) =
                        self.import_myb_bytes_into_library_with_pack(data, Some(fname), pack_tag)
                    {
                        last_imported_id = Some(preset.id);
                        total_imported += 1;
                    }
                }
            }
        }

        if any_patterns {
            self.refresh_brush_pattern_previews();
        }
        if let Some(sel_id) = last_imported_id {
            self.brush_library.select_preset(&sel_id);
            let preset = self.active_brush_preset();
            self.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            self.sync_brush_editor_draft_from_id(&sel_id);
            self.save_brush_library_state_wasm_if_needed();
            self.status_notice = format!(
                "已从笔刷包「{}」导入 {} 个笔刷",
                last_pack_title, total_imported
            );
        }
        total_imported
    }

    /// Synchronize `brush_library` with installed & enabled brush pack plugins:
    /// - Removes presets belonging to disabled or uninstalled `pack_id`s (preserving built-in & user brushes).
    /// - Imports pending newly-installed brush packs and mounts any enabled brush pack whose presets
    ///   are not yet present in `brush_library` (skipping already-mounted enabled packs for fast startup).
    /// Returns the number of newly mounted presets.
    pub fn sync_brush_pack_plugins(&mut self) -> usize {
        self.sync_pack_brush_localizations();
        let pending = self.plugins.take_pending_brush_imports();
        let pending_ids: std::collections::HashSet<String> =
            pending.iter().map(|p| p.plugin_id.clone()).collect();

        let installed_packs = self.plugins.installed_brush_packs();
        let enabled_pack_ids: std::collections::HashSet<String> = installed_packs
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.plugin_id.clone())
            .collect();

        // 1. Remove presets belonging to disabled, uninstalled, or re-installed packs.
        let remove_ids: Vec<String> = self
            .brush_library
            .presets()
            .iter()
            .filter(|p| {
                !self.brush_library.is_built_in(&p.id)
                    && p.pack_id.as_deref().is_some_and(|pid| {
                        !enabled_pack_ids.contains(pid) || pending_ids.contains(pid)
                    })
            })
            .map(|p| p.id.clone())
            .collect();

        let mut removed_any = false;
        for id in remove_ids {
            if self.brush_library.remove_preset(&id).unwrap_or(false) {
                removed_any = true;
            }
        }

        // 2. Collect brush packs to mount: newly-installed enabled packs + any enabled pack
        //    not yet mounted in `brush_library` (skip already-mounted enabled packs for instant boot).
        let mut to_import: Vec<PendingBrushPackageImport> = Vec::new();
        for pkg in pending {
            if enabled_pack_ids.contains(&pkg.plugin_id) {
                to_import.push(pkg);
            }
        }

        let mounted_pack_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .filter_map(|p| p.pack_id.clone())
            .collect();

        for pack in &installed_packs {
            if !pack.enabled || pending_ids.contains(&pack.plugin_id) {
                continue;
            }
            if mounted_pack_ids.contains(&pack.plugin_id) {
                continue;
            }
            if let Some(import_payload) = self.plugins.load_brush_package_import(&pack.plugin_id) {
                to_import.push(import_payload);
            }
        }

        let imported = self.import_pending_plugin_brushes(to_import);
        if removed_any && imported == 0 {
            let sel_id = self.brush_library.selected_id().to_string();
            let preset = self.active_brush_preset();
            self.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            self.sync_brush_editor_draft_from_id(&sel_id);
            self.save_brush_library_state_wasm_if_needed();
        }
        imported
    }

    pub fn drain_and_import_pending_plugin_brushes(&mut self) -> usize {
        self.sync_brush_pack_plugins()
    }

    /// Import newly extracted palette pack payloads into `self.palette_cards`.
    pub fn import_pending_plugin_palettes(
        &mut self,
        pending: Vec<crate::plugin_manager::PendingPalettePackageImport>,
        activate_new: bool,
    ) -> usize {
        if pending.is_empty() {
            return 0;
        }
        let mut total_cards = 0usize;
        let mut total_colors = 0usize;
        let mut last_card_id: Option<String> = None;
        let mut last_pack_title = String::new();

        for pkg in pending {
            // Remove any existing cards belonging to this pack before mounting fresh ones.
            self.palette_cards
                .retain(|c| c.is_builtin || c.pack_id != pkg.plugin_id);

            let multi = pkg.palette_files.len() > 1;
            last_pack_title = pkg.title.clone();

            for (file_idx, (rel_path, data)) in pkg.palette_files.iter().enumerate() {
                let lower = rel_path.to_ascii_lowercase();
                let fname = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
                let stem = Path::new(fname)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("palette")
                    .trim();
                let ext = if lower.ends_with(".gpl") {
                    "gpl"
                } else if lower.ends_with(".ase") || lower.ends_with(".aseprite") {
                    "ase"
                } else {
                    "json"
                };
                let Ok(parsed) = misa_rin_formats::palette::import_palette(data, ext, Some(stem))
                else {
                    continue;
                };
                let entries = parsed.entries();
                if entries.is_empty() {
                    continue;
                }
                let card_id = if multi {
                    let clean_sub = sanitize_brush_pack_id(stem);
                    let sub = if clean_sub.is_empty() {
                        format!("p{}", file_idx + 1)
                    } else {
                        clean_sub
                    };
                    format!("pack:{}:{sub}", pkg.plugin_id)
                } else {
                    format!("pack:{}", pkg.plugin_id)
                };
                let card_name = if !multi && !pkg.title.trim().is_empty() {
                    pkg.title.trim().to_string()
                } else if !parsed.name.trim().is_empty() {
                    parsed.name.trim().to_string()
                } else {
                    pkg.title.trim().to_string()
                };
                let count_existing = self.palette_cards.len();
                let mut card = create_palette_card_with_entries_and_pack(
                    card_id.clone(),
                    card_name,
                    false,
                    pkg.plugin_id.clone(),
                    &entries,
                    32.0 + (count_existing as f64 * 24.0),
                    80.0 + (count_existing as f64 * 24.0),
                );
                crate::palette_groups::apply(&mut card, &parsed.groupings);
                total_colors += entries.len();
                total_cards += 1;
                last_card_id = Some(card_id);
                self.palette_cards.push(card);
            }
        }

        if let Some(new_active) = last_card_id {
            if activate_new || self.active_palette_id.trim().is_empty() {
                self.active_palette_id = new_active;
            }
            self.ensure_valid_active_palette();
            self.save_palette_library();
            if activate_new {
                self.bump_palette_open_revision();
                self.status_notice = format!(
                    "已从调色板包「{}」导入 {} 色",
                    last_pack_title, total_colors
                );
            }
        }
        total_cards
    }

    /// Synchronize `palette_cards` with installed & enabled palette pack plugins:
    /// - Removes cards belonging to disabled or uninstalled `pack_id`s (preserving built-in & user palettes).
    /// - Mounts newly-installed enabled palette packs and any enabled palette pack not yet present in `palette_cards`.
    pub fn sync_palette_pack_plugins(&mut self) -> usize {
        let pending = self.plugins.take_pending_palette_imports();
        let has_fresh_install = !pending.is_empty();
        let pending_ids: std::collections::HashSet<String> =
            pending.iter().map(|p| p.plugin_id.clone()).collect();

        let installed_packs = self.plugins.installed_palette_packs();
        let enabled_pack_ids: std::collections::HashSet<String> = installed_packs
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.plugin_id.clone())
            .collect();

        // 1. Remove palette cards belonging to disabled, uninstalled, or re-installed packs.
        let before_len = self.palette_cards.len();
        self.palette_cards.retain(|c| {
            c.is_builtin
                || c.pack_id.trim().is_empty()
                || (enabled_pack_ids.contains(c.pack_id.trim())
                    && !pending_ids.contains(c.pack_id.trim()))
        });
        let removed_any = self.palette_cards.len() != before_len;

        // 2. Collect palette packs to mount.
        let mut to_import = Vec::new();
        for pkg in pending {
            if enabled_pack_ids.contains(&pkg.plugin_id) {
                to_import.push(pkg);
            }
        }

        let mounted_pack_ids: std::collections::HashSet<String> = self
            .palette_cards
            .iter()
            .filter(|c| !c.pack_id.trim().is_empty())
            .map(|c| c.pack_id.trim().to_string())
            .collect();

        for pack in &installed_packs {
            if !pack.enabled || pending_ids.contains(&pack.plugin_id) {
                continue;
            }
            if mounted_pack_ids.contains(&pack.plugin_id) {
                continue;
            }
            if let Some(payload) = self.plugins.load_palette_package_import(&pack.plugin_id) {
                to_import.push(payload);
            }
        }

        let imported = self.import_pending_plugin_palettes(to_import, has_fresh_install);
        if removed_any && imported == 0 {
            self.ensure_valid_active_palette();
            self.save_palette_library();
        }
        imported
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upload_palette_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_active_palette: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.plugins.brush_upload_busy = true;
        self.plugins.brush_upload_error.clear();
        self.plugins.brush_upload_status = "正在打包调色板资源…".to_string();
        self.plugins.brush_upload_output_path.clear();

        let result = self.upload_palette_to_plugin_repo_inner(
            id,
            name,
            author,
            version,
            description,
            source_path,
            use_active_palette,
            repo_or_output_dir,
        );
        self.plugins.brush_upload_busy = false;
        match result {
            Ok((status, out_path)) => {
                self.plugins.brush_upload_status = status.clone();
                self.plugins.brush_upload_output_path = out_path;
                self.plugins.brush_upload_error.clear();
                self.status_notice = status;
                Ok(())
            }
            Err(err) => {
                self.plugins.brush_upload_error = err.clone();
                self.plugins.brush_upload_status.clear();
                self.status_notice = format!("上传调色板失败: {err}");
                Err(CommandError::new("palette_upload_failed", err))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_palette_to_plugin_repo_inner(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_active_palette: bool,
        repo_or_output_dir: String,
    ) -> Result<(String, String), String> {
        let localized_cards = self.localized_palette_cards();
        let active_card = localized_cards
            .iter()
            .find(|c| c.id == self.active_palette_id)
            .or_else(|| localized_cards.first())
            .cloned();

        let trimmed_source = source_path.trim();
        let source_stem = if !trimmed_source.is_empty() {
            let disp = file_io::display_name(trimmed_source);
            Path::new(&disp)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let resolved_name = if !name.trim().is_empty() {
            name.trim().to_string()
        } else if use_active_palette {
            active_card
                .as_ref()
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "Custom Palette".to_string())
        } else if !source_stem.is_empty() {
            source_stem.clone()
        } else {
            "Custom Palette".to_string()
        };

        let raw_id = if !id.trim().is_empty() {
            id.trim().to_string()
        } else if !resolved_name.trim().is_empty() {
            resolved_name.clone()
        } else {
            "custom_palette".to_string()
        };
        let clean_id = sanitize_brush_pack_id(&raw_id);
        if !is_valid_plugin_id(&clean_id) {
            return Err(format!("调色板包 ID 非法: {clean_id}"));
        }

        let resolved_version = if version.trim().is_empty() {
            "1.0.0".to_string()
        } else {
            version.trim().to_string()
        };
        let resolved_author = if author.trim().is_empty() {
            "MisaRin User".to_string()
        } else {
            author.trim().to_string()
        };
        let resolved_desc = description.trim().to_string();

        let mut pack_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut icon_colors: Vec<PaletteColor> = Vec::new();
        let mut has_json = false;
        let mut has_gpl = false;
        let mut has_ase = false;
        let mut color_count = 0u32;

        if use_active_palette {
            let Some(ref card) = active_card else {
                return Err("当前没有可用的激活调色板".to_string());
            };
            if card.swatches.is_empty() {
                return Err("当前激活调色板为空".to_string());
            }
            let json_bytes = crate::palette_groups::encode_json(card, &resolved_name)
                .map_err(|e| format!("序列化当前调色板失败: {e}"))?;
            icon_colors.extend(
                card.swatches
                    .iter()
                    .map(|sw| PaletteColor::from_argb32(sw.argb as u32)),
            );
            color_count = color_count.saturating_add(card.swatches.len() as u32);
            has_json = true;
            pack_files.insert(format!("palettes/{clean_id}.json"), json_bytes);
        }

        if !trimmed_source.is_empty() {
            #[cfg(not(target_family = "wasm"))]
            let resolved_src = if file_io::is_url_target(trimmed_source) {
                bern::files::file_path(trimmed_source)
                    .ok_or_else(|| "无法解析源调色板文件路径".to_string())?
            } else {
                PathBuf::from(trimmed_source)
            };

            #[cfg(not(target_family = "wasm"))]
            {
                if resolved_src.is_file() {
                    let fname = resolved_src
                        .file_name()
                        .and_then(|s| s.to_str())
                        .ok_or_else(|| "源调色板文件名无效".to_string())?
                        .to_string();
                    let ext = resolved_src
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let bytes = std::fs::read(&resolved_src)
                        .map_err(|e| format!("读取源调色板文件失败: {e}"))?;
                    let parsed =
                        misa_rin_formats::palette::import_palette(&bytes, &ext, Some(&fname))
                            .map_err(|e| format!("解析调色板文件失败 ({fname}): {e}"))?;
                    match ext.as_str() {
                        "gpl" => has_gpl = true,
                        "ase" | "aseprite" => has_ase = true,
                        "json" => has_json = true,
                        _ => {
                            return Err(format!(
                                "不支持的调色板文件类型: {fname}（仅支持 .json/.gpl/.ase/.aseprite）"
                            ));
                        }
                    }
                    color_count = color_count.saturating_add(parsed.colors.len() as u32);
                    icon_colors.extend(parsed.colors);
                    pack_files.insert(format!("palettes/{fname}"), bytes);
                } else if resolved_src.is_dir() {
                    let mut dir_entries = Vec::new();
                    collect_upload_dir_files(&resolved_src, &resolved_src, &mut dir_entries);
                    for (rel, bytes) in dir_entries {
                        let lower = rel.to_ascii_lowercase();
                        if crate::plugin_manager::is_reserved_non_palette_json_name(&lower) {
                            continue;
                        }
                        let ext = if lower.ends_with(".gpl") {
                            "gpl"
                        } else if lower.ends_with(".ase") || lower.ends_with(".aseprite") {
                            "ase"
                        } else if lower.ends_with(".json") {
                            "json"
                        } else {
                            continue;
                        };
                        if let Ok(parsed) =
                            misa_rin_formats::palette::import_palette(&bytes, ext, None)
                        {
                            match ext {
                                "gpl" => has_gpl = true,
                                "ase" => has_ase = true,
                                _ => has_json = true,
                            }
                            color_count = color_count.saturating_add(parsed.colors.len() as u32);
                            icon_colors.extend(parsed.colors);
                            let dest_rel = if lower.starts_with("palettes/") {
                                rel
                            } else {
                                format!("palettes/{rel}")
                            };
                            pack_files.insert(dest_rel, bytes);
                        }
                    }
                } else {
                    return Err(format!("源调色板路径不存在: {}", resolved_src.display()));
                }
            }
            #[cfg(target_family = "wasm")]
            {
                let fname = file_io::display_name(trimmed_source);
                let ext = file_io::extension_lower(trimmed_source);
                let bytes = file_io::read_bytes(trimmed_source)
                    .map_err(|e| format!("读取源调色板文件失败: {e}"))?;
                let parsed = misa_rin_formats::palette::import_palette(&bytes, &ext, Some(&fname))
                    .map_err(|e| format!("解析调色板文件失败 ({fname}): {e}"))?;
                match ext.as_str() {
                    "gpl" => has_gpl = true,
                    "ase" | "aseprite" => has_ase = true,
                    "json" => has_json = true,
                    _ => return Err(format!("不支持的调色板文件类型: {fname}")),
                }
                color_count = color_count.saturating_add(parsed.colors.len() as u32);
                icon_colors.extend(parsed.colors);
                pack_files.insert(format!("palettes/{fname}"), bytes);
            }
        }

        if color_count == 0 {
            return Err(
                "未提供可打包的调色板（请勾选当前激活调色板或选择 .json/.gpl/.ase 路径）"
                    .to_string(),
            );
        }

        let fmt_cnt = (has_json as u8) + (has_gpl as u8) + (has_ase as u8);
        let palette_format = if fmt_cnt > 1 {
            "mixed"
        } else if has_gpl {
            "gpl"
        } else if has_ase {
            "ase"
        } else {
            "json"
        }
        .to_string();

        let icon_rgba =
            crate::plugin_manager::render_procedural_palette_icon_rgba(&icon_colors, 256, 256);
        let icon_png = encode_png_rgba(&icon_rgba, 256, 256)
            .map_err(|e| format!("编码调色板图标 PNG 失败: {e}"))?;

        let pack_json_val = json!({
            "schema_version": 1,
            "id": clean_id,
            "name": resolved_name,
            "title": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "palette_pack",
            "category": "palette",
            "palette_format": palette_format,
            "color_count": color_count,
            "minHostVersion": "0.7.6",
            "icon": "icon.png",
        });
        let pack_json_bytes = serde_json::to_vec_pretty(&pack_json_val)
            .map_err(|e| format!("序列化 pack.json 失败: {e}"))?;

        pack_files.insert("pack.json".to_string(), pack_json_bytes);
        pack_files.insert("icon.png".to_string(), icon_png);

        let msr_bytes = {
            use std::io::Write;
            let mut cursor = std::io::Cursor::new(Vec::new());
            {
                let mut zw = zip::ZipWriter::new(&mut cursor);
                let opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .last_modified_time(zip::DateTime::default());
                for (rel_path, data) in &pack_files {
                    zw.start_file(rel_path, opts)
                        .map_err(|e| format!("写入 .msr ZIP 条目失败 ({rel_path}): {e}"))?;
                    zw.write_all(data)
                        .map_err(|e| format!("写入 .msr ZIP 数据失败 ({rel_path}): {e}"))?;
                }
                zw.finish()
                    .map_err(|e| format!("完成 .msr ZIP 打包失败: {e}"))?;
            }
            cursor.into_inner()
        };

        let sha256 = sha256_hex(&msr_bytes);
        let size = msr_bytes.len() as u64;
        let msr_filename = format!("{clean_id}-{resolved_version}.msr");

        let plugins_entry = json!({
            "id": clean_id,
            "title": resolved_name,
            "name": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "palette_pack",
            "category": "palette",
            "palette_format": palette_format,
            "color_count": color_count,
            "minHostVersion": "0.7.6",
            "icon": "icon.png",
            "permissions": [],
            "package": format!("dist/{msr_filename}"),
            "path": format!("palettes/{clean_id}"),
            "sha256": sha256,
            "size": size,
        });

        let target_raw = repo_or_output_dir.trim();
        let env_upload_url = std::env::var("MISARIN_PLUGIN_UPLOAD_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let http_target: Option<String> =
            if target_raw.starts_with("http://") || target_raw.starts_with("https://") {
                Some(target_raw.to_string())
            } else if target_raw.is_empty() {
                env_upload_url
            } else {
                None
            };

        if let Some(url) = http_target {
            #[cfg(not(target_family = "wasm"))]
            {
                let payload = json!({
                    "id": clean_id,
                    "name": resolved_name,
                    "author": resolved_author,
                    "version": resolved_version,
                    "description": resolved_desc,
                    "kind": "palette_pack",
                    "category": "palette",
                    "palette_format": palette_format,
                    "color_count": color_count,
                    "sha256": sha256,
                    "size": size,
                    "package_filename": msr_filename,
                    "package_base64": encode_base64_standard(&msr_bytes),
                    "pack_json": pack_json_val,
                    "plugins_entry": plugins_entry,
                });
                let resp = crate::plugin_store::post_brush_pack_upload(&url, &payload)?;
                let msg = if resp.trim().is_empty() {
                    format!(
                        "已上传调色板「{}」({} 色) 至 {}",
                        resolved_name, color_count, url
                    )
                } else {
                    format!("已上传调色板「{}」: {}", resolved_name, resp.trim())
                };
                return Ok((msg, url));
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = url;
                return Err("Web 端暂不支持直接 HTTP 上传调色板，请使用桌面端".to_string());
            }
        }

        #[cfg(target_family = "wasm")]
        {
            return Err("Web 端暂不支持写入本地插件仓库目录".to_string());
        }

        #[cfg(not(target_family = "wasm"))]
        {
            let target_dir = if target_raw.is_empty() {
                self.user_data_dir.join("palette_uploads").join(&clean_id)
            } else if file_io::is_url_target(target_raw) {
                bern::files::file_path(target_raw)
                    .ok_or_else(|| "无法解析目标目录路径".to_string())?
            } else {
                PathBuf::from(target_raw)
            };

            let is_plugin_repo = target_dir.join("plugins.json").is_file()
                || target_dir.join("tools/pack.py").is_file();

            if is_plugin_repo {
                let pal_dir = target_dir.join("palettes").join(&clean_id);
                if pal_dir.exists() {
                    std::fs::remove_dir_all(&pal_dir)
                        .map_err(|e| format!("清理旧仓库调色板目录失败: {e}"))?;
                }
                for (rel_path, data) in &pack_files {
                    let out_file = pal_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建仓库子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入仓库调色板文件失败: {e}"))?;
                }

                let dist_dir = target_dir.join("dist");
                std::fs::create_dir_all(&dist_dir)
                    .map_err(|e| format!("创建 dist 目录失败: {e}"))?;
                let msr_path = dist_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 dist/.msr 失败: {e}"))?;

                let index_path = target_dir.join("plugins.json");
                let mut root_val: Value = if index_path.is_file() {
                    let txt = std::fs::read_to_string(&index_path)
                        .map_err(|e| format!("读取 plugins.json 失败: {e}"))?;
                    serde_json::from_str(&txt)
                        .map_err(|e| format!("解析 plugins.json 失败: {e}"))?
                } else {
                    json!({ "version": 1, "plugins": [] })
                };
                if root_val.get("plugins").and_then(|v| v.as_array()).is_none() {
                    if let Some(obj) = root_val.as_object_mut() {
                        obj.insert("plugins".to_string(), Value::Array(Vec::new()));
                    } else {
                        root_val = json!({ "version": 1, "plugins": [] });
                    }
                }
                if let Some(arr) = root_val.get_mut("plugins").and_then(|v| v.as_array_mut()) {
                    if let Some(existing) = arr.iter_mut().find(|item| {
                        item.get("id").and_then(|v| v.as_str()) == Some(clean_id.as_str())
                    }) {
                        *existing = plugins_entry;
                    } else {
                        arr.push(plugins_entry);
                    }
                }
                let updated_index = serde_json::to_vec_pretty(&root_val)
                    .map_err(|e| format!("序列化 plugins.json 失败: {e}"))?;
                let tmp_index =
                    target_dir.join(format!(".plugins.json.tmp.{}", std::process::id()));
                std::fs::write(&tmp_index, &updated_index)
                    .map_err(|e| format!("写入临时 plugins.json 失败: {e}"))?;
                std::fs::rename(&tmp_index, &index_path)
                    .map_err(|e| format!("原子替换 plugins.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已写入插件仓库并更新 plugins.json：{}（{} 色，{}）",
                    resolved_name,
                    color_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            } else {
                std::fs::create_dir_all(&target_dir)
                    .map_err(|e| format!("创建输出目录失败: {e}"))?;
                let pal_dir = target_dir.join("palettes").join(&clean_id);
                if pal_dir.exists() {
                    let _ = std::fs::remove_dir_all(&pal_dir);
                }
                for (rel_path, data) in &pack_files {
                    let out_file = pal_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建输出子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入输出调色板文件失败: {e}"))?;
                }
                let msr_path = target_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 .msr 调色板包失败: {e}"))?;
                let entry_bytes = serde_json::to_vec_pretty(&plugins_entry)
                    .map_err(|e| format!("序列化 plugins_entry.json 失败: {e}"))?;
                std::fs::write(target_dir.join("plugins_entry.json"), &entry_bytes)
                    .map_err(|e| format!("写入 plugins_entry.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已生成调色板发布包：{}（{} 色，{}）",
                    resolved_name,
                    color_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upload_brush_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_selected_brush: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.plugins.brush_upload_busy = true;
        self.plugins.brush_upload_error.clear();
        self.plugins.brush_upload_status = "正在打包笔刷资源…".to_string();
        self.plugins.brush_upload_output_path.clear();

        let result = self.upload_brush_to_plugin_repo_inner(
            id,
            name,
            author,
            version,
            description,
            source_path,
            use_selected_brush,
            repo_or_output_dir,
        );
        self.plugins.brush_upload_busy = false;
        match result {
            Ok((status, out_path)) => {
                self.plugins.brush_upload_status = status.clone();
                self.plugins.brush_upload_output_path = out_path;
                self.plugins.brush_upload_error.clear();
                self.status_notice = status;
                Ok(())
            }
            Err(err) => {
                self.plugins.brush_upload_error = err.clone();
                self.plugins.brush_upload_status.clear();
                self.status_notice = format!("上传笔刷包失败: {err}");
                Err(CommandError::new("brush_upload_failed", err))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_brush_to_plugin_repo_inner(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_selected_brush: bool,
        repo_or_output_dir: String,
    ) -> Result<(String, String), String> {
        let selected_preset = self.active_brush_preset();
        let trimmed_source = source_path.trim();
        let source_stem = if !trimmed_source.is_empty() {
            let disp = file_io::display_name(trimmed_source);
            Path::new(&disp)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let resolved_name = if !name.trim().is_empty() {
            name.trim().to_string()
        } else if use_selected_brush {
            selected_preset.name.clone()
        } else if !source_stem.is_empty() {
            source_stem.clone()
        } else {
            "Custom Brush Pack".to_string()
        };

        let raw_id = if !id.trim().is_empty() {
            id.trim().to_string()
        } else if !resolved_name.trim().is_empty() {
            resolved_name.clone()
        } else if use_selected_brush {
            selected_preset.id.clone()
        } else {
            "custom_brush_pack".to_string()
        };
        let clean_id = sanitize_brush_pack_id(&raw_id);
        if !is_valid_plugin_id(&clean_id) {
            return Err(format!("笔刷包 ID 非法: {clean_id}"));
        }

        let resolved_version = if version.trim().is_empty() {
            "1.0.0".to_string()
        } else {
            version.trim().to_string()
        };
        let resolved_author = if author.trim().is_empty() {
            "MisaRin User".to_string()
        } else {
            author.trim().to_string()
        };
        let resolved_desc = description.trim().to_string();

        let mut pack_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut has_mrb = false;
        let mut has_kpp = false;
        let mut brush_count = 0u32;
        let mut first_kpp_bytes: Option<Vec<u8>> = None;

        if use_selected_brush {
            let shape_id = selected_preset.resolved_shape_id();
            let (shape_bytes, shape_file_name, shape_type) =
                if let Some(def) = self.brush_library.shape_library().resolve(&shape_id) {
                    let bytes = self
                        .brush_library
                        .shape_library()
                        .load_shape_bytes(&def.id)
                        .ok();
                    let file_name = def
                        .file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
                    (bytes, Some(file_name), Some(def.file_type))
                } else {
                    (None, None, None)
                };
            let (masked_bytes, masked_file_name, masked_type) =
                if let Some(ref m_id) = selected_preset.masked_brush_shape_id {
                    if let Some(def) = self.brush_library.shape_library().resolve(m_id) {
                        let bytes = self
                            .brush_library
                            .shape_library()
                            .load_shape_bytes(&def.id)
                            .ok();
                        let file_name = def
                            .file_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
                        (bytes, Some(file_name), Some(def.file_type))
                    } else {
                        (None, None, None)
                    }
                } else {
                    (None, None, None)
                };
            let mrb_bytes = BrushPackageCodec::encode_with_masked_shape(
                &selected_preset,
                shape_bytes.as_deref(),
                shape_file_name.as_deref(),
                shape_type,
                masked_bytes.as_deref(),
                masked_file_name.as_deref(),
                masked_type,
                None,
                None,
                true,
            )
            .map_err(|e| format!("导出当前笔刷失败: {e}"))?;
            let fname = format!("{}.mrb", sanitize_brush_pack_id(&selected_preset.id));
            pack_files.insert(fname, mrb_bytes);
            has_mrb = true;
            brush_count = brush_count.saturating_add(1);
        }

        if !trimmed_source.is_empty() {
            #[cfg(not(target_family = "wasm"))]
            let resolved_src = if file_io::is_url_target(trimmed_source) {
                bern::files::file_path(trimmed_source)
                    .ok_or_else(|| "无法解析源笔刷文件路径".to_string())?
            } else {
                PathBuf::from(trimmed_source)
            };

            #[cfg(not(target_family = "wasm"))]
            {
                if resolved_src.is_file() {
                    let fname = resolved_src
                        .file_name()
                        .and_then(|s| s.to_str())
                        .ok_or_else(|| "源笔刷文件名无效".to_string())?
                        .to_string();
                    let lower = fname.to_ascii_lowercase();
                    let bytes = std::fs::read(&resolved_src)
                        .map_err(|e| format!("读取源笔刷文件失败: {e}"))?;
                    if lower.ends_with(".mrb") {
                        has_mrb = true;
                        brush_count = brush_count.saturating_add(1);
                        pack_files.insert(fname, bytes);
                    } else if lower.ends_with(".kpp") {
                        has_kpp = true;
                        brush_count = brush_count.saturating_add(1);
                        if first_kpp_bytes.is_none() && bytes.starts_with(b"\x89PNG") {
                            first_kpp_bytes = Some(bytes.clone());
                        }
                        // Include companion brushes/ and patterns/ from sibling directory when present (capped safely).
                        if let Some(parent) = resolved_src.parent() {
                            collect_companion_brush_resources(parent, &bytes, &mut pack_files);
                        }
                        pack_files.insert(fname, bytes);
                    } else if lower.ends_with(".bundle") {
                        has_kpp = true;
                        let cnt = count_brushes_in_bundle_zip(&bytes).max(1);
                        brush_count = brush_count.saturating_add(cnt);
                        if first_kpp_bytes.is_none() {
                            first_kpp_bytes = extract_first_kpp_from_bundle_zip(&bytes);
                        }
                        pack_files.insert(fname, bytes);
                    } else if lower.ends_with(".myb") {
                        has_kpp = true;
                        brush_count = brush_count.saturating_add(1);
                        pack_files.insert(fname, bytes);
                    } else {
                        return Err(format!(
                            "不支持的笔刷文件类型: {fname}（仅支持 .mrb/.kpp/.bundle/.myb）"
                        ));
                    }
                } else if resolved_src.is_dir() {
                    let mut dir_entries = Vec::new();
                    collect_upload_dir_files(&resolved_src, &resolved_src, &mut dir_entries);
                    for (rel, bytes) in dir_entries {
                        let lower = rel.to_ascii_lowercase();
                        if lower.ends_with(".mrb") {
                            has_mrb = true;
                            brush_count = brush_count.saturating_add(1);
                            pack_files.insert(rel, bytes);
                        } else if lower.ends_with(".kpp") {
                            has_kpp = true;
                            brush_count = brush_count.saturating_add(1);
                            if first_kpp_bytes.is_none() && bytes.starts_with(b"\x89PNG") {
                                first_kpp_bytes = Some(bytes.clone());
                            }
                            pack_files.insert(rel, bytes);
                        } else if lower.ends_with(".bundle") {
                            has_kpp = true;
                            brush_count = brush_count
                                .saturating_add(count_brushes_in_bundle_zip(&bytes).max(1));
                            if first_kpp_bytes.is_none() {
                                first_kpp_bytes = extract_first_kpp_from_bundle_zip(&bytes);
                            }
                            pack_files.insert(rel, bytes);
                        } else if lower.ends_with(".myb") {
                            has_kpp = true;
                            brush_count = brush_count.saturating_add(1);
                            pack_files.insert(rel, bytes);
                        } else if (lower.starts_with("brushes/") || lower.starts_with("tips/"))
                            && (lower.ends_with(".gbr")
                                || lower.ends_with(".gih")
                                || lower.ends_with(".png")
                                || lower.ends_with(".svg"))
                        {
                            pack_files.insert(rel, bytes);
                        } else if lower.starts_with("patterns/")
                            && (lower.ends_with(".pat")
                                || lower.ends_with(".png")
                                || lower.ends_with(".jpg")
                                || lower.ends_with(".jpeg")
                                || lower.ends_with(".bmp")
                                || lower.ends_with(".webp"))
                        {
                            pack_files.insert(rel, bytes);
                        }
                    }
                } else {
                    return Err(format!("源笔刷路径不存在: {}", resolved_src.display()));
                }
            }
            #[cfg(target_family = "wasm")]
            {
                let fname = file_io::display_name(trimmed_source);
                let lower = fname.to_ascii_lowercase();
                let bytes = file_io::read_bytes(trimmed_source)
                    .map_err(|e| format!("读取源笔刷文件失败: {e}"))?;
                if lower.ends_with(".mrb") {
                    has_mrb = true;
                    brush_count = brush_count.saturating_add(1);
                } else if lower.ends_with(".kpp") {
                    has_kpp = true;
                    brush_count = brush_count.saturating_add(1);
                    if first_kpp_bytes.is_none() && bytes.starts_with(b"\x89PNG") {
                        first_kpp_bytes = Some(bytes.clone());
                    }
                } else if lower.ends_with(".bundle") {
                    has_kpp = true;
                    brush_count =
                        brush_count.saturating_add(count_brushes_in_bundle_zip(&bytes).max(1));
                    if first_kpp_bytes.is_none() {
                        first_kpp_bytes = extract_first_kpp_from_bundle_zip(&bytes);
                    }
                } else if lower.ends_with(".myb") {
                    has_kpp = true;
                    brush_count = brush_count.saturating_add(1);
                } else {
                    return Err(format!("不支持的笔刷文件类型: {fname}"));
                }
                pack_files.insert(fname, bytes);
            }
        }

        if brush_count == 0 {
            return Err(
                "未提供可打包的笔刷（请勾选当前笔刷或选择 .mrb/.kpp/.bundle/.myb 路径）"
                    .to_string(),
            );
        }

        let brush_format = match (has_mrb, has_kpp) {
            (true, true) => "mixed",
            (false, true) => "kpp",
            _ => "mrb",
        }
        .to_string();

        // Generate icon.png (prefer embedded .kpp thumbnail PNG; fallback to rendered stroke preview).
        let icon_png = if let Some(kpp_png) = first_kpp_bytes {
            kpp_png
        } else {
            let rgba = crate::brush_preview::render_brush_stroke_preview_rgba(
                &selected_preset,
                self.brush_library.shape_library_mut(),
                &self.pattern_library,
                128,
                128,
                0xFF2B_59C3,
            );
            encode_png_rgba(&rgba, 128, 128).map_err(|e| format!("编码笔刷图标 PNG 失败: {e}"))?
        };

        let pack_json_val = json!({
            "schema_version": 1,
            "id": clean_id,
            "name": resolved_name,
            "title": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "brush_pack",
            "category": "brush",
            "brush_format": brush_format,
            "brush_count": brush_count,
            "minHostVersion": "0.7.0",
            "icon": "icon.png",
        });
        let pack_json_bytes = serde_json::to_vec_pretty(&pack_json_val)
            .map_err(|e| format!("序列化 pack.json 失败: {e}"))?;

        pack_files.insert("pack.json".to_string(), pack_json_bytes.clone());
        pack_files.insert("icon.png".to_string(), icon_png.clone());

        // Build deterministic `.msr` ZIP archive.
        let msr_bytes = {
            use std::io::Write;
            let mut cursor = std::io::Cursor::new(Vec::new());
            {
                let mut zw = zip::ZipWriter::new(&mut cursor);
                let opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .last_modified_time(zip::DateTime::default());
                for (rel_path, data) in &pack_files {
                    zw.start_file(rel_path, opts)
                        .map_err(|e| format!("写入 .msr ZIP 条目失败 ({rel_path}): {e}"))?;
                    zw.write_all(data)
                        .map_err(|e| format!("写入 .msr ZIP 数据失败 ({rel_path}): {e}"))?;
                }
                zw.finish()
                    .map_err(|e| format!("完成 .msr ZIP 打包失败: {e}"))?;
            }
            cursor.into_inner()
        };

        let sha256 = sha256_hex(&msr_bytes);
        let size = msr_bytes.len() as u64;
        let msr_filename = format!("{clean_id}-{resolved_version}.msr");

        let plugins_entry = json!({
            "id": clean_id,
            "title": resolved_name,
            "name": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "brush_pack",
            "category": "brush",
            "brush_format": brush_format,
            "brush_count": brush_count,
            "minHostVersion": "0.7.0",
            "icon": "icon.png",
            "permissions": [],
            "package": format!("dist/{msr_filename}"),
            "path": format!("brushes/{clean_id}"),
            "sha256": sha256,
            "size": size,
        });

        let target_raw = repo_or_output_dir.trim();
        let env_upload_url = std::env::var("MISARIN_PLUGIN_UPLOAD_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let http_target: Option<String> =
            if target_raw.starts_with("http://") || target_raw.starts_with("https://") {
                Some(target_raw.to_string())
            } else if target_raw.is_empty() {
                env_upload_url
            } else {
                None
            };

        if let Some(url) = http_target {
            #[cfg(not(target_family = "wasm"))]
            {
                let payload = json!({
                    "id": clean_id,
                    "name": resolved_name,
                    "author": resolved_author,
                    "version": resolved_version,
                    "description": resolved_desc,
                    "kind": "brush_pack",
                    "category": "brush",
                    "brush_format": brush_format,
                    "brush_count": brush_count,
                    "sha256": sha256,
                    "size": size,
                    "package_filename": msr_filename,
                    "package_base64": encode_base64_standard(&msr_bytes),
                    "pack_json": pack_json_val,
                    "plugins_entry": plugins_entry,
                });
                let resp = crate::plugin_store::post_brush_pack_upload(&url, &payload)?;
                let msg = if resp.trim().is_empty() {
                    format!(
                        "已上传笔刷包「{}」({} 个笔刷) 至 {}",
                        resolved_name, brush_count, url
                    )
                } else {
                    format!("已上传笔刷包「{}」: {}", resolved_name, resp.trim())
                };
                return Ok((msg, url));
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = url;
                return Err("Web 端暂不支持直接 HTTP 上传笔刷包，请使用桌面端".to_string());
            }
        }

        #[cfg(target_family = "wasm")]
        {
            return Err("Web 端暂不支持写入本地插件仓库目录".to_string());
        }

        #[cfg(not(target_family = "wasm"))]
        {
            let target_dir = if target_raw.is_empty() {
                self.user_data_dir.join("brush_uploads").join(&clean_id)
            } else if file_io::is_url_target(target_raw) {
                bern::files::file_path(target_raw)
                    .ok_or_else(|| "无法解析目标目录路径".to_string())?
            } else {
                PathBuf::from(target_raw)
            };

            let is_plugin_repo = target_dir.join("plugins.json").is_file()
                || target_dir.join("tools/pack.py").is_file();

            if is_plugin_repo {
                let brush_dir = target_dir.join("brushes").join(&clean_id);
                if brush_dir.exists() {
                    std::fs::remove_dir_all(&brush_dir)
                        .map_err(|e| format!("清理旧仓库笔刷目录失败: {e}"))?;
                }
                for (rel_path, data) in &pack_files {
                    let out_file = brush_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建仓库子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入仓库笔刷文件失败: {e}"))?;
                }

                let dist_dir = target_dir.join("dist");
                std::fs::create_dir_all(&dist_dir)
                    .map_err(|e| format!("创建 dist 目录失败: {e}"))?;
                let msr_path = dist_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 dist/.msr 失败: {e}"))?;

                // Atomically update root `plugins.json`.
                let index_path = target_dir.join("plugins.json");
                let mut root_val: Value = if index_path.is_file() {
                    let txt = std::fs::read_to_string(&index_path)
                        .map_err(|e| format!("读取 plugins.json 失败: {e}"))?;
                    serde_json::from_str(&txt)
                        .map_err(|e| format!("解析 plugins.json 失败: {e}"))?
                } else {
                    json!({ "version": 1, "plugins": [] })
                };
                if root_val.get("plugins").and_then(|v| v.as_array()).is_none() {
                    if let Some(obj) = root_val.as_object_mut() {
                        obj.insert("plugins".to_string(), Value::Array(Vec::new()));
                    } else {
                        root_val = json!({ "version": 1, "plugins": [] });
                    }
                }
                if let Some(arr) = root_val.get_mut("plugins").and_then(|v| v.as_array_mut()) {
                    if let Some(existing) = arr.iter_mut().find(|item| {
                        item.get("id").and_then(|v| v.as_str()) == Some(clean_id.as_str())
                    }) {
                        *existing = plugins_entry;
                    } else {
                        arr.push(plugins_entry);
                    }
                }
                let updated_index = serde_json::to_vec_pretty(&root_val)
                    .map_err(|e| format!("序列化 plugins.json 失败: {e}"))?;
                let tmp_index =
                    target_dir.join(format!(".plugins.json.tmp.{}", std::process::id()));
                std::fs::write(&tmp_index, &updated_index)
                    .map_err(|e| format!("写入临时 plugins.json 失败: {e}"))?;
                std::fs::rename(&tmp_index, &index_path)
                    .map_err(|e| format!("原子替换 plugins.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已写入插件仓库并更新 plugins.json：{}（{} 个笔刷，{}）",
                    resolved_name,
                    brush_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            } else {
                std::fs::create_dir_all(&target_dir)
                    .map_err(|e| format!("创建输出目录失败: {e}"))?;
                let brush_dir = target_dir.join("brushes").join(&clean_id);
                if brush_dir.exists() {
                    let _ = std::fs::remove_dir_all(&brush_dir);
                }
                for (rel_path, data) in &pack_files {
                    let out_file = brush_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建输出子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入输出笔刷文件失败: {e}"))?;
                }
                let msr_path = target_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 .msr 笔刷包失败: {e}"))?;
                let entry_bytes = serde_json::to_vec_pretty(&plugins_entry)
                    .map_err(|e| format!("序列化 plugins_entry.json 失败: {e}"))?;
                std::fs::write(target_dir.join("plugins_entry.json"), &entry_bytes)
                    .map_err(|e| format!("写入 plugins_entry.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已生成笔刷发布包：{}（{} 个笔刷，{}）",
                    resolved_name,
                    brush_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            }
        }
    }

    // -------------------------------------------------------------------------
    // Snapshot Builder for Bern Protocol `State`
    // -------------------------------------------------------------------------

    pub(crate) fn brush_size_display(
        tools: &ToolSettings,
    ) -> misa_rin_protocol::misarin::BrushSizeDisplay {
        let (size, pos) = match tools.active_tool {
            CanvasTool::Eraser => (tools.eraser_size, tools.eraser_size_pos),
            CanvasTool::Spray => (tools.spray_size, tools.spray_size_pos),
            CanvasTool::Smudge => (tools.smudge_size, tools.smudge_size_pos),
            CanvasTool::Liquify => (tools.liquify_size, tools.liquify_size_pos),
            CanvasTool::SelectionPen => (tools.selection_pen_size, tools.selection_pen_size_pos),
            _ => (tools.pen_size, tools.pen_size_pos),
        };
        misa_rin_protocol::misarin::BrushSizeDisplay {
            size,
            pos,
            label: format_stroke_size_label(size),
        }
    }

    pub(crate) fn tool_settings(&self) -> ToolSettings {
        let doc = self.active_doc();
        let (pen_min, pen_max) = self.prefs.pen_stroke_slider_range.bounds();
        let (eraser_min, eraser_max) = self.prefs.eraser_stroke_slider_range.bounds();
        let (spray_min, spray_max) = self.prefs.spray_stroke_slider_range.bounds();
        let pen_size = round_stroke_width(self.prefs.pen_stroke_width);
        let eraser_size = round_stroke_width(self.prefs.eraser_stroke_width);
        let spray_size = round_stroke_width(self.prefs.spray_stroke_width);
        let stabilizer_strength = round_ratio(self.prefs.stroke_stabilizer_strength);
        let streamline_strength = if self.appearance_tuning.feature_streamline {
            round_ratio(self.prefs.streamline_strength)
        } else {
            0.0
        };
        let smudge_size = round_stroke_width_clamped(self.prefs.smudge_stroke_width, 8.0, 500.0);
        let smudge_strength = round_ratio(self.prefs.smudge_strength);
        let smudge_softness = round_ratio(self.prefs.smudge_softness);
        let liquify_size = round_stroke_width_clamped(self.prefs.liquify_stroke_width, 8.0, 500.0);
        let liquify_strength = round_ratio(self.prefs.liquify_strength);
        let liquify_softness = round_ratio(self.prefs.liquify_softness);
        let liquify_mix = round_ratio(self.prefs.liquify_mix);
        let selection_pen_size = round_stroke_width_clamped(self.selection_pen_size, 1.0, 500.0);

        ToolSettings {
            active_tool: self.active_tool.clone(),
            pen_size,
            pen_size_label: format_stroke_size_label(pen_size),
            pen_size_pos: size_to_log_pos(pen_size, pen_min, pen_max),
            pen_slider_range: slider_range_from_pref(self.prefs.pen_stroke_slider_range),
            eraser_size,
            eraser_size_label: format_stroke_size_label(eraser_size),
            eraser_size_pos: size_to_log_pos(eraser_size, eraser_min, eraser_max),
            eraser_slider_range: slider_range_from_pref(self.prefs.eraser_stroke_slider_range),
            global_eraser_mode: self.prefs.brush_tools_eraser_mode,
            stabilizer_strength,
            stabilizer_pct: ratio_to_pct(stabilizer_strength),
            streamline_enabled: self.appearance_tuning.feature_streamline
                && self.prefs.streamline_strength > 0.0,
            streamline_strength,
            streamline_pct: ratio_to_pct(streamline_strength),
            stylus_pressure_enabled: self.prefs.stylus_pressure_enabled,
            stylus_pressure_curve: self.prefs.stylus_pressure_curve,
            brush_cursor_follows_pressure: self.prefs.brush_cursor_follows_pressure,
            touch_drawing_enabled: self.prefs.touch_drawing_enabled,
            block_ui_touch_while_drawing: self.prefs.block_ui_touch_while_drawing,
            simulate_pressure: self.appearance_tuning.feature_virtual_pressure
                && self.prefs.simulate_pen_pressure,
            pen_antialias_level: self.prefs.pen_antialias_level as i64,
            spray_size,
            spray_size_label: format_stroke_size_label(spray_size),
            spray_size_pos: size_to_log_pos(spray_size, spray_min, spray_max),
            spray_slider_range: slider_range_from_pref(self.prefs.spray_stroke_slider_range),
            spray_mode: spray_mode_from_pref(self.prefs.spray_mode),
            smudge_size,
            smudge_size_pos: size_to_log_pos(smudge_size, 8.0, 500.0),
            smudge_strength,
            smudge_strength_pct: ratio_to_pct(smudge_strength),
            smudge_softness,
            smudge_softness_pct: ratio_to_pct(smudge_softness),
            liquify_size,
            liquify_size_pos: size_to_log_pos(liquify_size, 8.0, 500.0),
            liquify_strength,
            liquify_strength_pct: ratio_to_pct(liquify_strength),
            liquify_softness,
            liquify_softness_pct: ratio_to_pct(liquify_softness),
            liquify_mix,
            liquify_blend_pct: ratio_to_pct(liquify_mix),
            shape_variant: self.shape_variant.clone(),
            shape_filled: self.prefs.shape_tool_fill_enabled,
            bucket_tolerance: self.prefs.bucket_tolerance as i64,
            bucket_tolerance_pos: int_to_linear_pos(self.prefs.bucket_tolerance, 255),
            bucket_fill_gap: self.prefs.bucket_fill_gap as i64,
            bucket_gap_pos: int_to_linear_pos(self.prefs.bucket_fill_gap, 64),
            bucket_antialias_level: self.prefs.bucket_antialias_level as i64,
            bucket_sample_all_layers: self.prefs.bucket_sample_all_layers,
            bucket_contiguous: self.prefs.bucket_contiguous,
            bucket_swallow_color_line: self.prefs.bucket_swallow_color_line,
            bucket_swallow_mode: swallow_mode_from_pref(self.prefs.bucket_swallow_color_line_mode),
            color_line_argb: self.prefs.color_line_color as i64,
            magic_wand_tolerance: self.prefs.magic_wand_tolerance as i64,
            wand_tolerance_pos: int_to_linear_pos(self.prefs.magic_wand_tolerance, 255),
            selection_shape: self.selection_shape.clone(),
            selection_additive: self.selection_additive,
            selection_pen_mode: self.selection_pen_mode.clone(),
            selection_pen_size,
            selection_pen_size_pos: size_to_log_pos(selection_pen_size, 1.0, 500.0),
            selection_pen_pressure_enabled: self.prefs.selection_pen_pressure_enabled,
            layer_adjust_crop_outside: self.prefs.layer_adjust_crop_outside,
            curve_point_count: doc.active_curve_point_count(),
            vector_pen_mode: self.vector_pen_mode.clone(),
            vector_pen_rubber_band: self.vector_pen_rubber_band,
            vector_pen_auto_add_delete: self.vector_pen_auto_add_delete,
            vector_pen_anchor_count: doc.vector_pen.anchor_count() as i64,
            vector_pen_closed: doc.vector_pen.closed,
        }
    }

    /// Compile-time default platform label before the native canvas reports a refined identity
    /// (such as distinguishing `iPadOS` from `iOS`).
    pub(crate) fn default_render_platform() -> &'static str {
        if cfg!(target_family = "wasm") {
            "Web"
        } else if cfg!(target_os = "windows") {
            "Windows"
        } else if cfg!(target_os = "ios") {
            "iOS"
        } else if cfg!(target_os = "macos") {
            "macOS"
        } else if cfg!(target_os = "android") {
            "Android"
        } else if cfg!(target_os = "linux") {
            "Linux"
        } else {
            "Desktop"
        }
    }

    /// Build the minimal render diagnostics identity from native-bridge reports.
    pub(crate) fn render_diag(&self) -> RenderDiag {
        let (reported_platform, reported_backend) = crate::native_bridge::render_backend_info();
        let platform = if reported_platform.is_empty() {
            Self::default_render_platform().to_string()
        } else {
            reported_platform
        };
        RenderDiag {
            platform,
            backend: reported_backend,
        }
    }

    /// Whether the Rendering Diagnostics section is currently visible in the Preferences modal.
    pub(crate) fn is_render_diagnostics_visible(&self) -> bool {
        if self.active_dialog != DialogKind::Preferences {
            return false;
        }
        let trimmed = self.preferences_search_query.trim();
        if trimmed.is_empty() {
            self.preferences_tab == PreferencesTab::StorageDiagnostics
        } else {
            let locale = self.effective_locale_tag();
            let out = crate::preferences_search::search_preferences(
                locale,
                trimmed,
                &self.shortcut_profile,
            );
            out.setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::RenderDiagnostics)
        }
    }

    /// Whether OS process CPU sampling should currently be enabled (HUD or visible diagnostics).
    pub(crate) fn should_sample_cpu(&self) -> bool {
        self.prefs.show_fps_overlay || self.is_render_diagnostics_visible()
    }

    /// Synchronize the lock-free `native_bridge` CPU sampling switch with current UI visibility.
    pub(crate) fn sync_cpu_sampling_enabled(&self) {
        crate::native_bridge::set_cpu_sampling_enabled(self.should_sample_cpu());
    }

    /// Format a structured plain-text rendering diagnostics summary for clipboard copy.
    pub(crate) fn format_render_diagnostics_text(&self) -> String {
        let doc = self.active_doc();
        let diag = self.render_diag();
        let perf = self.perf_metrics(doc.revision as i64);
        let zoom_pct = (doc.view_zoom * 100.0).round().max(1.0) as i64;
        let backend = if diag.backend.is_empty() {
            "—"
        } else {
            diag.backend.as_str()
        };
        let frames = if perf.fps > 0.0 {
            format!("{:.1} FPS ({:.1} ms)", perf.fps, perf.frame_interval_ms)
        } else {
            "—".to_string()
        };
        let cpu = if perf.cpu_percent > 0.0 {
            format!("{:.1}%", perf.cpu_percent)
        } else {
            "—".to_string()
        };
        let latency = if perf.stroke_latency_label.is_empty() {
            "—"
        } else {
            perf.stroke_latency_label.as_str()
        };
        format!(
            "MisaRin2 {} Rendering Diagnostics\nPlatform: {}\nBackend: {}\nCanvas: {} × {} px ({}%)\nFrames: {}\nCPU: {}\nStroke Latency: {}\nCanvas Revision: {}",
            env!("CARGO_PKG_VERSION"),
            diag.platform,
            backend,
            doc.width,
            doc.height,
            zoom_pct,
            frames,
            cpu,
            latency,
            perf.canvas_revision,
        )
    }

    pub(crate) fn perf_metrics(&self, canvas_revision: i64) -> PerfMetrics {
        let (fps_x10, interval_us) = crate::native_bridge::live_sample();
        let cpu_percent = if self.should_sample_cpu() {
            crate::native_bridge::live_cpu_percent()
        } else {
            0.0
        };
        PerfMetrics {
            enabled: self.prefs.show_fps_overlay,
            fps: f64::from(fps_x10) / 10.0,
            frame_interval_ms: f64::from(crate::native_bridge::frame_interval_tenths_ms(
                interval_us,
            )) / 10.0,
            cpu_percent,
            stroke_latency_ms: self.last_stroke_latency_ms.unwrap_or_default(),
            stroke_latency_label: match self.last_stroke_latency_ms {
                None => "—".into(),
                Some(ms) if ms < 0.01 => "<0.01 ms".into(),
                Some(ms) => format!("{ms:.2} ms"),
            },
            canvas_revision,
        }
    }

    pub fn build_protocol_state(&self) -> State {
        let mut rev = 0;
        let mut act_fp = 0;
        self.build_protocol_state_reusing(None, &mut rev, &mut act_fp)
    }

    /// Reuse unchanged fonts, palettes and actions from the previous snapshot.
    pub fn build_protocol_state_reusing(
        &self,
        mut prev: Option<&mut State>,
        synced_fonts_revision: &mut u64,
        synced_actions_fp: &mut u64,
    ) -> State {
        // Picking a color and drawing shouldn't relocalize hundreds of swatches.
        let reused_palettes = prev
            .as_deref_mut()
            .filter(|p| {
                p.color.palette_revision == self.palette_revision
                    && p.color.active_palette_id == self.active_palette_id
                    && p.preferences.locale == locale_from_pref(self.prefs.locale_override)
            })
            .map(|p| {
                (
                    std::mem::take(&mut p.color.palette_cards),
                    std::mem::take(&mut p.color.active_palette_swatches),
                )
            });
        let reuse_fonts = prev.is_some() && *synced_fonts_revision == self.fonts_revision;
        let cur_actions_fp = self.actions.protocol_state_fingerprint();
        let reuse_actions = prev.is_some() && *synced_actions_fp == cur_actions_fp;
        let reused_actions = if reuse_actions {
            prev.as_deref_mut().map(|p| {
                std::mem::replace(
                    &mut p.actions,
                    crate::actions::ActionsRuntime::empty_protocol_state(),
                )
            })
        } else {
            None
        };
        *synced_actions_fp = cur_actions_fp;
        let doc = self.active_doc();
        let tabs: Vec<WorkspaceTabSummary> = self
            .documents
            .iter()
            .enumerate()
            .map(|(i, d)| WorkspaceTabSummary {
                id: d.id.clone(),
                title: d.title.clone(),
                width: d.width as i64,
                height: d.height as i64,
                dirty: d.dirty,
                path: d.path.clone(),
                active: i == self.active_doc_index,
            })
            .collect();

        let locale = self.effective_locale_tag();
        let brushes: Vec<BrushPresetInfo> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| self.brush_preset_to_info_localized(p))
            .collect();
        let sel_id = self.brush_library.selected_id();
        let active_brush_info = brushes
            .iter()
            .find(|b| b.id == sel_id)
            .or_else(|| brushes.first());
        let selected_brush_name = active_brush_info
            .map(|b| b.name.clone())
            .unwrap_or_default();
        let selected_brush_preview_url = active_brush_info
            .map(|b| b.preview_url.clone())
            .unwrap_or_else(mem_images::blank_placeholder);

        let brush_shapes: Vec<BrushShapeInfo> = self
            .brush_library
            .shape_library()
            .shapes()
            .iter()
            .map(|s| BrushShapeInfo {
                id: s.id.clone(),
                name: self
                    .brush_library
                    .shape_library()
                    .display_name_for(&s.id, locale),
                is_builtin: matches!(
                    s.source,
                    misa_rin_formats::brush_library::BrushShapeSource::BuiltIn
                ),
                file_type: s.file_type.as_str().to_string(),
                tip_preview_url: self
                    .brush_tip_preview_urls
                    .get(&s.id)
                    .cloned()
                    .unwrap_or_else(mem_images::blank_placeholder),
            })
            .collect();

        let brush_patterns: Vec<BrushPatternInfo> = self
            .pattern_library
            .definitions()
            .iter()
            .map(|d| BrushPatternInfo {
                id: d.id.clone(),
                name: self.pattern_library.display_name_for(&d.id, locale),
                is_builtin: d.is_builtin,
                preview_url: self
                    .brush_pattern_preview_urls
                    .get(&d.id)
                    .cloned()
                    .unwrap_or_else(mem_images::blank_placeholder),
            })
            .collect();

        let filter_session = doc
            .filter_backup
            .as_ref()
            .map(|b| b.session.clone())
            .unwrap_or(FilterSessionState {
                active: false,
                kind: FilterKind::EdgeSoftening,
                edge_softening_level: 2,
                line_narrow_px: 1,
                fill_expand_px: 1,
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
                color_range_current_colors: 1,
                color_range_target_colors: 16,
                is_preview_pending: false,
            });

        let prim = self.prefs.primary_color;
        let (pr, pg, pb, pa) = (
            ((prim >> 16) & 0xff) as i64,
            ((prim >> 8) & 0xff) as i64,
            (prim & 0xff) as i64,
            ((prim >> 24) & 0xff) as i64,
        );
        let (raw_ph, ps, pv) = rgb_to_hsv_f64(pr as u8, pg as u8, pb as u8);
        let ph = if ps > 1e-4 && pv > 1e-4 {
            raw_ph
        } else {
            self.primary_hue_deg.rem_euclid(360.0)
        };

        let reference_cards: Vec<ReferenceCardInfo> = self
            .reference_cards
            .iter()
            .map(|c| {
                let (w, h) = c
                    .source_doc_id
                    .as_deref()
                    .and_then(|doc_id| self.documents.iter().find(|d| d.id == doc_id))
                    .map(|d| (d.width, d.height))
                    .unwrap_or((c.img_width, c.img_height));
                ReferenceCardInfo {
                    id: c.id.clone(),
                    title: c.title.clone(),
                    image_url: c.image_url.clone(),
                    img_width: w as i64,
                    img_height: h as i64,
                    revision: c.revision as i64,
                    pos_x: c.pos_x,
                    pos_y: c.pos_y,
                    width: c.width,
                    height: c.height,
                    zoom: c.zoom,
                    pan_x: c.pan_x,
                    pan_y: c.pan_y,
                }
            })
            .collect();
        let reference_card_count = reference_cards.len() as i64;

        let active_ref_card = self
            .reference_cards
            .iter()
            .find(|c| c.id == self.active_reference_id)
            .or_else(|| self.reference_cards.last());
        let active_reference_id = active_ref_card.map(|c| c.id.clone()).unwrap_or_default();
        let active_reference_zoom = active_ref_card.map(|c| c.zoom).unwrap_or(1.0);
        let active_reference_pan_x = active_ref_card.map(|c| c.pan_x).unwrap_or(0.0);
        let active_reference_pan_y = active_ref_card.map(|c| c.pan_y).unwrap_or(0.0);
        let active_reference_revision = active_ref_card.map(|c| c.revision as i64).unwrap_or(0);
        let (active_reference_width, active_reference_height) = active_ref_card
            .map(|c| {
                let (w, h) = c
                    .source_doc_id
                    .as_deref()
                    .and_then(|doc_id| self.documents.iter().find(|d| d.id == doc_id))
                    .map(|d| (d.width, d.height))
                    .unwrap_or((c.img_width, c.img_height));
                (w as i64, h as i64)
            })
            .unwrap_or((0, 0));
        let active_reference_image_url = active_ref_card
            .map(|c| c.image_url.clone())
            .unwrap_or_else(mem_images::blank_placeholder);

        let autosave_total_bytes = self.cached_autosave_total_bytes as i64;

        // Lazily populate heavy 800+ system font lists only while the corresponding picker dialog is open,
        // shrinking idle AppState wire payload by ~70% (~74 KB -> ~19 KB).
        let need_text_fonts = self.active_dialog == DialogKind::FontPicker;
        let need_cube3d_font_items = self.active_dialog == DialogKind::Cube3dText;
        let (cube_available_fonts, cube_font_items, text_available_fonts, text_font_items) =
            if let Some(prev_state) = prev {
                let cube_avail = if reuse_fonts && !prev_state.cube3d.available_fonts.is_empty() {
                    std::mem::take(&mut prev_state.cube3d.available_fonts)
                } else {
                    self.cube3d_state.available_fonts.clone()
                };
                let cube_items = if need_cube3d_font_items {
                    if reuse_fonts
                        && prev_state.cube3d.font_items.len() == self.cached_cube3d_font_items.len()
                    {
                        std::mem::take(&mut prev_state.cube3d.font_items)
                    } else {
                        self.cached_cube3d_font_items.clone()
                    }
                } else {
                    Vec::new()
                };
                let (text_avail, text_items) = if need_text_fonts {
                    if reuse_fonts
                        && prev_state.text_tool.available_fonts.len()
                            == self.text_tool.available_fonts.len()
                        && prev_state.text_tool.font_items.len() == self.cached_font_items.len()
                    {
                        (
                            std::mem::take(&mut prev_state.text_tool.available_fonts),
                            std::mem::take(&mut prev_state.text_tool.font_items),
                        )
                    } else {
                        (
                            self.text_tool.available_fonts.clone(),
                            self.cached_font_items.clone(),
                        )
                    }
                } else {
                    (Vec::new(), Vec::new())
                };
                *synced_fonts_revision = self.fonts_revision;
                (cube_avail, cube_items, text_avail, text_items)
            } else {
                *synced_fonts_revision = self.fonts_revision;
                (
                    self.cube3d_state.available_fonts.clone(),
                    if need_cube3d_font_items {
                        self.cached_cube3d_font_items.clone()
                    } else {
                        Vec::new()
                    },
                    if need_text_fonts {
                        self.text_tool.available_fonts.clone()
                    } else {
                        Vec::new()
                    },
                    if need_text_fonts {
                        self.cached_font_items.clone()
                    } else {
                        Vec::new()
                    },
                )
            };

        let active_cube_obj = self
            .cube3d_state
            .objects
            .iter()
            .find(|o| o.id == self.cube3d_state.selected_object_id)
            .or_else(|| self.cube3d_state.objects.first())
            .cloned();
        let (active_object, active_face_slot) = if let Some(active) = active_cube_obj {
            let slot = get_face_slot(&active, &self.cube3d_state.active_face);
            (active, slot)
        } else {
            (
                self.cube3d_state.active_object.clone(),
                self.cube3d_state.active_face_slot.clone(),
            )
        };
        let cube3d = Cube3dTextState {
            objects: self.cube3d_state.objects.clone(),
            selected_object_id: self.cube3d_state.selected_object_id.clone(),
            active_object,
            active_face: self.cube3d_state.active_face.clone(),
            active_face_slot,
            global_font_id: self.cube3d_state.global_font_id.clone(),
            available_fonts: cube_available_fonts,
            font_items: cube_font_items,
            material_presets: self.cube3d_state.material_presets.clone(),
            selected_material_preset: self.cube3d_state.selected_material_preset.clone(),
            camera_yaw_deg: self.cube3d_state.camera_yaw_deg,
            camera_pitch_deg: self.cube3d_state.camera_pitch_deg,
            camera_zoom: self.cube3d_state.camera_zoom,
            transparent_bg: self.cube3d_state.transparent_bg,
            ssaa_2x: self.cube3d_state.ssaa_2x,
            trim_transparent: self.cube3d_state.trim_transparent,
            preview_url: self.cube3d_state.preview_url.clone(),
            viewport_id: self.cube3d_state.viewport_id.clone(),
            viewport_revision: self.cube3d_state.viewport_revision,
            output_width: self.cube3d_state.output_width,
            output_height: self.cube3d_state.output_height,
            fov_deg: self.cube3d_state.fov_deg,
            export_format: self.cube3d_state.export_format.clone(),
            suggested_export_name: self.cube3d_state.suggested_export_name.clone(),
        };

        let text_can_undo = self.text_tool.session_active
            && (self.text_editor.can_undo() || self.has_pending_changed_text_transaction());
        let text_can_redo = self.text_tool.session_active && self.text_editor.can_redo();
        let text_has_preedit = self.text_tool.session_active && self.text_editor.has_preedit();

        let text_tool = TextToolState {
            session_active: self.text_tool.session_active,
            session_seq: self.text_tool.session_seq,
            editing_layer_id: self.text_tool.editing_layer_id.clone(),
            text: self.text_tool.text.clone(),
            origin_x: self.text_tool.origin_x,
            origin_y: self.text_tool.origin_y,
            font_family: self.text_tool.font_family.clone(),
            font_size: self.text_tool.font_size,
            line_height: self.text_tool.line_height,
            letter_spacing: self.text_tool.letter_spacing,
            align: self.text_tool.align.clone(),
            orientation: self.text_tool.orientation.clone(),
            antialias: self.text_tool.antialias,
            stroke_enabled: self.text_tool.stroke_enabled,
            stroke_width: self.text_tool.stroke_width,
            stroke_color_argb: (self.text_tool.stroke_color_argb as u32 & 0x00FF_FFFF) as i64,
            bold: self.text_tool.bold,
            italic: self.text_tool.italic,
            underline: self.text_tool.underline,
            strikethrough: self.text_tool.strikethrough,
            rotation_deg: self.text_tool.rotation_deg,
            box_width: self.text_tool.box_width,
            box_height: self.text_tool.box_height,
            is_box_mode: self.text_tool.is_box_mode,
            can_undo: text_can_undo,
            can_redo: text_can_redo,
            has_preedit: text_has_preedit,
            available_fonts: text_available_fonts,
            font_items: text_font_items,
        };

        let (can_undo, can_redo) = if self.text_tool.session_active {
            (text_can_undo, text_can_redo)
        } else if doc.filter_backup.is_some() || doc.free_transform.is_some() {
            (true, false)
        } else {
            (
                !doc.undo_stack.is_empty() || self.has_pending_changed_doc_transaction(doc),
                !doc.redo_stack.is_empty(),
            )
        };

        let (localized_cards, cached_swatches) = match reused_palettes {
            Some((cards, swatches)) => (cards, Some(swatches)),
            None => (self.localized_palette_cards(), None),
        };
        let active_palette = localized_cards
            .iter()
            .find(|c| c.id == self.active_palette_id)
            .or_else(|| localized_cards.first());

        let layers = doc.layer_summaries();
        let active_layer = layers.iter().find(|l| l.id == doc.selected_layer_id);
        let has_active_layer = active_layer.is_some();
        let active_layer_id = active_layer.map(|l| l.id.clone()).unwrap_or_default();
        let active_layer_name = active_layer.map(|l| l.name.clone()).unwrap_or_default();
        let active_layer_blend_mode = active_layer
            .map(|l| l.blend_mode.clone())
            .unwrap_or(misa_rin_protocol::misarin::BlendMode::Normal);
        let active_layer_opacity = active_layer.map(|l| l.opacity).unwrap_or(1.0);
        let active_layer_opacity_pct = active_layer.map(|l| l.opacity_pct).unwrap_or(100);
        let active_layer_clipping_mask = active_layer.map(|l| l.clipping_mask).unwrap_or(false);
        let active_layer_locked = active_layer.map(|l| l.locked).unwrap_or(false);
        let active_layer_alpha_lock = active_layer.map(|l| l.alpha_lock).unwrap_or(false);
        let active_layer_is_text = active_layer.map(|l| l.is_text).unwrap_or(false);
        let active_layer_is_3d = active_layer.map(|l| l.is_3d).unwrap_or(false);
        let is_zh = self.last_ui_language.starts_with("zh") || self.last_ui_language.is_empty();
        let plugin_locale = if self.last_ui_language.is_empty() {
            self.plugins.locale()
        } else {
            self.last_ui_language.as_str()
        };
        let active_scene3d = doc
            .selected_layer()
            .and_then(|l| {
                l.scene_3d.as_deref().map(|s| {
                    let plugin_models = s
                        .plugin_id
                        .as_deref()
                        .map(|pid| self.plugins.list_scene3d_models(pid, plugin_locale))
                        .unwrap_or_default();
                    s.build_active_state(
                        &l.id,
                        self.scene3d_orbit_mode,
                        self.scene3d_panel_expanded,
                        is_zh,
                        self.scene3d_selected_feature_part,
                        self.scene3d_selected_feature_side,
                        self.scene3d_quad_view_open,
                        self.scene3d_quad_view_version,
                        &self.scene3d_quad_view_urls,
                        self.scene3d_gizmo_mode,
                        self.scene3d_templates.clone(),
                        plugin_models,
                    )
                })
            })
            .unwrap_or_else(|| {
                empty_active_scene3d_state(
                    self.scene3d_orbit_mode,
                    self.scene3d_panel_expanded,
                    self.scene3d_selected_feature_part,
                    self.scene3d_selected_feature_side,
                    self.scene3d_quad_view_open,
                    self.scene3d_quad_view_version,
                    &self.scene3d_quad_view_urls,
                    self.scene3d_gizmo_mode,
                    self.scene3d_templates.clone(),
                )
            });

        let text_layer_guard = if let Some(g) = self.text_layer_guard.as_ref() {
            let ratio = if g.total_ms > 0.0 {
                (g.remaining_ms / g.total_ms).clamp(0.0, 1.0)
            } else {
                0.0
            };
            TextLayerGuardState {
                visible: true,
                x: g.x,
                y: g.y,
                width: g.width,
                height: g.height,
                flipped_left: g.flipped_left,
                notch_x: if g.flipped_left {
                    (g.width - 3.0).max(0.0)
                } else {
                    0.0
                },
                progress_width: (g.width * ratio).round(),
                layer_id: g.layer_id.clone(),
            }
        } else {
            TextLayerGuardState {
                visible: false,
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                flipped_left: false,
                notch_x: 0.0,
                progress_width: 0.0,
                layer_id: String::new(),
            }
        };

        let tools = self.tool_settings();
        State {
            document_title: doc.title.clone(),
            canvas_width: doc.width as i64,
            canvas_height: doc.height as i64,
            engine_ready: true,
            is_macos: cfg!(target_os = "macos"),
            external_ai_available: self.external_ai_available,
            external_ai_copy_notice: self.external_ai_copy_notice.clone(),
            active_tab_id: doc.id.clone(),
            tabs,
            should_confirm_exit: self.should_confirm_exit(),
            exit_confirm_message: self.exit_confirm_message(),
            can_undo,
            can_redo,
            undo_count: doc.undo_stack.len() as i64,
            redo_count: doc.redo_stack.len() as i64,
            status_notice: self.status_notice.clone(),
            text_layer_guard,
            active_dialog: self.active_dialog.clone(),
            svg_raster_size_px: self.svg_raster_size_px,
            pending_svg_path: self.pending_svg_path.clone(),
            panels: self.panels.clone(),
            perf: self.perf_metrics(doc.revision as i64),
            render_diag: self.render_diag(),
            canvas_revision: doc.revision as i64,
            canvas_controls: misa_rin_protocol::misarin::CanvasControls {
                active_tool: self.active_tool.clone(),
                curve_point_count: doc.active_curve_point_count(),
                touch_drawing_enabled: self.prefs.touch_drawing_enabled,
                block_ui_touch_while_drawing: self.prefs.block_ui_touch_while_drawing,
                stylus_pressure_enabled: self.prefs.stylus_pressure_enabled,
                perf_overlay_enabled: self.prefs.show_fps_overlay,
            },
            brush_size_display: Self::brush_size_display(&tools),
            brush_options: misa_rin_protocol::misarin::BrushOptions {
                global_eraser_mode: tools.global_eraser_mode,
                stabilizer_strength: tools.stabilizer_strength,
                stabilizer_pct: tools.stabilizer_pct,
                streamline_enabled: tools.streamline_enabled,
                simulate_pressure: tools.simulate_pressure,
                spray_mode: tools.spray_mode.clone(),
                smudge_strength: tools.smudge_strength,
                smudge_strength_pct: tools.smudge_strength_pct,
                smudge_softness: tools.smudge_softness,
                smudge_softness_pct: tools.smudge_softness_pct,
                liquify_strength: tools.liquify_strength,
                liquify_strength_pct: tools.liquify_strength_pct,
                liquify_softness: tools.liquify_softness,
                liquify_softness_pct: tools.liquify_softness_pct,
                liquify_mix: tools.liquify_mix,
                liquify_blend_pct: tools.liquify_blend_pct,
                selection_shape: tools.selection_shape.clone(),
                selection_additive: tools.selection_additive,
                selection_pen_mode: tools.selection_pen_mode.clone(),
                selection_pen_pressure_enabled: tools.selection_pen_pressure_enabled,
                vector_pen_mode: tools.vector_pen_mode.clone(),
                vector_pen_rubber_band: tools.vector_pen_rubber_band,
                vector_pen_auto_add_delete: tools.vector_pen_auto_add_delete,
            },
            tools,
            brushes,
            selected_brush_id: self.brush_library.selected_id().to_string(),
            selected_brush_name,
            selected_brush_preview_url,
            brush_editor_draft: self.brush_editor_draft.clone(),
            brush_editor_curve_channel: self.brush_editor_curve_channel.clone(),
            brush_shapes,
            brush_patterns,
            layer_count: layers.len() as i64,
            layers,
            selected_layer_id: doc.selected_layer_id.clone(),
            selected_layer_ids: doc.effective_selected_layer_ids(),
            selected_layer_count: doc.effective_selected_layer_ids().len() as i64,
            has_multi_layer_selection: doc.effective_selected_layer_ids().len() > 1,
            can_merge_selected_layers: {
                let sel_ids = doc.effective_selected_layer_ids();
                if sel_ids.len() > 1 {
                    sel_ids
                        .iter()
                        .all(|id| doc.layer_index(id).is_some_and(|i| !doc.layers[i].locked))
                } else {
                    doc.selected_layer_index().is_some_and(|idx| {
                        idx > 0 && !doc.layers[idx].locked && !doc.layers[idx - 1].locked
                    })
                }
            },
            can_delete_selected_layers: {
                let sel_ids = doc.effective_selected_layer_ids();
                let deletable = sel_ids
                    .iter()
                    .filter(|id| doc.layer_index(id).is_some_and(|i| !doc.layers[i].locked))
                    .count();
                deletable > 0 && doc.layers.len() > deletable
            },
            has_active_layer,
            active_layer_id,
            active_layer_name,
            active_layer_blend_mode,
            active_layer_opacity,
            active_layer_opacity_pct,
            active_layer_clipping_mask,
            active_layer_locked,
            active_layer_alpha_lock,
            active_layer_is_text,
            active_layer_is_3d,
            active_scene3d,
            selection: doc.selection_state(),
            free_transform: doc.free_transform_view(),
            filter_session,
            view: ViewTransformState {
                zoom: (doc.view_zoom * 100.0).round() / 100.0,
                zoom_pos: zoom_to_log_pos(doc.view_zoom),
                zoom_pct: (doc.view_zoom * 100.0).round().max(1.0) as i64,
                pan_x: doc.view_pan_x,
                pan_y: doc.view_pan_y,
                rotation_deg: {
                    let r = (doc.view_rotation_deg * 10.0).round() / 10.0;
                    if r == 0.0 { 0.0 } else { r }
                },
                rotation_deg_int: doc.view_rotation_deg.round() as i64,
                pixel_grid_visible: doc.pixel_grid_visible,
                black_white_preview: doc.black_white_preview,
                mirror_preview: doc.mirror_preview,
                tile_preview: doc.tile_preview,
                navigator_thumbnail_url: doc.navigator_thumbnail_url.clone(),
            },
            perspective: doc.perspective_state(),
            symmetry: self.symmetry.clone(),
            color: ColorState {
                primary_argb: (prim & 0x00FF_FFFF) as i64,
                primary_hex: argb_to_hex(prim),
                primary_r: pr,
                primary_g: pg,
                primary_b: pb,
                primary_a: pa,
                primary_h: ph,
                primary_s: ps,
                primary_v: pv,
                secondary_argb: (self.secondary_color_argb & 0x00FF_FFFF) as i64,
                secondary_hex: argb_to_hex(self.secondary_color_argb),
                picker_mode: self.color_picker_mode.clone(),
                cel_red_argb: 0xFFFF_0000u32 as i64,
                cel_blue_argb: 0xFF00_00FFu32 as i64,
                cel_green_argb: 0xFF00_FF00u32 as i64,
                recent_colors_argb: self.recent_colors_argb.iter().map(|&c| c as i64).collect(),
                recent_colors_hex: self
                    .recent_colors_argb
                    .iter()
                    .map(|&c| argb_to_hex(c))
                    .collect(),
                recent_swatches: self
                    .recent_colors_argb
                    .iter()
                    .enumerate()
                    .map(|(idx, &c)| build_palette_swatch("recent", idx, c, String::new()))
                    .collect(),
                active_palette_id: active_palette.map(|c| c.id.clone()).unwrap_or_default(),
                active_palette_name: active_palette
                    .map(|c| {
                        let count = c.color_count;
                        let suffix_spaced = format!(" ({count})");
                        let suffix_tight = format!("({count})");
                        if let Some(stripped) = c.name.strip_suffix(&suffix_spaced) {
                            stripped.trim_end().to_string()
                        } else if let Some(stripped) = c.name.strip_suffix(&suffix_tight) {
                            stripped.trim_end().to_string()
                        } else {
                            c.name.clone()
                        }
                    })
                    .unwrap_or_default(),
                active_palette_is_builtin: active_palette.map(|c| c.is_builtin).unwrap_or(false),
                active_palette_color_count: active_palette.map(|c| c.color_count).unwrap_or(0),
                active_palette_swatches: cached_swatches.unwrap_or_else(|| {
                    active_palette.map(|c| c.swatches.clone()).unwrap_or_default()
                }),
                palette_revision: self.palette_revision,
                palette_cards: localized_cards,
                palette_tones: crate::palette_groups::tone_options(self.effective_locale_tag()),
                palette_extract_count: self.palette_extract_count,
            },
            text_tool,
            reference_cards,
            reference_card_count,
            active_reference_id,
            active_reference_zoom,
            active_reference_pan_x,
            active_reference_pan_y,
            active_reference_revision,
            active_reference_width,
            active_reference_height,
            active_reference_image_url,
            bedrock: self.bedrock_state.clone(),
            cube3d,
            new_canvas: {
                let mut nc = self.new_canvas.clone();
                if self.active_dialog == DialogKind::NewCanvas {
                    nc.presets = build_new_canvas_presets(
                        locale,
                        &nc.category,
                        &nc.selected_preset_id,
                        nc.clipboard_width,
                        nc.clipboard_height,
                    );
                }
                nc
            },
            export_options: self.export_options.clone(),
            recent_projects: self.recent_projects.clone(),
            autosave_projects: self.autosave_projects.clone(),
            keymap: self.shortcut_profile.keys(),
            shortcut_preset: self.shortcut_profile.preset.into(),
            features: OptionalFeaturesState {
                streamline: self.appearance_tuning.feature_streamline,
                virtual_pressure: self.appearance_tuning.feature_virtual_pressure,
                palette_area: self.appearance_tuning.feature_palette_area,
                favorite_brushes_area: self.appearance_tuning.feature_favorite_brushes_area,
                plugins: self.appearance_tuning.feature_plugins,
            },
            onboarding_completed: self.appearance_tuning.onboarding_completed,
            preferences: {
                let is_prefs_open = self.active_dialog == DialogKind::Preferences;
                let search_active =
                    is_prefs_open && !self.preferences_search_query.trim().is_empty();
                let search_out = if search_active {
                    crate::preferences_search::search_preferences(
                        locale,
                        &self.preferences_search_query,
                        &self.shortcut_profile,
                    )
                } else {
                    crate::preferences_search::PreferenceSearchOutput {
                        all_hits: Vec::new(),
                        setting_hits: Vec::new(),
                        shortcut_entries: Vec::new(),
                    }
                };
                let search_hit_count = search_out.all_hits.len() as i64;
                let search_shortcut_count = search_out.shortcut_entries.len() as i64;
                PreferencesState {
                    search_query: self.preferences_search_query.clone(),
                    search_active,
                    search_hits: search_out.all_hits,
                    search_setting_hits: search_out.setting_hits,
                    search_shortcut_entries: search_out.shortcut_entries,
                    search_hit_count,
                    search_shortcut_count,
                    highlighted_item: self.highlighted_pref_item.clone(),
                    highlighted_shortcut_id: self.highlighted_shortcut_id.clone(),
                    highlight_seq: self.pref_highlight_seq,
                    shortcut_entries: if is_prefs_open
                        && self.preferences_tab == PreferencesTab::Shortcuts
                    {
                        self.shortcut_profile.entries(locale, &self.shortcut_query)
                    } else {
                        Vec::new()
                    },
                    can_reassign_shortcut: self.shortcut_offer.is_some(),
                    shortcut_conflict: self.shortcut_conflict.clone(),
                    shortcut_query: self.shortcut_query.clone(),
                    brush_drag: self.shortcut_profile.drag.clone(),
                    brush_drag_primary_label: if cfg!(target_vendor = "apple") {
                        "⌘ + ⌥".to_string()
                    } else {
                        "Ctrl + Alt".to_string()
                    },
                    brush_drag_shift_label: if cfg!(target_vendor = "apple") {
                        "⇧ + ⌥".to_string()
                    } else {
                        "Shift + Alt".to_string()
                    },
                    active_tab: self.preferences_tab.clone(),
                    locale: locale_from_pref(self.prefs.locale_override),
                    theme: theme_from_pref(self.prefs.theme_mode),
                    use_system_dynamic_color: self.appearance_tuning.use_system_dynamic_color,
                    dark_tone: dark_tone_from_pref(self.appearance_tuning.dark_tone),
                    dark_brightness: (self.appearance_tuning.dark_brightness * 100.0).round()
                        / 100.0,
                    canvas_filter_mode: canvas_filter_mode_from_pref(
                        self.appearance_tuning.canvas_filter_mode,
                    ),
                    canvas_filter_mode_code: self.appearance_tuning.canvas_filter_mode.as_code(),
                    runtime_palette_json: self.effective_runtime_palette_json(),
                    history_limit: self.prefs.history_limit as i64,
                    autosave_cleanup_threshold_mb: self.prefs.auto_save_cleanup_threshold_mb as i64,
                    autosave_total_bytes,
                    autosave_usage_label: if autosave_total_bytes >= 1024 * 1024 {
                        format!("{:.1} MB", autosave_total_bytes as f64 / (1024.0 * 1024.0))
                    } else if autosave_total_bytes >= 1024 {
                        format!("{:.1} KB", autosave_total_bytes as f64 / 1024.0)
                    } else {
                        format!("{autosave_total_bytes} B")
                    },
                    default_new_width: self.prefs.new_canvas_width as i64,
                    default_new_height: self.prefs.new_canvas_height as i64,
                    default_new_bg_argb: self.prefs.new_canvas_background_color as i64,
                    stylus_diagnostics_log: self.stylus_diagnostics_log.clone(),
                    stylus_diagnostics_rows: self
                        .stylus_diagnostics_log
                        .iter()
                        .enumerate()
                        .rev()
                        .map(|(idx, line)| misa_rin_protocol::misarin::StylusDiagRow {
                            id: format!("diag_{idx}_{}", line.len()),
                            text: line.clone(),
                        })
                        .collect(),
                    stylus_diagnostics_count: self.stylus_diagnostics_log.len() as i64,
                    timelapse_auto_record: self.appearance_tuning.timelapse_auto_record,
                    timelapse_default_resolution: crate::timelapse::resolution_from_u8(
                        self.appearance_tuning.timelapse_default_resolution,
                    ),
                    timelapse_embed_in_rin: self.appearance_tuning.timelapse_embed_in_rin,
                    exit_confirm_mode: exit_confirm_mode_from_pref(
                        self.appearance_tuning.exit_confirm_mode,
                    ),
                    show_tooltips: self.appearance_tuning.show_tooltips,
                }
            },
            actions: reused_actions.unwrap_or_else(|| self.actions.build_protocol_state()),
            plugins: {
                let mut plugins_state = self
                    .plugins
                    .build_protocol_state(&self.floating_cards, &self.plugin_modal);
                if !self.appearance_tuning.feature_plugins {
                    plugins_state.enabled_menus.clear();
                    plugins_state.has_menu_file = false;
                    plugins_state.has_menu_edit = false;
                    plugins_state.has_menu_image = false;
                    plugins_state.has_menu_layer = false;
                    plugins_state.has_menu_select = false;
                    plugins_state.has_menu_filter = false;
                    plugins_state.has_menu_tools = false;
                    plugins_state.has_menu_text = false;
                    plugins_state.has_menu_palette = false;
                    plugins_state.has_menu_reference = false;
                    plugins_state.has_menu_view = false;
                    plugins_state.has_menu_workspace = false;
                    plugins_state.has_menu_window = false;
                }
                plugins_state
            },
            bedrock_actions: self.bedrock_actions_state.clone(),
            anime_pose: self.anime_pose_state.clone(),
            handref: self.handref_state.clone(),
            stylus_telemetry: StylusTelemetry {
                hover_active: self.hover_active,
                hover_x: self.hover_x,
                hover_y: self.hover_y,
                hover_z: self.hover_z,
                hover_tilt_x: self.hover_tilt_x,
                hover_tilt_y: self.hover_tilt_y,
                hover_altitude_deg: self.hover_altitude_deg,
                hover_azimuth_deg: self.hover_azimuth_deg,
                hover_barrel_rotation_deg: self.hover_barrel_rotation_deg,
                last_kind: self.stylus_last_kind.clone(),
                last_device: self.stylus_last_device.clone(),
                last_raw_pressure: self.stylus_last_raw_pressure,
                last_mapped_pressure: self.stylus_last_mapped_pressure,
                last_tilt_x: self.stylus_last_tilt_x,
                last_tilt_y: self.stylus_last_tilt_y,
                last_altitude_deg: self.stylus_last_altitude_deg,
                last_azimuth_deg: self.stylus_last_azimuth_deg,
                last_barrel_rotation_deg: self.stylus_last_barrel_rotation_deg,
                last_timestamp_ms: self.stylus_last_timestamp_ms,
                sample_count: self.stylus_sample_count,
                last_interaction: self.stylus_last_interaction.clone(),
                squeeze_active: self.stylus_squeeze_active,
                double_tap_action: self.apple_pencil_double_tap_action.clone(),
                squeeze_action: self.apple_pencil_squeeze_action.clone(),
                hover_preview_enabled: self.apple_pencil_hover_preview_enabled,
            },
            timelapse: self.timelapse.to_protocol_state(&self.active_doc().id),
            runtime_log_revision: 0,
            runtime_log_level: misa_rin_protocol::misarin::RuntimeLogLevel::Info,
            runtime_log_notice: String::new(),
        }
    }

    // =========================================================================
    // Anime Pose & Lighting 3D Reference Plugin Host Methods
    // =========================================================================

    pub(crate) fn ensure_anime_pose_model(&mut self) {
        if !self.anime_pose_host.is_loaded() && self.anime_pose_host.last_error().is_none() {
            self.reload_anime_pose_model();
        }
    }

    // An explicit reopen may follow a repaired or newly available model.
    // Retry here while keeping repeated render requests from retrying every frame.
    fn prepare_anime_pose_for_open(&mut self) {
        if !self.anime_pose_host.is_loaded() {
            self.reload_anime_pose_model();
        } else {
            let locale = self.effective_locale_tag().to_string();
            self.anime_pose_host
                .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        }
    }

    fn reload_anime_pose_model(&mut self) {
        let anime_vfs = self.plugins.plugin_assets_vfs(ANIME_POSE_PLUGIN_ID);
        self.anime_pose_host.load_plugin_assets(
            self.plugins
                .plugin_assets_dir(ANIME_POSE_PLUGIN_ID)
                .as_deref(),
            anime_vfs.as_deref(),
        );
        self.anime_pose_state.model_loaded = self.anime_pose_host.is_loaded();
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_body_morphs_to_state(&mut self.anime_pose_state, &locale);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        if let Some(err) = self.anime_pose_host.last_error() {
            self.anime_pose_state.bake_status = err.to_string();
        } else if self.anime_pose_host.is_loaded() {
            self.anime_pose_state.bake_status.clear();
        }
    }

    fn sync_active_anime_pose_card_pose(&mut self) {
        let active_cid = self.anime_pose_state.active_card_id.clone();
        if let Some(scene) = self.anime_pose_scenes.get_mut(&active_cid) {
            scene.pose_id = self.anime_pose_state.pose_id.clone();
            scene.custom_pose = Some(self.anime_pose_host.current_pose.clone());
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == active_cid) {
                card.subtitle = self.anime_pose_state.pose_label.clone();
            }
        }
    }

    fn apply_anime_pose_auto_ground_if_pinned(&mut self) {
        if self.anime_pose_host.interactive.pin_feet {
            if let Some(asset) = self.anime_pose_host.asset() {
                misa_rin_creative::apply_auto_ground(
                    &asset,
                    &mut self.anime_pose_host.current_pose,
                );
            }
        }
    }

    pub fn open_anime_pose_floating_card(&mut self) -> Result<String, String> {
        self.prepare_anime_pose_for_open();
        if !self.anime_pose_host.is_loaded() {
            return Err(self
                .anime_pose_host
                .last_error()
                .unwrap_or("未加载二次元人偶模型")
                .to_string());
        }

        let seq = self.next_card_seq;
        self.next_card_seq = self.next_card_seq.wrapping_add(1);
        let card_id = format!("anime_pose_card_{seq}");
        let viewport_id = format!("anime_pose:card:{card_id}");
        let cascade = (self.floating_cards.len() % 8) as f64 * 28.0;
        let z = self.next_card_z_order;
        self.next_card_z_order += 1;

        let mut scene = AnimePoseCardScene::default();
        scene.card_id = card_id.clone();
        scene.pose_id = self.anime_pose_state.pose_id.clone();
        scene.custom_pose = Some(self.anime_pose_host.current_pose.clone());
        scene.camera_preset = self.anime_pose_state.camera_preset.clone();
        scene.yaw_deg = self.anime_pose_state.yaw_deg;
        scene.pitch_deg = self.anime_pose_state.pitch_deg;
        scene.zoom = self.anime_pose_state.zoom;
        scene.base_distance = self.anime_pose_studio_base_distance;
        scene.target_y = self.anime_pose_studio_target_y;
        scene.fov_deg = self.anime_pose_state.fov_deg;
        self.anime_pose_scenes.insert(card_id.clone(), scene);

        let locale = self.effective_locale_tag();
        let actions = vec![
            FloatingCardActionState {
                id: "studio".to_string(),
                label: crate::i18n::floating_card_action_label("studio", "Studio", locale),
                icon: "sliders".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "next_pose".to_string(),
                label: crate::i18n::floating_card_action_label("next_pose", "Next Pose", locale),
                icon: "person".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "reset_camera".to_string(),
                label: crate::i18n::floating_card_action_label(
                    "reset_camera",
                    "Reset Camera",
                    locale,
                ),
                icon: "refresh".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "bake".to_string(),
                label: crate::i18n::floating_card_action_label("bake", "Bake", locale),
                icon: "layers".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "close".to_string(),
                label: crate::i18n::floating_card_action_label("close", "Close", locale),
                icon: "close".to_string(),
                active: false,
                enabled: true,
            },
        ];

        self.floating_cards.push(FloatingCardState {
            id: card_id.clone(),
            plugin_id: ANIME_POSE_PLUGIN_ID.to_string(),
            title: crate::i18n::anime_pose_card_title(locale).to_string(),
            subtitle: self.anime_pose_state.pose_label.clone(),
            x: 32.0 + cascade,
            y: 32.0 + cascade,
            width: 360.0,
            height: 430.0,
            z_order: z,
            viewport_id,
            viewport_revision: 0,
            viewport_url: mem_images::blank_placeholder(),
            show_zoom_slider: true,
            zoom: self.anime_pose_state.zoom,
            zoom_min: 0.4,
            zoom_max: 4.0,
            show_six_view_labels: false,
            actions,
        });

        self.anime_pose_state.active_card_id = card_id.clone();
        self.render_anime_pose_card_now(&card_id);
        open_desktop_floating_card_window(&card_id);
        Ok(card_id)
    }

    pub fn open_anime_pose_studio_modal(&mut self, card_id: Option<&str>) -> Result<(), String> {
        self.prepare_anime_pose_for_open();
        if let Some(cid) = card_id {
            if let Some(scene) = self.anime_pose_scenes.get(cid).cloned() {
                let locale = self.effective_locale_tag().to_string();
                self.anime_pose_state.active_card_id = cid.to_string();
                self.anime_pose_state.pose_id = scene.pose_id.clone();
                if let Some(custom) = scene.custom_pose {
                    self.anime_pose_host.current_pose = custom;
                } else {
                    self.anime_pose_host.current_pose =
                        misa_rin_creative::AnimeCustomPose::from_builtin(&scene.pose_id);
                }
                if !self.anime_pose_state.is_custom_pose {
                    self.anime_pose_state.pose_label =
                        crate::anime_pose_host::anime_pose_label_localized(&scene.pose_id, &locale);
                }
                self.anime_pose_state.camera_preset = scene.camera_preset;
                self.anime_pose_state.yaw_deg = scene.yaw_deg;
                self.anime_pose_state.pitch_deg = scene.pitch_deg;
                self.anime_pose_state.zoom = scene.zoom;
                self.anime_pose_state.fov_deg = scene.fov_deg;
                self.anime_pose_studio_base_distance = scene.base_distance;
                self.anime_pose_studio_target_y = scene.target_y;
                self.anime_pose_host
                    .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
            }
        }
        self.active_dialog = DialogKind::AnimePoseStudio;
        self.render_anime_pose_studio_now();
        Ok(())
    }

    pub fn anime_pose_set_pose(&mut self, pose_id: &str) {
        let pose = misa_rin_creative::find_builtin_pose(pose_id);
        let locale = self.effective_locale_tag().to_string();
        let label = crate::anime_pose_host::anime_pose_label_localized(pose.id, &locale);
        self.anime_pose_host.push_current_to_undo();
        self.anime_pose_host.current_pose =
            misa_rin_creative::AnimeCustomPose::from_builtin(pose.id);
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = false;
        self.anime_pose_state.pose_id = pose.id.to_string();
        self.anime_pose_state.pose_label = label;
        self.anime_pose_state.left_hand =
            crate::anime_pose_host::hand_state_from_preset(pose.default_left_hand);
        self.anime_pose_state.right_hand =
            crate::anime_pose_host::hand_state_from_preset(pose.default_right_hand);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_hand_preset(&mut self, side: &str, preset_id: &str) {
        let hand_st = crate::anime_pose_host::hand_state_from_preset(preset_id);
        let hand_pose = to_creative_hand_pose(&hand_st);
        self.anime_pose_host.push_current_to_undo();
        match side.trim().to_ascii_lowercase().as_str() {
            "left" | "l" => {
                self.anime_pose_state.left_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
            }
            "right" | "r" => {
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
            _ => {
                self.anime_pose_state.left_hand = hand_st.clone();
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
        }
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn anime_pose_set_hand_fingers(
        &mut self,
        side: &str,
        thumb_curl: f64,
        index_curl: f64,
        middle_curl: f64,
        ring_curl: f64,
        pinky_curl: f64,
        spread: f64,
        thumb_oppose: f64,
    ) {
        let hand_st = misa_rin_protocol::misarin::AnimeHandPoseState {
            preset_id: "custom".to_string(),
            thumb_curl: round_slider_2dp(thumb_curl.clamp(-0.25, 1.0)),
            index_curl: round_slider_2dp(index_curl.clamp(-0.25, 1.0)),
            middle_curl: round_slider_2dp(middle_curl.clamp(-0.25, 1.0)),
            ring_curl: round_slider_2dp(ring_curl.clamp(-0.25, 1.0)),
            pinky_curl: round_slider_2dp(pinky_curl.clamp(-0.25, 1.0)),
            spread: round_slider_2dp(spread.clamp(-0.5, 1.0)),
            thumb_oppose: round_slider_2dp(thumb_oppose.clamp(0.0, 1.0)),
        };
        let hand_pose = to_creative_hand_pose(&hand_st);
        match side.trim().to_ascii_lowercase().as_str() {
            "left" | "l" => {
                self.anime_pose_state.left_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
            }
            "right" | "r" => {
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
            _ => {
                self.anime_pose_state.left_hand = hand_st.clone();
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
        }
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_bust_preset(&mut self, preset_id: &str) {
        let bp = misa_rin_creative::find_builtin_bust_preset(preset_id);
        self.anime_pose_state.bust_preset = bp.id.to_string();
        self.anime_pose_state.bust_size =
            crate::anime_pose_host::round_slider_2dp(bp.bust_size as f64);
        self.anime_pose_state.bust_gravity =
            crate::anime_pose_host::round_slider_2dp(bp.bust_gravity as f64);
        self.anime_pose_state.bust_cleavage =
            crate::anime_pose_host::round_slider_2dp(bp.bust_cleavage as f64);
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_bust_params(
        &mut self,
        bust_size: f64,
        bust_gravity: f64,
        bust_cleavage: f64,
    ) {
        self.anime_pose_state.bust_preset = "custom".to_string();
        self.anime_pose_state.bust_size =
            crate::anime_pose_host::round_slider_2dp(bust_size.clamp(-1.0, 1.0));
        self.anime_pose_state.bust_gravity =
            crate::anime_pose_host::round_slider_2dp(bust_gravity.clamp(0.0, 1.0));
        self.anime_pose_state.bust_cleavage =
            crate::anime_pose_host::round_slider_2dp(bust_cleavage.clamp(-1.0, 1.0));
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_body_morph(&mut self, morph_id: &str, value: f64) {
        self.ensure_anime_pose_model();
        let key = morph_id.trim();
        if key.is_empty() {
            return;
        }
        if let Some(slot) = self
            .anime_pose_state
            .body_morphs
            .iter_mut()
            .find(|m| m.id == key)
        {
            slot.value = crate::anime_pose_host::round_slider_2dp(value.clamp(slot.min, slot.max));
        } else {
            // 允许插件/CLI 直接驱动 GLB 中任意已加载的自定义体型 Morph 键
            self.anime_pose_state.body_morphs.push(
                misa_rin_protocol::misarin::AnimeBodyMorphSlider {
                    id: key.to_string(),
                    label: key.to_string(),
                    min: -1.0,
                    max: 1.0,
                    value: crate::anime_pose_host::round_slider_2dp(value.clamp(-1.0, 1.0)),
                    default_value: 0.0,
                },
            );
        }
        self.anime_pose_state.has_extra_body_morphs = !self.anime_pose_state.body_morphs.is_empty();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_reset_body_shape(&mut self) {
        self.ensure_anime_pose_model();
        let bp = misa_rin_creative::find_builtin_bust_preset("standard");
        self.anime_pose_state.bust_preset = bp.id.to_string();
        self.anime_pose_state.bust_size =
            crate::anime_pose_host::round_slider_2dp(bp.bust_size as f64);
        self.anime_pose_state.bust_gravity =
            crate::anime_pose_host::round_slider_2dp(bp.bust_gravity as f64);
        self.anime_pose_state.bust_cleavage =
            crate::anime_pose_host::round_slider_2dp(bp.bust_cleavage as f64);
        for m in &mut self.anime_pose_state.body_morphs {
            m.value = crate::anime_pose_host::round_slider_2dp(m.default_value);
        }
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_card_next_pose(&mut self, card_id: &str) {
        let poses = misa_rin_creative::BUILTIN_ANIME_POSES;
        let cur_id = self
            .anime_pose_scenes
            .get(card_id)
            .map(|s| s.pose_id.clone())
            .unwrap_or_else(|| self.anime_pose_state.pose_id.clone());
        let cur_idx = poses.iter().position(|p| p.id == cur_id).unwrap_or(0);
        let next_pose = &poses[(cur_idx + 1) % poses.len()];
        let locale = self.effective_locale_tag().to_string();
        let label = crate::anime_pose_host::anime_pose_label_localized(next_pose.id, &locale);
        let next_custom = misa_rin_creative::AnimeCustomPose::from_builtin(next_pose.id);
        if let Some(scene) = self.anime_pose_scenes.get_mut(card_id) {
            scene.pose_id = next_pose.id.to_string();
            scene.custom_pose = Some(next_custom.clone());
        }
        if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
            card.subtitle = label.clone();
        }
        self.anime_pose_host.push_current_to_undo();
        self.anime_pose_host.current_pose = next_custom;
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = false;
        self.anime_pose_state.active_card_id = card_id.to_string();
        self.anime_pose_state.pose_id = next_pose.id.to_string();
        self.anime_pose_state.pose_label = label;
        self.anime_pose_state.left_hand =
            crate::anime_pose_host::hand_state_from_preset(next_pose.default_left_hand);
        self.anime_pose_state.right_hand =
            crate::anime_pose_host::hand_state_from_preset(next_pose.default_right_hand);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.render_anime_pose_card_now(card_id);
        if self.active_dialog == DialogKind::AnimePoseStudio {
            self.render_anime_pose_studio_now();
        }
    }

    pub fn anime_pose_card_reset_camera(&mut self, card_id: &str) {
        let preset = self
            .anime_pose_scenes
            .get(card_id)
            .map(|s| s.camera_preset.clone())
            .unwrap_or(AnimePoseCameraPreset::FrontFull);
        let (yaw, pitch, dist, ty, fov) = to_creative_camera_preset(&preset).default_camera();
        if let Some(scene) = self.anime_pose_scenes.get_mut(card_id) {
            scene.yaw_deg = yaw as f64;
            scene.pitch_deg = pitch as f64;
            scene.zoom = 1.0;
            scene.base_distance = dist as f64;
            scene.target_y = ty as f64;
            scene.fov_deg = fov as f64;
        }
        if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
            card.zoom = 1.0;
        }
        self.render_anime_pose_card_now(card_id);
    }

    pub fn anime_pose_set_camera_preset(&mut self, preset: AnimePoseCameraPreset) {
        let (yaw, pitch, dist, ty, fov) = to_creative_camera_preset(&preset).default_camera();
        self.anime_pose_state.camera_preset = preset.clone();
        self.anime_pose_state.yaw_deg = yaw as f64;
        self.anime_pose_state.pitch_deg = pitch as f64;
        self.anime_pose_state.zoom = 1.0;
        self.anime_pose_state.fov_deg = fov as f64;
        self.anime_pose_studio_base_distance = dist as f64;
        self.anime_pose_studio_target_y = ty as f64;

        let active_cid = self.anime_pose_state.active_card_id.clone();
        if let Some(scene) = self.anime_pose_scenes.get_mut(&active_cid) {
            scene.camera_preset = preset;
            scene.yaw_deg = yaw as f64;
            scene.pitch_deg = pitch as f64;
            scene.zoom = 1.0;
            scene.base_distance = dist as f64;
            scene.target_y = ty as f64;
            scene.fov_deg = fov as f64;
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == active_cid) {
                card.zoom = 1.0;
            }
        }
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_lighting_preset(&mut self, preset: AnimePoseLightingPreset) {
        self.anime_pose_state.lighting_preset = preset.clone();
        match preset {
            AnimePoseLightingPreset::Sun => {
                self.anime_pose_state.sun_time_label =
                    format_sun_time_label(self.anime_pose_state.sun_time_hours);
            }
            AnimePoseLightingPreset::Studio => {
                self.anime_pose_state.light_azimuth_deg = 36.0;
                self.anime_pose_state.light_elevation_deg = 26.0;
                self.anime_pose_state.rim_strength = 0.42;
                self.anime_pose_state.ambient_strength = 0.55;
            }
            AnimePoseLightingPreset::Backlight => {
                self.anime_pose_state.light_azimuth_deg = 0.0;
                self.anime_pose_state.light_elevation_deg = 22.0;
                self.anime_pose_state.rim_strength = 0.85;
                self.anime_pose_state.ambient_strength = 0.48;
            }
            AnimePoseLightingPreset::TopDrama => {
                self.anime_pose_state.light_azimuth_deg = 12.0;
                self.anime_pose_state.light_elevation_deg = 72.0;
                self.anime_pose_state.rim_strength = 0.36;
                self.anime_pose_state.ambient_strength = 0.35;
            }
            AnimePoseLightingPreset::Moonlight => {
                self.anime_pose_state.light_azimuth_deg = -42.0;
                self.anime_pose_state.light_elevation_deg = 38.0;
                self.anime_pose_state.rim_strength = 0.65;
                self.anime_pose_state.ambient_strength = 0.32;
            }
            AnimePoseLightingPreset::NeonDual => {
                self.anime_pose_state.light_azimuth_deg = 48.0;
                self.anime_pose_state.light_elevation_deg = 16.0;
                self.anime_pose_state.rim_strength = 0.78;
                self.anime_pose_state.ambient_strength = 0.40;
            }
        }
        self.render_anime_pose_studio_and_cards();
    }

    pub fn render_anime_pose_studio_now(&mut self) {
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let w = self.anime_pose_studio_viewport_w.clamp(128, 1200);
        let h = self.anime_pose_studio_viewport_h.clamp(128, 1200);
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            self.anime_pose_studio_target_y,
            false,
            false,
        );
        let (ref_overlay, gizmo_overlay) = self.anime_pose_host.build_studio_overlays(
            &self.anime_pose_state,
            self.anime_pose_studio_base_distance,
            self.anime_pose_studio_target_y,
            w,
            h,
        );
        self.anime_pose_studio_gen = self.anime_pose_studio_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            let ref_ov = ref_overlay
                .as_ref()
                .map(|(buf, rw, rh, op)| (buf.as_slice(), *rw, *rh, *op));
            let rgba = misa_rin_creative::render_anime_pose_studio_rgba(
                &asset,
                &params,
                w,
                h,
                ref_ov,
                gizmo_overlay.as_ref(),
            );
            self.anime_pose_state.studio_viewport_url =
                mem_images::put_rgba("vp3d/anime_pose_studio", &rgba, w, h);
            let rev = crate::native_bridge::publish_viewport3d_rgba(
                ANIME_POSE_STUDIO_VIEWPORT_ID,
                w,
                h,
                rgba,
            );
            self.anime_pose_state.studio_viewport_revision = rev as i64;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.anime_pose_worker.enqueue_studio(AnimePoseRenderJob {
                viewport_id: ANIME_POSE_STUDIO_VIEWPORT_ID.to_string(),
                card_id: None,
                asset,
                params,
                ref_overlay,
                gizmo_overlay,
                width: w,
                height: h,
                generation: self.anime_pose_studio_gen,
            });
        }
    }

    pub fn render_anime_pose_card_now(&mut self, card_id: &str) {
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let Some(scene) = self.anime_pose_scenes.get(card_id).cloned() else {
            return;
        };
        let w = scene.viewport_width.clamp(128, 960);
        let h = scene.viewport_height.clamp(128, 960);
        let params = render_params_for_card(&self.anime_pose_state, &scene);
        let vp_id = format!("anime_pose:card:{card_id}");
        let card_gen = {
            let entry = self
                .anime_pose_card_gens
                .entry(card_id.to_string())
                .or_insert(0);
            *entry = entry.wrapping_add(1);
            *entry
        };
        #[cfg(target_family = "wasm")]
        {
            let rgba = misa_rin_creative::render_anime_pose_rgba(&asset, &params, w, h);
            let slot = format!("vp3d/{vp_id}");
            let fallback = mem_images::put_rgba(&slot, &rgba, w, h);
            let rev = crate::native_bridge::publish_viewport3d_rgba(&vp_id, w, h, rgba);
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.viewport_revision = rev as i64;
                card.viewport_url = fallback;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.anime_pose_worker.enqueue_card(
                card_id.to_string(),
                AnimePoseRenderJob {
                    viewport_id: vp_id,
                    card_id: Some(card_id.to_string()),
                    asset,
                    params,
                    ref_overlay: None,
                    gizmo_overlay: None,
                    width: w,
                    height: h,
                    generation: card_gen,
                },
            );
        }
    }

    pub fn render_anime_pose_studio_and_cards(&mut self) {
        if self.active_dialog == DialogKind::AnimePoseStudio {
            self.render_anime_pose_studio_now();
        }
        let cids: Vec<String> = self.anime_pose_scenes.keys().cloned().collect();
        for cid in cids {
            self.render_anime_pose_card_now(&cid);
        }
    }

    fn resolve_anime_pose_bake_dimensions(&self) -> (u32, u32) {
        match self.anime_pose_state.bake_resolution {
            AnimePoseBakeResolution::Canvas => {
                let doc = self.active_doc();
                let w = doc.width.clamp(256, 2048);
                let h = doc.height.clamp(256, 2048);
                (w, h)
            }
            AnimePoseBakeResolution::Hd1080 => (1080, 1080),
            AnimePoseBakeResolution::Uhd2k => (2048, 2048),
        }
    }

    pub fn anime_pose_bake_insert_to_canvas(&mut self) -> Result<(), String> {
        self.ensure_anime_pose_model();
        if !self.anime_pose_host.is_loaded() {
            return Err("未加载二次元人偶模型，无法烘焙".to_string());
        }
        let (bw, bh) = self.resolve_anime_pose_bake_dimensions();
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            self.anime_pose_studio_target_y,
            self.anime_pose_state.bake_transparent_bg,
            true,
        );
        let rgba = self
            .anime_pose_host
            .render_rgba(&params, bw, bh)
            .ok_or_else(|| "二次元人偶渲染失败".to_string())?;

        let limit = self.prefs.history_limit;
        let locale = self.effective_locale_tag();
        let pose_label = self.anime_pose_state.pose_label.clone();
        let layer_name = crate::i18n::anime_pose_layer_name(locale, &pose_label);
        {
            let doc = self.active_doc_mut();
            doc.push_undo(limit as usize);
            let layer =
                make_layer_from_rgba(layer_name.clone(), &rgba, bw, bh, doc.width, doc.height);
            let new_id = layer.id.clone();
            doc.layers.push(layer);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
        }
        self.schedule_thumbnail_refresh();
        crate::native_bridge::bump_pixel_revision();
        crate::native_bridge::bump_revision();
        self.anime_pose_state.bake_status = crate::i18n::notice_baked_to_layer(locale, &layer_name);
        Ok(())
    }

    pub fn anime_pose_export_png(&mut self, path: &str) -> Result<(), String> {
        self.ensure_anime_pose_model();
        if !self.anime_pose_host.is_loaded() {
            return Err("未加载二次元人偶模型，无法导出".to_string());
        }
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("导出路径不能为空".to_string());
        }
        let (bw, bh) = self.resolve_anime_pose_bake_dimensions();
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            self.anime_pose_studio_target_y,
            self.anime_pose_state.bake_transparent_bg,
            true,
        );
        let rgba = self
            .anime_pose_host
            .render_rgba(&params, bw, bh)
            .ok_or_else(|| "二次元人偶渲染失败".to_string())?;
        let png = encode_png_rgba(&rgba, bw, bh).map_err(|e| e.to_string())?;
        file_io::write_bytes(trimmed, &png).map_err(|e| e.message)?;
        self.anime_pose_state.bake_status = format!("已导出 PNG ({bw}×{bh})");
        Ok(())
    }

    // =========================================================================
    // Anime Pose IK/FK Gizmo、64 步 Undo/Redo、快捷联动宏、自定义姿势与参考图识姿
    // =========================================================================

    pub(crate) fn host3d_anime_pose_viewport_pointer(
        &mut self,
        phase: u32,
        u: f64,
        v: f64,
        button: u32,
        _modifiers: u32,
    ) -> bool {
        if phase == 0 && button != 0 {
            return false;
        }
        self.ensure_anime_pose_model();
        let w = self.anime_pose_studio_viewport_w.clamp(128, 1200);
        let h = self.anime_pose_studio_viewport_h.clamp(128, 1200);
        let locale = self.effective_locale_tag().to_string();
        let (consumed, committed) = self.anime_pose_host.handle_studio_pointer(
            &mut self.anime_pose_state,
            self.anime_pose_studio_base_distance,
            self.anime_pose_studio_target_y,
            w,
            h,
            phase,
            u,
            v,
            &locale,
        );
        if consumed || committed {
            if committed {
                self.sync_active_anime_pose_card_pose();
                self.render_anime_pose_studio_and_cards();
            } else {
                self.render_anime_pose_studio_now();
            }
        }
        consumed
    }

    pub fn anime_pose_set_gizmo_options(
        &mut self,
        show_gizmo: bool,
        pin_feet: bool,
        symmetry_mode: bool,
    ) {
        let was_pinned = self.anime_pose_host.interactive.pin_feet;
        self.anime_pose_host.interactive.show_gizmo = show_gizmo;
        self.anime_pose_host.interactive.pin_feet = pin_feet;
        self.anime_pose_host.interactive.symmetry_mode = symmetry_mode;
        if !show_gizmo {
            self.anime_pose_host.interactive.clear_drag();
        }
        if pin_feet && !was_pinned {
            self.ensure_anime_pose_model();
            self.apply_anime_pose_auto_ground_if_pinned();
        }
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.render_anime_pose_studio_now();
    }

    pub fn anime_pose_select_bone(&mut self, bone_index: i64) {
        self.anime_pose_host.interactive.selected_bone =
            if (0..misa_rin_creative::ANIME_BONE_DOF_SPECS.len() as i64).contains(&bone_index) {
                Some(bone_index as usize)
            } else {
                None
            };
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.render_anime_pose_studio_now();
    }

    pub fn anime_pose_set_selected_bone_axis(&mut self, axis: i64, deg: f64) {
        if !deg.is_finite() || !(0..=2).contains(&axis) {
            return;
        }
        let Some(sel) = self
            .anime_pose_host
            .interactive
            .selected_bone
            .filter(|&i| i < misa_rin_creative::ANIME_BONE_DOF_SPECS.len())
        else {
            return;
        };
        let spec = &misa_rin_creative::ANIME_BONE_DOF_SPECS[sel];
        let ax = axis as usize;
        if !spec.active_axes[ax] {
            return;
        }
        let mut eulers = self.anime_pose_host.current_pose.bone_eulers[sel];
        eulers[ax] = deg as f32;
        let clamped = misa_rin_creative::clamp_anatomical_bone_degs(spec.name, eulers);
        self.anime_pose_host.current_pose.bone_eulers[sel] = clamped;
        if self.anime_pose_host.interactive.symmetry_mode {
            misa_rin_creative::sync_symmetric_bone(&mut self.anime_pose_host.current_pose, sel);
        }
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_selected_limb_pole(&mut self, pole_deg: f64) {
        if !pole_deg.is_finite() {
            return;
        }
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let Some(sel) = self.anime_pose_host.interactive.selected_bone else {
            return;
        };
        let Some(limb) = misa_rin_creative::AnimeLimbKind::from_bone_index(sel) else {
            return;
        };
        misa_rin_creative::set_limb_pole_angle_deg(
            &asset,
            &mut self.anime_pose_host.current_pose,
            limb,
            pole_deg.clamp(-120.0, 120.0) as f32,
        );
        if self.anime_pose_host.interactive.symmetry_mode {
            let bones: [usize; 3] = match limb {
                misa_rin_creative::AnimeLimbKind::LeftArm => [6, 7, 8],
                misa_rin_creative::AnimeLimbKind::RightArm => [10, 11, 12],
                misa_rin_creative::AnimeLimbKind::LeftLeg => [13, 14, 15],
                misa_rin_creative::AnimeLimbKind::RightLeg => [16, 17, 18],
            };
            for bi in bones {
                misa_rin_creative::sync_symmetric_bone(&mut self.anime_pose_host.current_pose, bi);
            }
        }
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_undo(&mut self) {
        if !self.anime_pose_host.undo_pose() {
            return;
        }
        self.anime_pose_state.macro_contrapposto = 0.0;
        self.anime_pose_state.macro_torso_arch = 0.0;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_redo(&mut self) {
        if !self.anime_pose_host.redo_pose() {
            return;
        }
        self.anime_pose_state.macro_contrapposto = 0.0;
        self.anime_pose_state.macro_torso_arch = 0.0;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_look_at_camera(&mut self) {
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            self.anime_pose_studio_target_y,
            false,
            false,
        );
        let aspect = (self.anime_pose_studio_viewport_w.max(1) as f32)
            / (self.anime_pose_studio_viewport_h.max(1) as f32);
        let (cam_pos, _, _) = misa_rin_creative::AnimePoseAsset::camera_matrices(&params, aspect);
        self.anime_pose_host.push_current_to_undo();
        misa_rin_creative::apply_look_at_camera(
            &asset,
            &mut self.anime_pose_host.current_pose,
            cam_pos,
        );
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_flip_horizontal(&mut self) {
        self.anime_pose_host.push_current_to_undo();
        misa_rin_creative::flip_pose_left_right(&mut self.anime_pose_host.current_pose);
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_mirror_side(&mut self, left_to_right: bool) {
        self.anime_pose_host.push_current_to_undo();
        misa_rin_creative::mirror_pose_side(&mut self.anime_pose_host.current_pose, left_to_right);
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_reset_part(&mut self, part: &str) {
        self.anime_pose_host.push_current_to_undo();
        match part.trim().to_ascii_lowercase().as_str() {
            "selected" => {
                if let Some(sel) = self
                    .anime_pose_host
                    .interactive
                    .selected_bone
                    .filter(|&i| i < misa_rin_creative::ANIME_BONE_DOF_SPECS.len())
                {
                    self.anime_pose_host.current_pose.bone_eulers[sel] = [0.0, 0.0, 0.0];
                    if sel == 0 {
                        self.anime_pose_host.current_pose.hips_offset = [0.0, 0.0, 0.0];
                    }
                    if self.anime_pose_host.interactive.symmetry_mode {
                        misa_rin_creative::sync_symmetric_bone(
                            &mut self.anime_pose_host.current_pose,
                            sel,
                        );
                    }
                }
            }
            "torso" | "torso_head" | "head" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::TorsoHead,
                );
            }
            "left_arm" | "leftarm" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::LeftArm,
                );
            }
            "right_arm" | "rightarm" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::RightArm,
                );
            }
            "legs" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::Legs,
                );
            }
            _ => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::All,
                );
                self.anime_pose_state.is_custom_pose = true;
            }
        }
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    fn recompute_anime_pose_from_macros(&mut self) {
        let Some(base) = self.anime_pose_host.macro_base_pose.clone() else {
            return;
        };
        let mut tmp = base.clone();
        misa_rin_creative::apply_contrapposto(
            &mut tmp,
            &base,
            (self.anime_pose_state.macro_contrapposto / 100.0) as f32,
        );
        let mut out = tmp.clone();
        misa_rin_creative::apply_torso_arch(
            &mut out,
            &tmp,
            (self.anime_pose_state.macro_torso_arch / 100.0) as f32,
        );
        self.anime_pose_host.current_pose = out;
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_macro_contrapposto(&mut self, val: f64) {
        if !val.is_finite() {
            return;
        }
        if self.anime_pose_host.macro_base_pose.is_none() {
            self.anime_pose_host.push_current_to_undo();
            self.anime_pose_host.macro_base_pose = Some(self.anime_pose_host.current_pose.clone());
        }
        self.anime_pose_state.macro_contrapposto = round_deg_1dp(val.clamp(-100.0, 100.0));
        self.recompute_anime_pose_from_macros();
    }

    pub fn anime_pose_set_macro_torso_arch(&mut self, val: f64) {
        if !val.is_finite() {
            return;
        }
        if self.anime_pose_host.macro_base_pose.is_none() {
            self.anime_pose_host.push_current_to_undo();
            self.anime_pose_host.macro_base_pose = Some(self.anime_pose_host.current_pose.clone());
        }
        self.anime_pose_state.macro_torso_arch = round_deg_1dp(val.clamp(-100.0, 100.0));
        self.recompute_anime_pose_from_macros();
    }

    pub fn anime_pose_save_custom_pose(&mut self, name: &str) -> Result<(), String> {
        let saved = self.anime_pose_host.save_custom_pose(name)?;
        self.anime_pose_state.pose_id = saved.id;
        self.anime_pose_state.pose_label = saved.name;
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        Ok(())
    }

    pub fn anime_pose_apply_custom_pose(&mut self, id: &str) -> Result<(), String> {
        let saved = self
            .anime_pose_host
            .find_custom_pose(id)
            .cloned()
            .ok_or_else(|| format!("未找到自定义姿势: {id}"))?;
        self.anime_pose_host.push_current_to_undo();
        self.anime_pose_host.current_pose = saved.pose;
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        self.anime_pose_state.pose_id = saved.id;
        self.anime_pose_state.pose_label = saved.name;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
        Ok(())
    }

    pub fn anime_pose_delete_custom_pose(&mut self, id: &str) -> Result<(), String> {
        self.anime_pose_host.delete_custom_pose(id)?;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        Ok(())
    }

    pub fn anime_pose_download_pose_model(&mut self) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
            Err("Web 端暂不支持自动下载本地识姿模型".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            if self.anime_pose_state.downloading_pose_model {
                return Ok(());
            }
            let models_dir = self
                .anime_pose_host
                .models_dir()
                .ok_or_else(|| "模型目录尚未初始化".to_string())?
                .to_path_buf();
            self.anime_pose_state.downloading_pose_model = true;
            self.anime_pose_state.download_pose_progress = 0.0;
            self.anime_pose_state.download_pose_progress_pct = 0;
            self.anime_pose_state.photo_status =
                "正在下载 pose_landmarker_full.task...".to_string();
            let progress_atomic = Arc::clone(&self.anime_pose_dl_progress);
            progress_atomic.store(0, Ordering::Release);
            let (tx, rx) = std::sync::mpsc::channel();
            self.anime_pose_dl_rx = Some(rx);

            std::thread::Builder::new()
                .name("misarin-anime-pose-dl".into())
                .spawn(move || {
                    let res =
                        crate::anime_pose_host::download_pose_model_to_dir(&models_dir, |prog| {
                            let scaled = (prog.clamp(0.0, 1.0) * 10000.0).round() as u32;
                            progress_atomic.store(scaled, Ordering::Release);
                            crate::native_bridge::wake_ui();
                        });
                    let _ = tx.send(res);
                    crate::native_bridge::wake_ui();
                })
                .map_err(|e| format!("启动识姿模型下载线程失败: {e}"))?;
            Ok(())
        }
    }

    pub fn anime_pose_import_pose_model(&mut self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("模型文件路径不能为空".to_string());
        }
        let bytes = file_io::read_bytes(trimmed).map_err(|e| e.message)?;
        self.anime_pose_host.import_pose_model_bytes(&bytes)?;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.anime_pose_state.photo_status = "已导入 pose_landmarker_full.task".to_string();
        Ok(())
    }

    pub fn anime_pose_fit_photo_path(&mut self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("参考图路径不能为空".to_string());
        }
        let bytes = file_io::read_bytes(trimmed).map_err(|e| e.message)?;
        let decoded = misa_rin_formats::export::decode_bitmap_or_svg(&bytes, Some(1280))
            .map_err(|e| e.to_string())?;
        self.spawn_anime_pose_photo_fit(decoded.rgba, decoded.width, decoded.height)
    }

    pub fn anime_pose_fit_photo_clipboard(&mut self) -> Result<(), String> {
        if let Ok(Some(bytes)) = bern::platform::read_clipboard_image() {
            if let Ok(decoded) = misa_rin_formats::export::decode_bitmap_or_svg(&bytes, Some(1280))
            {
                return self.spawn_anime_pose_photo_fit(
                    decoded.rgba,
                    decoded.width,
                    decoded.height,
                );
            }
        }
        if let Some(clip) = self.clipboard.clone() {
            let mut rgba = Vec::with_capacity(clip.pixels.len() * 4);
            for &px in &clip.pixels {
                rgba.push(((px >> 16) & 0xff) as u8);
                rgba.push(((px >> 8) & 0xff) as u8);
                rgba.push((px & 0xff) as u8);
                rgba.push(((px >> 24) & 0xff) as u8);
            }
            return self.spawn_anime_pose_photo_fit(rgba, clip.width, clip.height);
        }
        Err("剪贴板中未检测到图片".to_string())
    }

    fn spawn_anime_pose_photo_fit(
        &mut self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let rgba_arc = Arc::new(rgba);
        self.anime_pose_host.ref_image = Some((Arc::clone(&rgba_arc), width, height));
        self.anime_pose_state.has_ref_image = true;

        #[cfg(target_family = "wasm")]
        {
            self.render_anime_pose_studio_now();
            Err("Web 端暂不支持本地参考图识姿推理".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.ensure_anime_pose_model();
            let asset = self
                .anime_pose_host
                .asset()
                .ok_or_else(|| "未加载二次元人偶模型".to_string())?;
            let (pose_engine, hand_engine) =
                match self.anime_pose_host.load_or_get_pose_and_hand_engines() {
                    Ok(pair) => pair,
                    Err(err) => {
                        self.anime_pose_state.photo_status = err.clone();
                        self.render_anime_pose_studio_now();
                        return Err(err);
                    }
                };
            let align_camera = self.anime_pose_state.photo_align_camera;
            self.anime_pose_state.photo_fitting = true;
            self.anime_pose_state.photo_status = if hand_engine.is_some() {
                "正在识别全身与双手姿态...".to_string()
            } else {
                "正在识别全身姿态...".to_string()
            };
            self.render_anime_pose_studio_now();
            let (tx, rx) = std::sync::mpsc::channel();
            self.anime_pose_photo_rx = Some(rx);
            std::thread::Builder::new()
                .name("misarin-anime-pose-photo".into())
                .spawn(move || {
                    let res = pose_engine.detect_and_fit_rgba(
                        &rgba_arc,
                        width,
                        height,
                        &asset,
                        align_camera,
                        hand_engine.as_deref(),
                    );
                    let _ = tx.send(res);
                    crate::native_bridge::wake_ui();
                })
                .map_err(|e| format!("启动识姿线程失败: {e}"))?;
            Ok(())
        }
    }

    pub fn anime_pose_set_photo_options(
        &mut self,
        align_camera: bool,
        show_ref_overlay: bool,
        ref_overlay_opacity: f64,
    ) {
        self.anime_pose_state.photo_align_camera = align_camera;
        self.anime_pose_state.show_ref_overlay = show_ref_overlay;
        if ref_overlay_opacity.is_finite() {
            self.anime_pose_state.ref_overlay_opacity =
                round_slider_2dp(ref_overlay_opacity.clamp(0.05, 0.85));
        }
        self.render_anime_pose_studio_now();
    }

    pub fn anime_pose_clear_ref_image(&mut self) {
        self.anime_pose_host.ref_image = None;
        self.anime_pose_state.has_ref_image = false;
        self.anime_pose_state.photo_status.clear();
        self.render_anime_pose_studio_now();
    }

    /// 在 `MisaRinEngine::wake()` 中调用：轮询二次元人偶识姿模型下载与后台识姿结果。
    pub fn poll_anime_pose_background_tasks(&mut self) -> bool {
        #[allow(unused_mut)]
        let mut changed = false;

        #[cfg(not(target_family = "wasm"))]
        {
            if self.anime_pose_state.downloading_pose_model {
                let prog = (self.anime_pose_dl_progress.load(Ordering::Acquire) as f64 / 10000.0)
                    .clamp(0.0, 1.0);
                let pct = (prog * 100.0).round() as i64;
                if (prog - self.anime_pose_state.download_pose_progress).abs() >= 0.01
                    || pct != self.anime_pose_state.download_pose_progress_pct
                {
                    self.anime_pose_state.download_pose_progress = round_slider_2dp(prog);
                    self.anime_pose_state.download_pose_progress_pct = pct;
                    changed = true;
                }
            }
            let dl_done = self
                .anime_pose_dl_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            if let Some(res) = dl_done {
                self.anime_pose_dl_rx = None;
                self.anime_pose_state.downloading_pose_model = false;
                let locale = self.effective_locale_tag().to_string();
                match res {
                    Ok(_) => {
                        self.anime_pose_state.download_pose_progress = 1.0;
                        self.anime_pose_state.download_pose_progress_pct = 100;
                        self.anime_pose_host
                            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
                        self.anime_pose_state.photo_status = "识姿模型已就绪".to_string();
                    }
                    Err(err) => {
                        self.anime_pose_state.photo_status = err;
                    }
                }
                changed = true;
            }

            let photo_done = self
                .anime_pose_photo_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            if let Some(res) = photo_done {
                self.anime_pose_photo_rx = None;
                self.anime_pose_state.photo_fitting = false;
                let locale = self.effective_locale_tag().to_string();
                let is_en = crate::i18n::Locale::from_tag(&locale) == crate::i18n::Locale::En;
                match res {
                    Ok(fit) => {
                        self.anime_pose_host.push_current_to_undo();
                        self.anime_pose_host.current_pose = fit.pose;
                        self.anime_pose_host.current_pose.clamp_all();
                        self.apply_anime_pose_auto_ground_if_pinned();
                        self.anime_pose_host
                            .reset_macro_sliders(&mut self.anime_pose_state);
                        self.anime_pose_state.is_custom_pose = true;
                        self.anime_pose_state.pose_id = "custom_photo".to_string();
                        self.anime_pose_state.pose_label = if is_en {
                            "Photo Pose".to_string()
                        } else {
                            "参考图识姿".to_string()
                        };
                        if self.anime_pose_state.photo_align_camera {
                            self.anime_pose_state.yaw_deg =
                                round_deg_1dp(fit.suggested_camera_yaw_deg as f64);
                            self.anime_pose_state.pitch_deg = round_deg_1dp(
                                (fit.suggested_camera_pitch_deg as f64).clamp(-76.0, 76.0),
                            );
                        }
                        self.anime_pose_host
                            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
                        self.sync_active_anime_pose_card_pose();
                        let score_pct = (fit.score.clamp(0.0, 1.0) * 100.0).round() as i64;
                        self.anime_pose_state.photo_status = if fit.fitted_hands_count > 0 {
                            format!(
                                "已拟合全身与 {} 只手 ({score_pct}%)",
                                fit.fitted_hands_count
                            )
                        } else {
                            format!("已拟合全身姿态 ({score_pct}%)")
                        };
                        self.render_anime_pose_studio_and_cards();
                    }
                    Err(err) => {
                        self.anime_pose_state.photo_status = format!("识姿失败: {err}");
                    }
                }
                changed = true;
            }
        }

        changed
    }
}

// =============================================================================
// Asset Discovery & Conversion Helpers
// =============================================================================

/// Returns `true` for internal/hidden system font families that should not be
/// exposed in user font pickers or selected as the default text font (for example
/// macOS dot-prefixed private system fonts like `.ADT Slab Numeric` / `.SF NS`,
/// or `LastResort`).
pub fn is_hidden_system_font_family(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(lower.as_str(), "lastresort" | "last resort")
}

/// Picks a sensible default UI/CJK-capable text font from the discovered list
/// instead of blindly taking the lexicographically first system family.
pub fn pick_default_text_font(available: &[String]) -> String {
    #[cfg(target_os = "macos")]
    const PREFERRED: &[&str] = &[
        "PingFang SC",
        "Hiragino Sans GB",
        "STHeiti",
        "Songti SC",
        "Helvetica Neue",
        "Helvetica",
        "Arial",
    ];
    #[cfg(target_os = "windows")]
    const PREFERRED: &[&str] = &[
        "Microsoft YaHei",
        "Microsoft YaHei UI",
        "SimHei",
        "Segoe UI",
        "Arial",
    ];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    const PREFERRED: &[&str] = &[
        "Noto Sans CJK SC",
        "Source Han Sans SC",
        "WenQuanYi Micro Hei",
        "PingFang SC",
        "Noto Sans",
        "DejaVu Sans",
        "Liberation Sans",
        "Arial",
    ];

    for pref in PREFERRED {
        if let Some(found) = available
            .iter()
            .find(|name| name.eq_ignore_ascii_case(pref))
        {
            return found.clone();
        }
    }
    available.first().cloned().unwrap_or_default()
}

pub fn discover_system_fonts(
    text_engine: &mut TextEngine,
) -> (Vec<String>, HashMap<String, PathBuf>) {
    merge_system_fonts(
        text_engine,
        bern::platform::system_fonts().unwrap_or_default(),
    )
}

fn merge_system_fonts(
    text_engine: &mut TextEngine,
    platform_fonts: Vec<bern::platform::SystemFont>,
) -> (Vec<String>, HashMap<String, PathBuf>) {
    let mut by_key: BTreeMap<String, String> = BTreeMap::new();
    let mut font_paths: HashMap<String, PathBuf> = HashMap::new();
    let mut fontdb_lower = std::collections::HashSet::new();

    for family in text_engine.available_families() {
        let trimmed = family.trim();
        if is_hidden_system_font_family(trimmed) {
            continue;
        }
        let key = trimmed.to_lowercase();
        fontdb_lower.insert(key.clone());
        by_key.entry(key).or_insert_with(|| trimmed.to_string());
    }

    let mut loaded_extra = 0usize;
    let extras = platform_fonts.into_iter().filter_map(|sf| {
        let trimmed = sf.family.trim();
        if is_hidden_system_font_family(trimmed) {
            return None;
        }
        let key = trimmed.to_lowercase();
        by_key
            .entry(key.clone())
            .or_insert_with(|| trimmed.to_string());
        if let Some(raw_path) = sf.path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            let pb = PathBuf::from(raw_path);
            let should_store = !font_paths.contains_key(&key) || pb.is_file();
            if should_store {
                font_paths.insert(trimmed.to_string(), pb.clone());
                font_paths.insert(key.clone(), pb.clone());
            }
            if !fontdb_lower.contains(&key) && loaded_extra < 64 && pb.is_file() {
                if let Ok(bytes) = std::fs::read(&pb) {
                    fontdb_lower.insert(key);
                    loaded_extra += 1;
                    return Some(bytes);
                }
            }
        }
        None
    });
    text_engine.add_font_batch(extras);

    (by_key.into_values().collect(), font_paths)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn merge_font_aliases_keeps_names_and_paths_after_unreadable_files() {
    let mut engine = TextEngine::new_empty();
    let actual = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let missing = actual.join("missing.ttf");
    let entry = |name: &str, path: &Path| bern::platform::SystemFont {
        family: name.into(),
        path: Some(path.display().to_string()),
    };
    let (families, paths) = merge_system_fonts(
        &mut engine,
        vec![
            entry(".Hidden", &actual),
            entry(" First ", &missing),
            entry("First", &actual),
            entry("first", &missing),
            entry("Second", &actual),
            entry("Third", &missing),
        ],
    );
    assert_eq!(families, ["First", "Second", "Third"]);
    assert_eq!(paths["First"], actual);
    assert_eq!(paths["first"], actual);
    assert_eq!(paths["second"], actual);
    assert_eq!(paths["third"], missing);
    assert!(!paths.contains_key(".Hidden"));
    assert!(engine.available_families().is_empty());
}

pub fn discover_assets_dir() -> PathBuf {
    #[cfg(not(target_family = "wasm"))]
    if let Some(root) = Resources::host().root() {
        let bundled = root.join("assets");
        if bundled.is_dir() {
            return bundled;
        }
    }
    let manifest_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("assets"));
    if let Some(ref p) = manifest_root {
        if p.is_dir() {
            return p.clone();
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("assets"),
                dir.join("../Resources/assets"),
                dir.join("../../assets"),
            ] {
                if candidate.is_dir() {
                    return candidate;
                }
            }
        }
    }
    PathBuf::from("assets")
}

/// Build the 1:1 MisaRin1 floating card header actions for a Minecraft Bedrock 3D card.
pub fn build_bedrock_card_actions(
    model_kind: &BedrockModelKind,
    view_mode: &BedrockViewMode,
) -> Vec<FloatingCardActionState> {
    let locale = bern::platform::ui_language();
    build_bedrock_card_actions_localized(model_kind, view_mode, &locale)
}

pub fn build_bedrock_card_actions_localized(
    model_kind: &BedrockModelKind,
    view_mode: &BedrockViewMode,
    locale_tag: &str,
) -> Vec<FloatingCardActionState> {
    let is_cube = *model_kind == BedrockModelKind::Cube;
    let mut actions = Vec::with_capacity(6);
    if !is_cube {
        actions.push(FloatingCardActionState {
            id: "actions".to_string(),
            label: crate::i18n::floating_card_action_label("actions", "Actions", locale_tag),
            icon: "figure.walk".to_string(),
            active: false,
            enabled: true,
        });
    }
    actions.push(FloatingCardActionState {
        id: "refresh_texture".to_string(),
        label: crate::i18n::floating_card_action_label(
            "refresh_texture",
            "Refresh Texture",
            locale_tag,
        ),
        icon: "arrow.clockwise".to_string(),
        active: false,
        enabled: true,
    });
    actions.push(FloatingCardActionState {
        id: "reset_camera".to_string(),
        label: crate::i18n::floating_card_action_label("reset_camera", "Reset Camera", locale_tag),
        icon: "viewfinder".to_string(),
        active: false,
        enabled: true,
    });
    actions.push(FloatingCardActionState {
        id: "bake".to_string(),
        label: crate::i18n::floating_card_action_label("bake", "Bake", locale_tag),
        icon: "camera".to_string(),
        active: false,
        enabled: true,
    });
    actions.push(FloatingCardActionState {
        id: "toggle_six_view".to_string(),
        label: crate::i18n::floating_card_action_label("toggle_six_view", "Six Views", locale_tag),
        icon: "square.grid.2x2".to_string(),
        active: *view_mode == BedrockViewMode::SixView,
        enabled: !is_cube,
    });
    actions.push(FloatingCardActionState {
        id: "close".to_string(),
        label: crate::i18n::floating_card_action_label("close", "Close", locale_tag),
        icon: "xmark".to_string(),
        active: false,
        enabled: true,
    });
    actions
}

/// Parse JSON array of `FloatingCardActionState` passed from JS plugins via `bern.cli`.
pub fn parse_floating_card_actions_json(raw: &str) -> Vec<FloatingCardActionState> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| {
            let obj = v.as_object()?;
            let id = obj.get("id")?.as_str()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            Some(FloatingCardActionState {
                id,
                label: obj
                    .get("label")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                icon: obj
                    .get("icon")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                active: obj.get("active").and_then(|x| x.as_bool()).unwrap_or(false),
                enabled: obj.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true),
            })
        })
        .collect()
}

/// Parse JSON array of `PluginModalFieldState` passed from JS plugins via `bern.cli`.
pub fn parse_plugin_modal_fields_json(raw: &str) -> Vec<PluginModalFieldState> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| {
            let obj = v.as_object()?;
            let id = obj.get("id")?.as_str()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            let kind = match obj
                .get("kind")
                .and_then(|x| x.as_str())
                .unwrap_or("text")
                .to_ascii_lowercase()
                .as_str()
            {
                "heading" => PluginModalFieldKind::Heading,
                "slider" => PluginModalFieldKind::Slider,
                "toggle" => PluginModalFieldKind::Toggle,
                "select" => PluginModalFieldKind::Select,
                "button" => PluginModalFieldKind::Button,
                _ => PluginModalFieldKind::Text,
            };
            let options = obj
                .get("options")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Some(PluginModalFieldState {
                id,
                kind,
                label: obj
                    .get("label")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                value_text: obj
                    .get("value_text")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                value_num: obj.get("value_num").and_then(|x| x.as_f64()).unwrap_or(0.0),
                min_num: obj.get("min_num").and_then(|x| x.as_f64()).unwrap_or(0.0),
                max_num: obj.get("max_num").and_then(|x| x.as_f64()).unwrap_or(100.0),
                value_bool: obj
                    .get("value_bool")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                options,
            })
        })
        .collect()
}

pub struct ResolvedBrushTip {
    pub custom_mask: (u32, u32, Vec<u8>),
    pub rgba_tip: Option<(u32, u32, Vec<u32>)>,
    pub extra_masks: Vec<(u32, u32, Vec<u8>)>,
    pub frame_selection_mode: u32,
}

fn encode_base64_standard(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(not(target_family = "wasm"))]
fn scan_external_brush_dir_resources(dir: &Path, resources: &mut PresetExternalResources) {
    let brushes_dir = dir.join("brushes");
    if let Ok(entries) = std::fs::read_dir(&brushes_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), std::fs::read(&p))
                {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".gbr")
                        || lower.ends_with(".gih")
                        || lower.ends_with(".png")
                        || lower.ends_with(".svg")
                    {
                        resources.insert_brush(name, bytes);
                    }
                }
            }
        }
    }
    let patterns_dir = dir.join("patterns");
    if let Ok(entries) = std::fs::read_dir(&patterns_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), std::fs::read(&p))
                {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".pat")
                        || lower.ends_with(".png")
                        || lower.ends_with(".jpg")
                        || lower.ends_with(".jpeg")
                        || lower.ends_with(".bmp")
                        || lower.ends_with(".webp")
                    {
                        resources.insert_pattern(name, bytes);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn scan_external_bundle_resources(bundle_path: &Path, resources: &mut PresetExternalResources) {
    use std::io::Read;
    let Ok(bytes) = std::fs::read(bundle_path) else {
        return;
    };
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(&bytes)) else {
        return;
    };
    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let lower = name.to_ascii_lowercase();
        let is_brush = lower.starts_with("brushes/")
            && (lower.ends_with(".gbr")
                || lower.ends_with(".gih")
                || lower.ends_with(".png")
                || lower.ends_with(".svg"));
        let is_pat = lower.starts_with("patterns/")
            && (lower.ends_with(".pat")
                || lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".bmp")
                || lower.ends_with(".webp"));
        if !is_brush && !is_pat {
            continue;
        }
        let mut data = Vec::new();
        if entry.read_to_end(&mut data).is_ok() {
            if is_brush {
                resources.insert_brush(&name, data);
            } else {
                resources.insert_pattern(&name, data);
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub fn env_external_brush_resources() -> &'static PresetExternalResources {
    static ENV_BRUSH_RES: OnceLock<PresetExternalResources> = OnceLock::new();
    ENV_BRUSH_RES.get_or_init(|| {
        let mut res = PresetExternalResources::new();
        if let Ok(raw_root) = std::env::var("MISARIN_EXTERNAL_BRUSH_PACKS_DIR") {
            let trimmed = raw_root.trim();
            if !trimmed.is_empty() {
                let root = Path::new(trimmed);
                if root.is_dir() {
                    scan_external_brush_dir_resources(root, &mut res);
                    let bundles_dir = root.join("bundles");
                    if let Ok(entries) = std::fs::read_dir(&bundles_dir) {
                        let mut paths: Vec<PathBuf> = entries
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| {
                                p.is_file()
                                    && p.extension()
                                        .and_then(|e| e.to_str())
                                        .is_some_and(|e| e.eq_ignore_ascii_case("bundle"))
                            })
                            .collect();
                        paths.sort();
                        for bp in paths {
                            scan_external_bundle_resources(&bp, &mut res);
                        }
                    }
                }
            }
        }
        res
    })
}

/// Collect external brush tips (`brushes/`) and patterns (`patterns/`) around `source_path`
/// (same directory, parent directory, and optional `MISARIN_EXTERNAL_BRUSH_PACKS_DIR`).
pub fn collect_external_brush_resources_for_path(
    source_path: Option<&Path>,
) -> PresetExternalResources {
    let mut res = PresetExternalResources::new();
    #[cfg(not(target_family = "wasm"))]
    {
        if let Some(p) = source_path {
            let base_dir = if p.is_dir() {
                p
            } else {
                p.parent().unwrap_or(p)
            };
            scan_external_brush_dir_resources(base_dir, &mut res);
            if let Some(parent) = base_dir.parent() {
                scan_external_brush_dir_resources(parent, &mut res);
            }
        }
        res.merge_from(env_external_brush_resources());
    }
    #[cfg(target_family = "wasm")]
    let _ = source_path;
    res
}

#[cfg(not(target_family = "wasm"))]
fn collect_upload_dir_files(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_upload_dir_files(root, &path, out);
        } else if path.is_file() {
            if let (Ok(rel), Ok(bytes)) = (path.strip_prefix(root), std::fs::read(&path)) {
                out.push((rel.to_string_lossy().replace('\\', "/"), bytes));
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn collect_companion_brush_resources(
    parent_dir: &Path,
    kpp_bytes: &[u8],
    pack_files: &mut BTreeMap<String, Vec<u8>>,
) {
    let mut dirs_to_check = vec![parent_dir.to_path_buf()];
    if let Some(gp) = parent_dir.parent() {
        dirs_to_check.push(gp.to_path_buf());
    }
    let kpp_text = String::from_utf8_lossy(kpp_bytes);
    for base in dirs_to_check {
        for (sub, exts) in [
            ("brushes", &[".gbr", ".gih", ".png", ".svg"][..]),
            (
                "patterns",
                &[".pat", ".png", ".jpg", ".jpeg", ".bmp", ".webp"][..],
            ),
        ] {
            let dir = base.join(sub);
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            let include_all = files.len() <= 16;
            for p in files {
                let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                if !exts.iter().any(|e| lower.ends_with(e)) {
                    continue;
                }
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if !include_all
                    && !kpp_text.contains(name)
                    && (stem.is_empty() || !kpp_text.contains(stem))
                {
                    continue;
                }
                let key = format!("{sub}/{name}");
                if !pack_files.contains_key(&key) {
                    if let Ok(data) = std::fs::read(&p) {
                        pack_files.insert(key, data);
                    }
                }
            }
        }
    }
}

pub fn brush_shape_to_proto(s: BrushShape) -> BrushShapeKind {
    match s {
        BrushShape::Circle => BrushShapeKind::Circle,
        BrushShape::Triangle => BrushShapeKind::Triangle,
        BrushShape::Square => BrushShapeKind::Square,
        BrushShape::Star => BrushShapeKind::Star,
    }
}

pub fn brush_shape_from_proto(s: BrushShapeKind) -> BrushShape {
    match s {
        BrushShapeKind::Circle => BrushShape::Circle,
        BrushShapeKind::Triangle => BrushShape::Triangle,
        BrushShapeKind::Square => BrushShape::Square,
        BrushShapeKind::Star => BrushShape::Star,
    }
}

pub fn brush_preset_to_info(p: &BrushPreset, is_builtin: bool) -> BrushPresetInfo {
    BrushPresetInfo {
        id: p.id.clone(),
        name: p.name.clone(),
        is_builtin,
        shape: brush_shape_to_proto(p.shape),
        shape_id: p.resolved_shape_id(),
        author: p.author.clone().unwrap_or_default(),
        version: p.version.clone().unwrap_or_default(),
        spacing: p.spacing,
        hardness: p.hardness,
        flow: p.flow,
        scatter: p.scatter,
        random_rotation: p.random_rotation,
        smooth_rotation: p.smooth_rotation,
        rotation_jitter: p.rotation_jitter,
        antialias_level: p.antialias_level as i64,
        hollow_enabled: p.hollow_enabled,
        hollow_ratio: p.hollow_ratio,
        hollow_erase_occluded_parts: p.hollow_erase_occluded_parts,
        auto_sharp_taper: p.auto_sharp_taper,
        snap_to_pixel: p.snap_to_pixel,
        screentone_enabled: p.screentone_enabled,
        screentone_spacing: p.screentone_spacing,
        screentone_dot_size: p.screentone_dot_size,
        screentone_rotation: p.screentone_rotation,
        screentone_softness: p.screentone_softness,
        screentone_shape: brush_shape_to_proto(p.screentone_shape),
        ratio: p.ratio,
        hfade: p.hfade,
        vfade: p.vfade,
        spikes: p.spikes as i64,
        density: p.density,
        randomness: p.randomness,
        use_auto_spacing: p.use_auto_spacing,
        auto_spacing_coeff: p.auto_spacing_coeff,
        isotropic_spacing: p.isotropic_spacing,
        paint_mode: p.paint_mode as i64,
        creamy_alpha_darken: p.creamy_alpha_darken,
        opacity: p.opacity,
        size_dynamics_enabled: p.size_dynamics_enabled,
        size_curve: p.size_curve.clone(),
        size_sensor: p.size_sensor.clone(),
        opacity_dynamics_enabled: p.opacity_dynamics_enabled,
        opacity_curve: p.opacity_curve.clone(),
        opacity_sensor: p.opacity_sensor.clone(),
        flow_dynamics_enabled: p.flow_dynamics_enabled,
        flow_curve: p.flow_curve.clone(),
        flow_sensor: p.flow_sensor.clone(),
        softness_dynamics_enabled: p.softness_dynamics_enabled,
        softness_curve: p.softness_curve.clone(),
        softness_sensor: p.softness_sensor.clone(),
        rotation_dynamics_enabled: p.rotation_dynamics_enabled,
        rotation_curve: p.rotation_curve.clone(),
        rotation_sensor: p.rotation_sensor.clone(),
        ratio_dynamics_enabled: p.ratio_dynamics_enabled,
        ratio_curve: p.ratio_curve.clone(),
        ratio_sensor: p.ratio_sensor.clone(),
        curve_combine_mode: p.curve_combine_mode as i64,
        blend_mode: blend_from_rin(p.blend_mode),
        masked_brush_enabled: p.masked_brush_enabled,
        masked_brush_shape: p.masked_brush_shape as i64,
        masked_brush_shape_id: p.masked_brush_shape_id.clone().unwrap_or_default(),
        masked_brush_size_scale: p.masked_brush_size_scale,
        masked_brush_hardness: p.masked_brush_hardness,
        masked_brush_ratio: p.masked_brush_ratio,
        masked_brush_rotation: p.masked_brush_rotation,
        masked_brush_rotation_jitter: p.masked_brush_rotation_jitter,
        masked_brush_scatter: p.masked_brush_scatter,
        masked_brush_blend_mode: p.masked_brush_blend_mode as i64,
        masked_brush_opacity: p.masked_brush_opacity,
        pattern_enabled: p.pattern_enabled,
        pattern_id: p.pattern_id.clone().unwrap_or_default(),
        pattern_scale: p.pattern_scale,
        pattern_strength: p.pattern_strength,
        pattern_mode: p.pattern_mode as i64,
        pattern_invert: p.pattern_invert,
        spacing_dynamics_enabled: p.spacing_dynamics_enabled,
        spacing_curve: p.spacing_curve.clone(),
        spacing_sensor: p.spacing_sensor.clone(),
        scatter_dynamics_enabled: p.scatter_dynamics_enabled,
        scatter_curve: p.scatter_curve.clone(),
        scatter_sensor: p.scatter_sensor.clone(),
        color_dynamics_enabled: p.color_dynamics_enabled,
        hue_jitter: p.hue_jitter,
        saturation_jitter: p.saturation_jitter,
        value_jitter: p.value_jitter,
        hue_dynamics_enabled: p.hue_dynamics_enabled,
        hue_curve: p.hue_curve.clone(),
        hue_sensor: p.hue_sensor.clone(),
        saturation_dynamics_enabled: p.saturation_dynamics_enabled,
        saturation_curve: p.saturation_curve.clone(),
        saturation_sensor: p.saturation_sensor.clone(),
        value_dynamics_enabled: p.value_dynamics_enabled,
        value_curve: p.value_curve.clone(),
        value_sensor: p.value_sensor.clone(),
        preview_url: mem_images::blank_placeholder(),
        active_preview_url: mem_images::blank_placeholder(),
        is_modified: false,
        is_eraser: p.is_eraser,
        smudge_enabled: p.smudge_enabled,
        smudge_rate: p.smudge_rate,
        color_rate: p.color_rate,
        smudge_dulling: p.smudge_dulling,
        smudge_overlay: p.smudge_overlay,
        source_engine: p.source_engine.clone().unwrap_or_default(),
        pack_id: p.pack_id.clone().unwrap_or_default(),
        pack_name: p.pack_name.clone().unwrap_or_default(),
    }
}

pub fn brush_preset_from_info(info: &BrushPresetInfo) -> BrushPreset {
    BrushPreset {
        id: info.id.clone(),
        name: info.name.clone(),
        shape: brush_shape_from_proto(info.shape.clone()),
        shape_id: if info.shape_id.is_empty() {
            None
        } else {
            Some(info.shape_id.clone())
        },
        author: if info.author.is_empty() {
            None
        } else {
            Some(info.author.clone())
        },
        version: if info.version.is_empty() {
            None
        } else {
            Some(info.version.clone())
        },
        spacing: info.spacing,
        hardness: info.hardness,
        flow: info.flow,
        scatter: info.scatter,
        random_rotation: info.random_rotation,
        smooth_rotation: info.smooth_rotation,
        rotation_jitter: info.rotation_jitter,
        antialias_level: info.antialias_level.clamp(0, 9) as i32,
        hollow_enabled: info.hollow_enabled,
        hollow_ratio: info.hollow_ratio,
        hollow_erase_occluded_parts: info.hollow_erase_occluded_parts,
        auto_sharp_taper: info.auto_sharp_taper,
        snap_to_pixel: info.snap_to_pixel,
        screentone_enabled: info.screentone_enabled,
        screentone_spacing: info.screentone_spacing,
        screentone_dot_size: info.screentone_dot_size,
        screentone_rotation: info.screentone_rotation,
        screentone_softness: info.screentone_softness,
        screentone_shape: brush_shape_from_proto(info.screentone_shape.clone()),
        ratio: info.ratio,
        hfade: info.hfade,
        vfade: info.vfade,
        spikes: info.spikes.clamp(2, 20) as u32,
        density: info.density,
        randomness: info.randomness,
        use_auto_spacing: info.use_auto_spacing,
        auto_spacing_coeff: info.auto_spacing_coeff,
        isotropic_spacing: info.isotropic_spacing,
        paint_mode: info.paint_mode.clamp(0, 1) as u32,
        creamy_alpha_darken: info.creamy_alpha_darken,
        opacity: info.opacity,
        size_dynamics_enabled: info.size_dynamics_enabled,
        size_curve: info.size_curve.clone(),
        size_sensor: info.size_sensor.clone(),
        opacity_dynamics_enabled: info.opacity_dynamics_enabled,
        opacity_curve: info.opacity_curve.clone(),
        opacity_sensor: info.opacity_sensor.clone(),
        flow_dynamics_enabled: info.flow_dynamics_enabled,
        flow_curve: info.flow_curve.clone(),
        flow_sensor: info.flow_sensor.clone(),
        softness_dynamics_enabled: info.softness_dynamics_enabled,
        softness_curve: info.softness_curve.clone(),
        softness_sensor: info.softness_sensor.clone(),
        rotation_dynamics_enabled: info.rotation_dynamics_enabled,
        rotation_curve: info.rotation_curve.clone(),
        rotation_sensor: info.rotation_sensor.clone(),
        ratio_dynamics_enabled: info.ratio_dynamics_enabled,
        ratio_curve: info.ratio_curve.clone(),
        ratio_sensor: info.ratio_sensor.clone(),
        curve_combine_mode: info.curve_combine_mode.clamp(0, 4) as u32,
        blend_mode: blend_to_rin(info.blend_mode.clone()),
        masked_brush_enabled: info.masked_brush_enabled,
        masked_brush_shape: BrushShape::from_u8(info.masked_brush_shape.clamp(0, 3) as u8),
        masked_brush_shape_id: if info.masked_brush_shape_id.trim().is_empty() {
            None
        } else {
            Some(info.masked_brush_shape_id.clone())
        },
        masked_brush_size_scale: info.masked_brush_size_scale,
        masked_brush_hardness: info.masked_brush_hardness,
        masked_brush_ratio: info.masked_brush_ratio,
        masked_brush_rotation: info.masked_brush_rotation,
        masked_brush_rotation_jitter: info.masked_brush_rotation_jitter,
        masked_brush_scatter: info.masked_brush_scatter,
        masked_brush_blend_mode: info.masked_brush_blend_mode.clamp(0, 3) as u32,
        masked_brush_opacity: info.masked_brush_opacity,
        pattern_enabled: info.pattern_enabled,
        pattern_id: if info.pattern_id.trim().is_empty() {
            None
        } else {
            Some(info.pattern_id.clone())
        },
        pattern_scale: info.pattern_scale,
        pattern_strength: info.pattern_strength,
        pattern_mode: info.pattern_mode.clamp(0, 2) as u32,
        pattern_invert: info.pattern_invert,
        spacing_dynamics_enabled: info.spacing_dynamics_enabled,
        spacing_curve: info.spacing_curve.clone(),
        spacing_sensor: info.spacing_sensor.clone(),
        scatter_dynamics_enabled: info.scatter_dynamics_enabled,
        scatter_curve: info.scatter_curve.clone(),
        scatter_sensor: info.scatter_sensor.clone(),
        color_dynamics_enabled: info.color_dynamics_enabled,
        hue_jitter: info.hue_jitter,
        saturation_jitter: info.saturation_jitter,
        value_jitter: info.value_jitter,
        hue_dynamics_enabled: info.hue_dynamics_enabled,
        hue_curve: info.hue_curve.clone(),
        hue_sensor: info.hue_sensor.clone(),
        saturation_dynamics_enabled: info.saturation_dynamics_enabled,
        saturation_curve: info.saturation_curve.clone(),
        saturation_sensor: info.saturation_sensor.clone(),
        value_dynamics_enabled: info.value_dynamics_enabled,
        value_curve: info.value_curve.clone(),
        value_sensor: info.value_sensor.clone(),
        is_eraser: info.is_eraser,
        smudge_enabled: info.smudge_enabled,
        smudge_rate: info.smudge_rate,
        color_rate: info.color_rate,
        smudge_dulling: info.smudge_dulling,
        smudge_overlay: info.smudge_overlay,
        source_engine: if info.source_engine.trim().is_empty() {
            None
        } else {
            Some(info.source_engine.trim().to_string())
        },
        pack_id: if info.pack_id.trim().is_empty() {
            None
        } else {
            Some(info.pack_id.trim().to_string())
        },
        pack_name: if info.pack_name.trim().is_empty() {
            None
        } else {
            Some(info.pack_name.trim().to_string())
        },
    }
    .sanitized()
}

/// Evaluate per-dab HSV color jitter when `color_dynamics_enabled` and any jitter or HSV
/// sensor channel is active; returns `None` (zero allocation) otherwise.
#[inline]
fn eval_dab_color_if_enabled(
    session: &ActiveStrokeSession,
    info: &StrokeSampleInfo,
    params: BrushDrawParams,
    base_color_argb: u32,
) -> Option<u32> {
    if !params.color_dynamics_enabled {
        return None;
    }
    let dyn_k = &session.brush_dynamics;
    let has_hsv = params.hue_jitter > 1e-6
        || params.saturation_jitter > 1e-6
        || params.value_jitter > 1e-6
        || dyn_k.hue.enabled
        || dyn_k.saturation.enabled
        || dyn_k.value.enabled;
    if !has_hsv {
        return None;
    }
    let h_amp = if params.hue_jitter > 1e-6 {
        params.hue_jitter as f64
    } else if dyn_k.hue.enabled {
        1.0
    } else {
        0.0
    };
    let s_amp = if params.saturation_jitter > 1e-6 {
        params.saturation_jitter as f64
    } else if dyn_k.saturation.enabled {
        1.0
    } else {
        0.0
    };
    let v_amp = if params.value_jitter > 1e-6 {
        params.value_jitter as f64
    } else if dyn_k.value.enabled {
        1.0
    } else {
        0.0
    };
    let info_h = StrokeSampleInfo {
        fuzzy_dab: pixel_rand01(session.seed, session.dab_index, 0x517C_C1B7) as f64,
        ..*info
    };
    let info_s = StrokeSampleInfo {
        fuzzy_dab: pixel_rand01(session.seed, session.dab_index, 0x6C62_272E) as f64,
        ..*info
    };
    let info_v = StrokeSampleInfo {
        fuzzy_dab: pixel_rand01(session.seed, session.dab_index, 0x94D0_49BB) as f64,
        ..*info
    };
    let dh = (dyn_k.eval_hue_delta(&info_h, h_amp) * 180.0) as f32;
    let ds = dyn_k.eval_saturation_delta(&info_s, s_amp) as f32;
    let dv = dyn_k.eval_value_delta(&info_v, v_amp) as f32;
    Some(apply_hsv_jitter(base_color_argb, dh, ds, dv))
}

/// Construct a single evaluated `BrushDab` (and optional per-dab HSV jitter color) at `(x, y)`
/// using all 11 dynamics sensor channels including Barrel Rotation, Scatter dynamics, and HSV jitter.
#[allow(clippy::too_many_arguments)]
fn make_brush_dab_for_session(
    session: &mut ActiveStrokeSession,
    x: f32,
    y: f32,
    diameter: f32,
    pressure: f64,
    speed: f64,
    tilt_x: f64,
    tilt_y: f64,
    barrel_rotation_deg: f64,
    drawing_angle_rad: f64,
    canvas_rot_deg: f64,
    params: BrushDrawParams,
    base_color_argb: u32,
) -> (BrushDab, Option<u32>) {
    session.seed = session.seed.wrapping_add(1);
    session.dab_index = session.dab_index.wrapping_add(1);
    let fuzzy_dab = pixel_rand01(session.seed, session.dab_index, 0x9E37_79B1) as f64;
    let info = StrokeSampleInfo {
        pressure: pressure.clamp(0.0, 1.0),
        drawing_speed: speed.clamp(0.0, 1.0),
        x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
        y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
        drawing_angle_rad,
        barrel_rotation_deg: if barrel_rotation_deg.is_finite() {
            barrel_rotation_deg
        } else {
            0.0
        },
        stroke_distance_px: session.stroke_distance_px,
        dab_index: session.dab_index,
        fuzzy_dab,
        fuzzy_stroke: session.fuzzy_stroke,
        canvas_rotation_deg: canvas_rot_deg,
        ..StrokeSampleInfo::default()
    };
    let dab_opacity = session.brush_dynamics.eval_opacity(&info, 1.0) as f32;
    let dab_flow = session.brush_dynamics.eval_flow(&info, params.flow) as f32;
    let dab_softness = session.brush_dynamics.eval_softness(&info) as f32;
    let dab_ratio = session
        .brush_dynamics
        .eval_ratio(&info, params.ratio as f64) as f32;
    let mut rot_rad = if session.brush_dynamics.rotation.enabled {
        session.brush_dynamics.eval_rotation_rad(&info) as f32
    } else if params.smooth_rotation {
        drawing_angle_rad as f32
    } else {
        0.0f32
    };
    if params.random_rotation && params.rotation_jitter > 0.0001 {
        let r_rand = pixel_rand01(session.seed, session.dab_index, 0x7F4A_7C15);
        rot_rad += (r_rand - 0.5) * std::f32::consts::TAU * params.rotation_jitter;
    }
    let (mut sx, mut sy) = (x, y);
    let eff_scatter = if session.brush_dynamics.scatter.enabled {
        session
            .brush_dynamics
            .eval_scatter(&info, params.scatter as f64) as f32
    } else {
        params.scatter
    };
    if eff_scatter > 0.0001 {
        let scatter_r = (diameter * 0.5) * eff_scatter * 2.0;
        let a_rand =
            pixel_rand01(session.seed, session.dab_index, 0x3C6E_F372) * std::f32::consts::TAU;
        let d_rand = pixel_rand01(session.seed, session.dab_index, 0xBB67_AE85).sqrt() * scatter_r;
        sx += a_rand.cos() * d_rand;
        sy += a_rand.sin() * d_rand;
    }
    let dab_color = eval_dab_color_if_enabled(session, &info, params, base_color_argb);
    let dab = BrushDab {
        x: sx,
        y: sy,
        diameter: diameter.max(0.04),
        ratio: dab_ratio,
        hfade: params.hfade,
        vfade: params.vfade,
        softness: dab_softness,
        spikes: params.spikes,
        opacity: dab_opacity,
        flow: dab_flow,
        rot_sin: rot_rad.sin(),
        rot_cos: rot_rad.cos(),
        density: params.density,
        randomness: params.randomness,
        seed: session.seed,
    };
    (dab, dab_color)
}

/// Walk exact arc-length residual spacing along `(ax, ay) -> (bx, by)` using
/// `directional_spacing` (Auto Spacing or Manual Spacing + dynamic Spacing channel)
/// and push evaluated `BrushDab`s (plus optional HSV colors).
#[allow(clippy::too_many_arguments)]
fn sample_brush_dabs_along_chord(
    session: &mut ActiveStrokeSession,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    r0: f32,
    r1: f32,
    p0: f64,
    p1: f64,
    spd0: f64,
    spd1: f64,
    tx0: f64,
    tx1: f64,
    ty0: f64,
    ty1: f64,
    br0: f64,
    br1: f64,
    canvas_rot_deg: f64,
    params: BrushDrawParams,
    base_color_argb: u32,
    residual: &mut f32,
) {
    let dx = bx - ax;
    let dy = by - ay;
    let dist = (dx * dx + dy * dy).sqrt();
    if !dist.is_finite() || dist <= 1.0e-5 {
        return;
    }
    let mut carry = if residual.is_finite() && *residual >= 0.0 {
        *residual
    } else {
        0.0
    };
    // Every directional spacing is at least MIN_DISTANCE_SPACING.
    // Dense input often splits a single dab interval into several chords.
    // Preserve the exact subtraction and strict comparison of the full walk.
    if MIN_DISTANCE_SPACING - carry > dist {
        *residual = carry + dist;
        return;
    }
    let angle = (dy as f64).atan2(dx as f64);
    let (sin, cos) = if params.isotropic_spacing || params.ratio == 1.0 {
        (0.0, 1.0)
    } else {
        ((angle as f32).sin(), (angle as f32).cos())
    };
    let mut traveled = 0.0f32;
    let mut guard = 0u32;
    let base_diam = (session.base_radius * 2.0) as f32;
    while traveled < dist && guard < 4096 {
        guard += 1;
        let t_cur = (traveled / dist).clamp(0.0, 1.0) as f64;
        let cur_info = StrokeSampleInfo {
            pressure: (p0 + (p1 - p0) * t_cur).clamp(0.0, 1.0),
            drawing_speed: (spd0 + (spd1 - spd0) * t_cur).clamp(0.0, 1.0),
            x_tilt_deg: ((tx0 + (tx1 - tx0) * t_cur) * 90.0).clamp(-60.0, 60.0),
            y_tilt_deg: ((ty0 + (ty1 - ty0) * t_cur) * 90.0).clamp(-60.0, 60.0),
            drawing_angle_rad: angle,
            barrel_rotation_deg: br0 + (br1 - br0) * t_cur,
            stroke_distance_px: session.stroke_distance_px,
            dab_index: session.dab_index,
            fuzzy_dab: 0.5,
            fuzzy_stroke: session.fuzzy_stroke,
            canvas_rotation_deg: canvas_rot_deg,
            ..StrokeSampleInfo::default()
        };
        let d_cur = if session.pressure_source.enabled() {
            (base_diam * session.brush_dynamics.eval_size(&cur_info) as f32).max(0.04)
        } else {
            ((r0 + (r1 - r0) * (t_cur as f32)).max(0.02)) * 2.0
        };
        let (eff_manual_spacing, eff_extra_scale) = if session.brush_dynamics.spacing.enabled {
            if params.use_auto_spacing {
                (
                    params.spacing,
                    session
                        .brush_dynamics
                        .eval_spacing(&cur_info, 1.0)
                        .clamp(0.02, 2.5) as f32,
                )
            } else {
                (
                    session
                        .brush_dynamics
                        .eval_spacing(&cur_info, params.spacing as f64)
                        .clamp(0.02, 2.5) as f32,
                    1.0,
                )
            }
        } else {
            (params.spacing, 1.0)
        };
        let step = directional_spacing(
            d_cur,
            d_cur * params.ratio,
            params.use_auto_spacing,
            params.auto_spacing_coeff,
            eff_manual_spacing,
            params.isotropic_spacing,
            eff_extra_scale,
            dx,
            dy,
            sin,
            cos,
        );
        let need = (step - carry).max(0.0);
        if traveled + need > dist {
            carry += dist - traveled;
            break;
        }
        traveled += need;
        carry = 0.0;
        session.stroke_distance_px += need as f64;
        let t = (traveled / dist).clamp(0.0, 1.0) as f64;
        let tf = t as f32;
        let px = ax + dx * tf;
        let py = ay + dy * tf;
        let pr = p0 + (p1 - p0) * t;
        let sp = spd0 + (spd1 - spd0) * t;
        let tx = tx0 + (tx1 - tx0) * t;
        let ty = ty0 + (ty1 - ty0) * t;
        let br = br0 + (br1 - br0) * t;
        let dab_diam = if session.pressure_source.enabled() {
            let dab_info = StrokeSampleInfo {
                pressure: pr.clamp(0.0, 1.0),
                drawing_speed: sp.clamp(0.0, 1.0),
                x_tilt_deg: (tx * 90.0).clamp(-60.0, 60.0),
                y_tilt_deg: (ty * 90.0).clamp(-60.0, 60.0),
                drawing_angle_rad: angle,
                barrel_rotation_deg: br,
                stroke_distance_px: session.stroke_distance_px,
                dab_index: session.dab_index,
                fuzzy_dab: 0.5,
                fuzzy_stroke: session.fuzzy_stroke,
                canvas_rotation_deg: canvas_rot_deg,
                ..StrokeSampleInfo::default()
            };
            (base_diam * session.brush_dynamics.eval_size(&dab_info) as f32).max(0.04)
        } else {
            ((r0 + (r1 - r0) * tf).max(0.02)) * 2.0
        };
        let (dab, dab_col) = make_brush_dab_for_session(
            session,
            px,
            py,
            dab_diam,
            pr,
            sp,
            tx,
            ty,
            br,
            angle,
            canvas_rot_deg,
            params,
            base_color_argb,
        );
        session.scratch_dabs.push(dab);
        if let Some(col) = dab_col {
            session.scratch_colors.push(col);
        }
        if traveled + MIN_DISTANCE_SPACING > dist && guard < 4096 {
            carry = dist - traveled;
            break;
        }
    }
    *residual = carry;
}

pub fn slider_range_from_pref(r: PenStrokeSliderRange) -> StrokeSliderRange {
    match r {
        PenStrokeSliderRange::Compact => StrokeSliderRange::Compact,
        PenStrokeSliderRange::Medium => StrokeSliderRange::Medium,
        PenStrokeSliderRange::Full => StrokeSliderRange::Full,
        PenStrokeSliderRange::Huge => StrokeSliderRange::Huge,
    }
}

pub fn slider_range_to_pref(r: StrokeSliderRange) -> PenStrokeSliderRange {
    match r {
        StrokeSliderRange::Compact => PenStrokeSliderRange::Compact,
        StrokeSliderRange::Medium => PenStrokeSliderRange::Medium,
        StrokeSliderRange::Full => PenStrokeSliderRange::Full,
        StrokeSliderRange::Huge => PenStrokeSliderRange::Huge,
    }
}

pub fn spray_mode_from_pref(m: PrefSprayMode) -> SprayMode {
    match m {
        PrefSprayMode::Smudge => SprayMode::Smudge,
        PrefSprayMode::Splatter => SprayMode::Splatter,
    }
}

pub fn spray_mode_to_pref(m: SprayMode) -> PrefSprayMode {
    match m {
        SprayMode::Smudge => PrefSprayMode::Smudge,
        SprayMode::Splatter => PrefSprayMode::Splatter,
    }
}

pub fn swallow_mode_from_pref(m: BucketSwallowColorLineMode) -> SwallowColorLineMode {
    match m {
        BucketSwallowColorLineMode::All => SwallowColorLineMode::All,
        BucketSwallowColorLineMode::Red => SwallowColorLineMode::Red,
        BucketSwallowColorLineMode::Green => SwallowColorLineMode::Green,
        BucketSwallowColorLineMode::Blue => SwallowColorLineMode::Blue,
    }
}

pub fn swallow_mode_to_pref(m: SwallowColorLineMode) -> BucketSwallowColorLineMode {
    match m {
        SwallowColorLineMode::All => BucketSwallowColorLineMode::All,
        SwallowColorLineMode::Red => BucketSwallowColorLineMode::Red,
        SwallowColorLineMode::Green => BucketSwallowColorLineMode::Green,
        SwallowColorLineMode::Blue => BucketSwallowColorLineMode::Blue,
    }
}

pub fn layout_from_pref(l: WorkspaceLayoutPreference) -> WorkspaceLayout {
    match l {
        WorkspaceLayoutPreference::Floating => WorkspaceLayout::Floating,
        WorkspaceLayoutPreference::Sai2 => WorkspaceLayout::Sai2,
        WorkspaceLayoutPreference::Csp => WorkspaceLayout::Csp,
    }
}

pub fn layout_to_pref(l: WorkspaceLayout) -> WorkspaceLayoutPreference {
    match l {
        WorkspaceLayout::Floating => WorkspaceLayoutPreference::Floating,
        WorkspaceLayout::Sai2 => WorkspaceLayoutPreference::Sai2,
        WorkspaceLayout::Csp => WorkspaceLayoutPreference::Csp,
    }
}

pub fn locale_from_pref(loc: Option<LocaleOverride>) -> AppLocale {
    match loc {
        None => AppLocale::System,
        Some(LocaleOverride::ZhCn) => AppLocale::ZhHans,
        Some(LocaleOverride::ZhTw) => AppLocale::ZhHant,
        Some(LocaleOverride::En) => AppLocale::En,
        Some(LocaleOverride::Ja) => AppLocale::Ja,
        Some(LocaleOverride::Ko) => AppLocale::Ko,
    }
}

pub fn locale_to_pref(loc: AppLocale) -> Option<LocaleOverride> {
    match loc {
        AppLocale::System => None,
        AppLocale::ZhHans => Some(LocaleOverride::ZhCn),
        AppLocale::ZhHant => Some(LocaleOverride::ZhTw),
        AppLocale::En => Some(LocaleOverride::En),
        AppLocale::Ja => Some(LocaleOverride::Ja),
        AppLocale::Ko => Some(LocaleOverride::Ko),
    }
}

pub fn theme_from_pref(t: PrefThemeMode) -> AppThemeMode {
    match t {
        PrefThemeMode::System => AppThemeMode::System,
        PrefThemeMode::Dark => AppThemeMode::Dark,
        PrefThemeMode::Light => AppThemeMode::Light,
    }
}

pub fn theme_to_pref(t: AppThemeMode) -> PrefThemeMode {
    match t {
        AppThemeMode::System => PrefThemeMode::System,
        AppThemeMode::Dark => PrefThemeMode::Dark,
        AppThemeMode::Light => PrefThemeMode::Light,
    }
}

pub fn dark_tone_from_pref(t: PrefDarkThemeTone) -> DarkThemeTone {
    match t {
        PrefDarkThemeTone::DeepGraphite => DarkThemeTone::DeepGraphite,
        PrefDarkThemeTone::BalancedGray => DarkThemeTone::BalancedGray,
        PrefDarkThemeTone::SoftNeutral => DarkThemeTone::SoftNeutral,
    }
}

pub fn dark_tone_to_pref(t: DarkThemeTone) -> PrefDarkThemeTone {
    match t {
        DarkThemeTone::DeepGraphite => PrefDarkThemeTone::DeepGraphite,
        DarkThemeTone::BalancedGray => PrefDarkThemeTone::BalancedGray,
        DarkThemeTone::SoftNeutral => PrefDarkThemeTone::SoftNeutral,
    }
}

pub fn canvas_filter_mode_from_pref(m: PrefCanvasFilterMode) -> CanvasFilterMode {
    match m {
        PrefCanvasFilterMode::Smart => CanvasFilterMode::Smart,
        PrefCanvasFilterMode::Smooth => CanvasFilterMode::Smooth,
        PrefCanvasFilterMode::Nearest => CanvasFilterMode::Nearest,
    }
}

pub fn canvas_filter_mode_to_pref(m: CanvasFilterMode) -> PrefCanvasFilterMode {
    match m {
        CanvasFilterMode::Smart => PrefCanvasFilterMode::Smart,
        CanvasFilterMode::Smooth => PrefCanvasFilterMode::Smooth,
        CanvasFilterMode::Nearest => PrefCanvasFilterMode::Nearest,
    }
}

pub fn exit_confirm_mode_from_pref(m: PrefExitConfirmMode) -> ExitConfirmMode {
    match m {
        PrefExitConfirmMode::Never => ExitConfirmMode::Never,
        PrefExitConfirmMode::CurrentCanvas => ExitConfirmMode::CurrentCanvas,
        PrefExitConfirmMode::AllCanvases => ExitConfirmMode::AllCanvases,
    }
}

pub fn exit_confirm_mode_to_pref(m: ExitConfirmMode) -> PrefExitConfirmMode {
    match m {
        ExitConfirmMode::Never => PrefExitConfirmMode::Never,
        ExitConfirmMode::CurrentCanvas => PrefExitConfirmMode::CurrentCanvas,
        ExitConfirmMode::AllCanvases => PrefExitConfirmMode::AllCanvases,
    }
}

/// 分段线性插值（锚点：`0.0`, `0.25` 方案 A, `0.50` 方案 B, `0.80` 方案 C, `1.0`），
/// 返回纯中性无彩色单通道字节 `v`（满足 `R = G = B = v`，零蓝偏）。
fn interpolate_neutral_gray(brightness: f64, anchors: [u8; 5]) -> u8 {
    let b = if brightness.is_finite() {
        brightness.clamp(0.0, 1.0)
    } else {
        0.50
    };
    const KNOTS: [f64; 5] = [0.0, 0.25, 0.50, 0.80, 1.0];
    let (i0, i1) = if b <= KNOTS[1] {
        (0, 1)
    } else if b <= KNOTS[2] {
        (1, 2)
    } else if b <= KNOTS[3] {
        (2, 3)
    } else {
        (3, 4)
    };
    let span = KNOTS[i1] - KNOTS[i0];
    let t = if span <= 0.0 {
        0.0
    } else {
        ((b - KNOTS[i0]) / span).clamp(0.0, 1.0)
    };
    let v0 = anchors[i0] as f64;
    let v1 = anchors[i1] as f64;
    (v0 + (v1 - v0) * t).round().clamp(0.0, 255.0) as u8
}

#[inline]
fn gray_to_rgb(v: u8) -> u32 {
    let b = v as u32;
    (b << 16) | (b << 8) | b
}

#[inline]
fn gray_to_hex(v: u8) -> String {
    format!("#{v:02X}{v:02X}{v:02X}")
}

// 5-anchor neutral gray tables: [0.0, 0.25(A), 0.50(B), 0.80(C), 1.0]
const DARK_SURFACE_CANVAS_ANCHORS: [u8; 5] = [0x14, 0x1E, 0x28, 0x34, 0x3C];
const DARK_SURFACE_PANEL_ANCHORS: [u8; 5] = [0x1C, 0x27, 0x32, 0x3F, 0x48];
const DARK_SURFACE_RAISED_ANCHORS: [u8; 5] = [0x22, 0x2E, 0x3A, 0x47, 0x50];
const DARK_FILL_SUBTLE_ANCHORS: [u8; 5] = [0x2E, 0x3A, 0x46, 0x55, 0x5F];
const DARK_FILL_STRONG_ANCHORS: [u8; 5] = [0x36, 0x42, 0x4E, 0x5D, 0x67];
const DARK_CONTROL_BORDER_ANCHORS: [u8; 5] = [0x3E, 0x4A, 0x56, 0x66, 0x70];
const DARK_CONTROL_THUMB_ANCHORS: [u8; 5] = [0x2B, 0x36, 0x42, 0x50, 0x5A];
const DARK_TEXT_PRIMARY_ANCHORS: [u8; 5] = [0xE8, 0xEA, 0xEC, 0xF0, 0xF4];
const DARK_TEXT_SECONDARY_ANCHORS: [u8; 5] = [0xAC, 0xB4, 0xBC, 0xC8, 0xD0];
const DARK_DISABLED_FG_ANCHORS: [u8; 5] = [0x62, 0x70, 0x7E, 0x8E, 0x98];
const DARK_DISABLED_SURFACE_ANCHORS: [u8; 5] = [0x18, 0x24, 0x30, 0x3B, 0x44];
const DARK_ACCENT_ANCHORS: [u8; 5] = [0xE6, 0xE8, 0xEA, 0xEF, 0xF3];
const DARK_ON_ACCENT_ANCHORS: [u8; 5] = [0x12, 0x18, 0x1E, 0x22, 0x26];
const DARK_SELECTION_BG_ANCHORS: [u8; 5] = [0x36, 0x42, 0x4E, 0x5D, 0x67];
const DARK_SELECTION_FG_ANCHORS: [u8; 5] = [0xEC, 0xF0, 0xF4, 0xF8, 0xFA];

/// 计算当前暗色亮度对应的画布暗房底色 `0x00RRGGBB`（`surface.canvas`）。
pub fn dark_canvas_bg_rgb(brightness: f64) -> u32 {
    gray_to_rgb(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_CANVAS_ANCHORS,
    ))
}

/// 计算当前暗色亮度对应的 18px 标尺底色 `0x00RRGGBB`（`surface.panel`）。
pub fn dark_ruler_bg_rgb(brightness: f64) -> u32 {
    gray_to_rgb(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_PANEL_ANCHORS,
    ))
}

/// 根据偏好设置生成 Bern `WindowSet(palette:)` 绑定字符串：
/// - `use_system_dynamic_color == true`：返回 `""`，清空运行时色板覆写，交由 Bern `[theme].dynamic_color = true` 与 `WindowSet(dynamic_color:)` 接管；
/// - `use_system_dynamic_color == false`（默认）：返回与 `dark_brightness` 对应的暗房中性色板 JSON。
pub fn resolve_runtime_palette_json(
    use_system_dynamic_color: bool,
    dark_brightness: f64,
) -> String {
    if use_system_dynamic_color {
        String::new()
    } else {
        build_runtime_palette_json(dark_brightness)
    }
}

/// 生成 Bern `WindowSet(palette:)` 实时语义色板 JSON。
///
/// 深色一侧全部为 100% 纯中性无彩色（`R=G=B`，零蓝偏）：
/// - `brightness = 0.25` -> 方案 A（深石墨，`#1E1E1E` / `#272727` / `#2E2E2E` …）
/// - `brightness = 0.50` -> 方案 B（护眼中深灰，默认，`#282828` / `#323232` / `#3A3A3A` …）
/// - `brightness = 0.80` -> 方案 C（柔光中性灰，`#343434` / `#3F3F3F` / `#474747` …）
pub fn build_runtime_palette_json(brightness: f64) -> String {
    let dark_canvas = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_CANVAS_ANCHORS,
    ));
    let dark_panel = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_PANEL_ANCHORS,
    ));
    let dark_raised = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_RAISED_ANCHORS,
    ));
    let dark_fill_subtle = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_FILL_SUBTLE_ANCHORS,
    ));
    let dark_fill_strong = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_FILL_STRONG_ANCHORS,
    ));
    let dark_border = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_CONTROL_BORDER_ANCHORS,
    ));
    let dark_control_thumb = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_CONTROL_THUMB_ANCHORS,
    ));
    let dark_text_primary = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_TEXT_PRIMARY_ANCHORS,
    ));
    let dark_text_secondary = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_TEXT_SECONDARY_ANCHORS,
    ));
    let dark_disabled_fg = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_DISABLED_FG_ANCHORS,
    ));
    let dark_disabled_surface = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_DISABLED_SURFACE_ANCHORS,
    ));
    let dark_accent = gray_to_hex(interpolate_neutral_gray(brightness, DARK_ACCENT_ANCHORS));
    let dark_on_accent = gray_to_hex(interpolate_neutral_gray(brightness, DARK_ON_ACCENT_ANCHORS));
    let dark_sel_bg = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SELECTION_BG_ANCHORS,
    ));
    let dark_sel_fg = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SELECTION_FG_ANCHORS,
    ));

    json!({
        "surface.canvas":       { "light": "#ECECEF", "dark": dark_canvas },
        "surface.panel":        { "light": "#E5E5E9", "dark": dark_panel },
        "surface.raised":       { "light": "#F4F4F6", "dark": dark_raised },
        "fill.subtle":          { "light": "#E0E0E6", "dark": dark_fill_subtle },
        "fill.strong":          { "light": "#D4D4DC", "dark": dark_fill_strong },
        "control.border":       { "light": "#BCBCC6", "dark": dark_border },
        "control.track":        { "light": "#D8D8E0", "dark": dark_fill_subtle },
        "control.thumb":        { "light": "#FFFFFF", "dark": dark_control_thumb },
        "focus.indicator":      { "light": "#18181C", "dark": dark_accent },
        "text.primary":         { "light": "#141418", "dark": dark_text_primary },
        "text.secondary":       { "light": "#52525C", "dark": dark_text_secondary },
        "text.placeholder":     { "light": "#8A8A94", "dark": dark_disabled_fg },
        "icon.primary":         { "light": "#141418", "dark": dark_text_primary },
        "icon.secondary":       { "light": "#52525C", "dark": dark_text_secondary },
        "disabled.foreground":  { "light": "#9A9AA4", "dark": dark_disabled_fg },
        "disabled.surface":     { "light": "#EEEEF2", "dark": dark_disabled_surface },
        "accent":               { "light": "#18181C", "dark": dark_accent },
        "on_accent":            { "light": "#F8F8FA", "dark": dark_on_accent },
        "selection.background": { "light": "#D6D6DF", "dark": dark_sel_bg },
        "selection.foreground": { "light": "#101014", "dark": dark_sel_fg },
    })
    .to_string()
}

/// Normalize a 24-bit RGB value (`0x00RRGGBB`, e.g. from Bern `ColorPicker`) or
/// 32-bit ARGB (`0xAARRGGBB`) into a valid ARGB with non-zero alpha.
pub fn normalize_opaque_color_argb(raw: i64) -> u32 {
    let v = (raw as u64 & 0xFFFF_FFFF) as u32;
    if (v >> 24) == 0 {
        0xFF00_0000 | (v & 0x00FF_FFFF)
    } else {
        v
    }
}

#[cfg(test)]
mod view_color_bridge_tests {
    use crate::MisaRinEngine;
    use crate::native_bridge::misarin_bridge_set_hsv;
    use misa_rin_protocol::misarin::{Commands, Engine};
    use std::sync::Mutex;

    /// Serialize tests that bind the process-global `native_bridge` singleton (`ACTIVE_CORE`).
    static BRIDGE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn view_rounding_24bit_color_picker_and_bridge_set_hsv() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir =
            std::env::temp_dir().join(format!("misarin2-view-color-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();

        // 1. Zoom/rotation rounding in protocol state while preserving full internal precision.
        {
            let core = engine.shared_core();
            let mut g = core.lock().unwrap();
            let doc = g.active_doc_mut();
            doc.view_zoom = 0.5325520833333334;
            doc.view_rotation_deg = -12.349;
            g.bridge_mutated = true;
        }
        engine.wake();
        assert_eq!(engine.state().view.zoom, 0.53);
        assert_eq!(engine.state().view.rotation_deg, -12.3);
        {
            let core = engine.shared_core();
            let g = core.lock().unwrap();
            assert!((g.active_doc().view_zoom - 0.5325520833333334).abs() < 1e-12);
        }

        // 2. 24-bit ColorPicker values (including black 0x000000) auto-promote to opaque ARGB
        //    internally and expose 24-bit RGB in ColorState so Bern ColorPicker never clamps to white.
        engine.set_primary_color_argb(0x0000_0000).unwrap();
        assert_eq!(engine.state().color.primary_argb, 0x0000_0000);
        assert_eq!(engine.state().color.primary_a, 255);
        assert_eq!(engine.state().color.primary_hex, "#000000");

        engine.set_secondary_color_argb(0x00E8_4C6F).unwrap();
        assert_eq!(engine.state().color.secondary_argb, 0x00E8_4C6F);
        assert_eq!(engine.state().color.secondary_hex, "#E84C6F");

        // 3. `misarin_bridge_set_hsv` updates primary color & preserves hue even on black.
        assert_eq!(misarin_bridge_set_hsv(210.0, 0.0, 0.0), 1);
        engine.wake();
        assert!((engine.state().color.primary_h - 210.0).abs() < 1e-3);
        assert_eq!(engine.state().color.primary_argb, 0x0000_0000);

        assert_eq!(misarin_bridge_set_hsv(346.5, 0.672, 0.910), 1);
        engine.wake();
        assert!(engine.state().color.primary_r > 220);
        assert!(engine.state().color.primary_argb <= 0x00FF_FFFF);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_palette_schemes_neutrality_and_bridge_sync() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::core_state::{
            build_runtime_palette_json, dark_canvas_bg_rgb, dark_ruler_bg_rgb,
        };
        use crate::native_bridge::{
            misarin_bridge_dark_canvas_bg_rgb, misarin_bridge_dark_ruler_bg_rgb,
            misarin_bridge_overlay_revision,
        };
        use misa_rin_protocol::misarin::DarkThemeTone;

        // Scheme A (0.25) exact hex verification
        let pal_a: serde_json::Value =
            serde_json::from_str(&build_runtime_palette_json(0.25)).unwrap();
        assert_eq!(pal_a["surface.canvas"]["dark"], "#1E1E1E");
        assert_eq!(pal_a["surface.panel"]["dark"], "#272727");
        assert_eq!(pal_a["surface.raised"]["dark"], "#2E2E2E");
        assert_eq!(pal_a["fill.subtle"]["dark"], "#3A3A3A");
        assert_eq!(pal_a["fill.strong"]["dark"], "#424242");
        assert_eq!(pal_a["control.border"]["dark"], "#4A4A4A");
        assert_eq!(pal_a["control.thumb"]["dark"], "#363636");
        assert_eq!(pal_a["control.thumb"]["light"], "#FFFFFF");
        assert_eq!(pal_a["text.primary"]["dark"], "#EAEAEA");
        assert_eq!(pal_a["text.secondary"]["dark"], "#B4B4B4");
        assert_eq!(pal_a["icon.primary"]["dark"], "#EAEAEA");
        assert_eq!(pal_a["icon.secondary"]["dark"], "#B4B4B4");
        assert_eq!(pal_a["disabled.foreground"]["dark"], "#707070");
        assert_eq!(pal_a["disabled.surface"]["dark"], "#242424");
        assert_eq!(pal_a["accent"]["dark"], "#E8E8E8");
        assert_eq!(pal_a["on_accent"]["dark"], "#181818");
        assert_eq!(pal_a["selection.background"]["dark"], "#424242");
        assert_eq!(pal_a["selection.foreground"]["dark"], "#F0F0F0");

        // Scheme B (0.50 default) exact hex verification
        let pal_b: serde_json::Value =
            serde_json::from_str(&build_runtime_palette_json(0.50)).unwrap();
        assert_eq!(pal_b["surface.canvas"]["dark"], "#282828");
        assert_eq!(pal_b["surface.panel"]["dark"], "#323232");
        assert_eq!(pal_b["surface.raised"]["dark"], "#3A3A3A");
        assert_eq!(pal_b["fill.subtle"]["dark"], "#464646");
        assert_eq!(pal_b["fill.strong"]["dark"], "#4E4E4E");
        assert_eq!(pal_b["control.border"]["dark"], "#565656");
        assert_eq!(pal_b["control.thumb"]["dark"], "#424242");
        assert_eq!(pal_b["control.thumb"]["light"], "#FFFFFF");
        assert_eq!(pal_b["text.primary"]["dark"], "#ECECEC");
        assert_eq!(pal_b["text.secondary"]["dark"], "#BCBCBC");
        assert_eq!(pal_b["icon.primary"]["dark"], "#ECECEC");
        assert_eq!(pal_b["icon.secondary"]["dark"], "#BCBCBC");
        assert_eq!(pal_b["disabled.foreground"]["dark"], "#7E7E7E");
        assert_eq!(pal_b["disabled.surface"]["dark"], "#303030");
        assert_eq!(pal_b["accent"]["dark"], "#EAEAEA");
        assert_eq!(pal_b["on_accent"]["dark"], "#1E1E1E");
        assert_eq!(pal_b["selection.background"]["dark"], "#4E4E4E");
        assert_eq!(pal_b["selection.foreground"]["dark"], "#F4F4F4");
        assert_eq!(pal_b["surface.canvas"]["light"], "#ECECEF");
        assert_eq!(pal_b["surface.panel"]["light"], "#E5E5E9");
        assert_eq!(pal_b["surface.raised"]["light"], "#F4F4F6");

        // Scheme C (0.80) exact hex verification
        let pal_c: serde_json::Value =
            serde_json::from_str(&build_runtime_palette_json(0.80)).unwrap();
        assert_eq!(pal_c["surface.canvas"]["dark"], "#343434");
        assert_eq!(pal_c["surface.panel"]["dark"], "#3F3F3F");
        assert_eq!(pal_c["surface.raised"]["dark"], "#474747");
        assert_eq!(pal_c["fill.subtle"]["dark"], "#555555");
        assert_eq!(pal_c["fill.strong"]["dark"], "#5D5D5D");
        assert_eq!(pal_c["control.border"]["dark"], "#666666");
        assert_eq!(pal_c["control.thumb"]["dark"], "#505050");
        assert_eq!(pal_c["control.thumb"]["light"], "#FFFFFF");
        assert_eq!(pal_c["text.primary"]["dark"], "#F0F0F0");
        assert_eq!(pal_c["text.secondary"]["dark"], "#C8C8C8");
        assert_eq!(pal_c["icon.primary"]["dark"], "#F0F0F0");
        assert_eq!(pal_c["icon.secondary"]["dark"], "#C8C8C8");
        assert_eq!(pal_c["disabled.foreground"]["dark"], "#8E8E8E");
        assert_eq!(pal_c["disabled.surface"]["dark"], "#3B3B3B");
        assert_eq!(pal_c["accent"]["dark"], "#EFEFEF");
        assert_eq!(pal_c["on_accent"]["dark"], "#222222");
        assert_eq!(pal_c["selection.background"]["dark"], "#5D5D5D");
        assert_eq!(pal_c["selection.foreground"]["dark"], "#F8F8F8");

        fn hex_luminance(hex: &str) -> f64 {
            let linear = |c: u8| {
                let v = c as f64 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            let r = u8::from_str_radix(&hex[1..3], 16).unwrap();
            let g = u8::from_str_radix(&hex[3..5], 16).unwrap();
            let b = u8::from_str_radix(&hex[5..7], 16).unwrap();
            0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
        }
        fn contrast_ratio(a: &str, b: &str) -> f64 {
            let la = hex_luminance(a);
            let lb = hex_luminance(b);
            (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
        }

        // Continuous range 0.0..=1.0: strict R=G=B neutrality, clear surface hierarchy,
        // and high-contrast thumb/accent/on_accent separation in both light and dark modes.
        for step in 0..=20 {
            let b = step as f64 / 20.0;
            let pal: serde_json::Value =
                serde_json::from_str(&build_runtime_palette_json(b)).unwrap();
            let obj = pal.as_object().unwrap();
            for (role, pair) in obj {
                let dark = pair["dark"].as_str().unwrap();
                assert_eq!(dark.len(), 7, "role {role} dark hex invalid: {dark}");
                assert!(dark.starts_with('#'));
                let r = u8::from_str_radix(&dark[1..3], 16).unwrap();
                let g = u8::from_str_radix(&dark[3..5], 16).unwrap();
                let bl = u8::from_str_radix(&dark[5..7], 16).unwrap();
                assert_eq!(r, g, "role {role} at b={b} must be neutral (R=G): {dark}");
                assert_eq!(g, bl, "role {role} at b={b} must be neutral (G=B): {dark}");
            }
            for mode in ["light", "dark"] {
                let thumb = pal["control.thumb"][mode].as_str().unwrap();
                let accent = pal["accent"][mode].as_str().unwrap();
                let on_accent = pal["on_accent"][mode].as_str().unwrap();
                let panel = pal["surface.panel"][mode].as_str().unwrap();
                let track = pal["control.track"][mode].as_str().unwrap();
                let focus = pal["focus.indicator"][mode].as_str().unwrap();

                assert_ne!(
                    thumb, accent,
                    "control.thumb must differ from accent in {mode} mode at b={b}"
                );
                assert_ne!(
                    thumb, panel,
                    "control.thumb must differ from surface.panel in {mode} mode at b={b}"
                );
                assert_ne!(
                    thumb, track,
                    "control.thumb must differ from control.track in {mode} mode at b={b}"
                );
                assert!(
                    contrast_ratio(thumb, accent) >= 4.5,
                    "control.thumb ({thumb}) vs accent ({accent}) contrast too low in {mode} at b={b}: {:.2}",
                    contrast_ratio(thumb, accent)
                );
                assert!(
                    contrast_ratio(accent, on_accent) >= 4.5,
                    "accent ({accent}) vs on_accent ({on_accent}) contrast too low in {mode} at b={b}: {:.2}",
                    contrast_ratio(accent, on_accent)
                );
                assert!(
                    contrast_ratio(focus, panel) >= 4.5,
                    "focus.indicator ({focus}) vs surface.panel ({panel}) contrast too low in {mode} at b={b}: {:.2}",
                    contrast_ratio(focus, panel)
                );
            }
            // Dark mode monotonic elevation: canvas < panel < raised < thumb < track < border < accent
            let dark_gray = |role: &str| {
                u8::from_str_radix(&pal[role]["dark"].as_str().unwrap()[1..3], 16).unwrap()
            };
            assert!(dark_gray("surface.canvas") < dark_gray("surface.panel"));
            assert!(dark_gray("surface.panel") < dark_gray("surface.raised"));
            assert!(dark_gray("surface.raised") < dark_gray("control.thumb"));
            assert!(dark_gray("control.thumb") < dark_gray("control.track"));
            assert!(dark_gray("control.track") < dark_gray("control.border"));
            assert!(dark_gray("control.border") < dark_gray("accent"));
            assert!(dark_canvas_bg_rgb(b) < dark_ruler_bg_rgb(b));
        }
        assert_eq!(dark_canvas_bg_rgb(0.0), 0x141414);
        assert_eq!(dark_canvas_bg_rgb(1.0), 0x3C3C3C);

        // Engine commands + native bridge sync + companion JSON persistence
        let dir = std::env::temp_dir().join(format!(
            "misarin2-palette-bridge-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);

        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();
        assert_eq!(
            engine.state().preferences.dark_tone,
            DarkThemeTone::BalancedGray
        );
        assert!((engine.state().preferences.dark_brightness - 0.50).abs() < 1e-9);
        assert_eq!(misarin_bridge_dark_canvas_bg_rgb(), 0x282828);
        assert_eq!(misarin_bridge_dark_ruler_bg_rgb(), 0x323232);

        let rev_before = misarin_bridge_overlay_revision();
        engine
            .set_dark_theme_tone(DarkThemeTone::SoftNeutral)
            .unwrap();
        assert!(misarin_bridge_overlay_revision() > rev_before);
        assert_eq!(
            engine.state().preferences.dark_tone,
            DarkThemeTone::SoftNeutral
        );
        assert!((engine.state().preferences.dark_brightness - 0.80).abs() < 1e-9);
        assert_eq!(misarin_bridge_dark_canvas_bg_rgb(), 0x343434);
        assert_eq!(misarin_bridge_dark_ruler_bg_rgb(), 0x3F3F3F);

        engine.set_dark_brightness(0.25).unwrap();
        assert_eq!(
            engine.state().preferences.dark_tone,
            DarkThemeTone::DeepGraphite
        );
        assert_eq!(misarin_bridge_dark_canvas_bg_rgb(), 0x1E1E1E);
        assert_eq!(misarin_bridge_dark_ruler_bg_rgb(), 0x272727);

        // Reload engine from same directory: appearance_tuning.json restores 0.25 / DeepGraphite
        let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(
            reloaded.state().preferences.dark_tone,
            DarkThemeTone::DeepGraphite
        );
        assert!((reloaded.state().preferences.dark_brightness - 0.25).abs() < 1e-9);
        assert!(!reloaded.state().preferences.use_system_dynamic_color);
        assert!(!reloaded.state().preferences.runtime_palette_json.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn system_dynamic_color_toggles_runtime_palette_json_and_persists() {
        use super::resolve_runtime_palette_json;

        // Pure helper contract: off -> neutral darkroom JSON, on -> empty string
        let neutral = resolve_runtime_palette_json(false, 0.50);
        let parsed: serde_json::Value = serde_json::from_str(&neutral).unwrap();
        assert_eq!(parsed["surface.canvas"]["dark"], "#282828");
        assert_eq!(resolve_runtime_palette_json(true, 0.50), "");

        let dir = std::env::temp_dir().join(format!(
            "misarin2-dynamic-color-pref-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);

        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(!engine.state().preferences.use_system_dynamic_color);
        assert_eq!(
            engine.state().preferences.runtime_palette_json,
            resolve_runtime_palette_json(false, 0.50)
        );

        // Enable system dynamic color -> runtime_palette_json clears to ""
        engine.set_use_system_dynamic_color(true).unwrap();
        assert!(engine.state().preferences.use_system_dynamic_color);
        assert!(engine.state().preferences.runtime_palette_json.is_empty());

        // Persists across reload
        let mut reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(reloaded.state().preferences.use_system_dynamic_color);
        assert!(reloaded.state().preferences.runtime_palette_json.is_empty());

        // Disable restores neutral darkroom palette JSON
        reloaded.set_use_system_dynamic_color(false).unwrap();
        assert!(!reloaded.state().preferences.use_system_dynamic_color);
        assert_eq!(
            reloaded.state().preferences.runtime_palette_json,
            resolve_runtime_palette_json(false, 0.50)
        );

        // Reset defaults returns to false with neutral palette
        reloaded.set_use_system_dynamic_color(true).unwrap();
        reloaded.reset_preferences_to_default().unwrap();
        assert!(!reloaded.state().preferences.use_system_dynamic_color);
        assert!(!reloaded.state().preferences.runtime_palette_json.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

pub fn argb_to_hex(argb: u32) -> String {
    PaletteColor::from_argb32(argb).to_hex()
}

pub fn parse_hex_argb(hex: &str) -> Option<u32> {
    let clean = hex.trim().trim_start_matches('#');
    match clean.len() {
        6 => {
            let rgb = u32::from_str_radix(clean, 16).ok()?;
            Some(0xFF00_0000 | rgb)
        }
        8 => u32::from_str_radix(clean, 16).ok(),
        _ => None,
    }
}

pub fn rgb_to_hsv_f64(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let h = if delta == 0.0 {
        0.0
    } else if (max - rf).abs() < 1e-9 {
        60.0 * (((gf - bf) / delta) % 6.0)
    } else if (max - gf).abs() < 1e-9 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max == 0.0 { 0.0 } else { delta / max };
    (h, s, max)
}

pub fn hsv_to_argb(h: f64, s: f64, v: f64, alpha: u8) -> u32 {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let r = ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    let g = ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    let b = ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    ((alpha as u32) << 24) | (r << 16) | (g << 8) | b
}

/// Scan recent projects, stored autosave projects, and total autosave byte size off-lock.
pub fn scan_project_lists(
    store: &ProjectStore,
) -> (
    Option<Vec<ProjectRecordInfo>>,
    Option<Vec<ProjectRecordInfo>>,
    u64,
) {
    #[cfg(target_family = "wasm")]
    {
        let _ = store;
        (Some(Vec::new()), Some(Vec::new()), 0)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let recents = store.list_recent_projects().ok().map(|list| {
            list.into_iter()
                .map(|s| summary_to_record(s, 0, "recent"))
                .collect()
        });
        let autosaves = store.list_stored_projects().ok().map(|list| {
            list.into_iter()
                .map(|info| {
                    if let Some(summary) = info.summary {
                        summary_to_record(summary, info.file_size, "autosave")
                    } else {
                        ProjectRecordInfo {
                            id: info.file_name.clone(),
                            name: info.display_name,
                            path: info.path.to_string_lossy().into_owned(),
                            width: 0,
                            height: 0,
                            file_size_bytes: info.file_size as i64,
                            updated_at_micros: info.last_modified_micros,
                            preview_url: mem_images::blank_placeholder(),
                        }
                    }
                })
                .collect()
        });
        let total_bytes = store.autosave_directory_size_bytes();
        (recents, autosaves, total_bytes)
    }
}

/// Compare two project record lists by metadata (ignoring ephemeral versioned preview URLs).
pub fn project_lists_metadata_equal(a: &[ProjectRecordInfo], b: &[ProjectRecordInfo]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(x, y)| {
            x.id == y.id
                && x.name == y.name
                && x.path == y.path
                && x.width == y.width
                && x.height == y.height
                && x.file_size_bytes == y.file_size_bytes
                && x.updated_at_micros == y.updated_at_micros
        })
}

#[cfg(not(target_family = "wasm"))]
fn summary_to_record(summary: ProjectSummary, file_size: u64, bucket: &str) -> ProjectRecordInfo {
    let slot = format!("project/{bucket}/{}", summary.id);
    let settings_w = summary.settings.width.round().max(0.0) as u32;
    let settings_h = summary.settings.height.round().max(0.0) as u32;
    let preview_url = summary
        .preview_bytes
        .filter(|b| !b.is_empty())
        .map(|bytes| {
            if let Ok(decoded) = misa_rin_formats::export::decode_bitmap_image(&bytes) {
                let raw_max_side = if settings_w > 0
                    && settings_h > 0
                    && settings_w < decoded.width
                    && settings_h < decoded.height
                    && decoded.width % settings_w == 0
                    && decoded.height % settings_h == 0
                    && (decoded.width / settings_w) == (decoded.height / settings_h)
                {
                    settings_w.max(settings_h)
                } else {
                    crate::document::PROJECT_PREVIEW_MAX_SIDE
                };
                let (raw_w, raw_h, raw_rgba) = sample_rgba_raw_nearest(
                    &decoded.rgba,
                    decoded.width,
                    decoded.height,
                    raw_max_side,
                );
                mem_images::put_pixel_thumbnail(
                    &slot,
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    &decoded.rgba,
                    decoded.width,
                    decoded.height,
                )
            } else {
                mem_images::put_png(&slot, bytes)
            }
        })
        .unwrap_or_else(mem_images::blank_placeholder);
    ProjectRecordInfo {
        id: summary.id,
        name: summary.name,
        path: summary.path,
        width: summary.settings.width.round() as i64,
        height: summary.settings.height.round() as i64,
        file_size_bytes: file_size as i64,
        updated_at_micros: summary.updated_at_micros,
        preview_url,
    }
}

pub fn make_layer_from_rgba(
    name: impl Into<String>,
    rgba: &[u8],
    img_w: u32,
    img_h: u32,
    canvas_w: u32,
    canvas_h: u32,
) -> LiveLayer {
    let mut layer = LiveLayer::blank(name, canvas_w, canvas_h);
    let src_argb = rgba_to_argb(rgba);
    let off_x = ((canvas_w as i32 - img_w as i32) / 2).max(0) as usize;
    let off_y = ((canvas_h as i32 - img_h as i32) / 2).max(0) as usize;
    let cw = canvas_w as usize;
    let ch = canvas_h as usize;
    let sw = img_w as usize;
    let sh = img_h as usize;
    let dst_pixels = layer.pixels_mut();
    for y in 0..sh {
        let cy = off_y + y;
        if cy >= ch {
            break;
        }
        for x in 0..sw {
            let cx = off_x + x;
            if cx >= cw {
                break;
            }
            if let Some(&px) = src_argb.get(y * sw + x) {
                dst_pixels[cy * cw + cx] = px;
            }
        }
    }
    layer.id = generate_layer_id();
    layer.thumb_dirty = true;
    layer
}

#[cfg(target_family = "wasm")]
const WASM_PALETTE_LIBRARY_STORAGE_KEY: &str = "palettes_library.json";
#[cfg(target_family = "wasm")]
const WASM_BRUSH_LIBRARY_STORAGE_KEY: &str = "brush_library.json";

/// Build a single `PaletteSwatchInfo` with a deterministic permanently cached swatch PNG URL.
pub fn build_palette_swatch(
    prefix: &str,
    index: usize,
    argb: u32,
    name: String,
) -> PaletteSwatchInfo {
    let hex = argb_to_hex(argb);
    let trimmed_name = name.trim().to_string();
    let tooltip = if trimmed_name.is_empty() {
        hex.clone()
    } else {
        format!("{trimmed_name} · {hex}")
    };
    PaletteSwatchInfo {
        id: format!("{prefix}:{index}:{argb:08X}"),
        index: index as i64,
        argb: argb as i64,
        hex,
        name: trimmed_name,
        category: String::new(),
        group: String::new(),
        tone: String::new(),
        tone_label: String::new(),
        tooltip,
        image_url: mem_images::put_or_get_swatch_png(argb),
    }
}

fn palette_card_pack_sub_key<'a>(card_id: &'a str, pack_id: &str) -> &'a str {
    let Some(rest) = card_id.strip_prefix("pack:") else {
        return "default";
    };
    let Some(after_pack) = rest.strip_prefix(pack_id) else {
        return "default";
    };
    after_pack
        .strip_prefix(':')
        .filter(|s| !s.is_empty())
        .unwrap_or("default")
}

/// Construct a `PaletteCardInfo` from explicit `(argb, name)` entries.
pub fn create_palette_card_with_entries(
    id: String,
    name: impl Into<String>,
    is_builtin: bool,
    entries: &[(u32, String)],
    pos_x: f64,
    pos_y: f64,
) -> PaletteCardInfo {
    create_palette_card_with_entries_and_pack(
        id,
        name,
        is_builtin,
        String::new(),
        entries,
        pos_x,
        pos_y,
    )
}

/// Construct a `PaletteCardInfo` from explicit `(argb, name)` entries tagged with an optional store `pack_id`.
pub fn create_palette_card_with_entries_and_pack(
    id: String,
    name: impl Into<String>,
    is_builtin: bool,
    pack_id: String,
    entries: &[(u32, String)],
    pos_x: f64,
    pos_y: f64,
) -> PaletteCardInfo {
    let colors_argb: Vec<i64> = entries.iter().map(|(c, _)| *c as i64).collect();
    let colors_hex: Vec<String> = entries.iter().map(|(c, _)| argb_to_hex(*c)).collect();
    let swatches: Vec<PaletteSwatchInfo> = entries
        .iter()
        .enumerate()
        .map(|(idx, (c, swatch_name))| build_palette_swatch(&id, idx, *c, swatch_name.clone()))
        .collect();
    PaletteCardInfo {
        id,
        name: name.into(),
        is_builtin,
        pack_id,
        color_count: swatches.len() as i64,
        colors_argb,
        colors_hex,
        swatches,
        has_groups: false,
        categories: Vec::new(),
        selected_category: String::new(),
        groups: Vec::new(),
        show_tone_header: false,
        editing_swatch: None,
        pos_x,
        pos_y,
    }
}

pub fn create_palette_card_from_data(
    pal: &misa_rin_formats::palette::PaletteData,
    count_existing: usize,
) -> PaletteCardInfo {
    let id = format!("pal_{}", generate_project_id());
    let entries = pal.entries();
    let mut card = create_palette_card_with_entries(
        id,
        pal.name.clone(),
        false,
        &entries,
        32.0 + (count_existing as f64 * 24.0),
        80.0 + (count_existing as f64 * 24.0),
    );
    crate::palette_groups::apply(&mut card, &pal.groupings);
    card
}

pub fn create_palette_card(
    name: impl Into<String>,
    colors: &[PaletteColor],
    count_existing: usize,
) -> PaletteCardInfo {
    let id = format!("pal_{}", generate_project_id());
    let entries: Vec<(u32, String)> = colors
        .iter()
        .map(|c| (c.to_argb32(), String::new()))
        .collect();
    create_palette_card_with_entries(
        id,
        name,
        false,
        &entries,
        32.0 + (count_existing as f64 * 24.0),
        80.0 + (count_existing as f64 * 24.0),
    )
}

/// Synchronize `colors_argb`, `colors_hex`, `color_count`, and re-indexed `swatches` on a card.
pub fn rebuild_palette_card_swatches(card: &mut PaletteCardInfo) {
    card.editing_swatch = None;
    for (index, swatch) in card.swatches.iter_mut().enumerate() {
        swatch.index = index as i64;
        swatch.id = format!("{}:{index}:{:08X}", card.id, swatch.argb);
    }
    card.colors_argb = card.swatches.iter().map(|s| s.argb).collect();
    card.colors_hex = card.swatches.iter().map(|s| s.hex.clone()).collect();
    card.color_count = card.swatches.len() as i64;
}

fn palette_library_to_cards(lib: PaletteLibrary) -> (Vec<PaletteCardInfo>, String) {
    let cards: Vec<PaletteCardInfo> = lib
        .cards
        .into_iter()
        .enumerate()
        .map(|(i, stored)| {
            let id = if stored.id.trim().is_empty() {
                format!("pal_{}", generate_project_id())
            } else {
                stored.id
            };
            let entries: Vec<(u32, String)> = stored
                .swatches
                .iter()
                .map(|s| (s.argb, s.name.clone()))
                .collect();
            let pos_x = if stored.pos_x.is_finite() && stored.pos_x != 0.0 {
                stored.pos_x
            } else {
                32.0 + (i as f64 * 24.0)
            };
            let pos_y = if stored.pos_y.is_finite() && stored.pos_y != 0.0 {
                stored.pos_y
            } else {
                80.0 + (i as f64 * 24.0)
            };
            let pack_id = stored.pack_id.unwrap_or_else(|| {
                id.strip_prefix("pack:")
                    .map(|rest| rest.split(':').next().unwrap_or("").to_string())
                    .unwrap_or_default()
            });
            let mut card = create_palette_card_with_entries_and_pack(
                id,
                stored.name,
                stored.is_builtin,
                pack_id,
                &entries,
                pos_x,
                pos_y,
            );
            for (swatch, saved) in card.swatches.iter_mut().zip(stored.swatches) {
                swatch.category = saved.category;
                swatch.group = saved.group;
                swatch.tone = saved.tone;
            }
            card
        })
        .collect();
    let active_id = if cards.iter().any(|c| c.id == lib.active_palette_id) {
        lib.active_palette_id
    } else {
        cards.first().map(|c| c.id.clone()).unwrap_or_default()
    };
    (cards, active_id)
}

fn load_palette_library_cards(storage_path: &Path) -> (Vec<PaletteCardInfo>, String) {
    #[cfg(not(target_family = "wasm"))]
    {
        if let Ok(bytes) = std::fs::read(storage_path) {
            if !bytes.iter().all(|b| b.is_ascii_whitespace()) {
                if let Ok(lib) = parse_palette_library_json(&bytes) {
                    return palette_library_to_cards(lib);
                }
            }
        }
        palette_library_to_cards(default_builtin_palette_library())
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = storage_path;
        let store = bern::storage::Store::host();
        if let Ok(Some(bytes)) = store.read(WASM_PALETTE_LIBRARY_STORAGE_KEY) {
            if !bytes.iter().all(|b| b.is_ascii_whitespace()) {
                if let Ok(lib) = parse_palette_library_json(&bytes) {
                    return palette_library_to_cards(lib);
                }
            }
        }
        palette_library_to_cards(default_builtin_palette_library())
    }
}

impl CoreState {
    pub fn ensure_valid_active_palette(&mut self) {
        if self.palette_cards.is_empty() {
            self.active_palette_id.clear();
        } else if !self
            .palette_cards
            .iter()
            .any(|c| c.id == self.active_palette_id)
        {
            self.active_palette_id = self.palette_cards[0].id.clone();
        }
    }

    pub fn bump_palette_open_revision(&mut self) {
        self.panels.palette_open_revision = self.panels.palette_open_revision.saturating_add(1);
    }

    pub fn save_palette_library(&mut self) {
        self.palette_revision += 1;
        let lib = PaletteLibrary {
            version: PALETTE_LIBRARY_VERSION,
            active_palette_id: self.active_palette_id.clone(),
            cards: self
                .palette_cards
                .iter()
                .map(|card| StoredPaletteCard {
                    id: card.id.clone(),
                    name: card.name.clone(),
                    is_builtin: card.is_builtin,
                    pack_id: (!card.pack_id.trim().is_empty()).then(|| card.pack_id.clone()),
                    swatches: card
                        .swatches
                        .iter()
                        .map(|s| StoredPaletteSwatch {
                            argb: s.argb as u32,
                            name: s.name.clone(),
                            category: s.category.clone(),
                            group: s.group.clone(),
                            tone: s.tone.clone(),
                        })
                        .collect(),
                    pos_x: card.pos_x,
                    pos_y: card.pos_y,
                })
                .collect(),
        };
        let Ok(bytes) = serialize_palette_library_json(&lib) else {
            return;
        };
        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(parent) = self.palette_library_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&self.palette_library_path, &bytes);
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = bern::storage::Store::host().write(WASM_PALETTE_LIBRARY_STORAGE_KEY, &bytes);
        }
    }

    pub fn resolve_palette_card_index(&self, card_id: &str) -> Option<usize> {
        let target_id = if card_id.trim().is_empty() {
            self.active_palette_id.as_str()
        } else {
            card_id.trim()
        };
        if target_id.is_empty() {
            return None;
        }
        self.palette_cards.iter().position(|c| c.id == target_id)
    }

    pub fn add_palette_card_and_activate(&mut self, card: PaletteCardInfo, open_window: bool) {
        let id = card.id.clone();
        self.palette_cards.push(card);
        self.active_palette_id = id;
        self.save_palette_library();
        if open_window {
            self.bump_palette_open_revision();
        }
    }
}

pub const REF_CARD_ZOOM_MIN: f64 = 0.35;
pub const REF_CARD_ZOOM_MAX: f64 = 8.0;

pub fn create_reference_card(
    title: impl Into<String>,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    count_existing: usize,
    source_doc_id: Option<String>,
) -> LiveReferenceCard {
    let id = format!("ref_{}", generate_project_id());
    let image_url = mem_images::put_thumbnail(&format!("ref/{id}"), &rgba, width, height, 512);
    LiveReferenceCard {
        id,
        title: title.into(),
        img_width: width,
        img_height: height,
        revision: 1,
        rgba,
        image_url,
        source_doc_id,
        pos_x: 48.0 + (count_existing as f64 * 28.0),
        pos_y: 72.0 + (count_existing as f64 * 28.0),
        width: (width as f64).clamp(160.0, 360.0),
        height: (height as f64).clamp(160.0, 360.0),
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
    }
}

pub fn format_stroke_size_label(size: f64) -> String {
    let clean = round_stroke_width(size);
    if (clean - clean.round()).abs() < 1e-6 {
        format!("{}", clean.round() as i64)
    } else {
        format!("{clean:.1}")
    }
}

pub const VIEW_ZOOM_SLIDER_MIN: f64 = 0.05;
pub const VIEW_ZOOM_SLIDER_MAX: f64 = 32.0;

/// Map canvas view zoom (`0.05..=32.0`) logarithmically into slider position (`0.0..=1.0`),
/// allocating ~68% of the slider comfort range to the frequently used `5%–400%` zone.
pub fn zoom_to_log_pos(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return 0.0;
    }
    let clamped = zoom.clamp(VIEW_ZOOM_SLIDER_MIN, VIEW_ZOOM_SLIDER_MAX);
    let t =
        (clamped / VIEW_ZOOM_SLIDER_MIN).ln() / (VIEW_ZOOM_SLIDER_MAX / VIEW_ZOOM_SLIDER_MIN).ln();
    let pos = (t.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
    if pos == 0.0 { 0.0 } else { pos }
}

/// Inverse of `zoom_to_log_pos`: map slider position (`0.0..=1.0`) back to canvas view zoom (`0.05..=32.0`).
pub fn log_pos_to_zoom(pos: f64) -> f64 {
    if !pos.is_finite() {
        return 1.0;
    }
    let t = pos.clamp(0.0, 1.0);
    let raw = VIEW_ZOOM_SLIDER_MIN * (VIEW_ZOOM_SLIDER_MAX / VIEW_ZOOM_SLIDER_MIN).powf(t);
    raw.clamp(VIEW_ZOOM_SLIDER_MIN, VIEW_ZOOM_SLIDER_MAX)
}

pub fn size_to_log_pos(size: f64, min: f64, max: f64) -> f64 {
    if !size.is_finite() || max <= min || min <= 0.0 {
        return 0.0;
    }
    let clamped = size.clamp(min, max);
    let t = (clamped / min).ln() / (max / min).ln();
    let pos = (t.clamp(0.0, 1.0) * 10_000.0).round() / 100.0;
    if pos == 0.0 { 0.0 } else { pos }
}

pub fn log_pos_to_size(pos: f64, min: f64, max: f64) -> f64 {
    if !pos.is_finite() || max <= min || min <= 0.0 {
        return min;
    }
    let t = pos.clamp(0.0, 100.0) / 100.0;
    let raw = min * (max / min).powf(t);
    round_stroke_width_clamped(raw, min, max)
}

pub fn int_to_linear_pos(value: u8, max_val: u8) -> f64 {
    if max_val == 0 {
        return 0.0;
    }
    let t = (value.min(max_val) as f64) / (max_val as f64);
    let pos = (t * 10_000.0).round() / 100.0;
    if pos == 0.0 { 0.0 } else { pos }
}

pub fn linear_pos_to_int(pos: f64, max_val: u8) -> u8 {
    if !pos.is_finite() {
        return 0;
    }
    let t = pos.clamp(0.0, 100.0) / 100.0;
    (t * max_val as f64).round().clamp(0.0, max_val as f64) as u8
}

pub fn ratio_to_pct(ratio: f64) -> i64 {
    if !ratio.is_finite() {
        return 0;
    }
    (ratio.clamp(0.0, 1.0) * 100.0).round() as i64
}

pub fn pct_to_ratio(pct: f64) -> f64 {
    if !pct.is_finite() {
        return 0.0;
    }
    let p = pct.clamp(0.0, 100.0).round();
    if p == 0.0 { 0.0 } else { p / 100.0 }
}

pub fn step_ratio_by_delta(current_ratio: f64, delta: f64) -> f64 {
    if !delta.is_finite() || delta == 0.0 {
        return round_ratio(current_ratio);
    }
    let delta_pct = if delta.abs() < 1.0 {
        delta * 100.0
    } else {
        delta
    };
    let next_pct = (ratio_to_pct(current_ratio) as f64 + delta_pct)
        .round()
        .clamp(0.0, 100.0);
    pct_to_ratio(next_pct)
}

pub fn _keep_argb_helper(_pixels: &[u32]) -> Vec<u8> {
    argb_to_rgba(_pixels)
}

fn new_canvas_gcd(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

fn format_new_canvas_ratio(w: i64, h: i64) -> String {
    let w = w.max(1);
    let h = h.max(1);
    let g = new_canvas_gcd(w, h);
    let rw = w / g;
    let rh = h / g;
    if rw <= 21 && rh <= 21 {
        return format!("{rw}:{rh}");
    }
    let trim = |v: f64| -> String {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if w >= h {
        format!("{}:1", trim(w as f64 / h as f64))
    } else {
        format!("1:{}", trim(h as f64 / w as f64))
    }
}

pub(crate) fn compute_new_canvas_preview_metrics(w: i64, h: i64) -> (f64, f64, f64, f64, String) {
    const WELL_W: f64 = 629.0;
    const WELL_H: f64 = 356.0;
    const MAX_W: f64 = 516.0;
    const MAX_H: f64 = 274.0;

    let wf = w.clamp(1, 16000) as f64;
    let hf = h.clamp(1, 16000) as f64;
    let ratio = wf / hf;
    let (draw_w, draw_h) = if ratio >= MAX_W / MAX_H {
        (MAX_W, (MAX_W / ratio).round().max(4.0))
    } else {
        ((MAX_H * ratio).round().max(4.0), MAX_H)
    };
    let x = ((WELL_W - draw_w) * 0.5).round();
    let y = (((WELL_H - 16.0) - draw_h) * 0.5).round();
    let meta = format!(
        "{} × {} · {}",
        w.clamp(1, 16000),
        h.clamp(1, 16000),
        format_new_canvas_ratio(w, h)
    );
    (x, y, draw_w, draw_h, meta)
}

pub(crate) fn match_new_canvas_preset_id(w: i64, h: i64, clip_w: i64, clip_h: i64) -> String {
    const BUILTIN: &[(&str, i64, i64)] = &[
        ("sq-1024", 1024, 1024),
        ("sq-2048", 2048, 2048),
        ("sq-4096", 4096, 4096),
        ("scr-1080", 1920, 1080),
        ("scr-1440", 2560, 1440),
        ("scr-2160", 3840, 2160),
        ("prt-a4", 2480, 3508),
        ("prt-a5", 1748, 2480),
        ("prt-b5", 2150, 3035),
        ("px-128", 128, 128),
        ("px-64", 64, 64),
        ("px-32", 32, 32),
        ("px-16", 16, 16),
        ("px-8", 8, 8),
    ];
    for &(id, pw, ph) in BUILTIN {
        if w == pw && h == ph {
            return id.to_string();
        }
    }
    if clip_w > 0 && clip_h > 0 && w == clip_w && h == clip_h {
        return "clipboard".to_string();
    }
    String::new()
}

pub(crate) fn compute_new_canvas_thumb_size(w: i64, h: i64) -> (f64, f64) {
    const MAX_W: f64 = 30.0;
    const MAX_H: f64 = 26.0;
    let wf = w.clamp(1, 16000) as f64;
    let hf = h.clamp(1, 16000) as f64;
    let ratio = wf / hf;
    if ratio >= MAX_W / MAX_H {
        (MAX_W, (MAX_W / ratio).round().max(4.0))
    } else {
        ((MAX_H * ratio).round().max(4.0), MAX_H)
    }
}

pub(crate) fn build_new_canvas_presets(
    locale: &str,
    category: &NewCanvasCategory,
    selected_id: &str,
    clip_w: i64,
    clip_h: i64,
) -> Vec<NewCanvasPresetItem> {
    let pick = |zh_hans: &str, zh_hant: &str, en: &str, ja: &str, ko: &str| -> String {
        match locale {
            "zh-Hant" => zh_hant,
            "en" => en,
            "ja" => ja,
            "ko" => ko,
            _ => zh_hans,
        }
        .to_string()
    };

    let mut out = Vec::with_capacity(15);
    let show_all = *category == NewCanvasCategory::All;

    if show_all && clip_w > 0 && clip_h > 0 {
        let (tw, th) = compute_new_canvas_thumb_size(clip_w, clip_h);
        out.push(NewCanvasPresetItem {
            id: "clipboard".to_string(),
            name: pick(
                "剪贴板",
                "剪貼簿",
                "Clipboard",
                "クリップボード",
                "클립보드",
            ),
            size_label: format!("{clip_w}×{clip_h}"),
            width: clip_w,
            height: clip_h,
            thumb_width: tw,
            thumb_height: th,
            selected: selected_id == "clipboard",
            divider_after: true,
        });
    }

    let mut push_item = |id: &str, name: String, w: i64, h: i64| {
        let (tw, th) = compute_new_canvas_thumb_size(w, h);
        out.push(NewCanvasPresetItem {
            id: id.to_string(),
            name,
            size_label: format!("{w}×{h}"),
            width: w,
            height: h,
            thumb_width: tw,
            thumb_height: th,
            selected: selected_id == id,
            divider_after: false,
        });
    };

    if show_all || *category == NewCanvasCategory::Square {
        push_item(
            "sq-1024",
            pick("标准方形", "標準方形", "Square", "正方形", "정사각형"),
            1024,
            1024,
        );
        push_item(
            "sq-2048",
            pick(
                "高清方形",
                "高畫質方形",
                "HD Square",
                "高精細正方形",
                "고화질 정사각형",
            ),
            2048,
            2048,
        );
        push_item(
            "sq-4096",
            pick(
                "超清方形",
                "超清方形",
                "4K Square",
                "4K 正方形",
                "4K 정사각형",
            ),
            4096,
            4096,
        );
    }

    if show_all || *category == NewCanvasCategory::Screen {
        push_item(
            "scr-1080",
            pick(
                "1080p 宽屏",
                "1080p 寬螢幕",
                "1080p Widescreen",
                "1080p ワイド",
                "1080p 와이드",
            ),
            1920,
            1080,
        );
        push_item(
            "scr-1440",
            pick(
                "2K 宽屏",
                "2K 寬螢幕",
                "2K Widescreen",
                "2K ワイド",
                "2K 와이드",
            ),
            2560,
            1440,
        );
        push_item(
            "scr-2160",
            pick("4K 超清", "4K 超清", "4K UHD", "4K UHD", "4K UHD"),
            3840,
            2160,
        );
    }

    if show_all || *category == NewCanvasCategory::Print {
        push_item("prt-a4", "A4".to_string(), 2480, 3508);
        push_item("prt-a5", "A5".to_string(), 1748, 2480);
        push_item("prt-b5", "B5".to_string(), 2150, 3035);
    }

    if show_all || *category == NewCanvasCategory::Pixel {
        let px_name = pick(
            "像素画布",
            "像素畫布",
            "Pixel Canvas",
            "ピクセルキャンバス",
            "픽셀 캔버스",
        );
        push_item("px-128", px_name.clone(), 128, 128);
        push_item("px-64", px_name.clone(), 64, 64);
        push_item("px-32", px_name.clone(), 32, 32);
        push_item("px-16", px_name.clone(), 16, 16);
        push_item("px-8", px_name, 8, 8);
    }

    out
}

fn build_new_canvas_checker_png(pw: u32, ph: u32) -> Option<Vec<u8>> {
    let w = (pw.max(4) * 2).min(1080);
    let h = (ph.max(4) * 2).min(572);
    let cell: u32 = 16;
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h {
        let cy = y / cell;
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let is_border = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            let lum = if is_border {
                0x52u8
            } else if ((x / cell) + cy) % 2 == 0 {
                0xDCu8
            } else {
                0xB4u8
            };
            rgba[idx] = lum;
            rgba[idx + 1] = lum;
            rgba[idx + 2] = lum;
            rgba[idx + 3] = 0xFF;
        }
    }
    misa_rin_formats::export::encode_png_rgba_fast(&rgba, w, h).ok()
}

impl CoreState {
    pub fn prepare_new_canvas_dialog(&mut self) {
        let mut w = (self.prefs.new_canvas_width as i64).clamp(1, 16000);
        let mut h = (self.prefs.new_canvas_height as i64).clamp(1, 16000);
        let mut bg = self.prefs.new_canvas_background_color as i64;
        let mut title = String::new();

        if self.actions.modal_prefill.active {
            if self.actions.modal_prefill.width > 0 && self.actions.modal_prefill.height > 0 {
                w = self.actions.modal_prefill.width.clamp(1, 16000);
                h = self.actions.modal_prefill.height.clamp(1, 16000);
            }
            bg = self.actions.modal_prefill.background_argb;
            title = self.actions.modal_prefill.title.clone();
        }

        // Detect clipboard bitmap dimensions (OS clipboard first, then internal pixel cache).
        let (mut clip_w, mut clip_h) = (0i64, 0i64);
        if let Ok(Some(bytes)) = bern::platform::read_clipboard_image() {
            if !bytes.is_empty() {
                if let Ok(decoded) = misa_rin_formats::export::decode_bitmap_or_svg(
                    &bytes,
                    Some(self.svg_raster_size_px as u32),
                ) {
                    if decoded.width > 0
                        && decoded.height > 0
                        && decoded.width <= 16000
                        && decoded.height <= 16000
                    {
                        clip_w = decoded.width as i64;
                        clip_h = decoded.height as i64;
                    }
                }
            }
        }
        if clip_w == 0 {
            if let Some(ref cb) = self.clipboard {
                if cb.width > 0 && cb.height > 0 && cb.width <= 16000 && cb.height <= 16000 {
                    clip_w = cb.width as i64;
                    clip_h = cb.height as i64;
                }
            }
        }

        self.new_canvas.category = NewCanvasCategory::All;
        self.new_canvas.title = title;
        self.new_canvas.width = w;
        self.new_canvas.height = h;
        self.new_canvas.background_argb = bg;
        self.new_canvas.lock_aspect = false;
        self.new_canvas_aspect_ratio = w as f64 / h as f64;
        self.new_canvas.clipboard_width = clip_w;
        self.new_canvas.clipboard_height = clip_h;
        self.sync_new_canvas_preview(true);
    }

    pub fn sync_new_canvas_preview(&mut self, rematch_preset: bool) {
        let w = self.new_canvas.width.clamp(1, 16000);
        let h = self.new_canvas.height.clamp(1, 16000);
        self.new_canvas.width = w;
        self.new_canvas.height = h;
        let (px, py, pw, ph, meta) = compute_new_canvas_preview_metrics(w, h);
        self.new_canvas.preview_x = px;
        self.new_canvas.preview_y = py;
        self.new_canvas.preview_width = pw;
        self.new_canvas.preview_height = ph;
        self.new_canvas.preview_meta = meta;
        if rematch_preset {
            self.new_canvas.selected_preset_id = match_new_canvas_preset_id(
                w,
                h,
                self.new_canvas.clipboard_width,
                self.new_canvas.clipboard_height,
            );
        }
        self.ensure_new_canvas_checker_preview();
    }

    pub fn ensure_new_canvas_checker_preview(&mut self) {
        if self.new_canvas.background_argb != 0
            && !self.new_canvas.checker_preview_url.url.is_empty()
        {
            return;
        }
        let key = (
            self.new_canvas.preview_width.round().max(4.0) as u32,
            self.new_canvas.preview_height.round().max(4.0) as u32,
        );
        if self.new_canvas_checker_key == key && !self.new_canvas.checker_preview_url.url.is_empty()
        {
            return;
        }
        if let Some(png) = build_new_canvas_checker_png(key.0, key.1) {
            self.new_canvas.checker_preview_url =
                crate::mem_images::put_png("new_canvas/checker", png);
            self.new_canvas_checker_key = key;
        }
    }
}

#[cfg(test)]
mod new_canvas_tests {
    use super::*;

    #[test]
    fn pixel_presets_include_128_64_32_16_8_as_pixel_canvas() {
        let items = build_new_canvas_presets("zh-Hans", &NewCanvasCategory::Pixel, "px-16", 0, 0);
        let dims: Vec<(i64, i64)> = items.iter().map(|i| (i.width, i.height)).collect();
        assert_eq!(dims, vec![(128, 128), (64, 64), (32, 32), (16, 16), (8, 8)]);
        assert!(items.iter().all(|i| i.name == "像素画布"));
        assert!(items.iter().any(|i| i.id == "px-16" && i.selected));
    }

    #[test]
    fn preview_metrics_preserve_aspect_ratio_and_format_ratio() {
        let (_x, _y, pw, ph, meta) = compute_new_canvas_preview_metrics(1920, 1080);
        assert_eq!(meta, "1920 × 1080 · 16:9");
        assert!(pw > ph);
        let (_x2, _y2, pw2, ph2, meta2) = compute_new_canvas_preview_metrics(540, 960);
        assert_eq!(meta2, "540 × 960 · 9:16");
        assert!(ph2 > pw2);

        let (sq_w, sq_h) = compute_new_canvas_thumb_size(1024, 1024);
        assert_eq!((sq_w, sq_h), (26.0, 26.0));
        let (land_w, land_h) = compute_new_canvas_thumb_size(1920, 1080);
        assert!(land_w > land_h);
        let (port_w, port_h) = compute_new_canvas_thumb_size(2480, 3508);
        assert!(port_h > port_w);
    }
}
