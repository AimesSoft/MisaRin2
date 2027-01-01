//! Locale & brush preview sync, active doc/tool accessors, diagnostics, thumbnails, and color state.

use super::*;

impl CoreState {
    pub fn effective_locale_tag(&self) -> &'static str {
        if let Some(ov) = self.prefs.locale_override {
            return match ov {
                LocaleOverride::ZhCn => "zh-Hans",
                LocaleOverride::ZhTw => "zh-Hant",
                LocaleOverride::En => "en",
                LocaleOverride::Ja => "ja",
                LocaleOverride::Ko => "ko",
            };
        }
        let ui_lang = bern::platform::ui_language();
        if !ui_lang.trim().is_empty() {
            let norm = ui_lang.replace('-', "_").trim().to_ascii_lowercase();
            if norm.starts_with("zh_hant")
                || norm.starts_with("zh_tw")
                || norm.starts_with("zh_hk")
                || norm.starts_with("zh_mo")
            {
                return "zh-Hant";
            }
            if norm.starts_with("zh") {
                return "zh-Hans";
            }
            if norm.starts_with("ja") {
                return "ja";
            }
            if norm.starts_with("ko") {
                return "ko";
            }
            if norm.starts_with("en") {
                return "en";
            }
        }
        "zh-Hans"
    }

    pub fn brush_preview_color_argb(&self) -> u32 {
        match self.prefs.theme_mode {
            PrefThemeMode::Light => 0xFF1C_1C20,
            PrefThemeMode::Dark | PrefThemeMode::System => 0xFFEA_EAEA,
        }
    }

    pub fn brush_preview_active_color_argb(&self) -> u32 {
        match self.prefs.theme_mode {
            PrefThemeMode::Light => 0xFFEA_EAEA,
            PrefThemeMode::Dark | PrefThemeMode::System => 0xFF1C_1C20,
        }
    }

    pub fn save_brush_library_state_wasm_if_needed(&self) {
        #[cfg(target_family = "wasm")]
        if let Ok(bytes) = self.brush_library.export_state_json() {
            let _ = bern::storage::Store::host().write(WASM_BRUSH_LIBRARY_STORAGE_KEY, &bytes);
        }
    }

    pub fn refresh_brush_previews(&mut self) {
        const LIST_W: u32 = 240;
        const LIST_H: u32 = 48;
        const DRAFT_W: u32 = 520;
        const DRAFT_H: u32 = 160;
        const TIP_SIZE: u32 = 64;

        let color = self.brush_preview_color_argb();
        let active_color = self.brush_preview_active_color_argb();
        let presets: Vec<BrushPreset> = self.brush_library.presets().to_vec();
        let mut next_urls = HashMap::with_capacity(presets.len());
        let mut next_active_urls = HashMap::with_capacity(presets.len());
        for preset in &presets {
            let mut stroke = None;
            for (tint, slot, urls) in [
                (color, "brush_preview", &mut next_urls),
                (active_color, "brush_preview_active", &mut next_active_urls),
            ] {
                let h = crate::brush_preview::brush_preview_hash(preset, LIST_W, LIST_H, tint);
                let url = if let Some(cached) = self
                    .brush_preview_cache
                    .get(&h)
                    .filter(|m| mem_images::has_url(&m.url))
                {
                    cached.clone()
                } else {
                    let preview = Arc::clone(stroke.get_or_insert_with(|| {
                        Arc::new(crate::brush_preview::prepare_stroke(
                            preset,
                            self.brush_library.shape_library_mut(),
                            &self.pattern_library,
                        ))
                    }));
                    let media = mem_images::put_preview(
                        &format!("{slot}/{}", preset.id),
                        LIST_W,
                        LIST_H,
                        move || crate::brush_preview::render_stroke(&preview, LIST_W, LIST_H, tint),
                    );
                    self.brush_preview_cache.insert(h, media.clone());
                    media
                };
                urls.insert(preset.id.clone(), url);
            }
        }
        self.brush_preview_urls = next_urls;
        self.brush_active_preview_urls = next_active_urls;

        let shape_ids: Vec<String> = self
            .brush_library
            .shape_library()
            .shapes()
            .iter()
            .map(|s| s.id.clone())
            .collect();
        let mut next_tips = HashMap::with_capacity(shape_ids.len());
        for sid in &shape_ids {
            let mut key_hash: u64 = 0x71E9_2341_ABCD_5511;
            for b in sid.as_bytes() {
                key_hash ^= *b as u64;
                key_hash = key_hash.wrapping_mul(0x0000_0100_0000_01B3);
            }
            for b in color.to_le_bytes() {
                key_hash ^= b as u64;
                key_hash = key_hash.wrapping_mul(0x0000_0100_0000_01B3);
            }
            let url = if let Some(cached) = self
                .brush_preview_cache
                .get(&key_hash)
                .filter(|m| mem_images::has_url(&m.url))
            {
                cached.clone()
            } else {
                let asset = self
                    .brush_library
                    .shape_library_mut()
                    .tip_asset(sid, Some(128))
                    .ok()
                    .cloned();
                let slot = format!("brush_tip/{sid}");
                let id = sid.clone();
                let media = mem_images::put_preview(&slot, TIP_SIZE, TIP_SIZE, move || {
                    crate::brush_preview::render_tip(asset.as_deref(), &id, TIP_SIZE, color)
                });
                self.brush_preview_cache.insert(key_hash, media.clone());
                media
            };
            next_tips.insert(sid.clone(), url);
        }
        self.brush_tip_preview_urls = next_tips;

        // Refresh live large preview & is_modified flag on brush_editor_draft
        let draft_preset = brush_preset_from_info(&self.brush_editor_draft);
        let dh = crate::brush_preview::brush_preview_hash(&draft_preset, DRAFT_W, DRAFT_H, color);
        let draft_url = if let Some(cached) = self
            .brush_preview_cache
            .get(&dh)
            .filter(|m| mem_images::has_url(&m.url))
        {
            cached.clone()
        } else {
            let preview = crate::brush_preview::prepare_stroke(
                &draft_preset,
                self.brush_library.shape_library_mut(),
                &self.pattern_library,
            );
            let media =
                mem_images::put_preview("brush_draft_preview", DRAFT_W, DRAFT_H, move || {
                    crate::brush_preview::render_stroke(&preview, DRAFT_W, DRAFT_H, color)
                });
            self.brush_preview_cache.insert(dh, media.clone());
            media
        };
        self.brush_editor_draft.preview_url = draft_url;
        if let Some(active) = self
            .brush_active_preview_urls
            .get(&self.brush_editor_draft.id)
        {
            self.brush_editor_draft.active_preview_url = active.clone();
        }
        self.brush_editor_draft.is_modified =
            self.compute_draft_is_modified(&self.brush_editor_draft);
        self.refresh_brush_pattern_previews();
    }

    pub fn refresh_brush_pattern_previews(&mut self) {
        Self::register_pattern_previews(
            &self.pattern_library,
            &mut self.brush_pattern_preview_urls,
        );
    }

    pub(super) fn register_pattern_previews(
        library: &BrushPatternLibrary,
        urls: &mut HashMap<String, bern::media::MediaSource>,
    ) {
        for def in library.definitions() {
            if !urls.contains_key(&def.id) {
                #[cfg(not(target_family = "wasm"))]
                if !def.is_builtin {
                    use misa_rin_formats::pattern_library::PATTERN_PREVIEW_SIZE as SIZE;
                    if let Some(asset) = library.asset(&def.id) {
                        let media = mem_images::put_preview(
                            &format!("pattern/{}", def.id),
                            SIZE,
                            SIZE,
                            move || asset.raster().map(|r| r.preview_rgba()).unwrap_or_default(),
                        );
                        urls.insert(def.id.clone(), media);
                    }
                    continue;
                }
                if let Some(data_url) = library.pattern_preview_data_url(&def.id) {
                    urls.insert(def.id.clone(), bern::media::MediaSource::new(data_url));
                }
            }
        }
    }

    /// Update a single brush dynamics curve channel on `brush_editor_draft` (all 11 channels)
    /// and refresh the live draft preview & `is_modified` state.
    pub fn set_brush_draft_curve_channel_curve(&mut self, channel: &str, curve: &str) -> bool {
        let trimmed = curve.trim();
        let c = if trimmed.is_empty() {
            "0,0;1,1;".to_string()
        } else {
            trimmed.to_string()
        };
        let d = &mut self.brush_editor_draft;
        match channel.trim() {
            "size" => d.size_curve = c,
            "opacity" => d.opacity_curve = c,
            "flow" => d.flow_curve = c,
            "softness" => d.softness_curve = c,
            "rotation" => d.rotation_curve = c,
            "ratio" => d.ratio_curve = c,
            "spacing" => d.spacing_curve = c,
            "scatter" => d.scatter_curve = c,
            "hue" => d.hue_curve = c,
            "saturation" => d.saturation_curve = c,
            "value" => d.value_curve = c,
            _ => return false,
        }
        self.refresh_brush_previews();
        true
    }

    /// Re-center the symmetry ruler axis on the active document's center.
    pub fn reset_symmetry_axis_to_active_doc(&mut self) {
        let (w, h) = {
            let doc = self.active_doc();
            (doc.width.max(1) as f64, doc.height.max(1) as f64)
        };
        self.symmetry.axis_x = w * 0.5;
        self.symmetry.axis_y = h * 0.5;
    }

    pub fn compute_draft_is_modified(&self, draft: &BrushPresetInfo) -> bool {
        let Some(saved) = self
            .brush_library
            .presets()
            .iter()
            .find(|p| p.id == draft.id)
        else {
            return true;
        };
        let locale = self.effective_locale_tag();
        let mut draft_preset = brush_preset_from_info(draft);
        if self.brush_library.is_name_localized(saved, locale)
            && draft.name == self.brush_library.display_name_for(saved, locale)
        {
            draft_preset.name = saved.name.clone();
        }
        let base_or_saved = self.brush_library.base_preset(&draft.id).unwrap_or(saved);
        !draft_preset.is_same_as(base_or_saved) || !draft_preset.is_same_as(saved)
    }

    pub fn sync_pack_brush_localizations(&mut self) {
        self.brush_library.clear_pack_localizations();
        for (pack_id, table) in self.plugins.collect_pack_brush_localizations() {
            self.brush_library.set_pack_localizations(&pack_id, table);
        }
    }

    pub fn refresh_for_locale_change(&mut self) {
        self.palette_revision += 1;
        let locale = self.effective_locale_tag();
        self.plugins.set_locale(locale);
        self.timelapse.set_locale(locale);
        self.sync_pack_brush_localizations();

        let draft_id = self.brush_editor_draft.id.clone();
        if !self.brush_editor_draft.is_modified {
            self.sync_brush_editor_draft_from_id(&draft_id);
        } else {
            self.refresh_brush_previews();
        }

        self.bedrock_state.animations = self.bedrock_host.animation_infos_localized(locale);
        self.rebuild_filtered_bedrock_animations();

        self.anime_pose_state.poses = crate::anime_pose_host::builtin_pose_infos_localized(locale);
        self.anime_pose_state.hand_presets =
            crate::anime_pose_host::builtin_hand_pose_infos_localized(locale);
        self.anime_pose_state.bust_presets =
            crate::anime_pose_host::builtin_bust_preset_infos_localized(locale);
        self.anime_pose_host
            .sync_body_morphs_to_state(&mut self.anime_pose_state, locale);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, locale);
        if !self.anime_pose_state.is_custom_pose {
            self.anime_pose_state.pose_label = crate::anime_pose_host::anime_pose_label_localized(
                &self.anime_pose_state.pose_id,
                locale,
            );
        }
        self.anime_pose_state.sun_time_label =
            crate::anime_pose_host::format_sun_time_label_localized(
                self.anime_pose_state.sun_time_hours,
                locale,
            );

        for card in &mut self.floating_cards {
            for act in &mut card.actions {
                act.label = crate::i18n::floating_card_action_label(&act.id, &act.label, locale);
            }
            if card.plugin_id == "minecraft-bedrock-3d" {
                if let Some(scene) = self.bedrock_scenes.get(&card.id) {
                    card.title = match scene.model_kind {
                        BedrockModelKind::Steve => {
                            crate::i18n::bedrock_model_title("steve", locale).to_string()
                        }
                        BedrockModelKind::Alex => {
                            crate::i18n::bedrock_model_title("alex", locale).to_string()
                        }
                        BedrockModelKind::Cube => {
                            crate::i18n::bedrock_model_title("cube", locale).to_string()
                        }
                        BedrockModelKind::Custom => scene.model_name.clone(),
                    };
                    card.subtitle = if scene.animation_name.trim().is_empty() {
                        crate::i18n::bedrock_no_animation_label(locale).to_string()
                    } else {
                        crate::bedrock_host::resolve_bedrock_animation_display_name_localized(
                            &scene.animation_name,
                            locale,
                        )
                        .0
                    };
                }
            } else if card.plugin_id == ANIME_POSE_PLUGIN_ID {
                card.title = crate::i18n::anime_pose_card_title(locale).to_string();
                card.subtitle = self.anime_pose_state.pose_label.clone();
            }
        }
        self.refresh_handref_for_locale(locale);
    }

    pub fn brush_preset_to_info_localized(&self, p: &BrushPreset) -> BrushPresetInfo {
        let locale = self.effective_locale_tag();
        let is_builtin = self.brush_library.is_built_in(&p.id);
        let mut info = brush_preset_to_info(p, is_builtin);
        info.name = self.brush_library.display_name_for(p, locale);
        if let Some(pack_id) = p.pack_id.as_deref() {
            if let Some(localized_pack) = self.plugins.localized_pack_title(pack_id, locale) {
                info.pack_name = localized_pack;
            }
        }
        info.is_modified = self.brush_library.is_preset_modified(&p.id);
        if let Some(url) = self.brush_preview_urls.get(&p.id) {
            info.preview_url = url.clone();
        }
        if let Some(active_url) = self.brush_active_preview_urls.get(&p.id) {
            info.active_preview_url = active_url.clone();
        }
        info
    }

    pub fn sync_brush_editor_draft_from_id(&mut self, brush_id: &str) {
        if let Some(preset) = self
            .brush_library
            .presets()
            .iter()
            .find(|p| p.id == brush_id)
            .cloned()
        {
            let mut info = self.brush_preset_to_info_localized(&preset);
            info.is_modified = self.brush_library.is_preset_modified(&preset.id);
            self.brush_editor_draft = info;
            self.refresh_brush_previews();
        }
    }

    pub fn localized_palette_cards(&self) -> Vec<PaletteCardInfo> {
        self.palette_cards
            .iter()
            .map(|card| self.localized_palette_card(card))
            .collect()
    }

    pub(crate) fn localized_palette_card(&self, card: &PaletteCardInfo) -> PaletteCardInfo {
        let locale = self.effective_locale_tag();
        let mut cloned = card.clone();
        let pack_id = card.pack_id.trim();
        let sub_key = palette_card_pack_sub_key(&card.id, pack_id);
        let mut table = None;
        if card.is_builtin {
            cloned.name = crate::i18n::builtin_palette_card_name(&card.id, &card.name, locale);
            if matches!(
                card.id.as_str(),
                "builtin_basic" | "builtin_skin" | "builtin_cel_rgb"
            ) {
                for (idx, sw) in cloned.swatches.iter_mut().enumerate() {
                    sw.name =
                        crate::i18n::builtin_palette_swatch_name(&card.id, idx, &sw.name, locale);
                }
            }
        } else if !pack_id.is_empty() {
            if let Some(title) = self
                .plugins
                .localized_pack_palette_title(pack_id, sub_key, locale)
            {
                cloned.name = title;
            }
            table = self.plugins.palette_localizations(pack_id);
        }
        crate::palette_groups::populate(card, &mut cloned, table, sub_key, locale);
        cloned
    }

    pub fn active_doc(&self) -> &LiveDocument {
        &self.documents[self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1))]
    }

    pub fn active_doc_mut(&mut self) -> &mut LiveDocument {
        let idx = self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1));
        &mut self.documents[idx]
    }

    /// When automatic history mode is active and multiple documents are open, keep combined
    /// undo/redo memory across all open documents within the host's global budget.
    pub fn enforce_auto_history_global_budget(&mut self) {
        if self.prefs.history_limit != misa_rin_formats::preferences::HISTORY_LIMIT_AUTO
            || self.documents.len() <= 1
        {
            return;
        }
        let global_budget = crate::document::history_budget::global_auto_history_budget_bytes();
        self.enforce_auto_history_global_budget_with_bytes(global_budget);
    }

    /// Enforce a combined automatic history byte budget across all open documents,
    /// trimming background tabs first while respecting each document's safety floor.
    pub fn enforce_auto_history_global_budget_with_bytes(&mut self, global_budget: usize) {
        if self.documents.len() <= 1 {
            return;
        }
        let total_used: usize = self
            .documents
            .iter()
            .map(|d| d.history_extra_memory_bytes())
            .sum();
        if total_used <= global_budget {
            return;
        }

        let active_idx = self
            .active_doc_index
            .min(self.documents.len().saturating_sub(1));
        let active_used = self.documents[active_idx].history_extra_memory_bytes();
        let bg_count = self.documents.len() - 1;
        let active_cap = global_budget.saturating_mul(7) / 10;
        let bg_total_allowance = global_budget.saturating_sub(active_used.min(active_cap));
        let bg_per_doc = (bg_total_allowance / bg_count).max(1);

        for (idx, doc) in self.documents.iter_mut().enumerate() {
            if idx == active_idx {
                continue;
            }
            let budget = crate::document::history_budget::compute_auto_history_budget_with_bytes(
                bg_per_doc as u64,
                doc.width,
                doc.height,
            );
            doc.trim_history_with_budget(budget);
        }

        let bg_remaining: usize = self
            .documents
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != active_idx)
            .map(|(_, d)| d.history_extra_memory_bytes())
            .sum();
        let active_allowance = global_budget.saturating_sub(bg_remaining).max(1);
        let active_doc = &mut self.documents[active_idx];
        let active_budget = crate::document::history_budget::compute_auto_history_budget_with_bytes(
            active_allowance as u64,
            active_doc.width,
            active_doc.height,
        );
        active_doc.trim_history_with_budget(active_budget);
    }

    /// O(1) check whether any dynamic canvas overlay is active (selection, visible perspective
    /// guide, free transform, curve pen, shape preview, text preview, or text hover highlight).
    #[inline]
    pub fn has_active_overlay(&self) -> bool {
        let doc = self.active_doc();
        if self.crop.is_some()
            || self.bucket_drag_session.is_some()
            || doc.has_active_document_overlay()
        {
            return true;
        }
        if self.active_tool == CanvasTool::Text {
            if self.text_tool.session_active {
                return true;
            }
            if let Some(id) = self.hover_text_layer_id.as_deref() {
                if doc
                    .layers
                    .iter()
                    .any(|l| l.id == id && l.visible && !l.locked && l.text.is_some())
                {
                    return true;
                }
            }
        }
        false
    }

    /// O(1) check whether the continuous spray splatter tool is currently held down.
    #[inline]
    /// Build brush/tool fidelity metadata for action stroke recording.
    pub(crate) fn build_stroke_record_meta(
        &self,
        tool: &CanvasTool,
        override_smoothing_zero: bool,
    ) -> crate::actions::StrokeRecordMeta {
        let mut meta = crate::actions::StrokeRecordMeta::default();
        match tool {
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::SelectionPen
            | CanvasTool::CurvePen
            | CanvasTool::PerspectivePen => {
                meta.brush_id = Some(self.brush_library.selected_id().to_string());
                if override_smoothing_zero {
                    meta.stabilizer_strength = Some(0.0);
                    meta.streamline_strength = Some(0.0);
                } else {
                    meta.stabilizer_strength = Some(self.prefs.stroke_stabilizer_strength);
                    meta.stabilizer_curve = Some(StrokeStabilizer::CURVE_VERSION);
                    meta.streamline_strength = Some(if self.appearance_tuning.feature_streamline {
                        self.prefs.streamline_strength
                    } else {
                        0.0
                    });
                }
            }
            CanvasTool::Spray => {
                meta.spray_mode = Some(
                    match self.prefs.spray_texture {
                        SprayTexturePreference::Solid => "smudge",
                        SprayTexturePreference::Screentone => "screentone",
                    }
                    .to_string(),
                );
            }
            CanvasTool::Scatter => {
                meta.spray_mode = Some(
                    match self.prefs.scatter_texture {
                        ScatterTexturePreference::Circle => "scatter_circle",
                        ScatterTexturePreference::Leaf => "scatter_leaf",
                    }
                    .to_string(),
                );
            }
            CanvasTool::Smudge => {
                meta.smudge_strength = Some(self.prefs.smudge_strength);
                meta.smudge_softness = Some(self.prefs.smudge_softness);
            }
            CanvasTool::Liquify => {
                meta.liquify_strength = Some(self.prefs.liquify_strength);
                meta.liquify_softness = Some(self.prefs.liquify_softness);
                meta.liquify_mix = Some(self.prefs.liquify_mix);
                meta.liquify_options = Some(self.prefs.liquify_options);
            }
            _ => {}
        }
        meta
    }

    pub(crate) fn stroke_color_opacity(color_argb: u32) -> f64 {
        let a = (color_argb >> 24) & 0xFF;
        if a == 0 {
            1.0
        } else {
            (a as f64 / 255.0).clamp(0.0, 1.0)
        }
    }

    pub(crate) fn points_to_compact_json(pts: &[Point2]) -> String {
        let arr: Vec<[f64; 2]> = pts
            .iter()
            .map(|p| [(p.x * 100.0).round() / 100.0, (p.y * 100.0).round() / 100.0])
            .collect();
        serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn is_spraying(&self) -> bool {
        self.active_doc()
            .active_stroke
            .as_ref()
            .is_some_and(|s| s.spray_active || s.scatter_active)
    }

    pub fn active_brush_preset(&self) -> BrushPreset {
        let sel = self.brush_library.selected_id();
        self.brush_library
            .presets()
            .iter()
            .find(|p| p.id == sel)
            .cloned()
            .unwrap_or_default()
    }

    /// Active brush preset merged with the user's global `pen_antialias_level`.
    pub fn effective_brush_preset(&self) -> BrushPreset {
        let mut preset = self.active_brush_preset();
        preset.antialias_level = self.prefs.pen_antialias_level.clamp(0, 9) as i32;
        preset
    }

    /// Zero-allocation `Copy` brush rasterization parameters for hot pointer paths (`POINTER_MOVE`).
    pub fn effective_brush_draw_params(&self) -> BrushDrawParams {
        let sel = self.brush_library.selected_id();
        let aa = self.prefs.pen_antialias_level.clamp(0, 9) as u32;
        if let Some(preset) = self.brush_library.presets().iter().find(|p| p.id == sel) {
            BrushDrawParams::from_preset_with_aa(preset, aa)
        } else {
            let def = BrushPreset::default();
            BrushDrawParams::from_preset_with_aa(&def, aa)
        }
    }

    // A mask uses tip coverage, including flow, opacity, texture and AA. Color
    // mixing and the preset's eraser flag cannot override selection Add/Erase.
    pub(super) fn stroke_draw_params(&self, selection: bool) -> BrushDrawParams {
        let mut params = self.effective_brush_draw_params();
        if selection {
            params.smudge_enabled = false;
            params.is_eraser = false;
            params.blend_mode = 0;
            params.color_dynamics_enabled = false;
        }
        params
    }

    /// Return whether an active interactive stroke or drag is currently suspending background
    /// thumbnail work.
    pub fn is_stroke_active(&self) -> bool {
        self.thumb_debouncer.is_stroke_active()
    }

    /// Returns true only when an active freehand paint / selection-pen stroke is
    /// in progress (excluding brush resize, free transform, perspective/3D drags,
    /// eyedropper, and preview-based shape/selection/vector/curve/text tools).
    pub fn is_freehand_stroke_active(&self) -> bool {
        self.brush_resize.is_none()
            && self.scene3d_camera_drag.is_none()
            && self.scene3d_gizmo_drag.is_none()
            && self
                .active_doc()
                .free_transform
                .as_ref()
                .is_none_or(|ft| ft.state.active_handle().is_none())
            && self.active_doc().perspective.active_handle().is_none()
            && self
                .active_doc()
                .active_stroke
                .as_ref()
                .is_some_and(|s| s.is_freehand_paint)
    }

    /// Stable string identifier for `CanvasTool` exported in `overlay_json`.
    pub fn active_tool_id(tool: &CanvasTool) -> &'static str {
        match tool {
            CanvasTool::LayerAdjust => "layer_adjust",
            CanvasTool::Crop => "crop",
            CanvasTool::Pen => "pen",
            CanvasTool::PerspectivePen => "perspective_pen",
            CanvasTool::Spray => "spray",
            CanvasTool::Scatter => "scatter",
            CanvasTool::Smudge => "smudge",
            CanvasTool::Grab => "grab",
            CanvasTool::Liquify => "liquify",
            CanvasTool::CurvePen => "curve_pen",
            CanvasTool::VectorPen => "vector_pen",
            CanvasTool::Shape => "shape",
            CanvasTool::Eraser => "eraser",
            CanvasTool::IntersectEraser => "intersect_eraser",
            CanvasTool::Bucket => "bucket",
            CanvasTool::EncloseFill => "enclose_fill",
            CanvasTool::MagicWand => "magic_wand",
            CanvasTool::Eyedropper => "eyedropper",
            CanvasTool::Selection => "selection",
            CanvasTool::Lasso => "lasso",
            CanvasTool::SelectionPen => "selection_pen",
            CanvasTool::Text => "text",
            CanvasTool::Hand => "hand",
            CanvasTool::Rotate => "rotate",
        }
    }

    /// Semi-transparent `#8A2BE2` selection mask fill alpha matching MisaRin1:
    /// - Magic wand: `0x55 / 255` (~33.3%)
    /// - Selection pen: `0x33 / 255` (20.0%)
    /// - Other tools: `0.0` (marching ants only)
    pub fn selection_fill_alpha(tool: &CanvasTool) -> f64 {
        match tool {
            CanvasTool::MagicWand => 85.0 / 255.0,
            CanvasTool::SelectionPen => 51.0 / 255.0,
            _ => 0.0,
        }
    }

    pub fn active_selection_fill_alpha(&self) -> f64 {
        if self.active_doc().color_range.is_some() {
            return 0.0;
        }
        match self.active_tool {
            CanvasTool::Lasso if self.prefs.lasso_mask_enabled => 85.0 / 255.0,
            _ => Self::selection_fill_alpha(&self.active_tool),
        }
    }

    /// Cursor style hint exported in `overlay_json` so native canvases only draw brush circles
    /// for brush-type tools and show native/tool-specific cursors for non-brush tools.
    pub fn cursor_kind_id(tool: &CanvasTool, free_transform_active: bool) -> &'static str {
        if free_transform_active {
            return "crosshair";
        }
        match tool {
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::IntersectEraser
            | CanvasTool::Spray
            | CanvasTool::Scatter
            | CanvasTool::Smudge
            | CanvasTool::Grab
            | CanvasTool::Liquify
            | CanvasTool::SelectionPen => "brush",
            CanvasTool::Hand | CanvasTool::LayerAdjust => "hand",
            CanvasTool::Rotate => "rotate",
            CanvasTool::Eyedropper => "eyedropper",
            CanvasTool::Bucket => "bucket",
            CanvasTool::MagicWand => "wand",
            CanvasTool::Text => "text",
            CanvasTool::Selection
            | CanvasTool::Lasso
            | CanvasTool::EncloseFill
            | CanvasTool::Shape
            | CanvasTool::PerspectivePen
            | CanvasTool::CurvePen
            | CanvasTool::Crop
            | CanvasTool::VectorPen => "crosshair",
        }
    }

    /// Bind a `Weak<Mutex<CoreState>>` handle so background debounced thumbnail and latest-wins
    /// preview workers can write results back into this `CoreState` instance safely.
    pub fn attach_self_weak(&self, weak: Weak<Mutex<CoreState>>) {
        self.thumb_debouncer.attach_core(weak.clone());
        self.bedrock_worker.attach_core(weak.clone());
        self.bedrock_bake_worker.attach_core(weak.clone());
        self.cube3d_worker.attach_core(weak.clone());
        self.anime_pose_worker.attach_core(weak.clone());
        self.handref_worker.attach_core(weak.clone());
        self.filter_worker.attach_core(weak);
    }

    /// Schedule a 500ms debounced background disk write for preferences & companion tuning.
    pub fn save_preferences_best_effort(&self) {
        enqueue_preferences_save(
            self.preferences_path.clone(),
            self.prefs.clone(),
            self.appearance_tuning.clone(),
        );
    }

    /// Synchronously flush any pending debounced preferences write to disk (used on drop / save / reset).
    pub fn flush_preferences_sync(&self) {
        flush_preferences_for_path(&self.preferences_path);
    }

    /// Capture a rollback snapshot when entering Preferences if one is not already active.
    pub(crate) fn capture_preferences_snapshot_if_none(&mut self) {
        if self.preferences_snapshot.is_none() {
            self.preferences_snapshot = Some(PreferencesSnapshot {
                prefs: self.prefs.clone(),
                appearance_tuning: self.appearance_tuning.clone(),
                shortcut_profile: self.shortcut_profile.clone(),
                perf_overlay_enabled: self.prefs.show_fps_overlay,
            });
        }
    }

    /// Append a sanitized stylus diagnostic log entry (max 256 chars, capped at 64 entries).
    pub(crate) fn push_stylus_diagnostic(&mut self, raw_entry: &str) -> bool {
        const MAX_STYLUS_DIAG_ENTRIES: usize = 64;
        const MAX_STYLUS_DIAG_CHARS: usize = 256;

        let trimmed = raw_entry.trim();
        if trimmed.is_empty() {
            return false;
        }
        let mut normalized = String::with_capacity(trimmed.len().min(MAX_STYLUS_DIAG_CHARS));
        let mut char_count = 0usize;
        for ch in trimmed.chars() {
            if char_count >= MAX_STYLUS_DIAG_CHARS {
                break;
            }
            if matches!(ch, '\r' | '\n') {
                normalized.push(' ');
            } else {
                normalized.push(ch);
            }
            char_count += 1;
        }
        let entry = normalized.trim().to_string();
        if entry.is_empty() {
            return false;
        }
        self.stylus_diagnostics_log.push(entry);
        if self.stylus_diagnostics_log.len() > MAX_STYLUS_DIAG_ENTRIES {
            let overflow = self.stylus_diagnostics_log.len() - MAX_STYLUS_DIAG_ENTRIES;
            self.stylus_diagnostics_log.drain(0..overflow);
        }
        true
    }

    /// True when the background thumbnail worker must yield to avoid mid-stroke `Arc` cloning
    /// or interfering with in-flight interactive drags/computations.
    #[inline]
    pub(crate) fn is_thumbnail_worker_blocked(&self) -> bool {
        let doc = self.active_doc();
        self.thumb_debouncer.is_stroke_active()
            || self.bucket_drag_session.is_some()
            || doc.active_stroke.is_some()
            || doc.layer_adjust_preview.is_some()
            || doc
                .filter_backup
                .as_ref()
                .is_some_and(|b| b.session.is_preview_pending)
    }

    /// True when automatic thumbnail scheduling should stay deferred until the active
    /// interactive preview, stroke, drag, or action macro completes.
    #[inline]
    pub(crate) fn is_thumbnail_refresh_deferred(&self) -> bool {
        let doc = self.active_doc();
        self.actions.is_replaying
            || self.thumb_debouncer.is_stroke_active()
            || self.bucket_drag_session.is_some()
            || doc.active_stroke.is_some()
            || doc.layer_adjust_preview.is_some()
            || doc.filter_backup.is_some()
            || doc.free_transform.is_some()
            || doc.active_text_preview.is_some()
            || self.scene3d_camera_drag.is_some()
            || self.scene3d_gizmo_drag.is_some()
            || self.pending_opacity_undo.is_some()
    }

    /// Schedule an asynchronous 180ms debounced layer & navigator thumbnail refresh.
    pub fn schedule_thumbnail_refresh(&self) {
        if self.actions.is_replaying {
            return;
        }
        self.thumb_debouncer.schedule();
    }

    /// Unified root-cause safeguard: automatically schedule layer & navigator thumbnail
    /// refreshes whenever the active document has stale pixels/composition and no interactive
    /// stroke/preview/replay is active.
    pub(crate) fn sync_thumbnail_refresh_if_needed(&mut self) {
        if self.is_thumbnail_refresh_deferred() {
            return;
        }
        let (changed_sig, sig) = {
            let doc = self.active_doc();
            if !doc.has_pending_thumbnail_update() {
                return;
            }
            let sig = doc.thumb_dirty_signature();
            (sig != doc.thumb_scheduled_signature, sig)
        };
        if changed_sig {
            self.active_doc_mut().thumb_scheduled_signature = sig;
            self.thumb_debouncer.schedule();
        } else {
            self.thumb_debouncer.ensure_scheduled();
        }
    }

    /// Synchronously flush pending layer & navigator thumbnails on single-threaded WASM.
    #[cfg(target_family = "wasm")]
    pub(crate) fn flush_pending_thumbnails_sync(&mut self) -> bool {
        let was_pending = self.thumb_debouncer.take_pending();
        if !was_pending && !self.active_doc().has_pending_thumbnail_update() {
            return false;
        }
        if self.is_thumbnail_worker_blocked() {
            self.thumb_debouncer.mark_pending();
            return false;
        }
        let doc = self.active_doc_mut();
        let doc_id = doc.id.clone();
        let w = doc.width;
        let h = doc.height;
        let mut updated = false;
        for layer in &mut doc.layers {
            if layer.is_group {
                layer.thumb_dirty = false;
                continue;
            }
            if layer.thumb_dirty {
                let (raw_w, raw_h, raw_rgba) = layer.pixels.thumbnail(w, h);
                let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    LAYER_THUMB_MAX_SIDE,
                    LAYER_THUMB_CHECKER_CELL,
                );
                layer.thumbnail_url = mem_images::put_pixel_thumbnail(
                    &format!("layer/{doc_id}/{}", layer.id),
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    &fb_rgba,
                    fb_w,
                    fb_h,
                );
                layer.thumb_dirty = false;
                updated = true;
            }
        }
        let nav_needed = doc.thumb_content_revision != doc.thumb_synced_revision
            || doc.navigator_thumbnail_url.url.is_empty();
        if nav_needed && w > 0 && h > 0 {
            let (raw_w, raw_h, raw_rgba) = doc.sample_navigator();
            let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                &raw_rgba,
                raw_w,
                raw_h,
                NAV_THUMB_MAX_SIDE,
                NAV_THUMB_CHECKER_CELL,
            );
            doc.navigator_thumbnail_url = mem_images::put_pixel_thumbnail(
                &format!("navigator/{doc_id}"),
                &raw_rgba,
                raw_w,
                raw_h,
                &fb_rgba,
                fb_w,
                fb_h,
            );
            doc.thumb_synced_revision = doc.thumb_content_revision;
            updated = true;
        }
        doc.thumb_scheduled_signature = doc.thumb_dirty_signature();
        updated
    }

    /// Rebuild cached runtime palette JSON whenever `use_system_dynamic_color` or `dark_brightness` changes.
    pub fn refresh_runtime_palette_cache(&mut self) {
        let b = self.appearance_tuning.dark_brightness;
        if self.appearance_tuning.use_system_dynamic_color {
            self.cached_runtime_palette_brightness = b;
            self.cached_runtime_palette_json.clear();
            return;
        }
        if (self.cached_runtime_palette_brightness - b).abs() > 1e-9
            || self.cached_runtime_palette_json.is_empty()
        {
            self.cached_runtime_palette_brightness = b;
            self.cached_runtime_palette_json = resolve_runtime_palette_json(false, b);
        }
    }

    /// Return the active `WindowSet(palette:)` JSON for the current appearance preferences.
    pub fn effective_runtime_palette_json(&self) -> String {
        if self.appearance_tuning.use_system_dynamic_color {
            return String::new();
        }
        if (self.cached_runtime_palette_brightness - self.appearance_tuning.dark_brightness).abs()
            <= 1e-9
            && !self.cached_runtime_palette_json.is_empty()
        {
            self.cached_runtime_palette_json.clone()
        } else {
            resolve_runtime_palette_json(false, self.appearance_tuning.dark_brightness)
        }
    }

    pub fn push_recent_color(&mut self, argb: u32) {
        self.last_recent_drag_push = None;
        self.recent_colors_argb.retain(|&c| c != argb);
        self.recent_colors_argb.insert(0, argb);
        self.recent_colors_argb.truncate(24);
    }

    /// Update recent colors during continuous HSV slider / wheel drags without flooding
    /// `recent_colors_argb` with intermediate drag frames: consecutive updates within 600ms
    /// replace slot 0 in place instead of pushing every frame and evicting prior swatches.
    pub fn push_recent_color_drag(&mut self, argb: u32) {
        let now = MonotonicInstant::now();
        if self.recent_colors_argb.first().copied() == Some(argb) {
            self.last_recent_drag_push = Some(now);
            return;
        }
        let within_drag_window = self
            .last_recent_drag_push
            .map(|t| now.duration_since(t) <= Duration::from_millis(600))
            .unwrap_or(false);
        self.last_recent_drag_push = Some(now);
        if within_drag_window && !self.recent_colors_argb.is_empty() {
            self.recent_colors_argb[0] = argb;
            let mut i = 1;
            while i < self.recent_colors_argb.len() {
                if self.recent_colors_argb[i] == argb {
                    self.recent_colors_argb.remove(i);
                } else {
                    i += 1;
                }
            }
        } else {
            self.recent_colors_argb.retain(|&c| c != argb);
            self.recent_colors_argb.insert(0, argb);
            self.recent_colors_argb.truncate(24);
        }
    }

    /// Update primary color without triggering text preview rebuild (internal helper when loading text layer).
    pub(super) fn set_primary_color_quiet(&mut self, argb: u32) {
        let changed = self.prefs.primary_color != argb;
        self.prefs.primary_color = argb;
        let (h, s, v) = rgb_to_hsv_f64(
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
        );
        if s > 1e-4 && v > 1e-4 {
            self.primary_hue_deg = h;
        }
        self.push_recent_color(argb);
        self.save_preferences_best_effort();
        if changed {
            self.on_primary_color_changed_for_plaid();
        }
    }

    pub fn set_primary_color(&mut self, argb: u32) {
        if self.text_tool.session_active && self.prefs.primary_color != argb {
            self.flush_pending_text_draft_transaction();
            let snap = self.capture_text_draft_snapshot();
            self.text_editor.push_undo_snapshot(snap);
        }
        self.set_primary_color_quiet(argb);
        if self.text_tool.session_active {
            self.rebuild_active_text_preview();
        }
    }

    /// Preview-update the primary color (e.g. while dragging the eyedropper over a reference image)
    /// without recording it into `recent_colors_argb` or flushing preferences to disk.
    pub fn set_primary_color_preview(&mut self, argb: u32) -> bool {
        let changed = self.prefs.primary_color != argb;
        self.prefs.primary_color = argb;
        let (h, s, v) = rgb_to_hsv_f64(
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
        );
        if s > 1e-4 && v > 1e-4 {
            self.primary_hue_deg = h;
        }
        if changed {
            if self.text_tool.session_active {
                self.rebuild_active_text_preview();
            }
            self.on_primary_color_changed_for_plaid();
            self.bridge_mutated = true;
        }
        changed
    }

    /// Update primary color from continuous HSV sliders without flooding `recent_colors_argb`
    /// or re-running RGB->HSV conversion or text rasterization when the ARGB value is unchanged.
    pub fn set_primary_color_hsv_live(&mut self, h: f64, s: f64, v: f64, alpha: i64) {
        let h_norm = if h.is_finite() {
            h.rem_euclid(360.0)
        } else {
            self.primary_hue_deg
        };
        let s_clamped = if s.is_finite() {
            s.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let v_clamped = if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let a_u8 = alpha.clamp(0, 255) as u8;
        let argb = hsv_to_argb(h_norm, s_clamped, v_clamped, a_u8);
        self.primary_hue_deg = h_norm;
        let color_changed = argb != self.prefs.primary_color;
        if color_changed {
            self.prefs.primary_color = argb;
            self.push_recent_color_drag(argb);
            self.save_preferences_best_effort();
            if self.text_tool.session_active {
                self.rebuild_active_text_preview();
            }
            self.on_primary_color_changed_for_plaid();
        }
    }

    /// Update primary color directly from 120Hz native HSV color wheel interaction
    /// without blocking on disk preference serialization on every drag frame.
    pub fn set_primary_color_hsv_bridge(&mut self, h: f64, s: f64, v: f64) -> bool {
        if !h.is_finite() || !s.is_finite() || !v.is_finite() {
            return false;
        }
        let h_norm = h.rem_euclid(360.0);
        let s_clamped = s.clamp(0.0, 1.0);
        let v_clamped = v.clamp(0.0, 1.0);
        let alpha = ((self.prefs.primary_color >> 24) & 0xff).max(1) as u8;
        let argb = hsv_to_argb(h_norm, s_clamped, v_clamped, alpha);
        let hue_changed = (self.primary_hue_deg - h_norm).abs() > 1e-4;
        let color_changed = argb != self.prefs.primary_color;
        if !hue_changed && !color_changed {
            return false;
        }
        self.primary_hue_deg = h_norm;
        if color_changed {
            self.prefs.primary_color = argb;
            self.push_recent_color_drag(argb);
            if self.text_tool.session_active {
                self.rebuild_active_text_preview();
            }
            self.on_primary_color_changed_for_plaid();
        }
        self.bridge_mutated = true;
        true
    }

    // -------------------------------------------------------------------------
    // Live Manga Text Session State Machine (Photoshop-grade Canvas Editing)
    // -------------------------------------------------------------------------
}
