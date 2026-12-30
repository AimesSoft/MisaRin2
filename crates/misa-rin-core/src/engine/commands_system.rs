//! SystemCommands forwarding router.

use bern::CommandError;
use misa_rin_protocol::misarin::{
    self, ActionLabelColor, ActionPlaybackMode, AppLocale, AppThemeMode, BakeAtmosphere,
    BakeGroundMaterial, BakePreset, BakeQuality, BakeResolution, BatchDestinationKind,
    BatchSourceKind, BedrockBakeState, BedrockModelKind, BedrockViewMode, BitmapExportFormat,
    CanvasFilterMode, CanvasTool, CubeExportFormat, CubeMaterialFace, CubeMaterialMode,
    CubeMaterialSlotState, CubeOverlayKind, CubeTextObjectState, DarkThemeTone, ExitConfirmMode,
    ExportDialogState, ExportModeKind, FilterKind, PreferencesTab, ResampleMode, RuntimeLogLevel,
    ShapeVariant,
};

use super::MisaRinEngine;

impl misarin::SystemCommands for MisaRinEngine {
    // =========================================================================
    // Minecraft Bedrock 3D Reference Model & Offline Bake (100% Non-Blocking Async)
    // =========================================================================
    fn select_bedrock_model(&mut self, kind: BedrockModelKind) -> Result<(), CommandError> {
        self.cmd_select_bedrock_model(kind)
    }

    fn import_bedrock_model_json(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_bedrock_model_json(path)
    }

    fn select_bedrock_animation(&mut self, animation_name: String) -> Result<(), CommandError> {
        self.cmd_select_bedrock_animation(animation_name)
    }

    fn set_bedrock_playback(&mut self, playing: bool, time_sec: f64) -> Result<(), CommandError> {
        self.cmd_set_bedrock_playback(playing, time_sec)
    }

    fn step_bedrock_animation(&mut self, delta_sec: f64) -> Result<(), CommandError> {
        self.cmd_step_bedrock_animation(delta_sec)
    }

    fn set_bedrock_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_bedrock_camera(yaw_deg, pitch_deg, zoom)
    }

    fn set_bedrock_view_mode(&mut self, mode: BedrockViewMode) -> Result<(), CommandError> {
        self.cmd_set_bedrock_view_mode(mode)
    }

    fn update_bedrock_bake_options(&mut self, bake: BedrockBakeState) -> Result<(), CommandError> {
        self.cmd_update_bedrock_bake_options(bake)
    }

    #[allow(clippy::too_many_arguments)]
    fn set_bedrock_bake_params(
        &mut self,
        preset: BakePreset,
        time_hours: f64,
        animate_time: bool,
        show_clouds: bool,
        show_sky: bool,
        show_ground: bool,
        transparent_bg: bool,
        brightness: f64,
        contrast: f64,
        resolution: BakeResolution,
        custom_width: i64,
        custom_height: i64,
    ) -> Result<(), CommandError> {
        self.cmd_set_bedrock_bake_params(
            preset,
            time_hours,
            animate_time,
            show_clouds,
            show_sky,
            show_ground,
            transparent_bg,
            brightness,
            contrast,
            resolution,
            custom_width,
            custom_height,
        )
    }

    fn render_bedrock_bake_preview(&mut self) -> Result<(), CommandError> {
        self.cmd_render_bedrock_bake_preview()
    }

    fn export_bedrock_bake_png(&mut self, output_path: String) -> Result<(), CommandError> {
        self.cmd_export_bedrock_bake_png(output_path)
    }

    fn apply_bedrock_bake_atmosphere(
        &mut self,
        atmosphere: BakeAtmosphere,
    ) -> Result<(), CommandError> {
        self.cmd_apply_bedrock_bake_atmosphere(atmosphere)
    }

    #[allow(clippy::too_many_arguments)]
    fn set_bedrock_bake_studio_params(
        &mut self,
        ground_material: BakeGroundMaterial,
        quality: BakeQuality,
        sun_azimuth_deg: f64,
        cloud_coverage: f64,
        atmosphere_density: f64,
        surface_roughness: f64,
        surface_clearcoat: f64,
        surface_metallic: f64,
        edge_bevel: f64,
        bloom_strength: f64,
        fov_deg: f64,
        dof_aperture: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_bedrock_bake_studio_params(
            ground_material,
            quality,
            sun_azimuth_deg,
            cloud_coverage,
            atmosphere_density,
            surface_roughness,
            surface_clearcoat,
            surface_metallic,
            edge_bevel,
            bloom_strength,
            fov_deg,
            dof_aperture,
        )
    }

    // =========================================================================
    // =========================================================================
    fn cube3d_add_object(&mut self, content: String) -> Result<(), CommandError> {
        self.cmd_cube3d_add_object(content)
    }

    fn cube3d_remove_object(&mut self, object_id: String) -> Result<(), CommandError> {
        self.cmd_cube3d_remove_object(object_id)
    }

    fn cube3d_select_object(&mut self, object_id: String) -> Result<(), CommandError> {
        self.cmd_cube3d_select_object(object_id)
    }

    fn cube3d_update_object(&mut self, object: CubeTextObjectState) -> Result<(), CommandError> {
        self.cmd_cube3d_update_object(object)
    }

    fn cube3d_update_material_face(
        &mut self,
        object_id: String,
        face: CubeMaterialFace,
        slot: CubeMaterialSlotState,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_update_material_face(object_id, face, slot)
    }

    fn cube3d_set_active_text_font(
        &mut self,
        content: String,
        font_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_set_active_text_font(content, font_id)
    }

    fn cube3d_set_active_geometry(
        &mut self,
        size: f64,
        depth: f64,
        outline_width: f64,
        letter_spacing: f64,
        spacing_width: f64,
        overlay: CubeOverlayKind,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_set_active_geometry(
            size,
            depth,
            outline_width,
            letter_spacing,
            spacing_width,
            overlay,
        )
    }

    fn cube3d_set_active_transform(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        rot_x: f64,
        rot_y: f64,
        rot_z: f64,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_set_active_transform(x, y, z, rot_x, rot_y, rot_z)
    }

    fn cube3d_select_material_face(&mut self, face: CubeMaterialFace) -> Result<(), CommandError> {
        self.cmd_cube3d_select_material_face(face)
    }

    #[allow(clippy::too_many_arguments)]
    fn cube3d_set_active_face_material(
        &mut self,
        face: CubeMaterialFace,
        mode: CubeMaterialMode,
        color_hex: String,
        gradient_start_hex: String,
        gradient_end_hex: String,
        repeat: f64,
        offset: f64,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_set_active_face_material(
            face,
            mode,
            color_hex,
            gradient_start_hex,
            gradient_end_hex,
            repeat,
            offset,
        )
    }

    fn cube3d_set_active_face_texture_uv(
        &mut self,
        repeat_x: f64,
        repeat_y: f64,
        offset_x: f64,
        offset_y: f64,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_set_active_face_texture_uv(repeat_x, repeat_y, offset_x, offset_y)
    }

    fn cube3d_apply_material_preset(&mut self, preset_name: String) -> Result<(), CommandError> {
        self.cmd_cube3d_apply_material_preset(preset_name)
    }

    fn cube3d_set_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_set_camera(yaw_deg, pitch_deg, zoom)
    }

    fn cube3d_set_export_flags(
        &mut self,
        transparent_bg: bool,
        ssaa_2x: bool,
        trim_transparent: bool,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_set_export_flags(transparent_bg, ssaa_2x, trim_transparent)
    }

    fn cube3d_convert_ttf_font(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_cube3d_convert_ttf_font(path)
    }

    fn cube3d_render_preview(&mut self) -> Result<(), CommandError> {
        self.cmd_cube3d_render_preview()
    }

    fn cube3d_insert_to_canvas_layer(&mut self) -> Result<(), CommandError> {
        self.cmd_cube3d_insert_to_canvas_layer()
    }

    fn cube3d_export_file(
        &mut self,
        format: CubeExportFormat,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.cmd_cube3d_export_file(format, output_path)
    }

    fn cube3d_export_workspace_json(&mut self, output_path: String) -> Result<(), CommandError> {
        self.cmd_cube3d_export_workspace_json(output_path)
    }

    fn cube3d_import_workspace_json(&mut self, input_path: String) -> Result<(), CommandError> {
        self.cmd_cube3d_import_workspace_json(input_path)
    }

    fn cube3d_export_material_json(&mut self, output_path: String) -> Result<(), CommandError> {
        self.cmd_cube3d_export_material_json(output_path)
    }

    fn cube3d_import_material_json(&mut self, input_path: String) -> Result<(), CommandError> {
        self.cmd_cube3d_import_material_json(input_path)
    }

    // =========================================================================
    // =========================================================================
    fn save_project(&mut self) -> Result<(), CommandError> {
        self.cmd_save_project()
    }

    fn save_before_exit(&mut self) -> Result<(), CommandError> {
        self.cmd_save_before_exit()
    }

    fn save_project_as(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_save_project_as(path)
    }

    fn open_file(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_open_file(path)
    }

    fn drop_files(&mut self, paths: Vec<String>) -> Result<(), CommandError> {
        self.cmd_drop_files(paths)
    }

    fn confirm_svg_raster_import(&mut self, raster_size_px: i64) -> Result<(), CommandError> {
        self.cmd_confirm_svg_raster_import(raster_size_px)
    }

    fn update_export_options(&mut self, options: ExportDialogState) -> Result<(), CommandError> {
        self.cmd_update_export_options(options)
    }

    #[allow(clippy::too_many_arguments)]
    fn set_export_params(
        &mut self,
        mode: ExportModeKind,
        bitmap_format: BitmapExportFormat,
        scale: f64,
        resample: ResampleMode,
        webp_lossless: bool,
        webp_quality: i64,
        edge_softening_enabled: bool,
        edge_softening_level: i64,
        vector_max_colors: i64,
        vector_simplify_epsilon: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_export_params(
            mode,
            bitmap_format,
            scale,
            resample,
            webp_lossless,
            webp_quality,
            edge_softening_enabled,
            edge_softening_level,
            vector_max_colors,
            vector_simplify_epsilon,
        )
    }

    fn export_artwork(&mut self, output_path: String) -> Result<(), CommandError> {
        self.cmd_export_artwork(output_path)
    }

    fn export_artwork_to_photos(&mut self) -> Result<(), CommandError> {
        self.cmd_export_artwork_to_photos()
    }

    fn export_psd(&mut self, output_path: String) -> Result<(), CommandError> {
        self.cmd_export_psd(output_path)
    }

    fn export_sai2(&mut self, output_path: String) -> Result<(), CommandError> {
        self.cmd_export_sai2(output_path)
    }

    fn trigger_autosave(&mut self) -> Result<(), CommandError> {
        self.cmd_trigger_autosave()
    }

    fn refresh_projects(&mut self) -> Result<(), CommandError> {
        self.cmd_refresh_projects()
    }

    fn delete_autosave_projects(&mut self, paths: Vec<String>) -> Result<(), CommandError> {
        self.cmd_delete_autosave_projects(paths)
    }

    fn cleanup_autosaves(&mut self) -> Result<(), CommandError> {
        self.cmd_cleanup_autosaves()
    }

    fn reveal_project(&mut self, path_or_id: String) -> Result<(), CommandError> {
        self.cmd_reveal_project(path_or_id)
    }

    // =========================================================================
    // =========================================================================
    fn set_preferences_tab(&mut self, tab: PreferencesTab) -> Result<(), CommandError> {
        self.cmd_set_preferences_tab(tab)
    }

    fn set_preferences_search_query(&mut self, query: String) -> Result<(), CommandError> {
        self.cmd_set_preferences_search_query(query)
    }

    fn reveal_preference_item(&mut self, item_id: String) -> Result<(), CommandError> {
        self.cmd_reveal_preference_item(item_id)
    }

    fn set_locale(&mut self, locale: AppLocale) -> Result<(), CommandError> {
        self.cmd_set_locale(locale)
    }

    fn set_theme_mode(&mut self, theme: AppThemeMode) -> Result<(), CommandError> {
        self.cmd_set_theme_mode(theme)
    }

    fn set_use_system_dynamic_color(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_use_system_dynamic_color(enabled)
    }

    fn set_dark_theme_tone(&mut self, tone: DarkThemeTone) -> Result<(), CommandError> {
        self.cmd_set_dark_theme_tone(tone)
    }

    fn set_dark_brightness(&mut self, brightness: f64) -> Result<(), CommandError> {
        self.cmd_set_dark_brightness(brightness)
    }

    fn set_canvas_filter_mode(&mut self, mode: CanvasFilterMode) -> Result<(), CommandError> {
        self.cmd_set_canvas_filter_mode(mode)
    }

    fn set_exit_confirm_mode(&mut self, mode: ExitConfirmMode) -> Result<(), CommandError> {
        self.cmd_set_exit_confirm_mode(mode)
    }

    fn set_show_tooltips(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_show_tooltips(enabled)
    }

    fn set_history_limit(&mut self, limit: i64) -> Result<(), CommandError> {
        self.cmd_set_history_limit(limit)
    }

    fn set_history_limit_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_history_limit_track_pos(pos)
    }

    fn set_autosave_cleanup_threshold(&mut self, threshold_mb: i64) -> Result<(), CommandError> {
        self.cmd_set_autosave_cleanup_threshold(threshold_mb)
    }

    fn set_autosave_cleanup_threshold_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_autosave_cleanup_threshold_track_pos(pos)
    }

    fn set_default_new_canvas(
        &mut self,
        width: i64,
        height: i64,
        bg_argb: i64,
    ) -> Result<(), CommandError> {
        self.cmd_set_default_new_canvas(width, height, bg_argb)
    }

    fn set_default_new_width_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_default_new_width_track_pos(pos)
    }

    fn set_default_new_height_track_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_default_new_height_track_pos(pos)
    }

    fn clear_stylus_diagnostics(&mut self) -> Result<(), CommandError> {
        self.cmd_clear_stylus_diagnostics()
    }

    fn append_stylus_diagnostic(&mut self, entry: String) -> Result<(), CommandError> {
        self.cmd_append_stylus_diagnostic(entry)
    }

    fn copy_render_diagnostics(&mut self) -> Result<(), CommandError> {
        self.cmd_copy_render_diagnostics()
    }

    fn set_runtime_log_level(&mut self, level: RuntimeLogLevel) -> Result<(), CommandError> {
        self.cmd_set_runtime_log_level(level)
    }

    fn clear_runtime_logs(&mut self) -> Result<(), CommandError> {
        self.cmd_clear_runtime_logs()
    }

    fn copy_runtime_logs(
        &mut self,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
    ) -> Result<(), CommandError> {
        self.cmd_copy_runtime_logs(level, keyword, limit)
    }

    fn copy_runtime_log_line(&mut self, line: String) -> Result<(), CommandError> {
        self.cmd_copy_runtime_log_line(line)
    }

    fn export_runtime_logs(
        &mut self,
        path: String,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
    ) -> Result<(), CommandError> {
        self.cmd_export_runtime_logs(path, level, keyword, limit)
    }

    fn copy_external_ai_prompt(&mut self) -> Result<(), CommandError> {
        self.cmd_copy_external_ai_prompt()
    }

    fn reset_preferences_to_default(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_preferences_to_default()
    }

    fn cancel_preferences(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_preferences()
    }

    // =========================================================================
    // =========================================================================
    #[allow(clippy::too_many_arguments)]
    fn canvas_bucket_fill(
        &mut self,
        x: i64,
        y: i64,
        tolerance: i64,
        fill_gap: i64,
        antialias_level: i64,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
    ) -> Result<(), CommandError> {
        self.cmd_canvas_bucket_fill(
            x,
            y,
            tolerance,
            fill_gap,
            antialias_level,
            sample_all_layers,
            contiguous,
            swallow_color_line,
        )
    }

    fn canvas_magic_wand(
        &mut self,
        x: i64,
        y: i64,
        tolerance: i64,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.cmd_canvas_magic_wand(x, y, tolerance, additive)
    }

    fn canvas_eyedropper(&mut self, x: i64, y: i64) -> Result<(), CommandError> {
        self.cmd_canvas_eyedropper(x, y)
    }

    fn canvas_select_rect(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        ellipse: bool,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.cmd_canvas_select_rect(x1, y1, x2, y2, ellipse, additive)
    }

    fn canvas_enclose_fill(&mut self, points_json: String) -> Result<(), CommandError> {
        self.cmd_canvas_enclose_fill(points_json)
    }

    fn canvas_select_polygon(
        &mut self,
        points_json: String,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.cmd_canvas_select_polygon(points_json, additive)
    }

    #[allow(clippy::too_many_arguments)]
    fn canvas_draw_shape(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stroke_width: f64,
        shift_constrained: bool,
    ) -> Result<(), CommandError> {
        self.cmd_canvas_draw_shape(
            variant,
            filled,
            x1,
            y1,
            x2,
            y2,
            stroke_width,
            shift_constrained,
        )
    }

    fn canvas_replay_stroke(
        &mut self,
        tool: CanvasTool,
        points_json: String,
        brush_size: f64,
        opacity: f64,
        erase: bool,
    ) -> Result<(), CommandError> {
        self.cmd_canvas_replay_stroke(tool, points_json, brush_size, opacity, erase)
    }

    fn select_relative_layer(&mut self, direction: String) -> Result<(), CommandError> {
        self.cmd_select_relative_layer(direction)
    }

    fn select_layer_by_name(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_select_layer_by_name(name)
    }

    fn apply_filter_direct(
        &mut self,
        kind: FilterKind,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError> {
        self.cmd_apply_filter_direct(kind, p1, p2, p3, int_param)
    }

    fn apply_free_transform_direct(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_apply_free_transform_direct(
            translate_x,
            translate_y,
            scale_x,
            scale_y,
            rotation_deg,
        )
    }

    // =========================================================================
    // =========================================================================
    fn open_actions_panel(&mut self) -> Result<(), CommandError> {
        self.cmd_open_actions_panel()
    }

    fn select_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.cmd_select_action_set(set_id)
    }

    fn select_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_select_action(action_id)
    }

    fn select_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_select_action_step(action_id, step_id)
    }

    fn toggle_action_set_expanded(&mut self, set_id: String) -> Result<(), CommandError> {
        self.cmd_toggle_action_set_expanded(set_id)
    }

    fn toggle_action_expanded(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_toggle_action_expanded(action_id)
    }

    fn toggle_action_step_expanded(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_toggle_action_step_expanded(action_id, step_id)
    }

    fn create_action_set(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_create_action_set(name)
    }

    fn rename_action_set(&mut self, set_id: String, name: String) -> Result<(), CommandError> {
        self.cmd_rename_action_set(set_id, name)
    }

    fn delete_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.cmd_delete_action_set(set_id)
    }

    fn duplicate_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.cmd_duplicate_action_set(set_id)
    }

    fn create_action(
        &mut self,
        set_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
        start_recording: bool,
    ) -> Result<(), CommandError> {
        self.cmd_create_action(set_id, name, shortcut, color, start_recording)
    }

    fn update_action_options(
        &mut self,
        action_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
    ) -> Result<(), CommandError> {
        self.cmd_update_action_options(action_id, name, shortcut, color)
    }

    fn delete_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_delete_action(action_id)
    }

    fn duplicate_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_duplicate_action(action_id)
    }

    fn toggle_action_enabled(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_toggle_action_enabled(action_id)
    }

    fn toggle_action_modal_control(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_toggle_action_modal_control(action_id)
    }

    fn toggle_action_step_enabled(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_toggle_action_step_enabled(action_id, step_id)
    }

    fn toggle_action_step_modal_control(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_toggle_action_step_modal_control(action_id, step_id)
    }

    fn delete_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_delete_action_step(action_id, step_id)
    }

    fn duplicate_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_duplicate_action_step(action_id, step_id)
    }

    fn reorder_action_step(
        &mut self,
        action_id: String,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), CommandError> {
        self.cmd_reorder_action_step(action_id, from_index, to_index)
    }

    fn start_action_recording(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_start_action_recording(action_id)
    }

    fn stop_action_recording(&mut self) -> Result<(), CommandError> {
        self.cmd_stop_action_recording()
    }

    fn set_allow_tool_recording(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_allow_tool_recording(enabled)
    }

    fn set_actions_button_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_actions_button_mode(enabled)
    }

    fn set_action_playback_options(
        &mut self,
        mode: ActionPlaybackMode,
        pause_seconds: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_action_playback_options(mode, pause_seconds)
    }

    fn play_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_play_action(action_id)
    }

    fn play_action_from_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_play_action_from_step(action_id, step_id)
    }

    fn play_selected_action(&mut self) -> Result<(), CommandError> {
        self.cmd_play_selected_action()
    }

    fn stop_action_playback(&mut self) -> Result<(), CommandError> {
        self.cmd_stop_action_playback()
    }

    fn continue_action_after_stop(&mut self) -> Result<(), CommandError> {
        self.cmd_continue_action_after_stop()
    }

    fn abort_action_at_stop(&mut self) -> Result<(), CommandError> {
        self.cmd_abort_action_at_stop()
    }

    fn insert_action_stop(
        &mut self,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError> {
        self.cmd_insert_action_stop(message, allow_continue)
    }

    fn insert_action_menu_item(
        &mut self,
        command_id: String,
        label: String,
    ) -> Result<(), CommandError> {
        self.cmd_insert_action_menu_item(command_id, label)
    }

    fn insert_action_script(&mut self, title: String, code: String) -> Result<(), CommandError> {
        self.cmd_insert_action_script(title, code)
    }

    fn update_action_step_stop(
        &mut self,
        action_id: String,
        step_id: String,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError> {
        self.cmd_update_action_step_stop(action_id, step_id, message, allow_continue)
    }

    fn update_action_step_script(
        &mut self,
        action_id: String,
        step_id: String,
        title: String,
        code: String,
    ) -> Result<(), CommandError> {
        self.cmd_update_action_step_script(action_id, step_id, title, code)
    }

    fn import_actions_file(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_actions_file(path)
    }

    fn export_action_set(
        &mut self,
        set_id: String,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.cmd_export_action_set(set_id, output_path)
    }

    fn reset_default_actions(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_default_actions()
    }

    fn clear_all_actions(&mut self) -> Result<(), CommandError> {
        self.cmd_clear_all_actions()
    }

    #[allow(clippy::too_many_arguments)]
    fn run_batch_action(
        &mut self,
        set_id: String,
        action_id: String,
        source_kind: BatchSourceKind,
        source_folder: String,
        include_subfolders: bool,
        dest_kind: BatchDestinationKind,
        dest_folder: String,
        export_format: BitmapExportFormat,
        file_prefix: String,
        file_suffix: String,
        stop_on_error: bool,
    ) -> Result<(), CommandError> {
        self.cmd_run_batch_action(
            set_id,
            action_id,
            source_kind,
            source_folder,
            include_subfolders,
            dest_kind,
            dest_folder,
            export_format,
            file_prefix,
            file_suffix,
            stop_on_error,
        )
    }

    fn cancel_batch_action(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_batch_action()
    }

    // =========================================================================
    // =========================================================================
    fn refresh_plugins(&mut self) -> Result<(), CommandError> {
        self.cmd_refresh_plugins()
    }

    fn refresh_plugin_store(&mut self) -> Result<(), CommandError> {
        self.cmd_refresh_plugin_store()
    }

    fn install_store_plugin(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.cmd_install_store_plugin(plugin_id)
    }

    fn set_plugin_enabled(&mut self, plugin_id: String, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_plugin_enabled(plugin_id, enabled)
    }

    fn install_plugin_from_path(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_install_plugin_from_path(path)
    }

    fn uninstall_plugin(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.cmd_uninstall_plugin(plugin_id)
    }

    fn open_plugin_detail(&mut self, plugin_id: String) -> Result<(), CommandError> {
        self.cmd_open_plugin_detail(plugin_id)
    }

    fn refresh_plugin_detail(&mut self) -> Result<(), CommandError> {
        self.cmd_refresh_plugin_detail()
    }

    fn select_plugin_detail_media(&mut self, index: i64) -> Result<(), CommandError> {
        self.cmd_select_plugin_detail_media(index)
    }

    fn toggle_plugin_detail_gif_playing(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_plugin_detail_gif_playing()
    }

    fn plugin_detail_tick_gif(&mut self, dt_ms: i64) -> Result<(), CommandError> {
        self.cmd_plugin_detail_tick_gif(dt_ms)
    }

    fn open_external_url(&mut self, url: String) -> Result<(), CommandError> {
        self.cmd_open_external_url(url)
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_brush_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_selected_brush: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.cmd_upload_brush_to_plugin_repo(
            id,
            name,
            author,
            version,
            description,
            source_path,
            use_selected_brush,
            repo_or_output_dir,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_palette_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_active_palette: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.cmd_upload_palette_to_plugin_repo(
            id,
            name,
            author,
            version,
            description,
            source_path,
            use_active_palette,
            repo_or_output_dir,
        )
    }

    fn invoke_plugin_menu(
        &mut self,
        plugin_id: String,
        action_id: String,
        payload_json: String,
    ) -> Result<(), CommandError> {
        self.cmd_invoke_plugin_menu(plugin_id, action_id, payload_json)
    }

    #[allow(clippy::too_many_arguments)]
    fn plugin_open_floating_card(
        &mut self,
        plugin_id: String,
        card_id: String,
        title: String,
        subtitle: String,
        width: f64,
        height: f64,
        viewport_id: String,
        show_zoom_slider: bool,
        zoom: f64,
        zoom_min: f64,
        zoom_max: f64,
        show_six_view_labels: bool,
        actions_json: String,
    ) -> Result<(), CommandError> {
        self.cmd_plugin_open_floating_card(
            plugin_id,
            card_id,
            title,
            subtitle,
            width,
            height,
            viewport_id,
            show_zoom_slider,
            zoom,
            zoom_min,
            zoom_max,
            show_six_view_labels,
            actions_json,
        )
    }

    fn plugin_update_floating_card(
        &mut self,
        card_id: String,
        title: String,
        subtitle: String,
        zoom: f64,
        show_six_view_labels: bool,
        actions_json: String,
    ) -> Result<(), CommandError> {
        self.cmd_plugin_update_floating_card(
            card_id,
            title,
            subtitle,
            zoom,
            show_six_view_labels,
            actions_json,
        )
    }

    fn plugin_close_floating_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_plugin_close_floating_card(card_id)
    }

    fn plugin_focus_floating_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_plugin_focus_floating_card(card_id)
    }

    fn plugin_move_floating_card(
        &mut self,
        card_id: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError> {
        self.cmd_plugin_move_floating_card(card_id, dx, dy)
    }

    fn plugin_set_floating_card_zoom(
        &mut self,
        card_id: String,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.cmd_plugin_set_floating_card_zoom(card_id, zoom)
    }

    fn plugin_card_action(
        &mut self,
        card_id: String,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_plugin_card_action(card_id, action_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn plugin_open_modal(
        &mut self,
        plugin_id: String,
        modal_id: String,
        title: String,
        description: String,
        viewport_id: String,
        fields_json: String,
        primary_action_id: String,
        primary_action_label: String,
    ) -> Result<(), CommandError> {
        self.cmd_plugin_open_modal(
            plugin_id,
            modal_id,
            title,
            description,
            viewport_id,
            fields_json,
            primary_action_id,
            primary_action_label,
        )
    }

    fn plugin_modal_set_field(
        &mut self,
        field_id: String,
        value_text: String,
        value_num: f64,
        value_bool: bool,
    ) -> Result<(), CommandError> {
        self.cmd_plugin_modal_set_field(field_id, value_text, value_num, value_bool)
    }

    fn plugin_modal_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.cmd_plugin_modal_action(action_id)
    }
}
