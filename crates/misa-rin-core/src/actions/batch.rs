//! Photoshop-style Batch processor (`OpenedFiles` / `Folder` sources; `None` / `SaveAndClose` /
//! `Folder` destinations).

use std::path::{Path, PathBuf};

use bern::CommandError;
use misa_rin_formats::{
    export::{
        BitmapFormat, ExportMode, ExportOptions, ResampleFilter, export_document,
        import_image_as_document,
    },
    rin,
};
use misa_rin_protocol::misarin::{
    BatchDestinationKind, BatchProcessState, BatchSourceKind, BitmapExportFormat, DialogKind,
};

use crate::core_state::CoreState;
use crate::document::LiveDocument;
use crate::file_io;

use super::playback::advance_actions;
use super::{ActiveBatch, ActivePlayback, BatchTarget, PlaybackPhase};

pub fn start_batch_action(
    core: &mut CoreState,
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
    if core.actions.is_recording {
        core.actions.stop_recording();
    }
    let action = if !set_id.trim().is_empty() {
        core.actions
            .find_set(&set_id)
            .and_then(|s| s.actions.iter().find(|a| a.id == action_id))
            .or_else(|| core.actions.find_action(&action_id))
            .cloned()
    } else {
        core.actions.find_action(&action_id).cloned()
    }
    .ok_or_else(|| CommandError::new("not_found", format!("未找到批处理动作: {action_id}")))?;

    let items: Vec<BatchTarget> = match source_kind {
        BatchSourceKind::OpenedFiles => core
            .documents
            .iter()
            .map(|d| BatchTarget::OpenTab {
                tab_id: d.id.clone(),
                display_name: d.title.clone(),
            })
            .collect(),
        BatchSourceKind::Folder => {
            let trimmed = source_folder.trim();
            if trimmed.is_empty() {
                return Err(CommandError::invalid_params("批处理源文件夹不能为空"));
            }
            let folder_url = if file_io::is_url_target(trimmed) {
                trimmed.to_string()
            } else {
                #[cfg(not(target_family = "wasm"))]
                {
                    let p = Path::new(trimmed);
                    if !p.is_dir() {
                        return Err(CommandError::new(
                            "not_a_folder",
                            format!("源文件夹不存在: {trimmed}"),
                        ));
                    }
                    bern::resources::file_url(p)
                }
                #[cfg(target_family = "wasm")]
                {
                    trimmed.to_string()
                }
            };

            let mut entries = if include_subfolders {
                bern::files::walk(&folder_url, |e| !e.name.starts_with('.'))?
            } else {
                bern::files::list(&folder_url)?
            };
            entries.sort_by(|a, b| a.path.cmp(&b.path));
            entries
                .into_iter()
                .filter(|e| !e.folder && is_batch_supported_extension(&e.name))
                .map(|e| BatchTarget::File {
                    url: e.url,
                    display_name: e.name,
                })
                .collect()
        }
    };

    if dest_kind == BatchDestinationKind::Folder {
        let trimmed_dest = dest_folder.trim();
        if trimmed_dest.is_empty() {
            return Err(CommandError::invalid_params("批处理目标文件夹不能为空"));
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let local_dest =
                bern::files::file_path(trimmed_dest).unwrap_or_else(|| PathBuf::from(trimmed_dest));
            std::fs::create_dir_all(&local_dest)
                .map_err(|e| CommandError::new("io_error", format!("无法创建目标文件夹: {e}")))?;
        }
    }

    if items.is_empty() {
        core.actions.batch_state = BatchProcessState {
            running: false,
            total_files: 0,
            processed_files: 0,
            failed_files: 0,
            current_file: String::new(),
            last_report: "批处理结束：未找到可处理的文件".to_string(),
            last_error: String::new(),
        };
        core.status_notice = "批处理未找到可处理的文件".to_string();
        return Ok(());
    }

    let original_active_tab_id = Some(core.active_doc().id.clone());
    let total_files = items.len() as i64;
    core.actions.last_error.clear();
    core.actions.active_playback = None;
    core.actions.is_replaying = true;
    core.actions.batch_state = BatchProcessState {
        running: true,
        total_files,
        processed_files: 0,
        failed_files: 0,
        current_file: String::new(),
        last_report: String::new(),
        last_error: String::new(),
    };
    core.actions.active_batch = Some(ActiveBatch {
        action_id: action.id,
        action_name: action.name,
        items,
        current_index: 0,
        opened_temp_tab_id: None,
        current_source_url: None,
        dest_kind,
        dest_folder,
        export_format,
        file_prefix,
        file_suffix,
        stop_on_error,
        processed_files: 0,
        failed_files: 0,
        errors: Vec::new(),
        original_active_tab_id,
    });
    if core.active_dialog == DialogKind::BatchProcess {
        core.active_dialog = DialogKind::None;
    }

    advance_actions(core);
    Ok(())
}

fn is_batch_supported_extension(file_name: &str) -> bool {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "bmp"
            | "gif"
            | "tif"
            | "tiff"
            | "rin"
            | "psd"
            | "sai2"
            | "svg"
    )
}

pub(super) fn advance_batch_queue(core: &mut CoreState) -> bool {
    let Some(batch_snapshot) = core.actions.active_batch.clone() else {
        return false;
    };
    if batch_snapshot.current_index >= batch_snapshot.items.len() {
        // All items done!
        let processed = batch_snapshot.processed_files;
        let failed = batch_snapshot.failed_files;
        let total = batch_snapshot.items.len();
        let report = format!(
            "批处理「{}」完成：成功 {processed} / 共 {total} 个文件，失败 {failed} 个",
            batch_snapshot.action_name
        );
        if let Some(orig_id) = batch_snapshot.original_active_tab_id {
            if let Some(pos) = core.documents.iter().position(|d| d.id == orig_id) {
                core.active_doc_index = pos;
            }
        }
        core.actions.active_batch = None;
        core.actions.is_replaying = false;
        core.actions.batch_state.running = false;
        core.actions.batch_state.processed_files = processed;
        core.actions.batch_state.failed_files = failed;
        core.actions.batch_state.current_file.clear();
        core.actions.batch_state.last_report = report.clone();
        core.actions.status_message = report.clone();
        core.status_notice = report;
        return true;
    }

    let item = batch_snapshot.items[batch_snapshot.current_index].clone();
    let display_name = match &item {
        BatchTarget::OpenTab { display_name, .. } | BatchTarget::File { display_name, .. } => {
            display_name.clone()
        }
    };
    core.actions.batch_state.current_file = display_name.clone();

    let open_res: Result<(Option<String>, Option<String>), String> = match &item {
        BatchTarget::OpenTab { tab_id, .. } => {
            if let Some(pos) = core.documents.iter().position(|d| d.id == *tab_id) {
                core.active_doc_index = pos;
                let path = core.active_doc().path.clone();
                Ok((None, path))
            } else {
                Err(format!("标签页已关闭: {display_name}"))
            }
        }
        BatchTarget::File { url, .. } => open_batch_file_into_core(core, url)
            .map(|()| (Some(core.active_doc().id.clone()), Some(url.clone())))
            .map_err(|e| e.message),
    };

    match open_res {
        Ok((temp_tab_id, source_url)) => {
            if let Some(b) = core.actions.active_batch.as_mut() {
                b.opened_temp_tab_id = temp_tab_id;
                b.current_source_url = source_url;
            }
            let action = match core.actions.find_action(&batch_snapshot.action_id).cloned() {
                Some(a) => a,
                None => {
                    finalize_current_batch_item(
                        core,
                        Err(format!("未找到动作: {}", batch_snapshot.action_id)),
                    );
                    return true;
                }
            };
            core.actions.active_playback = Some(ActivePlayback {
                action_id: action.id,
                action_name: action.name,
                steps: action.steps,
                next_index: 0,
                current_step_id: None,
                phase: PlaybackPhase::Running,
            });
            true
        }
        Err(err_msg) => {
            finalize_current_batch_item(core, Err(err_msg));
            true
        }
    }
}

fn open_batch_file_into_core(core: &mut CoreState, path_str: &str) -> Result<(), CommandError> {
    let ext = file_io::extension_lower(path_str);
    if ext == "svg" {
        let bytes = file_io::read_bytes(path_str)?;
        let display_name = file_io::display_name(path_str);
        let stem = Path::new(&display_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("SVG");
        let project = import_image_as_document(
            &bytes,
            Some(stem),
            Some(core.svg_raster_size_px.clamp(16, 16384) as u32),
            false,
        )
        .map_err(|e| CommandError::new("svg_import_failed", e.to_string()))?;
        let mut doc = LiveDocument::from_project_document(project);
        doc.path = Some(path_str.to_string());
        core.documents.push(doc);
        core.active_doc_index = core.documents.len() - 1;
        return Ok(());
    }
    crate::engine::MisaRinEngine::open_file_into_core(core, path_str)?;
    if core.active_doc().path.is_none() {
        core.active_doc_mut().path = Some(path_str.to_string());
    }
    Ok(())
}

pub(super) fn finalize_current_batch_item(core: &mut CoreState, play_res: Result<(), String>) {
    let Some(batch_info) = core.actions.active_batch.clone() else {
        return;
    };
    let current_item = batch_info.items.get(batch_info.current_index).cloned();
    let display_name = current_item
        .as_ref()
        .map(|it| match it {
            BatchTarget::OpenTab { display_name, .. } | BatchTarget::File { display_name, .. } => {
                display_name.clone()
            }
        })
        .unwrap_or_else(|| "untitled".to_string());

    let mut item_result = play_res;

    if item_result.is_ok() {
        item_result = match batch_info.dest_kind {
            BatchDestinationKind::None => Ok(()),
            BatchDestinationKind::SaveAndClose => {
                let save_res =
                    save_batch_current_doc(core, batch_info.current_source_url.as_deref());
                close_batch_tab_if_needed(core, batch_info.opened_temp_tab_id.as_deref(), true);
                save_res
            }
            BatchDestinationKind::Folder => {
                let save_res = export_batch_current_doc_to_folder(
                    core,
                    &display_name,
                    &batch_info.dest_folder,
                    batch_info.export_format.clone(),
                    &batch_info.file_prefix,
                    &batch_info.file_suffix,
                );
                close_batch_tab_if_needed(core, batch_info.opened_temp_tab_id.as_deref(), false);
                save_res
            }
        };
    } else {
        // Close temporary tab on error so we don't leak tabs across large folders.
        close_batch_tab_if_needed(core, batch_info.opened_temp_tab_id.as_deref(), false);
    }

    let should_stop = if let Some(b) = core.actions.active_batch.as_mut() {
        b.opened_temp_tab_id = None;
        b.current_source_url = None;
        b.current_index += 1;
        match item_result {
            Ok(()) => {
                b.processed_files += 1;
                core.actions.batch_state.processed_files = b.processed_files;
                false
            }
            Err(err) => {
                b.failed_files += 1;
                b.errors.push(format!("{display_name}: {err}"));
                core.actions.batch_state.failed_files = b.failed_files;
                core.actions.batch_state.last_error = format!("{display_name}: {err}");
                b.stop_on_error
            }
        }
    } else {
        false
    };

    if should_stop {
        if let Some(b) = core.actions.active_batch.take() {
            let report = format!(
                "批处理遇错中止：已成功 {} 个，失败 {} 个（最后错误: {}）",
                b.processed_files, b.failed_files, core.actions.batch_state.last_error
            );
            core.actions.batch_state.running = false;
            core.actions.batch_state.current_file.clear();
            core.actions.batch_state.last_report = report.clone();
            core.actions.is_replaying = false;
            core.actions.status_message = report.clone();
            core.status_notice = report;
        }
    }
}

pub(super) fn save_batch_current_doc(
    core: &mut CoreState,
    source_url: Option<&str>,
) -> Result<(), String> {
    let target = source_url
        .map(ToString::to_string)
        .or_else(|| core.active_doc().path.clone());

    if let Some(ref target_str) = target {
        let ext = file_io::extension_lower(target_str);
        if ext == "rin" {
            let project = core.active_doc_mut().to_project_document();
            let bytes = rin::encode(&project).map_err(|e| e.to_string())?;
            file_io::write_bytes(target_str, &bytes).map_err(|e| e.message)?;
            core.active_doc_mut().mark_saved();
            return Ok(());
        }
        let bitmap_format = if ext == "webp" {
            BitmapFormat::Webp
        } else {
            BitmapFormat::Png
        };
        let project = core.active_doc_mut().export_document_view();
        let opts = ExportOptions {
            mode: ExportMode::Bitmap,
            width: Some(project.settings.width.round().max(1.0) as u32),
            height: Some(project.settings.height.round().max(1.0) as u32),
            scale: 1.0,
            bitmap_format,
            resample: ResampleFilter::Bilinear,
            webp_lossless: false,
            webp_quality: 90,
            edge_softening_enabled: false,
            edge_softening_level: 0,
            vector_max_colors: 8,
            vector_simplify_epsilon: 1.2,
        };
        let bytes = export_document(&project, &opts).map_err(|e| e.to_string())?;
        file_io::write_bytes(target_str, &bytes).map_err(|e| e.message)?;
        core.active_doc_mut().mark_saved();
        return Ok(());
    }

    // Fallback for unsaved open tab: save into project store.
    let project = core.active_doc_mut().to_project_document();
    #[cfg(not(target_family = "wasm"))]
    {
        let saved = core
            .project_store
            .save_document(&project)
            .map_err(|e| e.to_string())?;
        let doc = core.active_doc_mut();
        doc.path = saved.path;
        doc.mark_saved();
        Ok(())
    }
    #[cfg(target_family = "wasm")]
    {
        let bytes = rin::encode(&project).map_err(|e| e.to_string())?;
        let stem = core.suggested_document_stem_at(core.active_doc_index);
        let dl = file_io::download_target(&stem, "rin");
        file_io::write_bytes(&dl, &bytes).map_err(|e| e.message)?;
        core.active_doc_mut().mark_saved();
        Ok(())
    }
}

fn export_batch_current_doc_to_folder(
    core: &mut CoreState,
    display_name: &str,
    dest_folder: &str,
    export_format: BitmapExportFormat,
    prefix: &str,
    suffix: &str,
) -> Result<(), String> {
    let project = core.active_doc_mut().export_document_view();
    let stem = Path::new(display_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&project.name);
    let (bitmap_format, ext) = match export_format {
        BitmapExportFormat::Png => (BitmapFormat::Png, "png"),
        BitmapExportFormat::Webp => (BitmapFormat::Webp, "webp"),
    };
    let file_name = format!("{prefix}{stem}{suffix}.{ext}");
    let out_target = if let Some(local_dir) = bern::files::file_path(dest_folder) {
        local_dir.join(&file_name).to_string_lossy().into_owned()
    } else if file_io::is_url_target(dest_folder) {
        format!("{}/{}", dest_folder.trim_end_matches('/'), file_name)
    } else {
        Path::new(dest_folder)
            .join(&file_name)
            .to_string_lossy()
            .into_owned()
    };

    let opts = ExportOptions {
        mode: ExportMode::Bitmap,
        width: Some(project.settings.width.round().max(1.0) as u32),
        height: Some(project.settings.height.round().max(1.0) as u32),
        scale: 1.0,
        bitmap_format,
        resample: ResampleFilter::Bilinear,
        webp_lossless: false,
        webp_quality: 90,
        edge_softening_enabled: false,
        edge_softening_level: 0,
        vector_max_colors: 8,
        vector_simplify_epsilon: 1.2,
    };
    let bytes = export_document(&project, &opts).map_err(|e| e.to_string())?;
    let target = file_io::normalize_download_ext(&out_target, ext);
    file_io::write_bytes(&target, &bytes).map_err(|e| e.message)?;
    Ok(())
}

fn close_batch_tab_if_needed(
    core: &mut CoreState,
    temp_tab_id: Option<&str>,
    close_open_tab: bool,
) {
    let target_id = if let Some(tid) = temp_tab_id {
        Some(tid.to_string())
    } else if close_open_tab && core.documents.len() > 1 {
        Some(core.active_doc().id.clone())
    } else {
        None
    };
    let Some(id) = target_id else {
        return;
    };
    if let Some(pos) = core.documents.iter().position(|d| d.id == id) {
        if core.documents.len() > 1 {
            core.freeze_reference_cards_for_doc(&id);
            core.invalidate_filter_jobs();
            core.documents.remove(pos);
            if core.active_doc_index >= core.documents.len() {
                core.active_doc_index = core.documents.len() - 1;
            }
        }
    }
}
