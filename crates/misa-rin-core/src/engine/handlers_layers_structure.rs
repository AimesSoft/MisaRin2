//! Layer tree, selection, grouping, and layer context menu command handlers.

use crate::actions;
use crate::document::{LiveLayer, blend_to_rin};
use crate::mem_images;
use bern::CommandError;
use misa_rin_formats::actions::LayerTargetRef;
use misa_rin_formats::blend::blend_argb;
use misa_rin_protocol::misarin::{BlendMode, CanvasCommands as _};
use serde_json::json;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Layer System (27 Blend Modes)
    // =========================================================================

    pub(super) fn cmd_add_layer(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_delete_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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
                let new_id = id_map
                    .get(&copy.id)
                    .cloned()
                    .unwrap_or_else(misa_rin_formats::rin::generate_layer_id);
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

    pub(super) fn cmd_merge_layer_down(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_rasterize_text_layer(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_rasterize_text_layer_from_guard(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_dismiss_text_layer_guard(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.dismiss_text_layer_guard();
            Ok(())
        })
    }

    pub(super) fn cmd_set_text_layer_guard_hovered(
        &mut self,
        hovered: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_text_layer_guard_hovered(hovered);
            Ok(())
        })
    }

    pub(super) fn cmd_select_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_select_layer_toggle(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_select_layer_range(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_select_layer_for_context(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_select_layer_add(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_select_layer_as_first(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_select_layer_as_last(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_deselect_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_select_all_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_doc_mut().select_all_layers();
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_deselect_multi_layers(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_doc_mut().deselect_multi_layers();
            Ok(())
        })
    }

    pub(super) fn cmd_select_layer_step(
        &mut self,
        delta: i64,
        extend: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.active_doc_mut().step_layer_selection(delta, extend);
            core.dismiss_text_layer_guard_if_layer_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_add_layer_group(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_group_selected_layers(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_ungroup_selected_layers(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_toggle_layer_group_expanded(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_move_layer_out_of_group(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_context_duplicate_layer(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_context_merge_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_context_delete_layer(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_context_group_layers(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_context_ungroup_layer(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_context_set_layer_visibility(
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

    pub(super) fn cmd_context_set_layer_locked(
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

    pub(super) fn cmd_context_set_layer_alpha_lock(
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

    pub(super) fn cmd_context_set_layer_clipping_mask(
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

    pub(super) fn cmd_context_fill_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_context_clear_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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
}
