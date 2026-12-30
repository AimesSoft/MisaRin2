//! AnimePose 3D viewport IK/FK/Gizmo pointer controls, bone editing, custom poses, and photo pose fitting.

use super::*;

impl CoreState {

    // =========================================================================
    // Anime Pose IK/FK Gizmo、64 步 Undo/Redo、快捷联动宏、自定义姿势与参考图识姿
    // =========================================================================

    pub(crate) fn host3d_anime_pose_viewport_pointer(
        &mut self,
        phase: u32,
        u: f64,
        v: f64,
        button: u32,
        _modifiers: u32,
    ) -> bool {
        if phase == 0 && button != 0 {
            return false;
        }
        if self.anime_pose_state.camera_pan_mode {
            return match phase {
                0 => {
                    self.anime_pose_studio_pan_drag_uv = Some((u, v));
                    true
                }
                1 => {
                    if let Some((last_u, last_v)) = self.anime_pose_studio_pan_drag_uv {
                        let du = u - last_u;
                        let dv = v - last_v;
                        self.anime_pose_studio_pan_drag_uv = Some((u, v));
                        let _ = self.host3d_viewport_pan(ANIME_POSE_STUDIO_VIEWPORT_ID, du, dv);
                        true
                    } else {
                        false
                    }
                }
                2 | 3 => self.anime_pose_studio_pan_drag_uv.take().is_some(),
                _ => false,
            };
        }
        if self.anime_pose_studio_pan_drag_uv.is_some() && (phase == 2 || phase == 3) {
            self.anime_pose_studio_pan_drag_uv = None;
            return true;
        }
        self.ensure_anime_pose_model();
        let w = self.anime_pose_studio_viewport_w.clamp(128, 1200);
        let h = self.anime_pose_studio_viewport_h.clamp(128, 1200);
        let locale = self.effective_locale_tag().to_string();
        let (consumed, committed) = self.anime_pose_host.handle_studio_pointer(
            &mut self.anime_pose_state,
            self.anime_pose_studio_base_distance,
            [
                self.anime_pose_studio_target_x,
                self.anime_pose_studio_target_y,
                self.anime_pose_studio_target_z,
            ],
            w,
            h,
            phase,
            u,
            v,
            &locale,
        );
        if consumed || committed {
            if committed {
                self.sync_active_anime_pose_card_pose();
                self.render_anime_pose_studio_and_cards();
            } else {
                self.render_anime_pose_studio_now();
            }
        }
        consumed
    }

    pub fn anime_pose_set_camera_pan_mode(&mut self, enabled: bool) {
        self.anime_pose_state.camera_pan_mode = enabled;
        self.anime_pose_studio_pan_drag_uv = None;
        if enabled {
            self.anime_pose_host.interactive.clear_drag();
        }
    }

    pub fn anime_pose_set_camera_roll(&mut self, roll_deg: f64) {
        if !roll_deg.is_finite() {
            return;
        }
        let clamped = round_deg_1dp(roll_deg.clamp(-180.0, 180.0));
        self.anime_pose_state.roll_deg = clamped;
        let active_cid = self.anime_pose_state.active_card_id.clone();
        if let Some(scene) = self.anime_pose_scenes.get_mut(&active_cid) {
            scene.roll_deg = clamped;
        }
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_gizmo_options(
        &mut self,
        show_gizmo: bool,
        pin_feet: bool,
        symmetry_mode: bool,
    ) {
        let was_gizmo = self.anime_pose_host.interactive.show_gizmo;
        let was_pinned = self.anime_pose_host.interactive.pin_feet;
        self.anime_pose_host.interactive.show_gizmo = show_gizmo;
        self.anime_pose_host.interactive.pin_feet = pin_feet;
        self.anime_pose_host.interactive.symmetry_mode = symmetry_mode;
        if show_gizmo && !was_gizmo {
            self.anime_pose_state.camera_pan_mode = false;
            self.anime_pose_studio_pan_drag_uv = None;
        }
        if !show_gizmo {
            self.anime_pose_host.interactive.clear_drag();
        }
        if pin_feet && !was_pinned {
            self.ensure_anime_pose_model();
            self.apply_anime_pose_auto_ground_if_pinned();
        }
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.render_anime_pose_studio_now();
    }

    pub fn anime_pose_select_bone(&mut self, bone_index: i64) {
        self.anime_pose_host.interactive.selected_bone =
            if (0..misa_rin_creative::ANIME_BONE_DOF_SPECS.len() as i64).contains(&bone_index) {
                Some(bone_index as usize)
            } else {
                None
            };
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.render_anime_pose_studio_now();
    }

    pub fn anime_pose_set_selected_bone_axis(&mut self, axis: i64, deg: f64) {
        if !deg.is_finite() || !(0..=2).contains(&axis) {
            return;
        }
        let Some(sel) = self
            .anime_pose_host
            .interactive
            .selected_bone
            .filter(|&i| i < misa_rin_creative::ANIME_BONE_DOF_SPECS.len())
        else {
            return;
        };
        let spec = &misa_rin_creative::ANIME_BONE_DOF_SPECS[sel];
        let ax = axis as usize;
        if !spec.active_axes[ax] {
            return;
        }
        let mut eulers = self.anime_pose_host.current_pose.bone_eulers[sel];
        eulers[ax] = deg as f32;
        let clamped = misa_rin_creative::clamp_anatomical_bone_degs(spec.name, eulers);
        self.anime_pose_host.current_pose.bone_eulers[sel] = clamped;
        if self.anime_pose_host.interactive.symmetry_mode {
            misa_rin_creative::sync_symmetric_bone(&mut self.anime_pose_host.current_pose, sel);
        }
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_selected_limb_pole(&mut self, pole_deg: f64) {
        if !pole_deg.is_finite() {
            return;
        }
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let Some(sel) = self.anime_pose_host.interactive.selected_bone else {
            return;
        };
        let Some(limb) = misa_rin_creative::AnimeLimbKind::from_bone_index(sel) else {
            return;
        };
        misa_rin_creative::set_limb_pole_angle_deg(
            &asset,
            &mut self.anime_pose_host.current_pose,
            limb,
            pole_deg.clamp(-120.0, 120.0) as f32,
        );
        if self.anime_pose_host.interactive.symmetry_mode {
            let bones: [usize; 3] = match limb {
                misa_rin_creative::AnimeLimbKind::LeftArm => [6, 7, 8],
                misa_rin_creative::AnimeLimbKind::RightArm => [10, 11, 12],
                misa_rin_creative::AnimeLimbKind::LeftLeg => [13, 14, 15],
                misa_rin_creative::AnimeLimbKind::RightLeg => [16, 17, 18],
            };
            for bi in bones {
                misa_rin_creative::sync_symmetric_bone(&mut self.anime_pose_host.current_pose, bi);
            }
        }
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_undo(&mut self) {
        if !self.anime_pose_host.undo_pose() {
            return;
        }
        self.anime_pose_state.macro_contrapposto = 0.0;
        self.anime_pose_state.macro_torso_arch = 0.0;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.reframe_default_anime_pose_cameras();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_redo(&mut self) {
        if !self.anime_pose_host.redo_pose() {
            return;
        }
        self.anime_pose_state.macro_contrapposto = 0.0;
        self.anime_pose_state.macro_torso_arch = 0.0;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.reframe_default_anime_pose_cameras();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_look_at_camera(&mut self) {
        self.ensure_anime_pose_model();
        let Some(asset) = self.anime_pose_host.asset() else {
            return;
        };
        let params = render_params_from_state_with_pose(
            &self.anime_pose_state,
            Some(&self.anime_pose_host.current_pose),
            self.anime_pose_studio_base_distance,
            [
                self.anime_pose_studio_target_x,
                self.anime_pose_studio_target_y,
                self.anime_pose_studio_target_z,
            ],
            false,
            false,
        );
        let aspect = (self.anime_pose_studio_viewport_w.max(1) as f32)
            / (self.anime_pose_studio_viewport_h.max(1) as f32);
        let (cam_pos, _, _) = misa_rin_creative::AnimePoseAsset::camera_matrices(&params, aspect);
        self.anime_pose_host.push_current_to_undo();
        misa_rin_creative::apply_look_at_camera(
            &asset,
            &mut self.anime_pose_host.current_pose,
            cam_pos,
        );
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_flip_horizontal(&mut self) {
        self.anime_pose_host.push_current_to_undo();
        misa_rin_creative::flip_pose_left_right(&mut self.anime_pose_host.current_pose);
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_mirror_side(&mut self, left_to_right: bool) {
        self.anime_pose_host.push_current_to_undo();
        misa_rin_creative::mirror_pose_side(&mut self.anime_pose_host.current_pose, left_to_right);
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_reset_part(&mut self, part: &str) {
        self.anime_pose_host.push_current_to_undo();
        match part.trim().to_ascii_lowercase().as_str() {
            "selected" => {
                if let Some(sel) = self
                    .anime_pose_host
                    .interactive
                    .selected_bone
                    .filter(|&i| i < misa_rin_creative::ANIME_BONE_DOF_SPECS.len())
                {
                    self.anime_pose_host.current_pose.bone_eulers[sel] = [0.0, 0.0, 0.0];
                    if sel == 0 {
                        self.anime_pose_host.current_pose.hips_offset = [0.0, 0.0, 0.0];
                    }
                    if self.anime_pose_host.interactive.symmetry_mode {
                        misa_rin_creative::sync_symmetric_bone(
                            &mut self.anime_pose_host.current_pose,
                            sel,
                        );
                    }
                }
            }
            "torso" | "torso_head" | "head" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::TorsoHead,
                );
            }
            "left_arm" | "leftarm" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::LeftArm,
                );
            }
            "right_arm" | "rightarm" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::RightArm,
                );
            }
            "legs" => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::Legs,
                );
            }
            _ => {
                misa_rin_creative::reset_pose_part(
                    &mut self.anime_pose_host.current_pose,
                    misa_rin_creative::AnimePoseResetPart::All,
                );
                self.anime_pose_state.is_custom_pose = true;
            }
        }
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub(super) fn recompute_anime_pose_from_macros(&mut self) {
        let Some(base) = self.anime_pose_host.macro_base_pose.clone() else {
            return;
        };
        let mut tmp = base.clone();
        misa_rin_creative::apply_contrapposto(
            &mut tmp,
            &base,
            (self.anime_pose_state.macro_contrapposto / 100.0) as f32,
        );
        let mut out = tmp.clone();
        misa_rin_creative::apply_torso_arch(
            &mut out,
            &tmp,
            (self.anime_pose_state.macro_torso_arch / 100.0) as f32,
        );
        self.anime_pose_host.current_pose = out;
        self.ensure_anime_pose_model();
        self.apply_anime_pose_auto_ground_if_pinned();
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.render_anime_pose_studio_and_cards();
    }

    pub fn anime_pose_set_macro_contrapposto(&mut self, val: f64) {
        if !val.is_finite() {
            return;
        }
        if self.anime_pose_host.macro_base_pose.is_none() {
            self.anime_pose_host.push_current_to_undo();
            self.anime_pose_host.macro_base_pose = Some(self.anime_pose_host.current_pose.clone());
        }
        self.anime_pose_state.macro_contrapposto = round_deg_1dp(val.clamp(-100.0, 100.0));
        self.recompute_anime_pose_from_macros();
    }

    pub fn anime_pose_set_macro_torso_arch(&mut self, val: f64) {
        if !val.is_finite() {
            return;
        }
        if self.anime_pose_host.macro_base_pose.is_none() {
            self.anime_pose_host.push_current_to_undo();
            self.anime_pose_host.macro_base_pose = Some(self.anime_pose_host.current_pose.clone());
        }
        self.anime_pose_state.macro_torso_arch = round_deg_1dp(val.clamp(-100.0, 100.0));
        self.recompute_anime_pose_from_macros();
    }

    pub fn anime_pose_save_custom_pose(&mut self, name: &str) -> Result<(), String> {
        let saved = self.anime_pose_host.save_custom_pose(name)?;
        self.anime_pose_state.pose_id = saved.id;
        self.anime_pose_state.pose_label = saved.name;
        self.anime_pose_state.is_custom_pose = true;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        Ok(())
    }

    pub fn anime_pose_apply_custom_pose(&mut self, id: &str) -> Result<(), String> {
        let saved = self
            .anime_pose_host
            .find_custom_pose(id)
            .cloned()
            .ok_or_else(|| format!("未找到自定义姿势: {id}"))?;
        self.anime_pose_host.push_current_to_undo();
        self.anime_pose_host.current_pose = saved.pose;
        self.anime_pose_host
            .reset_macro_sliders(&mut self.anime_pose_state);
        self.anime_pose_state.is_custom_pose = true;
        self.anime_pose_state.pose_id = saved.id;
        self.anime_pose_state.pose_label = saved.name;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.sync_active_anime_pose_card_pose();
        self.reframe_default_anime_pose_cameras();
        self.render_anime_pose_studio_and_cards();
        Ok(())
    }

    pub fn anime_pose_delete_custom_pose(&mut self, id: &str) -> Result<(), String> {
        self.anime_pose_host.delete_custom_pose(id)?;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        Ok(())
    }

    pub fn anime_pose_download_pose_model(&mut self) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
            Err("Web 端暂不支持自动下载本地识姿模型".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            if self.anime_pose_state.downloading_pose_model {
                return Ok(());
            }
            let models_dir = self
                .anime_pose_host
                .models_dir()
                .ok_or_else(|| "模型目录尚未初始化".to_string())?
                .to_path_buf();
            self.anime_pose_state.downloading_pose_model = true;
            self.anime_pose_state.download_pose_progress = 0.0;
            self.anime_pose_state.download_pose_progress_pct = 0;
            self.anime_pose_state.photo_status =
                "正在下载 pose_landmarker_full.task...".to_string();
            let progress_atomic = Arc::clone(&self.anime_pose_dl_progress);
            progress_atomic.store(0, Ordering::Release);
            let (tx, rx) = std::sync::mpsc::channel();
            self.anime_pose_dl_rx = Some(rx);

            std::thread::Builder::new()
                .name("misarin-anime-pose-dl".into())
                .spawn(move || {
                    let res =
                        crate::anime_pose_host::download_pose_model_to_dir(&models_dir, |prog| {
                            let scaled = (prog.clamp(0.0, 1.0) * 10000.0).round() as u32;
                            progress_atomic.store(scaled, Ordering::Release);
                            crate::native_bridge::wake_ui();
                        });
                    let _ = tx.send(res);
                    crate::native_bridge::wake_ui();
                })
                .map_err(|e| format!("启动识姿模型下载线程失败: {e}"))?;
            Ok(())
        }
    }

    pub fn anime_pose_import_pose_model(&mut self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("模型文件路径不能为空".to_string());
        }
        let bytes = file_io::read_bytes(trimmed).map_err(|e| e.message)?;
        self.anime_pose_host.import_pose_model_bytes(&bytes)?;
        let locale = self.effective_locale_tag().to_string();
        self.anime_pose_host
            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
        self.anime_pose_state.photo_status = "已导入 pose_landmarker_full.task".to_string();
        Ok(())
    }

    pub fn anime_pose_fit_photo_path(&mut self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("参考图路径不能为空".to_string());
        }
        let bytes = file_io::read_bytes(trimmed).map_err(|e| e.message)?;
        let decoded = misa_rin_formats::export::decode_bitmap_or_svg(&bytes, Some(1280))
            .map_err(|e| e.to_string())?;
        self.spawn_anime_pose_photo_fit(decoded.rgba, decoded.width, decoded.height)
    }

    pub fn anime_pose_fit_photo_clipboard(&mut self) -> Result<(), String> {
        if let Ok(Some(bytes)) = bern::platform::read_clipboard_image() {
            if let Ok(decoded) = misa_rin_formats::export::decode_bitmap_or_svg(&bytes, Some(1280))
            {
                return self.spawn_anime_pose_photo_fit(
                    decoded.rgba,
                    decoded.width,
                    decoded.height,
                );
            }
        }
        if let Some(clip) = self.clipboard.clone() {
            let mut rgba = Vec::with_capacity(clip.pixels.len() * 4);
            for &px in &clip.pixels {
                rgba.push(((px >> 16) & 0xff) as u8);
                rgba.push(((px >> 8) & 0xff) as u8);
                rgba.push((px & 0xff) as u8);
                rgba.push(((px >> 24) & 0xff) as u8);
            }
            return self.spawn_anime_pose_photo_fit(rgba, clip.width, clip.height);
        }
        Err("剪贴板中未检测到图片".to_string())
    }

    pub(super) fn spawn_anime_pose_photo_fit(
        &mut self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let rgba_arc = Arc::new(rgba);
        self.anime_pose_host.ref_image = Some((Arc::clone(&rgba_arc), width, height));
        self.anime_pose_state.has_ref_image = true;

        #[cfg(target_family = "wasm")]
        {
            self.render_anime_pose_studio_now();
            Err("Web 端暂不支持本地参考图识姿推理".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.ensure_anime_pose_model();
            let asset = self
                .anime_pose_host
                .asset()
                .ok_or_else(|| "未加载二次元人偶模型".to_string())?;
            let (pose_engine, hand_engine) =
                match self.anime_pose_host.load_or_get_pose_and_hand_engines() {
                    Ok(pair) => pair,
                    Err(err) => {
                        self.anime_pose_state.photo_status = err.clone();
                        self.render_anime_pose_studio_now();
                        return Err(err);
                    }
                };
            let align_camera = self.anime_pose_state.photo_align_camera;
            self.anime_pose_state.photo_fitting = true;
            self.anime_pose_state.photo_status = if hand_engine.is_some() {
                "正在识别全身与双手姿态...".to_string()
            } else {
                "正在识别全身姿态...".to_string()
            };
            self.render_anime_pose_studio_now();
            let (tx, rx) = std::sync::mpsc::channel();
            self.anime_pose_photo_rx = Some(rx);
            std::thread::Builder::new()
                .name("misarin-anime-pose-photo".into())
                .spawn(move || {
                    let res = pose_engine.detect_and_fit_rgba(
                        &rgba_arc,
                        width,
                        height,
                        &asset,
                        align_camera,
                        hand_engine.as_deref(),
                    );
                    let _ = tx.send(res);
                    crate::native_bridge::wake_ui();
                })
                .map_err(|e| format!("启动识姿线程失败: {e}"))?;
            Ok(())
        }
    }

    pub fn anime_pose_set_photo_options(
        &mut self,
        align_camera: bool,
        show_ref_overlay: bool,
        ref_overlay_opacity: f64,
    ) {
        self.anime_pose_state.photo_align_camera = align_camera;
        self.anime_pose_state.show_ref_overlay = show_ref_overlay;
        if ref_overlay_opacity.is_finite() {
            self.anime_pose_state.ref_overlay_opacity =
                round_slider_2dp(ref_overlay_opacity.clamp(0.05, 0.85));
        }
        self.render_anime_pose_studio_now();
    }

    pub fn anime_pose_clear_ref_image(&mut self) {
        self.anime_pose_host.ref_image = None;
        self.anime_pose_state.has_ref_image = false;
        self.anime_pose_state.photo_status.clear();
        self.render_anime_pose_studio_now();
    }

    /// 在 `MisaRinEngine::wake()` 中调用：轮询二次元人偶识姿模型下载与后台识姿结果。
    pub fn poll_anime_pose_background_tasks(&mut self) -> bool {
        #[allow(unused_mut)]
        let mut changed = false;

        #[cfg(not(target_family = "wasm"))]
        {
            if self.anime_pose_state.downloading_pose_model {
                let prog = (self.anime_pose_dl_progress.load(Ordering::Acquire) as f64 / 10000.0)
                    .clamp(0.0, 1.0);
                let pct = (prog * 100.0).round() as i64;
                if (prog - self.anime_pose_state.download_pose_progress).abs() >= 0.01
                    || pct != self.anime_pose_state.download_pose_progress_pct
                {
                    self.anime_pose_state.download_pose_progress = round_slider_2dp(prog);
                    self.anime_pose_state.download_pose_progress_pct = pct;
                    changed = true;
                }
            }
            let dl_done = self
                .anime_pose_dl_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            if let Some(res) = dl_done {
                self.anime_pose_dl_rx = None;
                self.anime_pose_state.downloading_pose_model = false;
                let locale = self.effective_locale_tag().to_string();
                match res {
                    Ok(_) => {
                        self.anime_pose_state.download_pose_progress = 1.0;
                        self.anime_pose_state.download_pose_progress_pct = 100;
                        self.anime_pose_host
                            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
                        self.anime_pose_state.photo_status = "识姿模型已就绪".to_string();
                    }
                    Err(err) => {
                        self.anime_pose_state.photo_status = err;
                    }
                }
                changed = true;
            }

            let photo_done = self
                .anime_pose_photo_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            if let Some(res) = photo_done {
                self.anime_pose_photo_rx = None;
                self.anime_pose_state.photo_fitting = false;
                let locale = self.effective_locale_tag().to_string();
                let is_en = crate::i18n::Locale::from_tag(&locale) == crate::i18n::Locale::En;
                match res {
                    Ok(fit) => {
                        self.anime_pose_host.push_current_to_undo();
                        self.anime_pose_host.current_pose = fit.pose;
                        self.anime_pose_host.current_pose.clamp_all();
                        self.apply_anime_pose_auto_ground_if_pinned();
                        self.anime_pose_host
                            .reset_macro_sliders(&mut self.anime_pose_state);
                        self.anime_pose_state.is_custom_pose = true;
                        self.anime_pose_state.pose_id = "custom_photo".to_string();
                        self.anime_pose_state.pose_label = if is_en {
                            "Photo Pose".to_string()
                        } else {
                            "参考图识姿".to_string()
                        };
                        if self.anime_pose_state.photo_align_camera {
                            self.anime_pose_state.yaw_deg =
                                round_deg_1dp(fit.suggested_camera_yaw_deg as f64);
                            self.anime_pose_state.pitch_deg = round_deg_1dp(
                                (fit.suggested_camera_pitch_deg as f64).clamp(-76.0, 76.0),
                            );
                            self.anime_pose_state.roll_deg = 0.0;
                            self.anime_pose_studio_target_x = 0.0;
                            self.anime_pose_studio_target_z = 0.0;
                        }
                        self.anime_pose_host
                            .sync_pose_and_selection_to_state(&mut self.anime_pose_state, &locale);
                        self.sync_active_anime_pose_card_pose();
                        let score_pct = (fit.score.clamp(0.0, 1.0) * 100.0).round() as i64;
                        self.anime_pose_state.photo_status = if fit.fitted_hands_count > 0 {
                            format!(
                                "已拟合全身与 {} 只手 ({score_pct}%)",
                                fit.fitted_hands_count
                            )
                        } else {
                            format!("已拟合全身姿态 ({score_pct}%)")
                        };
                        self.render_anime_pose_studio_and_cards();
                    }
                    Err(err) => {
                        self.anime_pose_state.photo_status = format!("识姿失败: {err}");
                    }
                }
                changed = true;
            }
        }

        changed
    }

}
