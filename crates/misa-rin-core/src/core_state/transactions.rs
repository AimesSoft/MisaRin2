//! Coalesced property drag transactions, cross-layer Undo/Redo coordination, and async filter sessions.

use super::*;

impl CoreState {
    // -------------------------------------------------------------------------
    // Unified Property Drag Transactions & Cross-Layer Undo/Redo Coordinator
    // -------------------------------------------------------------------------

    /// Flush any pending continuous layer-opacity drag transaction into a single `LayerMetaDelta`.
    pub fn flush_pending_opacity_transaction(&mut self) -> bool {
        let Some(tx) = self.pending_opacity_undo.take() else {
            return false;
        };
        let limit = self.prefs.history_limit as usize;
        let Some(doc) = self.documents.iter_mut().find(|d| d.id == tx.doc_id) else {
            return false;
        };
        let mut changed_items = Vec::new();
        for item in tx.initial_items {
            if let Some(idx) = doc.layer_index(&item.layer_id) {
                if (doc.layers[idx].opacity - item.meta.opacity).abs() > 1e-6 {
                    changed_items.push(item);
                }
            }
        }
        if !changed_items.is_empty() {
            let multi = changed_items.len() > 1;
            let first_id = changed_items[0].layer_id.clone();
            doc.push_layers_meta_undo(changed_items, limit);
            if multi {
                doc.mark_changed(true);
            } else {
                doc.mark_layer_opacity_changed(&first_id, true);
            }
            doc.sync_dirty_from_revision();
            self.schedule_thumbnail_refresh();
            true
        } else {
            doc.sync_dirty_from_revision();
            false
        }
    }

    /// Flush any pending continuous perspective horizon / VP drag transaction into a single `PerspectiveDelta`.
    pub fn flush_pending_perspective_transaction(&mut self) -> bool {
        let Some(tx) = self.pending_perspective_undo.take() else {
            return false;
        };
        let limit = self.prefs.history_limit as usize;
        let Some(doc) = self.documents.iter_mut().find(|d| d.id == tx.doc_id) else {
            return false;
        };
        doc.perspective.pointer_up();
        if !perspective_guide_eq(&tx.initial_guide, &doc.perspective) {
            doc.push_perspective_undo(tx.initial_guide, limit);
            doc.mark_overlay_changed();
            true
        } else {
            doc.sync_dirty_from_revision();
            false
        }
    }

    /// Flush any pending continuous text style/rotation drag transaction into a single local `TextDraftSnapshot`.
    pub fn flush_pending_text_draft_transaction(&mut self) -> bool {
        let Some(tx) = self.pending_text_draft_undo.take() else {
            return false;
        };
        if !self.text_tool.session_active {
            return false;
        }
        let cur = self.capture_text_draft_snapshot();
        if tx.initial_snapshot != cur {
            self.text_editor.push_undo_snapshot(tx.initial_snapshot);
            true
        } else {
            false
        }
    }

    /// 消费挂起的 3D 交互渲染请求：以当前最新相机参数执行单帧无损快速光栅化并标脏前后 bbox 并集。
    pub fn flush_pending_scene3d_interactive_render(&mut self) -> bool {
        let Some((doc_id, layer_id)) = self.pending_scene3d_interactive_render.take() else {
            return false;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == doc_id) {
            doc.rerender_3d_layer_interactive(&layer_id, false)
        } else {
            false
        }
    }

    /// Flush all pending continuous property drag transactions so undo/redo or subsequent
    /// commands always observe a clean, finalized history state.
    pub fn flush_pending_property_transactions(&mut self) {
        let _ = self.flush_pending_scene3d_interactive_render();
        let _ = self.flush_pending_opacity_transaction();
        let _ = self.flush_pending_perspective_transaction();
        let _ = self.flush_pending_text_draft_transaction();
    }

    pub(super) fn has_pending_changed_doc_transaction(&self, doc: &LiveDocument) -> bool {
        if let Some(tx) = self.pending_opacity_undo.as_ref() {
            if tx.doc_id == doc.id {
                for item in &tx.initial_items {
                    if let Some(idx) = doc.layer_index(&item.layer_id) {
                        if (doc.layers[idx].opacity - item.meta.opacity).abs() > 1e-6 {
                            return true;
                        }
                    }
                }
            }
        }
        if let Some(tx) = self.pending_perspective_undo.as_ref() {
            if tx.doc_id == doc.id && !perspective_guide_eq(&tx.initial_guide, &doc.perspective) {
                return true;
            }
        }
        false
    }

    pub(super) fn has_pending_changed_text_transaction(&self) -> bool {
        if !self.text_tool.session_active {
            return false;
        }
        if let Some(tx) = self.pending_text_draft_undo.as_ref() {
            return tx.initial_snapshot != self.capture_text_draft_snapshot();
        }
        false
    }

    /// Cancel an uncommitted grab before another operation can consume its
    /// empty tile recorder. The eventual physical release must be a no-op.
    pub(crate) fn cancel_active_grab(&mut self) -> bool {
        let Some((device, at)) = self
            .active_doc()
            .active_stroke
            .as_ref()
            .and_then(|s| s.grab_device.map(|device| (device, s.last_point)))
        else {
            return false;
        };
        self.handle_pointer_event(
            POINTER_CANCEL,
            at.x,
            at.y,
            0.,
            0.,
            0.,
            device,
            0,
            self.stylus_last_timestamp_ms,
        )
    }

    /// Cancel active modal/overlay canvas previews incompatible with whole-canvas geometry changes.
    pub fn cancel_incompatible_canvas_previews(&mut self) {
        self.cancel_crop();
        self.cancel_active_grab();
        if self.text_tool.session_active {
            let _ = self.commit_text_session();
        }
        if self.active_doc().filter_backup.is_some() {
            self.invalidate_filter_jobs();
            self.active_doc_mut().cancel_filter();
            if self.active_dialog == DialogKind::Filter {
                self.active_dialog = DialogKind::None;
            }
        }
        if self.active_doc().free_transform.is_some() {
            self.active_doc_mut().cancel_free_transform();
        }
        if self.active_doc().layer_adjust_preview.is_some() {
            let _ = self.active_doc_mut().cancel_layer_adjust_preview();
            self.active_doc_mut().active_stroke = None;
        }
    }

    /// Sync export options and auto-fit flag whenever undo/redo changes canvas pixel dimensions.
    pub fn sync_after_canvas_dimension_change(&mut self) {
        let (w, h) = {
            let doc = self.active_doc_mut();
            doc.view_auto_fitted = false;
            (doc.width as i64, doc.height as i64)
        };
        self.export_options.width = w;
        self.export_options.height = h;
    }

    /// Reset dangling interactive anchors (curve pen, Shift-line brush anchor, perspective pen preview)
    /// after history navigation so subsequent strokes never connect to undone geometry.
    pub fn reset_dangling_interaction_after_history(&mut self) {
        let doc = self.active_doc_mut();
        let had_curve = !doc.curve_pen.points().is_empty()
            || doc.curve_pen_state.anchor.is_some()
            || doc.curve_pen_state.placing_segment
            || doc.curve_pen_state.pending_end.is_some();
        let had_persp_preview = doc.perspective_pen_preview.is_some();
        doc.curve_pen.clear();
        doc.curve_pen_state = CurvePenInteractiveState::default();
        doc.last_brush_anchor = None;
        doc.perspective_pen_preview = None;
        doc.perspective.reset_lock();
        if had_curve || had_persp_preview {
            doc.mark_overlay_changed();
        }
    }

    // An unfinished selection drag owns a temporary mask. Undo or redo
    // cancels that gesture without consuming an earlier edit or its redo.
    pub(super) fn cancel_selection_move(&mut self) -> bool {
        let doc = self.active_doc_mut();
        if !doc
            .layer_adjust_preview
            .as_ref()
            .is_some_and(|p| p.moves_selection())
        {
            return false;
        }
        doc.cancel_layer_adjust_preview();
        doc.active_stroke = None;
        self.thumb_debouncer.set_stroke_active(false);
        true
    }

    /// Unified Undo coordinator used by `MisaRinEngine::undo`, multi-touch gestures, and `TEXT_ACTION_UNDO`.
    pub fn perform_undo(&mut self) -> bool {
        if self.cancel_crop() {
            return true;
        }
        if self.cancel_bucket_drag_session() {
            return true;
        }
        if self.cancel_active_grab() || self.cancel_selection_move() {
            return true;
        }
        self.flush_pending_property_transactions();

        // 1. Active text editing session: perform local in-session text undo ONLY.
        if self.text_tool.session_active {
            if let Some(prev) = self.text_editor.undo_stack.pop() {
                let cur = self.capture_text_draft_snapshot();
                self.text_editor.redo_stack.push(cur);
                self.apply_text_draft_snapshot(prev);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                self.status_notice = "已撤销文本编辑".to_string();
                return true;
            }
            return false;
        }

        // 2. Active filter preview session: losslessly cancel preview without touching redo_stack.
        if self.active_doc().filter_backup.is_some() {
            self.invalidate_filter_jobs();
            self.active_doc_mut().cancel_filter();
            if self.active_dialog == DialogKind::Filter {
                self.active_dialog = DialogKind::None;
            }
            self.reset_dangling_interaction_after_history();
            self.schedule_thumbnail_refresh();
            self.status_notice = "已取消滤镜预览".to_string();
            return true;
        }

        // 3. Active free transform session: losslessly cancel transform without touching redo_stack.
        if self.active_doc().free_transform.is_some() {
            self.active_doc_mut().cancel_free_transform();
            self.reset_dangling_interaction_after_history();
            self.schedule_thumbnail_refresh();
            self.status_notice = "已取消自由变换".to_string();
            return true;
        }

        // 4. Active zero-copy layer adjust preview: commit if moved (so undo reverts the move), else cancel.
        let limit = self.prefs.history_limit as usize;
        if self.active_doc().layer_adjust_preview.is_some() {
            let moved = self
                .active_doc()
                .layer_adjust_preview
                .as_ref()
                .is_some_and(|p| p.dx != 0 || p.dy != 0);
            if moved {
                let _ = self.active_doc_mut().commit_layer_adjust_preview(limit);
            } else {
                let _ = self.active_doc_mut().cancel_layer_adjust_preview();
            }
            self.active_doc_mut().active_stroke = None;
        }

        // 5. Standard document undo.
        let old_dims = (self.active_doc().width, self.active_doc().height);
        let ok = self.active_doc_mut().undo(limit);
        if ok {
            let new_dims = (self.active_doc().width, self.active_doc().height);
            if new_dims != old_dims {
                self.sync_after_canvas_dimension_change();
            }
            self.reset_dangling_interaction_after_history();
            self.status_notice = "已撤销".to_string();
            self.capture_active_timelapse_commit(
                misa_rin_formats::timelapse::TL_FLAG_UNDO,
                None,
                Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Undo,
                    "撤销",
                    "",
                    "history:undo",
                )),
                true,
            );
            self.schedule_thumbnail_refresh();
        }
        ok
    }

    /// Unified Redo coordinator used by `MisaRinEngine::redo`, multi-touch gestures, and `TEXT_ACTION_REDO`.
    pub fn perform_redo(&mut self) -> bool {
        if self.cancel_crop() {
            return true;
        }
        if self.cancel_bucket_drag_session() {
            return true;
        }
        if self.cancel_active_grab() || self.cancel_selection_move() {
            return true;
        }
        self.flush_pending_property_transactions();

        // 1. Active text editing session: perform local in-session text redo ONLY.
        if self.text_tool.session_active {
            if let Some(next) = self.text_editor.redo_stack.pop() {
                let cur = self.capture_text_draft_snapshot();
                self.text_editor.undo_stack.push(cur);
                self.apply_text_draft_snapshot(next);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                self.status_notice = "已重做文本编辑".to_string();
                return true;
            }
            return false;
        }

        // 2. Do not redo document history while an uncommitted filter or free transform preview is live.
        if self.active_doc().filter_backup.is_some() || self.active_doc().free_transform.is_some() {
            return false;
        }

        // 3. Active zero-copy layer adjust preview: cancel before redoing so redo_stack is preserved.
        if self.active_doc().layer_adjust_preview.is_some() {
            let _ = self.active_doc_mut().cancel_layer_adjust_preview();
            self.active_doc_mut().active_stroke = None;
        }

        // 4. Standard document redo.
        let limit = self.prefs.history_limit as usize;
        let old_dims = (self.active_doc().width, self.active_doc().height);
        let ok = self.active_doc_mut().redo(limit);
        if ok {
            let new_dims = (self.active_doc().width, self.active_doc().height);
            if new_dims != old_dims {
                self.sync_after_canvas_dimension_change();
            }
            self.reset_dangling_interaction_after_history();
            self.status_notice = "已重做".to_string();
            self.capture_active_timelapse_commit(
                misa_rin_formats::timelapse::TL_FLAG_REDO,
                None,
                Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Undo,
                    "重做",
                    "",
                    "history:redo",
                )),
                true,
            );
            self.schedule_thumbnail_refresh();
        }
        ok
    }

    // -------------------------------------------------------------------------
    // Async Latest-Wins Live Filter Preview Pipeline
    // -------------------------------------------------------------------------

    /// Atomically invalidate any in-flight or queued background filter preview job.
    pub fn invalidate_filter_jobs(&self) -> u64 {
        self.filter_worker.invalidate()
    }

    /// Start a live-filter session and asynchronously schedule its initial preview frame.
    pub fn begin_filter_async(&mut self, kind: FilterKind) -> Result<(), String> {
        let _ = self.active_doc_mut().cancel_color_range_selection();
        let generation = self.invalidate_filter_jobs();
        let session = self.active_doc_mut().begin_filter_session(kind)?;
        if filter_is_identity(&session) {
            if let Some(backup) = self.active_doc_mut().filter_backup.as_mut() {
                backup.applied_generation = generation;
                backup.preview_is_full_res = true;
                backup.session.is_preview_pending = false;
            }
            return Ok(());
        }
        self.enqueue_active_filter_job();
        Ok(())
    }

    /// Update live-filter parameters inside the main lock in O(1) and dispatch a latest-wins
    /// background render job without blocking the UI thread.
    pub fn schedule_filter_preview(
        &mut self,
        mut session: FilterSessionState,
    ) -> Result<(), String> {
        if self.active_doc().filter_backup.is_none() {
            return Err("未处于滤镜预览状态".to_string());
        }
        session.active = true;
        if filter_is_identity(&session) {
            let generation = self.invalidate_filter_jobs();
            session.is_preview_pending = false;
            let doc = self.active_doc_mut();
            if let Some(backup) = doc.filter_backup.as_mut() {
                let layer_id = backup.layer_id.clone();
                let orig = backup.original_pixels.clone();
                backup.session = session;
                backup.applied_generation = generation;
                backup.preview_is_full_res = true;
                if let Some(idx) = doc.layer_index(&layer_id) {
                    doc.layers[idx].set_pixels_arc(orig);
                    doc.layers[idx].overflow = None;
                    doc.layers[idx].thumb_dirty = true;
                }
                if doc.selected_layer_id == layer_id {
                    doc.mark_active_layer_changed(false);
                } else {
                    doc.mark_changed(false);
                }
            }
            return Ok(());
        }

        session.is_preview_pending = true;
        if let Some(backup) = self.active_doc_mut().filter_backup.as_mut() {
            backup.session = session;
            backup.preview_is_full_res = false;
        }
        self.enqueue_active_filter_job();
        Ok(())
    }

    /// Re-dispatch a background preview job if the newly active document has an unfinished filter.
    pub fn requeue_active_filter_if_pending(&mut self) {
        let needs_requeue = self
            .active_doc()
            .filter_backup
            .as_ref()
            .is_some_and(|b| !b.preview_is_full_res);
        if needs_requeue {
            if let Some(b) = self.active_doc_mut().filter_backup.as_mut() {
                b.session.is_preview_pending = true;
            }
            self.enqueue_active_filter_job();
        }
    }

    pub(super) fn enqueue_active_filter_job(&mut self) {
        let next_gen = self.filter_generation.fetch_add(1, Ordering::AcqRel) + 1;
        #[cfg(target_family = "wasm")]
        {
            let doc = self.active_doc();
            let Some(backup) = doc.filter_backup.as_ref() else {
                return;
            };
            let layer_id = backup.layer_id.clone();
            let (full_pixels, full_colors) = compute_layer_filter_preview(
                &backup.original_pixels,
                doc.width,
                doc.height,
                &backup.session,
                backup.original_content_bbox,
                doc.selection_mask.as_deref().map(Vec::as_slice),
                backup.edges.as_deref(),
            );
            let doc = self.active_doc_mut();
            if doc.apply_async_filter_preview(&layer_id, full_pixels, full_colors, next_gen, true) {
                self.bridge_mutated = true;
                crate::native_bridge::bump_revision();
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let doc = self.active_doc();
            let Some(backup) = doc.filter_backup.as_ref() else {
                return;
            };
            let job = FilterJob {
                edges: backup.edges.clone(),
                doc_id: doc.id.clone(),
                layer_id: backup.layer_id.clone(),
                width: doc.width,
                height: doc.height,
                original_pixels: Arc::clone(&backup.original_pixels),
                selection_mask: doc.selection_mask.clone(),
                content_bbox: backup.original_content_bbox,
                session: backup.session.clone(),
                generation: next_gen,
            };
            self.filter_worker.enqueue(job);
        }
    }

    /// Commit the active live-filter session, guaranteeing 100% full-resolution exact pixels even
    /// if the user clicks Confirm mid-drag before the background refinement pass finishes.
    pub fn commit_active_filter(&mut self) -> bool {
        if self.active_doc().filter_backup.is_none() {
            return false;
        }
        let expected_gen = self.filter_generation.load(Ordering::Acquire);
        self.invalidate_filter_jobs();
        let limit = self.prefs.history_limit as usize;
        let doc = self.active_doc_mut();
        doc.ensure_filter_full_res_before_commit(expected_gen);
        let committed = doc.commit_filter(limit);
        if committed {
            self.schedule_thumbnail_refresh();
        }
        committed
    }

    /// Cancel the active live-filter session, invalidating any in-flight preview jobs and
    /// losslessly restoring the original pixels, overflow, and text metadata.
    pub fn cancel_active_filter(&mut self) -> bool {
        self.invalidate_filter_jobs();
        let cancelled = self.active_doc_mut().cancel_filter();
        if cancelled {
            self.schedule_thumbnail_refresh();
        }
        cancelled
    }
}
