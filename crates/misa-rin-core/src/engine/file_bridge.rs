//! Document save, multi-format file open, and palette import bridge helpers.

use crate::core_state::CoreState;
use crate::document::LiveDocument;
use crate::file_io;
use bern::CommandError;
use misa_rin_formats::brush_library::convert_abr_bytes_to_mrb;
use misa_rin_formats::export::import_image_as_document;
use misa_rin_formats::palette::import_palette;
use misa_rin_formats::psd_export::import_psd_bytes;
use misa_rin_formats::rin::{self, now_micros};
use misa_rin_formats::sai2::import_sai2_bytes;
use misa_rin_protocol::misarin::DialogKind;
use std::path::{Path, PathBuf};

use super::MisaRinEngine;

impl MisaRinEngine {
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
