//! CanvasCommands forwarding router.

use bern::CommandError;
use misa_rin_protocol::misarin::{
    self, BlendMode, CanvasAnchor, ColorPickerMode, ColorRangeEyedropperMode,
    ColorRangePreviewMode, ColorRangeSelectMode, ColorRangeThumbView, FilterKind,
    FilterSessionState, PaletteExportFormat, PerspectiveMode, ResampleMode, SymmetryMode,
    TextAlign, TextOrientation, TextToolState,
};

use super::MisaRinEngine;

impl misarin::CanvasCommands for MisaRinEngine {
    // =========================================================================
    // Layer System (27 Blend Modes)
    // =========================================================================
    fn add_layer(&mut self) -> Result<(), CommandError> {
        self.cmd_add_layer()
    }

    fn delete_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_delete_layer(layer_id)
    }

    fn duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_duplicate_layer(layer_id)
    }

    fn merge_layer_down(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_merge_layer_down(layer_id)
    }

    fn rasterize_text_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_rasterize_text_layer(layer_id)
    }

    fn rasterize_text_layer_from_guard(&mut self) -> Result<(), CommandError> {
        self.cmd_rasterize_text_layer_from_guard()
    }

    fn dismiss_text_layer_guard(&mut self) -> Result<(), CommandError> {
        self.cmd_dismiss_text_layer_guard()
    }

    fn set_text_layer_guard_hovered(&mut self, hovered: bool) -> Result<(), CommandError> {
        self.cmd_set_text_layer_guard_hovered(hovered)
    }

    fn select_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_select_layer(layer_id)
    }

    fn select_layer_toggle(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_select_layer_toggle(layer_id)
    }

    fn select_layer_range(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_select_layer_range(layer_id)
    }

    fn select_layer_for_context(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_select_layer_for_context(layer_id)
    }

    fn select_layer_add(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_select_layer_add(layer_id)
    }

    fn select_layer_as_first(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_select_layer_as_first(layer_id)
    }

    fn select_layer_as_last(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_select_layer_as_last(layer_id)
    }

    fn deselect_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_deselect_layer(layer_id)
    }

    fn select_all_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_select_all_layers()
    }

    fn deselect_multi_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_deselect_multi_layers()
    }

    fn select_layer_step(&mut self, delta: i64, extend: bool) -> Result<(), CommandError> {
        self.cmd_select_layer_step(delta, extend)
    }

    fn add_layer_group(&mut self) -> Result<(), CommandError> {
        self.cmd_add_layer_group()
    }

    fn group_selected_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_group_selected_layers()
    }

    fn ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_ungroup_layer(layer_id)
    }

    fn ungroup_selected_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_ungroup_selected_layers()
    }

    fn toggle_layer_group_expanded(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_toggle_layer_group_expanded(layer_id)
    }

    fn move_layer_out_of_group(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_move_layer_out_of_group(layer_id)
    }

    fn context_duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_context_duplicate_layer(layer_id)
    }

    fn context_merge_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_context_merge_layer(layer_id)
    }

    fn context_delete_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_context_delete_layer(layer_id)
    }

    fn context_group_layers(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_context_group_layers(layer_id)
    }

    fn context_ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_context_ungroup_layer(layer_id)
    }

    fn context_set_layer_visibility(
        &mut self,
        layer_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.cmd_context_set_layer_visibility(layer_id, visible)
    }

    fn context_set_layer_locked(
        &mut self,
        layer_id: String,
        locked: bool,
    ) -> Result<(), CommandError> {
        self.cmd_context_set_layer_locked(layer_id, locked)
    }

    fn context_set_layer_alpha_lock(
        &mut self,
        layer_id: String,
        alpha_lock: bool,
    ) -> Result<(), CommandError> {
        self.cmd_context_set_layer_alpha_lock(layer_id, alpha_lock)
    }

    fn context_set_layer_clipping_mask(
        &mut self,
        layer_id: String,
        clipping: bool,
    ) -> Result<(), CommandError> {
        self.cmd_context_set_layer_clipping_mask(layer_id, clipping)
    }

    fn context_fill_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_context_fill_layer(layer_id)
    }

    fn context_clear_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_context_clear_layer(layer_id)
    }

    fn duplicate_selected_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_duplicate_selected_layers()
    }

    fn merge_selected_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_merge_selected_layers()
    }

    fn delete_selected_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_delete_selected_layers()
    }

    fn clear_selected_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_clear_selected_layers()
    }

    fn fill_selected_layers(&mut self) -> Result<(), CommandError> {
        self.cmd_fill_selected_layers()
    }

    fn set_selected_layers_visibility(&mut self, visible: bool) -> Result<(), CommandError> {
        self.cmd_set_selected_layers_visibility(visible)
    }

    fn set_selected_layers_locked(&mut self, locked: bool) -> Result<(), CommandError> {
        self.cmd_set_selected_layers_locked(locked)
    }

    fn set_selected_layers_alpha_lock(&mut self, alpha_lock: bool) -> Result<(), CommandError> {
        self.cmd_set_selected_layers_alpha_lock(alpha_lock)
    }

    fn set_selected_layers_clipping_mask(&mut self, clipping: bool) -> Result<(), CommandError> {
        self.cmd_set_selected_layers_clipping_mask(clipping)
    }

    fn rename_layer(&mut self, layer_id: String, name: String) -> Result<(), CommandError> {
        self.cmd_rename_layer(layer_id, name)
    }

    fn reorder_layer(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError> {
        self.cmd_reorder_layer(from_index, to_index)
    }

    fn clear_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_clear_layer(layer_id)
    }

    fn fill_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_fill_layer(layer_id)
    }

    fn set_layer_visibility(
        &mut self,
        layer_id: String,
        visible: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_layer_visibility(layer_id, visible)
    }

    fn set_layer_opacity(&mut self, layer_id: String, opacity: f64) -> Result<(), CommandError> {
        self.cmd_set_layer_opacity(layer_id, opacity)
    }

    fn set_layer_opacity_pct(&mut self, layer_id: String, pct: f64) -> Result<(), CommandError> {
        self.cmd_set_layer_opacity_pct(layer_id, pct)
    }

    fn preview_layer_opacity_pct(
        &mut self,
        layer_id: String,
        pct: f64,
    ) -> Result<(), CommandError> {
        self.cmd_preview_layer_opacity_pct(layer_id, pct)
    }

    fn commit_layer_opacity_pct(&mut self, layer_id: String, pct: f64) -> Result<(), CommandError> {
        self.cmd_commit_layer_opacity_pct(layer_id, pct)
    }

    fn set_layer_blend_mode(
        &mut self,
        layer_id: String,
        mode: BlendMode,
    ) -> Result<(), CommandError> {
        self.cmd_set_layer_blend_mode(layer_id, mode)
    }

    fn set_layer_clipping_mask(
        &mut self,
        layer_id: String,
        clipping: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_layer_clipping_mask(layer_id, clipping)
    }

    fn set_layer_locked(&mut self, layer_id: String, locked: bool) -> Result<(), CommandError> {
        self.cmd_set_layer_locked(layer_id, locked)
    }

    fn set_layer_alpha_lock(
        &mut self,
        layer_id: String,
        alpha_lock: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_layer_alpha_lock(layer_id, alpha_lock)
    }

    // =========================================================================
    // =========================================================================
    fn select_all(&mut self) -> Result<(), CommandError> {
        self.cmd_select_all()
    }

    fn deselect(&mut self) -> Result<(), CommandError> {
        self.cmd_deselect()
    }

    fn invert_selection(&mut self) -> Result<(), CommandError> {
        self.cmd_invert_selection()
    }

    fn select_similar_color_with_fringe(&mut self) -> Result<(), CommandError> {
        self.cmd_select_similar_color_with_fringe()
    }

    fn begin_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.cmd_begin_color_range_selection()
    }

    #[allow(clippy::too_many_arguments)]
    fn update_color_range_selection(
        &mut self,
        select_mode: ColorRangeSelectMode,
        eyedropper_mode: ColorRangeEyedropperMode,
        fuzziness: i64,
        localized_clusters: bool,
        localized_range: i64,
        range_min: i64,
        range_max: i64,
        invert: bool,
        preview_mode: ColorRangePreviewMode,
        thumb_view: ColorRangeThumbView,
    ) -> Result<(), CommandError> {
        self.cmd_update_color_range_selection(
            select_mode,
            eyedropper_mode,
            fuzziness,
            localized_clusters,
            localized_range,
            range_min,
            range_max,
            invert,
            preview_mode,
            thumb_view,
        )
    }

    fn reset_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_color_range_selection()
    }

    fn commit_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.cmd_commit_color_range_selection()
    }

    fn cancel_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_color_range_selection()
    }

    fn delete_selection_pixels(&mut self) -> Result<(), CommandError> {
        self.cmd_delete_selection_pixels()
    }

    fn copy_selection(&mut self) -> Result<(), CommandError> {
        self.cmd_copy_selection()
    }

    fn cut_selection(&mut self) -> Result<(), CommandError> {
        self.cmd_cut_selection()
    }

    fn paste_as_new_layer(&mut self) -> Result<(), CommandError> {
        self.cmd_paste_as_new_layer()
    }

    fn new_canvas_from_clipboard(&mut self) -> Result<(), CommandError> {
        self.cmd_new_canvas_from_clipboard()
    }

    fn refresh_clipboard_state(&mut self) -> Result<(), CommandError> {
        self.cmd_refresh_clipboard_state()
    }

    fn import_clipboard_image(&mut self, path_or_uri: String) -> Result<(), CommandError> {
        self.cmd_import_clipboard_image(path_or_uri)
    }

    fn export_clipboard_image(&mut self, output_path: String) -> Result<(), CommandError> {
        self.cmd_export_clipboard_image(output_path)
    }

    // =========================================================================
    // =========================================================================
    fn begin_free_transform(&mut self) -> Result<(), CommandError> {
        self.cmd_begin_free_transform()
    }

    fn update_free_transform(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.cmd_update_free_transform(translate_x, translate_y, scale_x, scale_y, rotation_deg)
    }

    fn reset_free_transform(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_free_transform()
    }

    fn apply_free_transform(&mut self) -> Result<(), CommandError> {
        self.cmd_apply_free_transform()
    }

    fn commit_free_transform(&mut self) -> Result<(), CommandError> {
        self.cmd_commit_free_transform()
    }

    fn cancel_free_transform(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_free_transform()
    }

    fn rotate_canvas_90_cw(&mut self) -> Result<(), CommandError> {
        self.cmd_rotate_canvas_90_cw()
    }

    fn rotate_canvas_90_ccw(&mut self) -> Result<(), CommandError> {
        self.cmd_rotate_canvas_90_ccw()
    }

    fn rotate_canvas_180(&mut self) -> Result<(), CommandError> {
        self.cmd_rotate_canvas_180()
    }

    fn flip_canvas_horizontal(&mut self) -> Result<(), CommandError> {
        self.cmd_flip_canvas_horizontal()
    }

    fn flip_canvas_vertical(&mut self) -> Result<(), CommandError> {
        self.cmd_flip_canvas_vertical()
    }

    fn resize_image(
        &mut self,
        width: i64,
        height: i64,
        resample: ResampleMode,
    ) -> Result<(), CommandError> {
        self.cmd_resize_image(width, height, resample)
    }

    fn set_crop_ratio(&mut self, ratio: misarin::CropRatio) -> Result<(), CommandError> {
        self.with_core(false, |core| core.edit_crop(|crop| crop.set_ratio(ratio)))
    }

    fn set_custom_crop_ratio(&mut self, width: i64, height: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.edit_crop(|crop| crop.custom_ratio(width, height))
        })
    }

    fn set_crop_guide(&mut self, guide: misarin::CropGuide) -> Result<(), CommandError> {
        self.with_core(false, |core| core.edit_crop(|crop| crop.guide = guide))
    }

    fn set_crop_width(&mut self, width: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.edit_crop(|crop| crop.dimension(true, width))
        })
    }

    fn set_crop_height(&mut self, height: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.edit_crop(|crop| crop.dimension(false, height))
        })
    }

    fn swap_crop_dimensions(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| core.edit_crop(|crop| crop.swap()))
    }

    fn set_crop_straighten(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.edit_crop(|crop| crop.straighten = enabled)
        })
    }

    fn set_crop_delete_pixels(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.edit_crop(|crop| crop.delete_pixels = enabled)
        })
    }

    fn nudge_crop(&mut self, dx: i64, dy: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| core.edit_crop(|crop| crop.nudge(dx, dy)))
    }

    fn reset_crop(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| core.edit_crop(|crop| crop.reset()))
    }

    fn apply_crop(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| core.apply_crop())
    }

    fn cancel_crop(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cancel_crop();
            Ok(())
        })
    }

    fn resize_canvas(
        &mut self,
        width: i64,
        height: i64,
        anchor: CanvasAnchor,
    ) -> Result<(), CommandError> {
        self.cmd_resize_canvas(width, height, anchor)
    }

    // =========================================================================
    // =========================================================================
    fn begin_filter(&mut self, kind: FilterKind) -> Result<(), CommandError> {
        self.cmd_begin_filter(kind)
    }

    fn update_filter_params(&mut self, session: FilterSessionState) -> Result<(), CommandError> {
        self.cmd_update_filter_params(session)
    }

    fn set_filter_params(
        &mut self,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError> {
        self.cmd_set_filter_params(p1, p2, p3, int_param)
    }

    fn commit_filter(&mut self) -> Result<(), CommandError> {
        self.cmd_commit_filter()
    }

    fn cancel_filter(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_filter()
    }

    fn apply_invert_immediately(&mut self) -> Result<(), CommandError> {
        self.cmd_apply_invert_immediately()
    }

    // =========================================================================
    // =========================================================================
    fn set_view_zoom(&mut self, zoom: f64) -> Result<(), CommandError> {
        self.cmd_set_view_zoom(zoom)
    }

    fn set_view_zoom_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.cmd_set_view_zoom_pos(pos)
    }

    fn set_view_pan(&mut self, pan_x: f64, pan_y: f64) -> Result<(), CommandError> {
        self.cmd_set_view_pan(pan_x, pan_y)
    }

    fn set_view_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.cmd_set_view_rotation(rotation_deg)
    }

    fn reset_view(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_view()
    }

    fn toggle_pixel_grid(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_pixel_grid()
    }

    fn toggle_black_white_preview(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_black_white_preview()
    }

    fn toggle_mirror_preview(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_mirror_preview()
    }

    fn toggle_tile_preview(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_tile_preview()
    }

    fn set_perspective_mode(&mut self, mode: PerspectiveMode) -> Result<(), CommandError> {
        self.cmd_set_perspective_mode(mode)
    }

    fn toggle_perspective_visible(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_perspective_visible()
    }

    fn set_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError> {
        self.cmd_set_perspective_horizon(horizon_y)
    }

    fn preview_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError> {
        self.cmd_preview_perspective_horizon(horizon_y)
    }

    fn commit_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError> {
        self.cmd_commit_perspective_horizon(horizon_y)
    }

    fn set_perspective_vp(&mut self, index: i64, x: f64, y: f64) -> Result<(), CommandError> {
        self.cmd_set_perspective_vp(index, x, y)
    }

    fn reset_perspective(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_perspective()
    }

    fn set_symmetry_mode(&mut self, mode: SymmetryMode) -> Result<(), CommandError> {
        self.cmd_set_symmetry_mode(mode)
    }

    fn toggle_symmetry_visible(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_symmetry_visible()
    }

    fn set_symmetry_axis(&mut self, x: f64, y: f64) -> Result<(), CommandError> {
        self.cmd_set_symmetry_axis(x, y)
    }

    fn set_symmetry_radial_count(&mut self, count: i64) -> Result<(), CommandError> {
        self.cmd_set_symmetry_radial_count(count)
    }

    fn reset_symmetry(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_symmetry()
    }

    // =========================================================================
    // =========================================================================
    fn set_primary_color_argb(&mut self, argb: i64) -> Result<(), CommandError> {
        self.cmd_set_primary_color_argb(argb)
    }

    fn set_primary_color_hsv(
        &mut self,
        h: f64,
        s: f64,
        v: f64,
        alpha: i64,
    ) -> Result<(), CommandError> {
        self.cmd_set_primary_color_hsv(h, s, v, alpha)
    }

    fn set_primary_color_hex(&mut self, hex: String) -> Result<(), CommandError> {
        self.cmd_set_primary_color_hex(hex)
    }

    fn set_secondary_color_argb(&mut self, argb: i64) -> Result<(), CommandError> {
        self.cmd_set_secondary_color_argb(argb)
    }

    fn swap_primary_secondary_colors(&mut self) -> Result<(), CommandError> {
        self.cmd_swap_primary_secondary_colors()
    }

    fn reset_default_colors(&mut self) -> Result<(), CommandError> {
        self.cmd_reset_default_colors()
    }

    fn set_color_picker_mode(&mut self, mode: ColorPickerMode) -> Result<(), CommandError> {
        self.cmd_set_color_picker_mode(mode)
    }

    fn select_cel_color_line(&mut self, preset_index: i64) -> Result<(), CommandError> {
        self.cmd_select_cel_color_line(preset_index)
    }

    fn create_palette_card(&mut self, name: String) -> Result<(), CommandError> {
        self.cmd_create_palette_card(name)
    }

    fn rename_palette_card(&mut self, card_id: String, name: String) -> Result<(), CommandError> {
        self.cmd_rename_palette_card(card_id, name)
    }

    fn select_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_select_palette_card(card_id)
    }

    fn select_palette_category(
        &mut self,
        card_id: String,
        category_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_select_palette_category(card_id, category_id)
    }

    fn edit_palette_swatch(
        &mut self,
        card_id: String,
        swatch_id: String,
    ) -> Result<(), CommandError> {
        self.cmd_edit_palette_swatch(card_id, swatch_id)
    }

    fn set_palette_swatch_group(
        &mut self,
        card_id: String,
        swatch_id: String,
        category: String,
        group: String,
        tone: String,
    ) -> Result<(), CommandError> {
        self.cmd_set_palette_swatch_group(card_id, swatch_id, category, group, tone)
    }

    fn open_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_open_palette_card(card_id)
    }

    fn add_primary_color_to_palette(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_add_primary_color_to_palette(card_id)
    }

    fn add_color_to_palette(&mut self, card_id: String, argb: i64) -> Result<(), CommandError> {
        self.cmd_add_color_to_palette(card_id, argb)
    }

    fn remove_color_from_palette(
        &mut self,
        card_id: String,
        index: i64,
    ) -> Result<(), CommandError> {
        self.cmd_remove_color_from_palette(card_id, index)
    }

    fn set_palette_extract_count(&mut self, color_count: i64) -> Result<(), CommandError> {
        self.cmd_set_palette_extract_count(color_count)
    }

    fn extract_palette_from_canvas(&mut self, color_count: i64) -> Result<(), CommandError> {
        self.cmd_extract_palette_from_canvas(color_count)
    }

    fn generate_gradient_palette(&mut self) -> Result<(), CommandError> {
        self.cmd_generate_gradient_palette()
    }

    fn import_palette_file(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_palette_file(path)
    }

    fn export_palette_file(
        &mut self,
        card_id: String,
        format: PaletteExportFormat,
        path: String,
    ) -> Result<(), CommandError> {
        self.cmd_export_palette_file(card_id, format, path)
    }

    fn remove_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_remove_palette_card(card_id)
    }

    fn move_palette_card(&mut self, card_id: String, x: f64, y: f64) -> Result<(), CommandError> {
        self.cmd_move_palette_card(card_id, x, y)
    }

    // =========================================================================
    // =========================================================================
    fn update_text_tool(&mut self, draft: TextToolState) -> Result<(), CommandError> {
        self.cmd_update_text_tool(draft)
    }

    fn set_text_tool_content(
        &mut self,
        text: String,
        font_family: String,
    ) -> Result<(), CommandError> {
        self.cmd_set_text_tool_content(text, font_family)
    }

    #[allow(clippy::too_many_arguments)]
    fn set_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.cmd_set_text_tool_style(
            font_size,
            line_height,
            letter_spacing,
            align,
            orientation,
            antialias,
            stroke_enabled,
            stroke_color_argb,
            stroke_width,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn preview_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.cmd_preview_text_tool_style(
            font_size,
            line_height,
            letter_spacing,
            align,
            orientation,
            antialias,
            stroke_enabled,
            stroke_color_argb,
            stroke_width,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.cmd_commit_text_tool_style(
            font_size,
            line_height,
            letter_spacing,
            align,
            orientation,
            antialias,
            stroke_enabled,
            stroke_color_argb,
            stroke_width,
        )
    }

    fn set_text_tool_font(&mut self, font_family: String) -> Result<(), CommandError> {
        self.cmd_set_text_tool_font(font_family)
    }

    fn set_text_tool_decorations(
        &mut self,
        bold: bool,
        italic: bool,
        underline: bool,
        strikethrough: bool,
    ) -> Result<(), CommandError> {
        self.cmd_set_text_tool_decorations(bold, italic, underline, strikethrough)
    }

    fn set_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.cmd_set_text_tool_rotation(rotation_deg)
    }

    fn preview_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.cmd_preview_text_tool_rotation(rotation_deg)
    }

    fn commit_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.cmd_commit_text_tool_rotation(rotation_deg)
    }

    fn set_text_tool_color(&mut self, argb: i64) -> Result<(), CommandError> {
        self.cmd_set_text_tool_color(argb)
    }

    fn toggle_text_box_mode(&mut self) -> Result<(), CommandError> {
        self.cmd_toggle_text_box_mode()
    }

    fn create_or_update_text_layer(&mut self) -> Result<(), CommandError> {
        self.cmd_create_or_update_text_layer()
    }

    fn commit_text_session(&mut self) -> Result<(), CommandError> {
        self.cmd_commit_text_session()
    }

    fn cancel_text_session(&mut self) -> Result<(), CommandError> {
        self.cmd_cancel_text_session()
    }

    fn edit_text_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.cmd_edit_text_layer(layer_id)
    }

    // =========================================================================
    // =========================================================================
    fn add_reference_from_canvas(&mut self) -> Result<(), CommandError> {
        self.cmd_add_reference_from_canvas()
    }

    fn import_reference_image(&mut self, path: String) -> Result<(), CommandError> {
        self.cmd_import_reference_image(path)
    }

    fn select_reference_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_select_reference_card(card_id)
    }

    fn zoom_reference_card(&mut self, card_id: String, factor: f64) -> Result<(), CommandError> {
        self.cmd_zoom_reference_card(card_id, factor)
    }

    fn reset_reference_card_view(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_reset_reference_card_view(card_id)
    }

    fn update_reference_card(
        &mut self,
        card_id: String,
        pos_x: f64,
        pos_y: f64,
        width: f64,
        height: f64,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.cmd_update_reference_card(card_id, pos_x, pos_y, width, height, zoom, pan_x, pan_y)
    }

    fn close_reference_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.cmd_close_reference_card(card_id)
    }

    fn eyedrop_reference_preview(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError> {
        self.cmd_eyedrop_reference_preview(card_id, u, v)
    }

    fn eyedrop_reference_card(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError> {
        self.cmd_eyedrop_reference_card(card_id, u, v)
    }
}
