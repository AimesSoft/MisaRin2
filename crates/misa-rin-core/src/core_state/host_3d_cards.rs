//! Multi-instance 3D floating card lifecycle, Bedrock actions modal, and shared 3D viewport camera controls.

use super::*;

impl CoreState {

    pub fn schedule_bedrock_card_render(&mut self, card_id: &str) {
        let Some(scene_snapshot) = self.bedrock_scenes.get_mut(card_id).map(|scene| {
            scene.render_gen = scene.render_gen.wrapping_add(1);
            scene.clone()
        }) else {
            return;
        };
        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
        self.bedrock_synced_doc = (doc_id.clone(), self.active_doc().pixel_revision);

        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, rgba)) = self.bedrock_host.render_preview_rgba_with_mesh(
                scene_snapshot.model_kind.clone(),
                scene_snapshot.custom_mesh.as_deref(),
                &scene_snapshot.animation_name,
                scene_snapshot.anim_time_sec,
                scene_snapshot.yaw_deg,
                scene_snapshot.pitch_deg,
                scene_snapshot.zoom,
                scene_snapshot.view_mode.clone(),
                &skin_rgba,
                skin_w,
                skin_h,
                scene_snapshot.viewport_width,
                scene_snapshot.viewport_height,
            ) {
                let png = encode_png_rgba(&rgba, rw, rh).ok();
                let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                    &scene_snapshot.viewport_id,
                    rw,
                    rh,
                    rgba,
                );
                if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                    card.viewport_revision = vp_rev as i64;
                    if let Some(bytes) = png {
                        card.viewport_url = mem_images::put_png(
                            &format!("vp3d/{}", scene_snapshot.viewport_id),
                            bytes,
                        );
                    }
                    self.bridge_mutated = true;
                }
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockRenderJob {
                target: BedrockRenderTarget::FloatingCard {
                    card_id: card_id.to_string(),
                },
                viewport_id: scene_snapshot.viewport_id,
                width: scene_snapshot.viewport_width.clamp(64, 1600),
                height: scene_snapshot.viewport_height.clamp(64, 1600),
                host: self.bedrock_host.clone(),
                model_kind: scene_snapshot.model_kind,
                custom_mesh: scene_snapshot.custom_mesh,
                active_animation: scene_snapshot.animation_name,
                anim_time_sec: scene_snapshot.anim_time_sec,
                yaw_deg: scene_snapshot.yaw_deg,
                pitch_deg: scene_snapshot.pitch_deg,
                zoom: scene_snapshot.zoom,
                view_mode: scene_snapshot.view_mode,
                doc_id,
                doc_rev,
                skin_w,
                skin_h,
                skin_rgba,
                generation: scene_snapshot.render_gen,
            };
            self.bedrock_worker.enqueue(job);
        }
    }

    pub fn schedule_bedrock_actions_render(&mut self) {
        let card_id = self.bedrock_actions_state.card_id.clone();
        let (model_kind, custom_mesh) = self
            .bedrock_scenes
            .get(&card_id)
            .map(|s| (s.model_kind.clone(), s.custom_mesh.clone()))
            .unwrap_or_else(|| (self.bedrock_state.model_kind.clone(), None));
        let anim_name = self.bedrock_actions_state.selected_animation.clone();
        let anim_time = self.bedrock_actions_anim_time_sec;
        let yaw = self.bedrock_actions_yaw_deg;
        let pitch = self.bedrock_actions_pitch_deg;
        let zoom = self.bedrock_actions_zoom;
        let w = self.bedrock_actions_viewport_w.clamp(128, 1280);
        let h = self.bedrock_actions_viewport_h.clamp(128, 1280);
        self.bedrock_actions_gen = self.bedrock_actions_gen.wrapping_add(1);
        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();

        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, rgba)) = self.bedrock_host.render_preview_rgba_with_mesh(
                model_kind,
                custom_mesh.as_deref(),
                &anim_name,
                anim_time,
                yaw,
                pitch,
                zoom,
                BedrockViewMode::Single,
                &skin_rgba,
                skin_w,
                skin_h,
                w,
                h,
            ) {
                let png = encode_png_rgba(&rgba, rw, rh).ok();
                let vp_rev =
                    crate::native_bridge::publish_viewport3d_rgba("bedrock:actions", rw, rh, rgba);
                self.bedrock_actions_state.viewport_revision = vp_rev as i64;
                if let Some(bytes) = png {
                    self.bedrock_actions_state.preview_url =
                        mem_images::put_png("bedrock/actions_preview", bytes);
                }
                self.bridge_mutated = true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockRenderJob {
                target: BedrockRenderTarget::ActionsModal,
                viewport_id: "bedrock:actions".to_string(),
                width: w,
                height: h,
                host: self.bedrock_host.clone(),
                model_kind,
                custom_mesh,
                active_animation: anim_name,
                anim_time_sec: anim_time,
                yaw_deg: yaw,
                pitch_deg: pitch,
                zoom,
                view_mode: BedrockViewMode::Single,
                doc_id,
                doc_rev,
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_actions_gen,
            };
            self.bedrock_worker.enqueue(job);
        }
    }

    pub fn open_bedrock_floating_card(
        &mut self,
        model_kind: BedrockModelKind,
        import_json_path: &str,
    ) -> Result<String, String> {
        let mut effective_kind = model_kind;
        let mut custom_mesh = None;
        let model_name = if !import_json_path.trim().is_empty() {
            let trimmed = import_json_path.trim();
            let json_text = file_io::read_string(trimmed).map_err(|e| e.message)?;
            #[cfg(not(target_family = "wasm"))]
            let source_path = if file_io::is_url_target(trimmed) {
                bern::files::file_path(trimmed)
            } else {
                Some(PathBuf::from(trimmed))
            };
            #[cfg(target_family = "wasm")]
            let source_path: Option<PathBuf> = None;

            let (name, mesh) = self
                .bedrock_host
                .parse_custom_model_json_with_path(&json_text, source_path.as_deref())?;
            let _ = self
                .bedrock_host
                .import_custom_model_json_with_path(&json_text, source_path.as_deref());
            effective_kind = BedrockModelKind::Custom;
            custom_mesh = Some(mesh);
            name
        } else {
            self.bedrock_host.model_display_name(effective_kind.clone())
        };

        let seq = self.next_card_seq;
        self.next_card_seq = self.next_card_seq.wrapping_add(1);
        let card_id = format!("bedrock_card_{seq}");
        let viewport_id = format!("bedrock:card:{card_id}");

        let cascade = (self.floating_cards.len() % 8) as f64 * 28.0;
        let z = self.next_card_z_order;
        self.next_card_z_order += 1;

        let locale = self.effective_locale_tag();
        let view_mode = BedrockViewMode::Single;
        let actions = build_bedrock_card_actions_localized(&effective_kind, &view_mode, locale);
        let title = match effective_kind {
            BedrockModelKind::Steve => {
                crate::i18n::bedrock_model_title("steve", locale).to_string()
            }
            BedrockModelKind::Alex => crate::i18n::bedrock_model_title("alex", locale).to_string(),
            BedrockModelKind::Cube => crate::i18n::bedrock_model_title("cube", locale).to_string(),
            BedrockModelKind::Custom => model_name.clone(),
        };

        let scene = BedrockCardScene {
            card_id: card_id.clone(),
            viewport_id: viewport_id.clone(),
            model_kind: effective_kind.clone(),
            model_name: model_name.clone(),
            custom_mesh,
            animation_name: String::new(),
            anim_time_sec: 0.0,
            playing: false,
            yaw_deg: 25.0,
            pitch_deg: 12.0,
            zoom: 1.0,
            view_mode,
            viewport_width: 840,
            viewport_height: 756,
            render_gen: 0,
            auto_sync_canvas: true,
        };
        self.bedrock_scenes.insert(card_id.clone(), scene);

        self.floating_cards.push(FloatingCardState {
            id: card_id.clone(),
            plugin_id: "minecraft-bedrock-3d".to_string(),
            title,
            subtitle: crate::i18n::bedrock_no_animation_label(locale).to_string(),
            x: 28.0 + cascade,
            y: 28.0 + cascade,
            width: 420.0,
            height: 440.0,
            z_order: z,
            viewport_id,
            viewport_revision: 0,
            viewport_url: mem_images::blank_placeholder(),
            show_zoom_slider: true,
            zoom: 1.0,
            zoom_min: 0.35,
            zoom_max: 6.0,
            show_six_view_labels: false,
            actions,
        });

        self.schedule_bedrock_card_render(&card_id);
        open_floating_card_window(&card_id);
        Ok(card_id)
    }

    pub fn focus_floating_card(&mut self, card_id: &str) -> bool {
        let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) else {
            return false;
        };
        open_floating_card_window(card_id);
        if card.z_order + 1 == self.next_card_z_order {
            return false;
        }
        card.z_order = self.next_card_z_order;
        self.next_card_z_order += 1;
        true
    }

    pub fn move_floating_card(&mut self, card_id: &str, dx: f64, dy: f64) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) else {
            return false;
        };
        let next_x = (card.x + dx).clamp(-360.0, 8000.0);
        let next_y = (card.y + dy).clamp(0.0, 8000.0);
        if (next_x - card.x).abs() < 1e-6 && (next_y - card.y).abs() < 1e-6 {
            return false;
        }
        card.x = next_x;
        card.y = next_y;
        true
    }

    pub fn set_floating_card_zoom(&mut self, card_id: &str, zoom: f64) -> bool {
        if !zoom.is_finite() {
            return false;
        }
        let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) else {
            return false;
        };
        let min_z = card.zoom_min.max(0.05);
        let max_z = card.zoom_max.max(min_z);
        let clamped = zoom.clamp(min_z, max_z);
        card.zoom = clamped;
        if let Some(scene) = self.bedrock_scenes.get_mut(card_id) {
            scene.zoom = clamped;
            self.schedule_bedrock_card_render(card_id);
        }
        if let Some(scene) = self.anime_pose_scenes.get_mut(card_id) {
            scene.zoom = clamped;
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
        }
        let _ = self.handref_card_set_zoom(card_id, clamped);
        true
    }

    pub fn close_floating_card(&mut self, card_id: &str) -> bool {
        let Some(pos) = self.floating_cards.iter().position(|c| c.id == card_id) else {
            return false;
        };
        let removed = self.floating_cards.remove(pos);
        self.bedrock_scenes.remove(card_id);
        self.anime_pose_scenes.remove(card_id);
        if self.anime_pose_state.active_card_id == card_id {
            self.anime_pose_state.active_card_id.clear();
        }
        self.handref_scenes.remove(card_id);
        if self.handref_state.active_card_id == card_id {
            self.handref_state.active_card_id.clear();
        }
        if !removed.viewport_id.is_empty() {
            crate::native_bridge::remove_viewport3d(&removed.viewport_id);
            mem_images::remove_slot(&format!("vp3d/{}", removed.viewport_id));
        }
        if self.active_dialog == DialogKind::BedrockActions
            && self.bedrock_actions_state.card_id == card_id
        {
            self.active_dialog = DialogKind::None;
        }
        close_floating_card_window(card_id);
        true
    }

    pub fn cleanup_disabled_plugin(&mut self, plugin_id: &str) {
        let card_ids: Vec<String> = self
            .floating_cards
            .iter()
            .filter(|c| c.plugin_id == plugin_id)
            .map(|c| c.id.clone())
            .collect();
        for cid in card_ids {
            self.close_floating_card(&cid);
        }
        if self.plugin_modal.active && self.plugin_modal.plugin_id == plugin_id {
            if !self.plugin_modal.viewport_id.is_empty() {
                crate::native_bridge::remove_viewport3d(&self.plugin_modal.viewport_id);
            }
            self.plugin_modal = default_plugin_modal_state();
            if self.active_dialog == DialogKind::PluginModal {
                self.active_dialog = DialogKind::None;
            }
        }
        if plugin_id == "minecraft-bedrock-3d"
            && matches!(
                self.active_dialog,
                DialogKind::BedrockActions | DialogKind::BedrockBake
            )
        {
            self.active_dialog = DialogKind::None;
        }
        if plugin_id == ANIME_POSE_PLUGIN_ID && self.active_dialog == DialogKind::AnimePoseStudio {
            self.active_dialog = DialogKind::None;
        }
        if plugin_id == HANDREF_PLUGIN_ID && self.active_dialog == DialogKind::HandRefStudio {
            crate::native_bridge::remove_viewport3d(HANDREF_STUDIO_VIEWPORT_ID);
            self.active_dialog = DialogKind::None;
        }
        if plugin_id == "cube-3d-text" && self.active_dialog == DialogKind::Cube3dText {
            self.active_dialog = DialogKind::None;
        }
    }

    pub fn open_bedrock_actions_modal(&mut self, card_id: &str) -> Result<(), String> {
        let resolved_card_id = if card_id.trim().is_empty() {
            self.floating_cards
                .iter()
                .filter(|c| self.bedrock_scenes.contains_key(&c.id))
                .max_by_key(|c| c.z_order)
                .map(|c| c.id.clone())
                .unwrap_or_default()
        } else {
            card_id.trim().to_string()
        };

        let selected_anim = self
            .bedrock_scenes
            .get(&resolved_card_id)
            .map(|s| s.animation_name.clone())
            .unwrap_or_else(|| self.bedrock_state.active_animation.clone());

        self.bedrock_actions_state.card_id = resolved_card_id;
        self.bedrock_actions_state.viewport_id = "bedrock:actions".to_string();
        self.bedrock_actions_state.search.clear();
        self.bedrock_actions_state.category = "all".to_string();
        self.bedrock_actions_state.selected_animation = selected_anim;
        self.bedrock_actions_anim_time_sec = 0.0;
        self.rebuild_filtered_bedrock_animations();
        self.active_dialog = DialogKind::BedrockActions;
        self.schedule_bedrock_actions_render();
        Ok(())
    }

    pub fn rebuild_filtered_bedrock_animations(&mut self) {
        let needle = self.bedrock_actions_state.search.trim().to_lowercase();
        let cat = self
            .bedrock_actions_state
            .category
            .trim()
            .to_ascii_lowercase();
        self.bedrock_actions_state.filtered_animations = self
            .bedrock_state
            .animations
            .iter()
            .filter(|a| {
                let cat_ok = match cat.as_str() {
                    "static" => !a.is_dynamic,
                    "dynamic" => a.is_dynamic,
                    _ => true,
                };
                let search_ok = needle.is_empty()
                    || a.display_name.to_lowercase().contains(&needle)
                    || a.name.to_ascii_lowercase().contains(&needle);
                cat_ok && search_ok
            })
            .cloned()
            .collect();
    }

    pub fn sync_bedrock_bake_from_card(&mut self, card_id: &str) {
        let resolved = if card_id.trim().is_empty() {
            self.floating_cards
                .iter()
                .filter(|c| self.bedrock_scenes.contains_key(&c.id))
                .max_by_key(|c| c.z_order)
                .map(|c| c.id.clone())
        } else {
            Some(card_id.trim().to_string())
        };
        if let Some(cid) = resolved {
            if let Some(scene) = self.bedrock_scenes.get(&cid).cloned() {
                self.bedrock_state.model_kind = scene.model_kind;
                self.bedrock_state.model_name = scene.model_name;
                self.bedrock_state.active_animation = scene.animation_name;
                self.bedrock_state.anim_time_sec = scene.anim_time_sec;
                self.bedrock_state.yaw_deg = scene.yaw_deg;
                self.bedrock_state.pitch_deg = scene.pitch_deg;
                self.bedrock_state.zoom = scene.zoom;
                self.bedrock_state.view_mode = scene.view_mode.clone();
                self.bedrock_state.bake.card_id = cid;
                self.bedrock_state.bake.view_mode = scene.view_mode;
                self.bedrock_bake_custom_mesh = scene.custom_mesh;
            }
        }
        self.bedrock_state.bake.viewport_id = "bedrock:bake".to_string();
    }

    pub fn host3d_viewport_orbit(
        &mut self,
        viewport_id: &str,
        dyaw_deg: f64,
        dpitch_deg: f64,
    ) -> bool {
        if !dyaw_deg.is_finite() || !dpitch_deg.is_finite() {
            return false;
        }
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            self.cube3d_state.camera_yaw_deg += dyaw_deg;
            self.cube3d_state.camera_pitch_deg =
                (self.cube3d_state.camera_pitch_deg + dpitch_deg).clamp(-85.0, 85.0);
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            if self.bedrock_state.bake.view_mode == BedrockViewMode::SixView {
                return false;
            }
            self.bedrock_state.yaw_deg -= dyaw_deg;
            self.bedrock_state.pitch_deg =
                (self.bedrock_state.pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            self.schedule_bedrock_bake_preview();
            return true;
        }
        if vp == "bedrock:actions" {
            self.bedrock_actions_yaw_deg -= dyaw_deg;
            self.bedrock_actions_pitch_deg =
                (self.bedrock_actions_pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            self.schedule_bedrock_actions_render();
            return true;
        }
        if vp == "bedrock:preview" {
            if self.bedrock_state.view_mode == BedrockViewMode::SixView {
                return false;
            }
            self.bedrock_state.yaw_deg -= dyaw_deg;
            self.bedrock_state.pitch_deg =
                (self.bedrock_state.pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            self.schedule_bedrock_camera_render();
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            self.anime_pose_state.yaw_deg =
                (self.anime_pose_state.yaw_deg - dyaw_deg + 180.0).rem_euclid(360.0) - 180.0;
            self.anime_pose_state.pitch_deg =
                (self.anime_pose_state.pitch_deg - dpitch_deg).clamp(-76.0, 76.0);
            self.render_anime_pose_studio_now();
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            let subj = self.handref_state.subject.clone();
            self.handref_host.orbit_subject(&subj, dyaw_deg, dpitch_deg);
            self.render_handref_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_orbit(card_id, dyaw_deg, dpitch_deg);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            scene.yaw_deg = (scene.yaw_deg - dyaw_deg + 180.0).rem_euclid(360.0) - 180.0;
            scene.pitch_deg = (scene.pitch_deg - dpitch_deg).clamp(-76.0, 76.0);
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            if scene.view_mode == BedrockViewMode::SixView {
                return false;
            }
            scene.yaw_deg -= dyaw_deg;
            scene.pitch_deg = (scene.pitch_deg - dpitch_deg).clamp(-89.0, 89.0);
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_pan(&mut self, viewport_id: &str, dx_norm: f64, dy_norm: f64) -> bool {
        if !dx_norm.is_finite()
            || !dy_norm.is_finite()
            || (dx_norm.abs() <= 1e-7 && dy_norm.abs() <= 1e-7)
        {
            return false;
        }
        let vp = viewport_id.trim();
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            let w = self.anime_pose_studio_viewport_w.clamp(128, 1200) as f32;
            let h = self.anime_pose_studio_viewport_h.clamp(128, 1200) as f32;
            let delta = misa_rin_creative::AnimePoseRenderParams::pan_target_delta(
                self.anime_pose_state.yaw_deg as f32,
                self.anime_pose_state.pitch_deg as f32,
                self.anime_pose_state.roll_deg as f32,
                self.anime_pose_state.zoom as f32,
                self.anime_pose_studio_base_distance as f32,
                self.anime_pose_state.fov_deg as f32,
                w / h.max(1.0),
                dx_norm as f32,
                dy_norm as f32,
            );
            self.anime_pose_studio_target_x =
                (self.anime_pose_studio_target_x + delta.x as f64).clamp(-1.8, 1.8);
            self.anime_pose_studio_target_y =
                (self.anime_pose_studio_target_y + delta.y as f64).clamp(-0.4, 2.4);
            self.anime_pose_studio_target_z =
                (self.anime_pose_studio_target_z + delta.z as f64).clamp(-1.8, 1.8);
            self.render_anime_pose_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            let w = scene.viewport_width.clamp(128, 960) as f32;
            let h = scene.viewport_height.clamp(128, 960) as f32;
            let delta = misa_rin_creative::AnimePoseRenderParams::pan_target_delta(
                scene.yaw_deg as f32,
                scene.pitch_deg as f32,
                scene.roll_deg as f32,
                scene.zoom as f32,
                scene.base_distance as f32,
                scene.fov_deg as f32,
                w / h.max(1.0),
                dx_norm as f32,
                dy_norm as f32,
            );
            scene.target_x = (scene.target_x + delta.x as f64).clamp(-1.8, 1.8);
            scene.target_y = (scene.target_y + delta.y as f64).clamp(-0.4, 2.4);
            scene.target_z = (scene.target_z + delta.z as f64).clamp(-1.8, 1.8);
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_roll(&mut self, viewport_id: &str, droll_deg: f64) -> bool {
        if !droll_deg.is_finite() || droll_deg.abs() <= 1e-6 {
            return false;
        }
        let wrap_roll = |deg: f64| -> f64 {
            let mut w = (deg + 180.0).rem_euclid(360.0) - 180.0;
            if w <= -180.0 {
                w = 180.0;
            }
            round_deg_1dp(w)
        };
        let vp = viewport_id.trim();
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            self.anime_pose_state.roll_deg = wrap_roll(self.anime_pose_state.roll_deg + droll_deg);
            self.render_anime_pose_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            scene.roll_deg = wrap_roll(scene.roll_deg + droll_deg);
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_zoom(&mut self, viewport_id: &str, factor: f64) -> bool {
        if !factor.is_finite() || factor <= 0.0 {
            return false;
        }
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            self.cube3d_state.camera_zoom =
                (self.cube3d_state.camera_zoom * factor).clamp(0.25, 6.0);
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            self.bedrock_state.zoom = (self.bedrock_state.zoom * factor).clamp(0.35, 6.0);
            self.schedule_bedrock_bake_preview();
            return true;
        }
        if vp == "bedrock:actions" {
            self.bedrock_actions_zoom = (self.bedrock_actions_zoom * factor).clamp(0.35, 6.0);
            self.schedule_bedrock_actions_render();
            return true;
        }
        if vp == "bedrock:preview" {
            self.bedrock_state.zoom = (self.bedrock_state.zoom * factor).clamp(0.35, 6.0);
            self.schedule_bedrock_camera_render();
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            self.anime_pose_state.zoom = (self.anime_pose_state.zoom * factor).clamp(0.4, 4.0);
            self.render_anime_pose_studio_now();
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            let subj = self.handref_state.subject.clone();
            self.handref_host.zoom_subject(&subj, factor);
            self.render_handref_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_zoom(card_id, factor);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            let next_zoom = (scene.zoom * factor).clamp(0.4, 4.0);
            scene.zoom = next_zoom;
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.zoom = next_zoom;
            }
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            let next_zoom = (scene.zoom * factor).clamp(0.35, 6.0);
            scene.zoom = next_zoom;
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.zoom = next_zoom;
            }
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_reset(&mut self, viewport_id: &str) -> bool {
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            self.cube3d_state.camera_yaw_deg = 18.0;
            self.cube3d_state.camera_pitch_deg = 12.0;
            self.cube3d_state.camera_zoom = 1.0;
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            self.bedrock_state.yaw_deg = 25.0;
            self.bedrock_state.pitch_deg = 12.0;
            self.bedrock_state.zoom = 1.0;
            self.schedule_bedrock_bake_preview();
            return true;
        }
        if vp == "bedrock:actions" {
            self.bedrock_actions_yaw_deg = 25.0;
            self.bedrock_actions_pitch_deg = 12.0;
            self.bedrock_actions_zoom = 1.0;
            self.schedule_bedrock_actions_render();
            return true;
        }
        if vp == "bedrock:preview" {
            self.bedrock_state.yaw_deg = 25.0;
            self.bedrock_state.pitch_deg = 12.0;
            self.bedrock_state.zoom = 1.0;
            self.schedule_bedrock_camera_render();
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            let preset = self.anime_pose_state.camera_preset.clone();
            self.anime_pose_set_camera_preset(preset);
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            let subj = self.handref_state.subject.clone();
            self.handref_host
                .reset_camera_for(&subj, self.handref_state.camera_fov_deg as f32);
            self.render_handref_studio_now();
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_reset_camera(card_id);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let cid = card_id.to_string();
            self.anime_pose_card_reset_camera(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            scene.yaw_deg = 25.0;
            scene.pitch_deg = 12.0;
            scene.zoom = 1.0;
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.zoom = 1.0;
            }
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

    pub fn host3d_viewport_resize(&mut self, viewport_id: &str, width: u32, height: u32) -> bool {
        let w = width.clamp(64, 1600);
        let h = height.clamp(64, 1600);
        let vp = viewport_id.trim();
        if vp == "cube3d:preview" {
            if self.cube3d_viewport_w == w && self.cube3d_viewport_h == h {
                return false;
            }
            self.cube3d_viewport_w = w;
            self.cube3d_viewport_h = h;
            self.schedule_cube3d_render();
            return true;
        }
        if vp == "bedrock:bake" {
            if self.bedrock_bake_viewport_w == w && self.bedrock_bake_viewport_h == h {
                return false;
            }
            self.bedrock_bake_viewport_w = w;
            self.bedrock_bake_viewport_h = h;
            if self.active_dialog == DialogKind::BedrockBake {
                self.schedule_bedrock_bake_preview();
            }
            return true;
        }
        if vp == "bedrock:actions" {
            if self.bedrock_actions_viewport_w == w && self.bedrock_actions_viewport_h == h {
                return false;
            }
            self.bedrock_actions_viewport_w = w;
            self.bedrock_actions_viewport_h = h;
            if self.active_dialog == DialogKind::BedrockActions {
                self.schedule_bedrock_actions_render();
            }
            return true;
        }
        if vp == ANIME_POSE_STUDIO_VIEWPORT_ID {
            if self.anime_pose_studio_viewport_w == w && self.anime_pose_studio_viewport_h == h {
                return false;
            }
            self.anime_pose_studio_viewport_w = w;
            self.anime_pose_studio_viewport_h = h;
            if self.active_dialog == DialogKind::AnimePoseStudio {
                self.render_anime_pose_studio_now();
            }
            return true;
        }
        if vp == HANDREF_STUDIO_VIEWPORT_ID {
            if self.handref_studio_viewport_w == w && self.handref_studio_viewport_h == h {
                return false;
            }
            self.handref_studio_viewport_w = w;
            self.handref_studio_viewport_h = h;
            if self.active_dialog == DialogKind::HandRefStudio {
                self.render_handref_studio_now();
            }
            return true;
        }
        if let Some(card_id) = vp.strip_prefix(HANDREF_CARD_VIEWPORT_PREFIX) {
            return self.handref_card_resize(card_id, w, h);
        }
        if let Some(card_id) = vp.strip_prefix("anime_pose:card:") {
            let Some(scene) = self.anime_pose_scenes.get_mut(card_id) else {
                return false;
            };
            if scene.viewport_width == w && scene.viewport_height == h {
                return false;
            }
            scene.viewport_width = w;
            scene.viewport_height = h;
            let cid = card_id.to_string();
            self.render_anime_pose_card_now(&cid);
            return true;
        }
        if let Some(card_id) = vp.strip_prefix("bedrock:card:") {
            let Some(scene) = self.bedrock_scenes.get_mut(card_id) else {
                return false;
            };
            if scene.viewport_width == w && scene.viewport_height == h {
                return false;
            }
            scene.viewport_width = w;
            scene.viewport_height = h;
            let cid = card_id.to_string();
            self.schedule_bedrock_card_render(&cid);
            return true;
        }
        false
    }

}
