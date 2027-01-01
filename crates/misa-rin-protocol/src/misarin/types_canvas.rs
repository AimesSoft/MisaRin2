//! Workspace, brush, layer, 3D scene, selection, transform, filter, view, color, text, and reference records.

use super::*;
use bern::prelude::*;

/// Summary of an open document tab.
#[value]
pub struct WorkspaceTabSummary {
    #[content]
    pub id: String,
    #[content]
    pub title: String,
    pub width: i64,
    pub height: i64,
    pub dirty: bool,
    #[content]
    pub path: Option<String>,
    pub active: bool,
}

/// Dock panel visibility, layout style, and split ratios.
#[value]
pub struct WorkspacePanelsState {
    pub layout: WorkspaceLayout,
    pub left_panel_open: bool,
    pub right_panel_open: bool,
    pub color_panel_open: bool,
    pub layer_panel_open: bool,
    pub brush_panel_open: bool,
    pub navigator_open: bool,
    pub reference_panel_open: bool,
    pub reference_open_revision: i64,
    pub palette_open_revision: i64,
    pub command_palette_close_revision: i64,
    pub bedrock_panel_open: bool,
    pub sai2_tool_panel_split: f64,
    pub sai2_layer_panel_width_split: f64,
    pub floating_color_panel_height: f64,
    pub sai2_color_panel_height: f64,
}

/// Performance & stroke latency overlay telemetry.
#[value]
pub struct PerfMetrics {
    pub enabled: bool,
    /// Canvas paint/render loop rate. This is not the monitor refresh rate.
    pub fps: f64,
    #[content]
    pub render_fps_label: String,
    pub frame_interval_ms: f64,
    /// Legacy single-core CPU percentage (100 = one full logical CPU).
    pub cpu_percent: f64,
    /// Process CPU usage normalized by the online logical CPU count (0-100).
    pub cpu_machine_percent: f64,
    /// Actual presented/composited frames per second when platform feedback is
    /// available; 0 means unavailable.
    pub presented_fps: f64,
    /// Current output refresh rate in Hz; 0 means unavailable.
    pub display_refresh_hz: f64,
    #[content]
    pub cpu_machine_percent_label: String,
    #[content]
    pub presented_fps_label: String,
    #[content]
    pub display_refresh_label: String,
    pub stroke_latency_ms: f64,
    #[content]
    pub stroke_latency_label: String,
    pub canvas_revision: i64,
}

/// Rendering platform and native presentation backend identity.
#[value]
pub struct RenderDiag {
    /// Platform family (`macOS`, `iOS`, `iPadOS`, `Windows`, `Linux`, `Android`, `Web`).
    #[content]
    pub platform: String,
    /// Active native presentation backend (empty until reported by the canvas surface).
    #[content]
    pub backend: String,
}

/// Stable inputs for native canvases, key bindings and tool menus. Bern
/// observes a whole record, so keep slider values and frame samples out.
#[value]
pub struct CanvasControls {
    pub active_tool: CanvasTool,
    pub curve_point_count: i64,
    pub touch_drawing_enabled: bool,
    pub block_ui_touch_while_drawing: bool,
    pub stylus_pressure_enabled: bool,
    pub perf_overlay_enabled: bool,
}

/// Display mode for the top-left touch floating quick-action bar on the canvas.
#[value]
pub enum TouchActionBarMode {
    #[label(tr! { "zh-Hans" => "自动（触屏）", "zh-Hant" => "自動（觸控）", "en" => "Auto (Touch)", "ja" => "自動（タッチ）", "ko" => "자동(터치)" })]
    Auto,
    #[label(tr! { "zh-Hans" => "始终显示", "zh-Hant" => "始終顯示", "en" => "Always", "ja" => "常に表示", "ko" => "항상 표시" })]
    Always,
    #[label(tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" })]
    Off,
}

/// Virtual keyboard modifier toggles exposed to touch/tablet canvas floating buttons.
#[value]
pub enum TouchModifierKind {
    #[label(tr! { "zh-Hans" => "Shift", "zh-Hant" => "Shift", "en" => "Shift", "ja" => "Shift", "ko" => "Shift" })]
    Shift,
    #[label(tr! { "zh-Hans" => "Alt", "zh-Hant" => "Alt", "en" => "Alt", "ja" => "Alt", "ko" => "Alt" })]
    Alt,
    #[label(tr! { "zh-Hans" => "Ctrl", "zh-Hant" => "Ctrl", "en" => "Ctrl", "ja" => "Ctrl", "ko" => "Ctrl" })]
    Ctrl,
}

/// Lightweight, discrete state for the touch-mode top-left canvas quick-action bar.
/// Kept isolated from continuous sliders/perf counters so Bern never rebuilds it during strokes.
#[value]
pub struct TouchAssistState {
    pub bar_mode: TouchActionBarMode,
    pub shift_active: bool,
    pub alt_active: bool,
    pub ctrl_active: bool,
    pub polygon_selection_point_count: i64,
    pub perspective_pen_has_anchor: bool,
    pub has_brush_line_anchor: bool,
    pub vector_pen_anchor_count: i64,
    pub vector_pen_closed: bool,
    pub has_clipboard: bool,
    pub clipboard_revision: i64,
}

/// Displayed diameter of the selected tool. Its readout is sampled on the
/// display clock, independently of synchronous commands and the CLI state.
#[value]
pub struct BrushSizeDisplay {
    pub size: f64,
    pub pos: f64,
    #[content]
    pub label: String,
}

/// Non-size settings used alongside a diameter track. Keeping the sliders
/// out of this record avoids rebuilding sibling controls on each sample.
#[value]
pub struct BrushOptions {
    pub global_eraser_mode: bool,
    pub stabilizer_strength: f64,
    pub stabilizer_pct: i64,
    pub streamline_enabled: bool,
    pub simulate_pressure: bool,
    pub spray_mode: SprayMode,
    pub smudge_strength: f64,
    pub smudge_strength_pct: i64,
    pub smudge_softness: f64,
    pub smudge_softness_pct: i64,
    pub liquify_mode: LiquifyMode,
    pub liquify_size_pressure: bool,
    pub liquify_strength_pressure: bool,
    pub liquify_hardness: f64,
    pub liquify_hardness_pct: i64,
    pub liquify_strength: f64,
    pub liquify_strength_pct: i64,
    pub liquify_softness: f64,
    pub liquify_softness_pct: i64,
    pub liquify_mix: f64,
    pub liquify_blend_pct: i64,
    pub selection_shape: SelectionShape,
    pub selection_additive: bool,
    pub selection_subtract: bool,
    pub lasso_mask_enabled: bool,
    pub selection_pen_mode: SelectionPenMode,
    pub selection_pen_pressure_enabled: bool,
    pub vector_pen_mode: VectorPenMode,
    pub vector_pen_rubber_band: bool,
    pub vector_pen_auto_add_delete: bool,
}

/// Built-in or custom bucket plaid texture preset item.
#[value]
pub struct BucketPlaidPresetItem {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub is_custom: bool,
    #[content]
    pub structure_id: String,
    #[content]
    pub base_hex: String,
    #[content]
    pub primary_hex: String,
    #[content]
    pub secondary_hex: String,
    #[content]
    pub accent_hex: String,
    pub default_tile_size: f64,
    pub default_twill: bool,
    pub preview_image: MediaSource,
}

/// Custom bucket plaid preset editor dialog state.
#[value]
pub struct PlaidEditorState {
    pub open: bool,
    #[content]
    pub editing_preset_id: String,
    pub editing_is_custom: bool,
    #[content]
    pub name: String,
    #[content]
    pub structure_id: String,
    #[content]
    pub base_hex: String,
    #[content]
    pub primary_hex: String,
    #[content]
    pub secondary_hex: String,
    #[content]
    pub accent_hex: String,
    pub base_argb: i64,
    pub primary_argb: i64,
    pub secondary_argb: i64,
    pub accent_argb: i64,
    pub tile_size: f64,
    pub twill: bool,
    pub preview_image: MediaSource,
    #[content]
    pub error_message: String,
}

/// Complete parameter set for all 17 tools.
#[value]
pub struct ToolSettings {
    pub active_tool: CanvasTool,
    pub pen_size: f64,
    #[content]
    pub pen_size_label: String,
    pub pen_size_pos: f64,
    pub pen_slider_range: StrokeSliderRange,
    pub eraser_size: f64,
    #[content]
    pub eraser_size_label: String,
    pub eraser_size_pos: f64,
    pub eraser_slider_range: StrokeSliderRange,
    pub global_eraser_mode: bool,
    pub stabilizer_strength: f64,
    pub stabilizer_pct: i64,
    pub streamline_enabled: bool,
    pub streamline_strength: f64,
    pub streamline_pct: i64,
    pub stylus_pressure_enabled: bool,
    pub stylus_pressure_curve: f64,
    pub brush_cursor_follows_pressure: bool,
    pub eyedropper_ignore_layer_effects: bool,
    pub touch_drawing_enabled: bool,
    pub block_ui_touch_while_drawing: bool,
    pub simulate_pressure: bool,
    pub pen_antialias_level: i64,
    pub spray_size: f64,
    #[content]
    pub spray_size_label: String,
    pub spray_size_pos: f64,
    pub spray_slider_range: StrokeSliderRange,
    pub spray_mode: SprayMode,
    pub spray_texture: SprayTexture,
    pub spray_flow: i64,
    pub spray_flow_pos: f64,
    pub spray_hardness: i64,
    pub spray_hardness_pos: f64,
    pub spray_screentone_spacing: f64,
    pub spray_screentone_spacing_pos: f64,
    #[content]
    pub spray_screentone_spacing_label: String,
    pub spray_screentone_angle: i64,
    pub spray_screentone_angle_value: f64,
    pub spray_screentone_angle_pos: f64,
    pub spray_screentone_softness: i64,
    pub spray_screentone_softness_pos: f64,
    pub spray_texture_preview_url: MediaSource,
    pub spray_solid_preview_url: MediaSource,
    pub spray_screentone_preview_url: MediaSource,
    pub scatter_size: f64,
    #[content]
    pub scatter_size_label: String,
    pub scatter_size_pos: f64,
    pub scatter_slider_range: StrokeSliderRange,
    pub scatter_texture: ScatterTexture,
    pub scatter_particle_size: i64,
    pub scatter_particle_size_value: f64,
    pub scatter_particle_size_pos: f64,
    pub scatter_density: i64,
    pub scatter_density_pos: f64,
    pub scatter_size_jitter: i64,
    pub scatter_size_jitter_pos: f64,
    pub scatter_rotation_jitter: i64,
    pub scatter_rotation_jitter_pos: f64,
    pub scatter_angle: i64,
    pub scatter_angle_pos: f64,
    pub scatter_opacity_jitter: i64,
    pub scatter_opacity_jitter_pos: f64,
    pub scatter_hue_jitter: i64,
    pub scatter_hue_jitter_pos: f64,
    pub scatter_lightness_jitter: i64,
    pub scatter_lightness_jitter_pos: f64,
    pub scatter_aspect_ratio: i64,
    pub scatter_aspect_ratio_pos: f64,
    pub scatter_texture_preview_url: MediaSource,
    pub scatter_circle_preview_url: MediaSource,
    pub scatter_leaf_preview_url: MediaSource,
    pub smudge_size: f64,
    pub smudge_size_pos: f64,
    pub smudge_strength: f64,
    pub smudge_strength_pct: i64,
    pub smudge_softness: f64,
    pub smudge_softness_pct: i64,
    pub liquify_size: f64,
    pub liquify_size_pos: f64,
    pub grab_size: f64,
    pub grab_size_pos: f64,
    pub liquify_mode: LiquifyMode,
    pub liquify_size_pressure: bool,
    pub liquify_strength_pressure: bool,
    pub liquify_hardness: f64,
    pub liquify_hardness_pct: i64,
    pub liquify_strength: f64,
    pub liquify_strength_pct: i64,
    pub liquify_softness: f64,
    pub liquify_softness_pct: i64,
    pub liquify_mix: f64,
    pub liquify_blend_pct: i64,
    pub shape_variant: ShapeVariant,
    pub shape_origin: ShapeOrigin,
    pub shape_filled: bool,
    pub enclose_mode: EncloseMode,
    pub enclose_ignore_exterior: bool,
    pub enclose_target: EncloseTarget,
    pub enclose_tolerance: i64,
    pub enclose_tolerance_pos: f64,
    pub enclose_gap: i64,
    pub enclose_gap_pos: f64,
    pub enclose_expand: i64,
    pub enclose_expand_pos: f64,
    pub enclose_antialias: i64,
    pub enclose_all_layers: bool,
    pub enclose_canvas_edge: bool,
    pub bucket_tolerance: i64,
    pub bucket_tolerance_pos: f64,
    pub bucket_fill_gap: i64,
    pub bucket_gap_pos: f64,
    pub bucket_antialias_level: i64,
    pub bucket_sample_all_layers: bool,
    pub bucket_contiguous: bool,
    pub bucket_swallow_color_line: bool,
    pub bucket_swallow_mode: SwallowColorLineMode,
    pub bucket_texture: BucketTexture,
    pub bucket_pattern_size: f64,
    pub bucket_pattern_size_pos: f64,
    #[content]
    pub bucket_pattern_size_label: String,
    pub bucket_pattern_density: i64,
    pub bucket_pattern_density_value: f64,
    pub bucket_pattern_density_pos: f64,
    pub bucket_texture_preview_url: MediaSource,
    pub bucket_solid_preview_url: MediaSource,
    pub bucket_screentone_preview_url: MediaSource,
    pub bucket_manga_grid_preview_url: MediaSource,
    pub bucket_plaid_available: bool,
    #[content]
    pub bucket_plaid_preset_id: String,
    #[content]
    pub bucket_plaid_preset_name: String,
    pub bucket_plaid_tile_size: f64,
    pub bucket_plaid_tile_size_pos: f64,
    pub bucket_plaid_angle_deg: f64,
    pub bucket_plaid_angle_pos: f64,
    pub bucket_plaid_color_mode: PlaidColorMode,
    pub bucket_plaid_twill: bool,
    pub bucket_plaid_drag_scale: bool,
    pub bucket_plaid_preview: MediaSource,
    pub bucket_plaid_presets: Vec<BucketPlaidPresetItem>,
    pub bucket_drag_active: bool,
    pub color_line_argb: i64,
    pub magic_wand_tolerance: i64,
    pub wand_tolerance_pos: f64,
    pub selection_shape: SelectionShape,
    pub selection_additive: bool,
    pub selection_subtract: bool,
    pub lasso_mask_enabled: bool,
    pub selection_pen_mode: SelectionPenMode,
    pub selection_pen_size: f64,
    pub selection_pen_size_pos: f64,
    pub selection_pen_pressure_enabled: bool,
    pub layer_adjust_crop_outside: bool,
    pub curve_point_count: i64,
    pub vector_pen_mode: VectorPenMode,
    pub vector_pen_rubber_band: bool,
    pub vector_pen_auto_add_delete: bool,
    pub vector_pen_anchor_count: i64,
    pub vector_pen_closed: bool,
}

/// Complete 23+ attribute brush preset descriptor.
#[value]
pub struct BrushPresetInfo {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub is_builtin: bool,
    pub shape: BrushShapeKind,
    #[content]
    pub shape_id: String,
    #[content]
    pub author: String,
    #[content]
    pub version: String,
    pub spacing: f64,
    pub hardness: f64,
    pub flow: f64,
    pub scatter: f64,
    pub random_rotation: bool,
    pub smooth_rotation: bool,
    pub rotation_jitter: f64,
    pub antialias_level: i64,
    pub hollow_enabled: bool,
    pub hollow_ratio: f64,
    pub hollow_erase_occluded_parts: bool,
    /// Legacy brush-file metadata, preserved on import and export only.
    pub auto_sharp_taper: bool,
    pub snap_to_pixel: bool,
    pub screentone_enabled: bool,
    pub screentone_spacing: f64,
    pub screentone_dot_size: f64,
    pub screentone_rotation: f64,
    pub screentone_softness: f64,
    pub screentone_shape: BrushShapeKind,
    pub ratio: f64,
    pub hfade: f64,
    pub vfade: f64,
    pub spikes: i64,
    pub density: f64,
    pub randomness: f64,
    pub use_auto_spacing: bool,
    pub auto_spacing_coeff: f64,
    pub isotropic_spacing: bool,
    pub paint_mode: i64,
    pub creamy_alpha_darken: bool,
    pub opacity: f64,
    pub size_dynamics_enabled: bool,
    #[content]
    pub size_curve: String,
    #[content]
    pub size_sensor: String,
    pub opacity_dynamics_enabled: bool,
    #[content]
    pub opacity_curve: String,
    #[content]
    pub opacity_sensor: String,
    pub flow_dynamics_enabled: bool,
    #[content]
    pub flow_curve: String,
    #[content]
    pub flow_sensor: String,
    pub softness_dynamics_enabled: bool,
    #[content]
    pub softness_curve: String,
    #[content]
    pub softness_sensor: String,
    pub rotation_dynamics_enabled: bool,
    #[content]
    pub rotation_curve: String,
    #[content]
    pub rotation_sensor: String,
    pub ratio_dynamics_enabled: bool,
    #[content]
    pub ratio_curve: String,
    #[content]
    pub ratio_sensor: String,
    pub curve_combine_mode: i64,
    pub blend_mode: BlendMode,
    pub masked_brush_enabled: bool,
    pub masked_brush_shape: i64,
    #[content]
    pub masked_brush_shape_id: String,
    pub masked_brush_size_scale: f64,
    pub masked_brush_hardness: f64,
    pub masked_brush_ratio: f64,
    pub masked_brush_rotation: f64,
    pub masked_brush_rotation_jitter: f64,
    pub masked_brush_scatter: f64,
    pub masked_brush_blend_mode: i64,
    pub masked_brush_opacity: f64,
    pub pattern_enabled: bool,
    #[content]
    pub pattern_id: String,
    pub pattern_scale: f64,
    pub pattern_strength: f64,
    pub pattern_mode: i64,
    pub pattern_invert: bool,
    pub spacing_dynamics_enabled: bool,
    #[content]
    pub spacing_curve: String,
    #[content]
    pub spacing_sensor: String,
    pub scatter_dynamics_enabled: bool,
    #[content]
    pub scatter_curve: String,
    #[content]
    pub scatter_sensor: String,
    pub color_dynamics_enabled: bool,
    pub hue_jitter: f64,
    pub saturation_jitter: f64,
    pub value_jitter: f64,
    pub hue_dynamics_enabled: bool,
    #[content]
    pub hue_curve: String,
    #[content]
    pub hue_sensor: String,
    pub saturation_dynamics_enabled: bool,
    #[content]
    pub saturation_curve: String,
    #[content]
    pub saturation_sensor: String,
    pub value_dynamics_enabled: bool,
    #[content]
    pub value_curve: String,
    #[content]
    pub value_sensor: String,
    pub preview_url: MediaSource,
    pub active_preview_url: MediaSource,
    pub is_modified: bool,
    pub is_eraser: bool,
    pub smudge_enabled: bool,
    pub smudge_rate: f64,
    pub color_rate: f64,
    pub smudge_dulling: bool,
    pub smudge_overlay: bool,
    #[content]
    pub source_engine: String,
    #[content]
    pub pack_id: String,
    #[content]
    pub pack_name: String,
}

/// Built-in or custom brush tip shape descriptor.
#[value]
pub struct BrushShapeInfo {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub is_builtin: bool,
    #[content]
    pub file_type: String,
    pub tip_preview_url: MediaSource,
}

/// Built-in or custom brush paper pattern texture descriptor.
#[value]
pub struct BrushPatternInfo {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub is_builtin: bool,
    pub preview_url: MediaSource,
}

/// Layer stack item shown in the layers panel.
#[value]
pub struct LayerSummary {
    /// Zero-based row in the visible, top-to-bottom layer stack.
    pub stack_index: i64,
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub visible: bool,
    /// Effective visibility taking ancestor groups into account.
    pub effective_visible: bool,
    pub opacity: f64,
    pub opacity_pct: i64,
    pub locked: bool,
    /// Effective lock state taking ancestor groups into account.
    pub effective_locked: bool,
    pub alpha_lock: bool,
    pub clipping_mask: bool,
    pub blend_mode: BlendMode,
    pub is_group: bool,
    pub expanded: bool,
    pub depth: i64,
    pub child_count: i64,
    #[content]
    pub parent_id: String,
    pub is_text: bool,
    pub is_3d: bool,
    pub is_vector: bool,
    pub vector_stroke_count: i64,
    pub scene3d_missing_asset: bool,
    pub selected: bool,
    pub is_selection_first: bool,
    pub thumbnail_url: MediaSource,
}

/// Summary of a single UV-space 2D paint sublayer inside a 3D layer.
#[value]
pub struct Scene3dPaintSublayerSummary {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub visible: bool,
    pub opacity: f64,
    pub opacity_pct: i64,
    pub is_active: bool,
    pub locked: bool,
    pub base_locked: bool,
}

/// Summary of a camera preset exposed by a 3D layer.
#[value]
pub struct Scene3dCameraPresetSummary {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub fov_deg: f64,
}

/// Summary of a saved 3D character template in the local template library.
#[value]
pub struct Scene3dTemplateSummary {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    #[content]
    pub asset_display_name: String,
    pub thumb_url: MediaSource,
    #[content]
    pub thumb_path: String,
}

/// Summary of a node in the active 3D layer's multi-node scene graph.
#[value]
pub struct Scene3dNodeSummary {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    /// `"body_figure"` | `"head"` | `"attachment"`
    #[content]
    pub kind: String,
    /// Parent node id (empty string if root).
    #[content]
    pub parent_id: String,
    /// `"root"` | `"head"` | `"crown"` | `"nose"` | `"left_ear"` | `"right_ear"` | `"neck"` | `"bone:<name>"`
    #[content]
    pub attach_anchor: String,
    pub visible: bool,
    pub tx: f64,
    pub ty: f64,
    pub tz: f64,
    pub rx_deg: f64,
    pub ry_deg: f64,
    pub rz_deg: f64,
    pub sx: f64,
    pub sy: f64,
    pub sz: f64,
}

/// Summary of a switchable 3D model variant exposed by a 3D plugin.
#[value]
pub struct Scene3dModelOption {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
    #[content]
    pub asset_rel_path: String,
    #[content]
    pub meta_rel_path: String,
    pub active: bool,
}

/// Mirrored state of the currently active 3D layer (for canvas floating HUD & controls).
#[value]
pub struct ActiveScene3dState {
    pub active: bool,
    #[content]
    pub layer_id: String,
    #[content]
    pub asset_display_name: String,
    #[content]
    pub asset_rel_path: String,
    pub has_model_switcher: bool,
    pub model_options: Vec<Scene3dModelOption>,
    pub missing_asset: bool,
    #[content]
    pub missing_plugin_id: String,
    pub orbit_mode: bool,
    pub has_view_morphs: bool,
    pub has_style_morphs: bool,
    pub has_feature_morphs: bool,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub roll_deg: f64,
    pub fov_deg: f64,
    pub distance: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub model_scale: f64,
    pub manga_perspective: f64,
    /// `0=Cel, 1=Sketch, 2=Sculpt, 3=Shaded, 4=Gouraud, 5=Phong, 6=Realistic, 7=Notan, 8=LineArt`
    pub shading_mode: i64,
    /// `"cel"|"sketch"|"sculpt"|"shaded"|"gouraud"|"phong"|"realistic"|"notan"|"lineart"`
    #[content]
    pub shading_mode_name: String,
    pub light_preset: i64,
    pub light_azimuth_deg: f64,
    pub light_elevation_deg: f64,
    pub key_light_enabled: bool,
    #[content]
    pub key_light_color: String,
    pub key_light_intensity: f64,
    pub fill_light_enabled: bool,
    pub fill_light_azimuth_deg: f64,
    pub fill_light_elevation_deg: f64,
    #[content]
    pub fill_light_color: String,
    pub fill_light_intensity: f64,
    pub cast_shadows: bool,
    pub shadow_softness: f64,
    pub shadow_strength: f64,
    #[content]
    pub mat_base_color: String,
    pub mat_opacity: f64,
    pub mat_roughness: f64,
    pub mat_metallic: f64,
    #[content]
    pub mat_glow_color: String,
    pub mat_glow_strength: f64,
    pub mat_ao_strength: f64,
    pub mat_normal_strength: f64,
    pub show_outline: bool,
    pub outline_width: f64,
    pub notan_threshold: f64,
    pub line_width: f64,
    pub line_threshold_deg: f64,
    pub line_shade: bool,
    pub toon_steps: i64,
    pub show_base_texture: bool,
    pub show_shading: bool,
    pub view_morph_enabled: bool,
    pub view_morph_strength: f64,
    pub guide_mode: i64,
    pub guide_opacity: f64,
    pub guide_opacity_pct: i64,
    pub guide_above_paint: bool,
    pub guide_show_center_line: bool,
    pub guide_show_plane_break: bool,
    pub guide_show_neck_planes: bool,
    pub symmetry_x: bool,
    pub panel_expanded: bool,
    // --- Face Mixer (9 styles + limit) ---
    pub mix_realistic: f64,
    pub mix_manga_soft: f64,
    pub mix_manga_hard: f64,
    pub mix_anime_soft: f64,
    pub mix_anime_hard: f64,
    pub mix_toon_soft: f64,
    pub mix_tough: f64,
    pub mix_chibi: f64,
    pub limit_face_mixer: bool,
    // --- 7-part Facial Features + Independent Head/Neck Direction ---
    /// `"head"|"direction"|"eyebrows"|"eyes"|"nose"|"mouth"|"ears"|"neck"`
    #[content]
    pub selected_feature_part: String,
    /// `"both"|"left"|"right"`
    #[content]
    pub selected_feature_side: String,
    /// Active part+side scalar sliders (0..6 values depending on `selected_feature_part`).
    pub feat_v0: f64,
    pub feat_v1: f64,
    pub feat_v2: f64,
    pub feat_v3: f64,
    pub feat_v4: f64,
    pub feat_v5: f64,
    pub head_scale_x: f64,
    pub head_scale_y: f64,
    pub head_scale_z: f64,
    pub head_dir_tilt_deg: f64,
    pub head_dir_angle_deg: f64,
    pub head_dir_side_tilt_deg: f64,
    #[content]
    pub facial_features_json: String,
    // --- Quad View (All Sides View) ---
    pub quad_view_open: bool,
    pub quad_view_version: i64,
    pub quad_view_current_url: MediaSource,
    pub quad_view_front_url: MediaSource,
    pub quad_view_side_url: MediaSource,
    pub quad_view_top_url: MediaSource,
    // --- Canvas 3D Gizmo ---
    /// `"none"|"rotate"|"scale"|"translate"`
    #[content]
    pub gizmo_mode: String,
    // --- Multi-Node Scene Graph & Body Figure Attachment ---
    pub attached_to_body_figure: bool,
    pub show_parent_figure_head: bool,
    pub nodes: Vec<Scene3dNodeSummary>,
    // --- Character Templates ---
    pub templates: Vec<Scene3dTemplateSummary>,
    // --- Paint Sublayers & Camera Presets ---
    #[content]
    pub active_paint_layer_id: String,
    pub paint_layers: Vec<Scene3dPaintSublayerSummary>,
    pub camera_presets: Vec<Scene3dCameraPresetSummary>,
}

/// Photoshop-aligned Color Range selection source mode.
#[value]
pub enum ColorRangeSelectMode {
    #[label(tr! { "zh-Hans" => "取样颜色", "zh-Hant" => "取樣顏色", "en" => "Sampled Colors", "ja" => "指定色域", "ko" => "샘플링된 색상" })]
    SampledColors,
    #[label(tr! { "zh-Hans" => "红色", "zh-Hant" => "紅色", "en" => "Reds", "ja" => "レッド系", "ko" => "빨강 계열" })]
    Reds,
    #[label(tr! { "zh-Hans" => "黄色", "zh-Hant" => "黃色", "en" => "Yellows", "ja" => "イエロー系", "ko" => "노랑 계열" })]
    Yellows,
    #[label(tr! { "zh-Hans" => "绿色", "zh-Hant" => "綠色", "en" => "Greens", "ja" => "グリーン系", "ko" => "녹색 계열" })]
    Greens,
    #[label(tr! { "zh-Hans" => "青色", "zh-Hant" => "青色", "en" => "Cyans", "ja" => "シアン系", "ko" => "시안 계열" })]
    Cyans,
    #[label(tr! { "zh-Hans" => "蓝色", "zh-Hant" => "藍色", "en" => "Blues", "ja" => "ブルー系", "ko" => "파랑 계열" })]
    Blues,
    #[label(tr! { "zh-Hans" => "洋红", "zh-Hant" => "洋紅", "en" => "Magentas", "ja" => "マゼンタ系", "ko" => "마젠타 계열" })]
    Magentas,
    #[label(tr! { "zh-Hans" => "高光", "zh-Hant" => "亮部", "en" => "Highlights", "ja" => "ハイライト", "ko" => "밝은 영역" })]
    Highlights,
    #[label(tr! { "zh-Hans" => "中间调", "zh-Hant" => "中間調", "en" => "Midtones", "ja" => "中間調", "ko" => "중간 영역" })]
    Midtones,
    #[label(tr! { "zh-Hans" => "阴影", "zh-Hant" => "陰影", "en" => "Shadows", "ja" => "シャドウ", "ko" => "어두운 영역" })]
    Shadows,
    #[label(tr! { "zh-Hans" => "肤色", "zh-Hant" => "膚色", "en" => "Skin Tones", "ja" => "スキントーン", "ko" => "피부 톤" })]
    SkinTones,
}

/// Eyedropper interaction mode while Color Range session is active.
#[value]
pub enum ColorRangeEyedropperMode {
    #[label(tr! { "zh-Hans" => "取样", "zh-Hant" => "取樣", "en" => "Sample", "ja" => "スポイト", "ko" => "샘플" })]
    Sample,
    #[label(tr! { "zh-Hans" => "添加到取样", "zh-Hant" => "加入取樣", "en" => "Add to Sample", "ja" => "色を追加", "ko" => "샘플에 추가" })]
    Add,
    #[label(tr! { "zh-Hans" => "从取样中减去", "zh-Hant" => "從取樣中減去", "en" => "Subtract from Sample", "ja" => "色を削除", "ko" => "샘플에서 빼기" })]
    Subtract,
}

/// Live canvas overlay preview mode while Color Range session is active.
#[value]
pub enum ColorRangePreviewMode {
    #[label(tr! { "zh-Hans" => "无", "zh-Hant" => "無", "en" => "None", "ja" => "なし", "ko" => "없음" })]
    None,
    #[label(tr! { "zh-Hans" => "灰度", "zh-Hant" => "灰階", "en" => "Grayscale", "ja" => "グレースケール", "ko" => "회색 음영" })]
    Grayscale,
    #[label(tr! { "zh-Hans" => "黑色杂边", "zh-Hant" => "黑色雜邊", "en" => "Black Matte", "ja" => "黒マット", "ko" => "검정 매트" })]
    BlackMatte,
    #[label(tr! { "zh-Hans" => "白色杂边", "zh-Hant" => "白色雜邊", "en" => "White Matte", "ja" => "白マット", "ko" => "흰색 매트" })]
    WhiteMatte,
    #[label(tr! { "zh-Hans" => "快速蒙版", "zh-Hant" => "快速遮色片", "en" => "Quick Mask", "ja" => "クイックマスク", "ko" => "빠른 마스크" })]
    QuickMask,
}

/// Embedded preview thumbnail mode inside the Color Range dialog.
#[value]
pub enum ColorRangeThumbView {
    #[label(tr! { "zh-Hans" => "选择范围", "zh-Hant" => "選擇範圍", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" })]
    Selection,
    #[label(tr! { "zh-Hans" => "图像", "zh-Hant" => "影像", "en" => "Image", "ja" => "画像", "ko" => "이미지" })]
    Image,
}

/// Active selection mask summary.
#[value]
pub struct SelectionState {
    pub has_selection: bool,
    pub bounds_x: i64,
    pub bounds_y: i64,
    pub bounds_w: i64,
    pub bounds_h: i64,
}

/// Live crop controls. Width and height are the pixel bounds, never resampling inputs.
#[value]
pub struct CropViewState {
    pub active: bool,
    pub width: i64,
    pub height: i64,
    pub ratio: CropRatio,
    pub ratio_width: i64,
    pub ratio_height: i64,
    pub guide: CropGuide,
    pub straighten: bool,
    pub delete_pixels: bool,
    #[content]
    pub size_label: String,
}

/// 10-handle free transform interactive state.
#[value]
pub struct FreeTransformViewState {
    pub active: bool,
    pub translate_x: f64,
    pub translate_y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotation_deg: f64,
    #[content]
    pub active_handle: String,
}

/// Real-time filter preview session parameters.
#[value]
pub struct FilterSessionState {
    pub active: bool,
    pub kind: FilterKind,
    pub edge_softening_level: i64,
    pub line_narrow_px: f64,
    pub fill_expand_px: f64,
    pub gaussian_blur_radius: f64,
    pub leak_removal_px: i64,
    pub hue: f64,
    pub saturation: f64,
    pub lightness: f64,
    pub brightness: f64,
    pub contrast: f64,
    pub bw_black: f64,
    pub bw_white: f64,
    pub bw_midtone: f64,
    pub binarize_threshold: i64,
    pub color_range_current_colors: i64,
    pub color_range_target_colors: i64,
    pub is_preview_pending: bool,
}

/// Interactive Photoshop-aligned Color Range selection session state.
#[value]
pub struct ColorRangeSessionState {
    pub active: bool,
    pub select_mode: ColorRangeSelectMode,
    pub eyedropper_mode: ColorRangeEyedropperMode,
    pub fuzziness: i64,
    pub localized_clusters: bool,
    pub localized_range: i64,
    pub range_min: i64,
    pub range_max: i64,
    pub invert: bool,
    pub preview_mode: ColorRangePreviewMode,
    pub thumb_view: ColorRangeThumbView,
    pub preview_url: MediaSource,
    pub sample_count: i64,
    pub subtract_count: i64,
    #[content]
    pub active_sample_hex: String,
    pub selected_percent: i64,
}

/// Canvas viewport transform & display proof toggles.
#[value]
pub struct ViewTransformState {
    pub zoom: f64,
    pub zoom_pos: f64,
    pub zoom_pct: i64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub rotation_deg: f64,
    pub rotation_deg_int: i64,
    pub pixel_grid_visible: bool,
    pub black_white_preview: bool,
    pub mirror_preview: bool,
    pub tile_preview: bool,
    pub navigator_thumbnail_url: MediaSource,
}

/// 1/2/3-point perspective ruler state.
#[value]
pub struct PerspectiveState {
    pub mode: PerspectiveMode,
    pub enabled: bool,
    pub visible: bool,
    pub horizon_y: f64,
    pub vp1_x: f64,
    pub vp1_y: f64,
    pub vp2_x: f64,
    pub vp2_y: f64,
    pub vp3_x: f64,
    pub vp3_y: f64,
    pub snap_tolerance_deg: f64,
}

/// Canvas painting symmetry ruler state.
#[value]
pub struct SymmetryState {
    pub mode: SymmetryMode,
    pub enabled: bool,
    pub visible: bool,
    pub axis_x: f64,
    pub axis_y: f64,
    pub radial_count: i64,
}

/// Structured swatch entry with deterministic cached PNG image URL.
#[value]
pub struct PaletteSwatchInfo {
    #[content]
    pub id: String,
    pub index: i64,
    pub argb: i64,
    #[content]
    pub hex: String,
    #[content]
    pub name: String,
    #[content]
    pub category: String,
    #[content]
    pub group: String,
    #[content]
    pub tone: String,
    #[content]
    pub tone_label: String,
    #[content]
    pub tooltip: String,
    pub image_url: MediaSource,
}

#[value]
pub struct PaletteCategoryInfo {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
}

/// A single set of related shades, retaining the source palette indices.
#[value]
pub struct PaletteGroupInfo {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub swatches: Vec<PaletteSwatchInfo>,
}

/// Floating swatch palette card.
#[value]
pub struct PaletteCardInfo {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub is_builtin: bool,
    #[content]
    pub pack_id: String,
    pub color_count: i64,
    pub colors_argb: Vec<i64>,
    pub colors_hex: Vec<String>,
    pub swatches: Vec<PaletteSwatchInfo>,
    pub has_groups: bool,
    pub categories: Vec<PaletteCategoryInfo>,
    #[content]
    pub selected_category: String,
    pub groups: Vec<PaletteGroupInfo>,
    pub show_tone_header: bool,
    pub editing_swatch: Option<PaletteSwatchInfo>,
    pub pos_x: f64,
    pub pos_y: f64,
}

/// Primary/secondary colors, picker mode, cel lines, recent colors & palette cards.
#[value]
pub struct ColorState {
    pub primary_argb: i64,
    #[content]
    pub primary_hex: String,
    pub primary_r: i64,
    pub primary_g: i64,
    pub primary_b: i64,
    pub primary_a: i64,
    pub primary_h: f64,
    pub primary_s: f64,
    pub primary_v: f64,
    pub secondary_argb: i64,
    #[content]
    pub secondary_hex: String,
    pub picker_mode: ColorPickerMode,
    pub cel_red_argb: i64,
    pub cel_blue_argb: i64,
    pub cel_green_argb: i64,
    pub recent_colors_argb: Vec<i64>,
    pub recent_colors_hex: Vec<String>,
    pub recent_swatches: Vec<PaletteSwatchInfo>,
    pub palette_revision: i64,
    pub palette_cards: Vec<PaletteCardInfo>,
    #[content]
    pub active_palette_id: String,
    #[content]
    pub active_palette_name: String,
    pub active_palette_is_builtin: bool,
    pub active_palette_color_count: i64,
    pub active_palette_swatches: Vec<PaletteSwatchInfo>,
    pub palette_tones: Vec<PaletteCategoryInfo>,
    pub palette_extract_count: i64,
}

/// Simple named option item for `Picker` / `ForEach` lists (e.g. font families).
#[value]
pub struct NamedOption {
    #[content]
    pub name: String,
}

/// Single searchable item returned by the Command Palette query.
#[value]
pub struct CommandPaletteEntry {
    #[content]
    pub id: String,
    #[content]
    pub title: String,
    #[content]
    pub category: String,
    #[content]
    pub shortcut: String,
    pub enabled: bool,
    #[content]
    pub special_kind: String,
}

/// Horizontal & vertical manga text tool state.
#[value]
pub struct TextToolState {
    pub session_active: bool,
    pub session_seq: i64,
    #[content]
    pub editing_layer_id: Option<String>,
    #[content]
    pub text: String,
    pub origin_x: f64,
    pub origin_y: f64,
    #[content]
    pub font_family: String,
    pub font_size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub align: TextAlign,
    pub orientation: TextOrientation,
    pub antialias: bool,
    pub stroke_enabled: bool,
    pub stroke_width: f64,
    pub stroke_color_argb: i64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub rotation_deg: f64,
    pub box_width: Option<f64>,
    pub box_height: Option<f64>,
    pub is_box_mode: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_preedit: bool,
    pub available_fonts: Vec<String>,
    pub font_items: Vec<NamedOption>,
}

/// Floating reference image card.
#[value]
pub struct ReferenceCardInfo {
    #[content]
    pub id: String,
    #[content]
    pub title: String,
    pub image_url: MediaSource,
    pub img_width: i64,
    pub img_height: i64,
    pub revision: i64,
    pub pos_x: f64,
    pub pos_y: f64,
    pub width: f64,
    pub height: f64,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
}
