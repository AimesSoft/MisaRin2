//! Project, shortcuts, preferences, timelapse, actions, plugins, text guard, and stylus records.

use super::*;
use bern::prelude::*;

/// New Canvas modal category filter.
#[value]
pub enum NewCanvasCategory {
    #[label(tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" })]
    All,
    #[label(tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Square", "ja" => "正方形", "ko" => "정사각형" })]
    Square,
    #[label(tr! { "zh-Hans" => "屏幕", "zh-Hant" => "螢幕", "en" => "Screen", "ja" => "画面", "ko" => "화면" })]
    Screen,
    #[label(tr! { "zh-Hans" => "印刷", "zh-Hant" => "印刷", "en" => "Print", "ja" => "印刷", "ko" => "인쇄" })]
    Print,
    #[label(tr! { "zh-Hans" => "像素", "zh-Hant" => "像素", "en" => "Pixel", "ja" => "ピクセル", "ko" => "픽셀" })]
    Pixel,
}

/// Single preset row in the New Canvas modal list.
#[value]
pub struct NewCanvasPresetItem {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    #[content]
    pub size_label: String,
    pub width: i64,
    pub height: i64,
    pub thumb_width: f64,
    pub thumb_height: f64,
    pub selected: bool,
    pub divider_after: bool,
}

/// Live New Canvas dialog draft & computed aspect-ratio preview geometry.
#[value]
pub struct NewCanvasState {
    pub category: NewCanvasCategory,
    #[content]
    pub title: String,
    pub width: i64,
    pub height: i64,
    pub background_argb: i64,
    pub lock_aspect: bool,
    pub clipboard_width: i64,
    pub clipboard_height: i64,
    #[content]
    pub selected_preset_id: String,
    pub preview_x: f64,
    pub preview_y: f64,
    pub preview_width: f64,
    pub preview_height: f64,
    #[content]
    pub preview_meta: String,
    pub checker_preview_url: MediaSource,
    pub presets: Vec<NewCanvasPresetItem>,
}

/// Artwork export dialog options.
#[value]
pub struct ExportDialogState {
    pub mode: ExportModeKind,
    pub bitmap_format: BitmapExportFormat,
    pub width: i64,
    pub height: i64,
    pub scale: f64,
    pub resample: ResampleMode,
    pub webp_lossless: bool,
    pub webp_quality: i64,
    pub edge_softening_enabled: bool,
    pub edge_softening_level: i64,
    pub vector_max_colors: i64,
    pub vector_simplify_epsilon: f64,
}

/// Stored `.rin` project entry for recent projects & autosave manager.
#[value]
pub struct ProjectRecordInfo {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    #[content]
    pub path: String,
    pub width: i64,
    pub height: i64,
    pub file_size_bytes: i64,
    pub updated_at_micros: i64,
    pub preview_url: MediaSource,
}

#[value]
pub struct ShortcutKeys {
    #[content]
    pub tool_layer_adjust: String,
    #[content]
    pub tool_pen: String,
    #[content]
    pub tool_perspective_pen: String,
    #[content]
    pub tool_spray: String,
    #[content]
    pub tool_scatter: String,
    #[content]
    pub tool_smudge: String,
    #[content]
    pub tool_grab: String,
    #[content]
    pub tool_liquify: String,
    #[content]
    pub tool_crop: String,
    pub tool_curve_pen: String,
    #[content]
    pub tool_vector_pen: String,
    #[content]
    pub tool_shape: String,
    #[content]
    pub tool_eraser: String,
    #[content]
    pub tool_intersect_eraser: String,
    #[content]
    pub tool_bucket: String,
    #[content]
    pub tool_enclose_fill: String,
    #[content]
    pub tool_magic_wand: String,
    #[content]
    pub tool_eyedropper: String,
    #[content]
    pub tool_selection: String,
    #[content]
    pub tool_lasso: String,
    #[content]
    pub tool_selection_pen: String,
    #[content]
    pub tool_text: String,
    #[content]
    pub tool_hand: String,
    #[content]
    pub tool_rotate: String,
    #[content]
    pub brush_smaller: String,
    #[content]
    pub brush_larger: String,
    #[content]
    pub pixel_grid: String,
    #[content]
    pub grayscale: String,
    #[content]
    pub mirror: String,
    #[content]
    pub swap_colors: String,
    #[content]
    pub reset_colors: String,
    #[content]
    pub mb_prefs: String,
    #[content]
    pub mb_new: String,
    #[content]
    pub mb_open: String,
    #[content]
    pub mb_save: String,
    #[content]
    pub mb_save_as: String,
    #[content]
    pub mb_export: String,
    #[content]
    pub mb_close_tab: String,
    #[content]
    pub mb_cut: String,
    #[content]
    pub mb_copy: String,
    #[content]
    pub mb_paste: String,
    #[content]
    pub mb_free_transform: String,
    #[content]
    pub mb_add_layer: String,
    #[content]
    pub mb_dup_layer: String,
    #[content]
    pub mb_merge_down: String,
    #[content]
    pub mb_del_layer: String,
    #[content]
    pub mb_group_layers: String,
    #[content]
    pub mb_ungroup_layers: String,
    #[content]
    pub mb_select_all_layers: String,
    #[content]
    pub mb_deselect_layers: String,
    #[content]
    pub mb_layer_select_up: String,
    #[content]
    pub mb_layer_select_down: String,
    #[content]
    pub mb_layer_extend_up: String,
    #[content]
    pub mb_layer_extend_down: String,
    #[content]
    pub mb_sel_all: String,
    #[content]
    pub mb_desel: String,
    #[content]
    pub mb_inv_sel: String,
    #[content]
    pub mb_f_scan: String,
    #[content]
    pub mb_ref_snap: String,
    #[content]
    pub mb_ref_file: String,
    #[content]
    pub mb_cmd_pal: String,
}

#[value]
pub struct ShortcutGesture {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
    #[content]
    pub keys: String,
}

#[value]
pub struct ShortcutEntry {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
    #[content]
    pub keys: String,
    #[content]
    pub default_keys: String,
    pub modified: bool,
    pub editable: bool,
    pub has_gestures: bool,
    pub gesture_matched: bool,
    pub gestures: Vec<ShortcutGesture>,
}

/// Built-in keyboard shortcut scheme preset.
#[value]
pub enum ShortcutPreset {
    #[label(tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" })]
    Photoshop,
    #[label(tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" })]
    ClipStudioPaint,
    #[label(tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" })]
    Sai2,
    #[label(tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" })]
    Krita,
}

/// Optional feature module toggles controlled by preferences & first-run onboarding.
#[value]
pub struct OptionalFeaturesState {
    pub streamline: bool,
    pub virtual_pressure: bool,
    pub palette_area: bool,
    pub favorite_brushes_area: bool,
    pub plugins: bool,
    pub photos_export: bool,
    /// Number of currently enabled user-configurable optional feature modules (0..=4).
    pub enabled_count: i64,
}

/// Single tool entry inside the customizable left toolbar configuration.
#[value]
pub struct ToolbarToolItem {
    #[content]
    pub id: String,
    pub tool: CanvasTool,
    pub visible: bool,
    pub index: i64,
    pub prev_index: i64,
    pub next_index: i64,
    pub is_first: bool,
    pub is_last: bool,
    pub can_hide: bool,
    pub divider_after: bool,
}

/// Live state for customizable left toolbar visibility and ordering.
#[value]
pub struct ToolbarConfigState {
    /// All 23 tools in the user's current order (for Preferences reordering & Onboarding checklist).
    pub items: Vec<ToolbarToolItem>,
    /// Visible tools only, in the user's current order (for desktop/tablet/SAI2 rails & previews).
    pub visible_items: Vec<ToolbarToolItem>,
    /// First up-to-11 visible tools for phone compact rail.
    pub compact_visible_items: Vec<ToolbarToolItem>,
    /// True when the current tool ordering matches the default grouping order.
    pub is_default_order: bool,
    /// Active visibility preset: `"minimal"`, `"standard"`, `"all"`, or `"custom"`.
    #[content]
    pub active_preset: String,
    pub visible_count: i64,
    pub total_count: i64,
}

#[value]
pub enum BrushDragBinding {
    #[label(tr! { "zh-Hans" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "zh-Hant" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "en" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "ja" => "⌘ + ⌥ (Mac) / Ctrl + Alt", "ko" => "⌘ + ⌥ (Mac) / Ctrl + Alt" })]
    PrimaryAlt,
    #[label(tr! { "zh-Hans" => "Shift + Alt / Option", "zh-Hant" => "Shift + Alt / Option", "en" => "Shift + Alt / Option", "ja" => "Shift + Alt / Option", "ko" => "Shift + Alt / Option" })]
    ShiftAlt,
    #[label(tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" })]
    Disabled,
}

#[value]
pub enum LassoModifier {
    #[label(tr! { "zh-Hans" => "Shift", "zh-Hant" => "Shift", "en" => "Shift", "ja" => "Shift", "ko" => "Shift" })]
    Shift,
    #[label(tr! { "zh-Hans" => "Alt / Option", "zh-Hant" => "Alt / Option", "en" => "Alt / Option", "ja" => "Alt / Option", "ko" => "Alt / Option" })]
    Alt,
    #[label(tr! { "zh-Hans" => "Ctrl / Control", "zh-Hant" => "Ctrl / Control", "en" => "Ctrl / Control", "ja" => "Ctrl / Control", "ko" => "Ctrl / Control" })]
    Ctrl,
}

/// Single entry inside the stylus diagnostics log terminal.
#[value]
pub struct StylusDiagRow {
    #[content]
    pub id: String,
    #[content]
    pub text: String,
}

/// A single matched concrete preference item or shortcut command from global preferences search.
#[value]
pub struct PreferenceSearchHit {
    #[content]
    pub id: String,
    #[content]
    pub title: String,
    #[content]
    pub category_label: String,
    pub tab: PreferencesTab,
    pub item: PreferenceItemId,
    #[content]
    pub shortcut_id: String,
    pub show_section_header: bool,
}

/// Persistent application preferences (v45).
#[value]
pub struct PreferencesState {
    pub active_tab: PreferencesTab,
    #[content]
    pub search_query: String,
    pub search_active: bool,
    pub search_hits: Vec<PreferenceSearchHit>,
    pub search_setting_hits: Vec<PreferenceSearchHit>,
    pub search_shortcut_entries: Vec<ShortcutEntry>,
    pub search_hit_count: i64,
    pub search_shortcut_count: i64,
    pub highlighted_item: PreferenceItemId,
    #[content]
    pub highlighted_shortcut_id: String,
    pub highlight_seq: i64,
    pub shortcut_entries: Vec<ShortcutEntry>,
    #[content]
    pub shortcut_query: String,
    #[content]
    pub shortcut_conflict: String,
    pub brush_drag: BrushDragBinding,
    pub lasso_add_modifier: LassoModifier,
    pub lasso_subtract_modifier: LassoModifier,
    #[content]
    pub lasso_shift_label: String,
    #[content]
    pub lasso_alt_label: String,
    #[content]
    pub lasso_ctrl_label: String,
    #[content]
    pub brush_drag_primary_label: String,
    #[content]
    pub brush_drag_shift_label: String,
    pub can_reassign_shortcut: bool,
    pub locale: AppLocale,
    pub theme: AppThemeMode,
    pub use_system_dynamic_color: bool,
    pub dark_tone: DarkThemeTone,
    pub dark_brightness: f64,
    pub dark_brightness_track_pos: f64,
    pub pressure_gamma_track_pos: f64,
    pub canvas_filter_mode: CanvasFilterMode,
    pub canvas_filter_mode_code: i64,
    #[content]
    pub runtime_palette_json: String,
    pub history_limit: i64,
    pub history_limit_track_pos: f64,
    pub autosave_cleanup_threshold_mb: i64,
    pub autosave_threshold_track_pos: f64,
    pub autosave_total_bytes: i64,
    #[content]
    pub autosave_usage_label: String,
    pub default_new_width: i64,
    pub default_new_width_track_pos: f64,
    pub default_new_height: i64,
    pub default_new_height_track_pos: f64,
    pub default_new_bg_argb: i64,
    pub stylus_diagnostics_log: Vec<String>,
    pub stylus_diagnostics_rows: Vec<StylusDiagRow>,
    pub stylus_diagnostics_count: i64,
    /// Auto-enable timelapse recording for newly created canvases.
    pub timelapse_auto_record: bool,
    /// Default timelapse recording resolution preset.
    pub timelapse_default_resolution: TimelapseResolution,
    /// Whether saving `.rin` projects embeds the timelapse bundle into the file by default.
    pub timelapse_embed_in_rin: bool,
    /// Exit confirmation strategy when unsaved canvas changes exist.
    pub exit_confirm_mode: ExitConfirmMode,
    /// Whether hover tooltip cards are shown across the UI.
    pub show_tooltips: bool,
}

/// Dual-track timelapse recording, live HUD preview, and video export state for the active document.
#[value]
pub struct TimelapseState {
    pub recording_enabled: bool,
    pub record_resolution: TimelapseResolution,
    pub embed_in_rin: bool,
    pub total_frames: i64,
    pub filtered_frames: i64,
    pub storage_bytes: i64,
    #[content]
    pub storage_label: String,
    pub duration_preset: TimelapseDurationPreset,
    pub export_resolution: TimelapseResolution,
    pub aspect_ratio: TimelapseAspectRatio,
    pub filter_undo: bool,
    pub layer_hud_position: TimelapseLayerHudPosition,
    pub layer_hud_layout: TimelapseLayerHudLayout,
    pub layer_hud_scope: TimelapseLayerHudScope,
    pub layer_hud_opacity: f64,
    pub action_hud_position: TimelapseActionHudPosition,
    pub preview_playing: bool,
    pub preview_frame_pos: i64,
    pub preview_progress: f64,
    pub preview_can_step_prev: bool,
    pub preview_can_step_next: bool,
    pub preview_speed: f64,
    #[content]
    pub preview_speed_label: String,
    #[content]
    pub preview_time_label: String,
    #[content]
    pub preview_frame_label: String,
    #[content]
    pub layer_hud_opacity_label: String,
    pub preview_url: MediaSource,
    pub preview_revision: i64,
    pub exporting: bool,
    pub export_stage: TimelapseExportStage,
    pub export_progress: f64,
    pub export_rail_width: f64,
    pub export_current_frame: i64,
    pub export_total_frames: i64,
    pub export_percent: i64,
    #[content]
    pub export_status: String,
    #[content]
    pub last_error: String,
}

/// Summary of a single recorded or inserted step inside an action.
#[value]
pub struct ActionStepSummary {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    #[content]
    pub summary: String,
    #[content]
    pub details: String,
    pub enabled: bool,
    pub modal_control: bool,
    pub has_dialog: bool,
    pub expanded: bool,
    pub is_playing: bool,
    #[content]
    pub kind_tag: String,
    #[content]
    pub stop_message: String,
    pub stop_allow_continue: bool,
    #[content]
    pub script_code: String,
}

/// Summary of a single action within an action set.
#[value]
pub struct ActionItemSummary {
    #[content]
    pub id: String,
    #[content]
    pub set_id: String,
    #[content]
    pub name: String,
    pub color: ActionLabelColor,
    #[content]
    pub shortcut: String,
    pub enabled: bool,
    pub expanded: bool,
    pub modal_state: i64,
    pub step_count: i64,
    pub is_recording: bool,
    pub is_playing: bool,
    pub steps: Vec<ActionStepSummary>,
}

/// Summary of a Photoshop-style action set (folder of actions).
#[value]
pub struct ActionSetSummary {
    #[content]
    pub id: String,
    #[content]
    pub name: String,
    pub expanded: bool,
    pub action_count: i64,
    pub actions: Vec<ActionItemSummary>,
}

/// Bound function-key shortcut entry for dynamic UI shortcut registration.
#[value]
pub struct ActionShortcutSlot {
    #[content]
    pub action_id: String,
    #[content]
    pub shortcut: String,
}

/// Dialog parameter prefill when action playback pauses on a step with modal control enabled.
#[value]
pub struct ActionModalPrefill {
    pub revision: i64,
    pub active: bool,
    pub dialog: DialogKind,
    #[content]
    pub title: String,
    pub width: i64,
    pub height: i64,
    pub anchor: CanvasAnchor,
    pub resample: ResampleMode,
    pub background_argb: i64,
    pub export_mode: ExportModeKind,
    pub export_format: BitmapExportFormat,
}

/// Active "Insert Stop" prompt state while action playback is paused at a stop step.
#[value]
pub struct ActionStopPromptState {
    pub active: bool,
    #[content]
    pub action_name: String,
    #[content]
    pub message: String,
    pub allow_continue: bool,
}

/// Batch action execution progress and report state.
#[value]
pub struct BatchProcessState {
    pub running: bool,
    pub total_files: i64,
    pub processed_files: i64,
    pub failed_files: i64,
    #[content]
    pub current_file: String,
    #[content]
    pub last_report: String,
    #[content]
    pub last_error: String,
}

/// Complete Photoshop-style Actions panel, recording, playback, scripting & batch state.
#[value]
pub struct ActionsState {
    pub sets: Vec<ActionSetSummary>,
    #[content]
    pub selected_set_id: String,
    #[content]
    pub selected_action_id: String,
    #[content]
    pub selected_step_id: String,
    pub status: ActionExecutionStatus,
    #[content]
    pub recording_action_id: String,
    #[content]
    pub playing_action_id: String,
    #[content]
    pub playing_step_id: String,
    pub button_mode: bool,
    pub allow_tool_recording: bool,
    pub playback_mode: ActionPlaybackMode,
    pub pause_seconds: f64,
    pub panel_open_revision: i64,
    pub shortcut_slots: Vec<ActionShortcutSlot>,
    pub modal_prefill: ActionModalPrefill,
    pub stop_prompt: ActionStopPromptState,
    pub batch: BatchProcessState,
    #[content]
    pub status_message: String,
    #[content]
    pub last_error: String,
}

/// Menu item declared by an external plugin manifest.
#[value]
pub struct PluginMenuEntryState {
    #[content]
    pub id: String,
    #[content]
    pub plugin_id: String,
    #[content]
    pub action_id: String,
    #[content]
    pub label: String,
    #[content]
    pub submenu: String,
    #[content]
    pub target_menu: String,
}

/// Discovered external plugin package metadata & runtime status.
#[value]
pub struct PluginInfoState {
    #[content]
    pub id: String,
    #[content]
    pub title: String,
    #[content]
    pub description: String,
    #[content]
    pub version: String,
    #[content]
    pub author: String,
    pub icon_url: MediaSource,
    pub enabled: bool,
    pub source: PluginSource,
    pub permissions: Vec<String>,
    pub menus: Vec<PluginMenuEntryState>,
    pub has_error: bool,
    #[content]
    pub error_message: String,
    #[content]
    pub kind: String,
    #[content]
    pub brush_format: String,
    pub brush_count: i64,
    #[content]
    pub palette_format: String,
    pub color_count: i64,
    #[content]
    pub license: String,
    #[content]
    pub min_host_version: String,
    #[content]
    pub repository_url: String,
}

/// Header action button inside a floating plugin card.
#[value]
pub struct FloatingCardActionState {
    #[content]
    pub id: String,
    #[content]
    pub label: String,
    #[content]
    pub icon: String,
    pub active: bool,
    pub enabled: bool,
}

/// Canvas-embedded draggable floating card owned by an external plugin.
#[value]
pub struct FloatingCardState {
    #[content]
    pub id: String,
    #[content]
    pub plugin_id: String,
    #[content]
    pub title: String,
    #[content]
    pub subtitle: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub z_order: i64,
    #[content]
    pub viewport_id: String,
    pub viewport_revision: i64,
    pub viewport_url: MediaSource,
    pub show_zoom_slider: bool,
    pub zoom: f64,
    pub zoom_min: f64,
    pub zoom_max: f64,
    pub show_six_view_labels: bool,
    pub actions: Vec<FloatingCardActionState>,
}

/// Single declarative input/control field inside a generic plugin modal.
#[value]
pub struct PluginModalFieldState {
    #[content]
    pub id: String,
    pub kind: PluginModalFieldKind,
    #[content]
    pub label: String,
    #[content]
    pub value_text: String,
    pub value_num: f64,
    pub min_num: f64,
    pub max_num: f64,
    pub value_bool: bool,
    pub options: Vec<String>,
}

/// Generic data-driven plugin modal dialog state.
#[value]
pub struct PluginModalState {
    pub active: bool,
    #[content]
    pub plugin_id: String,
    #[content]
    pub modal_id: String,
    #[content]
    pub title: String,
    #[content]
    pub description: String,
    #[content]
    pub viewport_id: String,
    pub viewport_revision: i64,
    pub viewport_url: MediaSource,
    pub fields: Vec<PluginModalFieldState>,
    #[content]
    pub primary_action_id: String,
    #[content]
    pub primary_action_label: String,
}

/// Single plugin entry listed in the online plugin store.
#[value]
pub struct PluginStoreItemState {
    #[content]
    pub id: String,
    #[content]
    pub title: String,
    #[content]
    pub description: String,
    #[content]
    pub version: String,
    #[content]
    pub author: String,
    #[content]
    pub category: String,
    pub size_bytes: i64,
    #[content]
    pub size_label: String,
    pub icon_url: MediaSource,
    pub installed: bool,
    #[content]
    pub installed_version: String,
    pub update_available: bool,
    pub installing: bool,
    #[content]
    pub error_message: String,
    #[content]
    pub kind: String,
    #[content]
    pub brush_format: String,
    pub brush_count: i64,
    #[content]
    pub palette_format: String,
    pub color_count: i64,
    #[content]
    pub license: String,
    #[content]
    pub min_host_version: String,
    #[content]
    pub repository_url: String,
    pub permissions: Vec<String>,
}

/// Single screenshot or animated GIF entry in the plugin detail gallery.
#[value]
pub struct PluginDetailMediaState {
    #[content]
    pub id: String,
    #[content]
    pub caption: String,
    pub index: i64,
    pub is_gif: bool,
    pub loading: bool,
    pub failed: bool,
    pub frame_count: i64,
    pub image_url: MediaSource,
}

/// Single parsed Markdown block rendered inside the plugin detail window.
#[value]
pub struct PluginDetailBlockState {
    #[content]
    pub id: String,
    pub kind: PluginDetailBlockKind,
    #[content]
    pub text: String,
    #[content]
    pub meta: String,
    #[content]
    pub link_url: String,
    pub image_url: MediaSource,
    pub is_gif: bool,
    pub image_loading: bool,
}

/// Full plugin/brush-pack detail snapshot displayed in the dedicated `plugin_detail_window`.
#[value]
pub struct PluginDetailState {
    #[content]
    pub plugin_id: String,
    #[content]
    pub title: String,
    #[content]
    pub version: String,
    #[content]
    pub installed_version: String,
    #[content]
    pub author: String,
    #[content]
    pub description: String,
    #[content]
    pub kind: String,
    #[content]
    pub category: String,
    #[content]
    pub brush_format: String,
    pub brush_count: i64,
    #[content]
    pub palette_format: String,
    pub color_count: i64,
    #[content]
    pub license: String,
    #[content]
    pub min_host_version: String,
    #[content]
    pub size_label: String,
    pub size_bytes: i64,
    #[content]
    pub sha256: String,
    pub platforms: Vec<NamedOption>,
    pub has_platforms: bool,
    pub permissions: Vec<NamedOption>,
    pub has_permissions: bool,
    #[content]
    pub repository_url: String,
    #[content]
    pub homepage_url: String,
    #[content]
    pub readme_path: String,
    pub installed: bool,
    pub enabled: bool,
    pub installing: bool,
    pub update_available: bool,
    pub source: PluginSource,
    pub has_store_entry: bool,
    #[content]
    pub error_message: String,
    pub menus: Vec<PluginMenuEntryState>,
    pub has_menus: bool,
    pub icon_url: MediaSource,
    pub loading_readme: bool,
    #[content]
    pub readme_error: String,
    pub has_readme_blocks: bool,
    pub blocks: Vec<PluginDetailBlockState>,
    pub media: Vec<PluginDetailMediaState>,
    pub has_media: bool,
    pub has_multiple_media: bool,
    pub selected_media_index: i64,
    pub selected_media_url: MediaSource,
    #[content]
    pub selected_media_caption: String,
    pub selected_media_is_gif: bool,
    pub selected_media_loading: bool,
    pub selected_media_failed: bool,
    pub selected_media_frame_count: i64,
    pub gif_playing: bool,
    pub has_playing_gif: bool,
}

/// External plugins registry, online store catalog, dynamic menus, floating cards & active generic modal.
#[value]
pub struct PluginsState {
    pub items: Vec<PluginInfoState>,
    pub enabled_menus: Vec<PluginMenuEntryState>,
    pub has_installed_plugins: bool,
    pub has_store_items: bool,
    pub has_menu_file: bool,
    pub has_menu_edit: bool,
    pub has_menu_image: bool,
    pub has_menu_layer: bool,
    pub has_menu_select: bool,
    pub has_menu_filter: bool,
    pub has_menu_tools: bool,
    pub has_menu_text: bool,
    pub has_menu_palette: bool,
    pub has_menu_reference: bool,
    pub has_menu_view: bool,
    pub has_menu_workspace: bool,
    pub has_menu_window: bool,
    pub floating_cards: Vec<FloatingCardState>,
    pub active_modal: PluginModalState,
    #[content]
    pub last_notice: String,
    pub store_items: Vec<PluginStoreItemState>,
    pub store_loading: bool,
    pub store_loaded: bool,
    #[content]
    pub store_error: String,
    pub brush_upload_busy: bool,
    #[content]
    pub brush_upload_status: String,
    #[content]
    pub brush_upload_error: String,
    #[content]
    pub brush_upload_output_path: String,
    pub detail_open_revision: i64,
    pub detail: PluginDetailState,
}

/// Frozen cursor-adjacent Darkroom Split-Cell HUD shown when a disallowed pixel
/// operation is attempted on an editable text layer (Direction A).
#[value]
pub struct TextLayerGuardState {
    pub visible: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub flipped_left: bool,
    pub notch_x: f64,
    pub progress_width: f64,
    #[content]
    pub layer_id: String,
}

/// Live Apple Pencil & stylus telemetry, hover pose, and interaction preferences.
#[value]
pub struct StylusTelemetry {
    pub hover_active: bool,
    pub hover_x: f64,
    pub hover_y: f64,
    pub hover_z: f64,
    pub hover_tilt_x: f64,
    pub hover_tilt_y: f64,
    pub hover_altitude_deg: f64,
    pub hover_azimuth_deg: f64,
    pub hover_barrel_rotation_deg: f64,
    #[content]
    pub last_kind: String,
    #[content]
    pub last_device: String,
    pub last_raw_pressure: f64,
    pub last_mapped_pressure: f64,
    pub last_tilt_x: f64,
    pub last_tilt_y: f64,
    pub last_altitude_deg: f64,
    pub last_azimuth_deg: f64,
    pub last_barrel_rotation_deg: f64,
    pub last_timestamp_ms: f64,
    pub sample_count: i64,
    #[content]
    pub last_interaction: String,
    pub squeeze_active: bool,
    pub double_tap_action: PencilAction,
    pub squeeze_action: PencilAction,
    pub hover_preview_enabled: bool,
}
