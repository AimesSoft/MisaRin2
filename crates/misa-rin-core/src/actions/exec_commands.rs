//! Direct in-engine action command dispatcher, inline `.atn` sharpen/noise filters,
//! and non-blocking CLI fallback.

use std::sync::{Arc, Mutex};

use misa_rin_formats::{
    actions::LayerTargetRef,
    blend::blend_argb,
    export::{BitmapFormat, ExportMode, ExportOptions, ResampleFilter, export_document},
    preferences::round_stroke_width,
    psd_export::export_psd_bytes,
    rin::now_micros,
};
use misa_rin_protocol::misarin::{
    BitmapExportFormat, BlendMode, CanvasAnchor, CanvasTool, ExportModeKind, FilterKind,
    ResampleMode,
};
use serde_json::Value;

use crate::{
    core_state::{CoreState, normalize_opaque_color_argb, parse_hex_argb},
    document::{LiveDocument, LiveLayer, blend_to_rin, mix_selected_argb},
    file_io, mem_images, native_bridge,
};

use super::PendingCliDispatch;
use super::batch::save_batch_current_doc;
use super::codec::{
    parse_blend_mode, parse_canvas_anchor, parse_canvas_tool, parse_filter_kind,
    parse_relative_direction, parse_resample_mode, resolve_layer_id_for_playback,
};
use super::exec_canvas_tools::execute_canvas_tool_command;
use super::modal::{
    extract_filter_params_from_json, resolve_canvas_resize_dims, resolve_image_resize_dims,
};

// =============================================================================
// Direct In-Engine Command Dispatcher + Non-Blocking CLI Fallback
// =============================================================================

pub enum CommandExecOutcome {
    Completed,
    PendingCli(PendingCliDispatch),
    Failed(String),
}

pub(super) fn resolve_step_layer_id(
    core: &CoreState,
    params: &Value,
    layer_target: Option<&LayerTargetRef>,
) -> Option<String> {
    if let Some(lt) = layer_target {
        if let Some(id) = resolve_layer_id_for_playback(core.active_doc(), lt) {
            return Some(id);
        }
    }
    if let Some(raw_id) = params.get("layer_id").and_then(Value::as_str) {
        if !raw_id.is_empty() && core.active_doc().layer_index(raw_id).is_some() {
            return Some(raw_id.to_string());
        }
    }
    resolve_layer_id_for_playback(core.active_doc(), &LayerTargetRef::Active)
}

pub fn execute_action_command(
    core: &mut CoreState,
    target: &str,
    params: &Value,
    layer_target: Option<&LayerTargetRef>,
) -> CommandExecOutcome {
    if matches!(
        target,
        "misarin.select_all"
            | "misarin.deselect"
            | "misarin.invert_selection"
            | "misarin.select_similar_color_with_fringe"
            | "misarin.delete_selection_pixels"
            | "misarin.cut_selection"
            | "misarin.paste_as_new_layer"
            | "misarin.paste_selection"
            | "misarin.clear_selection_pixels"
            | "misarin.clear_layer"
            | "misarin.fill_layer"
            | "misarin.fill_selection"
            | "misarin.canvas_translate_layer"
            | "misarin.canvas_translate_selection"
    ) && let Err(e) = core.require_committed_selection()
    {
        return CommandExecOutcome::Failed(e.message);
    }
    let limit = core.prefs.history_limit as usize;
    match target {
        // --- Layers ---
        "misarin.add_layer" => {
            let custom_name = params
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let insert_at = doc
                .selected_layer_index()
                .map(|i| i + 1)
                .unwrap_or(doc.layers.len());
            let name = custom_name
                .unwrap_or_else(|| crate::i18n::default_layer_name(locale, doc.layers.len() + 1));
            let layer = LiveLayer::blank(name, doc.width, doc.height);
            let new_id = layer.id.clone();
            doc.layers.insert(insert_at, layer);
            doc.refresh_layer_thumbnail(insert_at);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.duplicate_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let custom_name = params
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            doc.push_undo(limit);
            let mut copy = doc.layers[idx].clone();
            copy.id = misa_rin_formats::rin::generate_layer_id();
            copy.name =
                custom_name.unwrap_or_else(|| crate::i18n::layer_copy_name(locale, &copy.name));
            copy.thumb_dirty = true;
            let new_id = copy.id.clone();
            doc.layers.insert(idx + 1, copy);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.delete_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if core.text_tool.editing_layer_id.as_deref() == Some(layer_id.as_str()) {
                core.cancel_text_session();
            }
            let doc = core.active_doc_mut();
            if doc.layers.len() <= 1 {
                return CommandExecOutcome::Failed("至少需要保留一个图层".to_string());
            }
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            doc.push_undo(limit);
            let removed = doc.layers.remove(idx);
            mem_images::remove_slot(&format!("layer/{}/{}", doc.id, removed.id));
            if doc.selected_layer_id == removed.id {
                let next_idx = idx.saturating_sub(1).min(doc.layers.len() - 1);
                doc.selected_layer_id = doc.layers[next_idx].id.clone();
            }
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.merge_layer_down" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if idx == 0 {
                return CommandExecOutcome::Failed("最底层无法向下合并".to_string());
            }
            if doc.layers[idx].locked || doc.layers[idx - 1].locked {
                return CommandExecOutcome::Failed("锁定图层无法合并".to_string());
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
            doc.selected_layer_id = lower.id.clone();
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.flatten_layers" => {
            let locale = core.effective_locale_tag();
            let doc = core.active_doc_mut();
            if doc.layers.len() <= 1 {
                return CommandExecOutcome::Completed;
            }
            doc.push_undo(limit);
            let composited = doc.composite_argb();
            let mut flat = LiveLayer::blank(
                crate::i18n::merged_layer_name(locale),
                doc.width,
                doc.height,
            );
            flat.set_pixels_arc(Arc::new(composited));
            flat.thumb_dirty = true;
            let new_id = flat.id.clone();
            doc.layers = vec![flat];
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_opacity"
        | "misarin.set_layer_opacity_pct"
        | "misarin.commit_layer_opacity_pct" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let opacity = if let Some(v) = params.get("opacity").and_then(Value::as_f64) {
                if v > 1.0 {
                    (v / 100.0).clamp(0.0, 1.0)
                } else {
                    v.clamp(0.0, 1.0)
                }
            } else if let Some(pct) = params.get("pct").and_then(Value::as_f64) {
                (pct / 100.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if (doc.layers[idx].opacity - opacity).abs() > 1e-6 {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].opacity = opacity;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_layer_opacity_changed(&layer_id, true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_blend_mode" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let mode = params
                .get("mode")
                .and_then(Value::as_str)
                .and_then(parse_blend_mode)
                .unwrap_or(BlendMode::Normal);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].blend_mode != mode {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].blend_mode = mode;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_visibility" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let visible = params
                .get("visible")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].visible != visible {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].visible = visible;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_clipping_mask" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let clipping = params
                .get("clipping")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].clipping_mask != clipping {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].clipping_mask = clipping;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.mark_changed(true);
                doc.sync_dirty_from_revision();
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.set_layer_locked" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let locked = params
                .get("locked")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].locked != locked {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].locked = locked;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.revision = doc.revision.saturating_add(1);
                doc.updated_at_micros = now_micros();
            }
            CommandExecOutcome::Completed
        }
        "misarin.rename_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                return CommandExecOutcome::Failed("图层名称不能为空".to_string());
            }
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].name != name {
                let before = doc.layers[idx].meta_snapshot();
                doc.layers[idx].name = name;
                doc.push_layer_meta_undo(&layer_id, before, limit);
                doc.revision = doc.revision.saturating_add(1);
                doc.updated_at_micros = now_micros();
            }
            CommandExecOutcome::Completed
        }
        "misarin.select_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            if doc.selected_layer_id != layer_id {
                doc.selected_layer_id = layer_id;
                doc.invalidate_tier_cache();
            }
            CommandExecOutcome::Completed
        }
        "misarin.select_relative_layer" => {
            let dir_ref = layer_target.cloned().or_else(|| {
                params
                    .get("direction")
                    .and_then(Value::as_str)
                    .and_then(parse_relative_direction)
            });
            let Some(target_ref) = dir_ref else {
                return CommandExecOutcome::Failed("无效的相对图层方向".to_string());
            };
            let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), &target_ref) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            if doc.selected_layer_id != lid {
                doc.selected_layer_id = lid;
                doc.invalidate_tier_cache();
            }
            CommandExecOutcome::Completed
        }
        "misarin.select_layer_by_name" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let Some(lid) = resolve_layer_id_for_playback(
                core.active_doc(),
                &LayerTargetRef::ByName(name.to_string()),
            ) else {
                return CommandExecOutcome::Failed(format!("未找到名为 \"{name}\" 的图层"));
            };
            let doc = core.active_doc_mut();
            if doc.selected_layer_id != lid {
                doc.selected_layer_id = lid;
                doc.invalidate_tier_cache();
            }
            CommandExecOutcome::Completed
        }
        "misarin.reorder_layer" => {
            let from_index = params
                .get("from_index")
                .and_then(Value::as_i64)
                .unwrap_or(-1);
            let to_index = params.get("to_index").and_then(Value::as_i64).unwrap_or(-1);
            let doc = core.active_doc_mut();
            let len = doc.layers.len();
            if from_index < 0
                || to_index < 0
                || from_index as usize >= len
                || to_index as usize >= len
            {
                return CommandExecOutcome::Failed("图层重排索引越界".to_string());
            }
            if from_index != to_index {
                let doc_from = len - 1 - from_index as usize;
                let doc_to = len - 1 - to_index as usize;
                doc.push_undo(limit);
                let layer = doc.layers.remove(doc_from);
                doc.layers.insert(doc_to, layer);
                doc.mark_changed(true);
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.clear_layer"
        | "misarin.delete_selection_pixels"
        | "misarin.clear_selection_pixels" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].locked {
                return CommandExecOutcome::Failed("图层已锁定".to_string());
            }
            doc.push_undo(limit);
            doc.fill_layer_selection(idx, 0);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.fill_layer" | "misarin.fill_selection" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let color = params
                .get("argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.prefs.primary_color);
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].locked {
                return CommandExecOutcome::Failed("图层已锁定".to_string());
            }
            doc.push_undo(limit);
            doc.fill_layer_selection(idx, color);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rasterize_text_layer" => {
            let Some(layer_id) = resolve_step_layer_id(core, params, layer_target) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            let doc = core.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return CommandExecOutcome::Failed("未找到目标图层".to_string());
            };
            if doc.layers[idx].text.is_some() {
                doc.push_undo(limit);
                doc.layers[idx].text = None;
                doc.layers[idx].text_box_size = None;
                doc.layers[idx].thumb_dirty = true;
                doc.mark_changed(true);
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }

        // --- Filters ---
        "misarin.apply_filter_direct" => {
            if let Some(lt) = layer_target {
                if let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), lt) {
                    core.active_doc_mut().selected_layer_id = lid;
                    core.active_doc_mut().invalidate_tier_cache();
                }
            }
            let kind_str = params.get("kind").and_then(Value::as_str).unwrap_or("");
            if let Some(kind) = parse_filter_kind(kind_str) {
                let (p1, p2, p3, int_param) = extract_filter_params_from_json(&kind, params);
                match core.apply_filter_direct_sync(kind, p1, p2, p3, int_param) {
                    Ok(()) => CommandExecOutcome::Completed,
                    Err(e) => CommandExecOutcome::Failed(e),
                }
            } else if kind_str.eq_ignore_ascii_case("Sharpen") {
                let amount = params.get("p1").and_then(Value::as_f64).unwrap_or(50.0);
                match apply_inline_sharpen(core, amount, limit) {
                    Ok(()) => CommandExecOutcome::Completed,
                    Err(e) => CommandExecOutcome::Failed(e),
                }
            } else if kind_str.eq_ignore_ascii_case("Noise") {
                let amount = params.get("p1").and_then(Value::as_f64).unwrap_or(10.0);
                let mono = params
                    .get("monochromatic")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| {
                        params.get("int_param").and_then(Value::as_i64).unwrap_or(0) != 0
                    });
                match apply_inline_noise(core, amount, mono, limit) {
                    Ok(()) => CommandExecOutcome::Completed,
                    Err(e) => CommandExecOutcome::Failed(e),
                }
            } else {
                CommandExecOutcome::Failed(format!("未知滤镜类型: {kind_str}"))
            }
        }
        "misarin.apply_invert_immediately" => {
            match core.apply_filter_direct_sync(FilterKind::Invert, 0.0, 0.0, 0.0, 0) {
                Ok(()) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }

        // --- Transforms & Canvas Geometry ---
        "misarin.apply_free_transform_direct" => {
            if let Some(lt) = layer_target {
                if let Some(lid) = resolve_layer_id_for_playback(core.active_doc(), lt) {
                    core.active_doc_mut().selected_layer_id = lid;
                    core.active_doc_mut().invalidate_tier_cache();
                }
            }
            let tx = params
                .get("translate_x")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let ty = params
                .get("translate_y")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let sx = params.get("scale_x").and_then(Value::as_f64).unwrap_or(1.0);
            let sy = params.get("scale_y").and_then(Value::as_f64).unwrap_or(1.0);
            let rot = params
                .get("rotation_deg")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            match core.apply_free_transform_direct_sync(tx, ty, sx, sy, rot) {
                Ok(()) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.resize_image" => {
            let (cur_w, cur_h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            let (width, height) = resolve_image_resize_dims(cur_w, cur_h, params);
            let resample = params
                .get("resample")
                .and_then(Value::as_str)
                .map(parse_resample_mode)
                .unwrap_or(ResampleMode::Bilinear);
            core.cancel_incompatible_canvas_previews();
            match core
                .active_doc_mut()
                .resize_image(width as u32, height as u32, resample, limit)
            {
                Ok(()) => {
                    core.export_options.width = width;
                    core.export_options.height = height;
                    core.schedule_thumbnail_refresh();
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.crop_canvas" => {
            let Ok(spec) = serde_json::from_value(params["frame"].clone()) else {
                return CommandExecOutcome::Failed("裁剪范围无效".into());
            };
            core.cancel_incompatible_canvas_previews();
            match core.commit_crop_spec(spec, params["delete_pixels"].as_bool().unwrap_or(false)) {
                Ok(_) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.resize_canvas" => {
            let (cur_w, cur_h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            let (width, height) = resolve_canvas_resize_dims(cur_w, cur_h, params);
            let anchor = params
                .get("anchor")
                .and_then(Value::as_str)
                .map(parse_canvas_anchor)
                .unwrap_or(CanvasAnchor::Center);
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut()
                .resize_canvas(width as u32, height as u32, anchor, limit);
            core.export_options.width = width;
            core.export_options.height = height;
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rotate_canvas_90_cw" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().rotate_90(true, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rotate_canvas_90_ccw" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().rotate_90(false, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.rotate_canvas_180" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().rotate_180(limit);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.flip_canvas_horizontal" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().flip_horizontal(limit);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.flip_canvas_vertical" => {
            core.cancel_incompatible_canvas_previews();
            core.active_doc_mut().flip_vertical(limit);
            core.schedule_thumbnail_refresh();
            CommandExecOutcome::Completed
        }
        "misarin.new_canvas_with_options" | "misarin.new_canvas" => {
            let width = params
                .get("width")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_width as i64)
                .clamp(1, 16000);
            let height = params
                .get("height")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_height as i64)
                .clamp(1, 16000);
            let bg = params
                .get("background_argb")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.new_canvas_background_color as i64);
            let locale = core.effective_locale_tag();
            let title = params
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| {
                    crate::i18n::untitled_canvas_title(locale, core.documents.len() + 1)
                });
            let doc =
                LiveDocument::new_localized(title, width as u32, height as u32, bg as u32, locale);
            core.documents.push(doc);
            core.active_doc_index = core.documents.len() - 1;
            core.export_options.width = width;
            core.export_options.height = height;
            CommandExecOutcome::Completed
        }

        // --- Selection & Clipboard ---
        "misarin.select_all" => {
            core.active_doc_mut().select_all(limit);
            CommandExecOutcome::Completed
        }
        "misarin.deselect" => {
            let doc = core.active_doc_mut();
            if doc.selection_mask.is_some() {
                let before = doc.selection_mask.clone();
                doc.push_selection_undo(before, limit);
            }
            doc.set_selection_mask_owned(None);
            doc.selection_preview = None;
            doc.polygon_selection_points.clear();
            doc.mark_overlay_changed();
            CommandExecOutcome::Completed
        }
        "misarin.invert_selection" => {
            core.active_doc_mut().invert_selection(limit);
            CommandExecOutcome::Completed
        }
        "misarin.select_similar_color_with_fringe" => {
            let tol = params
                .get("tolerance")
                .and_then(|v| v.as_u64())
                .map(|v| v.min(255) as u8)
                .unwrap_or(core.prefs.magic_wand_tolerance);
            core.active_doc_mut()
                .apply_select_similar_color_with_fringe(tol, limit);
            CommandExecOutcome::Completed
        }
        "misarin.copy_selection" => match core.copy_selection_to_clipboard() {
            Ok(_) => CommandExecOutcome::Completed,
            Err(e) => CommandExecOutcome::Failed(e.message),
        },
        "misarin.cut_selection" => {
            match execute_action_command(core, "misarin.copy_selection", params, layer_target) {
                CommandExecOutcome::Completed => execute_action_command(
                    core,
                    "misarin.delete_selection_pixels",
                    params,
                    layer_target,
                ),
                other => other,
            }
        }
        "misarin.paste_as_new_layer" | "misarin.paste_selection" => {
            match core.paste_clipboard_as_new_layer() {
                Ok(_) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e.message),
            }
        }
        "misarin.new_canvas_from_clipboard" => match core.create_new_canvas_from_clipboard() {
            Ok(_) => CommandExecOutcome::Completed,
            Err(e) => CommandExecOutcome::Failed(e.message),
        },

        // --- Color & Tools ---
        "misarin.set_primary_color_argb" => {
            let argb = params
                .get("argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .or_else(|| {
                    params
                        .get("hex")
                        .and_then(Value::as_str)
                        .and_then(parse_hex_argb)
                })
                .unwrap_or(0xFF00_0000);
            core.set_primary_color(argb);
            CommandExecOutcome::Completed
        }
        "misarin.set_secondary_color_argb" => {
            let argb = params
                .get("argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .or_else(|| {
                    params
                        .get("hex")
                        .and_then(Value::as_str)
                        .and_then(parse_hex_argb)
                })
                .unwrap_or(0xFFFF_FFFF);
            core.secondary_color_argb = argb;
            CommandExecOutcome::Completed
        }
        "misarin.set_primary_color_hex" => {
            let hex = params
                .get("hex")
                .and_then(Value::as_str)
                .unwrap_or("#000000");
            if let Some(argb) = parse_hex_argb(hex) {
                core.set_primary_color(argb);
                CommandExecOutcome::Completed
            } else {
                CommandExecOutcome::Failed(format!("无效 HEX 颜色值: {hex}"))
            }
        }
        "misarin.set_primary_color_hsv" => {
            let h = params.get("h").and_then(Value::as_f64).unwrap_or(0.0);
            let s = params.get("s").and_then(Value::as_f64).unwrap_or(0.0);
            let v = params.get("v").and_then(Value::as_f64).unwrap_or(0.0);
            let alpha = params.get("alpha").and_then(Value::as_i64).unwrap_or(255);
            core.set_primary_color_hsv_live(h, s, v, alpha);
            CommandExecOutcome::Completed
        }
        "misarin.swap_primary_secondary_colors" | "misarin.swap_colors" => {
            let prev_primary = core.prefs.primary_color;
            let prev_secondary = core.secondary_color_argb;
            core.secondary_color_argb = prev_primary;
            core.set_primary_color(prev_secondary);
            CommandExecOutcome::Completed
        }
        "misarin.reset_default_colors" => {
            core.secondary_color_argb = 0xFFFF_FFFF;
            core.prefs.brush_tools_eraser_mode = false;
            core.set_primary_color(0xFF14_1416);
            CommandExecOutcome::Completed
        }
        "misarin.select_tool" => {
            let tool = params
                .get("tool")
                .and_then(Value::as_str)
                .and_then(parse_canvas_tool)
                .unwrap_or(CanvasTool::Pen);
            if tool == CanvasTool::Crop {
                core.begin_crop();
                return CommandExecOutcome::Completed;
            }
            core.cancel_crop();
            if tool != CanvasTool::Eraser {
                core.previous_non_eraser_tool = tool.clone();
            }
            core.active_tool = tool;
            core.active_doc_mut().mark_overlay_changed();
            CommandExecOutcome::Completed
        }
        "misarin.set_pen_size" => {
            let size = params.get("size").and_then(Value::as_f64).unwrap_or(16.0);
            core.prefs.pen_stroke_width = round_stroke_width(size);
            core.save_preferences_best_effort();
            CommandExecOutcome::Completed
        }
        "misarin.select_brush" | "misarin.set_brush_preset" => {
            let brush_id = params
                .get("brush_id")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !brush_id.is_empty() {
                core.brush_library.select_preset(brush_id);
            }
            CommandExecOutcome::Completed
        }

        // --- Track B Canvas Tools (delegated to `exec_canvas_tools`) ---
        t if t.starts_with("misarin.canvas_") || t == "misarin.create_or_update_text_layer" => {
            if let Some(outcome) = execute_canvas_tool_command(core, t, params, layer_target, limit)
            {
                outcome
            } else {
                dispatch_cli_nonblocking(t, params)
            }
        }

        // --- Export & Save ---
        "misarin.export_artwork" => {
            let output_path = params
                .get("output_path")
                .and_then(Value::as_str)
                .unwrap_or("");
            if output_path.trim().is_empty() {
                return CommandExecOutcome::Failed("导出路径为空".to_string());
            }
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
            let bytes = match export_document(&project, &opts) {
                Ok(b) => b,
                Err(e) => return CommandExecOutcome::Failed(e.to_string()),
            };
            let normalized = file_io::normalize_download_ext(output_path, ext);
            match file_io::write_bytes(&normalized, &bytes) {
                Ok(_) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e.message),
            }
        }
        "misarin.export_psd" => {
            let output_path = params
                .get("output_path")
                .and_then(Value::as_str)
                .unwrap_or("");
            if output_path.trim().is_empty() {
                return CommandExecOutcome::Failed("PSD 导出路径为空".to_string());
            }
            let project = core.active_doc_mut().export_document_view();
            let bytes = match export_psd_bytes(&project) {
                Ok(b) => b,
                Err(e) => return CommandExecOutcome::Failed(e.to_string()),
            };
            let normalized = file_io::normalize_download_ext(output_path, "psd");
            match file_io::write_bytes(&normalized, &bytes) {
                Ok(_) => CommandExecOutcome::Completed,
                Err(e) => CommandExecOutcome::Failed(e.message),
            }
        }
        "misarin.save_project" => match save_batch_current_doc(core, None) {
            Ok(()) => CommandExecOutcome::Completed,
            Err(e) => CommandExecOutcome::Failed(e),
        },

        // --- Non-blocking fallback through `bern::script::host::dispatch_cli` ---
        other => dispatch_cli_nonblocking(other, params),
    }
}

fn dispatch_cli_nonblocking(target: &str, params: &Value) -> CommandExecOutcome {
    let map = params.as_object().cloned().unwrap_or_default();
    let input = bern::script::CliInput::Command {
        target: target.to_string(),
        params: map,
        session: None,
    };
    let policy = Arc::new(bern::script::CliPolicy::allow_all().with_timeout_ms(30_000));
    let slot: Arc<Mutex<Option<std::result::Result<Value, bern::script::CliError>>>> =
        Arc::new(Mutex::new(None));
    let slot_cb = Arc::clone(&slot);
    let waker = bern::wake::waker();

    bern::script::host::dispatch_cli(
        input,
        policy,
        Box::new(move |res| {
            *slot_cb.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(res);
            if let Some(ref w) = waker {
                w.wake();
            }
            native_bridge::wake_ui();
        }),
    );

    // If the CLI host answered synchronously (e.g., unavailable in headless unit tests), settle now.
    let immediate = slot
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .take();
    match immediate {
        Some(Ok(_)) => CommandExecOutcome::Completed,
        Some(Err(err)) => CommandExecOutcome::Failed(format!("命令 {target} 执行失败: {err}")),
        None => CommandExecOutcome::PendingCli(PendingCliDispatch {
            target: target.to_string(),
            result: slot,
        }),
    }
}

// =============================================================================
// Lightweight Inline Sharpen / Noise (for imported Photoshop .atn steps)
// =============================================================================

fn apply_inline_sharpen(core: &mut CoreState, amount_pct: f64, limit: usize) -> Result<(), String> {
    let doc = core.active_doc_mut();
    let Some(idx) = doc.selected_layer_index() else {
        return Err("没有选中的图层".to_string());
    };
    if doc.layers[idx].locked {
        return Err("图层已锁定".to_string());
    }
    let w = doc.width as usize;
    let h = doc.height as usize;
    if w == 0 || h == 0 {
        return Ok(());
    }
    doc.push_undo(limit);
    let src = (*doc.layers[idx].pixels).clone();
    let mask = doc.selection_mask.clone();
    let strength = (amount_pct / 100.0).clamp(0.0, 5.0) as f32;
    let dst = doc.layers[idx].pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let coverage = mask
                .as_deref()
                .map_or(255, |m| m.get(i).copied().unwrap_or(0));
            if coverage == 0 {
                continue;
            }
            let c = src[i];
            let a = c & 0xFF00_0000;
            if a == 0 {
                continue;
            }
            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut count = 0.0f32;
            for dy in -1i32..=1 {
                let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                for dx in -1i32..=1 {
                    let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let px = src[ny * w + nx];
                    sum_r += ((px >> 16) & 0xff) as f32;
                    sum_g += ((px >> 8) & 0xff) as f32;
                    sum_b += (px & 0xff) as f32;
                    count += 1.0;
                }
            }
            let cr = ((c >> 16) & 0xff) as f32;
            let cg = ((c >> 8) & 0xff) as f32;
            let cb = (c & 0xff) as f32;
            let nr = (cr + (cr - sum_r / count) * strength)
                .round()
                .clamp(0.0, 255.0) as u32;
            let ng = (cg + (cg - sum_g / count) * strength)
                .round()
                .clamp(0.0, 255.0) as u32;
            let nb = (cb + (cb - sum_b / count) * strength)
                .round()
                .clamp(0.0, 255.0) as u32;
            dst[i] = mix_selected_argb(c, a | (nr << 16) | (ng << 8) | nb, coverage);
        }
    }
    doc.layers[idx].thumb_dirty = true;
    doc.mark_changed(true);
    core.schedule_thumbnail_refresh();
    Ok(())
}

fn apply_inline_noise(
    core: &mut CoreState,
    amount_pct: f64,
    monochromatic: bool,
    limit: usize,
) -> Result<(), String> {
    let doc = core.active_doc_mut();
    let Some(idx) = doc.selected_layer_index() else {
        return Err("没有选中的图层".to_string());
    };
    if doc.layers[idx].locked {
        return Err("图层已锁定".to_string());
    }
    doc.push_undo(limit);
    let mask = doc.selection_mask.clone();
    let amp = (amount_pct.clamp(0.0, 400.0) / 100.0 * 128.0) as f32;
    let dst = doc.layers[idx].pixels_mut();
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_unit = || -> f32 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let v = (seed & 0xFFFF) as f32 / 32767.5 - 1.0;
        v
    };
    for (i, px) in dst.iter_mut().enumerate() {
        let coverage = mask
            .as_deref()
            .map_or(255, |m| m.get(i).copied().unwrap_or(0));
        if coverage == 0 {
            continue;
        }
        let a = *px & 0xFF00_0000;
        if a == 0 {
            continue;
        }
        let r = ((*px >> 16) & 0xff) as f32;
        let g = ((*px >> 8) & 0xff) as f32;
        let b = (*px & 0xff) as f32;
        let (dr, dg, db) = if monochromatic {
            let n = next_unit() * amp;
            (n, n, n)
        } else {
            (next_unit() * amp, next_unit() * amp, next_unit() * amp)
        };
        let nr = (r + dr).round().clamp(0.0, 255.0) as u32;
        let ng = (g + dg).round().clamp(0.0, 255.0) as u32;
        let nb = (b + db).round().clamp(0.0, 255.0) as u32;
        *px = mix_selected_argb(*px, a | (nr << 16) | (ng << 8) | nb, coverage);
    }
    doc.layers[idx].thumb_dirty = true;
    doc.mark_changed(true);
    core.schedule_thumbnail_refresh();
    Ok(())
}
