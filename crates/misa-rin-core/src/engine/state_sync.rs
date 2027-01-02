//! Incremental UI/overlay/viewport state synchronization, `misarin::Engine`,
//! `misarin::Queries`, runtime log helpers, and command palette queries.

use crate::actions;
use crate::core_state::CoreState;
use crate::native_bridge;
use bern::CommandError;
use bern::prelude::Answer;
use misa_rin_protocol::misarin::{
    self, CanvasTool, CommandPaletteEntry, DialogKind, NamedOption, RuntimeLogEntry,
    RuntimeLogLevel, RuntimeLogSnapshot, State, TextOrientation,
};
use std::sync::Arc;

use super::MisaRinEngine;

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
    bucket_drag_active: bool,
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
            bucket_drag_active: core.bucket_drag_session.is_some(),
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
    pub(super) fn with_core<T>(
        &mut self,
        bump_canvas: bool,
        f: impl FnOnce(&mut CoreState) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        self.with_core_raw(bump_canvas, |core| {
            core.flush_pending_property_transactions();
            f(core)
        })
    }

    pub(super) fn with_core_raw<T>(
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
            guard.sync_crop();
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
                    guard.enforce_auto_history_global_budget();
                    guard.active_doc_mut().mark_present_full_dirty();
                } else {
                    let cur_history_rev = guard.active_doc().history_revision;
                    if cur_history_rev != prev_history_rev {
                        guard.enforce_auto_history_global_budget();
                    }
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
                            || (now_ms - self.sync.last_replay_timelapse_ms).abs() >= 120.0;
                        if allow_tl {
                            if guard.actions.is_replaying {
                                self.sync.last_replay_timelapse_ms = now_ms;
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
                self.sync.render_backend_gen = native_bridge::render_backend_generation();
                self.state = guard.build_protocol_state_reusing(
                    Some(&mut self.state),
                    &mut self.sync.fonts_revision,
                    &mut self.sync.actions_fp,
                );
                Self::apply_runtime_log_state_fields(
                    &mut self.state,
                    self.runtime_logs.revision,
                    &self.runtime_logs.notice,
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
}

impl misarin::Engine for MisaRinEngine {
    fn state(&self) -> &State {
        &self.state
    }

    fn wake(&mut self) {
        let waker = bern::wake::waker();
        if self.runtime_logs.subscription.is_none() {
            if let Some(log_waker) = waker.clone() {
                self.runtime_logs.subscription = Some(bern::logs::subscribe_waker(log_waker));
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
        if log_tail_sig != self.runtime_logs.synced_tail_sig {
            self.runtime_logs.synced_tail_sig = log_tail_sig;
            self.runtime_logs.revision = self.runtime_logs.revision.saturating_add(1);
            logs_updated = true;
        }
        if self.state.runtime_log_level != log_level_now {
            logs_updated = true;
        }
        let mut opened_any = false;
        let mut actions_pixels_changed = false;
        let mut actions_overlay_changed = false;
        let mut actions_viewport_changed = false;
        // The clipboard probe calls into the Qt platform host, which services
        // clipboard access synchronously on the UI thread. Do it before taking
        // the core lock so a UI pointer/hover event waiting on this lock can
        // still return to the event loop and complete the platform request.
        let clipboard_probe = {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.begin_os_clipboard_image_probe(false)
        };
        let clipboard_probe_result = clipboard_probe.then(bern::platform::has_clipboard_image);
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

            if let Some(result) = clipboard_probe_result
                && guard.apply_os_clipboard_image_probe(result)
            {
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
                    guard.sync_bucket_texture_plugins();
                    changed = true;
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
                self.sync.render_backend_gen = backend_gen;
                self.state = guard.build_protocol_state_reusing(
                    Some(&mut self.state),
                    &mut self.sync.fonts_revision,
                    &mut self.sync.actions_fp,
                );
                Self::apply_runtime_log_state_fields(
                    &mut self.state,
                    self.runtime_logs.revision,
                    &self.runtime_logs.notice,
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
                self.sync.last_wake_quiet = false;
            } else {
                // Multiple track changes in one frame publish one snapshot of the latest
                // size. A commit may have already published it before this wake.
                self.sync.last_wake_quiet = true;
                if logs_updated {
                    Self::apply_runtime_log_state_fields(
                        &mut self.state,
                        self.runtime_logs.revision,
                        &self.runtime_logs.notice,
                    );
                    self.sync.last_wake_quiet = false;
                }
                if size_updated {
                    let tools = guard.tool_settings();
                    let display = CoreState::brush_size_display(&tools);
                    if self.state.tools != tools {
                        self.state.tools = tools;
                        self.sync.last_wake_quiet = false;
                    }
                    if self.state.brush_size_display != display {
                        self.state.brush_size_display = display;
                        self.sync.last_wake_quiet = false;
                    }
                }
                if backend_gen != self.sync.render_backend_gen {
                    self.sync.render_backend_gen = backend_gen;
                    let render_diag = guard.render_diag();
                    if self.state.render_diag != render_diag {
                        self.state.render_diag = render_diag;
                        self.sync.last_wake_quiet = false;
                    }
                }
            }
            if perf_updated {
                let perf = guard.perf_metrics(self.state.canvas_revision);
                if self.state.perf != perf {
                    self.state.perf = perf;
                    self.sync.last_wake_quiet = false;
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
        self.sync.last_wake_quiet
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

    pub(super) fn to_bern_log_level(level: RuntimeLogLevel) -> bern::logs::Level {
        match level {
            RuntimeLogLevel::Trace => bern::logs::Level::Trace,
            RuntimeLogLevel::Debug => bern::logs::Level::Debug,
            RuntimeLogLevel::Info => bern::logs::Level::Info,
            RuntimeLogLevel::Warn => bern::logs::Level::Warn,
            RuntimeLogLevel::Error => bern::logs::Level::Error,
        }
    }

    pub(super) fn from_bern_log_level(level: bern::logs::Level) -> RuntimeLogLevel {
        match level {
            bern::logs::Level::Trace => RuntimeLogLevel::Trace,
            bern::logs::Level::Debug => RuntimeLogLevel::Debug,
            bern::logs::Level::Info => RuntimeLogLevel::Info,
            bern::logs::Level::Warn => RuntimeLogLevel::Warn,
            bern::logs::Level::Error => RuntimeLogLevel::Error,
        }
    }

    pub(super) fn runtime_log_level_label(level: bern::logs::Level) -> &'static str {
        match level {
            bern::logs::Level::Trace => "TRACE",
            bern::logs::Level::Debug => "DEBUG",
            bern::logs::Level::Info => "INFO",
            bern::logs::Level::Warn => "WARN",
            bern::logs::Level::Error => "ERROR",
        }
    }

    pub(super) fn format_log_time(timestamp_ms: i64) -> String {
        let total_secs = timestamp_ms.div_euclid(1_000);
        let millis = timestamp_ms.rem_euclid(1_000);
        let sec_of_day = total_secs.rem_euclid(86_400);
        let hour = sec_of_day / 3_600;
        let minute = (sec_of_day % 3_600) / 60;
        let second = sec_of_day % 60;
        format!("{hour:02}:{minute:02}:{second:02}.{millis:03}")
    }

    pub(super) fn current_log_tail_sig() -> (u64, u64) {
        let page = bern::logs::query(&bern::logs::LogQuery::tail(1));
        let tail_entry_seq = page.entries.last().map(|entry| entry.seq).unwrap_or(0);
        (page.latest_seq, tail_entry_seq)
    }

    pub(super) fn build_runtime_log_query(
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

    pub(super) fn apply_runtime_log_state_fields(state: &mut State, revision: i64, notice: &str) {
        state.runtime_log_revision = revision;
        state.runtime_log_level = Self::from_bern_log_level(bern::logs::level());
        state.runtime_log_notice = notice.to_string();
    }

    pub(super) fn sync_runtime_log_state_fields(&mut self) {
        Self::apply_runtime_log_state_fields(
            &mut self.state,
            self.runtime_logs.revision,
            &self.runtime_logs.notice,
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
            core.panels.command_palette_close_revision =
                core.panels.command_palette_close_revision.saturating_add(1);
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
