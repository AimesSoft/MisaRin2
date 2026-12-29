//! `MisaRinEngine`: implements `misarin::Commands` and `misarin::Engine`, wiring all
//! protocol actions to `misa-rin-engine`, `misa-rin-formats`, `misa-rin-creative`,
//! `mem_images`, and `native_bridge`.

#[cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bern::CommandError;
use bern::prelude::Answer;
use misa_rin_creative::{PerspectiveGuideMode as CreativePerspectiveMode, Point2};
use misa_rin_formats::{
    actions::LayerTargetRef,
    blend::{argb_to_rgba, blend_argb, rgba_to_argb},
    brush_library::{BrushShape, BrushShapeFileType, convert_abr_bytes_to_mrb},
    export::{
        BitmapFormat, ExportMode, ExportOptions, ResampleFilter, decode_bitmap_or_svg,
        encode_png_rgba, export_document, import_image_as_document,
    },
    palette::{
        PaletteColor, PaletteFormat, build_gradient_palette_from_primary, export_palette,
        extract_palette_from_rgba, import_palette, is_builtin_palette_id,
    },
    preferences::{
        AppPreferences, AppearanceTuning, BUCKET_PATTERN_MAX_DENSITY, BUCKET_PATTERN_MAX_SIZE,
        BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MIN_SIZE, EncloseFillPreferences,
        EncloseMode as ModePref, EncloseTarget as TargetPref, SCATTER_MAX_ASPECT_RATIO,
        SCATTER_MAX_DENSITY, SCATTER_MAX_PARTICLE_SIZE, SCATTER_MIN_ASPECT_RATIO,
        SCATTER_MIN_DENSITY, SCATTER_MIN_PARTICLE_SIZE, SPRAY_SCREENTONE_MAX_SPACING,
        SPRAY_SCREENTONE_MIN_SPACING, ShapeOriginPreference, round_ratio, round_stroke_width,
        round_stroke_width_clamped, round_stylus_curve,
    },
    psd_export::{export_psd_bytes, import_psd_bytes},
    rin::{self, generate_project_id, now_micros},
    sai2::{export_sai2_bytes, import_sai2_bytes},
};
use misa_rin_protocol::misarin::{
    self, ActionLabelColor, ActionPlaybackMode, AnimePoseBakeResolution, AnimePoseCameraPreset,
    AnimePoseLightingPreset, AnimePoseRenderMode, AppLocale, AppThemeMode, BakeAtmosphere,
    BakeGroundMaterial, BakePreset, BakeQuality, BakeResolution, BatchDestinationKind,
    BatchSourceKind, BedrockBakeState, BedrockModelKind, BedrockViewMode, BitmapExportFormat,
    BlendMode, BrushPresetInfo, BrushShapeKind, BucketTexture, CanvasAnchor, CanvasFilterMode,
    CanvasTool,
    ColorPickerMode, ColorRangeEyedropperMode, ColorRangePreviewMode, ColorRangeSelectMode,
    ColorRangeThumbView, CommandPaletteEntry, CubeExportFormat, CubeMaterialFace,
    CubeMaterialMode,
    CubeMaterialSlotState, CubeOverlayKind, CubeTextObjectState, DarkThemeTone, DialogKind,
    EncloseMode, EncloseTarget, ExitConfirmMode, ExportDialogState, ExportModeKind, FilterKind,
    FilterSessionState, FloatingCardState, HandRefBakeResolution, HandRefGarmentKind,
    HandRefHandSide, HandRefHandStyle, HandRefHandsMode, HandRefShadingMode, HandRefShirtFit,
    HandRefShirtSleeve, HandRefSubject, HandRefUpperFigure, HandRefViewportTool, LiquifyMode,
    NamedOption, NewCanvasCategory, PaletteExportFormat, PencilAction, PerspectiveMode,
    PluginModalState, PreferenceItemId, PreferencesTab, ResampleMode, RuntimeLogEntry,
    RuntimeLogLevel, RuntimeLogSnapshot, ScatterTexture, SelectionPenMode, SelectionShape,
    ShapeOrigin, ShapeVariant, ShortcutPreset, SprayMode, SprayTexture, State, StrokeSliderRange, SwallowColorLineMode,
    SymmetryMode, TextAlign, TextOrientation, TextToolState, TouchActionBarMode,
    TouchModifierKind, VectorPenMode, WorkspaceLayout,
};
use serde_json::{Value, json};

#[cfg(not(target_family = "wasm"))]
use crate::core_state::{project_lists_metadata_equal, scan_project_lists};
use crate::{
    actions::{self, WaitingDialogTarget},
    core_state::{
        ClipboardPixels, CoreState, DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER,
        DEVICE_TOUCH, GESTURE_PENCIL_DOUBLE_TAP, GESTURE_PENCIL_SQUEEZE, GESTURE_PINCH_PAN_ROTATE,
        GESTURE_THREE_FINGER_TAP_REDO, GESTURE_TWO_FINGER_FLICK_RESET, GESTURE_TWO_FINGER_TAP_UNDO,
        PENCIL_ACTION_DEFAULT, PENCIL_ACTION_EYEDROPPER, PENCIL_ACTION_IGNORE,
        PENCIL_ACTION_SWITCH_ERASER, PENCIL_ACTION_SWITCH_PREVIOUS,
        PENCIL_ACTION_TOGGLE_COLOR_PANEL, PENCIL_ACTION_UNDO, PENCIL_INTERACTION_DOUBLE_TAP,
        PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_BEGAN, PENCIL_PHASE_CANCELLED,
        PENCIL_PHASE_CHANGED, PENCIL_PHASE_ENDED, POINTER_CANCEL, POINTER_DOWN, POINTER_HOVER,
        POINTER_MOVE, POINTER_UP, PendingOpacityTransaction, PendingPerspectiveTransaction,
        PendingTextDraftTransaction, argb_to_hex, brush_preset_from_info, brush_shape_to_proto,
        bucket_pos_to_density, bucket_texture_action_tag, bucket_texture_to_pref,
        pos_to_range_u8, pos_to_scatter_angle, round_spray_screentone_spacing,
        scatter_texture_to_pref, spray_texture_to_pref,
        build_bedrock_card_actions, build_palette_swatch, canvas_filter_mode_to_pref,
        create_palette_card, create_reference_card, dark_tone_to_pref, exit_confirm_mode_to_pref,
        layout_from_pref, layout_to_pref, linear_pos_to_int, locale_to_pref, log_pos_to_size,
        log_pos_to_zoom, make_layer_from_rgba, normalize_opaque_color_argb,
        parse_floating_card_actions_json, parse_hex_argb, parse_plugin_modal_fields_json,
        pct_to_ratio, rebuild_palette_card_swatches, round_bucket_pattern_size_px,
        slider_range_to_pref, spray_mode_to_pref, step_ratio_by_delta, swallow_mode_from_pref,
        swallow_mode_to_pref, theme_to_pref, touch_action_bar_mode_to_pref,
    },
    cube3d_host::{Cube3dHost, apply_face_slot, default_cube_object, get_face_slot},
    document::{
        LiveDocument, LiveLayer, blend_to_rin, perspective_guide_eq, sanitize_perspective_guide,
    },
    file_io, mem_images, native_bridge,
    plugin_manager::default_plugin_modal_state,
};

/// Main Bern application engine for MisaRin2.
pub struct MisaRinEngine {
    inner: Arc<Mutex<CoreState>>,
    state: State,
    last_wake_quiet: bool,
    synced_fonts_revision: u64,
    synced_actions_fp: u64,
    synced_render_backend_gen: u64,
    last_replay_timelapse_ms: f64,
    runtime_log_sub: Option<bern::logs::LogSubscription>,
    runtime_log_revision: i64,
    runtime_log_notice: String,
    synced_log_tail_sig: (u64, u64),
}

impl Default for MisaRinEngine {
    fn default() -> Self {
        Self::with_user_data_dir(None)
    }
}

impl Drop for MisaRinEngine {
    fn drop(&mut self) {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        // The native presenter retains the active core until another engine
        // registers. Flush recorded strokes while this engine still owns the
        // session, before a subsequent launch can read a stale action library.
        guard.actions.flush_pending_recording_save();
        guard.flush_preferences_sync();
    }
}

impl MisaRinEngine {
    /// Construct an engine using an optional isolated user data directory (ideal for tests).
    pub fn with_user_data_dir(user_data_dir: Option<PathBuf>) -> Self {
        let _ = bern::logs::install_log_bridge();
        native_bridge::set_waker(bern::wake::waker());
        let core = CoreState::initialize(user_data_dir);
        let mut synced_fonts_revision = 0;
        let mut synced_actions_fp = 0;
        let inner = Arc::new(Mutex::new(core));
        // Reset the active frame clock before taking the first UI snapshot.
        native_bridge::register_core(inner.clone());
        let synced_render_backend_gen = native_bridge::render_backend_generation();
        let synced_log_tail_sig = Self::current_log_tail_sig();
        let runtime_log_revision = synced_log_tail_sig.0.min(i64::MAX as u64) as i64;
        let mut state = {
            let guard = inner.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.attach_self_weak(Arc::downgrade(&inner));
            guard.build_protocol_state_reusing(
                None,
                &mut synced_fonts_revision,
                &mut synced_actions_fp,
            )
        };
        state.runtime_log_revision = runtime_log_revision;
        state.runtime_log_level = Self::from_bern_log_level(bern::logs::level());
        state.runtime_log_notice.clear();
        Self {
            inner,
            state,
            last_wake_quiet: false,
            synced_fonts_revision,
            synced_actions_fp,
            synced_render_backend_gen,
            last_replay_timelapse_ms: 0.0,
            runtime_log_sub: None,
            runtime_log_revision,
            runtime_log_notice: String::new(),
            synced_log_tail_sig,
        }
    }

    /// Re-register this engine instance as the active `native_bridge` target (useful in tests).
    pub fn bind_native_bridge(&self) {
        native_bridge::register_core(self.inner.clone());
    }

    /// Inspect the internal `Arc<Mutex<CoreState>>` for advanced host/test integration.
    pub fn shared_core(&self) -> Arc<Mutex<CoreState>> {
        self.inner.clone()
    }

    /// Reveal a recent/autosave project or local path in the OS file manager
    /// via `bern::platform::reveal_in_file_manager`.
    pub fn reveal_project_in_file_manager(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.reveal_project_in_file_manager(&path))
    }

    /// Refresh installed system font families & local file paths via
    /// `bern::platform::system_fonts()` (merged with `fontdb` fallback).
    pub fn refresh_system_fonts(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.refresh_system_fonts();
            Ok(())
        })
    }
}

#[derive(PartialEq)]
struct OverlayFingerprint {
    doc_width: u32,
    doc_height: u32,
    doc_overlay_rev: u64,
    active_tool: CanvasTool,
    dark_brightness_bits: u64,
    hover_active: bool,
    hover_x_bits: u64,
    hover_y_bits: u64,
    hover_z_bits: u64,
    hover_tilt_x_bits: u64,
    hover_tilt_y_bits: u64,
    hover_barrel_rotation_deg_bits: u64,
    hover_preview_enabled: bool,
    cursor_diam_bits: u64,
    selection_mask_ptr: usize,
    selection_preview_some: bool,
    polygon_pts_len: usize,
    shape_preview_some: bool,
    persp_pen_preview_some: bool,
    persp_visible: bool,
    persp_mode: u8,
    persp_horizon_bits: u64,
    persp_vp1: (u64, u64),
    persp_vp2: Option<(u64, u64)>,
    persp_vp3: Option<(u64, u64)>,
    ft_active: bool,
    ft_corners_bits: [[u64; 2]; 4],
    curve_pen_len: usize,
    curve_pen_active: bool,
    vector_pen_len: usize,
    vector_pen_closed: bool,
    vector_pen_selected: Option<usize>,
    vector_pen_rubber_band: bool,
    text_overlay_active: bool,
    text_session_seq: i64,
    text_len: usize,
    text_origin: (u64, u64),
    text_font_size_bits: u64,
    text_rotation_deg_bits: u64,
    text_is_box_mode: bool,
    text_has_preedit: bool,
    text_caret_rev: u64,
    text_hover_cursor: &'static str,
    text_vertical: bool,
    hover_text_layer_some: bool,
}

impl OverlayFingerprint {
    fn capture(core: &CoreState) -> Self {
        let doc = core.active_doc();
        let cursor_diam_bits = core.visible_brush_diameter().map_or(0, f64::to_bits);
        let persp_mode = match doc.perspective.mode {
            misa_rin_creative::PerspectiveGuideMode::Off => 0,
            misa_rin_creative::PerspectiveGuideMode::OnePoint => 1,
            misa_rin_creative::PerspectiveGuideMode::TwoPoint => 2,
            misa_rin_creative::PerspectiveGuideMode::ThreePoint => 3,
        };
        let (ft_active, ft_corners_bits) = if let Some(ft) = doc.free_transform.as_ref() {
            let c = ft.state.corners();
            (
                true,
                [
                    [c[0].x.to_bits(), c[0].y.to_bits()],
                    [c[1].x.to_bits(), c[1].y.to_bits()],
                    [c[2].x.to_bits(), c[2].y.to_bits()],
                    [c[3].x.to_bits(), c[3].y.to_bits()],
                ],
            )
        } else {
            (false, [[0; 2]; 4])
        };
        let text_overlay_active =
            core.active_tool == CanvasTool::Text && core.text_tool.session_active;
        Self {
            doc_width: doc.width,
            doc_height: doc.height,
            doc_overlay_rev: doc.overlay_revision,
            active_tool: core.active_tool.clone(),
            dark_brightness_bits: core.appearance_tuning.dark_brightness.to_bits(),
            hover_active: core.hover_active,
            hover_x_bits: core.hover_x.to_bits(),
            hover_y_bits: core.hover_y.to_bits(),
            hover_z_bits: core.hover_z.to_bits(),
            hover_tilt_x_bits: core.hover_tilt_x.to_bits(),
            hover_tilt_y_bits: core.hover_tilt_y.to_bits(),
            hover_barrel_rotation_deg_bits: core.hover_barrel_rotation_deg.to_bits(),
            hover_preview_enabled: core.apple_pencil_hover_preview_enabled,
            cursor_diam_bits,
            selection_mask_ptr: doc
                .selection_mask
                .as_ref()
                .map(|a| Arc::as_ptr(a) as usize)
                .unwrap_or(0),
            selection_preview_some: doc.selection_preview.is_some(),
            polygon_pts_len: doc.polygon_selection_points.len(),
            shape_preview_some: doc.shape_preview.is_some(),
            persp_pen_preview_some: doc.perspective_pen_preview.is_some(),
            persp_visible: doc.perspective.visible,
            persp_mode,
            persp_horizon_bits: doc.perspective.horizon_y.to_bits(),
            persp_vp1: (
                doc.perspective.vp1.x.to_bits(),
                doc.perspective.vp1.y.to_bits(),
            ),
            persp_vp2: doc.perspective.vp2.map(|p| (p.x.to_bits(), p.y.to_bits())),
            persp_vp3: doc.perspective.vp3.map(|p| (p.x.to_bits(), p.y.to_bits())),
            ft_active,
            ft_corners_bits,
            curve_pen_len: doc.curve_pen.len(),
            curve_pen_active: doc.curve_pen_state.anchor.is_some()
                || doc.curve_pen_state.placing_segment,
            vector_pen_len: doc.vector_pen.anchor_count(),
            vector_pen_closed: doc.vector_pen.closed,
            vector_pen_selected: doc.vector_pen.selected_anchor,
            vector_pen_rubber_band: core.vector_pen_rubber_band,
            text_overlay_active,
            text_session_seq: if text_overlay_active {
                core.text_tool.session_seq
            } else {
                0
            },
            text_len: if text_overlay_active {
                core.text_tool.text.len()
            } else {
                0
            },
            text_origin: if text_overlay_active {
                (
                    core.text_tool.origin_x.to_bits(),
                    core.text_tool.origin_y.to_bits(),
                )
            } else {
                (0, 0)
            },
            text_font_size_bits: if text_overlay_active {
                core.text_tool.font_size.to_bits()
            } else {
                0
            },
            text_rotation_deg_bits: if text_overlay_active {
                core.text_tool.rotation_deg.to_bits()
            } else {
                0
            },
            text_is_box_mode: text_overlay_active && core.text_tool.is_box_mode,
            text_has_preedit: text_overlay_active && core.text_editor.has_preedit(),
            text_caret_rev: if text_overlay_active {
                core.text_editor.caret_rev
            } else {
                0
            },
            text_hover_cursor: if text_overlay_active {
                core.text_editor.hover_cursor
            } else {
                ""
            },
            text_vertical: text_overlay_active
                && core.text_tool.orientation == TextOrientation::Vertical,
            hover_text_layer_some: core.hover_text_layer_id.is_some(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ViewportFingerprint {
    doc_width: u32,
    doc_height: u32,
    view_zoom_bits: u64,
    view_pan_x_bits: u64,
    view_pan_y_bits: u64,
    view_rotation_deg_bits: u64,
    flags: u8,
}

impl ViewportFingerprint {
    fn capture(core: &CoreState) -> Self {
        let doc = core.active_doc();
        let flags = u8::from(doc.pixel_grid_visible)
            | (u8::from(doc.mirror_preview) << 1)
            | (u8::from(doc.black_white_preview) << 2)
            | (u8::from(core.has_active_overlay()) << 3)
            | (u8::from(core.is_spraying()) << 4)
            | (u8::from(core.prefs.show_fps_overlay) << 5)
            | (u8::from(doc.tile_preview) << 6);
        Self {
            doc_width: doc.width,
            doc_height: doc.height,
            view_zoom_bits: doc.view_zoom.to_bits(),
            view_pan_x_bits: doc.view_pan_x.to_bits(),
            view_pan_y_bits: doc.view_pan_y.to_bits(),
            view_rotation_deg_bits: doc.view_rotation_deg.to_bits(),
            flags,
        }
    }
}

impl MisaRinEngine {
    fn update_enclose_settings(
        &mut self,
        update: impl FnOnce(&mut EncloseFillPreferences),
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            update(&mut core.prefs.enclose);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    /// Diameter edits do not touch layers, brushes, history or the pixel buffer.
    /// Keep the full transaction path when a separate state change needs publishing.
    fn update_brush_size(
        &mut self,
        edit: impl FnOnce(&mut CoreState) -> Result<(), CommandError>,
    ) -> Result<(), CommandError> {
        let mut core = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if core.bridge_mutated
            || core.actions.is_recording_active()
            || core.pending_opacity_undo.is_some()
            || core.pending_perspective_undo.is_some()
            || core.pending_text_draft_undo.is_some()
        {
            drop(core);
            return self.with_core(false, edit);
        }
        let diameter = core.visible_brush_diameter();
        edit(&mut core)?;
        // A committed value is immediately available to the next stroke and
        // command. Publish the toolbar readout with the next display callback.
        let tools = core.tool_settings();
        if self.state.tools != tools {
            self.state.tools = tools;
            native_bridge::request_brush_size_frame();
        }
        let refresh_cursor = diameter != core.visible_brush_diameter();
        drop(core);
        if refresh_cursor {
            native_bridge::bump_overlay_revision();
        }
        Ok(())
    }

    fn with_core<T>(
        &mut self,
        bump_canvas: bool,
        f: impl FnOnce(&mut CoreState) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        self.with_core_raw(bump_canvas, |core| {
            core.flush_pending_property_transactions();
            f(core)
        })
    }

    fn with_core_raw<T>(
        &mut self,
        bump_canvas: bool,
        f: impl FnOnce(&mut CoreState) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        native_bridge::set_waker(bern::wake::waker());
        let mut pixels_changed = false;
        let mut overlay_changed = false;
        let mut viewport_changed = false;
        let result = {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let prev_doc_id = guard.active_doc().id.clone();
            let prev_pixel_rev = guard.active_doc().pixel_revision;
            let prev_history_rev = guard.active_doc().history_revision;
            let prev_selected_layer_id = guard.active_doc().selected_layer_id.clone();
            let prev_layer_count = guard.active_doc().layers.len();
            let prev_status_notice = guard.status_notice.clone();
            let prev_sel_layer_props = guard.active_doc().selected_layer().map(|l| {
                (
                    l.name.clone(),
                    l.blend_mode.clone(),
                    l.clipping_mask,
                    l.visible,
                    (l.opacity * 100.0).round() as i32,
                )
            });
            let prev_tl_frames = guard
                .timelapse
                .docs
                .get(&prev_doc_id)
                .map_or(0, |m| m.total_frames);
            let overlay_before = OverlayFingerprint::capture(&guard);
            let viewport_before = ViewportFingerprint::capture(&guard);
            let res = guard.with_selection_display_update(f);
            if res.is_ok() {
                let doc_switched = guard.active_doc().id != prev_doc_id;
                #[cfg(not(target_family = "wasm"))]
                if doc_switched
                    || guard.active_doc().selected_layer_id != prev_selected_layer_id
                    || guard.active_doc().pixel_revision != prev_pixel_rev
                    || !matches!(guard.active_tool, CanvasTool::Pen | CanvasTool::Eraser)
                {
                    guard.hover_copy = None;
                }
                if doc_switched {
                    let new_doc_id = guard.active_doc().id.clone();
                    guard.timelapse.on_active_doc_switched(&new_doc_id);
                    guard.ensure_active_doc_timelapse();
                    guard.dismiss_text_layer_guard();
                    guard.invalidate_filter_jobs();
                    guard.requeue_active_filter_if_pending();
                    guard.active_doc_mut().mark_present_full_dirty();
                } else {
                    let cur_history_rev = guard.active_doc().history_revision;
                    let cur_layer_count = guard.active_doc().layers.len();
                    let cur_selected_layer_id = guard.active_doc().selected_layer_id.clone();
                    let cur_sel_layer_props = guard.active_doc().selected_layer().map(|l| {
                        (
                            l.name.clone(),
                            l.blend_mode.clone(),
                            l.clipping_mask,
                            l.visible,
                            (l.opacity * 100.0).round() as i32,
                        )
                    });
                    let cur_tl_frames = guard
                        .timelapse
                        .docs
                        .get(&prev_doc_id)
                        .map_or(0, |m| m.total_frames);
                    let tl_already_recorded = cur_tl_frames != prev_tl_frames;
                    let layer_props_changed = cur_sel_layer_props != prev_sel_layer_props;
                    let history_or_layer_changed = cur_history_rev != prev_history_rev
                        || cur_layer_count != prev_layer_count
                        || cur_selected_layer_id != prev_selected_layer_id
                        || layer_props_changed;
                    if !tl_already_recorded
                        && history_or_layer_changed
                        && guard.active_doc().filter_backup.is_none()
                        && guard.active_doc().free_transform.is_none()
                    {
                        let now_ms = crate::clock::now_monotonic_ms();
                        let allow_tl = !guard.actions.is_replaying
                            || (now_ms - self.last_replay_timelapse_ms).abs() >= 120.0;
                        if allow_tl {
                            if guard.actions.is_replaying {
                                self.last_replay_timelapse_ms = now_ms;
                            }
                            let fresh_notice = if guard.status_notice != prev_status_notice {
                                guard.status_notice.as_str()
                            } else {
                                ""
                            };
                            let pixels_mutated =
                                guard.active_doc().pixel_revision != prev_pixel_rev;
                            let action_evt = infer_command_timelapse_event(
                                fresh_notice,
                                prev_layer_count,
                                cur_layer_count,
                                &prev_sel_layer_props,
                                &cur_sel_layer_props,
                                cur_selected_layer_id != prev_selected_layer_id,
                                pixels_mutated,
                                guard.prefs.primary_color,
                            );
                            guard.capture_active_timelapse_commit(0, None, action_evt, true);
                        }
                    }
                }
                pixels_changed = guard.active_doc().pixel_revision != prev_pixel_rev;
                if pixels_changed || doc_switched {
                    guard.schedule_live_bedrock_texture_sync_if_needed();
                }
                overlay_changed =
                    doc_switched || OverlayFingerprint::capture(&guard) != overlay_before;
                viewport_changed =
                    doc_switched || ViewportFingerprint::capture(&guard) != viewport_before;
                guard.sync_thumbnail_refresh_if_needed();
                #[cfg(target_family = "wasm")]
                guard.flush_pending_thumbnails_sync();
                guard.sync_cpu_sampling_enabled();
                self.synced_render_backend_gen = native_bridge::render_backend_generation();
                self.state = guard.build_protocol_state_reusing(
                    Some(&mut self.state),
                    &mut self.synced_fonts_revision,
                    &mut self.synced_actions_fp,
                );
                Self::apply_runtime_log_state_fields(
                    &mut self.state,
                    self.runtime_log_revision,
                    &self.runtime_log_notice,
                );
                guard.sync_text_editing_flag();
            }
            res
        };
        if result.is_ok() {
            if viewport_changed {
                native_bridge::bump_viewport_revision();
            }
            if overlay_changed {
                native_bridge::bump_overlay_revision();
            }
            if bump_canvas || pixels_changed {
                native_bridge::bump_revision();
            }
        }
        result
    }

    pub(crate) fn save_document_at(
        core: &mut CoreState,
        index: usize,
    ) -> Result<String, CommandError> {
        #[cfg(target_family = "wasm")]
        {
            let mut project = core.build_project_document_for_save_at(index);
            project.updated_at_micros = now_micros();
            let bytes = rin::encode(&project)
                .map_err(|e| CommandError::new("save_failed", e.to_string()))?;
            let target = match core.documents[index].path.as_deref() {
                Some(p) if p.starts_with("save:") => p.to_string(),
                _ => {
                    let stem = core.suggested_document_stem_at(index);
                    file_io::download_target(&stem, "rin")
                }
            };
            let display = file_io::write_bytes(&target, &bytes)?;
            let doc = &mut core.documents[index];
            if target.starts_with("save:") {
                doc.path = Some(target);
            }
            doc.mark_saved();
            Ok(display)
        }

        #[cfg(not(target_family = "wasm"))]
        {
            let mut project = core.build_project_document_for_save_at(index);
            if let Some(ref existing_path) = project.path {
                if existing_path.starts_with("save:") || existing_path.starts_with("download:") {
                    project.updated_at_micros = now_micros();
                    let bytes = rin::encode(&project)
                        .map_err(|e| CommandError::new("save_failed", e.to_string()))?;
                    let target = file_io::normalize_download_ext(existing_path, "rin");
                    let display = file_io::write_bytes(&target, &bytes)?;
                    core.documents[index].mark_saved();
                    return Ok(display);
                }
            }
            let saved = if let Some(ref existing_path) = project.path {
                let local_target = bern::files::file_path(existing_path)
                    .unwrap_or_else(|| PathBuf::from(existing_path));
                core.project_store.save_document_as(&project, &local_target)
            } else {
                core.project_store.save_document(&project)
            }
            .map_err(|e| CommandError::new("save_failed", e.to_string()))?;
            let doc = &mut core.documents[index];
            doc.path = saved.path.clone();
            doc.mark_saved();
            Ok(saved.path.unwrap_or(saved.name))
        }
    }

    pub(crate) fn open_file_into_core(
        core: &mut CoreState,
        path_str: &str,
    ) -> Result<(), CommandError> {
        let display_name = file_io::display_name(path_str);
        let ext = file_io::extension_lower(path_str);
        let stem = Path::new(&display_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        #[cfg(not(target_family = "wasm"))]
        let local_path: Option<PathBuf> = if file_io::is_url_target(path_str) {
            bern::files::file_path(path_str)
        } else {
            Some(PathBuf::from(path_str))
        };
        #[cfg(target_family = "wasm")]
        let local_path: Option<PathBuf> = None;

        match ext.as_str() {
            "rin" => {
                let bytes = file_io::read_bytes(path_str)?;
                let resolved_path_str = local_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned());
                let mut project = rin::decode(&bytes, resolved_path_str.clone())
                    .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
                let embedded_tl = project.timelapse_bundle.take();
                #[cfg(not(target_family = "wasm"))]
                if let Some(ref p_str) = resolved_path_str {
                    let _ = core.project_store.recent_index().touch(p_str);
                }
                // 首次建图时就解析附加人偶，避免内嵌人头先生成不含身体的渲染缓存。
                let doc = LiveDocument::from_project_document_with_resolver(
                    project,
                    core.effective_locale_tag(),
                    &mut |id, path| core.plugins.read_plugin_asset_bytes(id, path),
                );
                let opened_doc_id = doc.id.clone();
                core.documents.push(doc);
                core.active_doc_index = core.documents.len() - 1;
                if let Some(bundle) = embedded_tl {
                    let auto_rec = core.appearance_tuning.timelapse_auto_record;
                    let default_res = crate::timelapse::resolution_from_u8(
                        core.appearance_tuning.timelapse_default_resolution,
                    );
                    core.timelapse.import_embedded_bundle(
                        &opened_doc_id,
                        &bundle,
                        auto_rec,
                        default_res,
                    );
                } else {
                    core.ensure_active_doc_timelapse();
                }
                if core.active_doc().has_pending_thumbnail_update() {
                    core.active_doc_mut().refresh_thumbnails();
                }
                core.dismiss_text_layer_guard();
                core.refresh_project_lists();
                core.status_notice = format!("已打开工程: {display_name}");
                Ok(())
            }
            "psd" => {
                let bytes = file_io::read_bytes(path_str)?;
                let project = import_psd_bytes(&bytes, stem.as_deref())
                    .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
                let doc = LiveDocument::from_project_document(project);
                core.documents.push(doc);
                core.active_doc_index = core.documents.len() - 1;
                core.dismiss_text_layer_guard();
                core.status_notice = format!("已导入 PSD: {display_name}");
                Ok(())
            }
            "sai2" => {
                let bytes = file_io::read_bytes(path_str)?;
                let project = import_sai2_bytes(&bytes, stem.as_deref())
                    .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
                let doc = LiveDocument::from_project_document(project);
                core.documents.push(doc);
                core.active_doc_index = core.documents.len() - 1;
                core.dismiss_text_layer_guard();
                core.status_notice = format!("已导入 SAI2: {display_name}");
                Ok(())
            }
            "svg" => {
                core.pending_svg_path = Some(path_str.to_string());
                core.active_dialog = DialogKind::SvgRasterSize;
                core.status_notice = "请选择 SVG 栅格化尺寸".to_string();
                Ok(())
            }
            "mrb" => {
                let bytes = file_io::read_bytes(path_str)?;
                let preset = core
                    .brush_library
                    .import_mrb_bytes(&bytes)
                    .map_err(|e| CommandError::new("brush_import_failed", e.to_string()))?;
                core.brush_library.select_preset(&preset.id);
                core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
                core.sync_brush_editor_draft_from_id(&preset.id);
                core.save_brush_library_state_wasm_if_needed();
                core.status_notice = format!("已导入笔刷: {}", preset.name);
                Ok(())
            }
            "abr" => {
                let bytes = file_io::read_bytes(path_str)?;
                let mut used_ids: std::collections::HashSet<String> = core
                    .brush_library
                    .presets()
                    .iter()
                    .map(|p| p.id.clone())
                    .collect();
                let mut used_names: std::collections::HashSet<String> = core
                    .brush_library
                    .presets()
                    .iter()
                    .map(|p| p.name.clone())
                    .collect();
                let res = convert_abr_bytes_to_mrb(
                    &bytes,
                    Some(&display_name),
                    &mut used_ids,
                    &mut used_names,
                )
                .map_err(|e| CommandError::new("brush_import_failed", e.to_string()))?;
                let mut count = 0usize;
                for pkg in res.packages {
                    if let Ok(preset) = core.brush_library.import_mrb_bytes(&pkg.package_bytes) {
                        core.brush_library.select_preset(&preset.id);
                        count += 1;
                    }
                }
                let sel_id = core.brush_library.selected_id().to_string();
                let preset = core.active_brush_preset();
                core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
                core.sync_brush_editor_draft_from_id(&sel_id);
                core.save_brush_library_state_wasm_if_needed();
                core.status_notice = format!("已从 ABR 导入 {count} 个笔刷");
                Ok(())
            }
            "kpp" => {
                let bytes = file_io::read_bytes(path_str)?;
                let resources = crate::core_state::collect_external_brush_resources_for_path(
                    local_path.as_deref(),
                );
                let (preset, warnings) = core
                    .import_kpp_bytes_into_library(&bytes, Some(&display_name), Some(&resources))
                    .map_err(|e| CommandError::new("brush_import_failed", e))?;
                if preset.pattern_enabled {
                    core.refresh_brush_pattern_previews();
                }
                core.brush_library.select_preset(&preset.id);
                core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
                core.sync_brush_editor_draft_from_id(&preset.id);
                core.save_brush_library_state_wasm_if_needed();
                core.status_notice = if warnings.is_empty() {
                    format!("已导入 KPP 笔刷: {}", preset.name)
                } else {
                    format!(
                        "已导入 KPP 笔刷: {}（{} 条提示：{}）",
                        preset.name,
                        warnings.len(),
                        warnings[0]
                    )
                };
                Ok(())
            }
            "bundle" => {
                let bytes = file_io::read_bytes(path_str)?;
                let resources = crate::core_state::collect_external_brush_resources_for_path(
                    local_path.as_deref(),
                );
                let (presets, pat_cnt, warnings) = core
                    .import_kpp_bundle_bytes_into_library(
                        &bytes,
                        Some(&display_name),
                        Some(&resources),
                    )
                    .map_err(|e| CommandError::new("brush_import_failed", e))?;
                if pat_cnt > 0 {
                    core.refresh_brush_pattern_previews();
                }
                if let Some(last) = presets.last() {
                    core.brush_library.select_preset(&last.id);
                    core.prefs.pen_antialias_level = last.antialias_level.clamp(0, 9) as u8;
                    core.sync_brush_editor_draft_from_id(&last.id);
                }
                core.save_brush_library_state_wasm_if_needed();
                core.status_notice = if warnings.is_empty() {
                    format!(
                        "已从笔刷包导入 {} 个笔刷、{} 个纸张纹理",
                        presets.len(),
                        pat_cnt
                    )
                } else {
                    format!(
                        "已从笔刷包导入 {} 个笔刷（{} 条提示）",
                        presets.len(),
                        warnings.len()
                    )
                };
                Ok(())
            }
            "myb" => {
                let bytes = file_io::read_bytes(path_str)?;
                let preset = core
                    .import_myb_bytes_into_library(&bytes, Some(&display_name))
                    .map_err(|e| CommandError::new("brush_import_failed", e))?;
                core.brush_library.select_preset(&preset.id);
                core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
                core.sync_brush_editor_draft_from_id(&preset.id);
                core.save_brush_library_state_wasm_if_needed();
                core.status_notice = format!("已导入 MyPaint 笔刷: {}", preset.name);
                Ok(())
            }
            "atn" | "mra" => {
                let bytes = file_io::read_bytes(path_str)?;
                let count = core
                    .actions
                    .import_bytes(&bytes, &ext, Some(&display_name))
                    .map_err(|e| CommandError::new("action_import_failed", e))?;
                core.actions.open_panel();
                core.status_notice = format!("已导入动作文件 ({count} 组): {display_name}");
                Ok(())
            }
            "gpl" | "ase" | "aseprite" | "json" => Self::import_palette_into_core(core, path_str),
            _ => {
                let bytes = file_io::read_bytes(path_str)?;
                let title = stem.as_deref().unwrap_or("导入图像");
                let project = import_image_as_document(
                    &bytes,
                    Some(title),
                    Some(core.svg_raster_size_px as u32),
                    false,
                )
                .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
                let doc = LiveDocument::from_project_document(project);
                core.documents.push(doc);
                core.active_doc_index = core.documents.len() - 1;
                core.dismiss_text_layer_guard();
                core.status_notice = format!("已打开图像: {display_name}");
                Ok(())
            }
        }
    }

    pub(crate) fn import_palette_into_core(
        core: &mut CoreState,
        path_str: &str,
    ) -> Result<(), CommandError> {
        let display_name = file_io::display_name(path_str);
        let ext = file_io::extension_lower(path_str);
        let stem = Path::new(&display_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let bytes = file_io::read_bytes(path_str)?;
        let pal = import_palette(&bytes, &ext, stem.as_deref())
            .map_err(|e| CommandError::new("palette_import_failed", e.to_string()))?;
        let card = crate::core_state::create_palette_card_from_data(&pal, core.palette_cards.len());
        let name = card.name.clone();
        let count = card.color_count;
        core.add_palette_card_and_activate(card, true);
        core.status_notice = format!("已导入调色盘: {name} ({count} 色)");
        Ok(())
    }
}

impl misarin::Engine for MisaRinEngine {
    fn state(&self) -> &State {
        &self.state
    }

    fn wake(&mut self) {
        let waker = bern::wake::waker();
        if self.runtime_log_sub.is_none() {
            if let Some(log_waker) = waker.clone() {
                self.runtime_log_sub = Some(bern::logs::subscribe_waker(log_waker));
            }
        }
        native_bridge::set_waker(waker);
        let opened = bern::files::take_opened();
        let perf_updated = native_bridge::take_perf_wake_pending();
        let size_updated = native_bridge::take_brush_size_frame();
        let backend_gen = native_bridge::render_backend_generation();
        let log_tail_sig = Self::current_log_tail_sig();
        let log_level_now = Self::from_bern_log_level(bern::logs::level());
        let mut logs_updated = false;
        if log_tail_sig != self.synced_log_tail_sig {
            self.synced_log_tail_sig = log_tail_sig;
            self.runtime_log_revision = self.runtime_log_revision.saturating_add(1);
            logs_updated = true;
        }
        if self.state.runtime_log_level != log_level_now {
            logs_updated = true;
        }
        let mut opened_any = false;
        let mut actions_pixels_changed = false;
        let mut actions_overlay_changed = false;
        let mut actions_viewport_changed = false;
        {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let mut changed = guard.bridge_mutated;
            guard.bridge_mutated = false;

            let guard_before = guard
                .text_layer_guard
                .as_ref()
                .map(|g| (g.generation, g.remaining_ms.to_bits()));
            let _ = guard.tick_text_layer_guard(None);
            let guard_after = guard
                .text_layer_guard
                .as_ref()
                .map(|g| (g.generation, g.remaining_ms.to_bits()));
            if guard_before != guard_after {
                changed = true;
            }

            if guard.refresh_os_clipboard_image_flag(false) {
                changed = true;
            }

            let cur_ui_lang = bern::platform::ui_language();
            if cur_ui_lang != guard.last_ui_language {
                guard.last_ui_language = cur_ui_lang;
                guard.refresh_for_locale_change();
                changed = true;
            }

            for url in opened {
                if Self::open_file_into_core(&mut guard, &url).is_ok() {
                    changed = true;
                    opened_any = true;
                }
            }

            if guard.appearance_tuning.feature_plugins {
                let plugin_poll = guard.plugins.poll_background_work();
                if plugin_poll.installed_plugins_changed {
                    guard.sync_pack_brush_localizations();
                    guard.reload_3d_plugin_hosts();
                }
                if !plugin_poll.pending_brush_imports.is_empty() {
                    guard.import_pending_plugin_brushes(plugin_poll.pending_brush_imports);
                    guard.sync_brush_pack_plugins();
                    changed = true;
                } else if plugin_poll.installed_plugins_changed {
                    if guard.sync_brush_pack_plugins() > 0 {
                        changed = true;
                    }
                }
                if !plugin_poll.pending_palette_imports.is_empty() {
                    guard.import_pending_plugin_palettes(plugin_poll.pending_palette_imports, true);
                    guard.sync_palette_pack_plugins();
                    changed = true;
                } else if plugin_poll.installed_plugins_changed {
                    if guard.sync_palette_pack_plugins() > 0 {
                        changed = true;
                    }
                }
                if plugin_poll.state_changed {
                    if !guard.plugins.last_notice.is_empty() {
                        guard.status_notice = guard.plugins.last_notice.clone();
                    }
                    changed = true;
                }
            }

            let prev_doc_id = guard.active_doc().id.clone();
            let prev_pixel_rev = guard.active_doc().pixel_revision;
            let overlay_before = OverlayFingerprint::capture(&guard);
            let viewport_before = ViewportFingerprint::capture(&guard);
            if guard.with_selection_display_update(actions::advance_actions) {
                changed = true;
                #[cfg(not(target_family = "wasm"))]
                {
                    guard.hover_copy = None;
                }
                let doc_switched = guard.active_doc().id != prev_doc_id;
                if doc_switched {
                    guard.dismiss_text_layer_guard();
                    guard.invalidate_filter_jobs();
                    guard.requeue_active_filter_if_pending();
                    guard.active_doc_mut().mark_present_full_dirty();
                }
                actions_pixels_changed =
                    doc_switched || guard.active_doc().pixel_revision != prev_pixel_rev;
                actions_overlay_changed =
                    doc_switched || OverlayFingerprint::capture(&guard) != overlay_before;
                actions_viewport_changed =
                    doc_switched || ViewportFingerprint::capture(&guard) != viewport_before;
            }

            let tl_poll = guard.timelapse.poll_export_job();
            if tl_poll.changed {
                changed = true;
            }
            if let Some(notice) = tl_poll.notice {
                guard.status_notice = notice;
            }

            if guard.timelapse.preview_playing
                && !guard.timelapse.exporting
                && guard.active_dialog == DialogKind::Timelapse
            {
                let doc_id = guard.active_doc().id.clone();
                let now_ms = crate::clock::now_monotonic_ms();
                let core = &mut *guard;
                if core
                    .timelapse
                    .tick_preview_playback(&doc_id, now_ms, &mut core.text_engine)
                {
                    changed = true;
                }
            }

            #[cfg(target_family = "wasm")]
            let mut async_non_pointer_mutated = opened_any || actions_pixels_changed;
            if guard.poll_handref_background_tasks() {
                changed = true;
                #[cfg(target_family = "wasm")]
                {
                    async_non_pointer_mutated = true;
                }
            }
            if guard.poll_anime_pose_background_tasks() {
                changed = true;
                #[cfg(target_family = "wasm")]
                {
                    async_non_pointer_mutated = true;
                }
            }

            guard.sync_thumbnail_refresh_if_needed();
            // On WASM, defer stroke-end thumbnail PNG encoding to `canvas.web.js`'s 120ms idle
            // debounce (`bridge.flushThumbnails()`) so rapid continuous sketching never stalls on
            // pointerup; non-stroke UI commands still flush immediately inside `mutate()`, and
            // async non-pointer wakes (actions/opened files/3D background renders) flush here.
            #[cfg(target_family = "wasm")]
            if async_non_pointer_mutated
                && !guard.is_thumbnail_refresh_deferred()
                && guard.flush_pending_thumbnails_sync()
            {
                changed = true;
            }
            if changed {
                let prev_perf = self.state.perf.clone();
                guard.sync_cpu_sampling_enabled();
                self.synced_render_backend_gen = backend_gen;
                self.state = guard.build_protocol_state_reusing(
                    Some(&mut self.state),
                    &mut self.synced_fonts_revision,
                    &mut self.synced_actions_fp,
                );
                Self::apply_runtime_log_state_fields(
                    &mut self.state,
                    self.runtime_log_revision,
                    &self.runtime_log_notice,
                );
                // During an active freehand stroke, keep the HUD PerfMetrics snapshot
                // frozen between 2 Hz perf samples so mid-stroke wakes do not churn
                // cosmic-text layout every frame. On stroke commit (`POINTER_UP`) or
                // non-stroke mutations, publish the fresh snapshot immediately so
                // stroke latency and canvas revision stay consistent with state.
                if !perf_updated
                    && guard.is_freehand_stroke_active()
                    && self.state.perf.enabled == prev_perf.enabled
                {
                    self.state.perf = prev_perf;
                }
                self.last_wake_quiet = false;
            } else {
                // Multiple track changes in one frame publish one snapshot of the latest
                // size. A commit may have already published it before this wake.
                self.last_wake_quiet = true;
                if logs_updated {
                    Self::apply_runtime_log_state_fields(
                        &mut self.state,
                        self.runtime_log_revision,
                        &self.runtime_log_notice,
                    );
                    self.last_wake_quiet = false;
                }
                if size_updated {
                    let tools = guard.tool_settings();
                    let display = CoreState::brush_size_display(&tools);
                    if self.state.tools != tools {
                        self.state.tools = tools;
                        self.last_wake_quiet = false;
                    }
                    if self.state.brush_size_display != display {
                        self.state.brush_size_display = display;
                        self.last_wake_quiet = false;
                    }
                }
                if backend_gen != self.synced_render_backend_gen {
                    self.synced_render_backend_gen = backend_gen;
                    let render_diag = guard.render_diag();
                    if self.state.render_diag != render_diag {
                        self.state.render_diag = render_diag;
                        self.last_wake_quiet = false;
                    }
                }
            }
            if perf_updated {
                let perf = guard.perf_metrics(self.state.canvas_revision);
                if self.state.perf != perf {
                    self.state.perf = perf;
                    self.last_wake_quiet = false;
                }
            }
            guard.sync_text_editing_flag();
        }
        if opened_any || actions_viewport_changed {
            native_bridge::bump_viewport_revision();
        }
        if opened_any || actions_overlay_changed {
            native_bridge::bump_overlay_revision();
        }
        if opened_any || actions_pixels_changed {
            native_bridge::bump_revision();
        }
    }

    fn quiet(&self) -> bool {
        self.last_wake_quiet
    }
}

impl MisaRinEngine {
    pub(crate) fn filter_fonts(&self, query: &str) -> Vec<NamedOption> {
        const DEFAULT_VISIBLE_LIMIT: usize = 80;
        const SEARCH_RESULT_LIMIT: usize = 120;

        let needle = query.trim().to_lowercase();
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let all_fonts = &guard.cached_font_items;

        if needle.is_empty() {
            let active = guard.text_tool.font_family.as_str();
            let mut result: Vec<NamedOption> = all_fonts
                .iter()
                .take(DEFAULT_VISIBLE_LIMIT)
                .cloned()
                .collect();
            if !active.is_empty() && !result.iter().any(|item| item.name == active) {
                if let Some(found) = all_fonts.iter().find(|item| item.name == active) {
                    if result.len() >= DEFAULT_VISIBLE_LIMIT {
                        result.pop();
                    }
                    result.insert(0, found.clone());
                }
            }
            return result;
        }

        let mut prefix_matches = Vec::new();
        let mut contains_matches = Vec::new();
        for item in all_fonts {
            let lower = item.name.to_lowercase();
            if lower.starts_with(&needle) {
                prefix_matches.push(item.clone());
                if prefix_matches.len() >= SEARCH_RESULT_LIMIT {
                    break;
                }
            } else if prefix_matches.len() + contains_matches.len() < SEARCH_RESULT_LIMIT
                && lower.contains(&needle)
            {
                contains_matches.push(item.clone());
            }
        }
        let remaining = SEARCH_RESULT_LIMIT.saturating_sub(prefix_matches.len());
        prefix_matches.extend(contains_matches.into_iter().take(remaining));
        prefix_matches
    }

    fn to_bern_log_level(level: RuntimeLogLevel) -> bern::logs::Level {
        match level {
            RuntimeLogLevel::Trace => bern::logs::Level::Trace,
            RuntimeLogLevel::Debug => bern::logs::Level::Debug,
            RuntimeLogLevel::Info => bern::logs::Level::Info,
            RuntimeLogLevel::Warn => bern::logs::Level::Warn,
            RuntimeLogLevel::Error => bern::logs::Level::Error,
        }
    }

    fn from_bern_log_level(level: bern::logs::Level) -> RuntimeLogLevel {
        match level {
            bern::logs::Level::Trace => RuntimeLogLevel::Trace,
            bern::logs::Level::Debug => RuntimeLogLevel::Debug,
            bern::logs::Level::Info => RuntimeLogLevel::Info,
            bern::logs::Level::Warn => RuntimeLogLevel::Warn,
            bern::logs::Level::Error => RuntimeLogLevel::Error,
        }
    }

    fn runtime_log_level_label(level: bern::logs::Level) -> &'static str {
        match level {
            bern::logs::Level::Trace => "TRACE",
            bern::logs::Level::Debug => "DEBUG",
            bern::logs::Level::Info => "INFO",
            bern::logs::Level::Warn => "WARN",
            bern::logs::Level::Error => "ERROR",
        }
    }

    fn format_log_time(timestamp_ms: i64) -> String {
        let total_secs = timestamp_ms.div_euclid(1_000);
        let millis = timestamp_ms.rem_euclid(1_000);
        let sec_of_day = total_secs.rem_euclid(86_400);
        let hour = sec_of_day / 3_600;
        let minute = (sec_of_day % 3_600) / 60;
        let second = sec_of_day % 60;
        format!("{hour:02}:{minute:02}:{second:02}.{millis:03}")
    }

    fn current_log_tail_sig() -> (u64, u64) {
        let page = bern::logs::query(&bern::logs::LogQuery::tail(1));
        let tail_entry_seq = page.entries.last().map(|entry| entry.seq).unwrap_or(0);
        (page.latest_seq, tail_entry_seq)
    }

    fn build_runtime_log_query(
        level: RuntimeLogLevel,
        keyword: &str,
        limit: i64,
    ) -> bern::logs::LogQuery {
        let mut q = if limit > 0 {
            bern::logs::LogQuery::tail(limit.clamp(1, 4_000) as usize)
        } else {
            bern::logs::LogQuery::default()
        };
        q = q.min_level(Self::to_bern_log_level(level));
        if !keyword.trim().is_empty() {
            q = q.keyword(keyword);
        }
        q
    }

    fn apply_runtime_log_state_fields(state: &mut State, revision: i64, notice: &str) {
        state.runtime_log_revision = revision;
        state.runtime_log_level = Self::from_bern_log_level(bern::logs::level());
        state.runtime_log_notice = notice.to_string();
    }

    fn sync_runtime_log_state_fields(&mut self) {
        Self::apply_runtime_log_state_fields(
            &mut self.state,
            self.runtime_log_revision,
            &self.runtime_log_notice,
        );
    }

    pub(crate) fn query_runtime_logs(
        level: RuntimeLogLevel,
        keyword: &str,
        limit: i64,
    ) -> RuntimeLogSnapshot {
        let effective_limit = if limit <= 0 {
            400
        } else {
            limit.clamp(1, 2_000)
        };
        let filter = Self::build_runtime_log_query(level, keyword, effective_limit);
        let page = bern::logs::query(&filter);
        let visible_latest_seq = page
            .entries
            .last()
            .map(|entry| entry.seq)
            .unwrap_or(page.latest_seq);
        let entries: Vec<RuntimeLogEntry> = page
            .entries
            .into_iter()
            .map(|entry| {
                let raw_line = entry.format_line();
                RuntimeLogEntry {
                    seq: entry.seq.min(i64::MAX as u64) as i64,
                    time: Self::format_log_time(entry.timestamp_ms),
                    level: Self::from_bern_log_level(entry.level),
                    level_label: Self::runtime_log_level_label(entry.level).to_string(),
                    source: entry.source.as_str().to_string(),
                    target: entry.target,
                    message: entry.message,
                    raw_line,
                }
            })
            .collect();
        let count = entries.len() as i64;
        RuntimeLogSnapshot {
            entries,
            latest_seq: visible_latest_seq.min(i64::MAX as u64) as i64,
            dropped: page.dropped.min(i64::MAX as u64) as i64,
            count,
        }
    }

    pub(crate) fn search_command_palette(&self, query: &str) -> Vec<CommandPaletteEntry> {
        let core = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        crate::command_palette_search::search_commands(&core, query)
    }

    pub(crate) fn active_ids_for_command_palette(&self) -> (String, String) {
        let core = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let doc = core.active_doc();
        let selected_layer_id = doc
            .selected_layer()
            .map(|l| l.id.clone())
            .unwrap_or_default();
        let selected_brush_id = core.brush_library.selected_id().to_string();
        (selected_layer_id, selected_brush_id)
    }

    pub(crate) fn bump_command_palette_close_revision(&mut self) {
        let _ = self.with_core(false, |core| {
            core.panels.command_palette_close_revision = core
                .panels
                .command_palette_close_revision
                .saturating_add(1);
            Ok(())
        });
    }

    pub(crate) fn open_palette_window_from_command_palette(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bump_palette_open_revision();
            Ok(())
        })
    }

    pub(crate) fn open_reference_window_from_command_palette(
        &mut self,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.panels.reference_open_revision =
                core.panels.reference_open_revision.saturating_add(1);
            Ok(())
        })
    }
}

impl misarin::Queries for MisaRinEngine {
    fn search_fonts(&self, query: String, answer: Answer<Vec<NamedOption>>) {
        answer.ok(self.filter_fonts(&query));
    }

    fn search_commands(&self, query: String, answer: Answer<Vec<CommandPaletteEntry>>) {
        answer.ok(self.search_command_palette(&query));
    }

    fn runtime_logs(
        &self,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
        answer: Answer<RuntimeLogSnapshot>,
    ) {
        answer.ok(Self::query_runtime_logs(level, &keyword, limit));
    }
}

impl misarin::Commands for MisaRinEngine {
    // =========================================================================
    // Workspace, Tabs & Dialogs
    // =========================================================================

    fn new_canvas(&mut self, width: i64, height: i64) -> Result<(), CommandError> {
        let (bg, title) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let locale = g.effective_locale_tag();
            (
                g.prefs.new_canvas_background_color as i64,
                crate::i18n::untitled_canvas_title(locale, g.documents.len() + 1),
            )
        };
        self.new_canvas_with_options(title, width, height, bg)
    }

    fn new_canvas_with_options(
        &mut self,
        title: String,
        width: i64,
        height: i64,
        background_argb: i64,
    ) -> Result<(), CommandError> {
        if width <= 0 || height <= 0 || width > 16000 || height > 16000 {
            return Err(CommandError::invalid_params(
                "canvas dimensions must be in 1..=16000",
            ));
        }
        self.with_core(true, |core| {
            let _ = core.commit_text_session();
            let locale = core.effective_locale_tag();
            let name = if title.trim().is_empty() {
                crate::i18n::untitled_canvas_title(locale, core.documents.len() + 1)
            } else {
                title
            };
            let doc = LiveDocument::new_localized(
                name.clone(),
                width as u32,
                height as u32,
                background_argb as u32,
                locale,
            );
            core.documents.push(doc);
            core.active_doc_index = core.documents.len() - 1;
            core.dismiss_text_layer_guard();
            core.reset_symmetry_axis_to_active_doc();
            core.export_options.width = width;
            core.export_options.height = height;
            core.active_dialog = DialogKind::None;
            core.status_notice =
                crate::i18n::notice_new_canvas_created(locale, width as u32, height as u32);
            core.actions.record_command(
                "misarin.new_canvas_with_options",
                json!({
                    "title": name,
                    "width": width,
                    "height": height,
                    "background_argb": background_argb,
                }),
                None,
                "新建画布",
                format!("{width} × {height} px"),
                vec![
                    format!("标题: {name}"),
                    format!("尺寸: {width} × {height} px"),
                ],
                true,
            );
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::Dialog(DialogKind::NewCanvas))
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    fn set_new_canvas_category(&mut self, category: NewCanvasCategory) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.category = category;
            Ok(())
        })
    }

    fn set_new_canvas_title(&mut self, title: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.title = title;
            Ok(())
        })
    }

    fn select_new_canvas_preset(
        &mut self,
        preset_id: String,
        width: i64,
        height: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let w = width.clamp(1, 16000);
            let h = height.clamp(1, 16000);
            core.new_canvas.width = w;
            core.new_canvas.height = h;
            core.new_canvas_aspect_ratio = w as f64 / h as f64;
            core.new_canvas.selected_preset_id = preset_id;
            core.sync_new_canvas_preview(false);
            Ok(())
        })
    }

    fn set_new_canvas_width(&mut self, width: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let w = width.clamp(1, 16000);
            core.new_canvas.width = w;
            if core.new_canvas.lock_aspect {
                let ratio = core.new_canvas_aspect_ratio.max(1e-6);
                core.new_canvas.height = ((w as f64) / ratio).round().clamp(1.0, 16000.0) as i64;
            } else {
                core.new_canvas_aspect_ratio = w as f64 / core.new_canvas.height.max(1) as f64;
            }
            core.sync_new_canvas_preview(true);
            Ok(())
        })
    }

    fn set_new_canvas_height(&mut self, height: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let h = height.clamp(1, 16000);
            core.new_canvas.height = h;
            if core.new_canvas.lock_aspect {
                let ratio = core.new_canvas_aspect_ratio.max(1e-6);
                core.new_canvas.width = ((h as f64) * ratio).round().clamp(1.0, 16000.0) as i64;
            } else {
                core.new_canvas_aspect_ratio = core.new_canvas.width.max(1) as f64 / h as f64;
            }
            core.sync_new_canvas_preview(true);
            Ok(())
        })
    }

    fn swap_new_canvas_dimensions(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            std::mem::swap(&mut core.new_canvas.width, &mut core.new_canvas.height);
            core.new_canvas_aspect_ratio =
                core.new_canvas.width.max(1) as f64 / core.new_canvas.height.max(1) as f64;
            core.sync_new_canvas_preview(true);
            Ok(())
        })
    }

    fn toggle_new_canvas_lock_aspect(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.lock_aspect = !core.new_canvas.lock_aspect;
            if core.new_canvas.lock_aspect {
                core.new_canvas_aspect_ratio =
                    core.new_canvas.width.max(1) as f64 / core.new_canvas.height.max(1) as f64;
            }
            Ok(())
        })
    }

    fn set_new_canvas_background(&mut self, background_argb: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.background_argb = background_argb;
            core.ensure_new_canvas_checker_preview();
            Ok(())
        })
    }

    fn confirm_new_canvas(&mut self) -> Result<(), CommandError> {
        let (title, width, height, background_argb) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                g.new_canvas.title.clone(),
                g.new_canvas.width,
                g.new_canvas.height,
                g.new_canvas.background_argb,
            )
        };
        self.new_canvas_with_options(title, width, height, background_argb)
    }

    fn switch_tab(&mut self, tab_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let _ = core.commit_text_session();
            let pos = core
                .documents
                .iter()
                .position(|d| d.id == tab_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到目标标签页"))?;
            core.active_doc_index = pos;
            core.dismiss_text_layer_guard();
            let (dw, dh) = {
                let doc = core.active_doc();
                (doc.width as i64, doc.height as i64)
            };
            core.export_options.width = dw;
            core.export_options.height = dh;
            Ok(())
        })
    }

    fn close_tab(&mut self, tab_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let _ = core.commit_text_session();
            let Some(pos) = core.documents.iter().position(|d| d.id == tab_id) else {
                return Err(CommandError::new("not_found", "未找到目标标签页"));
            };
            core.freeze_reference_cards_for_doc(&tab_id);
            core.dismiss_text_layer_guard();
            core.invalidate_filter_jobs();
            if core.documents.len() == 1 {
                let locale = core.effective_locale_tag();
                let w = u32::from(core.prefs.new_canvas_width).clamp(1, 16000);
                let h = u32::from(core.prefs.new_canvas_height).clamp(1, 16000);
                let bg = core.prefs.new_canvas_background_color;
                core.documents[0] = LiveDocument::new_localized(
                    crate::i18n::untitled_canvas_title(locale, 1),
                    w,
                    h,
                    bg,
                    locale,
                );
                core.active_doc_index = 0;
                return Ok(());
            }
            core.documents.remove(pos);
            if core.active_doc_index >= core.documents.len() {
                core.active_doc_index = core.documents.len() - 1;
            }
            Ok(())
        })
    }

    fn reorder_tabs(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let len = core.documents.len();
            if from_index < 0
                || to_index < 0
                || from_index as usize >= len
                || to_index as usize >= len
            {
                return Err(CommandError::invalid_params("tab index out of range"));
            }
            let active_id = core.active_doc().id.clone();
            let item = core.documents.remove(from_index as usize);
            core.documents.insert(to_index as usize, item);
            if let Some(new_idx) = core.documents.iter().position(|d| d.id == active_id) {
                core.active_doc_index = new_idx;
            }
            Ok(())
        })
    }

    fn set_workspace_layout(&mut self, layout: WorkspaceLayout) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.panels.layout = layout.clone();
            core.panels.left_panel_open = true;
            core.panels.right_panel_open = true;
            core.prefs.workspace_layout = layout_to_pref(layout);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn toggle_panel(&mut self, panel_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            match panel_id.trim().to_ascii_lowercase().as_str() {
                "left" => core.panels.left_panel_open = !core.panels.left_panel_open,
                "right" => core.panels.right_panel_open = !core.panels.right_panel_open,
                "color" => core.panels.color_panel_open = !core.panels.color_panel_open,
                "layer" | "layers" => core.panels.layer_panel_open = !core.panels.layer_panel_open,
                "brush" | "brushes" => core.panels.brush_panel_open = !core.panels.brush_panel_open,
                "navigator" => core.panels.navigator_open = !core.panels.navigator_open,
                "reference" => core.panels.reference_panel_open = !core.panels.reference_panel_open,
                "bedrock" => {
                    core.panels.bedrock_panel_open = !core.panels.bedrock_panel_open;
                    if core.panels.bedrock_panel_open {
                        let _ = core.refresh_bedrock_preview();
                    }
                }
                _ => return Err(CommandError::invalid_params("unknown panel_id")),
            }
            Ok(())
        })
    }

    fn set_panel_splits(
        &mut self,
        sai2_tool_split: f64,
        sai2_layer_split: f64,
        floating_color_height: f64,
        sai2_color_height: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.panels.sai2_tool_panel_split = sai2_tool_split.clamp(0.1, 0.9);
            core.panels.sai2_layer_panel_width_split = sai2_layer_split.clamp(0.1, 0.9);
            core.panels.floating_color_panel_height = floating_color_height.clamp(120.0, 900.0);
            core.panels.sai2_color_panel_height = sai2_color_height.clamp(120.0, 900.0);
            core.prefs.sai2_tool_panel_split = core.panels.sai2_tool_panel_split;
            core.prefs.sai2_layer_panel_width_split = core.panels.sai2_layer_panel_width_split;
            core.prefs.floating_color_panel_height = Some(core.panels.floating_color_panel_height);
            core.prefs.sai2_color_panel_height = Some(core.panels.sai2_color_panel_height);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn open_dialog(&mut self, dialog: DialogKind) -> Result<(), CommandError> {
        enum AsyncDialogTask {
            None,
            Cube3d {
                need_fonts: bool,
                need_preview: bool,
                host: Cube3dHost,
                state: misa_rin_protocol::misarin::Cube3dTextState,
                generation: u64,
            },
            Bedrock {
                generation: u64,
            },
            ProjectLists {
                store: misa_rin_formats::project_store::ProjectStore,
            },
        }

        let task = self.with_core(false, |core| {
            if dialog == DialogKind::PluginManager && !core.appearance_tuning.feature_plugins {
                return Ok(AsyncDialogTask::None);
            }
            if dialog == DialogKind::NewCanvas {
                core.prepare_new_canvas_dialog();
            }
            if dialog == DialogKind::Export {
                let scale = core.export_options.scale.clamp(0.1, 8.0);
                let (dw, dh) = (
                    core.active_doc().width as f64,
                    core.active_doc().height as f64,
                );
                core.export_options.width = (dw * scale).round().clamp(1.0, 16000.0) as i64;
                core.export_options.height = (dh * scale).round().clamp(1.0, 16000.0) as i64;
            }
            if matches!(dialog, DialogKind::BrushLibrary | DialogKind::BrushEditor) {
                let sel_id = core.brush_library.selected_id().to_string();
                core.sync_brush_editor_draft_from_id(&sel_id);
            }
            if dialog == DialogKind::Preferences {
                core.capture_preferences_snapshot_if_none();
                core.preferences_tab = PreferencesTab::General;
                core.preferences_search_query.clear();
                core.highlighted_pref_item = PreferenceItemId::None;
                core.highlighted_shortcut_id.clear();
            }
            if dialog == DialogKind::About {
                core.external_ai_available = bern::external_ai::available();
                core.external_ai_copy_notice.clear();
            }
            core.active_dialog = dialog.clone();
            core.sync_cpu_sampling_enabled();

            let task = match dialog {
                DialogKind::Cube3dText => {
                    let mut auto_switched_cjk = false;
                    for obj in &mut core.cube3d_state.objects {
                        let resolved = core
                            .cube3d_host
                            .resolve_font_for_text(&obj.font_id, &obj.content);
                        if resolved != obj.font_id {
                            obj.font_id = resolved.clone();
                            if Cube3dHost::is_ascii_only_font(&core.cube3d_state.global_font_id) {
                                core.cube3d_state.global_font_id = resolved;
                            }
                            auto_switched_cjk = true;
                        }
                    }
                    let need_fonts = core.system_font_paths.is_empty();
                    let need_preview = auto_switched_cjk || core.cube3d_preview_needs_refresh();
                    if need_fonts || need_preview {
                        AsyncDialogTask::Cube3d {
                            need_fonts,
                            need_preview,
                            host: core.cube3d_host.clone(),
                            state: core.cube3d_state.clone(),
                            generation: core.cube3d_preview_gen,
                        }
                    } else {
                        AsyncDialogTask::None
                    }
                }
                DialogKind::BedrockBake => {
                    core.sync_bedrock_bake_from_card("");
                    core.schedule_bedrock_bake_preview();
                    if core.bedrock_preview_needs_refresh() {
                        AsyncDialogTask::Bedrock {
                            generation: core.bedrock_preview_gen,
                        }
                    } else {
                        AsyncDialogTask::None
                    }
                }
                DialogKind::BedrockActions => {
                    let card_id = core.bedrock_actions_state.card_id.clone();
                    let _ = core.open_bedrock_actions_modal(&card_id);
                    AsyncDialogTask::None
                }
                DialogKind::PluginManager => {
                    if !core.plugins.store.loaded && !core.plugins.store.loading {
                        core.plugins.refresh_store_silent();
                    }
                    AsyncDialogTask::None
                }
                DialogKind::AutosaveManager | DialogKind::RecentProjects => {
                    if !core.project_lists_refresh_in_flight {
                        core.project_lists_refresh_in_flight = true;
                        AsyncDialogTask::ProjectLists {
                            store: core.project_store.clone(),
                        }
                    } else {
                        AsyncDialogTask::None
                    }
                }
                _ => AsyncDialogTask::None,
            };

            Ok(task)
        })?;

        match task {
            AsyncDialogTask::None => {}
            AsyncDialogTask::Cube3d {
                need_fonts,
                need_preview,
                mut host,
                state,
                generation,
            } => {
                let core_arc = Arc::clone(&self.inner);
                let mut run_cube3d = move || -> bool {
                    let (vw, vh) = {
                        let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        (
                            guard.cube3d_viewport_w.clamp(64, 1600),
                            guard.cube3d_viewport_h.clamp(64, 1600),
                        )
                    };
                    let rendered_rev = if need_preview {
                        host.render_preview_rgba(&state, vw, vh)
                            .ok()
                            .map(|(rw, rh, rgba)| {
                                native_bridge::publish_viewport3d_rgba(
                                    "cube3d:preview",
                                    rw,
                                    rh,
                                    rgba,
                                )
                            })
                    } else {
                        None
                    };
                    let need_png = if rendered_rev.is_some() {
                        let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        guard.cube3d_preview_gen == generation
                            && (cfg!(target_family = "wasm")
                                || guard.cube3d_state.viewport_revision == 0
                                || mem_images::is_blank_placeholder(
                                    &guard.cube3d_state.preview_url,
                                ))
                    } else {
                        false
                    };
                    let png = if need_png {
                        native_bridge::read_viewport3d_frame("cube3d:preview").and_then(|frame| {
                            encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                        })
                    } else {
                        None
                    };
                    let rendered = rendered_rev.map(|vp_rev| (vp_rev, png));
                    let mut should_wake = false;
                    {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        if need_fonts && guard.system_font_paths.is_empty() {
                            guard.refresh_system_fonts();
                            guard.bridge_mutated = true;
                            should_wake = true;
                        }
                        if let Some((vp_rev, png)) = rendered {
                            if guard.cube3d_preview_gen == generation {
                                guard.cube3d_state.viewport_revision = vp_rev as i64;
                                if let Some(png) = png {
                                    guard.cube3d_state.preview_url =
                                        mem_images::put_png("cube3d/preview", png);
                                }
                                guard.cube3d_preview_gen = guard.cube3d_preview_gen.wrapping_add(1);
                                guard.bridge_mutated = true;
                                should_wake = true;
                            }
                        }
                    }
                    if should_wake {
                        native_bridge::wake_ui();
                    }
                    should_wake
                };
                #[cfg(not(target_family = "wasm"))]
                std::thread::spawn(move || {
                    let _ = run_cube3d();
                });
                #[cfg(target_family = "wasm")]
                if run_cube3d() {
                    let guard = self
                        .inner
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    self.state = guard.build_protocol_state_reusing(
                        Some(&mut self.state),
                        &mut self.synced_fonts_revision,
                        &mut self.synced_actions_fp,
                    );
                    Self::apply_runtime_log_state_fields(
                        &mut self.state,
                        self.runtime_log_revision,
                        &self.runtime_log_notice,
                    );
                }
            }
            AsyncDialogTask::Bedrock { generation } => {
                let core_arc = Arc::clone(&self.inner);
                let run_bedrock = move || -> bool {
                    let snapshot = {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        if guard.bedrock_preview_gen != generation
                            || !guard.bedrock_preview_needs_refresh()
                        {
                            None
                        } else {
                            let (doc_id, doc_rev, w, h, rgba) = {
                                let doc = guard.active_doc_mut();
                                let comp = doc.ensure_composite_rgba(false);
                                (doc.id.clone(), doc.revision, doc.width, doc.height, comp)
                            };
                            Some((
                                guard.bedrock_host.clone(),
                                guard.bedrock_state.model_kind.clone(),
                                guard.bedrock_state.active_animation.clone(),
                                guard.bedrock_state.anim_time_sec,
                                guard.bedrock_state.yaw_deg,
                                guard.bedrock_state.pitch_deg,
                                guard.bedrock_state.zoom,
                                guard.bedrock_state.view_mode.clone(),
                                doc_id,
                                doc_rev,
                                w,
                                h,
                                rgba,
                            ))
                        }
                    };
                    let Some((
                        host,
                        model_kind,
                        active_animation,
                        anim_time_sec,
                        yaw_deg,
                        pitch_deg,
                        zoom,
                        view_mode,
                        doc_id,
                        doc_rev,
                        w,
                        h,
                        rgba,
                    )) = snapshot
                    else {
                        return false;
                    };
                    let Ok(png) = host.render_realtime_png(
                        model_kind,
                        &active_animation,
                        anim_time_sec,
                        yaw_deg,
                        pitch_deg,
                        zoom,
                        view_mode,
                        &rgba,
                        w,
                        h,
                        256,
                    ) else {
                        return false;
                    };
                    let mut should_wake = false;
                    {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        if guard.bedrock_preview_gen == generation {
                            guard.bedrock_state.preview_url =
                                mem_images::put_png("bedrock/preview", png);
                            guard.bedrock_preview_doc_id = doc_id;
                            guard.bedrock_preview_doc_revision = doc_rev;
                            guard.bedrock_preview_gen = guard.bedrock_preview_gen.wrapping_add(1);
                            guard.bridge_mutated = true;
                            should_wake = true;
                        }
                    }
                    if should_wake {
                        native_bridge::wake_ui();
                    }
                    should_wake
                };
                #[cfg(not(target_family = "wasm"))]
                std::thread::spawn(move || {
                    let _ = run_bedrock();
                });
                #[cfg(target_family = "wasm")]
                if run_bedrock() {
                    let guard = self
                        .inner
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    self.state = guard.build_protocol_state_reusing(
                        Some(&mut self.state),
                        &mut self.synced_fonts_revision,
                        &mut self.synced_actions_fp,
                    );
                    Self::apply_runtime_log_state_fields(
                        &mut self.state,
                        self.runtime_log_revision,
                        &self.runtime_log_notice,
                    );
                }
            }
            AsyncDialogTask::ProjectLists { store } => {
                #[cfg(not(target_family = "wasm"))]
                {
                    let core_arc = Arc::clone(&self.inner);
                    std::thread::spawn(move || {
                        let (recents, autosaves, total_bytes) = scan_project_lists(&store);
                        let mut should_wake = false;
                        {
                            let mut guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.project_lists_refresh_in_flight = false;
                            if let Some(new_recents) = recents {
                                if !project_lists_metadata_equal(
                                    &guard.recent_projects,
                                    &new_recents,
                                ) {
                                    guard.recent_projects = new_recents;
                                    should_wake = true;
                                }
                            }
                            if let Some(new_autosaves) = autosaves {
                                if !project_lists_metadata_equal(
                                    &guard.autosave_projects,
                                    &new_autosaves,
                                ) {
                                    guard.autosave_projects = new_autosaves;
                                    should_wake = true;
                                }
                            }
                            if guard.cached_autosave_total_bytes != total_bytes {
                                guard.cached_autosave_total_bytes = total_bytes;
                                should_wake = true;
                            }
                            if should_wake {
                                guard.bridge_mutated = true;
                            }
                        }
                        if should_wake {
                            native_bridge::wake_ui();
                        }
                    });
                }
                #[cfg(target_family = "wasm")]
                {
                    let _ = store;
                    let mut guard = self
                        .inner
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    guard.project_lists_refresh_in_flight = false;
                }
            }
        }

        Ok(())
    }

    fn close_dialog(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.active_dialog == DialogKind::Timelapse && core.timelapse.exporting {
                return Ok(());
            }
            if core.active_dialog == DialogKind::Filter && core.active_doc().filter_backup.is_some()
            {
                core.cancel_active_filter();
            }
            if core.active_dialog == DialogKind::Preferences {
                core.preferences_snapshot = None;
                core.preferences_search_query.clear();
                core.highlighted_pref_item = PreferenceItemId::None;
                core.highlighted_shortcut_id.clear();
                core.flush_preferences_sync();
            }
            if core.active_dialog == DialogKind::Timelapse {
                core.timelapse.close_preview_session();
            }
            core.external_ai_copy_notice.clear();
            core.active_dialog = DialogKind::None;
            core.sync_cpu_sampling_enabled();
            core.actions.on_dialog_cancelled(None);
            Ok(())
        })
    }

    fn complete_onboarding(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.onboarding_completed = true;
            if core.active_dialog == DialogKind::Onboarding {
                core.active_dialog = DialogKind::None;
                core.sync_cpu_sampling_enabled();
            }
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            Ok(())
        })
    }

    fn skip_onboarding(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.onboarding_completed = true;
            if core.active_dialog == DialogKind::Onboarding {
                core.active_dialog = DialogKind::None;
                core.sync_cpu_sampling_enabled();
            }
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            Ok(())
        })
    }

    fn open_onboarding(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_dialog = DialogKind::Onboarding;
            core.sync_cpu_sampling_enabled();
            Ok(())
        })
    }

    fn set_optional_feature(&mut self, feature: String, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            match feature.as_str() {
                "streamline" => core.appearance_tuning.feature_streamline = enabled,
                "virtual_pressure" => core.appearance_tuning.feature_virtual_pressure = enabled,
                "palette_area" => core.appearance_tuning.feature_palette_area = enabled,
                "favorite_brushes_area" => {
                    core.appearance_tuning.feature_favorite_brushes_area = enabled;
                }
                "plugins" => {
                    core.appearance_tuning.feature_plugins = enabled;
                    if !enabled && core.active_dialog == DialogKind::PluginManager {
                        core.active_dialog = DialogKind::None;
                        core.sync_cpu_sampling_enabled();
                    }
                }
                _ => {
                    return Err(CommandError::new("unknown_optional_feature", feature));
                }
            }
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            Ok(())
        })
    }

    fn apply_optional_features_preset(&mut self, preset: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            match preset.as_str() {
                "minimal" => {
                    core.appearance_tuning.feature_streamline = false;
                    core.appearance_tuning.feature_virtual_pressure = false;
                    core.appearance_tuning.feature_palette_area = false;
                    core.appearance_tuning.feature_favorite_brushes_area = false;
                    core.appearance_tuning.feature_plugins = false;
                }
                "standard" => {
                    core.appearance_tuning.feature_streamline = true;
                    core.appearance_tuning.feature_virtual_pressure = false;
                    core.appearance_tuning.feature_palette_area = true;
                    core.appearance_tuning.feature_favorite_brushes_area = true;
                    core.appearance_tuning.feature_plugins = false;
                }
                "all" => {
                    core.appearance_tuning.feature_streamline = true;
                    core.appearance_tuning.feature_virtual_pressure = true;
                    core.appearance_tuning.feature_palette_area = true;
                    core.appearance_tuning.feature_favorite_brushes_area = true;
                    core.appearance_tuning.feature_plugins = true;
                }
                _ => {
                    return Err(CommandError::new(
                        "unknown_optional_features_preset",
                        preset,
                    ));
                }
            }
            if !core.appearance_tuning.feature_plugins
                && core.active_dialog == DialogKind::PluginManager
            {
                core.active_dialog = DialogKind::None;
                core.sync_cpu_sampling_enabled();
            }
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            Ok(())
        })
    }

    fn set_perf_overlay(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.show_fps_overlay = enabled;
            core.sync_cpu_sampling_enabled();
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    // =========================================================================
    // Undo / Redo
    // =========================================================================

    fn undo(&mut self) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.perform_undo();
            Ok(())
        })
    }

    fn redo(&mut self) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.perform_redo();
            Ok(())
        })
    }

    // =========================================================================
    // 17 Tools & Parameters
    // =========================================================================

    fn select_tool(&mut self, tool: CanvasTool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_tool == CanvasTool::Text && tool != CanvasTool::Text {
                let _ = core.commit_text_session();
                core.hover_text_layer_id = None;
            }
            if core.active_tool != tool {
                if core.active_tool == CanvasTool::EncloseFill {
                    core.active_doc_mut().cross_fill_cache = Default::default();
                }
                if matches!(core.active_tool, CanvasTool::Liquify | CanvasTool::Grab)
                    && !matches!(tool, CanvasTool::Liquify | CanvasTool::Grab)
                    && core.active_doc().active_stroke.is_none()
                {
                    core.active_doc_mut().finish_liquify();
                }
                core.previous_tool = core.active_tool.clone();
                core.clear_touch_modifiers();
            }
            if tool != CanvasTool::Eraser {
                core.previous_non_eraser_tool = tool.clone();
            }
            let leaving_curve =
                core.active_tool == CanvasTool::CurvePen && tool != CanvasTool::CurvePen;
            let leaving_vector_pen =
                core.active_tool == CanvasTool::VectorPen && tool != CanvasTool::VectorPen;
            let tool_name = actions::canvas_tool_name(&tool);
            if tool == CanvasTool::Text {
                core.dismiss_text_layer_guard();
            }
            if core.active_tool == CanvasTool::EncloseFill
                && core.active_doc().selection_preview.is_some()
            {
                core.active_doc_mut().active_stroke = None;
            }
            core.active_tool = tool;
            let doc = core.active_doc_mut();
            doc.selection_preview = None;
            doc.polygon_selection_points.clear();
            doc.polygon_last_tap_ms = None;
            doc.polygon_last_tap_pos = None;
            doc.shape_preview = None;
            doc.perspective_pen_preview = None;
            doc.perspective.reset_lock();
            if leaving_curve {
                doc.curve_pen_state = crate::document::CurvePenInteractiveState::default();
                doc.curve_pen.clear();
            }
            if leaving_vector_pen {
                doc.vector_pen.cancel_drag();
                doc.vector_pen.hover_pos = None;
                doc.vector_pen.hover_kind = crate::vector_pen::VectorPenHoverKind::None;
            }
            doc.mark_overlay_changed();
            core.actions.record_command(
                "misarin.select_tool",
                json!({ "tool": tool_name }),
                None,
                "切换工具",
                format!("工具: {tool_name}"),
                vec![format!("工具: {tool_name}")],
                false,
            );
            Ok(())
        })
    }

    fn set_pen_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let rounded = round_stroke_width(size);
            core.prefs.pen_stroke_width = rounded;
            core.save_preferences_best_effort();
            core.actions.record_command(
                "misarin.set_pen_size",
                json!({ "size": rounded }),
                None,
                "设置画笔大小",
                format!("{rounded:.1} px"),
                vec![format!("画笔直径: {rounded:.1} px")],
                false,
            );
            Ok(())
        })
    }

    fn set_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Pen, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn preview_brush_size_pos(&mut self, tool: CanvasTool, pos: f64) -> Result<(), CommandError> {
        let mut core = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let diameter = core.visible_brush_diameter();
        if core.set_brush_size_pos(&tool, pos) {
            if diameter != core.visible_brush_diameter() {
                native_bridge::bump_overlay_revision();
            }
            native_bridge::request_brush_size_frame();
        }
        Ok(())
    }

    fn step_brush_preset(&mut self, larger: bool) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.step_brush_preset(larger);
            Ok(())
        })
    }

    fn set_shortcut_query(&mut self, query: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.shortcut_query == query {
                return Ok(());
            }
            core.shortcut_query = query;
            core.highlighted_shortcut_id.clear();
            Ok(())
        })
    }

    fn set_shortcut(&mut self, id: String, keys: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.change_shortcut(&id, &keys, false))
    }

    fn reassign_shortcut(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some((id, keys)) = core.shortcut_offer.take() {
                core.change_shortcut(&id, &keys, true)?;
            }
            Ok(())
        })
    }

    fn import_shortcuts(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.import_shortcuts(&path))
    }

    fn export_shortcuts(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.export_shortcuts(&path))
    }

    fn reset_shortcuts(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| core.reset_shortcuts())
    }

    fn set_shortcut_preset(&mut self, preset: ShortcutPreset) -> Result<(), CommandError> {
        self.with_core(false, |core| core.set_shortcut_preset(preset))
    }

    fn set_brush_drag(
        &mut self,
        gesture: misa_rin_protocol::misarin::BrushDragBinding,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let mut profile = core.shortcut_profile.clone();
            profile.drag = gesture;
            core.save_shortcut_profile(profile)
        })
    }

    fn step_pen_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.pen_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.pen_stroke_width =
                round_stroke_width_clamped(core.prefs.pen_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn cycle_pen_slider_range(&mut self) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.pen_stroke_slider_range = core.prefs.pen_stroke_slider_range.next();
            core.prefs.pen_stroke_width = round_stroke_width(
                core.prefs
                    .pen_stroke_slider_range
                    .clamp(core.prefs.pen_stroke_width),
            );
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_pen_slider_range(&mut self, range: StrokeSliderRange) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.pen_stroke_slider_range = slider_range_to_pref(range);
            core.prefs.pen_stroke_width = round_stroke_width(
                core.prefs
                    .pen_stroke_slider_range
                    .clamp(core.prefs.pen_stroke_width),
            );
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_eraser_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.eraser_stroke_width = round_stroke_width(size);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_eraser_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Eraser, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn step_eraser_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.eraser_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.eraser_stroke_width =
                round_stroke_width_clamped(core.prefs.eraser_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_eraser_slider_range(&mut self, range: StrokeSliderRange) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.eraser_stroke_slider_range = slider_range_to_pref(range);
            core.prefs.eraser_stroke_width = round_stroke_width(
                core.prefs
                    .eraser_stroke_slider_range
                    .clamp(core.prefs.eraser_stroke_width),
            );
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_global_eraser_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.brush_tools_eraser_mode = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_stabilizer_strength(&mut self, strength: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stroke_stabilizer_strength = round_ratio(strength);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_stabilizer_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stroke_stabilizer_strength = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn step_stabilizer(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stroke_stabilizer_strength =
                step_ratio_by_delta(core.prefs.stroke_stabilizer_strength, delta);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_streamline_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.set_streamline_strength(if enabled { 1.0 } else { 0.0 })
    }

    fn set_streamline_strength(&mut self, strength: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let normalized = round_ratio(strength);
            if !core.appearance_tuning.feature_streamline && normalized > 0.0 {
                return Ok(());
            }
            core.prefs.streamline_strength = normalized;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_streamline_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let normalized = pct_to_ratio(pct);
            if !core.appearance_tuning.feature_streamline && normalized > 0.0 {
                return Ok(());
            }
            core.prefs.streamline_strength = normalized;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn step_streamline(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_streamline {
                return Ok(());
            }
            core.prefs.streamline_strength =
                step_ratio_by_delta(core.prefs.streamline_strength, delta);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_stylus_pressure(&mut self, enabled: bool, curve: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stylus_pressure_enabled = enabled;
            core.prefs.stylus_pressure_curve = round_stylus_curve(curve);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_touch_drawing(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.touch_drawing_enabled = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_block_ui_touch_while_drawing(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.block_ui_touch_while_drawing = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_simulate_pressure(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_virtual_pressure && enabled {
                return Ok(());
            }
            core.prefs.simulate_pen_pressure = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_pen_antialias_level(&mut self, level: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.pen_antialias_level = level.clamp(0, 9) as u8;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_spray_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
        mode: SprayMode,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.spray_stroke_width = round_stroke_width(size);
            core.prefs.spray_stroke_slider_range = slider_range_to_pref(range);
            core.prefs.spray_mode = spray_mode_to_pref(mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_spray_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Spray, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn step_spray_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.spray_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.spray_stroke_width =
                round_stroke_width_clamped(core.prefs.spray_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_spray_texture(&mut self, texture: SprayTexture) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = spray_texture_to_pref(texture);
            if core.prefs.spray_texture != next {
                core.prefs.spray_texture = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_spray_flow_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 1, 100);
            if core.prefs.spray_flow != next {
                core.prefs.spray_flow = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_spray_hardness_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.spray_hardness != next {
                core.prefs.spray_hardness = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_spray_screentone_spacing(&mut self, spacing: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_spray_screentone_spacing(spacing);
            if (core.prefs.spray_screentone_spacing - next).abs() > 1e-6 {
                core.prefs.spray_screentone_spacing = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_spray_screentone_spacing_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_spray_screentone_spacing(log_pos_to_size(
                pos,
                SPRAY_SCREENTONE_MIN_SPACING,
                SPRAY_SCREENTONE_MAX_SPACING,
            ));
            if (core.prefs.spray_screentone_spacing - next).abs() > 1e-6 {
                core.prefs.spray_screentone_spacing = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn step_spray_screentone_spacing(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let cur = core.prefs.spray_screentone_spacing;
            let step = if cur < 10.0 { 0.5 } else { 1.0 };
            let next = round_spray_screentone_spacing(cur + d * step);
            if (core.prefs.spray_screentone_spacing - next).abs() > 1e-6 {
                core.prefs.spray_screentone_spacing = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_spray_screentone_angle(&mut self, angle: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = if angle.is_finite() {
                angle.round().clamp(0.0, 90.0) as u8
            } else {
                core.prefs.spray_screentone_angle
            };
            if core.prefs.spray_screentone_angle != next {
                core.prefs.spray_screentone_angle = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_spray_screentone_angle_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 90);
            if core.prefs.spray_screentone_angle != next {
                core.prefs.spray_screentone_angle = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn step_spray_screentone_angle(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let next = (f64::from(core.prefs.spray_screentone_angle) + d)
                .round()
                .clamp(0.0, 90.0) as u8;
            if core.prefs.spray_screentone_angle != next {
                core.prefs.spray_screentone_angle = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_spray_screentone_softness_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.spray_screentone_softness != next {
                core.prefs.spray_screentone_softness = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.scatter_stroke_width = round_stroke_width(size);
            core.prefs.scatter_stroke_slider_range = slider_range_to_pref(range);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_scatter_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Scatter, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn step_scatter_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.scatter_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.scatter_stroke_width =
                round_stroke_width_clamped(core.prefs.scatter_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_scatter_texture(&mut self, texture: ScatterTexture) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = scatter_texture_to_pref(texture);
            if core.prefs.scatter_texture != next {
                core.prefs.scatter_texture = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_particle_size(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = if pct.is_finite() {
                pct.round().clamp(
                    f64::from(SCATTER_MIN_PARTICLE_SIZE),
                    f64::from(SCATTER_MAX_PARTICLE_SIZE),
                ) as u8
            } else {
                core.prefs.scatter_particle_size
            };
            if core.prefs.scatter_particle_size != next {
                core.prefs.scatter_particle_size = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_particle_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, SCATTER_MIN_PARTICLE_SIZE, SCATTER_MAX_PARTICLE_SIZE);
            if core.prefs.scatter_particle_size != next {
                core.prefs.scatter_particle_size = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn step_scatter_particle_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let next = (f64::from(core.prefs.scatter_particle_size) + d)
                .round()
                .clamp(
                    f64::from(SCATTER_MIN_PARTICLE_SIZE),
                    f64::from(SCATTER_MAX_PARTICLE_SIZE),
                ) as u8;
            if core.prefs.scatter_particle_size != next {
                core.prefs.scatter_particle_size = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_density_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, SCATTER_MIN_DENSITY, SCATTER_MAX_DENSITY);
            if core.prefs.scatter_density != next {
                core.prefs.scatter_density = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_size_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_size_jitter != next {
                core.prefs.scatter_size_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_rotation_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_rotation_jitter != next {
                core.prefs.scatter_rotation_jitter = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_angle_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_scatter_angle(pos);
            if core.prefs.scatter_angle != next {
                core.prefs.scatter_angle = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_opacity_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_opacity_jitter != next {
                core.prefs.scatter_opacity_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_hue_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_hue_jitter != next {
                core.prefs.scatter_hue_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_lightness_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_lightness_jitter != next {
                core.prefs.scatter_lightness_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_scatter_aspect_ratio_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, SCATTER_MIN_ASPECT_RATIO, SCATTER_MAX_ASPECT_RATIO);
            if core.prefs.scatter_aspect_ratio != next {
                core.prefs.scatter_aspect_ratio = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_smudge_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.smudge_stroke_width = round_stroke_width_clamped(size, 8.0, 500.0);
            core.prefs.smudge_strength = round_ratio(strength);
            core.prefs.smudge_softness = round_ratio(softness);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_smudge_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Smudge, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_smudge_strength_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.smudge_strength = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_smudge_softness_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.smudge_softness = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_grab_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Grab, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn cancel_grab(&mut self) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            core.cancel_active_grab();
            Ok(())
        })
    }

    fn set_liquify_mode(&mut self, mode: LiquifyMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_options.mode = crate::core_state::liquify_mode_to_pref(mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_liquify_pressure(&mut self, size: bool, strength: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_options.size_pressure = size;
            core.prefs.liquify_options.strength_pressure = strength;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_liquify_hardness(&mut self, hardness: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_softness = round_ratio(1.0 - hardness);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_liquify_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
        mix: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.liquify_stroke_width = round_stroke_width_clamped(size, 8.0, 500.0);
            core.prefs.liquify_strength = round_ratio(strength);
            core.prefs.liquify_softness = round_ratio(softness);
            core.prefs.liquify_mix = round_ratio(mix);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_liquify_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Liquify, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_liquify_strength_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_strength = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_liquify_softness_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_softness = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_liquify_blend_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_mix = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_shape_params(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.shape_variant = variant;
            core.prefs.shape_tool_fill_enabled = filled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_shape_origin(&mut self, origin: ShapeOrigin) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.shape_tool_origin = match origin {
                ShapeOrigin::TopLeft => ShapeOriginPreference::TopLeft,
                ShapeOrigin::Center => ShapeOriginPreference::Center,
            };
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_enclose_mode(&mut self, mode: EncloseMode) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| {
            s.mode = match mode {
                EncloseMode::Enclose => ModePref::Enclose,
                EncloseMode::Cross => ModePref::Cross,
            }
        })
    }

    fn set_enclose_ignore_exterior(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.ignore_exterior = enabled)
    }

    fn set_enclose_target(&mut self, target: EncloseTarget) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| {
            s.target = match target {
                EncloseTarget::WhiteOrTransparent => TargetPref::WhiteOrTransparent,
                EncloseTarget::Transparent => TargetPref::Transparent,
                EncloseTarget::White => TargetPref::White,
            }
        })
    }

    fn set_enclose_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.tolerance = linear_pos_to_int(pos, 255))
    }

    fn set_enclose_gap_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.gap = linear_pos_to_int(pos, 64))
    }

    fn set_enclose_expand_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.expand = linear_pos_to_int(pos, 32) as i8 - 16)
    }

    fn set_enclose_antialias(&mut self, level: i64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.antialias = level.clamp(0, 9) as u8)
    }

    fn set_enclose_all_layers(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.all_layers = enabled)
    }

    fn set_enclose_canvas_edge(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.canvas_edge = enabled)
    }

    fn set_bucket_params(
        &mut self,
        tolerance: i64,
        fill_gap: i64,
        antialias_level: i64,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.bucket_tolerance = tolerance.clamp(0, 255) as u8;
            core.prefs.bucket_fill_gap = fill_gap.clamp(0, 64) as u8;
            core.prefs.bucket_antialias_level = antialias_level.clamp(0, 9) as u8;
            core.prefs.bucket_sample_all_layers = sample_all_layers;
            core.prefs.bucket_contiguous = contiguous;
            core.prefs.bucket_swallow_color_line = swallow_color_line;
            core.prefs.bucket_swallow_color_line_mode = swallow_mode_to_pref(swallow_mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_bucket_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.bucket_tolerance = linear_pos_to_int(pos, 255);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_bucket_gap_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.bucket_fill_gap = linear_pos_to_int(pos, 64);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_bucket_texture(&mut self, texture: BucketTexture) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = bucket_texture_to_pref(texture);
            if core.prefs.bucket_texture != next {
                core.prefs.bucket_texture = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_bucket_pattern_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let clamped = if size.is_finite() {
                (size.clamp(BUCKET_PATTERN_MIN_SIZE, BUCKET_PATTERN_MAX_SIZE) * 10.0).round() / 10.0
            } else {
                core.prefs.bucket_pattern_size
            };
            if (core.prefs.bucket_pattern_size - clamped).abs() > 1e-6 {
                core.prefs.bucket_pattern_size = clamped;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_bucket_pattern_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_bucket_pattern_size_px(log_pos_to_size(
                pos,
                BUCKET_PATTERN_MIN_SIZE,
                BUCKET_PATTERN_MAX_SIZE,
            ));
            if (core.prefs.bucket_pattern_size - next).abs() > 1e-6 {
                core.prefs.bucket_pattern_size = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn step_bucket_pattern_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let cur = core.prefs.bucket_pattern_size;
            let step = if cur < 10.0 { 0.5 } else { 1.0 };
            let next = round_bucket_pattern_size_px(cur + d * step);
            if (core.prefs.bucket_pattern_size - next).abs() > 1e-6 {
                core.prefs.bucket_pattern_size = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_bucket_pattern_density(&mut self, density: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = if density.is_finite() {
                density.round().clamp(
                    f64::from(BUCKET_PATTERN_MIN_DENSITY),
                    f64::from(BUCKET_PATTERN_MAX_DENSITY),
                ) as u8
            } else {
                core.prefs.bucket_pattern_density
            };
            if core.prefs.bucket_pattern_density != next {
                core.prefs.bucket_pattern_density = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_bucket_pattern_density_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = bucket_pos_to_density(pos);
            if core.prefs.bucket_pattern_density != next {
                core.prefs.bucket_pattern_density = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn step_bucket_pattern_density(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let next = (f64::from(core.prefs.bucket_pattern_density) + d)
                .round()
                .clamp(
                    f64::from(BUCKET_PATTERN_MIN_DENSITY),
                    f64::from(BUCKET_PATTERN_MAX_DENSITY),
                ) as u8;
            if core.prefs.bucket_pattern_density != next {
                core.prefs.bucket_pattern_density = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_magic_wand_tolerance(&mut self, tolerance: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.magic_wand_tolerance = tolerance.clamp(0, 255) as u8;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_wand_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.magic_wand_tolerance = linear_pos_to_int(pos, 255);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_selection_params(
        &mut self,
        shape: SelectionShape,
        additive: bool,
        selection_pen_size: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let shape_changed = core.selection_shape != shape;
            core.selection_shape = shape;
            core.selection_additive = additive;
            core.selection_pen_size = round_stroke_width_clamped(selection_pen_size, 1.0, 500.0);
            if shape_changed {
                let doc = core.active_doc_mut();
                doc.selection_preview = None;
                doc.polygon_selection_points.clear();
                doc.polygon_last_tap_ms = None;
                doc.polygon_last_tap_pos = None;
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    fn set_selection_additive(&mut self, additive: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.selection_additive = additive;
            Ok(())
        })
    }

    fn polygon_selection_commit(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if !core.commit_polygon_selection() {
                core.status_notice = "至少需要 3 个顶点才能闭合多边形选区".to_string();
            }
            Ok(())
        })
    }

    fn polygon_selection_undo_point(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.undo_polygon_selection_point();
            Ok(())
        })
    }

    fn polygon_selection_cancel(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cancel_polygon_selection();
            Ok(())
        })
    }

    fn perspective_pen_clear_anchor(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.clear_perspective_pen_anchor();
            Ok(())
        })
    }

    fn set_touch_action_bar_mode(&mut self, mode: TouchActionBarMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.touch_action_bar_mode = touch_action_bar_mode_to_pref(mode);
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            Ok(())
        })
    }

    fn set_touch_modifier(
        &mut self,
        modifier: TouchModifierKind,
        active: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_touch_modifier(modifier, active);
            Ok(())
        })
    }

    fn clear_touch_modifiers(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.clear_touch_modifiers();
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    fn touch_eyedropper_trigger(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.touch_eyedropper_trigger();
            Ok(())
        })
    }

    fn set_selection_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::SelectionPen, pos);
            Ok(())
        })
    }

    fn set_selection_pen_mode(&mut self, mode: SelectionPenMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.selection_pen_mode = mode;
            Ok(())
        })
    }

    fn set_selection_pen_pressure_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.selection_pen_pressure_enabled = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_lasso_mask_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.lasso_mask_enabled != enabled {
                core.prefs.lasso_mask_enabled = enabled;
                if let Some(ref mut sp) = core.active_doc_mut().selection_preview
                    && sp.shape == crate::document::SelectionPreviewKind::Lasso
                {
                    sp.fill = enabled;
                }
                core.active_doc_mut().mark_overlay_changed();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_brush_cursor_follows_pressure(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.brush_cursor_follows_pressure != enabled {
                core.prefs.brush_cursor_follows_pressure = enabled;
                core.save_preferences_best_effort();
                native_bridge::sync_live_brush_cursor_diameter(core.live_brush_cursor_diameter());
                native_bridge::bump_overlay_revision();
                native_bridge::bump_revision();
            }
            Ok(())
        })
    }

    fn set_eyedropper_ignore_layer_effects(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.eyedropper_ignore_layer_effects != enabled {
                core.prefs.eyedropper_ignore_layer_effects = enabled;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    fn set_layer_adjust_crop_outside(&mut self, crop: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.layer_adjust_crop_outside = crop;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn curve_pen_add_point(&mut self, x: f64, y: f64, pressure: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.active_doc_mut()
                .curve_pen_add(x, y, pressure.clamp(0.05, 1.0));
            Ok(())
        })
    }

    fn curve_pen_commit(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let preset = core.effective_brush_preset();
            let width = core.prefs.pen_stroke_width;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            doc.commit_curve_pen(width, color, &preset, erase, limit);
            doc.curve_pen_state = crate::document::CurvePenInteractiveState::default();
            doc.mark_overlay_changed();
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn curve_pen_clear(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.curve_pen.clear();
            doc.curve_pen_state = crate::document::CurvePenInteractiveState::default();
            doc.mark_overlay_changed();
            Ok(())
        })
    }

    fn set_vector_pen_params(
        &mut self,
        mode: VectorPenMode,
        rubber_band: bool,
        auto_add_delete: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.vector_pen_mode = mode;
            core.vector_pen_rubber_band = rubber_band;
            core.vector_pen_auto_add_delete = auto_add_delete;
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    fn vector_pen_make_selection(&mut self, additive: bool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.anchor_count() < 3 {
                core.status_notice = "钢笔路径至少需要 3 个锚点才能建立选区".to_string();
                return Ok(());
            }
            let recorded_poly = if core.actions.is_recording_active() {
                let mut temp = core.active_doc().vector_pen.clone();
                temp.closed = true;
                let poly = temp.sample_path_points(1.5);
                if poly.len() >= 3 {
                    Some((poly.len(), CoreState::points_to_compact_json(&poly)))
                } else {
                    None
                }
            } else {
                None
            };
            let limit = core.prefs.history_limit as usize;
            let ok = core
                .active_doc_mut()
                .vector_pen_to_selection(additive, limit);
            if ok {
                if let Some((count, points_json)) = recorded_poly {
                    core.actions.record_command(
                        "misarin.canvas_select_polygon",
                        json!({
                            "points_json": points_json,
                            "additive": additive,
                        }),
                        None,
                        "钢笔路径转选区",
                        format!("{count} 个采样点"),
                        vec![format!("累加选区: {additive}")],
                        false,
                    );
                }
                let doc = core.active_doc_mut();
                doc.vector_pen.clear();
                doc.mark_overlay_changed();
                core.status_notice = "已从钢笔路径建立选区".to_string();
            }
            Ok(())
        })
    }

    fn vector_pen_stroke_path(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.anchor_count() < 2 {
                core.status_notice = "钢笔路径至少需要 2 个锚点才能描边".to_string();
                return Ok(());
            }
            if let Some(layer) = core.active_doc().selected_layer() {
                if layer.locked {
                    core.status_notice = "当前图层已锁定，无法描边路径".to_string();
                    return Ok(());
                }
                if layer.text.is_some() {
                    core.trigger_text_layer_guard(None);
                    return Ok(());
                }
            }
            let preset = core.effective_brush_preset();
            let brush_id = core.brush_library.selected_id().to_string();
            let width = core.prefs.pen_stroke_width;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let recorded_pts = if core.actions.is_recording_active() {
                let step = (width * 0.25).clamp(1.0, 3.0);
                let pts = core.active_doc().vector_pen.sample_path_points(step);
                if pts.len() >= 2 {
                    Some((pts.len(), CoreState::points_to_compact_json(&pts)))
                } else {
                    None
                }
            } else {
                None
            };
            let limit = core.prefs.history_limit as usize;
            let ok = core
                .active_doc_mut()
                .stroke_vector_pen_path(width, color, &preset, erase, limit);
            if ok {
                if let Some((count, points_json)) = recorded_pts {
                    core.actions.record_command(
                        "misarin.canvas_stroke_polyline",
                        json!({
                            "points_json": points_json,
                            "stroke_width": width,
                            "color_argb": color as i64,
                            "brush_id": brush_id,
                            "erase": erase,
                        }),
                        Some(misa_rin_formats::actions::LayerTargetRef::Active),
                        "描边钢笔路径",
                        format!("{count} 个采样点 · {width:.1} px"),
                        vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                        false,
                    );
                }
                core.active_doc_mut().mark_overlay_changed();
                core.schedule_thumbnail_refresh();
                core.status_notice = "已描边钢笔路径".to_string();
            }
            Ok(())
        })
    }

    fn vector_pen_fill_path(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.anchor_count() < 3 {
                core.status_notice = "钢笔路径至少需要 3 个锚点才能填充".to_string();
                return Ok(());
            }
            if let Some(layer) = core.active_doc().selected_layer() {
                if layer.locked {
                    core.status_notice = "当前图层已锁定，无法填充路径".to_string();
                    return Ok(());
                }
                if layer.text.is_some() {
                    core.trigger_text_layer_guard(None);
                    return Ok(());
                }
            }
            let preset = core.effective_brush_preset();
            let brush_id = core.brush_library.selected_id().to_string();
            let width = core.prefs.pen_stroke_width;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let recorded_poly = if core.actions.is_recording_active() {
                let mut temp = core.active_doc().vector_pen.clone();
                temp.closed = true;
                let poly = temp.sample_path_points(1.5);
                if poly.len() >= 3 {
                    Some((poly.len(), CoreState::points_to_compact_json(&poly)))
                } else {
                    None
                }
            } else {
                None
            };
            let limit = core.prefs.history_limit as usize;
            let ok = core
                .active_doc_mut()
                .fill_vector_pen_path(width, color, &preset, erase, limit);
            if ok {
                if let Some((count, points_json)) = recorded_poly {
                    core.actions.record_command(
                        "misarin.canvas_fill_polygon",
                        json!({
                            "points_json": points_json,
                            "stroke_width": width,
                            "color_argb": color as i64,
                            "brush_id": brush_id,
                            "erase": erase,
                        }),
                        Some(misa_rin_formats::actions::LayerTargetRef::Active),
                        "填充钢笔路径",
                        format!("{count} 个采样点"),
                        vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                        false,
                    );
                }
                core.active_doc_mut().mark_overlay_changed();
                core.schedule_thumbnail_refresh();
                core.status_notice = "已填充钢笔路径".to_string();
            }
            Ok(())
        })
    }

    fn vector_pen_commit(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.is_empty() {
                return Ok(());
            }
            match core.vector_pen_mode {
                VectorPenMode::Shape => {
                    if core.active_doc().vector_pen.anchor_count() < 3 {
                        core.status_notice = "形状模式至少需要 3 个锚点才能填充".to_string();
                        return Ok(());
                    }
                    if let Some(layer) = core.active_doc().selected_layer() {
                        if layer.locked {
                            core.status_notice = "当前图层已锁定，无法填充形状".to_string();
                            return Ok(());
                        }
                        if layer.text.is_some() {
                            core.trigger_text_layer_guard(None);
                            return Ok(());
                        }
                    }
                    let preset = core.effective_brush_preset();
                    let brush_id = core.brush_library.selected_id().to_string();
                    let width = core.prefs.pen_stroke_width;
                    let color = core.prefs.primary_color;
                    let erase = core.prefs.brush_tools_eraser_mode;
                    let recorded_poly = if core.actions.is_recording_active() {
                        let mut temp = core.active_doc().vector_pen.clone();
                        temp.closed = true;
                        let poly = temp.sample_path_points(1.5);
                        if poly.len() >= 3 {
                            Some((poly.len(), CoreState::points_to_compact_json(&poly)))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let limit = core.prefs.history_limit as usize;
                    let ok = core
                        .active_doc_mut()
                        .fill_vector_pen_path(width, color, &preset, erase, limit);
                    if ok {
                        if let Some((count, points_json)) = recorded_poly {
                            core.actions.record_command(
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
                                format!("{count} 个采样点"),
                                vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                                false,
                            );
                        }
                        let doc = core.active_doc_mut();
                        doc.vector_pen.clear();
                        doc.mark_overlay_changed();
                        core.schedule_thumbnail_refresh();
                        core.status_notice = "已完成形状填充".to_string();
                    }
                }
                VectorPenMode::Path => {
                    let doc = core.active_doc_mut();
                    doc.vector_pen.cancel_drag();
                    doc.vector_pen.selected_anchor = None;
                    if !doc.vector_pen.closed && doc.vector_pen.anchor_count() >= 2 {
                        doc.vector_pen.closed = true;
                        doc.mark_overlay_changed();
                        core.status_notice = "已闭合钢笔路径".to_string();
                    } else {
                        doc.mark_overlay_changed();
                    }
                }
            }
            Ok(())
        })
    }

    fn vector_pen_delete_anchor(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            if doc.vector_pen.delete_selected_or_last() {
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    fn vector_pen_clear(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            if !doc.vector_pen.is_empty() {
                doc.vector_pen.clear();
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    // =========================================================================
    // Brush Library & 23-Attribute Editor
    // =========================================================================

    fn select_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.brush_library.select_preset(&brush_id) {
                return Err(CommandError::new("not_found", "未找到指定笔刷预设"));
            }
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            let locale = core.effective_locale_tag();
            let preset_name = core.brush_library.display_name_for(&preset, locale);
            core.sync_brush_editor_draft_from_id(&brush_id);
            core.save_brush_library_state_wasm_if_needed();
            core.actions.record_command(
                "misarin.select_brush",
                json!({ "brush_id": brush_id }),
                None,
                "切换笔刷预设",
                preset_name.clone(),
                vec![format!("笔刷: {preset_name}")],
                false,
            );
            Ok(())
        })
    }

    fn begin_edit_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core
                .brush_library
                .presets()
                .iter()
                .any(|p| p.id == brush_id)
            {
                return Err(CommandError::new("not_found", "未找到指定笔刷预设"));
            }
            core.brush_library.select_preset(&brush_id);
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&brush_id);
            core.save_brush_library_state_wasm_if_needed();
            core.active_dialog = DialogKind::BrushEditor;
            Ok(())
        })
    }

    fn select_brush_for_editing(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.brush_library.select_preset(&brush_id) {
                return Err(CommandError::new("not_found", "未找到指定笔刷预设"));
            }
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&brush_id);
            core.save_brush_library_state_wasm_if_needed();
            Ok(())
        })
    }

    fn create_new_brush(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let base_name = match core.effective_locale_tag() {
                "zh-Hant" => "新建筆刷",
                "en" => "New Brush",
                "ja" => "新規ブラシ",
                "ko" => "새 브러시",
                _ => "新建笔刷",
            };
            let created = core
                .brush_library
                .create_new_preset(base_name)
                .map_err(|e| CommandError::new("brush_create_failed", e.to_string()))?;
            core.prefs.pen_antialias_level = created.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&created.id);
            core.save_brush_library_state_wasm_if_needed();
            core.status_notice = format!("已新建笔刷: {}", created.name);
            Ok(())
        })
    }

    fn reset_brush_preset(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let target_id = if brush_id.trim().is_empty() {
                core.brush_editor_draft.id.clone()
            } else {
                brush_id
            };
            let restored = core
                .brush_library
                .reset_preset(&target_id)
                .map_err(|e| CommandError::new("brush_reset_failed", e.to_string()))?
                .ok_or_else(|| CommandError::new("not_found", "未找到指定笔刷预设"))?;
            core.prefs.pen_antialias_level = restored.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&restored.id);
            core.save_brush_library_state_wasm_if_needed();
            let locale = core.effective_locale_tag();
            let display = core.brush_library.display_name_for(&restored, locale);
            core.status_notice = format!("已重置笔刷: {display}");
            Ok(())
        })
    }

    fn select_brush_draft_shape(&mut self, shape_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let trimmed = shape_id.trim();
            if trimmed.is_empty() {
                return Ok(());
            }
            let d = &mut core.brush_editor_draft;
            d.shape_id = trimmed.to_string();
            if let Some(builtin) = BrushShape::from_id(trimmed) {
                d.shape = brush_shape_to_proto(builtin);
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn update_brush_draft(&mut self, draft: BrushPresetInfo) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.brush_editor_draft = draft;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn set_brush_draft_basic(
        &mut self,
        name: String,
        shape: BrushShapeKind,
        shape_id: String,
        author: String,
        version: String,
        spacing: f64,
        hardness: f64,
        flow: f64,
        scatter: f64,
        antialias_level: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            if !name.trim().is_empty() {
                d.name = name;
            }
            d.shape = shape;
            if !shape_id.trim().is_empty() {
                d.shape_id = shape_id;
            }
            d.author = author;
            d.version = version;
            let prev_hard = d.hardness;
            d.spacing = spacing.clamp(0.02, 2.5);
            d.hardness = hardness.clamp(0.0, 1.0);
            if (d.hfade - prev_hard).abs() < 1e-4 {
                d.hfade = d.hardness;
            }
            if (d.vfade - prev_hard).abs() < 1e-4 {
                d.vfade = d.hardness;
            }
            d.flow = flow.clamp(0.01, 1.0);
            d.scatter = scatter.clamp(0.0, 1.0);
            d.antialias_level = antialias_level.clamp(0, 9);
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_rotation(
        &mut self,
        random_rotation: bool,
        smooth_rotation: bool,
        rotation_jitter: f64,
        snap_to_pixel: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.random_rotation = random_rotation;
            d.smooth_rotation = smooth_rotation;
            d.rotation_jitter = rotation_jitter.clamp(0.0, 1.0);
            d.snap_to_pixel = snap_to_pixel;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_hollow(
        &mut self,
        hollow_enabled: bool,
        hollow_ratio: f64,
        hollow_erase_occluded_parts: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.hollow_enabled = hollow_enabled;
            d.hollow_ratio = hollow_ratio.clamp(0.0, 1.0);
            d.hollow_erase_occluded_parts = hollow_erase_occluded_parts;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_screentone(
        &mut self,
        screentone_enabled: bool,
        screentone_shape: BrushShapeKind,
        screentone_spacing: f64,
        screentone_dot_size: f64,
        screentone_rotation: f64,
        screentone_softness: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.screentone_enabled = screentone_enabled;
            d.screentone_shape = screentone_shape;
            d.screentone_spacing = screentone_spacing.clamp(2.0, 200.0);
            d.screentone_dot_size = screentone_dot_size.clamp(0.05, 1.0);
            d.screentone_rotation = screentone_rotation.clamp(-180.0, 180.0);
            d.screentone_softness = screentone_softness.clamp(0.0, 1.0);
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_tip_optics(
        &mut self,
        ratio: f64,
        hfade: f64,
        vfade: f64,
        spikes: i64,
        density: f64,
        randomness: f64,
        use_auto_spacing: bool,
        auto_spacing_coeff: f64,
        isotropic_spacing: bool,
        paint_mode: i64,
        creamy_alpha_darken: bool,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.ratio = ratio.clamp(0.01, 1.0);
            d.hfade = hfade.clamp(0.0, 1.0);
            d.vfade = vfade.clamp(0.0, 1.0);
            d.hardness = (d.hfade + d.vfade) * 0.5;
            d.spikes = spikes.clamp(2, 20);
            d.density = density.clamp(0.0, 1.0);
            d.randomness = randomness.clamp(0.0, 1.0);
            d.use_auto_spacing = use_auto_spacing;
            d.auto_spacing_coeff = auto_spacing_coeff.clamp(0.05, 5.0);
            d.isotropic_spacing = isotropic_spacing;
            d.paint_mode = paint_mode.clamp(0, 1);
            d.creamy_alpha_darken = creamy_alpha_darken;
            d.opacity = opacity.clamp(0.0, 1.0);
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_dynamics_channel(
        &mut self,
        channel: String,
        enabled: bool,
        curve: String,
        sensor: String,
        combine_mode: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            let c = if curve.trim().is_empty() {
                "0,0;1,1;".to_string()
            } else {
                curve.trim().to_string()
            };
            let s = sensor.trim().to_string();
            d.curve_combine_mode = combine_mode.clamp(0, 4);
            match channel.as_str() {
                "size" => {
                    d.size_dynamics_enabled = enabled;
                    d.size_curve = c;
                    if !s.is_empty() {
                        d.size_sensor = s;
                    }
                }
                "opacity" => {
                    d.opacity_dynamics_enabled = enabled;
                    d.opacity_curve = c;
                    if !s.is_empty() {
                        d.opacity_sensor = s;
                    }
                }
                "flow" => {
                    d.flow_dynamics_enabled = enabled;
                    d.flow_curve = c;
                    if !s.is_empty() {
                        d.flow_sensor = s;
                    }
                }
                "softness" => {
                    d.softness_dynamics_enabled = enabled;
                    d.softness_curve = c;
                    if !s.is_empty() {
                        d.softness_sensor = s;
                    }
                }
                "rotation" => {
                    d.rotation_dynamics_enabled = enabled;
                    d.rotation_curve = c;
                    if !s.is_empty() {
                        d.rotation_sensor = s;
                    }
                }
                "ratio" => {
                    d.ratio_dynamics_enabled = enabled;
                    d.ratio_curve = c;
                    if !s.is_empty() {
                        d.ratio_sensor = s;
                    }
                }
                "spacing" => {
                    d.spacing_dynamics_enabled = enabled;
                    d.spacing_curve = c;
                    if !s.is_empty() {
                        d.spacing_sensor = s;
                    }
                }
                "scatter" => {
                    d.scatter_dynamics_enabled = enabled;
                    d.scatter_curve = c;
                    if !s.is_empty() {
                        d.scatter_sensor = s;
                    }
                }
                "hue" => {
                    d.hue_dynamics_enabled = enabled;
                    d.hue_curve = c;
                    if !s.is_empty() {
                        d.hue_sensor = s;
                    }
                }
                "saturation" => {
                    d.saturation_dynamics_enabled = enabled;
                    d.saturation_curve = c;
                    if !s.is_empty() {
                        d.saturation_sensor = s;
                    }
                }
                "value" => {
                    d.value_dynamics_enabled = enabled;
                    d.value_curve = c;
                    if !s.is_empty() {
                        d.value_sensor = s;
                    }
                }
                _ => {}
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_blend_mode(&mut self, mode: BlendMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.brush_editor_draft.blend_mode = mode;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn set_brush_draft_masked_brush(
        &mut self,
        enabled: bool,
        shape: i64,
        shape_id: String,
        size_scale: f64,
        hardness: f64,
        ratio: f64,
        rotation: f64,
        rotation_jitter: f64,
        scatter: f64,
        blend_mode: i64,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.masked_brush_enabled = enabled;
            d.masked_brush_shape = shape.clamp(0, 3);
            let trimmed_sid = shape_id.trim();
            if !trimmed_sid.is_empty() {
                d.masked_brush_shape_id = trimmed_sid.to_string();
            } else {
                d.masked_brush_shape_id = BrushShape::from_u8(d.masked_brush_shape as u8)
                    .as_id()
                    .to_string();
            }
            if size_scale.is_finite() {
                d.masked_brush_size_scale = size_scale.clamp(0.05, 4.0);
            }
            if hardness.is_finite() {
                d.masked_brush_hardness = hardness.clamp(0.0, 1.0);
            }
            if ratio.is_finite() {
                d.masked_brush_ratio = ratio.clamp(0.01, 1.0);
            }
            if rotation.is_finite() {
                d.masked_brush_rotation = rotation.clamp(-180.0, 180.0);
            }
            if rotation_jitter.is_finite() {
                d.masked_brush_rotation_jitter = rotation_jitter.clamp(0.0, 1.0);
            }
            if scatter.is_finite() {
                d.masked_brush_scatter = scatter.clamp(0.0, 2.0);
            }
            d.masked_brush_blend_mode = blend_mode.clamp(0, 3);
            if opacity.is_finite() {
                d.masked_brush_opacity = opacity.clamp(0.0, 1.0);
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_pattern(
        &mut self,
        enabled: bool,
        pattern_id: String,
        scale: f64,
        strength: f64,
        mode: i64,
        invert: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.pattern_enabled = enabled;
            let trimmed_pid = pattern_id.trim();
            if !trimmed_pid.is_empty() {
                d.pattern_id = trimmed_pid.to_string();
            } else if d.pattern_id.trim().is_empty() {
                d.pattern_id = "paper_fine".to_string();
            }
            if scale.is_finite() {
                d.pattern_scale = scale.clamp(0.1, 10.0);
            }
            if strength.is_finite() {
                d.pattern_strength = strength.clamp(0.0, 1.0);
            }
            d.pattern_mode = mode.clamp(0, 2);
            d.pattern_invert = invert;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_color_jitter(
        &mut self,
        enabled: bool,
        hue_jitter: f64,
        saturation_jitter: f64,
        value_jitter: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.color_dynamics_enabled = enabled;
            if hue_jitter.is_finite() {
                d.hue_jitter = hue_jitter.clamp(0.0, 1.0);
            }
            if saturation_jitter.is_finite() {
                d.saturation_jitter = saturation_jitter.clamp(0.0, 1.0);
            }
            if value_jitter.is_finite() {
                d.value_jitter = value_jitter.clamp(0.0, 1.0);
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_eraser(&mut self, is_eraser: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.brush_editor_draft.is_eraser = is_eraser;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_draft_smudge(
        &mut self,
        enabled: bool,
        smudge_rate: f64,
        color_rate: f64,
        dulling: bool,
        overlay: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.smudge_enabled = enabled;
            if smudge_rate.is_finite() {
                d.smudge_rate = smudge_rate.clamp(0.0, 1.0);
            }
            if color_rate.is_finite() {
                d.color_rate = color_rate.clamp(0.0, 1.0);
            }
            d.smudge_dulling = dulling;
            d.smudge_overlay = overlay;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    fn set_brush_editor_curve_channel(&mut self, channel: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let normalized = match channel.trim() {
                "size" | "opacity" | "flow" | "softness" | "rotation" | "ratio" | "spacing"
                | "scatter" | "hue" | "saturation" | "value" => channel.trim().to_string(),
                _ => "size".to_string(),
            };
            core.brush_editor_curve_channel = normalized;
            Ok(())
        })
    }

    fn save_brush_draft(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let locale = core.effective_locale_tag();
            let mut preset = brush_preset_from_info(&core.brush_editor_draft);
            if let Some(orig) = core
                .brush_library
                .presets()
                .iter()
                .find(|p| p.id == preset.id)
            {
                if core.brush_library.is_name_localized(orig, locale)
                    && preset.name == core.brush_library.display_name_for(orig, locale)
                {
                    preset.name = orig.name.clone();
                }
            }
            let saved = core
                .brush_library
                .save_preset(preset)
                .map_err(|e| CommandError::new("brush_save_failed", e.to_string()))?;
            core.brush_library.select_preset(&saved.id);
            core.prefs.pen_antialias_level = saved.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&saved.id);
            core.save_brush_library_state_wasm_if_needed();
            let display = core.brush_library.display_name_for(&saved, locale);
            core.status_notice = format!("已保存笔刷: {display}");
            Ok(())
        })
    }

    fn duplicate_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = core
                .brush_library
                .export_mrb_bytes(&brush_id, true)
                .map_err(|e| CommandError::new("brush_duplicate_failed", e.to_string()))?;
            let mut cloned = core
                .brush_library
                .import_mrb_bytes(&bytes)
                .map_err(|e| CommandError::new("brush_duplicate_failed", e.to_string()))?;
            let locale = core.effective_locale_tag();
            if let Some(orig) = core
                .brush_library
                .presets()
                .iter()
                .find(|p| p.id == brush_id)
                .cloned()
            {
                if core.brush_library.is_name_localized(&orig, locale) {
                    let localized = core.brush_library.display_name_for(&orig, locale);
                    let suffix = match locale {
                        "zh-Hant" => "副本",
                        "en" => "Copy",
                        "ja" => "コピー",
                        "ko" => "복사본",
                        _ => "副本",
                    };
                    let mut cand = format!("{localized} {suffix}");
                    let used: std::collections::HashSet<String> = core
                        .brush_library
                        .presets()
                        .iter()
                        .filter(|p| p.id != cloned.id)
                        .map(|p| p.name.clone())
                        .collect();
                    if used.contains(&cand) {
                        let mut n = 2usize;
                        while used.contains(&format!("{localized} {suffix} {n}")) {
                            n += 1;
                        }
                        cand = format!("{localized} {suffix} {n}");
                    }
                    cloned.name = cand;
                    cloned = core
                        .brush_library
                        .save_preset(cloned)
                        .map_err(|e| CommandError::new("brush_duplicate_failed", e.to_string()))?;
                }
            }
            core.brush_library.select_preset(&cloned.id);
            core.prefs.pen_antialias_level = cloned.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&cloned.id);
            core.save_brush_library_state_wasm_if_needed();
            core.status_notice = format!("已复制笔刷: {}", cloned.name);
            Ok(())
        })
    }

    fn delete_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let removed = core
                .brush_library
                .remove_preset(&brush_id)
                .map_err(|e| CommandError::new("brush_delete_failed", e.to_string()))?;
            if !removed {
                return Err(CommandError::new(
                    "cannot_delete_brush",
                    "无法删除内置笔刷或最后一个笔刷",
                ));
            }
            let sel_id = core.brush_library.selected_id().to_string();
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&sel_id);
            core.save_brush_library_state_wasm_if_needed();
            core.status_notice = "已删除自定义笔刷".to_string();
            Ok(())
        })
    }

    fn import_brush_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| Self::open_file_into_core(core, &path))
    }

    fn export_brush_file(&mut self, brush_id: String, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = core
                .brush_library
                .export_mrb_bytes(&brush_id, true)
                .map_err(|e| CommandError::new("brush_export_failed", e.to_string()))?;
            let target = file_io::normalize_download_ext(&path, "mrb");
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出笔刷: {display}");
            Ok(())
        })
    }

    fn import_brush_shape_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let name = file_io::display_name(&path);
            let file_type = BrushShapeFileType::from_path(&name)
                .ok_or_else(|| CommandError::invalid_params("仅支持 .svg 或 .png 笔尖"))?;
            let bytes = file_io::read_bytes(&path)?;
            let stem = Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("custom_tip");
            let id = core
                .brush_library
                .shape_library_mut()
                .import_shape_bytes(stem, &bytes, file_type)
                .map_err(|e| CommandError::new("shape_import_failed", e.to_string()))?;
            core.brush_editor_draft.shape_id = id.clone();
            core.refresh_brush_previews();
            core.status_notice = format!("已导入笔尖: {id}");
            Ok(())
        })
    }

    fn import_brush_pattern_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let name = file_io::display_name(&path);
            let bytes = file_io::read_bytes(&path)?;
            let stem = Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("custom_pattern");
            let def = core
                .pattern_library
                .import_pattern_bytes(stem, &bytes)
                .map_err(|e| CommandError::new("pattern_import_failed", e))?;
            core.refresh_brush_pattern_previews();
            core.brush_editor_draft.pattern_id = def.id.clone();
            core.brush_editor_draft.pattern_enabled = true;
            core.refresh_brush_previews();
            core.status_notice = format!("已导入纸张纹理: {}", def.name);
            Ok(())
        })
    }

    // =========================================================================
    // Layer System (27 Blend Modes)
    // =========================================================================

    fn add_layer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let (insert_at, parent_id) = if let Some(sel_idx) = doc.selected_layer_index() {
                if doc.layers[sel_idx].is_group {
                    doc.layers[sel_idx].expanded = true;
                    (sel_idx, Some(doc.layers[sel_idx].id.clone()))
                } else {
                    (sel_idx + 1, doc.layers[sel_idx].parent_id.clone())
                }
            } else {
                (doc.layers.len(), None)
            };
            let leaf_count = doc.layers.iter().filter(|l| !l.is_group).count();
            let name = crate::i18n::default_layer_name(locale, leaf_count + 1);
            let mut layer = LiveLayer::blank(name, doc.width, doc.height);
            layer.parent_id = parent_id;
            let new_id = layer.id.clone();
            doc.layers.insert(insert_at, layer);
            doc.normalize_layer_hierarchy();
            if let Some(actual_idx) = doc.layer_index(&new_id) {
                doc.refresh_layer_thumbnail(actual_idx);
            }
            doc.set_single_selected_layer(new_id);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.actions.record_command(
                "misarin.add_layer",
                json!({}),
                None,
                "新建图层",
                "新建透明图层",
                vec!["新建透明图层".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn delete_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let locale = core.effective_locale_tag();
            let limit = core.prefs.history_limit as usize;
            let (remove_indices, removed_name, cancel_text) = {
                let doc = core.active_doc();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                let sub = doc.subtree_indices(idx);
                if sub.iter().any(|&i| doc.is_effective_locked(i)) {
                    return Err(CommandError::new(
                        "layer_locked",
                        crate::i18n::notice_layer_locked(locale),
                    ));
                }
                let removed_leaves = sub.iter().filter(|&&i| !doc.layers[i].is_group).count();
                let total_leaves = doc.layers.iter().filter(|l| !l.is_group).count();
                if total_leaves <= removed_leaves {
                    return Err(CommandError::new(
                        "cannot_delete_layer",
                        crate::i18n::err_keep_at_least_one_layer(locale),
                    ));
                }
                let cancel_text = core
                    .text_tool
                    .editing_layer_id
                    .as_deref()
                    .is_some_and(|editing| sub.iter().any(|&i| doc.layers[i].id == editing));
                (sub, doc.layers[idx].name.clone(), cancel_text)
            };
            if cancel_text {
                core.cancel_text_session();
            }
            let doc = core.active_doc_mut();
            let lowest_removed = *remove_indices.first().unwrap_or(&0);
            doc.push_undo(limit);
            for idx in remove_indices.into_iter().rev() {
                let removed = doc.layers.remove(idx);
                mem_images::remove_slot(&format!("layer/{}/{}", doc.id, removed.id));
                doc.selected_layer_ids.retain(|id| id != &removed.id);
            }
            if doc.layer_index(&doc.selected_layer_id).is_none() {
                let next_idx = lowest_removed.saturating_sub(1).min(doc.layers.len() - 1);
                doc.selected_layer_id = doc.layers[next_idx].id.clone();
            }
            doc.normalize_layer_hierarchy();
            doc.normalize_layer_selection();
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.actions.record_command(
                "misarin.delete_layer",
                json!({}),
                Some(layer_target),
                "删除图层",
                format!("删除图层 {removed_name}"),
                vec![format!("图层: {removed_name}")],
                false,
            );
            Ok(())
        })
    }

    fn duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let locale = core.effective_locale_tag();
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err(CommandError::new("not_found", "未找到图层"));
            };
            let sub = doc.subtree_indices(idx);
            doc.push_undo(limit);
            let mut id_map = std::collections::HashMap::<String, String>::new();
            for &si in &sub {
                id_map.insert(
                    doc.layers[si].id.clone(),
                    misa_rin_formats::rin::generate_layer_id(),
                );
            }
            let insert_at = *sub.last().unwrap_or(&idx) + 1;
            let mut clones = Vec::with_capacity(sub.len());
            for &si in &sub {
                let mut copy = doc.layers[si].clone();
                let new_id = id_map.get(&copy.id).cloned().unwrap_or_else(misa_rin_formats::rin::generate_layer_id);
                copy.id = new_id;
                if si == idx {
                    copy.name = crate::i18n::layer_copy_name(locale, &copy.name);
                } else if let Some(ref pid) = copy.parent_id {
                    if let Some(mapped) = id_map.get(pid) {
                        copy.parent_id = Some(mapped.clone());
                    }
                }
                copy.thumb_dirty = !copy.is_group;
                clones.push(copy);
            }
            let copy_name = clones.last().map(|l| l.name.clone()).unwrap_or_default();
            let new_root_id = id_map.get(&layer_id).cloned().unwrap_or_default();
            for (offset, copy) in clones.into_iter().enumerate() {
                doc.layers.insert(insert_at + offset, copy);
            }
            doc.normalize_layer_hierarchy();
            doc.set_single_selected_layer(new_root_id);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.actions.record_command(
                "misarin.duplicate_layer",
                json!({}),
                Some(layer_target),
                "复制图层",
                format!("复制为 {copy_name}"),
                vec![format!("副本: {copy_name}")],
                false,
            );
            Ok(())
        })
    }

    fn merge_layer_down(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let locale = core.effective_locale_tag();
            let is_group = {
                let doc = core.active_doc();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                doc.layers[idx].is_group
            };

            if is_group {
                // Flatten/merge the entire group subtree into a single raster layer.
                let (sub, cancel_text) = {
                    let doc = core.active_doc();
                    let Some(idx) = doc.layer_index(&layer_id) else {
                        return Err(CommandError::new("not_found", "未找到图层"));
                    };
                    let sub = doc.subtree_indices(idx);
                    if sub.iter().any(|&i| doc.is_effective_locked(i)) {
                        return Err(CommandError::new(
                            "layer_locked",
                            crate::i18n::notice_layer_locked(locale),
                        ));
                    }
                    let cancel_text = core
                        .text_tool
                        .editing_layer_id
                        .as_deref()
                        .is_some_and(|editing| sub.iter().any(|&i| doc.layers[i].id == editing));
                    (sub, cancel_text)
                };
                if cancel_text {
                    core.cancel_text_session();
                }
                let doc = core.active_doc_mut();
                let Some(group_idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                doc.push_undo(limit);
                let w = doc.width as usize;
                let h = doc.height as usize;
                let group_parent = doc.layers[group_idx].parent_id.clone();
                let group_name = doc.layers[group_idx].name.clone();
                let group_visible = doc.layers[group_idx].visible;
                let group_opacity = doc.layers[group_idx].opacity;
                let group_clipping = doc.layers[group_idx].clipping_mask;
                let group_blend = if doc.layers[group_idx].blend_mode == BlendMode::PassThrough {
                    BlendMode::Normal
                } else {
                    doc.layers[group_idx].blend_mode.clone()
                };

                // Composite descendants (excluding group header itself) into an isolated ARGB buffer.
                let mut child_canvas_layers = Vec::with_capacity(sub.len());
                for &si in &sub {
                    if si == group_idx {
                        continue;
                    }
                    let l = &doc.layers[si];
                    let remapped_parent = if l.parent_id.as_deref() == Some(layer_id.as_str()) {
                        None
                    } else {
                        l.parent_id.clone()
                    };
                    child_canvas_layers.push(misa_rin_formats::rin::CanvasLayerData {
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
                            Some(misa_rin_formats::blend::argb_to_rgba(&l.pixels))
                        },
                        bitmap_width: if l.is_group { None } else { Some(doc.width) },
                        bitmap_height: if l.is_group { None } else { Some(doc.height) },
                        bitmap_left: if l.is_group { None } else { Some(0) },
                        bitmap_top: if l.is_group { None } else { Some(0) },
                        text: None,
                        scene_3d: None,
                        transform_source: None,
                        is_group: l.is_group,
                        parent_id: remapped_parent,
                        expanded: l.expanded,
                    });
                }
                let merged_pixels =
                    misa_rin_formats::blend::composite_layers_argb(w, h, &child_canvas_layers);
                let insert_at = *sub.first().unwrap_or(&group_idx);
                for &si in sub.iter().rev() {
                    let removed = doc.layers.remove(si);
                    mem_images::remove_slot(&format!("layer/{}/{}", doc.id, removed.id));
                }
                let mut flattened = LiveLayer::blank(group_name, doc.width, doc.height);
                flattened.id = layer_id.clone();
                flattened.visible = group_visible;
                flattened.opacity = group_opacity;
                flattened.clipping_mask = group_clipping;
                flattened.blend_mode = group_blend;
                flattened.parent_id = group_parent;
                flattened.set_pixels_owned(merged_pixels);
                flattened.thumb_dirty = true;
                doc.layers.insert(insert_at, flattened);
                doc.normalize_layer_hierarchy();
                doc.set_single_selected_layer(layer_id);
                doc.mark_changed(true);
                core.schedule_thumbnail_refresh();
                return Ok(());
            }

            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err(CommandError::new("not_found", "未找到图层"));
            };
            if idx == 0 || doc.layers[idx - 1].is_group {
                return Err(CommandError::new(
                    "cannot_merge",
                    crate::i18n::err_cannot_merge_bottom_layer(locale),
                ));
            }
            if doc.is_effective_locked(idx) || doc.is_effective_locked(idx - 1) {
                return Err(CommandError::new(
                    "layer_locked",
                    crate::i18n::notice_layer_locked(locale),
                ));
            }
            doc.push_undo(limit);
            let upper = doc.layers.remove(idx);
            let lower = &mut doc.layers[idx - 1];
            let mode = blend_to_rin(upper.blend_mode);
            let op = upper.opacity.clamp(0.0, 1.0);
            for (i, dst_px) in lower.pixels_mut().iter_mut().enumerate() {
                let src = upper.pixels.get(i).copied().unwrap_or(0);
                let src_a = ((src >> 24) & 0xff) as f64;
                if src_a <= 0.0 || !upper.visible {
                    continue;
                }
                let mut eff = op;
                if upper.clipping_mask {
                    let dst_a = ((*dst_px >> 24) & 0xff) as f64;
                    if dst_a <= 0.0 {
                        continue;
                    }
                    eff *= dst_a / 255.0;
                }
                let eff_a = (src_a * eff).round().clamp(0.0, 255.0) as u32;
                if eff_a == 0 {
                    continue;
                }
                let eff_src = (eff_a << 24) | (src & 0x00FF_FFFF);
                *dst_px = blend_argb(*dst_px, eff_src, mode, i);
            }
            lower.text = None;
            lower.text_box_size = None;
            lower.overflow = None;
            lower.thumb_dirty = true;
            let lower_id = lower.id.clone();
            doc.normalize_layer_hierarchy();
            doc.set_single_selected_layer(lower_id);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.actions.record_command(
                "misarin.merge_layer_down",
                json!({}),
                Some(layer_target),
                "向下合并图层",
                "向下合并图层",
                vec!["操作: 向下合并".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn rasterize_text_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let is_text = {
                let doc = core.active_doc();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                doc.layers[idx].text.is_some()
            };
            if !is_text {
                if core
                    .text_layer_guard
                    .as_ref()
                    .is_some_and(|g| g.layer_id == layer_id)
                {
                    core.dismiss_text_layer_guard();
                }
                return Ok(());
            }
            {
                let doc = core.active_doc_mut();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                doc.push_undo(limit);
                doc.layers[idx].text = None;
                doc.layers[idx].text_box_size = None;
                doc.layers[idx].thumb_dirty = true;
                doc.mark_changed(true);
            }
            core.schedule_thumbnail_refresh();
            if core.text_tool.editing_layer_id.as_deref() == Some(layer_id.as_str()) {
                core.cancel_text_session();
            }
            core.dismiss_text_layer_guard();
            core.status_notice = "已栅格化文本图层".to_string();
            core.actions.record_command(
                "misarin.rasterize_text_layer",
                json!({}),
                Some(layer_target),
                "栅格化文本图层",
                "转为位图图层",
                vec!["操作: 栅格化文本图层".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn rasterize_text_layer_from_guard(&mut self) -> Result<(), CommandError> {
        let target_layer_id = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.text_layer_guard
                .as_ref()
                .map(|guard| guard.layer_id.as_str())
                .filter(|id| !id.is_empty() && g.active_doc().layer_index(id).is_some())
                .map(ToString::to_string)
                .unwrap_or_else(|| g.active_doc().selected_layer_id.clone())
        };
        let res = self.rasterize_text_layer(target_layer_id);
        let _ = self.with_core(false, |core| {
            core.dismiss_text_layer_guard();
            Ok(())
        });
        res
    }

    fn dismiss_text_layer_guard(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.dismiss_text_layer_guard();
            Ok(())
        })
    }

    fn set_text_layer_guard_hovered(&mut self, hovered: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_text_layer_guard_hovered(hovered);
            Ok(())
        })
    }

    fn select_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let touch_mods = core.effective_touch_modifiers();
            let (changed, target_name, record_single) = {
                let doc = core.active_doc_mut();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                let target_name = doc.layers[idx].name.clone();
                if (touch_mods & crate::core_state::MOD_SHIFT) != 0 {
                    let changed = doc.range_select_layer(&layer_id);
                    (changed, target_name, false)
                } else if (touch_mods & crate::core_state::MOD_CTRL) != 0 {
                    let changed = doc.toggle_selected_layer(&layer_id);
                    (changed, target_name, false)
                } else {
                    let changed = doc.set_single_selected_layer(layer_id);
                    (changed, target_name, true)
                }
            };
            core.dismiss_text_layer_guard_if_layer_changed();
            if changed && record_single {
                core.actions.record_command(
                    "misarin.select_layer_by_name",
                    json!({ "name": target_name }),
                    Some(LayerTargetRef::ByName(target_name.clone())),
                    "选择图层",
                    format!("选择图层 \"{target_name}\""),
                    vec![format!("图层名: {target_name}")],
                    false,
                );
            }
            Ok(())
        })
    }

    fn select_layer_toggle(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                doc.toggle_selected_layer(&layer_id);
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn select_layer_range(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                doc.range_select_layer(&layer_id);
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn select_layer_for_context(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                if !doc.is_layer_selected(&layer_id) {
                    doc.set_single_selected_layer(layer_id);
                }
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn select_layer_add(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                doc.select_layer_add(&layer_id);
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn select_layer_as_first(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                doc.select_layer_as_first(&layer_id);
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn select_layer_as_last(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                doc.select_layer_as_last(&layer_id);
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn deselect_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                doc.deselect_layer(&layer_id);
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn select_all_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_doc_mut().select_all_layers();
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn deselect_multi_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_doc_mut().deselect_multi_layers();
            Ok(())
        })
    }

    fn select_layer_step(&mut self, delta: i64, extend: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_doc_mut().step_layer_selection(delta, extend);
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    fn add_layer_group(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let group_num = doc.layers.iter().filter(|l| l.is_group).count() + 1;
            let name = crate::i18n::default_layer_group_name(locale, group_num);
            let (insert_at, parent_id) = if let Some(sel_idx) = doc.selected_layer_index() {
                (sel_idx + 1, doc.layers[sel_idx].parent_id.clone())
            } else {
                (doc.layers.len(), None)
            };
            let mut group = LiveLayer::new_group(name);
            group.parent_id = parent_id;
            let new_id = group.id.clone();
            doc.layers.insert(insert_at, group);
            doc.normalize_layer_hierarchy();
            doc.set_single_selected_layer(new_id);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn group_selected_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let roots = doc.top_level_selected_ids(&sel_ids);
            if roots.is_empty() {
                return Err(CommandError::new("not_found", "未找到图层"));
            }
            let top_root_idx = roots
                .iter()
                .filter_map(|id| doc.layer_index(id))
                .max()
                .unwrap_or(doc.layers.len().saturating_sub(1));
            let inherited_parent = doc.layers[top_root_idx].parent_id.clone();
            let group_num = doc.layers.iter().filter(|l| l.is_group).count() + 1;
            let name = crate::i18n::default_layer_group_name(locale, group_num);

            doc.push_undo(limit);
            let mut group = LiveLayer::new_group(name);
            group.parent_id = inherited_parent;
            let group_id = group.id.clone();

            // Reparent all selected roots into the new group and insert the group header
            // right above the highest selected root; `normalize_layer_hierarchy` gathers
            // their full subtrees contiguously underneath the new group header.
            for rid in &roots {
                if let Some(idx) = doc.layer_index(rid) {
                    doc.layers[idx].parent_id = Some(group_id.clone());
                }
            }
            doc.layers.insert(top_root_idx + 1, group);
            doc.normalize_layer_hierarchy();
            doc.set_single_selected_layer(group_id);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let Some(mut target_idx) = doc.layer_index(&layer_id) else {
                return Err(CommandError::new("not_found", "未找到图层"));
            };
            // If called on a layer inside a group, dissolve its immediate parent group.
            if !doc.layers[target_idx].is_group {
                let Some(pid) = doc.layers[target_idx].parent_id.clone() else {
                    return Ok(());
                };
                let Some(pidx) = doc.layer_index(&pid) else {
                    return Ok(());
                };
                target_idx = pidx;
            }
            let group_id = doc.layers[target_idx].id.clone();
            let grand_parent = doc.layers[target_idx].parent_id.clone();
            doc.push_undo(limit);
            let mut direct_children = Vec::new();
            for l in &mut doc.layers {
                if l.parent_id.as_deref() == Some(group_id.as_str()) {
                    l.parent_id = grand_parent.clone();
                    direct_children.push(l.id.clone());
                }
            }
            doc.layers.remove(target_idx);
            mem_images::remove_slot(&format!("layer/{}/{}", doc.id, group_id));
            doc.normalize_layer_hierarchy();
            if !direct_children.is_empty() {
                let top_child = direct_children.last().cloned().unwrap();
                doc.selected_layer_id = top_child.clone();
                doc.selected_layer_ids = direct_children;
                doc.layer_selection_anchor_id = Some(top_child);
                doc.normalize_layer_selection();
                doc.invalidate_tier_cache();
            } else {
                let next_idx = target_idx.saturating_sub(1).min(doc.layers.len() - 1);
                let next_id = doc.layers[next_idx].id.clone();
                doc.set_single_selected_layer(next_id);
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn ungroup_selected_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let mut group_ids = Vec::new();
            for id in &sel_ids {
                if let Some(idx) = doc.layer_index(id) {
                    if doc.layers[idx].is_group {
                        if !group_ids.iter().any(|g| g == id) {
                            group_ids.push(id.clone());
                        }
                    } else if let Some(ref pid) = doc.layers[idx].parent_id {
                        if !group_ids.iter().any(|g| g == pid) {
                            group_ids.push(pid.clone());
                        }
                    }
                }
            }
            if group_ids.is_empty() {
                return Ok(());
            }
            doc.push_undo(limit);
            let mut promoted_ids = Vec::new();
            for gid in &group_ids {
                let Some(gidx) = doc.layer_index(gid) else {
                    continue;
                };
                let grand_parent = doc.layers[gidx].parent_id.clone();
                for l in &mut doc.layers {
                    if l.parent_id.as_deref() == Some(gid.as_str()) {
                        l.parent_id = grand_parent.clone();
                        if !promoted_ids.iter().any(|p| p == &l.id) {
                            promoted_ids.push(l.id.clone());
                        }
                    }
                }
                doc.layers.remove(gidx);
                mem_images::remove_slot(&format!("layer/{}/{}", doc.id, gid));
            }
            doc.normalize_layer_hierarchy();
            promoted_ids.retain(|id| doc.layer_index(id).is_some());
            if !promoted_ids.is_empty() {
                let top = promoted_ids.last().cloned().unwrap();
                doc.selected_layer_id = top.clone();
                doc.selected_layer_ids = promoted_ids;
                doc.layer_selection_anchor_id = Some(top);
                doc.normalize_layer_selection();
                doc.invalidate_tier_cache();
            } else {
                doc.normalize_layer_selection();
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn toggle_layer_group_expanded(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err(CommandError::new("not_found", "未找到图层"));
            };
            if !doc.layers[idx].is_group {
                return Ok(());
            }
            let next_expanded = !doc.layers[idx].expanded;
            doc.layers[idx].expanded = next_expanded;
            if !next_expanded {
                // If collapsing hides any currently selected descendant, fold selection to the group row.
                let mut had_hidden = false;
                let mut kept = Vec::new();
                for id in doc.effective_selected_layer_ids() {
                    if let Some(i) = doc.layer_index(&id) {
                        if doc.is_descendant_of(i, &layer_id) {
                            had_hidden = true;
                        } else {
                            kept.push(id);
                        }
                    }
                }
                if had_hidden {
                    if !kept.iter().any(|id| id == &layer_id) {
                        kept.push(layer_id.clone());
                    }
                    if doc
                        .layer_index(&doc.selected_layer_id)
                        .is_some_and(|i| doc.is_descendant_of(i, &layer_id))
                    {
                        doc.selected_layer_id = layer_id.clone();
                        doc.invalidate_tier_cache();
                    }
                    doc.selected_layer_ids = kept;
                    doc.normalize_layer_selection();
                }
            }
            doc.revision = doc.revision.saturating_add(1);
            Ok(())
        })
    }

    fn move_layer_out_of_group(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let target_ids = if sel_ids.len() > 1 && sel_ids.iter().any(|id| id == &layer_id) {
                doc.top_level_selected_ids(&sel_ids)
            } else {
                vec![layer_id]
            };
            let mut changed = false;
            for tid in &target_ids {
                if let Some(idx) = doc.layer_index(tid) {
                    if doc.layers[idx].parent_id.is_some() {
                        changed = true;
                        break;
                    }
                }
            }
            if !changed {
                return Ok(());
            }
            doc.push_undo(limit);
            for tid in &target_ids {
                let Some(idx) = doc.layer_index(tid) else {
                    continue;
                };
                let Some(pid) = doc.layers[idx].parent_id.clone() else {
                    continue;
                };
                let grand_parent = doc
                    .layer_index(&pid)
                    .and_then(|pidx| doc.layers[pidx].parent_id.clone());
                let sub = doc.subtree_indices(idx);
                let parent_idx = doc.layer_index(&pid).unwrap_or(idx);
                let mut extracted = Vec::with_capacity(sub.len());
                for &si in sub.iter().rev() {
                    extracted.push(doc.layers.remove(si));
                }
                extracted.reverse();
                if let Some(root) = extracted.last_mut() {
                    root.parent_id = grand_parent;
                }
                let insert_at = doc
                    .layer_index(&pid)
                    .map(|pidx| pidx + 1)
                    .unwrap_or(parent_idx.min(doc.layers.len()));
                for (offset, item) in extracted.into_iter().enumerate() {
                    doc.layers.insert(insert_at + offset, item);
                }
            }
            doc.normalize_layer_hierarchy();
            doc.normalize_layer_selection();
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn context_duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.duplicate_selected_layers()
        } else {
            self.duplicate_layer(layer_id)
        }
    }

    fn context_merge_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.merge_selected_layers()
        } else {
            self.merge_layer_down(layer_id)
        }
    }

    fn context_delete_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.delete_selected_layers()
        } else {
            self.delete_layer(layer_id)
        }
    }

    fn context_group_layers(&mut self, layer_id: String) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.group_selected_layers()
        } else {
            self.with_core(true, |core| {
                let limit = core.prefs.history_limit as usize;
                let locale = core.effective_locale_tag();
                let doc = core.active_doc_mut();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                let inherited_parent = doc.layers[idx].parent_id.clone();
                let group_num = doc.layers.iter().filter(|l| l.is_group).count() + 1;
                let name = crate::i18n::default_layer_group_name(locale, group_num);
                doc.push_undo(limit);
                let mut group = LiveLayer::new_group(name);
                group.parent_id = inherited_parent;
                let group_id = group.id.clone();
                doc.layers[idx].parent_id = Some(group_id.clone());
                doc.layers.insert(idx + 1, group);
                doc.normalize_layer_hierarchy();
                doc.set_single_selected_layer(group_id);
                doc.mark_changed(true);
                core.schedule_thumbnail_refresh();
                Ok(())
            })
        }
    }

    fn context_ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.ungroup_selected_layers()
        } else {
            self.ungroup_layer(layer_id)
        }
    }

    fn context_set_layer_visibility(
        &mut self,
        layer_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.set_selected_layers_visibility(visible)
        } else {
            self.set_layer_visibility(layer_id, visible)
        }
    }

    fn context_set_layer_locked(
        &mut self,
        layer_id: String,
        locked: bool,
    ) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.set_selected_layers_locked(locked)
        } else {
            self.set_layer_locked(layer_id, locked)
        }
    }

    fn context_set_layer_alpha_lock(
        &mut self,
        layer_id: String,
        alpha_lock: bool,
    ) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.set_selected_layers_alpha_lock(alpha_lock)
        } else {
            self.set_layer_alpha_lock(layer_id, alpha_lock)
        }
    }

    fn context_set_layer_clipping_mask(
        &mut self,
        layer_id: String,
        clipping: bool,
    ) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.set_selected_layers_clipping_mask(clipping)
        } else {
            self.set_layer_clipping_mask(layer_id, clipping)
        }
    }

    fn context_fill_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.fill_selected_layers()
        } else {
            self.fill_layer(layer_id)
        }
    }

    fn context_clear_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        let is_multi_selected = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let doc = guard.active_doc();
            doc.effective_selected_layer_ids().len() > 1 && doc.is_layer_selected(&layer_id)
        };
        if is_multi_selected {
            self.clear_selected_layers()
        } else {
            self.clear_layer(layer_id)
        }
    }

    fn duplicate_selected_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let locale = core.effective_locale_tag();
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let roots = doc.top_level_selected_ids(&sel_ids);
            if roots.is_empty() {
                return Err(CommandError::new("not_found", "未找到图层"));
            }
            let all_indices = doc.expand_selection_to_subtree_indices(&roots);
            if all_indices.is_empty() {
                return Err(CommandError::new("not_found", "未找到图层"));
            }
            doc.push_undo(limit);
            let mut id_map = std::collections::HashMap::<String, String>::new();
            for &si in &all_indices {
                id_map.insert(
                    doc.layers[si].id.clone(),
                    misa_rin_formats::rin::generate_layer_id(),
                );
            }
            let root_set: std::collections::HashSet<&str> =
                roots.iter().map(String::as_str).collect();
            let insert_base = *all_indices.last().unwrap() + 1;
            let mut clones = Vec::with_capacity(all_indices.len());
            let mut new_root_ids = Vec::with_capacity(roots.len());
            for &si in &all_indices {
                let mut copy = doc.layers[si].clone();
                let orig_id = copy.id.clone();
                let new_id = id_map
                    .get(&orig_id)
                    .cloned()
                    .unwrap_or_else(misa_rin_formats::rin::generate_layer_id);
                copy.id = new_id.clone();
                if root_set.contains(orig_id.as_str()) {
                    copy.name = crate::i18n::layer_copy_name(locale, &copy.name);
                    new_root_ids.push(new_id);
                } else if let Some(ref pid) = copy.parent_id {
                    if let Some(mapped) = id_map.get(pid) {
                        copy.parent_id = Some(mapped.clone());
                    }
                }
                copy.thumb_dirty = !copy.is_group;
                clones.push(copy);
            }
            for (offset, copy) in clones.into_iter().enumerate() {
                doc.layers.insert(insert_base + offset, copy);
            }
            doc.normalize_layer_hierarchy();
            if let Some(top_id) = new_root_ids.last().cloned() {
                doc.selected_layer_id = top_id.clone();
                doc.selected_layer_ids = new_root_ids;
                doc.layer_selection_anchor_id = Some(top_id);
                doc.normalize_layer_selection();
                doc.invalidate_tier_cache();
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn merge_selected_layers(&mut self) -> Result<(), CommandError> {
        let single_id = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let sel = guard.active_doc().effective_selected_layer_ids();
            if sel.len() <= 1 {
                Some(guard.active_doc().selected_layer_id.clone())
            } else {
                None
            }
        };
        if let Some(id) = single_id {
            return self.merge_layer_down(id);
        }
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let locale = core.effective_locale_tag();
            let (roots, all_indices, cancel_text) = {
                let doc = core.active_doc();
                let sel_ids = doc.effective_selected_layer_ids();
                let roots = doc.top_level_selected_ids(&sel_ids);
                let all_indices = doc.expand_selection_to_subtree_indices(&roots);
                if all_indices.is_empty() {
                    return Err(CommandError::new("cannot_merge", "需要至少选中两个图层"));
                }
                if all_indices.iter().any(|&i| doc.is_effective_locked(i)) {
                    return Err(CommandError::new(
                        "layer_locked",
                        crate::i18n::notice_layer_locked(locale),
                    ));
                }
                let cancel_text = core
                    .text_tool
                    .editing_layer_id
                    .as_deref()
                    .is_some_and(|editing| {
                        all_indices.iter().any(|&i| doc.layers[i].id == editing)
                    });
                (roots, all_indices, cancel_text)
            };
            if cancel_text {
                core.cancel_text_session();
            }
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let w = doc.width as usize;
            let h = doc.height as usize;
            let root_set: std::collections::HashSet<&str> =
                roots.iter().map(String::as_str).collect();
            let mut canvas_layers = Vec::with_capacity(all_indices.len());
            for &idx in &all_indices {
                let l = &doc.layers[idx];
                let remapped_parent = if root_set.contains(l.id.as_str()) {
                    None
                } else {
                    l.parent_id.clone()
                };
                canvas_layers.push(misa_rin_formats::rin::CanvasLayerData {
                    id: l.id.clone(),
                    name: l.name.clone(),
                    visible: l.visible,
                    opacity: l.opacity as f32,
                    locked: l.locked,
                    alpha_lock: l.alpha_lock,
                    clipping_mask: if root_set.contains(l.id.as_str()) && idx == all_indices[0] {
                        false
                    } else {
                        l.clipping_mask
                    },
                    blend_mode: blend_to_rin(l.blend_mode.clone()),
                    fill_color: None,
                    bitmap: if l.is_group {
                        None
                    } else {
                        Some(misa_rin_formats::blend::argb_to_rgba(&l.pixels))
                    },
                    bitmap_width: if l.is_group { None } else { Some(doc.width) },
                    bitmap_height: if l.is_group { None } else { Some(doc.height) },
                    bitmap_left: if l.is_group { None } else { Some(0) },
                    bitmap_top: if l.is_group { None } else { Some(0) },
                    text: None,
                    scene_3d: None,
                    transform_source: None,
                    is_group: l.is_group,
                    parent_id: remapped_parent,
                    expanded: l.expanded,
                });
            }
            let merged = misa_rin_formats::blend::composite_layers_argb(w, h, &canvas_layers);

            let base_idx = all_indices[0];
            let base_parent = doc
                .layer_index(roots.first().map(String::as_str).unwrap_or(""))
                .and_then(|i| doc.layers[i].parent_id.clone());
            let base_name = doc.layers[base_idx].name.clone();
            let target_id = doc.layers[base_idx].id.clone();
            for &idx in all_indices.iter().rev() {
                let removed = doc.layers.remove(idx);
                mem_images::remove_slot(&format!("layer/{}/{}", doc.id, removed.id));
            }
            let mut merged_layer = LiveLayer::blank(base_name, doc.width, doc.height);
            merged_layer.id = target_id.clone();
            merged_layer.parent_id = base_parent;
            merged_layer.set_pixels_owned(merged);
            merged_layer.thumb_dirty = true;
            doc.layers.insert(base_idx.min(doc.layers.len()), merged_layer);
            doc.normalize_layer_hierarchy();
            doc.set_single_selected_layer(target_id);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn delete_selected_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let locale = core.effective_locale_tag();
            let limit = core.prefs.history_limit as usize;
            let (remove_indices, locked_skipped) = {
                let doc = core.active_doc();
                let sel_ids = doc.effective_selected_layer_ids();
                let roots = doc.top_level_selected_ids(&sel_ids);
                let mut removable_roots = Vec::new();
                let mut locked = 0usize;
                for id in roots {
                    if let Some(idx) = doc.layer_index(&id) {
                        let sub = doc.subtree_indices(idx);
                        if sub.iter().any(|&si| doc.is_effective_locked(si)) {
                            locked += 1;
                        } else {
                            removable_roots.push(id);
                        }
                    }
                }
                let indices = doc.expand_selection_to_subtree_indices(&removable_roots);
                (indices, locked)
            };
            if remove_indices.is_empty() {
                if locked_skipped > 0 {
                    return Err(CommandError::new(
                        "layer_locked",
                        crate::i18n::notice_layer_locked(locale),
                    ));
                }
                return Err(CommandError::new("not_found", "未找到图层"));
            }
            {
                let doc = core.active_doc();
                let removed_leaves = remove_indices
                    .iter()
                    .filter(|&&i| !doc.layers[i].is_group)
                    .count();
                let total_leaves = doc.layers.iter().filter(|l| !l.is_group).count();
                if total_leaves <= removed_leaves {
                    return Err(CommandError::new(
                        "cannot_delete_layer",
                        crate::i18n::err_keep_at_least_one_layer(locale),
                    ));
                }
            }
            if let Some(editing) = core.text_tool.editing_layer_id.as_deref() {
                let doc = core.active_doc();
                if remove_indices.iter().any(|&i| doc.layers[i].id == editing) {
                    core.cancel_text_session();
                }
            }
            let doc = core.active_doc_mut();
            let lowest_removed = *remove_indices.first().unwrap_or(&0);
            doc.push_undo(limit);
            for idx in remove_indices.into_iter().rev() {
                let removed = doc.layers.remove(idx);
                mem_images::remove_slot(&format!("layer/{}/{}", doc.id, removed.id));
                doc.selected_layer_ids.retain(|id| id != &removed.id);
            }
            doc.normalize_layer_hierarchy();
            if doc.layer_index(&doc.selected_layer_id).is_none() {
                let next_idx = lowest_removed.saturating_sub(1).min(doc.layers.len() - 1);
                let next_id = doc.layers[next_idx].id.clone();
                doc.set_single_selected_layer(next_id);
            } else {
                doc.normalize_layer_selection();
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn clear_selected_layers(&mut self) -> Result<(), CommandError> {
        let single_id = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let sel = guard.active_doc().effective_selected_layer_ids();
            if sel.len() <= 1 {
                Some(guard.active_doc().selected_layer_id.clone())
            } else {
                None
            }
        };
        if let Some(id) = single_id {
            return self.clear_layer(id);
        }
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let leaf_ids = doc.expand_selection_to_leaf_layer_ids(&sel_ids);
            let target_indices: Vec<usize> = leaf_ids
                .iter()
                .filter_map(|id| doc.layer_index(id))
                .filter(|&i| {
                    !doc.layers[i].is_group
                        && !doc.is_effective_locked(i)
                        && doc.layers[i].text.is_none()
                })
                .collect();
            if target_indices.is_empty() {
                return Err(CommandError::new(
                    "layer_locked",
                    "所选图层均已锁定或为文本图层",
                ));
            }
            doc.push_undo(limit);
            for idx in target_indices {
                doc.fill_layer_selection(idx, 0);
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn fill_selected_layers(&mut self) -> Result<(), CommandError> {
        let single_id = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let sel = guard.active_doc().effective_selected_layer_ids();
            if sel.len() <= 1 {
                Some(guard.active_doc().selected_layer_id.clone())
            } else {
                None
            }
        };
        if let Some(id) = single_id {
            return self.fill_layer(id);
        }
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            let color = core.prefs.primary_color;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let leaf_ids = doc.expand_selection_to_leaf_layer_ids(&sel_ids);
            let target_indices: Vec<usize> = leaf_ids
                .iter()
                .filter_map(|id| doc.layer_index(id))
                .filter(|&i| {
                    !doc.layers[i].is_group
                        && !doc.is_effective_locked(i)
                        && doc.layers[i].text.is_none()
                })
                .collect();
            if target_indices.is_empty() {
                return Err(CommandError::new(
                    "layer_locked",
                    "所选图层均已锁定或为文本图层",
                ));
            }
            doc.push_undo(limit);
            for idx in target_indices {
                doc.fill_layer_selection(idx, color);
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    fn set_selected_layers_visibility(&mut self, visible: bool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let mut before_items = Vec::new();
            for id in sel_ids {
                if let Some(idx) = doc.layer_index(&id) {
                    if doc.layers[idx].visible != visible {
                        before_items.push(crate::document::LayerMetaItem {
                            layer_id: id,
                            meta: doc.layers[idx].meta_snapshot(),
                        });
                        doc.layers[idx].visible = visible;
                    }
                }
            }
            if !before_items.is_empty() {
                doc.push_layers_meta_undo(before_items, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            Ok(())
        })
    }

    fn set_selected_layers_locked(&mut self, locked: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let mut before_items = Vec::new();
            for id in sel_ids {
                if let Some(idx) = doc.layer_index(&id) {
                    if doc.layers[idx].locked != locked {
                        before_items.push(crate::document::LayerMetaItem {
                            layer_id: id,
                            meta: doc.layers[idx].meta_snapshot(),
                        });
                        doc.layers[idx].locked = locked;
                    }
                }
            }
            if !before_items.is_empty() {
                doc.push_layers_meta_undo(before_items, limit);
                doc.revision = doc.revision.saturating_add(1);
                doc.updated_at_micros = now_micros();
            }
            Ok(())
        })
    }

    fn set_selected_layers_alpha_lock(&mut self, alpha_lock: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let mut before_items = Vec::new();
            for id in sel_ids {
                if let Some(idx) = doc.layer_index(&id) {
                    if doc.layers[idx].alpha_lock != alpha_lock {
                        before_items.push(crate::document::LayerMetaItem {
                            layer_id: id,
                            meta: doc.layers[idx].meta_snapshot(),
                        });
                        doc.layers[idx].alpha_lock = alpha_lock;
                    }
                }
            }
            if !before_items.is_empty() {
                doc.push_layers_meta_undo(before_items, limit);
                doc.revision = doc.revision.saturating_add(1);
                doc.updated_at_micros = now_micros();
            }
            Ok(())
        })
    }

    fn set_selected_layers_clipping_mask(&mut self, clipping: bool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let sel_ids = doc.effective_selected_layer_ids();
            let mut before_items = Vec::new();
            for id in sel_ids {
                if let Some(idx) = doc.layer_index(&id) {
                    if doc.layers[idx].clipping_mask != clipping {
                        before_items.push(crate::document::LayerMetaItem {
                            layer_id: id,
                            meta: doc.layers[idx].meta_snapshot(),
                        });
                        doc.layers[idx].clipping_mask = clipping;
                    }
                }
            }
            if !before_items.is_empty() {
                doc.push_layers_meta_undo(before_items, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            Ok(())
        })
    }

    fn rename_layer(&mut self, layer_id: String, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err(CommandError::new("not_found", "未找到图层"));
            };
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(CommandError::invalid_params("layer name cannot be empty"));
            }
            if doc.layers[idx].name == trimmed {
                return Ok(());
            }
            let before = doc.layers[idx].meta_snapshot();
            doc.layers[idx].name = trimmed.to_string();
            doc.push_layer_meta_undo(&layer_id, before, limit);
            doc.revision = doc.revision.saturating_add(1);
            doc.updated_at_micros = now_micros();
            core.actions.record_command(
                "misarin.rename_layer",
                json!({ "name": trimmed }),
                Some(layer_target),
                "重命名图层",
                format!("重命名为 \"{trimmed}\""),
                vec![format!("新名称: {trimmed}")],
                false,
            );
            Ok(())
        })
    }

    fn reorder_layer(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let visible = doc.visible_panel_indices();
            let vis_len = visible.len();
            if from_index < 0
                || to_index < 0
                || from_index as usize >= vis_len
                || to_index as usize >= vis_len
            {
                return Err(CommandError::invalid_params("layer index out of range"));
            }
            if from_index == to_index {
                return Ok(());
            }
            let doc_from = visible[from_index as usize];
            let doc_to = visible[to_index as usize];
            let dragged_id = doc.layers[doc_from].id.clone();
            let target_id = doc.layers[doc_to].id.clone();

            let sel_ids = doc.effective_selected_layer_ids();
            let move_roots = if sel_ids.len() > 1 && sel_ids.iter().any(|id| id == &dragged_id) {
                doc.top_level_selected_ids(&sel_ids)
            } else {
                vec![dragged_id.clone()]
            };

            // Prevent dropping any moving group onto itself or inside one of its own descendants.
            if move_roots.iter().any(|rid| {
                rid == &target_id || doc.is_descendant_of(doc_to, rid)
            }) {
                return Ok(());
            }

            let moving_indices = doc.expand_selection_to_subtree_indices(&move_roots);
            let moving_set: std::collections::HashSet<usize> =
                moving_indices.iter().copied().collect();
            if moving_set.is_empty() || moving_set.contains(&doc_to) {
                return Ok(());
            }

            let target_is_group = doc.layers[doc_to].is_group;
            let dragged_already_direct_child_of_target = target_is_group
                && move_roots.iter().all(|rid| {
                    doc.layer_index(rid).is_some_and(|i| {
                        doc.layers[i].parent_id.as_deref() == Some(target_id.as_str())
                    })
                });
            let moving_up = doc_to > doc_from;

            // Determine new parent & insertion point in `kept`:
            // - Dropping onto a group header from outside -> move INTO that group (as topmost child) & expand it.
            // - Dragging direct child(ren) UP onto their own parent group header -> pop OUT & ABOVE the parent group.
            // - Dropping onto a non-group row -> adopt that target row's `parent_id`.
            let (new_parent_id, place_above_target) = if target_is_group {
                if dragged_already_direct_child_of_target {
                    (doc.layers[doc_to].parent_id.clone(), true)
                } else {
                    (Some(target_id.clone()), false)
                }
            } else {
                (doc.layers[doc_to].parent_id.clone(), moving_up)
            };

            doc.push_undo(limit);
            let old_layers = std::mem::take(&mut doc.layers);
            let root_id_set: std::collections::HashSet<&str> =
                move_roots.iter().map(String::as_str).collect();
            let mut moving = Vec::with_capacity(moving_indices.len());
            let mut kept = Vec::with_capacity(old_layers.len().saturating_sub(moving_indices.len()));
            let mut target_pos_in_kept: Option<usize> = None;

            for (i, mut layer) in old_layers.into_iter().enumerate() {
                if moving_set.contains(&i) {
                    if root_id_set.contains(layer.id.as_str()) {
                        layer.parent_id = new_parent_id.clone();
                    }
                    moving.push(layer);
                } else {
                    if layer.id == target_id {
                        target_pos_in_kept = Some(kept.len());
                        if target_is_group && !dragged_already_direct_child_of_target {
                            layer.expanded = true;
                        }
                    }
                    kept.push(layer);
                }
            }

            let insert_at = if let Some(pos) = target_pos_in_kept {
                if place_above_target { pos + 1 } else { pos }
            } else {
                kept.len()
            }
            .min(kept.len());

            let mut next = Vec::with_capacity(kept.len() + moving.len());
            next.extend(kept.drain(..insert_at));
            next.extend(moving);
            next.extend(kept);
            doc.layers = next;
            doc.normalize_layer_hierarchy();
            doc.normalize_layer_selection();
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.actions.record_command(
                "misarin.reorder_layer",
                json!({ "from_index": from_index, "to_index": to_index }),
                None,
                "调整图层顺序",
                format!("从 {from_index} 移至 {to_index}"),
                vec![format!("移动: {from_index} → {to_index}")],
                false,
            );
            Ok(())
        })
    }

    fn clear_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let (is_group, locked, is_text) = {
                let doc = core.active_doc();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                (
                    doc.layers[idx].is_group,
                    doc.is_effective_locked(idx),
                    doc.layers[idx].text.is_some(),
                )
            };
            if is_group {
                return Ok(());
            }
            if locked {
                return Err(CommandError::new("layer_locked", "图层已锁定"));
            }
            if is_text {
                core.trigger_text_layer_guard_for_layer(layer_id, None);
                return Ok(());
            }
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err(CommandError::new("not_found", "未找到图层"));
            };
            doc.push_undo(limit);
            doc.fill_layer_selection(idx, 0);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.actions.record_command(
                "misarin.clear_layer",
                json!({}),
                Some(layer_target),
                "清除像素",
                "清除图层或选区内容",
                vec!["操作: 清除像素".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn fill_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let color = core.prefs.primary_color;
            let (is_group, locked, is_text) = {
                let doc = core.active_doc();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                (
                    doc.layers[idx].is_group,
                    doc.is_effective_locked(idx),
                    doc.layers[idx].text.is_some(),
                )
            };
            if is_group {
                return Ok(());
            }
            if locked {
                return Err(CommandError::new("layer_locked", "图层已锁定"));
            }
            if is_text {
                core.trigger_text_layer_guard_for_layer(layer_id, None);
                return Ok(());
            }
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err(CommandError::new("not_found", "未找到图层"));
            };
            doc.push_undo(limit);
            doc.fill_layer_selection(idx, color);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.actions.record_command(
                "misarin.fill_layer",
                json!({ "argb": color as i64 }),
                Some(layer_target),
                "填充图层",
                "使用前景色填充",
                vec![format!("颜色 ARGB: 0x{color:08X}")],
                false,
            );
            Ok(())
        })
    }

    fn set_layer_visibility(
        &mut self,
        layer_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let changed = {
                let doc = core.active_doc_mut();
                let Some(idx) = doc.layer_index(&layer_id) else {
                    return Err(CommandError::new("not_found", "未找到图层"));
                };
                if doc.layers[idx].visible == visible {
                    false
                } else {
                    let before = doc.layers[idx].meta_snapshot();
                    doc.layers[idx].visible = visible;
                    doc.push_layer_meta_undo(&layer_id, before, limit);
                    doc.mark_changed(true);
                    doc.sync_dirty_from_revision();
                    true
                }
            };
            if changed {
                core.schedule_thumbnail_refresh();
                core.actions.record_command(
                    "misarin.set_layer_visibility",
                    json!({ "visible": visible }),
                    Some(layer_target),
                    "设置图层可见性",
                    if visible {
                        "显示图层"
                    } else {
                        "隐藏图层"
                    },
                    vec![format!("可见: {}", if visible { "是" } else { "否" })],
                    false,
                );
            }
            Ok(())
        })
    }

    fn set_layer_opacity(&mut self, layer_id: String, opacity: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let clamped = if opacity.is_finite() {
                opacity.clamp(0.0, 1.0)
            } else {
                1.0
            };
            let changed = {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                let sel_ids = doc.effective_selected_layer_ids();
                let target_ids = if sel_ids.len() > 1 && layer_id == doc.selected_layer_id {
                    sel_ids
                } else {
                    vec![layer_id.clone()]
                };
                let mut before_items = Vec::new();
                for tid in &target_ids {
                    if let Some(idx) = doc.layer_index(tid) {
                        if (doc.layers[idx].opacity - clamped).abs() > 1e-6 {
                            before_items.push(crate::document::LayerMetaItem {
                                layer_id: tid.clone(),
                                meta: doc.layers[idx].meta_snapshot(),
                            });
                            doc.layers[idx].opacity = clamped;
                        }
                    }
                }
                if before_items.is_empty() {
                    false
                } else {
                    let multi = before_items.len() > 1;
                    doc.push_layers_meta_undo(before_items, limit);
                    if multi {
                        doc.mark_changed(true);
                    } else {
                        doc.mark_layer_opacity_changed(&layer_id, true);
                    }
                    doc.sync_dirty_from_revision();
                    true
                }
            };
            if changed {
                core.schedule_thumbnail_refresh();
                let pct = (clamped * 100.0).round() as i64;
                core.actions.record_command(
                    "misarin.set_layer_opacity",
                    json!({ "opacity": clamped }),
                    Some(layer_target),
                    "设置图层不透明度",
                    format!("不透明度: {pct}%"),
                    vec![format!("不透明度: {clamped:.2} ({pct}%)")],
                    false,
                );
            }
            Ok(())
        })
    }

    fn set_layer_opacity_pct(&mut self, layer_id: String, pct: f64) -> Result<(), CommandError> {
        let ratio = if pct.is_finite() {
            (pct.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.set_layer_opacity(layer_id, ratio)
    }

    fn preview_layer_opacity_pct(
        &mut self,
        layer_id: String,
        pct: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_perspective_transaction();
            let _ = core.flush_pending_text_draft_transaction();
            let active_doc_id = core.active_doc().id.clone();
            let same_tx = core
                .pending_opacity_undo
                .as_ref()
                .is_some_and(|tx| tx.doc_id == active_doc_id && tx.layer_id == layer_id);
            if !same_tx {
                let _ = core.flush_pending_opacity_transaction();
            }
            let ratio = if pct.is_finite() {
                (pct.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let initial_items = {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                let sel_ids = doc.effective_selected_layer_ids();
                let target_ids = if sel_ids.len() > 1 && layer_id == doc.selected_layer_id {
                    sel_ids
                } else {
                    vec![layer_id.clone()]
                };
                let initial = if !same_tx {
                    let items: Vec<crate::document::LayerMetaItem> = target_ids
                        .iter()
                        .filter_map(|tid| {
                            doc.layer_index(tid)
                                .map(|idx| crate::document::LayerMetaItem {
                                    layer_id: tid.clone(),
                                    meta: doc.layers[idx].meta_snapshot(),
                                })
                        })
                        .collect();
                    Some(items)
                } else {
                    None
                };
                let mut any_changed = false;
                for tid in &target_ids {
                    if let Some(idx) = doc.layer_index(tid) {
                        if (doc.layers[idx].opacity - ratio).abs() > 1e-6 {
                            doc.layers[idx].opacity = ratio;
                            any_changed = true;
                        }
                    }
                }
                if any_changed {
                    if target_ids.len() > 1 {
                        doc.mark_changed(false);
                    } else {
                        doc.mark_layer_opacity_changed(&layer_id, false);
                    }
                }
                initial
            };
            if let Some(items) = initial_items {
                core.pending_opacity_undo = Some(PendingOpacityTransaction {
                    doc_id: active_doc_id,
                    layer_id,
                    initial_items: items,
                });
            }
            Ok(())
        })
    }

    fn commit_layer_opacity_pct(&mut self, layer_id: String, pct: f64) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_perspective_transaction();
            let _ = core.flush_pending_text_draft_transaction();
            let active_doc_id = core.active_doc().id.clone();
            let same_tx = core
                .pending_opacity_undo
                .as_ref()
                .is_some_and(|tx| tx.doc_id == active_doc_id && tx.layer_id == layer_id);
            let pending = if same_tx {
                core.pending_opacity_undo.take()
            } else {
                let _ = core.flush_pending_opacity_transaction();
                None
            };
            let ratio = if pct.is_finite() {
                (pct.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let limit = core.prefs.history_limit as usize;
            let committed = {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                let initial_items = if let Some(tx) = pending {
                    tx.initial_items
                } else {
                    let sel_ids = doc.effective_selected_layer_ids();
                    let target_ids = if sel_ids.len() > 1 && layer_id == doc.selected_layer_id {
                        sel_ids
                    } else {
                        vec![layer_id.clone()]
                    };
                    target_ids
                        .into_iter()
                        .filter_map(|tid| {
                            doc.layer_index(&tid)
                                .map(|idx| crate::document::LayerMetaItem {
                                    layer_id: tid,
                                    meta: doc.layers[idx].meta_snapshot(),
                                })
                        })
                        .collect()
                };
                let mut changed_items = Vec::new();
                let mut any_live_changed = false;
                for item in initial_items {
                    if let Some(idx) = doc.layer_index(&item.layer_id) {
                        let prev_live = doc.layers[idx].opacity;
                        doc.layers[idx].opacity = ratio;
                        if (prev_live - ratio).abs() > 1e-6 {
                            any_live_changed = true;
                        }
                        if (item.meta.opacity - ratio).abs() > 1e-6 {
                            changed_items.push(item);
                        }
                    }
                }
                if !changed_items.is_empty() {
                    let multi = changed_items.len() > 1;
                    doc.push_layers_meta_undo(changed_items, limit);
                    if multi {
                        doc.mark_changed(true);
                    } else {
                        doc.mark_layer_opacity_changed(&layer_id, true);
                    }
                    doc.sync_dirty_from_revision();
                    true
                } else {
                    if any_live_changed {
                        doc.mark_changed(false);
                    }
                    doc.sync_dirty_from_revision();
                    false
                }
            };
            if committed {
                let layer_target =
                    actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
                core.schedule_thumbnail_refresh();
                let pct_i = (ratio * 100.0).round() as i64;
                core.actions.record_command(
                    "misarin.set_layer_opacity",
                    json!({ "opacity": ratio }),
                    Some(layer_target),
                    "设置图层不透明度",
                    format!("不透明度: {pct_i}%"),
                    vec![format!("不透明度: {ratio:.2} ({pct_i}%)")],
                    false,
                );
            }
            Ok(())
        })
    }

    fn set_layer_blend_mode(
        &mut self,
        layer_id: String,
        mode: BlendMode,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let mode_name = actions::blend_mode_name(&mode);
            let changed = {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                let sel_ids = doc.effective_selected_layer_ids();
                let target_ids = if sel_ids.len() > 1 && layer_id == doc.selected_layer_id {
                    sel_ids
                } else {
                    vec![layer_id.clone()]
                };
                let mut before_items = Vec::new();
                for tid in target_ids {
                    if let Some(idx) = doc.layer_index(&tid) {
                        if doc.layers[idx].blend_mode != mode {
                            before_items.push(crate::document::LayerMetaItem {
                                layer_id: tid,
                                meta: doc.layers[idx].meta_snapshot(),
                            });
                            doc.layers[idx].blend_mode = mode.clone();
                        }
                    }
                }
                if before_items.is_empty() {
                    false
                } else {
                    doc.push_layers_meta_undo(before_items, limit);
                    doc.mark_changed(true);
                    doc.sync_dirty_from_revision();
                    true
                }
            };
            if changed {
                core.schedule_thumbnail_refresh();
                core.actions.record_command(
                    "misarin.set_layer_blend_mode",
                    json!({ "mode": mode_name }),
                    Some(layer_target),
                    "设置混合模式",
                    format!("混合模式: {mode_name}"),
                    vec![format!("混合模式: {mode_name}")],
                    false,
                );
            }
            Ok(())
        })
    }

    fn set_layer_clipping_mask(
        &mut self,
        layer_id: String,
        clipping: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let changed = {
                let doc = core.active_doc_mut();
                if doc.layer_index(&layer_id).is_none() {
                    return Err(CommandError::new("not_found", "未找到图层"));
                }
                let sel_ids = doc.effective_selected_layer_ids();
                let target_ids = if sel_ids.len() > 1 && layer_id == doc.selected_layer_id {
                    sel_ids
                } else {
                    vec![layer_id.clone()]
                };
                let mut before_items = Vec::new();
                for tid in target_ids {
                    if let Some(idx) = doc.layer_index(&tid) {
                        if doc.layers[idx].clipping_mask != clipping {
                            before_items.push(crate::document::LayerMetaItem {
                                layer_id: tid,
                                meta: doc.layers[idx].meta_snapshot(),
                            });
                            doc.layers[idx].clipping_mask = clipping;
                        }
                    }
                }
                if before_items.is_empty() {
                    false
                } else {
                    doc.push_layers_meta_undo(before_items, limit);
                    doc.mark_changed(true);
                    doc.sync_dirty_from_revision();
                    true
                }
            };
            if changed {
                core.schedule_thumbnail_refresh();
                core.actions.record_command(
                    "misarin.set_layer_clipping_mask",
                    json!({ "clipping": clipping }),
                    Some(layer_target),
                    "设置剪贴蒙版",
                    if clipping {
                        "启用剪贴蒙版"
                    } else {
                        "关闭剪贴蒙版"
                    },
                    vec![format!("剪贴蒙版: {}", if clipping { "是" } else { "否" })],
                    false,
                );
            }
            Ok(())
        })
    }

    fn set_layer_locked(&mut self, layer_id: String, locked: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            if doc.layer_index(&layer_id).is_none() {
                return Err(CommandError::new("not_found", "未找到图层"));
            }
            let sel_ids = doc.effective_selected_layer_ids();
            let target_ids = if sel_ids.len() > 1 && layer_id == doc.selected_layer_id {
                sel_ids
            } else {
                vec![layer_id.clone()]
            };
            let mut before_items = Vec::new();
            for tid in target_ids {
                if let Some(idx) = doc.layer_index(&tid) {
                    if doc.layers[idx].locked != locked {
                        before_items.push(crate::document::LayerMetaItem {
                            layer_id: tid,
                            meta: doc.layers[idx].meta_snapshot(),
                        });
                        doc.layers[idx].locked = locked;
                    }
                }
            }
            if before_items.is_empty() {
                return Ok(());
            }
            doc.push_layers_meta_undo(before_items, limit);
            doc.revision = doc.revision.saturating_add(1);
            doc.updated_at_micros = now_micros();
            core.actions.record_command(
                "misarin.set_layer_locked",
                json!({ "locked": locked }),
                Some(layer_target),
                "锁定图层",
                if locked {
                    "锁定图层"
                } else {
                    "解锁图层"
                },
                vec![format!("锁定: {}", if locked { "是" } else { "否" })],
                false,
            );
            Ok(())
        })
    }

    fn set_layer_alpha_lock(
        &mut self,
        layer_id: String,
        alpha_lock: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let layer_target =
                actions::resolve_layer_target_for_recording(core.active_doc(), &layer_id);
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            if doc.layer_index(&layer_id).is_none() {
                return Err(CommandError::new("not_found", "未找到图层"));
            }
            let sel_ids = doc.effective_selected_layer_ids();
            let target_ids = if sel_ids.len() > 1 && layer_id == doc.selected_layer_id {
                sel_ids
            } else {
                vec![layer_id.clone()]
            };
            let mut before_items = Vec::new();
            for tid in target_ids {
                if let Some(idx) = doc.layer_index(&tid) {
                    if doc.layers[idx].alpha_lock != alpha_lock {
                        before_items.push(crate::document::LayerMetaItem {
                            layer_id: tid,
                            meta: doc.layers[idx].meta_snapshot(),
                        });
                        doc.layers[idx].alpha_lock = alpha_lock;
                    }
                }
            }
            if before_items.is_empty() {
                return Ok(());
            }
            doc.push_layers_meta_undo(before_items, limit);
            doc.revision = doc.revision.saturating_add(1);
            doc.updated_at_micros = now_micros();
            core.actions.record_command(
                "misarin.set_layer_alpha_lock",
                json!({ "alpha_lock": alpha_lock }),
                Some(layer_target),
                "锁定透明像素",
                if alpha_lock {
                    "启用锁定透明像素"
                } else {
                    "关闭锁定透明像素"
                },
                vec![format!(
                    "锁定透明像素: {}",
                    if alpha_lock { "是" } else { "否" }
                )],
                false,
            );
            Ok(())
        })
    }

    // =========================================================================
    // Selection & Clipboard
    // =========================================================================

    fn select_all(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            if !core.active_doc_mut().select_all(limit) {
                return Ok(());
            }
            core.actions.record_command(
                "misarin.select_all",
                json!({}),
                None,
                "全选",
                "全选整个画布",
                vec!["选区: 全部".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn deselect(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let had_mask = doc.selection_mask.is_some();
            if had_mask {
                let before = doc.selection_mask.clone();
                doc.push_selection_undo(before, limit);
            }
            doc.set_selection_mask_owned(None);
            doc.selection_preview = None;
            doc.polygon_selection_points.clear();
            doc.polygon_last_tap_ms = None;
            doc.polygon_last_tap_pos = None;
            doc.mark_overlay_changed();
            core.actions.record_command(
                "misarin.deselect",
                json!({}),
                None,
                "取消选择",
                "清除当前选区",
                vec!["选区: 无".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn invert_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            if !core.active_doc_mut().invert_selection(limit) {
                return Ok(());
            }
            core.actions.record_command(
                "misarin.invert_selection",
                json!({}),
                None,
                "反选",
                "反转当前选区",
                vec!["操作: 反选".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn select_similar_color_with_fringe(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            let tol = core.prefs.magic_wand_tolerance;
            if !core
                .active_doc_mut()
                .apply_select_similar_color_with_fringe(tol, limit)
            {
                return Ok(());
            }
            core.status_notice = "已选中画布全部同色区域（含毛边）".to_string();
            core.actions.record_command(
                "misarin.select_similar_color_with_fringe",
                json!({ "tolerance": tol }),
                None,
                "选取同色（含毛边）",
                format!("全画布选取当前选区同色（容差 {tol}，含毛边）"),
                vec![format!("容差: {tol}"), "自动包含毛边".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn begin_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.active_doc().filter_backup.is_some() {
                core.cancel_active_filter();
            }
            if core.active_doc().free_transform.is_some() {
                let _ = core.active_doc_mut().cancel_free_transform();
            }
            core.active_dialog = DialogKind::None;
            let primary = core.prefs.primary_color;
            core.active_doc_mut().begin_color_range_selection(primary);
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn update_color_range_selection(
        &mut self,
        select_mode: ColorRangeSelectMode,
        eyedropper_mode: ColorRangeEyedropperMode,
        fuzziness: i64,
        localized_clusters: bool,
        localized_range: i64,
        range_min: i64,
        range_max: i64,
        invert: bool,
        preview_mode: ColorRangePreviewMode,
        thumb_view: ColorRangeThumbView,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.active_doc_mut().update_color_range_selection(
                select_mode,
                eyedropper_mode,
                fuzziness,
                localized_clusters,
                localized_range,
                range_min,
                range_max,
                invert,
                preview_mode,
                thumb_view,
            );
            Ok(())
        })
    }

    fn reset_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let primary = core.prefs.primary_color;
            core.active_doc_mut().begin_color_range_selection(primary);
            Ok(())
        })
    }

    fn commit_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            if core.active_doc_mut().commit_color_range_selection(limit) {
                core.status_notice = "已应用色彩范围选区".to_string();
            }
            Ok(())
        })
    }

    fn cancel_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.active_doc_mut().cancel_color_range_selection();
            Ok(())
        })
    }

    fn delete_selection_pixels(&mut self) -> Result<(), CommandError> {
        let sel_id = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.active_doc().selected_layer_id.clone()
        };
        self.clear_layer(sel_id)
    }

    fn copy_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.copy_selection_to_clipboard()?;
            core.status_notice = "已复制到剪贴板".to_string();
            core.actions.record_command(
                "misarin.copy_selection",
                json!({}),
                Some(LayerTargetRef::Active),
                "拷贝",
                "拷贝当前选区或图层",
                vec!["操作: 拷贝到剪贴板".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn cut_selection(&mut self) -> Result<(), CommandError> {
        let (has_layer, is_group, locked, is_editable_text) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.require_committed_selection()?;
            let doc = g.active_doc();
            match doc.selected_layer_index() {
                Some(idx) => {
                    let layer = &doc.layers[idx];
                    let eff_locked = doc.is_effective_locked(idx);
                    (
                        true,
                        layer.is_group,
                        eff_locked,
                        !eff_locked && layer.text.is_some(),
                    )
                }
                None => (false, false, false, false),
            }
        };
        if !has_layer {
            return Err(CommandError::new("not_found", "没有选中的图层"));
        }
        if is_editable_text {
            return self.with_core(false, |core| {
                core.trigger_text_layer_guard(None);
                Ok(())
            });
        }
        if locked {
            return Err(CommandError::new("layer_locked", "图层已锁定"));
        }
        self.copy_selection()?;
        if is_group {
            return Ok(());
        }
        self.delete_selection_pixels()
    }

    fn paste_as_new_layer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let from_os = core.paste_clipboard_as_new_layer()?;
            core.status_notice = if from_os {
                "已从系统剪贴板粘贴为新图层".to_string()
            } else {
                "已粘贴为新图层".to_string()
            };
            core.actions.record_command(
                "misarin.paste_as_new_layer",
                json!({}),
                None,
                "粘贴为新图层",
                "粘贴剪贴板图像",
                vec!["操作: 粘贴为新图层".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn new_canvas_from_clipboard(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let (w, h) = core.create_new_canvas_from_clipboard()?;
            core.actions.record_command(
                "misarin.new_canvas_from_clipboard",
                json!({ "width": w, "height": h }),
                None,
                "从剪贴板新建画布",
                format!("{w} × {h} px"),
                vec![format!("尺寸: {w} × {h} px")],
                false,
            );
            Ok(())
        })
    }

    fn refresh_clipboard_state(&mut self) -> Result<(), CommandError> {
        let changed = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.refresh_os_clipboard_image_flag(true)
        };
        if changed {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            self.state = guard.build_protocol_state();
        }
        Ok(())
    }

    fn import_clipboard_image(&mut self, path_or_uri: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let trimmed = path_or_uri.trim();
            let limit = core.prefs.history_limit as usize;
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("clipboard") {
                if let Ok(Some(bytes)) = bern::platform::read_clipboard_image() {
                    if !bytes.is_empty() {
                        let decoded =
                            decode_bitmap_or_svg(&bytes, Some(core.svg_raster_size_px as u32))
                                .map_err(|e| CommandError::new("decode_failed", e.to_string()))?;
                        core.clipboard = Some(ClipboardPixels {
                            width: decoded.width,
                            height: decoded.height,
                            origin_x: 0,
                            origin_y: 0,
                            source_doc_id: None,
                            pixels: rgba_to_argb(&decoded.rgba),
                        });
                        core.has_os_clipboard_image = true;
                        let doc = core.active_doc_mut();
                        doc.push_undo(limit);
                        let layer = make_layer_from_rgba(
                            "剪贴板图像",
                            &decoded.rgba,
                            decoded.width,
                            decoded.height,
                            doc.width,
                            doc.height,
                        );
                        let new_id = layer.id.clone();
                        doc.layers.push(layer);
                        doc.selected_layer_id = new_id;
                        doc.mark_changed(true);
                        core.schedule_thumbnail_refresh();
                        core.status_notice = "已从系统剪贴板导入图像为新图层".to_string();
                        return Ok(());
                    }
                }
                if let Some(clip) = core.clipboard.clone() {
                    let rgba = argb_to_rgba(&clip.pixels);
                    let doc = core.active_doc_mut();
                    doc.push_undo(limit);
                    let layer = make_layer_from_rgba(
                        "剪贴板图像",
                        &rgba,
                        clip.width,
                        clip.height,
                        doc.width,
                        doc.height,
                    );
                    let new_id = layer.id.clone();
                    doc.layers.push(layer);
                    doc.selected_layer_id = new_id;
                    doc.mark_changed(true);
                    core.schedule_thumbnail_refresh();
                    core.status_notice = "已导入剪贴板图像为新图层".to_string();
                    return Ok(());
                }
                return Err(CommandError::new("empty_clipboard", "剪贴板为空"));
            }

            let bytes = file_io::read_bytes(trimmed)?;
            let decoded = decode_bitmap_or_svg(&bytes, Some(core.svg_raster_size_px as u32))
                .map_err(|e| CommandError::new("decode_failed", e.to_string()))?;
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let layer = make_layer_from_rgba(
                "剪贴板图像",
                &decoded.rgba,
                decoded.width,
                decoded.height,
                doc.width,
                doc.height,
            );
            let new_id = layer.id.clone();
            doc.layers.push(layer);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.status_notice = "已导入剪贴板图像为新图层".to_string();
            Ok(())
        })
    }

    fn export_clipboard_image(&mut self, output_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let (w, h, rgba) = {
                let doc = core.active_doc_mut();
                (doc.width, doc.height, doc.ensure_composite_rgba(false))
            };
            let png = encode_png_rgba(&rgba, w, h)
                .map_err(|e| CommandError::new("encode_failed", e.to_string()))?;
            core.clipboard = Some(ClipboardPixels {
                width: w,
                height: h,
                origin_x: 0,
                origin_y: 0,
                source_doc_id: Some(core.active_doc().id.clone()),
                pixels: rgba_to_argb(&rgba),
            });
            let copied_to_host = bern::platform::copy_image(&png).is_ok();
            if copied_to_host {
                core.has_os_clipboard_image = true;
                core.os_clipboard_synced_from_app = true;
            }
            core.clipboard_revision = core.clipboard_revision.saturating_add(1);
            let trimmed = output_path.trim();
            if !trimmed.is_empty() {
                let target = file_io::normalize_download_ext(trimmed, "png");
                let display = file_io::write_bytes(&target, &png)?;
                core.status_notice = format!("已导出剪贴板图像: {display}");
            } else if copied_to_host {
                core.status_notice = "已复制画布图像到系统剪贴板".to_string();
            } else {
                core.status_notice = "已复制画布图像到内部剪贴板".to_string();
            }
            Ok(())
        })
    }

    // =========================================================================
    // Free Transform (10 Handles) & Canvas Geometry
    // =========================================================================

    fn begin_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core
                .active_doc()
                .selected_layer()
                .is_some_and(|l| !l.locked && l.text.is_some())
            {
                core.trigger_text_layer_guard(None);
                return Ok(());
            }
            let _ = core.active_doc_mut().cancel_color_range_selection();
            core.active_doc_mut()
                .begin_free_transform()
                .map_err(|e| CommandError::new("transform_failed", e))?;
            core.clear_touch_modifiers();
            Ok(())
        })
    }

    fn update_free_transform(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.active_doc_mut()
                .update_free_transform(translate_x, translate_y, scale_x, scale_y, rotation_deg)
                .map_err(|e| CommandError::new("transform_failed", e))?;
            Ok(())
        })
    }

    fn reset_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.active_doc_mut()
                .reset_free_transform()
                .map_err(|e| CommandError::new("transform_failed", e))?;
            Ok(())
        })
    }

    fn apply_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let ft_view = core.active_doc().free_transform_view();
            let limit = core.prefs.history_limit as usize;
            if core.active_doc_mut().apply_free_transform(limit) {
                core.schedule_thumbnail_refresh();
                if ft_view.active {
                    core.actions.record_command(
                        "misarin.apply_free_transform_direct",
                        json!({
                            "translate_x": ft_view.translate_x,
                            "translate_y": ft_view.translate_y,
                            "scale_x": ft_view.scale_x,
                            "scale_y": ft_view.scale_y,
                            "rotation_deg": ft_view.rotation_deg,
                        }),
                        Some(LayerTargetRef::Active),
                        "自由变换",
                        format!(
                            "缩放 {:.0}%×{:.0}%, 旋转 {:.1}°",
                            ft_view.scale_x * 100.0,
                            ft_view.scale_y * 100.0,
                            ft_view.rotation_deg
                        ),
                        vec![
                            format!(
                                "平移: ({:.1}, {:.1})",
                                ft_view.translate_x, ft_view.translate_y
                            ),
                            format!("缩放: ({:.2}, {:.2})", ft_view.scale_x, ft_view.scale_y),
                            format!("旋转: {:.1}°", ft_view.rotation_deg),
                        ],
                        true,
                    );
                }
            }
            core.clear_touch_modifiers();
            core.status_notice = "已应用自由变换".to_string();
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::FreeTransform)
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    fn commit_free_transform(&mut self) -> Result<(), CommandError> {
        self.apply_free_transform()
    }

    fn cancel_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc_mut().cancel_free_transform() {
                core.schedule_thumbnail_refresh();
            }
            core.clear_touch_modifiers();
            core.actions
                .on_dialog_cancelled(Some(WaitingDialogTarget::FreeTransform));
            Ok(())
        })
    }

    fn rotate_canvas_90_cw(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().rotate_90(true, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.actions.record_command(
                "misarin.rotate_canvas_90_cw",
                json!({}),
                None,
                "顺时针旋转画布 90°",
                "顺时针 90°",
                vec!["角度: +90°".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn rotate_canvas_90_ccw(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().rotate_90(false, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.actions.record_command(
                "misarin.rotate_canvas_90_ccw",
                json!({}),
                None,
                "逆时针旋转画布 90°",
                "逆时针 90°",
                vec!["角度: -90°".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn rotate_canvas_180(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().rotate_180(limit);
            core.actions.record_command(
                "misarin.rotate_canvas_180",
                json!({}),
                None,
                "旋转画布 180°",
                "旋转 180°",
                vec!["角度: 180°".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn flip_canvas_horizontal(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().flip_horizontal(limit);
            core.actions.record_command(
                "misarin.flip_canvas_horizontal",
                json!({}),
                None,
                "水平翻转画布",
                "水平翻转",
                vec!["方向: 水平".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn flip_canvas_vertical(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().flip_vertical(limit);
            core.actions.record_command(
                "misarin.flip_canvas_vertical",
                json!({}),
                None,
                "垂直翻转画布",
                "垂直翻转",
                vec!["方向: 垂直".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn resize_image(
        &mut self,
        width: i64,
        height: i64,
        resample: ResampleMode,
    ) -> Result<(), CommandError> {
        if width <= 0 || height <= 0 || width > 16000 || height > 16000 {
            return Err(CommandError::invalid_params(
                "dimensions must be in 1..=16000",
            ));
        }
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            let resample_name = actions::resample_mode_name(&resample);
            core.active_doc_mut()
                .resize_image(width as u32, height as u32, resample, limit)
                .map_err(|e| CommandError::new("resize_failed", e))?;
            core.export_options.width = width;
            core.export_options.height = height;
            core.active_dialog = DialogKind::None;
            core.actions.record_command(
                "misarin.resize_image",
                json!({
                    "width": width,
                    "height": height,
                    "resample": resample_name,
                }),
                None,
                "图像大小",
                format!("{width} × {height} px · {resample_name}"),
                vec![
                    format!("宽度: {width} px"),
                    format!("高度: {height} px"),
                    format!("重采样: {resample_name}"),
                ],
                true,
            );
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::Dialog(DialogKind::ImageSize))
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    fn resize_canvas(
        &mut self,
        width: i64,
        height: i64,
        anchor: CanvasAnchor,
    ) -> Result<(), CommandError> {
        if width <= 0 || height <= 0 || width > 16000 || height > 16000 {
            return Err(CommandError::invalid_params(
                "dimensions must be in 1..=16000",
            ));
        }
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            let anchor_name = actions::canvas_anchor_name(&anchor);
            core.active_doc_mut()
                .resize_canvas(width as u32, height as u32, anchor, limit);
            core.export_options.width = width;
            core.export_options.height = height;
            core.active_dialog = DialogKind::None;
            core.actions.record_command(
                "misarin.resize_canvas",
                json!({
                    "width": width,
                    "height": height,
                    "anchor": anchor_name,
                    "relative": false,
                }),
                None,
                "画布大小",
                format!("{width} × {height} px ({anchor_name})"),
                vec![
                    format!("宽度: {width} px"),
                    format!("高度: {height} px"),
                    format!("锚点: {anchor_name}"),
                ],
                true,
            );
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::Dialog(DialogKind::CanvasSize))
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    // =========================================================================
    // 14 Filters & Cel Algorithms
    // =========================================================================

    fn begin_filter(&mut self, kind: FilterKind) -> Result<(), CommandError> {
        if kind == FilterKind::Invert {
            return self.apply_invert_immediately();
        }
        self.with_core(false, |core| {
            if core
                .active_doc()
                .selected_layer()
                .is_some_and(|l| !l.locked && l.text.is_some())
            {
                core.trigger_text_layer_guard(None);
                return Ok(());
            }
            core.begin_filter_async(kind)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            // Live filter uses a non-modal floating canvas overlay instead of a blocking dialog.
            core.active_dialog = DialogKind::None;
            Ok(())
        })
    }

    fn update_filter_params(&mut self, session: FilterSessionState) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_filter_preview(session)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            Ok(())
        })
    }

    fn set_filter_params(
        &mut self,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let mut session = core
                .active_doc()
                .filter_backup
                .as_ref()
                .map(|b| b.session.clone())
                .ok_or_else(|| CommandError::new("filter_failed", "未处于滤镜预览状态"))?;
            match session.kind {
                FilterKind::BlackWhite | FilterKind::ScanPaperDrawing => {
                    let prev_black = session.bw_black;
                    let prev_white = session.bw_white;
                    let mut black = p1.clamp(0.0, 100.0);
                    let mut white = p2.clamp(0.0, 100.0);
                    if white < black + 1.0 {
                        if (black - prev_black).abs() >= (white - prev_white).abs() {
                            black = black.min(99.0);
                            white = (black + 1.0).min(100.0);
                        } else {
                            white = white.max(1.0);
                            black = (white - 1.0).max(0.0);
                        }
                    }
                    session.bw_black = black;
                    session.bw_white = white;
                    session.bw_midtone = p3.clamp(-100.0, 100.0);
                }
                _ => actions::apply_scalar_filter_params(&mut session, p1, p2, p3, int_param),
            }
            core.schedule_filter_preview(session)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            Ok(())
        })
    }

    fn commit_filter(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let committed_session = core
                .active_doc()
                .filter_backup
                .as_ref()
                .map(|b| b.session.clone());
            core.commit_active_filter();
            if core.active_dialog == DialogKind::Filter {
                core.active_dialog = DialogKind::None;
            }
            core.status_notice = "已应用滤镜".to_string();
            if let Some(session) = committed_session {
                let (p1, p2, p3, int_param) = actions::extract_scalar_filter_params(&session);
                let (title, summary, details) =
                    actions::describe_filter_step(&session.kind, p1, p2, p3, int_param);
                core.actions.record_command(
                    "misarin.apply_filter_direct",
                    json!({
                        "kind": actions::filter_kind_name(&session.kind),
                        "p1": p1,
                        "p2": p2,
                        "p3": p3,
                        "int_param": int_param,
                    }),
                    Some(LayerTargetRef::Active),
                    title,
                    summary,
                    details,
                    session.kind != FilterKind::Invert,
                );
                if core
                    .actions
                    .on_dialog_confirmed(WaitingDialogTarget::Filter(session.kind))
                {
                    actions::advance_actions(core);
                }
            }
            Ok(())
        })
    }

    fn cancel_filter(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let cancelled_kind = core
                .active_doc()
                .filter_backup
                .as_ref()
                .map(|b| b.session.kind.clone());
            core.cancel_active_filter();
            if core.active_dialog == DialogKind::Filter {
                core.active_dialog = DialogKind::None;
            }
            if let Some(kind) = cancelled_kind {
                core.actions
                    .on_dialog_cancelled(Some(WaitingDialogTarget::Filter(kind)));
            }
            Ok(())
        })
    }

    fn apply_invert_immediately(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core
                .active_doc()
                .selected_layer()
                .is_some_and(|l| !l.locked && l.text.is_some())
            {
                core.trigger_text_layer_guard(None);
                return Ok(());
            }
            core.invalidate_filter_jobs();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut()
                .begin_filter(FilterKind::Invert)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            if core.active_doc_mut().commit_filter(limit) {
                core.schedule_thumbnail_refresh();
            }
            core.status_notice = "已反相当前图层颜色".to_string();
            core.actions.record_command(
                "misarin.apply_filter_direct",
                json!({ "kind": "Invert", "p1": 0.0, "p2": 0.0, "p3": 0.0, "int_param": 0 }),
                Some(LayerTargetRef::Active),
                "颜色反相",
                "反转当前图层 RGB 通道",
                vec!["滤镜: Invert".to_string()],
                false,
            );
            Ok(())
        })
    }

    // =========================================================================
    // View & Perspective Ruler
    // =========================================================================

    fn set_view_zoom(&mut self, zoom: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            let old_zoom = doc.view_zoom.max(0.05);
            let new_zoom = if zoom.is_finite() {
                zoom.clamp(0.05, 64.0)
            } else {
                old_zoom
            };
            let ratio = new_zoom / old_zoom;
            doc.view_zoom = new_zoom;
            doc.view_pan_x = (doc.view_pan_x * ratio).clamp(-1e6, 1e6);
            doc.view_pan_y = (doc.view_pan_y * ratio).clamp(-1e6, 1e6);
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    fn set_view_zoom_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            let old_zoom = doc.view_zoom.max(0.05);
            let new_zoom = if pos.is_finite() {
                log_pos_to_zoom(pos)
            } else {
                old_zoom
            };
            let ratio = new_zoom / old_zoom;
            doc.view_zoom = new_zoom;
            doc.view_pan_x = (doc.view_pan_x * ratio).clamp(-1e6, 1e6);
            doc.view_pan_y = (doc.view_pan_y * ratio).clamp(-1e6, 1e6);
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    fn set_view_pan(&mut self, pan_x: f64, pan_y: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            if pan_x.is_finite() {
                doc.view_pan_x = pan_x.clamp(-1e6, 1e6);
            }
            if pan_y.is_finite() {
                doc.view_pan_y = pan_y.clamp(-1e6, 1e6);
            }
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    fn set_view_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            if rotation_deg.is_finite() {
                doc.view_rotation_deg = rotation_deg.clamp(-180.0, 180.0);
            }
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    fn reset_view(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            doc.view_zoom = 1.0;
            doc.view_pan_x = 0.0;
            doc.view_pan_y = 0.0;
            doc.view_rotation_deg = 0.0;
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    fn toggle_pixel_grid(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next = !core.active_doc().pixel_grid_visible;
            core.active_doc_mut().pixel_grid_visible = next;
            core.prefs.pixel_grid_visible = next;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn toggle_black_white_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.black_white_preview = !doc.black_white_preview;
            doc.mark_present_full_dirty();
            Ok(())
        })
    }

    fn toggle_mirror_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.mirror_preview = !doc.mirror_preview;
            doc.mark_present_full_dirty();
            Ok(())
        })
    }

    fn toggle_tile_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.tile_preview = !doc.tile_preview;
            Ok(())
        })
    }

    fn set_perspective_mode(&mut self, mode: PerspectiveMode) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let cm = match mode {
                PerspectiveMode::Off => CreativePerspectiveMode::Off,
                PerspectiveMode::OnePoint => CreativePerspectiveMode::OnePoint,
                PerspectiveMode::TwoPoint => CreativePerspectiveMode::TwoPoint,
                PerspectiveMode::ThreePoint => CreativePerspectiveMode::ThreePoint,
            };
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective.set_mode(cm);
            if cm == CreativePerspectiveMode::Off {
                doc.perspective_pen_preview = None;
                doc.perspective.reset_lock();
            }
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
            }
            doc.mark_overlay_changed();
            Ok(())
        })
    }

    fn toggle_perspective_visible(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective.toggle();
            if !doc.perspective.visible || doc.perspective.mode == CreativePerspectiveMode::Off {
                doc.perspective_pen_preview = None;
                doc.perspective.reset_lock();
            }
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
            }
            doc.mark_overlay_changed();
            Ok(())
        })
    }

    fn set_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let canvas_h = (doc.height.max(1)) as f64;
            let px_y = if horizon_y.is_finite() {
                horizon_y.clamp(0.0, 1.0) * canvas_h
            } else {
                doc.perspective.horizon_y
            };
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective.set_horizon_y(px_y, true);
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
                doc.overlay_revision = doc.overlay_revision.saturating_add(1);
            }
            Ok(())
        })
    }

    fn preview_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError> {
        self.with_core_raw(false, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_text_draft_transaction();
            let active_doc_id = core.active_doc().id.clone();
            let same_tx = core
                .pending_perspective_undo
                .as_ref()
                .is_some_and(|tx| tx.doc_id == active_doc_id);
            if !same_tx {
                let _ = core.flush_pending_perspective_transaction();
            }
            let initial_guide = {
                let doc = core.active_doc_mut();
                let init = if !same_tx {
                    Some(sanitize_perspective_guide(&doc.perspective))
                } else {
                    None
                };
                let canvas_h = (doc.height.max(1)) as f64;
                let px_y = if horizon_y.is_finite() {
                    horizon_y.clamp(0.0, 1.0) * canvas_h
                } else {
                    doc.perspective.horizon_y
                };
                if (doc.perspective.horizon_y - px_y).abs() > 1e-6 {
                    doc.perspective.set_horizon_y(px_y, true);
                    doc.overlay_revision = doc.overlay_revision.saturating_add(1);
                }
                init
            };
            if let Some(guide) = initial_guide {
                core.pending_perspective_undo = Some(PendingPerspectiveTransaction {
                    doc_id: active_doc_id,
                    initial_guide: guide,
                });
            }
            Ok(())
        })
    }

    fn commit_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError> {
        self.with_core_raw(false, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_text_draft_transaction();
            let active_doc_id = core.active_doc().id.clone();
            let same_tx = core
                .pending_perspective_undo
                .as_ref()
                .is_some_and(|tx| tx.doc_id == active_doc_id);
            let pending = if same_tx {
                core.pending_perspective_undo.take()
            } else {
                let _ = core.flush_pending_perspective_transaction();
                None
            };
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = pending
                .map(|tx| tx.initial_guide)
                .unwrap_or_else(|| sanitize_perspective_guide(&doc.perspective));
            let canvas_h = (doc.height.max(1)) as f64;
            let px_y = if horizon_y.is_finite() {
                horizon_y.clamp(0.0, 1.0) * canvas_h
            } else {
                doc.perspective.horizon_y
            };
            doc.perspective.set_horizon_y(px_y, true);
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
            } else {
                doc.sync_dirty_from_revision();
            }
            doc.overlay_revision = doc.overlay_revision.saturating_add(1);
            Ok(())
        })
    }

    fn set_perspective_vp(&mut self, index: i64, x: f64, y: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let pt = Point2::new(x, y);
            let doc = core.active_doc_mut();
            let before = sanitize_perspective_guide(&doc.perspective);
            match index {
                1 => doc.perspective.vp1 = pt,
                2 => doc.perspective.vp2 = Some(pt),
                3 => doc.perspective.vp3 = Some(pt),
                _ => return Err(CommandError::invalid_params("vp index must be 1, 2, or 3")),
            }
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    fn reset_perspective(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let (w, h) = (doc.width as f64, doc.height as f64);
            let mode = doc.perspective.mode;
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective = misa_rin_creative::PerspectiveGuide::defaults(w, h);
            doc.perspective.set_mode(mode);
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    fn set_symmetry_mode(&mut self, mode: SymmetryMode) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.mode = mode.clone();
            core.symmetry.enabled = mode != SymmetryMode::Off;
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    fn toggle_symmetry_visible(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.visible = !core.symmetry.visible;
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    fn set_symmetry_axis(&mut self, x: f64, y: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let (w, h) = {
                let doc = core.active_doc();
                (doc.width.max(1) as f64, doc.height.max(1) as f64)
            };
            if x.is_finite() {
                core.symmetry.axis_x = x.clamp(0.0, w);
            }
            if y.is_finite() {
                core.symmetry.axis_y = y.clamp(0.0, h);
            }
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    fn set_symmetry_radial_count(&mut self, count: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.radial_count = count.clamp(2, 16);
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    fn reset_symmetry(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.mode = SymmetryMode::Off;
            core.symmetry.enabled = false;
            core.symmetry.visible = true;
            core.symmetry.radial_count = 6;
            core.reset_symmetry_axis_to_active_doc();
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    // =========================================================================
    // Color, Picker & Floating Palettes
    // =========================================================================

    fn set_primary_color_argb(&mut self, argb: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let norm = normalize_opaque_color_argb(argb);
            core.set_primary_color(norm);
            let hex = crate::core_state::argb_to_hex(norm);
            core.actions.record_command(
                "misarin.set_primary_color_argb",
                json!({ "argb": norm as i64, "hex": hex }),
                None,
                "设置前景色",
                format!("前景色 {hex}"),
                vec![format!("颜色: {hex}")],
                false,
            );
            Ok(())
        })
    }

    fn set_primary_color_hsv(
        &mut self,
        h: f64,
        s: f64,
        v: f64,
        alpha: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_primary_color_hsv_live(h, s, v, alpha);
            let hex = crate::core_state::argb_to_hex(core.prefs.primary_color);
            core.actions.record_command(
                "misarin.set_primary_color_hsv",
                json!({ "h": h, "s": s, "v": v, "alpha": alpha }),
                None,
                "设置前景色 (HSV)",
                format!("前景色 {hex}"),
                vec![format!(
                    "HSV: ({h:.0}°, {:.0}%, {:.0}%)",
                    s * 100.0,
                    v * 100.0
                )],
                false,
            );
            Ok(())
        })
    }

    fn set_primary_color_hex(&mut self, hex: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let argb = parse_hex_argb(&hex)
                .ok_or_else(|| CommandError::invalid_params("无效 HEX 颜色值"))?;
            core.set_primary_color(argb);
            core.actions.record_command(
                "misarin.set_primary_color_argb",
                json!({ "argb": argb as i64, "hex": hex }),
                None,
                "设置前景色",
                format!("前景色 {hex}"),
                vec![format!("颜色: {hex}")],
                false,
            );
            Ok(())
        })
    }

    fn set_secondary_color_argb(&mut self, argb: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let norm = normalize_opaque_color_argb(argb);
            core.secondary_color_argb = norm;
            let hex = crate::core_state::argb_to_hex(norm);
            core.actions.record_command(
                "misarin.set_secondary_color_argb",
                json!({ "argb": norm as i64, "hex": hex }),
                None,
                "设置背景色",
                format!("背景色 {hex}"),
                vec![format!("颜色: {hex}")],
                false,
            );
            Ok(())
        })
    }

    fn swap_primary_secondary_colors(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let prev_primary = core.prefs.primary_color;
            let prev_secondary = core.secondary_color_argb;
            core.secondary_color_argb = prev_primary;
            core.set_primary_color(prev_secondary);
            core.actions.record_command(
                "misarin.swap_primary_secondary_colors",
                json!({}),
                None,
                "交换前背景色",
                "交换前景色与背景色",
                vec!["操作: 交换前背景色".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn reset_default_colors(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.secondary_color_argb = 0xFFFF_FFFF;
            core.prefs.brush_tools_eraser_mode = false;
            core.set_primary_color(0xFF14_1416);
            core.actions.record_command(
                "misarin.reset_default_colors",
                json!({}),
                None,
                "重置默认颜色",
                "默认黑白前背景色",
                vec!["前景色 #141416 / 背景色 #FFFFFF".to_string()],
                false,
            );
            Ok(())
        })
    }

    fn set_color_picker_mode(&mut self, mode: ColorPickerMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.color_picker_mode = mode;
            Ok(())
        })
    }

    fn select_cel_color_line(&mut self, preset_index: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let color = match preset_index {
                0 => 0xFFFF_0000u32,
                1 => 0xFF00_00FFu32,
                2 => 0xFF00_FF00u32,
                _ => {
                    return Err(CommandError::invalid_params(
                        "preset_index must be 0, 1, or 2",
                    ));
                }
            };
            core.prefs.color_line_color = color;
            core.set_primary_color(color);
            Ok(())
        })
    }

    fn create_palette_card(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let trimmed = name.trim();
            let final_name = if trimmed.is_empty() {
                format!("自定义色板 {}", core.palette_cards.len() + 1)
            } else {
                trimmed.to_string()
            };
            let card = create_palette_card(final_name.clone(), &[], core.palette_cards.len());
            core.add_palette_card_and_activate(card, true);
            core.status_notice = format!("已新建调色盘: {final_name}");
            Ok(())
        })
    }

    fn rename_palette_card(&mut self, card_id: String, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(CommandError::invalid_params("调色盘名称不能为空"));
            }
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            core.palette_cards[idx].name = trimmed.to_string();
            core.save_palette_library();
            core.status_notice = format!("已重命名调色盘: {trimmed}");
            Ok(())
        })
    }

    fn select_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .palette_cards
                .iter()
                .position(|c| c.id == card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            core.active_palette_id = core.palette_cards[idx].id.clone();
            core.save_palette_library();
            Ok(())
        })
    }

    fn select_palette_category(
        &mut self,
        card_id: String,
        category_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &mut core.palette_cards[idx];
            if !card
                .swatches
                .iter()
                .any(|s| category_id.strip_prefix("category:") == Some(s.category.as_str()))
            {
                return Err(CommandError::invalid_params("未找到色板分类"));
            }
            card.selected_category = category_id;
            core.palette_revision += 1;
            Ok(())
        })
    }

    fn edit_palette_swatch(
        &mut self,
        card_id: String,
        swatch_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let edit = if swatch_id.is_empty() {
                None
            } else {
                Some(
                    core.palette_cards[idx]
                        .swatches
                        .iter()
                        .find(|s| s.id == swatch_id)
                        .ok_or_else(|| CommandError::new("not_found", "未找到色块"))?
                        .clone(),
                )
            };
            for card in &mut core.palette_cards {
                card.editing_swatch = None;
            }
            core.palette_cards[idx].editing_swatch = edit;
            core.palette_revision += 1;
            Ok(())
        })
    }

    fn set_palette_swatch_group(
        &mut self,
        card_id: String,
        swatch_id: String,
        category: String,
        group: String,
        tone: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &core.palette_cards[idx];
            let index = card
                .swatches
                .iter()
                .position(|s| s.id == swatch_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到色块"))?;
            let mut category = category.trim().to_string();
            let mut group = group.trim().to_string();
            if !card.pack_id.is_empty() {
                // Editing localized labels must not fork an existing set after a locale switch.
                let display = core.localized_palette_card(card);
                let indices = std::iter::once(index).chain(0..card.swatches.len());
                if let Some(i) = indices
                    .clone()
                    .find(|&i| display.swatches[i].category == category)
                {
                    category.clone_from(&card.swatches[i].category);
                }
                if let Some(i) = indices.into_iter().find(|&i| {
                    display.swatches[i].group == group && card.swatches[i].category == category
                }) {
                    group.clone_from(&card.swatches[i].group);
                }
            }
            let card = &mut core.palette_cards[idx];
            card.selected_category = crate::palette_groups::category_id(&category);
            let swatch = &mut card.swatches[index];
            swatch.category = category;
            swatch.group = group;
            swatch.tone = tone.trim().to_string();
            card.editing_swatch = None;
            core.save_palette_library();
            Ok(())
        })
    }

    fn open_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .palette_cards
                .iter()
                .position(|c| c.id == card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            core.active_palette_id = core.palette_cards[idx].id.clone();
            core.save_palette_library();
            core.bump_palette_open_revision();
            Ok(())
        })
    }

    fn add_primary_color_to_palette(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let primary = core.prefs.primary_color;
            let idx = match core.resolve_palette_card_index(&card_id) {
                Some(idx) => idx,
                None if card_id.trim().is_empty() => {
                    let card = create_palette_card(
                        format!("自定义色板 {}", core.palette_cards.len() + 1),
                        &[],
                        core.palette_cards.len(),
                    );
                    core.add_palette_card_and_activate(card, false);
                    core.palette_cards.len() - 1
                }
                None => return Err(CommandError::new("not_found", "未找到调色盘卡片")),
            };
            let card = &mut core.palette_cards[idx];
            card.selected_category = crate::palette_groups::category_id("");
            let next_index = card.swatches.len();
            let card_id_owned = card.id.clone();
            card.swatches.push(build_palette_swatch(
                &card_id_owned,
                next_index,
                primary,
                String::new(),
            ));
            rebuild_palette_card_swatches(card);
            let card_name = card.name.clone();
            let hex = argb_to_hex(primary);
            core.save_palette_library();
            core.status_notice = format!("已将 {hex} 加入「{card_name}」");
            Ok(())
        })
    }

    fn add_color_to_palette(&mut self, card_id: String, argb: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let norm = normalize_opaque_color_argb(argb);
            let idx = match core.resolve_palette_card_index(&card_id) {
                Some(idx) => idx,
                None if card_id.trim().is_empty() => {
                    let card = create_palette_card(
                        format!("自定义色板 {}", core.palette_cards.len() + 1),
                        &[],
                        core.palette_cards.len(),
                    );
                    core.add_palette_card_and_activate(card, false);
                    core.palette_cards.len() - 1
                }
                None => return Err(CommandError::new("not_found", "未找到调色盘卡片")),
            };
            let card = &mut core.palette_cards[idx];
            card.selected_category = crate::palette_groups::category_id("");
            let next_index = card.swatches.len();
            let card_id_owned = card.id.clone();
            card.swatches.push(build_palette_swatch(
                &card_id_owned,
                next_index,
                norm,
                String::new(),
            ));
            rebuild_palette_card_swatches(card);
            let card_name = card.name.clone();
            let hex = argb_to_hex(norm);
            core.save_palette_library();
            core.status_notice = format!("已将 {hex} 加入「{card_name}」");
            Ok(())
        })
    }

    fn remove_color_from_palette(
        &mut self,
        card_id: String,
        index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &mut core.palette_cards[idx];
            if index < 0 || (index as usize) >= card.swatches.len() {
                return Err(CommandError::invalid_params("色块索引越界"));
            }
            card.swatches.remove(index as usize);
            rebuild_palette_card_swatches(card);
            let card_name = card.name.clone();
            core.save_palette_library();
            core.status_notice = format!("已从「{card_name}」移除色块");
            Ok(())
        })
    }

    fn set_palette_extract_count(&mut self, color_count: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.palette_extract_count = color_count.clamp(2, 32);
            Ok(())
        })
    }

    fn extract_palette_from_canvas(&mut self, color_count: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let count = color_count.clamp(2, 32) as usize;
            let (w, h, rgba) = {
                let doc = core.active_doc_mut();
                (doc.width, doc.height, doc.ensure_composite_rgba(false))
            };
            let colors = extract_palette_from_rgba(&rgba, w, h, count);
            if colors.len() < 2 {
                core.status_notice =
                    "画布有效颜色不足（至少需要 2 种不透明颜色），未创建调色盘".to_string();
                return Ok(());
            }
            let card =
                create_palette_card("画布提色".to_string(), &colors, core.palette_cards.len());
            let extracted_len = colors.len();
            core.add_palette_card_and_activate(card, true);
            core.status_notice = format!("已提取 {extracted_len} 色调色盘");
            Ok(())
        })
    }

    fn generate_gradient_palette(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let primary = PaletteColor::from_argb32(core.prefs.primary_color);
            let colors = build_gradient_palette_from_primary(primary);
            let name = format!("主色渐变 {}", primary.with_alpha(0xFF).to_hex());
            let card = create_palette_card(name, &colors, core.palette_cards.len());
            let count = card.color_count;
            core.add_palette_card_and_activate(card, true);
            core.status_notice = format!("已生成 {count} 色主色渐变调色盘");
            Ok(())
        })
    }

    fn import_palette_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| Self::import_palette_into_core(core, &path))
    }

    fn export_palette_file(
        &mut self,
        card_id: String,
        format: PaletteExportFormat,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &core.palette_cards[idx];
            let colors: Vec<PaletteColor> = card
                .colors_argb
                .iter()
                .map(|&c| PaletteColor::from_argb32(c as u32))
                .collect();
            let (fmt, ext) = match format {
                PaletteExportFormat::Gpl => (PaletteFormat::Gimp, "gpl"),
                PaletteExportFormat::Ase => (PaletteFormat::Aseprite, "ase"),
                PaletteExportFormat::Aseprite => (PaletteFormat::Aseprite, "aseprite"),
                PaletteExportFormat::Json => (PaletteFormat::Json, "json"),
            };
            let bytes = if fmt == PaletteFormat::Json {
                crate::palette_groups::encode_json(card, &card.name)
            } else {
                export_palette(fmt, &card.name, &colors)
            }
            .map_err(|e| CommandError::new("palette_export_failed", e.to_string()))?;
            let target = file_io::normalize_export_path_ext(&path, ext);
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出调色盘: {display}");
            Ok(())
        })
    }

    fn remove_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(card) = core.palette_cards.iter().find(|c| c.id == card_id) {
                if card.is_builtin || is_builtin_palette_id(&card.id) {
                    return Err(CommandError::new(
                        "cannot_delete_builtin_palette",
                        "无法删除内置调色盘",
                    ));
                }
            }
            let prev_len = core.palette_cards.len();
            core.palette_cards.retain(|c| c.id != card_id);
            if core.palette_cards.len() != prev_len {
                core.ensure_valid_active_palette();
                core.save_palette_library();
                core.status_notice = "已删除调色盘".to_string();
            }
            Ok(())
        })
    }

    fn move_palette_card(&mut self, card_id: String, x: f64, y: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(card) = core.palette_cards.iter_mut().find(|c| c.id == card_id) {
                card.pos_x = x;
                card.pos_y = y;
                core.save_palette_library();
            }
            Ok(())
        })
    }

    // =========================================================================
    // Manga Horizontal / Vertical Text Tool
    // =========================================================================

    fn update_text_tool(&mut self, draft: TextToolState) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let before = core
                .text_tool
                .session_active
                .then(|| core.capture_text_draft_snapshot());
            let fonts = std::mem::take(&mut core.text_tool.available_fonts);
            let session_active = core.text_tool.session_active;
            let session_seq = core.text_tool.session_seq;
            core.text_tool = draft;
            core.text_tool.available_fonts = fonts;
            core.text_tool.font_items.clear();
            core.text_tool.session_active = session_active;
            core.text_tool.session_seq = session_seq;
            if core.text_tool.session_active {
                core.text_editor.sync_bounds(&core.text_tool.text);
                if let Some(prev) = before {
                    let after = core.capture_text_draft_snapshot();
                    if prev != after {
                        core.text_editor.push_undo_snapshot(prev);
                        core.rebuild_active_text_preview();
                    }
                }
            }
            Ok(())
        })
    }

    fn set_text_tool_content(
        &mut self,
        text: String,
        font_family: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next_font = if !font_family.trim().is_empty() {
                Some(font_family)
            } else {
                None
            };
            let text_changed = core.text_tool.text != text;
            let font_changed = next_font
                .as_deref()
                .is_some_and(|f| core.text_tool.font_family != f);
            if !text_changed && !font_changed {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            let old_len = core.text_tool.text.len();
            let caret_was_at_end =
                core.text_editor.cursor_byte == old_len && core.text_editor.anchor_byte == old_len;
            core.text_tool.text = text;
            if let Some(f) = next_font {
                core.text_tool.font_family = f;
            }
            if core.text_tool.session_active {
                core.text_editor.clear_preedit();
                if caret_was_at_end {
                    let new_len = core.text_tool.text.len();
                    core.text_editor.cursor_byte = new_len;
                    core.text_editor.anchor_byte = new_len;
                } else {
                    core.text_editor.sync_bounds(&core.text_tool.text);
                }
                core.text_editor.bump_caret_rev();
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn set_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next_font_size = font_size.clamp(6.0, 1000.0);
            let next_line_height = line_height.clamp(0.5, 3.0);
            let next_letter_spacing = letter_spacing.clamp(-100.0, 200.0);
            let next_stroke_color = normalize_opaque_color_argb(stroke_color_argb) as i64;
            let next_stroke_width = stroke_width.clamp(0.5, 20.0);
            let changed = (core.text_tool.font_size - next_font_size).abs() > 1e-6
                || (core.text_tool.line_height - next_line_height).abs() > 1e-6
                || (core.text_tool.letter_spacing - next_letter_spacing).abs() > 1e-6
                || core.text_tool.align != align
                || core.text_tool.orientation != orientation
                || core.text_tool.antialias != antialias
                || core.text_tool.stroke_enabled != stroke_enabled
                || core.text_tool.stroke_color_argb != next_stroke_color
                || (core.text_tool.stroke_width - next_stroke_width).abs() > 1e-6;
            if !changed {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.font_size = next_font_size;
            core.text_tool.line_height = next_line_height;
            core.text_tool.letter_spacing = next_letter_spacing;
            core.text_tool.align = align;
            core.text_tool.orientation = orientation;
            core.text_tool.antialias = antialias;
            core.text_tool.stroke_enabled = stroke_enabled;
            core.text_tool.stroke_color_argb = next_stroke_color;
            core.text_tool.stroke_width = next_stroke_width;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn preview_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            if core.text_tool.session_active && core.pending_text_draft_undo.is_none() {
                core.pending_text_draft_undo = Some(PendingTextDraftTransaction {
                    initial_snapshot: core.capture_text_draft_snapshot(),
                });
            }
            let next_font_size = font_size.clamp(6.0, 1000.0);
            let next_line_height = line_height.clamp(0.5, 3.0);
            let next_letter_spacing = letter_spacing.clamp(-100.0, 200.0);
            let next_stroke_color = normalize_opaque_color_argb(stroke_color_argb) as i64;
            let next_stroke_width = stroke_width.clamp(0.5, 20.0);
            let changed = (core.text_tool.font_size - next_font_size).abs() > 1e-6
                || (core.text_tool.line_height - next_line_height).abs() > 1e-6
                || (core.text_tool.letter_spacing - next_letter_spacing).abs() > 1e-6
                || core.text_tool.align != align
                || core.text_tool.orientation != orientation
                || core.text_tool.antialias != antialias
                || core.text_tool.stroke_enabled != stroke_enabled
                || core.text_tool.stroke_color_argb != next_stroke_color
                || (core.text_tool.stroke_width - next_stroke_width).abs() > 1e-6;
            core.text_tool.font_size = next_font_size;
            core.text_tool.line_height = next_line_height;
            core.text_tool.letter_spacing = next_letter_spacing;
            core.text_tool.align = align;
            core.text_tool.orientation = orientation;
            core.text_tool.antialias = antialias;
            core.text_tool.stroke_enabled = stroke_enabled;
            core.text_tool.stroke_color_argb = next_stroke_color;
            core.text_tool.stroke_width = next_stroke_width;
            if changed && core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            let before = core
                .pending_text_draft_undo
                .take()
                .map(|tx| tx.initial_snapshot)
                .or_else(|| {
                    core.text_tool
                        .session_active
                        .then(|| core.capture_text_draft_snapshot())
                });
            let next_font_size = font_size.clamp(6.0, 1000.0);
            let next_line_height = line_height.clamp(0.5, 3.0);
            let next_letter_spacing = letter_spacing.clamp(-100.0, 200.0);
            let next_stroke_color = normalize_opaque_color_argb(stroke_color_argb) as i64;
            let next_stroke_width = stroke_width.clamp(0.5, 20.0);
            let live_changed = (core.text_tool.font_size - next_font_size).abs() > 1e-6
                || (core.text_tool.line_height - next_line_height).abs() > 1e-6
                || (core.text_tool.letter_spacing - next_letter_spacing).abs() > 1e-6
                || core.text_tool.align != align
                || core.text_tool.orientation != orientation
                || core.text_tool.antialias != antialias
                || core.text_tool.stroke_enabled != stroke_enabled
                || core.text_tool.stroke_color_argb != next_stroke_color
                || (core.text_tool.stroke_width - next_stroke_width).abs() > 1e-6;
            core.text_tool.font_size = next_font_size;
            core.text_tool.line_height = next_line_height;
            core.text_tool.letter_spacing = next_letter_spacing;
            core.text_tool.align = align;
            core.text_tool.orientation = orientation;
            core.text_tool.antialias = antialias;
            core.text_tool.stroke_enabled = stroke_enabled;
            core.text_tool.stroke_color_argb = next_stroke_color;
            core.text_tool.stroke_width = next_stroke_width;
            if core.text_tool.session_active {
                if let Some(prev) = before {
                    let after = core.capture_text_draft_snapshot();
                    if prev != after {
                        core.text_editor.push_undo_snapshot(prev);
                    }
                }
                if live_changed {
                    core.rebuild_active_text_preview();
                }
            }
            Ok(())
        })
    }

    fn set_text_tool_font(&mut self, font_family: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.text_tool.font_family == font_family {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.font_family = font_family;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    fn set_text_tool_decorations(
        &mut self,
        bold: bool,
        italic: bool,
        underline: bool,
        strikethrough: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.text_tool.bold == bold
                && core.text_tool.italic == italic
                && core.text_tool.underline == underline
                && core.text_tool.strikethrough == strikethrough
            {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.bold = bold;
            core.text_tool.italic = italic;
            core.text_tool.underline = underline;
            core.text_tool.strikethrough = strikethrough;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    fn set_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next_rot = crate::text_editor::normalize_rotation_deg(rotation_deg);
            if (core.text_tool.rotation_deg - next_rot).abs() <= 1e-6 {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.rotation_deg = next_rot;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    fn preview_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            if core.text_tool.session_active && core.pending_text_draft_undo.is_none() {
                core.pending_text_draft_undo = Some(PendingTextDraftTransaction {
                    initial_snapshot: core.capture_text_draft_snapshot(),
                });
            }
            let next_rot = crate::text_editor::normalize_rotation_deg(rotation_deg);
            let changed = (core.text_tool.rotation_deg - next_rot).abs() > 1e-6;
            core.text_tool.rotation_deg = next_rot;
            if changed && core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    fn commit_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            let before = core
                .pending_text_draft_undo
                .take()
                .map(|tx| tx.initial_snapshot)
                .or_else(|| {
                    core.text_tool
                        .session_active
                        .then(|| core.capture_text_draft_snapshot())
                });
            let next_rot = crate::text_editor::normalize_rotation_deg(rotation_deg);
            let live_changed = (core.text_tool.rotation_deg - next_rot).abs() > 1e-6;
            core.text_tool.rotation_deg = next_rot;
            if core.text_tool.session_active {
                if let Some(prev) = before {
                    let after = core.capture_text_draft_snapshot();
                    if prev != after {
                        core.text_editor.push_undo_snapshot(prev);
                    }
                }
                if live_changed {
                    core.rebuild_active_text_preview();
                }
            }
            Ok(())
        })
    }

    fn set_text_tool_color(&mut self, argb: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next = normalize_opaque_color_argb(argb);
            if core.prefs.primary_color == next {
                return Ok(());
            }
            core.set_primary_color(next);
            Ok(())
        })
    }

    fn toggle_text_box_mode(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.toggle_text_box_mode();
            Ok(())
        })
    }

    fn create_or_update_text_layer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.text_tool.session_active {
                core.commit_text_session()
                    .map_err(|e| CommandError::new("text_render_failed", e))?;
                return Ok(());
            }

            // Backward-compatible direct creation/update path when no live session is active.
            let limit = core.prefs.history_limit as usize;
            let text_data = core.current_text_data();
            let locale = core.effective_locale_tag();
            let target_id = if let Some(edit_id) = core.text_tool.editing_layer_id.clone() {
                if core.active_doc().layer_index(&edit_id).is_some() {
                    core.active_doc_mut().push_undo(limit);
                    edit_id
                } else {
                    let doc = core.active_doc_mut();
                    doc.push_undo(limit);
                    let layer = LiveLayer::blank(
                        crate::i18n::text_layer_default_name(locale),
                        doc.width,
                        doc.height,
                    );
                    let id = layer.id.clone();
                    doc.layers.push(layer);
                    doc.selected_layer_id = id.clone();
                    doc.invalidate_tier_cache();
                    id
                }
            } else {
                let doc = core.active_doc_mut();
                doc.push_undo(limit);
                let title_preview: String = text_data.text.chars().take(12).collect();
                let name = if title_preview.trim().is_empty() {
                    crate::i18n::text_layer_default_name(locale).to_string()
                } else {
                    crate::i18n::text_layer_titled_name(locale, &title_preview)
                };
                let layer = LiveLayer::blank(name, doc.width, doc.height);
                let id = layer.id.clone();
                doc.layers.push(layer);
                doc.selected_layer_id = id.clone();
                doc.invalidate_tier_cache();
                id
            };

            let td_for_record = text_data.clone();
            let active_idx = core.active_doc_index;
            let text_engine = &mut core.text_engine;
            let doc = &mut core.documents[active_idx];
            doc.render_text_into_layer(text_engine, &target_id, text_data)
                .map_err(|e| CommandError::new("text_render_failed", e))?;
            core.text_tool.editing_layer_id = Some(target_id);
            core.schedule_thumbnail_refresh();
            core.record_text_layer_step(&td_for_record);
            core.status_notice = "已渲染文本图层".to_string();
            Ok(())
        })
    }

    fn commit_text_session(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.commit_text_session()
                .map_err(|e| CommandError::new("text_render_failed", e))?;
            Ok(())
        })
    }

    fn cancel_text_session(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_text_session();
            Ok(())
        })
    }

    fn edit_text_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.begin_edit_text_layer(&layer_id)
                .map_err(|e| CommandError::new("edit_text_failed", e))?;
            core.active_tool = CanvasTool::Text;
            core.dismiss_text_layer_guard();
            Ok(())
        })
    }

    // =========================================================================
    // Floating Reference Image Cards
    // =========================================================================

    fn add_reference_from_canvas(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let (doc_id, w, h, rgba, title) = {
                let doc = core.active_doc_mut();
                (
                    doc.id.clone(),
                    doc.width,
                    doc.height,
                    doc.ensure_composite_rgba(false),
                    doc.title.clone(),
                )
            };
            let card = create_reference_card(
                format!("快照: {title}"),
                w,
                h,
                rgba,
                core.reference_cards.len(),
                Some(doc_id),
            );
            core.active_reference_id = card.id.clone();
            core.reference_cards.push(card);
            core.sync_live_canvas_ref_flag();
            core.panels.reference_panel_open = true;
            core.panels.reference_open_revision =
                core.panels.reference_open_revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            core.status_notice = "已从画布创建实时参考图卡片".to_string();
            Ok(())
        })
    }

    fn import_reference_image(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = file_io::read_bytes(&path)?;
            let decoded = decode_bitmap_or_svg(&bytes, Some(core.svg_raster_size_px as u32))
                .map_err(|e| CommandError::new("decode_failed", e.to_string()))?;
            let name = file_io::display_name(&path);
            let title = if name.trim().is_empty() {
                "参考图".to_string()
            } else {
                name
            };
            let card = create_reference_card(
                title,
                decoded.width,
                decoded.height,
                decoded.rgba,
                core.reference_cards.len(),
                None,
            );
            core.active_reference_id = card.id.clone();
            core.reference_cards.push(card);
            core.panels.reference_panel_open = true;
            core.panels.reference_open_revision =
                core.panels.reference_open_revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            core.status_notice = "已导入参考图卡片".to_string();
            Ok(())
        })
    }

    fn select_reference_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.reference_cards.iter().any(|c| c.id == card_id) {
                return Err(CommandError::new("not_found", "未找到参考图卡片"));
            }
            core.active_reference_id = card_id;
            core.panels.reference_panel_open = true;
            core.panels.reference_open_revision =
                core.panels.reference_open_revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    fn zoom_reference_card(&mut self, card_id: String, factor: f64) -> Result<(), CommandError> {
        if !factor.is_finite() || factor <= 0.0 {
            return Err(CommandError::invalid_params("factor must be positive"));
        }
        self.with_core(false, |core| {
            let card = core
                .resolve_reference_card_mut(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片"))?;
            card.zoom = (card.zoom * factor).clamp(
                crate::core_state::REF_CARD_ZOOM_MIN,
                crate::core_state::REF_CARD_ZOOM_MAX,
            );
            card.revision = card.revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    fn reset_reference_card_view(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let card = core
                .resolve_reference_card_mut(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片"))?;
            card.zoom = 1.0;
            card.pan_x = 0.0;
            card.pan_y = 0.0;
            card.revision = card.revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    fn update_reference_card(
        &mut self,
        card_id: String,
        pos_x: f64,
        pos_y: f64,
        width: f64,
        height: f64,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(card) = core.resolve_reference_card_mut(&card_id) {
                card.pos_x = pos_x;
                card.pos_y = pos_y;
                card.width = width.clamp(80.0, 2000.0);
                card.height = height.clamp(80.0, 2000.0);
                card.zoom = zoom.clamp(
                    crate::core_state::REF_CARD_ZOOM_MIN,
                    crate::core_state::REF_CARD_ZOOM_MAX,
                );
                card.pan_x = pan_x;
                card.pan_y = pan_y;
                card.revision = card.revision.saturating_add(1);
                native_bridge::bump_ref_revision();
            }
            Ok(())
        })
    }

    fn close_reference_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.reference_cards.retain(|c| c.id != card_id);
            mem_images::remove_slot(&format!("ref/{card_id}"));
            if core.active_reference_id == card_id {
                core.active_reference_id = core
                    .reference_cards
                    .last()
                    .map(|c| c.id.clone())
                    .unwrap_or_default();
            }
            core.sync_live_canvas_ref_flag();
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    fn eyedrop_reference_preview(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let argb = core
                .sample_reference_card_argb(&card_id, u, v)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片或采样越界"))?;
            core.set_primary_color_preview(argb);
            Ok(())
        })
    }

    fn eyedrop_reference_card(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let argb = core
                .sample_reference_card_argb(&card_id, u, v)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片或采样越界"))?;
            core.set_primary_color(argb);
            Ok(())
        })
    }

    // =========================================================================
    // Minecraft Bedrock 3D Reference Model & Offline Bake (100% Non-Blocking Async)
    // =========================================================================

    fn select_bedrock_model(&mut self, kind: BedrockModelKind) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.model_kind = kind.clone();
            core.bedrock_state.model_name = core.bedrock_host.model_display_name(kind.clone());
            if kind != BedrockModelKind::Custom {
                core.bedrock_bake_custom_mesh = None;
            }
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    fn import_bedrock_model_json(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let json_text = file_io::read_string(&path)?;
            #[cfg(not(target_family = "wasm"))]
            let source_path = if file_io::is_url_target(&path) {
                bern::files::file_path(&path)
            } else {
                Some(PathBuf::from(&path))
            };
            #[cfg(target_family = "wasm")]
            let source_path: Option<PathBuf> = None;

            let (name, mesh) = core
                .bedrock_host
                .parse_custom_model_json_with_path(&json_text, source_path.as_deref())
                .map_err(|e| CommandError::new("bedrock_import_failed", e))?;
            let _ = core
                .bedrock_host
                .import_custom_model_json_with_path(&json_text, source_path.as_deref());
            core.bedrock_state.model_kind = BedrockModelKind::Custom;
            core.bedrock_state.model_name = name;
            core.bedrock_bake_custom_mesh = Some(mesh);
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    fn select_bedrock_animation(&mut self, animation_name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.active_animation = animation_name;
            core.bedrock_state.anim_time_sec = 0.0;
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    fn set_bedrock_playback(&mut self, playing: bool, time_sec: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.playing = playing;
            core.bedrock_state.anim_time_sec = time_sec.max(0.0);
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    fn step_bedrock_animation(&mut self, delta_sec: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let delta = if delta_sec.is_finite() {
                delta_sec
            } else {
                0.0
            };
            core.bedrock_state.anim_time_sec = (core.bedrock_state.anim_time_sec + delta).max(0.0);

            let playing_cards: Vec<String> = core
                .bedrock_scenes
                .iter_mut()
                .filter(|(_, s)| s.playing && !s.animation_name.trim().is_empty())
                .map(|(id, s)| {
                    s.anim_time_sec = (s.anim_time_sec + delta).max(0.0);
                    id.clone()
                })
                .collect();
            for cid in playing_cards {
                core.schedule_bedrock_card_render(&cid);
            }
            if core.active_dialog == DialogKind::BedrockActions
                && !core
                    .bedrock_actions_state
                    .selected_animation
                    .trim()
                    .is_empty()
            {
                core.bedrock_actions_anim_time_sec =
                    (core.bedrock_actions_anim_time_sec + delta).max(0.0);
                core.schedule_bedrock_actions_render();
            }
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    fn set_bedrock_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.yaw_deg = yaw_deg;
            core.bedrock_state.pitch_deg = pitch_deg.clamp(-89.0, 89.0);
            core.bedrock_state.zoom = zoom.clamp(0.35, 6.0);
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    fn set_bedrock_view_mode(&mut self, mode: BedrockViewMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.view_mode = mode.clone();
            core.bedrock_state.bake.view_mode = mode;
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    fn update_bedrock_bake_options(&mut self, bake: BedrockBakeState) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let last_url = core.bedrock_state.bake.last_baked_url.clone();
            let last_path = core.bedrock_state.bake.last_export_path.clone();
            let card_id = core.bedrock_state.bake.card_id.clone();
            let viewport_id = if bake.viewport_id.trim().is_empty() {
                core.bedrock_state.bake.viewport_id.clone()
            } else {
                bake.viewport_id.clone()
            };
            let vp_rev = core.bedrock_state.bake.viewport_revision;
            core.bedrock_state.bake = bake;
            core.bedrock_state.bake.custom_width =
                core.bedrock_state.bake.custom_width.clamp(64, 8192);
            core.bedrock_state.bake.custom_height =
                core.bedrock_state.bake.custom_height.clamp(64, 8192);
            core.bedrock_state.bake.last_baked_url = last_url;
            core.bedrock_state.bake.last_export_path = last_path;
            if core.bedrock_state.bake.card_id.trim().is_empty() {
                core.bedrock_state.bake.card_id = card_id;
            }
            core.bedrock_state.bake.viewport_id = viewport_id;
            core.bedrock_state.bake.viewport_revision = vp_rev;
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn set_bedrock_bake_params(
        &mut self,
        preset: BakePreset,
        time_hours: f64,
        animate_time: bool,
        show_clouds: bool,
        show_sky: bool,
        show_ground: bool,
        transparent_bg: bool,
        brightness: f64,
        contrast: f64,
        resolution: BakeResolution,
        custom_width: i64,
        custom_height: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let b = &mut core.bedrock_state.bake;
            b.preset = preset;
            b.time_hours = time_hours.rem_euclid(24.0);
            b.animate_time = animate_time;
            b.show_clouds = show_clouds;
            b.show_sky = show_sky;
            b.show_ground = show_ground;
            b.transparent_bg = transparent_bg;
            b.brightness = brightness.clamp(0.5, 2.0);
            b.contrast = contrast.clamp(0.0, 2.0);
            b.resolution = resolution;
            b.custom_width = custom_width.clamp(64, 8192);
            b.custom_height = custom_height.clamp(64, 8192);
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    fn render_bedrock_bake_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_bedrock_bake_preview();
            core.status_notice = "正在后台刷新 Bedrock 烘焙预览…".to_string();
            Ok(())
        })
    }

    fn export_bedrock_bake_png(&mut self, output_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_bedrock_bake_export_png(output_path)
                .map_err(|e| CommandError::new("bedrock_bake_failed", e))
        })
    }

    fn apply_bedrock_bake_atmosphere(
        &mut self,
        atmosphere: BakeAtmosphere,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.apply_bedrock_bake_atmosphere(atmosphere);
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn set_bedrock_bake_studio_params(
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
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_bedrock_bake_studio_params(
                ground_material,
                quality,
                sun_azimuth_deg,
                cloud_coverage,
                atmosphere_density,
                surface_roughness,
                surface_clearcoat,
                surface_metallic,
                edge_bevel,
                bloom_strength,
                fov_deg,
                dof_aperture,
            );
            Ok(())
        })
    }

    // =========================================================================
    // Cube 3D Art Text Generator
    // =========================================================================

    fn cube3d_add_object(&mut self, content: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let id = format!("obj_{}", generate_project_id());
            let text = if content.trim().is_empty() {
                "Text".to_string()
            } else {
                content
            };
            let resolved_font = core
                .cube3d_host
                .resolve_font_for_text(&core.cube3d_state.global_font_id, &text);
            if Cube3dHost::is_ascii_only_font(&core.cube3d_state.global_font_id)
                && resolved_font != core.cube3d_state.global_font_id
            {
                core.cube3d_state.global_font_id = resolved_font.clone();
            }
            let mut obj = default_cube_object(&id, &text, &resolved_font);
            if let Some(preset) = core
                .cube3d_host
                .get_material_preset(&core.cube3d_state.selected_material_preset)
            {
                preset.apply_to_object(&mut obj);
            }
            obj.y = -(core.cube3d_state.objects.len() as f64) * 1.1;
            core.cube3d_state.objects.push(obj);
            core.cube3d_state.selected_object_id = id;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_remove_object(&mut self, object_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.cube3d_state.objects.len() <= 1 {
                return Err(CommandError::new(
                    "cannot_remove",
                    "至少保留一个 3D 文本对象",
                ));
            }
            core.cube3d_state.objects.retain(|o| o.id != object_id);
            if core.cube3d_state.selected_object_id == object_id {
                core.cube3d_state.selected_object_id = core.cube3d_state.objects[0].id.clone();
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_select_object(&mut self, object_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.cube3d_state.objects.iter().any(|o| o.id == object_id) {
                return Err(CommandError::new("not_found", "未找到 3D 文本对象"));
            }
            core.cube3d_state.selected_object_id = object_id;
            Ok(())
        })
    }

    fn cube3d_update_object(
        &mut self,
        mut object: CubeTextObjectState,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let resolved_font = core
                .cube3d_host
                .resolve_font_for_text(&object.font_id, &object.content);
            if resolved_font != object.font_id {
                object.font_id = resolved_font.clone();
                if Cube3dHost::is_ascii_only_font(&core.cube3d_state.global_font_id) {
                    core.cube3d_state.global_font_id = resolved_font;
                }
            }
            let slot = core
                .cube3d_state
                .objects
                .iter_mut()
                .find(|o| o.id == object.id)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            *slot = object;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_update_material_face(
        &mut self,
        object_id: String,
        face: CubeMaterialFace,
        slot: CubeMaterialSlotState,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let obj = core
                .cube3d_state
                .objects
                .iter_mut()
                .find(|o| o.id == object_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            apply_face_slot(obj, face, slot);
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_active_text_font(
        &mut self,
        content: String,
        font_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let current_font = if font_id.trim().is_empty() {
                core.cube3d_state
                    .objects
                    .get(idx)
                    .map(|o| o.font_id.clone())
                    .unwrap_or_else(|| core.cube3d_state.global_font_id.clone())
            } else {
                font_id.clone()
            };
            let resolved_font = core
                .cube3d_host
                .resolve_font_for_text(&current_font, &content);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            obj.content = content;
            if !resolved_font.trim().is_empty() {
                obj.font_id = resolved_font.clone();
                if !font_id.trim().is_empty()
                    || Cube3dHost::is_ascii_only_font(&core.cube3d_state.global_font_id)
                {
                    core.cube3d_state.global_font_id = resolved_font;
                }
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_active_geometry(
        &mut self,
        size: f64,
        depth: f64,
        outline_width: f64,
        letter_spacing: f64,
        spacing_width: f64,
        overlay: CubeOverlayKind,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            obj.size = size.clamp(0.1, 10.0);
            obj.depth = depth.clamp(0.05, 5.0);
            obj.outline_width = outline_width.clamp(0.0, 1.0);
            obj.letter_spacing = letter_spacing.clamp(-0.5, 2.0);
            obj.spacing_width = spacing_width.clamp(0.1, 3.0);
            obj.overlay = overlay;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_active_transform(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        rot_x: f64,
        rot_y: f64,
        rot_z: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            obj.x = x.clamp(-50.0, 50.0);
            obj.y = y.clamp(-50.0, 50.0);
            obj.z = z.clamp(-50.0, 50.0);
            obj.rot_x = rot_x.clamp(-180.0, 180.0);
            obj.rot_y = rot_y.clamp(-180.0, 180.0);
            obj.rot_z = rot_z.clamp(-180.0, 180.0);
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_select_material_face(&mut self, face: CubeMaterialFace) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.active_face = face.clone();
            if let Some(obj) = core
                .cube3d_state
                .objects
                .iter()
                .find(|o| o.id == core.cube3d_state.selected_object_id)
                .or_else(|| core.cube3d_state.objects.first())
            {
                core.cube3d_state.active_face_slot = get_face_slot(obj, &face);
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn cube3d_set_active_face_material(
        &mut self,
        face: CubeMaterialFace,
        mode: CubeMaterialMode,
        color_hex: String,
        gradient_start_hex: String,
        gradient_end_hex: String,
        repeat: f64,
        offset: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.active_face = face.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            let existing = get_face_slot(obj, &face);
            let next_slot = CubeMaterialSlotState {
                mode,
                color_hex,
                gradient_start_hex,
                gradient_end_hex,
                repeat: repeat.clamp(0.001, 16.0),
                repeat_y: existing.repeat_y.clamp(0.001, 16.0),
                offset: offset.clamp(-10.0, 10.0),
                offset_y: existing.offset_y.clamp(-10.0, 10.0),
                texture_path: existing.texture_path,
            };
            apply_face_slot(obj, face, next_slot.clone());
            core.cube3d_state.active_face_slot = next_slot;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_active_face_texture_uv(
        &mut self,
        repeat_x: f64,
        repeat_y: f64,
        offset_x: f64,
        offset_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let face = core.cube3d_state.active_face.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            let mut slot = get_face_slot(obj, &face);
            slot.repeat = repeat_x.clamp(0.001, 16.0);
            slot.repeat_y = repeat_y.clamp(0.001, 16.0);
            slot.offset = offset_x.clamp(-10.0, 10.0);
            slot.offset_y = offset_y.clamp(-10.0, 10.0);
            apply_face_slot(obj, face, slot.clone());
            core.cube3d_state.active_face_slot = slot;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_apply_material_preset(&mut self, preset_name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bundle = core
                .cube3d_host
                .get_material_preset(&preset_name)
                .cloned()
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 艺术字材质预设"))?;
            let sel = core.cube3d_state.selected_object_id.clone();
            if let Some(obj) = core.cube3d_state.objects.iter_mut().find(|o| o.id == sel) {
                bundle.apply_to_object(obj);
            }
            core.cube3d_state.selected_material_preset = preset_name;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.camera_yaw_deg = yaw_deg;
            core.cube3d_state.camera_pitch_deg = pitch_deg.clamp(-85.0, 85.0);
            core.cube3d_state.camera_zoom = zoom.clamp(0.25, 6.0);
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_export_flags(
        &mut self,
        transparent_bg: bool,
        ssaa_2x: bool,
        trim_transparent: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.transparent_bg = transparent_bg;
            core.cube3d_state.ssaa_2x = ssaa_2x;
            core.cube3d_state.trim_transparent = trim_transparent;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_convert_ttf_font(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = if file_io::is_url_target(&path) {
                file_io::read_bytes(&path)?
            } else if let Some(resolved) = core.resolve_system_font_path(&path) {
                file_io::read_bytes(&resolved.to_string_lossy())?
            } else {
                file_io::read_bytes(&path)?
            };
            let font_id = core
                .cube3d_host
                .convert_ttf_bytes(bytes)
                .map_err(|e| CommandError::new("ttf_convert_failed", e))?;
            core.sync_cube3d_fonts();
            core.cube3d_state.global_font_id = font_id.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            if let Some(obj) = core.cube3d_state.objects.iter_mut().find(|o| o.id == sel) {
                obj.font_id = font_id;
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_render_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.refresh_cube3d_preview()
                .map_err(|e| CommandError::new("cube3d_render_failed", e))
        })
    }

    fn cube3d_insert_to_canvas_layer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let out_w = core.cube3d_state.output_width.clamp(64, 4096) as u32;
            let out_h = core.cube3d_state.output_height.clamp(64, 4096) as u32;
            let (rw, rh, rgba) = core
                .cube3d_host
                .render_rgba_sized(&core.cube3d_state, out_w, out_h, false)
                .map_err(|e| CommandError::new("cube3d_render_failed", e))?;
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let layer = make_layer_from_rgba("3D 艺术字", &rgba, rw, rh, doc.width, doc.height);
            let id = layer.id.clone();
            doc.layers.push(layer);
            doc.selected_layer_id = id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.active_dialog = DialogKind::None;
            core.status_notice = format!("已将 3D 艺术字 ({rw}×{rh}) 插入画布图层");
            Ok(())
        })
    }

    fn cube3d_export_file(
        &mut self,
        format: CubeExportFormat,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let ext = match format {
                CubeExportFormat::Png => "png",
                CubeExportFormat::Glb => "glb",
                CubeExportFormat::Gltf => "gltf",
                CubeExportFormat::Obj => "obj",
                CubeExportFormat::Stl => "stl",
            };
            core.cube3d_state.export_format = format.clone();
            core.cube3d_state.suggested_export_name = Cube3dHost::suggested_export_name(&format);
            let bytes = core
                .cube3d_host
                .export_bytes(&core.cube3d_state, format)
                .map_err(|e| CommandError::new("cube3d_export_failed", e))?;
            let target = file_io::normalize_download_ext(&output_path, ext);
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出 3D 艺术字: {display}");
            Ok(())
        })
    }

    fn cube3d_export_workspace_json(&mut self, output_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let text = Cube3dHost::export_workspace_json_string(&core.cube3d_state)
                .map_err(|e| CommandError::new("io_error", e))?;
            let target = file_io::normalize_download_ext(&output_path, "json");
            let display = file_io::write_bytes(&target, text.as_bytes())?;
            core.status_notice = format!("已导出 3D 工作区: {display}");
            Ok(())
        })
    }

    fn cube3d_import_workspace_json(&mut self, input_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let text = file_io::read_string(&input_path)?;
            Cube3dHost::import_workspace_json_str(&text, &mut core.cube3d_state)
                .map_err(|e| CommandError::new("io_error", e))?;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_export_material_json(&mut self, output_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = &core.cube3d_state.selected_object_id;
            let obj = core
                .cube3d_state
                .objects
                .iter()
                .find(|o| &o.id == sel)
                .or_else(|| core.cube3d_state.objects.first())
                .ok_or_else(|| CommandError::new("not_found", "没有 3D 文本对象"))?;
            let text = Cube3dHost::export_material_json_string(obj)
                .map_err(|e| CommandError::new("io_error", e))?;
            let target = file_io::normalize_download_ext(&output_path, "json");
            let display = file_io::write_bytes(&target, text.as_bytes())?;
            core.status_notice = format!("已导出 3D 材质: {display}");
            Ok(())
        })
    }

    fn cube3d_import_material_json(&mut self, input_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let text = file_io::read_string(&input_path)?;
            let bundle = Cube3dHost::import_material_json_str(&text)
                .map_err(|e| CommandError::new("io_error", e))?;
            let sel = core.cube3d_state.selected_object_id.clone();
            if let Some(obj) = core.cube3d_state.objects.iter_mut().find(|o| o.id == sel) {
                bundle.apply_to_object(obj);
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    // =========================================================================
    // File I/O, Autosave & Project Management
    // =========================================================================

    fn save_project(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.commit_text_session();
            core.flush_preferences_sync();
            let active_index = core.active_doc_index;
            let display = Self::save_document_at(core, active_index)?;
            #[cfg(not(target_family = "wasm"))]
            core.refresh_project_lists();
            core.status_notice = format!("已保存工程: {display}");
            Ok(())
        })
    }

    fn save_before_exit(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Err(CommandError::new(
                    "timelapse_export_in_progress",
                    "正在导出作画过程视频，请等待导出完成",
                ));
            }
            let _ = core.commit_text_session();
            core.flush_preferences_sync();
            let targets: Vec<usize> = match core.appearance_tuning.exit_confirm_mode {
                misa_rin_formats::preferences::ExitConfirmMode::Never => Vec::new(),
                misa_rin_formats::preferences::ExitConfirmMode::CurrentCanvas => {
                    if core.active_doc().dirty {
                        vec![core.active_doc_index]
                    } else {
                        Vec::new()
                    }
                }
                misa_rin_formats::preferences::ExitConfirmMode::AllCanvases => {
                    (0..core.documents.len())
                        .filter(|&idx| core.documents[idx].dirty)
                        .collect()
                }
            };
            if targets.is_empty() {
                return Ok(());
            }
            let mut last_display = String::new();
            for idx in &targets {
                last_display = Self::save_document_at(core, *idx)?;
            }
            #[cfg(not(target_family = "wasm"))]
            core.refresh_project_lists();
            if targets.len() == 1 {
                core.status_notice = format!("已保存工程: {last_display}");
            } else {
                core.status_notice = format!("已保存 {} 个工程", targets.len());
            }
            Ok(())
        })
    }

    fn save_project_as(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.commit_text_session();
            core.flush_preferences_sync();

            let use_url_write = cfg!(target_family = "wasm")
                || path.starts_with("save:")
                || path.starts_with("download:")
                || (file_io::is_url_target(&path) && bern::files::file_path(&path).is_none());
            if use_url_write {
                let mut project = core.build_project_document_for_save();
                project.updated_at_micros = now_micros();
                let target = file_io::normalize_download_ext(&path, "rin");
                let new_title = file_io::readable_file_stem(&target)
                    .or_else(|| file_io::readable_file_stem(&path));
                if let Some(ref title) = new_title {
                    project.name = title.clone();
                }
                if target.starts_with("save:") {
                    project.path = Some(target.clone());
                }
                let bytes = rin::encode(&project)
                    .map_err(|e| CommandError::new("save_failed", e.to_string()))?;
                let display = file_io::write_bytes(&target, &bytes)?;
                let doc = core.active_doc_mut();
                if let Some(title) = new_title {
                    doc.title = title;
                }
                if target.starts_with("save:") {
                    doc.path = Some(target);
                }
                doc.mark_saved();
                core.status_notice = format!("已另存工程: {display}");
                return Ok(());
            }

            #[cfg(not(target_family = "wasm"))]
            {
                let local_target =
                    bern::files::file_path(&path).unwrap_or_else(|| PathBuf::from(&path));
                let new_title = file_io::readable_file_stem(&path).or_else(|| {
                    local_target
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                });
                let mut project = core.build_project_document_for_save();
                if let Some(ref title) = new_title {
                    project.name = title.clone();
                }
                let saved = core
                    .project_store
                    .save_document_as(&project, &local_target)
                    .map_err(|e| CommandError::new("save_failed", e.to_string()))?;
                let doc = core.active_doc_mut();
                if let Some(title) = new_title {
                    doc.title = title;
                }
                doc.path = saved.path.clone();
                doc.mark_saved();
                core.refresh_project_lists();
                core.status_notice = format!("已另存工程: {}", local_target.display());
                Ok(())
            }
            #[cfg(target_family = "wasm")]
            {
                unreachable!()
            }
        })
    }

    fn open_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(true, |core| Self::open_file_into_core(core, &path))
    }

    fn drop_files(&mut self, paths: Vec<String>) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            for p in paths {
                Self::open_file_into_core(core, &p)?;
            }
            Ok(())
        })
    }

    fn confirm_svg_raster_import(&mut self, raster_size_px: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let size = raster_size_px.clamp(16, 16384) as u32;
            core.svg_raster_size_px = size as i64;
            let Some(path) = core.pending_svg_path.take() else {
                return Err(CommandError::new("not_found", "没有待导入的 SVG 文件"));
            };
            let bytes = file_io::read_bytes(&path)?;
            let display_name = file_io::display_name(&path);
            let stem = Path::new(&display_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("SVG 图像");
            let project = import_image_as_document(&bytes, Some(stem), Some(size), false)
                .map_err(|e| CommandError::new("svg_import_failed", e.to_string()))?;
            let doc = LiveDocument::from_project_document(project);
            core.documents.push(doc);
            core.active_doc_index = core.documents.len() - 1;
            core.dismiss_text_layer_guard();
            core.active_dialog = DialogKind::None;
            core.status_notice = format!("已栅格化导入 SVG ({size}px)");
            Ok(())
        })
    }

    fn update_export_options(&mut self, options: ExportDialogState) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.export_options = options;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn set_export_params(
        &mut self,
        mode: ExportModeKind,
        bitmap_format: BitmapExportFormat,
        scale: f64,
        resample: ResampleMode,
        webp_lossless: bool,
        webp_quality: i64,
        edge_softening_enabled: bool,
        edge_softening_level: i64,
        vector_max_colors: i64,
        vector_simplify_epsilon: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let (dw, dh) = (
                core.active_doc().width as f64,
                core.active_doc().height as f64,
            );
            let clamped_scale = scale.clamp(0.1, 8.0);
            let eo = &mut core.export_options;
            eo.mode = mode;
            eo.bitmap_format = bitmap_format;
            eo.scale = clamped_scale;
            eo.width = (dw * clamped_scale).round().clamp(1.0, 16000.0) as i64;
            eo.height = (dh * clamped_scale).round().clamp(1.0, 16000.0) as i64;
            eo.resample = resample;
            eo.webp_lossless = webp_lossless;
            eo.webp_quality = webp_quality.clamp(1, 100);
            eo.edge_softening_enabled = edge_softening_enabled;
            eo.edge_softening_level = edge_softening_level.clamp(0, 9);
            eo.vector_max_colors = vector_max_colors.clamp(2, 16);
            eo.vector_simplify_epsilon = vector_simplify_epsilon.clamp(0.5, 4.0);
            Ok(())
        })
    }

    fn export_artwork(&mut self, output_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let project = core.active_doc_mut().export_document_view();
            let eo = &core.export_options;
            let opts = ExportOptions {
                mode: match eo.mode {
                    ExportModeKind::Bitmap => ExportMode::Bitmap,
                    ExportModeKind::Vector => ExportMode::Vector,
                },
                width: (eo.width > 0).then_some(eo.width as u32),
                height: (eo.height > 0).then_some(eo.height as u32),
                scale: eo.scale.clamp(0.1, 8.0),
                bitmap_format: match eo.bitmap_format {
                    BitmapExportFormat::Png => BitmapFormat::Png,
                    BitmapExportFormat::Webp => BitmapFormat::Webp,
                },
                resample: match eo.resample {
                    ResampleMode::Nearest => ResampleFilter::Nearest,
                    ResampleMode::Bilinear => ResampleFilter::Bilinear,
                },
                webp_lossless: eo.webp_lossless,
                webp_quality: eo.webp_quality.clamp(1, 100) as u8,
                edge_softening_enabled: eo.edge_softening_enabled,
                edge_softening_level: eo.edge_softening_level.clamp(0, 9) as u32,
                vector_max_colors: eo.vector_max_colors.clamp(2, 16) as usize,
                vector_simplify_epsilon: eo.vector_simplify_epsilon.clamp(0.5, 4.0),
            };
            let ext = match opts.mode {
                ExportMode::Vector => "svg",
                ExportMode::Bitmap => match opts.bitmap_format {
                    BitmapFormat::Png => "png",
                    BitmapFormat::Webp => "webp",
                },
            };
            let bytes = export_document(&project, &opts)
                .map_err(|e| CommandError::new("export_failed", e.to_string()))?;
            let target = file_io::normalize_download_ext(&output_path, ext);
            let display = file_io::write_bytes(&target, &bytes)?;
            let mode_str = match core.export_options.mode {
                ExportModeKind::Bitmap => "Bitmap",
                ExportModeKind::Vector => "Vector",
            };
            let fmt_str = match core.export_options.bitmap_format {
                BitmapExportFormat::Png => "Png",
                BitmapExportFormat::Webp => "Webp",
            };
            let out_w = core.export_options.width;
            let out_h = core.export_options.height;
            core.active_dialog = DialogKind::None;
            core.status_notice = format!("已导出作品: {display}");
            core.actions.record_command(
                "misarin.export_artwork",
                json!({
                    "output_path": output_path,
                    "mode": mode_str,
                    "bitmap_format": fmt_str,
                    "width": out_w,
                    "height": out_h,
                }),
                None,
                "导出作品",
                format!("{display} ({fmt_str})"),
                vec![
                    format!("输出路径: {output_path}"),
                    format!("格式: {mode_str}/{fmt_str}"),
                ],
                true,
            );
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::Dialog(DialogKind::Export))
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    fn export_artwork_to_photos(&mut self) -> Result<(), CommandError> {
        #[cfg(target_family = "wasm")]
        {
            return Err(CommandError::new(
                "platform_unavailable",
                "当前平台不支持直接保存到系统相册",
            ));
        }
        #[cfg(not(target_family = "wasm"))]
        self.with_core(false, |core| {
            let project = core.active_doc_mut().export_document_view();
            let eo = &core.export_options;
            let opts = ExportOptions {
                mode: ExportMode::Bitmap,
                width: (eo.width > 0).then_some(eo.width as u32),
                height: (eo.height > 0).then_some(eo.height as u32),
                scale: eo.scale.clamp(0.1, 8.0),
                bitmap_format: BitmapFormat::Png,
                resample: match eo.resample {
                    ResampleMode::Nearest => ResampleFilter::Nearest,
                    ResampleMode::Bilinear => ResampleFilter::Bilinear,
                },
                webp_lossless: eo.webp_lossless,
                webp_quality: eo.webp_quality.clamp(1, 100) as u8,
                edge_softening_enabled: eo.edge_softening_enabled,
                edge_softening_level: eo.edge_softening_level.clamp(0, 9) as u32,
                vector_max_colors: eo.vector_max_colors.clamp(2, 16) as usize,
                vector_simplify_epsilon: eo.vector_simplify_epsilon.clamp(0.5, 4.0),
            };
            let bytes = export_document(&project, &opts)
                .map_err(|e| CommandError::new("export_failed", e.to_string()))?;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let tmp_path = std::env::temp_dir().join(format!("misarin2-photos-{stamp}.png"));
            std::fs::write(&tmp_path, &bytes)
                .map_err(|e| CommandError::new("export_failed", e.to_string()))?;
            let save_res = bern::platform::save_image(&tmp_path);
            let _ = std::fs::remove_file(&tmp_path);
            if let Err(err) = save_res {
                if err.code == "refused" {
                    return Err(CommandError::new(
                        "refused",
                        "未获得相册写入权限，请在系统设置中允许 MisaRin2 添加照片",
                    ));
                }
                return Err(err);
            }
            core.active_dialog = DialogKind::None;
            core.status_notice = "已保存到相册".to_string();
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::Dialog(DialogKind::Export))
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    fn export_psd(&mut self, output_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let project = core.active_doc_mut().export_document_view();
            let bytes = export_psd_bytes(&project)
                .map_err(|e| CommandError::new("export_failed", e.to_string()))?;
            let target = file_io::normalize_download_ext(&output_path, "psd");
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出 PSD: {display}");
            core.actions.record_command(
                "misarin.export_psd",
                json!({ "output_path": output_path }),
                None,
                "导出 PSD",
                display.clone(),
                vec![format!("输出路径: {output_path}")],
                false,
            );
            Ok(())
        })
    }

    fn export_sai2(&mut self, output_path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let project = core.active_doc_mut().export_document_view();
            let bytes = export_sai2_bytes(&project)
                .map_err(|e| CommandError::new("export_failed", e.to_string()))?;
            let target = file_io::normalize_download_ext(&output_path, "sai2");
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出 SAI2: {display}");
            Ok(())
        })
    }

    fn trigger_autosave(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let project = core.active_doc_mut().to_project_document();
            #[cfg(target_family = "wasm")]
            {
                let bytes = misa_rin_formats::rin::encode(&project)
                    .map_err(|e| CommandError::new("autosave_failed", e.to_string()))?;
                let stem = core.suggested_document_stem_at(core.active_doc_index);
                let target = file_io::download_target(&format!("{stem}-backup"), "rin");
                let display = file_io::write_bytes(&target, &bytes)?;
                core.status_notice = format!("已下载工程备份: {display}");
                return Ok(());
            }
            #[cfg(not(target_family = "wasm"))]
            {
                let saved = core
                    .project_store
                    .save_document(&project)
                    .map_err(|e| CommandError::new("autosave_failed", e.to_string()))?;
                let protected: Vec<PathBuf> = saved.path.iter().map(PathBuf::from).collect();
                let protected_refs: Vec<&Path> = protected.iter().map(PathBuf::as_path).collect();
                let _ = core.project_store.cleanup_autosaves_by_threshold_mb(
                    core.prefs.auto_save_cleanup_threshold_mb as u32,
                    &protected_refs,
                );
                core.refresh_project_lists();
                core.status_notice = "已完成自动保存".to_string();
                Ok(())
            }
        })
    }

    fn refresh_projects(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.refresh_project_lists();
            Ok(())
        })
    }

    fn delete_autosave_projects(&mut self, paths: Vec<String>) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            #[cfg(target_family = "wasm")]
            {
                let _ = paths;
                core.status_notice = "已删除 0 个自动保存项目".to_string();
                return Ok(());
            }
            #[cfg(not(target_family = "wasm"))]
            {
                let deleted = core
                    .project_store
                    .delete_projects(&paths)
                    .map_err(|e| CommandError::new("delete_failed", e.to_string()))?;
                core.refresh_project_lists();
                core.status_notice = format!("已删除 {deleted} 个自动保存项目");
                Ok(())
            }
        })
    }

    fn cleanup_autosaves(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            #[cfg(target_family = "wasm")]
            {
                core.status_notice = "已清理 0 个自动保存项目，释放 0 KB".to_string();
                return Ok(());
            }
            #[cfg(not(target_family = "wasm"))]
            {
                let report = core
                    .project_store
                    .cleanup_autosaves_by_threshold_mb(
                        core.prefs.auto_save_cleanup_threshold_mb as u32,
                        &[],
                    )
                    .map_err(|e| CommandError::new("cleanup_failed", e.to_string()))?;
                core.refresh_project_lists();
                core.status_notice = format!(
                    "已清理 {} 个自动保存项目，释放 {} KB",
                    report.deleted_paths.len(),
                    report.freed_bytes / 1024
                );
                Ok(())
            }
        })
    }

    fn reveal_project(&mut self, path_or_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.reveal_project_in_file_manager(&path_or_id)
        })
    }

    // =========================================================================
    // Preferences (v45)
    // =========================================================================

    fn set_preferences_tab(&mut self, tab: PreferencesTab) -> Result<(), CommandError> {
        self.runtime_log_notice.clear();
        self.with_core(false, |core| {
            core.preferences_tab = tab;
            core.preferences_search_query.clear();
            core.highlighted_pref_item = PreferenceItemId::None;
            core.highlighted_shortcut_id.clear();
            core.sync_cpu_sampling_enabled();
            Ok(())
        })
    }

    fn set_preferences_search_query(&mut self, query: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.preferences_search_query == query {
                return Ok(());
            }
            core.preferences_search_query = query;
            core.highlighted_pref_item = PreferenceItemId::None;
            core.highlighted_shortcut_id.clear();
            core.sync_cpu_sampling_enabled();
            Ok(())
        })
    }

    fn reveal_preference_item(&mut self, item_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let locale = core.effective_locale_tag();
            if let Some(target) = crate::preferences_search::resolve_preference_target(
                &item_id,
                locale,
                &core.shortcut_profile,
            ) {
                core.preferences_search_query.clear();
                core.pref_highlight_seq = core.pref_highlight_seq.saturating_add(1);
                match target {
                    crate::preferences_search::ResolvedPreferenceTarget::Setting { tab, item } => {
                        core.preferences_tab = tab;
                        core.highlighted_pref_item = item;
                        core.highlighted_shortcut_id.clear();
                    }
                    crate::preferences_search::ResolvedPreferenceTarget::Shortcut {
                        shortcut_id,
                        label,
                    } => {
                        core.preferences_tab = PreferencesTab::Shortcuts;
                        core.shortcut_query = label;
                        core.highlighted_pref_item = PreferenceItemId::ShortcutCommand;
                        core.highlighted_shortcut_id = shortcut_id;
                    }
                }
                core.sync_cpu_sampling_enabled();
            }
            Ok(())
        })
    }

    fn set_locale(&mut self, locale: AppLocale) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.locale_override = locale_to_pref(locale);
            core.save_preferences_best_effort();
            core.refresh_for_locale_change();
            Ok(())
        })
    }

    fn set_theme_mode(&mut self, theme: AppThemeMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.theme_mode = theme_to_pref(theme);
            core.save_preferences_best_effort();
            core.refresh_brush_previews();
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    fn set_use_system_dynamic_color(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.use_system_dynamic_color = enabled;
            core.refresh_runtime_palette_cache();
            core.save_preferences_best_effort();
            core.refresh_brush_previews();
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    fn set_dark_theme_tone(&mut self, tone: DarkThemeTone) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.set_tone(dark_tone_to_pref(tone));
            core.refresh_runtime_palette_cache();
            core.save_preferences_best_effort();
            core.refresh_brush_previews();
            native_bridge::sync_dark_palette_colors(core.appearance_tuning.dark_brightness);
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    fn set_dark_brightness(&mut self, brightness: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.set_brightness(brightness);
            core.refresh_runtime_palette_cache();
            core.save_preferences_best_effort();
            native_bridge::sync_dark_palette_colors(core.appearance_tuning.dark_brightness);
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    fn set_canvas_filter_mode(&mut self, mode: CanvasFilterMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.canvas_filter_mode = canvas_filter_mode_to_pref(mode);
            core.save_preferences_best_effort();
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    fn set_exit_confirm_mode(&mut self, mode: ExitConfirmMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.exit_confirm_mode = exit_confirm_mode_to_pref(mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_show_tooltips(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.show_tooltips = enabled;
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    fn set_history_limit(&mut self, limit: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let clamped = limit.clamp(5, 200) as u16;
            core.prefs.history_limit = clamped;
            for doc in &mut core.documents {
                doc.trim_history(clamped as usize);
            }
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_history_limit_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        let t = (pos / 254.0).clamp(0.0, 1.0);
        let raw = 5.0 + t * (200.0 - 5.0);
        let snapped = ((raw / 5.0).round() as i64 * 5).clamp(5, 200);
        self.set_history_limit(snapped)
    }

    fn set_autosave_cleanup_threshold(&mut self, threshold_mb: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.auto_save_cleanup_threshold_mb = if threshold_mb <= 0 {
                0
            } else {
                threshold_mb.clamp(100, 5000) as u16
            };
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_autosave_cleanup_threshold_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        let t = (pos / 254.0).clamp(0.0, 1.0);
        let raw = 100.0 + t * (5000.0 - 100.0);
        let snapped = ((raw / 50.0).round() as i64 * 50).clamp(100, 5000);
        self.set_autosave_cleanup_threshold(snapped)
    }

    fn set_default_new_canvas(
        &mut self,
        width: i64,
        height: i64,
        bg_argb: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.new_canvas_width = width.clamp(1, 16000) as u16;
            core.prefs.new_canvas_height = height.clamp(1, 16000) as u16;
            core.prefs.new_canvas_background_color = bg_argb as u32;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_default_new_width_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        let t = (pos / 254.0).clamp(0.0, 1.0);
        let raw = 1.0 + t * (16000.0 - 1.0);
        let snapped = if raw <= 32.0 {
            1
        } else {
            ((raw / 64.0).round() as i64 * 64).clamp(1, 16000)
        };
        self.with_core(false, |core| {
            core.prefs.new_canvas_width = snapped as u16;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_default_new_height_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        let t = (pos / 254.0).clamp(0.0, 1.0);
        let raw = 1.0 + t * (16000.0 - 1.0);
        let snapped = if raw <= 32.0 {
            1
        } else {
            ((raw / 64.0).round() as i64 * 64).clamp(1, 16000)
        };
        self.with_core(false, |core| {
            core.prefs.new_canvas_height = snapped as u16;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn clear_stylus_diagnostics(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.stylus_diagnostics_log.clear();
            Ok(())
        })
    }

    fn append_stylus_diagnostic(&mut self, entry: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.push_stylus_diagnostic(&entry);
            Ok(())
        })
    }

    fn copy_render_diagnostics(&mut self) -> Result<(), CommandError> {
        let text = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.format_render_diagnostics_text()
        };
        bern::platform::copy_text(&text)?;
        self.with_core(false, |core| {
            let locale = core.effective_locale_tag();
            core.status_notice = crate::i18n::t5(
                locale,
                "已复制渲染诊断信息",
                "已複製渲染診斷資訊",
                "Copied rendering diagnostics",
                "レンダリング診断情報をコピーしました",
                "렌더링 진단 정보를 복사했습니다",
            )
            .to_string();
            Ok(())
        })
    }

    fn set_runtime_log_level(&mut self, level: RuntimeLogLevel) -> Result<(), CommandError> {
        bern::logs::set_level(Self::to_bern_log_level(level));
        self.runtime_log_revision = self.runtime_log_revision.saturating_add(1);
        self.runtime_log_notice.clear();
        self.sync_runtime_log_state_fields();
        self.last_wake_quiet = false;
        Ok(())
    }

    fn clear_runtime_logs(&mut self) -> Result<(), CommandError> {
        bern::logs::clear();
        self.synced_log_tail_sig = Self::current_log_tail_sig();
        self.runtime_log_revision = self.runtime_log_revision.saturating_add(1);
        let notice = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            crate::i18n::t5(
                guard.effective_locale_tag(),
                "已清空运行日志",
                "已清空執行日誌",
                "Runtime logs cleared",
                "実行ログを消去しました",
                "실행 로그를 지웠습니다",
            )
            .to_string()
        };
        self.runtime_log_notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    fn copy_runtime_logs(
        &mut self,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
    ) -> Result<(), CommandError> {
        let filter = Self::build_runtime_log_query(level, &keyword, limit);
        let text = bern::logs::export_text(&filter);
        let locale = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.effective_locale_tag().to_string()
        };
        if text.is_empty() {
            let notice = crate::i18n::t5(
                &locale,
                "无可复制的日志",
                "無可複製的日誌",
                "No logs to copy",
                "コピーするログがありません",
                "복사할 로그가 없습니다",
            )
            .to_string();
            self.runtime_log_notice = notice.clone();
            return self.with_core(false, |core| {
                core.status_notice = notice;
                Ok(())
            });
        }
        bern::platform::copy_text(&text)?;
        let line_count = text.lines().count();
        let notice = match locale.as_str() {
            "zh-Hans" => format!("已复制 {line_count} 条日志"),
            "zh-Hant" => format!("已複製 {line_count} 筆日誌"),
            "ja" => format!("{line_count} 件のログをコピーしました"),
            "ko" => format!("로그 {line_count}건을 복사했습니다"),
            _ => format!("Copied {line_count} log entries"),
        };
        self.runtime_log_notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    fn copy_runtime_log_line(&mut self, line: String) -> Result<(), CommandError> {
        if line.is_empty() {
            return Ok(());
        }
        bern::platform::copy_text(&line)?;
        let notice = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            crate::i18n::t5(
                guard.effective_locale_tag(),
                "已复制该条日志",
                "已複製該筆日誌",
                "Copied log entry",
                "ログ行をコピーしました",
                "로그 항목을 복사했습니다",
            )
            .to_string()
        };
        self.runtime_log_notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    fn export_runtime_logs(
        &mut self,
        path: String,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
    ) -> Result<(), CommandError> {
        if path.trim().is_empty() {
            return Ok(());
        }
        let filter = Self::build_runtime_log_query(level, &keyword, limit);
        let text = bern::logs::export_text(&filter);
        let target = file_io::normalize_download_ext(&path, "log");
        bern::files::write(&target, text.as_bytes())?;
        let display_name = file_io::display_name(&target);
        let locale = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.effective_locale_tag().to_string()
        };
        let notice = match locale.as_str() {
            "zh-Hans" => format!("已导出日志：{display_name}"),
            "zh-Hant" => format!("已匯出日誌：{display_name}"),
            "ja" => format!("ログを書き出しました：{display_name}"),
            "ko" => format!("로그를 내보냈습니다: {display_name}"),
            _ => format!("Exported logs: {display_name}"),
        };
        self.runtime_log_notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    fn copy_external_ai_prompt(&mut self) -> Result<(), CommandError> {
        let (locale_override, locale) = {
            let guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            (guard.prefs.locale_override, guard.effective_locale_tag())
        };
        let copy_result = match locale_override {
            Some(_) => bern::external_ai::copy_prompt_for(locale),
            None => bern::external_ai::copy_prompt(),
        };
        match copy_result {
            Ok(_) => self.with_core(false, |core| {
                let notice = crate::i18n::t5(
                    core.effective_locale_tag(),
                    "已复制外部 AI 提示词",
                    "已複製外部 AI 提示詞",
                    "External AI prompt copied",
                    "外部 AI 用プロンプトをコピーしました",
                    "외부 AI 프롬프트를 복사했습니다",
                )
                .to_string();
                core.external_ai_available = true;
                core.external_ai_copy_notice = notice.clone();
                core.status_notice = notice;
                Ok(())
            }),
            Err(err) => {
                log::warn!(
                    "copy_external_ai_prompt failed ({}): {}",
                    err.code,
                    err.message
                );
                if err.code == "skill_unavailable" {
                    let _ = self.with_core(false, |core| {
                        let notice = crate::i18n::t5(
                            core.effective_locale_tag(),
                            "当前构建不可用外部 AI 提示词",
                            "目前建置無法使用外部 AI 提示詞",
                            "External AI prompt is unavailable in this build",
                            "このビルドでは外部 AI 用プロンプトを利用できません",
                            "이 빌드에서는 외부 AI 프롬프트를 사용할 수 없습니다",
                        )
                        .to_string();
                        core.external_ai_available = false;
                        core.external_ai_copy_notice = notice.clone();
                        core.status_notice = notice;
                        Ok(())
                    });
                }
                Err(err)
            }
        }
    }

    fn reset_preferences_to_default(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let onboarding_completed = core.appearance_tuning.onboarding_completed;
            core.save_shortcut_profile(Default::default())?;
            core.prefs = AppPreferences::default();
            core.panels.layout = layout_from_pref(core.prefs.workspace_layout);
            core.sync_cpu_sampling_enabled();
            core.appearance_tuning = AppearanceTuning {
                onboarding_completed,
                ..AppearanceTuning::default()
            };
            core.refresh_runtime_palette_cache();
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            native_bridge::sync_dark_palette_colors(core.appearance_tuning.dark_brightness);
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            core.status_notice = "偏好设置已恢复默认".to_string();
            Ok(())
        })
    }

    fn cancel_preferences(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.preferences_search_query.clear();
            core.highlighted_pref_item = PreferenceItemId::None;
            core.highlighted_shortcut_id.clear();
            if let Some(snapshot) = core.preferences_snapshot.clone() {
                core.save_shortcut_profile(snapshot.shortcut_profile)?;
                core.preferences_snapshot = None;
                core.prefs = snapshot.prefs;
                core.panels.layout = layout_from_pref(core.prefs.workspace_layout);
                core.prefs.show_fps_overlay = snapshot.perf_overlay_enabled;
                core.appearance_tuning = snapshot.appearance_tuning;
                core.refresh_runtime_palette_cache();
                let draft_id = core.brush_editor_draft.id.clone();
                if !core.brush_editor_draft.is_modified {
                    core.sync_brush_editor_draft_from_id(&draft_id);
                } else {
                    core.refresh_brush_previews();
                }
                core.save_preferences_best_effort();
                core.flush_preferences_sync();
                native_bridge::sync_dark_palette_colors(core.appearance_tuning.dark_brightness);
                native_bridge::bump_overlay_revision();
                native_bridge::bump_revision();
            } else {
                core.shortcut_conflict.clear();
                core.shortcut_offer = None;
            }
            core.active_dialog = DialogKind::None;
            core.sync_cpu_sampling_enabled();
            core.actions.on_dialog_cancelled(None);
            Ok(())
        })
    }

    // =========================================================================
    // Track B: Canvas Tool & Atomic Edit CLI Commands (11 Commands)
    // =========================================================================

    #[allow(clippy::too_many_arguments)]
    fn canvas_bucket_fill(
        &mut self,
        x: i64,
        y: i64,
        tolerance: i64,
        fill_gap: i64,
        antialias_level: i64,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let is_erase = core.prefs.brush_tools_eraser_mode;
            let color = if is_erase {
                0
            } else {
                core.prefs.primary_color
            };
            let swallow_mode = swallow_mode_from_pref(core.prefs.bucket_swallow_color_line_mode);
            let pattern = core.current_bucket_pattern();
            let texture_tag = bucket_texture_action_tag(core.prefs.bucket_texture);
            let filled = core.active_doc_mut().apply_bucket_fill_with_pattern(
                x as i32,
                y as i32,
                color,
                tolerance.clamp(0, 255) as i32,
                fill_gap.clamp(0, 64) as i32,
                antialias_level.clamp(0, 9) as i32,
                sample_all_layers,
                contiguous,
                swallow_color_line,
                swallow_mode,
                pattern,
                limit,
            );
            if filled {
                core.schedule_thumbnail_refresh();
            }
            core.actions.record_command(
                "misarin.canvas_bucket_fill",
                json!({
                    "x": x,
                    "y": y,
                    "tolerance": tolerance,
                    "fill_gap": fill_gap,
                    "antialias_level": antialias_level,
                    "sample_all_layers": sample_all_layers,
                    "contiguous": contiguous,
                    "swallow_color_line": swallow_color_line,
                    "texture": texture_tag,
                    "pattern_size": core.prefs.bucket_pattern_size,
                    "pattern_density": core.prefs.bucket_pattern_density as i64,
                    "erase": is_erase,
                }),
                Some(LayerTargetRef::Active),
                if is_erase {
                    "油漆桶擦除"
                } else {
                    "油漆桶填充"
                },
                format!("坐标 ({x}, {y}) · 容差 {tolerance}"),
                vec![
                    format!("位置: ({x}, {y})"),
                    format!("容差: {tolerance}, 间隙闭合: {fill_gap}, 抗锯齿: {antialias_level}"),
                ],
                false,
            );
            Ok(())
        })
    }

    fn canvas_magic_wand(
        &mut self,
        x: i64,
        y: i64,
        tolerance: i64,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let _ = core.active_doc_mut().apply_magic_wand(
                x as i32,
                y as i32,
                tolerance.clamp(0, 255) as i32,
                additive,
                limit,
            );
            core.actions.record_command(
                "misarin.canvas_magic_wand",
                json!({
                    "x": x,
                    "y": y,
                    "tolerance": tolerance,
                    "additive": additive,
                }),
                None,
                "魔棒选区",
                format!("坐标 ({x}, {y}) · 容差 {tolerance}"),
                vec![format!(
                    "位置: ({x}, {y}), 容差: {tolerance}, 累加: {additive}"
                )],
                false,
            );
            Ok(())
        })
    }

    fn canvas_eyedropper(&mut self, x: i64, y: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.sample_eyedropper_at_coords(x as i32, y as i32);
            core.actions.record_command(
                "misarin.canvas_eyedropper",
                json!({ "x": x, "y": y }),
                None,
                "吸管采色",
                format!("取样坐标 ({x}, {y})"),
                vec![format!("坐标: ({x}, {y})")],
                false,
            );
            Ok(())
        })
    }

    fn canvas_select_rect(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        ellipse: bool,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = doc.selection_mask.clone();
            doc.push_selection_undo(before, limit);
            doc.set_selection_rect(Point2::new(x1, y1), Point2::new(x2, y2), ellipse, additive);
            core.actions.record_command(
                "misarin.canvas_select_rect",
                json!({
                    "x1": x1,
                    "y1": y1,
                    "x2": x2,
                    "y2": y2,
                    "ellipse": ellipse,
                    "additive": additive,
                }),
                None,
                if ellipse {
                    "椭圆选区"
                } else {
                    "矩形选区"
                },
                format!("({x1:.0}, {y1:.0}) → ({x2:.0}, {y2:.0})"),
                vec![format!(
                    "区域: ({x1:.1}, {y1:.1}) → ({x2:.1}, {y2:.1}), 累加: {additive}"
                )],
                false,
            );
            Ok(())
        })
    }

    fn canvas_enclose_fill(&mut self, points_json: String) -> Result<(), CommandError> {
        let points = actions::parse_polygon_points_json(&points_json)
            .map_err(CommandError::invalid_params)?;
        self.with_core(true, |core| {
            let settings = core.prefs.enclose;
            if settings.mode == ModePref::Enclose && points.len() < 3 {
                return Err(CommandError::invalid_params("围住涂抹至少需要 3 个顶点"));
            }
            if points.is_empty() {
                return Err(CommandError::invalid_params("穿线涂抹至少需要 1 个采样点"));
            }
            core.execute_enclose_fill(&points, core.prefs.primary_color, settings, None);
            Ok(())
        })
    }

    fn canvas_select_polygon(
        &mut self,
        points_json: String,
        additive: bool,
    ) -> Result<(), CommandError> {
        let pts = actions::parse_polygon_points_json(&points_json)
            .map_err(CommandError::invalid_params)?;
        if pts.len() < 3 {
            return Err(CommandError::invalid_params("多边形选区至少需要 3 个顶点"));
        }
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = doc.selection_mask.clone();
            doc.push_selection_undo(before, limit);
            doc.set_selection_polygon(&pts, additive);
            core.actions.record_command(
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
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn canvas_draw_shape(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stroke_width: f64,
        shift_constrained: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let v_name = actions::shape_variant_name(&variant);
            let ok = core.apply_shape_with_brush(
                variant,
                filled,
                Point2::new(x1, y1),
                Point2::new(x2, y2),
                stroke_width.max(0.5),
                color,
                erase,
                shift_constrained,
                limit,
                0.0,
            );
            if ok {
                core.schedule_thumbnail_refresh();
            }
            core.actions.record_command(
                "misarin.canvas_draw_shape",
                json!({
                    "variant": v_name,
                    "filled": filled,
                    "x1": x1,
                    "y1": y1,
                    "x2": x2,
                    "y2": y2,
                    "stroke_width": stroke_width,
                    "shift_constrained": shift_constrained,
                }),
                Some(LayerTargetRef::Active),
                format!("绘制形状 ({v_name})"),
                format!("({x1:.0}, {y1:.0}) → ({x2:.0}, {y2:.0})"),
                vec![format!(
                    "类型: {v_name}, 填充: {filled}, 线宽: {stroke_width:.1} px"
                )],
                false,
            );
            Ok(())
        })
    }

    fn canvas_replay_stroke(
        &mut self,
        tool: CanvasTool,
        points_json: String,
        brush_size: f64,
        opacity: f64,
        erase: bool,
    ) -> Result<(), CommandError> {
        let pts = actions::parse_stroke_points_json(&points_json)
            .map_err(CommandError::invalid_params)?;
        if pts.is_empty() {
            return Ok(());
        }
        self.with_core(true, |core| {
            let color = core.prefs.primary_color;
            let hardness = core.effective_brush_preset().hardness;
            let meta = core.build_stroke_record_meta(&tool, true);
            core.replay_brush_stroke_with_meta(
                tool.clone(),
                &pts,
                Some(color),
                brush_size,
                opacity,
                erase,
                &meta,
            )
            .map_err(|e| CommandError::new("stroke_replay_failed", e))?;
            core.actions.record_brush_stroke_with_meta(
                &tool, pts, color, brush_size, opacity, hardness, erase, meta,
            );
            Ok(())
        })
    }

    fn select_relative_layer(&mut self, direction: String) -> Result<(), CommandError> {
        let target_ref = actions::parse_relative_direction(&direction).ok_or_else(|| {
            CommandError::invalid_params(format!(
                "无效的相对图层方向: {direction}（支持 up/down/top/bottom）"
            ))
        })?;
        self.with_core(false, |core| {
            let lid = actions::resolve_layer_id_for_playback(core.active_doc(), &target_ref)
                .ok_or_else(|| CommandError::new("not_found", "未找到目标图层"))?;
            {
                let doc = core.active_doc_mut();
                if doc.selected_layer_id != lid {
                    doc.selected_layer_id = lid;
                    doc.invalidate_tier_cache();
                }
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            core.actions.record_command(
                "misarin.select_relative_layer",
                json!({ "direction": direction }),
                Some(target_ref),
                "相对选择图层",
                format!("方向: {direction}"),
                vec![format!("方向: {direction}")],
                false,
            );
            Ok(())
        })
    }

    fn select_layer_by_name(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let target_ref = LayerTargetRef::ByName(name.clone());
            let lid = actions::resolve_layer_id_for_playback(core.active_doc(), &target_ref)
                .ok_or_else(|| {
                    CommandError::new("not_found", format!("未找到名为 \"{name}\" 的图层"))
                })?;
            {
                let doc = core.active_doc_mut();
                if doc.selected_layer_id != lid {
                    doc.selected_layer_id = lid;
                    doc.invalidate_tier_cache();
                }
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            core.actions.record_command(
                "misarin.select_layer_by_name",
                json!({ "name": name }),
                Some(target_ref),
                "按名称选择图层",
                format!("图层 \"{name}\""),
                vec![format!("图层名: {name}")],
                false,
            );
            Ok(())
        })
    }

    fn apply_filter_direct(
        &mut self,
        kind: FilterKind,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.apply_filter_direct_sync(kind.clone(), p1, p2, p3, int_param)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            let (title, summary, details) =
                actions::describe_filter_step(&kind, p1, p2, p3, int_param);
            core.actions.record_command(
                "misarin.apply_filter_direct",
                json!({
                    "kind": actions::filter_kind_name(&kind),
                    "p1": p1,
                    "p2": p2,
                    "p3": p3,
                    "int_param": int_param,
                }),
                Some(LayerTargetRef::Active),
                title,
                summary,
                details,
                kind != FilterKind::Invert,
            );
            Ok(())
        })
    }

    fn apply_free_transform_direct(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.apply_free_transform_direct_sync(
                translate_x,
                translate_y,
                scale_x,
                scale_y,
                rotation_deg,
            )
            .map_err(|e| CommandError::new("transform_failed", e))?;
            core.actions.record_command(
                "misarin.apply_free_transform_direct",
                json!({
                    "translate_x": translate_x,
                    "translate_y": translate_y,
                    "scale_x": scale_x,
                    "scale_y": scale_y,
                    "rotation_deg": rotation_deg,
                }),
                Some(LayerTargetRef::Active),
                "自由变换",
                format!(
                    "缩放 {:.0}%×{:.0}%, 旋转 {:.1}°",
                    scale_x * 100.0,
                    scale_y * 100.0,
                    rotation_deg
                ),
                vec![
                    format!("平移: ({translate_x:.1}, {translate_y:.1})"),
                    format!("缩放: ({scale_x:.2}, {scale_y:.2})"),
                    format!("旋转: {rotation_deg:.1}°"),
                ],
                true,
            );
            Ok(())
        })
    }

    // =========================================================================
    // Photoshop-Style Actions, Recording, Playback, Scripting & Batch (44 Commands)
    // =========================================================================

    fn open_actions_panel(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.open_panel();
            Ok(())
        })
    }

    fn select_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .select_set(&set_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn select_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .select_action(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn select_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .select_step(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn toggle_action_set_expanded(&mut self, set_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_set_expanded(&set_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn toggle_action_expanded(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_action_expanded(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn toggle_action_step_expanded(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_step_expanded(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn create_action_set(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.actions.create_set(&name);
            if core.active_dialog == DialogKind::NewActionSet {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    fn rename_action_set(&mut self, set_id: String, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .rename_set(&set_id, &name)
                .map_err(CommandError::invalid_params)
        })
    }

    fn delete_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .delete_set(&set_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn duplicate_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .duplicate_set(&set_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn create_action(
        &mut self,
        set_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
        start_recording: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.validate_action_shortcut(&shortcut, "")?;
            core.actions
                .create_action(&set_id, &name, &shortcut, color, start_recording)
                .map(|_| ())
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::NewAction {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    fn update_action_options(
        &mut self,
        action_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.validate_action_shortcut(&shortcut, &action_id)?;
            core.actions
                .update_action_options(&action_id, &name, &shortcut, color)
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::ActionOptions {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    fn delete_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .delete_action(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn duplicate_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .duplicate_action(&action_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn toggle_action_enabled(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_action_enabled(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn toggle_action_modal_control(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_action_modal_control(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn toggle_action_step_enabled(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_step_enabled(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn toggle_action_step_modal_control(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_step_modal_control(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn delete_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .delete_step(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn duplicate_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .duplicate_step(&action_id, &step_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn reorder_action_step(
        &mut self,
        action_id: String,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .reorder_step(&action_id, from_index, to_index)
                .map_err(CommandError::invalid_params)
        })
    }

    fn start_action_recording(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .start_recording(&action_id)
                .map_err(|e| CommandError::new("not_found", e))?;
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    fn stop_action_recording(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.stop_recording();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    fn set_allow_tool_recording(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.set_allow_tool_recording(enabled);
            Ok(())
        })
    }

    fn set_actions_button_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.set_button_mode(enabled);
            Ok(())
        })
    }

    fn set_action_playback_options(
        &mut self,
        mode: ActionPlaybackMode,
        pause_seconds: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.set_playback_options(mode, pause_seconds);
            if core.active_dialog == DialogKind::ActionPlaybackOptions {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    fn play_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            actions::start_action_playback(core, &action_id, None)
        })
    }

    fn play_action_from_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            actions::start_action_playback(core, &action_id, Some(&step_id))
        })
    }

    fn play_selected_action(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let action_id = core.actions.selected_action_id.clone();
            if action_id.is_empty() {
                return Err(CommandError::new("not_found", "请先选择一个动作"));
            }
            let step_id = core.actions.selected_step_id.clone();
            let start_step = (!step_id.is_empty()).then_some(step_id.as_str());
            actions::start_action_playback(core, &action_id, start_step)
        })
    }

    fn stop_action_playback(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_dialog == DialogKind::ActionStopPrompt {
                core.active_dialog = DialogKind::None;
            }
            core.actions.stop_playback();
            Ok(())
        })
    }

    fn continue_action_after_stop(&mut self) -> Result<(), CommandError> {
        self.with_core(true, actions::continue_action_after_stop)
    }

    fn abort_action_at_stop(&mut self) -> Result<(), CommandError> {
        self.with_core(true, actions::abort_action_at_stop)
    }

    fn insert_action_stop(
        &mut self,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .insert_stop_step(message, allow_continue)
                .map(|_| ())
                .map_err(|e| CommandError::new("insert_failed", e))?;
            if core.active_dialog == DialogKind::InsertActionStop {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    fn insert_action_menu_item(
        &mut self,
        command_id: String,
        label: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .insert_menu_item_step(command_id, label)
                .map(|_| ())
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::InsertActionMenuItem {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    fn insert_action_script(&mut self, title: String, code: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .insert_script_step(title, code)
                .map(|_| ())
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::InsertActionScript {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    fn update_action_step_stop(
        &mut self,
        action_id: String,
        step_id: String,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .update_step_stop(&action_id, &step_id, message, allow_continue)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn update_action_step_script(
        &mut self,
        action_id: String,
        step_id: String,
        title: String,
        code: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .update_step_script(&action_id, &step_id, title, code)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    fn import_actions_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = file_io::read_bytes(&path)?;
            let ext = file_io::extension_lower(&path);
            let display = file_io::display_name(&path);
            let count = core
                .actions
                .import_bytes(&bytes, &ext, Some(&display))
                .map_err(|e| CommandError::new("action_import_failed", e))?;
            core.status_notice = format!("已导入动作文件 ({count} 组): {display}");
            Ok(())
        })
    }

    fn export_action_set(
        &mut self,
        set_id: String,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let (set_name, bytes) = core
                .actions
                .export_set_bytes(&set_id)
                .map_err(|e| CommandError::new("action_export_failed", e))?;
            let target = file_io::normalize_download_ext(&output_path, "mra");
            let display = file_io::write_bytes(&target, &bytes)?;
            core.actions.status_message = format!("已导出动作组「{set_name}」: {display}");
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    fn reset_default_actions(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.reset_default_actions();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    fn clear_all_actions(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.clear_all_actions();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn run_batch_action(
        &mut self,
        set_id: String,
        action_id: String,
        source_kind: BatchSourceKind,
        source_folder: String,
        include_subfolders: bool,
        dest_kind: BatchDestinationKind,
        dest_folder: String,
        export_format: BitmapExportFormat,
        file_prefix: String,
        file_suffix: String,
        stop_on_error: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            actions::start_batch_action(
                core,
                set_id,
                action_id,
                source_kind,
                source_folder,
                include_subfolders,
                dest_kind,
                dest_folder,
                export_format,
                file_prefix,
                file_suffix,
                stop_on_error,
            )
        })
    }

    fn cancel_batch_action(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.cancel_batch();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    // =========================================================================
    // External Plugins Runtime & Declarative Plugin UI
    // =========================================================================

    fn refresh_plugins(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins.refresh();
            core.reload_3d_plugin_hosts();
            core.plugins.last_notice = "已刷新插件列表".to_string();
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    fn refresh_plugin_store(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_plugins {
                return Ok(());
            }
            core.plugins.refresh_store();
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    fn install_store_plugin(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins
                .install_store_plugin(&plugin_id)
                .map_err(|e| CommandError::new("plugin_store_install_failed", e))?;
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    fn set_plugin_enabled(&mut self, plugin_id: String, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let was_disabled = core
                .plugins
                .set_enabled(&plugin_id, enabled)
                .map_err(|e| CommandError::new("plugin_error", e))?;
            if was_disabled || !enabled {
                core.cleanup_disabled_plugin(&plugin_id);
            }
            let synced = core.sync_brush_pack_plugins();
            let synced_pal = core.sync_palette_pack_plugins();
            if synced == 0 && synced_pal == 0 {
                core.status_notice = core.plugins.last_notice.clone();
            }
            Ok(())
        })
    }

    fn install_plugin_from_path(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _id = core
                .plugins
                .install_from_path(&path)
                .map_err(|e| CommandError::new("plugin_install_failed", e))?;
            core.reload_3d_plugin_hosts();
            let imported = core.sync_brush_pack_plugins();
            let imported_pal = core.sync_palette_pack_plugins();
            if imported == 0 && imported_pal == 0 {
                core.status_notice = core.plugins.last_notice.clone();
            }
            Ok(())
        })
    }

    fn uninstall_plugin(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cleanup_disabled_plugin(&plugin_id);
            core.plugins
                .uninstall(&plugin_id)
                .map_err(|e| CommandError::new("plugin_uninstall_failed", e))?;
            core.reload_3d_plugin_hosts();
            core.sync_brush_pack_plugins();
            core.sync_palette_pack_plugins();
            core.status_notice = core.plugins.last_notice.clone();
            Ok(())
        })
    }

    fn open_plugin_detail(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins
                .open_detail(&plugin_id)
                .map_err(|e| CommandError::new("plugin_detail_open_failed", e))
        })
    }

    fn refresh_plugin_detail(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.plugins.refresh_detail();
            Ok(())
        })
    }

    fn select_plugin_detail_media(&mut self, index: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.plugins.select_detail_media(index);
            Ok(())
        })
    }

    fn toggle_plugin_detail_gif_playing(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.plugins.toggle_detail_gif_playing();
            Ok(())
        })
    }

    fn plugin_detail_tick_gif(&mut self, dt_ms: i64) -> Result<(), CommandError> {
        let advanced = {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let changed = guard.plugins.tick_detail_gif(dt_ms);
            if changed {
                self.state = guard.build_protocol_state_reusing(
                    Some(&mut self.state),
                    &mut self.synced_fonts_revision,
                    &mut self.synced_actions_fp,
                );
                Self::apply_runtime_log_state_fields(
                    &mut self.state,
                    self.runtime_log_revision,
                    &self.runtime_log_notice,
                );
            }
            changed
        };
        if !advanced {
            self.last_wake_quiet = true;
        }
        Ok(())
    }

    fn open_external_url(&mut self, url: String) -> Result<(), CommandError> {
        let trimmed = url.trim();
        if !trimmed.starts_with("https://") {
            return Err(CommandError::new(
                "invalid_external_url",
                "仅允许打开 https:// 安全链接",
            ));
        }
        #[cfg(target_family = "wasm")]
        {
            if crate::web_plugin_bridge::open_external_url(trimmed) {
                Ok(())
            } else {
                Err(CommandError::new(
                    "open_external_url_failed",
                    "无法在浏览器中打开链接",
                ))
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            bern::platform::open_https(trimmed)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_brush_to_plugin_repo(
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
        self.with_core(false, |core| {
            core.upload_brush_to_plugin_repo(
                id,
                name,
                author,
                version,
                description,
                source_path,
                use_selected_brush,
                repo_or_output_dir,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_palette_to_plugin_repo(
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
        self.with_core(false, |core| {
            core.upload_palette_to_plugin_repo(
                id,
                name,
                author,
                version,
                description,
                source_path,
                use_active_palette,
                repo_or_output_dir,
            )
        })
    }

    fn invoke_plugin_menu(
        &mut self,
        plugin_id: String,
        action_id: String,
        payload_json: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_plugins {
                return Ok(());
            }
            let payload = if payload_json.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str::<Value>(&payload_json).unwrap_or_else(|_| json!({}))
            };
            core.plugins
                .invoke_hook(
                    &plugin_id,
                    "onMenuAction",
                    vec![Value::String(action_id), payload],
                )
                .map_err(|e| CommandError::new("plugin_exec_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn plugin_open_floating_card(
        &mut self,
        plugin_id: String,
        card_id: String,
        title: String,
        subtitle: String,
        width: f64,
        height: f64,
        viewport_id: String,
        show_zoom_slider: bool,
        zoom: f64,
        zoom_min: f64,
        zoom_max: f64,
        show_six_view_labels: bool,
        actions_json: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let cid = if card_id.trim().is_empty() {
                let seq = core.next_card_seq;
                core.next_card_seq = core.next_card_seq.wrapping_add(1);
                format!("{plugin_id}_card_{seq}")
            } else {
                card_id.trim().to_string()
            };
            let actions = parse_floating_card_actions_json(&actions_json);
            let z = core.next_card_z_order;
            core.next_card_z_order += 1;
            let min_z = zoom_min.max(0.05);
            let max_z = zoom_max.max(min_z);
            let clamped_zoom = zoom.clamp(min_z, max_z);

            if let Some(existing) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                existing.plugin_id = plugin_id;
                existing.title = title;
                existing.subtitle = subtitle;
                existing.width = width.clamp(180.0, 1600.0);
                existing.height = height.clamp(160.0, 1400.0);
                existing.z_order = z;
                existing.viewport_id = viewport_id;
                existing.show_zoom_slider = show_zoom_slider;
                existing.zoom = clamped_zoom;
                existing.zoom_min = min_z;
                existing.zoom_max = max_z;
                existing.show_six_view_labels = show_six_view_labels;
                existing.actions = actions;
            } else {
                let cascade = (core.floating_cards.len() % 8) as f64 * 28.0;
                core.floating_cards.push(FloatingCardState {
                    id: cid.clone(),
                    plugin_id,
                    title,
                    subtitle,
                    x: 28.0 + cascade,
                    y: 28.0 + cascade,
                    width: width.clamp(180.0, 1600.0),
                    height: height.clamp(160.0, 1400.0),
                    z_order: z,
                    viewport_id,
                    viewport_revision: 0,
                    viewport_url: mem_images::blank_placeholder(),
                    show_zoom_slider,
                    zoom: clamped_zoom,
                    zoom_min: min_z,
                    zoom_max: max_z,
                    show_six_view_labels,
                    actions,
                });
            }
            crate::core_state::open_floating_card_window(&cid);
            Ok(())
        })
    }

    fn plugin_update_floating_card(
        &mut self,
        card_id: String,
        title: String,
        subtitle: String,
        zoom: f64,
        show_six_view_labels: bool,
        actions_json: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == card_id) else {
                return Err(CommandError::new("not_found", "未找到悬浮卡片"));
            };
            if !title.is_empty() {
                card.title = title;
            }
            card.subtitle = subtitle;
            if zoom.is_finite() && zoom > 0.0 {
                card.zoom = zoom.clamp(card.zoom_min.max(0.05), card.zoom_max.max(0.05));
            }
            card.show_six_view_labels = show_six_view_labels;
            if !actions_json.trim().is_empty() {
                card.actions = parse_floating_card_actions_json(&actions_json);
            }
            Ok(())
        })
    }

    fn plugin_close_floating_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.close_floating_card(&card_id);
            Ok(())
        })
    }

    fn plugin_focus_floating_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.focus_floating_card(&card_id);
            Ok(())
        })
    }

    fn plugin_move_floating_card(
        &mut self,
        card_id: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.move_floating_card(&card_id, dx, dy);
            Ok(())
        })
    }

    fn plugin_set_floating_card_zoom(
        &mut self,
        card_id: String,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_floating_card_zoom(&card_id, zoom);
            Ok(())
        })
    }

    fn plugin_card_action(
        &mut self,
        card_id: String,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some(plugin_id) = core
                .floating_cards
                .iter()
                .find(|c| c.id == card_id)
                .map(|c| c.plugin_id.clone())
            else {
                if action_id == "close" {
                    crate::core_state::close_floating_card_window(&card_id);
                    return Ok(());
                }
                return Err(CommandError::new("not_found", "未找到悬浮卡片"));
            };
            if action_id == "close" && !core.plugins.is_enabled(&plugin_id) {
                core.close_floating_card(&card_id);
                return Ok(());
            }
            let hook_res = core.plugins.invoke_hook(
                &plugin_id,
                "onCardAction",
                vec![
                    Value::String(card_id.clone()),
                    Value::String(action_id.clone()),
                    json!({}),
                ],
            );
            if action_id == "close" {
                if core.floating_cards.iter().any(|c| c.id == card_id) {
                    core.close_floating_card(&card_id);
                } else {
                    crate::core_state::close_floating_card_window(&card_id);
                }
                return Ok(());
            }
            hook_res.map_err(|e| CommandError::new("plugin_exec_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn plugin_open_modal(
        &mut self,
        plugin_id: String,
        modal_id: String,
        title: String,
        description: String,
        viewport_id: String,
        fields_json: String,
        primary_action_id: String,
        primary_action_label: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let vp_rev = if viewport_id.trim().is_empty() {
                0
            } else {
                native_bridge::viewport3d_revision(&viewport_id) as i64
            };
            core.plugin_modal = PluginModalState {
                active: true,
                plugin_id,
                modal_id,
                title,
                description,
                viewport_id,
                viewport_revision: vp_rev,
                viewport_url: mem_images::blank_placeholder(),
                fields: parse_plugin_modal_fields_json(&fields_json),
                primary_action_id,
                primary_action_label,
            };
            core.active_dialog = DialogKind::PluginModal;
            Ok(())
        })
    }

    fn plugin_modal_set_field(
        &mut self,
        field_id: String,
        value_text: String,
        value_num: f64,
        value_bool: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(field) = core
                .plugin_modal
                .fields
                .iter_mut()
                .find(|f| f.id == field_id)
            {
                field.value_text = value_text;
                if value_num.is_finite() {
                    field.value_num =
                        value_num.clamp(field.min_num, field.max_num.max(field.min_num));
                }
                field.value_bool = value_bool;
            }
            Ok(())
        })
    }

    fn plugin_modal_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.plugin_modal.active {
                return Err(CommandError::new("invalid_state", "当前无打开的插件弹窗"));
            }
            if action_id == "close" {
                core.plugin_modal = default_plugin_modal_state();
                if core.active_dialog == DialogKind::PluginModal {
                    core.active_dialog = DialogKind::None;
                }
                return Ok(());
            }
            let plugin_id = core.plugin_modal.plugin_id.clone();
            let modal_id = core.plugin_modal.modal_id.clone();
            let mut fields_map = serde_json::Map::new();
            for f in &core.plugin_modal.fields {
                fields_map.insert(
                    f.id.clone(),
                    json!({
                        "text": f.value_text,
                        "num": f.value_num,
                        "bool": f.value_bool,
                    }),
                );
            }
            core.plugins
                .invoke_hook(
                    &plugin_id,
                    "onModalAction",
                    vec![
                        Value::String(modal_id),
                        Value::String(action_id),
                        json!({ "fields": fields_map }),
                    ],
                )
                .map_err(|e| CommandError::new("plugin_exec_failed", e))
        })
    }

    // =========================================================================
    // Host 3D High-Performance Primitives
    // =========================================================================

    fn host3d_open_bedrock_card(
        &mut self,
        model_kind: BedrockModelKind,
        import_json_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let card_id = core
                .open_bedrock_floating_card(model_kind, &import_json_path)
                .map_err(|e| CommandError::new("host3d_open_failed", e))?;
            core.status_notice = format!("已打开 3D 参考模型卡片 ({card_id})");
            Ok(())
        })
    }

    fn host3d_bedrock_card_refresh_texture(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_cached_skin = None;
            if card_id.trim().is_empty() {
                let ids: Vec<String> = core.bedrock_scenes.keys().cloned().collect();
                for id in ids {
                    core.schedule_bedrock_card_render(&id);
                }
            } else {
                if !core.bedrock_scenes.contains_key(&card_id) {
                    return Err(CommandError::new("not_found", "未找到目标 3D 卡片"));
                }
                core.schedule_bedrock_card_render(&card_id);
            }
            core.status_notice = "已刷新 3D 皮肤贴图".to_string();
            Ok(())
        })
    }

    fn host3d_bedrock_card_reset_camera(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let vp = format!("bedrock:card:{card_id}");
            if !core.host3d_viewport_reset(&vp) {
                return Err(CommandError::new("not_found", "未找到目标 3D 卡片"));
            }
            Ok(())
        })
    }

    fn host3d_bedrock_card_toggle_six_view(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some((model_kind, next_mode)) =
                core.bedrock_scenes.get_mut(&card_id).map(|scene| {
                    if scene.model_kind != BedrockModelKind::Cube {
                        scene.view_mode = match scene.view_mode {
                            BedrockViewMode::SixView => BedrockViewMode::Single,
                            _ => BedrockViewMode::SixView,
                        };
                    }
                    (scene.model_kind.clone(), scene.view_mode.clone())
                })
            else {
                return Err(CommandError::new("not_found", "未找到目标 3D 卡片"));
            };
            if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.show_six_view_labels = next_mode == BedrockViewMode::SixView;
                card.actions = build_bedrock_card_actions(&model_kind, &next_mode);
            }
            core.schedule_bedrock_card_render(&card_id);
            Ok(())
        })
    }

    fn host3d_bedrock_card_open_actions(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_bedrock_actions_modal(&card_id)
                .map_err(|e| CommandError::new("host3d_actions_failed", e))
        })
    }

    fn host3d_bedrock_actions_set_filter(
        &mut self,
        search: String,
        category: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_actions_state.search = search;
            core.bedrock_actions_state.category = if category.trim().is_empty() {
                "all".to_string()
            } else {
                category
            };
            core.rebuild_filtered_bedrock_animations();
            Ok(())
        })
    }

    fn host3d_bedrock_actions_select(
        &mut self,
        animation_name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let is_dynamic = core
                .bedrock_state
                .animations
                .iter()
                .find(|a| a.name == animation_name)
                .is_some_and(|a| a.is_dynamic);
            core.bedrock_actions_state.selected_animation = animation_name.clone();
            core.bedrock_actions_anim_time_sec = 0.0;
            let card_id = core.bedrock_actions_state.card_id.clone();
            if let Some(scene) = core.bedrock_scenes.get_mut(&card_id) {
                scene.animation_name = animation_name.clone();
                scene.anim_time_sec = 0.0;
                scene.playing = is_dynamic && !animation_name.trim().is_empty();
                if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == card_id) {
                    card.subtitle = if animation_name.trim().is_empty() {
                        "无动作".to_string()
                    } else {
                        animation_name.clone()
                    };
                }
                core.schedule_bedrock_card_render(&card_id);
            }
            core.bedrock_state.active_animation = animation_name;
            core.bedrock_state.anim_time_sec = 0.0;
            core.bedrock_state.playing = is_dynamic;
            core.schedule_bedrock_actions_render();
            Ok(())
        })
    }

    fn host3d_bedrock_card_open_bake(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.sync_bedrock_bake_from_card(&card_id);
            core.active_dialog = DialogKind::BedrockBake;
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    fn host3d_bedrock_bake_step_time(&mut self, delta_sec: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let delta = if delta_sec.is_finite() {
                delta_sec
            } else {
                0.0
            };
            if core.bedrock_state.bake.animate_time {
                // Advance 24h daylight cycle (~2.0 hours per second of real time)
                core.bedrock_state.bake.time_hours =
                    (core.bedrock_state.bake.time_hours + delta * 2.0).rem_euclid(24.0);
            } else if !core.bedrock_state.active_animation.trim().is_empty() {
                core.bedrock_state.anim_time_sec =
                    (core.bedrock_state.anim_time_sec + delta).max(0.0);
            }
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    fn host3d_bedrock_bake_insert_to_canvas(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_bedrock_bake_insert_to_canvas()
                .map_err(|e| CommandError::new("bedrock_bake_failed", e))
        })
    }

    fn host3d_viewport_orbit(
        &mut self,
        viewport_id: String,
        dyaw_deg: f64,
        dpitch_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_orbit(&viewport_id, dyaw_deg, dpitch_deg);
            Ok(())
        })
    }

    fn host3d_viewport_pan(
        &mut self,
        viewport_id: String,
        dx_norm: f64,
        dy_norm: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_pan(&viewport_id, dx_norm, dy_norm);
            Ok(())
        })
    }

    fn host3d_viewport_roll(
        &mut self,
        viewport_id: String,
        droll_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_roll(&viewport_id, droll_deg);
            Ok(())
        })
    }

    fn host3d_viewport_zoom(
        &mut self,
        viewport_id: String,
        factor: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_zoom(&viewport_id, factor);
            Ok(())
        })
    }

    fn host3d_viewport_reset(&mut self, viewport_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_reset(&viewport_id);
            Ok(())
        })
    }

    fn host3d_open_cube3d_modal(&mut self) -> Result<(), CommandError> {
        self.open_dialog(DialogKind::Cube3dText)?;
        self.with_core(false, |core| {
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_output_size(&mut self, width: i64, height: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.output_width = width.clamp(64, 4096);
            core.cube3d_state.output_height = height.clamp(64, 4096);
            Ok(())
        })
    }

    fn cube3d_set_fov(&mut self, fov_deg: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let clamped = if fov_deg.is_finite() {
                fov_deg.clamp(0.0, 120.0)
            } else {
                35.0
            };
            core.cube3d_state.fov_deg = clamped;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn cube3d_set_export_format(&mut self, format: CubeExportFormat) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.suggested_export_name = Cube3dHost::suggested_export_name(&format);
            core.cube3d_state.export_format = format;
            Ok(())
        })
    }

    fn cube3d_set_active_face_texture_path(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let face = core.cube3d_state.active_face.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            let mut slot = get_face_slot(obj, &face);
            slot.texture_path = path.trim().to_string();
            if !slot.texture_path.is_empty() {
                slot.mode = CubeMaterialMode::Texture;
            }
            apply_face_slot(obj, face, slot.clone());
            core.cube3d_state.active_face_slot = slot;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    fn host3d_open_anime_pose_card(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_anime_pose_floating_card()
                .map(|_| ())
                .map_err(|e| CommandError::new("anime_pose_open_failed", e))
        })
    }

    fn host3d_open_anime_pose_studio(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_anime_pose_studio_modal(None)
                .map_err(|e| CommandError::new("anime_pose_studio_failed", e))
        })
    }

    fn host3d_anime_pose_card_open_studio(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_anime_pose_studio_modal(Some(&card_id))
                .map_err(|e| CommandError::new("anime_pose_studio_failed", e))
        })
    }

    fn host3d_anime_pose_card_next_pose(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_card_next_pose(&card_id);
            Ok(())
        })
    }

    fn host3d_anime_pose_card_reset_camera(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_card_reset_camera(&card_id);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_pose(&mut self, pose_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_pose(&pose_id);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_hand_preset(
        &mut self,
        side: String,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_hand_preset(&side, &preset_id);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_hand_fingers(
        &mut self,
        side: String,
        thumb_curl: f64,
        index_curl: f64,
        middle_curl: f64,
        ring_curl: f64,
        pinky_curl: f64,
        spread: f64,
        thumb_oppose: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_hand_fingers(
                &side,
                thumb_curl,
                index_curl,
                middle_curl,
                ring_curl,
                pinky_curl,
                spread,
                thumb_oppose,
            );
            Ok(())
        })
    }

    fn host3d_anime_pose_set_bust_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_bust_preset(&preset_id);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_bust_params(
        &mut self,
        bust_size: f64,
        bust_gravity: f64,
        bust_cleavage: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_bust_params(bust_size, bust_gravity, bust_cleavage);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_body_morph(
        &mut self,
        morph_id: String,
        value: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_body_morph(&morph_id, value);
            Ok(())
        })
    }

    fn host3d_anime_pose_reset_body_shape(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_reset_body_shape();
            Ok(())
        })
    }

    fn host3d_anime_pose_set_camera_preset(
        &mut self,
        preset: AnimePoseCameraPreset,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_camera_preset(preset);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_lighting_preset(
        &mut self,
        preset: AnimePoseLightingPreset,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_lighting_preset(preset);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_render_mode(
        &mut self,
        mode: AnimePoseRenderMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_state.render_mode = mode;
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    fn host3d_anime_pose_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let st = &mut core.anime_pose_state;
            if notan_threshold.is_finite() {
                st.notan_threshold =
                    crate::anime_pose_host::round_slider_2dp(notan_threshold.clamp(0.05, 0.95));
            }
            if line_width.is_finite() {
                st.line_width = crate::anime_pose_host::round_deg_1dp(line_width.clamp(0.5, 4.0));
            }
            if line_threshold_deg.is_finite() {
                st.line_threshold_deg =
                    crate::anime_pose_host::round_deg_1dp(line_threshold_deg.clamp(2.0, 45.0));
            }
            st.line_shade = line_shade;
            st.toon_steps = toon_steps.clamp(2, 3);
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    fn host3d_anime_pose_set_studio_params(
        &mut self,
        sun_time_hours: f64,
        sun_azimuth_offset_deg: f64,
        light_azimuth_deg: f64,
        light_elevation_deg: f64,
        follow_camera_light: bool,
        ambient_strength: f64,
        rim_strength: f64,
        cel_threshold: f64,
        fov_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let st = &mut core.anime_pose_state;
            if sun_time_hours.is_finite() {
                st.sun_time_hours = sun_time_hours.clamp(5.0, 20.0);
                st.sun_time_label =
                    crate::anime_pose_host::format_sun_time_label(st.sun_time_hours);
            }
            if sun_azimuth_offset_deg.is_finite() {
                st.sun_azimuth_offset_deg = sun_azimuth_offset_deg.clamp(-180.0, 180.0);
            }
            if light_azimuth_deg.is_finite() {
                st.light_azimuth_deg = light_azimuth_deg.clamp(-180.0, 180.0);
            }
            if light_elevation_deg.is_finite() {
                st.light_elevation_deg = light_elevation_deg.clamp(-45.0, 86.0);
            }
            st.follow_camera_light = follow_camera_light;
            if ambient_strength.is_finite() {
                st.ambient_strength = ambient_strength.clamp(0.0, 1.0);
            }
            if rim_strength.is_finite() {
                st.rim_strength = rim_strength.clamp(0.0, 1.4);
            }
            if cel_threshold.is_finite() {
                st.cel_threshold = cel_threshold.clamp(-0.5, 0.5);
            }
            if fov_deg.is_finite() {
                st.fov_deg = fov_deg.clamp(18.0, 80.0);
            }
            let active_cid = st.active_card_id.clone();
            let fov_val = st.fov_deg;
            if let Some(scene) = core.anime_pose_scenes.get_mut(&active_cid) {
                scene.fov_deg = fov_val;
            }
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    fn host3d_anime_pose_set_display_flags(
        &mut self,
        anime_correct_enabled: bool,
        anime_correct_strength: f64,
        show_outline: bool,
        outline_width: f64,
        show_face_guides: bool,
        show_body_guides: bool,
        show_texture: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let st = &mut core.anime_pose_state;
            st.anime_correct_enabled = anime_correct_enabled;
            if anime_correct_strength.is_finite() {
                st.anime_correct_strength = anime_correct_strength.clamp(0.0, 1.5);
            }
            st.show_outline = show_outline;
            if outline_width.is_finite() {
                st.outline_width = outline_width.clamp(0.0, 4.0);
            }
            st.show_face_guides = show_face_guides;
            st.show_body_guides = show_body_guides;
            st.show_texture = show_texture;
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    fn host3d_anime_pose_set_bake_options(
        &mut self,
        transparent_bg: bool,
        resolution: AnimePoseBakeResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_state.bake_transparent_bg = transparent_bg;
            core.anime_pose_state.bake_resolution = resolution;
            Ok(())
        })
    }

    fn host3d_anime_pose_bake_insert_to_canvas(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.anime_pose_bake_insert_to_canvas()
                .map_err(|e| CommandError::new("anime_pose_bake_failed", e))
        })
    }

    fn host3d_anime_pose_export_png(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_export_png(&path)
                .map_err(|e| CommandError::new("anime_pose_export_failed", e))
        })
    }

    fn host3d_anime_pose_set_gizmo_options(
        &mut self,
        show_gizmo: bool,
        pin_feet: bool,
        symmetry_mode: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_gizmo_options(show_gizmo, pin_feet, symmetry_mode);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_camera_pan_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_camera_pan_mode(enabled);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_camera_roll(&mut self, roll_deg: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_camera_roll(roll_deg);
            Ok(())
        })
    }

    fn host3d_anime_pose_select_bone(&mut self, bone_index: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_select_bone(bone_index);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_selected_bone_axis(
        &mut self,
        axis: i64,
        deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_selected_bone_axis(axis, deg);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_selected_limb_pole(
        &mut self,
        pole_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_selected_limb_pole(pole_deg);
            Ok(())
        })
    }

    fn host3d_anime_pose_undo(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_undo();
            Ok(())
        })
    }

    fn host3d_anime_pose_redo(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_redo();
            Ok(())
        })
    }

    fn host3d_anime_pose_look_at_camera(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_look_at_camera();
            Ok(())
        })
    }

    fn host3d_anime_pose_flip_horizontal(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_flip_horizontal();
            Ok(())
        })
    }

    fn host3d_anime_pose_mirror_side(&mut self, left_to_right: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_mirror_side(left_to_right);
            Ok(())
        })
    }

    fn host3d_anime_pose_reset_part(&mut self, part: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_reset_part(&part);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_macro_contrapposto(&mut self, val: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_macro_contrapposto(val);
            Ok(())
        })
    }

    fn host3d_anime_pose_set_macro_torso_arch(&mut self, val: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_macro_torso_arch(val);
            Ok(())
        })
    }

    fn host3d_anime_pose_save_custom_pose(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_save_custom_pose(&name)
                .map_err(|e| CommandError::new("anime_pose_save_custom_failed", e))
        })
    }

    fn host3d_anime_pose_apply_custom_pose(&mut self, id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_apply_custom_pose(&id)
                .map_err(|e| CommandError::new("anime_pose_apply_custom_failed", e))
        })
    }

    fn host3d_anime_pose_delete_custom_pose(&mut self, id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_delete_custom_pose(&id)
                .map_err(|e| CommandError::new("anime_pose_delete_custom_failed", e))
        })
    }

    fn host3d_anime_pose_download_pose_model(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_download_pose_model()
                .map_err(|e| CommandError::new("anime_pose_download_model_failed", e))
        })
    }

    fn host3d_anime_pose_import_pose_model(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_import_pose_model(&path)
                .map_err(|e| CommandError::new("anime_pose_import_model_failed", e))
        })
    }

    fn host3d_anime_pose_fit_photo_path(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_fit_photo_path(&path)
                .map_err(|e| CommandError::new("anime_pose_fit_photo_failed", e))
        })
    }

    fn host3d_anime_pose_fit_photo_clipboard(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_fit_photo_clipboard()
                .map_err(|e| CommandError::new("anime_pose_fit_photo_failed", e))
        })
    }

    fn host3d_anime_pose_set_photo_options(
        &mut self,
        align_camera: bool,
        show_ref_overlay: bool,
        ref_overlay_opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_photo_options(align_camera, show_ref_overlay, ref_overlay_opacity);
            Ok(())
        })
    }

    fn host3d_anime_pose_clear_ref_image(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_clear_ref_image();
            Ok(())
        })
    }

    fn host3d_anime_pose_apply_to_scene3d(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.anime_pose_apply_to_scene3d()
                .map_err(|e| CommandError::new("anime_pose_apply_scene3d_failed", e))
        })
    }

    // =========================================================================
    // HandRef 3D Hands, Photo Pose & Garment Cloth Host Primitives
    // =========================================================================

    fn host3d_open_handref_studio(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_handref_studio(None)
                .map_err(|e| CommandError::new("handref_open_studio_failed", e))
        })
    }

    fn host3d_open_handref_card(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_handref_floating_card(None)
                .map(|_| ())
                .map_err(|e| CommandError::new("handref_open_card_failed", e))
        })
    }

    fn host3d_handref_open_studio(&mut self, subject: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let subj = if subject.trim().is_empty() {
                None
            } else {
                Some(subject.as_str())
            };
            core.open_handref_studio(subj)
                .map_err(|e| CommandError::new("handref_open_studio_failed", e))
        })
    }

    fn host3d_handref_open_card(&mut self, subject: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let subj = if subject.trim().is_empty() {
                None
            } else {
                Some(subject.as_str())
            };
            core.open_handref_floating_card(subj)
                .map(|_| ())
                .map_err(|e| CommandError::new("handref_open_card_failed", e))
        })
    }

    fn host3d_handref_select_torso_joint(&mut self, joint_index: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_select_torso_joint(joint_index);
            Ok(())
        })
    }

    fn host3d_handref_set_torso_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_torso_dof(index, value_deg)
                .map_err(|e| CommandError::new("handref_set_torso_dof_failed", e))
        })
    }

    fn host3d_handref_card_cycle_shading(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_card_cycle_shading(&card_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("handref_card_cycle_shading_failed", e))
        })
    }

    fn host3d_handref_card_open_studio(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_card_open_studio(&card_id)
                .map_err(|e| CommandError::new("handref_card_open_studio_failed", e))
        })
    }

    fn host3d_handref_card_bake_to_canvas(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.handref_card_bake_to_canvas(&card_id)
                .map_err(|e| CommandError::new("handref_card_bake_failed", e))
        })
    }

    fn host3d_handref_set_subject(&mut self, subject: HandRefSubject) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_subject(subject);
            Ok(())
        })
    }

    fn host3d_handref_set_viewport_tool(
        &mut self,
        tool: HandRefViewportTool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_viewport_tool(tool);
            Ok(())
        })
    }

    fn host3d_handref_set_camera_view_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_camera_view_preset(&preset_id);
            Ok(())
        })
    }

    fn host3d_handref_set_camera_fov(&mut self, fov_deg: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_camera_fov(fov_deg);
            Ok(())
        })
    }

    fn host3d_handref_set_hands_mode(
        &mut self,
        mode: HandRefHandsMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_hands_mode(mode);
            Ok(())
        })
    }

    fn host3d_handref_set_single_side(
        &mut self,
        side: HandRefHandSide,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_single_side(side);
            Ok(())
        })
    }

    fn host3d_handref_set_edit_side(&mut self, side: HandRefHandSide) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_edit_side(side);
            Ok(())
        })
    }

    fn host3d_handref_set_hand_style(
        &mut self,
        style: HandRefHandStyle,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_hand_style(style);
            Ok(())
        })
    }

    fn host3d_handref_set_boniness(&mut self, boniness: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_boniness(boniness);
            Ok(())
        })
    }

    fn host3d_handref_apply_hand_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_apply_hand_preset(&preset_id)
                .map_err(|e| CommandError::new("handref_hand_preset_failed", e))
        })
    }

    fn host3d_handref_set_hand_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_hand_dof(index, value_deg)
                .map_err(|e| CommandError::new("handref_hand_dof_failed", e))
        })
    }

    fn host3d_handref_reset_hand_pose(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_reset_hand_pose();
            Ok(())
        })
    }

    fn host3d_handref_mirror_hand_pose(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_mirror_hand_pose();
            Ok(())
        })
    }

    fn host3d_handref_refresh_models(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_refresh_models();
            Ok(())
        })
    }

    fn host3d_handref_download_task_model(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_download_task_model()
                .map_err(|e| CommandError::new("handref_download_model_failed", e))
        })
    }

    fn host3d_handref_open_models_dir(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_open_models_dir()
                .map_err(|e| CommandError::new("handref_open_models_dir_failed", e))
        })
    }

    fn host3d_handref_import_model_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_import_model_file(&path)
                .map_err(|e| CommandError::new("handref_import_model_failed", e))
        })
    }

    fn host3d_handref_fit_photo_path(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_fit_photo_path(&path)
                .map_err(|e| CommandError::new("handref_fit_photo_failed", e))
        })
    }

    fn host3d_handref_fit_photo_clipboard(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_fit_photo_clipboard()
                .map_err(|e| CommandError::new("handref_fit_clipboard_failed", e))
        })
    }

    fn host3d_handref_set_upper_figure(
        &mut self,
        figure: HandRefUpperFigure,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_upper_figure(figure);
            Ok(())
        })
    }

    fn host3d_handref_set_garment_kind(
        &mut self,
        kind: HandRefGarmentKind,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_garment_kind(kind);
            Ok(())
        })
    }

    fn host3d_handref_set_shirt_options(
        &mut self,
        fit: HandRefShirtFit,
        sleeve: HandRefShirtSleeve,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shirt_options(fit, sleeve);
            Ok(())
        })
    }

    fn host3d_handref_toggle_shirt_button(&mut self, index: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_toggle_shirt_button(index)
                .map_err(|e| CommandError::new("handref_toggle_button_failed", e))
        })
    }

    fn host3d_handref_set_shirt_unbuttoned_mask(&mut self, mask: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shirt_unbuttoned_mask(mask);
            Ok(())
        })
    }

    fn host3d_handref_set_pleated_length(&mut self, length_cm: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_pleated_length(length_cm);
            Ok(())
        })
    }

    fn host3d_handref_set_fabric_tuning(
        &mut self,
        stiffness: f64,
        sharpness: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_fabric_tuning(stiffness, sharpness);
            Ok(())
        })
    }

    fn host3d_handref_set_fabric_stiffness_log2(
        &mut self,
        log2_val: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_fabric_stiffness_log2(log2_val);
            Ok(())
        })
    }

    fn host3d_handref_set_wind(
        &mut self,
        speed: f64,
        azimuth_deg: f64,
        held: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_wind(speed, azimuth_deg, held);
            Ok(())
        })
    }

    fn host3d_handref_apply_torso_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_apply_torso_preset(&preset_id)
                .map_err(|e| CommandError::new("handref_torso_preset_failed", e))
        })
    }

    fn host3d_handref_redrape_cloth(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_redrape_cloth();
            Ok(())
        })
    }

    fn host3d_handref_set_cloth_sim_running(&mut self, running: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_cloth_sim_running(running);
            Ok(())
        })
    }

    fn host3d_handref_step_cloth(&mut self, frames: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_step_cloth(frames);
            Ok(())
        })
    }

    fn host3d_handref_save_cloth_archive(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_save_cloth_archive(&name)
                .map_err(|e| CommandError::new("handref_save_archive_failed", e))
        })
    }

    fn host3d_handref_load_cloth_archive(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_load_cloth_archive(&name)
                .map_err(|e| CommandError::new("handref_load_archive_failed", e))
        })
    }

    fn host3d_handref_delete_cloth_archive(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_delete_cloth_archive(&name)
                .map_err(|e| CommandError::new("handref_delete_archive_failed", e))
        })
    }

    fn host3d_handref_set_shading_mode(
        &mut self,
        mode: HandRefShadingMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shading_mode(mode);
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn host3d_handref_set_shading_params(
        &mut self,
        skin_tone_index: i64,
        bg_index: i64,
        notan_threshold: f64,
        toon_steps: i64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shading_params(
                skin_tone_index,
                bg_index,
                notan_threshold,
                toon_steps,
                line_width,
                line_threshold_deg,
                line_shade,
            );
            Ok(())
        })
    }

    fn host3d_handref_apply_light_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_apply_light_preset(&preset_id)
                .map_err(|e| CommandError::new("handref_light_preset_failed", e))
        })
    }

    fn host3d_handref_set_light_params(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
        intensity: f64,
        ambient: f64,
        rim: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_light_params(azimuth_deg, elevation_deg, intensity, ambient, rim);
            Ok(())
        })
    }

    fn host3d_handref_set_bake_options(
        &mut self,
        resolution: HandRefBakeResolution,
        include_bg: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_bake_options(resolution, include_bg);
            Ok(())
        })
    }

    fn host3d_handref_bake_to_canvas(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.handref_bake_to_canvas()
                .map_err(|e| CommandError::new("handref_bake_failed", e))
        })
    }

    fn host3d_handref_add_as_reference(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_add_as_reference()
                .map_err(|e| CommandError::new("handref_add_reference_failed", e))
        })
    }

    fn host3d_handref_export_png(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_export_png(&path)
                .map_err(|e| CommandError::new("handref_export_png_failed", e))
        })
    }

    // =========================================================================
    // Apple Pencil / Stylus Live Simulation & Preferences
    // =========================================================================

    #[allow(clippy::too_many_arguments)]
    fn stylus_pointer_event(
        &mut self,
        kind: String,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        device: String,
        modifiers: i64,
        timestamp_ms: f64,
    ) -> Result<(), CommandError> {
        let kind_u32 = parse_stylus_pointer_kind(&kind)?;
        let device_u32 = parse_stylus_device_type(&device)?;
        let mods_u32 = modifiers.max(0) as u32;
        self.with_core_raw(true, |core| {
            let _ = core.handle_pointer_event_detailed_pencil(
                kind_u32,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                barrel_rotation_deg,
                hover_z,
                altitude_deg,
                azimuth_deg,
                device_u32,
                mods_u32,
                timestamp_ms,
            );
            Ok(())
        })
    }

    fn stylus_simulate_stroke(
        &mut self,
        samples_json: String,
        device: String,
        respect_palm_rejection: bool,
    ) -> Result<(), CommandError> {
        let default_device = parse_stylus_device_type(&device)?;
        let samples = parse_stylus_stroke_samples(&samples_json, default_device)?;
        if samples.is_empty() {
            return Ok(());
        }
        self.with_core_raw(true, |core| {
            let saved_touch = core.prefs.touch_drawing_enabled;
            if !respect_palm_rejection {
                core.prefs.touch_drawing_enabled = true;
            }
            let mut cur_ts = core.stylus_last_timestamp_ms.max(0.0);
            let len = samples.len();
            let mut saw_down = false;
            let mut saw_end = false;
            for (idx, s) in samples.iter().enumerate() {
                if let Some(ts) = s.timestamp_ms {
                    cur_ts = ts;
                } else if let Some(dt) = s.dt_ms {
                    cur_ts += dt.max(0.0);
                } else {
                    cur_ts += 8.0;
                }
                let kind = match s.kind {
                    Some(k) => k,
                    None => {
                        if !saw_down {
                            POINTER_DOWN
                        } else if idx + 1 == len && len >= 2 {
                            POINTER_UP
                        } else {
                            POINTER_MOVE
                        }
                    }
                };
                if kind == POINTER_DOWN {
                    saw_down = true;
                } else if matches!(kind, POINTER_UP | POINTER_CANCEL) {
                    saw_end = true;
                }
                let _ = core.handle_pointer_event_detailed_pencil(
                    kind,
                    s.x,
                    s.y,
                    s.pressure,
                    s.tilt_x,
                    s.tilt_y,
                    s.barrel_rotation_deg,
                    s.hover_z,
                    s.altitude_deg,
                    s.azimuth_deg,
                    s.device,
                    s.modifiers,
                    cur_ts,
                );
            }
            // If a single unspecified sample was passed, auto-close with a matching POINTER_UP.
            if saw_down && !saw_end && samples.last().is_some_and(|s| s.kind.is_none()) {
                let last = &samples[len - 1];
                let _ = core.handle_pointer_event_detailed_pencil(
                    POINTER_UP,
                    last.x,
                    last.y,
                    0.0,
                    last.tilt_x,
                    last.tilt_y,
                    last.barrel_rotation_deg,
                    0.0,
                    last.altitude_deg,
                    last.azimuth_deg,
                    last.device,
                    last.modifiers,
                    cur_ts + 8.0,
                );
            }
            core.prefs.touch_drawing_enabled = saved_touch;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn stylus_pencil_interaction(
        &mut self,
        interaction: String,
        preferred_action: String,
        x: f64,
        y: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        barrel_rotation_deg: f64,
    ) -> Result<(), CommandError> {
        let (interaction_kind, phase) = parse_pencil_interaction(&interaction)?;
        let action_code = parse_pencil_preferred_action(&preferred_action)?;
        let has_hover_pose = x.is_finite()
            && y.is_finite()
            && x >= 0.0
            && y >= 0.0
            && (x > 0.0
                || y > 0.0
                || (hover_z.is_finite() && hover_z > 0.0)
                || (altitude_deg.is_finite() && altitude_deg >= 0.0)
                || (barrel_rotation_deg.is_finite() && barrel_rotation_deg.abs() > 1e-6));
        self.with_core_raw(true, |core| {
            let _ = core.handle_pencil_interaction(
                interaction_kind,
                phase,
                action_code,
                has_hover_pose,
                x,
                y,
                hover_z,
                altitude_deg,
                azimuth_deg,
                barrel_rotation_deg,
            );
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn canvas_gesture(
        &mut self,
        gesture: String,
        scale: f64,
        rotation_deg: f64,
        dx: f64,
        dy: f64,
        focal_dx: f64,
        focal_dy: f64,
    ) -> Result<(), CommandError> {
        let kind = parse_canvas_gesture_kind(&gesture)?;
        let rot_rad = if rotation_deg.is_finite() {
            rotation_deg.to_radians()
        } else {
            0.0
        };
        self.with_core(true, |core| {
            let _ = core.handle_gesture_at(kind, scale, rot_rad, dx, dy, focal_dx, focal_dy);
            Ok(())
        })
    }

    fn set_apple_pencil_prefs(
        &mut self,
        double_tap_action: PencilAction,
        squeeze_action: PencilAction,
        hover_preview_enabled: bool,
        pencil_only_drawing: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.apple_pencil_double_tap_action = double_tap_action;
            core.apple_pencil_squeeze_action = squeeze_action;
            core.apple_pencil_hover_preview_enabled = hover_preview_enabled;
            core.prefs.touch_drawing_enabled = !pencil_only_drawing;
            core.active_doc_mut().mark_overlay_changed();
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    // =========================================================================
    // Universal 3D Layer & Full-Brush 3D Projection Painting
    // =========================================================================

    fn import_glb_as_3d_layer(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.import_glb_as_3d_layer(&path)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_import_failed", e))
        })
    }

    fn scene3d_insert_layer_from_plugin(
        &mut self,
        plugin_id: String,
        asset_rel_path: String,
        meta_rel_path: String,
        layer_name: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_insert_layer_from_plugin(
                &plugin_id,
                &asset_rel_path,
                &meta_rel_path,
                &layer_name,
            )
            .map(|_| ())
            .map_err(|e| CommandError::new("scene3d_plugin_insert_failed", e))
        })
    }

    fn scene3d_switch_plugin_model(
        &mut self,
        asset_rel_path: String,
        meta_rel_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_switch_plugin_model(&asset_rel_path, &meta_rel_path)
                .map_err(|e| CommandError::new("scene3d_switch_model_failed", e))
        })
    }

    fn scene3d_set_orbit_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_orbit_mode(enabled);
            Ok(())
        })
    }

    fn scene3d_toggle_panel_expanded(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_toggle_panel_expanded();
            Ok(())
        })
    }

    fn scene3d_apply_camera_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_apply_camera_preset(&preset_id)
                .map_err(|e| CommandError::new("scene3d_camera_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_preview_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_preview_camera(
                yaw_deg, pitch_deg, roll_deg, fov_deg, distance, pan_x, pan_y,
            )
            .map_err(|e| CommandError::new("scene3d_camera_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_commit_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_commit_camera(
                yaw_deg, pitch_deg, roll_deg, fov_deg, distance, pan_x, pan_y,
            )
            .map_err(|e| CommandError::new("scene3d_camera_failed", e))
        })
    }

    fn scene3d_set_shading_mode(&mut self, mode: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shading_mode(mode)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_light_preset(&mut self, preset: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_light_preset(preset)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_light_angles(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_light_angles(azimuth_deg, elevation_deg)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_outline(&mut self, enabled: bool, width: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_outline(enabled, width)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_base_texture(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_base_texture(enabled)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_shading(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shading(enabled)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_view_morph(&mut self, enabled: bool, strength: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_view_morph(enabled, strength)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_guide(
        &mut self,
        mode: i64,
        opacity: f64,
        above_paint: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_guide(mode, opacity, above_paint)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_symmetry_x(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_symmetry_x(enabled)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_sync_perspective_guide(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_sync_perspective_guide()
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_perspective_failed", e))
        })
    }

    fn scene3d_rasterize_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_rasterize_layer(&layer_id)
                .map_err(|e| CommandError::new("scene3d_rasterize_failed", e))
        })
    }

    fn scene3d_add_paint_sublayer(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_add_paint_sublayer(&name)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    fn scene3d_select_paint_sublayer(&mut self, sublayer_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_select_paint_sublayer(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    fn scene3d_toggle_paint_sublayer_visible(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_toggle_paint_sublayer_visible(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    fn scene3d_set_paint_sublayer_opacity(
        &mut self,
        sublayer_id: String,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_paint_sublayer_opacity(&sublayer_id, opacity)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    fn scene3d_rename_paint_sublayer(
        &mut self,
        sublayer_id: String,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_rename_paint_sublayer(&sublayer_id, &name)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    fn scene3d_clear_paint_sublayer(&mut self, sublayer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_clear_paint_sublayer(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    fn scene3d_delete_paint_sublayer(&mut self, sublayer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_delete_paint_sublayer(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    fn scene3d_export_paint_sublayer_png(
        &mut self,
        sublayer_id: String,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_export_paint_sublayer_png(&sublayer_id, &path)
                .map_err(|e| CommandError::new("scene3d_export_failed", e))
        })
    }

    fn scene3d_import_paint_sublayer_png(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_import_paint_sublayer_png(&path)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_import_failed", e))
        })
    }

    fn scene3d_set_paint_sublayer_locked(
        &mut self,
        sublayer_id: String,
        locked: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_paint_sublayer_locked(&sublayer_id, locked)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_set_face_mixer(
        &mut self,
        realistic: f64,
        manga_soft: f64,
        manga_hard: f64,
        anime_soft: f64,
        anime_hard: f64,
        toon_soft: f64,
        tough: f64,
        chibi: f64,
        limit_face_mixer: bool,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_face_mixer(
                realistic,
                manga_soft,
                manga_hard,
                anime_soft,
                anime_hard,
                toon_soft,
                tough,
                chibi,
                limit_face_mixer,
                commit,
            )
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_apply_style_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_apply_style_preset(&preset_id)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_reset_face_mixer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_reset_face_mixer()
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_select_feature_part(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_select_feature_part(&part, &side);
            Ok(())
        })
    }

    fn scene3d_set_facial_feature(
        &mut self,
        part: String,
        side: String,
        param: String,
        value: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_facial_feature(&part, &side, &param, value, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_reset_facial_feature(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_reset_facial_feature(&part, &side)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_head_scale_xyz(
        &mut self,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_head_scale_xyz(sx, sy, sz, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_head_direction(
        &mut self,
        tilt: f64,
        angle: f64,
        side_tilt: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_head_direction(tilt, angle, side_tilt, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_shading_mode_name(&mut self, mode: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shading_mode_name(&mode)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_stylized_params(
                notan_threshold,
                line_width,
                line_threshold_deg,
                line_shade,
                toon_steps,
                commit,
            )
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_manga_perspective(
        &mut self,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_manga_perspective(strength, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_key_light(
        &mut self,
        enabled: bool,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_key_light(enabled, &color_hex, intensity, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_fill_light(
        &mut self,
        enabled: bool,
        azimuth_deg: f64,
        elevation_deg: f64,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_fill_light(
                enabled,
                azimuth_deg,
                elevation_deg,
                &color_hex,
                intensity,
                commit,
            )
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_shadows(
        &mut self,
        enabled: bool,
        softness: f64,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shadows(enabled, softness, strength, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_set_material(
        &mut self,
        base_color_hex: String,
        opacity: f64,
        roughness: f64,
        metallic: f64,
        glow_color_hex: String,
        glow_strength: f64,
        ao_strength: f64,
        normal_strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_material(
                &base_color_hex,
                opacity,
                roughness,
                metallic,
                &glow_color_hex,
                glow_strength,
                ao_strength,
                normal_strength,
                commit,
            )
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_set_guide_options(
        &mut self,
        show_center_line: bool,
        show_plane_break: bool,
        show_neck_planes: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_guide_options(show_center_line, show_plane_break, show_neck_planes)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    fn scene3d_save_template(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_save_template(&name)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_template_failed", e))
        })
    }

    fn scene3d_list_templates(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.scene3d_list_templates();
            Ok(())
        })
    }

    fn scene3d_load_template(
        &mut self,
        template_id: String,
        insert_as_new_layer: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_load_template(&template_id, insert_as_new_layer)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_template_failed", e))
        })
    }

    fn scene3d_delete_template(&mut self, template_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_delete_template(&template_id)
                .map_err(|e| CommandError::new("scene3d_template_failed", e))
        })
    }

    fn scene3d_set_quad_view_open(&mut self, open: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_quad_view_open(open)
                .map_err(|e| CommandError::new("scene3d_quad_view_failed", e))
        })
    }

    fn scene3d_refresh_quad_view(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_refresh_quad_view()
                .map_err(|e| CommandError::new("scene3d_quad_view_failed", e))
        })
    }

    fn scene3d_quad_view_orbit(
        &mut self,
        pane: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_quad_view_orbit(&pane, dx, dy)
                .map_err(|e| CommandError::new("scene3d_quad_view_failed", e))
        })
    }

    fn scene3d_set_gizmo_mode(&mut self, mode: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_gizmo_mode(&mode);
            Ok(())
        })
    }

    fn scene3d_attach_body_figure(
        &mut self,
        hide_figure_head: bool,
        custom_glb_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_attach_body_figure(hide_figure_head, &custom_glb_path)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    fn scene3d_detach_body_figure(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_detach_body_figure()
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    fn scene3d_set_show_parent_figure_head(&mut self, show: bool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_show_parent_figure_head(show)
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    fn scene3d_add_attachment_glb(
        &mut self,
        path: String,
        name: String,
        anchor: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_add_attachment_glb(&path, &name, &anchor)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_update_attachment_transform(
        &mut self,
        node_id: String,
        tx: f64,
        ty: f64,
        tz: f64,
        rx: f64,
        ry: f64,
        rz: f64,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_update_attachment_transform(
                &node_id, tx, ty, tz, rx, ry, rz, sx, sy, sz, commit,
            )
            .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    fn scene3d_set_attachment_visible(
        &mut self,
        node_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_attachment_visible(&node_id, visible)
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    fn scene3d_remove_attachment(&mut self, node_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_remove_attachment(&node_id)
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_convert_lt(
        &mut self,
        edge_threshold: f64,
        normal_threshold: f64,
        line_width: f64,
        extract_vector_lines: bool,
        extract_tone: bool,
        tone_levels: i64,
        tone_lpi: f64,
        tone_angle_deg: f64,
        tone_dot_style: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_convert_lt(
                edge_threshold,
                normal_threshold,
                line_width,
                extract_vector_lines,
                extract_tone,
                tone_levels,
                tone_lpi,
                tone_angle_deg,
                &tone_dot_style,
            )
            .map(|_| ())
            .map_err(|e| CommandError::new("scene3d_lt_failed", e))
        })
    }

    // =========================================================================
    // Dual-Track Timelapse Recording, Live HUD Preview & Video Export Commands
    // =========================================================================

    fn set_timelapse_recording(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            if let Some(m) = core.timelapse.docs.get_mut(&doc_id) {
                m.recording_enabled = enabled;
            }
            if enabled {
                core.ensure_active_doc_timelapse();
                core.status_notice = "已开启当前画布的作画过程录制".to_string();
            } else {
                core.status_notice = "已暂停当前画布的作画过程录制".to_string();
            }
            Ok(())
        })
    }

    fn set_timelapse_record_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            if let Some(m) = core.timelapse.docs.get_mut(&doc_id) {
                m.record_resolution = resolution.clone();
            }
            core.timelapse.export_resolution = resolution;
            Ok(())
        })
    }

    fn set_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            if let Some(m) = core.timelapse.docs.get_mut(&doc_id) {
                m.embed_in_rin = enabled;
            }
            Ok(())
        })
    }

    fn clear_timelapse(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc_id = core.active_doc().id.clone();
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.clear_doc(&doc_id);
            core.status_notice = "已清除当前画布的作画过程录像".to_string();
            Ok(())
        })
    }

    fn open_timelapse_dialog(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let locale = core.effective_locale_tag().to_string();
            core.timelapse.set_locale(&locale);
            if core.timelapse.exporting {
                core.active_dialog = DialogKind::Timelapse;
                return Ok(());
            }
            core.ensure_active_doc_timelapse();
            let doc_id = core.active_doc().id.clone();
            core.timelapse.preview_playing = false;
            core.timelapse.preview_progress = 1.0;
            core.timelapse.last_error.clear();
            core.timelapse.invalidate_preview_cache();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            core.active_dialog = DialogKind::Timelapse;
            Ok(())
        })
    }

    fn set_timelapse_duration(
        &mut self,
        preset: misa_rin_protocol::misarin::TimelapseDurationPreset,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.duration_preset = preset;
            Ok(())
        })
    }

    fn set_timelapse_export_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.export_resolution = resolution;
            let doc_id = core.active_doc().id.clone();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            Ok(())
        })
    }

    fn set_timelapse_aspect_ratio(
        &mut self,
        ratio: misa_rin_protocol::misarin::TimelapseAspectRatio,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.aspect_ratio = ratio;
            let doc_id = core.active_doc().id.clone();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            Ok(())
        })
    }

    fn set_timelapse_filter_undo(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.timelapse.exporting {
                return Ok(());
            }
            core.timelapse.filter_undo = enabled;
            let doc_id = core.active_doc().id.clone();
            core.timelapse
                .refresh_preview_frame(&doc_id, &mut core.text_engine);
            Ok(())
        })
    }

    fn set_timelapse_layer_hud(
        &mut self,
        position: misa_rin_protocol::misarin::TimelapseLayerHudPosition,
        layout: misa_rin_protocol::misarin::TimelapseLayerHudLayout,
        scope: misa_rin_protocol::misarin::TimelapseLayerHudScope,
        opacity: f64,
    ) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.layer_hud_position = position;
        guard.timelapse.layer_hud_layout = layout;
        guard.timelapse.layer_hud_scope = scope;
        guard.timelapse.layer_hud_opacity = if opacity.is_finite() {
            opacity.clamp(0.2, 1.0)
        } else {
            0.86
        };
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.last_wake_quiet = false;
        Ok(())
    }

    fn set_timelapse_action_hud(
        &mut self,
        position: misa_rin_protocol::misarin::TimelapseActionHudPosition,
    ) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.action_hud_position = position;
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.last_wake_quiet = false;
        Ok(())
    }

    fn timelapse_preview_seek(&mut self, progress: f64) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.preview_playing = false;
        guard.timelapse.preview_progress = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.last_wake_quiet = false;
        Ok(())
    }

    fn timelapse_preview_step(&mut self, delta: i64) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .step_preview_frame(&doc_id, delta, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.last_wake_quiet = false;
        Ok(())
    }

    fn timelapse_preview_toggle_play(&mut self) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.preview_playing = !guard.timelapse.preview_playing;
        if guard.timelapse.preview_playing {
            guard.timelapse.last_preview_tick_ms = crate::clock::now_monotonic_ms();
            if guard.timelapse.preview_progress >= 0.995 {
                guard.timelapse.preview_progress = 0.0;
            }
        }
        let doc_id = guard.active_doc().id.clone();
        let core = &mut *guard;
        core.timelapse
            .refresh_preview_frame(&doc_id, &mut core.text_engine);
        self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
        self.last_wake_quiet = false;
        Ok(())
    }

    fn timelapse_preview_tick(&mut self) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting
            || !guard.timelapse.preview_playing
            || guard.active_dialog != DialogKind::Timelapse
        {
            let was_playing = guard.timelapse.preview_playing;
            guard.timelapse.preview_playing = false;
            if was_playing {
                let doc_id = guard.active_doc().id.clone();
                self.state.timelapse = guard.timelapse.to_protocol_state(&doc_id);
                self.last_wake_quiet = false;
            } else {
                self.last_wake_quiet = true;
            }
            return Ok(());
        }
        let doc_id = guard.active_doc().id.clone();
        let now_ms = crate::clock::now_monotonic_ms();
        let core = &mut *guard;
        let frame_changed =
            core.timelapse
                .tick_preview_playback(&doc_id, now_ms, &mut core.text_engine);
        if frame_changed || !core.timelapse.preview_playing {
            self.state.timelapse = core.timelapse.to_protocol_state(&doc_id);
            self.last_wake_quiet = false;
        } else {
            self.last_wake_quiet = true;
        }
        Ok(())
    }

    fn timelapse_preview_cycle_speed(&mut self) -> Result<(), CommandError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.timelapse.exporting {
            return Ok(());
        }
        guard.timelapse.cycle_preview_speed();
        let doc_id = guard.active_doc().id.clone();
        self.state.timelapse = guard.timelapse.to_protocol_state(&doc_id);
        self.last_wake_quiet = false;
        Ok(())
    }

    fn export_timelapse_video(&mut self, path: String) -> Result<(), CommandError> {
        #[cfg(target_family = "wasm")]
        {
            self.with_core(false, |core| {
                let doc_id = core.active_doc().id.clone();
                core.timelapse.preview_playing = false;
                match core
                    .timelapse
                    .export_video(&doc_id, &path, &mut core.text_engine)
                {
                    Ok(out_path) => {
                        let display = file_io::display_name(&out_path);
                        core.timelapse.export_status = format!("已导出 {display}");
                        core.status_notice = format!("已导出作画过程视频: {display}");
                        Ok(())
                    }
                    Err(err) => {
                        core.status_notice = err.clone();
                        Err(CommandError::new("timelapse_export_failed", err))
                    }
                }
            })
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let wake = bern::wake::waker();
            self.with_core(false, |core| {
                let locale = core.effective_locale_tag().to_string();
                core.timelapse.set_locale(&locale);
                let doc_id = core.active_doc().id.clone();
                core.timelapse
                    .start_async_export(
                        &doc_id,
                        crate::timelapse::TimelapseExportTarget::File(path),
                        wake,
                    )
                    .map_err(|err| {
                        core.status_notice = err.clone();
                        CommandError::new("timelapse_export_failed", err)
                    })
            })
        }
    }

    fn export_timelapse_to_photos(&mut self) -> Result<(), CommandError> {
        #[cfg(target_family = "wasm")]
        {
            return Err(CommandError::new(
                "platform_unavailable",
                "当前平台不支持直接保存到系统相册",
            ));
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let wake = bern::wake::waker();
            self.with_core(false, |core| {
                let locale = core.effective_locale_tag().to_string();
                core.timelapse.set_locale(&locale);
                let doc_id = core.active_doc().id.clone();
                core.timelapse
                    .start_async_export(
                        &doc_id,
                        crate::timelapse::TimelapseExportTarget::Photos,
                        wake,
                    )
                    .map_err(|err| {
                        core.status_notice = err.clone();
                        CommandError::new("timelapse_export_failed", err)
                    })
            })
        }
    }

    fn set_pref_timelapse_auto_record(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.timelapse_auto_record = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_pref_timelapse_default_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.timelapse_default_resolution =
                crate::timelapse::resolution_to_u8(resolution.clone());
            core.timelapse.export_resolution = resolution;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn set_pref_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.timelapse_embed_in_rin = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    fn execute_command_palette_item(&mut self, command_id: String) -> Result<(), CommandError> {
        crate::command_palette_search::execute_command_palette_item(self, &command_id)
    }
}

#[allow(clippy::too_many_arguments)]
fn infer_command_timelapse_event(
    fresh_status_notice: &str,
    prev_layer_count: usize,
    cur_layer_count: usize,
    prev_sel: &Option<(
        String,
        misa_rin_protocol::misarin::BlendMode,
        bool,
        bool,
        i32,
    )>,
    cur_sel: &Option<(
        String,
        misa_rin_protocol::misarin::BlendMode,
        bool,
        bool,
        i32,
    )>,
    selection_changed: bool,
    pixels_mutated: bool,
    primary_color_argb: u32,
) -> Option<misa_rin_formats::timelapse::TimelapseActionEvent> {
    let trimmed = fresh_status_notice.trim();
    if !trimmed.is_empty() && trimmed.chars().count() <= 36 {
        let cat = if trimmed.contains("滤镜")
            || trimmed.contains("模糊")
            || trimmed.contains("锐化")
            || trimmed.contains("色")
        {
            misa_rin_formats::timelapse::TimelapseActionCategory::Filter
        } else if trimmed.contains("变换") || trimmed.contains("旋转") || trimmed.contains("翻转")
        {
            misa_rin_formats::timelapse::TimelapseActionCategory::Transform
        } else if trimmed.contains("选区") {
            misa_rin_formats::timelapse::TimelapseActionCategory::Selection
        } else if trimmed.contains("图层")
            || cur_layer_count != prev_layer_count
            || selection_changed
        {
            misa_rin_formats::timelapse::TimelapseActionCategory::Layer
        } else {
            misa_rin_formats::timelapse::TimelapseActionCategory::Canvas
        };
        return Some(crate::timelapse::make_simple_action_event(
            cat,
            trimmed.to_string(),
            "",
            format!("cmd:{trimmed}"),
        ));
    }
    if cur_layer_count > prev_layer_count {
        let name = cur_sel.as_ref().map(|s| s.0.as_str()).unwrap_or("");
        return Some(crate::timelapse::make_simple_action_event(
            misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
            "新建图层",
            name,
            "layer:add",
        ));
    }
    if cur_layer_count < prev_layer_count {
        return Some(crate::timelapse::make_simple_action_event(
            misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
            "合并 / 删除图层",
            "",
            "layer:remove",
        ));
    }
    if let (Some(p), Some(c)) = (prev_sel, cur_sel) {
        if !selection_changed {
            if p.1 != c.1 {
                let mode_cn = crate::timelapse::hud::blend_mode_short_label(&format!("{:?}", c.1));
                return Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
                    format!("混合模式 · {mode_cn}"),
                    c.0.as_str(),
                    "layer:blend",
                ));
            }
            if p.2 != c.2 {
                let title = if c.2 {
                    "开启剪贴蒙版"
                } else {
                    "关闭剪贴蒙版"
                };
                return Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
                    title,
                    c.0.as_str(),
                    "layer:clip",
                ));
            }
            if p.4 != c.4 {
                return Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
                    format!("不透明度 {}%", c.4),
                    c.0.as_str(),
                    "layer:opacity",
                ));
            }
            if p.3 != c.3 {
                let title = if c.3 { "显示图层" } else { "隐藏图层" };
                return Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
                    title,
                    c.0.as_str(),
                    "layer:vis",
                ));
            }
        }
    }
    if pixels_mutated {
        return Some(misa_rin_formats::timelapse::TimelapseActionEvent {
            category: misa_rin_formats::timelapse::TimelapseActionCategory::Tool,
            title: "绘制图形".to_string(),
            detail: String::new(),
            color_argb: Some(primary_color_argb),
            merge_key: "tool:shape".to_string(),
        });
    }
    if selection_changed {
        let name = cur_sel.as_ref().map(|s| s.0.as_str()).unwrap_or("");
        return Some(crate::timelapse::make_simple_action_event(
            misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
            "切换图层",
            name,
            "layer:select",
        ));
    }
    None
}

struct SimulatedStylusSample {
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    altitude_deg: f64,
    azimuth_deg: f64,
    barrel_rotation_deg: f64,
    hover_z: f64,
    kind: Option<u32>,
    device: u32,
    modifiers: u32,
    dt_ms: Option<f64>,
    timestamp_ms: Option<f64>,
}

fn parse_stylus_pointer_kind(kind: &str) -> Result<u32, CommandError> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "down" | "pointer_down" | "began" => Ok(POINTER_DOWN),
        "move" | "pointer_move" | "moved" | "changed" => Ok(POINTER_MOVE),
        "up" | "pointer_up" | "ended" => Ok(POINTER_UP),
        "cancel" | "pointer_cancel" | "cancelled" | "canceled" => Ok(POINTER_CANCEL),
        "hover" | "pointer_hover" => Ok(POINTER_HOVER),
        other => Err(CommandError::invalid_params(format!(
            "无效的指针事件类型: {other}（支持 down/move/up/cancel/hover）"
        ))),
    }
}

fn parse_stylus_device_type(device: &str) -> Result<u32, CommandError> {
    match device.trim().to_ascii_lowercase().as_str() {
        "" | "stylus" | "pencil" | "apple_pencil" | "pen" => Ok(DEVICE_STYLUS),
        "mouse" => Ok(DEVICE_MOUSE),
        "touch" | "finger" => Ok(DEVICE_TOUCH),
        "stylus_eraser" | "eraser" | "pencil_eraser" => Ok(DEVICE_STYLUS_ERASER),
        other => Err(CommandError::invalid_params(format!(
            "无效的输入设备类型: {other}（支持 stylus/mouse/touch/stylus_eraser）"
        ))),
    }
}

fn parse_pencil_interaction(interaction: &str) -> Result<(u32, u32), CommandError> {
    match interaction.trim().to_ascii_lowercase().as_str() {
        "double_tap" | "doubletap" | "double_tap_ended" | "double_tap:ended" => {
            Ok((PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_PHASE_ENDED))
        }
        "double_tap_began" | "double_tap:began" => {
            Ok((PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_PHASE_BEGAN))
        }
        "double_tap_cancelled" | "double_tap_canceled" | "double_tap:cancelled" => {
            Ok((PENCIL_INTERACTION_DOUBLE_TAP, PENCIL_PHASE_CANCELLED))
        }
        "squeeze" | "squeeze_ended" | "squeeze_end" | "squeeze:ended" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_ENDED))
        }
        "squeeze_began" | "squeeze_begin" | "squeeze_start" | "squeeze:began" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_BEGAN))
        }
        "squeeze_changed" | "squeeze_change" | "squeeze:changed" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_CHANGED))
        }
        "squeeze_cancelled" | "squeeze_canceled" | "squeeze_cancel" | "squeeze:cancelled" => {
            Ok((PENCIL_INTERACTION_SQUEEZE, PENCIL_PHASE_CANCELLED))
        }
        other => Err(CommandError::invalid_params(format!(
            "无效的 Apple Pencil 交互类型: {other}（支持 double_tap/squeeze/squeeze_began/squeeze_changed/squeeze_ended/squeeze_cancelled）"
        ))),
    }
}

fn parse_pencil_preferred_action(action: &str) -> Result<u32, CommandError> {
    match action.trim().to_ascii_lowercase().as_str() {
        "" | "default" => Ok(PENCIL_ACTION_DEFAULT),
        "switch_eraser" | "eraser" => Ok(PENCIL_ACTION_SWITCH_ERASER),
        "switch_previous" | "previous" => Ok(PENCIL_ACTION_SWITCH_PREVIOUS),
        "toggle_color_panel"
        | "color_panel"
        | "show_color_palette"
        | "show_contextual_palette"
        | "show_ink_attributes" => Ok(PENCIL_ACTION_TOGGLE_COLOR_PANEL),
        "undo" => Ok(PENCIL_ACTION_UNDO),
        "eyedropper" => Ok(PENCIL_ACTION_EYEDROPPER),
        "ignore" | "none" => Ok(PENCIL_ACTION_IGNORE),
        other => Err(CommandError::invalid_params(format!(
            "无效的 Apple Pencil 动作: {other}"
        ))),
    }
}

fn parse_canvas_gesture_kind(gesture: &str) -> Result<u32, CommandError> {
    match gesture.trim().to_ascii_lowercase().as_str() {
        "pinch_pan_rotate" | "pinch" | "pan" | "rotate" | "transform" => {
            Ok(GESTURE_PINCH_PAN_ROTATE)
        }
        "two_finger_tap_undo" | "undo" => Ok(GESTURE_TWO_FINGER_TAP_UNDO),
        "three_finger_tap_redo" | "redo" => Ok(GESTURE_THREE_FINGER_TAP_REDO),
        "two_finger_flick_reset" | "reset_view" | "reset" => Ok(GESTURE_TWO_FINGER_FLICK_RESET),
        "pencil_double_tap" | "double_tap" => Ok(GESTURE_PENCIL_DOUBLE_TAP),
        "pencil_squeeze" | "squeeze" => Ok(GESTURE_PENCIL_SQUEEZE),
        other => Err(CommandError::invalid_params(format!(
            "无效的画布手势类型: {other}（支持 pinch_pan_rotate/two_finger_tap_undo/three_finger_tap_redo/two_finger_flick_reset）"
        ))),
    }
}

fn parse_stylus_stroke_samples(
    samples_json: &str,
    default_device: u32,
) -> Result<Vec<SimulatedStylusSample>, CommandError> {
    let parsed: Value = serde_json::from_str(samples_json)
        .map_err(|e| CommandError::invalid_params(format!("samples_json 解析失败: {e}")))?;
    let arr = parsed
        .as_array()
        .ok_or_else(|| CommandError::invalid_params("samples_json 必须是 JSON 数组"))?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        match item {
            Value::Array(tuple) => {
                if tuple.len() < 2 {
                    return Err(CommandError::invalid_params(format!(
                        "第 {idx} 个简写采样点至少需要 [x, y]"
                    )));
                }
                let x = tuple[0].as_f64().ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点 x 必须是数字"))
                })?;
                let y = tuple[1].as_f64().ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点 y 必须是数字"))
                })?;
                let pressure = tuple.get(2).and_then(Value::as_f64).unwrap_or(1.0);
                out.push(SimulatedStylusSample {
                    x,
                    y,
                    pressure,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    altitude_deg: -1.0,
                    azimuth_deg: -1.0,
                    barrel_rotation_deg: 0.0,
                    hover_z: 0.0,
                    kind: None,
                    device: default_device,
                    modifiers: 0,
                    dt_ms: None,
                    timestamp_ms: None,
                });
            }
            Value::Object(map) => {
                let x = map.get("x").and_then(Value::as_f64).ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点缺少有效数字字段 x"))
                })?;
                let y = map.get("y").and_then(Value::as_f64).ok_or_else(|| {
                    CommandError::invalid_params(format!("第 {idx} 个采样点缺少有效数字字段 y"))
                })?;
                let kind = match map.get("kind").and_then(Value::as_str) {
                    Some(k) if !k.trim().is_empty() => Some(parse_stylus_pointer_kind(k)?),
                    _ => None,
                };
                let default_pressure =
                    if matches!(kind, Some(POINTER_HOVER | POINTER_UP | POINTER_CANCEL)) {
                        0.0
                    } else {
                        1.0
                    };
                let pressure = map
                    .get("pressure")
                    .and_then(Value::as_f64)
                    .unwrap_or(default_pressure);
                let tilt_x = map.get("tilt_x").and_then(Value::as_f64).unwrap_or(0.0);
                let tilt_y = map.get("tilt_y").and_then(Value::as_f64).unwrap_or(0.0);
                let altitude_deg = map
                    .get("altitude_deg")
                    .and_then(Value::as_f64)
                    .unwrap_or(-1.0);
                let azimuth_deg = map
                    .get("azimuth_deg")
                    .and_then(Value::as_f64)
                    .unwrap_or(-1.0);
                let barrel_rotation_deg = map
                    .get("barrel_rotation_deg")
                    .or_else(|| map.get("roll_deg"))
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let hover_z = map.get("hover_z").and_then(Value::as_f64).unwrap_or(0.0);
                let device = match map.get("device").and_then(Value::as_str) {
                    Some(d) if !d.trim().is_empty() => parse_stylus_device_type(d)?,
                    _ => default_device,
                };
                let modifiers = map
                    .get("modifiers")
                    .and_then(Value::as_i64)
                    .map(|m| m.max(0) as u32)
                    .unwrap_or(0);
                let dt_ms = map.get("dt_ms").and_then(Value::as_f64);
                let timestamp_ms = map.get("timestamp_ms").and_then(Value::as_f64);
                out.push(SimulatedStylusSample {
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    altitude_deg,
                    azimuth_deg,
                    barrel_rotation_deg,
                    hover_z,
                    kind,
                    device,
                    modifiers,
                    dt_ms,
                    timestamp_ms,
                });
            }
            _ => {
                return Err(CommandError::invalid_params(format!(
                    "第 {idx} 个采样点必须是对象或 [x, y, pressure] 数组"
                )));
            }
        }
    }
    Ok(out)
}

/// Install an in-process `bern::script::CliDispatcher` backed directly by this engine's `CoreState`.
///
/// Used in headless integration tests where no full `bern::run` host is mounted; enforces each
/// plugin's `CliPolicy` allowlist and executes `misarin.*` commands off the Boa thread so locks
/// never deadlock.
impl MisaRinEngine {
    pub fn install_in_process_cli_host(&self) -> bern::script::CliRegistration {
        struct CoreCliDispatcher {
            core: Arc<Mutex<CoreState>>,
        }

        impl bern::script::CliDispatcher for CoreCliDispatcher {
            fn dispatch(
                &self,
                input: bern::script::CliInput,
                policy: Arc<bern::script::CliPolicy>,
                done: Box<dyn FnOnce(std::result::Result<Value, bern::script::CliError>) + Send>,
            ) {
                let (target, params): (String, serde_json::Map<String, Value>) = match input {
                    bern::script::CliInput::Command { target, params, .. } => (target, params),
                    bern::script::CliInput::Line { line, .. } => {
                        let parts = bern::script::split_line(&line).unwrap_or_default();
                        let target = parts.first().cloned().unwrap_or_default();
                        (target, serde_json::Map::new())
                    }
                    bern::script::CliInput::Args { args, .. } => {
                        let target = args.first().cloned().unwrap_or_default();
                        (target, serde_json::Map::new())
                    }
                };

                let kind = if target == "state" {
                    bern::script::CliTargetKind::State
                } else {
                    bern::script::CliTargetKind::EngineCommand
                };
                if !policy.allows_target(&target, kind) {
                    done(Err(bern::script::CliError::new(
                        "permission_denied",
                        format!("CliPolicy denied target: {target}"),
                    )));
                    return;
                }

                let core = Arc::clone(&self.core);
                let run = move || {
                    let result = dispatch_plugin_cli_on_core(&core, &target, &params);
                    native_bridge::wake_ui();
                    done(result);
                };
                #[cfg(not(target_family = "wasm"))]
                std::thread::spawn(run);
                #[cfg(target_family = "wasm")]
                run();
            }
        }

        bern::script::host::install_cli(Arc::new(CoreCliDispatcher {
            core: Arc::clone(&self.inner),
        }))
    }
}

fn dispatch_plugin_cli_on_core(
    core_arc: &Arc<Mutex<CoreState>>,
    target: &str,
    params: &serde_json::Map<String, Value>,
) -> std::result::Result<Value, bern::script::CliError> {
    let str_param = |k: &str| -> String {
        params
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let f64_param =
        |k: &str, def: f64| -> f64 { params.get(k).and_then(|v| v.as_f64()).unwrap_or(def) };
    let i64_param =
        |k: &str, def: i64| -> i64 { params.get(k).and_then(|v| v.as_i64()).unwrap_or(def) };
    let bool_param =
        |k: &str, def: bool| -> bool { params.get(k).and_then(|v| v.as_bool()).unwrap_or(def) };

    let mut core = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    let out: std::result::Result<Value, String> = match target {
        "state" => Ok(json!({
            "active_dialog": format!("{:?}", core.active_dialog),
            "floating_card_count": core.floating_cards.len(),
        })),
        "misarin.host3d_open_bedrock_card" => {
            let kind = match str_param("model_kind").as_str() {
                "Alex" => BedrockModelKind::Alex,
                "Cube" => BedrockModelKind::Cube,
                "Custom" => BedrockModelKind::Custom,
                _ => BedrockModelKind::Steve,
            };
            let path = str_param("import_json_path");
            core.open_bedrock_floating_card(kind, &path)
                .map(|cid| json!({ "ok": true, "card_id": cid }))
        }
        "misarin.host3d_bedrock_card_refresh_texture" => {
            let cid = str_param("card_id");
            core.bedrock_cached_skin = None;
            if cid.is_empty() {
                let ids: Vec<String> = core.bedrock_scenes.keys().cloned().collect();
                for id in ids {
                    core.schedule_bedrock_card_render(&id);
                }
            } else {
                core.schedule_bedrock_card_render(&cid);
            }
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_card_reset_camera" => {
            let cid = str_param("card_id");
            let ok = core.host3d_viewport_reset(&format!("bedrock:card:{cid}"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_bedrock_card_toggle_six_view" => {
            let cid = str_param("card_id");
            if let Some((model_kind, next_mode)) = core.bedrock_scenes.get_mut(&cid).map(|s| {
                if s.model_kind != BedrockModelKind::Cube {
                    s.view_mode = match s.view_mode {
                        BedrockViewMode::SixView => BedrockViewMode::Single,
                        _ => BedrockViewMode::SixView,
                    };
                }
                (s.model_kind.clone(), s.view_mode.clone())
            }) {
                if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                    card.show_six_view_labels = next_mode == BedrockViewMode::SixView;
                    card.actions = build_bedrock_card_actions(&model_kind, &next_mode);
                }
                core.schedule_bedrock_card_render(&cid);
                Ok(json!({ "ok": true }))
            } else {
                Err(format!("card not found: {cid}"))
            }
        }
        "misarin.host3d_bedrock_card_open_actions" => {
            let cid = str_param("card_id");
            core.open_bedrock_actions_modal(&cid)
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_actions_set_filter" => {
            core.bedrock_actions_state.search = str_param("search");
            let cat = str_param("category");
            core.bedrock_actions_state.category = if cat.is_empty() { "all".into() } else { cat };
            core.rebuild_filtered_bedrock_animations();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_actions_select" => {
            let anim = str_param("animation_name");
            let is_dyn = core
                .bedrock_state
                .animations
                .iter()
                .find(|a| a.name == anim)
                .is_some_and(|a| a.is_dynamic);
            core.bedrock_actions_state.selected_animation = anim.clone();
            let cid = core.bedrock_actions_state.card_id.clone();
            if let Some(scene) = core.bedrock_scenes.get_mut(&cid) {
                scene.animation_name = anim.clone();
                scene.anim_time_sec = 0.0;
                scene.playing = is_dyn && !anim.trim().is_empty();
                if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                    card.subtitle = if anim.trim().is_empty() {
                        "无动作".into()
                    } else {
                        anim.clone()
                    };
                }
                core.schedule_bedrock_card_render(&cid);
            }
            core.schedule_bedrock_actions_render();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_card_open_bake" => {
            let cid = str_param("card_id");
            core.sync_bedrock_bake_from_card(&cid);
            core.active_dialog = DialogKind::BedrockBake;
            core.schedule_bedrock_bake_preview();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_bake_step_time" => {
            let delta = f64_param("delta_sec", 0.0);
            if core.bedrock_state.bake.animate_time {
                core.bedrock_state.bake.time_hours =
                    (core.bedrock_state.bake.time_hours + delta * 2.0).rem_euclid(24.0);
            }
            core.schedule_bedrock_bake_preview();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_bake_insert_to_canvas" => core
            .schedule_bedrock_bake_insert_to_canvas()
            .map(|()| json!({ "ok": true })),
        "misarin.apply_bedrock_bake_atmosphere" => {
            let atmosphere = match str_param("atmosphere").as_str() {
                "SunsetClouds" | "sunset_clouds" => BakeAtmosphere::SunsetClouds,
                "MoonlitNight" | "moonlit_night" => BakeAtmosphere::MoonlitNight,
                "StudioFigure" | "studio_figure" => BakeAtmosphere::StudioFigure,
                "TransparentCutout" | "transparent_cutout" => BakeAtmosphere::TransparentCutout,
                _ => BakeAtmosphere::DawnWater,
            };
            core.apply_bedrock_bake_atmosphere(atmosphere);
            Ok(json!({ "ok": true }))
        }
        "misarin.set_bedrock_bake_studio_params" => {
            let ground_material = match str_param("ground_material").as_str() {
                "WetReflective" | "wet_reflective" => BakeGroundMaterial::WetReflective,
                "StudioFloor" | "studio_floor" => BakeGroundMaterial::StudioFloor,
                "MatteGround" | "matte_ground" => BakeGroundMaterial::MatteGround,
                "TransparentShadow" | "transparent_shadow" => BakeGroundMaterial::TransparentShadow,
                _ => BakeGroundMaterial::WaterMirror,
            };
            let quality = match str_param("quality").as_str() {
                "Fast" | "fast" => BakeQuality::Fast,
                "Cinema" | "cinema" => BakeQuality::Cinema,
                "Ultra" | "ultra" => BakeQuality::Ultra,
                _ => BakeQuality::Standard,
            };
            let b = core.bedrock_state.bake.clone();
            core.set_bedrock_bake_studio_params(
                ground_material,
                quality,
                f64_param("sun_azimuth_deg", b.sun_azimuth_deg),
                f64_param("cloud_coverage", b.cloud_coverage),
                f64_param("atmosphere_density", b.atmosphere_density),
                f64_param("surface_roughness", b.surface_roughness),
                f64_param("surface_clearcoat", b.surface_clearcoat),
                f64_param("surface_metallic", b.surface_metallic),
                f64_param("edge_bevel", b.edge_bevel),
                f64_param("bloom_strength", b.bloom_strength),
                f64_param("fov_deg", b.fov_deg),
                f64_param("dof_aperture", b.dof_aperture),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_viewport_orbit" => {
            let ok = core.host3d_viewport_orbit(
                &str_param("viewport_id"),
                f64_param("dyaw_deg", 0.0),
                f64_param("dpitch_deg", 0.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_pan" => {
            let ok = core.host3d_viewport_pan(
                &str_param("viewport_id"),
                f64_param("dx_norm", 0.0),
                f64_param("dy_norm", 0.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_roll" => {
            let ok = core.host3d_viewport_roll(
                &str_param("viewport_id"),
                f64_param("droll_deg", 0.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_zoom" => {
            let ok = core.host3d_viewport_zoom(
                &str_param("viewport_id"),
                f64_param("factor", 1.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_reset" => {
            let ok = core.host3d_viewport_reset(&str_param("viewport_id"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_open_cube3d_modal" => {
            core.active_dialog = DialogKind::Cube3dText;
            core.schedule_cube3d_render();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_open_anime_pose_card" => core
            .open_anime_pose_floating_card()
            .map(|card_id| json!({ "ok": true, "card_id": card_id })),
        "misarin.host3d_open_anime_pose_studio" => core
            .open_anime_pose_studio_modal(None)
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_card_open_studio" => {
            let cid = str_param("card_id");
            core.open_anime_pose_studio_modal(if cid.is_empty() { None } else { Some(cid.as_str()) })
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_card_next_pose" => {
            let cid = str_param("card_id");
            core.anime_pose_card_next_pose(&cid);
            Ok(json!({ "ok": true, "pose_id": core.anime_pose_state.pose_id }))
        }
        "misarin.host3d_anime_pose_card_reset_camera" => {
            let cid = str_param("card_id");
            core.anime_pose_card_reset_camera(&cid);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_pose" => {
            core.anime_pose_set_pose(&str_param("pose_id"));
            Ok(json!({ "ok": true, "pose_id": core.anime_pose_state.pose_id }))
        }
        "misarin.host3d_anime_pose_set_hand_preset" => {
            let side = str_param("side");
            let side_s = if side.is_empty() { "both" } else { side.as_str() };
            core.anime_pose_set_hand_preset(side_s, &str_param("preset_id"));
            Ok(json!({
                "ok": true,
                "left_hand_preset": core.anime_pose_state.left_hand.preset_id,
                "right_hand_preset": core.anime_pose_state.right_hand.preset_id,
            }))
        }
        "misarin.host3d_anime_pose_set_hand_fingers" => {
            let side = str_param("side");
            let side_s = if side.is_empty() { "both" } else { side.as_str() };
            let base = if side_s.eq_ignore_ascii_case("right") || side_s.eq_ignore_ascii_case("r") {
                core.anime_pose_state.right_hand.clone()
            } else {
                core.anime_pose_state.left_hand.clone()
            };
            core.anime_pose_set_hand_fingers(
                side_s,
                f64_param("thumb_curl", base.thumb_curl),
                f64_param("index_curl", base.index_curl),
                f64_param("middle_curl", base.middle_curl),
                f64_param("ring_curl", base.ring_curl),
                f64_param("pinky_curl", base.pinky_curl),
                f64_param("spread", base.spread),
                f64_param("thumb_oppose", base.thumb_oppose),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_bust_preset" => {
            core.anime_pose_set_bust_preset(&str_param("preset_id"));
            Ok(json!({
                "ok": true,
                "bust_preset": core.anime_pose_state.bust_preset,
                "bust_size": core.anime_pose_state.bust_size,
                "bust_gravity": core.anime_pose_state.bust_gravity,
                "bust_cleavage": core.anime_pose_state.bust_cleavage,
            }))
        }
        "misarin.host3d_anime_pose_set_bust_params" => {
            let bs = f64_param("bust_size", core.anime_pose_state.bust_size);
            let bg = f64_param("bust_gravity", core.anime_pose_state.bust_gravity);
            let bc = f64_param("bust_cleavage", core.anime_pose_state.bust_cleavage);
            core.anime_pose_set_bust_params(bs, bg, bc);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_body_morph" => {
            core.anime_pose_set_body_morph(&str_param("morph_id"), f64_param("value", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_reset_body_shape" => {
            core.anime_pose_reset_body_shape();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_camera_preset" => {
            let preset = match str_param("preset").to_ascii_lowercase().as_str() {
                "face_front" | "facefront" => AnimePoseCameraPreset::FaceFront,
                "face_34" | "face34" => AnimePoseCameraPreset::Face34,
                "face_profile" | "faceprofile" => AnimePoseCameraPreset::FaceProfile,
                "low_angle" | "lowangle" => AnimePoseCameraPreset::LowAngle,
                "high_angle" | "highangle" => AnimePoseCameraPreset::HighAngle,
                "wide_action" | "wideaction" => AnimePoseCameraPreset::WideAction,
                _ => AnimePoseCameraPreset::FrontFull,
            };
            core.anime_pose_set_camera_preset(preset);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_lighting_preset" => {
            let preset = match str_param("preset").to_ascii_lowercase().as_str() {
                "studio" => AnimePoseLightingPreset::Studio,
                "backlight" | "rim" => AnimePoseLightingPreset::Backlight,
                "top_drama" | "topdrama" | "top" => AnimePoseLightingPreset::TopDrama,
                "moonlight" | "night" => AnimePoseLightingPreset::Moonlight,
                "neon_dual" | "neondual" | "neon" => AnimePoseLightingPreset::NeonDual,
                _ => AnimePoseLightingPreset::Sun,
            };
            core.anime_pose_set_lighting_preset(preset);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_render_mode" => {
            let mode = match str_param("mode").trim().to_ascii_lowercase().as_str() {
                "sketch" => AnimePoseRenderMode::Sketch,
                "sculpt" => AnimePoseRenderMode::Sculpt,
                "notan" => AnimePoseRenderMode::Notan,
                "lineart" | "line_art" | "line" => AnimePoseRenderMode::LineArt,
                _ => AnimePoseRenderMode::Cel,
            };
            core.anime_pose_state.render_mode = mode;
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_stylized_params" => {
            let cur = core.anime_pose_state.clone();
            let nt = f64_param("notan_threshold", cur.notan_threshold);
            if nt.is_finite() {
                core.anime_pose_state.notan_threshold =
                    crate::anime_pose_host::round_slider_2dp(nt.clamp(0.05, 0.95));
            }
            let lw = f64_param("line_width", cur.line_width);
            if lw.is_finite() {
                core.anime_pose_state.line_width =
                    crate::anime_pose_host::round_deg_1dp(lw.clamp(0.5, 4.0));
            }
            let lt = f64_param("line_threshold_deg", cur.line_threshold_deg);
            if lt.is_finite() {
                core.anime_pose_state.line_threshold_deg =
                    crate::anime_pose_host::round_deg_1dp(lt.clamp(2.0, 45.0));
            }
            core.anime_pose_state.line_shade = params
                .get("line_shade")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.line_shade);
            core.anime_pose_state.toon_steps = i64_param("toon_steps", cur.toon_steps).clamp(2, 3);
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_studio_params" => {
            let cur = core.anime_pose_state.clone();
            let sun_h = f64_param("sun_time_hours", cur.sun_time_hours).clamp(5.0, 20.0);
            core.anime_pose_state.sun_time_hours = sun_h;
            core.anime_pose_state.sun_time_label = crate::anime_pose_host::format_sun_time_label(sun_h);
            core.anime_pose_state.sun_azimuth_offset_deg =
                f64_param("sun_azimuth_offset_deg", cur.sun_azimuth_offset_deg).clamp(-180.0, 180.0);
            core.anime_pose_state.light_azimuth_deg =
                f64_param("light_azimuth_deg", cur.light_azimuth_deg).clamp(-180.0, 180.0);
            core.anime_pose_state.light_elevation_deg =
                f64_param("light_elevation_deg", cur.light_elevation_deg).clamp(-45.0, 86.0);
            core.anime_pose_state.follow_camera_light = params
                .get("follow_camera_light")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.follow_camera_light);
            core.anime_pose_state.ambient_strength =
                f64_param("ambient_strength", cur.ambient_strength).clamp(0.0, 1.0);
            core.anime_pose_state.rim_strength =
                f64_param("rim_strength", cur.rim_strength).clamp(0.0, 1.4);
            core.anime_pose_state.cel_threshold =
                f64_param("cel_threshold", cur.cel_threshold).clamp(-0.5, 0.5);
            core.anime_pose_state.fov_deg = f64_param("fov_deg", cur.fov_deg).clamp(18.0, 80.0);
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_display_flags" => {
            let cur = core.anime_pose_state.clone();
            let bool_p = |k: &str, d: bool| params.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
            core.anime_pose_state.anime_correct_enabled = bool_p("anime_correct_enabled", cur.anime_correct_enabled);
            core.anime_pose_state.anime_correct_strength =
                f64_param("anime_correct_strength", cur.anime_correct_strength).clamp(0.0, 1.5);
            core.anime_pose_state.show_outline = bool_p("show_outline", cur.show_outline);
            core.anime_pose_state.outline_width = f64_param("outline_width", cur.outline_width).clamp(0.0, 4.0);
            core.anime_pose_state.show_face_guides = bool_p("show_face_guides", cur.show_face_guides);
            core.anime_pose_state.show_body_guides = bool_p("show_body_guides", cur.show_body_guides);
            core.anime_pose_state.show_texture = bool_p("show_texture", cur.show_texture);
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_bake_options" => {
            let cur = core.anime_pose_state.clone();
            core.anime_pose_state.bake_transparent_bg = params
                .get("transparent_bg")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.bake_transparent_bg);
            if let Some(res) = params.get("resolution").and_then(|v| v.as_str()) {
                core.anime_pose_state.bake_resolution = match res.to_ascii_lowercase().as_str() {
                    "hd1080" | "1080" => AnimePoseBakeResolution::Hd1080,
                    "uhd2k" | "2k" | "2048" => AnimePoseBakeResolution::Uhd2k,
                    _ => AnimePoseBakeResolution::Canvas,
                };
            }
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_bake_insert_to_canvas" => core
            .anime_pose_bake_insert_to_canvas()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_export_png" => core
            .anime_pose_export_png(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_set_gizmo_options" => {
            let cur = core.anime_pose_state.clone();
            let bool_p = |k: &str, d: bool| params.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
            core.anime_pose_set_gizmo_options(
                bool_p("show_gizmo", cur.show_gizmo),
                bool_p("pin_feet", cur.pin_feet),
                bool_p("symmetry_mode", cur.symmetry_mode),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_camera_pan_mode" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(!core.anime_pose_state.camera_pan_mode);
            core.anime_pose_set_camera_pan_mode(enabled);
            Ok(json!({ "ok": true, "camera_pan_mode": core.anime_pose_state.camera_pan_mode }))
        }
        "misarin.host3d_anime_pose_set_camera_roll" => {
            let roll_deg = f64_param("roll_deg", 0.0);
            core.anime_pose_set_camera_roll(roll_deg);
            Ok(json!({ "ok": true, "roll_deg": core.anime_pose_state.roll_deg }))
        }
        "misarin.host3d_anime_pose_select_bone" => {
            let idx = params
                .get("bone_index")
                .and_then(|v| v.as_i64())
                .unwrap_or(-1);
            core.anime_pose_select_bone(idx);
            Ok(json!({ "ok": true, "selected_bone_index": core.anime_pose_state.selected_bone_index }))
        }
        "misarin.host3d_anime_pose_set_selected_bone_axis" => {
            let axis = params.get("axis").and_then(|v| v.as_i64()).unwrap_or(0);
            core.anime_pose_set_selected_bone_axis(axis, f64_param("deg", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_selected_limb_pole" => {
            core.anime_pose_set_selected_limb_pole(f64_param("pole_deg", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_undo" => {
            core.anime_pose_undo();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_redo" => {
            core.anime_pose_redo();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_look_at_camera" => {
            core.anime_pose_look_at_camera();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_flip_horizontal" => {
            core.anime_pose_flip_horizontal();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_mirror_side" => {
            let ltr = params
                .get("left_to_right")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            core.anime_pose_mirror_side(ltr);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_reset_part" => {
            core.anime_pose_reset_part(&str_param("part"));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_macro_contrapposto" => {
            core.anime_pose_set_macro_contrapposto(f64_param("val", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_macro_torso_arch" => {
            core.anime_pose_set_macro_torso_arch(f64_param("val", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_save_custom_pose" => core
            .anime_pose_save_custom_pose(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_apply_custom_pose" => core
            .anime_pose_apply_custom_pose(&str_param("id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_delete_custom_pose" => core
            .anime_pose_delete_custom_pose(&str_param("id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_download_pose_model" => core
            .anime_pose_download_pose_model()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_import_pose_model" => core
            .anime_pose_import_pose_model(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_fit_photo_path" => core
            .anime_pose_fit_photo_path(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_fit_photo_clipboard" => core
            .anime_pose_fit_photo_clipboard()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_set_photo_options" => {
            let cur = core.anime_pose_state.clone();
            let bool_p = |k: &str, d: bool| params.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
            core.anime_pose_set_photo_options(
                bool_p("align_camera", cur.photo_align_camera),
                bool_p("show_ref_overlay", cur.show_ref_overlay),
                f64_param("ref_overlay_opacity", cur.ref_overlay_opacity),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_clear_ref_image" => {
            core.anime_pose_clear_ref_image();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_apply_to_scene3d" => core
            .anime_pose_apply_to_scene3d()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_open_handref_studio" => core
            .open_handref_studio(None)
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_open_handref_card" => core
            .open_handref_floating_card(None)
            .map(|card_id| json!({ "ok": true, "card_id": card_id })),
        "misarin.host3d_handref_open_studio" => {
            let subj = str_param("subject");
            core.open_handref_studio(if subj.is_empty() { None } else { Some(subj.as_str()) })
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_handref_open_card" => {
            let subj = str_param("subject");
            core.open_handref_floating_card(if subj.is_empty() {
                None
            } else {
                Some(subj.as_str())
            })
            .map(|card_id| json!({ "ok": true, "card_id": card_id }))
        }
        "misarin.host3d_handref_select_torso_joint" => {
            core.handref_select_torso_joint(i64_param("joint_index", -1));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_torso_dof" => core
            .handref_set_torso_dof(i64_param("index", 0), f64_param("value_deg", 0.0))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_card_cycle_shading" => {
            let cid = str_param("card_id");
            core.handref_card_cycle_shading(&cid)
                .map(|mode| json!({ "ok": true, "shading_mode": format!("{mode:?}") }))
        }
        "misarin.host3d_handref_card_open_studio" => {
            let cid = str_param("card_id");
            core.handref_card_open_studio(&cid)
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_handref_card_bake_to_canvas" => {
            let cid = str_param("card_id");
            core.handref_card_bake_to_canvas(&cid)
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_subject" => {
            let subj = crate::handref_host::parse_subject_str(&str_param("subject"))
                .unwrap_or(HandRefSubject::Hands);
            core.handref_set_subject(subj);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_viewport_tool" => {
            let tool = match str_param("tool").to_ascii_lowercase().as_str() {
                "pull_cloth" | "pullcloth" | "pull" => HandRefViewportTool::PullCloth,
                "fine_tune_joints" | "finetunejoints" | "joints" => {
                    HandRefViewportTool::FineTuneJoints
                }
                _ => HandRefViewportTool::Orbit,
            };
            core.handref_set_viewport_tool(tool);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_camera_view_preset" => {
            let ok = core.handref_set_camera_view_preset(&str_param("preset_id"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_handref_set_camera_fov" => {
            let fov = f64_param("fov_deg", core.handref_state.camera_fov_deg);
            core.handref_set_camera_fov(fov);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_hands_mode" => {
            let mode = match str_param("mode").to_ascii_lowercase().as_str() {
                "both" | "pair" => HandRefHandsMode::Both,
                _ => HandRefHandsMode::Single,
            };
            core.handref_set_hands_mode(mode);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_single_side" => {
            let side = match str_param("side").to_ascii_lowercase().as_str() {
                "left" | "l" => HandRefHandSide::Left,
                _ => HandRefHandSide::Right,
            };
            core.handref_set_single_side(side);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_edit_side" => {
            let side = match str_param("side").to_ascii_lowercase().as_str() {
                "left" | "l" => HandRefHandSide::Left,
                _ => HandRefHandSide::Right,
            };
            core.handref_set_edit_side(side);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_hand_style" => {
            let style = match str_param("style").to_ascii_lowercase().as_str() {
                "doll" => HandRefHandStyle::Doll,
                "planar" => HandRefHandStyle::Planar,
                _ => HandRefHandStyle::Realistic,
            };
            core.handref_set_hand_style(style);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_boniness" => {
            let boniness = f64_param("boniness", core.handref_state.boniness);
            core.handref_set_boniness(boniness);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_apply_hand_preset" => core
            .handref_apply_hand_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_hand_dof" => core
            .handref_set_hand_dof(i64_param("index", 0), f64_param("value_deg", 0.0))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_reset_hand_pose" => {
            core.handref_reset_hand_pose();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_mirror_hand_pose" => {
            core.handref_mirror_hand_pose();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_refresh_models" => {
            core.handref_refresh_models();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_download_task_model" => core
            .handref_download_task_model()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_open_models_dir" => core
            .handref_open_models_dir()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_import_model_file" => core
            .handref_import_model_file(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_fit_photo_path" => core
            .handref_fit_photo_path(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_fit_photo_clipboard" => core
            .handref_fit_photo_clipboard()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_upper_figure" => {
            let fig = match str_param("figure").to_ascii_lowercase().as_str() {
                "female" | "f" => HandRefUpperFigure::Female,
                _ => HandRefUpperFigure::Male,
            };
            core.handref_set_upper_figure(fig);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_garment_kind" => {
            let kind = match str_param("kind").to_ascii_lowercase().as_str() {
                "coat" => HandRefGarmentKind::Coat,
                "down" => HandRefGarmentKind::Down,
                "pleated" => HandRefGarmentKind::Pleated,
                "skirt" => HandRefGarmentKind::Skirt,
                "trousers" => HandRefGarmentKind::Trousers,
                _ => HandRefGarmentKind::Shirt,
            };
            core.handref_set_garment_kind(kind);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_shirt_options" => {
            let fit = match str_param("fit").to_ascii_lowercase().as_str() {
                "slim" => HandRefShirtFit::Slim,
                "loose" => HandRefShirtFit::Loose,
                _ => HandRefShirtFit::Regular,
            };
            let sleeve = match str_param("sleeve").to_ascii_lowercase().as_str() {
                "short" => HandRefShirtSleeve::Short,
                _ => HandRefShirtSleeve::Long,
            };
            core.handref_set_shirt_options(fit, sleeve);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_toggle_shirt_button" => core
            .handref_toggle_shirt_button(i64_param("index", 0))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_shirt_unbuttoned_mask" => {
            core.handref_set_shirt_unbuttoned_mask(i64_param("mask", 0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_pleated_length" => {
            let len = f64_param("length_cm", core.handref_state.pleated_length_cm);
            core.handref_set_pleated_length(len);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_fabric_tuning" => {
            let stiffness = f64_param("stiffness", core.handref_state.fabric_stiffness);
            let sharpness = f64_param("sharpness", core.handref_state.fabric_sharpness);
            core.handref_set_fabric_tuning(stiffness, sharpness);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_fabric_stiffness_log2" => {
            let log2_val = f64_param("log2_val", core.handref_state.fabric_stiffness_log2);
            core.handref_set_fabric_stiffness_log2(log2_val);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_wind" => {
            let held = params
                .get("held")
                .and_then(|v| v.as_bool())
                .unwrap_or(core.handref_state.wind_held);
            let speed = f64_param("speed", core.handref_state.wind_speed);
            let azimuth = f64_param("azimuth_deg", core.handref_state.wind_azimuth_deg);
            core.handref_set_wind(speed, azimuth, held);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_apply_torso_preset" => core
            .handref_apply_torso_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_redrape_cloth" => {
            core.handref_redrape_cloth();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_cloth_sim_running" => {
            let running = params
                .get("running")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            core.handref_set_cloth_sim_running(running);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_step_cloth" => {
            core.handref_step_cloth(i64_param("frames", 4));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_save_cloth_archive" => core
            .handref_save_cloth_archive(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_load_cloth_archive" => core
            .handref_load_cloth_archive(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_delete_cloth_archive" => core
            .handref_delete_cloth_archive(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_shading_mode" => {
            let mode = match str_param("mode").to_ascii_lowercase().as_str() {
                "notan" => HandRefShadingMode::Notan,
                "lineart" | "line_art" | "line" => HandRefShadingMode::LineArt,
                _ => HandRefShadingMode::Skin,
            };
            core.handref_set_shading_mode(mode);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_shading_params" => {
            let cur = core.handref_state.clone();
            let line_shade = params
                .get("line_shade")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.line_shade);
            core.handref_set_shading_params(
                i64_param("skin_tone_index", cur.skin_tone_index),
                i64_param("bg_index", cur.bg_index),
                f64_param("notan_threshold", cur.notan_threshold),
                i64_param("toon_steps", cur.toon_steps),
                f64_param("line_width", cur.line_width),
                f64_param("line_threshold_deg", cur.line_threshold_deg),
                line_shade,
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_apply_light_preset" => core
            .handref_apply_light_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_light_params" => {
            let cur = core.handref_state.clone();
            core.handref_set_light_params(
                f64_param("azimuth_deg", cur.light_azimuth_deg),
                f64_param("elevation_deg", cur.light_elevation_deg),
                f64_param("intensity", cur.light_intensity),
                f64_param("ambient", cur.light_ambient),
                f64_param("rim", cur.light_rim),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_bake_options" => {
            let cur = core.handref_state.clone();
            let include_bg = params
                .get("include_bg")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.bake_include_bg);
            let res = match str_param("resolution").to_ascii_lowercase().as_str() {
                "r512" | "512" => HandRefBakeResolution::R512,
                "r2048" | "2048" | "2k" => HandRefBakeResolution::R2048,
                "r1024" | "1024" | "1k" => HandRefBakeResolution::R1024,
                _ => cur.bake_resolution,
            };
            core.handref_set_bake_options(res, include_bg);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_bake_to_canvas" => core
            .handref_bake_to_canvas()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_add_as_reference" => core
            .handref_add_as_reference()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_export_png" => core
            .handref_export_png(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.cube3d_set_output_size" => {
            core.cube3d_state.output_width = i64_param("width", 1600).clamp(64, 4096);
            core.cube3d_state.output_height = i64_param("height", 900).clamp(64, 4096);
            Ok(json!({ "ok": true }))
        }
        "misarin.cube3d_set_fov" => {
            core.cube3d_state.fov_deg = f64_param("fov_deg", 35.0).clamp(0.0, 120.0);
            core.schedule_cube3d_render();
            Ok(json!({ "ok": true }))
        }
        "misarin.plugin_open_floating_card" => {
            let cid = {
                let raw = str_param("card_id");
                if raw.trim().is_empty() {
                    let seq = core.next_card_seq;
                    core.next_card_seq = core.next_card_seq.wrapping_add(1);
                    format!("card_{seq}")
                } else {
                    raw
                }
            };
            let z = core.next_card_z_order;
            core.next_card_z_order += 1;
            let cascade = (core.floating_cards.len() % 8) as f64 * 28.0;
            let card = FloatingCardState {
                id: cid.clone(),
                plugin_id: str_param("plugin_id"),
                title: str_param("title"),
                subtitle: str_param("subtitle"),
                x: 28.0 + cascade,
                y: 28.0 + cascade,
                width: f64_param("width", 420.0).clamp(180.0, 1600.0),
                height: f64_param("height", 440.0).clamp(160.0, 1400.0),
                z_order: z,
                viewport_id: str_param("viewport_id"),
                viewport_revision: 0,
                viewport_url: mem_images::blank_placeholder(),
                show_zoom_slider: bool_param("show_zoom_slider", true),
                zoom: f64_param("zoom", 1.0),
                zoom_min: f64_param("zoom_min", 0.35),
                zoom_max: f64_param("zoom_max", 6.0),
                show_six_view_labels: bool_param("show_six_view_labels", false),
                actions: parse_floating_card_actions_json(&str_param("actions_json")),
            };
            if let Some(existing) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                *existing = card;
            } else {
                core.floating_cards.push(card);
            }
            crate::core_state::open_floating_card_window(&cid);
            Ok(json!({ "ok": true, "card_id": cid }))
        }
        "misarin.plugin_close_floating_card" => {
            let ok = core.close_floating_card(&str_param("card_id"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.plugin_open_modal" => {
            core.plugin_modal = PluginModalState {
                active: true,
                plugin_id: str_param("plugin_id"),
                modal_id: str_param("modal_id"),
                title: str_param("title"),
                description: str_param("description"),
                viewport_id: str_param("viewport_id"),
                viewport_revision: 0,
                viewport_url: mem_images::blank_placeholder(),
                fields: parse_plugin_modal_fields_json(&str_param("fields_json")),
                primary_action_id: str_param("primary_action_id"),
                primary_action_label: str_param("primary_action_label"),
            };
            core.active_dialog = DialogKind::PluginModal;
            Ok(json!({ "ok": true }))
        }
        "misarin.close_dialog" => {
            core.active_dialog = DialogKind::None;
            core.plugin_modal = default_plugin_modal_state();
            Ok(json!({ "ok": true }))
        }
        "misarin.import_glb_as_3d_layer" => core
            .import_glb_as_3d_layer(&str_param("path"))
            .map(|id| json!({ "ok": true, "layer_id": id })),
        "misarin.scene3d_insert_layer_from_plugin" => core
            .scene3d_insert_layer_from_plugin(
                &str_param("plugin_id"),
                &str_param("asset_rel_path"),
                &str_param("meta_rel_path"),
                &str_param("layer_name"),
            )
            .map(|id| json!({ "ok": true, "layer_id": id })),
        "misarin.scene3d_switch_plugin_model" => core
            .scene3d_switch_plugin_model(
                &str_param("asset_rel_path"),
                &str_param("meta_rel_path"),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_orbit_mode" => {
            core.scene3d_set_orbit_mode(bool_param("enabled", false));
            Ok(json!({ "ok": true }))
        }
        "misarin.scene3d_toggle_panel_expanded" => {
            core.scene3d_toggle_panel_expanded();
            Ok(json!({ "ok": true, "expanded": core.scene3d_panel_expanded }))
        }
        "misarin.scene3d_apply_camera_preset" => core
            .scene3d_apply_camera_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_preview_camera" => core
            .scene3d_preview_camera(
                f64_param("yaw_deg", 0.0),
                f64_param("pitch_deg", 0.0),
                f64_param("roll_deg", 0.0),
                f64_param("fov_deg", 35.0),
                f64_param("distance", 2.6),
                f64_param("pan_x", 0.0),
                f64_param("pan_y", 0.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_commit_camera" => core
            .scene3d_commit_camera(
                f64_param("yaw_deg", 0.0),
                f64_param("pitch_deg", 0.0),
                f64_param("roll_deg", 0.0),
                f64_param("fov_deg", 35.0),
                f64_param("distance", 2.6),
                f64_param("pan_x", 0.0),
                f64_param("pan_y", 0.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shading_mode" => core
            .scene3d_set_shading_mode(i64_param("mode", 0))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_light_preset" => core
            .scene3d_set_light_preset(i64_param("preset", 1))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_light_angles" => core
            .scene3d_set_light_angles(
                f64_param("azimuth_deg", 36.0),
                f64_param("elevation_deg", 28.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_outline" => core
            .scene3d_set_outline(bool_param("enabled", true), f64_param("width", 1.35))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_base_texture" => core
            .scene3d_set_base_texture(bool_param("enabled", true))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shading" => core
            .scene3d_set_shading(bool_param("enabled", true))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_view_morph" => core
            .scene3d_set_view_morph(bool_param("enabled", true), f64_param("strength", 1.0))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_guide" => core
            .scene3d_set_guide(
                i64_param("mode", 0),
                f64_param("opacity", 0.65),
                bool_param("above_paint", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_symmetry_x" => core
            .scene3d_set_symmetry_x(bool_param("enabled", false))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_sync_perspective_guide" => core
            .scene3d_sync_perspective_guide()
            .map(|mode| json!({ "ok": true, "mode": mode })),
        "misarin.scene3d_rasterize_layer" => core
            .scene3d_rasterize_layer(&str_param("layer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_add_paint_sublayer" => core
            .scene3d_add_paint_sublayer(&str_param("name"))
            .map(|id| json!({ "ok": true, "sublayer_id": id })),
        "misarin.scene3d_select_paint_sublayer" => core
            .scene3d_select_paint_sublayer(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_toggle_paint_sublayer_visible" => core
            .scene3d_toggle_paint_sublayer_visible(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_paint_sublayer_opacity" => core
            .scene3d_set_paint_sublayer_opacity(
                &str_param("sublayer_id"),
                f64_param("opacity", 1.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_rename_paint_sublayer" => core
            .scene3d_rename_paint_sublayer(&str_param("sublayer_id"), &str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_clear_paint_sublayer" => core
            .scene3d_clear_paint_sublayer(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_delete_paint_sublayer" => core
            .scene3d_delete_paint_sublayer(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_export_paint_sublayer_png" => core
            .scene3d_export_paint_sublayer_png(&str_param("sublayer_id"), &str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_import_paint_sublayer_png" => core
            .scene3d_import_paint_sublayer_png(&str_param("path"))
            .map(|id| json!({ "ok": true, "sublayer_id": id })),
        "misarin.scene3d_set_paint_sublayer_locked" => core
            .scene3d_set_paint_sublayer_locked(
                &str_param("sublayer_id"),
                bool_param("locked", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_face_mixer" => core
            .scene3d_set_face_mixer(
                f64_param("realistic", 0.0),
                f64_param("manga_soft", 0.0),
                f64_param("manga_hard", 0.0),
                f64_param("anime_soft", 0.0),
                f64_param("anime_hard", 0.0),
                f64_param("toon_soft", 0.0),
                f64_param("tough", 0.0),
                f64_param("chibi", 0.0),
                bool_param("limit_face_mixer", true),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_apply_style_preset" => core
            .scene3d_apply_style_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_reset_face_mixer" => core
            .scene3d_reset_face_mixer()
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_select_feature_part" => {
            core.scene3d_select_feature_part(&str_param("part"), &str_param("side"));
            Ok(json!({ "ok": true }))
        }
        "misarin.scene3d_set_facial_feature" => core
            .scene3d_set_facial_feature(
                &str_param("part"),
                &str_param("side"),
                &str_param("param"),
                f64_param("value", 0.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_reset_facial_feature" => core
            .scene3d_reset_facial_feature(&str_param("part"), &str_param("side"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_head_scale_xyz" => core
            .scene3d_set_head_scale_xyz(
                f64_param("sx", 1.0),
                f64_param("sy", 1.0),
                f64_param("sz", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_head_direction" => core
            .scene3d_set_head_direction(
                f64_param("tilt", 0.0),
                f64_param("angle", 0.0),
                f64_param("side_tilt", 0.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shading_mode_name" => core
            .scene3d_set_shading_mode_name(&str_param("mode"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_stylized_params" => core
            .scene3d_set_stylized_params(
                f64_param("notan_threshold", 0.35),
                f64_param("line_width", 1.5),
                f64_param("line_threshold_deg", 12.0),
                bool_param("line_shade", false),
                i64_param("toon_steps", 2),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_manga_perspective" => core
            .scene3d_set_manga_perspective(
                f64_param("strength", 0.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_key_light" => core
            .scene3d_set_key_light(
                bool_param("enabled", true),
                &str_param("color_hex"),
                f64_param("intensity", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_fill_light" => core
            .scene3d_set_fill_light(
                bool_param("enabled", false),
                f64_param("azimuth_deg", -55.0),
                f64_param("elevation_deg", 12.0),
                &str_param("color_hex"),
                f64_param("intensity", 0.45),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shadows" => core
            .scene3d_set_shadows(
                bool_param("enabled", false),
                f64_param("softness", 1.0),
                f64_param("strength", 0.65),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_material" => core
            .scene3d_set_material(
                &str_param("base_color_hex"),
                f64_param("opacity", 1.0),
                f64_param("roughness", 0.55),
                f64_param("metallic", 0.0),
                &str_param("glow_color_hex"),
                f64_param("glow_strength", 0.0),
                f64_param("ao_strength", 1.0),
                f64_param("normal_strength", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_guide_options" => core
            .scene3d_set_guide_options(
                bool_param("show_center_line", true),
                bool_param("show_plane_break", true),
                bool_param("show_neck_planes", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_save_template" => core
            .scene3d_save_template(&str_param("name"))
            .map(|id| json!({ "ok": true, "template_id": id })),
        "misarin.scene3d_list_templates" => {
            let list = core.scene3d_list_templates();
            Ok(json!({ "ok": true, "count": list.len() }))
        }
        "misarin.scene3d_load_template" => core
            .scene3d_load_template(
                &str_param("template_id"),
                bool_param("insert_as_new_layer", true),
            )
            .map(|id| json!({ "ok": true, "layer_id": id })),
        "misarin.scene3d_delete_template" => core
            .scene3d_delete_template(&str_param("template_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_quad_view_open" => core
            .scene3d_set_quad_view_open(bool_param("open", true))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_refresh_quad_view" => core
            .scene3d_refresh_quad_view()
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_quad_view_orbit" => core
            .scene3d_quad_view_orbit(
                &str_param("pane"),
                f64_param("dx", 0.0),
                f64_param("dy", 0.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_gizmo_mode" => {
            core.scene3d_set_gizmo_mode(&str_param("mode"));
            Ok(json!({ "ok": true }))
        }
        "misarin.scene3d_attach_body_figure" => core
            .scene3d_attach_body_figure(
                bool_param("hide_figure_head", true),
                &str_param("custom_glb_path"),
            )
            .map(|id| json!({ "ok": true, "node_id": id })),
        "misarin.scene3d_detach_body_figure" => core
            .scene3d_detach_body_figure()
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_show_parent_figure_head" => core
            .scene3d_set_show_parent_figure_head(bool_param("show", false))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_add_attachment_glb" => core
            .scene3d_add_attachment_glb(
                &str_param("path"),
                &str_param("name"),
                &str_param("anchor"),
            )
            .map(|id| json!({ "ok": true, "node_id": id })),
        "misarin.scene3d_update_attachment_transform" => core
            .scene3d_update_attachment_transform(
                &str_param("node_id"),
                f64_param("tx", 0.0),
                f64_param("ty", 0.0),
                f64_param("tz", 0.0),
                f64_param("rx", 0.0),
                f64_param("ry", 0.0),
                f64_param("rz", 0.0),
                f64_param("sx", 1.0),
                f64_param("sy", 1.0),
                f64_param("sz", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_attachment_visible" => core
            .scene3d_set_attachment_visible(
                &str_param("node_id"),
                bool_param("visible", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_remove_attachment" => core
            .scene3d_remove_attachment(&str_param("node_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_convert_lt" => core
            .scene3d_convert_lt(
                f64_param("edge_threshold", 0.28),
                f64_param("normal_threshold", 0.35),
                f64_param("line_width", 1.5),
                bool_param("extract_vector_lines", true),
                bool_param("extract_tone", true),
                i64_param("tone_levels", 3),
                f64_param("tone_lpi", 60.0),
                f64_param("tone_angle_deg", 45.0),
                &str_param("tone_dot_style"),
            )
            .map(|(line_id, tone_id)| {
                json!({ "ok": true, "line_layer_id": line_id, "tone_layer_id": tone_id })
            }),
        other => Err(format!("unsupported in-process test CLI target: {other}")),
    };
    core.sync_thumbnail_refresh_if_needed();
    core.bridge_mutated = true;
    out.map_err(|msg| bern::script::CliError::new("command_failed", msg))
}

/// Keep rin/blend imports clean when used by tests/consumers.
pub fn _verify_rin_codec_link(bytes: &[u8]) -> Result<rin::ProjectDocument, String> {
    rin::decode(bytes, None).map_err(|e| e.to_string())
}

pub fn _argb_rgba_roundtrip_helper(pixels: &[u32]) -> Vec<u32> {
    rgba_to_argb(&argb_to_rgba(pixels))
}

#[cfg(test)]
mod platform_service_tests {
    use super::*;
    use bern::platform::{self, Services, SystemFont};
    use misa_rin_protocol::misarin::{Commands, Engine};
    use std::sync::{Arc, Mutex};

    /// Serialize tests in this module that exercise process-global `native_bridge` state (`ACTIVE_CORE`, revisions).
    static BRIDGE_TEST_LOCK: Mutex<()> = Mutex::new(());

    struct MockHost {
        copied_image: Mutex<Option<String>>,
        clipboard_image: Mutex<String>,
        fonts_json: Mutex<String>,
        revealed: Mutex<Option<String>>,
    }

    impl Services for MockHost {
        fn request(&self, op: &str, first: &str, _second: &str) -> Result<String, CommandError> {
            match op {
                "copy_image" => {
                    *self.copied_image.lock().unwrap() = Some(first.to_string());
                    Ok(String::new())
                }
                "has_clipboard_image" => {
                    let has = !self.clipboard_image.lock().unwrap().trim().is_empty();
                    Ok(if has { "1" } else { "0" }.to_string())
                }
                "read_clipboard_image" => Ok(self.clipboard_image.lock().unwrap().clone()),
                "system_fonts" => Ok(self.fonts_json.lock().unwrap().clone()),
                "reveal_path" => {
                    *self.revealed.lock().unwrap() = Some(first.to_string());
                    Ok(String::new())
                }
                _ => Err(CommandError::new("platform_unavailable", "unsupported")),
            }
        }
    }

    struct ForwardHost(Arc<MockHost>);
    impl Services for ForwardHost {
        fn request(&self, op: &str, first: &str, second: &str) -> Result<String, CommandError> {
            self.0.request(op, first, second)
        }
    }

    #[test]
    fn bern_platform_clipboard_fonts_and_reveal_integration() {
        let dir =
            std::env::temp_dir().join(format!("misarin2-platform-svc-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let dummy_font = dir.join("MockComic.ttf");
        let _ = fs::write(&dummy_font, b"not-a-real-ttf");

        let host = Arc::new(MockHost {
            copied_image: Mutex::new(None),
            clipboard_image: Mutex::new(String::new()),
            fonts_json: Mutex::new(
                serde_json::to_string(&vec![SystemFont {
                    family: "MockComic".to_string(),
                    path: Some(dummy_font.to_string_lossy().into_owned()),
                }])
                .unwrap(),
            ),
            revealed: Mutex::new(None),
        });
        platform::install(ForwardHost(Arc::clone(&host)));

        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        // 1. System fonts enumeration & local path resolution via bern::platform::system_fonts()
        //    (AppState lazily omits the 800+ font list until FontPicker opens; search_fonts always reads core cache)
        assert!(engine.state().text_tool.available_fonts.is_empty());
        assert!(
            engine
                .filter_fonts("MockComic")
                .iter()
                .any(|f| f.name == "MockComic")
        );
        engine.open_dialog(DialogKind::FontPicker).unwrap();
        assert!(
            engine
                .state()
                .text_tool
                .available_fonts
                .iter()
                .any(|f| f == "MockComic")
        );
        engine.close_dialog().unwrap();
        assert!(engine.state().text_tool.available_fonts.is_empty());
        {
            let core = engine.shared_core();
            let mut guard = core.lock().unwrap();
            assert_eq!(
                guard.resolve_system_font_path("MockComic"),
                Some(dummy_font.clone())
            );
        }

        // 2. Copy selection pushes cropped PNG to bern::platform::copy_image()
        engine
            .new_canvas_with_options("剪贴板测试".into(), 16, 16, 0xFF11_2233u32 as i64)
            .unwrap();
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            let doc = g.active_doc_mut();
            let idx = doc.selected_layer_index().unwrap();
            // Paint a 4x3 red block at (2, 3) and select it.
            {
                let px = doc.layers[idx].pixels_mut();
                for y in 3..6 {
                    for x in 2..6 {
                        px[y * 16 + x] = 0xFFFF_0000;
                    }
                }
            }
            let mut mask = vec![0u8; 16 * 16];
            for y in 3..6 {
                for x in 2..6 {
                    mask[y * 16 + x] = 255;
                }
            }
            doc.set_selection_mask_owned(Some(mask));
        }
        engine.cut_selection().unwrap();
        let copied_b64 = host
            .copied_image
            .lock()
            .unwrap()
            .clone()
            .expect("cut_selection should push PNG to bern::platform::copy_image");
        let copied_png = platform::decode_base64(&copied_b64).unwrap();
        assert!(copied_png.starts_with(b"\x89PNG"));
        let decoded = decode_bitmap_or_svg(&copied_png, None).unwrap();
        assert_eq!((decoded.width, decoded.height), (4, 3));
        // Cut cleared the selected pixels on the active layer.
        {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            let layer = g.active_doc().selected_layer().unwrap();
            assert_eq!(layer.pixels[3 * 16 + 2], 0);
        }

        // 3. Paste reads PNG from bern::platform::read_clipboard_image() and places in-place at (2, 3)
        *host.clipboard_image.lock().unwrap() = copied_b64.clone();
        let layers_before = engine.state().layers.len();
        engine.paste_as_new_layer().unwrap();
        assert_eq!(engine.state().layers.len(), layers_before + 1);
        assert!(!engine.state().selection.has_selection);
        {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            let pasted = g.active_doc().selected_layer().unwrap();
            assert_eq!(pasted.pixels[3 * 16 + 2], 0xFFFF_0000);
            assert_eq!(pasted.pixels[0], 0);
        }

        // 3.5. New canvas from clipboard creates a 4x3 document containing the clipboard image
        let docs_before = engine.state().tabs.len();
        engine.new_canvas_from_clipboard().unwrap();
        assert_eq!(engine.state().tabs.len(), docs_before + 1);
        assert_eq!((engine.state().canvas_width, engine.state().canvas_height), (4, 3));
        {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            let active = g.active_doc().selected_layer().unwrap();
            assert_eq!(active.pixels[0], 0xFFFF_0000);
            assert_eq!(active.pixels.len(), 12);
        }

        // 3.6. refresh_clipboard_state tracks OS clipboard presence (touch HUD visibility)
        host.clipboard_image.lock().unwrap().clear();
        engine.refresh_clipboard_state().unwrap();
        assert!(!engine.state().touch_assist.has_clipboard);
        *host.clipboard_image.lock().unwrap() = copied_b64;
        engine.refresh_clipboard_state().unwrap();
        assert!(engine.state().touch_assist.has_clipboard);

        // 4. Reveal project in file manager calls bern::platform::reveal_in_file_manager()
        let rin_path = dir.join("sample.rin");
        engine
            .save_project_as(rin_path.to_string_lossy().into_owned())
            .unwrap();
        engine
            .reveal_project_in_file_manager(rin_path.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(
            host.revealed.lock().unwrap().as_deref(),
            Some(rin_path.to_string_lossy().as_ref())
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_dialog_nonblocking_async_preview_and_font_cache_search() {
        use std::time::{Duration, Instant};

        let dir = std::env::temp_dir().join(format!("misarin2-dialog-perf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::create_dir_all(&dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins");
        engine
            .install_plugin_from_path(
                fixtures
                    .join("minecraft-bedrock-3d")
                    .to_string_lossy()
                    .into_owned(),
            )
            .unwrap();
        engine
            .install_plugin_from_path(fixtures.join("cube-3d-text").to_string_lossy().into_owned())
            .unwrap();

        // 1. Font lists are lazily omitted from AppState when FontPicker is closed,
        //    populated when FontPicker opens, and cleared again upon close.
        assert!(engine.state().text_tool.available_fonts.is_empty());
        assert!(engine.state().text_tool.font_items.is_empty());
        engine.open_dialog(DialogKind::FontPicker).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::FontPicker);
        let initial_fonts = engine.state().text_tool.available_fonts.clone();
        let initial_items = engine.state().text_tool.font_items.clone();
        assert_eq!(initial_fonts.len(), initial_items.len());
        engine.open_dialog(DialogKind::About).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::About);
        assert!(engine.state().text_tool.font_items.is_empty());
        assert!(engine.state().text_tool.available_fonts.is_empty());
        engine.close_dialog().unwrap();

        // 2. Cube3dText reuses valid cached preview without regenerating
        engine.cube3d_render_preview().unwrap();
        let cached_cube_url = engine.state().cube3d.preview_url.url.clone();
        assert!(!mem_images::is_blank_placeholder(
            &engine.state().cube3d.preview_url
        ));
        engine.open_dialog(DialogKind::Cube3dText).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::Cube3dText);
        assert_eq!(engine.state().cube3d.preview_url.url, cached_cube_url);
        engine.close_dialog().unwrap();

        // 3. Cube3dText with blank preview returns immediately and completes asynchronously
        {
            let core = engine.shared_core();
            let mut guard = core.lock().unwrap();
            guard.cube3d_state.preview_url = mem_images::blank_placeholder();
        }
        let t0 = Instant::now();
        engine.open_dialog(DialogKind::Cube3dText).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::Cube3dText);
        // Should return before the heavy 3D render finishes synchronously
        assert!(t0.elapsed() < Duration::from_secs(1));
        let deadline = Instant::now() + Duration::from_secs(5);
        while mem_images::is_blank_placeholder(&engine.state().cube3d.preview_url)
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(15));
            engine.wake();
        }
        assert!(
            !mem_images::is_blank_placeholder(&engine.state().cube3d.preview_url),
            "Cube3dText async background render should populate preview_url"
        );
        engine.close_dialog().unwrap();

        // 4. BedrockBake refreshes asynchronously when canvas revision changes
        let old_bedrock_url = engine.state().bedrock.preview_url.url.clone();
        engine
            .new_canvas_with_options("BedrockAsync".into(), 64, 64, 0xFF22_88CCu32 as i64)
            .unwrap();
        engine.open_dialog(DialogKind::BedrockBake).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::BedrockBake);
        let deadline = Instant::now() + Duration::from_secs(5);
        while engine.state().bedrock.preview_url.url == old_bedrock_url && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(15));
            engine.wake();
        }
        assert_ne!(
            engine.state().bedrock.preview_url.url,
            old_bedrock_url,
            "BedrockBake async background render should refresh preview_url for new canvas"
        );
        engine.close_dialog().unwrap();

        // 5. Font search query returns bounded list and filters case-insensitively
        let empty_results = engine.filter_fonts("");
        assert!(empty_results.len() <= 80);
        if !engine.state().text_tool.font_family.is_empty() {
            assert!(
                empty_results
                    .iter()
                    .any(|f| f.name == engine.state().text_tool.font_family)
            );
        }

        if let Some(sample) = initial_fonts.first() {
            let needle = sample.chars().take(3).collect::<String>().to_lowercase();
            let filtered = engine.filter_fonts(&needle);
            assert!(!filtered.is_empty());
            assert!(filtered.len() <= 120);
            // Ubuntu's first family can be "AR PL UKai CN". The three-letter
            // prefix then ends in a space, which filter_fonts trims.
            assert!(
                filtered
                    .iter()
                    .all(|f| f.name.to_lowercase().contains(needle.trim()))
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn layer_summaries_top_to_bottom_and_reorder_mapping() {
        let dir = std::env::temp_dir().join(format!("misarin2-layer-order-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        let ui_names = |engine: &MisaRinEngine| -> Vec<String> {
            engine
                .state()
                .layers
                .iter()
                .map(|l| l.name.clone())
                .collect()
        };
        let doc_names = |engine: &MisaRinEngine| -> Vec<String> {
            let core = engine.shared_core();
            let guard = core.lock().unwrap();
            guard
                .active_doc()
                .layers
                .iter()
                .map(|l| l.name.clone())
                .collect()
        };

        // Initial document: top layer first in UI, background at bottom.
        assert_eq!(ui_names(&engine), vec!["图层 2", "背景"]);
        assert_eq!(doc_names(&engine), vec!["背景", "图层 2"]);

        // Adding a layer inserts above current selection (top of UI list).
        engine.add_layer().unwrap();
        assert_eq!(ui_names(&engine), vec!["图层 3", "图层 2", "背景"]);
        assert_eq!(doc_names(&engine), vec!["背景", "图层 2", "图层 3"]);

        // Dragging topmost UI layer (0) to bottom (2).
        engine.reorder_layer(0, 2).unwrap();
        assert_eq!(ui_names(&engine), vec!["图层 2", "背景", "图层 3"]);
        assert_eq!(doc_names(&engine), vec!["图层 3", "背景", "图层 2"]);

        // Dragging bottommost UI layer (2) to middle (1).
        engine.reorder_layer(2, 1).unwrap();
        assert_eq!(ui_names(&engine), vec!["图层 2", "图层 3", "背景"]);
        assert_eq!(doc_names(&engine), vec!["背景", "图层 3", "图层 2"]);

        // Out-of-bounds indices are rejected.
        assert!(engine.reorder_layer(-1, 0).is_err());
        assert!(engine.reorder_layer(0, 3).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_layer_renders_bright_checkerboard_thumbnail_immediately() {
        let dir =
            std::env::temp_dir().join(format!("misarin2-add-layer-thumb-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        engine.add_layer().unwrap();

        let new_layer_summary = &engine.state().layers[0];
        assert_eq!(new_layer_summary.name, "图层 3");
        assert!(
            !mem_images::is_blank_placeholder(&new_layer_summary.thumbnail_url),
            "newly added transparent layer must render checkerboard immediately, not 1x1 blank placeholder"
        );

        {
            let core = engine.shared_core();
            let guard = core.lock().unwrap();
            let doc = guard.active_doc();
            let new_layer = doc
                .layers
                .iter()
                .find(|l| l.id == new_layer_summary.id)
                .expect("new layer must exist");
            assert!(
                !new_layer.thumb_dirty,
                "newly added transparent layer must have thumb_dirty cleared immediately"
            );
        }

        let bytes = bern::files::read_served(&new_layer_summary.thumbnail_url.url)
            .expect("new layer thumbnail must be served immediately");
        let img = image::load_from_memory(&bytes)
            .expect("valid thumbnail PNG")
            .to_rgba8();
        assert!(
            img.width() > 1 && img.height() > 1,
            "thumbnail must be full preview dimensions, not 1x1 placeholder"
        );
        let light_px = img.get_pixel(2, 2).0;
        let dark_px = img
            .get_pixel(2 + crate::document::LAYER_THUMB_CHECKER_CELL, 2)
            .0;
        assert!(
            light_px[0] >= 240 && light_px[1] >= 240 && light_px[2] >= 240,
            "new layer light checker cell must be bright, got {light_px:?}"
        );
        assert!(
            (180..=220).contains(&dark_px[0])
                && (180..=220).contains(&dark_px[1])
                && (180..=220).contains(&dark_px[2]),
            "new layer dark checker cell must be crisp gray, got {dark_px:?}"
        );
        assert!(
            light_px[0].saturating_sub(dark_px[0]) >= 35,
            "new layer checker contrast must be >= 35"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn system_fonts_filter_hidden_private_families_and_pick_readable_default() {
        use crate::core_state::{
            discover_system_fonts, is_hidden_system_font_family, pick_default_text_font,
        };
        use misa_rin_creative::TextEngine;

        assert!(is_hidden_system_font_family(".ADT Slab Numeric"));
        assert!(is_hidden_system_font_family(".SF NS"));
        assert!(is_hidden_system_font_family("LastResort"));
        assert!(is_hidden_system_font_family("   "));
        assert!(!is_hidden_system_font_family("PingFang SC"));
        assert!(!is_hidden_system_font_family("Arial"));

        let sample = vec![
            "Academy Engraved LET".to_string(),
            "Arial".to_string(),
            "PingFang SC".to_string(),
        ];
        #[cfg(target_os = "macos")]
        assert_eq!(pick_default_text_font(&sample), "PingFang SC");

        let mut text_engine = TextEngine::new_with_system_fonts();
        let (families, _) = discover_system_fonts(&mut text_engine);
        assert!(
            families.iter().all(|f| !is_hidden_system_font_family(f)),
            "discovered font list must not contain dot-prefixed or LastResort hidden fonts"
        );
        let picked = pick_default_text_font(&families);
        assert!(
            !picked.starts_with('.'),
            "default text font must not be a hidden system font, got {picked:?}"
        );
    }

    fn test_temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "misarin2-{tag}-{}-{}",
            std::process::id(),
            now_micros()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn test_png_with_text_chunk(xml: &str) -> Vec<u8> {
        let base_rgba = vec![
            200u8, 180, 160, 255, 120, 110, 100, 255, 80, 90, 100, 255, 240, 230, 220, 255,
        ];
        let base_png = encode_png_rgba(&base_rgba, 2, 2).expect("encode base png");
        // Insert tEXt chunk immediately before the final IEND chunk (last 12 bytes).
        assert!(base_png.len() > 20);
        let split_at = base_png.len() - 12;
        let mut out = Vec::with_capacity(base_png.len() + xml.len() + 32);
        out.extend_from_slice(&base_png[..split_at]);

        let mut payload = Vec::with_capacity(7 + xml.len());
        payload.extend_from_slice(b"preset\0");
        payload.extend_from_slice(xml.as_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(b"tEXt");
        out.extend_from_slice(&payload);

        // Standard IEEE 802.3 CRC32 over chunk type + payload
        let mut crc: u32 = 0xFFFF_FFFF;
        for &b in b"tEXt".iter().chain(payload.iter()) {
            crc ^= b as u32;
            for _ in 0..8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        out.extend_from_slice(&(!crc).to_be_bytes());
        out.extend_from_slice(&base_png[split_at..]);
        out
    }

    #[test]
    fn alpha_lock_protects_transparent_pixels_across_all_paint_tools_and_roundtrips_rin() {
        use crate::document::BrushDrawParams;
        use misa_rin_engine::cpu_brush::{BrushDab, StampPoint};
        use misa_rin_formats::brush_library::BrushPreset;
        use misa_rin_formats::rin;

        let dir = test_temp_dir("alpha-lock");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(64, 64).unwrap();
        let layer_id = engine.state().selected_layer_id.clone();

        // Prepare half-opaque (left x < 32 = 0x80FF0000), half-transparent (right x >= 32 = 0x00000000)
        {
            let core = engine.shared_core();
            let mut guard = core.lock().unwrap();
            let doc = guard.active_doc_mut();
            let idx = doc.layer_index(&layer_id).unwrap();
            let px = doc.layers[idx].pixels_mut();
            px.fill(0);
            for y in 0..64usize {
                for x in 0..32usize {
                    px[y * 64 + x] = 0x80FF_0000;
                }
            }
        }

        // Enable Alpha Lock via command + verify Undo/Redo
        engine.set_layer_alpha_lock(layer_id.clone(), true).unwrap();
        assert!(engine.state().active_layer_alpha_lock);
        assert!(
            engine
                .state()
                .layers
                .iter()
                .find(|l| l.id == layer_id)
                .unwrap()
                .alpha_lock
        );
        engine.undo().unwrap();
        assert!(!engine.state().active_layer_alpha_lock);
        engine.redo().unwrap();
        assert!(engine.state().active_layer_alpha_lock);

        // Exercise Wash, BuildUp, Stamp points, Spray, Smudge, and Liquify across boundary
        {
            let core = engine.shared_core();
            let mut guard = core.lock().unwrap();
            let doc = guard.active_doc_mut();

            let mut wash_preset = BrushPreset::default();
            wash_preset.paint_mode = 0;
            let wash_params = BrushDrawParams::from_preset(&wash_preset);
            let dab = BrushDab {
                x: 32.0,
                y: 20.0,
                diameter: 24.0,
                ratio: 1.0,
                hfade: 1.0,
                vfade: 1.0,
                softness: 1.0,
                spikes: 2,
                opacity: 1.0,
                flow: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
                density: 1.0,
                randomness: 0.0,
                seed: 1,
            };
            assert!(doc.draw_brush_dabs(&layer_id, &[dab], 0xFF00_00FF, wash_params, false, None));

            let mut buildup_preset = BrushPreset::default();
            buildup_preset.paint_mode = 1;
            let buildup_params = BrushDrawParams::from_preset(&buildup_preset);
            let dab2 = BrushDab { y: 40.0, ..dab };
            assert!(doc.draw_brush_dabs(
                &layer_id,
                &[dab2],
                0xFF00_FF00,
                buildup_params,
                false,
                None
            ));

            let pt = StampPoint {
                x: 32.0,
                y: 52.0,
                radius: 8.0,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            };
            assert!(doc.draw_brush_points(
                &layer_id,
                &[pt],
                0xFFFF_FF00,
                buildup_params,
                false,
                None
            ));

            assert!(doc.draw_spray_particles(
                &layer_id,
                vec![32.0, 12.0, 10.0, 1.0],
                0xFF00_FFFF,
                0.2,
                false
            ));

            assert!(doc.apply_smudge_dab(
                &layer_id,
                Point2::new(26.0, 32.0),
                Point2::new(36.0, 32.0),
                10.0,
                0.9,
                0.2
            ));

            assert!(doc.apply_liquify_dab(
                &layer_id,
                Point2::new(26.0, 28.0),
                Point2::new(36.0, 28.0),
                10.0,
                0.9,
                0.2,
                0.3
            ));

            // Strictly verify every transparent pixel on the right remained transparent (alpha == 0)
            // and every originally 0x80-alpha pixel on the left kept alpha == 0x80!
            let idx = doc.layer_index(&layer_id).unwrap();
            let px = &doc.layers[idx].pixels;
            for y in 0..64usize {
                for x in 32..64usize {
                    let a = (px[y * 64 + x] >> 24) & 0xff;
                    assert_eq!(
                        a,
                        0,
                        "alpha lock violated at transparent ({x},{y}): {:#010x}",
                        px[y * 64 + x]
                    );
                }
                for x in 0..32usize {
                    let a = (px[y * 64 + x] >> 24) & 0xff;
                    assert_eq!(
                        a,
                        0x80,
                        "alpha lock altered original alpha at ({x},{y}): {:#010x}",
                        px[y * 64 + x]
                    );
                }
            }
            // Confirm RGB actually changed on the opaque side under the dab!
            let painted = px[20 * 64 + 28];
            assert_ne!(
                painted & 0x00FF_FFFF,
                0x00FF_0000,
                "opaque side RGB should update under alpha lock"
            );

            // Verify .rin serialization roundtrip preserves alpha_lock
            let project = doc.to_project_document();
            let encoded = rin::encode(&project).expect("encode rin");
            let decoded = rin::decode(&encoded, None).expect("decode rin");
            let restored = LiveDocument::from_project_document(decoded);
            let r_layer = restored.layers.iter().find(|l| l.id == layer_id).unwrap();
            assert!(r_layer.alpha_lock, "alpha_lock must survive .rin roundtrip");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn symmetry_painting_mirrors_vertical_horizontal_both_radial_and_exports_overlay_json() {
        use crate::core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_UP};

        let dir = test_temp_dir("symmetry-painting");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(120, 120).unwrap();
        engine
            .set_primary_color_argb(0xFFFF_0000u32 as i64)
            .unwrap();
        engine.set_pen_size(8.0).unwrap();
        engine.set_symmetry_axis(60.0, 60.0).unwrap();

        let clear_active_layer = |eng: &mut MisaRinEngine| {
            let core = eng.shared_core();
            let mut guard = core.lock().unwrap();
            let lid = guard.active_doc().selected_layer_id.clone();
            let doc = guard.active_doc_mut();
            let idx = doc.layer_index(&lid).unwrap();
            doc.layers[idx].pixels_mut().fill(0);
        };
        let pixel_alpha = |eng: &MisaRinEngine, x: usize, y: usize| -> u32 {
            let core = eng.shared_core();
            let guard = core.lock().unwrap();
            let doc = guard.active_doc();
            let idx = doc.layer_index(&doc.selected_layer_id).unwrap();
            (doc.layers[idx].pixels[y * 120 + x] >> 24) & 0xff
        };
        let tap_at = |eng: &mut MisaRinEngine, x: f64, y: f64| {
            let core = eng.shared_core();
            let mut guard = core.lock().unwrap();
            guard.handle_pointer_event_ext(
                POINTER_DOWN,
                x,
                y,
                1.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                10.0,
            );
            guard.handle_pointer_event_ext(
                POINTER_UP,
                x,
                y,
                0.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                20.0,
            );
        };

        // 1. Vertical symmetry: (20, 30) -> mirrors to (100, 30)
        clear_active_layer(&mut engine);
        engine.set_symmetry_mode(SymmetryMode::Vertical).unwrap();
        tap_at(&mut engine, 20.0, 30.0);
        assert!(pixel_alpha(&engine, 20, 30) > 0);
        assert!(
            pixel_alpha(&engine, 100, 30) > 0,
            "vertical symmetry must paint mirrored x=100"
        );
        assert_eq!(pixel_alpha(&engine, 20, 90), 0);

        // Verify overlay JSON
        {
            let core = engine.shared_core();
            let guard = core.lock().unwrap();
            let ov: Value = serde_json::from_str(&guard.build_overlay_json()).unwrap();
            assert_eq!(ov["symmetry"]["visible"], true);
            assert_eq!(ov["symmetry"]["mode"], "vertical");
            assert_eq!(ov["symmetry"]["axisX"], 60.0);
            assert_eq!(ov["symmetry"]["axisY"], 60.0);
            assert_eq!(ov["symmetry"]["lines"].as_array().unwrap().len(), 1);
        }

        // 2. Horizontal symmetry: (20, 30) -> mirrors to (20, 90)
        clear_active_layer(&mut engine);
        engine.set_symmetry_mode(SymmetryMode::Horizontal).unwrap();
        tap_at(&mut engine, 20.0, 30.0);
        assert!(pixel_alpha(&engine, 20, 30) > 0);
        assert!(
            pixel_alpha(&engine, 20, 90) > 0,
            "horizontal symmetry must paint mirrored y=90"
        );
        assert_eq!(pixel_alpha(&engine, 100, 30), 0);

        // 3. Both axes symmetry: (20, 30) -> (100, 30), (20, 90), (100, 90)
        clear_active_layer(&mut engine);
        engine.set_symmetry_mode(SymmetryMode::Both).unwrap();
        tap_at(&mut engine, 20.0, 30.0);
        assert!(pixel_alpha(&engine, 20, 30) > 0);
        assert!(pixel_alpha(&engine, 100, 30) > 0);
        assert!(pixel_alpha(&engine, 20, 90) > 0);
        assert!(pixel_alpha(&engine, 100, 90) > 0);

        // 4. Radial symmetry (N=4): (60 + 30, 60) = (90, 60) -> (60, 90), (30, 60), (60, 30)
        clear_active_layer(&mut engine);
        engine.set_symmetry_radial_count(4).unwrap();
        engine.set_symmetry_mode(SymmetryMode::Radial).unwrap();
        tap_at(&mut engine, 90.0, 60.0);
        assert!(pixel_alpha(&engine, 90, 60) > 0);
        assert!(
            pixel_alpha(&engine, 60, 90) > 0,
            "radial 90 deg replica missing"
        );
        assert!(
            pixel_alpha(&engine, 30, 60) > 0,
            "radial 180 deg replica missing"
        );
        assert!(
            pixel_alpha(&engine, 60, 30) > 0,
            "radial 270 deg replica missing"
        );

        // Toggle visibility hides guide lines in overlay_json
        engine.toggle_symmetry_visible().unwrap();
        {
            let core = engine.shared_core();
            let guard = core.lock().unwrap();
            let ov: Value = serde_json::from_str(&guard.build_overlay_json()).unwrap();
            assert_eq!(ov["symmetry"]["visible"], false);
            assert!(ov["symmetry"]["lines"].as_array().unwrap().is_empty());
        }

        let _ = fs::remove_dir_all(&dir);
    }

    fn test_base64_encode(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = *chunk.get(1).unwrap_or(&0) as u32;
            let b2 = *chunk.get(2).unwrap_or(&0) as u32;
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((n >> 6) & 0x3f) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(n & 0x3f) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    #[test]
    fn kpp_and_custom_pattern_import_populate_libraries_and_draft() {
        let dir = test_temp_dir("kpp-import");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        // Built-in 6 paper patterns must already be exposed in protocol state
        assert!(engine.state().brush_patterns.len() >= 6);
        assert!(
            engine
                .state()
                .brush_patterns
                .iter()
                .all(|p| p.preview_url.url.starts_with("data:image/png;base64,"))
        );

        // Build a KPP with embedded PNG pattern, Multiply blend, MaskedBrush, Pattern & HSV jitter
        let embedded_rgba = vec![180u8; 4 * 4 * 4];
        let embedded_png = encode_png_rgba(&embedded_rgba, 4, 4).unwrap();
        let embedded_b64 = test_base64_encode(&embedded_png);
        let xml = format!(
            r#"<!DOCTYPE params>
<Preset name="KPP Studio Ink" paintopid="paintbrush">
  <param name="brush_definition"><![CDATA[<Brush type="auto_brush" spacing="0.15"><MaskGenerator diameter="30" ratio="0.7" hfade="0.8" vfade="0.8" type="circle"/></Brush>]]></param>
  <param name="CompositeOp">multiply</param>
  <param name="OpacityValue">0.9</param>
  <param name="FlowValue">0.8</param>
  <param name="MaskingBrush/Enabled">true</param>
  <param name="MaskingBrush/CompositeOp">subtract</param>
  <param name="Texture/Pattern/Enabled">true</param>
  <param name="Texture/Pattern/Scale">1.25</param>
  <param name="Texture/Pattern/Strength">0.6</param>
  <param name="Texture/Pattern/PatternName">KPP Embedded Paper</param>
  <param name="Texture/Pattern/Pattern">{embedded_b64}</param>
  <param name="PressureHue">true</param>
  <param name="CurveHue">0,0.1;1,0.9;</param>
</Preset>"#
        );
        let kpp_bytes = test_png_with_text_chunk(&xml);
        let kpp_path = dir.join("studio_ink.kpp");
        fs::write(&kpp_path, &kpp_bytes).unwrap();

        engine
            .import_brush_file(kpp_path.to_string_lossy().into_owned())
            .unwrap();

        let draft = &engine.state().brush_editor_draft;
        assert_eq!(draft.name, "KPP Studio Ink");
        assert_eq!(draft.blend_mode, BlendMode::Multiply);
        assert!(draft.masked_brush_enabled);
        assert!(draft.pattern_enabled);
        assert!(!draft.pattern_id.is_empty());
        assert_ne!(
            draft.pattern_id, "paper_fine",
            "embedded KPP pattern must be bound"
        );
        assert!(
            engine
                .state()
                .brush_patterns
                .iter()
                .any(|p| p.id == draft.pattern_id && !p.is_builtin),
            "embedded KPP pattern must appear in brush_patterns"
        );

        // Also test standalone custom pattern import command
        let pat_path = dir.join("my_grain.png");
        fs::write(&pat_path, &embedded_png).unwrap();
        engine
            .import_brush_pattern_file(pat_path.to_string_lossy().into_owned())
            .unwrap();
        assert!(engine.state().brush_editor_draft.pattern_enabled);
        assert!(
            engine
                .state()
                .brush_editor_draft
                .pattern_id
                .contains("my_grain")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn barrel_rotation_propagates_to_stroke_sample_info_and_rotates_elliptical_dab() {
        use crate::core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP};

        let dir = test_temp_dir("barrel-rotation");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(128, 128).unwrap();
        engine
            .set_primary_color_argb(0xFFFF_0000u32 as i64)
            .unwrap();
        engine.set_pen_size(40.0).unwrap();

        // Configure an elongated elliptical brush whose rotation is driven by stylus barrel rotation
        engine
            .set_brush_draft_tip_optics(0.2, 1.0, 1.0, 2, 1.0, 0.0, false, 0.8, false, 0, true, 1.0)
            .unwrap();
        engine
            .set_brush_draft_dynamics_channel(
                "rotation".to_string(),
                true,
                "0,0;1,1;".to_string(),
                "barrelRotation".to_string(),
                0,
            )
            .unwrap();
        engine.save_brush_draft().unwrap();

        let render_dab_bbox = |eng: &mut MisaRinEngine, barrel_deg: f64| -> (usize, usize) {
            let core = eng.shared_core();
            let mut guard = core.lock().unwrap();
            let lid = guard.active_doc().selected_layer_id.clone();
            {
                let doc = guard.active_doc_mut();
                let idx = doc.layer_index(&lid).unwrap();
                doc.layers[idx].pixels_mut().fill(0);
            }
            guard.handle_pointer_event_ext(
                POINTER_DOWN,
                64.0,
                64.0,
                1.0,
                0.0,
                0.0,
                barrel_deg,
                DEVICE_STYLUS,
                0,
                10.0,
            );
            guard.handle_pointer_event_ext(
                POINTER_MOVE,
                64.2,
                64.0,
                1.0,
                0.0,
                0.0,
                barrel_deg,
                DEVICE_STYLUS,
                0,
                20.0,
            );
            let session_rot = guard
                .active_doc()
                .active_stroke
                .as_ref()
                .map(|s| s.last_barrel_rotation_deg)
                .unwrap_or(-999.0);
            assert!(
                (session_rot - barrel_deg).abs() < 1e-6,
                "ActiveStrokeSession must record barrel_rotation_deg={barrel_deg}, got {session_rot}"
            );
            guard.handle_pointer_event_ext(
                POINTER_UP,
                64.2,
                64.0,
                0.0,
                0.0,
                0.0,
                barrel_deg,
                DEVICE_STYLUS,
                0,
                30.0,
            );

            let doc = guard.active_doc();
            let idx = doc.layer_index(&lid).unwrap();
            let px = &doc.layers[idx].pixels;
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (128usize, 0usize, 128usize, 0usize);
            for y in 0..128usize {
                for x in 0..128usize {
                    if ((px[y * 128 + x] >> 24) & 0xff) > 16 {
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                }
            }
            (max_x.saturating_sub(min_x), max_y.saturating_sub(min_y))
        };

        let (w0, h0) = render_dab_bbox(&mut engine, 0.0);
        let (w90, h90) = render_dab_bbox(&mut engine, 90.0);
        assert!(
            w0 > h0 + 8,
            "0 deg elliptical dab should be wider than tall: ({w0}, {h0})"
        );
        assert!(
            h90 > w90 + 8,
            "90 deg barrel-rotated dab should be taller than wide: ({w90}, {h90})"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn curve_editor_bridge_updates_all_11_channels_and_marks_draft_modified() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = test_temp_dir("curve-bridge");
        let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();

        let channels = [
            "size",
            "opacity",
            "flow",
            "softness",
            "rotation",
            "ratio",
            "spacing",
            "scatter",
            "hue",
            "saturation",
            "value",
        ];
        for (i, ch) in channels.iter().enumerate() {
            let curve = format!(
                "0.000,0.000;0.500,{:.3};1.000,1.000;",
                0.2 + (i as f64) * 0.05
            );
            let rc = native_bridge::misarin_bridge_set_brush_curve(
                ch.as_ptr(),
                ch.len(),
                curve.as_ptr(),
                curve.len(),
            );
            assert_eq!(
                rc, 1,
                "misarin_bridge_set_brush_curve failed for channel {ch}"
            );
        }
        // Unknown channel must return 0
        let bad_ch = "nonexistent";
        let bad_cv = "0,0;1,1;";
        assert_eq!(
            native_bridge::misarin_bridge_set_brush_curve(
                bad_ch.as_ptr(),
                bad_ch.len(),
                bad_cv.as_ptr(),
                bad_cv.len(),
            ),
            0
        );
        // Null channel pointer must return 0
        assert_eq!(
            native_bridge::misarin_bridge_set_brush_curve(
                std::ptr::null(),
                0,
                bad_cv.as_ptr(),
                bad_cv.len(),
            ),
            0
        );
        assert_eq!(
            native_bridge::misarin_bridge_set_brush_curve(
                std::ptr::null(),
                4,
                bad_cv.as_ptr(),
                bad_cv.len(),
            ),
            0
        );

        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let d = &guard.brush_editor_draft;
        assert_eq!(d.size_curve, "0.000,0.000;0.500,0.200;1.000,1.000;");
        assert_eq!(d.spacing_curve, "0.000,0.000;0.500,0.500;1.000,1.000;");
        assert_eq!(d.scatter_curve, "0.000,0.000;0.500,0.550;1.000,1.000;");
        assert_eq!(d.hue_curve, "0.000,0.000;0.500,0.600;1.000,1.000;");
        assert_eq!(d.saturation_curve, "0.000,0.000;0.500,0.650;1.000,1.000;");
        assert_eq!(d.value_curve, "0.000,0.000;0.500,0.700;1.000,1.000;");
        assert!(
            d.is_modified,
            "updating curve via bridge must mark draft as modified"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn brush_preview_reflects_masked_brush_pattern_blend_and_hsv_jitter() {
        use crate::brush_preview::{brush_preview_hash, render_brush_stroke_preview_rgba};
        use misa_rin_formats::brush_library::BrushPreset;
        use misa_rin_formats::rin::CanvasLayerBlendMode;

        let dir = test_temp_dir("brush-preview-ext");
        let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();

        let base = BrushPreset::default();
        let mut fancy = BrushPreset::default();
        fancy.blend_mode = CanvasLayerBlendMode::Multiply;
        fancy.masked_brush_enabled = true;
        fancy.masked_brush_size_scale = 0.7;
        fancy.masked_brush_opacity = 0.8;
        fancy.pattern_enabled = true;
        fancy.pattern_id = Some("watercolor_cold".to_string());
        fancy.pattern_strength = 0.75;
        fancy.color_dynamics_enabled = true;
        fancy.hue_jitter = 0.6;
        fancy.saturation_jitter = 0.3;

        assert_ne!(
            brush_preview_hash(&base, 240, 48, 0xFFFF_3333),
            brush_preview_hash(&fancy, 240, 48, 0xFFFF_3333)
        );

        let pat_lib = guard.pattern_library.clone();
        let rgba = render_brush_stroke_preview_rgba(
            &fancy,
            guard.brush_library.shape_library_mut(),
            &pat_lib,
            240,
            48,
            0xFFFF_3333,
        );
        assert_eq!(rgba.len(), 240 * 48 * 4);
        let visible_pixels: Vec<[u8; 4]> = rgba
            .chunks_exact(4)
            .filter(|c| c[3] > 20)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect();
        assert!(
            !visible_pixels.is_empty(),
            "preview must contain visible pixels"
        );
        // HSV hue jitter must produce multiple distinct RGB colors across the S-curve stroke
        let first_rgb = &visible_pixels[0][..3];
        assert!(
            visible_pixels.iter().any(|p| &p[..3] != first_rgb),
            "HSV jitter preview should show color variation across stroke"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_cancel_rolls_back_snapshot_and_close_commits() {
        let dir = test_temp_dir("prefs-cancel-rollback");
        {
            let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

            let initial_locale = engine.state().preferences.locale.clone();
            let initial_theme = engine.state().preferences.theme.clone();
            let initial_brightness = engine.state().preferences.dark_brightness;
            let initial_filter = engine.state().preferences.canvas_filter_mode.clone();
            let initial_history = engine.state().preferences.history_limit;
            let initial_autosave = engine.state().preferences.autosave_cleanup_threshold_mb;
            let initial_width = engine.state().preferences.default_new_width;
            let initial_height = engine.state().preferences.default_new_height;
            let initial_perf = engine.state().perf.enabled;
            let initial_brush_larger = engine.state().keymap.brush_larger.clone();

            engine.open_dialog(DialogKind::Preferences).unwrap();
            assert_eq!(engine.state().active_dialog, DialogKind::Preferences);
            assert_eq!(
                engine.state().preferences.active_tab,
                PreferencesTab::General
            );
            engine
                .set_preferences_tab(PreferencesTab::BrushStylus)
                .unwrap();

            engine.set_locale(AppLocale::Ja).unwrap();
            engine.set_theme_mode(AppThemeMode::Light).unwrap();
            engine.set_dark_brightness(0.85).unwrap();
            engine
                .set_canvas_filter_mode(CanvasFilterMode::Nearest)
                .unwrap();
            engine.set_history_limit(90).unwrap();
            engine.set_autosave_cleanup_threshold(1200).unwrap();
            engine
                .set_default_new_canvas(2560, 1440, 0xFF11_2233)
                .unwrap();
            engine.set_perf_overlay(!initial_perf).unwrap();
            engine
                .set_shortcut("brush_larger".into(), "b".into())
                .unwrap();
            assert!(!engine.state().preferences.shortcut_conflict.is_empty());
            engine
                .set_shortcut("brush_larger".into(), "Shift+9".into())
                .unwrap();
            assert_eq!(engine.state().keymap.brush_larger, "shift+9");

            engine.cancel_preferences().unwrap();

            assert_eq!(engine.state().active_dialog, DialogKind::None);
            assert_eq!(engine.state().preferences.locale, initial_locale);
            assert_eq!(engine.state().preferences.theme, initial_theme);
            assert!((engine.state().preferences.dark_brightness - initial_brightness).abs() < 1e-6);
            assert_eq!(
                engine.state().preferences.canvas_filter_mode,
                initial_filter
            );
            assert_eq!(engine.state().preferences.history_limit, initial_history);
            assert_eq!(
                engine.state().preferences.autosave_cleanup_threshold_mb,
                initial_autosave
            );
            assert_eq!(engine.state().preferences.default_new_width, initial_width);
            assert_eq!(
                engine.state().preferences.default_new_height,
                initial_height
            );
            assert_eq!(engine.state().perf.enabled, initial_perf);
            assert_eq!(engine.state().keymap.brush_larger, initial_brush_larger);
            assert!(engine.state().preferences.shortcut_conflict.is_empty());

            // Open again: the tab always resets to General (the first sidebar item).
            engine.open_dialog(DialogKind::Preferences).unwrap();
            assert_eq!(
                engine.state().preferences.active_tab,
                PreferencesTab::General
            );
            engine.set_history_limit(75).unwrap();
            engine.set_dark_brightness(0.32).unwrap();
            engine.set_perf_overlay(true).unwrap();
            engine.close_dialog().unwrap();
            assert_eq!(engine.state().active_dialog, DialogKind::None);
            assert_eq!(engine.state().preferences.history_limit, 75);

            // Defensive cancel after close must not revert committed changes.
            engine.cancel_preferences().unwrap();
            assert_eq!(engine.state().preferences.history_limit, 75);
        }

        // Reload from disk to confirm persisted values match committed state.
        {
            let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
            assert_eq!(engine.state().preferences.history_limit, 75);
            assert!((engine.state().preferences.dark_brightness - 0.32).abs() < 1e-3);
            assert!(engine.state().perf.enabled);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_stylus_diagnostic_respects_cap_and_truncation() {
        let dir = test_temp_dir("stylus-diag-append");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        engine
            .append_stylus_diagnostic("   \n\t  ".to_string())
            .unwrap();
        assert!(engine.state().preferences.stylus_diagnostics_log.is_empty());

        let long_cjk = "压感测试".repeat(100);
        engine.append_stylus_diagnostic(long_cjk).unwrap();
        assert_eq!(engine.state().preferences.stylus_diagnostics_log.len(), 1);
        assert_eq!(
            engine.state().preferences.stylus_diagnostics_log[0]
                .chars()
                .count(),
            256
        );

        for i in 0..70 {
            engine
                .append_stylus_diagnostic(format!("LAB #{i}\np=0.500"))
                .unwrap();
        }
        let log = &engine.state().preferences.stylus_diagnostics_log;
        assert_eq!(log.len(), 64);
        assert_eq!(log.first().map(String::as_str), Some("LAB #6 p=0.500"));
        assert_eq!(log.last().map(String::as_str), Some("LAB #69 p=0.500"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_search_finds_concrete_items_and_reveals_target() {
        let dir = test_temp_dir("prefs-item-search");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        engine.open_dialog(DialogKind::Preferences).unwrap();
        assert!(!engine.state().preferences.search_active);
        assert_eq!(engine.state().preferences.search_hit_count, 0);

        // 1. Search by specific option value ("透明") -> finds DefaultCanvasBackground directly
        engine.set_preferences_search_query("透明".into()).unwrap();
        let prefs = engine.state().preferences.clone();
        assert!(prefs.search_active);
        assert!(
            prefs
                .search_setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::DefaultCanvasBackground)
        );
        assert!(
            prefs
                .search_hits
                .iter()
                .any(|h| h.id == "canvas.default_background")
        );

        // 2. Reveal setting item -> switches tab, highlights exact item, clears search
        engine
            .reveal_preference_item("canvas.default_background".into())
            .unwrap();
        // Echoing the cleared search text from TextBox.TextChanged must NOT wipe the highlight
        engine.set_preferences_search_query(String::new()).unwrap();
        let prefs = engine.state().preferences.clone();
        assert!(!prefs.search_active);
        assert_eq!(prefs.active_tab, PreferencesTab::Canvas);
        assert_eq!(
            prefs.highlighted_item,
            PreferenceItemId::DefaultCanvasBackground
        );
        assert!(prefs.highlight_seq > 0);

        // 3. Search shortcut command by key binding ("cmd+t") -> returns inline shortcut entry
        engine.set_preferences_search_query("cmd+t".into()).unwrap();
        let prefs = engine.state().preferences.clone();
        assert!(prefs.search_active);
        assert!(prefs.search_shortcut_count > 0);
        assert!(
            prefs
                .search_shortcut_entries
                .iter()
                .any(|e| e.id == "mb_free_transform")
        );

        // 4. Reveal shortcut hit -> switches to Shortcuts tab, highlights & filters that command
        engine
            .reveal_preference_item("shortcut:mb_free_transform".into())
            .unwrap();
        let prefs = engine.state().preferences.clone();
        assert!(!prefs.search_active);
        assert_eq!(prefs.active_tab, PreferencesTab::Shortcuts);
        assert_eq!(prefs.highlighted_item, PreferenceItemId::ShortcutCommand);
        assert_eq!(prefs.highlighted_shortcut_id, "mb_free_transform");
        assert!(
            prefs
                .shortcut_entries
                .iter()
                .any(|e| e.id == "mb_free_transform")
        );

        // 5. Closing Preferences clears search & highlight state
        engine.set_preferences_search_query("gamma".into()).unwrap();
        assert!(engine.state().preferences.search_active);
        engine.close_dialog().unwrap();
        assert!(!engine.state().preferences.search_active);
        assert!(engine.state().preferences.search_query.is_empty());
        assert_eq!(
            engine.state().preferences.highlighted_item,
            PreferenceItemId::None
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apple_pencil_hover_pose_altitude_tilt_and_overlay_sync() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = test_temp_dir("pencil-hover-pose");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(128, 128).unwrap();

        let ov_before = native_bridge::current_overlay_revision();
        engine
            .stylus_pointer_event(
                "hover".into(),
                48.0,
                52.0,
                0.0,
                0.0,
                0.0,
                270.0, // wraps to -90.0
                0.42,
                30.0, // altitude 30 deg -> cos(30)=0.866025
                60.0, // azimuth 60 deg -> (0.4330, 0.75)
                "stylus".into(),
                0,
                100.0,
            )
            .unwrap();

        assert!(
            native_bridge::current_overlay_revision() > ov_before,
            "stylus hover pose update must bump overlay revision"
        );
        let tel = &engine.state().stylus_telemetry;
        assert!(tel.hover_active);
        assert!((tel.hover_x - 48.0).abs() < 1e-6);
        assert!((tel.hover_y - 52.0).abs() < 1e-6);
        assert!((tel.hover_z - 0.42).abs() < 1e-6);
        assert!((tel.hover_altitude_deg - 30.0).abs() < 1e-3);
        assert!((tel.hover_azimuth_deg - 60.0).abs() < 1e-3);
        assert!(
            (tel.hover_tilt_x - (30.0f64.to_radians().cos() * 60.0f64.to_radians().cos())).abs()
                < 1e-4
        );
        assert!(
            (tel.hover_tilt_y - (30.0f64.to_radians().cos() * 60.0f64.to_radians().sin())).abs()
                < 1e-4
        );
        assert!((tel.hover_barrel_rotation_deg - (-90.0)).abs() < 1e-6);
        assert_eq!(tel.last_kind, "hover");
        assert_eq!(tel.last_device, "stylus");
        assert_eq!(tel.sample_count, 1);

        // Verify reverse conversion (tilt -> altitude/azimuth) when altitude_deg < 0.
        let (alt_rt, az_rt) =
            crate::core_state::tilt_to_altitude_azimuth(tel.hover_tilt_x, tel.hover_tilt_y);
        assert!((alt_rt - 30.0).abs() < 1e-3);
        assert!((az_rt - 60.0).abs() < 1e-3);

        // Verify overlay JSON cursor object carries all Apple Pencil fields.
        let overlay: Value = {
            let core = engine.shared_core();
            let g = core.lock().unwrap();
            serde_json::from_str(&g.build_overlay_json()).unwrap()
        };
        assert_eq!(overlay["cursor"]["visible"], true);
        assert!((overlay["cursor"]["hover_z"].as_f64().unwrap() - 0.42).abs() < 1e-6);
        assert!((overlay["cursor"]["altitude_deg"].as_f64().unwrap() - 30.0).abs() < 1e-3);
        assert!((overlay["cursor"]["azimuth_deg"].as_f64().unwrap() - 60.0).abs() < 1e-3);
        assert!(
            (overlay["cursor"]["barrel_rotation_deg"].as_f64().unwrap() - (-90.0)).abs() < 1e-6
        );
        assert_eq!(overlay["cursor"]["hover_preview_enabled"], true);

        // Cancel clears hover_z and hides hover.
        engine
            .stylus_pointer_event(
                "cancel".into(),
                48.0,
                52.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.42,
                -1.0,
                -1.0,
                "stylus".into(),
                0,
                120.0,
            )
            .unwrap();
        assert!(!engine.state().stylus_telemetry.hover_active);
        assert_eq!(engine.state().stylus_telemetry.hover_z, 0.0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apple_pencil_simulate_stroke_and_palm_rejection() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = test_temp_dir("pencil-sim-stroke");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(128, 128).unwrap();
        engine
            .set_primary_color_argb(0xFFCC_1122u32 as i64)
            .unwrap();
        engine.set_pen_size(12.0).unwrap();
        engine.set_stylus_pressure(true, 1.5).unwrap();

        // Enable pencil-only drawing (touch_drawing_enabled = false).
        engine
            .set_apple_pencil_prefs(
                PencilAction::SwitchEraser,
                PencilAction::ToggleColorPanel,
                true,
                true,
            )
            .unwrap();
        assert!(!engine.state().canvas_controls.touch_drawing_enabled);
        assert!(engine.state().stylus_telemetry.hover_preview_enabled);

        let count_ink = |eng: &MisaRinEngine| -> usize {
            let core = eng.shared_core();
            let g = core.lock().unwrap();
            let doc = g.active_doc();
            let idx = doc.layer_index(&doc.selected_layer_id).unwrap();
            doc.layers[idx]
                .pixels
                .iter()
                .filter(|&&p| ((p >> 24) & 0xff) > 16)
                .count()
        };

        // Touch stroke with respect_palm_rejection = true must be rejected.
        engine
            .stylus_simulate_stroke(
                "[[20, 20, 0.8], [60, 20, 0.8], [100, 20, 0.8]]".into(),
                "touch".into(),
                true,
            )
            .unwrap();
        assert_eq!(
            count_ink(&engine),
            0,
            "palm rejection must block touch stroke"
        );

        // Touch stroke with respect_palm_rejection = false draws WITHOUT disabling palm rejection.
        engine
            .stylus_simulate_stroke(
                "[[20, 20, 0.8], [60, 20, 0.8], [100, 20, 0.8]]".into(),
                "touch".into(),
                false,
            )
            .unwrap();
        assert!(
            count_ink(&engine) > 200,
            "simulated touch stroke should draw when palm rejection bypassed"
        );
        assert!(
            !engine.state().canvas_controls.touch_drawing_enabled,
            "touch_drawing_enabled preference must remain false"
        );

        // Object-array Apple Pencil stroke with altitude/azimuth/roll & diagnostics.
        engine.add_layer().unwrap();
        let samples = json!([
            {"x": 24.0, "y": 64.0, "pressure": 0.4, "altitude_deg": 45.0, "azimuth_deg": 90.0, "barrel_rotation_deg": 225.0, "dt_ms": 8.0},
            {"x": 64.0, "y": 64.0, "pressure": 0.9, "altitude_deg": 45.0, "azimuth_deg": 90.0, "barrel_rotation_deg": 270.0, "dt_ms": 8.0},
            {"x": 104.0, "y": 64.0, "pressure": 0.5, "altitude_deg": 45.0, "azimuth_deg": 90.0, "barrel_rotation_deg": 315.0, "dt_ms": 8.0}
        ])
        .to_string();
        engine
            .stylus_simulate_stroke(samples, "stylus".into(), true)
            .unwrap();
        assert!(count_ink(&engine) > 200);
        let tel = &engine.state().stylus_telemetry;
        assert_eq!(tel.last_device, "stylus");
        assert_eq!(tel.last_kind, "up");
        assert!((tel.last_barrel_rotation_deg - (-45.0)).abs() < 1e-6);
        assert!(
            engine
                .state()
                .preferences
                .stylus_diagnostics_log
                .iter()
                .any(|line| line.contains("roll=")),
            "stylus diagnostics must include roll angle"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apple_pencil_interactions_double_tap_squeeze_and_gestures() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = test_temp_dir("pencil-interactions");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(128, 128).unwrap();
        engine
            .set_primary_color_argb(0xFF11_88EEu32 as i64)
            .unwrap();
        engine.set_pen_size(14.0).unwrap();

        // 1. Default Double-Tap -> SwitchEraser.
        assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);
        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "default".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert_eq!(engine.state().tools.active_tool, CanvasTool::Eraser);
        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "default".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);

        // 2. SwitchPrevious between Pen and Spray.
        engine.select_tool(CanvasTool::Spray).unwrap();
        assert_eq!(engine.state().tools.active_tool, CanvasTool::Spray);
        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "switch_previous".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);
        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "switch_previous".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert_eq!(engine.state().tools.active_tool, CanvasTool::Spray);
        engine.select_tool(CanvasTool::Pen).unwrap();

        // 3. Squeeze lifecycle: began -> squeeze_active=true, cancelled -> false (no toggle), ended -> toggles color_panel_open.
        let color_open_initial = engine.state().panels.color_panel_open;
        engine
            .stylus_pencil_interaction(
                "squeeze_began".into(),
                "show_contextual_palette".into(),
                64.0,
                64.0,
                0.3,
                60.0,
                45.0,
                190.0,
            )
            .unwrap();
        assert!(engine.state().stylus_telemetry.squeeze_active);
        assert_eq!(engine.state().panels.color_panel_open, color_open_initial);
        assert!(
            (engine.state().stylus_telemetry.hover_barrel_rotation_deg - (-170.0)).abs() < 1e-6
        );

        engine
            .stylus_pencil_interaction(
                "squeeze_cancelled".into(),
                "show_contextual_palette".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert!(!engine.state().stylus_telemetry.squeeze_active);
        assert_eq!(engine.state().panels.color_panel_open, color_open_initial);

        engine
            .stylus_pencil_interaction(
                "squeeze".into(),
                "show_ink_attributes".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert_eq!(engine.state().panels.color_panel_open, !color_open_initial);

        // 4. Toggle color panel via show_color_palette alias.
        let color_open_before = engine.state().panels.color_panel_open;
        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "show_color_palette".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert_eq!(engine.state().panels.color_panel_open, !color_open_before);

        // 5. Draw stroke, test Eyedropper hover sampling, Undo action, and canvas gestures.
        engine
            .stylus_simulate_stroke(
                "[[40, 40, 1.0], [80, 40, 1.0]]".into(),
                "stylus".into(),
                true,
            )
            .unwrap();
        assert!(engine.state().can_undo);
        engine
            .set_primary_color_argb(0xFF00_0000u32 as i64)
            .unwrap();
        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "eyedropper".into(),
                60.0,
                40.0,
                0.15,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert_eq!(
            engine.state().color.primary_argb,
            0x0011_88EE,
            "eyedropper with hover pose must sample hovered canvas pixel"
        );

        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "undo".into(),
                -1.0,
                -1.0,
                0.0,
                -1.0,
                -1.0,
                0.0,
            )
            .unwrap();
        assert!(engine.state().can_redo);

        engine
            .canvas_gesture("three_finger_tap_redo".into(), 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)
            .unwrap();
        assert!(engine.state().can_undo);

        engine
            .canvas_gesture("pinch_pan_rotate".into(), 2.0, 30.0, 15.0, -10.0, 0.0, 0.0)
            .unwrap();
        assert!((engine.state().view.zoom - 2.0).abs() < 1e-3);
        assert!((engine.state().view.rotation_deg - 30.0).abs() < 1e-3);

        engine
            .canvas_gesture(
                "two_finger_flick_reset".into(),
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            )
            .unwrap();
        assert!((engine.state().view.zoom - 1.0).abs() < 1e-3);
        assert!(engine.state().view.rotation_deg.abs() < 1e-3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apple_pencil_c_abi_bridge_pointer_and_interaction() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = test_temp_dir("pencil-c-abi");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(128, 128).unwrap();
        engine.bind_native_bridge();

        let rc_hover = native_bridge::misarin_bridge_pointer_event_pencil(
            POINTER_HOVER,
            32.0,
            44.0,
            0.0,
            0.0,
            0.0,
            300.0, // wraps to -60.0
            0.25,
            45.0,
            180.0,
            DEVICE_STYLUS,
            0,
            500.0,
        );
        assert_eq!(rc_hover, 1);

        let color_open_before = engine.state().panels.color_panel_open;
        let rc_squeeze = native_bridge::misarin_bridge_pencil_interaction(
            PENCIL_INTERACTION_SQUEEZE,
            PENCIL_PHASE_ENDED,
            PENCIL_ACTION_TOGGLE_COLOR_PANEL,
            1,
            32.0,
            44.0,
            0.25,
            45.0,
            180.0,
            300.0,
        );
        assert_eq!(rc_squeeze, 1);
        engine.wake();
        assert_eq!(engine.state().panels.color_panel_open, !color_open_before);
        assert!((engine.state().stylus_telemetry.hover_barrel_rotation_deg - (-60.0)).abs() < 1e-6);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exit_confirm_mode_rules_and_save_before_exit() {
        let dir = test_temp_dir("exit-confirm-mode");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        // Default mode is AllCanvases; clean initial canvas should not prompt.
        assert_eq!(
            engine.state().preferences.exit_confirm_mode,
            ExitConfirmMode::AllCanvases
        );
        assert!(!engine.state().should_confirm_exit);

        // Mutate tab 0 so it becomes dirty.
        let tab0_id = engine.state().active_tab_id.clone();
        engine.add_layer().unwrap();
        assert!(engine.state().tabs[0].dirty);
        assert!(engine.state().should_confirm_exit);

        // Open a second clean canvas tab (tab 1 becomes active).
        engine.new_canvas(128, 128).unwrap();
        let tab1_id = engine.state().active_tab_id.clone();
        assert_ne!(tab0_id, tab1_id);
        assert!(engine.state().tabs[0].dirty);
        assert!(!engine.state().tabs[1].dirty);

        // Under AllCanvases: tab 0 is dirty, so should_confirm_exit stays true.
        assert!(engine.state().should_confirm_exit);

        // Under CurrentCanvas: active tab 1 is clean, so should_confirm_exit becomes false.
        engine
            .set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
            .unwrap();
        assert!(!engine.state().should_confirm_exit);

        // Switch back to dirty tab 0 -> CurrentCanvas prompts again.
        engine.switch_tab(tab0_id.clone()).unwrap();
        assert!(engine.state().should_confirm_exit);

        // Under Never: never prompts even when active tab is dirty.
        engine
            .set_exit_confirm_mode(ExitConfirmMode::Never)
            .unwrap();
        assert!(!engine.state().should_confirm_exit);

        // Switch to tab 1, dirty it too, and restore AllCanvases.
        engine.switch_tab(tab1_id.clone()).unwrap();
        engine.add_layer().unwrap();
        engine
            .set_exit_confirm_mode(ExitConfirmMode::AllCanvases)
            .unwrap();
        assert!(engine.state().tabs.iter().all(|t| t.dirty));
        assert!(engine.state().should_confirm_exit);
        assert!(
            engine.state().exit_confirm_message.contains('2'),
            "expected multi-canvas count in exit_confirm_message, got: {}",
            engine.state().exit_confirm_message
        );

        // CurrentCanvas save_before_exit saves ONLY the active tab (tab 1).
        engine
            .set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
            .unwrap();
        engine.save_before_exit().unwrap();
        assert!(engine.state().tabs[0].dirty);
        assert!(!engine.state().tabs[1].dirty);
        assert!(!engine.state().should_confirm_exit);

        // AllCanvases save_before_exit saves all remaining dirty tabs (tab 0).
        engine
            .set_exit_confirm_mode(ExitConfirmMode::AllCanvases)
            .unwrap();
        assert!(engine.state().should_confirm_exit);
        engine.save_before_exit().unwrap();
        assert!(engine.state().tabs.iter().all(|t| !t.dirty));
        assert!(!engine.state().should_confirm_exit);

        // Verify preference persistence across engine restarts & Preferences cancel rollback.
        engine
            .set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
            .unwrap();
        engine.open_dialog(DialogKind::Preferences).unwrap();
        engine
            .set_exit_confirm_mode(ExitConfirmMode::Never)
            .unwrap();
        assert_eq!(
            engine.state().preferences.exit_confirm_mode,
            ExitConfirmMode::Never
        );
        engine.cancel_preferences().unwrap();
        assert_eq!(
            engine.state().preferences.exit_confirm_mode,
            ExitConfirmMode::CurrentCanvas
        );

        // Preferences search finds ExitConfirmMode.
        engine.open_dialog(DialogKind::Preferences).unwrap();
        engine.set_preferences_search_query("退出".into()).unwrap();
        assert!(
            engine
                .state()
                .preferences
                .search_setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::ExitConfirmMode)
        );

        drop(engine);
        let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(
            reloaded.state().preferences.exit_confirm_mode,
            ExitConfirmMode::CurrentCanvas
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn show_tooltips_set_cancel_reset_and_persist() {
        let dir = test_temp_dir("show-tooltips");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        assert!(engine.state().preferences.show_tooltips);

        engine.set_show_tooltips(false).unwrap();
        assert!(!engine.state().preferences.show_tooltips);

        // Changing inside Preferences and cancelling rolls back to the pre-dialog value.
        engine.open_dialog(DialogKind::Preferences).unwrap();
        engine.set_show_tooltips(true).unwrap();
        assert!(engine.state().preferences.show_tooltips);
        engine.cancel_preferences().unwrap();
        assert!(!engine.state().preferences.show_tooltips);

        // Persisted false value survives engine reload.
        drop(engine);
        let mut reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(!reloaded.state().preferences.show_tooltips);

        // Resetting preferences restores show_tooltips to true.
        reloaded.reset_preferences_to_default().unwrap();
        assert!(reloaded.state().preferences.show_tooltips);

        // Preferences search locates ShowTooltips.
        reloaded.open_dialog(DialogKind::Preferences).unwrap();
        reloaded
            .set_preferences_search_query("悬停提示".into())
            .unwrap();
        assert!(
            reloaded
                .state()
                .preferences
                .search_setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::ShowTooltips)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn touch_action_bar_mode_persist_cancel_reset_and_search() {
        let dir = test_temp_dir("touch-action-bar-mode");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        assert_eq!(
            engine.state().touch_assist.bar_mode,
            TouchActionBarMode::Auto
        );

        engine
            .set_touch_action_bar_mode(TouchActionBarMode::Always)
            .unwrap();
        assert_eq!(
            engine.state().touch_assist.bar_mode,
            TouchActionBarMode::Always
        );

        // Changing inside Preferences and cancelling rolls back.
        engine.open_dialog(DialogKind::Preferences).unwrap();
        engine
            .set_touch_action_bar_mode(TouchActionBarMode::Off)
            .unwrap();
        assert_eq!(
            engine.state().touch_assist.bar_mode,
            TouchActionBarMode::Off
        );
        engine.cancel_preferences().unwrap();
        assert_eq!(
            engine.state().touch_assist.bar_mode,
            TouchActionBarMode::Always
        );

        // Persisted mode survives engine reload.
        drop(engine);
        let mut reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(
            reloaded.state().touch_assist.bar_mode,
            TouchActionBarMode::Always
        );

        // Resetting preferences restores Auto.
        reloaded.reset_preferences_to_default().unwrap();
        assert_eq!(
            reloaded.state().touch_assist.bar_mode,
            TouchActionBarMode::Auto
        );

        // Preferences search finds TouchActionBar.
        reloaded.open_dialog(DialogKind::Preferences).unwrap();
        reloaded
            .set_preferences_search_query("触屏快捷".into())
            .unwrap();
        assert!(
            reloaded
                .state()
                .preferences
                .search_setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::TouchActionBar)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn touch_modifiers_polygon_selection_and_perspective_anchor_commands() {
        let dir = test_temp_dir("touch-assist-ops");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        // 1. VectorPen Alt/Ctrl mutual exclusion & tool switch auto-clear.
        engine.select_tool(CanvasTool::VectorPen).unwrap();
        engine
            .set_touch_modifier(TouchModifierKind::Shift, true)
            .unwrap();
        engine
            .set_touch_modifier(TouchModifierKind::Alt, true)
            .unwrap();
        assert!(engine.state().touch_assist.shift_active);
        assert!(engine.state().touch_assist.alt_active);
        assert!(!engine.state().touch_assist.ctrl_active);

        engine
            .set_touch_modifier(TouchModifierKind::Ctrl, true)
            .unwrap();
        assert!(engine.state().touch_assist.ctrl_active);
        assert!(!engine.state().touch_assist.alt_active);

        engine.select_tool(CanvasTool::Selection).unwrap();
        assert!(!engine.state().touch_assist.shift_active);
        assert!(!engine.state().touch_assist.alt_active);
        assert!(!engine.state().touch_assist.ctrl_active);

        // 2. Selection square constraint (`touch_mod_shift`) does NOT hijack additive mode,
        //    whereas `set_selection_additive(true)` combines selections.
        engine
            .set_selection_params(SelectionShape::Rectangle, false, 24.0)
            .unwrap();
        // First selection at (10, 10) -> (40, 40).
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                10.0,
                10.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                10.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_MOVE,
                40.0,
                40.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                20.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_UP,
                40.0,
                40.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                30.0,
            );
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        assert!(engine.state().selection.has_selection);

        // Enable virtual Shift (1:1 aspect) with additive OFF: drawing a non-square drag (100,100)->(160,120)
        // must constrain to a square AND replace the old selection (not add to it).
        engine
            .set_touch_modifier(TouchModifierKind::Shift, true)
            .unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                100.0,
                100.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                110.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_MOVE,
                160.0,
                120.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                120.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_UP,
                160.0,
                120.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                130.0,
            );
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        let sel = engine.state().selection.clone();
        assert!(sel.has_selection);
        assert_eq!(
            sel.bounds_w, sel.bounds_h,
            "touch Shift must constrain selection to square"
        );
        assert!(
            sel.bounds_x >= 99,
            "touch Shift alone must not force additive selection"
        );

        // Now turn on additive (`set_selection_additive`) and draw at (10,10)->(30,30); bounds should expand to cover both.
        engine.set_selection_additive(true).unwrap();
        engine
            .set_touch_modifier(TouchModifierKind::Shift, false)
            .unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                10.0,
                10.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                210.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_MOVE,
                30.0,
                30.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                220.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_UP,
                30.0,
                30.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                230.0,
            );
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        assert!(engine.state().selection.bounds_x <= 11);
        assert!(engine.state().selection.bounds_x + engine.state().selection.bounds_w >= 159);

        // Copy bumps clipboard_revision and sets has_clipboard.
        let prev_clip_rev = engine.state().touch_assist.clipboard_revision;
        engine.copy_selection().unwrap();
        assert!(engine.state().touch_assist.has_clipboard);
        assert_eq!(
            engine.state().touch_assist.clipboard_revision,
            prev_clip_rev + 1
        );

        // 3. Polygon selection undo_point / commit / cancel.
        engine.deselect().unwrap();
        engine
            .set_selection_params(SelectionShape::Polygon, false, 24.0)
            .unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            for (i, (px, py)) in [(20.0, 20.0), (80.0, 20.0), (80.0, 80.0), (20.0, 80.0)]
                .into_iter()
                .enumerate()
            {
                core.handle_pointer_event_detailed_pencil(
                    POINTER_DOWN,
                    px,
                    py,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    -1.0,
                    -1.0,
                    DEVICE_STYLUS,
                    0,
                    300.0 + (i as f64) * 500.0,
                );
            }
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 4);

        engine.polygon_selection_undo_point().unwrap();
        assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 3);

        engine.polygon_selection_commit().unwrap();
        assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 0);
        assert!(engine.state().selection.has_selection);

        // Cancel in-progress polygon selection.
        engine.deselect().unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                10.0,
                10.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                3000.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                50.0,
                10.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                3500.0,
            );
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 2);
        engine.polygon_selection_cancel().unwrap();
        assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 0);
        assert!(!engine.state().selection.has_selection);

        // 4. PerspectivePen 1st anchor wake & clear command.
        engine
            .set_perspective_mode(PerspectiveMode::OnePoint)
            .unwrap();
        engine.select_tool(CanvasTool::PerspectivePen).unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            let (_changed, should_wake, _overlay) = core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                40.0,
                40.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                4000.0,
            );
            assert!(
                should_wake,
                "placing 1st PerspectivePen anchor must wake UI"
            );
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        assert!(engine.state().touch_assist.perspective_pen_has_anchor);
        engine.perspective_pen_clear_anchor().unwrap();
        assert!(!engine.state().touch_assist.perspective_pen_has_anchor);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn touch_eyedropper_trigger_samples_live_hover_or_arms_oneshot() {
        let dir = test_temp_dir("touch-eyedropper-smart");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        // Paint distinct colored pixels on the active layer:
        // (30, 30) = red (0xFFFF0000), (60, 60) = green (0xFF00FF00), (90, 90) = blue (0xFF0000FF).
        {
            let mut core = engine.inner.lock().unwrap();
            let doc = core.active_doc_mut();
            let w = doc.width as usize;
            let layer = doc.selected_layer_mut().expect("active layer");
            let pixels = std::sync::Arc::make_mut(&mut layer.pixels);
            for (x, y, argb) in [
                (30usize, 30usize, 0xFFFF_0000u32),
                (60, 60, 0xFF00_FF00),
                (90, 90, 0xFF00_00FF),
            ] {
                pixels[y * w + x] = argb;
            }
            doc.mark_full_dirty();
        }
        engine.set_primary_color_argb(0xFF11_2233).unwrap();
        engine.select_tool(CanvasTool::Pen).unwrap();

        // 1. Live stylus hover inside canvas -> immediate sample at hover cursor without arming Alt.
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_HOVER,
                30.0,
                30.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.5,
                60.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0,
            );
        }
        engine.touch_eyedropper_trigger().unwrap();
        assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x00FF_0000);
        assert!(
            !engine.state().touch_assist.alt_active,
            "direct hover sample must not leave single-shot Alt armed"
        );

        // 2. After hover ends (POINTER_CANCEL) -> arms single-shot mode; tapping again cancels it.
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_CANCEL,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                90.0,
                0.0,
                DEVICE_STYLUS,
                0,
                120.0,
            );
        }
        engine.touch_eyedropper_trigger().unwrap();
        assert!(engine.state().touch_assist.alt_active);
        engine.touch_eyedropper_trigger().unwrap();
        assert!(
            !engine.state().touch_assist.alt_active,
            "second tap while armed must cancel single-shot eyedropper"
        );

        // 3. Pure touch stroke (no hover) must NOT create a stale live hover cursor.
        engine.select_tool(CanvasTool::Bucket).unwrap();
        engine.set_primary_color_argb(0xFF11_2233).unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                90.0,
                90.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_TOUCH,
                0,
                200.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_CANCEL,
                90.0,
                90.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_TOUCH,
                0,
                210.0,
            );
        }
        engine.touch_eyedropper_trigger().unwrap();
        assert!(
            engine.state().touch_assist.alt_active,
            "pure touch without live hover must arm single-shot eyedropper"
        );

        // 4. POINTER_CANCEL during armed eyedropper rolls back color and keeps single-shot armed.
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                60.0,
                60.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_TOUCH,
                0,
                300.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_CANCEL,
                60.0,
                60.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_TOUCH,
                0,
                310.0,
            );
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x0011_2233);
        assert!(
            engine.state().touch_assist.alt_active,
            "cancelled eyedropper touch must keep single-shot armed"
        );

        // 5. Completed canvas pick samples color and auto-disarms on POINTER_UP while waking UI.
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                60.0,
                60.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_TOUCH,
                0,
                400.0,
            );
            let (_changed, should_wake, _overlay) = core.handle_pointer_event_detailed_pencil(
                POINTER_UP,
                60.0,
                60.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_TOUCH,
                0,
                420.0,
            );
            assert!(should_wake, "eyedropper POINTER_UP must wake UI");
        }
        engine.state = engine.inner.lock().unwrap().build_protocol_state();
        assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x0000_FF00);
        assert!(
            !engine.state().touch_assist.alt_active,
            "single-shot eyedropper must auto-disarm after completed canvas pick"
        );

        // 6. Works with CurvePen & PerspectivePen while preserving pending anchor.
        engine
            .set_perspective_mode(PerspectiveMode::OnePoint)
            .unwrap();
        engine.select_tool(CanvasTool::PerspectivePen).unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                40.0,
                40.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                500.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_HOVER,
                90.0,
                90.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.4,
                70.0,
                0.0,
                DEVICE_STYLUS,
                0,
                520.0,
            );
        }
        engine.touch_eyedropper_trigger().unwrap();
        assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x0000_00FF);
        assert!(
            engine.state().touch_assist.perspective_pen_has_anchor,
            "direct hover eyedropper must preserve PerspectivePen anchor"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn eraser_erase_to_intersection_e2e_preview_release_and_undo() {
        let dir = std::env::temp_dir().join(format!(
            "misa_rin_intersect_eraser_e2e_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::create_dir_all(&dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(160, 160).unwrap();

        // 1. 切换交叉线橡皮工具时同步到协议状态
        engine.select_tool(CanvasTool::IntersectEraser).unwrap();
        assert_eq!(engine.state().tools.active_tool, CanvasTool::IntersectEraser);
        assert_eq!(
            engine.state().canvas_controls.active_tool,
            CanvasTool::IntersectEraser
        );

        // 2. 用真实画笔在透明图层上画两条抗锯齿交叉线：水平线 y=80，竖线 x=80
        engine.select_tool(CanvasTool::Pen).unwrap();
        engine.set_pen_size(6.0).unwrap();
        engine.set_pen_antialias_level(2).unwrap();
        engine.set_primary_color_argb(0xFF10_1018).unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            // 水平线 (20, 80) -> (140, 80)
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN, 20.0, 80.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, DEVICE_MOUSE, 0, 10.0,
            );
            for step in 1..=12 {
                core.handle_pointer_event_detailed_pencil(
                    POINTER_MOVE,
                    20.0 + step as f64 * 10.0,
                    80.0,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    -1.0,
                    -1.0,
                    DEVICE_MOUSE,
                    0,
                    10.0 + step as f64 * 10.0,
                );
            }
            core.handle_pointer_event_detailed_pencil(
                POINTER_UP, 140.0, 80.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, DEVICE_MOUSE, 0, 150.0,
            );

            // 竖线 (80, 20) -> (80, 140)
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN, 80.0, 20.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, DEVICE_MOUSE, 0, 200.0,
            );
            for step in 1..=12 {
                core.handle_pointer_event_detailed_pencil(
                    POINTER_MOVE,
                    80.0,
                    20.0 + step as f64 * 10.0,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    -1.0,
                    -1.0,
                    DEVICE_MOUSE,
                    0,
                    200.0 + step as f64 * 10.0,
                );
            }
            core.handle_pointer_event_detailed_pencil(
                POINTER_UP, 80.0, 140.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, DEVICE_MOUSE, 0, 350.0,
            );
        }

        let alpha_at = |core: &CoreState, x: u32, y: u32| -> u8 {
            let doc = core.active_doc();
            let layer = doc.selected_layer().unwrap();
            (layer.pixels[(y * doc.width + x) as usize] >> 24) as u8
        };

        // 3. 切到独立的「交叉线橡皮」工具，按住划过上方竖线出头 (70, 45) -> (90, 45)
        engine.select_tool(CanvasTool::IntersectEraser).unwrap();
        engine.set_eraser_size(12.0).unwrap();
        {
            let mut core = engine.inner.lock().unwrap();
            assert_eq!(alpha_at(&core, 80, 45), 255, "擦除前上方竖线必须存在");
            let before_pixels = core.active_doc().selected_layer().unwrap().pixels.clone();

            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN, 70.0, 45.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, DEVICE_MOUSE, 0, 400.0,
            );
            core.handle_pointer_event_detailed_pencil(
                POINTER_MOVE, 90.0, 45.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, DEVICE_MOUSE, 0, 420.0,
            );

            // 拖拽中（松手前）：真实图层像素必须保持纹丝不动！
            assert_eq!(
                core.active_doc().selected_layer().unwrap().pixels.as_slice(),
                before_pixels.as_slice(),
                "松手前不得提前破坏真实图层像素"
            );

            // 拉取一次预览帧：确认预览回调生效且结束后图层像素依然无损还原
            let preview_had_tint = core.with_canvas_preview(|doc| {
                let w = doc.width;
                let comp = doc.composite_argb();
                let px = comp[(45 * w + 72) as usize];
                let r = (px >> 16) & 0xFF;
                let g = (px >> 8) & 0xFF;
                let a = (px >> 24) & 0xFF;
                // 白色画纸上叠加半透明珊瑚红，R 显著高于 G
                a > 0 && r > g + 30
            });
            assert!(preview_had_tint, "拖拽期间画布预览应展示半透明红色轨迹提示");
            assert_eq!(
                core.active_doc().selected_layer().unwrap().pixels.as_slice(),
                before_pixels.as_slice(),
                "预览结束后必须 100% 还原真实图层像素"
            );

            // 松手：正式执行交叉线条擦除
            core.handle_pointer_event_detailed_pencil(
                POINTER_UP, 90.0, 45.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, DEVICE_MOUSE, 0, 450.0,
            );

            // 上方整段出头（含 AA 边缘）应被彻底清除
            for y in 20..=72 {
                for x in 72..=88 {
                    assert_eq!(
                        alpha_at(&core, x, y),
                        0,
                        "松手后上方出头 ({x},{y}) 不得残留像素或 AA 灰边"
                    );
                }
            }
            // 横线与下方竖线必须完整保留
            assert_eq!(alpha_at(&core, 40, 80), 255);
            assert_eq!(alpha_at(&core, 80, 80), 255);
            assert_eq!(alpha_at(&core, 120, 80), 255);
            assert_eq!(alpha_at(&core, 80, 115), 255);
        }

        // 4. 单步 Undo 必须完整还原上方竖线，Redo 必须重新擦除
        engine.undo().unwrap();
        {
            let core = engine.inner.lock().unwrap();
            assert_eq!(alpha_at(&core, 80, 45), 255, "Undo 后上方竖线应完整还原");
        }
        engine.redo().unwrap();
        {
            let core = engine.inner.lock().unwrap();
            assert_eq!(alpha_at(&core, 80, 45), 0, "Redo 后上方竖线应重新被擦除");
            assert_eq!(alpha_at(&core, 80, 80), 255, "Redo 后交叉点横线保持完整");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn timelapse_export_blocks_modal_close_and_window_exit() {
        let dir = std::env::temp_dir().join(format!(
            "misarin_tl_lock_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::create_dir_all(&dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        {
            let mut guard = engine.inner.lock().unwrap();
            guard.appearance_tuning.exit_confirm_mode =
                misa_rin_formats::preferences::ExitConfirmMode::Never;
            guard.active_doc_mut().dirty = false;
            guard.active_dialog = DialogKind::Timelapse;
            guard.timelapse.exporting = true;
            guard.timelapse.export_stage =
                misa_rin_protocol::misarin::TimelapseExportStage::Encoding;
            guard.timelapse.export_progress = 0.64;
            guard.timelapse.export_current_frame = 576;
            guard.timelapse.export_total_frames = 900;
            assert!(guard.should_confirm_exit());
            assert!(!guard.exit_confirm_message().is_empty());
        }

        // 导出中：close_dialog 不得关闭弹窗
        engine.close_dialog().expect("close_dialog should be no-op");
        {
            let guard = engine.inner.lock().unwrap();
            assert_eq!(guard.active_dialog, DialogKind::Timelapse);
        }

        // 导出中：save_before_exit 必须拒绝退出
        let exit_err = engine
            .save_before_exit()
            .expect_err("save_before_exit should block exit during export");
        assert_eq!(exit_err.code, "timelapse_export_in_progress");

        // 导出完成后恢复正常关闭
        {
            let mut guard = engine.inner.lock().unwrap();
            guard.timelapse.exporting = false;
            guard.timelapse.export_stage = misa_rin_protocol::misarin::TimelapseExportStage::Idle;
            assert!(!guard.should_confirm_exit());
        }
        engine.close_dialog().expect("close_dialog after export");
        {
            let guard = engine.inner.lock().unwrap();
            assert_eq!(guard.active_dialog, DialogKind::None);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
