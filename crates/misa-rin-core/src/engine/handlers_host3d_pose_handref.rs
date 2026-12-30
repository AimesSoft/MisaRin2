//! Host 3D Bedrock/Cube3D viewport, Anime Pose Studio, and HandRef Studio command handlers.

use crate::core_state::build_bedrock_card_actions;
use crate::cube3d_host::{Cube3dHost, apply_face_slot, get_face_slot};
use bern::CommandError;
use misa_rin_protocol::misarin::{
    AnimePoseBakeResolution, AnimePoseCameraPreset, AnimePoseLightingPreset, AnimePoseRenderMode,
    BedrockModelKind, BedrockViewMode, CubeExportFormat, CubeMaterialMode, DialogKind,
    HandRefBakeResolution, HandRefGarmentKind, HandRefHandSide, HandRefHandStyle, HandRefHandsMode,
    HandRefShadingMode, HandRefShirtFit, HandRefShirtSleeve, HandRefSubject, HandRefUpperFigure,
    HandRefViewportTool, WorkspaceCommands as _,
};

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Host 3D High-Performance Primitives
    // =========================================================================

    pub(super) fn cmd_host3d_open_bedrock_card(
        &mut self,
        model_kind: BedrockModelKind,
        import_json_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let card_id = core
                .open_bedrock_floating_card(model_kind, &import_json_path)
                .map_err(|e| CommandError::new("host3d_open_failed", e))?;
            core.status_notice = format!("已打开 3D 参考模型卡片 ({card_id})");
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_card_refresh_texture(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_cached_skin = None;
            if card_id.trim().is_empty() {
                let ids: Vec<String> = core.bedrock_scenes.keys().cloned().collect();
                for id in ids {
                    core.schedule_bedrock_card_render(&id);
                }
            } else {
                if !core.bedrock_scenes.contains_key(&card_id) {
                    return Err(CommandError::new("not_found", "未找到目标 3D 卡片"));
                }
                core.schedule_bedrock_card_render(&card_id);
            }
            core.status_notice = "已刷新 3D 皮肤贴图".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_card_reset_camera(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let vp = format!("bedrock:card:{card_id}");
            if !core.host3d_viewport_reset(&vp) {
                return Err(CommandError::new("not_found", "未找到目标 3D 卡片"));
            }
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_card_toggle_six_view(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some((model_kind, next_mode)) =
                core.bedrock_scenes.get_mut(&card_id).map(|scene| {
                    if scene.model_kind != BedrockModelKind::Cube {
                        scene.view_mode = match scene.view_mode {
                            BedrockViewMode::SixView => BedrockViewMode::Single,
                            _ => BedrockViewMode::SixView,
                        };
                    }
                    (scene.model_kind.clone(), scene.view_mode.clone())
                })
            else {
                return Err(CommandError::new("not_found", "未找到目标 3D 卡片"));
            };
            if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.show_six_view_labels = next_mode == BedrockViewMode::SixView;
                card.actions = build_bedrock_card_actions(&model_kind, &next_mode);
            }
            core.schedule_bedrock_card_render(&card_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_card_open_actions(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_bedrock_actions_modal(&card_id)
                .map_err(|e| CommandError::new("host3d_actions_failed", e))
        })
    }

    pub(super) fn cmd_host3d_bedrock_actions_set_filter(
        &mut self,
        search: String,
        category: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_actions_state.search = search;
            core.bedrock_actions_state.category = if category.trim().is_empty() {
                "all".to_string()
            } else {
                category
            };
            core.rebuild_filtered_bedrock_animations();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_actions_select(
        &mut self,
        animation_name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let is_dynamic = core
                .bedrock_state
                .animations
                .iter()
                .find(|a| a.name == animation_name)
                .is_some_and(|a| a.is_dynamic);
            core.bedrock_actions_state.selected_animation = animation_name.clone();
            core.bedrock_actions_anim_time_sec = 0.0;
            let card_id = core.bedrock_actions_state.card_id.clone();
            if let Some(scene) = core.bedrock_scenes.get_mut(&card_id) {
                scene.animation_name = animation_name.clone();
                scene.anim_time_sec = 0.0;
                scene.playing = is_dynamic && !animation_name.trim().is_empty();
                if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == card_id) {
                    card.subtitle = if animation_name.trim().is_empty() {
                        "无动作".to_string()
                    } else {
                        animation_name.clone()
                    };
                }
                core.schedule_bedrock_card_render(&card_id);
            }
            core.bedrock_state.active_animation = animation_name;
            core.bedrock_state.anim_time_sec = 0.0;
            core.bedrock_state.playing = is_dynamic;
            core.schedule_bedrock_actions_render();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_card_open_bake(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.sync_bedrock_bake_from_card(&card_id);
            core.active_dialog = DialogKind::BedrockBake;
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_bake_step_time(
        &mut self,
        delta_sec: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let delta = if delta_sec.is_finite() {
                delta_sec
            } else {
                0.0
            };
            if core.bedrock_state.bake.animate_time {
                // Advance 24h daylight cycle (~2.0 hours per second of real time)
                core.bedrock_state.bake.time_hours =
                    (core.bedrock_state.bake.time_hours + delta * 2.0).rem_euclid(24.0);
            } else if !core.bedrock_state.active_animation.trim().is_empty() {
                core.bedrock_state.anim_time_sec =
                    (core.bedrock_state.anim_time_sec + delta).max(0.0);
            }
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_bedrock_bake_insert_to_canvas(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_bedrock_bake_insert_to_canvas()
                .map_err(|e| CommandError::new("bedrock_bake_failed", e))
        })
    }

    pub(super) fn cmd_host3d_viewport_orbit(
        &mut self,
        viewport_id: String,
        dyaw_deg: f64,
        dpitch_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_orbit(&viewport_id, dyaw_deg, dpitch_deg);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_viewport_pan(
        &mut self,
        viewport_id: String,
        dx_norm: f64,
        dy_norm: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_pan(&viewport_id, dx_norm, dy_norm);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_viewport_roll(
        &mut self,
        viewport_id: String,
        droll_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_roll(&viewport_id, droll_deg);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_viewport_zoom(
        &mut self,
        viewport_id: String,
        factor: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_zoom(&viewport_id, factor);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_viewport_reset(
        &mut self,
        viewport_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.host3d_viewport_reset(&viewport_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_open_cube3d_modal(&mut self) -> Result<(), CommandError> {
        self.open_dialog(DialogKind::Cube3dText)?;
        self.with_core(false, |core| {
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_output_size(
        &mut self,
        width: i64,
        height: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.output_width = width.clamp(64, 4096);
            core.cube3d_state.output_height = height.clamp(64, 4096);
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_fov(&mut self, fov_deg: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let clamped = if fov_deg.is_finite() {
                fov_deg.clamp(0.0, 120.0)
            } else {
                35.0
            };
            core.cube3d_state.fov_deg = clamped;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_export_format(
        &mut self,
        format: CubeExportFormat,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.suggested_export_name = Cube3dHost::suggested_export_name(&format);
            core.cube3d_state.export_format = format;
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_active_face_texture_path(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let face = core.cube3d_state.active_face.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            let mut slot = get_face_slot(obj, &face);
            slot.texture_path = path.trim().to_string();
            if !slot.texture_path.is_empty() {
                slot.mode = CubeMaterialMode::Texture;
            }
            apply_face_slot(obj, face, slot.clone());
            core.cube3d_state.active_face_slot = slot;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_open_anime_pose_card(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_anime_pose_floating_card()
                .map(|_| ())
                .map_err(|e| CommandError::new("anime_pose_open_failed", e))
        })
    }

    pub(super) fn cmd_host3d_open_anime_pose_studio(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_anime_pose_studio_modal(None)
                .map_err(|e| CommandError::new("anime_pose_studio_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_card_open_studio(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_anime_pose_studio_modal(Some(&card_id))
                .map_err(|e| CommandError::new("anime_pose_studio_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_card_next_pose(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_card_next_pose(&card_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_card_reset_camera(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_card_reset_camera(&card_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_pose(
        &mut self,
        pose_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_pose(&pose_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_hand_preset(
        &mut self,
        side: String,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_hand_preset(&side, &preset_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_hand_fingers(
        &mut self,
        side: String,
        thumb_curl: f64,
        index_curl: f64,
        middle_curl: f64,
        ring_curl: f64,
        pinky_curl: f64,
        spread: f64,
        thumb_oppose: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_hand_fingers(
                &side,
                thumb_curl,
                index_curl,
                middle_curl,
                ring_curl,
                pinky_curl,
                spread,
                thumb_oppose,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_bust_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_bust_preset(&preset_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_bust_params(
        &mut self,
        bust_size: f64,
        bust_gravity: f64,
        bust_cleavage: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_bust_params(bust_size, bust_gravity, bust_cleavage);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_body_morph(
        &mut self,
        morph_id: String,
        value: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_body_morph(&morph_id, value);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_reset_body_shape(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_reset_body_shape();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_camera_preset(
        &mut self,
        preset: AnimePoseCameraPreset,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_camera_preset(preset);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_lighting_preset(
        &mut self,
        preset: AnimePoseLightingPreset,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_lighting_preset(preset);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_render_mode(
        &mut self,
        mode: AnimePoseRenderMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_state.render_mode = mode;
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let st = &mut core.anime_pose_state;
            if notan_threshold.is_finite() {
                st.notan_threshold =
                    crate::anime_pose_host::round_slider_2dp(notan_threshold.clamp(0.05, 0.95));
            }
            if line_width.is_finite() {
                st.line_width = crate::anime_pose_host::round_deg_1dp(line_width.clamp(0.5, 4.0));
            }
            if line_threshold_deg.is_finite() {
                st.line_threshold_deg =
                    crate::anime_pose_host::round_deg_1dp(line_threshold_deg.clamp(2.0, 45.0));
            }
            st.line_shade = line_shade;
            st.toon_steps = toon_steps.clamp(2, 3);
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_studio_params(
        &mut self,
        sun_time_hours: f64,
        sun_azimuth_offset_deg: f64,
        light_azimuth_deg: f64,
        light_elevation_deg: f64,
        follow_camera_light: bool,
        ambient_strength: f64,
        rim_strength: f64,
        cel_threshold: f64,
        fov_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let st = &mut core.anime_pose_state;
            if sun_time_hours.is_finite() {
                st.sun_time_hours = sun_time_hours.clamp(5.0, 20.0);
                st.sun_time_label =
                    crate::anime_pose_host::format_sun_time_label(st.sun_time_hours);
            }
            if sun_azimuth_offset_deg.is_finite() {
                st.sun_azimuth_offset_deg = sun_azimuth_offset_deg.clamp(-180.0, 180.0);
            }
            if light_azimuth_deg.is_finite() {
                st.light_azimuth_deg = light_azimuth_deg.clamp(-180.0, 180.0);
            }
            if light_elevation_deg.is_finite() {
                st.light_elevation_deg = light_elevation_deg.clamp(-45.0, 86.0);
            }
            st.follow_camera_light = follow_camera_light;
            if ambient_strength.is_finite() {
                st.ambient_strength = ambient_strength.clamp(0.0, 1.0);
            }
            if rim_strength.is_finite() {
                st.rim_strength = rim_strength.clamp(0.0, 1.4);
            }
            if cel_threshold.is_finite() {
                st.cel_threshold = cel_threshold.clamp(-0.5, 0.5);
            }
            if fov_deg.is_finite() {
                st.fov_deg = fov_deg.clamp(18.0, 80.0);
            }
            let active_cid = st.active_card_id.clone();
            let fov_val = st.fov_deg;
            if let Some(scene) = core.anime_pose_scenes.get_mut(&active_cid) {
                scene.fov_deg = fov_val;
            }
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_display_flags(
        &mut self,
        anime_correct_enabled: bool,
        anime_correct_strength: f64,
        show_outline: bool,
        outline_width: f64,
        show_face_guides: bool,
        show_body_guides: bool,
        show_texture: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let st = &mut core.anime_pose_state;
            st.anime_correct_enabled = anime_correct_enabled;
            if anime_correct_strength.is_finite() {
                st.anime_correct_strength = anime_correct_strength.clamp(0.0, 1.5);
            }
            st.show_outline = show_outline;
            if outline_width.is_finite() {
                st.outline_width = outline_width.clamp(0.0, 4.0);
            }
            st.show_face_guides = show_face_guides;
            st.show_body_guides = show_body_guides;
            st.show_texture = show_texture;
            core.render_anime_pose_studio_and_cards();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_bake_options(
        &mut self,
        transparent_bg: bool,
        resolution: AnimePoseBakeResolution,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_state.bake_transparent_bg = transparent_bg;
            core.anime_pose_state.bake_resolution = resolution;
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_bake_insert_to_canvas(
        &mut self,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.anime_pose_bake_insert_to_canvas()
                .map_err(|e| CommandError::new("anime_pose_bake_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_export_png(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_export_png(&path)
                .map_err(|e| CommandError::new("anime_pose_export_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_gizmo_options(
        &mut self,
        show_gizmo: bool,
        pin_feet: bool,
        symmetry_mode: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_gizmo_options(show_gizmo, pin_feet, symmetry_mode);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_camera_pan_mode(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_camera_pan_mode(enabled);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_camera_roll(
        &mut self,
        roll_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_camera_roll(roll_deg);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_select_bone(
        &mut self,
        bone_index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_select_bone(bone_index);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_selected_bone_axis(
        &mut self,
        axis: i64,
        deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_selected_bone_axis(axis, deg);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_selected_limb_pole(
        &mut self,
        pole_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_selected_limb_pole(pole_deg);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_undo(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_undo();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_redo(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_redo();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_look_at_camera(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_look_at_camera();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_flip_horizontal(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_flip_horizontal();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_mirror_side(
        &mut self,
        left_to_right: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_mirror_side(left_to_right);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_reset_part(
        &mut self,
        part: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_reset_part(&part);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_macro_contrapposto(
        &mut self,
        val: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_macro_contrapposto(val);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_macro_torso_arch(
        &mut self,
        val: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_macro_torso_arch(val);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_save_custom_pose(
        &mut self,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_save_custom_pose(&name)
                .map_err(|e| CommandError::new("anime_pose_save_custom_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_apply_custom_pose(
        &mut self,
        id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_apply_custom_pose(&id)
                .map_err(|e| CommandError::new("anime_pose_apply_custom_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_delete_custom_pose(
        &mut self,
        id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_delete_custom_pose(&id)
                .map_err(|e| CommandError::new("anime_pose_delete_custom_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_download_pose_model(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_download_pose_model()
                .map_err(|e| CommandError::new("anime_pose_download_model_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_import_pose_model(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_import_pose_model(&path)
                .map_err(|e| CommandError::new("anime_pose_import_model_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_fit_photo_path(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_fit_photo_path(&path)
                .map_err(|e| CommandError::new("anime_pose_fit_photo_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_fit_photo_clipboard(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_fit_photo_clipboard()
                .map_err(|e| CommandError::new("anime_pose_fit_photo_failed", e))
        })
    }

    pub(super) fn cmd_host3d_anime_pose_set_photo_options(
        &mut self,
        align_camera: bool,
        show_ref_overlay: bool,
        ref_overlay_opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_set_photo_options(align_camera, show_ref_overlay, ref_overlay_opacity);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_clear_ref_image(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.anime_pose_clear_ref_image();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_anime_pose_apply_to_scene3d(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.anime_pose_apply_to_scene3d()
                .map_err(|e| CommandError::new("anime_pose_apply_scene3d_failed", e))
        })
    }

    // =========================================================================
    // HandRef 3D Hands, Photo Pose & Garment Cloth Host Primitives
    // =========================================================================

    pub(super) fn cmd_host3d_open_handref_studio(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_handref_studio(None)
                .map_err(|e| CommandError::new("handref_open_studio_failed", e))
        })
    }

    pub(super) fn cmd_host3d_open_handref_card(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_handref_floating_card(None)
                .map(|_| ())
                .map_err(|e| CommandError::new("handref_open_card_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_open_studio(
        &mut self,
        subject: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let subj = if subject.trim().is_empty() {
                None
            } else {
                Some(subject.as_str())
            };
            core.open_handref_studio(subj)
                .map_err(|e| CommandError::new("handref_open_studio_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_open_card(
        &mut self,
        subject: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let subj = if subject.trim().is_empty() {
                None
            } else {
                Some(subject.as_str())
            };
            core.open_handref_floating_card(subj)
                .map(|_| ())
                .map_err(|e| CommandError::new("handref_open_card_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_select_torso_joint(
        &mut self,
        joint_index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_select_torso_joint(joint_index);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_torso_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_torso_dof(index, value_deg)
                .map_err(|e| CommandError::new("handref_set_torso_dof_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_card_cycle_shading(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_card_cycle_shading(&card_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("handref_card_cycle_shading_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_card_open_studio(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_card_open_studio(&card_id)
                .map_err(|e| CommandError::new("handref_card_open_studio_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_card_bake_to_canvas(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.handref_card_bake_to_canvas(&card_id)
                .map_err(|e| CommandError::new("handref_card_bake_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_set_subject(
        &mut self,
        subject: HandRefSubject,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_subject(subject);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_viewport_tool(
        &mut self,
        tool: HandRefViewportTool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_viewport_tool(tool);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_camera_view_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_camera_view_preset(&preset_id);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_camera_fov(
        &mut self,
        fov_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_camera_fov(fov_deg);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_hands_mode(
        &mut self,
        mode: HandRefHandsMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_hands_mode(mode);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_single_side(
        &mut self,
        side: HandRefHandSide,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_single_side(side);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_edit_side(
        &mut self,
        side: HandRefHandSide,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_edit_side(side);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_hand_style(
        &mut self,
        style: HandRefHandStyle,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_hand_style(style);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_boniness(
        &mut self,
        boniness: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_boniness(boniness);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_apply_hand_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_apply_hand_preset(&preset_id)
                .map_err(|e| CommandError::new("handref_hand_preset_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_set_hand_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_hand_dof(index, value_deg)
                .map_err(|e| CommandError::new("handref_hand_dof_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_reset_hand_pose(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_reset_hand_pose();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_mirror_hand_pose(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_mirror_hand_pose();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_refresh_models(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_refresh_models();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_download_task_model(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_download_task_model()
                .map_err(|e| CommandError::new("handref_download_model_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_open_models_dir(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_open_models_dir()
                .map_err(|e| CommandError::new("handref_open_models_dir_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_import_model_file(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_import_model_file(&path)
                .map_err(|e| CommandError::new("handref_import_model_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_fit_photo_path(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_fit_photo_path(&path)
                .map_err(|e| CommandError::new("handref_fit_photo_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_fit_photo_clipboard(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_fit_photo_clipboard()
                .map_err(|e| CommandError::new("handref_fit_clipboard_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_set_upper_figure(
        &mut self,
        figure: HandRefUpperFigure,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_upper_figure(figure);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_garment_kind(
        &mut self,
        kind: HandRefGarmentKind,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_garment_kind(kind);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_shirt_options(
        &mut self,
        fit: HandRefShirtFit,
        sleeve: HandRefShirtSleeve,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shirt_options(fit, sleeve);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_toggle_shirt_button(
        &mut self,
        index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_toggle_shirt_button(index)
                .map_err(|e| CommandError::new("handref_toggle_button_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_set_shirt_unbuttoned_mask(
        &mut self,
        mask: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shirt_unbuttoned_mask(mask);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_pleated_length(
        &mut self,
        length_cm: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_pleated_length(length_cm);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_fabric_tuning(
        &mut self,
        stiffness: f64,
        sharpness: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_fabric_tuning(stiffness, sharpness);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_fabric_stiffness_log2(
        &mut self,
        log2_val: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_fabric_stiffness_log2(log2_val);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_wind(
        &mut self,
        speed: f64,
        azimuth_deg: f64,
        held: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_wind(speed, azimuth_deg, held);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_apply_torso_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_apply_torso_preset(&preset_id)
                .map_err(|e| CommandError::new("handref_torso_preset_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_redrape_cloth(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_redrape_cloth();
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_cloth_sim_running(
        &mut self,
        running: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_cloth_sim_running(running);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_step_cloth(
        &mut self,
        frames: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_step_cloth(frames);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_save_cloth_archive(
        &mut self,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_save_cloth_archive(&name)
                .map_err(|e| CommandError::new("handref_save_archive_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_load_cloth_archive(
        &mut self,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_load_cloth_archive(&name)
                .map_err(|e| CommandError::new("handref_load_archive_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_delete_cloth_archive(
        &mut self,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_delete_cloth_archive(&name)
                .map_err(|e| CommandError::new("handref_delete_archive_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_set_shading_mode(
        &mut self,
        mode: HandRefShadingMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shading_mode(mode);
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_host3d_handref_set_shading_params(
        &mut self,
        skin_tone_index: i64,
        bg_index: i64,
        notan_threshold: f64,
        toon_steps: i64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_shading_params(
                skin_tone_index,
                bg_index,
                notan_threshold,
                toon_steps,
                line_width,
                line_threshold_deg,
                line_shade,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_apply_light_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_apply_light_preset(&preset_id)
                .map_err(|e| CommandError::new("handref_light_preset_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_set_light_params(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
        intensity: f64,
        ambient: f64,
        rim: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_light_params(azimuth_deg, elevation_deg, intensity, ambient, rim);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_set_bake_options(
        &mut self,
        resolution: HandRefBakeResolution,
        include_bg: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_set_bake_options(resolution, include_bg);
            Ok(())
        })
    }

    pub(super) fn cmd_host3d_handref_bake_to_canvas(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.handref_bake_to_canvas()
                .map_err(|e| CommandError::new("handref_bake_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_add_as_reference(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_add_as_reference()
                .map_err(|e| CommandError::new("handref_add_reference_failed", e))
        })
    }

    pub(super) fn cmd_host3d_handref_export_png(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.handref_export_png(&path)
                .map_err(|e| CommandError::new("handref_export_png_failed", e))
        })
    }
}
