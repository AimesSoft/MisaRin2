//! Painting tool command handlers (pen, eraser, stabilizer, streamline, spray, scatter, smudge, grab, liquify).

use crate::actions;
use crate::core_state::{
    CoreState, log_pos_to_size, pct_to_ratio, pos_to_range_u8, pos_to_scatter_angle,
    round_spray_screentone_spacing, scatter_texture_to_pref, slider_range_to_pref,
    spray_mode_to_pref, spray_texture_to_pref, step_ratio_by_delta,
};
use crate::native_bridge;
use bern::CommandError;
use misa_rin_formats::preferences::{
    SCATTER_MAX_ASPECT_RATIO, SCATTER_MAX_DENSITY, SCATTER_MAX_PARTICLE_SIZE,
    SCATTER_MIN_ASPECT_RATIO, SCATTER_MIN_DENSITY, SCATTER_MIN_PARTICLE_SIZE,
    SPRAY_SCREENTONE_MAX_SPACING, SPRAY_SCREENTONE_MIN_SPACING, round_ratio, round_stroke_width,
    round_stroke_width_clamped, round_stylus_curve,
};
use misa_rin_protocol::misarin::{
    CanvasTool, LiquifyMode, ScatterTexture, SprayMode, SprayTexture, StrokeSliderRange,
    WorkspaceCommands as _,
};
use serde_json::json;

use super::MisaRinEngine;

impl MisaRinEngine {
    pub(super) fn update_brush_size(
        &mut self,
        edit: impl FnOnce(&mut CoreState) -> Result<(), CommandError>,
    ) -> Result<(), CommandError> {
        let mut core = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if core.bridge_mutated
            || core.actions.is_recording_active()
            || core.pending_opacity_undo.is_some()
            || core.pending_perspective_undo.is_some()
            || core.pending_text_draft_undo.is_some()
        {
            drop(core);
            return self.with_core(false, edit);
        }
        let diameter = core.visible_brush_diameter();
        edit(&mut core)?;
        // A committed value is immediately available to the next stroke and
        // command. Publish the toolbar readout with the next display callback.
        let tools = core.tool_settings();
        if self.state.tools != tools {
            self.state.tools = tools;
            native_bridge::request_brush_size_frame();
        }
        let refresh_cursor = diameter != core.visible_brush_diameter();
        drop(core);
        if refresh_cursor {
            native_bridge::bump_overlay_revision();
        }
        Ok(())
    }

    // =========================================================================
    // 17 Tools & Parameters
    // =========================================================================

    pub(super) fn cmd_select_tool(&mut self, tool: CanvasTool) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_bucket_drag_session();
            if tool == CanvasTool::Crop {
                core.begin_crop();
                return Ok(());
            }
            core.cancel_crop();
            if core.active_tool == CanvasTool::Text && tool != CanvasTool::Text {
                let _ = core.commit_text_session();
                core.hover_text_layer_id = None;
            }
            if core.active_tool != tool {
                if core.active_tool == CanvasTool::EncloseFill {
                    core.active_doc_mut().cross_fill_cache = Default::default();
                }
                if matches!(core.active_tool, CanvasTool::Liquify | CanvasTool::Grab)
                    && !matches!(tool, CanvasTool::Liquify | CanvasTool::Grab)
                    && core.active_doc().active_stroke.is_none()
                {
                    core.active_doc_mut().finish_liquify();
                }
                core.previous_tool = core.active_tool.clone();
                core.clear_touch_modifiers();
            }
            if tool != CanvasTool::Eraser {
                core.previous_non_eraser_tool = tool.clone();
            }
            let leaving_curve =
                core.active_tool == CanvasTool::CurvePen && tool != CanvasTool::CurvePen;
            let leaving_vector_pen =
                core.active_tool == CanvasTool::VectorPen && tool != CanvasTool::VectorPen;
            let tool_name = actions::canvas_tool_name(&tool);
            if tool == CanvasTool::Text {
                core.dismiss_text_layer_guard();
            }
            if core.active_tool == CanvasTool::EncloseFill
                && core.active_doc().selection_preview.is_some()
            {
                core.active_doc_mut().active_stroke = None;
            }
            core.active_tool = tool;
            let doc = core.active_doc_mut();
            doc.selection_preview = None;
            doc.polygon_selection_points.clear();
            doc.polygon_last_tap_ms = None;
            doc.polygon_last_tap_pos = None;
            doc.shape_preview = None;
            doc.perspective_pen_preview = None;
            doc.perspective.reset_lock();
            if leaving_curve {
                doc.curve_pen_state = crate::document::CurvePenInteractiveState::default();
                doc.curve_pen.clear();
            }
            if leaving_vector_pen {
                doc.vector_pen.cancel_drag();
                doc.vector_pen.hover_pos = None;
                doc.vector_pen.hover_kind = crate::vector_pen::VectorPenHoverKind::None;
            }
            doc.mark_overlay_changed();
            core.actions.record_command(
                "misarin.select_tool",
                json!({ "tool": tool_name }),
                None,
                "切换工具",
                format!("工具: {tool_name}"),
                vec![format!("工具: {tool_name}")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_set_pen_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let rounded = round_stroke_width(size);
            core.prefs.pen_stroke_width = rounded;
            core.save_preferences_best_effort();
            core.actions.record_command(
                "misarin.set_pen_size",
                json!({ "size": rounded }),
                None,
                "设置画笔大小",
                format!("{rounded:.1} px"),
                vec![format!("画笔直径: {rounded:.1} px")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_set_pen_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Pen, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_preview_brush_size_pos(
        &mut self,
        tool: CanvasTool,
        pos: f64,
    ) -> Result<(), CommandError> {
        let mut core = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let diameter = core.visible_brush_diameter();
        if core.set_brush_size_pos(&tool, pos) {
            if diameter != core.visible_brush_diameter() {
                native_bridge::bump_overlay_revision();
            }
            native_bridge::request_brush_size_frame();
        }
        Ok(())
    }

    pub(super) fn cmd_step_brush_preset(&mut self, larger: bool) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.step_brush_preset(larger);
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_drag(
        &mut self,
        gesture: misa_rin_protocol::misarin::BrushDragBinding,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let mut profile = core.shortcut_profile.clone();
            profile.drag = gesture;
            core.save_shortcut_profile(profile)
        })
    }

    pub(super) fn cmd_set_lasso_add_modifier(
        &mut self,
        modifier: misa_rin_protocol::misarin::LassoModifier,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let mut profile = core.shortcut_profile.clone();
            if profile.lasso.subtract == modifier {
                profile.lasso.subtract = profile.lasso.add.clone();
            }
            profile.lasso.add = modifier;
            core.save_shortcut_profile(profile)
        })
    }

    pub(super) fn cmd_set_lasso_subtract_modifier(
        &mut self,
        modifier: misa_rin_protocol::misarin::LassoModifier,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let mut profile = core.shortcut_profile.clone();
            if profile.lasso.add == modifier {
                profile.lasso.add = profile.lasso.subtract.clone();
            }
            profile.lasso.subtract = modifier;
            core.save_shortcut_profile(profile)
        })
    }

    pub(super) fn cmd_step_pen_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.pen_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.pen_stroke_width =
                round_stroke_width_clamped(core.prefs.pen_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_cycle_pen_slider_range(&mut self) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.pen_stroke_slider_range = core.prefs.pen_stroke_slider_range.next();
            core.prefs.pen_stroke_width = round_stroke_width(
                core.prefs
                    .pen_stroke_slider_range
                    .clamp(core.prefs.pen_stroke_width),
            );
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_pen_slider_range(
        &mut self,
        range: StrokeSliderRange,
    ) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.pen_stroke_slider_range = slider_range_to_pref(range);
            core.prefs.pen_stroke_width = round_stroke_width(
                core.prefs
                    .pen_stroke_slider_range
                    .clamp(core.prefs.pen_stroke_width),
            );
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_eraser_size(&mut self, size: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.eraser_stroke_width = round_stroke_width(size);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_eraser_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Eraser, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_step_eraser_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.eraser_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.eraser_stroke_width =
                round_stroke_width_clamped(core.prefs.eraser_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_eraser_slider_range(
        &mut self,
        range: StrokeSliderRange,
    ) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.prefs.eraser_stroke_slider_range = slider_range_to_pref(range);
            core.prefs.eraser_stroke_width = round_stroke_width(
                core.prefs
                    .eraser_stroke_slider_range
                    .clamp(core.prefs.eraser_stroke_width),
            );
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_global_eraser_mode(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.brush_tools_eraser_mode = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_stabilizer_strength(
        &mut self,
        strength: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stroke_stabilizer_strength = round_ratio(strength);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_stabilizer_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stroke_stabilizer_strength = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_step_stabilizer(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stroke_stabilizer_strength =
                step_ratio_by_delta(core.prefs.stroke_stabilizer_strength, delta);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_streamline_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.set_streamline_strength(if enabled { 1.0 } else { 0.0 })
    }

    pub(super) fn cmd_set_streamline_strength(
        &mut self,
        strength: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let normalized = round_ratio(strength);
            if !core.appearance_tuning.feature_streamline && normalized > 0.0 {
                return Ok(());
            }
            core.prefs.streamline_strength = normalized;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_streamline_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let normalized = pct_to_ratio(pct);
            if !core.appearance_tuning.feature_streamline && normalized > 0.0 {
                return Ok(());
            }
            core.prefs.streamline_strength = normalized;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_step_streamline(&mut self, delta: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_streamline {
                return Ok(());
            }
            core.prefs.streamline_strength =
                step_ratio_by_delta(core.prefs.streamline_strength, delta);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_stylus_pressure(
        &mut self,
        enabled: bool,
        curve: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.stylus_pressure_enabled = enabled;
            core.prefs.stylus_pressure_curve = round_stylus_curve(curve);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_touch_drawing(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.touch_drawing_enabled = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_block_ui_touch_while_drawing(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.block_ui_touch_while_drawing = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_simulate_pressure(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.appearance_tuning.feature_virtual_pressure && enabled {
                return Ok(());
            }
            core.prefs.simulate_pen_pressure = enabled;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_pen_antialias_level(&mut self, level: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.pen_antialias_level = level.clamp(0, 9) as u8;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
        mode: SprayMode,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.spray_stroke_width = round_stroke_width(size);
            core.prefs.spray_stroke_slider_range = slider_range_to_pref(range);
            core.prefs.spray_mode = spray_mode_to_pref(mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Spray, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_step_spray_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.spray_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.spray_stroke_width =
                round_stroke_width_clamped(core.prefs.spray_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_texture(
        &mut self,
        texture: SprayTexture,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = spray_texture_to_pref(texture);
            if core.prefs.spray_texture != next {
                core.prefs.spray_texture = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_flow_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 1, 100);
            if core.prefs.spray_flow != next {
                core.prefs.spray_flow = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_hardness_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.spray_hardness != next {
                core.prefs.spray_hardness = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_screentone_spacing(
        &mut self,
        spacing: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_spray_screentone_spacing(spacing);
            if (core.prefs.spray_screentone_spacing - next).abs() > 1e-6 {
                core.prefs.spray_screentone_spacing = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_screentone_spacing_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = round_spray_screentone_spacing(log_pos_to_size(
                pos,
                SPRAY_SCREENTONE_MIN_SPACING,
                SPRAY_SCREENTONE_MAX_SPACING,
            ));
            if (core.prefs.spray_screentone_spacing - next).abs() > 1e-6 {
                core.prefs.spray_screentone_spacing = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_spray_screentone_spacing(
        &mut self,
        delta: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let cur = core.prefs.spray_screentone_spacing;
            let step = if cur < 10.0 { 0.5 } else { 1.0 };
            let next = round_spray_screentone_spacing(cur + d * step);
            if (core.prefs.spray_screentone_spacing - next).abs() > 1e-6 {
                core.prefs.spray_screentone_spacing = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_screentone_angle(
        &mut self,
        angle: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = if angle.is_finite() {
                angle.round().clamp(0.0, 90.0) as u8
            } else {
                core.prefs.spray_screentone_angle
            };
            if core.prefs.spray_screentone_angle != next {
                core.prefs.spray_screentone_angle = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_screentone_angle_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 90);
            if core.prefs.spray_screentone_angle != next {
                core.prefs.spray_screentone_angle = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_spray_screentone_angle(
        &mut self,
        delta: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let next = (f64::from(core.prefs.spray_screentone_angle) + d)
                .round()
                .clamp(0.0, 90.0) as u8;
            if core.prefs.spray_screentone_angle != next {
                core.prefs.spray_screentone_angle = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_spray_screentone_softness_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.spray_screentone_softness != next {
                core.prefs.spray_screentone_softness = next;
                core.refresh_spray_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_params(
        &mut self,
        size: f64,
        range: StrokeSliderRange,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.scatter_stroke_width = round_stroke_width(size);
            core.prefs.scatter_stroke_slider_range = slider_range_to_pref(range);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Scatter, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_step_scatter_size(&mut self, delta: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            let (min, max) = core.prefs.scatter_stroke_slider_range.bounds();
            let d = if delta.is_finite() { delta } else { 0.0 };
            core.prefs.scatter_stroke_width =
                round_stroke_width_clamped(core.prefs.scatter_stroke_width + d, min, max);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_texture(
        &mut self,
        texture: ScatterTexture,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = scatter_texture_to_pref(texture);
            if core.prefs.scatter_texture != next {
                core.prefs.scatter_texture = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_particle_size(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = if pct.is_finite() {
                pct.round().clamp(
                    f64::from(SCATTER_MIN_PARTICLE_SIZE),
                    f64::from(SCATTER_MAX_PARTICLE_SIZE),
                ) as u8
            } else {
                core.prefs.scatter_particle_size
            };
            if core.prefs.scatter_particle_size != next {
                core.prefs.scatter_particle_size = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_particle_size_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, SCATTER_MIN_PARTICLE_SIZE, SCATTER_MAX_PARTICLE_SIZE);
            if core.prefs.scatter_particle_size != next {
                core.prefs.scatter_particle_size = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_scatter_particle_size(
        &mut self,
        delta: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = if delta.is_finite() { delta } else { 0.0 };
            let next = (f64::from(core.prefs.scatter_particle_size) + d)
                .round()
                .clamp(
                    f64::from(SCATTER_MIN_PARTICLE_SIZE),
                    f64::from(SCATTER_MAX_PARTICLE_SIZE),
                ) as u8;
            if core.prefs.scatter_particle_size != next {
                core.prefs.scatter_particle_size = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_density_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, SCATTER_MIN_DENSITY, SCATTER_MAX_DENSITY);
            if core.prefs.scatter_density != next {
                core.prefs.scatter_density = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_size_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_size_jitter != next {
                core.prefs.scatter_size_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_rotation_jitter_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_rotation_jitter != next {
                core.prefs.scatter_rotation_jitter = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_angle_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_scatter_angle(pos);
            if core.prefs.scatter_angle != next {
                core.prefs.scatter_angle = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_opacity_jitter_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_opacity_jitter != next {
                core.prefs.scatter_opacity_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_hue_jitter_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_hue_jitter != next {
                core.prefs.scatter_hue_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_lightness_jitter_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, 0, 100);
            if core.prefs.scatter_lightness_jitter != next {
                core.prefs.scatter_lightness_jitter = next;
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_scatter_aspect_ratio_pos(
        &mut self,
        pos: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let next = pos_to_range_u8(pos, SCATTER_MIN_ASPECT_RATIO, SCATTER_MAX_ASPECT_RATIO);
            if core.prefs.scatter_aspect_ratio != next {
                core.prefs.scatter_aspect_ratio = next;
                core.refresh_scatter_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_smudge_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.smudge_stroke_width = round_stroke_width_clamped(size, 8.0, 500.0);
            core.prefs.smudge_strength = round_ratio(strength);
            core.prefs.smudge_softness = round_ratio(softness);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_smudge_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Smudge, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_smudge_strength_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.smudge_strength = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_smudge_softness_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.smudge_softness = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_grab_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Grab, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_cancel_grab(&mut self) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            core.cancel_active_grab();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_mode(&mut self, mode: LiquifyMode) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_options.mode = crate::core_state::liquify_mode_to_pref(mode);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_pressure(
        &mut self,
        size: bool,
        strength: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_options.size_pressure = size;
            core.prefs.liquify_options.strength_pressure = strength;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_hardness(&mut self, hardness: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_softness = round_ratio(1.0 - hardness);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_params(
        &mut self,
        size: f64,
        strength: f64,
        softness: f64,
        mix: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.prefs.liquify_stroke_width = round_stroke_width_clamped(size, 8.0, 500.0);
            core.prefs.liquify_strength = round_ratio(strength);
            core.prefs.liquify_softness = round_ratio(softness);
            core.prefs.liquify_mix = round_ratio(mix);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_size_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.update_brush_size(|core| {
            core.set_brush_size_pos(&CanvasTool::Liquify, pos);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_strength_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_strength = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_softness_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_softness = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_set_liquify_blend_pct(&mut self, pct: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.prefs.liquify_mix = pct_to_ratio(pct);
            core.save_preferences_best_effort();
            Ok(())
        })
    }
}
