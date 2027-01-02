//! Workspace, tabs, dialogs, onboarding, undo/redo, and shortcuts command handlers.

use crate::actions::{self, WaitingDialogTarget};
use crate::core_state::layout_to_pref;
#[cfg(not(target_family = "wasm"))]
use crate::core_state::{project_lists_metadata_equal, scan_project_lists};
use crate::cube3d_host::Cube3dHost;
use crate::document::LiveDocument;
use crate::{mem_images, native_bridge};
use bern::CommandError;
use misa_rin_formats::export::encode_png_rgba;
use misa_rin_formats::rin::now_micros;
use misa_rin_protocol::misarin::{
    DialogKind, NewCanvasCategory, PreferenceItemId, PreferencesTab, ShortcutPreset,
    WorkspaceCommands as _, WorkspaceLayout,
};
use serde_json::json;
use std::sync::Arc;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Workspace, Tabs & Dialogs
    // =========================================================================

    pub(super) fn cmd_new_canvas(&mut self, width: i64, height: i64) -> Result<(), CommandError> {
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

    pub(super) fn cmd_new_canvas_with_options(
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
            core.cancel_bucket_drag_session();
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

    pub(super) fn cmd_set_new_canvas_category(
        &mut self,
        category: NewCanvasCategory,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.category = category;
            Ok(())
        })
    }

    pub(super) fn cmd_set_new_canvas_title(&mut self, title: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.title = title;
            Ok(())
        })
    }

    pub(super) fn cmd_select_new_canvas_preset(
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

    pub(super) fn cmd_set_new_canvas_width(&mut self, width: i64) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_new_canvas_height(&mut self, height: i64) -> Result<(), CommandError> {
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

    pub(super) fn cmd_swap_new_canvas_dimensions(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            std::mem::swap(&mut core.new_canvas.width, &mut core.new_canvas.height);
            core.new_canvas_aspect_ratio =
                core.new_canvas.width.max(1) as f64 / core.new_canvas.height.max(1) as f64;
            core.sync_new_canvas_preview(true);
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_new_canvas_lock_aspect(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.lock_aspect = !core.new_canvas.lock_aspect;
            if core.new_canvas.lock_aspect {
                core.new_canvas_aspect_ratio =
                    core.new_canvas.width.max(1) as f64 / core.new_canvas.height.max(1) as f64;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_new_canvas_background(
        &mut self,
        background_argb: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.new_canvas.background_argb = background_argb;
            core.ensure_new_canvas_checker_preview();
            Ok(())
        })
    }

    pub(super) fn cmd_confirm_new_canvas(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_switch_tab(&mut self, tab_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_bucket_drag_session();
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

    pub(super) fn cmd_close_tab(&mut self, tab_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_bucket_drag_session();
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

    pub(super) fn cmd_reorder_tabs(
        &mut self,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_rename_tab(
        &mut self,
        tab_id: String,
        title: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some(doc) = core.documents.iter_mut().find(|d| d.id == tab_id) else {
                return Err(CommandError::new("not_found", "未找到画布标签"));
            };
            let trimmed = title.trim();
            if trimmed.is_empty() {
                return Err(CommandError::invalid_params(
                    "document title cannot be empty",
                ));
            }
            if doc.title == trimmed {
                return Ok(());
            }
            doc.title = trimmed.to_string();
            doc.revision = doc.revision.saturating_add(1);
            doc.updated_at_micros = now_micros();
            doc.dirty = true;
            Ok(())
        })
    }

    pub(super) fn cmd_set_workspace_layout(
        &mut self,
        layout: WorkspaceLayout,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.panels.layout = layout.clone();
            core.panels.left_panel_open = true;
            core.panels.right_panel_open = true;
            core.prefs.workspace_layout = layout_to_pref(layout);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_panel(&mut self, panel_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_panel_splits(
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

    pub(super) fn cmd_open_dialog(&mut self, dialog: DialogKind) -> Result<(), CommandError> {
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
            if dialog == DialogKind::PlaidPresetEditor {
                core.open_bucket_plaid_editor_for("");
                core.sync_cpu_sampling_enabled();
                return Ok(AsyncDialogTask::None);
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
                    // Fetch host fonts without holding the core lock: the Qt
                    // bridge answers this synchronously on the UI thread.
                    let host_fonts =
                        need_fonts.then(|| bern::platform::system_fonts().unwrap_or_default());
                    let mut should_wake = false;
                    {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        if let Some(host_fonts) = host_fonts
                            && guard.system_font_paths.is_empty()
                        {
                            guard.refresh_system_fonts_with_host(host_fonts);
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
                        &mut self.sync.fonts_revision,
                        &mut self.sync.actions_fp,
                    );
                    Self::apply_runtime_log_state_fields(
                        &mut self.state,
                        self.runtime_logs.revision,
                        &self.runtime_logs.notice,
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
                        &mut self.sync.fonts_revision,
                        &mut self.sync.actions_fp,
                    );
                    Self::apply_runtime_log_state_fields(
                        &mut self.state,
                        self.runtime_logs.revision,
                        &self.runtime_logs.notice,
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

    pub(super) fn cmd_close_dialog(&mut self) -> Result<(), CommandError> {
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
                core.shortcut_query.clear();
                core.highlighted_pref_item = PreferenceItemId::None;
                core.highlighted_shortcut_id.clear();
                core.flush_preferences_sync();
            }
            if core.active_dialog == DialogKind::Timelapse {
                core.timelapse.close_preview_session();
            }
            if core.active_dialog == DialogKind::PlaidPresetEditor {
                core.close_bucket_plaid_editor();
            }
            core.external_ai_copy_notice.clear();
            core.active_dialog = DialogKind::None;
            core.sync_cpu_sampling_enabled();
            core.actions.on_dialog_cancelled(None);
            Ok(())
        })
    }

    pub(super) fn cmd_complete_onboarding(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_skip_onboarding(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_open_onboarding(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_dialog = DialogKind::Onboarding;
            core.sync_cpu_sampling_enabled();
            Ok(())
        })
    }

    pub(super) fn cmd_set_optional_feature(
        &mut self,
        feature: String,
        enabled: bool,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_apply_optional_features_preset(
        &mut self,
        preset: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            match preset.as_str() {
                "minimal" => {
                    core.appearance_tuning.feature_streamline = false;
                    core.appearance_tuning.feature_virtual_pressure = false;
                    core.appearance_tuning.feature_palette_area = false;
                    core.appearance_tuning.feature_plugins = false;
                }
                "standard" => {
                    core.appearance_tuning.feature_streamline = true;
                    core.appearance_tuning.feature_virtual_pressure = false;
                    core.appearance_tuning.feature_palette_area = true;
                    core.appearance_tuning.feature_plugins = false;
                }
                "all" => {
                    core.appearance_tuning.feature_streamline = true;
                    core.appearance_tuning.feature_virtual_pressure = true;
                    core.appearance_tuning.feature_palette_area = true;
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

    pub(super) fn cmd_set_toolbar_tool_visible(
        &mut self,
        tool_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !misa_rin_formats::preferences::DEFAULT_TOOLBAR_TOOL_ORDER
                .contains(&tool_id.as_str())
            {
                return Err(CommandError::new("unknown_toolbar_tool", tool_id));
            }
            if core
                .appearance_tuning
                .set_toolbar_tool_visible(&tool_id, visible)
            {
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_reorder_toolbar_tool(
        &mut self,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if from_index < 0 || to_index < 0 {
                return Ok(());
            }
            if core
                .appearance_tuning
                .reorder_toolbar_tool(from_index as usize, to_index as usize)
            {
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_apply_toolbar_preset(&mut self, preset: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.apply_toolbar_preset(&preset) {
                return Err(CommandError::new("unknown_toolbar_preset", preset));
            }
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_reset_toolbar_config(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.reset_toolbar_config();
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_perf_overlay(&mut self, enabled: bool) -> Result<(), CommandError> {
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

    pub(super) fn cmd_undo(&mut self) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.perform_undo();
            Ok(())
        })
    }

    pub(super) fn cmd_redo(&mut self) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.perform_redo();
            Ok(())
        })
    }

    pub(super) fn cmd_set_shortcut_query(&mut self, query: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.shortcut_query == query {
                return Ok(());
            }
            core.shortcut_query = query;
            core.highlighted_shortcut_id.clear();
            Ok(())
        })
    }

    pub(super) fn cmd_set_shortcut(
        &mut self,
        id: String,
        keys: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| core.change_shortcut(&id, &keys, false))
    }

    pub(super) fn cmd_reset_shortcut(&mut self, id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.reset_shortcut(&id))
    }

    pub(super) fn cmd_reassign_shortcut(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some((id, keys)) = core.shortcut_offer.take() {
                core.change_shortcut(&id, &keys, true)?;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_import_shortcuts(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.import_shortcuts(&path))
    }

    pub(super) fn cmd_export_shortcuts(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| core.export_shortcuts(&path))
    }

    pub(super) fn cmd_reset_shortcuts(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| core.reset_shortcuts())
    }

    pub(super) fn cmd_set_shortcut_preset(
        &mut self,
        preset: ShortcutPreset,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| core.set_shortcut_preset(preset))
    }
}
