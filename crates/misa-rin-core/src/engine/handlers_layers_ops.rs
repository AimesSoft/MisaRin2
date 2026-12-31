//! Batch layer operations, reordering, opacity, blend mode, and layer flag command handlers.

use crate::actions;
use crate::core_state::PendingOpacityTransaction;
use crate::document::{LiveLayer, blend_to_rin};
use crate::mem_images;
use bern::CommandError;
use misa_rin_formats::rin::now_micros;
use misa_rin_protocol::misarin::{BlendMode, CanvasCommands as _};
use serde_json::json;

use super::MisaRinEngine;

impl MisaRinEngine {
    pub(super) fn cmd_duplicate_selected_layers(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_merge_selected_layers(&mut self) -> Result<(), CommandError> {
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
                let cancel_text =
                    core.text_tool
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
            doc.layers
                .insert(base_idx.min(doc.layers.len()), merged_layer);
            doc.normalize_layer_hierarchy();
            doc.set_single_selected_layer(target_id);
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    pub(super) fn cmd_delete_selected_layers(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_clear_selected_layers(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_fill_selected_layers(&mut self) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_selected_layers_visibility(
        &mut self,
        visible: bool,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_selected_layers_locked(
        &mut self,
        locked: bool,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_selected_layers_alpha_lock(
        &mut self,
        alpha_lock: bool,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_selected_layers_clipping_mask(
        &mut self,
        clipping: bool,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_rename_layer(
        &mut self,
        layer_id: String,
        name: String,
    ) -> Result<(), CommandError> {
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

    pub(super) fn cmd_reorder_layer(
        &mut self,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), CommandError> {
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
            if move_roots
                .iter()
                .any(|rid| rid == &target_id || doc.is_descendant_of(doc_to, rid))
            {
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
            let mut kept =
                Vec::with_capacity(old_layers.len().saturating_sub(moving_indices.len()));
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

    pub(super) fn cmd_clear_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_fill_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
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

    pub(super) fn cmd_set_layer_visibility(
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

    pub(super) fn cmd_set_layer_opacity(
        &mut self,
        layer_id: String,
        opacity: f64,
    ) -> Result<(), CommandError> {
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
                    let first_id = before_items[0].layer_id.clone();
                    doc.push_layers_meta_undo(before_items, limit);
                    if multi {
                        doc.mark_changed(true);
                    } else {
                        doc.mark_layer_opacity_changed(&first_id, true);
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

    pub(super) fn cmd_set_layer_opacity_pct(
        &mut self,
        layer_id: String,
        pct: f64,
    ) -> Result<(), CommandError> {
        let ratio = if pct.is_finite() {
            (pct.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.set_layer_opacity(layer_id, ratio)
    }

    pub(super) fn cmd_preview_layer_opacity_pct(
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

    pub(super) fn cmd_commit_layer_opacity_pct(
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
                let mut live_changed_ids = Vec::new();
                for item in initial_items {
                    if let Some(idx) = doc.layer_index(&item.layer_id) {
                        let prev_live = doc.layers[idx].opacity;
                        doc.layers[idx].opacity = ratio;
                        if (prev_live - ratio).abs() > 1e-6 {
                            live_changed_ids.push(item.layer_id.clone());
                        }
                        if (item.meta.opacity - ratio).abs() > 1e-6 {
                            changed_items.push(item);
                        }
                    }
                }
                if !changed_items.is_empty() {
                    let multi = changed_items.len() > 1;
                    let first_id = changed_items[0].layer_id.clone();
                    let single_matching_live = !multi
                        && (live_changed_ids.is_empty()
                            || (live_changed_ids.len() == 1 && live_changed_ids[0] == first_id));
                    doc.push_layers_meta_undo(changed_items, limit);
                    if single_matching_live {
                        doc.mark_layer_opacity_changed(&first_id, true);
                    } else {
                        doc.mark_changed(true);
                    }
                    doc.sync_dirty_from_revision();
                    true
                } else {
                    if !live_changed_ids.is_empty() {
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

    pub(super) fn cmd_set_layer_blend_mode(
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

    pub(super) fn cmd_set_layer_clipping_mask(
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

    pub(super) fn cmd_set_layer_locked(
        &mut self,
        layer_id: String,
        locked: bool,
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

    pub(super) fn cmd_set_layer_alpha_lock(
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
}
