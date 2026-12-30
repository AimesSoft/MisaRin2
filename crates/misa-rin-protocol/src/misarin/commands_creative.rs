//! Host 3D primitives, Anime Pose, HandRef, stylus, universal 3D layer / 3D Head V2, timelapse, and command palette commands.

use bern::prelude::*;
use super::*;

#[commands]
pub trait CreativeCommands {
    // --- Host 3D High-Performance Primitives (consumed by external plugins via `bern.cli`) ---
    /// Open a new multi-instance Bedrock 3D floating card (Steve / Alex / Cube / Custom JSON).
    fn host3d_open_bedrock_card(
        &mut self,
        model_kind: BedrockModelKind,
        import_json_path: String,
    ) -> Result<(), CommandError>;
    /// Force-refresh the active canvas skin texture onto a Bedrock 3D floating card.
    fn host3d_bedrock_card_refresh_texture(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError>;
    /// Reset a Bedrock 3D floating card's camera (yaw, pitch, zoom).
    fn host3d_bedrock_card_reset_camera(&mut self, card_id: String)
    -> Result<(), CommandError>;
    /// Toggle Single <-> SixView mode on a Bedrock 3D floating card.
    fn host3d_bedrock_card_toggle_six_view(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError>;
    /// Open the Bedrock pose/animation picker modal (`DialogKind::BedrockActions`) bound to `card_id`.
    fn host3d_bedrock_card_open_actions(&mut self, card_id: String)
    -> Result<(), CommandError>;
    /// Filter Bedrock animations by search query and category (`"all"` | `"static"` | `"dynamic"`).
    #[idempotent]
    fn host3d_bedrock_actions_set_filter(
        &mut self,
        search: String,
        category: String,
    ) -> Result<(), CommandError>;
    /// Select a Bedrock pose/animation in the actions modal (applies to preview and bound card).
    fn host3d_bedrock_actions_select(
        &mut self,
        animation_name: String,
    ) -> Result<(), CommandError>;
    /// Open the Bedrock offline bake modal (`DialogKind::BedrockBake`) synchronized from `card_id`.
    fn host3d_bedrock_card_open_bake(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Step time-of-day (hours) or animation time during bake preview playback.
    fn host3d_bedrock_bake_step_time(&mut self, delta_sec: f64) -> Result<(), CommandError>;
    /// Asynchronously bake at configured resolution and insert the resulting image as a new layer on the active canvas.
    fn host3d_bedrock_bake_insert_to_canvas(&mut self) -> Result<(), CommandError>;
    /// Orbit any active 3D viewport (`bedrock:card:<id>`, `bedrock:actions`, `bedrock:bake`, `cube3d:preview`).
    #[idempotent]
    fn host3d_viewport_orbit(
        &mut self,
        viewport_id: String,
        dyaw_deg: f64,
        dpitch_deg: f64,
    ) -> Result<(), CommandError>;
    /// Pan any active 3D viewport camera in screen plane by normalized viewport fractions (`+x` right, `+y` down).
    #[idempotent]
    fn host3d_viewport_pan(
        &mut self,
        viewport_id: String,
        dx_norm: f64,
        dy_norm: f64,
    ) -> Result<(), CommandError>;
    /// Roll (rotate in-plane) any active 3D viewport camera clockwise by `droll_deg` degrees.
    #[idempotent]
    fn host3d_viewport_roll(
        &mut self,
        viewport_id: String,
        droll_deg: f64,
    ) -> Result<(), CommandError>;
    /// Zoom any active 3D viewport by multiplicative `factor`.
    #[idempotent]
    fn host3d_viewport_zoom(
        &mut self,
        viewport_id: String,
        factor: f64,
    ) -> Result<(), CommandError>;
    /// Reset camera transform of any active 3D viewport.
    fn host3d_viewport_reset(&mut self, viewport_id: String) -> Result<(), CommandError>;
    /// Open the Cube 3D Art Text generator modal (`DialogKind::Cube3dText`) and schedule its 3D viewport render.
    fn host3d_open_cube3d_modal(&mut self) -> Result<(), CommandError>;
    /// Set custom PNG/canvas output resolution for Cube 3D Art Text (clamped to `64..=4096`).
    #[idempotent]
    fn cube3d_set_output_size(&mut self, width: i64, height: i64) -> Result<(), CommandError>;
    /// Set perspective FOV in degrees for Cube 3D Art Text (`0.0` = orthographic, `1.0..=120.0` = perspective).
    #[idempotent]
    fn cube3d_set_fov(&mut self, fov_deg: f64) -> Result<(), CommandError>;
    /// Set preferred export format and update `suggested_export_name` extension accordingly.
    #[idempotent]
    fn cube3d_set_export_format(
        &mut self,
        format: CubeExportFormat,
    ) -> Result<(), CommandError>;
    /// Set custom image texture file path on the currently active Cube 3D material face and switch mode to `Texture`.
    fn cube3d_set_active_face_texture_path(&mut self, path: String)
    -> Result<(), CommandError>;

    // --- Anime Pose & Lighting 3D Reference Plugin Host Primitives ---
    /// Open a floating 3D preview card for the Anime Pose reference model.
    fn host3d_open_anime_pose_card(&mut self) -> Result<(), CommandError>;
    /// Open the Anime Pose & Lighting reference studio modal (`DialogKind::AnimePoseStudio`).
    fn host3d_open_anime_pose_studio(&mut self) -> Result<(), CommandError>;
    /// Open the Anime Pose studio modal synchronized from a floating card.
    fn host3d_anime_pose_card_open_studio(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError>;
    /// Cycle to the next built-in pose on an Anime Pose floating card.
    fn host3d_anime_pose_card_next_pose(&mut self, card_id: String)
    -> Result<(), CommandError>;
    /// Reset camera of an Anime Pose floating card.
    fn host3d_anime_pose_card_reset_camera(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError>;
    /// Switch to a built-in pose by ID from `AnimePoseState::poses`.
    fn host3d_anime_pose_set_pose(&mut self, pose_id: String) -> Result<(), CommandError>;
    /// Apply a built-in hand gesture preset to `"left"`, `"right"`, or `"both"` hands.
    #[idempotent]
    fn host3d_anime_pose_set_hand_preset(
        &mut self,
        side: String,
        preset_id: String,
    ) -> Result<(), CommandError>;
    /// Adjust articulated 5-finger curls, spread, and thumb opposition for `"left"`, `"right"`, or `"both"`.
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    /// Apply a built-in bust preset (`flat`, `petite`, `standard`, `full`, `voluptuous`, `exaggerated`).
    #[idempotent]
    fn host3d_anime_pose_set_bust_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError>;
    /// Adjust bust size (-1..2), gravity/support feel (0..1), and cleavage gather/spread (-1..1).
    #[idempotent]
    fn host3d_anime_pose_set_bust_params(
        &mut self,
        bust_size: f64,
        bust_gravity: f64,
        bust_cleavage: f64,
    ) -> Result<(), CommandError>;
    /// Adjust an extensible generic body morph slider by its morph id.
    #[idempotent]
    fn host3d_anime_pose_set_body_morph(
        &mut self,
        morph_id: String,
        value: f64,
    ) -> Result<(), CommandError>;
    /// Reset bust and all extensible body morphs back to default neutral values.
    #[idempotent]
    fn host3d_anime_pose_reset_body_shape(&mut self) -> Result<(), CommandError>;
    /// Switch camera to a built-in angle preset.
    fn host3d_anime_pose_set_camera_preset(
        &mut self,
        preset: AnimePoseCameraPreset,
    ) -> Result<(), CommandError>;
    /// Switch active lighting preset (`Sun`, `Studio`, `Backlight`, `TopDrama`, `Moonlight`, `NeonDual`).
    fn host3d_anime_pose_set_lighting_preset(
        &mut self,
        preset: AnimePoseLightingPreset,
    ) -> Result<(), CommandError>;
    /// Switch render mode (`Cel`, `Sketch`, `Sculpt`, `Notan`, `LineArt`).
    #[idempotent]
    fn host3d_anime_pose_set_render_mode(
        &mut self,
        mode: AnimePoseRenderMode,
    ) -> Result<(), CommandError>;
    /// Update stylized Notan & LineArt shading parameters.
    #[idempotent]
    fn host3d_anime_pose_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
    ) -> Result<(), CommandError>;
    /// Update lighting & camera parameters (including Sun time of day, azimuth/elevation, ambient, rim, FOV).
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    /// Update anime view-correction, outline, guide lines and texture flags.
    #[idempotent]
    fn host3d_anime_pose_set_display_flags(
        &mut self,
        anime_correct_enabled: bool,
        anime_correct_strength: f64,
        show_outline: bool,
        outline_width: f64,
        show_face_guides: bool,
        show_body_guides: bool,
        show_texture: bool,
    ) -> Result<(), CommandError>;
    /// Update bake options (transparent background & output resolution preset).
    #[idempotent]
    fn host3d_anime_pose_set_bake_options(
        &mut self,
        transparent_bg: bool,
        resolution: AnimePoseBakeResolution,
    ) -> Result<(), CommandError>;
    /// Bake the current Anime Pose 3D view and insert it as a new layer on the active canvas.
    fn host3d_anime_pose_bake_insert_to_canvas(&mut self) -> Result<(), CommandError>;
    /// Export the baked Anime Pose 3D view to a PNG file path.
    fn host3d_anime_pose_export_png(&mut self, path: String) -> Result<(), CommandError>;
    /// Configure interactive viewport gizmo visibility, feet ground-pinning, and left/right symmetry.
    #[idempotent]
    fn host3d_anime_pose_set_gizmo_options(
        &mut self,
        show_gizmo: bool,
        pin_feet: bool,
        symmetry_mode: bool,
    ) -> Result<(), CommandError>;
    /// Toggle left-drag camera pan mode in the Anime Pose studio viewport.
    #[idempotent]
    fn host3d_anime_pose_set_camera_pan_mode(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError>;
    /// Set in-plane camera roll angle in degrees (`-180..=180`, clockwise positive) in the Anime Pose studio.
    #[idempotent]
    fn host3d_anime_pose_set_camera_roll(&mut self, roll_deg: f64) -> Result<(), CommandError>;
    /// Select one of the 19 control bones (`0..19`, or `-1` to clear selection).
    fn host3d_anime_pose_select_bone(&mut self, bone_index: i64) -> Result<(), CommandError>;
    /// Set single anatomical Euler axis (`0=X, 1=Y, 2=Z`) in degrees on the currently selected bone.
    #[idempotent]
    fn host3d_anime_pose_set_selected_bone_axis(
        &mut self,
        axis: i64,
        deg: f64,
    ) -> Result<(), CommandError>;
    /// Adjust elbow/knee pole opening angle (`-120..=120` deg) for the currently selected limb while keeping wrist/ankle pinned.
    #[idempotent]
    fn host3d_anime_pose_set_selected_limb_pole(
        &mut self,
        pole_deg: f64,
    ) -> Result<(), CommandError>;
    /// Undo the last pose modification in the Anime Pose studio (64-step stack).
    fn host3d_anime_pose_undo(&mut self) -> Result<(), CommandError>;
    /// Redo the last undone pose modification in the Anime Pose studio.
    fn host3d_anime_pose_redo(&mut self) -> Result<(), CommandError>;
    /// Turn neck (30%) and head (70%) naturally toward the active studio camera.
    fn host3d_anime_pose_look_at_camera(&mut self) -> Result<(), CommandError>;
    /// Mirror-flip the entire pose horizontally (left <-> right).
    fn host3d_anime_pose_flip_horizontal(&mut self) -> Result<(), CommandError>;
    /// Copy one side's arm, leg, and hand pose onto the opposite side (`left_to_right`).
    fn host3d_anime_pose_mirror_side(
        &mut self,
        left_to_right: bool,
    ) -> Result<(), CommandError>;
    /// Reset a body region (`"all"`, `"selected"`, `"torso"`, `"left_arm"`, `"right_arm"`, `"legs"`).
    fn host3d_anime_pose_reset_part(&mut self, part: String) -> Result<(), CommandError>;
    /// Apply non-drifting contrapposto weight-shift S-curve macro (`-100..=100`).
    #[idempotent]
    fn host3d_anime_pose_set_macro_contrapposto(
        &mut self,
        val: f64,
    ) -> Result<(), CommandError>;
    /// Apply non-drifting torso arch / forward hunch macro (`-100..=100`).
    #[idempotent]
    fn host3d_anime_pose_set_macro_torso_arch(&mut self, val: f64) -> Result<(), CommandError>;
    /// Save the current custom pose into `<user_data_dir>/plugins/anime_pose/poses/custom_poses.json`.
    fn host3d_anime_pose_save_custom_pose(&mut self, name: String) -> Result<(), CommandError>;
    /// Apply a saved custom pose by its id.
    fn host3d_anime_pose_apply_custom_pose(&mut self, id: String) -> Result<(), CommandError>;
    /// Delete a saved custom pose by its id.
    fn host3d_anime_pose_delete_custom_pose(&mut self, id: String) -> Result<(), CommandError>;
    /// Download official Apache-2.0 MediaPipe `pose_landmarker_full.task` in the background.
    fn host3d_anime_pose_download_pose_model(&mut self) -> Result<(), CommandError>;
    /// Import an offline `pose_landmarker_*.task` (or `.task.gzip`) model file.
    fn host3d_anime_pose_import_pose_model(&mut self, path: String)
    -> Result<(), CommandError>;
    /// Detect and fit full-body (+ optional hands) 3D pose from a local reference image path.
    fn host3d_anime_pose_fit_photo_path(&mut self, path: String) -> Result<(), CommandError>;
    /// Detect and fit full-body (+ optional hands) 3D pose from the system/app clipboard image.
    fn host3d_anime_pose_fit_photo_clipboard(&mut self) -> Result<(), CommandError>;
    /// Update reference photo camera alignment and viewport onion-skin overlay options.
    #[idempotent]
    fn host3d_anime_pose_set_photo_options(
        &mut self,
        align_camera: bool,
        show_ref_overlay: bool,
        ref_overlay_opacity: f64,
    ) -> Result<(), CommandError>;
    /// Clear the active reference image overlay from the Anime Pose studio viewport.
    fn host3d_anime_pose_clear_ref_image(&mut self) -> Result<(), CommandError>;
    /// Synchronize the current studio full-body pose & body shape onto the active 3D layer's `BodyFigure`.
    fn host3d_anime_pose_apply_to_scene3d(&mut self) -> Result<(), CommandError>;

    // --- HandRef 3D Hands, Photo Pose & Garment Cloth Host Primitives ---
    /// Open the HandRef studio modal with no arguments (retaining current subject).
    fn host3d_open_handref_studio(&mut self) -> Result<(), CommandError>;
    /// Open an interactive HandRef floating card with no arguments (inheriting current subject).
    fn host3d_open_handref_card(&mut self) -> Result<(), CommandError>;
    /// Open the HandRef studio modal (`DialogKind::HandRefStudio`); optional `subject` (`""`, `"hands"`, `"upper"`, `"lower"`).
    fn host3d_handref_open_studio(&mut self, subject: String) -> Result<(), CommandError>;
    /// Open an independent interactive HandRef floating card inheriting current studio state (multi-instance).
    fn host3d_handref_open_card(&mut self, subject: String) -> Result<(), CommandError>;
    /// Select a torso joint (`0..17`, or `-1` to deselect) for fine-tuning sliders & gizmo arcs.
    #[idempotent]
    fn host3d_handref_select_torso_joint(
        &mut self,
        joint_index: i64,
    ) -> Result<(), CommandError>;
    /// Adjust a single torso articulation DOF angle (`index: 0..27`, `value_deg` in degrees).
    #[idempotent]
    fn host3d_handref_set_torso_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError>;
    /// Cycle shading mode (Skin -> Notan -> LineArt) inside a HandRef floating card.
    fn host3d_handref_card_cycle_shading(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError>;
    /// Sync a HandRef floating card snapshot back into the HandRef studio modal and open it.
    fn host3d_handref_card_open_studio(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Bake a HandRef floating card view and insert it into the active canvas as a new layer.
    fn host3d_handref_card_bake_to_canvas(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError>;
    /// Switch active HandRef subject (`Hands`, `Upper`, `Lower`).
    fn host3d_handref_set_subject(
        &mut self,
        subject: HandRefSubject,
    ) -> Result<(), CommandError>;
    /// Switch interactive pointer tool (`Orbit`, `PullCloth`, `FineTuneJoints`).
    #[idempotent]
    fn host3d_handref_set_viewport_tool(
        &mut self,
        tool: HandRefViewportTool,
    ) -> Result<(), CommandError>;
    /// Apply a HandRef camera view preset (`front`, `back-34`, `back`, `palm`, `thumb`, `pinky`).
    #[idempotent]
    fn host3d_handref_set_camera_view_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError>;
    /// Adjust camera FOV with Hitchcock dolly compensation (8..100 deg).
    #[idempotent]
    fn host3d_handref_set_camera_fov(&mut self, fov_deg: f64) -> Result<(), CommandError>;
    /// Switch single vs dual hands display mode.
    #[idempotent]
    fn host3d_handref_set_hands_mode(
        &mut self,
        mode: HandRefHandsMode,
    ) -> Result<(), CommandError>;
    /// Switch which anatomical side is shown in single-hand mode.
    #[idempotent]
    fn host3d_handref_set_single_side(
        &mut self,
        side: HandRefHandSide,
    ) -> Result<(), CommandError>;
    /// Switch which hand side is edited by presets and the 23 DOF sliders.
    #[idempotent]
    fn host3d_handref_set_edit_side(
        &mut self,
        side: HandRefHandSide,
    ) -> Result<(), CommandError>;
    /// Switch hand geometry style (`Realistic`, `Doll`, `Planar`).
    #[idempotent]
    fn host3d_handref_set_hand_style(
        &mut self,
        style: HandRefHandStyle,
    ) -> Result<(), CommandError>;
    /// Adjust realistic hand boniness morph weight (`0.0..=1.0`).
    #[idempotent]
    fn host3d_handref_set_boniness(&mut self, boniness: f64) -> Result<(), CommandError>;
    /// Apply one of the 16 built-in hand gesture presets to the active edit hand.
    #[idempotent]
    fn host3d_handref_apply_hand_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError>;
    /// Adjust a single hand DOF angle (`index: 0..23`, `value_deg` in degrees).
    #[idempotent]
    fn host3d_handref_set_hand_dof(
        &mut self,
        index: i64,
        value_deg: f64,
    ) -> Result<(), CommandError>;
    /// Reset the active edit hand back to neutral relaxed pose and clear photo placement.
    #[idempotent]
    fn host3d_handref_reset_hand_pose(&mut self) -> Result<(), CommandError>;
    /// Mirror the active edit hand's 23 joint angles to the opposite hand.
    #[idempotent]
    fn host3d_handref_mirror_hand_pose(&mut self) -> Result<(), CommandError>;
    /// Rescan external photo-fitting model directory (`<user_data_dir>/plugins/handref/models`).
    fn host3d_handref_refresh_models(&mut self) -> Result<(), CommandError>;
    /// Download the open-source Apache-2.0 MediaPipe `hand_landmarker.task` model in background.
    fn host3d_handref_download_task_model(&mut self) -> Result<(), CommandError>;
    /// Create (if needed) and reveal the external HandRef models directory in the OS file manager.
    fn host3d_handref_open_models_dir(&mut self) -> Result<(), CommandError>;
    /// Validate and import an external `.task`, `posePrior.json`, or `orderModel.json` file.
    fn host3d_handref_import_model_file(&mut self, path: String) -> Result<(), CommandError>;
    /// Detect and fit 1 or 2 hand poses from a local image file path in background.
    fn host3d_handref_fit_photo_path(&mut self, path: String) -> Result<(), CommandError>;
    /// Detect and fit 1 or 2 hand poses from the current clipboard image in background.
    fn host3d_handref_fit_photo_clipboard(&mut self) -> Result<(), CommandError>;
    /// Switch upper-body torso figure (`Male`, `Female`).
    #[idempotent]
    fn host3d_handref_set_upper_figure(
        &mut self,
        figure: HandRefUpperFigure,
    ) -> Result<(), CommandError>;
    /// Switch active garment kind (`Shirt`, `Coat`, `Down`, `Pleated`, `Skirt`, `Trousers`).
    #[idempotent]
    fn host3d_handref_set_garment_kind(
        &mut self,
        kind: HandRefGarmentKind,
    ) -> Result<(), CommandError>;
    /// Update shirt fit (`Slim`/`Regular`/`Loose`) and sleeve length (`Long`/`Short`).
    #[idempotent]
    fn host3d_handref_set_shirt_options(
        &mut self,
        fit: HandRefShirtFit,
        sleeve: HandRefShirtSleeve,
    ) -> Result<(), CommandError>;
    /// Toggle one of the 7 shirt buttons (`index: 0..7`).
    fn host3d_handref_toggle_shirt_button(&mut self, index: i64) -> Result<(), CommandError>;
    /// Set the full 7-bit unbuttoned bitmask (`0..=127`).
    #[idempotent]
    fn host3d_handref_set_shirt_unbuttoned_mask(
        &mut self,
        mask: i64,
    ) -> Result<(), CommandError>;
    /// Set pleated skirt length in centimeters (`30..=85`).
    #[idempotent]
    fn host3d_handref_set_pleated_length(&mut self, length_cm: f64)
    -> Result<(), CommandError>;
    /// Update fabric stiffness (`0.25..=4.0`) and crease sharpness (`0.0..=1.0`).
    #[idempotent]
    fn host3d_handref_set_fabric_tuning(
        &mut self,
        stiffness: f64,
        sharpness: f64,
    ) -> Result<(), CommandError>;
    /// Update fabric stiffness on a symmetric log2 scale (`-2.0..=2.0`, corresponding to `×0.25..=×4.00`).
    #[idempotent]
    fn host3d_handref_set_fabric_stiffness_log2(
        &mut self,
        log2_val: f64,
    ) -> Result<(), CommandError>;
    /// Update lower-garment wind speed (`0..=6`), azimuth degrees, and wind-hold freeze toggle.
    #[idempotent]
    fn host3d_handref_set_wind(
        &mut self,
        speed: f64,
        azimuth_deg: f64,
        held: bool,
    ) -> Result<(), CommandError>;
    /// Apply an upper or lower torso preset pose (`stand`, `akimbo`, `sit`, `squat`, etc.).
    #[idempotent]
    fn host3d_handref_apply_torso_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError>;
    /// Rebuild and re-drape the active garment from rest pattern.
    fn host3d_handref_redrape_cloth(&mut self) -> Result<(), CommandError>;
    /// Toggle background cloth physics stepping on/off.
    #[idempotent]
    fn host3d_handref_set_cloth_sim_running(
        &mut self,
        running: bool,
    ) -> Result<(), CommandError>;
    /// Advance cloth physics synchronously by `frames` steps (1..=60).
    fn host3d_handref_step_cloth(&mut self, frames: i64) -> Result<(), CommandError>;
    /// Save the current draped garment state as a named archive.
    fn host3d_handref_save_cloth_archive(&mut self, name: String) -> Result<(), CommandError>;
    /// Load a previously saved named garment archive.
    fn host3d_handref_load_cloth_archive(&mut self, name: String) -> Result<(), CommandError>;
    /// Delete a named garment archive.
    fn host3d_handref_delete_cloth_archive(&mut self, name: String)
    -> Result<(), CommandError>;
    /// Switch HandRef shading mode (`Skin`, `Notan`, `LineArt`).
    #[idempotent]
    fn host3d_handref_set_shading_mode(
        &mut self,
        mode: HandRefShadingMode,
    ) -> Result<(), CommandError>;
    /// Update skin tone index, viewport background index, Notan threshold, and LineArt parameters.
    #[allow(clippy::too_many_arguments)]
    #[idempotent]
    fn host3d_handref_set_shading_params(
        &mut self,
        skin_tone_index: i64,
        bg_index: i64,
        notan_threshold: f64,
        toon_steps: i64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
    ) -> Result<(), CommandError>;
    /// Apply one of the 6 HandRef lighting presets (`rembrandt`, `side`, `front`, `top`, `under`, `back`).
    #[idempotent]
    fn host3d_handref_apply_light_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError>;
    /// Adjust custom light direction, intensity, ambient, and rim strength.
    #[idempotent]
    fn host3d_handref_set_light_params(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
        intensity: f64,
        ambient: f64,
        rim: f64,
    ) -> Result<(), CommandError>;
    /// Update bake resolution (`R512`, `R1024`, `R2048`) and whether to include opaque background (`false` = transparent).
    #[idempotent]
    fn host3d_handref_set_bake_options(
        &mut self,
        resolution: HandRefBakeResolution,
        include_bg: bool,
    ) -> Result<(), CommandError>;
    /// Bake the current HandRef studio view and insert it into the active canvas as a new layer.
    fn host3d_handref_bake_to_canvas(&mut self) -> Result<(), CommandError>;
    /// Render the current HandRef studio view and add it to the Reference panel as a reference image card.
    fn host3d_handref_add_as_reference(&mut self) -> Result<(), CommandError>;
    /// Export the baked HandRef studio view to a PNG file path.
    fn host3d_handref_export_png(&mut self, path: String) -> Result<(), CommandError>;

    // --- Apple Pencil / Stylus Live Simulation & Preferences ---
    /// Dispatch a real-time pointer / stylus / hover event through the full painting pipeline.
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
    ) -> Result<(), CommandError>;
    /// Simulate a complete stylus/touch stroke from a JSON sample array through the real pointer pipeline.
    fn stylus_simulate_stroke(
        &mut self,
        samples_json: String,
        device: String,
        respect_palm_rejection: bool,
    ) -> Result<(), CommandError>;
    /// Dispatch an Apple Pencil double-tap or Pro squeeze interaction event with optional hover pose.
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
    ) -> Result<(), CommandError>;
    /// Dispatch a canvas multi-touch gesture (pinch/pan/rotate, two-finger tap undo, three-finger tap redo, two-finger flick reset).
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
    ) -> Result<(), CommandError>;
    /// Configure Apple Pencil double-tap/squeeze actions, hover preview, and pencil-only drawing mode.
    #[idempotent]
    fn set_apple_pencil_prefs(
        &mut self,
        double_tap_action: PencilAction,
        squeeze_action: PencilAction,
        hover_preview_enabled: bool,
        pencil_only_drawing: bool,
    ) -> Result<(), CommandError>;

    // --- Universal 3D Layer & Full-Brush 3D Projection Painting ---
    /// Import a local `.glb` file as a new 3D layer (embedding GLB bytes into `.rin`).
    fn import_glb_as_3d_layer(&mut self, path: String) -> Result<(), CommandError>;
    /// Insert a 3D layer from an installed plugin's `assets/` directory or VFS.
    fn scene3d_insert_layer_from_plugin(
        &mut self,
        plugin_id: String,
        asset_rel_path: String,
        meta_rel_path: String,
        layer_name: String,
    ) -> Result<(), CommandError>;
    /// Hot-swap the active 3D layer's primary model to another `.glb` asset within the same plugin.
    fn scene3d_switch_plugin_model(
        &mut self,
        asset_rel_path: String,
        meta_rel_path: String,
    ) -> Result<(), CommandError>;
    /// Toggle 3D floating toolbar orbit mode (`true` = orbit/pan/zoom camera, `false` = paint).
    #[idempotent]
    fn scene3d_set_orbit_mode(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Toggle expanded detail / paint-sublayer drawer on the 3D floating toolbar.
    #[idempotent]
    fn scene3d_toggle_panel_expanded(&mut self) -> Result<(), CommandError>;
    /// Apply a built-in (`front`/`three_quarter`/`profile`/`low_angle`/`high_angle`/`reset`) or custom camera preset.
    fn scene3d_apply_camera_preset(&mut self, preset_id: String) -> Result<(), CommandError>;
    /// Preview 3D camera transform interactively without pushing an Undo entry.
    #[allow(clippy::too_many_arguments)]
    #[idempotent]
    fn scene3d_preview_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError>;
    /// Commit 3D camera transform and push a single Undo entry.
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
    ) -> Result<(), CommandError>;
    /// Set 3D shading mode (`0=Cel, 1=Sketch, 2=Sculpt, 3=Shaded, 4=Gouraud, 5=Phong, 6=Realistic, 7=Notan, 8=LineArt`).
    fn scene3d_set_shading_mode(&mut self, mode: i64) -> Result<(), CommandError>;
    /// Set 3D lighting preset (`0..=5`).
    fn scene3d_set_light_preset(&mut self, preset: i64) -> Result<(), CommandError>;
    /// Set custom 3D light azimuth and elevation angles (degrees).
    fn scene3d_set_light_angles(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Result<(), CommandError>;
    /// Toggle inverted-hull outline and configure its width.
    fn scene3d_set_outline(&mut self, enabled: bool, width: f64) -> Result<(), CommandError>;
    /// Toggle showing the model's base color texture.
    fn scene3d_set_base_texture(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Toggle 3D lighting and shading (turn off for a flat unshaded model).
    fn scene3d_set_shading(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Toggle anime view-dependent morph correction and configure its strength.
    fn scene3d_set_view_morph(
        &mut self,
        enabled: bool,
        strength: f64,
    ) -> Result<(), CommandError>;
    /// Configure 3D guide overlay (`0=Off, 1=StructureLines, 2=ColorPlanes, 3=Both`), opacity and order.
    fn scene3d_set_guide(
        &mut self,
        mode: i64,
        opacity: f64,
        above_paint: bool,
    ) -> Result<(), CommandError>;
    /// Toggle 3D model-space X-axis symmetry painting.
    fn scene3d_set_symmetry_x(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Synchronize the document's 1/2/3-point perspective ruler from the active 3D layer's camera.
    fn scene3d_sync_perspective_guide(&mut self) -> Result<(), CommandError>;
    /// Rasterize a 3D layer into a regular pixel layer (undoable).
    fn scene3d_rasterize_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Add a new empty UV paint sublayer to the active 3D layer.
    fn scene3d_add_paint_sublayer(&mut self, name: String) -> Result<(), CommandError>;
    /// Select an existing UV paint sublayer on the active 3D layer.
    fn scene3d_select_paint_sublayer(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError>;
    /// Toggle visibility of a UV paint sublayer on the active 3D layer.
    fn scene3d_toggle_paint_sublayer_visible(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError>;
    /// Set opacity (`0.0..=1.0`) of a UV paint sublayer on the active 3D layer.
    fn scene3d_set_paint_sublayer_opacity(
        &mut self,
        sublayer_id: String,
        opacity: f64,
    ) -> Result<(), CommandError>;
    /// Rename a UV paint sublayer on the active 3D layer.
    fn scene3d_rename_paint_sublayer(
        &mut self,
        sublayer_id: String,
        name: String,
    ) -> Result<(), CommandError>;
    /// Clear all pixels in a UV paint sublayer on the active 3D layer.
    fn scene3d_clear_paint_sublayer(&mut self, sublayer_id: String)
    -> Result<(), CommandError>;
    /// Delete a UV paint sublayer (keeping at least one sublayer).
    fn scene3d_delete_paint_sublayer(
        &mut self,
        sublayer_id: String,
    ) -> Result<(), CommandError>;
    /// Export a UV paint sublayer as a transparent PNG file.
    fn scene3d_export_paint_sublayer_png(
        &mut self,
        sublayer_id: String,
        path: String,
    ) -> Result<(), CommandError>;
    /// Import a PNG file as a new UV paint sublayer on the active 3D layer.
    fn scene3d_import_paint_sublayer_png(&mut self, path: String) -> Result<(), CommandError>;
    /// Lock or unlock a UV paint sublayer on the active 3D layer.
    fn scene3d_set_paint_sublayer_locked(
        &mut self,
        sublayer_id: String,
        locked: bool,
    ) -> Result<(), CommandError>;

    // --- 3D Head V2: Face Mixer (9 styles + limit) ---
    /// Update Face Mixer style weights and optional normalization limit (`commit = false` for live preview).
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
    ) -> Result<(), CommandError>;
    /// Apply one of the 9 built-in Face Mixer style presets (`"basic"` or any of the 8 styles).
    fn scene3d_apply_style_preset(&mut self, preset_id: String) -> Result<(), CommandError>;
    /// Reset all Face Mixer style weights back to the `"basic"` baseline.
    fn scene3d_reset_face_mixer(&mut self) -> Result<(), CommandError>;

    // --- 3D Head V2: 7-Part Facial Features & Independent Head/Neck Direction ---
    /// Select active facial feature part (`head|direction|eyebrows|eyes|nose|mouth|ears|neck`) and side (`both|left|right`).
    #[idempotent]
    fn scene3d_select_feature_part(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError>;
    /// Set a single facial feature parameter (`commit = false` previews interactively; `commit = true` commits Undo + full G-Buffer).
    fn scene3d_set_facial_feature(
        &mut self,
        part: String,
        side: String,
        param: String,
        value: f64,
        commit: bool,
    ) -> Result<(), CommandError>;
    /// Reset a facial feature part (or `"all"`) on the given side (`"both"|"left"|"right"`).
    fn scene3d_reset_facial_feature(
        &mut self,
        part: String,
        side: String,
    ) -> Result<(), CommandError>;
    /// Set non-uniform 3D head scale (`sx, sy, sz`).
    fn scene3d_set_head_scale_xyz(
        &mut self,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), CommandError>;
    /// Set independent head/neck rotation (`tilt`, `angle`, `side_tilt` in degrees).
    fn scene3d_set_head_direction(
        &mut self,
        tilt: f64,
        angle: f64,
        side_tilt: f64,
        commit: bool,
    ) -> Result<(), CommandError>;

    // --- 3D Head V2: Shaders, Dual Lights, Self-Shadows, PBR Material, Manga Perspective & Guides ---
    /// Set 3D shading mode by name (`cel|gouraud|phong|realistic|sketch|sculpt|shaded|notan|lineart`).
    fn scene3d_set_shading_mode_name(&mut self, mode: String) -> Result<(), CommandError>;
    /// Configure stylized Notan & LineArt shading parameters (`commit = false` previews interactively).
    #[allow(clippy::too_many_arguments)]
    fn scene3d_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
        commit: bool,
    ) -> Result<(), CommandError>;
    /// Set manga perspective intensity (`0.0..=1.0`).
    fn scene3d_set_manga_perspective(
        &mut self,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError>;
    /// Configure key directional light (`enabled`, hex color `"#RRGGBB"`, `intensity`).
    fn scene3d_set_key_light(
        &mut self,
        enabled: bool,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError>;
    /// Configure fill directional light (`enabled`, `azimuth_deg`, `elevation_deg`, hex color, `intensity`).
    fn scene3d_set_fill_light(
        &mut self,
        enabled: bool,
        azimuth_deg: f64,
        elevation_deg: f64,
        color_hex: String,
        intensity: f64,
        commit: bool,
    ) -> Result<(), CommandError>;
    /// Configure 512x512 orthographic self-shadow map (`enabled`, `softness`, `strength`).
    fn scene3d_set_shadows(
        &mut self,
        enabled: bool,
        softness: f64,
        strength: f64,
        commit: bool,
    ) -> Result<(), CommandError>;
    /// Configure PBR / general material overrides (`base_color_hex`, `opacity`, `roughness`, `metallic`, `glow_color_hex`, `glow_strength`, `ao_strength`, `normal_strength`).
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
    ) -> Result<(), CommandError>;
    /// Configure guide sub-toggles (`show_center_line`, `show_plane_break`, `show_neck_planes`).
    fn scene3d_set_guide_options(
        &mut self,
        show_center_line: bool,
        show_plane_break: bool,
        show_neck_planes: bool,
    ) -> Result<(), CommandError>;

    // --- 3D Head V2: Character Template Library ---
    /// Save the active 3D layer's params, asset reference, composited base paint, and 256x256 thumbnail as a reusable character template.
    fn scene3d_save_template(&mut self, name: String) -> Result<(), CommandError>;
    /// Refresh the list of saved 3D character templates from local storage.
    #[idempotent]
    fn scene3d_list_templates(&mut self) -> Result<(), CommandError>;
    /// Load a saved character template (locking its base paint sublayer and adding a fresh editable top sublayer).
    fn scene3d_load_template(
        &mut self,
        template_id: String,
        insert_as_new_layer: bool,
    ) -> Result<(), CommandError>;
    /// Delete a saved character template by id.
    fn scene3d_delete_template(&mut self, template_id: String) -> Result<(), CommandError>;

    // --- 3D Head V2: Quad View (All Sides View) ---
    /// Open or close the synchronized 4-pane All Sides View panel.
    #[idempotent]
    fn scene3d_set_quad_view_open(&mut self, open: bool) -> Result<(), CommandError>;
    /// Re-render all 4 panes of the All Sides View panel.
    #[idempotent]
    fn scene3d_refresh_quad_view(&mut self) -> Result<(), CommandError>;
    /// Orbit the main 3D camera by dragging inside one of the 4 quad-view panes (`current|front|side|top`).
    #[idempotent]
    fn scene3d_quad_view_orbit(
        &mut self,
        pane: String,
        dx: f64,
        dy: f64,
    ) -> Result<(), CommandError>;

    // --- 3D Head V2: Canvas 3D Gizmo ---
    /// Set canvas 3D Gizmo interaction mode (`"none"|"rotate"|"scale"|"translate"`).
    #[idempotent]
    fn scene3d_set_gizmo_mode(&mut self, mode: String) -> Result<(), CommandError>;

    // --- 3D Head V2: Multi-Node Scene Graph & Body Figure Attachment ---
    /// Attach the active 3D head layer as a child of the installed `anime-pose-3d` full-body figure (or a custom `.glb` path).
    fn scene3d_attach_body_figure(
        &mut self,
        hide_figure_head: bool,
        custom_glb_path: String,
    ) -> Result<(), CommandError>;
    /// Detach the active 3D head layer from its parent full-body figure.
    fn scene3d_detach_body_figure(&mut self) -> Result<(), CommandError>;
    /// Toggle whether the parent body figure's original head mesh remains visible.
    fn scene3d_set_show_parent_figure_head(&mut self, show: bool) -> Result<(), CommandError>;
    /// Attach an external `.glb` accessory (glasses, hat, hair ornament, etc.) to a head/body anchor (`head|crown|nose|left_ear|right_ear|neck|root`).
    fn scene3d_add_attachment_glb(
        &mut self,
        path: String,
        name: String,
        anchor: String,
    ) -> Result<(), CommandError>;
    /// Update local TRS transform of a scene graph attachment node (`commit = false` previews interactively).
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
    ) -> Result<(), CommandError>;
    /// Toggle visibility of a scene graph attachment node.
    fn scene3d_set_attachment_visible(
        &mut self,
        node_id: String,
        visible: bool,
    ) -> Result<(), CommandError>;
    /// Remove a scene graph attachment node by id.
    fn scene3d_remove_attachment(&mut self, node_id: String) -> Result<(), CommandError>;

    // --- 3D Head V2: One-Click G-Buffer LT Conversion (Line & Tone) ---
    /// Extract line art (vector + raster) and halftone comic tones from the active 3D layer's G-Buffer into new layers above it (undoable).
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
    ) -> Result<(), CommandError>;

    // --- Dual-Track Timelapse Recording, Live HUD Preview & Video Export ---
    /// Toggle timelapse recording for the active document.
    #[idempotent]
    fn set_timelapse_recording(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Set recording resolution preset for the active document's timelapse stream.
    #[idempotent]
    fn set_timelapse_record_resolution(
        &mut self,
        resolution: TimelapseResolution,
    ) -> Result<(), CommandError>;
    /// Toggle embedding the timelapse bundle into `.rin` on project save for the active document.
    #[idempotent]
    fn set_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Clear recorded timelapse frames and metadata for the active document.
    fn clear_timelapse(&mut self) -> Result<(), CommandError>;
    /// Open the timelapse preview & export dialog and render the current preview frame.
    fn open_timelapse_dialog(&mut self) -> Result<(), CommandError>;
    /// Configure target duration preset for timelapse video export.
    #[idempotent]
    fn set_timelapse_duration(
        &mut self,
        preset: TimelapseDurationPreset,
    ) -> Result<(), CommandError>;
    /// Configure export resolution preset for timelapse video export.
    #[idempotent]
    fn set_timelapse_export_resolution(
        &mut self,
        resolution: TimelapseResolution,
    ) -> Result<(), CommandError>;
    /// Configure output video aspect ratio (Original / 16:9 / 9:16).
    #[idempotent]
    fn set_timelapse_aspect_ratio(
        &mut self,
        ratio: TimelapseAspectRatio,
    ) -> Result<(), CommandError>;
    /// Toggle automatic filtering of undone frames during preview and export.
    #[idempotent]
    fn set_timelapse_filter_undo(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Configure minimal layer list HUD placement, layout, scope, and opacity.
    #[idempotent]
    fn set_timelapse_layer_hud(
        &mut self,
        position: TimelapseLayerHudPosition,
        layout: TimelapseLayerHudLayout,
        scope: TimelapseLayerHudScope,
        opacity: f64,
    ) -> Result<(), CommandError>;
    /// Configure corner action notification HUD placement.
    #[idempotent]
    fn set_timelapse_action_hud(
        &mut self,
        position: TimelapseActionHudPosition,
    ) -> Result<(), CommandError>;
    /// Seek live timelapse preview to normalized progress `0.0..=1.0`.
    #[idempotent]
    fn timelapse_preview_seek(&mut self, progress: f64) -> Result<(), CommandError>;
    /// Step live timelapse preview by a signed frame delta (e.g. `-1` / `+1`) and pause playback.
    fn timelapse_preview_step(&mut self, delta: i64) -> Result<(), CommandError>;
    /// Toggle live timelapse preview playback inside the dialog.
    fn timelapse_preview_toggle_play(&mut self) -> Result<(), CommandError>;
    /// Advance live timelapse preview playback by one UI timer tick (~30 fps).
    fn timelapse_preview_tick(&mut self) -> Result<(), CommandError>;
    /// Cycle live timelapse preview playback speed (`1x -> 2x -> 4x -> 0.5x -> 1x`).
    fn timelapse_preview_cycle_speed(&mut self) -> Result<(), CommandError>;
    /// Export the active document's timelapse as MP4 video with configured HUD overlays.
    fn export_timelapse_video(&mut self, path: String) -> Result<(), CommandError>;
    /// Export the active document's timelapse as MP4 video directly to the system photo library.
    fn export_timelapse_to_photos(&mut self) -> Result<(), CommandError>;
    /// Global preference: auto-enable timelapse recording on new canvases.
    #[idempotent]
    fn set_pref_timelapse_auto_record(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Global preference: default timelapse recording resolution preset.
    #[idempotent]
    fn set_pref_timelapse_default_resolution(
        &mut self,
        resolution: TimelapseResolution,
    ) -> Result<(), CommandError>;
    /// Global preference: embed timelapse bundle into `.rin` on save by default.
    #[idempotent]
    fn set_pref_timelapse_embed_in_rin(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Execute a command palette entry by its stable command id and signal the modal to close.
    fn execute_command_palette_item(&mut self, command_id: String) -> Result<(), CommandError>;
}
