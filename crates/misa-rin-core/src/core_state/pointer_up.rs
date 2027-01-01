//! Pointer-up/cancel lifecycle: modal drags, deferred touch actions, freehand finish, and tool commit dispatch.

use super::*;

impl CoreState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pointer_up_impl(
        &mut self,
        tool: CanvasTool,
        pos: Point2,
        pressure: f64,
        timestamp_ms: f64,
        modifiers: u32,
        hardware_modifiers: u32,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
        cancelled: bool,
    ) -> bool {
        // Finish or cancel active Plan B interactive bucket plaid drag preview.
        if self.bucket_drag_session.is_some() {
            if cancelled {
                self.cancel_bucket_drag_session();
            } else {
                let _ = self.commit_bucket_drag_session();
            }
            return true;
        }

        // End Color Range eyedropper drag.
        if let Some(cr) = self.active_doc_mut().color_range.as_mut() {
            if cr.active_drag_mode.take().is_some() {
                cr.last_drag_argb = None;
                return true;
            }
        }

        if let Some(ft) = self.active_doc().free_transform.as_ref() {
            if ft.state.active_handle().is_some() {
                if cancelled {
                    let restore_params = {
                        let ft_mut = self.active_doc_mut().free_transform.as_mut().unwrap();
                        let prev_t = ft_mut.state.translation;
                        let prev_r = ft_mut.state.rotation;
                        let prev_sx = ft_mut.state.scale_x;
                        let prev_sy = ft_mut.state.scale_y;
                        if ft_mut.state.cancel_drag() {
                            let moved = (ft_mut.state.translation.x - prev_t.x).abs() > 1e-9
                                || (ft_mut.state.translation.y - prev_t.y).abs() > 1e-9
                                || (ft_mut.state.rotation - prev_r).abs() > 1e-9
                                || (ft_mut.state.scale_x - prev_sx).abs() > 1e-9
                                || (ft_mut.state.scale_y - prev_sy).abs() > 1e-9;
                            moved.then_some((
                                ft_mut.state.translation.x,
                                ft_mut.state.translation.y,
                                ft_mut.state.scale_x,
                                ft_mut.state.scale_y,
                                ft_mut.state.rotation.to_degrees(),
                            ))
                        } else {
                            None
                        }
                    };
                    if let Some((tx, ty, sx, sy, rot)) = restore_params {
                        let _ = self
                            .active_doc_mut()
                            .update_free_transform(tx, ty, sx, sy, rot);
                    }
                    self.active_doc_mut().mark_overlay_changed();
                    return true;
                }
                if let Some(ft_mut) = self.active_doc_mut().free_transform.as_mut() {
                    ft_mut.state.end_drag();
                }
                return true;
            }
        }
        if self.active_doc().perspective.active_handle().is_some() {
            self.active_doc_mut().perspective.pointer_up();
            if cancelled {
                if let Some(tx) = self.pending_perspective_undo.take() {
                    if let Some(doc) = self.documents.iter_mut().find(|d| d.id == tx.doc_id) {
                        doc.perspective = sanitize_perspective_guide(&tx.initial_guide);
                        doc.mark_overlay_changed();
                        doc.sync_dirty_from_revision();
                    }
                }
            } else {
                let _ = self.flush_pending_perspective_transaction();
            }
            return true;
        }
        if let Some(drag) = self.scene3d_gizmo_drag.take() {
            self.scene3d_gizmo_active_axis = None;
            self.pending_scene3d_interactive_render = None;
            crate::native_bridge::sync_scene3d_camera_dragging_flag(false);
            if cancelled {
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        s3d.params.camera = drag.initial_camera;
                        s3d.params.facial_features.head.scale_xyz = drag.initial_scale_xyz;
                    }
                }
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
            if drag.moved {
                let params_changed = self
                    .active_doc()
                    .layer_index(&drag.layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .is_some_and(|s| s.params != drag.initial_meta.params);
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                if params_changed {
                    self.active_doc_mut().push_scene3d_meta_undo(
                        drag.layer_id,
                        drag.initial_meta,
                        history_limit,
                    );
                    self.schedule_thumbnail_refresh();
                    self.maybe_refresh_scene3d_quad_view();
                }
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
            self.active_doc_mut().mark_overlay_changed();
            return false;
        }
        if let Some(drag) = self.scene3d_camera_drag.take() {
            self.pending_scene3d_interactive_render = None;
            crate::native_bridge::sync_scene3d_camera_dragging_flag(false);
            if cancelled {
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        s3d.params.camera = drag.initial_camera;
                    }
                }
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                return true;
            }
            if drag.moved {
                let camera_changed = self
                    .active_doc()
                    .layer_index(&drag.layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .is_some_and(|s| s.params.camera != drag.initial_camera);
                // 抬笔后重建完整 G-Buffer + TransformedSurfaceCache，确保抬笔后第一笔就能精准 3D 回投绘画
                self.active_doc_mut()
                    .rerender_3d_layer_full(&drag.layer_id, false);
                if camera_changed {
                    self.active_doc_mut().push_scene3d_meta_undo(
                        drag.layer_id,
                        drag.initial_meta,
                        history_limit,
                    );
                    self.schedule_thumbnail_refresh();
                    self.maybe_refresh_scene3d_quad_view();
                    return true;
                }
                return true;
            }
            return false;
        }
        let Some(mut session) = self.active_doc_mut().active_stroke.take() else {
            return false;
        };

        if session.grab_device.is_some() {
            // UP may carry a new position. Commit that one deformation exactly
            // once. Cancels, taps and round trips never enter the undo stack.
            let changed = !cancelled && self.apply_grab_sym(&session, pos);
            if !changed
                && self
                    .active_doc()
                    .has_active_3d_stroke_proxy(&session.layer_id)
            {
                self.cancel_stroke_undo_or_3d_proxy(
                    &session.layer_id,
                    session.tile_undo_active,
                    session.history_pushed,
                );
            } else {
                // Preview never writes to the real recorder. Closing an empty
                // recorder leaves the preexisting dirty flag and redo intact.
                self.finish_stroke_undo_or_3d_proxy(
                    &session.layer_id,
                    session.tile_undo_active,
                    history_limit,
                );
            }
            if changed {
                self.schedule_thumbnail_refresh();
            } else if session.last_point != session.drag_origin {
                // A tap had no preview to clear. A spurious revision here
                // makes touch hosts count it as an undoable edit.
                crate::native_bridge::bump_present_revision();
            }
            return changed || cancelled;
        }

        if let Some(rect) = session.cross_fill.as_ref().and_then(|c| c.bounds()) {
            self.active_doc_mut().mark_selection_present_dirty(rect);
        }
        if let Some(pending) = session.pending_touch_action.take() {
            if cancelled {
                self.stroke_smoother.reset();
                match pending {
                    PendingTouchAction::PerspectivePenTap { prev_preview, .. } => {
                        let doc = self.active_doc_mut();
                        doc.perspective_pen_preview = prev_preview;
                        doc.mark_overlay_changed();
                    }
                    PendingTouchAction::PolygonTap { prev_preview, .. } => {
                        let doc = self.active_doc_mut();
                        doc.selection_preview = prev_preview;
                        doc.mark_overlay_changed();
                    }
                    _ => {}
                }
                return false;
            }
            let zoom = self.active_doc().view_zoom.max(0.05);
            return match pending {
                PendingTouchAction::Bucket {
                    down_pos,
                    max_move_dist,
                } => {
                    let tap_thresh = 24.0 / zoom;
                    if max_move_dist.max(pos.distance(down_pos)) > tap_thresh {
                        return false;
                    }
                    self.execute_bucket_fill_at(down_pos, primary_color, is_erase, history_limit)
                }
                PendingTouchAction::MagicWand {
                    down_pos,
                    max_move_dist,
                    additive,
                } => {
                    let tap_thresh = 24.0 / zoom;
                    if max_move_dist.max(pos.distance(down_pos)) > tap_thresh {
                        return false;
                    }
                    self.execute_magic_wand_at(down_pos, additive, history_limit)
                }
                PendingTouchAction::PolygonTap {
                    modifiers: down_mods,
                    ..
                } => self.commit_polygon_selection_tap(
                    pos,
                    down_mods | hardware_modifiers,
                    timestamp_ms,
                    history_limit,
                ),
                PendingTouchAction::PerspectivePenTap {
                    pressure: down_p,
                    raw_pressure: down_raw_p,
                    tilt_x,
                    tilt_y,
                    ..
                } => self.execute_perspective_pen_tap(
                    pos,
                    down_p,
                    down_raw_p,
                    tilt_x,
                    tilt_y,
                    session.pressure_source,
                    params,
                    primary_color,
                    is_erase,
                    history_limit,
                ),
                PendingTouchAction::CurvePenFirstTap {
                    pressure: down_p,
                    raw_pressure: down_raw_p,
                    tilt_x,
                    tilt_y,
                } => self.execute_curve_pen_first_tap(
                    pos,
                    down_p,
                    down_raw_p,
                    tilt_x,
                    tilt_y,
                    session.pressure_source,
                    timestamp_ms,
                    params,
                    primary_color,
                    is_erase,
                    history_limit,
                ),
                PendingTouchAction::CurvePenFinishChain => {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state = CurvePenInteractiveState::default();
                    doc.curve_pen.clear();
                    doc.mark_overlay_changed();
                    self.status_notice = "已完成曲线落笔".to_string();
                    true
                }
                PendingTouchAction::TextInteriorTap {
                    down_pos,
                    shift,
                    moved,
                } => {
                    let drag_thresh = 14.0 / zoom;
                    if moved || pos.distance(down_pos) > drag_thresh {
                        return false;
                    }
                    self.apply_text_interior_tap(pos, shift, false)
                }
                PendingTouchAction::TextLayerTap {
                    down_pos,
                    hit_id,
                    is_locked,
                    moved,
                } => {
                    let drag_thresh = 14.0 / zoom;
                    if moved || pos.distance(down_pos) > drag_thresh {
                        return false;
                    }
                    self.apply_text_layer_tap(&hit_id, is_locked, pos, false)
                }
                PendingTouchAction::TextBlankTap { down_pos, moved } => {
                    let drag_thresh = 14.0 / zoom;
                    if moved || pos.distance(down_pos) > drag_thresh {
                        return false;
                    }
                    self.apply_text_blank_tap(pos, false)
                }
                PendingTouchAction::TextLayerGuard { .. } => {
                    if self
                        .active_doc()
                        .selected_layer()
                        .is_some_and(|l| l.text.is_some())
                    {
                        self.trigger_text_layer_guard(Some(pos));
                        true
                    } else {
                        false
                    }
                }
                PendingTouchAction::BrushShiftLine {
                    layer_id,
                    anchor,
                    pressure: down_p,
                    raw_pressure: down_raw_p,
                    tilt_x,
                    tilt_y,
                    is_3d_layer,
                } => self.execute_brush_shift_line(
                    tool,
                    layer_id,
                    anchor,
                    pos,
                    down_p,
                    down_raw_p,
                    tilt_x,
                    tilt_y,
                    session.pressure_source,
                    params,
                    primary_color,
                    is_erase,
                    is_3d_layer,
                    history_limit,
                ),
            };
        }

        if cancelled {
            // A short, very light stroke can have a visible wet tail before
            // its first undo tile exists. Invalidate that frame on cancel too.
            if session.pending_start_stamp
                || (session.uses_direct_input() && session.stroke_residual > 0.0)
                || self.stroke_smoother.smooth_have_tangent
                || session.streamline.is_some()
                || matches!(session.pressure_source, PressureSource::Virtual(_))
            {
                crate::native_bridge::bump_pixel_revision();
            }
            self.stroke_smoother.reset();
            if tool == CanvasTool::Eyedropper {
                if let Some(backup) = session.eyedropper_backup.take() {
                    self.prefs.primary_color = backup.primary_color;
                    self.primary_hue_deg = backup.primary_hue_deg;
                    self.prefs.brush_tools_eraser_mode = backup.eraser_mode;
                    self.recent_colors_argb = backup.recent_colors_argb;
                    self.status_notice = backup.status_notice;
                    if let Some(text_snap) = backup.text_draft_snapshot {
                        self.text_editor.undo_stack.truncate(backup.text_undo_len);
                        if self.text_tool.session_active {
                            self.apply_text_draft_snapshot(text_snap);
                            self.rebuild_active_text_preview();
                        }
                    }
                    self.save_preferences_best_effort();
                    return true;
                }
                return false;
            }
            if tool == CanvasTool::Shape {
                let doc = self.active_doc_mut();
                doc.shape_preview = None;
                doc.perspective.reset_lock();
                doc.mark_overlay_changed();
                return true;
            }
            if tool == CanvasTool::Selection {
                let is_polygon = self.selection_shape == SelectionShape::Polygon;
                let doc = self.active_doc_mut();
                if is_polygon && !doc.polygon_selection_points.is_empty() {
                    let pts = doc.polygon_selection_points.clone();
                    let additive = doc.polygon_selection_additive;
                    doc.selection_preview = Some(SelectionPreviewOverlay {
                        shape: SelectionPreviewKind::Polygon,
                        additive,
                        subtract: false,
                        fill: true,
                        start: pts[0],
                        end: *pts.last().unwrap(),
                        closed: false,
                        points: pts,
                        hover: None,
                    });
                } else {
                    doc.selection_preview = None;
                }
                doc.mark_overlay_changed();
                return true;
            }
            if matches!(tool, CanvasTool::Lasso | CanvasTool::EncloseFill) {
                let doc = self.active_doc_mut();
                doc.selection_preview = None;
                doc.mark_overlay_changed();
                return true;
            }
            if tool == CanvasTool::SelectionPen {
                self.active_doc_mut().perspective.reset_lock();
            }
            if tool == CanvasTool::CurvePen {
                let doc = self.active_doc_mut();
                doc.curve_pen_state.pending_end = None;
                doc.curve_pen_state.drag_origin = None;
                doc.curve_pen_state.drag_delta = Point2::ZERO;
                doc.curve_pen_state.control_point = None;
                doc.curve_pen_state.preview_points.clear();
                doc.curve_pen_state.placing_segment = false;
                doc.perspective.reset_lock();
                doc.mark_overlay_changed();
                return true;
            }
            if tool == CanvasTool::VectorPen {
                let doc = self.active_doc_mut();
                if let Some(backup) = session.vector_pen_backup.take() {
                    doc.vector_pen = backup;
                    doc.mark_overlay_changed();
                } else if doc.vector_pen.cancel_drag() {
                    doc.mark_overlay_changed();
                }
                return true;
            }
            if tool == CanvasTool::LayerAdjust {
                let _ = self.active_doc_mut().cancel_layer_adjust_preview();
                return true;
            }
            if tool == CanvasTool::Text {
                self.text_editor.pointer_mode = TextPointerMode::Idle;
                if let Some(initial) = self.text_editor.pointer_drag_initial_snapshot.take() {
                    self.apply_text_draft_snapshot(initial);
                    if self.text_tool.session_active {
                        self.rebuild_active_text_preview();
                    }
                }
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
            self.cancel_stroke_undo_or_3d_proxy(
                &session.layer_id,
                session.tile_undo_active,
                session.history_pushed,
            );
            return true;
        }

        match tool {
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::IntersectEraser
            | CanvasTool::SelectionPen => {
                if session.intersect_eraser_active {
                    let end_pt = self
                        .active_doc_mut()
                        .perspective
                        .snap_stroke_point(pos, Some(session.anchor_point));
                    let should_push = session.intersect_eraser_points.last().is_none_or(|last| {
                        let dx = end_pt.x as f32 - last.x;
                        let dy = end_pt.y as f32 - last.y;
                        dx * dx + dy * dy >= 0.0625
                    });
                    if should_push {
                        session.intersect_eraser_points.push(
                            misa_rin_engine::api::intersect_eraser::IntersectErasePoint {
                                x: end_pt.x as f32,
                                y: end_pt.y as f32,
                                radius: (session.base_radius as f32).max(1.0),
                            },
                        );
                    }
                    let erase_res = self.active_doc_mut().apply_intersect_eraser_stroke(
                        &session.layer_id,
                        &session.intersect_eraser_points,
                    );
                    self.stroke_smoother.reset();
                    if erase_res.modified_pixels > 0 {
                        self.finish_stroke_undo_or_3d_proxy(
                            &session.layer_id,
                            session.tile_undo_active,
                            history_limit,
                        );
                        self.schedule_thumbnail_refresh();
                    } else {
                        self.cancel_stroke_undo_or_3d_proxy(
                            &session.layer_id,
                            session.tile_undo_active,
                            session.history_pushed,
                        );
                    }
                    let doc = self.active_doc_mut();
                    doc.perspective.reset_lock();
                    doc.last_brush_anchor = Some(end_pt);
                    crate::native_bridge::bump_pixel_revision();
                    return true;
                }
                // On pointer-up, always target the true release point rather than
                // truncating 45% short through the low-pass EMA filter.
                let end_pt = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(pos, Some(session.anchor_point));

                let end_pressure = if session.pressure_source.enabled() {
                    pressure.clamp(0.0, 1.0)
                } else {
                    session.last_mapped_pressure
                };
                let end_r = if session.pressure_source.enabled() {
                    let end_info = StrokeSampleInfo {
                        pressure: end_pressure,
                        drawing_speed: session.last_drawing_speed,
                        x_tilt_deg: (session.last_tilt_x * 90.0).clamp(-60.0, 60.0),
                        y_tilt_deg: (session.last_tilt_y * 90.0).clamp(-60.0, 60.0),
                        drawing_angle_rad: session.last_drawing_angle,
                        stroke_distance_px: session.stroke_distance_px,
                        dab_index: session.dab_index,
                        fuzzy_dab: 0.5,
                        fuzzy_stroke: session.fuzzy_stroke,
                        canvas_rotation_deg: self.active_doc().view_rotation_deg,
                        ..StrokeSampleInfo::default()
                    };
                    (session.base_radius * session.brush_dynamics.eval_size(&end_info)).max(0.02)
                        as f32
                } else {
                    session.prev_control_radius.max(0.5)
                };

                let hollow = session.begin_hollow_batch(params);
                let mut stationary_tap_done = false;
                if session.pending_start_stamp {
                    if end_pt.distance(session.anchor_point) < 0.05 {
                        // A pressure-only contact can peak between the first and
                        // last event. Preserve it even without positional motion.
                        let tap_r = if end_pressure > session.last_mapped_pressure
                            || (session.start_raw_pressure <= 0.001 && end_pressure > 0.0)
                        {
                            session.last_mapped_pressure = end_pressure;
                            end_r
                        } else if session.start_raw_pressure > 0.001 {
                            session.last_radius
                        } else {
                            (session.base_radius * 0.25) as f32
                        };
                        session.pending_start_stamp = false;
                        self.stamp_initial_contact(&mut session, Some(tap_r), params);
                        stationary_tap_done = true;
                    } else {
                        // Ultra-fast flick (pointerdown -> pointerup without intermediate move):
                        // stamp the resolved start tip before drawing the single stroke segment.
                        let resolved_start_r = if session.start_raw_pressure <= 0.001 {
                            0.02f32
                        } else {
                            session.last_radius.max(0.02)
                        };
                        session.last_radius = resolved_start_r;
                        session.prev_control_radius = resolved_start_r;
                        if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                            prev.radius = resolved_start_r;
                        }
                        session.pending_start_stamp = false;
                        if resolved_start_r > 0.05 {
                            self.commit_start_stamp_for_session(
                                &mut session,
                                resolved_start_r,
                                params,
                            );
                        }
                    }
                }

                if stationary_tap_done {
                    // Single tap dot already stamped; no segment or exit tail to flush.
                } else if !self.stroke_smoother.cubic_enabled && session.streamline.is_none() {
                    // Pixel-art (`snap_to_pixel`) brush: finish straight segment and close tail.
                    if end_pt.distance(session.last_point) > 0.05 {
                        let start_pt = session.last_point;
                        let start_r = session.last_radius;
                        let seg_end_r = if session.pressure_source.enabled() {
                            end_r
                        } else {
                            start_r
                        };
                        let _ = self.draw_segment_with_residual(
                            &mut session,
                            start_pt,
                            end_pt,
                            start_r,
                            seg_end_r,
                            params,
                        );
                        session.last_point = end_pt;
                        session.last_radius = seg_end_r;
                    }
                } else {
                    let up_dt = timestamp_ms - session.last_timestamp_ms;
                    let dt_fallback = if let Some(line) = session.streamline.as_mut() {
                        if self.prefs.stroke_stabilizer_strength > 0.0001 {
                            line.steady_interval()
                        } else {
                            line.packet_interval(up_dt)
                        }
                    } else if self.stroke_smoother.last_valid_dt_ms > 0.0 {
                        self.stroke_smoother.last_valid_dt_ms.max(1.0)
                    } else {
                        16.0
                    };

                    // Flush any deferred mouse point suppressed by the stair-step gate so
                    // intermediate direction and tail endpoints are never dropped on pen-up.
                    if let Some(pending_raw) = self.stroke_smoother.pending_mouse_pos.take() {
                        let pending_pt = self
                            .active_doc_mut()
                            .perspective
                            .snap_stroke_point(pending_raw, Some(session.anchor_point));
                        let prev_pos = self
                            .stroke_smoother
                            .smooth_previous
                            .map(|s| s.pos)
                            .unwrap_or(session.last_point);
                        if pending_pt.distance(prev_pos) > 0.05
                            && end_pt.distance(pending_pt) > 0.25
                        {
                            self.stroke_smoother.effective_ts_ms += dt_fallback;
                            let sample = CubicSmoothSample {
                                pos: pending_pt,
                                radius: end_r,
                                timestamp_ms: self.stroke_smoother.effective_ts_ms,
                                pressure: session.last_mapped_pressure,
                                speed: session.last_drawing_speed,
                                tilt_x: session.last_tilt_x,
                                tilt_y: session.last_tilt_y,
                                barrel_rotation_deg: session.last_barrel_rotation_deg,
                            };
                            let _ = self.feed_stroke_sample(&mut session, sample, params);
                        }
                    }

                    // Include pressure-only contacts, even if the last move
                    // and lift share a position.
                    let previous = self.stroke_smoother.smooth_previous;
                    let moved =
                        end_pt.distance(previous.map_or(session.last_point, |p| p.pos)) > 0.05;
                    if moved
                        || (session.pressure_source.enabled()
                            && previous.is_some_and(|p| end_pressure > p.pressure))
                    {
                        self.stroke_smoother.effective_ts_ms += dt_fallback;
                        let sample = CubicSmoothSample {
                            pos: end_pt,
                            radius: end_r,
                            timestamp_ms: self.stroke_smoother.effective_ts_ms,
                            pressure: end_pressure,
                            speed: session.last_drawing_speed,
                            tilt_x: session.last_tilt_x,
                            tilt_y: session.last_tilt_y,
                            barrel_rotation_deg: session.last_barrel_rotation_deg,
                        };
                        let _ = self.feed_stroke_sample(&mut session, sample, params);
                        session.last_mapped_pressure = end_pressure;
                    }

                    // Emit the final cubic segment (`older -> prev`) on stroke completion.
                    if session.streamline.is_some() {
                        self.finish_streamline(&mut session, params);
                    } else {
                        let _ = self.finish_cubic_smoothing(&mut session, params);
                    }
                }

                if !stationary_tap_done {
                    // A final pressure increase at an unchanged position is a
                    // contact, even when spacing left no residual segment.
                    let pressed = session.pressure_source.enabled()
                        && end_pt.distance(session.last_point) < 0.05
                        && end_pressure > 0.0
                        && end_r > session.last_radius + 0.01;
                    if pressed {
                        session.last_mapped_pressure = end_pressure;
                        session.last_radius = end_r;
                    }
                    self.flush_stroke_end_stamp(&mut session, params, pressed);
                }
                self.finish_hollow_batch(&mut session, params, hollow);
                self.stroke_smoother.reset();
                self.finish_stroke_undo_or_3d_proxy(
                    &session.layer_id,
                    session.tile_undo_active,
                    history_limit,
                );
                let doc = self.active_doc_mut();
                doc.perspective.reset_lock();
                if tool != CanvasTool::SelectionPen {
                    doc.last_brush_anchor = Some(session.last_point);
                    self.schedule_thumbnail_refresh();
                }
                true
            }

            CanvasTool::CurvePen
            | CanvasTool::VectorPen
            | CanvasTool::Selection
            | CanvasTool::EncloseFill
            | CanvasTool::Lasso
            | CanvasTool::Shape
            | CanvasTool::LayerAdjust
            | CanvasTool::Text
            | CanvasTool::Eyedropper => self.pointer_up_non_freehand_tool(
                tool,
                session,
                pos,
                timestamp_ms,
                modifiers,
                params,
                primary_color,
                is_erase,
                history_limit,
                cancelled,
            ),

            CanvasTool::Hand | CanvasTool::Rotate => false,
            _ => {
                if session.uses_direct_input() {
                    // Some hosts deliver the last displacement only on lift.
                    // A duplicate lift at zero pressure must keep the visible tip.
                    if pos.distance(session.last_point) > 0.001 {
                        self.move_direct_tool(&mut session, pos, pressure, timestamp_ms);
                    }
                    self.draw_direct_tip(&mut session);
                }
                self.finish_stroke_undo_or_3d_proxy(
                    &session.layer_id,
                    session.tile_undo_active,
                    history_limit,
                );
                self.enforce_auto_history_global_budget();
                self.schedule_thumbnail_refresh();
                true
            }
        }
    }
}
