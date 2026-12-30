//! Scene3D layer camera, shading, paint sublayers, face mixer, attachments, and LT conversion handlers.

use bern::CommandError;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Universal 3D Layer & Full-Brush 3D Projection Painting
    // =========================================================================

    pub(super) fn cmd_import_glb_as_3d_layer(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.import_glb_as_3d_layer(&path)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_import_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_insert_layer_from_plugin(
        &mut self,
        plugin_id: String,
        asset_rel_path: String,
        meta_rel_path: String,
        layer_name: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_insert_layer_from_plugin(
                &plugin_id,
                &asset_rel_path,
                &meta_rel_path,
                &layer_name,
            )
            .map(|_| ())
            .map_err(|e| CommandError::new("scene3d_plugin_insert_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_switch_plugin_model(
        &mut self,
        asset_rel_path: String,
        meta_rel_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_switch_plugin_model(&asset_rel_path, &meta_rel_path)
                .map_err(|e| CommandError::new("scene3d_switch_model_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_orbit_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_orbit_mode(enabled);
            Ok(())
        })
    }

    pub(super) fn cmd_scene3d_toggle_panel_expanded(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_toggle_panel_expanded();
            Ok(())
        })
    }

    pub(super) fn cmd_scene3d_apply_camera_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_apply_camera_preset(&preset_id)
                .map_err(|e| CommandError::new("scene3d_camera_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_scene3d_preview_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_preview_camera(
                yaw_deg, pitch_deg, roll_deg, fov_deg, distance, pan_x, pan_y,
            )
            .map_err(|e| CommandError::new("scene3d_camera_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_scene3d_commit_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_commit_camera(
                yaw_deg, pitch_deg, roll_deg, fov_deg, distance, pan_x, pan_y,
            )
            .map_err(|e| CommandError::new("scene3d_camera_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_shading_mode(&mut self, mode: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shading_mode(mode)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_light_preset(&mut self, preset: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_light_preset(preset)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_light_angles(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_light_angles(azimuth_deg, elevation_deg)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_outline(
        &mut self,
        enabled: bool,
        width: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_outline(enabled, width)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_base_texture(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_base_texture(enabled)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_shading(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shading(enabled)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_view_morph(
        &mut self,
        enabled: bool,
        strength: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_view_morph(enabled, strength)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_guide(
        &mut self,
        mode: i64,
        opacity: f64,
        above_paint: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_guide(mode, opacity, above_paint)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_symmetry_x(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_symmetry_x(enabled)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_sync_perspective_guide(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_sync_perspective_guide()
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_perspective_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_rasterize_layer(
        &mut self,
        layer_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_rasterize_layer(&layer_id)
                .map_err(|e| CommandError::new("scene3d_rasterize_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_add_paint_sublayer(
        &mut self,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_add_paint_sublayer(&name)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_select_paint_sublayer(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_select_paint_sublayer(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_toggle_paint_sublayer_visible(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_toggle_paint_sublayer_visible(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_paint_sublayer_opacity(
        &mut self,
        sublayer_id: String,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_paint_sublayer_opacity(&sublayer_id, opacity)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_rename_paint_sublayer(
        &mut self,
        sublayer_id: String,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_rename_paint_sublayer(&sublayer_id, &name)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_clear_paint_sublayer(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_clear_paint_sublayer(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_delete_paint_sublayer(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_delete_paint_sublayer(&sublayer_id)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_export_paint_sublayer_png(
        &mut self,
        sublayer_id: String,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_export_paint_sublayer_png(&sublayer_id, &path)
                .map_err(|e| CommandError::new("scene3d_export_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_import_paint_sublayer_png(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_import_paint_sublayer_png(&path)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_import_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_paint_sublayer_locked(
        &mut self,
        sublayer_id: String,
        locked: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_paint_sublayer_locked(&sublayer_id, locked)
                .map_err(|e| CommandError::new("scene3d_sublayer_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_scene3d_set_face_mixer(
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
        self.with_core(true, |core| {
            core.scene3d_set_face_mixer(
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
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_apply_style_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_apply_style_preset(&preset_id)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_reset_face_mixer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_reset_face_mixer()
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_select_feature_part(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_select_feature_part(&part, &side);
            Ok(())
        })
    }

    pub(super) fn cmd_scene3d_set_facial_feature(
        &mut self,
        part: String,
        side: String,
        param: String,
        value: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_facial_feature(&part, &side, &param, value, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_reset_facial_feature(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_reset_facial_feature(&part, &side)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_head_scale_xyz(
        &mut self,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_head_scale_xyz(sx, sy, sz, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_head_direction(
        &mut self,
        tilt: f64,
        angle: f64,
        side_tilt: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_head_direction(tilt, angle, side_tilt, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_shading_mode_name(
        &mut self,
        mode: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shading_mode_name(&mode)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_scene3d_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_stylized_params(
                notan_threshold,
                line_width,
                line_threshold_deg,
                line_shade,
                toon_steps,
                commit,
            )
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_manga_perspective(
        &mut self,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_manga_perspective(strength, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_key_light(
        &mut self,
        enabled: bool,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_key_light(enabled, &color_hex, intensity, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_fill_light(
        &mut self,
        enabled: bool,
        azimuth_deg: f64,
        elevation_deg: f64,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_fill_light(
                enabled,
                azimuth_deg,
                elevation_deg,
                &color_hex,
                intensity,
                commit,
            )
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_shadows(
        &mut self,
        enabled: bool,
        softness: f64,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_shadows(enabled, softness, strength, commit)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_scene3d_set_material(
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
        self.with_core(true, |core| {
            core.scene3d_set_material(
                &base_color_hex,
                opacity,
                roughness,
                metallic,
                &glow_color_hex,
                glow_strength,
                ao_strength,
                normal_strength,
                commit,
            )
            .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_guide_options(
        &mut self,
        show_center_line: bool,
        show_plane_break: bool,
        show_neck_planes: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_guide_options(show_center_line, show_plane_break, show_neck_planes)
                .map_err(|e| CommandError::new("scene3d_param_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_save_template(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_save_template(&name)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_template_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_list_templates(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.scene3d_list_templates();
            Ok(())
        })
    }

    pub(super) fn cmd_scene3d_load_template(
        &mut self,
        template_id: String,
        insert_as_new_layer: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_load_template(&template_id, insert_as_new_layer)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_template_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_delete_template(
        &mut self,
        template_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_delete_template(&template_id)
                .map_err(|e| CommandError::new("scene3d_template_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_quad_view_open(
        &mut self,
        open: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_quad_view_open(open)
                .map_err(|e| CommandError::new("scene3d_quad_view_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_refresh_quad_view(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_refresh_quad_view()
                .map_err(|e| CommandError::new("scene3d_quad_view_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_quad_view_orbit(
        &mut self,
        pane: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_quad_view_orbit(&pane, dx, dy)
                .map_err(|e| CommandError::new("scene3d_quad_view_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_gizmo_mode(&mut self, mode: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.scene3d_set_gizmo_mode(&mode);
            Ok(())
        })
    }

    pub(super) fn cmd_scene3d_attach_body_figure(
        &mut self,
        hide_figure_head: bool,
        custom_glb_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_attach_body_figure(hide_figure_head, &custom_glb_path)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_detach_body_figure(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_detach_body_figure()
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_show_parent_figure_head(
        &mut self,
        show: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_show_parent_figure_head(show)
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_add_attachment_glb(
        &mut self,
        path: String,
        name: String,
        anchor: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_add_attachment_glb(&path, &name, &anchor)
                .map(|_| ())
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_scene3d_update_attachment_transform(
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
        self.with_core(true, |core| {
            core.scene3d_update_attachment_transform(
                &node_id, tx, ty, tz, rx, ry, rz, sx, sy, sz, commit,
            )
            .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_set_attachment_visible(
        &mut self,
        node_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_set_attachment_visible(&node_id, visible)
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    pub(super) fn cmd_scene3d_remove_attachment(
        &mut self,
        node_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.scene3d_remove_attachment(&node_id)
                .map_err(|e| CommandError::new("scene3d_graph_failed", e))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_scene3d_convert_lt(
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
        self.with_core(true, |core| {
            core.scene3d_convert_lt(
                edge_threshold,
                normal_threshold,
                line_width,
                extract_vector_lines,
                extract_tone,
                tone_levels,
                tone_lpi,
                tone_angle_deg,
                &tone_dot_style,
            )
            .map(|_| ())
            .map_err(|e| CommandError::new("scene3d_lt_failed", e))
        })
    }
}
