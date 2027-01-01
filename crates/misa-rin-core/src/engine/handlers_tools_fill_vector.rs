//! Fill, selection tools, touch bar/modifiers, curve pen, and vector pen command handlers.

use crate::core_state::{
    CoreState, bucket_pos_to_density, bucket_texture_to_pref, linear_pos_to_int, log_pos_to_size,
    plaid_color_mode_to_pref, round_bucket_pattern_size_px, round_plaid_angle_deg,
    round_plaid_tile_size, swallow_mode_to_pref, touch_action_bar_mode_to_pref,
};
use crate::native_bridge;
use bern::CommandError;
use misa_rin_formats::preferences::{
    BUCKET_PATTERN_MAX_DENSITY, BUCKET_PATTERN_MAX_SIZE, BUCKET_PATTERN_MIN_DENSITY,
    BUCKET_PATTERN_MIN_SIZE, BucketTexturePreference, EncloseFillPreferences,
    EncloseMode as ModePref, EncloseTarget as TargetPref, ShapeOriginPreference,
    round_stroke_width_clamped,
};
use misa_rin_protocol::misarin::{
    BucketTexture, CanvasTool, EncloseMode, EncloseTarget, PlaidColorMode, SelectionPenMode,
    SelectionShape, ShapeOrigin, ShapeVariant, SwallowColorLineMode, TouchActionBarMode,
    TouchModifierKind, VectorPenMode,
};
use serde_json::json;

use super::MisaRinEngine;

impl MisaRinEngine {
    pub(super) fn update_enclose_settings(
        &mut self,
        update: impl FnOnce(&mut EncloseFillPreferences),
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            update(&mut core.prefs.enclose);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    /// Diameter edits do not touch layers, brushes, history or the pixel buffer.
    /// Keep the full transaction path when a separate state change needs publishing.

    pub(super) fn cmd_set_shape_params(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.shape_variant = variant;
            core.prefs.shape_tool_fill_enabled = filled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_shape_origin(&mut self, origin: ShapeOrigin) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.shape_tool_origin = match origin {
                ShapeOrigin::TopLeft => ShapeOriginPreference::TopLeft,
                ShapeOrigin::Center => ShapeOriginPreference::Center,
            };
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_enclose_mode(&mut self, mode: EncloseMode) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| {
            s.mode = match mode {
                EncloseMode::Enclose => ModePref::Enclose,
                EncloseMode::Cross => ModePref::Cross,
            }
        })
    }

    pub(super) fn cmd_set_enclose_ignore_exterior(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.ignore_exterior = enabled)
    }

    pub(super) fn cmd_set_enclose_target(
        &mut self,
        target: EncloseTarget,
    ) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| {
            s.target = match target {
                EncloseTarget::WhiteOrTransparent => TargetPref::WhiteOrTransparent,
                EncloseTarget::Transparent => TargetPref::Transparent,
                EncloseTarget::White => TargetPref::White,
            }
        })
    }

    pub(super) fn cmd_set_enclose_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.tolerance = linear_pos_to_int(pos, 255))
    }

    pub(super) fn cmd_set_enclose_gap_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.gap = linear_pos_to_int(pos, 64))
    }

    pub(super) fn cmd_set_enclose_expand_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.expand = linear_pos_to_int(pos, 32) as i8 - 16)
    }

    pub(super) fn cmd_set_enclose_antialias(&mut self, level: i64) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.antialias = level.clamp(0, 9) as u8)
    }

    pub(super) fn cmd_set_enclose_all_layers(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.all_layers = enabled)
    }

    pub(super) fn cmd_set_enclose_canvas_edge(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.update_enclose_settings(|s| s.canvas_edge = enabled)
    }

    pub(super) fn cmd_set_bucket_params(
        &mut self,
        tolerance: i64,
        fill_gap: i64,
        antialias_level: i64,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
        swallow_mode: SwallowColorLineMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.bucket_tolerance = tolerance.clamp(0, 255) as u8;
            core.prefs.bucket_fill_gap = fill_gap.clamp(0, 64) as u8;
            core.prefs.bucket_antialias_level = antialias_level.clamp(0, 9) as u8;
            core.prefs.bucket_sample_all_layers = sample_all_layers;
            core.prefs.bucket_contiguous = contiguous;
            core.prefs.bucket_swallow_color_line = swallow_color_line;
            core.prefs.bucket_swallow_color_line_mode = swallow_mode_to_pref(swallow_mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.bucket_tolerance = linear_pos_to_int(pos, 255);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_gap_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.bucket_fill_gap = linear_pos_to_int(pos, 64);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_texture(
        &mut self,
        texture: BucketTexture,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = bucket_texture_to_pref(texture);
            if next == BucketTexturePreference::Plaid && !core.bucket_plaid_available() {
                core.status_notice = "请先安装并启用油漆桶格纹纹理插件".to_string();
                return Ok(());
            }
            if core.prefs.bucket_texture != next {
                core.cancel_bucket_drag_session();
                core.prefs.bucket_texture = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_pattern_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let clamped = if size.is_finite() {
                (size.clamp(BUCKET_PATTERN_MIN_SIZE, BUCKET_PATTERN_MAX_SIZE) * 10.0).round() / 10.0
            } else {
                core.prefs.bucket_pattern_size
            };
            if (core.prefs.bucket_pattern_size - clamped).abs() > 1e-6 {
                core.prefs.bucket_pattern_size = clamped;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_pattern_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_bucket_pattern_size_px(log_pos_to_size(
                pos,
                BUCKET_PATTERN_MIN_SIZE,
                BUCKET_PATTERN_MAX_SIZE,
            ));
            if (core.prefs.bucket_pattern_size - next).abs() > 1e-6 {
                core.prefs.bucket_pattern_size = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_bucket_pattern_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let cur = core.prefs.bucket_pattern_size;
            let step = if cur < 10.0 { 0.5 } else { 1.0 };
            let next = round_bucket_pattern_size_px(cur + d * step);
            if (core.prefs.bucket_pattern_size - next).abs() > 1e-6 {
                core.prefs.bucket_pattern_size = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_pattern_density(
        &mut self,
        density: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = if density.is_finite() {
                density.round().clamp(
                    f64::from(BUCKET_PATTERN_MIN_DENSITY),
                    f64::from(BUCKET_PATTERN_MAX_DENSITY),
                ) as u8
            } else {
                core.prefs.bucket_pattern_density
            };
            if core.prefs.bucket_pattern_density != next {
                core.prefs.bucket_pattern_density = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_pattern_density_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = bucket_pos_to_density(pos);
            if core.prefs.bucket_pattern_density != next {
                core.prefs.bucket_pattern_density = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_bucket_pattern_density(
        &mut self,
        delta: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let next = (f64::from(core.prefs.bucket_pattern_density) + d)
                .round()
                .clamp(
                    f64::from(BUCKET_PATTERN_MIN_DENSITY),
                    f64::from(BUCKET_PATTERN_MAX_DENSITY),
                ) as u8;
            if core.prefs.bucket_pattern_density != next {
                core.prefs.bucket_pattern_density = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_plaid_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let Some(found_id) = core
                .find_bucket_plaid_preset(&preset_id)
                .map(|p| p.id.clone())
            else {
                return Ok(());
            };
            if core.prefs.bucket_plaid_preset_id != found_id {
                core.prefs.bucket_plaid_preset_id = found_id;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_plaid_tile_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_plaid_tile_size(size);
            if (core.prefs.bucket_plaid_tile_size - next).abs() > 1e-6 {
                core.prefs.bucket_plaid_tile_size = next;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_bucket_plaid_tile_size(
        &mut self,
        delta: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !delta.is_finite() {
                return Ok(());
            }
            let next = round_plaid_tile_size(core.prefs.bucket_plaid_tile_size + delta);
            if (core.prefs.bucket_plaid_tile_size - next).abs() > 1e-6 {
                core.prefs.bucket_plaid_tile_size = next;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_plaid_angle_deg(
        &mut self,
        angle_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_plaid_angle_deg(angle_deg);
            if (core.prefs.bucket_plaid_angle_deg - next).abs() > 1e-6 {
                core.prefs.bucket_plaid_angle_deg = next;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_bucket_plaid_angle_deg(
        &mut self,
        delta: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !delta.is_finite() {
                return Ok(());
            }
            let next = round_plaid_angle_deg(core.prefs.bucket_plaid_angle_deg + delta);
            if (core.prefs.bucket_plaid_angle_deg - next).abs() > 1e-6 {
                core.prefs.bucket_plaid_angle_deg = next;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_plaid_color_mode(
        &mut self,
        mode: PlaidColorMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = plaid_color_mode_to_pref(mode);
            if core.prefs.bucket_plaid_color_mode != next {
                core.prefs.bucket_plaid_color_mode = next;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_plaid_twill(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.bucket_plaid_twill != enabled {
                core.prefs.bucket_plaid_twill = enabled;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bucket_plaid_drag_scale(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.bucket_plaid_drag_scale != enabled {
                core.prefs.bucket_plaid_drag_scale = enabled;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_cancel_bucket_drag(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let _ = core.cancel_bucket_drag_session();
            Ok(())
        })
    }

    pub(super) fn cmd_open_bucket_plaid_editor(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.open_bucket_plaid_editor_for(&preset_id);
            Ok(())
        })
    }

    pub(super) fn cmd_close_bucket_plaid_editor(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.close_bucket_plaid_editor();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_update_bucket_plaid_editor(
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
        self.with_core(false, |core| {
            core.update_bucket_plaid_editor_draft(
                name,
                structure_id,
                base_hex,
                primary_hex,
                secondary_hex,
                accent_hex,
                tile_size,
                twill,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_pick_foreground_for_plaid_slot(
        &mut self,
        slot: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.pick_foreground_for_plaid_editor_slot(&slot)
                .map_err(CommandError::invalid_params)
        })
    }

    pub(super) fn cmd_set_bucket_plaid_editor_slot_argb(
        &mut self,
        slot: String,
        argb: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let color = (argb as u32) | 0xFF00_0000;
            core.set_plaid_editor_slot_argb(&slot, color)
                .map_err(CommandError::invalid_params)
        })
    }

    pub(super) fn cmd_save_bucket_plaid_custom_preset(
        &mut self,
        as_new: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.save_bucket_plaid_custom_preset_from_editor(as_new);
            Ok(())
        })
    }

    pub(super) fn cmd_delete_bucket_plaid_custom_preset(
        &mut self,
        preset_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.delete_bucket_plaid_custom_preset_by_id(&preset_id);
            Ok(())
        })
    }

    pub(super) fn cmd_set_magic_wand_tolerance(
        &mut self,
        tolerance: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.magic_wand_tolerance = tolerance.clamp(0, 255) as u8;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_wand_tolerance_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.magic_wand_tolerance = linear_pos_to_int(pos, 255);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_selection_params(
        &mut self,
        shape: SelectionShape,
        additive: bool,
        selection_pen_size: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let shape_changed = core.selection_shape != shape;
            core.selection_shape = shape;
            core.selection_additive = additive;
            if additive {
                core.selection_subtract = false;
            }
            core.selection_pen_size = round_stroke_width_clamped(selection_pen_size, 1.0, 500.0);
            if shape_changed {
                let doc = core.active_doc_mut();
                doc.selection_preview = None;
                doc.polygon_selection_points.clear();
                doc.polygon_last_tap_ms = None;
                doc.polygon_last_tap_pos = None;
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_selection_additive(
        &mut self,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.selection_additive = additive;
            if additive {
                core.selection_subtract = false;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_selection_subtract(
        &mut self,
        subtract: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.selection_subtract = subtract;
            if subtract {
                core.selection_additive = false;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_polygon_selection_commit(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if !core.commit_polygon_selection() {
                core.status_notice = "至少需要 3 个顶点才能闭合多边形选区".to_string();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_polygon_selection_undo_point(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.undo_polygon_selection_point();
            Ok(())
        })
    }

    pub(super) fn cmd_polygon_selection_cancel(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cancel_polygon_selection();
            Ok(())
        })
    }

    pub(super) fn cmd_perspective_pen_clear_anchor(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.clear_perspective_pen_anchor();
            Ok(())
        })
    }

    pub(super) fn cmd_set_touch_action_bar_mode(
        &mut self,
        mode: TouchActionBarMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.appearance_tuning.touch_action_bar_mode = touch_action_bar_mode_to_pref(mode);
            core.save_preferences_best_effort();
            core.flush_preferences_sync();
            Ok(())
        })
    }

    pub(super) fn cmd_set_touch_modifier(
        &mut self,
        modifier: TouchModifierKind,
        active: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_touch_modifier(modifier, active);
            Ok(())
        })
    }

    pub(super) fn cmd_clear_touch_modifiers(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.clear_touch_modifiers();
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_touch_eyedropper_trigger(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.touch_eyedropper_trigger();
            Ok(())
        })
    }

    pub(super) fn cmd_set_selection_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::SelectionPen, pos);
            Ok(())
        })
    }

    pub(super) fn cmd_set_selection_pen_mode(
        &mut self,
        mode: SelectionPenMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.selection_pen_mode = mode;
            Ok(())
        })
    }

    pub(super) fn cmd_set_selection_pen_pressure_enabled(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.selection_pen_pressure_enabled = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_lasso_mask_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.lasso_mask_enabled != enabled {
                core.prefs.lasso_mask_enabled = enabled;
                if let Some(ref mut sp) = core.active_doc_mut().selection_preview
                    && sp.shape == crate::document::SelectionPreviewKind::Lasso
                {
                    sp.fill = enabled;
                }
                core.active_doc_mut().mark_overlay_changed();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_cursor_follows_pressure(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.brush_cursor_follows_pressure != enabled {
                core.prefs.brush_cursor_follows_pressure = enabled;
                core.save_preferences_best_effort();
                native_bridge::sync_live_brush_cursor_diameter(core.live_brush_cursor_diameter());
                native_bridge::bump_overlay_revision();
                native_bridge::bump_revision();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_eyedropper_ignore_layer_effects(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.prefs.eyedropper_ignore_layer_effects != enabled {
                core.prefs.eyedropper_ignore_layer_effects = enabled;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_layer_adjust_crop_outside(
        &mut self,
        crop: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.layer_adjust_crop_outside = crop;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_curve_pen_add_point(
        &mut self,
        x: f64,
        y: f64,
        pressure: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.active_doc_mut()
                .curve_pen_add(x, y, pressure.clamp(0.05, 1.0));
            Ok(())
        })
    }

    pub(super) fn cmd_curve_pen_commit(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let preset = core.effective_brush_preset();
            let width = core.prefs.pen_stroke_width;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            doc.commit_curve_pen(width, color, &preset, erase, limit);
            doc.curve_pen_state = crate::document::CurvePenInteractiveState::default();
            doc.mark_overlay_changed();
            core.schedule_thumbnail_refresh();
            Ok(())
        })
    }

    pub(super) fn cmd_curve_pen_clear(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.curve_pen.clear();
            doc.curve_pen_state = crate::document::CurvePenInteractiveState::default();
            doc.mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_set_vector_pen_params(
        &mut self,
        mode: VectorPenMode,
        rubber_band: bool,
        auto_add_delete: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.vector_pen_mode = mode;
            core.vector_pen_rubber_band = rubber_band;
            core.vector_pen_auto_add_delete = auto_add_delete;
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_vector_pen_make_selection(
        &mut self,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.anchor_count() < 3 {
                core.status_notice = "钢笔路径至少需要 3 个锚点才能建立选区".to_string();
                return Ok(());
            }
            let recorded_poly = if core.actions.is_recording_active() {
                let mut temp = core.active_doc().vector_pen.clone();
                temp.closed = true;
                let poly = temp.sample_path_points(1.5);
                if poly.len() >= 3 {
                    Some((poly.len(), CoreState::points_to_compact_json(&poly)))
                } else {
                    None
                }
            } else {
                None
            };
            let limit = core.prefs.history_limit as usize;
            let ok = core
                .active_doc_mut()
                .vector_pen_to_selection(additive, limit);
            if ok {
                if let Some((count, points_json)) = recorded_poly {
                    core.actions.record_command(
                        "misarin.canvas_select_polygon",
                        json!({
                            "points_json": points_json,
                            "additive": additive,
                        }),
                        None,
                        "钢笔路径转选区",
                        format!("{count} 个采样点"),
                        vec![format!("累加选区: {additive}")],
                        false,
                    );
                }
                let doc = core.active_doc_mut();
                doc.vector_pen.clear();
                doc.mark_overlay_changed();
                core.status_notice = "已从钢笔路径建立选区".to_string();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_vector_pen_stroke_path(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.anchor_count() < 2 {
                core.status_notice = "钢笔路径至少需要 2 个锚点才能描边".to_string();
                return Ok(());
            }
            if let Some(layer) = core.active_doc().selected_layer() {
                if layer.locked {
                    core.status_notice = "当前图层已锁定，无法描边路径".to_string();
                    return Ok(());
                }
                if layer.text.is_some() {
                    core.trigger_text_layer_guard(None);
                    return Ok(());
                }
            }
            let preset = core.effective_brush_preset();
            let brush_id = core.brush_library.selected_id().to_string();
            let width = core.prefs.pen_stroke_width;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let recorded_pts = if core.actions.is_recording_active() {
                let step = (width * 0.25).clamp(1.0, 3.0);
                let pts = core.active_doc().vector_pen.sample_path_points(step);
                if pts.len() >= 2 {
                    Some((pts.len(), CoreState::points_to_compact_json(&pts)))
                } else {
                    None
                }
            } else {
                None
            };
            let limit = core.prefs.history_limit as usize;
            let ok = core
                .active_doc_mut()
                .stroke_vector_pen_path(width, color, &preset, erase, limit);
            if ok {
                if let Some((count, points_json)) = recorded_pts {
                    core.actions.record_command(
                        "misarin.canvas_stroke_polyline",
                        json!({
                            "points_json": points_json,
                            "stroke_width": width,
                            "color_argb": color as i64,
                            "brush_id": brush_id,
                            "erase": erase,
                        }),
                        Some(misa_rin_formats::actions::LayerTargetRef::Active),
                        "描边钢笔路径",
                        format!("{count} 个采样点 · {width:.1} px"),
                        vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                        false,
                    );
                }
                core.active_doc_mut().mark_overlay_changed();
                core.schedule_thumbnail_refresh();
                core.status_notice = "已描边钢笔路径".to_string();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_vector_pen_fill_path(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.anchor_count() < 3 {
                core.status_notice = "钢笔路径至少需要 3 个锚点才能填充".to_string();
                return Ok(());
            }
            if let Some(layer) = core.active_doc().selected_layer() {
                if layer.locked {
                    core.status_notice = "当前图层已锁定，无法填充路径".to_string();
                    return Ok(());
                }
                if layer.text.is_some() {
                    core.trigger_text_layer_guard(None);
                    return Ok(());
                }
            }
            let preset = core.effective_brush_preset();
            let brush_id = core.brush_library.selected_id().to_string();
            let width = core.prefs.pen_stroke_width;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let recorded_poly = if core.actions.is_recording_active() {
                let mut temp = core.active_doc().vector_pen.clone();
                temp.closed = true;
                let poly = temp.sample_path_points(1.5);
                if poly.len() >= 3 {
                    Some((poly.len(), CoreState::points_to_compact_json(&poly)))
                } else {
                    None
                }
            } else {
                None
            };
            let limit = core.prefs.history_limit as usize;
            let ok = core
                .active_doc_mut()
                .fill_vector_pen_path(width, color, &preset, erase, limit);
            if ok {
                if let Some((count, points_json)) = recorded_poly {
                    core.actions.record_command(
                        "misarin.canvas_fill_polygon",
                        json!({
                            "points_json": points_json,
                            "stroke_width": width,
                            "color_argb": color as i64,
                            "brush_id": brush_id,
                            "erase": erase,
                        }),
                        Some(misa_rin_formats::actions::LayerTargetRef::Active),
                        "填充钢笔路径",
                        format!("{count} 个采样点"),
                        vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                        false,
                    );
                }
                core.active_doc_mut().mark_overlay_changed();
                core.schedule_thumbnail_refresh();
                core.status_notice = "已填充钢笔路径".to_string();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_vector_pen_commit(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc().vector_pen.is_empty() {
                return Ok(());
            }
            match core.vector_pen_mode {
                VectorPenMode::Shape => {
                    if core.active_doc().vector_pen.anchor_count() < 3 {
                        core.status_notice = "形状模式至少需要 3 个锚点才能填充".to_string();
                        return Ok(());
                    }
                    if let Some(layer) = core.active_doc().selected_layer() {
                        if layer.locked {
                            core.status_notice = "当前图层已锁定，无法填充形状".to_string();
                            return Ok(());
                        }
                        if layer.text.is_some() {
                            core.trigger_text_layer_guard(None);
                            return Ok(());
                        }
                    }
                    let preset = core.effective_brush_preset();
                    let brush_id = core.brush_library.selected_id().to_string();
                    let width = core.prefs.pen_stroke_width;
                    let color = core.prefs.primary_color;
                    let erase = core.prefs.brush_tools_eraser_mode;
                    let recorded_poly = if core.actions.is_recording_active() {
                        let mut temp = core.active_doc().vector_pen.clone();
                        temp.closed = true;
                        let poly = temp.sample_path_points(1.5);
                        if poly.len() >= 3 {
                            Some((poly.len(), CoreState::points_to_compact_json(&poly)))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let limit = core.prefs.history_limit as usize;
                    let ok = core
                        .active_doc_mut()
                        .fill_vector_pen_path(width, color, &preset, erase, limit);
                    if ok {
                        if let Some((count, points_json)) = recorded_poly {
                            core.actions.record_command(
                                "misarin.canvas_fill_polygon",
                                json!({
                                    "points_json": points_json,
                                    "stroke_width": width,
                                    "color_argb": color as i64,
                                    "brush_id": brush_id,
                                    "erase": erase,
                                }),
                                Some(misa_rin_formats::actions::LayerTargetRef::Active),
                                "填充钢笔形状",
                                format!("{count} 个采样点"),
                                vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                                false,
                            );
                        }
                        let doc = core.active_doc_mut();
                        doc.vector_pen.clear();
                        doc.mark_overlay_changed();
                        core.schedule_thumbnail_refresh();
                        core.status_notice = "已完成形状填充".to_string();
                    }
                }
                VectorPenMode::Path => {
                    let doc = core.active_doc_mut();
                    doc.vector_pen.cancel_drag();
                    doc.vector_pen.selected_anchor = None;
                    if !doc.vector_pen.closed && doc.vector_pen.anchor_count() >= 2 {
                        doc.vector_pen.closed = true;
                        doc.mark_overlay_changed();
                        core.status_notice = "已闭合钢笔路径".to_string();
                    } else {
                        doc.mark_overlay_changed();
                    }
                }
            }
            Ok(())
        })
    }

    pub(super) fn cmd_vector_pen_delete_anchor(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            if doc.vector_pen.delete_selected_or_last() {
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_vector_pen_clear(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            if !doc.vector_pen.is_empty() {
                doc.vector_pen.clear();
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }
}
