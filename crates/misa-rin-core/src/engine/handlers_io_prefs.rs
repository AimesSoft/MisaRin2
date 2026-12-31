//! Project save/open/export, autosave, preferences, and runtime log command handlers.

use crate::actions::{self, WaitingDialogTarget};
use crate::core_state::{
    canvas_filter_mode_to_pref, dark_tone_to_pref, exit_confirm_mode_to_pref, layout_from_pref,
    locale_to_pref, theme_to_pref,
};
use crate::document::LiveDocument;
use crate::{file_io, native_bridge};
use bern::CommandError;
use misa_rin_formats::export::{
    BitmapFormat, ExportMode, ExportOptions, ResampleFilter, export_document,
    import_image_as_document,
};
use misa_rin_formats::preferences::{AppPreferences, AppearanceTuning};
use misa_rin_formats::psd_export::export_psd_bytes;
use misa_rin_formats::rin::{self, now_micros};
use misa_rin_formats::sai2::export_sai2_bytes;
use misa_rin_protocol::misarin::{
    AppLocale, AppThemeMode, BitmapExportFormat, CanvasFilterMode, DarkThemeTone, DialogKind,
    ExitConfirmMode, ExportDialogState, ExportModeKind, PreferenceItemId, PreferencesTab,
    ResampleMode, RuntimeLogLevel, SystemCommands as _,
};
use serde_json::json;
use std::path::{Path, PathBuf};

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // File I/O, Autosave & Project Management
    // =========================================================================

    pub(super) fn cmd_save_project(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_save_before_exit(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_save_project_as(&mut self, path: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_open_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(true, |core| Self::open_file_into_core(core, &path))
    }

    pub(super) fn cmd_drop_files(&mut self, paths: Vec<String>) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            for p in paths {
                Self::open_file_into_core(core, &p)?;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_confirm_svg_raster_import(
        &mut self,
        raster_size_px: i64,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_update_export_options(
        &mut self,
        options: ExportDialogState,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.export_options = options;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_set_export_params(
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

    pub(super) fn cmd_export_artwork(&mut self, output_path: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_export_artwork_to_photos(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_export_psd(&mut self, output_path: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_export_sai2(&mut self, output_path: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_trigger_autosave(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_refresh_projects(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.refresh_project_lists();
            Ok(())
        })
    }

    pub(super) fn cmd_delete_autosave_projects(
        &mut self,
        paths: Vec<String>,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_cleanup_autosaves(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_reveal_project(&mut self, path_or_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.reveal_project_in_file_manager(&path_or_id)
        })
    }

    // =========================================================================
    // Preferences (v45)
    // =========================================================================

    pub(super) fn cmd_set_preferences_tab(
        &mut self,
        tab: PreferencesTab,
    ) -> Result<(), CommandError> {
        self.runtime_logs.notice.clear();
        self.with_core(false, |core| {
            core.preferences_tab = tab;
            core.preferences_search_query.clear();
            core.highlighted_pref_item = PreferenceItemId::None;
            core.highlighted_shortcut_id.clear();
            core.sync_cpu_sampling_enabled();
            Ok(())
        })
    }

    pub(super) fn cmd_set_preferences_search_query(
        &mut self,
        query: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_reveal_preference_item(
        &mut self,
        item_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let locale = core.effective_locale_tag();
            if let Some(target) = crate::preferences_search::resolve_preference_target(
                &item_id,
                locale,
                &core.shortcut_profile,
            ) {
                if core.active_dialog != DialogKind::Preferences {
                    core.capture_preferences_snapshot_if_none();
                    core.active_dialog = DialogKind::Preferences;
                }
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

    pub(super) fn cmd_set_locale(&mut self, locale: AppLocale) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.locale_override = locale_to_pref(locale);
            core.save_preferences_best_effort();
            core.refresh_for_locale_change();
            Ok(())
        })
    }

    pub(super) fn cmd_set_theme_mode(&mut self, theme: AppThemeMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.theme_mode = theme_to_pref(theme);
            core.save_preferences_best_effort();
            core.refresh_brush_previews();
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_set_use_system_dynamic_color(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_dark_theme_tone(
        &mut self,
        tone: DarkThemeTone,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_dark_brightness(&mut self, brightness: f64) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_canvas_filter_mode(
        &mut self,
        mode: CanvasFilterMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.canvas_filter_mode = canvas_filter_mode_to_pref(mode);
            core.save_preferences_best_effort();
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_set_exit_confirm_mode(
        &mut self,
        mode: ExitConfirmMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.exit_confirm_mode = exit_confirm_mode_to_pref(mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_show_tooltips(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.show_tooltips = enabled;
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            native_bridge::bump_overlay_revision();
            native_bridge::bump_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_set_history_limit(&mut self, limit: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let clamped = if limit <= 0 {
                misa_rin_formats::preferences::HISTORY_LIMIT_AUTO
            } else {
                limit.clamp(
                    misa_rin_formats::preferences::MIN_HISTORY_LIMIT as i64,
                    misa_rin_formats::preferences::MAX_HISTORY_LIMIT as i64,
                ) as u16
            };
            core.prefs.history_limit = clamped;
            for doc in &mut core.documents {
                doc.trim_history(clamped as usize);
            }
            if clamped == misa_rin_formats::preferences::HISTORY_LIMIT_AUTO {
                core.enforce_auto_history_global_budget();
            }
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_history_limit_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        let t = (pos / 254.0).clamp(0.0, 1.0);
        let raw = 5.0 + t * (200.0 - 5.0);
        let snapped = ((raw / 5.0).round() as i64 * 5).clamp(5, 200);
        self.set_history_limit(snapped)
    }

    pub(super) fn cmd_set_autosave_cleanup_threshold(
        &mut self,
        threshold_mb: i64,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_autosave_cleanup_threshold_track_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        let t = (pos / 254.0).clamp(0.0, 1.0);
        let raw = 100.0 + t * (5000.0 - 100.0);
        let snapped = ((raw / 50.0).round() as i64 * 50).clamp(100, 5000);
        self.set_autosave_cleanup_threshold(snapped)
    }

    pub(super) fn cmd_set_default_new_canvas(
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

    pub(super) fn cmd_set_default_new_width_track_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_default_new_height_track_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_clear_stylus_diagnostics(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.stylus_diagnostics_log.clear();
            Ok(())
        })
    }

    pub(super) fn cmd_append_stylus_diagnostic(
        &mut self,
        entry: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.push_stylus_diagnostic(&entry);
            Ok(())
        })
    }

    pub(super) fn cmd_copy_render_diagnostics(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_runtime_log_level(
        &mut self,
        level: RuntimeLogLevel,
    ) -> Result<(), CommandError> {
        bern::logs::set_level(Self::to_bern_log_level(level));
        self.runtime_logs.revision = self.runtime_logs.revision.saturating_add(1);
        self.runtime_logs.notice.clear();
        self.sync_runtime_log_state_fields();
        self.sync.last_wake_quiet = false;
        Ok(())
    }

    pub(super) fn cmd_clear_runtime_logs(&mut self) -> Result<(), CommandError> {
        bern::logs::clear();
        self.runtime_logs.synced_tail_sig = Self::current_log_tail_sig();
        self.runtime_logs.revision = self.runtime_logs.revision.saturating_add(1);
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
        self.runtime_logs.notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    pub(super) fn cmd_copy_runtime_logs(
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
            self.runtime_logs.notice = notice.clone();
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
        self.runtime_logs.notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    pub(super) fn cmd_copy_runtime_log_line(&mut self, line: String) -> Result<(), CommandError> {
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
        self.runtime_logs.notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    pub(super) fn cmd_export_runtime_logs(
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
        self.runtime_logs.notice = notice.clone();
        self.with_core(false, |core| {
            core.status_notice = notice;
            Ok(())
        })
    }

    pub(super) fn cmd_copy_external_ai_prompt(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_reset_preferences_to_default(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_cancel_preferences(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.preferences_search_query.clear();
            core.shortcut_query.clear();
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
}
