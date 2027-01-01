//! WorkspaceCommands forwarding router.

use bern::CommandError;
use misa_rin_protocol::misarin::{
    self, BlendMode, BrushPresetInfo, BrushShapeKind, BucketTexture, CanvasTool, DialogKind,
    EncloseMode, EncloseTarget, LiquifyMode, NewCanvasCategory, PlaidColorMode, ScatterTexture,
    SelectionPenMode, SelectionShape, ShapeOrigin, ShapeVariant, ShortcutPreset, SprayMode,
    SprayTexture, StrokeSliderRange, SwallowColorLineMode, TouchActionBarMode, TouchModifierKind,
    VectorPenMode, WorkspaceLayout,
};

use super::MisaRinEngine;

impl misarin::WorkspaceCommands for MisaRinEngine {
    // =========================================================================
    // Workspace, Tabs & Dialogs
    // =========================================================================
    fn new_canvas(&mut self, width: i64, height: i64) -> Result<(), CommandError> {
        self.cmd_new_canvas(width, height)
    }

    fn new_canvas_with_options(
        &mut self,
        title: String,
        width: i64,
        height: i64,
        background_argb: i64,
    ) -> Result<(), CommandError> {
        self.cmd_new_canvas_with_options(title, width, height, background_argb)
    }

    fn set_new_canvas_category(&mut self, category: NewCanvasCategory) -> Result<(), CommandError> {
        self.cmd_set_new_canvas_category(category)
    }

    fn set_new_canvas_title(&mut self, title: String) -> Result<(), CommandError> {
        self.cmd_set_new_canvas_title(title)
    }

    fn select_new_canvas_preset(
        &mut self,
        preset_id: String,
        width: i64,
        height: i64,
    ) -> Result<(), CommandError> {
        self.cmd_select_new_canvas_preset(preset_id, width, height)
    }

    fn set_new_canvas_width(&mut self, width: i64) -> Result<(), CommandError> {
        self.cmd_set_new_canvas_width(width)
    }

    fn set_new_canvas_height(&mut self, height: i64) -> Result<(), CommandError> {
        self.cmd_set_new_canvas_height(height)
    }

    fn swap_new_canvas_dimensions(&mut self) -> Result<(), CommandError> {
        self.cmd_swap_new_canvas_dimensions()
    }

    fn toggle_new_canvas_lock_aspect(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_new_canvas_lock_aspect()
    }

    fn set_new_canvas_background(&mut self, background_argb: i64) -> Result<(), CommandError> {
        self.cmd_set_new_canvas_background(background_argb)
    }

    fn confirm_new_canvas(&mut self) -> Result<(), CommandError> {
        self.cmd_confirm_new_canvas()
    }

    fn switch_tab(&mut self, tab_id: String) -> Result<(), CommandError> {
        self.cmd_switch_tab(tab_id)
    }

    fn close_tab(&mut self, tab_id: String) -> Result<(), CommandError> {
        self.cmd_close_tab(tab_id)
    }

    fn reorder_tabs(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError> {
        self.cmd_reorder_tabs(from_index, to_index)
    }

    fn rename_tab(&mut self, tab_id: String, title: String) -> Result<(), CommandError> {
        self.cmd_rename_tab(tab_id, title)
    }

    fn set_workspace_layout(&mut self, layout: WorkspaceLayout) -> Result<(), CommandError> {
        self.cmd_set_workspace_layout(layout)
    }

    fn toggle_panel(&mut self, panel_id: String) -> Result<(), CommandError> {
        self.cmd_toggle_panel(panel_id)
    }

    fn set_panel_splits(
        &mut self,
        sai2_tool_split: f64,
        sai2_layer_split: f64,
        floating_color_height: f64,
        sai2_color_height: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_panel_splits(
            sai2_tool_split,
            sai2_layer_split,
            floating_color_height,
            sai2_color_height,
        )
    }

    fn open_dialog(&mut self, dialog: DialogKind) -> Result<(), CommandError> {
        self.cmd_open_dialog(dialog)
    }

    fn close_dialog(&mut self) -> Result<(), CommandError> {
        self.cmd_close_dialog()
    }

    fn complete_onboarding(&mut self) -> Result<(), CommandError> {
        self.cmd_complete_onboarding()
    }

    fn skip_onboarding(&mut self) -> Result<(), CommandError> {
        self.cmd_skip_onboarding()
    }

    fn open_onboarding(&mut self) -> Result<(), CommandError> {
        self.cmd_open_onboarding()
    }

    fn set_optional_feature(&mut self, feature: String, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_optional_feature(feature, enabled)
    }

    fn apply_optional_features_preset(&mut self, preset: String) -> Result<(), CommandError> {
        self.cmd_apply_optional_features_preset(preset)
    }

    fn set_toolbar_tool_visible(
        &mut self,
        tool_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_toolbar_tool_visible(tool_id, visible)
    }

    fn reorder_toolbar_tool(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError> {
        self.cmd_reorder_toolbar_tool(from_index, to_index)
    }

    fn apply_toolbar_preset(&mut self, preset: String) -> Result<(), CommandError> {
        self.cmd_apply_toolbar_preset(preset)
    }

    fn reset_toolbar_config(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_toolbar_config()
    }

    fn set_perf_overlay(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_perf_overlay(enabled)
    }

    // =========================================================================
    // =========================================================================
    fn undo(&mut self) -> Result<(), CommandError> {
        self.cmd_undo()
    }

    fn redo(&mut self) -> Result<(), CommandError> {
        self.cmd_redo()
    }

    // =========================================================================
    // =========================================================================
    fn select_tool(&mut self, tool: CanvasTool) -> Result<(), CommandError> {
        self.cmd_select_tool(tool)
    }

    fn set_pen_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.cmd_set_pen_size(size)
    }

    fn set_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_pen_size_pos(pos)
    }

    fn preview_brush_size_pos(&mut self, tool: CanvasTool, pos: f64) -> Result<(), CommandError> {
        self.cmd_preview_brush_size_pos(tool, pos)
    }

    fn step_brush_preset(&mut self, larger: bool) -> Result<(), CommandError> {
        self.cmd_step_brush_preset(larger)
    }

    fn set_shortcut_query(&mut self, query: String) -> Result<(), CommandError> {
        self.cmd_set_shortcut_query(query)
    }

    fn set_shortcut(&mut self, id: String, keys: String) -> Result<(), CommandError> {
        self.cmd_set_shortcut(id, keys)
    }

    fn reset_shortcut(&mut self, id: String) -> Result<(), CommandError> {
        self.cmd_reset_shortcut(id)
    }

    fn reassign_shortcut(&mut self) -> Result<(), CommandError> {
        self.cmd_reassign_shortcut()
    }

    fn import_shortcuts(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_shortcuts(path)
    }

    fn export_shortcuts(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_export_shortcuts(path)
    }

    fn reset_shortcuts(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_shortcuts()
    }

    fn set_shortcut_preset(&mut self, preset: ShortcutPreset) -> Result<(), CommandError> {
        self.cmd_set_shortcut_preset(preset)
    }

    fn set_brush_drag(
        &mut self,
        gesture: misa_rin_protocol::misarin::BrushDragBinding,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_drag(gesture)
    }

    fn set_lasso_add_modifier(
        &mut self,
        modifier: misa_rin_protocol::misarin::LassoModifier,
    ) -> Result<(), CommandError> {
        self.cmd_set_lasso_add_modifier(modifier)
    }

    fn set_lasso_subtract_modifier(
        &mut self,
        modifier: misa_rin_protocol::misarin::LassoModifier,
    ) -> Result<(), CommandError> {
        self.cmd_set_lasso_subtract_modifier(modifier)
    }

    fn step_pen_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_pen_size(delta)
    }

    fn cycle_pen_slider_range(&mut self) -> Result<(), CommandError> {
        self.cmd_cycle_pen_slider_range()
    }

    fn set_pen_slider_range(&mut self, range: StrokeSliderRange) -> Result<(), CommandError> {
        self.cmd_set_pen_slider_range(range)
    }

    fn set_eraser_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.cmd_set_eraser_size(size)
    }

    fn set_eraser_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_eraser_size_pos(pos)
    }

    fn step_eraser_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_eraser_size(delta)
    }

    fn set_eraser_slider_range(&mut self, range: StrokeSliderRange) -> Result<(), CommandError> {
        self.cmd_set_eraser_slider_range(range)
    }

    fn set_global_eraser_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_global_eraser_mode(enabled)
    }

    fn set_stabilizer_strength(&mut self, strength: f64) -> Result<(), CommandError> {
        self.cmd_set_stabilizer_strength(strength)
    }

    fn set_stabilizer_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_stabilizer_pct(pct)
    }

    fn step_stabilizer(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_stabilizer(delta)
    }

    fn set_streamline_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_streamline_enabled(enabled)
    }

    fn set_streamline_strength(&mut self, strength: f64) -> Result<(), CommandError> {
        self.cmd_set_streamline_strength(strength)
    }

    fn set_streamline_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_streamline_pct(pct)
    }

    fn step_streamline(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_streamline(delta)
    }

    fn set_stylus_pressure(&mut self, enabled: bool, curve: f64) -> Result<(), CommandError> {
        self.cmd_set_stylus_pressure(enabled, curve)
    }

    fn set_touch_drawing(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_touch_drawing(enabled)
    }

    fn set_block_ui_touch_while_drawing(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_block_ui_touch_while_drawing(enabled)
    }

    fn set_simulate_pressure(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_simulate_pressure(enabled)
    }

    fn set_pen_antialias_level(&mut self, level: i64) -> Result<(), CommandError> {
        self.cmd_set_pen_antialias_level(level)
    }

    fn set_spray_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
        mode: SprayMode,
    ) -> Result<(), CommandError> {
        self.cmd_set_spray_params(size, range, mode)
    }

    fn set_spray_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_size_pos(pos)
    }

    fn step_spray_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_spray_size(delta)
    }

    fn set_spray_texture(&mut self, texture: SprayTexture) -> Result<(), CommandError> {
        self.cmd_set_spray_texture(texture)
    }

    fn set_spray_flow_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_flow_pos(pos)
    }

    fn set_spray_hardness_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_hardness_pos(pos)
    }

    fn set_spray_screentone_spacing(&mut self, spacing: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_screentone_spacing(spacing)
    }

    fn set_spray_screentone_spacing_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_screentone_spacing_pos(pos)
    }

    fn step_spray_screentone_spacing(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_spray_screentone_spacing(delta)
    }

    fn set_spray_screentone_angle(&mut self, angle: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_screentone_angle(angle)
    }

    fn set_spray_screentone_angle_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_screentone_angle_pos(pos)
    }

    fn step_spray_screentone_angle(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_spray_screentone_angle(delta)
    }

    fn set_spray_screentone_softness_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_spray_screentone_softness_pos(pos)
    }

    fn set_scatter_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
    ) -> Result<(), CommandError> {
        self.cmd_set_scatter_params(size, range)
    }

    fn set_scatter_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_size_pos(pos)
    }

    fn step_scatter_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_scatter_size(delta)
    }

    fn set_scatter_texture(&mut self, texture: ScatterTexture) -> Result<(), CommandError> {
        self.cmd_set_scatter_texture(texture)
    }

    fn set_scatter_particle_size(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_particle_size(pct)
    }

    fn set_scatter_particle_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_particle_size_pos(pos)
    }

    fn step_scatter_particle_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_scatter_particle_size(delta)
    }

    fn set_scatter_density_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_density_pos(pos)
    }

    fn set_scatter_size_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_size_jitter_pos(pos)
    }

    fn set_scatter_rotation_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_rotation_jitter_pos(pos)
    }

    fn set_scatter_angle_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_angle_pos(pos)
    }

    fn set_scatter_opacity_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_opacity_jitter_pos(pos)
    }

    fn set_scatter_hue_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_hue_jitter_pos(pos)
    }

    fn set_scatter_lightness_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_lightness_jitter_pos(pos)
    }

    fn set_scatter_aspect_ratio_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_scatter_aspect_ratio_pos(pos)
    }

    fn set_smudge_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_smudge_params(size, strength, softness)
    }

    fn set_smudge_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_smudge_size_pos(pos)
    }

    fn set_smudge_strength_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_smudge_strength_pct(pct)
    }

    fn set_smudge_softness_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_smudge_softness_pct(pct)
    }

    fn set_grab_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_grab_size_pos(pos)
    }

    fn cancel_grab(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_grab()
    }

    fn set_liquify_mode(&mut self, mode: LiquifyMode) -> Result<(), CommandError> {
        self.cmd_set_liquify_mode(mode)
    }

    fn set_liquify_pressure(&mut self, size: bool, strength: bool) -> Result<(), CommandError> {
        self.cmd_set_liquify_pressure(size, strength)
    }

    fn set_liquify_hardness(&mut self, hardness: f64) -> Result<(), CommandError> {
        self.cmd_set_liquify_hardness(hardness)
    }

    fn set_liquify_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
        mix: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_liquify_params(size, strength, softness, mix)
    }

    fn set_liquify_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_liquify_size_pos(pos)
    }

    fn set_liquify_strength_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_liquify_strength_pct(pct)
    }

    fn set_liquify_softness_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_liquify_softness_pct(pct)
    }

    fn set_liquify_blend_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_liquify_blend_pct(pct)
    }

    fn set_shape_params(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_shape_params(variant, filled)
    }

    fn set_shape_origin(&mut self, origin: ShapeOrigin) -> Result<(), CommandError> {
        self.cmd_set_shape_origin(origin)
    }

    fn set_enclose_mode(&mut self, mode: EncloseMode) -> Result<(), CommandError> {
        self.cmd_set_enclose_mode(mode)
    }

    fn set_enclose_ignore_exterior(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_enclose_ignore_exterior(enabled)
    }

    fn set_enclose_target(&mut self, target: EncloseTarget) -> Result<(), CommandError> {
        self.cmd_set_enclose_target(target)
    }

    fn set_enclose_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_enclose_tolerance_pos(pos)
    }

    fn set_enclose_gap_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_enclose_gap_pos(pos)
    }

    fn set_enclose_expand_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_enclose_expand_pos(pos)
    }

    fn set_enclose_antialias(&mut self, level: i64) -> Result<(), CommandError> {
        self.cmd_set_enclose_antialias(level)
    }

    fn set_enclose_all_layers(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_enclose_all_layers(enabled)
    }

    fn set_enclose_canvas_edge(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_enclose_canvas_edge(enabled)
    }

    fn set_bucket_params(
        &mut self,
        tolerance: i64,
        fill_gap: i64,
        antialias_level: i64,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
    ) -> Result<(), CommandError> {
        self.cmd_set_bucket_params(
            tolerance,
            fill_gap,
            antialias_level,
            sample_all_layers,
            contiguous,
            swallow_color_line,
            swallow_mode,
        )
    }

    fn set_bucket_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_tolerance_pos(pos)
    }

    fn set_bucket_gap_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_gap_pos(pos)
    }

    fn set_bucket_texture(&mut self, texture: BucketTexture) -> Result<(), CommandError> {
        self.cmd_set_bucket_texture(texture)
    }

    fn set_bucket_pattern_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_pattern_size(size)
    }

    fn set_bucket_pattern_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_pattern_size_pos(pos)
    }

    fn step_bucket_pattern_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_bucket_pattern_size(delta)
    }

    fn set_bucket_pattern_density(&mut self, density: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_pattern_density(density)
    }

    fn set_bucket_pattern_density_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_pattern_density_pos(pos)
    }

    fn step_bucket_pattern_density(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_bucket_pattern_density(delta)
    }

    fn set_bucket_plaid_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_set_bucket_plaid_preset(preset_id)
    }

    fn set_bucket_plaid_tile_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_plaid_tile_size(size)
    }

    fn step_bucket_plaid_tile_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_bucket_plaid_tile_size(delta)
    }

    fn set_bucket_plaid_angle_deg(&mut self, angle_deg: f64) -> Result<(), CommandError> {
        self.cmd_set_bucket_plaid_angle_deg(angle_deg)
    }

    fn step_bucket_plaid_angle_deg(&mut self, delta: f64) -> Result<(), CommandError> {
        self.cmd_step_bucket_plaid_angle_deg(delta)
    }

    fn set_bucket_plaid_color_mode(&mut self, mode: PlaidColorMode) -> Result<(), CommandError> {
        self.cmd_set_bucket_plaid_color_mode(mode)
    }

    fn set_bucket_plaid_twill(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_bucket_plaid_twill(enabled)
    }

    fn set_bucket_plaid_drag_scale(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_bucket_plaid_drag_scale(enabled)
    }

    fn cancel_bucket_drag(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_bucket_drag()
    }

    fn open_bucket_plaid_editor(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_open_bucket_plaid_editor(preset_id)
    }

    fn close_bucket_plaid_editor(&mut self) -> Result<(), CommandError> {
        self.cmd_close_bucket_plaid_editor()
    }

    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<(), CommandError> {
        self.cmd_update_bucket_plaid_editor(
            name,
            structure_id,
            base_hex,
            primary_hex,
            secondary_hex,
            accent_hex,
            tile_size,
            twill,
        )
    }

    fn pick_foreground_for_plaid_slot(&mut self, slot: String) -> Result<(), CommandError> {
        self.cmd_pick_foreground_for_plaid_slot(slot)
    }

    fn set_bucket_plaid_editor_slot_argb(
        &mut self,
        slot: String,
        argb: i64,
    ) -> Result<(), CommandError> {
        self.cmd_set_bucket_plaid_editor_slot_argb(slot, argb)
    }

    fn save_bucket_plaid_custom_preset(&mut self, as_new: bool) -> Result<(), CommandError> {
        self.cmd_save_bucket_plaid_custom_preset(as_new)
    }

    fn delete_bucket_plaid_custom_preset(&mut self, preset_id: String) -> Result<(), CommandError> {
        self.cmd_delete_bucket_plaid_custom_preset(preset_id)
    }

    fn set_magic_wand_tolerance(&mut self, tolerance: i64) -> Result<(), CommandError> {
        self.cmd_set_magic_wand_tolerance(tolerance)
    }

    fn set_wand_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_wand_tolerance_pos(pos)
    }

    fn set_selection_params(
        &mut self,
        shape: SelectionShape,
        additive: bool,
        selection_pen_size: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_selection_params(shape, additive, selection_pen_size)
    }

    fn set_selection_additive(&mut self, additive: bool) -> Result<(), CommandError> {
        self.cmd_set_selection_additive(additive)
    }

    fn set_selection_subtract(&mut self, subtract: bool) -> Result<(), CommandError> {
        self.cmd_set_selection_subtract(subtract)
    }

    fn polygon_selection_commit(&mut self) -> Result<(), CommandError> {
        self.cmd_polygon_selection_commit()
    }

    fn polygon_selection_undo_point(&mut self) -> Result<(), CommandError> {
        self.cmd_polygon_selection_undo_point()
    }

    fn polygon_selection_cancel(&mut self) -> Result<(), CommandError> {
        self.cmd_polygon_selection_cancel()
    }

    fn perspective_pen_clear_anchor(&mut self) -> Result<(), CommandError> {
        self.cmd_perspective_pen_clear_anchor()
    }

    fn set_touch_action_bar_mode(&mut self, mode: TouchActionBarMode) -> Result<(), CommandError> {
        self.cmd_set_touch_action_bar_mode(mode)
    }

    fn set_touch_modifier(
        &mut self,
        modifier: TouchModifierKind,
        active: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_touch_modifier(modifier, active)
    }

    fn clear_touch_modifiers(&mut self) -> Result<(), CommandError> {
        self.cmd_clear_touch_modifiers()
    }

    fn touch_eyedropper_trigger(&mut self) -> Result<(), CommandError> {
        self.cmd_touch_eyedropper_trigger()
    }

    fn set_selection_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_selection_pen_size_pos(pos)
    }

    fn set_selection_pen_mode(&mut self, mode: SelectionPenMode) -> Result<(), CommandError> {
        self.cmd_set_selection_pen_mode(mode)
    }

    fn set_selection_pen_pressure_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_selection_pen_pressure_enabled(enabled)
    }

    fn set_lasso_mask_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_lasso_mask_enabled(enabled)
    }

    fn set_brush_cursor_follows_pressure(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_brush_cursor_follows_pressure(enabled)
    }

    fn set_eyedropper_ignore_layer_effects(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.cmd_set_eyedropper_ignore_layer_effects(enabled)
    }

    fn set_layer_adjust_crop_outside(&mut self, crop: bool) -> Result<(), CommandError> {
        self.cmd_set_layer_adjust_crop_outside(crop)
    }

    fn curve_pen_add_point(&mut self, x: f64, y: f64, pressure: f64) -> Result<(), CommandError> {
        self.cmd_curve_pen_add_point(x, y, pressure)
    }

    fn curve_pen_commit(&mut self) -> Result<(), CommandError> {
        self.cmd_curve_pen_commit()
    }

    fn curve_pen_clear(&mut self) -> Result<(), CommandError> {
        self.cmd_curve_pen_clear()
    }

    fn set_vector_pen_params(
        &mut self,
        mode: VectorPenMode,
        rubber_band: bool,
        auto_add_delete: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_vector_pen_params(mode, rubber_band, auto_add_delete)
    }

    fn vector_pen_make_selection(&mut self, additive: bool) -> Result<(), CommandError> {
        self.cmd_vector_pen_make_selection(additive)
    }

    fn vector_pen_stroke_path(&mut self) -> Result<(), CommandError> {
        self.cmd_vector_pen_stroke_path()
    }

    fn vector_pen_fill_path(&mut self) -> Result<(), CommandError> {
        self.cmd_vector_pen_fill_path()
    }

    fn vector_pen_commit(&mut self) -> Result<(), CommandError> {
        self.cmd_vector_pen_commit()
    }

    fn vector_pen_delete_anchor(&mut self) -> Result<(), CommandError> {
        self.cmd_vector_pen_delete_anchor()
    }

    fn vector_pen_clear(&mut self) -> Result<(), CommandError> {
        self.cmd_vector_pen_clear()
    }

    // =========================================================================
    // =========================================================================
    fn select_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.cmd_select_brush(brush_id)
    }

    fn begin_edit_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.cmd_begin_edit_brush(brush_id)
    }

    fn select_brush_for_editing(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.cmd_select_brush_for_editing(brush_id)
    }

    fn create_new_brush(&mut self) -> Result<(), CommandError> {
        self.cmd_create_new_brush()
    }

    fn reset_brush_preset(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.cmd_reset_brush_preset(brush_id)
    }

    fn select_brush_draft_shape(&mut self, shape_id: String) -> Result<(), CommandError> {
        self.cmd_select_brush_draft_shape(shape_id)
    }

    fn update_brush_draft(&mut self, draft: BrushPresetInfo) -> Result<(), CommandError> {
        self.cmd_update_brush_draft(draft)
    }

    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_basic(
            name,
            shape,
            shape_id,
            author,
            version,
            spacing,
            hardness,
            flow,
            scatter,
            antialias_level,
        )
    }

    fn set_brush_draft_rotation(
        &mut self,
        random_rotation: bool,
        smooth_rotation: bool,
        rotation_jitter: f64,
        snap_to_pixel: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_rotation(
            random_rotation,
            smooth_rotation,
            rotation_jitter,
            snap_to_pixel,
        )
    }

    fn set_brush_draft_hollow(
        &mut self,
        hollow_enabled: bool,
        hollow_ratio: f64,
        hollow_erase_occluded_parts: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_hollow(hollow_enabled, hollow_ratio, hollow_erase_occluded_parts)
    }

    fn set_brush_draft_screentone(
        &mut self,
        screentone_enabled: bool,
        screentone_shape: BrushShapeKind,
        screentone_spacing: f64,
        screentone_dot_size: f64,
        screentone_rotation: f64,
        screentone_softness: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_screentone(
            screentone_enabled,
            screentone_shape,
            screentone_spacing,
            screentone_dot_size,
            screentone_rotation,
            screentone_softness,
        )
    }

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
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_tip_optics(
            ratio,
            hfade,
            vfade,
            spikes,
            density,
            randomness,
            use_auto_spacing,
            auto_spacing_coeff,
            isotropic_spacing,
            paint_mode,
            creamy_alpha_darken,
            opacity,
        )
    }

    fn set_brush_draft_dynamics_channel(
        &mut self,
        channel: String,
        enabled: bool,
        curve: String,
        sensor: String,
        combine_mode: i64,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_dynamics_channel(channel, enabled, curve, sensor, combine_mode)
    }

    fn set_brush_draft_blend_mode(&mut self, mode: BlendMode) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_blend_mode(mode)
    }

    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_masked_brush(
            enabled,
            shape,
            shape_id,
            size_scale,
            hardness,
            ratio,
            rotation,
            rotation_jitter,
            scatter,
            blend_mode,
            opacity,
        )
    }

    fn set_brush_draft_pattern(
        &mut self,
        enabled: bool,
        pattern_id: String,
        scale: f64,
        strength: f64,
        mode: i64,
        invert: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_pattern(enabled, pattern_id, scale, strength, mode, invert)
    }

    fn set_brush_draft_color_jitter(
        &mut self,
        enabled: bool,
        hue_jitter: f64,
        saturation_jitter: f64,
        value_jitter: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_color_jitter(enabled, hue_jitter, saturation_jitter, value_jitter)
    }

    fn set_brush_draft_eraser(&mut self, is_eraser: bool) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_eraser(is_eraser)
    }

    fn set_brush_draft_smudge(
        &mut self,
        enabled: bool,
        smudge_rate: f64,
        color_rate: f64,
        dulling: bool,
        overlay: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_brush_draft_smudge(enabled, smudge_rate, color_rate, dulling, overlay)
    }

    fn set_brush_editor_curve_channel(&mut self, channel: String) -> Result<(), CommandError> {
        self.cmd_set_brush_editor_curve_channel(channel)
    }

    fn save_brush_draft(&mut self) -> Result<(), CommandError> {
        self.cmd_save_brush_draft()
    }

    fn duplicate_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.cmd_duplicate_brush(brush_id)
    }

    fn delete_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.cmd_delete_brush(brush_id)
    }

    fn import_brush_file(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_brush_file(path)
    }

    fn export_brush_file(&mut self, brush_id: String, path: String) -> Result<(), CommandError> {
        self.cmd_export_brush_file(brush_id, path)
    }

    fn import_brush_shape_file(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_brush_shape_file(path)
    }

    fn import_brush_pattern_file(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_brush_pattern_file(path)
    }
}
