//! Direct in-engine execution for Track B canvas drawing/selection tools and text layers.

use misa_rin_creative::Point2;
use misa_rin_formats::{actions::LayerTargetRef, rin::CanvasTextData as RinTextData};
use misa_rin_protocol::misarin::{CanvasTool, ShapeVariant};
use serde_json::Value;

use crate::{
    core_state::{
        CoreState, bucket_texture_from_action_tag, bucket_texture_kind_from_pref,
        normalize_opaque_color_argb, plaid_color_mode_from_action_tag, swallow_mode_from_pref,
    },
    document::{LiveLayer, text_align_to_rin, text_orientation_to_rin},
};

use super::codec::{
    parse_canvas_tool, parse_polygon_points_json, parse_shape_variant, parse_stroke_points_json,
    parse_text_align, parse_text_orientation,
};
use super::exec_commands::{CommandExecOutcome, resolve_step_layer_id};

pub(super) fn execute_canvas_tool_command(
    core: &mut CoreState,
    target: &str,
    params: &Value,
    layer_target: Option<&LayerTargetRef>,
    limit: usize,
) -> Option<CommandExecOutcome> {
    let outcome = match target {
        // --- Track B Canvas Tools ---
        "misarin.canvas_enclose_fill" => {
            let points = match parse_polygon_points_json(
                params
                    .get("points_json")
                    .and_then(Value::as_str)
                    .unwrap_or("[]"),
            ) {
                Ok(points) => points,
                Err(e) => return Some(CommandExecOutcome::Failed(e)),
            };
            let settings = match params.get("settings") {
                Some(v) => match serde_json::from_value(v.clone()) {
                    Ok(s) => s,
                    Err(e) => return Some(CommandExecOutcome::Failed(e.to_string())),
                },
                // Legacy enclose commands predate open strokes.
                None => misa_rin_formats::preferences::EncloseFillPreferences {
                    mode: misa_rin_formats::preferences::EncloseMode::Enclose,
                    ..core.prefs.enclose
                },
            };
            let color = params
                .get("color_argb")
                .and_then(Value::as_u64)
                .map(|c| c as u32)
                .unwrap_or(core.prefs.primary_color);
            if core
                .active_doc_mut()
                .apply_enclose_fill(&points, color, settings, limit)
            {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_bucket_fill" => {
            let x = params.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y = params.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
            let tolerance = params
                .get("tolerance")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.bucket_tolerance as i64) as i32;
            let fill_gap = params
                .get("fill_gap")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.bucket_fill_gap as i64) as i32;
            let antialias_level = params
                .get("antialias_level")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.bucket_antialias_level as i64)
                as i32;
            let sample_all_layers = params
                .get("sample_all_layers")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.bucket_sample_all_layers);
            let contiguous = params
                .get("contiguous")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.bucket_contiguous);
            let swallow_color_line = params
                .get("swallow_color_line")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.bucket_swallow_color_line);
            let erase = params.get("erase").and_then(Value::as_bool);
            let color = if erase == Some(true) {
                0
            } else {
                params
                    .get("color_argb")
                    .and_then(Value::as_i64)
                    .map(|raw| {
                        if raw == 0 {
                            0
                        } else {
                            normalize_opaque_color_argb(raw)
                        }
                    })
                    .unwrap_or_else(|| {
                        if erase.is_none() && core.prefs.brush_tools_eraser_mode {
                            0
                        } else {
                            core.prefs.primary_color
                        }
                    })
            };
            let swallow_mode = swallow_mode_from_pref(core.prefs.bucket_swallow_color_line_mode);
            let pattern = match params.get("texture").and_then(Value::as_str) {
                Some(tag) => {
                    let pref = bucket_texture_from_action_tag(tag);
                    if pref == misa_rin_formats::preferences::BucketTexturePreference::Plaid {
                        let preset = params
                            .get("plaid_preset_id")
                            .and_then(Value::as_str)
                            .and_then(|id| core.find_bucket_plaid_preset(id))
                            .or_else(|| core.active_bucket_plaid_preset())
                            .cloned();
                        if let Some(preset) = preset {
                            let tile_size = params
                                .get("plaid_tile_size")
                                .and_then(Value::as_f64)
                                .unwrap_or(core.prefs.bucket_plaid_tile_size)
                                as f32;
                            let angle_deg = params
                                .get("plaid_angle_deg")
                                .and_then(Value::as_f64)
                                .unwrap_or(core.prefs.bucket_plaid_angle_deg)
                                as f32;
                            let color_mode = params
                                .get("plaid_color_mode")
                                .and_then(Value::as_str)
                                .map(plaid_color_mode_from_action_tag)
                                .unwrap_or(core.prefs.bucket_plaid_color_mode);
                            let twill = params
                                .get("plaid_twill")
                                .and_then(Value::as_bool)
                                .unwrap_or(core.prefs.bucket_plaid_twill);
                            let origin_x = params
                                .get("plaid_origin_x")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0) as f32;
                            let origin_y = params
                                .get("plaid_origin_y")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0) as f32;
                            core.build_bucket_plaid_pattern(
                                &preset, tile_size, angle_deg, origin_x, origin_y, color_mode,
                                twill,
                            )
                        } else {
                            misa_rin_engine::api::bucket_fill::BucketPattern::SOLID
                        }
                    } else {
                        let elem_size = params
                            .get("pattern_size")
                            .and_then(Value::as_f64)
                            .unwrap_or(core.prefs.bucket_pattern_size)
                            as f32;
                        let density = params
                            .get("pattern_density")
                            .and_then(Value::as_i64)
                            .unwrap_or(core.prefs.bucket_pattern_density as i64)
                            as f32;
                        misa_rin_engine::api::bucket_fill::BucketPattern::new(
                            bucket_texture_kind_from_pref(pref),
                            elem_size,
                            density,
                        )
                    }
                }
                None => misa_rin_engine::api::bucket_fill::BucketPattern::SOLID,
            };
            let changed = core.active_doc_mut().apply_bucket_fill_with_pattern(
                x,
                y,
                color,
                tolerance,
                fill_gap,
                antialias_level,
                sample_all_layers,
                contiguous,
                swallow_color_line,
                swallow_mode,
                pattern,
                limit,
            );
            if changed {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_magic_wand" => {
            let x = params.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y = params.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
            let tolerance = params
                .get("tolerance")
                .and_then(Value::as_i64)
                .unwrap_or(core.prefs.magic_wand_tolerance as i64)
                as i32;
            let additive = params
                .get("additive")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            core.active_doc_mut()
                .apply_magic_wand(x, y, tolerance, additive, limit);
            CommandExecOutcome::Completed
        }
        "misarin.canvas_eyedropper" => {
            let x = params.get("x").and_then(Value::as_i64).unwrap_or(0);
            let y = params.get("y").and_then(Value::as_i64).unwrap_or(0);
            let _ = core.sample_eyedropper_at_coords(x as i32, y as i32);
            CommandExecOutcome::Completed
        }
        "misarin.canvas_select_rect" => {
            let x1 = params.get("x1").and_then(Value::as_f64).unwrap_or(0.0);
            let y1 = params.get("y1").and_then(Value::as_f64).unwrap_or(0.0);
            let x2 = params.get("x2").and_then(Value::as_f64).unwrap_or(0.0);
            let y2 = params.get("y2").and_then(Value::as_f64).unwrap_or(0.0);
            let ellipse = params
                .get("ellipse")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let additive = params
                .get("additive")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let doc = core.active_doc_mut();
            let before = doc.selection_mask.clone();
            doc.push_selection_undo(before, limit);
            doc.set_selection_rect(Point2::new(x1, y1), Point2::new(x2, y2), ellipse, additive);
            CommandExecOutcome::Completed
        }
        "misarin.canvas_select_polygon" => {
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let additive = params
                .get("additive")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match parse_polygon_points_json(points_json) {
                Ok(pts) => {
                    if pts.len() >= 3 {
                        let doc = core.active_doc_mut();
                        if params.get("subtract").and_then(Value::as_bool) == Some(true) {
                            doc.subtract_selection_polygon(&pts, limit);
                        } else {
                            let before = doc.selection_mask.clone();
                            doc.push_selection_undo(before, limit);
                            doc.set_selection_polygon(&pts, additive);
                        }
                    }
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.canvas_draw_shape" => {
            let variant = params
                .get("variant")
                .and_then(Value::as_str)
                .map(parse_shape_variant)
                .unwrap_or(ShapeVariant::Rectangle);
            let filled = params
                .get("filled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let x1 = params.get("x1").and_then(Value::as_f64).unwrap_or(0.0);
            let y1 = params.get("y1").and_then(Value::as_f64).unwrap_or(0.0);
            let x2 = params.get("x2").and_then(Value::as_f64).unwrap_or(0.0);
            let y2 = params.get("y2").and_then(Value::as_f64).unwrap_or(0.0);
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let shift_constrained = params
                .get("shift_constrained")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.prefs.primary_color);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ok = core.apply_shape_with_brush(
                variant,
                filled,
                Point2::new(x1, y1),
                Point2::new(x2, y2),
                stroke_width,
                color,
                erase,
                shift_constrained,
                limit,
                0.0,
            );
            if ok {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_translate_layer" | "misarin.canvas_translate_selection" => {
            let dx = params.get("dx").and_then(Value::as_i64).unwrap_or(0) as i32;
            let dy = params.get("dy").and_then(Value::as_i64).unwrap_or(0) as i32;
            let crop_outside = params
                .get("crop_outside")
                .and_then(Value::as_bool)
                .unwrap_or(core.prefs.layer_adjust_crop_outside);
            if dx == 0 && dy == 0 {
                return Some(CommandExecOutcome::Completed);
            }
            let Some(lid) = resolve_step_layer_id(core, params, layer_target) else {
                return Some(CommandExecOutcome::Failed("未找到目标图层".to_string()));
            };
            if core
                .active_doc()
                .layer_index(&lid)
                .is_some_and(|i| core.active_doc().layers[i].locked)
            {
                return Some(CommandExecOutcome::Failed(
                    "当前图层已锁定，无法移动".to_string(),
                ));
            }
            // Preserve the scope of a recording even when the current
            // document has a different selection (or none at all).
            let doc = core.active_doc_mut();
            if target == "misarin.canvas_translate_selection" {
                if doc.selection_mask.is_none()
                    || !doc.begin_layer_adjust_preview(&lid, crop_outside)
                {
                    return Some(CommandExecOutcome::Failed(
                        "当前图层没有可移动的选区内容".into(),
                    ));
                }
            } else if !doc.begin_whole_layers_adjust_preview(&[lid], crop_outside) {
                return Some(CommandExecOutcome::Failed("目标图层无法移动".into()));
            }
            doc.update_layer_adjust_preview(dx, dy);
            if doc.commit_layer_adjust_preview(limit) {
                core.schedule_thumbnail_refresh();
            }
            CommandExecOutcome::Completed
        }
        "misarin.canvas_stroke_polyline" => {
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(|c| c as u32)
                .unwrap_or(core.prefs.primary_color);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let brush_id = params.get("brush_id").and_then(Value::as_str);
            let prev_brush = core.brush_library.selected_id().to_string();
            let switched =
                brush_id.is_some_and(|bid| core.brush_library.select_preset_transient(bid));
            let preset = core.effective_brush_preset();
            if switched {
                core.brush_library.select_preset_transient(&prev_brush);
            }
            match parse_polygon_points_json(points_json) {
                Ok(pts) => {
                    if core.active_doc_mut().stroke_polyline_points(
                        &pts,
                        stroke_width,
                        color,
                        &preset,
                        erase,
                        limit,
                    ) {
                        core.schedule_thumbnail_refresh();
                    }
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.canvas_fill_polygon" => {
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(|c| c as u32)
                .unwrap_or(core.prefs.primary_color);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let brush_id = params.get("brush_id").and_then(Value::as_str);
            let prev_brush = core.brush_library.selected_id().to_string();
            let switched =
                brush_id.is_some_and(|bid| core.brush_library.select_preset_transient(bid));
            let preset = core.effective_brush_preset();
            if switched {
                core.brush_library.select_preset_transient(&prev_brush);
            }
            match parse_polygon_points_json(points_json) {
                Ok(pts) => {
                    if core.active_doc_mut().fill_polygon_points(
                        &pts,
                        stroke_width,
                        color,
                        &preset,
                        erase,
                        limit,
                    ) {
                        core.schedule_thumbnail_refresh();
                    }
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.canvas_replay_stroke" => {
            let tool = params
                .get("tool")
                .and_then(Value::as_str)
                .and_then(parse_canvas_tool)
                .unwrap_or(CanvasTool::Pen);
            let points_json = params
                .get("points_json")
                .and_then(Value::as_str)
                .unwrap_or("[]");
            let brush_size = params
                .get("brush_size")
                .and_then(Value::as_f64)
                .unwrap_or(core.prefs.pen_stroke_width);
            let opacity = params.get("opacity").and_then(Value::as_f64).unwrap_or(1.0);
            let erase = params
                .get("erase")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let color = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(|c| c as u32);
            match parse_stroke_points_json(points_json) {
                Ok(pts) => {
                    match core.replay_brush_stroke(tool, &pts, color, brush_size, opacity, erase) {
                        Ok(()) => CommandExecOutcome::Completed,
                        Err(e) => CommandExecOutcome::Failed(e),
                    }
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }
        "misarin.create_or_update_text_layer" => {
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or(&core.text_tool.text)
                .to_string();
            if text.trim().is_empty() {
                return Some(CommandExecOutcome::Completed);
            }
            let origin_x = params
                .get("origin_x")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.origin_x);
            let origin_y = params
                .get("origin_y")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.origin_y);
            let font_family = params
                .get("font_family")
                .and_then(Value::as_str)
                .unwrap_or(&core.text_tool.font_family)
                .to_string();
            let font_size = params
                .get("font_size")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.font_size);
            let line_height = params
                .get("line_height")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.line_height);
            let letter_spacing = params
                .get("letter_spacing")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.letter_spacing);
            let align = params
                .get("align")
                .and_then(Value::as_str)
                .map(parse_text_align)
                .unwrap_or_else(|| core.text_tool.align.clone());
            let orientation = params
                .get("orientation")
                .and_then(Value::as_str)
                .map(parse_text_orientation)
                .unwrap_or_else(|| core.text_tool.orientation.clone());
            let antialias = params
                .get("antialias")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.antialias);
            let stroke_enabled = params
                .get("stroke_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.stroke_enabled);
            let stroke_width = params
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.stroke_width);
            let stroke_color_argb = params
                .get("stroke_color_argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.text_tool.stroke_color_argb as u32);
            let color_argb = params
                .get("color_argb")
                .and_then(Value::as_i64)
                .map(normalize_opaque_color_argb)
                .unwrap_or(core.prefs.primary_color);
            let bold = params
                .get("bold")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.bold);
            let italic = params
                .get("italic")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.italic);
            let underline = params
                .get("underline")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.underline);
            let strikethrough = params
                .get("strikethrough")
                .and_then(Value::as_bool)
                .unwrap_or(core.text_tool.strikethrough);
            let rotation_deg = params
                .get("rotation_deg")
                .and_then(Value::as_f64)
                .unwrap_or(core.text_tool.rotation_deg);
            let box_width = params.get("box_width").and_then(Value::as_f64);
            let box_height = params.get("box_height").and_then(Value::as_f64);

            let td = RinTextData {
                text: text.clone(),
                origin_x: origin_x as f32,
                origin_y: origin_y as f32,
                font_size: font_size as f32,
                line_height: line_height as f32,
                letter_spacing: letter_spacing as f32,
                font_family,
                color: color_argb,
                align: text_align_to_rin(align),
                orientation: text_orientation_to_rin(orientation),
                antialias,
                stroke_enabled,
                stroke_width: stroke_width as f32,
                stroke_color: stroke_color_argb,
                bold,
                italic,
                underline,
                strikethrough,
                rotation_deg: rotation_deg as f32,
                max_width: box_width.map(|v| v as f32),
                box_height: box_height.map(|v| v as f32),
            };

            let active_idx = core
                .active_doc_index
                .min(core.documents.len().saturating_sub(1));
            let title_preview: String = text.chars().take(12).collect();
            let layer_name = format!("文本: {title_preview}");
            let target_id = {
                let doc = &mut core.documents[active_idx];
                doc.push_undo(limit);
                let layer = LiveLayer::blank(layer_name, doc.width, doc.height);
                let id = layer.id.clone();
                let insert_at = doc
                    .selected_layer_index()
                    .map(|i| (i + 1).min(doc.layers.len()))
                    .unwrap_or(doc.layers.len());
                doc.layers.insert(insert_at, layer);
                doc.selected_layer_id = id.clone();
                doc.invalidate_tier_cache();
                id
            };
            let text_engine = &mut core.text_engine;
            let doc = &mut core.documents[active_idx];
            match doc.render_text_into_layer(text_engine, &target_id, td) {
                Ok(()) => {
                    core.schedule_thumbnail_refresh();
                    CommandExecOutcome::Completed
                }
                Err(e) => CommandExecOutcome::Failed(e),
            }
        }

        _ => return None,
    };
    Some(outcome)
}
