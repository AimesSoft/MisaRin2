//! Bedrock 3D, Cube 3D Text, file I/O, preferences, Track B CLI, actions, and plugin commands.

use bern::prelude::*;
use super::*;

#[commands]
pub trait SystemCommands {
    // --- Minecraft Bedrock 3D Reference Model & Offline Bake ---
    fn select_bedrock_model(&mut self, kind: BedrockModelKind) -> Result<(), CommandError>;
    fn import_bedrock_model_json(&mut self, path: String) -> Result<(), CommandError>;
    fn select_bedrock_animation(&mut self, animation_name: String) -> Result<(), CommandError>;
    #[idempotent]
    fn set_bedrock_playback(
        &mut self,
        playing: bool,
        time_sec: f64,
    ) -> Result<(), CommandError>;
    fn step_bedrock_animation(&mut self, delta_sec: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_bedrock_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError>;
    #[idempotent]
    fn set_bedrock_view_mode(&mut self, mode: BedrockViewMode) -> Result<(), CommandError>;
    #[idempotent]
    fn update_bedrock_bake_options(
        &mut self,
        bake: BedrockBakeState,
    ) -> Result<(), CommandError>;
    /// Set scalar Bedrock 3D offline bake options (preset, 24h time, clouds/sky/ground/transparent, brightness/contrast, resolution).
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    /// Render an offline bake preview using `BedrockRenderer::bake_render`.
    fn render_bedrock_bake_preview(&mut self) -> Result<(), CommandError>;
    /// Bake at configured resolution (up to 8192px) and export PNG to disk.
    fn export_bedrock_bake_png(&mut self, output_path: String) -> Result<(), CommandError>;
    /// Apply a one-click photography atmosphere preset and refresh the progressive bake preview.
    #[idempotent]
    fn apply_bedrock_bake_atmosphere(
        &mut self,
        atmosphere: BakeAtmosphere,
    ) -> Result<(), CommandError>;
    /// Set physical studio parameters (ground material, quality, sun azimuth, clouds, atmosphere, surface PBR, bevel, bloom, lens FOV & DOF).
    #[idempotent]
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
    ) -> Result<(), CommandError>;

    // --- 3D Art Text Generator (Cube 3D Text) ---
    fn cube3d_add_object(&mut self, content: String) -> Result<(), CommandError>;
    fn cube3d_remove_object(&mut self, object_id: String) -> Result<(), CommandError>;
    #[idempotent]
    fn cube3d_select_object(&mut self, object_id: String) -> Result<(), CommandError>;
    #[idempotent]
    fn cube3d_update_object(&mut self, object: CubeTextObjectState)
    -> Result<(), CommandError>;
    #[idempotent]
    fn cube3d_update_material_face(
        &mut self,
        object_id: String,
        face: CubeMaterialFace,
        slot: CubeMaterialSlotState,
    ) -> Result<(), CommandError>;
    /// Set active Cube 3D text object's text content and font id.
    #[idempotent]
    fn cube3d_set_active_text_font(
        &mut self,
        content: String,
        font_id: String,
    ) -> Result<(), CommandError>;
    /// Set active Cube 3D text object's size, depth, outline, spacing and highlight overlay.
    #[idempotent]
    fn cube3d_set_active_geometry(
        &mut self,
        size: f64,
        depth: f64,
        outline_width: f64,
        letter_spacing: f64,
        spacing_width: f64,
        overlay: CubeOverlayKind,
    ) -> Result<(), CommandError>;
    /// Set active Cube 3D text object's 3D position and rotation (degrees).
    #[idempotent]
    fn cube3d_set_active_transform(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        rot_x: f64,
        rot_y: f64,
        rot_z: f64,
    ) -> Result<(), CommandError>;
    /// Select which of the 7 material faces is currently being edited in the UI.
    #[idempotent]
    fn cube3d_select_material_face(
        &mut self,
        face: CubeMaterialFace,
    ) -> Result<(), CommandError>;
    /// Update the active material face's fill mode, color, gradient stops, texture repeat & offset.
    #[idempotent]
    fn cube3d_set_active_face_material(
        &mut self,
        face: CubeMaterialFace,
        mode: CubeMaterialMode,
        color_hex: String,
        gradient_start_hex: String,
        gradient_end_hex: String,
        repeat: f64,
        offset: f64,
    ) -> Result<(), CommandError>;
    /// Update the active material face's full 4-axis texture UV repeat & offset.
    #[idempotent]
    fn cube3d_set_active_face_texture_uv(
        &mut self,
        repeat_x: f64,
        repeat_y: f64,
        offset_x: f64,
        offset_y: f64,
    ) -> Result<(), CommandError>;
    fn cube3d_apply_material_preset(&mut self, preset_name: String)
    -> Result<(), CommandError>;
    #[idempotent]
    fn cube3d_set_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError>;
    #[idempotent]
    fn cube3d_set_export_flags(
        &mut self,
        transparent_bg: bool,
        ssaa_2x: bool,
        trim_transparent: bool,
    ) -> Result<(), CommandError>;
    /// Convert a `.ttf`/`.otf` font file into Cube 3D Text font JSON and select it.
    fn cube3d_convert_ttf_font(&mut self, path: String) -> Result<(), CommandError>;
    /// Re-render the Cube 3D Text preview image into `cube3d.preview_url`.
    fn cube3d_render_preview(&mut self) -> Result<(), CommandError>;
    /// Rasterize the Cube 3D Text scene and insert it as a new layer on the active canvas.
    fn cube3d_insert_to_canvas_layer(&mut self) -> Result<(), CommandError>;
    /// Export Cube 3D Text as PNG, GLB, glTF, OBJ, or STL.
    fn cube3d_export_file(
        &mut self,
        format: CubeExportFormat,
        output_path: String,
    ) -> Result<(), CommandError>;
    fn cube3d_export_workspace_json(&mut self, output_path: String)
    -> Result<(), CommandError>;
    fn cube3d_import_workspace_json(&mut self, input_path: String) -> Result<(), CommandError>;
    fn cube3d_export_material_json(&mut self, output_path: String) -> Result<(), CommandError>;
    fn cube3d_import_material_json(&mut self, input_path: String) -> Result<(), CommandError>;

    // --- File I/O, Project Management & Autosave ---
    /// Save active document as `.rin` v9 (to current path or autosave dir).
    fn save_project(&mut self) -> Result<(), CommandError>;
    /// Save unsaved canvas(es) targeted by the configured `exit_confirm_mode` before closing/quitting.
    fn save_before_exit(&mut self) -> Result<(), CommandError>;
    /// Save active document as `.rin` v9 to a specific path.
    fn save_project_as(&mut self, path: String) -> Result<(), CommandError>;
    /// Open `.rin`, `.psd`, `.sai2`, PNG/JPG/BMP/GIF/WebP, or SVG file.
    fn open_file(&mut self, path: String) -> Result<(), CommandError>;
    /// Handle one or more files dropped onto the application window.
    fn drop_files(&mut self, paths: Vec<String>) -> Result<(), CommandError>;
    /// Confirm SVG rasterization longest-edge size and import pending SVG.
    fn confirm_svg_raster_import(&mut self, raster_size_px: i64) -> Result<(), CommandError>;
    /// Update export dialog options.
    #[idempotent]
    fn update_export_options(&mut self, options: ExportDialogState)
    -> Result<(), CommandError>;
    /// Set scalar artwork export options (bitmap/vector mode, format, scale, resample, WebP quality/lossless, edge softening 0–9, SVG colors & simplify ε).
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    /// Export artwork as PNG, WebP (lossy/lossless + 0–9 softening), or vectorized SVG.
    fn export_artwork(&mut self, output_path: String) -> Result<(), CommandError>;
    /// Export artwork directly into the device photo library (iOS / Android).
    fn export_artwork_to_photos(&mut self) -> Result<(), CommandError>;
    /// Export active document as multi-layer `.psd` (8BPS).
    fn export_psd(&mut self, output_path: String) -> Result<(), CommandError>;
    /// Export active document as `.sai2`.
    fn export_sai2(&mut self, output_path: String) -> Result<(), CommandError>;
    /// Trigger an immediate `.rin` autosave and threshold cleanup check.
    fn trigger_autosave(&mut self) -> Result<(), CommandError>;
    /// Reload recent projects and autosave project lists from disk.
    fn refresh_projects(&mut self) -> Result<(), CommandError>;
    /// Batch-delete selected autosave `.rin` project files.
    fn delete_autosave_projects(&mut self, paths: Vec<String>) -> Result<(), CommandError>;
    /// Run autosave storage cleanup using the configured MB threshold.
    fn cleanup_autosaves(&mut self) -> Result<(), CommandError>;
    /// Reveal a recent or autosave project file in the OS file manager.
    fn reveal_project(&mut self, path_or_id: String) -> Result<(), CommandError>;

    // --- Preferences (v45) ---
    #[idempotent]
    fn set_preferences_tab(&mut self, tab: PreferencesTab) -> Result<(), CommandError>;
    #[idempotent]
    fn set_preferences_search_query(&mut self, query: String) -> Result<(), CommandError>;
    #[idempotent]
    fn reveal_preference_item(&mut self, item_id: String) -> Result<(), CommandError>;
    #[idempotent]
    fn set_locale(&mut self, locale: AppLocale) -> Result<(), CommandError>;
    #[idempotent]
    fn set_theme_mode(&mut self, theme: AppThemeMode) -> Result<(), CommandError>;
    #[idempotent]
    fn set_use_system_dynamic_color(&mut self, enabled: bool) -> Result<(), CommandError>;
    #[idempotent]
    fn set_dark_theme_tone(&mut self, tone: DarkThemeTone) -> Result<(), CommandError>;
    #[idempotent]
    fn set_dark_brightness(&mut self, brightness: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_canvas_filter_mode(&mut self, mode: CanvasFilterMode) -> Result<(), CommandError>;
    #[idempotent]
    fn set_exit_confirm_mode(&mut self, mode: ExitConfirmMode) -> Result<(), CommandError>;
    #[idempotent]
    fn set_show_tooltips(&mut self, enabled: bool) -> Result<(), CommandError>;
    #[idempotent]
    fn set_history_limit(&mut self, limit: i64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_history_limit_track_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_autosave_cleanup_threshold(&mut self, threshold_mb: i64)
    -> Result<(), CommandError>;
    #[idempotent]
    fn set_autosave_cleanup_threshold_track_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError>;
    #[idempotent]
    fn set_default_new_canvas(
        &mut self,
        width: i64,
        height: i64,
        bg_argb: i64,
    ) -> Result<(), CommandError>;
    #[idempotent]
    fn set_default_new_width_track_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_default_new_height_track_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    fn clear_stylus_diagnostics(&mut self) -> Result<(), CommandError>;
    /// Append a non-empty stylus diagnostic event entry (capped at 64 entries with length truncation).
    fn append_stylus_diagnostic(&mut self, entry: String) -> Result<(), CommandError>;
    /// Copy a plain-text rendering diagnostics summary to the system clipboard.
    fn copy_render_diagnostics(&mut self) -> Result<(), CommandError>;
    /// Change the active minimum capture level of `bern::logs`.
    #[idempotent]
    fn set_runtime_log_level(&mut self, level: RuntimeLogLevel) -> Result<(), CommandError>;
    /// Clear the in-memory `bern::logs` ring buffer.
    fn clear_runtime_logs(&mut self) -> Result<(), CommandError>;
    /// Copy filtered runtime logs as UTC timestamped plain text to the system clipboard.
    fn copy_runtime_logs(
        &mut self,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
    ) -> Result<(), CommandError>;
    /// Copy a single formatted runtime log line to the system clipboard.
    fn copy_runtime_log_line(&mut self, line: String) -> Result<(), CommandError>;
    /// Export filtered runtime logs as UTF-8 plain text to a file/SAF/download target.
    fn export_runtime_logs(
        &mut self,
        path: String,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
    ) -> Result<(), CommandError>;
    /// Copy the localized external AI handoff prompt pointing to this build's `SKILL.md`.
    fn copy_external_ai_prompt(&mut self) -> Result<(), CommandError>;
    fn reset_preferences_to_default(&mut self) -> Result<(), CommandError>;
    /// Close the Preferences dialog and roll back all changes made since it was opened.
    fn cancel_preferences(&mut self) -> Result<(), CommandError>;

    // --- Track B: Canvas Tool & Atomic Edit CLI Commands ---
    /// Execute a bucket flood-fill directly at canvas pixel `(x, y)` with explicit parameters.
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
    ) -> Result<(), CommandError>;
    /// Execute a magic wand selection at canvas pixel `(x, y)`.
    fn canvas_magic_wand(
        &mut self,
        x: i64,
        y: i64,
        tolerance: i64,
        additive: bool,
    ) -> Result<(), CommandError>;
    /// Sample the composite canvas pixel color at `(x, y)` into the primary color.
    fn canvas_eyedropper(&mut self, x: i64, y: i64) -> Result<(), CommandError>;
    /// Create a rectangular or elliptical selection from `(x1, y1)` to `(x2, y2)`.
    fn canvas_select_rect(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        ellipse: bool,
        additive: bool,
    ) -> Result<(), CommandError>;
    /// Fill regions enclosed or crossed by a path in canvas coordinates.
    fn canvas_enclose_fill(&mut self, points_json: String) -> Result<(), CommandError>;
    /// Create a polygon lasso selection from a JSON array of `[x, y]` points.
    fn canvas_select_polygon(
        &mut self,
        points_json: String,
        additive: bool,
    ) -> Result<(), CommandError>;
    /// Draw a geometric shape directly onto the active layer.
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
    ) -> Result<(), CommandError>;
    /// Replay a recorded pointer stroke (`points_json` of `[x, y, pressure]` points) onto the active layer.
    fn canvas_replay_stroke(
        &mut self,
        tool: CanvasTool,
        points_json: String,
        brush_size: f64,
        opacity: f64,
        erase: bool,
    ) -> Result<(), CommandError>;
    /// Select a layer relative to the active layer (`"up"`, `"down"`, `"top"`, `"bottom"`).
    fn select_relative_layer(&mut self, direction: String) -> Result<(), CommandError>;
    /// Select the first layer matching `name`.
    fn select_layer_by_name(&mut self, name: String) -> Result<(), CommandError>;
    /// Apply a layer filter directly with explicit parameters without entering an interactive preview session.
    fn apply_filter_direct(
        &mut self,
        kind: FilterKind,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError>;
    /// Apply a free transform directly to the active layer without entering an interactive transform session.
    fn apply_free_transform_direct(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError>;

    // --- Photoshop-Style Actions, Recording, Playback, Scripting & Batch ---
    /// Reveal and focus the Actions panel (increments `actions.panel_open_revision`).
    fn open_actions_panel(&mut self) -> Result<(), CommandError>;
    /// Select an action set by id.
    #[idempotent]
    fn select_action_set(&mut self, set_id: String) -> Result<(), CommandError>;
    /// Select an action by id.
    #[idempotent]
    fn select_action(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Select a specific step inside an action.
    #[idempotent]
    fn select_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError>;
    /// Expand or collapse an action set in the Actions tree.
    fn toggle_action_set_expanded(&mut self, set_id: String) -> Result<(), CommandError>;
    /// Expand or collapse an action in the Actions tree.
    fn toggle_action_expanded(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Expand or collapse a step's parameter details in the Actions tree.
    fn toggle_action_step_expanded(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError>;
    /// Create a new action set.
    fn create_action_set(&mut self, name: String) -> Result<(), CommandError>;
    /// Rename an existing action set.
    fn rename_action_set(&mut self, set_id: String, name: String) -> Result<(), CommandError>;
    /// Delete an action set and all of its actions.
    fn delete_action_set(&mut self, set_id: String) -> Result<(), CommandError>;
    /// Duplicate an action set with all of its actions and steps.
    fn duplicate_action_set(&mut self, set_id: String) -> Result<(), CommandError>;
    /// Create a new action inside `set_id` and optionally begin recording immediately.
    fn create_action(
        &mut self,
        set_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
        start_recording: bool,
    ) -> Result<(), CommandError>;
    /// Update an action's name, function-key shortcut, and label color.
    fn update_action_options(
        &mut self,
        action_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
    ) -> Result<(), CommandError>;
    /// Delete an action by id.
    fn delete_action(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Duplicate an action and all of its steps.
    fn duplicate_action(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Toggle whether an action is enabled (cascades to its steps).
    fn toggle_action_enabled(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Toggle modal dialog control for all dialog-capable steps in an action.
    fn toggle_action_modal_control(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Toggle whether an individual action step is enabled.
    fn toggle_action_step_enabled(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError>;
    /// Toggle modal dialog pause for an individual action step.
    fn toggle_action_step_modal_control(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError>;
    /// Delete a step from an action.
    fn delete_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError>;
    /// Duplicate a step inside an action.
    fn duplicate_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError>;
    /// Reorder a step within an action from `from_index` to `to_index`.
    fn reorder_action_step(
        &mut self,
        action_id: String,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), CommandError>;
    /// Begin recording subsequent commands (and strokes if enabled) into `action_id`.
    fn start_action_recording(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Stop active action recording.
    fn stop_action_recording(&mut self) -> Result<(), CommandError>;
    /// Enable or disable recording canvas tool strokes during action recording.
    #[idempotent]
    fn set_allow_tool_recording(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Switch the Actions panel between list mode and Photoshop-style Button Mode.
    #[idempotent]
    fn set_actions_button_mode(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Configure action playback speed mode and per-step pause duration in seconds.
    #[idempotent]
    fn set_action_playback_options(
        &mut self,
        mode: ActionPlaybackMode,
        pause_seconds: f64,
    ) -> Result<(), CommandError>;
    /// Play an entire action from its first enabled step.
    fn play_action(&mut self, action_id: String) -> Result<(), CommandError>;
    /// Play an action starting from a specific step.
    fn play_action_from_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError>;
    /// Play the currently selected action (or from the currently selected step).
    fn play_selected_action(&mut self) -> Result<(), CommandError>;
    /// Stop an in-progress action playback.
    fn stop_action_playback(&mut self) -> Result<(), CommandError>;
    /// Resume action playback after a stop step prompt.
    fn continue_action_after_stop(&mut self) -> Result<(), CommandError>;
    /// Abort action playback at a stop step prompt.
    fn abort_action_at_stop(&mut self) -> Result<(), CommandError>;
    /// Insert a Photoshop-style Stop step into the active action.
    fn insert_action_stop(
        &mut self,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError>;
    /// Insert a menu/command item step into the active action.
    fn insert_action_menu_item(
        &mut self,
        command_id: String,
        label: String,
    ) -> Result<(), CommandError>;
    /// Insert an in-process JavaScript (`bern.cli`) script step into the active action.
    fn insert_action_script(&mut self, title: String, code: String)
    -> Result<(), CommandError>;
    /// Update message and allow-continue flag on an existing Stop step.
    fn update_action_step_stop(
        &mut self,
        action_id: String,
        step_id: String,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError>;
    /// Update title and JavaScript code on an existing Script step.
    fn update_action_step_script(
        &mut self,
        action_id: String,
        step_id: String,
        title: String,
        code: String,
    ) -> Result<(), CommandError>;
    /// Import a `.mra` or Photoshop `.atn` actions file from disk.
    fn import_actions_file(&mut self, path: String) -> Result<(), CommandError>;
    /// Export an action set to `.mra` (or `.atn` if supported) on disk.
    fn export_action_set(
        &mut self,
        set_id: String,
        output_path: String,
    ) -> Result<(), CommandError>;
    /// Reset built-in default actions.
    fn reset_default_actions(&mut self) -> Result<(), CommandError>;
    /// Remove all action sets and actions.
    fn clear_all_actions(&mut self) -> Result<(), CommandError>;
    /// Run a Photoshop-style batch action across a folder or all open documents.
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
    ) -> Result<(), CommandError>;
    /// Cancel an in-progress batch action run.
    fn cancel_batch_action(&mut self) -> Result<(), CommandError>;

    // --- External Plugins Runtime & Declarative Plugin UI ---
    /// Rescan installed plugin directories and refresh plugin metadata & icons.
    fn refresh_plugins(&mut self) -> Result<(), CommandError>;
    /// Fetch the online plugin store catalog (with official China mirror fallback).
    fn refresh_plugin_store(&mut self) -> Result<(), CommandError>;
    /// Download and install (or update) a `.msr` plugin from the online plugin store.
    fn install_store_plugin(&mut self, plugin_id: String) -> Result<(), CommandError>;
    /// Enable or disable an external plugin by id (persists to `plugins_state.json`).
    #[idempotent]
    fn set_plugin_enabled(
        &mut self,
        plugin_id: String,
        enabled: bool,
    ) -> Result<(), CommandError>;
    /// Install a third-party external plugin from a `.msr`/`.zip`/`.mrplugin` archive or a directory containing `pack.json`/`plugin.json`.
    fn install_plugin_from_path(&mut self, path: String) -> Result<(), CommandError>;
    /// Uninstall a user-installed external plugin by id (bundled plugins cannot be uninstalled).
    fn uninstall_plugin(&mut self, plugin_id: String) -> Result<(), CommandError>;
    /// Open the dedicated plugin detail window for an installed or store plugin and fetch its README/media.
    fn open_plugin_detail(&mut self, plugin_id: String) -> Result<(), CommandError>;
    /// Reload the currently open plugin detail README and media assets.
    fn refresh_plugin_detail(&mut self) -> Result<(), CommandError>;
    /// Select a screenshot or GIF preview in the plugin detail media gallery.
    #[idempotent]
    fn select_plugin_detail_media(&mut self, index: i64) -> Result<(), CommandError>;
    /// Pause or resume animated GIF playback in the plugin detail window.
    fn toggle_plugin_detail_gif_playing(&mut self) -> Result<(), CommandError>;
    /// Advance animated GIF timers inside the plugin detail window by `dt_ms` milliseconds.
    #[idempotent]
    fn plugin_detail_tick_gif(&mut self, dt_ms: i64) -> Result<(), CommandError>;
    /// Open an `https://` URL (such as a plugin's GitHub repository or link) in the system browser.
    fn open_external_url(&mut self, url: String) -> Result<(), CommandError>;
    /// Package and upload (or export) a MisaRin2 or external `.kpp`/`.bundle` brush pack to a plugin repository, upload endpoint, or output directory.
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
    ) -> Result<(), CommandError>;
    /// Package and upload (or export) a MisaRin2 active palette or external `.json`/`.gpl`/`.ase` color palette pack to a plugin repository, upload endpoint, or output directory.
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
    ) -> Result<(), CommandError>;
    /// Invoke a plugin menu action inside that plugin's isolated JS runtime (`onMenuAction`).
    fn invoke_plugin_menu(
        &mut self,
        plugin_id: String,
        action_id: String,
        payload_json: String,
    ) -> Result<(), CommandError>;

    /// Open or replace a canvas-embedded floating card owned by an external plugin.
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
    ) -> Result<(), CommandError>;
    /// Update mutable display properties of an open floating card.
    #[idempotent]
    fn plugin_update_floating_card(
        &mut self,
        card_id: String,
        title: String,
        subtitle: String,
        zoom: f64,
        show_six_view_labels: bool,
        actions_json: String,
    ) -> Result<(), CommandError>;
    /// Close a floating card and release its associated 3D viewport resources.
    fn plugin_close_floating_card(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Raise a floating card to the top of the z-order stack.
    #[idempotent]
    fn plugin_focus_floating_card(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Translate a floating card's canvas-stage position by `(dx, dy)` logical pixels.
    #[idempotent]
    fn plugin_move_floating_card(
        &mut self,
        card_id: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError>;
    /// Set the zoom slider value on a floating card (and sync its bound 3D scene camera).
    #[idempotent]
    fn plugin_set_floating_card_zoom(
        &mut self,
        card_id: String,
        zoom: f64,
    ) -> Result<(), CommandError>;
    /// Dispatch a header button click on a floating card back to its owning plugin (`onCardAction`).
    fn plugin_card_action(
        &mut self,
        card_id: String,
        action_id: String,
    ) -> Result<(), CommandError>;

    /// Open a generic declarative plugin modal dialog (`DialogKind::PluginModal`).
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
    ) -> Result<(), CommandError>;
    /// Update a field value inside the active generic plugin modal.
    #[idempotent]
    fn plugin_modal_set_field(
        &mut self,
        field_id: String,
        value_text: String,
        value_num: f64,
        value_bool: bool,
    ) -> Result<(), CommandError>;
    /// Trigger a button/primary action inside the active generic plugin modal (`onModalAction`).
    fn plugin_modal_action(&mut self, action_id: String) -> Result<(), CommandError>;
}
