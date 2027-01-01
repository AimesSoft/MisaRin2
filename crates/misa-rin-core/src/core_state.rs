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
#[cfg(not(target_family = "wasm"))]
use misa_rin_engine::api::cpu_filters::EdgeSofteningPreview;
use misa_rin_engine::{
    api::bucket_fill::{BucketPattern, BucketTextureKind},
    api::spray_scatter::{
        ScatterParticle, ScatterTextureKind, SprayHalftoneParams, SprayTextureKind,
        render_scatter_texture_preview_rgba, render_spray_texture_preview_rgba,
    },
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
        AppPreferences, AppearanceTuning, BUCKET_PATTERN_MAX_DENSITY, BUCKET_PATTERN_MAX_SIZE,
        BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MIN_SIZE, BucketSwallowColorLineMode,
        BucketTexturePreference, CanvasFilterMode as PrefCanvasFilterMode,
        DarkThemeTone as PrefDarkThemeTone, EncloseFillPreferences, EncloseMode as ModePref,
        EncloseTarget as TargetPref, ExitConfirmMode as PrefExitConfirmMode,
        LiquifyMode as PrefLiquifyMode, LiquifyOptions, LocaleOverride, PenStrokeSliderRange,
        SCATTER_MAX_ASPECT_RATIO, SCATTER_MAX_DENSITY, SCATTER_MAX_PARTICLE_SIZE,
        SCATTER_MIN_ASPECT_RATIO, SCATTER_MIN_DENSITY, SCATTER_MIN_PARTICLE_SIZE,
        SPRAY_SCREENTONE_MAX_SPACING, SPRAY_SCREENTONE_MIN_SPACING, ScatterTexturePreference,
        ShapeOriginPreference, SprayMode as PrefSprayMode, SprayTexturePreference,
        ThemeMode as PrefThemeMode, TouchActionBarMode as PrefTouchActionBarMode,
        WorkspaceLayoutPreference, round_ratio, round_stroke_width, round_stroke_width_clamped,
    },
    project_store::ProjectStore,
    rin::{CanvasTextData as RinTextData, generate_layer_id, generate_project_id},
};
use misa_rin_protocol::misarin::{
    AnimePoseBakeResolution, AnimePoseCameraPreset, AnimePoseLightingPreset, AnimePoseState,
    AppLocale, AppThemeMode, BakeAtmosphere, BakeGroundMaterial, BakePreset, BakeQuality,
    BakeResolution, BedrockActionsModalState, BedrockBakeState, BedrockModelKind, BedrockState,
    BedrockViewMode, BitmapExportFormat, BrushPatternInfo, BrushPresetInfo, BrushShapeInfo,
    BrushShapeKind, BucketTexture, CanvasFilterMode, CanvasTool, ColorPickerMode,
    ColorRangeEyedropperMode, ColorState, Cube3dTextState, CubeExportFormat, CubeMaterialFace,
    DarkThemeTone, DialogKind, EncloseMode, EncloseTarget, ExitConfirmMode, ExportDialogState,
    ExportModeKind, FilterKind, FilterSessionState, FloatingCardActionState, FloatingCardState,
    HandRefState, LassoModifier, LiquifyMode, NamedOption, NewCanvasCategory, NewCanvasPresetItem,
    NewCanvasState, OptionalFeaturesState, PaletteCardInfo, PaletteSwatchInfo, PencilAction,
    PerfMetrics, PluginModalFieldKind, PluginModalFieldState, PluginModalState, PreferenceItemId,
    PreferencesState, PreferencesTab, ProjectRecordInfo, ReferenceCardInfo, RenderDiag,
    ResampleMode, ScatterTexture, SelectionPenMode, SelectionShape, ShapeOrigin, ShapeVariant,
    SprayMode, SprayTexture, State, StrokeSliderRange, StylusTelemetry, SwallowColorLineMode,
    SymmetryMode, SymmetryState, TextAlign, TextLayerGuardState, TextOrientation, TextToolState,
    ToolSettings, TouchActionBarMode, TouchAssistState, TouchModifierKind, VectorPenMode,
    ViewTransformState, WorkspaceLayout, WorkspacePanelsState, WorkspaceTabSummary,
};
use serde_json::{Value, json};

#[cfg(not(target_family = "wasm"))]
use crate::document::{compute_filter_fast_preview, filter_fast_preview_dimensions};
use crate::{
    anime_pose_host::{
        ANIME_POSE_PLUGIN_ID, ANIME_POSE_STUDIO_VIEWPORT_ID, AnimePoseCardScene, AnimePoseHost,
        format_sun_time_label, render_params_for_card, render_params_from_state_with_pose,
        round_deg_1dp, round_slider_2dp, to_creative_hand_pose,
    },
    bedrock_host::{BedrockHost, default_bedrock_bake_state, resolve_bake_dimensions},
    clock::MonotonicInstant,
    cube3d_host::{Cube3dHost, default_cube_object, get_face_slot},
    document::{
        ActiveStrokeSession, ActiveTextPreview, BrushDrawParams, BrushRenderAssets,
        CurvePenInteractiveState, EyedropperCancelSnapshot, LAYER_THUMB_CHECKER_CELL,
        LAYER_THUMB_MAX_SIDE, LayerOverflowBuffer, LiveDocument, LiveLayer, LiveReferenceCard,
        NAV_THUMB_CHECKER_CELL, NAV_THUMB_MAX_SIDE, PendingTouchAction, PerspectivePenPreview,
        PressureSource, SelectionPreviewKind, SelectionPreviewOverlay, ShapePreviewOverlay,
        blend_from_rin, blend_to_rin, compute_layer_filter_preview, default_spray_settings,
        expand_brush_dabs_with_symmetry, expand_scatter_particles_with_symmetry,
        expand_spray_particles_with_symmetry, expand_stamp_points_with_symmetry,
        filter_is_identity, perspective_guide_eq, render_fallback_thumbnail_from_raw,
        sample_rgba_raw_nearest, sanitize_perspective_guide, symmetry_guide_lines,
        symmetry_transform_points, text_align_from_rin, text_align_to_rin,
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

/// Opens or activates the unified multi-instance borderless Bern utility window
/// (`Window(id: floating_3d_window, role: utility, multi: true)`) for a floating card
/// across all platforms (desktop, iOS/iPadOS, Android, and Web).
pub(crate) fn open_floating_card_window(card_id: &str) {
    if !card_id.is_empty() {
        bern::window::open_keyed("floating_3d_window", card_id);
    }
}

/// Closes the unified multi-instance borderless Bern utility window for a floating card.
pub(crate) fn close_floating_card_window(card_id: &str) {
    if !card_id.is_empty() {
        bern::window::close_keyed("floating_3d_window", card_id);
    }
}

mod brush_resize;
mod crop;
mod handref;
mod streamline;
pub(crate) use streamline::LiveStreamline;

mod assets_palettes;
mod brush_sync;
mod bucket_plaid;
mod gestures_overlay;
mod host_3d_cards;
mod host_anime_pose;
mod host_anime_pose_rig;
mod host_bedrock_cube;
mod init_docs;
mod new_canvas_helpers;
mod plugin_upload;
mod pointer_dispatch;
mod pointer_down;
mod pointer_down_tools;
mod pointer_move;
mod pointer_up;
mod pointer_up_tools;
mod pref_bridge;
mod reference_cards_clipboard;
mod snapshot;
mod state_accessors;
mod stroke_actions;
mod stroke_commit;
mod stroke_smoother;
mod stroke_tools;
mod text_session;
mod transactions;
mod types;
mod worker_3d_filters;
mod worker_bedrock;
mod worker_bedrock_bake;
mod worker_prefs_thumbs;

#[cfg(test)]
mod tests_misc;
#[cfg(test)]
mod tests_touch_commit;

#[cfg(target_family = "wasm")]
use assets_palettes::WASM_BRUSH_LIBRARY_STORAGE_KEY;
pub(crate) use assets_palettes::merge_platform_system_fonts;
pub use assets_palettes::{
    build_palette_swatch, create_palette_card, create_palette_card_from_data,
    create_palette_card_with_entries, create_palette_card_with_entries_and_pack,
    discover_assets_dir, discover_system_fonts, is_hidden_system_font_family,
    pick_default_text_font, project_lists_metadata_equal, rebuild_palette_card_swatches,
    scan_project_lists,
};
use assets_palettes::{load_palette_library_cards, merge_system_fonts, palette_card_pack_sub_key};

use brush_sync::encode_base64_standard;
#[cfg(not(target_family = "wasm"))]
pub use brush_sync::env_external_brush_resources;
pub use brush_sync::{
    brush_preset_from_info, brush_preset_to_info, brush_shape_from_proto, brush_shape_to_proto,
    collect_external_brush_resources_for_path,
};
pub use bucket_plaid::{
    BucketDragSession, PlaidEditorRuntime, plaid_bands_from_specs, plaid_color_mode_action_tag,
    plaid_color_mode_from_action_tag, plaid_color_mode_from_pref, plaid_color_mode_to_engine,
    plaid_color_mode_to_pref, round_plaid_angle_deg, round_plaid_tile_size,
};
#[cfg(not(target_family = "wasm"))]
use brush_sync::{collect_companion_brush_resources, collect_upload_dir_files};

pub use host_bedrock_cube::{
    build_bedrock_card_actions, build_bedrock_card_actions_localized,
    parse_floating_card_actions_json, parse_plugin_modal_fields_json,
};

#[cfg(test)]
use new_canvas_helpers::compute_new_canvas_thumb_size;
pub use new_canvas_helpers::{
    _keep_argb_helper, VIEW_ZOOM_SLIDER_MAX, VIEW_ZOOM_SLIDER_MIN, format_stroke_size_label,
    int_to_linear_pos, linear_pos_to_int, log_pos_to_size, log_pos_to_zoom, pct_to_ratio,
    ratio_to_pct, size_to_log_pos, step_ratio_by_delta, zoom_to_log_pos,
};
pub(crate) use new_canvas_helpers::{
    build_new_canvas_presets, compute_new_canvas_preview_metrics, match_new_canvas_preset_id,
};

pub(crate) use pref_bridge::liquify_mode_to_pref;
pub use pref_bridge::{
    argb_to_hex, bucket_density_to_pos, bucket_pos_to_density, bucket_texture_action_tag,
    bucket_texture_from_action_tag, bucket_texture_from_pref, bucket_texture_kind_from_pref,
    bucket_texture_to_pref, build_runtime_palette_json, canvas_filter_mode_from_pref,
    canvas_filter_mode_to_pref, dark_canvas_bg_rgb, dark_ruler_bg_rgb, dark_tone_from_pref,
    dark_tone_to_pref, exit_confirm_mode_from_pref, exit_confirm_mode_to_pref,
    format_bucket_pattern_size, hsv_to_argb, layout_from_pref, layout_to_pref, locale_from_pref,
    locale_to_pref, normalize_opaque_color_argb, parse_hex_argb, pos_to_range_u8,
    pos_to_scatter_angle, range_u8_to_pos, render_active_bucket_texture_preview,
    resolve_runtime_palette_json, rgb_to_hsv_f64, round_bucket_pattern_size_px,
    round_spray_screentone_spacing, scatter_angle_to_pos, scatter_texture_from_pref,
    scatter_texture_kind_from_pref, scatter_texture_to_pref, slider_range_from_pref,
    slider_range_to_pref, spray_mode_from_pref, spray_mode_to_pref, spray_texture_from_pref,
    spray_texture_to_pref, swallow_mode_from_pref, swallow_mode_to_pref, theme_from_pref,
    theme_to_pref, touch_action_bar_mode_from_pref, touch_action_bar_mode_to_pref,
};
use pref_bridge::{
    liquify_mode_from_pref, render_active_scatter_texture_preview,
    render_active_spray_texture_preview, render_bucket_texture_preview,
    render_scatter_texture_preview, render_spray_texture_preview,
};

pub use reference_cards_clipboard::{
    REF_CARD_ZOOM_MAX, REF_CARD_ZOOM_MIN, create_reference_card, make_layer_from_rgba,
    make_layer_from_rgba_at,
};

pub(crate) use stroke_smoother::{
    ActiveStrokeSmootherState, cubic_bezier_point, eval_cubic_hermite_radius,
};
use stroke_smoother::{
    CubicSmoothSample, bezier_controls_from_tangents, clamp_monotone_hermite_slopes,
    cubic_bezier_length_approx, cubic_tangent_between, cubic_tangent_is_zero,
    make_brush_dab_for_session, pchip_radius_slope, sample_brush_dabs_along_chord,
};

pub(crate) use types::PreferencesSnapshot;
pub use types::{
    BedrockCardScene, ClipboardPixels, DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER,
    DEVICE_TOUCH, GESTURE_PENCIL_DOUBLE_TAP, GESTURE_PENCIL_SQUEEZE, GESTURE_PINCH_PAN_ROTATE,
    GESTURE_THREE_FINGER_TAP_REDO, GESTURE_TWO_FINGER_FLICK_RESET, GESTURE_TWO_FINGER_TAP_UNDO,
    MOD_ALT, MOD_APPLE_HOST, MOD_CTRL, MOD_META, MOD_SECONDARY, MOD_SHIFT, MOD_SPACE,
    PENCIL_ACTION_DEFAULT, PENCIL_ACTION_EYEDROPPER, PENCIL_ACTION_IGNORE,
    PENCIL_ACTION_SWITCH_ERASER, PENCIL_ACTION_SWITCH_PREVIOUS, PENCIL_ACTION_TOGGLE_COLOR_PANEL,
    PENCIL_ACTION_UNDO, PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_INTERACTION_SQUEEZE,
    PENCIL_PHASE_BEGAN, PENCIL_PHASE_CANCELLED, PENCIL_PHASE_CHANGED, PENCIL_PHASE_ENDED,
    POINTER_CANCEL, POINTER_DOWN, POINTER_HOVER, POINTER_MOVE, POINTER_UP,
    PendingOpacityTransaction, PendingPerspectiveTransaction, PendingTextDraftTransaction,
    ResolvedBrushTip, TextLayerGuardRuntime, altitude_azimuth_to_tilt, tilt_to_altitude_azimuth,
};
use types::{device_type_name, monotonic_now_ms, pointer_kind_name};

pub(crate) use worker_3d_filters::{AnimePoseAsyncWorker, Cube3dAsyncWorker, FilterAsyncWorker};
#[cfg(not(target_family = "wasm"))]
use worker_3d_filters::{AnimePoseRenderJob, Cube3dRenderJob, FilterJob};

pub(crate) use worker_bedrock::BedrockAsyncWorker;
#[cfg(not(target_family = "wasm"))]
use worker_bedrock::{BedrockRenderJob, BedrockRenderTarget};

#[cfg(target_family = "wasm")]
pub(crate) use worker_bedrock_bake::WasmProgressiveBakeSession;
pub use worker_bedrock_bake::apply_atmosphere_to_bake_state;
#[cfg(not(target_family = "wasm"))]
pub(crate) use worker_bedrock_bake::gpu_preview_target_samples_for_quality;
pub(crate) use worker_bedrock_bake::{BedrockBakeAsyncWorker, preview_target_samples_for_quality};
#[cfg(not(target_family = "wasm"))]
use worker_bedrock_bake::{BedrockBakeJobKind, BedrockBakeRenderJob};

pub(crate) use worker_prefs_thumbs::ThumbDebouncer;
use worker_prefs_thumbs::downsample_rgba_max_side;
#[cfg(target_family = "wasm")]
use worker_prefs_thumbs::{
    WASM_APPEARANCE_TUNING_STORAGE_KEY, WASM_PREFERENCES_STORAGE_KEY,
    WASM_STYLUS_CURVE_MIGRATION_KEY,
};
pub use worker_prefs_thumbs::{
    enqueue_preferences_save, flush_preferences_for_path, migrate_legacy_wasm_stylus_curve,
};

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
    pub clipboard_revision: i64,
    pub has_os_clipboard_image: bool,
    pub os_clipboard_probe_available: bool,
    pub os_clipboard_synced_from_app: bool,
    pub last_clipboard_probe_ms: f64,
    pub touch_mod_shift: bool,
    pub touch_mod_alt: bool,
    pub touch_mod_ctrl: bool,
    pub touch_eyedropper_oneshot: bool,

    brush_resize: Option<brush_resize::BrushResize>,
    pub(crate) shortcut_profile: crate::shortcuts::ShortcutProfile,
    pub(crate) shortcut_offer: Option<(String, String)>,
    pub(crate) shortcut_conflict: String,
    pub(crate) shortcut_query: String,
    pub(crate) crop: Option<crop::CropSession>,
    pub active_tool: CanvasTool,
    pub previous_tool: CanvasTool,
    pub previous_non_eraser_tool: CanvasTool,
    pub shape_variant: ShapeVariant,
    pub selection_shape: SelectionShape,
    pub selection_additive: bool,
    pub selection_subtract: bool,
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
    pub bucket_solid_preview_url: bern::media::MediaSource,
    pub bucket_screentone_preview_url: bern::media::MediaSource,
    pub bucket_manga_grid_preview_url: bern::media::MediaSource,
    pub bucket_texture_preview_url: bern::media::MediaSource,
    pub plugin_bucket_plaid_presets: Vec<misa_rin_formats::bucket_plaid::BucketPlaidPreset>,
    pub custom_bucket_plaid_presets: Vec<misa_rin_formats::bucket_plaid::BucketPlaidPreset>,
    pub bucket_plaid_preset_previews: HashMap<String, bern::media::MediaSource>,
    pub bucket_plaid_active_preview: bern::media::MediaSource,
    pub plaid_editor: PlaidEditorRuntime,
    pub bucket_drag_session: Option<BucketDragSession>,
    pub next_custom_plaid_seq: u64,
    pub spray_solid_preview_url: bern::media::MediaSource,
    pub spray_screentone_preview_url: bern::media::MediaSource,
    pub spray_texture_preview_url: bern::media::MediaSource,
    pub scatter_circle_preview_url: bern::media::MediaSource,
    pub scatter_leaf_preview_url: bern::media::MediaSource,
    pub scatter_texture_preview_url: bern::media::MediaSource,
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
    /// Live canvas-space hover cursor position currently hovering over the canvas
    /// (cleared immediately on pointer cancel or active stroke contact).
    pub live_hover_cursor: Option<Point2>,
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
    pub anime_pose_studio_target_x: f64,
    pub anime_pose_studio_target_y: f64,
    pub anime_pose_studio_target_z: f64,
    pub anime_pose_studio_pan_drag_uv: Option<(f64, f64)>,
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
