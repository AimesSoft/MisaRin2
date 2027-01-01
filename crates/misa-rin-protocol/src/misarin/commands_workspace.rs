//! Workspace, tabs, dialogs, undo/redo, drawing tools, and brush library commands.

use super::*;
use bern::prelude::*;

#[commands]
pub trait WorkspaceCommands {
    // --- Workspace, Tabs & Dialogs ---
    /// Create a blank canvas tab with requested pixel dimensions.
    fn new_canvas(&mut self, width: i64, height: i64) -> Result<(), CommandError>;
    /// Create a named canvas tab with custom background ARGB.
    fn new_canvas_with_options(
        &mut self,
        title: String,
        width: i64,
        height: i64,
        background_argb: i64,
    ) -> Result<(), CommandError>;
    /// Switch New Canvas modal preset category filter.
    #[idempotent]
    fn set_new_canvas_category(&mut self, category: NewCanvasCategory) -> Result<(), CommandError>;
    /// Update New Canvas modal document title draft.
    #[idempotent]
    fn set_new_canvas_title(&mut self, title: String) -> Result<(), CommandError>;
    /// Select a New Canvas preset without immediately creating the canvas.
    #[idempotent]
    fn select_new_canvas_preset(
        &mut self,
        preset_id: String,
        width: i64,
        height: i64,
    ) -> Result<(), CommandError>;
    /// Update New Canvas modal draft width (respecting aspect ratio lock).
    #[idempotent]
    fn set_new_canvas_width(&mut self, width: i64) -> Result<(), CommandError>;
    /// Update New Canvas modal draft height (respecting aspect ratio lock).
    #[idempotent]
    fn set_new_canvas_height(&mut self, height: i64) -> Result<(), CommandError>;
    /// Swap New Canvas modal draft width and height bidirectionally.
    fn swap_new_canvas_dimensions(&mut self) -> Result<(), CommandError>;
    /// Toggle New Canvas modal aspect ratio lock.
    fn toggle_new_canvas_lock_aspect(&mut self) -> Result<(), CommandError>;
    /// Select New Canvas modal initial background ARGB fill.
    #[idempotent]
    fn set_new_canvas_background(&mut self, background_argb: i64) -> Result<(), CommandError>;
    /// Create a new canvas using the current New Canvas modal draft state.
    fn confirm_new_canvas(&mut self) -> Result<(), CommandError>;
    /// Activate an open document tab by id.
    fn switch_tab(&mut self, tab_id: String) -> Result<(), CommandError>;
    /// Close an open document tab by id.
    fn close_tab(&mut self, tab_id: String) -> Result<(), CommandError>;
    /// Reorder tabs from one index to another.
    fn reorder_tabs(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError>;
    /// Rename an open document tab by id.
    fn rename_tab(&mut self, tab_id: String, title: String) -> Result<(), CommandError>;
    /// Switch workspace layout style (Floating / SAI2 / CSP).
    #[idempotent]
    fn set_workspace_layout(&mut self, layout: WorkspaceLayout) -> Result<(), CommandError>;
    /// Toggle a named dock panel (`left`, `right`, `color`, `layer`, `brush`, `navigator`, `reference`, `bedrock`).
    fn toggle_panel(&mut self, panel_id: String) -> Result<(), CommandError>;
    /// Update workspace dock split ratios.
    #[idempotent]
    fn set_panel_splits(
        &mut self,
        sai2_tool_split: f64,
        sai2_layer_split: f64,
        floating_color_height: f64,
        sai2_color_height: f64,
    ) -> Result<(), CommandError>;
    /// Open one of the 14+ application dialogs.
    #[idempotent]
    fn open_dialog(&mut self, dialog: DialogKind) -> Result<(), CommandError>;
    /// Close the active dialog.
    #[idempotent]
    fn close_dialog(&mut self) -> Result<(), CommandError>;
    /// Mark first-run onboarding as completed and close the onboarding dialog.
    #[idempotent]
    fn complete_onboarding(&mut self) -> Result<(), CommandError>;
    /// Skip first-run onboarding, persist completion, and close the onboarding dialog.
    #[idempotent]
    fn skip_onboarding(&mut self) -> Result<(), CommandError>;
    /// Open the onboarding guide dialog manually.
    #[idempotent]
    fn open_onboarding(&mut self) -> Result<(), CommandError>;
    /// Enable or disable an optional feature module (`streamline`, `virtual_pressure`, `palette_area`, `favorite_brushes_area`, `plugins`).
    #[idempotent]
    fn set_optional_feature(&mut self, feature: String, enabled: bool) -> Result<(), CommandError>;
    /// Apply an optional features preset (`minimal`, `standard`, `all`).
    #[idempotent]
    fn apply_optional_features_preset(&mut self, preset: String) -> Result<(), CommandError>;
    /// Show or hide a tool in the customizable left toolbar.
    #[idempotent]
    fn set_toolbar_tool_visible(
        &mut self,
        tool_id: String,
        visible: bool,
    ) -> Result<(), CommandError>;
    /// Reorder a tool in the customizable left toolbar from `from_index` to `to_index`.
    #[idempotent]
    fn reorder_toolbar_tool(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError>;
    /// Apply a left toolbar visibility preset (`minimal`, `standard`, `all`).
    #[idempotent]
    fn apply_toolbar_preset(&mut self, preset: String) -> Result<(), CommandError>;
    /// Restore default left toolbar ordering and make all tools visible.
    #[idempotent]
    fn reset_toolbar_config(&mut self) -> Result<(), CommandError>;
    /// Toggle the performance & stroke latency HUD overlay.
    #[idempotent]
    fn set_perf_overlay(&mut self, enabled: bool) -> Result<(), CommandError>;

    // --- Undo / Redo ---
    /// Undo the last history step on the active document.
    fn undo(&mut self) -> Result<(), CommandError>;
    /// Redo the next history step on the active document.
    fn redo(&mut self) -> Result<(), CommandError>;

    // --- 17 Tools & Full Parameters ---
    /// Select the active canvas tool.
    #[idempotent]
    fn select_tool(&mut self, tool: CanvasTool) -> Result<(), CommandError>;
    /// Set pen diameter (1–5000 px).
    #[idempotent]
    fn set_pen_size(&mut self, size: f64) -> Result<(), CommandError>;
    /// Set pen diameter from normalized logarithmic slider position (`0.0..=100.0`).
    #[idempotent]
    fn set_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;

    /// Continuous diameter track input. The corresponding size command commits on release.
    fn preview_brush_size_pos(&mut self, tool: CanvasTool, pos: f64) -> Result<(), CommandError>;
    /// Increment or decrement pen diameter by `delta` px within the active slider range.
    fn step_brush_preset(&mut self, larger: bool) -> Result<(), CommandError>;
    fn set_shortcut_query(&mut self, query: String) -> Result<(), CommandError>;
    fn set_shortcut(&mut self, id: String, keys: String) -> Result<(), CommandError>;
    fn reset_shortcut(&mut self, id: String) -> Result<(), CommandError>;
    fn reassign_shortcut(&mut self) -> Result<(), CommandError>;
    fn import_shortcuts(&mut self, path: String) -> Result<(), CommandError>;
    fn export_shortcuts(&mut self, path: String) -> Result<(), CommandError>;
    fn reset_shortcuts(&mut self) -> Result<(), CommandError>;
    /// Switch active keyboard shortcut preset (resets custom overrides).
    #[idempotent]
    fn set_shortcut_preset(&mut self, preset: ShortcutPreset) -> Result<(), CommandError>;
    fn set_brush_drag(&mut self, gesture: BrushDragBinding) -> Result<(), CommandError>;
    fn set_lasso_add_modifier(&mut self, modifier: LassoModifier) -> Result<(), CommandError>;
    fn set_lasso_subtract_modifier(&mut self, modifier: LassoModifier) -> Result<(), CommandError>;
    fn step_pen_size(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Cycle pen stroke slider range (Compact -> Medium -> Full -> Huge).
    fn cycle_pen_slider_range(&mut self) -> Result<(), CommandError>;
    /// Set pen stroke slider range explicitly.
    #[idempotent]
    fn set_pen_slider_range(&mut self, range: StrokeSliderRange) -> Result<(), CommandError>;
    /// Set independent eraser diameter (1–5000 px).
    #[idempotent]
    fn set_eraser_size(&mut self, size: f64) -> Result<(), CommandError>;
    /// Set eraser diameter from normalized logarithmic slider position (`0.0..=100.0`).
    #[idempotent]
    fn set_eraser_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Increment or decrement eraser diameter by `delta` px within the active slider range.
    fn step_eraser_size(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set eraser stroke slider range.
    #[idempotent]
    fn set_eraser_slider_range(&mut self, range: StrokeSliderRange) -> Result<(), CommandError>;
    /// Toggle global brush-as-eraser mode.
    #[idempotent]
    fn set_global_eraser_mode(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Set stroke stabilizer strength (0.0–1.0).
    #[idempotent]
    fn set_stabilizer_strength(&mut self, strength: f64) -> Result<(), CommandError>;
    /// Set stroke stabilizer strength from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_stabilizer_pct(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Increment or decrement stabilizer strength by `delta` percentage points (also accepts `0..1` ratio deltas).
    fn step_stabilizer(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Enable live stroke fitting and transient tip prediction.
    #[idempotent]
    fn set_streamline_enabled(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Legacy strength setting. Any positive strength enables streamline.
    #[idempotent]
    fn set_streamline_strength(&mut self, strength: f64) -> Result<(), CommandError>;
    /// Set streamline smoothing strength from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_streamline_pct(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Increment or decrement streamline strength by `delta` percentage points (also accepts `0..1` ratio deltas).
    fn step_streamline(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Configure stylus pressure enablement and response curve (0.25–3.2).
    #[idempotent]
    fn set_stylus_pressure(&mut self, enabled: bool, curve: f64) -> Result<(), CommandError>;
    /// Enable or disable finger touch drawing.
    #[idempotent]
    fn set_touch_drawing(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Block finger/palm touch interaction on non-canvas UI while drawing or hovering stylus over the canvas.
    #[idempotent]
    fn set_block_ui_touch_while_drawing(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Use pointer motion and dwell time to generate pen pressure for mouse and touch.
    #[idempotent]
    fn set_simulate_pressure(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Set pen antialias level (0–9).
    #[idempotent]
    fn set_pen_antialias_level(&mut self, level: i64) -> Result<(), CommandError>;
    /// Set spray size (1–5000), slider range, and mode (smudge/splatter).
    #[idempotent]
    fn set_spray_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
        mode: SprayMode,
    ) -> Result<(), CommandError>;
    /// Set spray diameter from normalized logarithmic slider position (`0.0..=100.0`).
    #[idempotent]
    fn set_spray_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Increment or decrement spray diameter by `delta` px within the active slider range.
    fn step_spray_size(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set spray texture mode (Solid / Screentone).
    #[idempotent]
    fn set_spray_texture(&mut self, texture: SprayTexture) -> Result<(), CommandError>;
    /// Set spray flow percentage from normalized slider position (`0.0..=100.0`, `1..=100`).
    #[idempotent]
    fn set_spray_flow_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set spray hardness percentage from normalized slider position (`0.0..=100.0`, `0..=100`).
    #[idempotent]
    fn set_spray_hardness_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set spray screentone spacing in px (`4.0..=64.0`).
    #[idempotent]
    fn set_spray_screentone_spacing(&mut self, spacing: f64) -> Result<(), CommandError>;
    /// Set spray screentone spacing from normalized logarithmic position (`0.0..=100.0`).
    #[idempotent]
    fn set_spray_screentone_spacing_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Step spray screentone spacing by mouse wheel delta.
    #[idempotent]
    fn step_spray_screentone_spacing(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set spray screentone angle in degrees (`0..=90`).
    #[idempotent]
    fn set_spray_screentone_angle(&mut self, angle: f64) -> Result<(), CommandError>;
    /// Set spray screentone angle from normalized slider position (`0.0..=100.0`, `0..=90`).
    #[idempotent]
    fn set_spray_screentone_angle_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Step spray screentone angle by mouse wheel delta.
    #[idempotent]
    fn step_spray_screentone_angle(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set spray screentone dot softness from normalized slider position (`0.0..=100.0`, `0..=100`).
    #[idempotent]
    fn set_spray_screentone_softness_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter diameter (1–5000) and slider range.
    #[idempotent]
    fn set_scatter_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
    ) -> Result<(), CommandError>;
    /// Set scatter diameter from normalized logarithmic slider position (`0.0..=100.0`).
    #[idempotent]
    fn set_scatter_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Increment or decrement scatter diameter by `delta` px within the active slider range.
    fn step_scatter_size(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set scatter texture stamp (Circle / Leaf).
    #[idempotent]
    fn set_scatter_texture(&mut self, texture: ScatterTexture) -> Result<(), CommandError>;
    /// Set scatter particle size percentage (`2..=100`).
    #[idempotent]
    fn set_scatter_particle_size(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Set scatter particle size from normalized slider position (`0.0..=100.0`, `2..=100`).
    #[idempotent]
    fn set_scatter_particle_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Step scatter particle size percentage by mouse wheel delta.
    #[idempotent]
    fn step_scatter_particle_size(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set scatter density from normalized slider position (`0.0..=100.0`, `1..=100`).
    #[idempotent]
    fn set_scatter_density_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter size jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
    #[idempotent]
    fn set_scatter_size_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter rotation jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
    #[idempotent]
    fn set_scatter_rotation_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter base angle from normalized slider position (`0.0..=100.0`, `-180..=180`).
    #[idempotent]
    fn set_scatter_angle_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter opacity jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
    #[idempotent]
    fn set_scatter_opacity_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter hue jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
    #[idempotent]
    fn set_scatter_hue_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter lightness jitter from normalized slider position (`0.0..=100.0`, `0..=100`).
    #[idempotent]
    fn set_scatter_lightness_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set scatter aspect ratio from normalized slider position (`0.0..=100.0`, `20..=100`).
    #[idempotent]
    fn set_scatter_aspect_ratio_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set smudge size (8–500), strength (0–1), softness (0–1).
    #[idempotent]
    fn set_smudge_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
    ) -> Result<(), CommandError>;
    /// Set smudge diameter from normalized logarithmic slider position (`0.0..=100.0`, `8..=500`).
    #[idempotent]
    fn set_smudge_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set smudge strength from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_smudge_strength_pct(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Set smudge softness from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_smudge_softness_pct(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Set the independent grab diameter from its logarithmic slider position.
    #[idempotent]
    fn set_grab_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Discard a live grab without changing document history.
    fn cancel_grab(&mut self) -> Result<(), CommandError>;
    /// Switch the deformation without baking the current displacement field.
    #[idempotent]
    fn set_liquify_mode(&mut self, mode: LiquifyMode) -> Result<(), CommandError>;
    /// Apply pressure to diameter and strength independently.
    #[idempotent]
    fn set_liquify_pressure(&mut self, size: bool, strength: bool) -> Result<(), CommandError>;
    /// Hardness is the inverse of the legacy softness preference.
    #[idempotent]
    fn set_liquify_hardness(&mut self, hardness: f64) -> Result<(), CommandError>;
    /// Set liquify size (8–500), strength (0–1), softness (0–1), mix (0–1).
    #[idempotent]
    fn set_liquify_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
        mix: f64,
    ) -> Result<(), CommandError>;
    /// Set liquify diameter from normalized logarithmic slider position (`0.0..=100.0`, `8..=500`).
    #[idempotent]
    fn set_liquify_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set liquify strength from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_liquify_strength_pct(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Set liquify softness from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_liquify_softness_pct(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Set liquify blend/mix from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_liquify_blend_pct(&mut self, pct: f64) -> Result<(), CommandError>;
    /// Set shape variant and solid fill toggle.
    #[idempotent]
    fn set_shape_params(&mut self, variant: ShapeVariant, filled: bool)
    -> Result<(), CommandError>;
    /// Set shape tool drawing origin (top-left corner vs center).
    #[idempotent]
    fn set_shape_origin(&mut self, origin: ShapeOrigin) -> Result<(), CommandError>;
    /// Independent settings shared by both freehand fill modes.
    #[idempotent]
    fn set_enclose_mode(&mut self, mode: EncloseMode) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_ignore_exterior(&mut self, enabled: bool) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_target(&mut self, target: EncloseTarget) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_gap_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_expand_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_antialias(&mut self, level: i64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_all_layers(&mut self, enabled: bool) -> Result<(), CommandError>;
    #[idempotent]
    fn set_enclose_canvas_edge(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Set bucket fill full parameters.
    #[idempotent]
    fn set_bucket_params(
        &mut self,
        tolerance: i64,
        fill_gap: i64,
        antialias_level: i64,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
    ) -> Result<(), CommandError>;
    /// Set bucket tolerance from normalized slider position (`0.0..=100.0`, `0..=255`).
    #[idempotent]
    fn set_bucket_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set bucket fill gap from normalized slider position (`0.0..=100.0`, `0..=64`).
    #[idempotent]
    fn set_bucket_gap_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set bucket fill texture mode (Solid / Screentone / MangaGrid / Plaid).
    #[idempotent]
    fn set_bucket_texture(&mut self, texture: BucketTexture) -> Result<(), CommandError>;
    /// Set bucket pattern single-element size in px (`1.0..=128.0`).
    #[idempotent]
    fn set_bucket_pattern_size(&mut self, size: f64) -> Result<(), CommandError>;
    /// Set bucket pattern single-element size from normalized logarithmic position (`0.0..=100.0`).
    #[idempotent]
    fn set_bucket_pattern_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Step bucket pattern single-element size by mouse wheel delta.
    #[idempotent]
    fn step_bucket_pattern_size(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set bucket pattern density percentage (`5.0..=95.0`).
    #[idempotent]
    fn set_bucket_pattern_density(&mut self, density: f64) -> Result<(), CommandError>;
    /// Set bucket pattern density from normalized slider position (`0.0..=100.0`, `5..=95`).
    #[idempotent]
    fn set_bucket_pattern_density_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Step bucket pattern density percentage by mouse wheel delta.
    #[idempotent]
    fn step_bucket_pattern_density(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Select active bucket plaid texture preset by id.
    #[idempotent]
    fn set_bucket_plaid_preset(&mut self, preset_id: String) -> Result<(), CommandError>;
    /// Set bucket plaid repeat tile size in px (`16.0..=512.0`).
    #[idempotent]
    fn set_bucket_plaid_tile_size(&mut self, size: f64) -> Result<(), CommandError>;
    /// Step bucket plaid repeat tile size by mouse wheel delta.
    #[idempotent]
    fn step_bucket_plaid_tile_size(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set bucket plaid rotation angle in degrees (`-180.0..=180.0`).
    #[idempotent]
    fn set_bucket_plaid_angle_deg(&mut self, angle_deg: f64) -> Result<(), CommandError>;
    /// Step bucket plaid rotation angle by mouse wheel delta.
    #[idempotent]
    fn step_bucket_plaid_angle_deg(&mut self, delta: f64) -> Result<(), CommandError>;
    /// Set bucket plaid coloring mode.
    #[idempotent]
    fn set_bucket_plaid_color_mode(&mut self, mode: PlaidColorMode) -> Result<(), CommandError>;
    /// Toggle twill weave micro-texture on bucket plaid fills.
    #[idempotent]
    fn set_bucket_plaid_twill(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Toggle interactive drag-to-scale while dragging a bucket plaid fill preview.
    #[idempotent]
    fn set_bucket_plaid_drag_scale(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Cancel an active interactive bucket fill drag preview (Esc).
    fn cancel_bucket_drag(&mut self) -> Result<(), CommandError>;
    /// Open the custom bucket plaid preset editor (empty id opens from active preset as template).
    #[idempotent]
    fn open_bucket_plaid_editor(&mut self, preset_id: String) -> Result<(), CommandError>;
    /// Close the custom bucket plaid preset editor dialog.
    #[idempotent]
    fn close_bucket_plaid_editor(&mut self) -> Result<(), CommandError>;
    /// Update live draft fields inside the custom bucket plaid preset editor.
    #[allow(clippy::too_many_arguments)]
    #[idempotent]
    fn update_bucket_plaid_editor(
        &mut self,
        name: String,
        structure_id: String,
        base_hex: String,
        primary_hex: String,
        secondary_hex: String,
        accent_hex: String,
        tile_size: f64,
        twill: bool,
    ) -> Result<(), CommandError>;
    /// Fill one plaid editor color slot (`base`, `primary`, `secondary`, `accent`) with current foreground color.
    fn pick_foreground_for_plaid_slot(&mut self, slot: String) -> Result<(), CommandError>;
    /// Set one plaid editor color slot (`base`, `primary`, `secondary`, `accent`) from an ARGB integer.
    #[idempotent]
    fn set_bucket_plaid_editor_slot_argb(
        &mut self,
        slot: String,
        argb: i64,
    ) -> Result<(), CommandError>;
    /// Save the plaid editor draft as a custom preset (create new or overwrite existing custom preset).
    fn save_bucket_plaid_custom_preset(&mut self, as_new: bool) -> Result<(), CommandError>;
    /// Delete a user-defined custom bucket plaid preset by id.
    fn delete_bucket_plaid_custom_preset(&mut self, preset_id: String) -> Result<(), CommandError>;
    /// Set magic wand tolerance (0–255).
    #[idempotent]
    fn set_magic_wand_tolerance(&mut self, tolerance: i64) -> Result<(), CommandError>;
    /// Set magic wand tolerance from normalized slider position (`0.0..=100.0`, `0..=255`).
    #[idempotent]
    fn set_wand_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set selection tool shape, additive toggle, and selection pen diameter.
    #[idempotent]
    fn set_selection_params(
        &mut self,
        shape: SelectionShape,
        additive: bool,
        selection_pen_size: f64,
    ) -> Result<(), CommandError>;
    /// Toggle additive (multi-select) selection mode without touching other tool parameters.
    #[idempotent]
    fn set_selection_additive(&mut self, additive: bool) -> Result<(), CommandError>;
    /// Toggle subtractive selection mode for freehand lasso (mutually exclusive with additive).
    #[idempotent]
    fn set_selection_subtract(&mut self, subtract: bool) -> Result<(), CommandError>;
    /// Commit an in-progress polygon selection (>= 3 vertices) into the active selection mask.
    fn polygon_selection_commit(&mut self) -> Result<(), CommandError>;
    /// Remove the most recently placed vertex of an in-progress polygon selection.
    fn polygon_selection_undo_point(&mut self) -> Result<(), CommandError>;
    /// Cancel an in-progress polygon selection without modifying the current selection mask.
    fn polygon_selection_cancel(&mut self) -> Result<(), CommandError>;
    /// Cancel the pending 1st start anchor of the Perspective Pen tool.
    fn perspective_pen_clear_anchor(&mut self) -> Result<(), CommandError>;
    /// Configure display policy for the touch-mode top-left canvas quick-action bar.
    #[idempotent]
    fn set_touch_action_bar_mode(&mut self, mode: TouchActionBarMode) -> Result<(), CommandError>;
    /// Toggle a virtual keyboard modifier (`Shift` / `Alt` / `Ctrl`) for touch/tablet drawing.
    #[idempotent]
    fn set_touch_modifier(
        &mut self,
        modifier: TouchModifierKind,
        active: bool,
    ) -> Result<(), CommandError>;
    /// Clear all active virtual touch keyboard modifiers.
    #[idempotent]
    fn clear_touch_modifiers(&mut self) -> Result<(), CommandError>;
    /// Smart touch eyedropper action: sample immediately at the active hover cursor when
    /// hovering inside the canvas, otherwise toggle a single-shot eyedropper (virtual Alt)
    /// that disarms automatically after one canvas pick.
    fn touch_eyedropper_trigger(&mut self) -> Result<(), CommandError>;
    /// Set selection pen diameter from normalized logarithmic slider position (`0.0..=100.0`, `1..=500`).
    #[idempotent]
    fn set_selection_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    /// Set selection pen mode (Add vs Erase).
    #[idempotent]
    fn set_selection_pen_mode(&mut self, mode: SelectionPenMode) -> Result<(), CommandError>;
    /// Toggle pressure sensitivity for the selection pen tool.
    #[idempotent]
    fn set_selection_pen_pressure_enabled(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Toggle semi-transparent selection mask preview/overlay for the lasso tool.
    #[idempotent]
    fn set_lasso_mask_enabled(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Toggle whether the brush cursor ring follows the live pressure-driven
    /// brush diameter during a stroke (off keeps the fixed maximum diameter).
    #[idempotent]
    fn set_brush_cursor_follows_pressure(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Toggle whether the eyedropper samples raw layer pixels ignoring blend modes,
    /// layer opacity, and clipping masks.
    #[idempotent]
    fn set_eyedropper_ignore_layer_effects(&mut self, enabled: bool) -> Result<(), CommandError>;
    /// Set whether layer move crops pixels pushed outside canvas bounds.
    #[idempotent]
    fn set_layer_adjust_crop_outside(&mut self, crop: bool) -> Result<(), CommandError>;
    /// Append a control point to the active curve brush path.
    fn curve_pen_add_point(&mut self, x: f64, y: f64, pressure: f64) -> Result<(), CommandError>;
    /// Stroke the active curve brush path onto the selected layer with the active brush.
    fn curve_pen_commit(&mut self) -> Result<(), CommandError>;
    /// Clear the active curve brush path without stroking.
    fn curve_pen_clear(&mut self) -> Result<(), CommandError>;
    /// Configure Photoshop-style vector pen mode and options.
    #[idempotent]
    fn set_vector_pen_params(
        &mut self,
        mode: VectorPenMode,
        rubber_band: bool,
        auto_add_delete: bool,
    ) -> Result<(), CommandError>;
    /// Convert the active vector pen path into a canvas selection (Cmd/Ctrl + Enter).
    fn vector_pen_make_selection(&mut self, additive: bool) -> Result<(), CommandError>;
    /// Stroke the active vector pen path onto the selected layer with the active brush.
    fn vector_pen_stroke_path(&mut self) -> Result<(), CommandError>;
    /// Fill the active vector pen path onto the selected layer with the primary color.
    fn vector_pen_fill_path(&mut self) -> Result<(), CommandError>;
    /// Confirm/commit the active vector pen path (Enter key: in Shape mode fills & clears; in Path mode finishes open session).
    fn vector_pen_commit(&mut self) -> Result<(), CommandError>;
    /// Delete the selected (or last) anchor of the active vector pen path (Backspace / Delete).
    fn vector_pen_delete_anchor(&mut self) -> Result<(), CommandError>;
    /// Clear the active vector pen path (Esc).
    fn vector_pen_clear(&mut self) -> Result<(), CommandError>;

    // --- Brush Library & 23-Attribute Editor ---
    /// Select a brush preset by id.
    #[idempotent]
    fn select_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
    /// Load a brush preset into the editor draft and open BrushEditor.
    fn begin_edit_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
    /// Switch the brush preset currently loaded in the Brush Studio editor without closing it.
    #[idempotent]
    fn select_brush_for_editing(&mut self, brush_id: String) -> Result<(), CommandError>;
    /// Create a new blank custom brush preset and load it in the editor.
    fn create_new_brush(&mut self) -> Result<(), CommandError>;
    /// Reset a brush preset (built-in or saved custom) back to its base defaults.
    fn reset_brush_preset(&mut self, brush_id: String) -> Result<(), CommandError>;
    /// Select a tip shape asset in the brush editor draft and sync base geometry.
    #[idempotent]
    fn select_brush_draft_shape(&mut self, shape_id: String) -> Result<(), CommandError>;
    /// Update the 23+ attributes in the brush editor draft.
    #[idempotent]
    fn update_brush_draft(&mut self, draft: BrushPresetInfo) -> Result<(), CommandError>;
    /// Set brush editor basic tip & stroke attributes (name, shape, shape_id, author, version, spacing, hardness, flow, scatter, antialias).
    #[idempotent]
    fn set_brush_draft_basic(
        &mut self,
        name: String,
        shape: BrushShapeKind,
        shape_id: String,
        author: String,
        version: String,
        spacing: f64,
        hardness: f64,
        flow: f64,
        scatter: f64,
        antialias_level: i64,
    ) -> Result<(), CommandError>;
    /// Set brush editor rotation and pixel-snap attributes.
    #[idempotent]
    fn set_brush_draft_rotation(
        &mut self,
        random_rotation: bool,
        smooth_rotation: bool,
        rotation_jitter: f64,
        snap_to_pixel: bool,
    ) -> Result<(), CommandError>;
    /// Set brush editor hollow-stroke attributes.
    #[idempotent]
    fn set_brush_draft_hollow(
        &mut self,
        hollow_enabled: bool,
        hollow_ratio: f64,
        hollow_erase_occluded_parts: bool,
    ) -> Result<(), CommandError>;
    /// Set brush editor screentone attributes.
    #[idempotent]
    fn set_brush_draft_screentone(
        &mut self,
        screentone_enabled: bool,
        screentone_shape: BrushShapeKind,
        screentone_spacing: f64,
        screentone_dot_size: f64,
        screentone_rotation: f64,
        screentone_softness: f64,
    ) -> Result<(), CommandError>;
    /// Set brush tip optics, auto-spacing, and painting mode attributes on the brush draft.
    #[idempotent]
    fn set_brush_draft_tip_optics(
        &mut self,
        ratio: f64,
        hfade: f64,
        vfade: f64,
        spikes: i64,
        density: f64,
        randomness: f64,
        use_auto_spacing: bool,
        auto_spacing_coeff: f64,
        isotropic_spacing: bool,
        paint_mode: i64,
        creamy_alpha_darken: bool,
        opacity: f64,
    ) -> Result<(), CommandError>;
    /// Set a dynamic sensor channel (`size`, `opacity`, `flow`, `softness`, `rotation`, `ratio`, `spacing`, `scatter`, `hue`, `saturation`, `value`) on the brush draft.
    #[idempotent]
    fn set_brush_draft_dynamics_channel(
        &mut self,
        channel: String,
        enabled: bool,
        curve: String,
        sensor: String,
        combine_mode: i64,
    ) -> Result<(), CommandError>;
    /// Set per-brush compositing blend mode on the brush editor draft.
    #[idempotent]
    fn set_brush_draft_blend_mode(&mut self, mode: BlendMode) -> Result<(), CommandError>;
    /// Set Masked Brush (dual-tip dynamic mask) attributes on the brush editor draft.
    #[allow(clippy::too_many_arguments)]
    #[idempotent]
    fn set_brush_draft_masked_brush(
        &mut self,
        enabled: bool,
        shape: i64,
        shape_id: String,
        size_scale: f64,
        hardness: f64,
        ratio: f64,
        rotation: f64,
        rotation_jitter: f64,
        scatter: f64,
        blend_mode: i64,
        opacity: f64,
    ) -> Result<(), CommandError>;
    /// Set Pattern paper texture attributes on the brush editor draft.
    #[idempotent]
    fn set_brush_draft_pattern(
        &mut self,
        enabled: bool,
        pattern_id: String,
        scale: f64,
        strength: f64,
        mode: i64,
        invert: bool,
    ) -> Result<(), CommandError>;
    /// Set HSV color jitter dynamics attributes on the brush editor draft.
    #[idempotent]
    fn set_brush_draft_color_jitter(
        &mut self,
        enabled: bool,
        hue_jitter: f64,
        saturation_jitter: f64,
        value_jitter: f64,
    ) -> Result<(), CommandError>;
    /// Toggle whether the brush editor draft operates as an eraser preset.
    #[idempotent]
    fn set_brush_draft_eraser(&mut self, is_eraser: bool) -> Result<(), CommandError>;
    /// Set Color Smudge engine parameters on the brush editor draft.
    #[idempotent]
    fn set_brush_draft_smudge(
        &mut self,
        enabled: bool,
        smudge_rate: f64,
        color_rate: f64,
        dulling: bool,
        overlay: bool,
    ) -> Result<(), CommandError>;
    /// Select the active curve channel tab in Brush Studio (`"size"`, `"opacity"`, etc.).
    #[idempotent]
    fn set_brush_editor_curve_channel(&mut self, channel: String) -> Result<(), CommandError>;
    /// Save the brush editor draft back into the brush library.
    fn save_brush_draft(&mut self) -> Result<(), CommandError>;
    /// Duplicate an existing brush preset.
    fn duplicate_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
    /// Delete a user-defined brush preset.
    fn delete_brush(&mut self, brush_id: String) -> Result<(), CommandError>;
    /// Import a `.mrb`, `.abr`, or `.kpp` brush file from disk.
    fn import_brush_file(&mut self, path: String) -> Result<(), CommandError>;
    /// Export a brush preset to a `.mrb` file on disk.
    fn export_brush_file(&mut self, brush_id: String, path: String) -> Result<(), CommandError>;
    /// Import a custom `.svg` or `.png` brush tip shape.
    fn import_brush_shape_file(&mut self, path: String) -> Result<(), CommandError>;
    /// Import a custom grayscale paper pattern texture image from disk.
    fn import_brush_pattern_file(&mut self, path: String) -> Result<(), CommandError>;
}
