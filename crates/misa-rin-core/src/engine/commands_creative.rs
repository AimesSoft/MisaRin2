//! CreativeCommands forwarding router.

use bern::CommandError;
use misa_rin_protocol::misarin::{
    self, AnimePoseBakeResolution, AnimePoseCameraPreset, AnimePoseLightingPreset,
    AnimePoseRenderMode, BedrockModelKind, CubeExportFormat, HandRefBakeResolution,
    HandRefGarmentKind, HandRefHandSide, HandRefHandStyle, HandRefHandsMode, HandRefShadingMode,
    HandRefShirtFit, HandRefShirtSleeve, HandRefSubject, HandRefUpperFigure, HandRefViewportTool,
    PencilAction,
};

use super::MisaRinEngine;

impl misarin::CreativeCommands for MisaRinEngine {
    // =========================================================================
    // Host 3D High-Performance Primitives
    // =========================================================================
    fn host3d_open_bedrock_card(
        &mut self,
        model_kind: BedrockModelKind,
        import_json_path: String,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_open_bedrock_card(model_kind, import_json_path)
    }

    fn host3d_bedrock_card_refresh_texture(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_card_refresh_texture(card_id)
    }

    fn host3d_bedrock_card_reset_camera(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_card_reset_camera(card_id)
    }

    fn host3d_bedrock_card_toggle_six_view(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_card_toggle_six_view(card_id)
    }

    fn host3d_bedrock_card_open_actions(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_card_open_actions(card_id)
    }

    fn host3d_bedrock_actions_set_filter(
        &mut self,
        search: String,
        category: String,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_actions_set_filter(search, category)
    }

    fn host3d_bedrock_actions_select(
        &mut self,
        animation_name: String,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_actions_select(animation_name)
    }

    fn host3d_bedrock_card_open_bake(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_card_open_bake(card_id)
    }

    fn host3d_bedrock_bake_step_time(&mut self, delta_sec: f64) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_bake_step_time(delta_sec)
    }

    fn host3d_bedrock_bake_insert_to_canvas(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_bedrock_bake_insert_to_canvas()
    }

    fn host3d_viewport_orbit(
        &mut self,
        viewport_id: String,
        dyaw_deg: f64,
        dpitch_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_viewport_orbit(viewport_id, dyaw_deg, dpitch_deg)
    }

    fn host3d_viewport_pan(
        &mut self,
        viewport_id: String,
        dx_norm: f64,
        dy_norm: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_viewport_pan(viewport_id, dx_norm, dy_norm)
    }

    fn host3d_viewport_roll(
        &mut self,
        viewport_id: String,
        droll_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_viewport_roll(viewport_id, droll_deg)
    }

    fn host3d_viewport_zoom(
        &mut self,
        viewport_id: String,
        factor: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_viewport_zoom(viewport_id, factor)
    }

    fn host3d_viewport_reset(&mut self, viewport_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_viewport_reset(viewport_id)
    }

    fn host3d_open_cube3d_modal(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_open_cube3d_modal()
    }

    fn cube3d_set_output_size(&mut self, width: i64, height: i64) -> Result<(), CommandError> {
        self.cmd_cube3d_set_output_size(width, height)
    }

    fn cube3d_set_fov(&mut self, fov_deg: f64) -> Result<(), CommandError> {
        self.cmd_cube3d_set_fov(fov_deg)
    }

    fn cube3d_set_export_format(&mut self, format: CubeExportFormat) -> Result<(), CommandError> {
        self.cmd_cube3d_set_export_format(format)
    }

    fn cube3d_set_active_face_texture_path(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_cube3d_set_active_face_texture_path(path)
    }

    fn host3d_open_anime_pose_card(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_open_anime_pose_card()
    }

    fn host3d_open_anime_pose_studio(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_open_anime_pose_studio()
    }

    fn host3d_anime_pose_card_open_studio(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_card_open_studio(card_id)
    }

    fn host3d_anime_pose_card_next_pose(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_card_next_pose(card_id)
    }

    fn host3d_anime_pose_card_reset_camera(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_card_reset_camera(card_id)
    }

    fn host3d_anime_pose_set_pose(&mut self, pose_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_pose(pose_id)
    }

    fn host3d_anime_pose_set_hand_preset(
        &mut self,
        side: String,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_hand_preset(side, preset_id)
    }

    fn host3d_anime_pose_set_hand_fingers(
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
        self.cmd_host3d_anime_pose_set_hand_fingers(
            side,
            thumb_curl,
            index_curl,
            middle_curl,
            ring_curl,
            pinky_curl,
            spread,
            thumb_oppose,
        )
    }

    fn host3d_anime_pose_set_bust_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_bust_preset(preset_id)
    }

    fn host3d_anime_pose_set_bust_params(
        &mut self,
        bust_size: f64,
        bust_gravity: f64,
        bust_cleavage: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_bust_params(bust_size, bust_gravity, bust_cleavage)
    }

    fn host3d_anime_pose_set_body_morph(
        &mut self,
        morph_id: String,
        value: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_body_morph(morph_id, value)
    }

    fn host3d_anime_pose_reset_body_shape(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_reset_body_shape()
    }

    fn host3d_anime_pose_set_camera_preset(
        &mut self,
        preset: AnimePoseCameraPreset,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_camera_preset(preset)
    }

    fn host3d_anime_pose_set_lighting_preset(
        &mut self,
        preset: AnimePoseLightingPreset,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_lighting_preset(preset)
    }

    fn host3d_anime_pose_set_render_mode(
        &mut self,
        mode: AnimePoseRenderMode,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_render_mode(mode)
    }

    fn host3d_anime_pose_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_stylized_params(
            notan_threshold,
            line_width,
            line_threshold_deg,
            line_shade,
            toon_steps,
        )
    }

    fn host3d_anime_pose_set_studio_params(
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
        self.cmd_host3d_anime_pose_set_studio_params(
            sun_time_hours,
            sun_azimuth_offset_deg,
            light_azimuth_deg,
            light_elevation_deg,
            follow_camera_light,
            ambient_strength,
            rim_strength,
            cel_threshold,
            fov_deg,
        )
    }

    fn host3d_anime_pose_set_display_flags(
        &mut self,
        anime_correct_enabled: bool,
        anime_correct_strength: f64,
        show_outline: bool,
        outline_width: f64,
        show_face_guides: bool,
        show_body_guides: bool,
        show_texture: bool,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_display_flags(
            anime_correct_enabled,
            anime_correct_strength,
            show_outline,
            outline_width,
            show_face_guides,
            show_body_guides,
            show_texture,
        )
    }

    fn host3d_anime_pose_set_bake_options(
        &mut self,
        transparent_bg: bool,
        resolution: AnimePoseBakeResolution,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_bake_options(transparent_bg, resolution)
    }

    fn host3d_anime_pose_bake_insert_to_canvas(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_bake_insert_to_canvas()
    }

    fn host3d_anime_pose_export_png(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_export_png(path)
    }

    fn host3d_anime_pose_set_gizmo_options(
        &mut self,
        show_gizmo: bool,
        pin_feet: bool,
        symmetry_mode: bool,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_gizmo_options(show_gizmo, pin_feet, symmetry_mode)
    }

    fn host3d_anime_pose_set_camera_pan_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_camera_pan_mode(enabled)
    }

    fn host3d_anime_pose_set_camera_roll(&mut self, roll_deg: f64) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_camera_roll(roll_deg)
    }

    fn host3d_anime_pose_select_bone(&mut self, bone_index: i64) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_select_bone(bone_index)
    }

    fn host3d_anime_pose_set_selected_bone_axis(
        &mut self,
        axis: i64,
        deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_selected_bone_axis(axis, deg)
    }

    fn host3d_anime_pose_set_selected_limb_pole(
        &mut self,
        pole_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_selected_limb_pole(pole_deg)
    }

    fn host3d_anime_pose_undo(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_undo()
    }

    fn host3d_anime_pose_redo(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_redo()
    }

    fn host3d_anime_pose_look_at_camera(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_look_at_camera()
    }

    fn host3d_anime_pose_flip_horizontal(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_flip_horizontal()
    }

    fn host3d_anime_pose_mirror_side(&mut self, left_to_right: bool) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_mirror_side(left_to_right)
    }

    fn host3d_anime_pose_reset_part(&mut self, part: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_reset_part(part)
    }

    fn host3d_anime_pose_set_macro_contrapposto(&mut self, val: f64) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_macro_contrapposto(val)
    }

    fn host3d_anime_pose_set_macro_torso_arch(&mut self, val: f64) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_macro_torso_arch(val)
    }

    fn host3d_anime_pose_save_custom_pose(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_save_custom_pose(name)
    }

    fn host3d_anime_pose_apply_custom_pose(&mut self, id: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_apply_custom_pose(id)
    }

    fn host3d_anime_pose_delete_custom_pose(&mut self, id: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_delete_custom_pose(id)
    }

    fn host3d_anime_pose_download_pose_model(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_download_pose_model()
    }

    fn host3d_anime_pose_import_pose_model(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_import_pose_model(path)
    }

    fn host3d_anime_pose_fit_photo_path(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_fit_photo_path(path)
    }

    fn host3d_anime_pose_fit_photo_clipboard(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_fit_photo_clipboard()
    }

    fn host3d_anime_pose_set_photo_options(
        &mut self,
        align_camera: bool,
        show_ref_overlay: bool,
        ref_overlay_opacity: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_set_photo_options(
            align_camera,
            show_ref_overlay,
            ref_overlay_opacity,
        )
    }

    fn host3d_anime_pose_clear_ref_image(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_clear_ref_image()
    }

    fn host3d_anime_pose_apply_to_scene3d(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_anime_pose_apply_to_scene3d()
    }

    // =========================================================================
    // =========================================================================
    fn host3d_open_handref_studio(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_open_handref_studio()
    }

    fn host3d_open_handref_card(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_open_handref_card()
    }

    fn host3d_handref_open_studio(&mut self, subject: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_open_studio(subject)
    }

    fn host3d_handref_open_card(&mut self, subject: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_open_card(subject)
    }

    fn host3d_handref_select_torso_joint(&mut self, joint_index: i64) -> Result<(), CommandError> {
        self.cmd_host3d_handref_select_torso_joint(joint_index)
    }

    fn host3d_handref_set_torso_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_torso_dof(index, value_deg)
    }

    fn host3d_handref_card_cycle_shading(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_card_cycle_shading(card_id)
    }

    fn host3d_handref_card_open_studio(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_card_open_studio(card_id)
    }

    fn host3d_handref_card_bake_to_canvas(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_card_bake_to_canvas(card_id)
    }

    fn host3d_handref_set_subject(&mut self, subject: HandRefSubject) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_subject(subject)
    }

    fn host3d_handref_set_viewport_tool(
        &mut self,
        tool: HandRefViewportTool,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_viewport_tool(tool)
    }

    fn host3d_handref_set_camera_view_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_camera_view_preset(preset_id)
    }

    fn host3d_handref_set_camera_fov(&mut self, fov_deg: f64) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_camera_fov(fov_deg)
    }

    fn host3d_handref_set_hands_mode(
        &mut self,
        mode: HandRefHandsMode,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_hands_mode(mode)
    }

    fn host3d_handref_set_single_side(
        &mut self,
        side: HandRefHandSide,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_single_side(side)
    }

    fn host3d_handref_set_edit_side(&mut self, side: HandRefHandSide) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_edit_side(side)
    }

    fn host3d_handref_set_hand_style(
        &mut self,
        style: HandRefHandStyle,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_hand_style(style)
    }

    fn host3d_handref_set_boniness(&mut self, boniness: f64) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_boniness(boniness)
    }

    fn host3d_handref_apply_hand_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_apply_hand_preset(preset_id)
    }

    fn host3d_handref_set_hand_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_hand_dof(index, value_deg)
    }

    fn host3d_handref_reset_hand_pose(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_reset_hand_pose()
    }

    fn host3d_handref_mirror_hand_pose(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_mirror_hand_pose()
    }

    fn host3d_handref_refresh_models(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_refresh_models()
    }

    fn host3d_handref_download_task_model(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_download_task_model()
    }

    fn host3d_handref_open_models_dir(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_open_models_dir()
    }

    fn host3d_handref_import_model_file(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_import_model_file(path)
    }

    fn host3d_handref_fit_photo_path(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_fit_photo_path(path)
    }

    fn host3d_handref_fit_photo_clipboard(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_fit_photo_clipboard()
    }

    fn host3d_handref_set_upper_figure(
        &mut self,
        figure: HandRefUpperFigure,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_upper_figure(figure)
    }

    fn host3d_handref_set_garment_kind(
        &mut self,
        kind: HandRefGarmentKind,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_garment_kind(kind)
    }

    fn host3d_handref_set_shirt_options(
        &mut self,
        fit: HandRefShirtFit,
        sleeve: HandRefShirtSleeve,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_shirt_options(fit, sleeve)
    }

    fn host3d_handref_toggle_shirt_button(&mut self, index: i64) -> Result<(), CommandError> {
        self.cmd_host3d_handref_toggle_shirt_button(index)
    }

    fn host3d_handref_set_shirt_unbuttoned_mask(&mut self, mask: i64) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_shirt_unbuttoned_mask(mask)
    }

    fn host3d_handref_set_pleated_length(&mut self, length_cm: f64) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_pleated_length(length_cm)
    }

    fn host3d_handref_set_fabric_tuning(
        &mut self,
        stiffness: f64,
        sharpness: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_fabric_tuning(stiffness, sharpness)
    }

    fn host3d_handref_set_fabric_stiffness_log2(
        &mut self,
        log2_val: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_fabric_stiffness_log2(log2_val)
    }

    fn host3d_handref_set_wind(
        &mut self,
        speed: f64,
        azimuth_deg: f64,
        held: bool,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_wind(speed, azimuth_deg, held)
    }

    fn host3d_handref_apply_torso_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_apply_torso_preset(preset_id)
    }

    fn host3d_handref_redrape_cloth(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_redrape_cloth()
    }

    fn host3d_handref_set_cloth_sim_running(&mut self, running: bool) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_cloth_sim_running(running)
    }

    fn host3d_handref_step_cloth(&mut self, frames: i64) -> Result<(), CommandError> {
        self.cmd_host3d_handref_step_cloth(frames)
    }

    fn host3d_handref_save_cloth_archive(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_save_cloth_archive(name)
    }

    fn host3d_handref_load_cloth_archive(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_load_cloth_archive(name)
    }

    fn host3d_handref_delete_cloth_archive(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_delete_cloth_archive(name)
    }

    fn host3d_handref_set_shading_mode(
        &mut self,
        mode: HandRefShadingMode,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_shading_mode(mode)
    }

    #[allow(clippy::too_many_arguments)]
    fn host3d_handref_set_shading_params(
        &mut self,
        skin_tone_index: i64,
        bg_index: i64,
        notan_threshold: f64,
        toon_steps: i64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_shading_params(
            skin_tone_index,
            bg_index,
            notan_threshold,
            toon_steps,
            line_width,
            line_threshold_deg,
            line_shade,
        )
    }

    fn host3d_handref_apply_light_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_apply_light_preset(preset_id)
    }

    fn host3d_handref_set_light_params(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
        intensity: f64,
        ambient: f64,
        rim: f64,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_light_params(
            azimuth_deg,
            elevation_deg,
            intensity,
            ambient,
            rim,
        )
    }

    fn host3d_handref_set_bake_options(
        &mut self,
        resolution: HandRefBakeResolution,
        include_bg: bool,
    ) -> Result<(), CommandError> {
        self.cmd_host3d_handref_set_bake_options(resolution, include_bg)
    }

    fn host3d_handref_bake_to_canvas(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_bake_to_canvas()
    }

    fn host3d_handref_add_as_reference(&mut self) -> Result<(), CommandError> {
        self.cmd_host3d_handref_add_as_reference()
    }

    fn host3d_handref_export_png(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_host3d_handref_export_png(path)
    }

    // =========================================================================
    // =========================================================================
    #[allow(clippy::too_many_arguments)]
    fn stylus_pointer_event(
        &mut self,
        kind: String,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        device: String,
        modifiers: i64,
        timestamp_ms: f64,
    ) -> Result<(), CommandError> {
        self.cmd_stylus_pointer_event(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rotation_deg,
            hover_z,
            altitude_deg,
            azimuth_deg,
            device,
            modifiers,
            timestamp_ms,
        )
    }

    fn stylus_simulate_stroke(
        &mut self,
        samples_json: String,
        device: String,
        respect_palm_rejection: bool,
    ) -> Result<(), CommandError> {
        self.cmd_stylus_simulate_stroke(samples_json, device, respect_palm_rejection)
    }

    #[allow(clippy::too_many_arguments)]
    fn stylus_pencil_interaction(
        &mut self,
        interaction: String,
        preferred_action: String,
        x: f64,
        y: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        barrel_rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_stylus_pencil_interaction(
            interaction,
            preferred_action,
            x,
            y,
            hover_z,
            altitude_deg,
            azimuth_deg,
            barrel_rotation_deg,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn canvas_gesture(
        &mut self,
        gesture: String,
        scale: f64,
        rotation_deg: f64,
        dx: f64,
        dy: f64,
        focal_dx: f64,
        focal_dy: f64,
    ) -> Result<(), CommandError> {
        self.cmd_canvas_gesture(gesture, scale, rotation_deg, dx, dy, focal_dx, focal_dy)
    }

    fn set_apple_pencil_prefs(
        &mut self,
        double_tap_action: PencilAction,
        squeeze_action: PencilAction,
        hover_preview_enabled: bool,
        pencil_only_drawing: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_apple_pencil_prefs(
            double_tap_action,
            squeeze_action,
            hover_preview_enabled,
            pencil_only_drawing,
        )
    }

    // =========================================================================
    // =========================================================================
    fn import_glb_as_3d_layer(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_glb_as_3d_layer(path)
    }

    fn scene3d_insert_layer_from_plugin(
        &mut self,
        plugin_id: String,
        asset_rel_path: String,
        meta_rel_path: String,
        layer_name: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_insert_layer_from_plugin(
            plugin_id,
            asset_rel_path,
            meta_rel_path,
            layer_name,
        )
    }

    fn scene3d_switch_plugin_model(
        &mut self,
        asset_rel_path: String,
        meta_rel_path: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_switch_plugin_model(asset_rel_path, meta_rel_path)
    }

    fn scene3d_set_orbit_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_scene3d_set_orbit_mode(enabled)
    }

    fn scene3d_toggle_panel_expanded(&mut self) -> Result<(), CommandError> {
        self.cmd_scene3d_toggle_panel_expanded()
    }

    fn scene3d_apply_camera_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_apply_camera_preset(preset_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_preview_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_preview_camera(
            yaw_deg, pitch_deg, roll_deg, fov_deg, distance, pan_x, pan_y,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_commit_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_commit_camera(
            yaw_deg, pitch_deg, roll_deg, fov_deg, distance, pan_x, pan_y,
        )
    }

    fn scene3d_set_shading_mode(&mut self, mode: i64) -> Result<(), CommandError> {
        self.cmd_scene3d_set_shading_mode(mode)
    }

    fn scene3d_set_light_preset(&mut self, preset: i64) -> Result<(), CommandError> {
        self.cmd_scene3d_set_light_preset(preset)
    }

    fn scene3d_set_light_angles(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_light_angles(azimuth_deg, elevation_deg)
    }

    fn scene3d_set_outline(&mut self, enabled: bool, width: f64) -> Result<(), CommandError> {
        self.cmd_scene3d_set_outline(enabled, width)
    }

    fn scene3d_set_base_texture(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_scene3d_set_base_texture(enabled)
    }

    fn scene3d_set_shading(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_scene3d_set_shading(enabled)
    }

    fn scene3d_set_view_morph(&mut self, enabled: bool, strength: f64) -> Result<(), CommandError> {
        self.cmd_scene3d_set_view_morph(enabled, strength)
    }

    fn scene3d_set_guide(
        &mut self,
        mode: i64,
        opacity: f64,
        above_paint: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_guide(mode, opacity, above_paint)
    }

    fn scene3d_set_symmetry_x(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_scene3d_set_symmetry_x(enabled)
    }

    fn scene3d_sync_perspective_guide(&mut self) -> Result<(), CommandError> {
        self.cmd_scene3d_sync_perspective_guide()
    }

    fn scene3d_rasterize_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_rasterize_layer(layer_id)
    }

    fn scene3d_add_paint_sublayer(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_scene3d_add_paint_sublayer(name)
    }

    fn scene3d_select_paint_sublayer(&mut self, sublayer_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_select_paint_sublayer(sublayer_id)
    }

    fn scene3d_toggle_paint_sublayer_visible(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_toggle_paint_sublayer_visible(sublayer_id)
    }

    fn scene3d_set_paint_sublayer_opacity(
        &mut self,
        sublayer_id: String,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_paint_sublayer_opacity(sublayer_id, opacity)
    }

    fn scene3d_rename_paint_sublayer(
        &mut self,
        sublayer_id: String,
        name: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_rename_paint_sublayer(sublayer_id, name)
    }

    fn scene3d_clear_paint_sublayer(&mut self, sublayer_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_clear_paint_sublayer(sublayer_id)
    }

    fn scene3d_delete_paint_sublayer(&mut self, sublayer_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_delete_paint_sublayer(sublayer_id)
    }

    fn scene3d_export_paint_sublayer_png(
        &mut self,
        sublayer_id: String,
        path: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_export_paint_sublayer_png(sublayer_id, path)
    }

    fn scene3d_import_paint_sublayer_png(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_scene3d_import_paint_sublayer_png(path)
    }

    fn scene3d_set_paint_sublayer_locked(
        &mut self,
        sublayer_id: String,
        locked: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_paint_sublayer_locked(sublayer_id, locked)
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_set_face_mixer(
        &mut self,
        realistic: f64,
        manga_soft: f64,
        manga_hard: f64,
        anime_soft: f64,
        anime_hard: f64,
        toon_soft: f64,
        tough: f64,
        chibi: f64,
        limit_face_mixer: bool,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_face_mixer(
            realistic,
            manga_soft,
            manga_hard,
            anime_soft,
            anime_hard,
            toon_soft,
            tough,
            chibi,
            limit_face_mixer,
            commit,
        )
    }

    fn scene3d_apply_style_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_apply_style_preset(preset_id)
    }

    fn scene3d_reset_face_mixer(&mut self) -> Result<(), CommandError> {
        self.cmd_scene3d_reset_face_mixer()
    }

    fn scene3d_select_feature_part(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_select_feature_part(part, side)
    }

    fn scene3d_set_facial_feature(
        &mut self,
        part: String,
        side: String,
        param: String,
        value: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_facial_feature(part, side, param, value, commit)
    }

    fn scene3d_reset_facial_feature(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_reset_facial_feature(part, side)
    }

    fn scene3d_set_head_scale_xyz(
        &mut self,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_head_scale_xyz(sx, sy, sz, commit)
    }

    fn scene3d_set_head_direction(
        &mut self,
        tilt: f64,
        angle: f64,
        side_tilt: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_head_direction(tilt, angle, side_tilt, commit)
    }

    fn scene3d_set_shading_mode_name(&mut self, mode: String) -> Result<(), CommandError> {
        self.cmd_scene3d_set_shading_mode_name(mode)
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_stylized_params(
            notan_threshold,
            line_width,
            line_threshold_deg,
            line_shade,
            toon_steps,
            commit,
        )
    }

    fn scene3d_set_manga_perspective(
        &mut self,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_manga_perspective(strength, commit)
    }

    fn scene3d_set_key_light(
        &mut self,
        enabled: bool,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_key_light(enabled, color_hex, intensity, commit)
    }

    fn scene3d_set_fill_light(
        &mut self,
        enabled: bool,
        azimuth_deg: f64,
        elevation_deg: f64,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_fill_light(
            enabled,
            azimuth_deg,
            elevation_deg,
            color_hex,
            intensity,
            commit,
        )
    }

    fn scene3d_set_shadows(
        &mut self,
        enabled: bool,
        softness: f64,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_shadows(enabled, softness, strength, commit)
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_set_material(
        &mut self,
        base_color_hex: String,
        opacity: f64,
        roughness: f64,
        metallic: f64,
        glow_color_hex: String,
        glow_strength: f64,
        ao_strength: f64,
        normal_strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_material(
            base_color_hex,
            opacity,
            roughness,
            metallic,
            glow_color_hex,
            glow_strength,
            ao_strength,
            normal_strength,
            commit,
        )
    }

    fn scene3d_set_guide_options(
        &mut self,
        show_center_line: bool,
        show_plane_break: bool,
        show_neck_planes: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_guide_options(show_center_line, show_plane_break, show_neck_planes)
    }

    fn scene3d_save_template(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_scene3d_save_template(name)
    }

    fn scene3d_list_templates(&mut self) -> Result<(), CommandError> {
        self.cmd_scene3d_list_templates()
    }

    fn scene3d_load_template(
        &mut self,
        template_id: String,
        insert_as_new_layer: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_load_template(template_id, insert_as_new_layer)
    }

    fn scene3d_delete_template(&mut self, template_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_delete_template(template_id)
    }

    fn scene3d_set_quad_view_open(&mut self, open: bool) -> Result<(), CommandError> {
        self.cmd_scene3d_set_quad_view_open(open)
    }

    fn scene3d_refresh_quad_view(&mut self) -> Result<(), CommandError> {
        self.cmd_scene3d_refresh_quad_view()
    }

    fn scene3d_quad_view_orbit(
        &mut self,
        pane: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_quad_view_orbit(pane, dx, dy)
    }

    fn scene3d_set_gizmo_mode(&mut self, mode: String) -> Result<(), CommandError> {
        self.cmd_scene3d_set_gizmo_mode(mode)
    }

    fn scene3d_attach_body_figure(
        &mut self,
        hide_figure_head: bool,
        custom_glb_path: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_attach_body_figure(hide_figure_head, custom_glb_path)
    }

    fn scene3d_detach_body_figure(&mut self) -> Result<(), CommandError> {
        self.cmd_scene3d_detach_body_figure()
    }

    fn scene3d_set_show_parent_figure_head(&mut self, show: bool) -> Result<(), CommandError> {
        self.cmd_scene3d_set_show_parent_figure_head(show)
    }

    fn scene3d_add_attachment_glb(
        &mut self,
        path: String,
        name: String,
        anchor: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_add_attachment_glb(path, name, anchor)
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_update_attachment_transform(
        &mut self,
        node_id: String,
        tx: f64,
        ty: f64,
        tz: f64,
        rx: f64,
        ry: f64,
        rz: f64,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_update_attachment_transform(
            node_id, tx, ty, tz, rx, ry, rz, sx, sy, sz, commit,
        )
    }

    fn scene3d_set_attachment_visible(
        &mut self,
        node_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_set_attachment_visible(node_id, visible)
    }

    fn scene3d_remove_attachment(&mut self, node_id: String) -> Result<(), CommandError> {
        self.cmd_scene3d_remove_attachment(node_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn scene3d_convert_lt(
        &mut self,
        edge_threshold: f64,
        normal_threshold: f64,
        line_width: f64,
        extract_vector_lines: bool,
        extract_tone: bool,
        tone_levels: i64,
        tone_lpi: f64,
        tone_angle_deg: f64,
        tone_dot_style: String,
    ) -> Result<(), CommandError> {
        self.cmd_scene3d_convert_lt(
            edge_threshold,
            normal_threshold,
            line_width,
            extract_vector_lines,
            extract_tone,
            tone_levels,
            tone_lpi,
            tone_angle_deg,
            tone_dot_style,
        )
    }

    // =========================================================================
    // =========================================================================
    fn set_timelapse_recording(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_timelapse_recording(enabled)
    }

    fn set_timelapse_record_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.cmd_set_timelapse_record_resolution(resolution)
    }

    fn set_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_timelapse_embed_in_rin(enabled)
    }

    fn clear_timelapse(&mut self) -> Result<(), CommandError> {
        self.cmd_clear_timelapse()
    }

    fn open_timelapse_dialog(&mut self) -> Result<(), CommandError> {
        self.cmd_open_timelapse_dialog()
    }

    fn set_timelapse_duration(
        &mut self,
        preset: misa_rin_protocol::misarin::TimelapseDurationPreset,
    ) -> Result<(), CommandError> {
        self.cmd_set_timelapse_duration(preset)
    }

    fn set_timelapse_export_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.cmd_set_timelapse_export_resolution(resolution)
    }

    fn set_timelapse_aspect_ratio(
        &mut self,
        ratio: misa_rin_protocol::misarin::TimelapseAspectRatio,
    ) -> Result<(), CommandError> {
        self.cmd_set_timelapse_aspect_ratio(ratio)
    }

    fn set_timelapse_filter_undo(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_timelapse_filter_undo(enabled)
    }

    fn set_timelapse_layer_hud(
        &mut self,
        position: misa_rin_protocol::misarin::TimelapseLayerHudPosition,
        layout: misa_rin_protocol::misarin::TimelapseLayerHudLayout,
        scope: misa_rin_protocol::misarin::TimelapseLayerHudScope,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_timelapse_layer_hud(position, layout, scope, opacity)
    }

    fn set_timelapse_action_hud(
        &mut self,
        position: misa_rin_protocol::misarin::TimelapseActionHudPosition,
    ) -> Result<(), CommandError> {
        self.cmd_set_timelapse_action_hud(position)
    }

    fn timelapse_preview_seek(&mut self, progress: f64) -> Result<(), CommandError> {
        self.cmd_timelapse_preview_seek(progress)
    }

    fn timelapse_preview_step(&mut self, delta: i64) -> Result<(), CommandError> {
        self.cmd_timelapse_preview_step(delta)
    }

    fn timelapse_preview_toggle_play(&mut self) -> Result<(), CommandError> {
        self.cmd_timelapse_preview_toggle_play()
    }

    fn timelapse_preview_tick(&mut self) -> Result<(), CommandError> {
        self.cmd_timelapse_preview_tick()
    }

    fn timelapse_preview_cycle_speed(&mut self) -> Result<(), CommandError> {
        self.cmd_timelapse_preview_cycle_speed()
    }

    fn export_timelapse_video(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_export_timelapse_video(path)
    }

    fn export_timelapse_to_photos(&mut self) -> Result<(), CommandError> {
        self.cmd_export_timelapse_to_photos()
    }

    fn set_pref_timelapse_auto_record(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_pref_timelapse_auto_record(enabled)
    }

    fn set_pref_timelapse_default_resolution(
        &mut self,
        resolution: misa_rin_protocol::misarin::TimelapseResolution,
    ) -> Result<(), CommandError> {
        self.cmd_set_pref_timelapse_default_resolution(resolution)
    }

    fn set_pref_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_pref_timelapse_embed_in_rin(enabled)
    }

    fn execute_command_palette_item(&mut self, command_id: String) -> Result<(), CommandError> {
        self.cmd_execute_command_palette_item(command_id)
    }
}
