//! Layer system, selection, transform, filters, view, color, text tool, and reference card commands.

use super::*;
use bern::prelude::*;

#[commands]
pub trait CanvasCommands {
    // --- Layer System (27 Blend Modes) ---
    /// Add a new transparent layer above the currently selected layer.
    fn add_layer(&mut self) -> Result<(), CommandError>;
    /// Delete a layer by id.
    fn delete_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Duplicate a layer by id.
    fn duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Merge the given layer down into the layer below it.
    fn merge_layer_down(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Rasterize a vector text layer into plain bitmap pixels.
    fn rasterize_text_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Rasterize the active text layer directly from the cursor-adjacent guard HUD and dismiss it.
    fn rasterize_text_layer_from_guard(&mut self) -> Result<(), CommandError>;
    /// Dismiss the cursor-adjacent text layer guard HUD.
    #[idempotent]
    fn dismiss_text_layer_guard(&mut self) -> Result<(), CommandError>;
    /// Pause or resume the auto-dismiss countdown when the pointer hovers the guard HUD.
    #[idempotent]
    fn set_text_layer_guard_hovered(&mut self, hovered: bool) -> Result<(), CommandError>;
    /// Select the active painting layer.
    #[idempotent]
    fn select_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Toggle a layer in/out of the multi-layer selection (Cmd/Ctrl+click).
    #[idempotent]
    fn select_layer_toggle(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Select a contiguous range of layers from the selection anchor to `layer_id` (Shift+click).
    #[idempotent]
    fn select_layer_range(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Prepare layer selection before opening a row context menu (keeps multi-selection if already selected).
    #[idempotent]
    fn select_layer_for_context(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Add `layer_id` into the current multi-layer selection without clearing existing selection.
    #[idempotent]
    fn select_layer_add(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Mark `layer_id` as the first (anchor) layer for range multi-selection.
    #[idempotent]
    fn select_layer_as_first(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Select the contiguous visible range from the current first (anchor) layer to `layer_id`.
    #[idempotent]
    fn select_layer_as_last(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Remove `layer_id` from the current multi-layer selection (keeping at least one layer selected).
    #[idempotent]
    fn deselect_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Select all layers in the active document.
    #[idempotent]
    fn select_all_layers(&mut self) -> Result<(), CommandError>;
    /// Collapse multi-layer selection back to only the primary active layer.
    #[idempotent]
    fn deselect_multi_layers(&mut self) -> Result<(), CommandError>;
    /// Move or extend layer selection vertically (`delta > 0` up, `delta < 0` down).
    #[idempotent]
    fn select_layer_step(&mut self, delta: i64, extend: bool) -> Result<(), CommandError>;
    /// Create a new empty layer group (folder).
    fn add_layer_group(&mut self) -> Result<(), CommandError>;
    /// Wrap all currently selected layers into a new layer group.
    fn group_selected_layers(&mut self) -> Result<(), CommandError>;
    /// Dissolve a layer group while keeping all its children in place.
    fn ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Dissolve all selected layer groups (or the active layer's parent group).
    fn ungroup_selected_layers(&mut self) -> Result<(), CommandError>;
    /// Expand or collapse a layer group in the layer panel.
    #[idempotent]
    fn toggle_layer_group_expanded(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Move `layer_id` (or the current selection if `layer_id` is selected) out of its parent group.
    fn move_layer_out_of_group(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Context-menu duplicate: duplicates all selected layers if `layer_id` is part of a multi-selection, else `layer_id`.
    fn context_duplicate_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Context-menu merge: merges selected layers if `layer_id` is part of a multi-selection, else merges `layer_id` (or flattens group).
    fn context_merge_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Context-menu delete: deletes selected layers if `layer_id` is part of a multi-selection, else deletes `layer_id`.
    fn context_delete_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Context-menu group: groups selected layers if `layer_id` is part of a multi-selection, else wraps `layer_id` in a new group.
    fn context_group_layers(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Context-menu ungroup: ungroups `layer_id` (or selected groups if `layer_id` is part of a multi-selection).
    fn context_ungroup_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Context-menu visibility toggle.
    #[idempotent]
    fn context_set_layer_visibility(
        &mut self,
        layer_id: String,
        visible: bool,
    ) -> Result<(), CommandError>;
    /// Context-menu lock toggle.
    #[idempotent]
    fn context_set_layer_locked(
        &mut self,
        layer_id: String,
        locked: bool,
    ) -> Result<(), CommandError>;
    /// Context-menu alpha lock toggle.
    #[idempotent]
    fn context_set_layer_alpha_lock(
        &mut self,
        layer_id: String,
        alpha_lock: bool,
    ) -> Result<(), CommandError>;
    /// Context-menu clipping mask toggle.
    #[idempotent]
    fn context_set_layer_clipping_mask(
        &mut self,
        layer_id: String,
        clipping: bool,
    ) -> Result<(), CommandError>;
    /// Context-menu fill with primary color.
    fn context_fill_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Context-menu clear layer pixels.
    fn context_clear_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Duplicate all currently selected layers.
    fn duplicate_selected_layers(&mut self) -> Result<(), CommandError>;
    /// Merge selected layers into one (or merge down when only one layer is selected).
    fn merge_selected_layers(&mut self) -> Result<(), CommandError>;
    /// Delete all currently selected layers (always keeping at least one layer).
    fn delete_selected_layers(&mut self) -> Result<(), CommandError>;
    /// Clear pixels across all selected unlocked raster layers.
    fn clear_selected_layers(&mut self) -> Result<(), CommandError>;
    /// Fill all selected unlocked raster layers with the primary color.
    fn fill_selected_layers(&mut self) -> Result<(), CommandError>;
    /// Set visibility on all currently selected layers in one undoable step.
    #[idempotent]
    fn set_selected_layers_visibility(&mut self, visible: bool) -> Result<(), CommandError>;
    /// Set lock state on all currently selected layers in one undoable step.
    #[idempotent]
    fn set_selected_layers_locked(&mut self, locked: bool) -> Result<(), CommandError>;
    /// Set alpha lock on all currently selected layers in one undoable step.
    #[idempotent]
    fn set_selected_layers_alpha_lock(&mut self, alpha_lock: bool) -> Result<(), CommandError>;
    /// Set clipping mask on all currently selected layers in one undoable step.
    #[idempotent]
    fn set_selected_layers_clipping_mask(&mut self, clipping: bool) -> Result<(), CommandError>;
    /// Rename a layer.
    fn rename_layer(&mut self, layer_id: String, name: String) -> Result<(), CommandError>;
    /// Reorder layers from one stack index to another.
    fn reorder_layer(&mut self, from_index: i64, to_index: i64) -> Result<(), CommandError>;
    /// Clear all pixels in the selected layer (or inside active selection).
    fn clear_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Fill the selected layer (or active selection) with the primary color.
    fn fill_layer(&mut self, layer_id: String) -> Result<(), CommandError>;
    /// Toggle or set layer visibility.
    #[idempotent]
    fn set_layer_visibility(&mut self, layer_id: String, visible: bool)
    -> Result<(), CommandError>;
    /// Set layer opacity (0.0–1.0).
    #[idempotent]
    fn set_layer_opacity(&mut self, layer_id: String, opacity: f64) -> Result<(), CommandError>;
    /// Set layer opacity from percentage (`0.0..=100.0`).
    #[idempotent]
    fn set_layer_opacity_pct(&mut self, layer_id: String, pct: f64) -> Result<(), CommandError>;
    /// Preview layer opacity percentage (`0.0..=100.0`) during continuous slider drag without pushing undo yet.
    #[idempotent]
    fn preview_layer_opacity_pct(&mut self, layer_id: String, pct: f64)
    -> Result<(), CommandError>;
    /// Commit a layer opacity drag transaction as a single lightweight undo entry when changed.
    fn commit_layer_opacity_pct(&mut self, layer_id: String, pct: f64) -> Result<(), CommandError>;
    /// Set one of the 27 blend modes on a layer.
    #[idempotent]
    fn set_layer_blend_mode(
        &mut self,
        layer_id: String,
        mode: BlendMode,
    ) -> Result<(), CommandError>;
    /// Toggle clipping mask on a layer.
    #[idempotent]
    fn set_layer_clipping_mask(
        &mut self,
        layer_id: String,
        clipping: bool,
    ) -> Result<(), CommandError>;
    /// Lock or unlock a layer.
    #[idempotent]
    fn set_layer_locked(&mut self, layer_id: String, locked: bool) -> Result<(), CommandError>;
    /// Lock or unlock transparent pixels (alpha lock) on a layer.
    #[idempotent]
    fn set_layer_alpha_lock(
        &mut self,
        layer_id: String,
        alpha_lock: bool,
    ) -> Result<(), CommandError>;

    // --- Selection & Clipboard ---
    /// Select the entire canvas.
    fn select_all(&mut self) -> Result<(), CommandError>;
    /// Clear the active selection.
    fn deselect(&mut self) -> Result<(), CommandError>;
    /// Invert the active selection mask.
    fn invert_selection(&mut self) -> Result<(), CommandError>;
    /// Select all pixels across the canvas matching the current selection's color(s),
    /// automatically including anti-aliased / feathered fringes.
    fn select_similar_color_with_fringe(&mut self) -> Result<(), CommandError>;
    /// Open the interactive Color Range selection dialog & live canvas eyedropper session.
    fn begin_color_range_selection(&mut self) -> Result<(), CommandError>;
    /// Update live Color Range selection parameters and refresh mask preview.
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    /// Reset Color Range parameters and sampled color points to defaults.
    fn reset_color_range_selection(&mut self) -> Result<(), CommandError>;
    /// Commit the live Color Range preview mask as the document's selection.
    fn commit_color_range_selection(&mut self) -> Result<(), CommandError>;
    /// Cancel the active Color Range session and restore the previous selection.
    fn cancel_color_range_selection(&mut self) -> Result<(), CommandError>;
    /// Delete pixels inside the active selection on the selected layer.
    fn delete_selection_pixels(&mut self) -> Result<(), CommandError>;
    /// Cut the selected pixels into the system and internal clipboard.
    fn cut_selection(&mut self) -> Result<(), CommandError>;
    /// Copy the selected pixels (or full active layer) into the system and internal clipboard.
    fn copy_selection(&mut self) -> Result<(), CommandError>;
    /// Paste clipboard pixels as a new layer.
    fn paste_as_new_layer(&mut self) -> Result<(), CommandError>;
    /// Create a new canvas document sized to the clipboard image and place the image on it.
    fn new_canvas_from_clipboard(&mut self) -> Result<(), CommandError>;
    /// Refresh lightweight system clipboard image availability state (for touch HUD visibility).
    #[idempotent]
    fn refresh_clipboard_state(&mut self) -> Result<(), CommandError>;
    /// Import an image file or clipboard PNG bytes as a new layer.
    fn import_clipboard_image(&mut self, path_or_uri: String) -> Result<(), CommandError>;
    /// Export current selection or composite to a PNG file for system clipboard handoff.
    fn export_clipboard_image(&mut self, output_path: String) -> Result<(), CommandError>;

    // --- Free Transform (10 Handles) & Canvas Geometry ---
    /// Enter interactive 10-handle free transform mode on the selected layer.
    fn begin_free_transform(&mut self) -> Result<(), CommandError>;
    /// Update free transform translation, scale (0.02–64x), and rotation degrees.
    #[idempotent]
    fn update_free_transform(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError>;
    /// Reset free transform to identity.
    fn reset_free_transform(&mut self) -> Result<(), CommandError>;
    /// Commit free transform onto the layer pixels.
    fn apply_free_transform(&mut self) -> Result<(), CommandError>;
    /// Commit free transform onto the layer pixels (alias for Enter confirm).
    fn commit_free_transform(&mut self) -> Result<(), CommandError>;
    /// Cancel free transform and restore original layer pixels.
    fn cancel_free_transform(&mut self) -> Result<(), CommandError>;
    /// Rotate entire canvas 90 degrees clockwise.
    fn rotate_canvas_90_cw(&mut self) -> Result<(), CommandError>;
    /// Rotate entire canvas 90 degrees counter-clockwise.
    fn rotate_canvas_90_ccw(&mut self) -> Result<(), CommandError>;
    /// Rotate entire canvas 180 degrees.
    fn rotate_canvas_180(&mut self) -> Result<(), CommandError>;
    /// Flip entire canvas horizontally.
    fn flip_canvas_horizontal(&mut self) -> Result<(), CommandError>;
    /// Flip entire canvas vertically.
    fn flip_canvas_vertical(&mut self) -> Result<(), CommandError>;
    /// Resample image to new pixel dimensions (Nearest or Bilinear).
    fn resize_image(
        &mut self,
        width: i64,
        height: i64,
        resample: ResampleMode,
    ) -> Result<(), CommandError>;
    /// Expand or crop canvas bounds using the 9-grid anchor.
    fn resize_canvas(
        &mut self,
        width: i64,
        height: i64,
        anchor: CanvasAnchor,
    ) -> Result<(), CommandError>;

    // Interactive document crop. Only Apply changes pixels or history.
    fn set_crop_ratio(&mut self, ratio: CropRatio) -> Result<(), CommandError>;
    fn set_custom_crop_ratio(&mut self, width: i64, height: i64) -> Result<(), CommandError>;
    fn set_crop_guide(&mut self, guide: CropGuide) -> Result<(), CommandError>;
    fn set_crop_width(&mut self, width: i64) -> Result<(), CommandError>;
    fn set_crop_height(&mut self, height: i64) -> Result<(), CommandError>;
    fn swap_crop_dimensions(&mut self) -> Result<(), CommandError>;
    fn set_crop_straighten(&mut self, enabled: bool) -> Result<(), CommandError>;
    fn set_crop_delete_pixels(&mut self, enabled: bool) -> Result<(), CommandError>;
    fn nudge_crop(&mut self, dx: i64, dy: i64) -> Result<(), CommandError>;
    fn reset_crop(&mut self) -> Result<(), CommandError>;
    fn apply_crop(&mut self) -> Result<(), CommandError>;
    fn cancel_crop(&mut self) -> Result<(), CommandError>;

    // --- 14 Filters & Cel Algorithms ---
    /// Start a real-time preview session for one of the 12 layer filters.
    fn begin_filter(&mut self, kind: FilterKind) -> Result<(), CommandError>;
    /// Update filter parameters and immediately re-render live preview on the layer.
    #[idempotent]
    fn update_filter_params(&mut self, session: FilterSessionState) -> Result<(), CommandError>;
    /// Set scalar filter parameters and immediately re-render live preview.
    /// LineNarrow and FillExpand use `p1` for the radius in px (legacy: `int_param`).
    #[idempotent]
    fn set_filter_params(
        &mut self,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError>;
    /// Commit the active filter preview to undo history.
    fn commit_filter(&mut self) -> Result<(), CommandError>;
    /// Cancel the active filter preview and restore original layer pixels.
    fn cancel_filter(&mut self) -> Result<(), CommandError>;
    /// Apply color inversion immediately to the selected layer.
    fn apply_invert_immediately(&mut self) -> Result<(), CommandError>;

    // --- View & Perspective Ruler ---
    #[idempotent]
    fn set_view_zoom(&mut self, zoom: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_view_zoom_pos(&mut self, pos: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_view_pan(&mut self, pan_x: f64, pan_y: f64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_view_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
    fn reset_view(&mut self) -> Result<(), CommandError>;
    fn toggle_pixel_grid(&mut self) -> Result<(), CommandError>;
    fn toggle_black_white_preview(&mut self) -> Result<(), CommandError>;
    fn toggle_mirror_preview(&mut self) -> Result<(), CommandError>;
    fn toggle_tile_preview(&mut self) -> Result<(), CommandError>;
    #[idempotent]
    fn set_perspective_mode(&mut self, mode: PerspectiveMode) -> Result<(), CommandError>;
    fn toggle_perspective_visible(&mut self) -> Result<(), CommandError>;
    #[idempotent]
    fn set_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError>;
    /// Preview perspective horizon height (`0.0..=1.0`) during continuous slider drag without pushing undo yet.
    #[idempotent]
    fn preview_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError>;
    /// Commit a perspective horizon drag transaction as a single lightweight undo entry when changed.
    fn commit_perspective_horizon(&mut self, horizon_y: f64) -> Result<(), CommandError>;
    /// Move vanishing point `index` (1, 2, or 3) to `(x, y)`.
    #[idempotent]
    fn set_perspective_vp(&mut self, index: i64, x: f64, y: f64) -> Result<(), CommandError>;
    fn reset_perspective(&mut self) -> Result<(), CommandError>;
    /// Set canvas symmetry ruler mode (`Off`, `Vertical`, `Horizontal`, `Both`, `Radial`).
    #[idempotent]
    fn set_symmetry_mode(&mut self, mode: SymmetryMode) -> Result<(), CommandError>;
    /// Toggle visibility of the canvas symmetry guide overlay.
    fn toggle_symmetry_visible(&mut self) -> Result<(), CommandError>;
    /// Move the canvas symmetry center/axis to canvas coordinates `(x, y)`.
    #[idempotent]
    fn set_symmetry_axis(&mut self, x: f64, y: f64) -> Result<(), CommandError>;
    /// Set radial symmetry fold count (e.g. `2..=16`).
    #[idempotent]
    fn set_symmetry_radial_count(&mut self, count: i64) -> Result<(), CommandError>;
    /// Reset symmetry axis to canvas center and mode to defaults.
    fn reset_symmetry(&mut self) -> Result<(), CommandError>;

    // --- Color, Picker & Floating Palettes ---
    #[idempotent]
    fn set_primary_color_argb(&mut self, argb: i64) -> Result<(), CommandError>;
    #[idempotent]
    fn set_primary_color_hsv(
        &mut self,
        h: f64,
        s: f64,
        v: f64,
        alpha: i64,
    ) -> Result<(), CommandError>;
    #[idempotent]
    fn set_primary_color_hex(&mut self, hex: String) -> Result<(), CommandError>;
    #[idempotent]
    fn set_secondary_color_argb(&mut self, argb: i64) -> Result<(), CommandError>;
    fn swap_primary_secondary_colors(&mut self) -> Result<(), CommandError>;
    /// Reset primary color to `#141416`, secondary color to `#FFFFFF`, and disable transparent brush mode.
    fn reset_default_colors(&mut self) -> Result<(), CommandError>;
    #[idempotent]
    fn set_color_picker_mode(&mut self, mode: ColorPickerMode) -> Result<(), CommandError>;
    /// Select one of the cel color line presets (`0` = red, `1` = blue, `2` = green).
    #[idempotent]
    fn select_cel_color_line(&mut self, preset_index: i64) -> Result<(), CommandError>;
    /// Create a new custom palette card, select it, persist, and reveal the floating palette window.
    fn create_palette_card(&mut self, name: String) -> Result<(), CommandError>;
    /// Rename an existing palette card and persist.
    fn rename_palette_card(&mut self, card_id: String, name: String) -> Result<(), CommandError>;
    /// Select an existing palette card as the active palette.
    #[idempotent]
    fn select_palette_card(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Change which sets are visible without changing the flat palette order.
    #[idempotent]
    fn select_palette_category(
        &mut self,
        card_id: String,
        category_id: String,
    ) -> Result<(), CommandError>;
    /// An empty swatch ID closes the editor without saving.
    #[idempotent]
    fn edit_palette_swatch(
        &mut self,
        card_id: String,
        swatch_id: String,
    ) -> Result<(), CommandError>;
    fn set_palette_swatch_group(
        &mut self,
        card_id: String,
        swatch_id: String,
        category: String,
        group: String,
        tone: String,
    ) -> Result<(), CommandError>;
    /// Select an existing palette card and reveal the floating palette utility window.
    #[idempotent]
    fn open_palette_card(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Append the current primary color into a palette card (or active palette if `card_id` is empty).
    fn add_primary_color_to_palette(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Append an arbitrary ARGB color into a palette card (or active palette if `card_id` is empty).
    fn add_color_to_palette(&mut self, card_id: String, argb: i64) -> Result<(), CommandError>;
    /// Remove the swatch at `index` from a palette card (or active palette if `card_id` is empty).
    fn remove_color_from_palette(
        &mut self,
        card_id: String,
        index: i64,
    ) -> Result<(), CommandError>;
    /// Set desired color count (2–32) for custom canvas palette extraction.
    #[idempotent]
    fn set_palette_extract_count(&mut self, color_count: i64) -> Result<(), CommandError>;
    /// Extract 2–32 dominant colors from the active canvas into a floating palette card.
    fn extract_palette_from_canvas(&mut self, color_count: i64) -> Result<(), CommandError>;
    /// Generate a gradient swatch card from the current primary color.
    fn generate_gradient_palette(&mut self) -> Result<(), CommandError>;
    /// Import a `.gpl` / `.ase` / `.aseprite` / `.json` palette file.
    fn import_palette_file(&mut self, path: String) -> Result<(), CommandError>;
    /// Export a floating palette card to `.gpl` / `.ase` / `.aseprite` / `.json`.
    fn export_palette_file(
        &mut self,
        card_id: String,
        format: PaletteExportFormat,
        path: String,
    ) -> Result<(), CommandError>;
    fn remove_palette_card(&mut self, card_id: String) -> Result<(), CommandError>;
    #[idempotent]
    fn move_palette_card(&mut self, card_id: String, x: f64, y: f64) -> Result<(), CommandError>;

    // --- Manga Horizontal / Vertical Text Tool ---
    #[idempotent]
    fn update_text_tool(&mut self, draft: TextToolState) -> Result<(), CommandError>;
    /// Set manga text content and font family.
    #[idempotent]
    fn set_text_tool_content(
        &mut self,
        text: String,
        font_family: String,
    ) -> Result<(), CommandError>;
    /// Set manga text layout, orientation, antialias and stroke parameters.
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    /// Preview manga text style parameters during continuous slider drag without pushing duplicate local undo entries.
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    /// Commit a text tool style drag transaction as a single local undo entry when changed.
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
    ) -> Result<(), CommandError>;
    /// Set active text tool font family.
    #[idempotent]
    fn set_text_tool_font(&mut self, font_family: String) -> Result<(), CommandError>;
    /// Set active text tool bold, italic, underline, and strikethrough decorations.
    #[idempotent]
    fn set_text_tool_decorations(
        &mut self,
        bold: bool,
        italic: bool,
        underline: bool,
        strikethrough: bool,
    ) -> Result<(), CommandError>;
    /// Set active text tool rotation angle in degrees.
    #[idempotent]
    fn set_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
    /// Preview active text tool rotation angle during continuous slider drag without pushing duplicate local undo entries.
    #[idempotent]
    fn preview_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
    /// Commit an active text tool rotation drag transaction as a single local undo entry when changed.
    fn commit_text_tool_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError>;
    /// Set active text tool color (synced with primary color) as ARGB.
    #[idempotent]
    fn set_text_tool_color(&mut self, argb: i64) -> Result<(), CommandError>;
    /// Toggle active text session between point text and area text box mode.
    fn toggle_text_box_mode(&mut self) -> Result<(), CommandError>;
    /// Create a new editable text layer or update the currently edited text layer.
    fn create_or_update_text_layer(&mut self) -> Result<(), CommandError>;
    /// Commit the active live text preview session onto the canvas (cancels silently if empty).
    fn commit_text_session(&mut self) -> Result<(), CommandError>;
    /// Cancel the active live text preview session and restore the original layer pixels.
    fn cancel_text_session(&mut self) -> Result<(), CommandError>;
    /// Load an existing text layer into the text tool for re-editing.
    fn edit_text_layer(&mut self, layer_id: String) -> Result<(), CommandError>;

    // --- Floating Reference Image Cards ---
    /// Snapshot the current composite canvas into a new floating reference card.
    fn add_reference_from_canvas(&mut self) -> Result<(), CommandError>;
    /// Import a local image file as a floating reference card.
    fn import_reference_image(&mut self, path: String) -> Result<(), CommandError>;
    /// Select the active reference image card (and reveal the floating reference window).
    #[idempotent]
    fn select_reference_card(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Multiply a reference card's zoom by `factor` (clamped to `0.35..=8.0`).
    #[idempotent]
    fn zoom_reference_card(&mut self, card_id: String, factor: f64) -> Result<(), CommandError>;
    /// Reset a reference card's viewport transform (`zoom = 1.0, pan_x = 0.0, pan_y = 0.0`).
    #[idempotent]
    fn reset_reference_card_view(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Move, resize, zoom or pan a floating reference card.
    #[idempotent]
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
    ) -> Result<(), CommandError>;
    fn close_reference_card(&mut self, card_id: String) -> Result<(), CommandError>;
    /// Preview-sample a pixel color from a floating reference card at normalized `(u, v)` in `0..=1`
    /// without recording it in recent colors.
    #[idempotent]
    fn eyedrop_reference_preview(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError>;
    /// Sample a pixel color from a floating reference card at normalized `(u, v)` in `0..=1`,
    /// committing it to the primary color and recent colors.
    fn eyedrop_reference_card(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError>;
}
