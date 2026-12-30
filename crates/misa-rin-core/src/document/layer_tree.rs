//! Layer group hierarchy, multi-selection operations, and view summary projections.

use super::*;

impl LiveDocument {
    // -------------------------------------------------------------------------
    // Layer Grouping Hierarchy & Multi-Selection Helpers
    // -------------------------------------------------------------------------

    pub fn has_groups(&self) -> bool {
        self.layers.iter().any(|l| l.is_group)
    }

    pub fn layer_depth(&self, idx: usize) -> usize {
        let mut depth = 0usize;
        let mut cur = self.layers.get(idx).and_then(|l| l.parent_id.as_deref());
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            depth += 1;
            cur = self.layers[pidx].parent_id.as_deref();
        }
        depth
    }

    pub fn is_effective_visible(&self, idx: usize) -> bool {
        let Some(layer) = self.layers.get(idx) else {
            return false;
        };
        if !layer.visible {
            return false;
        }
        let mut cur = layer.parent_id.as_deref();
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            if !self.layers[pidx].visible {
                return false;
            }
            cur = self.layers[pidx].parent_id.as_deref();
        }
        true
    }

    pub fn is_effective_locked(&self, idx: usize) -> bool {
        let Some(layer) = self.layers.get(idx) else {
            return true;
        };
        if layer.locked {
            return true;
        }
        let mut cur = layer.parent_id.as_deref();
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            if self.layers[pidx].locked {
                return true;
            }
            cur = self.layers[pidx].parent_id.as_deref();
        }
        false
    }

    pub fn is_hidden_by_collapsed_ancestor(&self, idx: usize) -> bool {
        let mut cur = self.layers.get(idx).and_then(|l| l.parent_id.as_deref());
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            if self.layers[pidx].is_group && !self.layers[pidx].expanded {
                return true;
            }
            cur = self.layers[pidx].parent_id.as_deref();
        }
        false
    }

    pub fn is_descendant_of(&self, idx: usize, ancestor_id: &str) -> bool {
        let mut cur = self.layers.get(idx).and_then(|l| l.parent_id.as_deref());
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if pid == ancestor_id {
                return true;
            }
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(pidx) = self.layer_index(pid) else {
                break;
            };
            cur = self.layers[pidx].parent_id.as_deref();
        }
        false
    }

    /// Indices in `self.layers` belonging to `idx`'s subtree (just `idx` for leaf layers,
    /// or all descendants + `idx` in bottom-to-top document order for group layers).
    pub fn subtree_indices(&self, idx: usize) -> Vec<usize> {
        let Some(layer) = self.layers.get(idx) else {
            return Vec::new();
        };
        if !layer.is_group {
            return vec![idx];
        }
        let gid = layer.id.as_str();
        let mut out = Vec::new();
        for (i, _) in self.layers.iter().enumerate() {
            if i == idx || self.is_descendant_of(i, gid) {
                out.push(i);
            }
        }
        out
    }

    /// Number of direct + nested non-group child layers inside a group.
    pub fn group_child_count(&self, group_id: &str) -> usize {
        self.layers
            .iter()
            .enumerate()
            .filter(|&(i, l)| !l.is_group && self.is_descendant_of(i, group_id))
            .count()
    }

    /// Expand a set of selected layer/group IDs into unique bottom-to-top non-group leaf IDs.
    pub fn expand_selection_to_leaf_layer_ids(&self, ids: &[String]) -> Vec<String> {
        let mut selected_set = std::collections::HashSet::<&str>::new();
        for id in ids {
            selected_set.insert(id.as_str());
        }
        let mut out = Vec::new();
        for l in &self.layers {
            if l.is_group {
                continue;
            }
            let mut included = selected_set.contains(l.id.as_str());
            if !included {
                let mut cur = l.parent_id.as_deref();
                let mut guard = 0usize;
                while let Some(pid) = cur {
                    if selected_set.contains(pid) {
                        included = true;
                        break;
                    }
                    if guard > 64 {
                        break;
                    }
                    guard += 1;
                    cur = self
                        .layer_index(pid)
                        .and_then(|pidx| self.layers[pidx].parent_id.as_deref());
                }
            }
            if included {
                out.push(l.id.clone());
            }
        }
        out
    }

    /// Expand a set of layer/group IDs into all affected indices (including full subtrees of groups)
    /// in bottom-to-top document order.
    pub fn expand_selection_to_subtree_indices(&self, ids: &[String]) -> Vec<usize> {
        let mut selected_set = std::collections::HashSet::<&str>::new();
        for id in ids {
            selected_set.insert(id.as_str());
        }
        let mut out = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            let mut included = selected_set.contains(l.id.as_str());
            if !included {
                let mut cur = l.parent_id.as_deref();
                let mut guard = 0usize;
                while let Some(pid) = cur {
                    if selected_set.contains(pid) {
                        included = true;
                        break;
                    }
                    if guard > 64 {
                        break;
                    }
                    guard += 1;
                    cur = self
                        .layer_index(pid)
                        .and_then(|pidx| self.layers[pidx].parent_id.as_deref());
                }
            }
            if included {
                out.push(i);
            }
        }
        out
    }

    /// Filter selected IDs down to top-most roots (omitting any item whose ancestor is also selected).
    pub fn top_level_selected_ids(&self, ids: &[String]) -> Vec<String> {
        let set: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut out = Vec::new();
        for l in &self.layers {
            if !set.contains(l.id.as_str()) {
                continue;
            }
            let mut has_selected_ancestor = false;
            let mut cur = l.parent_id.as_deref();
            let mut guard = 0usize;
            while let Some(pid) = cur {
                if set.contains(pid) {
                    has_selected_ancestor = true;
                    break;
                }
                if guard > 64 {
                    break;
                }
                guard += 1;
                cur = self
                    .layer_index(pid)
                    .and_then(|pidx| self.layers[pidx].parent_id.as_deref());
            }
            if !has_selected_ancestor {
                out.push(l.id.clone());
            }
        }
        out
    }

    /// Visible layer indices in top-to-bottom UI order (skipping descendants of collapsed groups).
    pub fn visible_panel_indices(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.layers.len());
        for i in (0..self.layers.len()).rev() {
            if !self.is_hidden_by_collapsed_ancestor(i) {
                out.push(i);
            }
        }
        out
    }

    /// Enforce tree invariants:
    /// 1. Every `parent_id` points to an existing `is_group == true` node with no cycles.
    /// 2. Every group's descendants occupy a contiguous slice directly below the group header
    ///    in bottom-to-top `self.layers` order.
    pub fn normalize_layer_hierarchy(&mut self) {
        if !self.has_groups() {
            for l in &mut self.layers {
                l.parent_id = None;
                l.expanded = true;
            }
            return;
        }

        let group_ids: std::collections::HashSet<String> = self
            .layers
            .iter()
            .filter(|l| l.is_group)
            .map(|l| l.id.clone())
            .collect();

        // Clear invalid or self-referential parent_id references.
        for l in &mut self.layers {
            if !l.is_group {
                l.expanded = true;
            }
            if let Some(ref pid) = l.parent_id {
                if pid == &l.id || !group_ids.contains(pid) {
                    l.parent_id = None;
                }
            }
        }

        // Break any cycles.
        for i in 0..self.layers.len() {
            let mut visited = std::collections::HashSet::<String>::new();
            visited.insert(self.layers[i].id.clone());
            let mut cur = self.layers[i].parent_id.clone();
            let mut has_cycle = false;
            while let Some(pid) = cur {
                if !visited.insert(pid.clone()) {
                    has_cycle = true;
                    break;
                }
                cur = self
                    .layer_index(&pid)
                    .and_then(|pidx| self.layers[pidx].parent_id.clone());
            }
            if has_cycle {
                self.layers[i].parent_id = None;
            }
        }

        // Rebuild contiguous bottom-to-top order stably: for each parent level,
        // emit children recursively immediately before their group header.
        let mut old_layers = std::mem::take(&mut self.layers);
        let mut by_parent: std::collections::HashMap<Option<String>, Vec<usize>> =
            std::collections::HashMap::new();
        for (i, l) in old_layers.iter().enumerate() {
            by_parent.entry(l.parent_id.clone()).or_default().push(i);
        }
        let mut ordered_indices = Vec::with_capacity(old_layers.len());
        fn emit(
            parent: Option<&str>,
            old_layers: &[LiveLayer],
            by_parent: &std::collections::HashMap<Option<String>, Vec<usize>>,
            out: &mut Vec<usize>,
        ) {
            let key = parent.map(str::to_string);
            let Some(children) = by_parent.get(&key) else {
                return;
            };
            for &idx in children {
                if old_layers[idx].is_group {
                    emit(
                        Some(old_layers[idx].id.as_str()),
                        old_layers,
                        by_parent,
                        out,
                    );
                }
                out.push(idx);
            }
        }
        emit(None, &old_layers, &by_parent, &mut ordered_indices);

        let mut slots: Vec<Option<LiveLayer>> = old_layers.drain(..).map(Some).collect();
        let mut rebuilt = Vec::with_capacity(slots.len());
        for idx in ordered_indices {
            if let Some(layer) = slots[idx].take() {
                rebuilt.push(layer);
            }
        }
        // Append any unreachable safety stragglers at root.
        for maybe in slots {
            if let Some(mut layer) = maybe {
                layer.parent_id = None;
                rebuilt.push(layer);
            }
        }
        self.layers = rebuilt;
    }

    /// Add `layer_id` to the current multi-selection without clearing previously selected layers.
    pub fn select_layer_add(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let mut eff = self.effective_selected_layer_ids();
        let prev_primary = self.selected_layer_id.clone();
        let already = eff.iter().any(|id| id == layer_id);
        if !already {
            eff.push(layer_id.to_string());
        }
        self.selected_layer_id = layer_id.to_string();
        self.selected_layer_ids = eff;
        self.normalize_layer_selection();
        self.layer_selection_anchor_id = Some(layer_id.to_string());
        if self.selected_layer_id != prev_primary {
            self.compact_inactive_layers();
            self.invalidate_tier_cache();
        }
        !already || self.selected_layer_id != prev_primary
    }

    /// Mark `layer_id` as the first (start anchor) layer for range multi-selection.
    pub fn select_layer_as_first(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let prev_primary = self.selected_layer_id.clone();
        let prev_ids = self.effective_selected_layer_ids();
        let prev_anchor = self.layer_selection_anchor_id.clone();
        self.selected_layer_id = layer_id.to_string();
        self.selected_layer_ids = vec![layer_id.to_string()];
        self.layer_selection_anchor_id = Some(layer_id.to_string());
        if self.selected_layer_id != prev_primary {
            self.compact_inactive_layers();
            self.invalidate_tier_cache();
        }
        prev_primary != layer_id
            || prev_ids.len() != 1
            || prev_ids[0] != layer_id
            || prev_anchor.as_deref() != Some(layer_id)
    }

    /// Mark `layer_id` as the last layer for range multi-selection, selecting the contiguous
    /// visible range between the current first (anchor) layer and `layer_id`.
    pub fn select_layer_as_last(&mut self, layer_id: &str) -> bool {
        self.range_select_layer(layer_id)
    }

    /// Remove `layer_id` from the current multi-selection (always keeps at least one selected layer).
    pub fn deselect_layer(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let mut eff = self.effective_selected_layer_ids();
        if eff.len() <= 1 {
            return false;
        }
        let Some(pos) = eff.iter().position(|id| id == layer_id) else {
            return false;
        };
        let prev_primary = self.selected_layer_id.clone();
        eff.remove(pos);
        if self.selected_layer_id == layer_id {
            self.selected_layer_id = eff.last().cloned().unwrap_or_default();
        }
        self.selected_layer_ids = eff;
        if self.layer_selection_anchor_id.as_deref() == Some(layer_id) {
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        }
        if self.selected_layer_id != prev_primary {
            self.compact_inactive_layers();
            self.invalidate_tier_cache();
        }
        true
    }

    /// Effective selected layer IDs in bottom-to-top document order.
    /// Self-heals if `selected_layer_id` was reassigned directly by legacy code paths.
    pub fn effective_selected_layer_ids(&self) -> Vec<String> {
        if self.layers.is_empty() {
            return Vec::new();
        }
        let primary_valid = self.layer_index(&self.selected_layer_id).is_some();
        let primary_id = if primary_valid {
            self.selected_layer_id.as_str()
        } else {
            self.layers.last().unwrap().id.as_str()
        };
        let contains_primary = self.selected_layer_ids.iter().any(|id| id == primary_id);
        if !contains_primary {
            return vec![primary_id.to_string()];
        }
        let mut out = Vec::with_capacity(self.selected_layer_ids.len().max(1));
        for l in &self.layers {
            if self.selected_layer_ids.iter().any(|id| id == &l.id) {
                out.push(l.id.clone());
            }
        }
        if out.is_empty() {
            out.push(primary_id.to_string());
        }
        out
    }

    pub fn is_layer_selected(&self, layer_id: &str) -> bool {
        if layer_id == self.selected_layer_id {
            return self.layer_index(layer_id).is_some();
        }
        let primary_in_list = self
            .selected_layer_ids
            .iter()
            .any(|id| id == &self.selected_layer_id);
        if !primary_in_list {
            return false;
        }
        self.selected_layer_ids.iter().any(|id| id == layer_id)
            && self.layer_index(layer_id).is_some()
    }

    pub fn normalize_layer_selection(&mut self) {
        if self.layers.is_empty() {
            self.selected_layer_id.clear();
            self.selected_layer_ids.clear();
            self.layer_selection_anchor_id = None;
            return;
        }
        if self.layer_index(&self.selected_layer_id).is_none() {
            self.selected_layer_id = self.layers.last().unwrap().id.clone();
        }
        let eff = self.effective_selected_layer_ids();
        self.selected_layer_ids = eff;
        if let Some(anchor) = self.layer_selection_anchor_id.as_deref() {
            if self.layer_index(anchor).is_none() {
                self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
            }
        } else {
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        }
    }

    /// Replace selection with a single layer and reset the range-selection anchor.
    pub fn set_single_selected_layer(&mut self, layer_id: String) -> bool {
        if self.layer_index(&layer_id).is_none() {
            return false;
        }
        let eff = self.effective_selected_layer_ids();
        let changed = self.selected_layer_id != layer_id || eff.len() != 1 || eff[0] != layer_id;
        let primary_changed = self.selected_layer_id != layer_id;
        self.selected_layer_id = layer_id.clone();
        self.selected_layer_ids = vec![layer_id.clone()];
        self.layer_selection_anchor_id = Some(layer_id);
        if primary_changed {
            self.compact_inactive_layers();
            self.invalidate_tier_cache();
        }
        changed
    }

    /// Cmd/Ctrl+click: toggle `layer_id` in/out of the multi-selection.
    pub fn toggle_selected_layer(&mut self, layer_id: &str) -> bool {
        if self.layer_index(layer_id).is_none() {
            return false;
        }
        let mut eff = self.effective_selected_layer_ids();
        let prev_primary = self.selected_layer_id.clone();
        if let Some(pos) = eff.iter().position(|id| id == layer_id) {
            if eff.len() <= 1 {
                // Always keep at least one selected layer.
                self.selected_layer_ids = eff;
                self.layer_selection_anchor_id = Some(layer_id.to_string());
                return false;
            }
            eff.remove(pos);
            if self.selected_layer_id == layer_id {
                self.selected_layer_id = eff.last().cloned().unwrap_or_default();
            }
            self.selected_layer_ids = eff;
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        } else {
            eff.push(layer_id.to_string());
            self.selected_layer_id = layer_id.to_string();
            self.selected_layer_ids = eff;
            self.normalize_layer_selection();
            self.layer_selection_anchor_id = Some(layer_id.to_string());
        }
        if self.selected_layer_id != prev_primary {
            self.compact_inactive_layers();
            self.invalidate_tier_cache();
        }
        true
    }

    /// Shift+click / "Select as Last": select the contiguous visible range between anchor and `layer_id`.
    pub fn range_select_layer(&mut self, layer_id: &str) -> bool {
        let Some(target_idx) = self.layer_index(layer_id) else {
            return false;
        };
        self.normalize_layer_selection();
        let anchor_id = self
            .layer_selection_anchor_id
            .clone()
            .filter(|id| self.layer_index(id).is_some())
            .unwrap_or_else(|| self.selected_layer_id.clone());
        let anchor_idx = self.layer_index(&anchor_id).unwrap_or(target_idx);

        // Prefer contiguous visible panel rows when both endpoints are visible so collapsed
        // groups are selected cleanly as a single row without exposing hidden children.
        let visible = self.visible_panel_indices();
        let next_ids: Vec<String> = if let (Some(a_pos), Some(t_pos)) = (
            visible.iter().position(|&idx| idx == anchor_idx),
            visible.iter().position(|&idx| idx == target_idx),
        ) {
            let lo = a_pos.min(t_pos);
            let hi = a_pos.max(t_pos);
            let chosen: std::collections::HashSet<usize> =
                visible[lo..=hi].iter().copied().collect();
            self.layers
                .iter()
                .enumerate()
                .filter(|(i, _)| chosen.contains(i))
                .map(|(_, l)| l.id.clone())
                .collect()
        } else {
            let lo = anchor_idx.min(target_idx);
            let hi = anchor_idx.max(target_idx);
            self.layers[lo..=hi].iter().map(|l| l.id.clone()).collect()
        };

        let changed = self.selected_layer_ids != next_ids || self.selected_layer_id != layer_id;
        let primary_changed = self.selected_layer_id != layer_id;
        self.selected_layer_ids = next_ids;
        self.selected_layer_id = layer_id.to_string();
        self.layer_selection_anchor_id = Some(anchor_id);
        if primary_changed {
            self.compact_inactive_layers();
            self.invalidate_tier_cache();
        }
        changed
    }

    /// Select all visible layers in the document.
    pub fn select_all_layers(&mut self) -> bool {
        if self.layers.is_empty() {
            return false;
        }
        let visible_set: std::collections::HashSet<usize> =
            self.visible_panel_indices().into_iter().collect();
        let all_ids: Vec<String> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(i, _)| visible_set.contains(i))
            .map(|(_, l)| l.id.clone())
            .collect();
        let eff = self.effective_selected_layer_ids();
        let changed = eff != all_ids;
        self.selected_layer_ids = all_ids;
        if self.layer_index(&self.selected_layer_id).is_none()
            || !self
                .selected_layer_ids
                .iter()
                .any(|id| id == &self.selected_layer_id)
        {
            self.selected_layer_id = self
                .selected_layer_ids
                .last()
                .cloned()
                .unwrap_or_else(|| self.layers.last().unwrap().id.clone());
            self.compact_inactive_layers();
            self.invalidate_tier_cache();
        }
        if self.layer_selection_anchor_id.is_none() {
            self.layer_selection_anchor_id = Some(self.selected_layer_id.clone());
        }
        changed
    }

    /// Collapse multi-layer selection down to only the primary active layer.
    pub fn deselect_multi_layers(&mut self) -> bool {
        self.normalize_layer_selection();
        if self.selected_layer_ids.len() <= 1 {
            return false;
        }
        let id = self.selected_layer_id.clone();
        self.selected_layer_ids = vec![id.clone()];
        self.layer_selection_anchor_id = Some(id);
        true
    }

    /// Move or extend selection vertically along visible panel rows
    /// (`delta > 0` up in UI, `delta < 0` down in UI).
    pub fn step_layer_selection(&mut self, delta: i64, extend: bool) -> bool {
        if self.layers.is_empty() || delta == 0 {
            return false;
        }
        self.normalize_layer_selection();
        let visible = self.visible_panel_indices();
        if visible.is_empty() {
            return false;
        }
        let cur_doc_idx = self
            .layer_index(&self.selected_layer_id)
            .unwrap_or(self.layers.len() - 1);
        let cur_vis_pos = visible
            .iter()
            .position(|&idx| idx == cur_doc_idx)
            .unwrap_or(0) as i64;
        // `visible` is top-to-bottom, so moving up (`delta > 0`) decrements visual index.
        let next_vis_pos = (cur_vis_pos - delta).clamp(0, (visible.len() - 1) as i64) as usize;
        let target_id = self.layers[visible[next_vis_pos]].id.clone();
        if extend {
            self.range_select_layer(&target_id)
        } else {
            self.set_single_selected_layer(target_id)
        }
    }

    /// Export visible layer summaries in top-to-bottom UI order (topmost layer first),
    /// matching standard layer-stack panels while keeping internal `self.layers`
    /// ordered bottom-to-top for compositing.
    pub fn layer_summaries(&self) -> Vec<LayerSummary> {
        let selected_ids = self.effective_selected_layer_ids();
        let anchor_id = self.layer_selection_anchor_id.as_deref();
        let visible_indices = self.visible_panel_indices();
        visible_indices
            .into_iter()
            .enumerate()
            .map(|(stack_index, doc_idx)| {
                let l = &self.layers[doc_idx];
                LayerSummary {
                    stack_index: stack_index as i64,
                    id: l.id.clone(),
                    name: l.name.clone(),
                    visible: l.visible,
                    effective_visible: self.is_effective_visible(doc_idx),
                    opacity: l.opacity,
                    opacity_pct: (l.opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
                    locked: l.locked,
                    effective_locked: self.is_effective_locked(doc_idx),
                    alpha_lock: l.alpha_lock,
                    clipping_mask: l.clipping_mask,
                    blend_mode: l.blend_mode.clone(),
                    is_group: l.is_group,
                    expanded: l.expanded,
                    depth: self.layer_depth(doc_idx) as i64,
                    child_count: if l.is_group {
                        self.group_child_count(&l.id) as i64
                    } else {
                        0
                    },
                    parent_id: l.parent_id.clone().unwrap_or_default(),
                    is_text: l.text.is_some(),
                    is_3d: l.scene_3d.is_some(),
                    is_vector: l.vector_strokes.is_some(),
                    vector_stroke_count: l
                        .vector_strokes
                        .as_ref()
                        .map(|v| v.len() as i64)
                        .unwrap_or(0),
                    scene3d_missing_asset: l.scene_3d.as_ref().is_some_and(|s| s.missing_asset),
                    selected: selected_ids.iter().any(|id| id == &l.id),
                    is_selection_first: anchor_id == Some(l.id.as_str()),
                    thumbnail_url: l.thumbnail_url.clone(),
                }
            })
            .collect()
    }

    pub fn perspective_state(&self) -> PerspectiveState {
        let canvas_h = (self.height.max(1)) as f64;
        let norm_horizon =
            ((self.perspective.horizon_y / canvas_h).clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
        let vp2 = self.perspective.vp2.unwrap_or(Point2::new(
            self.width as f64 * 0.75,
            self.perspective.horizon_y,
        ));
        let vp3 = self.perspective.vp3.unwrap_or(Point2::new(
            self.width as f64 * 0.5,
            self.height as f64 * -0.4,
        ));
        PerspectiveState {
            mode: match self.perspective.mode {
                CreativePerspectiveMode::Off => PerspectiveMode::Off,
                CreativePerspectiveMode::OnePoint => PerspectiveMode::OnePoint,
                CreativePerspectiveMode::TwoPoint => PerspectiveMode::TwoPoint,
                CreativePerspectiveMode::ThreePoint => PerspectiveMode::ThreePoint,
            },
            enabled: self.perspective.enabled,
            visible: self.perspective.visible,
            horizon_y: if norm_horizon == 0.0 {
                0.0
            } else {
                norm_horizon
            },
            vp1_x: self.perspective.vp1.x,
            vp1_y: self.perspective.vp1.y,
            vp2_x: vp2.x,
            vp2_y: vp2.y,
            vp3_x: vp3.x,
            vp3_y: vp3.y,
            snap_tolerance_deg: self.perspective.snap_angle_tolerance_degrees,
        }
    }

    pub fn free_transform_view(&self) -> FreeTransformViewState {
        match self.free_transform.as_ref() {
            Some(ft) => free_transform_to_view(&ft.state, true),
            None => FreeTransformViewState {
                active: false,
                translate_x: 0.0,
                translate_y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 0.0,
                active_handle: String::new(),
            },
        }
    }
}
