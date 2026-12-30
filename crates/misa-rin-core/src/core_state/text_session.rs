//! Live canvas text editing session, IME/clipboard/caret controls, viewport projection, and TextLayerGuard.

use super::*;

impl CoreState {


    #[inline]
    pub fn is_text_editing_active(&self) -> bool {
        self.active_tool == CanvasTool::Text && self.text_tool.session_active
    }

    #[inline]
    pub fn sync_text_editing_flag(&self) {
        crate::native_bridge::sync_text_editing_flag_value(self.is_text_editing_active());
    }

    #[inline]
    pub fn active_text_drag_offset(&self) -> (f32, f32) {
        self.active_doc()
            .active_text_preview
            .as_ref()
            .map(|p| (p.drag_dx as f32, p.drag_dy as f32))
            .unwrap_or((0.0, 0.0))
    }

    pub fn current_text_data(&self) -> RinTextData {
        let max_width = if self.text_tool.is_box_mode {
            self.text_tool
                .box_width
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
        } else {
            None
        };
        let box_height = if self.text_tool.is_box_mode {
            self.text_tool
                .box_height
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
        } else {
            None
        };
        RinTextData {
            text: self.text_tool.text.clone(),
            origin_x: self.text_tool.origin_x as f32,
            origin_y: self.text_tool.origin_y as f32,
            font_size: self.text_tool.font_size.clamp(6.0, 1000.0) as f32,
            font_family: self.text_tool.font_family.clone(),
            color: self.prefs.primary_color,
            line_height: self.text_tool.line_height.clamp(0.5, 3.0) as f32,
            letter_spacing: self.text_tool.letter_spacing.clamp(-100.0, 200.0) as f32,
            max_width,
            align: text_align_to_rin(self.text_tool.align.clone()),
            orientation: text_orientation_to_rin(self.text_tool.orientation.clone()),
            antialias: self.text_tool.antialias,
            stroke_enabled: self.text_tool.stroke_enabled,
            stroke_width: self.text_tool.stroke_width.clamp(0.5, 20.0) as f32,
            stroke_color: self.text_tool.stroke_color_argb as u32,
            bold: self.text_tool.bold,
            italic: self.text_tool.italic,
            underline: self.text_tool.underline,
            strikethrough: self.text_tool.strikethrough,
            rotation_deg: normalize_rotation_deg(self.text_tool.rotation_deg) as f32,
            box_height,
        }
    }

    /// Build `RinTextData` containing live IME preedit text spliced at the active caret/selection.
    pub fn current_display_text_data(&self) -> RinTextData {
        let mut td = self.current_text_data();
        let (disp, _, _, _) = self.text_editor.display_text(&self.text_tool.text);
        td.text = disp;
        td
    }

    pub fn capture_text_draft_snapshot(&self) -> TextDraftSnapshot {
        TextDraftSnapshot {
            text: self.text_tool.text.clone(),
            cursor_byte: self.text_editor.cursor_byte,
            anchor_byte: self.text_editor.anchor_byte,
            origin_x: self.text_tool.origin_x,
            origin_y: self.text_tool.origin_y,
            font_family: self.text_tool.font_family.clone(),
            font_size: self.text_tool.font_size,
            line_height: self.text_tool.line_height,
            letter_spacing: self.text_tool.letter_spacing,
            align: self.text_tool.align.clone(),
            orientation: self.text_tool.orientation.clone(),
            antialias: self.text_tool.antialias,
            stroke_enabled: self.text_tool.stroke_enabled,
            stroke_color: self.text_tool.stroke_color_argb as u32,
            stroke_width: self.text_tool.stroke_width,
            color: self.prefs.primary_color,
            bold: self.text_tool.bold,
            italic: self.text_tool.italic,
            underline: self.text_tool.underline,
            strikethrough: self.text_tool.strikethrough,
            rotation_deg: self.text_tool.rotation_deg,
            box_width: self.text_tool.box_width,
            box_height: self.text_tool.box_height,
            is_box_mode: self.text_tool.is_box_mode,
        }
    }

    pub(super) fn apply_text_draft_snapshot(&mut self, snap: TextDraftSnapshot) {
        self.text_tool.text = snap.text;
        self.text_tool.origin_x = snap.origin_x;
        self.text_tool.origin_y = snap.origin_y;
        self.text_tool.font_family = snap.font_family;
        self.text_tool.font_size = snap.font_size;
        self.text_tool.line_height = snap.line_height;
        self.text_tool.letter_spacing = snap.letter_spacing;
        self.text_tool.align = snap.align;
        self.text_tool.orientation = snap.orientation;
        self.text_tool.antialias = snap.antialias;
        self.text_tool.stroke_enabled = snap.stroke_enabled;
        self.text_tool.stroke_color_argb = snap.stroke_color as i64;
        self.text_tool.stroke_width = snap.stroke_width;
        self.text_tool.bold = snap.bold;
        self.text_tool.italic = snap.italic;
        self.text_tool.underline = snap.underline;
        self.text_tool.strikethrough = snap.strikethrough;
        self.text_tool.rotation_deg = snap.rotation_deg;
        self.text_tool.box_width = snap.box_width;
        self.text_tool.box_height = snap.box_height;
        self.text_tool.is_box_mode = snap.is_box_mode;
        self.set_primary_color_quiet(snap.color);
        self.text_editor.clear_preedit();
        self.text_editor.cursor_byte = snap.cursor_byte;
        self.text_editor.anchor_byte = snap.anchor_byte;
        self.text_editor.preferred_axis = None;
        self.text_editor.sync_bounds(&self.text_tool.text);
        self.text_editor.bump_caret_rev();
    }



    /// Splice active IME preedit text into `self.text_tool.text` before commit or hard edit.
    pub(super) fn commit_preedit_into_text(&mut self) -> bool {
        if !self.text_editor.has_preedit() {
            return false;
        }
        let preedit = std::mem::take(&mut self.text_editor.preedit_text);
        self.text_editor.preedit_sel_start = 0;
        self.text_editor.preedit_sel_end = 0;
        let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
        self.text_tool
            .text
            .replace_range(sel_start..sel_end, &preedit);
        let new_pos = sel_start + preedit.len();
        self.text_editor.cursor_byte = new_pos;
        self.text_editor.anchor_byte = new_pos;
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        true
    }

    /// Compact placeholder bounding box used when a new text session has empty text.
    pub fn text_placeholder_bounds(&self, pad: f64) -> Rect2D {
        if let Some(ref geom) = self.text_editor.geometry {
            let (dx, dy) = self.active_text_drag_offset();
            let corners = geom.box_corners_canvas();
            let mut left = (corners[0][0] + dx) as f64;
            let mut right = left;
            let mut top = (corners[0][1] + dy) as f64;
            let mut bottom = top;
            for c in &corners[1..] {
                left = left.min((c[0] + dx) as f64);
                right = right.max((c[0] + dx) as f64);
                top = top.min((c[1] + dy) as f64);
                bottom = bottom.max((c[1] + dy) as f64);
            }
            return Rect2D {
                left: left - pad,
                top: top - pad,
                right: right + pad,
                bottom: bottom + pad,
            };
        }
        let fs = self.text_tool.font_size.clamp(6.0, 1000.0);
        let lh = self.text_tool.line_height.clamp(0.5, 3.0);
        let (default_w, default_h) = match self.text_tool.orientation {
            TextOrientation::Horizontal => ((fs * 0.75).max(16.0), (fs * lh).max(16.0)),
            TextOrientation::Vertical => ((fs * lh).max(16.0), (fs * 1.05).max(16.0)),
        };
        let bw = if self.text_tool.is_box_mode {
            self.text_tool.box_width.unwrap_or(default_w).max(16.0)
        } else {
            default_w
        };
        let bh = if self.text_tool.is_box_mode {
            self.text_tool.box_height.unwrap_or(default_h).max(16.0)
        } else {
            default_h
        };
        Rect2D {
            left: self.text_tool.origin_x - pad,
            top: self.text_tool.origin_y - pad,
            right: self.text_tool.origin_x + bw + pad,
            bottom: self.text_tool.origin_y + bh + pad,
        }
    }

    /// Re-rasterize `text_tool` (including active IME preedit) into `active_doc.active_text_preview`
    /// and refresh `text_editor.geometry` for 1:1 WYSIWYG canvas compositing & interaction.
    pub fn rebuild_active_text_preview(&mut self) {
        if !self.text_tool.session_active {
            return;
        }
        self.text_editor.sync_bounds(&self.text_tool.text);
        let td = self.current_display_text_data();
        let editing_layer_id = self.text_tool.editing_layer_id.clone();
        let active_idx = self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1));

        let original_data = self.documents[active_idx]
            .active_text_preview
            .as_ref()
            .filter(|p| p.editing_layer_id == editing_layer_id)
            .and_then(|p| p.original_data.clone())
            .or_else(|| {
                editing_layer_id.as_deref().and_then(|id| {
                    self.documents[active_idx]
                        .layers
                        .iter()
                        .find(|l| l.id == id)
                        .and_then(|l| l.text.clone())
                })
            });

        let (bitmap, geometry) = if td.text.is_empty() {
            let geom = LiveDocument::layout_text_geometry(&mut self.text_engine, &td);
            let bmp = RenderedTextBitmap {
                width: 0,
                height: 0,
                left: td.origin_x.round() as i32,
                top: td.origin_y.round() as i32,
                baseline_y: geom.ascent,
                bounds_width: geom.box_width,
                bounds_height: geom.box_height,
                pixels: Vec::new(),
            };
            (bmp, geom)
        } else {
            match LiveDocument::rasterize_text_with_geometry(&mut self.text_engine, &td) {
                Ok((bmp, geom)) => (bmp, geom),
                Err(_) => {
                    let geom = LiveDocument::layout_text_geometry(&mut self.text_engine, &td);
                    let bmp = RenderedTextBitmap {
                        width: 0,
                        height: 0,
                        left: td.origin_x.round() as i32,
                        top: td.origin_y.round() as i32,
                        baseline_y: geom.ascent,
                        bounds_width: geom.box_width,
                        bounds_height: geom.box_height,
                        pixels: Vec::new(),
                    };
                    (bmp, geom)
                }
            }
        };

        self.text_editor.geometry = Some(geometry);
        self.documents[active_idx].set_active_text_preview(Some(ActiveTextPreview {
            editing_layer_id,
            original_data,
            bitmap,
            drag_dx: 0,
            drag_dy: 0,
            dirty_bounds: None,
        }));
        self.documents[active_idx].mark_overlay_changed();
        self.sync_text_editing_flag();
    }

    /// Ensure `text_editor.geometry` is populated whenever a session is active.
    pub(super) fn ensure_text_geometry(&mut self) -> Option<TextLayoutGeometry> {
        if !self.text_tool.session_active {
            return None;
        }
        if self.text_editor.geometry.is_none() {
            let td = self.current_display_text_data();
            let geom = LiveDocument::layout_text_geometry(&mut self.text_engine, &td);
            self.text_editor.geometry = Some(geom);
        }
        self.text_editor.geometry.clone()
    }

    /// Begin live re-editing of an existing unlocked text layer (commits any previous session first
    /// and restores `td.color` into `prefs.primary_color`).
    pub fn begin_edit_text_layer(&mut self, layer_id: &str) -> Result<(), String> {
        if self.text_tool.session_active
            && self.text_tool.editing_layer_id.as_deref() != Some(layer_id)
        {
            let _ = self.commit_text_session();
        }
        let (layer_id_owned, td) = {
            let doc = self.active_doc();
            let layer = doc
                .layers
                .iter()
                .find(|l| l.id == layer_id)
                .ok_or_else(|| "未找到图层".to_string())?;
            if layer.locked {
                return Err("该文本图层已锁定，无法编辑".to_string());
            }
            let Some(ref td) = layer.text else {
                return Err("该图层不是可编辑文本图层".to_string());
            };
            (layer.id.clone(), td.clone())
        };

        self.text_tool.session_active = true;
        self.text_tool.session_seq = self.text_tool.session_seq.saturating_add(1);
        self.text_tool.editing_layer_id = Some(layer_id_owned.clone());
        self.text_tool.text = td.text.clone();
        self.text_tool.origin_x = td.origin_x as f64;
        self.text_tool.origin_y = td.origin_y as f64;
        self.text_tool.font_family = td.font_family.clone();
        self.text_tool.font_size = (td.font_size as f64).clamp(6.0, 1000.0);
        self.text_tool.line_height = (td.line_height as f64).clamp(0.5, 3.0);
        self.text_tool.letter_spacing = (td.letter_spacing as f64).clamp(-100.0, 200.0);
        self.text_tool.align = text_align_from_rin(td.align);
        self.text_tool.orientation = text_orientation_from_rin(td.orientation);
        self.text_tool.antialias = td.antialias;
        self.text_tool.stroke_enabled = td.stroke_enabled;
        self.text_tool.stroke_width = (td.stroke_width as f64).clamp(0.5, 20.0);
        self.text_tool.stroke_color_argb = td.stroke_color as i64;
        self.text_tool.bold = td.bold;
        self.text_tool.italic = td.italic;
        self.text_tool.underline = td.underline;
        self.text_tool.strikethrough = td.strikethrough;
        self.text_tool.rotation_deg = normalize_rotation_deg(td.rotation_deg as f64);
        self.text_tool.box_width = td
            .max_width
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v as f64);
        self.text_tool.box_height = td
            .box_height
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v as f64);
        self.text_tool.is_box_mode =
            self.text_tool.box_width.is_some() || self.text_tool.box_height.is_some();

        self.text_editor.reset_for_text(&self.text_tool.text, true);

        // Restore text layer's color back into the active primary color swatch.
        self.set_primary_color_quiet(td.color);

        self.hover_text_layer_id = None;
        self.active_doc_mut().selected_layer_id = layer_id_owned;
        self.active_doc_mut().invalidate_tier_cache();
        self.rebuild_active_text_preview();
        self.sync_text_editing_flag();
        Ok(())
    }

    /// Toggle active text tool between point text and area text box mode.
    pub fn toggle_text_box_mode(&mut self) -> bool {
        if self.text_tool.session_active {
            self.flush_pending_text_draft_transaction();
            let snap = self.capture_text_draft_snapshot();
            self.text_editor.push_undo_snapshot(snap);
        }
        if self.text_tool.is_box_mode {
            self.text_tool.is_box_mode = false;
            self.text_tool.box_width = None;
            self.text_tool.box_height = None;
        } else {
            let fs = self.text_tool.font_size.clamp(6.0, 1000.0);
            let (gw, gh) = self
                .text_editor
                .geometry
                .as_ref()
                .map(|g| (g.box_width as f64, g.box_height as f64))
                .unwrap_or((fs * 6.0, fs * 2.0));
            self.text_tool.is_box_mode = true;
            self.text_tool.box_width = Some(gw.max(fs * 2.0));
            self.text_tool.box_height = Some(gh.max(fs * 1.5));
        }
        if self.text_tool.session_active {
            self.rebuild_active_text_preview();
        }
        true
    }

    /// Commit the active text session onto the canvas:
    /// - Splices any active IME preedit into `text_tool.text` first so no characters are lost.
    /// - Empty text cancels silently (no layer created, no undo pushed, original layer intact).
    /// - Non-empty text pushes 1 clean Undo snapshot (capturing untouched pre-edit pixels),
    ///   commits the rasterized bitmap, ends the session, and schedules async thumbnail refresh.
    pub fn commit_text_session(&mut self) -> Result<bool, String> {
        if !self.text_tool.session_active {
            if self.active_doc().active_text_preview.is_some() {
                self.active_doc_mut().set_active_text_preview(None);
            }
            self.text_editor.geometry = None;
            self.text_editor.pointer_mode = TextPointerMode::Idle;
            self.sync_text_editing_flag();
            return Ok(false);
        }

        // Auto-merge pending IME preedit so direct commit / tool switch never drops composition text.
        let merged_preedit = self.commit_preedit_into_text();

        let edit_id_opt = self.text_tool.editing_layer_id.clone();
        let text_trimmed_empty = self.text_tool.text.trim().is_empty();
        self.text_tool.session_active = false;
        self.text_tool.editing_layer_id = None;
        self.hover_text_layer_id = None;
        self.pending_text_draft_undo = None;
        self.text_editor.reset_for_text("", false);
        self.text_editor.geometry = None;
        self.sync_text_editing_flag();

        if text_trimmed_empty {
            self.active_doc_mut().set_active_text_preview(None);
            self.active_doc_mut().mark_overlay_changed();
            return Ok(false);
        }

        let td = self.current_text_data();
        let limit = self.prefs.history_limit as usize;
        let active_idx = self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1));

        // Take preview BEFORE pushing undo so the underlying layer pixels are 100% clean pre-edit state!
        let taken_preview = self.documents[active_idx].active_text_preview.take();
        let (bitmap, drag_dx, drag_dy) = match taken_preview {
            Some(tp) if !merged_preedit && tp.bitmap.width > 0 && tp.bitmap.height > 0 => {
                (tp.bitmap, tp.drag_dx, tp.drag_dy)
            }
            _ => (
                LiveDocument::rasterize_text_bitmap(&mut self.text_engine, &td)?,
                0,
                0,
            ),
        };

        let locale = self.effective_locale_tag();
        let target_id = if let Some(edit_id) = edit_id_opt {
            if self.documents[active_idx].layer_index(&edit_id).is_some() {
                self.documents[active_idx].push_undo(limit);
                edit_id
            } else {
                let doc = &mut self.documents[active_idx];
                doc.push_undo(limit);
                let title_preview: String = td.text.chars().take(12).collect();
                let name = if title_preview.trim().is_empty() {
                    crate::i18n::text_layer_default_name(locale).to_string()
                } else {
                    crate::i18n::text_layer_titled_name(locale, &title_preview)
                };
                let layer = LiveLayer::blank(name, doc.width, doc.height);
                let id = layer.id.clone();
                let insert_at = doc
                    .selected_layer_index()
                    .map(|i| (i + 1).min(doc.layers.len()))
                    .unwrap_or(doc.layers.len());
                doc.layers.insert(insert_at, layer);
                doc.selected_layer_id = id.clone();
                doc.invalidate_tier_cache();
                id
            }
        } else {
            let doc = &mut self.documents[active_idx];
            doc.push_undo(limit);
            let title_preview: String = td.text.chars().take(12).collect();
            let name = if title_preview.trim().is_empty() {
                crate::i18n::text_layer_default_name(locale).to_string()
            } else {
                crate::i18n::text_layer_titled_name(locale, &title_preview)
            };
            let layer = LiveLayer::blank(name, doc.width, doc.height);
            let id = layer.id.clone();
            let insert_at = doc
                .selected_layer_index()
                .map(|i| (i + 1).min(doc.layers.len()))
                .unwrap_or(doc.layers.len());
            doc.layers.insert(insert_at, layer);
            doc.selected_layer_id = id.clone();
            doc.invalidate_tier_cache();
            id
        };

        let td_for_record = td.clone();
        self.documents[active_idx]
            .write_rendered_text_into_layer(&target_id, &bitmap, drag_dx, drag_dy, td)?;
        self.documents[active_idx].mark_overlay_changed();
        self.schedule_thumbnail_refresh();
        self.record_text_layer_step(&td_for_record);
        self.clear_touch_modifiers();
        self.status_notice = "已渲染文本图层".to_string();
        Ok(true)
    }

    /// Cancel the active text session losslessly (Esc): clears `active_text_preview` so the
    /// untouched underlying layer pixels immediately reappear.
    pub fn cancel_text_session(&mut self) -> bool {
        let was_active =
            self.text_tool.session_active || self.active_doc().active_text_preview.is_some();
        self.text_tool.session_active = false;
        self.text_tool.editing_layer_id = None;
        self.text_tool.text.clear();
        self.hover_text_layer_id = None;
        self.pending_text_draft_undo = None;
        self.text_editor.reset_for_text("", false);
        self.text_editor.geometry = None;
        if self.active_doc().active_text_preview.is_some() {
            self.active_doc_mut().set_active_text_preview(None);
        }
        self.active_doc_mut().mark_overlay_changed();
        self.clear_touch_modifiers();
        self.sync_text_editing_flag();
        was_active
    }

    // -------------------------------------------------------------------------
    // Direct Canvas Text Editing Operations (Bridge FFI & Keyboard/IME)
    // -------------------------------------------------------------------------

    /// Insert committed UTF-8 text (replaces active selection, clears IME preedit, records local undo).
    pub fn text_insert(&mut self, input: &str) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        let had_preedit = self.text_editor.has_preedit();
        if input.is_empty() && !had_preedit {
            return false;
        }
        self.flush_pending_text_draft_transaction();
        let snap = self.capture_text_draft_snapshot();
        self.text_editor.push_undo_snapshot(snap);
        self.text_editor.clear_preedit();
        let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
        self.text_tool.text.replace_range(sel_start..sel_end, input);
        let new_pos = sel_start + input.len();
        self.text_editor.cursor_byte = new_pos;
        self.text_editor.anchor_byte = new_pos;
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        self.rebuild_active_text_preview();
        self.bridge_mutated = true;
        true
    }

    /// Update IME preedit (marked text) and selection within preedit (in UTF-16 code units).
    pub fn text_set_preedit(
        &mut self,
        preedit: &str,
        sel_start_utf16: u32,
        sel_len_utf16: u32,
    ) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        if preedit.is_empty() {
            return self.text_clear_preedit();
        }
        let start_b = utf16_offset_to_utf8(preedit, sel_start_utf16 as usize);
        let end_b = utf16_offset_to_utf8(
            preedit,
            (sel_start_utf16 as usize).saturating_add(sel_len_utf16 as usize),
        );
        self.text_editor.preedit_text.clear();
        self.text_editor.preedit_text.push_str(preedit);
        self.text_editor.preedit_sel_start = start_b.min(end_b);
        self.text_editor.preedit_sel_end = start_b.max(end_b);
        self.text_editor.bump_caret_rev();
        self.rebuild_active_text_preview();
        self.bridge_mutated = true;
        true
    }

    /// Clear active IME preedit text without committing it.
    pub fn text_clear_preedit(&mut self) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        if !self.text_editor.clear_preedit() {
            return false;
        }
        self.text_editor.bump_caret_rev();
        self.rebuild_active_text_preview();
        self.bridge_mutated = true;
        true
    }

    /// Execute a cross-platform keyboard editing / navigation / style action (`TEXT_ACTION_*`).
    /// Returns `(changed, text_tool_state_changed)` so callers know whether to wake Bern UI.
    pub fn text_key_action(&mut self, action_code: u32, modifiers: u32) -> (bool, bool) {
        if !self.is_text_editing_active() {
            return (false, false);
        }
        self.text_editor.sync_bounds(&self.text_tool.text);

        let shift = (modifiers & MOD_SHIFT) != 0;
        let word_mod = (modifiers & (MOD_ALT | MOD_CTRL)) != 0;
        let cmd_mod = (modifiers & MOD_META) != 0;
        let vertical = self.text_tool.orientation == TextOrientation::Vertical;

        // Cancel: if IME preedit is active, cancel preedit ONLY without closing the text session.
        if action_code == TEXT_ACTION_CANCEL {
            if self.text_editor.has_preedit() {
                self.text_clear_preedit();
                return (true, true);
            }
            let closed = self.cancel_text_session();
            if closed {
                self.bridge_mutated = true;
            }
            return (closed, closed);
        }

        if action_code == TEXT_ACTION_COMMIT
            || (action_code == TEXT_ACTION_NEWLINE && (modifiers & (MOD_META | MOD_CTRL)) != 0)
        {
            let _ = self.commit_text_session();
            self.bridge_mutated = true;
            return (true, true);
        }

        self.flush_pending_text_draft_transaction();

        match action_code {
            // Navigation actions
            TEXT_ACTION_LEFT
            | TEXT_ACTION_RIGHT
            | TEXT_ACTION_UP
            | TEXT_ACTION_DOWN
            | TEXT_ACTION_HOME
            | TEXT_ACTION_END
            | TEXT_ACTION_DOC_START
            | TEXT_ACTION_DOC_END => {
                if self.text_editor.has_preedit() {
                    self.commit_preedit_into_text();
                    self.rebuild_active_text_preview();
                }
                let geom = self.ensure_text_geometry();
                let text = self.text_tool.text.as_str();
                let cur = self.text_editor.cursor_byte;
                let (sel_start, sel_end) = self.text_editor.selection_range(text);
                let has_sel = sel_start < sel_end;

                // Map visual arrows to inline (prev/next char) vs cross-line (prev/next line/column)
                let new_cursor = match action_code {
                    TEXT_ACTION_HOME => {
                        self.text_editor.preferred_axis = None;
                        geom.as_ref()
                            .map(|g| g.line_bounds_for_offset(cur).0)
                            .unwrap_or(0)
                    }
                    TEXT_ACTION_END => {
                        self.text_editor.preferred_axis = None;
                        geom.as_ref()
                            .map(|g| g.line_bounds_for_offset(cur).1)
                            .unwrap_or(text.len())
                    }
                    TEXT_ACTION_DOC_START => {
                        self.text_editor.preferred_axis = None;
                        0
                    }
                    TEXT_ACTION_DOC_END => {
                        self.text_editor.preferred_axis = None;
                        text.len()
                    }
                    TEXT_ACTION_LEFT if !vertical => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).0)
                                .unwrap_or(0)
                        } else if word_mod {
                            prev_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_start
                        } else {
                            prev_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_RIGHT if !vertical => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).1)
                                .unwrap_or(text.len())
                        } else if word_mod {
                            next_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_end
                        } else {
                            next_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_UP if !vertical => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            0
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, -1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            0
                        }
                    }
                    TEXT_ACTION_DOWN if !vertical => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            text.len()
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, 1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            text.len()
                        }
                    }
                    // Vertical manga text: Up/Down moves along column; Left moves to next column (+1), Right moves to previous column (-1).
                    TEXT_ACTION_UP => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).0)
                                .unwrap_or(0)
                        } else if word_mod {
                            prev_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_start
                        } else {
                            prev_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_DOWN => {
                        self.text_editor.preferred_axis = None;
                        if cmd_mod {
                            geom.as_ref()
                                .map(|g| g.line_bounds_for_offset(cur).1)
                                .unwrap_or(text.len())
                        } else if word_mod {
                            next_word_offset(text, cur)
                        } else if !shift && has_sel {
                            sel_end
                        } else {
                            next_char_offset(text, cur)
                        }
                    }
                    TEXT_ACTION_LEFT => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            text.len()
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, 1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            text.len()
                        }
                    }
                    TEXT_ACTION_RIGHT => {
                        if cmd_mod {
                            self.text_editor.preferred_axis = None;
                            0
                        } else if let Some(ref g) = geom {
                            let (next_off, axis) =
                                g.move_cross_line(cur, -1, self.text_editor.preferred_axis);
                            self.text_editor.preferred_axis = Some(axis);
                            next_off
                        } else {
                            0
                        }
                    }
                    _ => cur,
                };

                let clamped =
                    TextEditorState::clamp_char_boundary(&self.text_tool.text, new_cursor);
                self.text_editor.cursor_byte = clamped;
                if !shift {
                    self.text_editor.anchor_byte = clamped;
                }
                self.text_editor.bump_caret_rev();
                self.active_doc_mut().mark_overlay_changed();
                (true, false)
            }

            TEXT_ACTION_SELECT_ALL => {
                if self.text_editor.has_preedit() {
                    self.commit_preedit_into_text();
                    self.rebuild_active_text_preview();
                }
                self.text_editor.anchor_byte = 0;
                self.text_editor.cursor_byte = self.text_tool.text.len();
                self.text_editor.preferred_axis = None;
                self.text_editor.bump_caret_rev();
                self.active_doc_mut().mark_overlay_changed();
                (true, false)
            }

            TEXT_ACTION_BACKSPACE => {
                if self.text_editor.has_preedit() {
                    self.text_clear_preedit();
                    return (true, true);
                }
                let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
                let del_start = if sel_start < sel_end {
                    sel_start
                } else if sel_start == 0 {
                    return (false, false);
                } else if cmd_mod {
                    self.ensure_text_geometry()
                        .map(|g| g.line_bounds_for_offset(sel_start).0)
                        .unwrap_or(0)
                } else if word_mod {
                    prev_word_offset(&self.text_tool.text, sel_start)
                } else {
                    prev_char_offset(&self.text_tool.text, sel_start)
                };
                if del_start >= sel_end {
                    return (false, false);
                }
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.text.replace_range(del_start..sel_end, "");
                self.text_editor.cursor_byte = del_start;
                self.text_editor.anchor_byte = del_start;
                self.text_editor.preferred_axis = None;
                self.text_editor.bump_caret_rev();
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_DELETE => {
                if self.text_editor.has_preedit() {
                    self.text_clear_preedit();
                    return (true, true);
                }
                let (sel_start, sel_end) = self.text_editor.selection_range(&self.text_tool.text);
                let del_end = if sel_start < sel_end {
                    sel_end
                } else if sel_end >= self.text_tool.text.len() {
                    return (false, false);
                } else if word_mod {
                    next_word_offset(&self.text_tool.text, sel_end)
                } else {
                    next_char_offset(&self.text_tool.text, sel_end)
                };
                if del_end <= sel_start {
                    return (false, false);
                }
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.text.replace_range(sel_start..del_end, "");
                self.text_editor.cursor_byte = sel_start;
                self.text_editor.anchor_byte = sel_start;
                self.text_editor.preferred_axis = None;
                self.text_editor.bump_caret_rev();
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_NEWLINE => {
                let ok = self.text_insert("\n");
                (ok, ok)
            }

            TEXT_ACTION_TAB => {
                let ok = self.text_insert("\t");
                (ok, ok)
            }

            TEXT_ACTION_UNDO => {
                let ok = self.perform_undo();
                (ok, ok)
            }

            TEXT_ACTION_REDO => {
                let ok = self.perform_redo();
                (ok, ok)
            }

            TEXT_ACTION_TOGGLE_BOLD => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.bold = !self.text_tool.bold;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_TOGGLE_ITALIC => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.italic = !self.text_tool.italic;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_TOGGLE_UNDERLINE => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.underline = !self.text_tool.underline;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_TOGGLE_STRIKETHROUGH => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                self.text_tool.strikethrough = !self.text_tool.strikethrough;
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_INCREASE_FONT_SIZE | TEXT_ACTION_DECREASE_FONT_SIZE => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                let step = if shift { 10.0 } else { 2.0 };
                let delta = if action_code == TEXT_ACTION_INCREASE_FONT_SIZE {
                    step
                } else {
                    -step
                };
                self.text_tool.font_size = (self.text_tool.font_size + delta).clamp(6.0, 1000.0);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_INCREASE_LETTER_SPACING | TEXT_ACTION_DECREASE_LETTER_SPACING => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                let step = if shift { 5.0 } else { 1.0 };
                let delta = if action_code == TEXT_ACTION_INCREASE_LETTER_SPACING {
                    step
                } else {
                    -step
                };
                self.text_tool.letter_spacing =
                    (self.text_tool.letter_spacing + delta).clamp(-100.0, 200.0);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            TEXT_ACTION_INCREASE_LINE_HEIGHT | TEXT_ACTION_DECREASE_LINE_HEIGHT => {
                let snap = self.capture_text_draft_snapshot();
                self.text_editor.push_undo_snapshot(snap);
                let step = if shift { 0.2 } else { 0.05 };
                let delta = if action_code == TEXT_ACTION_INCREASE_LINE_HEIGHT {
                    step
                } else {
                    -step
                };
                self.text_tool.line_height =
                    ((self.text_tool.line_height + delta) * 100.0).round() / 100.0;
                self.text_tool.line_height = self.text_tool.line_height.clamp(0.5, 3.0);
                self.rebuild_active_text_preview();
                self.bridge_mutated = true;
                (true, true)
            }

            _ => (false, false),
        }
    }

    /// Multi-click selection in canvas text session:
    /// 1 = place caret (Shift extends selection), 2 = select word, 3 = select line/column, 4+ = select all.
    pub fn text_pointer_click(
        &mut self,
        canvas_x: f64,
        canvas_y: f64,
        click_count: u32,
        modifiers: u32,
    ) -> (bool, bool) {
        let mut wake_ui = false;
        if !self.is_text_editing_active() {
            if self.active_tool != CanvasTool::Text {
                return (false, false);
            }
            let pos = Point2::new(canvas_x, canvas_y);
            if let Some((hit_id, is_locked)) = self.active_doc().hit_test_text_layer_any(pos) {
                if is_locked {
                    self.status_notice = "该文本图层已锁定，无法编辑".to_string();
                    self.bridge_mutated = true;
                    return (true, true);
                }
                if self.begin_edit_text_layer(&hit_id).is_err() {
                    return (false, false);
                }
                self.bridge_mutated = true;
                wake_ui = true;
            } else {
                return (false, false);
            }
        }

        if self.text_editor.has_preedit() {
            self.commit_preedit_into_text();
            self.rebuild_active_text_preview();
            self.bridge_mutated = true;
            wake_ui = true;
        }

        let Some(geom) = self.ensure_text_geometry() else {
            return (wake_ui, wake_ui);
        };
        let (dx, dy) = self.active_text_drag_offset();
        let raw_off = geom.hit_test_canvas(canvas_x as f32 - dx, canvas_y as f32 - dy);
        let offset = TextEditorState::clamp_char_boundary(&self.text_tool.text, raw_off);

        match click_count {
            0 | 1 => {
                if (modifiers & MOD_SHIFT) != 0 {
                    self.text_editor.cursor_byte = offset;
                } else {
                    self.text_editor.anchor_byte = offset;
                    self.text_editor.cursor_byte = offset;
                }
            }
            2 => {
                let (s, e) = word_bounds_at(&self.text_tool.text, offset);
                self.text_editor.anchor_byte = s;
                self.text_editor.cursor_byte = e;
            }
            3 => {
                let (s, e) = geom.line_bounds_for_offset(offset);
                let s = TextEditorState::clamp_char_boundary(&self.text_tool.text, s);
                let e = TextEditorState::clamp_char_boundary(&self.text_tool.text, e);
                self.text_editor.anchor_byte = s;
                self.text_editor.cursor_byte = e;
            }
            _ => {
                self.text_editor.anchor_byte = 0;
                self.text_editor.cursor_byte = self.text_tool.text.len();
            }
        }
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        self.active_doc_mut().mark_overlay_changed();
        (true, wake_ui)
    }

    /// Copy (or cut when `cut == true`) the active text selection. Returns `None` if no selection.
    pub fn text_copy_selection(&mut self, cut: bool) -> (Option<String>, bool) {
        if !self.is_text_editing_active() {
            return (None, false);
        }
        if self.text_editor.has_preedit() {
            return (None, false);
        }
        let (s, e) = self.text_editor.selection_range(&self.text_tool.text);
        if s >= e {
            return (None, false);
        }
        let selected = self.text_tool.text[s..e].to_string();
        if cut {
            let snap = self.capture_text_draft_snapshot();
            self.text_editor.push_undo_snapshot(snap);
            self.text_tool.text.replace_range(s..e, "");
            self.text_editor.cursor_byte = s;
            self.text_editor.anchor_byte = s;
            self.text_editor.preferred_axis = None;
            self.text_editor.bump_caret_rev();
            self.rebuild_active_text_preview();
            self.bridge_mutated = true;
            (Some(selected), true)
        } else {
            (Some(selected), false)
        }
    }

    /// Return the current display text (including active IME preedit) when a session is active.
    pub fn text_get_display_content(&self) -> Option<String> {
        if !self.is_text_editing_active() {
            return None;
        }
        Some(self.text_editor.display_text(&self.text_tool.text).0)
    }

    /// Set active selection using UTF-16 code-unit `(loc, len)` offsets (used by macOS `NSTextInputClient` / Win32 TSF / Android InputConnection).
    pub fn text_set_selection_utf16(&mut self, loc: u32, len: u32) -> bool {
        if !self.is_text_editing_active() {
            return false;
        }
        if self.text_editor.has_preedit() {
            self.text_editor.clear_preedit();
            self.rebuild_active_text_preview();
        }
        let start = utf16_offset_to_utf8(&self.text_tool.text, loc as usize);
        let end = utf16_offset_to_utf8(
            &self.text_tool.text,
            (loc as usize).saturating_add(len as usize),
        );
        self.text_editor.anchor_byte = start;
        self.text_editor.cursor_byte = end;
        self.text_editor.preferred_axis = None;
        self.text_editor.bump_caret_rev();
        self.active_doc_mut().mark_overlay_changed();
        true
    }

    /// Query IME anchor segment (canvas space) and UTF-16 selected/marked ranges:
    /// `(x0, y0, x1, y1, sel_loc, sel_len, marked_loc, marked_len)`.
    pub fn text_get_ime_state(&mut self) -> Option<(f32, f32, f32, f32, u32, u32, u32, u32)> {
        if !self.is_text_editing_active() {
            return None;
        }
        let geom = self.ensure_text_geometry()?;
        let (dx, dy) = self.active_text_drag_offset();
        let (disp, caret_byte, sel_opt, preedit_opt) =
            self.text_editor.display_text(&self.text_tool.text);
        let (c0, c1) = geom.caret_segment_canvas(caret_byte);
        let (sel_loc, sel_len) = if let Some((s, e)) = sel_opt {
            let l0 = utf8_offset_to_utf16(&disp, s);
            let l1 = utf8_offset_to_utf16(&disp, e);
            (l0 as u32, l1.saturating_sub(l0) as u32)
        } else {
            let l0 = utf8_offset_to_utf16(&disp, caret_byte);
            (l0 as u32, 0u32)
        };
        let (marked_loc, marked_len) = if let Some((ps, pe)) = preedit_opt {
            let m0 = utf8_offset_to_utf16(&disp, ps);
            let m1 = utf8_offset_to_utf16(&disp, pe);
            (m0 as u32, m1.saturating_sub(m0) as u32)
        } else {
            (0u32, 0u32)
        };
        Some((
            c0[0] + dx,
            c0[1] + dy,
            c1[0] + dx,
            c1[1] + dy,
            sel_loc,
            sel_len,
            marked_loc,
            marked_len,
        ))
    }



    /// Record the main canvas logical viewport size (including rulers) and ruler thickness.
    pub fn set_canvas_viewport(&mut self, view_w: f64, view_h: f64, ruler_px: f64) {
        if !view_w.is_finite() || !view_h.is_finite() || view_w <= 0.0 || view_h <= 0.0 {
            return;
        }
        self.canvas_view_w = view_w;
        self.canvas_view_h = view_h;
        if ruler_px.is_finite() && ruler_px >= 0.0 {
            self.canvas_ruler_px = ruler_px;
        }
        self.canvas_viewport_explicit = true;
    }

    /// Map a canvas-space point `(x, y)` to main canvas viewport logical coordinates,
    /// matching all five native/web hosts (rulers, mirror preview, zoom, pan, rotation).
    pub fn canvas_to_view(&self, pos: Point2) -> (f64, f64) {
        let doc = self.active_doc();
        let r = self.canvas_ruler_px;
        let paint_w = (self.canvas_view_w - r).max(1.0);
        let paint_h = (self.canvas_view_h - r).max(1.0);
        let lx = if doc.mirror_preview {
            doc.width as f64 - pos.x
        } else {
            pos.x
        };
        let ox = (lx - doc.width as f64 * 0.5) * doc.view_zoom;
        let oy = (pos.y - doc.height as f64 * 0.5) * doc.view_zoom;
        let rad = doc.view_rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let vx = r + paint_w * 0.5 + doc.view_pan_x + (ox * cos_r - oy * sin_r);
        let vy = r + paint_h * 0.5 + doc.view_pan_y + (ox * sin_r + oy * cos_r);
        (vx, vy)
    }

    /// Trigger the cursor-adjacent frozen text-layer guard HUD for the currently selected text layer.
    pub fn trigger_text_layer_guard(&mut self, canvas_pos: Option<Point2>) {
        let locale = self.effective_locale_tag();
        self.status_notice = crate::i18n::notice_text_layer_rasterize_required(locale).to_string();
        let Some(layer_id) = self
            .active_doc()
            .selected_layer()
            .filter(|l| l.text.is_some())
            .map(|l| l.id.clone())
        else {
            return;
        };
        self.trigger_text_layer_guard_for_layer(layer_id, canvas_pos);
    }

    /// Trigger the cursor-adjacent frozen text-layer guard HUD targeting a specific text layer id.
    pub fn trigger_text_layer_guard_for_layer(
        &mut self,
        layer_id: String,
        canvas_pos: Option<Point2>,
    ) {
        let locale = self.effective_locale_tag();
        self.status_notice = crate::i18n::notice_text_layer_rasterize_required(locale).to_string();
        let width = match locale {
            "en" => 264.0,
            "ko" => 256.0,
            "ja" => 240.0,
            _ => 216.0,
        };
        let height = 32.0;
        let gap = 16.0;
        let pad = 10.0;
        let r = self.canvas_ruler_px;

        let (cx, cy) = if let Some(pos) = canvas_pos.or(self.last_hover_canvas_pos) {
            self.canvas_to_view(pos)
        } else {
            (self.canvas_view_w * 0.5, self.canvas_view_h * 0.45)
        };

        let mut flipped_left = false;
        let mut left = cx + gap;
        if left + width + pad > self.canvas_view_w {
            flipped_left = true;
            left = (cx - gap - width).max(r + pad);
        }
        let min_left = r + pad;
        let max_left = (self.canvas_view_w - width - pad).max(min_left);
        left = left.clamp(min_left, max_left).round();

        let min_top = r + pad;
        let max_top = (self.canvas_view_h - height - pad).max(min_top);
        let top = (cy - height * 0.5).clamp(min_top, max_top).round();

        self.text_layer_guard_gen = self.text_layer_guard_gen.wrapping_add(1);
        let generation = self.text_layer_guard_gen;
        self.text_layer_guard = Some(TextLayerGuardRuntime {
            x: left,
            y: top,
            width,
            height,
            flipped_left,
            layer_id,
            total_ms: 3800.0,
            remaining_ms: 3800.0,
            last_tick_ms: monotonic_now_ms(),
            hovered: false,
            generation,
        });
        self.bridge_mutated = true;
        crate::native_bridge::start_text_layer_guard_ticker(generation);
    }

    /// Advance the countdown timer for the active text-layer guard HUD.
    /// Returns `true` if still visible, or `false` if absent, superseded, or just expired.
    pub fn tick_text_layer_guard(&mut self, expected_gen: Option<u64>) -> bool {
        let Some(g) = self.text_layer_guard.as_mut() else {
            return false;
        };
        if let Some(expected) = expected_gen {
            if g.generation != expected {
                return false;
            }
        }
        let now = monotonic_now_ms();
        let dt = (now - g.last_tick_ms).clamp(0.0, 250.0);
        g.last_tick_ms = now;
        if !g.hovered {
            g.remaining_ms = (g.remaining_ms - dt).max(0.0);
        }
        if g.remaining_ms <= 0.0 {
            self.text_layer_guard = None;
            return false;
        }
        true
    }

    /// Immediately dismiss the cursor-adjacent text-layer guard HUD.
    pub fn dismiss_text_layer_guard(&mut self) {
        self.text_layer_guard = None;
    }

    /// Dismiss the guard HUD if the active document's selected layer no longer matches it.
    pub fn dismiss_text_layer_guard_if_layer_changed(&mut self) {
        let selected_id = self.active_doc().selected_layer_id.as_str();
        if self
            .text_layer_guard
            .as_ref()
            .is_some_and(|g| g.layer_id != selected_id)
        {
            self.text_layer_guard = None;
        }
    }

    /// Pause/resume the text-layer guard countdown when the pointer enters/leaves the HUD.
    pub fn set_text_layer_guard_hovered(&mut self, hovered: bool) {
        let Some(g) = self.text_layer_guard.as_mut() else {
            return;
        };
        let was_hovered = g.hovered;
        g.hovered = hovered;
        g.last_tick_ms = monotonic_now_ms();
        if was_hovered && !hovered {
            g.remaining_ms = g.remaining_ms.max(1600.0);
        }
    }

}
