//! AnimePose 3D model lifecycle, studio/card viewports, presets, body morphs, and transparent bake/export.

use super::*;

impl CoreState {

    // =========================================================================
    // Anime Pose & Lighting 3D Reference Plugin Host Methods
    // =========================================================================

    pub(crate) fn ensure_anime_pose_model(&mut self) {
        if !self.anime_pose_host.is_loaded() && self.anime_pose_host.last_error().is_none() {
            self.reload_anime_pose_model();
        }
    }

    // An explicit reopen may follow a repaired or newly available model.
    // Retry here while keeping repeated render requests from retrying every frame.
    pub(super) fn prepare_anime_pose_for_open(&mut self) {
        if !self.anime_pose_host.is_loaded() {
            self.reload_anime_pose_model();
        } else {
            let locale = self.effective_locale_tag().to_string();
            self.anime_pose_host
                .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        }
    }

    pub(super) fn reload_anime_pose_model(&mut self) {
        let anime_vfs = self.plugins.plugin_assets_vfs(ANIME_POSE_PLUGIN_ID);
        self.anime_pose_host.load_plugin_assets(
            self.plugins
                .plugin_assets_dir(ANIME_POSE_PLUGIN_ID)
                .as_deref(),
            anime_vfs.as_deref(),
        );
        self.anime_pose_state.model_loaded = self.anime_pose_host.is_loaded();
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_body_morphs_to_state(&mut self.anime_pose_state, &locale);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        if let Some(err) = self.anime_pose_host.last_error() {
            self.anime_pose_state.bake_status = err.to_string();
        } else if self.anime_pose_host.is_loaded() {
            self.anime_pose_state.bake_status.clear();
        }
    }

    pub(super) fn sync_active_anime_pose_card_pose(&mut self) {
        let active_cid = self.anime_pose_state.active_card_id.clone();
        if let Some(scene) = self.anime_pose_scenes.get_mut(&active_cid) {
            scene.pose_id = self.anime_pose_state.pose_id.clone();
            scene.custom_pose = Some(self.anime_pose_host.current_pose.clone());
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == active_cid) {
                card.subtitle = self.anime_pose_state.pose_label.clone();
            }
        }
    }

    pub(super) fn apply_anime_pose_auto_ground_if_pinned(&mut self) {
        if self.anime_pose_host.interactive.pin_feet {
            if let Some(asset) = self.anime_pose_host.asset() {
                misa_rin_creative::apply_auto_ground(
                    &asset,
                    &mut self.anime_pose_host.current_pose,
                );
            }
        }
    }

    pub(super) fn anime_pose_studio_scene(&self) -> AnimePoseCardScene {
        let st = &self.anime_pose_state;
        AnimePoseCardScene {
            pose_id: st.pose_id.clone(),
            custom_pose: Some(self.anime_pose_host.current_pose.clone()),
            camera_preset: st.camera_preset.clone(),
            yaw_deg: st.yaw_deg,
            pitch_deg: st.pitch_deg,
            roll_deg: st.roll_deg,
            zoom: st.zoom,
            base_distance: self.anime_pose_studio_base_distance,
            target_x: self.anime_pose_studio_target_x,
            target_y: self.anime_pose_studio_target_y,
            target_z: self.anime_pose_studio_target_z,
            fov_deg: st.fov_deg,
            ..Default::default()
        }
    }

    pub(super) fn apply_anime_pose_studio_camera(&mut self, scene: &AnimePoseCardScene) {
        self.anime_pose_state.camera_preset = scene.camera_preset.clone();
        self.anime_pose_state.yaw_deg = scene.yaw_deg;
        self.anime_pose_state.pitch_deg = scene.pitch_deg;
        self.anime_pose_state.roll_deg = scene.roll_deg;
        self.anime_pose_state.zoom = scene.zoom;
        self.anime_pose_state.fov_deg = scene.fov_deg;
        self.anime_pose_studio_base_distance = scene.base_distance;
        self.anime_pose_studio_target_x = scene.target_x;
        self.anime_pose_studio_target_y = scene.target_y;
        self.anime_pose_studio_target_z = scene.target_z;
    }

    pub(super) fn reframe_default_anime_pose_cameras(&mut self) {
        let mut studio = self.anime_pose_studio_scene();
        studio.reframe_if_default();
        self.apply_anime_pose_studio_camera(&studio);
        let active = &self.anime_pose_state.active_card_id;
        if let Some(scene) = self.anime_pose_scenes.get_mut(active) {
            scene.reframe_if_default();
        }
    }

    pub fn open_anime_pose_floating_card(&mut self) -> Result<String, String> {
        self.prepare_anime_pose_for_open();
        if !self.anime_pose_host.is_loaded() {
            return Err(self
                .anime_pose_host
                .last_error()
                .unwrap_or("未加载二次元人偶模型")
                .to_string());
        }

        let seq = self.next_card_seq;
        self.next_card_seq = self.next_card_seq.wrapping_add(1);
        let card_id = format!("anime_pose_card_{seq}");
        let viewport_id = format!("anime_pose:card:{card_id}");
        let cascade = (self.floating_cards.len() % 8) as f64 * 28.0;
        let z = self.next_card_z_order;
        self.next_card_z_order += 1;

        let mut scene = self.anime_pose_studio_scene();
        scene.card_id = card_id.clone();
        self.anime_pose_scenes.insert(card_id.clone(), scene);

        let locale = self.effective_locale_tag();
        let actions = vec![
            FloatingCardActionState {
                id: "studio".to_string(),
                label: crate::i18n::floating_card_action_label("studio", "Studio", locale),
                icon: "sliders".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "next_pose".to_string(),
                label: crate::i18n::floating_card_action_label("next_pose", "Next Pose", locale),
                icon: "person".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "reset_camera".to_string(),
                label: crate::i18n::floating_card_action_label(
                    "reset_camera",
                    "Reset Camera",
                    locale,
                ),
                icon: "refresh".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "bake".to_string(),
                label: crate::i18n::floating_card_action_label("bake", "Bake", locale),
                icon: "layers".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "close".to_string(),
                label: crate::i18n::floating_card_action_label("close", "Close", locale),
                icon: "close".to_string(),
                active: false,
                enabled: true,
            },
        ];

        self.floating_cards.push(FloatingCardState {
            id: card_id.clone(),
            plugin_id: ANIME_POSE_PLUGIN_ID.to_string(),
            title: crate::i18n::anime_pose_card_title(locale).to_string(),
            subtitle: self.anime_pose_state.pose_label.clone(),
            x: 32.0 + cascade,
            y: 32.0 + cascade,
            width: 360.0,
            height: 430.0,
            z_order: z,
            viewport_id,
            viewport_revision: 0,
            viewport_url: mem_images::blank_placeholder(),
            show_zoom_slider: true,
            zoom: self.anime_pose_state.zoom,
            zoom_min: 0.4,
            zoom_max: 4.0,
            show_six_view_labels: false,
            actions,
        });

        self.anime_pose_state.active_card_id = card_id.clone();
        self.render_anime_pose_card_now(&card_id);
        open_floating_card_window(&card_id);
        Ok(card_id)
    }

    pub fn open_anime_pose_studio_modal(&mut self, card_id: Option<&str>) -> Result<(), String> {
        self.prepare_anime_pose_for_open();
        if let Some(cid) = card_id {
            if let Some(scene) = self.anime_pose_scenes.get(cid).cloned() {
                let locale = self.effective_locale_tag().to_string();
                self.anime_pose_state.active_card_id = cid.to_string();
                self.anime_pose_state.pose_id = scene.pose_id.clone();
                self.apply_anime_pose_studio_camera(&scene);
                if let Some(custom) = scene.custom_pose {
                    self.anime_pose_host.current_pose = custom;
                } else {
                    self.anime_pose_host.current_pose =
                        misa_rin_creative::AnimeCustomPose::from_builtin(&scene.pose_id);
                }
                if !self.anime_pose_state.is_custom_pose {
                    self.anime_pose_state.pose_label =
                        crate::anime_pose_host::anime_pose_label_localized(&scene.pose_id, &locale);
                }
                self.anime_pose_studio_pan_drag_uv = None;
                self.anime_pose_host
                    .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
            }
        }
        self.active_dialog = DialogKind::AnimePoseStudio;
        self.render_anime_pose_studio_now();
        Ok(())
    }

    pub fn anime_pose_set_pose(&mut self, pose_id: &str) {
        let pose = misa_rin_creative::find_builtin_pose(pose_id);
        let locale = self.effective_locale_tag().to_string();
        let label = crate::anime_pose_host::anime_pose_label_localized(pose.id, &locale);
        self.anime_pose_host.push_current_to_undo();
        self.anime_pose_host.current_pose =
            misa_rin_creative::AnimeCustomPose::from_builtin(pose.id);
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = false;
        self.anime_pose_state.pose_id = pose.id.to_string();
        self.anime_pose_state.pose_label = label;
        self.anime_pose_state.left_hand =
            crate::anime_pose_host::hand_state_from_preset(pose.default_left_hand);
        self.anime_pose_state.right_hand =
            crate::anime_pose_host::hand_state_from_preset(pose.default_right_hand);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.reframe_default_anime_pose_cameras();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_hand_preset(&mut self, side: &str, preset_id: &str) {
        let hand_st = crate::anime_pose_host::hand_state_from_preset(preset_id);
        let hand_pose = to_creative_hand_pose(&hand_st);
        self.anime_pose_host.push_current_to_undo();
        match side.trim().to_ascii_lowercase().as_str() {
            "left" | "l" => {
                self.anime_pose_state.left_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
            }
            "right" | "r" => {
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
            _ => {
                self.anime_pose_state.left_hand = hand_st.clone();
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
        }
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn anime_pose_set_hand_fingers(
        &mut self,
        side: &str,
        thumb_curl: f64,
        index_curl: f64,
        middle_curl: f64,
        ring_curl: f64,
        pinky_curl: f64,
        spread: f64,
        thumb_oppose: f64,
    ) {
        let hand_st = misa_rin_protocol::misarin::AnimeHandPoseState {
            preset_id: "custom".to_string(),
            thumb_curl: round_slider_2dp(thumb_curl.clamp(-0.25, 1.0)),
            index_curl: round_slider_2dp(index_curl.clamp(-0.25, 1.0)),
            middle_curl: round_slider_2dp(middle_curl.clamp(-0.25, 1.0)),
            ring_curl: round_slider_2dp(ring_curl.clamp(-0.25, 1.0)),
            pinky_curl: round_slider_2dp(pinky_curl.clamp(-0.25, 1.0)),
            spread: round_slider_2dp(spread.clamp(-0.5, 1.0)),
            thumb_oppose: round_slider_2dp(thumb_oppose.clamp(0.0, 1.0)),
        };
        let hand_pose = to_creative_hand_pose(&hand_st);
        match side.trim().to_ascii_lowercase().as_str() {
            "left" | "l" => {
                self.anime_pose_state.left_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
            }
            "right" | "r" => {
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
            _ => {
                self.anime_pose_state.left_hand = hand_st.clone();
                self.anime_pose_state.right_hand = hand_st;
                self.anime_pose_host.current_pose.left_hand = hand_pose;
                self.anime_pose_host.current_pose.right_hand = hand_pose;
            }
        }
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_bust_preset(&mut self, preset_id: &str) {
        let bp = misa_rin_creative::find_builtin_bust_preset(preset_id);
        self.anime_pose_state.bust_preset = bp.id.to_string();
        self.anime_pose_state.bust_size =
            crate::anime_pose_host::round_slider_2dp(bp.bust_size as f64);
        self.anime_pose_state.bust_gravity =
            crate::anime_pose_host::round_slider_2dp(bp.bust_gravity as f64);
        self.anime_pose_state.bust_cleavage =
            crate::anime_pose_host::round_slider_2dp(bp.bust_cleavage as f64);
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_bust_params(
        &mut self,
        bust_size: f64,
        bust_gravity: f64,
        bust_cleavage: f64,
    ) {
        self.anime_pose_state.bust_preset = "custom".to_string();
        let max_size = f64::from(misa_rin_creative::AnimeBodyShapeParams::MAX_BUST_SIZE);
        self.anime_pose_state.bust_size =
            crate::anime_pose_host::round_slider_2dp(bust_size.clamp(-1.0, max_size));
        self.anime_pose_state.bust_gravity =
            crate::anime_pose_host::round_slider_2dp(bust_gravity.clamp(0.0, 1.0));
        self.anime_pose_state.bust_cleavage =
            crate::anime_pose_host::round_slider_2dp(bust_cleavage.clamp(-1.0, 1.0));
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_body_morph(&mut self, morph_id: &str, value: f64) {
        self.ensure_anime_pose_model();
        let key = morph_id.trim();
        if key.is_empty() {
            return;
        }
        if let Some(slot) = self
            .anime_pose_state
            .body_morphs
            .iter_mut()
            .find(|m| m.id == key)
        {
            slot.value = crate::anime_pose_host::round_slider_2dp(value.clamp(slot.min, slot.max));
        } else {
            // 允许插件/CLI 直接驱动 GLB 中任意已加载的自定义体型 Morph 键
            self.anime_pose_state.body_morphs.push(
                misa_rin_protocol::misarin::AnimeBodyMorphSlider {
                    id: key.to_string(),
                    label: key.to_string(),
                    min: -1.0,
                    max: 1.0,
                    value: crate::anime_pose_host::round_slider_2dp(value.clamp(-1.0, 1.0)),
                    default_value: 0.0,
                },
            );
        }
        self.anime_pose_state.has_extra_body_morphs = !self.anime_pose_state.body_morphs.is_empty();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_reset_body_shape(&mut self) {
        self.ensure_anime_pose_model();
        let bp = misa_rin_creative::find_builtin_bust_preset("standard");
        self.anime_pose_state.bust_preset = bp.id.to_string();
        self.anime_pose_state.bust_size =
            crate::anime_pose_host::round_slider_2dp(bp.bust_size as f64);
        self.anime_pose_state.bust_gravity =
            crate::anime_pose_host::round_slider_2dp(bp.bust_gravity as f64);
        self.anime_pose_state.bust_cleavage =
            crate::anime_pose_host::round_slider_2dp(bp.bust_cleavage as f64);
        for m in &mut self.anime_pose_state.body_morphs {
            m.value = crate::anime_pose_host::round_slider_2dp(m.default_value);
        }
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_card_next_pose(&mut self, card_id: &str) {
        let poses = misa_rin_creative::BUILTIN_ANIME_POSES;
        let cur_id = self
            .anime_pose_scenes
            .get(card_id)
            .map(|s| s.pose_id.clone())
            .unwrap_or_else(|| self.anime_pose_state.pose_id.clone());
        let cur_idx = poses.iter().position(|p| p.id == cur_id).unwrap_or(0);
        let next_pose = &poses[(cur_idx + 1) % poses.len()];
        let locale = self.effective_locale_tag().to_string();
        let label = crate::anime_pose_host::anime_pose_label_localized(next_pose.id, &locale);
        let next_custom = misa_rin_creative::AnimeCustomPose::from_builtin(next_pose.id);
        if let Some(scene) = self.anime_pose_scenes.get_mut(card_id) {
            scene.pose_id = next_pose.id.to_string();
            scene.custom_pose = Some(next_custom.clone());
        }
        if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
            card.subtitle = label.clone();
        }
        self.anime_pose_host.push_current_to_undo();
        self.anime_pose_host.current_pose = next_custom;
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = false;
        self.anime_pose_state.active_card_id = card_id.to_string();
        self.anime_pose_state.pose_id = next_pose.id.to_string();
        self.anime_pose_state.pose_label = label;
        self.anime_pose_state.left_hand =
            crate::anime_pose_host::hand_state_from_preset(next_pose.default_left_hand);
        self.anime_pose_state.right_hand =
            crate::anime_pose_host::hand_state_from_preset(next_pose.default_right_hand);
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.reframe_default_anime_pose_cameras();
        self.render_anime_pose_card_now(card_id);
        if self.active_dialog == DialogKind::AnimePoseStudio {
            self.render_anime_pose_studio_now();
        }
    }

    pub fn anime_pose_card_reset_camera(&mut self, card_id: &str) {
        if let Some(scene) = self.anime_pose_scenes.get_mut(card_id) {
            scene.reset_camera();
        }
        if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
            card.zoom = 1.0;
        }
        self.render_anime_pose_card_now(card_id);
    }

    pub fn anime_pose_set_camera_preset(&mut self, preset: AnimePoseCameraPreset) {
        let mut studio = self.anime_pose_studio_scene();
        studio.camera_preset = preset.clone();
        studio.reset_camera();
        self.apply_anime_pose_studio_camera(&studio);
        self.anime_pose_studio_pan_drag_uv = None;

        let active_cid = self.anime_pose_state.active_card_id.clone();
        if let Some(scene) = self.anime_pose_scenes.get_mut(&active_cid) {
            scene.camera_preset = preset;
            scene.reset_camera();
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == active_cid) {
                card.zoom = 1.0;
            }
        }
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_lighting_preset(&mut self, preset: AnimePoseLightingPreset) {
        self.anime_pose_state.lighting_preset = preset.clone();
        match preset {
            AnimePoseLightingPreset::Sun => {
                self.anime_pose_state.sun_time_label =
                    format_sun_time_label(self.anime_pose_state.sun_time_hours);
            }
            AnimePoseLightingPreset::Studio => {
                self.anime_pose_state.light_azimuth_deg = 36.0;
                self.anime_pose_state.light_elevation_deg = 26.0;
                self.anime_pose_state.rim_strength = 0.42;
                self.anime_pose_state.ambient_strength = 0.55;
            }
            AnimePoseLightingPreset::Backlight => {
                self.anime_pose_state.light_azimuth_deg = 0.0;
                self.anime_pose_state.light_elevation_deg = 22.0;
                self.anime_pose_state.rim_strength = 0.85;
                self.anime_pose_state.ambient_strength = 0.48;
            }
            AnimePoseLightingPreset::TopDrama => {
                self.anime_pose_state.light_azimuth_deg = 12.0;
                self.anime_pose_state.light_elevation_deg = 72.0;
                self.anime_pose_state.rim_strength = 0.36;
                self.anime_pose_state.ambient_strength = 0.35;
            }
            AnimePoseLightingPreset::Moonlight => {
                self.anime_pose_state.light_azimuth_deg = -42.0;
                self.anime_pose_state.light_elevation_deg = 38.0;
                self.anime_pose_state.rim_strength = 0.65;
                self.anime_pose_state.ambient_strength = 0.32;
            }
            AnimePoseLightingPreset::NeonDual => {
                self.anime_pose_state.light_azimuth_deg = 48.0;
                self.anime_pose_state.light_elevation_deg = 16.0;
                self.anime_pose_state.rim_strength = 0.78;
                self.anime_pose_state.ambient_strength = 0.40;
            }
        }
        self.render_anime_pose_studio_and_cards();
    }

    pub fn render_anime_pose_studio_now(&mut self) {
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let w = self.anime_pose_studio_viewport_w.clamp(128, 1200);
        let h = self.anime_pose_studio_viewport_h.clamp(128, 1200);
        let target = [
            self.anime_pose_studio_target_x,
            self.anime_pose_studio_target_y,
            self.anime_pose_studio_target_z,
        ];
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            target,
            false,
            false,
        );
        let (ref_overlay, gizmo_overlay) = self.anime_pose_host.build_studio_overlays(
            &self.anime_pose_state,
            self.anime_pose_studio_base_distance,
            target,
            w,
            h,
        );
        self.anime_pose_studio_gen = self.anime_pose_studio_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            let ref_ov = ref_overlay
                .as_ref()
                .map(|(buf, rw, rh, op)| (buf.as_slice(), *rw, *rh, *op));
            let rgba = misa_rin_creative::render_anime_pose_studio_rgba(
                &asset,
                &params,
                w,
                h,
                ref_ov,
                gizmo_overlay.as_ref(),
            );
            self.anime_pose_state.studio_viewport_url =
                mem_images::put_rgba("vp3d/anime_pose_studio", &rgba, w, h);
            let rev = crate::native_bridge::publish_viewport3d_rgba(
                ANIME_POSE_STUDIO_VIEWPORT_ID,
                w,
                h,
                rgba,
            );
            self.anime_pose_state.studio_viewport_revision = rev as i64;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.anime_pose_worker.enqueue_studio(AnimePoseRenderJob {
                viewport_id: ANIME_POSE_STUDIO_VIEWPORT_ID.to_string(),
                card_id: None,
                asset,
                params,
                ref_overlay,
                gizmo_overlay,
                width: w,
                height: h,
                generation: self.anime_pose_studio_gen,
            });
        }
    }

    pub fn render_anime_pose_card_now(&mut self, card_id: &str) {
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let Some(scene) = self.anime_pose_scenes.get(card_id).cloned() else {
            return;
        };
        let w = scene.viewport_width.clamp(128, 960);
        let h = scene.viewport_height.clamp(128, 960);
        let params = render_params_for_card(&self.anime_pose_state, &scene);
        let vp_id = format!("anime_pose:card:{card_id}");
        let card_gen = {
            let entry = self
                .anime_pose_card_gens
                .entry(card_id.to_string())
                .or_insert(0);
            *entry = entry.wrapping_add(1);
            *entry
        };
        #[cfg(target_family = "wasm")]
        {
            let rgba = misa_rin_creative::render_anime_pose_rgba(&asset, &params, w, h);
            let slot = format!("vp3d/{vp_id}");
            let fallback = mem_images::put_rgba(&slot, &rgba, w, h);
            let rev = crate::native_bridge::publish_viewport3d_rgba(&vp_id, w, h, rgba);
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.viewport_revision = rev as i64;
                card.viewport_url = fallback;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.anime_pose_worker.enqueue_card(
                card_id.to_string(),
                AnimePoseRenderJob {
                    viewport_id: vp_id,
                    card_id: Some(card_id.to_string()),
                    asset,
                    params,
                    ref_overlay: None,
                    gizmo_overlay: None,
                    width: w,
                    height: h,
                    generation: card_gen,
                },
            );
        }
    }

    pub fn render_anime_pose_studio_and_cards(&mut self) {
        if self.active_dialog == DialogKind::AnimePoseStudio {
            self.render_anime_pose_studio_now();
        }
        let cids: Vec<String> = self.anime_pose_scenes.keys().cloned().collect();
        for cid in cids {
            self.render_anime_pose_card_now(&cid);
        }
    }

    pub(super) fn resolve_anime_pose_bake_dimensions(&self) -> (u32, u32) {
        match self.anime_pose_state.bake_resolution {
            AnimePoseBakeResolution::Canvas => {
                let doc = self.active_doc();
                let w = doc.width.clamp(256, 2048);
                let h = doc.height.clamp(256, 2048);
                (w, h)
            }
            AnimePoseBakeResolution::Hd1080 => (1080, 1080),
            AnimePoseBakeResolution::Uhd2k => (2048, 2048),
        }
    }

    pub fn anime_pose_bake_insert_to_canvas(&mut self) -> Result<(), String> {
        self.ensure_anime_pose_model();
        if !self.anime_pose_host.is_loaded() {
            return Err("未加载二次元人偶模型，无法烘焙".to_string());
        }
        let (bw, bh) = self.resolve_anime_pose_bake_dimensions();
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            [
                self.anime_pose_studio_target_x,
                self.anime_pose_studio_target_y,
                self.anime_pose_studio_target_z,
            ],
            self.anime_pose_state.bake_transparent_bg,
            true,
        );
        let rgba = self
            .anime_pose_host
            .render_rgba(&params, bw, bh)
            .ok_or_else(|| "二次元人偶渲染失败".to_string())?;

        let limit = self.prefs.history_limit;
        let locale = self.effective_locale_tag();
        let pose_label = self.anime_pose_state.pose_label.clone();
        let layer_name = crate::i18n::anime_pose_layer_name(locale, &pose_label);
        {
            let doc = self.active_doc_mut();
            doc.push_undo(limit as usize);
            let layer =
                make_layer_from_rgba(layer_name.clone(), &rgba, bw, bh, doc.width, doc.height);
            let new_id = layer.id.clone();
            doc.layers.push(layer);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
        }
        self.schedule_thumbnail_refresh();
        crate::native_bridge::bump_pixel_revision();
        crate::native_bridge::bump_revision();
        self.anime_pose_state.bake_status = crate::i18n::notice_baked_to_layer(locale, &layer_name);
        Ok(())
    }

    pub fn anime_pose_export_png(&mut self, path: &str) -> Result<(), String> {
        self.ensure_anime_pose_model();
        if !self.anime_pose_host.is_loaded() {
            return Err("未加载二次元人偶模型，无法导出".to_string());
        }
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("导出路径不能为空".to_string());
        }
        let (bw, bh) = self.resolve_anime_pose_bake_dimensions();
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            [
                self.anime_pose_studio_target_x,
                self.anime_pose_studio_target_y,
                self.anime_pose_studio_target_z,
            ],
            self.anime_pose_state.bake_transparent_bg,
            true,
        );
        let rgba = self
            .anime_pose_host
            .render_rgba(&params, bw, bh)
            .ok_or_else(|| "二次元人偶渲染失败".to_string())?;
        let png = encode_png_rgba(&rgba, bw, bh).map_err(|e| e.to_string())?;
        file_io::write_bytes(trimmed, &png).map_err(|e| e.message)?;
        self.anime_pose_state.bake_status = format!("已导出 PNG ({bw}×{bh})");
        Ok(())
    }

}
