//! Creative reference & 3D records: Bedrock, Anime Pose, HandRef, and Cube 3D Text.

use bern::prelude::*;
use super::*;

/// Bedrock pose / loop animation entry.
#[value]
pub struct BedrockAnimationInfo {
    #[content]
    pub name: String,
    #[content]
    pub display_name: String,
    pub is_dynamic: bool,
    pub length_sec: f64,
}

/// Bedrock offline bake modal configuration & output.
#[value]
pub struct BedrockBakeState {
    pub preset: BakePreset,
    pub time_hours: f64,
    pub animate_time: bool,
    pub show_clouds: bool,
    pub show_sky: bool,
    pub show_ground: bool,
    pub transparent_bg: bool,
    pub brightness: f64,
    pub contrast: f64,
    pub resolution: BakeResolution,
    pub custom_width: i64,
    pub custom_height: i64,
    pub last_baked_url: MediaSource,
    #[content]
    pub last_export_path: Option<String>,
    #[content]
    pub card_id: String,
    #[content]
    pub viewport_id: String,
    pub viewport_revision: i64,
    pub view_mode: BedrockViewMode,
    pub atmosphere: BakeAtmosphere,
    pub ground_material: BakeGroundMaterial,
    pub quality: BakeQuality,
    pub sun_azimuth_deg: f64,
    pub cloud_coverage: f64,
    pub atmosphere_density: f64,
    pub surface_roughness: f64,
    pub surface_clearcoat: f64,
    pub surface_metallic: f64,
    pub edge_bevel: f64,
    pub bloom_strength: f64,
    pub fov_deg: f64,
    pub dof_aperture: f64,
    pub current_samples: i64,
    pub target_samples: i64,
    pub progressive_done: bool,
}

/// Bedrock pose / loop animation selector modal state.
#[value]
pub struct BedrockActionsModalState {
    #[content]
    pub card_id: String,
    #[content]
    pub viewport_id: String,
    pub viewport_revision: i64,
    pub preview_url: MediaSource,
    #[content]
    pub search: String,
    #[content]
    pub category: String,
    #[content]
    pub selected_animation: String,
    pub filtered_animations: Vec<BedrockAnimationInfo>,
}

/// Minecraft Bedrock 3D reference model state.
#[value]
pub struct BedrockState {
    pub model_kind: BedrockModelKind,
    #[content]
    pub model_name: String,
    #[content]
    pub active_animation: String,
    pub animations: Vec<BedrockAnimationInfo>,
    pub playing: bool,
    pub anim_time_sec: f64,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub zoom: f64,
    pub view_mode: BedrockViewMode,
    pub preview_url: MediaSource,
    pub bake: BedrockBakeState,
}

/// Built-in fixed pose entry for the Anime Pose 3D plugin.
#[value]
pub struct AnimePosePresetInfo {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
}

/// Per-hand articulated finger pose state (5 finger curls + spread + thumb opposition).
#[value]
pub struct AnimeHandPoseState {
    #[content]
    pub preset_id: String,
    pub thumb_curl: f64,
    pub index_curl: f64,
    pub middle_curl: f64,
    pub ring_curl: f64,
    pub pinky_curl: f64,
    pub spread: f64,
    pub thumb_oppose: f64,
}

/// Generic extensible body morph slider exposed by the model GLB / meta.json.
#[value]
pub struct AnimeBodyMorphSlider {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub default_value: f64,
}

/// Anime 3D reference model & lighting studio state.
#[value]
pub struct AnimePoseState {
    pub model_loaded: bool,
    #[content]
    pub active_card_id: String,
    #[content]
    pub pose_id: String,
    #[content]
    pub pose_label: String,
    pub poses: Vec<AnimePosePresetInfo>,
    pub hand_presets: Vec<AnimePosePresetInfo>,
    pub left_hand: AnimeHandPoseState,
    pub right_hand: AnimeHandPoseState,
    pub bust_presets: Vec<AnimePosePresetInfo>,
    #[content]
    pub bust_preset: String,
    pub bust_size: f64,
    pub bust_gravity: f64,
    pub bust_cleavage: f64,
    pub has_extra_body_morphs: bool,
    pub body_morphs: Vec<AnimeBodyMorphSlider>,
    pub camera_preset: AnimePoseCameraPreset,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub roll_deg: f64,
    pub zoom: f64,
    pub fov_deg: f64,
    pub render_mode: AnimePoseRenderMode,
    pub lighting_preset: AnimePoseLightingPreset,
    pub sun_time_hours: f64,
    #[content]
    pub sun_time_label: String,
    pub sun_azimuth_offset_deg: f64,
    pub light_azimuth_deg: f64,
    pub light_elevation_deg: f64,
    pub follow_camera_light: bool,
    pub ambient_strength: f64,
    pub rim_strength: f64,
    pub cel_threshold: f64,
    pub anime_correct_enabled: bool,
    pub anime_correct_strength: f64,
    pub show_outline: bool,
    pub outline_width: f64,
    pub notan_threshold: f64,
    pub line_width: f64,
    pub line_threshold_deg: f64,
    pub line_shade: bool,
    pub toon_steps: i64,
    pub show_face_guides: bool,
    pub show_body_guides: bool,
    pub show_texture: bool,
    pub bake_transparent_bg: bool,
    pub bake_resolution: AnimePoseBakeResolution,
    pub studio_viewport_revision: i64,
    pub studio_viewport_url: MediaSource,
    pub bake_busy: bool,
    #[content]
    pub bake_status: String,
    // --- IK/FK Gizmo, Undo/Redo & Macro Controls ---
    pub show_gizmo: bool,
    pub camera_pan_mode: bool,
    pub pin_feet: bool,
    pub symmetry_mode: bool,
    pub can_undo_pose: bool,
    pub can_redo_pose: bool,
    pub is_custom_pose: bool,
    pub macro_contrapposto: f64,
    pub macro_torso_arch: f64,
    // --- Selected Bone Fine-Tuning ---
    pub selected_bone_index: i64,
    #[content]
    pub selected_bone_label: String,
    pub selected_bone_has_x: bool,
    #[content]
    pub selected_bone_x_label: String,
    pub selected_bone_x_min: f64,
    pub selected_bone_x_max: f64,
    pub selected_bone_x_deg: f64,
    pub selected_bone_has_y: bool,
    #[content]
    pub selected_bone_y_label: String,
    pub selected_bone_y_min: f64,
    pub selected_bone_y_max: f64,
    pub selected_bone_y_deg: f64,
    pub selected_bone_has_z: bool,
    #[content]
    pub selected_bone_z_label: String,
    pub selected_bone_z_min: f64,
    pub selected_bone_z_max: f64,
    pub selected_bone_z_deg: f64,
    pub selected_limb_has_pole: bool,
    #[content]
    pub selected_limb_pole_label: String,
    pub selected_limb_pole_deg: f64,
    // --- Custom Saved Pose Library ---
    pub custom_poses: Vec<AnimePosePresetInfo>,
    // --- Reference Photo AI Pose Fitting & Onion-Skin Overlay ---
    pub has_pose_model: bool,
    pub has_hand_model_linked: bool,
    pub downloading_pose_model: bool,
    pub download_pose_progress: f64,
    pub download_pose_progress_pct: i64,
    pub photo_fitting: bool,
    #[content]
    pub photo_status: String,
    pub photo_align_camera: bool,
    pub has_ref_image: bool,
    pub show_ref_overlay: bool,
    pub ref_overlay_opacity: f64,
}

/// HandRef single hand articulation DOF slider (one of 23 anatomical DOFs).
#[value]
pub struct HandRefDofSlider {
    pub index: i64,
    #[content]
    pub finger: String,
    #[content]
    pub joint_id: String,
    #[content]
    pub joint_label: String,
    #[content]
    pub dof_label: String,
    #[content]
    pub label: String,
    pub min_deg: f64,
    pub max_deg: f64,
    pub value_deg: f64,
    pub value_deg_int: i64,
}

/// HandRef single torso articulation DOF slider (one of 27 torso DOFs for fine-tuning).
#[value]
pub struct HandRefTorsoDofSlider {
    pub index: i64,
    #[content]
    pub part_id: String,
    #[content]
    pub part_label: String,
    pub joint_index: i64,
    #[content]
    pub joint_label: String,
    #[content]
    pub label: String,
    pub min_deg: f64,
    pub max_deg: f64,
    pub value_deg: f64,
    pub value_deg_int: i64,
}

/// HandRef preset list item (hand gesture presets or torso pose presets).
#[value]
pub struct HandRefPresetItem {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
}

/// HandRef 3D Hands, Photo Pose Fitting & Garment Cloth Studio state.
#[value]
pub struct HandRefState {
    pub model_loaded: bool,
    #[content]
    pub active_card_id: String,
    // Viewport
    pub studio_viewport_revision: i64,
    pub studio_viewport_url: MediaSource,
    #[content]
    pub active_cloth_backend: String,
    // Subject & interaction
    pub subject: HandRefSubject,
    pub viewport_tool: HandRefViewportTool,
    #[content]
    pub busy_status: String,
    #[content]
    pub error_message: String,
    // Hands (M1)
    pub hands_mode: HandRefHandsMode,
    pub single_side: HandRefHandSide,
    pub edit_side: HandRefHandSide,
    pub hand_style: HandRefHandStyle,
    pub boniness: f64,
    #[content]
    pub active_hand_preset_id: String,
    pub hand_presets: Vec<HandRefPresetItem>,
    pub hand_dof_sliders: Vec<HandRefDofSlider>,
    // Photo hand pose external models (M2 / A2)
    #[content]
    pub models_dir: String,
    pub has_task_model: bool,
    pub has_pose_prior: bool,
    pub has_order_model: bool,
    pub downloading_model: bool,
    pub download_progress: f64,
    pub photo_fitting: bool,
    #[content]
    pub photo_status: String,
    // Garment & torso (M3)
    pub upper_figure: HandRefUpperFigure,
    pub upper_kind: HandRefGarmentKind,
    pub lower_kind: HandRefGarmentKind,
    pub shirt_fit: HandRefShirtFit,
    pub shirt_sleeve: HandRefShirtSleeve,
    pub shirt_unbuttoned_mask: i64,
    pub pleated_length_cm: f64,
    pub pleated_length_int: i64,
    pub fabric_stiffness: f64,
    pub fabric_stiffness_log2: f64,
    #[content]
    pub fabric_stiffness_label: String,
    pub fabric_sharpness: f64,
    pub fabric_sharpness_pct: i64,
    pub wind_speed: f64,
    pub wind_azimuth_deg: f64,
    pub wind_held: bool,
    #[content]
    pub active_torso_preset_id: String,
    pub torso_presets: Vec<HandRefPresetItem>,
    pub selected_torso_joint: i64,
    pub torso_dof_sliders: Vec<HandRefTorsoDofSlider>,
    pub cloth_archive_names: Vec<String>,
    pub cloth_archives: Vec<HandRefPresetItem>,
    #[content]
    pub suggested_archive_name: String,
    #[content]
    pub cloth_archive_status: String,
    pub cloth_sim_running: bool,
    // Shading & lighting
    pub shading_mode: HandRefShadingMode,
    pub skin_tone_index: i64,
    pub bg_index: i64,
    pub notan_threshold: f64,
    pub toon_steps: i64,
    pub line_width: f64,
    pub line_threshold_deg: f64,
    pub line_shade: bool,
    #[content]
    pub light_preset_id: String,
    pub light_azimuth_deg: f64,
    pub light_elevation_deg: f64,
    pub light_intensity: f64,
    pub light_ambient: f64,
    pub light_rim: f64,
    pub camera_fov_deg: f64,
    // Bake output (A1: default bake_include_bg = false -> transparent background)
    pub bake_resolution: HandRefBakeResolution,
    pub bake_include_bg: bool,
}

/// Cube 3D Text single material face slot.
#[value]
pub struct CubeMaterialSlotState {
    pub mode: CubeMaterialMode,
    #[content]
    pub color_hex: String,
    #[content]
    pub gradient_start_hex: String,
    #[content]
    pub gradient_end_hex: String,
    pub repeat: f64,
    pub repeat_y: f64,
    pub offset: f64,
    pub offset_y: f64,
    #[content]
    pub texture_path: String,
}

/// Cube 3D Text single 3D text object.
#[value]
pub struct CubeTextObjectState {
    #[content]
    pub id: String,
    #[content]
    pub content: String,
    #[content]
    pub font_id: String,
    pub size: f64,
    pub depth: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub rot_x: f64,
    pub rot_y: f64,
    pub rot_z: f64,
    pub outline_width: f64,
    pub letter_spacing: f64,
    pub spacing_width: f64,
    pub overlay: CubeOverlayKind,
    pub front: CubeMaterialSlotState,
    pub back: CubeMaterialSlotState,
    pub up: CubeMaterialSlotState,
    pub down: CubeMaterialSlotState,
    pub left: CubeMaterialSlotState,
    pub right: CubeMaterialSlotState,
    pub outline: CubeMaterialSlotState,
}

/// Cube 3D Art Text generator workspace state.
#[value]
pub struct Cube3dTextState {
    pub objects: Vec<CubeTextObjectState>,
    #[content]
    pub selected_object_id: String,
    /// Active selected 3D text object mirrored for direct bidirectional UI binding.
    pub active_object: CubeTextObjectState,
    /// Currently edited material face on the active object.
    pub active_face: CubeMaterialFace,
    /// Active face material slot mirrored for direct bidirectional UI binding.
    pub active_face_slot: CubeMaterialSlotState,
    #[content]
    pub global_font_id: String,
    pub available_fonts: Vec<String>,
    pub font_items: Vec<NamedOption>,
    pub material_presets: Vec<String>,
    #[content]
    pub selected_material_preset: String,
    pub camera_yaw_deg: f64,
    pub camera_pitch_deg: f64,
    pub camera_zoom: f64,
    pub transparent_bg: bool,
    pub ssaa_2x: bool,
    pub trim_transparent: bool,
    pub preview_url: MediaSource,
    #[content]
    pub viewport_id: String,
    pub viewport_revision: i64,
    pub output_width: i64,
    pub output_height: i64,
    pub fov_deg: f64,
    pub export_format: CubeExportFormat,
    #[content]
    pub suggested_export_name: String,
}
