//! Pointer-up commit/cancel handlers for CurvePen, VectorPen, Selection/Fill/Lasso, Shape, LayerAdjust, Text, and Eyedropper.

use super::*;

impl CoreState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pointer_up_non_freehand_tool(
        &mut self,
        tool: CanvasTool,
        mut session: ActiveStrokeSession,
        pos: Point2,
        timestamp_ms: f64,
        modifiers: u32,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
        cancelled: bool,
    ) -> bool {
        match tool {
            CanvasTool::CurvePen => {
                self.active_doc_mut().perspective.reset_lock();
                let state = self.active_doc().curve_pen_state.clone();
                if !state.placing_segment {
                    return false;
                }
                let (Some(start), Some(end)) = (state.anchor, state.pending_end) else {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state.placing_segment = false;
                    doc.curve_pen_state.preview_points.clear();
                    doc.mark_overlay_changed();
                    return true;
                };
                let ctrl =
                    CurvePenPath::compute_quadratic_control_point(start, end, state.drag_delta);
                let bounds = CanvasBounds::new(
                    self.active_doc().width as f64,
                    self.active_doc().height as f64,
                );
                let width = self.prefs.pen_stroke_width;
                let sim_p = self.appearance_tuning.feature_virtual_pressure
                    && self.prefs.simulate_pen_pressure;
                let spacing = if sim_p {
                    (width * 0.15).clamp(0.75, 2.5)
                } else {
                    (width * 0.25).clamp(1.0, 4.0)
                };
                let sampled =
                    CurvePenPath::sample_quadratic_segment(start, ctrl, end, spacing, Some(bounds));
                let base_r = (width * 0.5).max(0.5);
                let layer_id = session.layer_id.clone();

                if sampled.len() >= 2 {
                    let brush_tip = self.resolve_active_brush_tip();
                    let masked_custom_mask = self.resolve_active_masked_brush_mask();
                    let pattern_raster = self.resolve_active_pattern_raster();
                    if let Some(tip) = brush_tip {
                        session.custom_mask = Some(tip.custom_mask);
                        session.custom_rgba_tip = tip.rgba_tip;
                        session.custom_extra_masks = tip.extra_masks;
                        session.custom_frame_selection_mode = tip.frame_selection_mode;
                    }
                    session.masked_custom_mask = masked_custom_mask;
                    session.pattern_raster = pattern_raster;
                    session.base_radius = base_r;
                    session.stroke_color_argb = primary_color;
                    session.is_erase = is_erase;
                    session.pressure_source = if sim_p {
                        PressureSource::Stylus(0.0)
                    } else {
                        PressureSource::Constant
                    };

                    let canvas_rot = self.active_doc().view_rotation_deg;
                    if sim_p {
                        let zero_info = StrokeSampleInfo {
                            pressure: 0.0,
                            canvas_rotation_deg: canvas_rot,
                            ..StrokeSampleInfo::default()
                        };
                        let full_info = StrokeSampleInfo {
                            pressure: 1.0,
                            canvas_rotation_deg: canvas_rot,
                            ..StrokeSampleInfo::default()
                        };
                        let size_responds = (session.brush_dynamics.eval_size(&full_info)
                            - session.brush_dynamics.eval_size(&zero_info))
                        .abs()
                            > 1e-4;
                        if !size_responds
                            && !session.brush_dynamics.opacity.enabled
                            && !session.brush_dynamics.flow.enabled
                        {
                            let mut fallback_preset = self.effective_brush_preset();
                            fallback_preset.size_dynamics_enabled = true;
                            fallback_preset.size_curve = "0,0;1,1;".to_string();
                            fallback_preset.size_sensor = "pressure".to_string();
                            session.brush_dynamics = fallback_preset.build_dynamics();
                        }
                    }

                    let min_r: f32 = if sim_p { 0.02 } else { 0.5 };
                    let sample_angles: Vec<f64> = (0..sampled.len())
                        .map(|idx| {
                            let cur = sampled[idx].position;
                            for next in &sampled[idx + 1..] {
                                let d = next.position.sub(cur);
                                if d.length_squared() > 1e-10 {
                                    return d.y.atan2(d.x);
                                }
                            }
                            for prev in sampled[..idx].iter().rev() {
                                let d = cur.sub(prev.position);
                                if d.length_squared() > 1e-10 {
                                    return d.y.atan2(d.x);
                                }
                            }
                            0.0
                        })
                        .collect();
                    let sample_eval: Vec<(f64, f32)> = sampled
                        .iter()
                        .zip(sample_angles.iter().copied())
                        .map(|(s, angle_rad)| {
                            if !sim_p {
                                (1.0, (base_r as f32).max(0.5))
                            } else {
                                let mp = self.map_pressure(s.pressure.clamp(0.0, 1.0));
                                let info = StrokeSampleInfo {
                                    pressure: mp,
                                    drawing_angle_rad: angle_rad,
                                    canvas_rotation_deg: canvas_rot,
                                    ..StrokeSampleInfo::default()
                                };
                                let r = ((base_r * session.brush_dynamics.eval_size(&info)) as f32)
                                    .max(min_r);
                                (mp, r)
                            }
                        })
                        .collect();

                    let is_3d_layer = self
                        .active_doc()
                        .layer_index(&layer_id)
                        .is_some_and(|i| self.active_doc().layers[i].scene_3d.is_some());
                    if is_3d_layer {
                        let mode = if is_erase {
                            Scene3dProxyMode::Replace
                        } else {
                            Scene3dProxyMode::Overlay
                        };
                        self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode);
                    }

                    let tile_undo_started = self
                        .active_doc_mut()
                        .begin_tile_undo(&layer_id, history_limit);
                    if tile_undo_started && !is_3d_layer {
                        self.active_doc_mut().prepare_shared_brush(&layer_id);
                    }

                    if !params.is_hollow_active(is_erase) && !params.snap_to_pixel {
                        session.scratch_dabs.clear();
                        session.scratch_colors.clear();
                        let mut residual = 0.0f32;
                        let (p_first, r_first) = sample_eval[0];
                        if !sim_p || r_first > 0.05 {
                            let (dab, dab_col) = make_brush_dab_for_session(
                                &mut session,
                                sampled[0].position.x as f32,
                                sampled[0].position.y as f32,
                                r_first * 2.0,
                                p_first,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                sample_angles[0],
                                canvas_rot,
                                params,
                                primary_color,
                            );
                            if dab.opacity * dab.flow > 1e-4 {
                                session.scratch_dabs.push(dab);
                                if let Some(col) = dab_col {
                                    session.scratch_colors.push(col);
                                }
                            }
                        }

                        for i in 0..sampled.len() - 1 {
                            let (p0, r0) = sample_eval[i];
                            let (p1, r1) = sample_eval[i + 1];
                            sample_brush_dabs_along_chord(
                                &mut session,
                                sampled[i].position.x as f32,
                                sampled[i].position.y as f32,
                                sampled[i + 1].position.x as f32,
                                sampled[i + 1].position.y as f32,
                                r0,
                                r1,
                                p0,
                                p1,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                canvas_rot,
                                params,
                                primary_color,
                                &mut residual,
                            );
                        }

                        let (p_last, last_r) = *sample_eval.last().unwrap();
                        if !sim_p || last_r > 0.05 {
                            let end_step = directional_spacing(
                                last_r * 2.0,
                                last_r * 2.0 * params.ratio,
                                params.use_auto_spacing,
                                params.auto_spacing_coeff,
                                params.spacing,
                                params.isotropic_spacing,
                                1.0,
                                1.0,
                                0.0,
                                0.0,
                                1.0,
                            );
                            if residual >= (end_step * 0.25).min(0.5)
                                || session.scratch_dabs.is_empty()
                            {
                                let last_pt = sampled.last().unwrap();
                                let last_angle = *sample_angles.last().unwrap_or(&0.0);
                                let (dab, dab_col) = make_brush_dab_for_session(
                                    &mut session,
                                    last_pt.position.x as f32,
                                    last_pt.position.y as f32,
                                    last_r * 2.0,
                                    p_last,
                                    0.0,
                                    0.0,
                                    0.0,
                                    0.0,
                                    last_angle,
                                    canvas_rot,
                                    params,
                                    primary_color,
                                );
                                if dab.opacity * dab.flow > 1e-4 {
                                    session.scratch_dabs.push(dab);
                                    if let Some(col) = dab_col {
                                        session.scratch_colors.push(col);
                                    }
                                }
                            }
                        } else if session.scratch_dabs.is_empty() {
                            let mid_idx = sampled.len() / 2;
                            let (p_mid, r_mid) = sample_eval[mid_idx];
                            let (dab, dab_col) = make_brush_dab_for_session(
                                &mut session,
                                sampled[mid_idx].position.x as f32,
                                sampled[mid_idx].position.y as f32,
                                r_mid.max(0.02) * 2.0,
                                p_mid,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                sample_angles[mid_idx],
                                canvas_rot,
                                params,
                                primary_color,
                            );
                            session.scratch_dabs.push(dab);
                            if let Some(col) = dab_col {
                                session.scratch_colors.push(col);
                            }
                        }

                        let _ = self.draw_sampled_dabs(&mut session, params);
                    } else {
                        let mut batch = Vec::new();
                        let mut residual = 0.0f32;
                        let cm_dims = session.custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
                        for (i, pair) in sampled.windows(2).enumerate() {
                            let (_, r0) = sample_eval[i];
                            let (_, r1) = sample_eval[i + 1];
                            let include_start = i == 0 && (!sim_p || r0 > 0.05);
                            cpu_brush_sample_segment_points_with_residual(
                                &mut batch,
                                pair[0].position.x as f32,
                                pair[0].position.y as f32,
                                pair[1].position.x as f32,
                                pair[1].position.y as f32,
                                r0,
                                r1,
                                params.shape,
                                include_start,
                                params.random_rotation,
                                params.smooth_rotation,
                                (i as u32).wrapping_add(1),
                                params.rotation_jitter,
                                params.spacing,
                                params.scatter,
                                params.snap_to_pixel,
                                cm_dims,
                                &mut residual,
                            );
                        }
                        let (_, last_r) = *sample_eval.last().unwrap();
                        let end_step =
                            (last_r.abs().max(min_r) * 2.0 * params.spacing.clamp(0.02, 2.5))
                                .max(0.25);
                        if (!sim_p || last_r > 0.05)
                            && (residual >= (end_step * 0.25).min(0.5) || batch.is_empty())
                            && let Some(last_pt) = sampled.last()
                        {
                            let pt = cpu_brush_single_stamp_point(
                                last_pt.position.x as f32,
                                last_pt.position.y as f32,
                                last_r.max(min_r),
                                params.shape,
                                params.random_rotation,
                                (sampled.len() as u32).wrapping_add(1),
                                params.rotation_jitter,
                                params.snap_to_pixel,
                                session.custom_mask.is_some(),
                            );
                            batch.push(pt);
                        }
                        if batch.is_empty() {
                            let mid_idx = sampled.len() / 2;
                            let (_, r_mid) = sample_eval[mid_idx];
                            batch.push(cpu_brush_single_stamp_point(
                                sampled[mid_idx].position.x as f32,
                                sampled[mid_idx].position.y as f32,
                                r_mid.max(min_r),
                                params.shape,
                                params.random_rotation,
                                1,
                                params.rotation_jitter,
                                params.snap_to_pixel,
                                session.custom_mask.is_some(),
                            ));
                        }
                        let assets = session.brush_assets();
                        let custom_mask_ref = session.custom_mask.as_ref();
                        if params.is_hollow_active(is_erase) {
                            self.render_hollow_stroke_points_sym(
                                &layer_id,
                                &batch,
                                primary_color,
                                params,
                                custom_mask_ref,
                                false,
                                assets,
                            );
                        } else {
                            self.draw_brush_points_sym(
                                &layer_id,
                                &batch,
                                primary_color,
                                params,
                                is_erase,
                                custom_mask_ref,
                                assets,
                            );
                        }
                    }
                    self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
                }

                if self.actions.is_tool_recording_active() && sampled.len() >= 2 {
                    let hardness = self.effective_brush_preset().hardness;
                    let opacity = Self::stroke_color_opacity(primary_color);
                    let meta = self.build_stroke_record_meta(&CanvasTool::Pen, true);
                    let rec_points: Vec<misa_rin_formats::actions::RecordedStrokePoint> = sampled
                        .iter()
                        .enumerate()
                        .map(|(idx, s)| misa_rin_formats::actions::RecordedStrokePoint {
                            x: s.position.x,
                            y: s.position.y,
                            pressure: if sim_p {
                                s.pressure.clamp(0.0, 1.0)
                            } else {
                                1.0
                            },
                            tilt_x: 0.0,
                            tilt_y: 0.0,
                            dt_ms: if idx == 0 { 0.0 } else { 4.0 },
                        })
                        .collect();
                    self.actions.record_brush_stroke_with_meta(
                        &CanvasTool::Pen,
                        rec_points,
                        primary_color,
                        width,
                        opacity,
                        hardness,
                        is_erase,
                        meta,
                    );
                }
                let doc = self.active_doc_mut();
                // Advance anchor to `end` for continuous multi-segment curve drawing.
                doc.curve_pen_state = CurvePenInteractiveState {
                    anchor: Some(end),
                    pending_end: None,
                    drag_origin: None,
                    drag_delta: Point2::ZERO,
                    control_point: None,
                    preview_points: Vec::new(),
                    placing_segment: false,
                    last_commit_ms: Some(timestamp_ms),
                    last_commit_pos: Some(pos),
                };
                doc.curve_pen.clear();
                doc.mark_overlay_changed();
                self.schedule_thumbnail_refresh();
                true
            }
            CanvasTool::VectorPen => {
                let outcome = self.active_doc_mut().vector_pen.pointer_up();
                if outcome.just_closed && self.vector_pen_mode == VectorPenMode::Shape {
                    let recorded_poly = if self.actions.is_recording_active() {
                        let mut temp = self.active_doc().vector_pen.clone();
                        temp.closed = true;
                        let poly = temp.sample_path_points(1.5);
                        if poly.len() >= 3 {
                            Some(Self::points_to_compact_json(&poly))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let preset = self.effective_brush_preset();
                    let brush_id = self.brush_library.selected_id().to_string();
                    let width = self.prefs.pen_stroke_width;
                    let color = self.prefs.primary_color;
                    let erase = self.prefs.brush_tools_eraser_mode;
                    let filled = self.active_doc_mut().fill_vector_pen_path(
                        width,
                        color,
                        &preset,
                        erase,
                        history_limit,
                    );
                    if filled {
                        if let Some(points_json) = recorded_poly {
                            self.actions.record_command(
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
                                format!("线宽 {:.1} px", width),
                                vec![format!("擦除模式: {}", if erase { "是" } else { "否" })],
                                false,
                            );
                        }
                        self.active_doc_mut().vector_pen.clear();
                        self.schedule_thumbnail_refresh();
                    } else if self
                        .active_doc()
                        .selected_layer()
                        .is_some_and(|l| l.text.is_some())
                    {
                        self.trigger_text_layer_guard(Some(pos));
                    }
                }
                self.active_doc_mut().mark_overlay_changed();
                outcome.changed || outcome.just_closed
            }
            CanvasTool::Selection => {
                let preview = self.active_doc_mut().selection_preview.take();
                let shift = (modifiers & MOD_SHIFT) != 0;
                let end = if shift
                    && matches!(
                        self.selection_shape,
                        SelectionShape::Rectangle | SelectionShape::Ellipse
                    ) {
                    Self::constrain_square(session.drag_origin, pos)
                } else {
                    preview.map(|p| p.end).unwrap_or(pos)
                };
                let additive = session.selection_additive_drag;
                let dx = (end.x - session.drag_origin.x).abs();
                let dy = (end.y - session.drag_origin.y).abs();
                if dx < 1.0 && dy < 1.0 {
                    if !additive && self.active_doc().selection_mask.is_some() {
                        let doc = self.active_doc_mut();
                        doc.push_undo(history_limit);
                        doc.set_selection_mask_owned(None);
                        doc.mark_overlay_changed();
                        if self.actions.is_recording_active() {
                            self.actions.record_command(
                                "misarin.deselect",
                                json!({}),
                                None,
                                "取消选择",
                                "清除当前选区",
                                vec!["选区: 无".to_string()],
                                false,
                            );
                        }
                    } else {
                        self.active_doc_mut().mark_overlay_changed();
                    }
                    return true;
                }
                let ellipse = self.selection_shape == SelectionShape::Ellipse;
                let doc = self.active_doc_mut();
                doc.push_undo(history_limit);
                doc.set_selection_rect(session.drag_origin, end, ellipse, additive);
                if self.actions.is_recording_active() {
                    self.actions.record_command(
                        "misarin.canvas_select_rect",
                        json!({
                            "x1": session.drag_origin.x,
                            "y1": session.drag_origin.y,
                            "x2": end.x,
                            "y2": end.y,
                            "ellipse": ellipse,
                            "additive": additive,
                        }),
                        None,
                        if ellipse {
                            "椭圆选区"
                        } else {
                            "矩形选区"
                        },
                        format!(
                            "({:.0}, {:.0}) → ({:.0}, {:.0})",
                            session.drag_origin.x, session.drag_origin.y, end.x, end.y
                        ),
                        vec![
                            format!(
                                "起点: ({:.1}, {:.1}), 终点: ({:.1}, {:.1})",
                                session.drag_origin.x, session.drag_origin.y, end.x, end.y
                            ),
                            format!(
                                "形状: {}, 累加: {additive}",
                                if ellipse { "椭圆" } else { "矩形" }
                            ),
                        ],
                        false,
                    );
                }
                true
            }
            CanvasTool::EncloseFill => {
                let doc = self.active_doc_mut();
                let Some(mut preview) = doc.selection_preview.take() else {
                    return false;
                };
                doc.mark_overlay_changed();
                if session.layer_id != doc.selected_layer_id
                    || preview.shape != SelectionPreviewKind::Lasso
                {
                    return true;
                }
                let Some(settings) = session.enclose_settings else {
                    return true;
                };
                if settings.mode == ModePref::Cross {
                    let Some(cross) = &mut session.cross_fill else {
                        return true;
                    };
                    let last = session.last_point;
                    if last.x != pos.x || last.y != pos.y {
                        cross.extend([last.x, last.y], [pos.x, pos.y]);
                        preview.points.push(pos);
                    }
                } else if preview.points.last().is_none_or(|p| p.distance(pos) > 0.5) {
                    preview.points.push(pos);
                }
                self.execute_enclose_fill(
                    &preview.points,
                    session.stroke_color_argb,
                    settings,
                    session.cross_fill,
                );
                true
            }
            CanvasTool::Lasso => {
                let preview = self.active_doc_mut().selection_preview.take();
                let additive = session.selection_additive_drag;
                let subtract = session.selection_subtract_drag;
                let mut pts = preview
                    .map(|p| p.points)
                    .unwrap_or_else(|| vec![session.drag_origin]);
                if pts.last().is_none_or(|last| last.distance(pos) > 0.5) {
                    pts.push(pos);
                }
                let (mut min_x, mut min_y, mut max_x, mut max_y) = (
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                );
                for p in &pts {
                    min_x = min_x.min(p.x);
                    min_y = min_y.min(p.y);
                    max_x = max_x.max(p.x);
                    max_y = max_y.max(p.y);
                }
                let span_x = if max_x.is_finite() && min_x.is_finite() {
                    max_x - min_x
                } else {
                    0.0
                };
                let span_y = if max_y.is_finite() && min_y.is_finite() {
                    max_y - min_y
                } else {
                    0.0
                };
                // Brief clicks tolerate viewport jitter. A deliberate small loop
                // can still select even when zoomed out, while sub-pixel stationary
                // clicks at >= 100% zoom still deselect cleanly instead of creating a 1x1 mask.
                let view_zoom = self.active_doc().view_zoom;
                let span = span_x.max(span_y) * view_zoom;
                let elapsed = timestamp_ms - session.last_timestamp_ms;
                let short_click = (0.0..=250.0).contains(&elapsed) && span < 4.0;
                let subpixel_click = view_zoom >= 1.0 && span_x < 1.0 && span_y < 1.0;
                if pts.len() < 3 || short_click || subpixel_click {
                    if !additive && !subtract && self.active_doc().selection_mask.is_some() {
                        let doc = self.active_doc_mut();
                        doc.push_selection_undo(doc.selection_mask.clone(), history_limit);
                        doc.set_selection_mask_owned(None);
                        doc.mark_overlay_changed();
                        if self.actions.is_recording_active() {
                            self.actions.record_command(
                                "misarin.deselect",
                                json!({}),
                                None,
                                "取消选择",
                                "清除当前选区",
                                vec!["选区: 无".to_string()],
                                false,
                            );
                        }
                    } else {
                        self.active_doc_mut().mark_overlay_changed();
                    }
                    return true;
                }
                let doc = self.active_doc_mut();
                if subtract {
                    if !doc.subtract_selection_polygon(&pts, history_limit) {
                        doc.mark_overlay_changed();
                        return true;
                    }
                } else {
                    doc.push_selection_undo(doc.selection_mask.clone(), history_limit);
                    doc.set_selection_polygon(&pts, additive);
                }
                if self.actions.is_recording_active() {
                    let coords: Vec<[f64; 2]> = pts.iter().map(|p| [p.x, p.y]).collect();
                    let points_json =
                        serde_json::to_string(&coords).unwrap_or_else(|_| "[]".to_string());
                    let mode_label = if subtract {
                        "减选"
                    } else if additive {
                        "加选"
                    } else {
                        "替换"
                    };
                    self.actions.record_command(
                        "misarin.canvas_select_polygon",
                        json!({
                            "points_json": points_json,
                            "additive": additive,
                            "subtract": subtract,
                        }),
                        None,
                        if subtract {
                            "套索减选"
                        } else {
                            "套索选区"
                        },
                        format!("{} 个采样点", pts.len()),
                        vec![format!("采样点: {}, 模式: {mode_label}", pts.len())],
                        false,
                    );
                }
                true
            }
            CanvasTool::Shape => {
                let preview = self.active_doc_mut().shape_preview.take();
                let variant = self.shape_variant.clone();
                let creative_v = Self::shape_variant_to_creative(&variant);
                let shift = (modifiers & MOD_SHIFT) != 0;
                let from_center = self.prefs.shape_tool_origin == ShapeOriginPreference::Center;
                let mut end = if shift {
                    ShapeGenerator::apply_shift_constraint(session.drag_origin, pos, creative_v)
                } else {
                    preview.map(|p| p.end).unwrap_or(pos)
                };
                end = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(end, Some(session.drag_origin));
                let start =
                    ShapeGenerator::resolve_start_point(session.drag_origin, end, from_center);
                self.active_doc_mut().perspective.reset_lock();
                let filled = self.prefs.shape_tool_fill_enabled;
                let width = self.prefs.pen_stroke_width;
                let ok = self.apply_shape_with_brush(
                    variant.clone(),
                    filled,
                    start,
                    end,
                    width,
                    primary_color,
                    is_erase,
                    false,
                    history_limit,
                    timestamp_ms,
                );
                self.active_doc_mut().mark_overlay_changed();
                if ok {
                    self.schedule_thumbnail_refresh();
                    if self.actions.is_recording_active() {
                        let v_name = crate::actions::shape_variant_name(&variant);
                        self.actions.record_command(
                            "misarin.canvas_draw_shape",
                            json!({
                                "variant": v_name,
                                "filled": filled,
                                "x1": start.x,
                                "y1": start.y,
                                "x2": end.x,
                                "y2": end.y,
                                "stroke_width": width,
                                "shift_constrained": false,
                            }),
                            Some(misa_rin_formats::actions::LayerTargetRef::Active),
                            format!("绘制形状 ({v_name})"),
                            format!(
                                "({:.0}, {:.0}) → ({:.0}, {:.0})",
                                start.x, start.y, end.x, end.y
                            ),
                            vec![
                                format!("类型: {v_name}, 填充: {filled}, 线宽: {width:.1} px"),
                                format!(
                                    "区域: ({:.1}, {:.1}) → ({:.1}, {:.1})",
                                    start.x, start.y, end.x, end.y
                                ),
                            ],
                            false,
                        );
                    }
                }
                true
            }
            CanvasTool::LayerAdjust => {
                // Touch/stylus hosts may coalesce the last move into UP.
                let dx = (pos.x - session.drag_origin.x).round() as i32;
                let dy = (pos.y - session.drag_origin.y).round() as i32;
                let doc = self.active_doc_mut();
                let updated = doc.update_layer_adjust_preview(dx, dy);
                let Some(preview) = &doc.layer_adjust_preview else {
                    return false;
                };
                let crop_outside = preview.crop_outside;
                let selected = preview.moves_selection();
                let committed = doc.commit_layer_adjust_preview(history_limit);
                if committed {
                    self.schedule_thumbnail_refresh();
                    if self.actions.is_recording_active() {
                        let (target, label) = if selected {
                            ("misarin.canvas_translate_selection", "移动选区内容")
                        } else {
                            ("misarin.canvas_translate_layer", "移动图层")
                        };
                        self.actions.record_command(
                            target,
                            json!({
                                "dx": dx,
                                "dy": dy,
                                "crop_outside": crop_outside,
                            }),
                            Some(misa_rin_formats::actions::LayerTargetRef::Active),
                            label,
                            format!("偏移 ({dx}, {dy}) px"),
                            vec![
                                format!("位移: dx={dx}, dy={dy}"),
                                format!("裁切画布外: {crop_outside}"),
                            ],
                            false,
                        );
                    }
                }
                committed || updated
            }
            CanvasTool::Text => {
                let mode = std::mem::take(&mut self.text_editor.pointer_mode);
                match mode {
                    TextPointerMode::Moving { moved, .. } => {
                        if moved || session.text_drag_moved {
                            let mut baked_dx = 0i32;
                            let mut baked_dy = 0i32;
                            {
                                let doc = self.active_doc_mut();
                                if let Some(tp) = doc.active_text_preview.as_mut() {
                                    if tp.drag_dx != 0 || tp.drag_dy != 0 {
                                        baked_dx = tp.drag_dx;
                                        baked_dy = tp.drag_dy;
                                        tp.bitmap.left += tp.drag_dx;
                                        tp.bitmap.top += tp.drag_dy;
                                        tp.drag_dx = 0;
                                        tp.drag_dy = 0;
                                    }
                                }
                            }
                            if let Some(geom) = self.text_editor.geometry.as_mut() {
                                if baked_dx != 0 || baked_dy != 0 {
                                    geom.origin_x = self.text_tool.origin_x as f32;
                                    geom.origin_y = self.text_tool.origin_y as f32;
                                }
                            }
                        }
                    }
                    TextPointerMode::CreatingBox {
                        start,
                        current,
                        is_box,
                    } => {
                        if !cancelled && is_box && self.text_tool.session_active {
                            let fs = self.text_tool.font_size.clamp(6.0, 1000.0);
                            let min_x = start.x.min(current.x);
                            let min_y = start.y.min(current.y);
                            let w = (current.x - start.x).abs();
                            let h = (current.y - start.y).abs();
                            self.text_tool.origin_x = min_x;
                            self.text_tool.origin_y = min_y;
                            self.text_tool.box_width = Some(w.max(fs * 2.0));
                            self.text_tool.box_height = Some(h.max(fs * 1.5));
                            self.text_tool.is_box_mode = true;
                            self.rebuild_active_text_preview();
                        }
                    }
                    TextPointerMode::Selecting
                    | TextPointerMode::Resizing { .. }
                    | TextPointerMode::Rotating { .. }
                    | TextPointerMode::Idle => {}
                }
                if let Some(initial) = self.text_editor.pointer_drag_initial_snapshot.take() {
                    if self.text_tool.session_active {
                        let current = self.capture_text_draft_snapshot();
                        if initial != current {
                            self.text_editor.push_undo_snapshot(initial);
                        }
                    }
                }
                self.active_doc_mut().mark_overlay_changed();
                true
            }
            CanvasTool::Eyedropper => {
                if !cancelled {
                    if self.touch_eyedropper_oneshot {
                        self.touch_eyedropper_oneshot = false;
                        self.touch_mod_alt = false;
                        self.active_doc_mut().mark_overlay_changed();
                    }
                    if self.actions.is_recording_active() {
                        let ex = pos.x.round() as i64;
                        let ey = pos.y.round() as i64;
                        self.actions.record_command(
                            "misarin.canvas_eyedropper",
                            json!({ "x": ex, "y": ey }),
                            None,
                            "吸管采色",
                            format!("取样坐标 ({ex}, {ey})"),
                            vec![format!("坐标: ({ex}, {ey})")],
                            false,
                        );
                    }
                }
                false
            }
            _ => unreachable!("handled in pointer_up_impl"),
        }
    }
}
