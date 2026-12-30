//! `CoreState` helper methods for atomic direct execution, stroke replay, and action recording hooks.

use bern::CommandError;
use misa_rin_formats::{
    actions::RecordedStrokePoint,
    preferences::{SprayMode as PrefSprayMode, round_stroke_width, round_stroke_width_clamped},
    rin::CanvasTextData as RinTextData,
};
use misa_rin_protocol::misarin::{CanvasTool, FilterKind, SelectionPenMode};
use serde_json::json;

use crate::core_state::{
    CoreState, DEVICE_MOUSE, DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
};

use super::StrokeRecordMeta;
use super::codec::{apply_scalar_filter_params, uses_timed_samples};

// =============================================================================
// CoreState Helper Methods for Atomic Direct Execution & Stroke Replay
// =============================================================================

impl CoreState {
    /// Apply a filter synchronously at 100% full resolution with a single clean Undo entry.
    pub fn apply_filter_direct_sync(
        &mut self,
        kind: FilterKind,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), String> {
        self.invalidate_filter_jobs();
        if kind == FilterKind::Invert {
            let limit = self.prefs.history_limit as usize;
            self.active_doc_mut().begin_filter(FilterKind::Invert)?;
            if self.active_doc_mut().commit_filter(limit) {
                self.schedule_thumbnail_refresh();
            }
            return Ok(());
        }
        let mut session = self.active_doc_mut().begin_filter_session(kind)?;
        apply_scalar_filter_params(&mut session, p1, p2, p3, int_param);
        if let Some(backup) = self.active_doc_mut().filter_backup.as_mut() {
            backup.session = session;
            backup.preview_is_full_res = false;
        }
        self.commit_active_filter();
        Ok(())
    }

    /// Interactive previews temporarily own both the layer and the
    /// selection. A separate edit must never record this transient mask.
    pub(crate) fn require_committed_selection(&self) -> Result<(), CommandError> {
        if self.active_doc().free_transform.is_some() {
            Err(CommandError::new(
                "transform_active",
                "请先确认或取消当前的自由变换",
            ))
        } else if self.active_doc().layer_adjust_preview.is_some() {
            Err(CommandError::new("move_active", "请先结束当前的移动"))
        } else {
            Ok(())
        }
    }

    /// Apply a free transform synchronously with a single clean Undo entry.
    pub fn apply_free_transform_direct_sync(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), String> {
        let limit = self.prefs.history_limit as usize;
        self.active_doc_mut().begin_free_transform()?;
        if let Err(e) = self.active_doc_mut().update_free_transform(
            translate_x,
            translate_y,
            scale_x,
            scale_y,
            rotation_deg,
        ) {
            self.active_doc_mut().cancel_free_transform();
            return Err(e);
        }
        if self.active_doc_mut().apply_free_transform(limit) {
            self.schedule_thumbnail_refresh();
        }
        Ok(())
    }

    /// Sample pixel color at `(x, y)` into primary color (or eraser mode if transparent),
    /// honoring the `eyedropper_ignore_layer_effects` preference.
    pub fn sample_eyedropper_at_coords(&mut self, x: i32, y: i32) -> bool {
        let doc = self.active_doc();
        if x < 0 || y < 0 || x >= doc.width as i32 || y >= doc.height as i32 {
            return false;
        }
        let argb = doc.sample_eyedropper_argb(x, y, self.prefs.eyedropper_ignore_layer_effects);
        let alpha = (argb >> 24) & 0xff;
        if alpha == 0 {
            self.prefs.brush_tools_eraser_mode = true;
            self.status_notice = "已吸取透明像素，切换为透明擦除模式".to_string();
            self.save_preferences_best_effort();
            return true;
        }
        self.prefs.brush_tools_eraser_mode = false;
        self.set_primary_color(0xFF00_0000 | (argb & 0x00FF_FFFF));
        true
    }

    /// Replay a recorded pointer stroke without polluting user tool/color/brush settings
    /// and producing exactly 1 Undo entry.
    pub fn replay_brush_stroke(
        &mut self,
        tool: CanvasTool,
        points: &[RecordedStrokePoint],
        color_argb: Option<u32>,
        brush_size: f64,
        opacity: f64,
        erase: bool,
    ) -> Result<(), String> {
        self.replay_brush_stroke_with_meta(
            tool,
            points,
            color_argb,
            brush_size,
            opacity,
            erase,
            &StrokeRecordMeta::default(),
        )
    }

    /// Replay a recorded pointer stroke with full brush/tool fidelity metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn replay_brush_stroke_with_meta(
        &mut self,
        tool: CanvasTool,
        points: &[RecordedStrokePoint],
        color_argb: Option<u32>,
        brush_size: f64,
        opacity: f64,
        erase: bool,
        meta: &StrokeRecordMeta,
    ) -> Result<(), String> {
        if points.is_empty() {
            return Ok(());
        }
        // Snapshot user tool state.
        let prev_tool = self.active_tool.clone();
        let prev_color = self.prefs.primary_color;
        let prev_pen_size = self.prefs.pen_stroke_width;
        let prev_eraser_size = self.prefs.eraser_stroke_width;
        let prev_spray_size = self.prefs.spray_stroke_width;
        let prev_spray_texture = self.prefs.spray_texture;
        let prev_scatter_size = self.prefs.scatter_stroke_width;
        let prev_scatter_texture = self.prefs.scatter_texture;
        let prev_smudge_size = self.prefs.smudge_stroke_width;
        let prev_grab_size = self.prefs.grab_stroke_width;
        let prev_liquify_size = self.prefs.liquify_stroke_width;
        let prev_selection_pen_size = self.selection_pen_size;
        let prev_selection_pen_mode = self.selection_pen_mode.clone();
        let prev_selection_pressure = self.prefs.selection_pen_pressure_enabled;
        let prev_global_erase = self.prefs.brush_tools_eraser_mode;
        let prev_stylus_pressure = self.prefs.stylus_pressure_enabled;
        let prev_sim_pressure = self.prefs.simulate_pen_pressure;
        let prev_stab = self.prefs.stroke_stabilizer_strength;
        let prev_spray_mode = self.prefs.spray_mode;
        let prev_smudge_strength = self.prefs.smudge_strength;
        let prev_smudge_softness = self.prefs.smudge_softness;
        let prev_liquify_strength = self.prefs.liquify_strength;
        let prev_liquify_softness = self.prefs.liquify_softness;
        let prev_liquify_mix = self.prefs.liquify_mix;
        let prev_liquify_options = self.prefs.liquify_options;
        let prev_brush_id = self.brush_library.selected_id().to_string();
        let prev_aa = self.prefs.pen_antialias_level;
        let prev_replaying = self.actions.is_replaying;

        let replay_tool = if tool == CanvasTool::Spray
            && meta
                .spray_mode
                .as_deref()
                .is_some_and(|m| m.eq_ignore_ascii_case("splatter"))
        {
            CanvasTool::Scatter
        } else {
            tool.clone()
        };
        self.actions.is_replaying = true;
        self.active_tool = replay_tool.clone();
        self.prefs.brush_tools_eraser_mode = if tool == CanvasTool::SelectionPen {
            false
        } else {
            erase
        };
        self.prefs.stroke_stabilizer_strength =
            meta.stabilizer_strength.unwrap_or(0.0).clamp(0.0, 1.0);
        self.prefs.stylus_pressure_enabled = true;
        self.prefs.simulate_pen_pressure = false;

        let switched_brush = meta
            .brush_id
            .as_deref()
            .is_some_and(|bid| self.brush_library.select_preset_transient(bid));
        if switched_brush {
            let preset = self.active_brush_preset();
            self.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
        }
        if let Some(mode_str) = meta.spray_mode.as_deref() {
            match mode_str.trim().to_ascii_lowercase().as_str() {
                "smudge" => {
                    self.prefs.spray_mode = PrefSprayMode::Smudge;
                    self.prefs.spray_texture =
                        misa_rin_formats::preferences::SprayTexturePreference::Solid;
                }
                "screentone" => {
                    self.prefs.spray_mode = PrefSprayMode::Smudge;
                    self.prefs.spray_texture =
                        misa_rin_formats::preferences::SprayTexturePreference::Screentone;
                }
                "scatter_leaf" => {
                    self.prefs.scatter_texture =
                        misa_rin_formats::preferences::ScatterTexturePreference::Leaf;
                }
                "scatter_circle" => {
                    self.prefs.scatter_texture =
                        misa_rin_formats::preferences::ScatterTexturePreference::Circle;
                }
                _ => {
                    self.prefs.spray_mode = PrefSprayMode::Splatter;
                }
            }
        }
        if let Some(s) = meta.smudge_strength {
            self.prefs.smudge_strength = s.clamp(0.0, 1.0);
        }
        if let Some(s) = meta.smudge_softness {
            self.prefs.smudge_softness = s.clamp(0.0, 1.0);
        }
        if let Some(s) = meta.liquify_strength {
            self.prefs.liquify_strength = s.clamp(0.0, 1.0);
        }
        if let Some(s) = meta.liquify_softness {
            self.prefs.liquify_softness = s.clamp(0.0, 1.0);
        }
        self.prefs.liquify_options = meta.liquify_options.unwrap_or_default();
        if let Some(m) = meta.liquify_mix {
            self.prefs.liquify_mix = m.clamp(0.0, 1.0);
        }

        let base_color = color_argb.unwrap_or(prev_color);
        let alpha_u32 = if opacity < 0.999 {
            (opacity.clamp(0.0, 1.0) * 255.0).round() as u32
        } else {
            let existing_a = (base_color >> 24) & 0xff;
            if existing_a == 0 { 0xff } else { existing_a }
        };
        self.prefs.primary_color = (alpha_u32 << 24) | (base_color & 0x00FF_FFFF);

        match replay_tool {
            CanvasTool::Eraser | CanvasTool::IntersectEraser => {
                self.prefs.eraser_stroke_width = round_stroke_width(brush_size);
            }
            CanvasTool::Spray => {
                self.prefs.spray_stroke_width = round_stroke_width(brush_size);
            }
            CanvasTool::Scatter => {
                self.prefs.scatter_stroke_width = round_stroke_width(brush_size);
            }
            CanvasTool::Smudge => {
                self.prefs.smudge_stroke_width = round_stroke_width_clamped(brush_size, 8.0, 500.0);
            }
            CanvasTool::Grab => {
                self.prefs.grab_stroke_width = round_stroke_width_clamped(brush_size, 8.0, 500.0);
            }
            CanvasTool::Liquify => {
                self.prefs.liquify_stroke_width =
                    round_stroke_width_clamped(brush_size, 8.0, 500.0);
            }
            CanvasTool::SelectionPen => {
                self.selection_pen_size = round_stroke_width(brush_size);
                // Recorded samples already reflect the recording-time pressure toggle.
                self.prefs.selection_pen_pressure_enabled = true;
                self.selection_pen_mode = if erase {
                    SelectionPenMode::Erase
                } else {
                    SelectionPenMode::Add
                };
            }
            _ => {
                self.prefs.pen_stroke_width = round_stroke_width(brush_size);
            }
        }

        let has_pressure = points.iter().any(|p| (p.pressure - 1.0).abs() > 1e-3);
        let device = if has_pressure {
            DEVICE_STYLUS
        } else {
            DEVICE_MOUSE
        };
        let is_splatter_spray = replay_tool == CanvasTool::Scatter;

        let mut ts = 0.0_f64;
        let first = points[0];
        // A recorded stroke carries the actual flow used when drawn. Keep both
        // the user's optional-feature switch and their saved strength untouched.
        let previous = self.actions.replay_smoothing.replace((
            meta.streamline_strength.unwrap_or(0.0) > 0.0,
            meta.stabilizer_curve.unwrap_or(0),
        ));
        let _ = self.handle_pointer_event_detailed(
            POINTER_DOWN,
            first.x,
            first.y,
            first.pressure,
            first.tilt_x,
            first.tilt_y,
            device,
            0,
            ts,
        );
        self.actions.replay_smoothing = previous;
        // Match live stabilization at high report rates, including coalesced
        // timestamps. Untimed legacy strokes and other tools retain the 4 ms floor.
        let timed_brush = uses_timed_samples(&tool)
            && points[1..]
                .iter()
                .any(|p| p.dt_ms.is_finite() && p.dt_ms > 0.0);
        let min_dt = if timed_brush { 0.0 } else { 4.0 };
        for pt in points.iter().skip(1) {
            let step_dt = pt.dt_ms.max(min_dt);
            if is_splatter_spray {
                // Step stationary / slow spray intervals through `handle_spray_tick` (<= 32ms chunks)
                // so held-down splatter sprays faithfully reproduce particle buildup.
                let mut remaining = step_dt;
                while remaining > 32.0 {
                    ts += 32.0;
                    remaining -= 32.0;
                    let _ = self.handle_spray_tick(ts);
                }
                ts += remaining;
                let _ = self.handle_spray_tick(ts);
            } else {
                ts += step_dt;
            }
            let _ = self.handle_pointer_event_detailed(
                POINTER_MOVE,
                pt.x,
                pt.y,
                pt.pressure,
                pt.tilt_x,
                pt.tilt_y,
                device,
                0,
                ts,
            );
        }
        let last = points[points.len() - 1];
        ts += 4.0;
        let _ = self.handle_pointer_event_detailed(
            POINTER_UP,
            last.x,
            last.y,
            last.pressure,
            last.tilt_x,
            last.tilt_y,
            device,
            0,
            ts,
        );

        // Restore user tool state.
        if switched_brush {
            self.brush_library.select_preset_transient(&prev_brush_id);
        }
        self.prefs.pen_antialias_level = prev_aa;
        self.active_tool = prev_tool;
        self.prefs.primary_color = prev_color;
        self.prefs.pen_stroke_width = prev_pen_size;
        self.prefs.eraser_stroke_width = prev_eraser_size;
        self.prefs.spray_stroke_width = prev_spray_size;
        self.prefs.spray_texture = prev_spray_texture;
        self.prefs.scatter_stroke_width = prev_scatter_size;
        self.prefs.scatter_texture = prev_scatter_texture;
        self.prefs.smudge_stroke_width = prev_smudge_size;
        self.prefs.grab_stroke_width = prev_grab_size;
        self.prefs.liquify_stroke_width = prev_liquify_size;
        self.selection_pen_size = prev_selection_pen_size;
        self.selection_pen_mode = prev_selection_pen_mode;
        self.prefs.selection_pen_pressure_enabled = prev_selection_pressure;
        self.prefs.brush_tools_eraser_mode = prev_global_erase;
        self.prefs.stylus_pressure_enabled = prev_stylus_pressure;
        self.prefs.simulate_pen_pressure = prev_sim_pressure;
        self.prefs.stroke_stabilizer_strength = prev_stab;
        self.prefs.spray_mode = prev_spray_mode;
        self.prefs.smudge_strength = prev_smudge_strength;
        self.prefs.smudge_softness = prev_smudge_softness;
        self.prefs.liquify_strength = prev_liquify_strength;
        self.prefs.liquify_softness = prev_liquify_softness;
        self.prefs.liquify_mix = prev_liquify_mix;
        self.prefs.liquify_options = prev_liquify_options;
        self.actions.is_replaying = prev_replaying;
        Ok(())
    }

    /// Record a text-layer creation/commit step into the active recording action.
    pub fn record_text_layer_step(&mut self, td: &RinTextData) {
        if !self.actions.is_recording_active() {
            return;
        }
        let preview: String = td.text.chars().take(20).collect();
        self.actions.record_command(
            "misarin.create_or_update_text_layer",
            json!({
                "text": td.text,
                "origin_x": td.origin_x,
                "origin_y": td.origin_y,
                "font_family": td.font_family,
                "font_size": td.font_size,
                "line_height": td.line_height,
                "letter_spacing": td.letter_spacing,
                "align": format!("{:?}", td.align),
                "orientation": format!("{:?}", td.orientation),
                "antialias": td.antialias,
                "stroke_enabled": td.stroke_enabled,
                "stroke_width": td.stroke_width,
                "stroke_color_argb": td.stroke_color as i64,
                "color_argb": td.color as i64,
                "bold": td.bold,
                "italic": td.italic,
                "underline": td.underline,
                "strikethrough": td.strikethrough,
                "rotation_deg": td.rotation_deg,
                "box_width": td.max_width,
                "box_height": td.box_height,
            }),
            None,
            "创建文本图层",
            format!("文本 \"{preview}\""),
            vec![
                format!("内容: {}", td.text),
                format!("字号: {:.1} px", td.font_size),
                format!("位置: ({:.1}, {:.1})", td.origin_x, td.origin_y),
            ],
            false,
        );
    }
}

