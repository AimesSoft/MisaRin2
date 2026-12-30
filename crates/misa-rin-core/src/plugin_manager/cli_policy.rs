/// Map a plugin's manifest permissions onto a strict `bern::script::CliPolicy` allowlist.
pub fn build_plugin_cli_policy(plugin_id: &str, permissions: &[String]) -> bern::script::CliPolicy {
    let mut policy = bern::script::CliPolicy::deny_all()
        .with_timeout_ms(30_000)
        .with_label(plugin_id);

    // Allow reading lightweight app state & plugin lifecycle readbacks.
    policy = policy.allow("state");

    for perm in permissions {
        match perm.trim() {
            "host3d" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_bedrock_card",
                    "misarin.host3d_bedrock_card_refresh_texture",
                    "misarin.host3d_bedrock_card_reset_camera",
                    "misarin.host3d_bedrock_card_toggle_six_view",
                    "misarin.host3d_bedrock_card_open_actions",
                    "misarin.host3d_bedrock_actions_set_filter",
                    "misarin.host3d_bedrock_actions_select",
                    "misarin.host3d_bedrock_card_open_bake",
                    "misarin.host3d_bedrock_bake_step_time",
                    "misarin.host3d_bedrock_bake_insert_to_canvas",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                    "misarin.select_bedrock_model",
                    "misarin.import_bedrock_model_json",
                    "misarin.select_bedrock_animation",
                    "misarin.set_bedrock_playback",
                    "misarin.step_bedrock_animation",
                    "misarin.set_bedrock_camera",
                    "misarin.set_bedrock_view_mode",
                    "misarin.update_bedrock_bake_options",
                    "misarin.set_bedrock_bake_params",
                    "misarin.render_bedrock_bake_preview",
                    "misarin.export_bedrock_bake_png",
                    "misarin.apply_bedrock_bake_atmosphere",
                    "misarin.set_bedrock_bake_studio_params",
                ]);
            }
            "host3d.text" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_cube3d_modal",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                    "misarin.cube3d_add_object",
                    "misarin.cube3d_remove_object",
                    "misarin.cube3d_select_object",
                    "misarin.cube3d_update_object",
                    "misarin.cube3d_update_material_face",
                    "misarin.cube3d_set_active_text_font",
                    "misarin.cube3d_set_active_geometry",
                    "misarin.cube3d_set_active_transform",
                    "misarin.cube3d_select_material_face",
                    "misarin.cube3d_set_active_face_material",
                    "misarin.cube3d_set_active_face_texture_uv",
                    "misarin.cube3d_set_active_face_texture_path",
                    "misarin.cube3d_apply_material_preset",
                    "misarin.cube3d_set_camera",
                    "misarin.cube3d_set_export_flags",
                    "misarin.cube3d_set_output_size",
                    "misarin.cube3d_set_fov",
                    "misarin.cube3d_set_export_format",
                    "misarin.cube3d_convert_ttf_font",
                    "misarin.cube3d_render_preview",
                    "misarin.cube3d_insert_to_canvas_layer",
                    "misarin.cube3d_export_file",
                    "misarin.cube3d_export_workspace_json",
                    "misarin.cube3d_import_workspace_json",
                    "misarin.cube3d_export_material_json",
                    "misarin.cube3d_import_material_json",
                ]);
            }
            "host3d.anime_pose" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_anime_pose_card",
                    "misarin.host3d_open_anime_pose_studio",
                    "misarin.host3d_anime_pose_card_open_studio",
                    "misarin.host3d_anime_pose_card_next_pose",
                    "misarin.host3d_anime_pose_card_reset_camera",
                    "misarin.host3d_anime_pose_set_pose",
                    "misarin.host3d_anime_pose_set_hand_preset",
                    "misarin.host3d_anime_pose_set_hand_fingers",
                    "misarin.host3d_anime_pose_set_bust_preset",
                    "misarin.host3d_anime_pose_set_bust_params",
                    "misarin.host3d_anime_pose_set_body_morph",
                    "misarin.host3d_anime_pose_reset_body_shape",
                    "misarin.host3d_anime_pose_set_camera_preset",
                    "misarin.host3d_anime_pose_set_lighting_preset",
                    "misarin.host3d_anime_pose_set_render_mode",
                    "misarin.host3d_anime_pose_set_stylized_params",
                    "misarin.host3d_anime_pose_set_studio_params",
                    "misarin.host3d_anime_pose_set_display_flags",
                    "misarin.host3d_anime_pose_set_bake_options",
                    "misarin.host3d_anime_pose_bake_insert_to_canvas",
                    "misarin.host3d_anime_pose_export_png",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                ]);
            }
            "host3d.handref" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_handref_studio",
                    "misarin.host3d_open_handref_card",
                    "misarin.host3d_handref_open_studio",
                    "misarin.host3d_handref_open_card",
                    "misarin.host3d_handref_select_torso_joint",
                    "misarin.host3d_handref_set_torso_dof",
                    "misarin.host3d_handref_card_cycle_shading",
                    "misarin.host3d_handref_card_open_studio",
                    "misarin.host3d_handref_card_bake_to_canvas",
                    "misarin.host3d_handref_set_subject",
                    "misarin.host3d_handref_set_viewport_tool",
                    "misarin.host3d_handref_set_camera_view_preset",
                    "misarin.host3d_handref_set_camera_fov",
                    "misarin.host3d_handref_set_hands_mode",
                    "misarin.host3d_handref_set_single_side",
                    "misarin.host3d_handref_set_edit_side",
                    "misarin.host3d_handref_set_hand_style",
                    "misarin.host3d_handref_set_boniness",
                    "misarin.host3d_handref_apply_hand_preset",
                    "misarin.host3d_handref_set_hand_dof",
                    "misarin.host3d_handref_reset_hand_pose",
                    "misarin.host3d_handref_mirror_hand_pose",
                    "misarin.host3d_handref_refresh_models",
                    "misarin.host3d_handref_download_task_model",
                    "misarin.host3d_handref_open_models_dir",
                    "misarin.host3d_handref_import_model_file",
                    "misarin.host3d_handref_fit_photo_path",
                    "misarin.host3d_handref_fit_photo_clipboard",
                    "misarin.host3d_handref_set_upper_figure",
                    "misarin.host3d_handref_set_garment_kind",
                    "misarin.host3d_handref_set_shirt_options",
                    "misarin.host3d_handref_toggle_shirt_button",
                    "misarin.host3d_handref_set_shirt_unbuttoned_mask",
                    "misarin.host3d_handref_set_pleated_length",
                    "misarin.host3d_handref_set_fabric_tuning",
                    "misarin.host3d_handref_set_fabric_stiffness_log2",
                    "misarin.host3d_handref_set_wind",
                    "misarin.host3d_handref_apply_torso_preset",
                    "misarin.host3d_handref_redrape_cloth",
                    "misarin.host3d_handref_set_cloth_sim_running",
                    "misarin.host3d_handref_step_cloth",
                    "misarin.host3d_handref_save_cloth_archive",
                    "misarin.host3d_handref_load_cloth_archive",
                    "misarin.host3d_handref_delete_cloth_archive",
                    "misarin.host3d_handref_set_shading_mode",
                    "misarin.host3d_handref_set_shading_params",
                    "misarin.host3d_handref_apply_light_preset",
                    "misarin.host3d_handref_set_light_params",
                    "misarin.host3d_handref_set_bake_options",
                    "misarin.host3d_handref_bake_to_canvas",
                    "misarin.host3d_handref_add_as_reference",
                    "misarin.host3d_handref_export_png",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                ]);
            }
            "ui.floating_card" => {
                policy = policy.allow_many([
                    "misarin.plugin_open_floating_card",
                    "misarin.plugin_update_floating_card",
                    "misarin.plugin_close_floating_card",
                    "misarin.plugin_focus_floating_card",
                    "misarin.plugin_move_floating_card",
                    "misarin.plugin_set_floating_card_zoom",
                ]);
            }
            "ui.modal" => {
                policy = policy.allow_many([
                    "misarin.plugin_open_modal",
                    "misarin.plugin_modal_set_field",
                    "misarin.plugin_modal_action",
                    "misarin.open_dialog",
                    "misarin.close_dialog",
                ]);
            }
            "canvas.scene3d" => {
                policy = policy.allow("misarin.scene3d_insert_layer_from_plugin");
            }
            "canvas.read_texture" => {
                policy = policy.allow("misarin.host3d_bedrock_card_refresh_texture");
            }
            "canvas.insert_layer" => {
                policy = policy.allow_many([
                    "misarin.host3d_bedrock_bake_insert_to_canvas",
                    "misarin.host3d_anime_pose_bake_insert_to_canvas",
                    "misarin.host3d_handref_bake_to_canvas",
                    "misarin.host3d_handref_card_bake_to_canvas",
                    "misarin.host3d_handref_add_as_reference",
                    "misarin.cube3d_insert_to_canvas_layer",
                    "misarin.add_layer",
                    "misarin.import_clipboard_image",
                ]);
            }
            "file.pick" | "file.save" => {
                policy = policy.allow_many([
                    "misarin.import_bedrock_model_json",
                    "misarin.host3d_anime_pose_export_png",
                    "misarin.host3d_handref_export_png",
                    "misarin.host3d_handref_import_model_file",
                    "misarin.host3d_handref_fit_photo_path",
                    "misarin.host3d_handref_open_models_dir",
                    "misarin.export_bedrock_bake_png",
                    "misarin.cube3d_export_file",
                    "misarin.cube3d_export_workspace_json",
                    "misarin.cube3d_import_workspace_json",
                    "misarin.cube3d_export_material_json",
                    "misarin.cube3d_import_material_json",
                    "misarin.cube3d_convert_ttf_font",
                    "misarin.cube3d_set_active_face_texture_path",
                ]);
            }
            other => {
                // Allow explicit `misarin.*` command permissions declared by third-party plugins.
                if other.starts_with("misarin.") {
                    policy = policy.allow(other);
                }
            }
        }
    }

    policy
}

