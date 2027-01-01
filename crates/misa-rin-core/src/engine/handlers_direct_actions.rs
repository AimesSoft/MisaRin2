//! Direct canvas tool commands and Photoshop-style Actions recording/playback/batch handlers.

use crate::actions;
use crate::core_state::{
    bucket_texture_action_tag, plaid_color_mode_action_tag, swallow_mode_from_pref,
};
use crate::file_io;
use bern::CommandError;
use misa_rin_creative::Point2;
use misa_rin_formats::actions::LayerTargetRef;
use misa_rin_formats::preferences::EncloseMode as ModePref;
use misa_rin_protocol::misarin::{
    ActionLabelColor, ActionPlaybackMode, BatchDestinationKind, BatchSourceKind,
    BitmapExportFormat, CanvasTool, DialogKind, FilterKind, ShapeVariant,
};
use serde_json::json;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Track B: Canvas Tool & Atomic Edit CLI Commands (11 Commands)
    // =========================================================================

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_canvas_bucket_fill(
        &mut self,
        x: i64,
        y: i64,
        tolerance: i64,
        fill_gap: i64,
        antialias_level: i64,
        sample_all_layers: bool,
        contiguous: bool,
        swallow_color_line: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let is_erase = core.prefs.brush_tools_eraser_mode;
            let color = if is_erase {
                0
            } else {
                core.prefs.primary_color
            };
            let swallow_mode = swallow_mode_from_pref(core.prefs.bucket_swallow_color_line_mode);
            let pattern = core.current_bucket_pattern();
            let texture_tag = bucket_texture_action_tag(core.prefs.bucket_texture);
            let filled = core.active_doc_mut().apply_bucket_fill_with_pattern(
                x as i32,
                y as i32,
                color,
                tolerance.clamp(0, 255) as i32,
                fill_gap.clamp(0, 64) as i32,
                antialias_level.clamp(0, 9) as i32,
                sample_all_layers,
                contiguous,
                swallow_color_line,
                swallow_mode,
                pattern,
                limit,
            );
            if filled {
                core.schedule_thumbnail_refresh();
            }
            let mut rec_params = json!({
                "x": x,
                "y": y,
                "tolerance": tolerance,
                "fill_gap": fill_gap,
                "antialias_level": antialias_level,
                "sample_all_layers": sample_all_layers,
                "contiguous": contiguous,
                "swallow_color_line": swallow_color_line,
                "texture": texture_tag,
                "pattern_size": core.prefs.bucket_pattern_size,
                "pattern_density": core.prefs.bucket_pattern_density as i64,
                "erase": is_erase,
            });
            if core.prefs.bucket_texture
                == misa_rin_formats::preferences::BucketTexturePreference::Plaid
            {
                if let Some(obj) = rec_params.as_object_mut() {
                    obj.insert(
                        "plaid_preset_id".to_string(),
                        json!(core.prefs.bucket_plaid_preset_id),
                    );
                    obj.insert(
                        "plaid_tile_size".to_string(),
                        json!(core.prefs.bucket_plaid_tile_size),
                    );
                    obj.insert(
                        "plaid_angle_deg".to_string(),
                        json!(core.prefs.bucket_plaid_angle_deg),
                    );
                    obj.insert(
                        "plaid_color_mode".to_string(),
                        json!(plaid_color_mode_action_tag(
                            core.prefs.bucket_plaid_color_mode
                        )),
                    );
                    obj.insert(
                        "plaid_twill".to_string(),
                        json!(core.prefs.bucket_plaid_twill),
                    );
                }
            }
            core.actions.record_command(
                "misarin.canvas_bucket_fill",
                rec_params,
                Some(LayerTargetRef::Active),
                if is_erase {
                    "油漆桶擦除"
                } else {
                    "油漆桶填充"
                },
                format!("坐标 ({x}, {y}) · 容差 {tolerance}"),
                vec![
                    format!("位置: ({x}, {y})"),
                    format!("容差: {tolerance}, 间隙闭合: {fill_gap}, 抗锯齿: {antialias_level}"),
                ],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_canvas_magic_wand(
        &mut self,
        x: i64,
        y: i64,
        tolerance: i64,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let _ = core.active_doc_mut().apply_magic_wand(
                x as i32,
                y as i32,
                tolerance.clamp(0, 255) as i32,
                additive,
                limit,
            );
            core.actions.record_command(
                "misarin.canvas_magic_wand",
                json!({
                    "x": x,
                    "y": y,
                    "tolerance": tolerance,
                    "additive": additive,
                }),
                None,
                "魔棒选区",
                format!("坐标 ({x}, {y}) · 容差 {tolerance}"),
                vec![format!(
                    "位置: ({x}, {y}), 容差: {tolerance}, 累加: {additive}"
                )],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_canvas_eyedropper(&mut self, x: i64, y: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.sample_eyedropper_at_coords(x as i32, y as i32);
            core.actions.record_command(
                "misarin.canvas_eyedropper",
                json!({ "x": x, "y": y }),
                None,
                "吸管采色",
                format!("取样坐标 ({x}, {y})"),
                vec![format!("坐标: ({x}, {y})")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_canvas_select_rect(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        ellipse: bool,
        additive: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = doc.selection_mask.clone();
            doc.push_selection_undo(before, limit);
            doc.set_selection_rect(Point2::new(x1, y1), Point2::new(x2, y2), ellipse, additive);
            core.actions.record_command(
                "misarin.canvas_select_rect",
                json!({
                    "x1": x1,
                    "y1": y1,
                    "x2": x2,
                    "y2": y2,
                    "ellipse": ellipse,
                    "additive": additive,
                }),
                None,
                if ellipse {
                    "椭圆选区"
                } else {
                    "矩形选区"
                },
                format!("({x1:.0}, {y1:.0}) → ({x2:.0}, {y2:.0})"),
                vec![format!(
                    "区域: ({x1:.1}, {y1:.1}) → ({x2:.1}, {y2:.1}), 累加: {additive}"
                )],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_canvas_enclose_fill(
        &mut self,
        points_json: String,
    ) -> Result<(), CommandError> {
        let points = actions::parse_polygon_points_json(&points_json)
            .map_err(CommandError::invalid_params)?;
        self.with_core(true, |core| {
            let settings = core.prefs.enclose;
            if settings.mode == ModePref::Enclose && points.len() < 3 {
                return Err(CommandError::invalid_params("围住涂抹至少需要 3 个顶点"));
            }
            if points.is_empty() {
                return Err(CommandError::invalid_params("穿线涂抹至少需要 1 个采样点"));
            }
            core.execute_enclose_fill(&points, core.prefs.primary_color, settings, None);
            Ok(())
        })
    }

    pub(super) fn cmd_canvas_select_polygon(
        &mut self,
        points_json: String,
        additive: bool,
    ) -> Result<(), CommandError> {
        let pts = actions::parse_polygon_points_json(&points_json)
            .map_err(CommandError::invalid_params)?;
        if pts.len() < 3 {
            return Err(CommandError::invalid_params("多边形选区至少需要 3 个顶点"));
        }
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = doc.selection_mask.clone();
            doc.push_selection_undo(before, limit);
            doc.set_selection_polygon(&pts, additive);
            core.actions.record_command(
                "misarin.canvas_select_polygon",
                json!({
                    "points_json": points_json,
                    "additive": additive,
                }),
                None,
                "多边形选区",
                format!("{} 个顶点", pts.len()),
                vec![format!("顶点数: {}, 累加: {additive}", pts.len())],
                false,
            );
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_canvas_draw_shape(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stroke_width: f64,
        shift_constrained: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let color = core.prefs.primary_color;
            let erase = core.prefs.brush_tools_eraser_mode;
            let v_name = actions::shape_variant_name(&variant);
            let ok = core.apply_shape_with_brush(
                variant,
                filled,
                Point2::new(x1, y1),
                Point2::new(x2, y2),
                stroke_width.max(0.5),
                color,
                erase,
                shift_constrained,
                limit,
                0.0,
            );
            if ok {
                core.schedule_thumbnail_refresh();
            }
            core.actions.record_command(
                "misarin.canvas_draw_shape",
                json!({
                    "variant": v_name,
                    "filled": filled,
                    "x1": x1,
                    "y1": y1,
                    "x2": x2,
                    "y2": y2,
                    "stroke_width": stroke_width,
                    "shift_constrained": shift_constrained,
                }),
                Some(LayerTargetRef::Active),
                format!("绘制形状 ({v_name})"),
                format!("({x1:.0}, {y1:.0}) → ({x2:.0}, {y2:.0})"),
                vec![format!(
                    "类型: {v_name}, 填充: {filled}, 线宽: {stroke_width:.1} px"
                )],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_canvas_replay_stroke(
        &mut self,
        tool: CanvasTool,
        points_json: String,
        brush_size: f64,
        opacity: f64,
        erase: bool,
    ) -> Result<(), CommandError> {
        let pts = actions::parse_stroke_points_json(&points_json)
            .map_err(CommandError::invalid_params)?;
        if pts.is_empty() {
            return Ok(());
        }
        self.with_core(true, |core| {
            let color = core.prefs.primary_color;
            let hardness = core.effective_brush_preset().hardness;
            let meta = core.build_stroke_record_meta(&tool, true);
            core.replay_brush_stroke_with_meta(
                tool.clone(),
                &pts,
                Some(color),
                brush_size,
                opacity,
                erase,
                &meta,
            )
            .map_err(|e| CommandError::new("stroke_replay_failed", e))?;
            core.actions.record_brush_stroke_with_meta(
                &tool, pts, color, brush_size, opacity, hardness, erase, meta,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_select_relative_layer(
        &mut self,
        direction: String,
    ) -> Result<(), CommandError> {
        let target_ref = actions::parse_relative_direction(&direction).ok_or_else(|| {
            CommandError::invalid_params(format!(
                "无效的相对图层方向: {direction}（支持 up/down/top/bottom）"
            ))
        })?;
        self.with_core(false, |core| {
            let lid = actions::resolve_layer_id_for_playback(core.active_doc(), &target_ref)
                .ok_or_else(|| CommandError::new("not_found", "未找到目标图层"))?;
            {
                let doc = core.active_doc_mut();
                if doc.selected_layer_id != lid {
                    doc.selected_layer_id = lid;
                    doc.invalidate_tier_cache();
                }
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            core.actions.record_command(
                "misarin.select_relative_layer",
                json!({ "direction": direction }),
                Some(target_ref),
                "相对选择图层",
                format!("方向: {direction}"),
                vec![format!("方向: {direction}")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_select_layer_by_name(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let target_ref = LayerTargetRef::ByName(name.clone());
            let lid = actions::resolve_layer_id_for_playback(core.active_doc(), &target_ref)
                .ok_or_else(|| {
                    CommandError::new("not_found", format!("未找到名为 \"{name}\" 的图层"))
                })?;
            {
                let doc = core.active_doc_mut();
                if doc.selected_layer_id != lid {
                    doc.selected_layer_id = lid;
                    doc.invalidate_tier_cache();
                }
            }
            core.dismiss_text_layer_guard_if_layer_changed();
            core.actions.record_command(
                "misarin.select_layer_by_name",
                json!({ "name": name }),
                Some(target_ref),
                "按名称选择图层",
                format!("图层 \"{name}\""),
                vec![format!("图层名: {name}")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_apply_filter_direct(
        &mut self,
        kind: FilterKind,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.apply_filter_direct_sync(kind.clone(), p1, p2, p3, int_param)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            let (title, summary, details) =
                actions::describe_filter_step(&kind, p1, p2, p3, int_param);
            core.actions.record_command(
                "misarin.apply_filter_direct",
                json!({
                    "kind": actions::filter_kind_name(&kind),
                    "p1": p1,
                    "p2": p2,
                    "p3": p3,
                    "int_param": int_param,
                }),
                Some(LayerTargetRef::Active),
                title,
                summary,
                details,
                kind != FilterKind::Invert,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_apply_free_transform_direct(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.apply_free_transform_direct_sync(
                translate_x,
                translate_y,
                scale_x,
                scale_y,
                rotation_deg,
            )
            .map_err(|e| CommandError::new("transform_failed", e))?;
            core.actions.record_command(
                "misarin.apply_free_transform_direct",
                json!({
                    "translate_x": translate_x,
                    "translate_y": translate_y,
                    "scale_x": scale_x,
                    "scale_y": scale_y,
                    "rotation_deg": rotation_deg,
                }),
                Some(LayerTargetRef::Active),
                "自由变换",
                format!(
                    "缩放 {:.0}%×{:.0}%, 旋转 {:.1}°",
                    scale_x * 100.0,
                    scale_y * 100.0,
                    rotation_deg
                ),
                vec![
                    format!("平移: ({translate_x:.1}, {translate_y:.1})"),
                    format!("缩放: ({scale_x:.2}, {scale_y:.2})"),
                    format!("旋转: {rotation_deg:.1}°"),
                ],
                true,
            );
            Ok(())
        })
    }

    // =========================================================================
    // Photoshop-Style Actions, Recording, Playback, Scripting & Batch (44 Commands)
    // =========================================================================

    pub(super) fn cmd_open_actions_panel(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.open_panel();
            Ok(())
        })
    }

    pub(super) fn cmd_select_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .select_set(&set_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_select_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .select_action(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_select_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .select_step(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_toggle_action_set_expanded(
        &mut self,
        set_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_set_expanded(&set_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_toggle_action_expanded(
        &mut self,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_action_expanded(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_toggle_action_step_expanded(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_step_expanded(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_create_action_set(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.actions.create_set(&name);
            if core.active_dialog == DialogKind::NewActionSet {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_rename_action_set(
        &mut self,
        set_id: String,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .rename_set(&set_id, &name)
                .map_err(CommandError::invalid_params)
        })
    }

    pub(super) fn cmd_delete_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .delete_set(&set_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_duplicate_action_set(&mut self, set_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .duplicate_set(&set_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_create_action(
        &mut self,
        set_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
        start_recording: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.validate_action_shortcut(&shortcut, "")?;
            core.actions
                .create_action(&set_id, &name, &shortcut, color, start_recording)
                .map(|_| ())
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::NewAction {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_update_action_options(
        &mut self,
        action_id: String,
        name: String,
        shortcut: String,
        color: ActionLabelColor,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.validate_action_shortcut(&shortcut, &action_id)?;
            core.actions
                .update_action_options(&action_id, &name, &shortcut, color)
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::ActionOptions {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_delete_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .delete_action(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_duplicate_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .duplicate_action(&action_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_toggle_action_enabled(
        &mut self,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_action_enabled(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_toggle_action_modal_control(
        &mut self,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_action_modal_control(&action_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_toggle_action_step_enabled(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_step_enabled(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_toggle_action_step_modal_control(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .toggle_step_modal_control(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_delete_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .delete_step(&action_id, &step_id)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_duplicate_action_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .duplicate_step(&action_id, &step_id)
                .map(|_| ())
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_reorder_action_step(
        &mut self,
        action_id: String,
        from_index: i64,
        to_index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .reorder_step(&action_id, from_index, to_index)
                .map_err(CommandError::invalid_params)
        })
    }

    pub(super) fn cmd_start_action_recording(
        &mut self,
        action_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .start_recording(&action_id)
                .map_err(|e| CommandError::new("not_found", e))?;
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_stop_action_recording(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.stop_recording();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_set_allow_tool_recording(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.set_allow_tool_recording(enabled);
            Ok(())
        })
    }

    pub(super) fn cmd_set_actions_button_mode(
        &mut self,
        enabled: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.set_button_mode(enabled);
            Ok(())
        })
    }

    pub(super) fn cmd_set_action_playback_options(
        &mut self,
        mode: ActionPlaybackMode,
        pause_seconds: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.set_playback_options(mode, pause_seconds);
            if core.active_dialog == DialogKind::ActionPlaybackOptions {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_play_action(&mut self, action_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            actions::start_action_playback(core, &action_id, None)
        })
    }

    pub(super) fn cmd_play_action_from_step(
        &mut self,
        action_id: String,
        step_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            actions::start_action_playback(core, &action_id, Some(&step_id))
        })
    }

    pub(super) fn cmd_play_selected_action(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let action_id = core.actions.selected_action_id.clone();
            if action_id.is_empty() {
                return Err(CommandError::new("not_found", "请先选择一个动作"));
            }
            let step_id = core.actions.selected_step_id.clone();
            let start_step = (!step_id.is_empty()).then_some(step_id.as_str());
            actions::start_action_playback(core, &action_id, start_step)
        })
    }

    pub(super) fn cmd_stop_action_playback(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_dialog == DialogKind::ActionStopPrompt {
                core.active_dialog = DialogKind::None;
            }
            core.actions.stop_playback();
            Ok(())
        })
    }

    pub(super) fn cmd_continue_action_after_stop(&mut self) -> Result<(), CommandError> {
        self.with_core(true, actions::continue_action_after_stop)
    }

    pub(super) fn cmd_abort_action_at_stop(&mut self) -> Result<(), CommandError> {
        self.with_core(true, actions::abort_action_at_stop)
    }

    pub(super) fn cmd_insert_action_stop(
        &mut self,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .insert_stop_step(message, allow_continue)
                .map(|_| ())
                .map_err(|e| CommandError::new("insert_failed", e))?;
            if core.active_dialog == DialogKind::InsertActionStop {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_insert_action_menu_item(
        &mut self,
        command_id: String,
        label: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .insert_menu_item_step(command_id, label)
                .map(|_| ())
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::InsertActionMenuItem {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_insert_action_script(
        &mut self,
        title: String,
        code: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .insert_script_step(title, code)
                .map(|_| ())
                .map_err(CommandError::invalid_params)?;
            if core.active_dialog == DialogKind::InsertActionScript {
                core.active_dialog = DialogKind::None;
            }
            Ok(())
        })
    }

    pub(super) fn cmd_update_action_step_stop(
        &mut self,
        action_id: String,
        step_id: String,
        message: String,
        allow_continue: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .update_step_stop(&action_id, &step_id, message, allow_continue)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_update_action_step_script(
        &mut self,
        action_id: String,
        step_id: String,
        title: String,
        code: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions
                .update_step_script(&action_id, &step_id, title, code)
                .map_err(|e| CommandError::new("not_found", e))
        })
    }

    pub(super) fn cmd_import_actions_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = file_io::read_bytes(&path)?;
            let ext = file_io::extension_lower(&path);
            let display = file_io::display_name(&path);
            let count = core
                .actions
                .import_bytes(&bytes, &ext, Some(&display))
                .map_err(|e| CommandError::new("action_import_failed", e))?;
            core.status_notice = format!("已导入动作文件 ({count} 组): {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_export_action_set(
        &mut self,
        set_id: String,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let (set_name, bytes) = core
                .actions
                .export_set_bytes(&set_id)
                .map_err(|e| CommandError::new("action_export_failed", e))?;
            let target = file_io::normalize_download_ext(&output_path, "mra");
            let display = file_io::write_bytes(&target, &bytes)?;
            core.actions.status_message = format!("已导出动作组「{set_name}」: {display}");
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_reset_default_actions(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.reset_default_actions();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    pub(super) fn cmd_clear_all_actions(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.clear_all_actions();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_run_batch_action(
        &mut self,
        set_id: String,
        action_id: String,
        source_kind: BatchSourceKind,
        source_folder: String,
        include_subfolders: bool,
        dest_kind: BatchDestinationKind,
        dest_folder: String,
        export_format: BitmapExportFormat,
        file_prefix: String,
        file_suffix: String,
        stop_on_error: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            actions::start_batch_action(
                core,
                set_id,
                action_id,
                source_kind,
                source_folder,
                include_subfolders,
                dest_kind,
                dest_folder,
                export_format,
                file_prefix,
                file_suffix,
                stop_on_error,
            )
        })
    }

    pub(super) fn cmd_cancel_batch_action(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.actions.cancel_batch();
            core.status_notice = core.actions.status_message.clone();
            Ok(())
        })
    }
}
