//! Root `misarin` application state snapshot.

use super::*;
use bern::prelude::*;

#[state]
pub struct State {
    /// Active document display name.
    #[content]
    pub document_title: String,
    /// Suggested default filename when saving/saving-as a `.rin` project.
    #[content]
    pub suggested_save_rin_name: String,
    /// Suggested default filename when exporting raster/vector artwork (`.png` / `.webp` / `.svg`).
    #[content]
    pub suggested_export_artwork_name: String,
    /// Suggested default filename when exporting a Photoshop `.psd` document.
    #[content]
    pub suggested_export_psd_name: String,
    /// Suggested default filename when exporting a PaintTool SAI2 `.sai2` document.
    #[content]
    pub suggested_export_sai2_name: String,
    /// Active canvas width in pixels.
    pub canvas_width: i64,
    /// Active canvas height in pixels.
    pub canvas_height: i64,
    /// Whether the Rust painting engine has been initialized.
    pub engine_ready: bool,
    /// Whether the app is running on macOS (`cfg!(target_os = "macos")`).
    /// Used by the desktop shell to lift the document tab strip into the macOS traffic-light bar
    /// while keeping the native horizontal `MenuBar` on Windows / Linux.
    pub is_macos: bool,
    /// Whether this running build exposes a local `SKILL.md` for external AI assistants.
    pub external_ai_available: bool,
    /// Brief feedback shown inside the About dialog after copying the external AI prompt.
    #[content]
    pub external_ai_copy_notice: String,
    /// Active document tab id.
    #[content]
    pub active_tab_id: String,
    /// All open document tabs.
    pub tabs: Vec<WorkspaceTabSummary>,
    /// Whether closing/quitting the main window should ask to save unsaved canvas changes.
    pub should_confirm_exit: bool,
    /// Localized confirmation heading shown when closing/quitting with unsaved changes.
    #[content]
    pub exit_confirm_message: String,
    /// Undo / redo availability and counts.
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: i64,
    pub redo_count: i64,
    /// Latest status bar notice.
    #[content]
    pub status_notice: String,
    /// Cursor-adjacent frozen warning & quick-rasterize HUD for editable text layers.
    pub text_layer_guard: TextLayerGuardState,
    /// Active modal dialog route.
    pub active_dialog: DialogKind,
    /// SVG rasterization longest-edge pixels when importing SVG.
    pub svg_raster_size_px: i64,
    #[content]
    pub pending_svg_path: Option<String>,
    /// Workspace panels, layout & split ratios.
    pub panels: WorkspacePanelsState,
    /// Performance & stroke latency telemetry.
    pub perf: PerfMetrics,
    /// Render diagnostics panel strings.
    pub render_diag: RenderDiag,
    /// Observed separately so FPS updates never invalidate native canvas props.
    pub canvas_revision: i64,
    pub canvas_controls: CanvasControls,
    pub brush_size_display: BrushSizeDisplay,
    pub brush_options: BrushOptions,
    /// All 17 tools & full tool settings.
    pub tools: ToolSettings,
    /// Custom bucket plaid preset editor dialog state.
    pub plaid_editor: PlaidEditorState,
    /// Brush library presets (10 built-in + custom).
    pub brushes: Vec<BrushPresetInfo>,
    #[content]
    pub selected_brush_id: String,
    #[content]
    pub selected_brush_name: String,
    pub selected_brush_preview_url: MediaSource,
    /// Brush editor live draft (23+ attributes).
    pub brush_editor_draft: BrushPresetInfo,
    /// Active dynamic curve channel currently selected in Brush Studio (`"size"`, `"opacity"`, etc.).
    #[content]
    pub brush_editor_curve_channel: String,
    /// Built-in (4) + custom brush tip shapes.
    pub brush_shapes: Vec<BrushShapeInfo>,
    /// Built-in (6) + custom brush paper pattern textures.
    pub brush_patterns: Vec<BrushPatternInfo>,
    pub layer_count: i64,
    /// Active document layer stack (top to bottom).
    pub layers: Vec<LayerSummary>,
    #[content]
    pub selected_layer_id: String,
    /// All currently selected layer ids (bottom-to-top document order, always contains `selected_layer_id`).
    #[content]
    pub selected_layer_ids: Vec<String>,
    /// Number of currently selected layers (`>= 1` when document has layers).
    pub selected_layer_count: i64,
    /// True when two or more layers are selected simultaneously.
    pub has_multi_layer_selection: bool,
    /// True when the current selection can be merged (merge selected if multi, merge down if single).
    pub can_merge_selected_layers: bool,
    /// True when the current selection can be deleted while keeping at least one layer.
    pub can_delete_selected_layers: bool,
    /// True when the current selection can be grouped into a new folder.
    pub can_group_selected_layers: bool,
    /// True when the active/selected layers contain at least one group that can be ungrouped.
    pub can_ungroup_active_layer: bool,
    /// True when the document contains at least one layer group.
    pub has_layer_groups: bool,
    /// Mirrored active layer properties for persistent declarative UI binding
    /// (avoids `ForEach + if` teardown/rebuild of top controls on layer selection change).
    pub has_active_layer: bool,
    #[content]
    pub active_layer_id: String,
    #[content]
    pub active_layer_name: String,
    pub active_layer_blend_mode: BlendMode,
    pub active_layer_opacity: f64,
    pub active_layer_opacity_pct: i64,
    pub active_layer_clipping_mask: bool,
    pub active_layer_locked: bool,
    pub active_layer_alpha_lock: bool,
    pub active_layer_is_group: bool,
    pub active_layer_is_text: bool,
    pub active_layer_is_3d: bool,
    /// Active 3D layer state mirrored for floating toolbar & inspector controls.
    pub active_scene3d: ActiveScene3dState,
    /// Active selection state.
    pub selection: SelectionState,
    /// Touch-mode contextual quick-action bar & virtual modifier state.
    pub touch_assist: TouchAssistState,
    /// Active 10-handle free transform state.
    pub crop: CropViewState,
    pub free_transform: FreeTransformViewState,
    /// Real-time filter preview session.
    pub filter_session: FilterSessionState,
    /// Interactive Color Range selection session.
    pub color_range_session: ColorRangeSessionState,
    /// Canvas view transform & display modes.
    pub view: ViewTransformState,
    /// 1/2/3-point perspective ruler state.
    pub perspective: PerspectiveState,
    /// Canvas symmetry ruler state.
    pub symmetry: SymmetryState,
    /// Primary/secondary colors, picker mode, cel lines & floating palettes.
    pub color: ColorState,
    /// Horizontal & vertical manga text tool state.
    pub text_tool: TextToolState,
    /// Floating reference image cards.
    pub reference_cards: Vec<ReferenceCardInfo>,
    /// Total count of open reference image cards (drives conditional multi-card tab strip).
    pub reference_card_count: i64,
    /// Active reference image card id shown in the floating Reference Image window.
    #[content]
    pub active_reference_id: String,
    /// Mirrored active reference image properties for direct declarative UI binding.
    pub active_reference_zoom: f64,
    pub active_reference_pan_x: f64,
    pub active_reference_pan_y: f64,
    pub active_reference_revision: i64,
    pub active_reference_width: i64,
    pub active_reference_height: i64,
    pub active_reference_image_url: MediaSource,
    /// Minecraft Bedrock 3D reference model & offline bake state.
    pub bedrock: BedrockState,
    /// Cube 3D Art Text generator state.
    pub cube3d: Cube3dTextState,
    /// Live New Canvas dialog draft & preview geometry.
    pub new_canvas: NewCanvasState,
    /// Export artwork dialog options.
    pub export_options: ExportDialogState,
    /// Recent projects index.
    pub recent_projects: Vec<ProjectRecordInfo>,
    /// Autosave manager list.
    pub autosave_projects: Vec<ProjectRecordInfo>,
    /// v45 preferences & stylus diagnostics.
    pub preferences: PreferencesState,
    pub keymap: ShortcutKeys,
    /// Active keyboard shortcut preset scheme.
    pub shortcut_preset: ShortcutPreset,
    /// Optional feature module toggles.
    pub features: OptionalFeaturesState,
    /// Customizable left toolbar visibility and ordering state.
    pub toolbar: ToolbarConfigState,
    /// Whether first-run onboarding has been completed or skipped.
    pub onboarding_completed: bool,
    /// Photoshop-style Actions panel, recording, playback, scripting & batch state.
    pub actions: ActionsState,
    /// External plugins runtime, dynamic menus, floating cards & declarative plugin modal state.
    pub plugins: PluginsState,
    /// Bedrock pose/animation picker modal state.
    pub bedrock_actions: BedrockActionsModalState,
    /// Anime 3D reference model & lighting studio state.
    pub anime_pose: AnimePoseState,
    /// HandRef 3D hands, photo pose fitting & garment cloth studio state.
    pub handref: HandRefState,
    /// Live Apple Pencil & stylus telemetry, hover pose, and interaction preferences.
    pub stylus_telemetry: StylusTelemetry,
    /// Dual-track canvas timelapse recording, preview, and configurable HUD export state.
    pub timelapse: TimelapseState,
    /// Monotonic revision counter for the `bern::logs` buffer (drives query refresh).
    pub runtime_log_revision: i64,
    /// Active minimum capture level of `bern::logs`.
    pub runtime_log_level: RuntimeLogLevel,
    /// Brief feedback shown in the Runtime Logs view after copy/export/clear.
    #[content]
    pub runtime_log_notice: String,
}
