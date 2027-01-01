//! Pressure curve/tool mapping helpers and pointer-move stroke/drag/preview progression.

use super::*;

impl CoreState {
    pub(super) fn map_pressure(&self, raw: f64) -> f64 {
        apply_stylus_pressure_curve(raw, 0.0, 1.0, self.prefs.stylus_pressure_curve).unwrap_or(raw)
    }

    #[inline]
    pub(super) fn spray_smudge_params_for_pressure(base_r: f64, pressure: f64) -> (f64, f32) {
        let p = pressure.clamp(0.0, 1.0);
        let r = (base_r * (0.28 + 0.72 * p)).max(0.5);
        let opacity = (0.04 + 0.96 * p.powf(1.55)).clamp(0.0, 1.0) as f32;
        (r, opacity)
    }

    #[inline]
    pub(super) fn spray_splatter_count_for_pressure(base_count: usize, pressure: f64) -> usize {
        if base_count == 0 {
            return 0;
        }
        let p = pressure.clamp(0.0, 1.0);
        ((base_count as f64) * (0.18 + 0.82 * p))
            .round()
            .clamp(1.0, base_count as f64) as usize
    }

    #[inline]
    pub(super) fn spray_splatter_opacity_scale(pressure: f64) -> f64 {
        let p = pressure.clamp(0.0, 1.0);
        (0.18 + 0.82 * p.powf(1.25)).clamp(0.05, 1.0)
    }

    #[inline]
    pub(super) fn smudge_params_for_pressure(
        base_r: f64,
        base_strength: f64,
        pressure: f64,
    ) -> (f64, f64) {
        let p = pressure.clamp(0.0, 1.0);
        let r = (base_r * (0.30 + 0.70 * p)).max(2.0);
        let strength = (base_strength * (0.04 + 0.96 * p.powf(1.6))).clamp(0.0, 1.0);
        (r, strength)
    }

    #[inline]
    pub(super) fn liquify_params_for_pressure(
        &self,
        base_r: f64,
        options: LiquifyOptions,
        pressure: f64,
    ) -> (f64, f64) {
        let p = pressure.clamp(0.0, 1.0);
        let radius = if options.size_pressure {
            base_r * (0.30 + 0.70 * p)
        } else {
            base_r
        };
        let gain = if options.strength_pressure {
            0.04 + 0.96 * p.powf(1.5)
        } else {
            1.0
        };
        (
            radius.max(2.0),
            (self.prefs.liquify_strength * gain).clamp(0.0, 1.0),
        )
    }

    /// Distance-adaptive smoothing for non-Pen pressure tools (Spray, Smudge, Liquify).
    /// Returns `(prev_pressure, curr_pressure)` for smooth per-segment interpolation.
    pub(super) fn smooth_pressure_for_tool(
        session: &mut crate::document::ActiveStrokeSession,
        pos: Point2,
        pressure: f64,
        dt_ms: f64,
    ) -> (f64, f64) {
        if !session.pressure_source.enabled() {
            session.last_mapped_pressure = 1.0;
            return (1.0, 1.0);
        }
        let cur_p = pressure.clamp(0.0, 1.0);
        let prev_p = session
            .smoothed_stylus_pressure
            .unwrap_or(session.last_mapped_pressure.clamp(0.0, 1.0));
        let filtered_p = if let Some(prev) = session.smoothed_stylus_pressure {
            let step_dist = session.last_point.distance(pos).max(0.0);
            let drop = (prev - cur_p).max(0.0);
            let shock = ((drop - 0.10) / 0.28).clamp(0.0, 1.0);
            let lambda = 2.0 + (24.0 - 2.0) * shock;
            let alpha_dist = if step_dist > 0.05 {
                1.0 - (-step_dist / lambda).exp()
            } else {
                1.0 - (-dt_ms.max(1.0) / 6.0).exp()
            };
            let max_alpha = 0.96 - 0.36 * shock;
            let alpha = alpha_dist.clamp(0.25, max_alpha);
            (prev + (cur_p - prev) * alpha).clamp(0.0, 1.0)
        } else {
            cur_p
        };
        session.smoothed_stylus_pressure = Some(filtered_p);
        session.last_mapped_pressure = filtered_p;
        (prev_p, filtered_p)
    }

    pub(super) fn apply_virtual_contact(
        &mut self,
        tool: CanvasTool,
        sample: misa_rin_creative::virtual_pressure::Contact,
        params: BrushDrawParams,
    ) -> bool {
        self.pointer_move_impl(
            tool,
            sample.position,
            self.map_pressure(sample.pressure),
            sample.pressure,
            0.0,
            0.0,
            0.0,
            None,
            0,
            sample.timestamp_ms,
            params,
            self.prefs.primary_color,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pointer_move_impl(
        &mut self,
        tool: CanvasTool,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        promoted_start: Option<f64>,
        modifiers: u32,
        timestamp_ms: f64,
        params: BrushDrawParams,
        primary_color: u32,
    ) -> bool {
        // Active Plan B interactive locked-region bucket plaid drag preview.
        if self.bucket_drag_session.is_some() {
            return self.update_bucket_drag_at(pos, modifiers);
        }

        // Active Color Range live canvas eyedropper drag.
        if let Some(drag_mode) = self
            .active_doc()
            .color_range
            .as_ref()
            .and_then(|cr| cr.active_drag_mode.clone())
        {
            if !matches!(tool, CanvasTool::Hand | CanvasTool::Rotate) {
                return self
                    .active_doc_mut()
                    .color_range_sample_at(pos, drag_mode, true);
            }
        }

        // Active free transform handle drag.
        // End Color Range eyedropper drag.
        if let Some(cr) = self.active_doc_mut().color_range.as_mut() {
            if cr.active_drag_mode.take().is_some() {
                cr.last_drag_argb = None;
                return true;
            }
        }

        if let Some(ft) = self.active_doc().free_transform.as_ref() {
            if ft.state.active_handle().is_some() {
                let shift = (modifiers & MOD_SHIFT) != 0;
                let (tx, ty, sx, sy, rot) = {
                    let ft_mut = self.active_doc_mut().free_transform.as_mut().unwrap();
                    ft_mut.state.update_drag(pos, shift);
                    (
                        ft_mut.state.translation.x,
                        ft_mut.state.translation.y,
                        ft_mut.state.scale_x,
                        ft_mut.state.scale_y,
                        ft_mut.state.rotation.to_degrees(),
                    )
                };
                let _ = self
                    .active_doc_mut()
                    .update_free_transform(tx, ty, sx, sy, rot);
                return true;
            }
        }

        // Active perspective VP drag.
        if self.active_doc().perspective.active_handle().is_some() {
            self.active_doc_mut().perspective.pointer_move(pos);
            self.active_doc_mut().mark_overlay_changed();
            return true;
        }

        // Active 3D layer Gizmo axis drag (non-uniform scale / single-axis rotate / translate).
        if let Some(mut drag) = self.scene3d_gizmo_drag.take() {
            let total_dx = pos.x - drag.start_pos.x;
            let total_dy = pos.y - drag.start_pos.y;
            let step_dx = pos.x - drag.last_pos.x;
            let step_dy = pos.y - drag.last_pos.y;
            drag.last_pos = pos;
            let mut changed = false;
            if step_dx.abs() > 1e-4 || step_dy.abs() > 1e-4 {
                let view_zoom = self.active_doc().view_zoom.clamp(0.05, 16.0);
                let proj_total =
                    (total_dx * drag.axis_dir_2d[0] + total_dy * drag.axis_dir_2d[1]) * view_zoom;
                let axis_idx = match drag.axis {
                    'x' => 0,
                    'y' => 1,
                    _ => 2,
                };
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        match drag.mode {
                            misa_rin_creative::Scene3dGizmoMode::Scale => {
                                let factor = (1.0 + proj_total * 0.005).clamp(0.4, 2.2) as f32;
                                let next_s =
                                    (drag.initial_scale_xyz[axis_idx] * factor).clamp(0.4, 2.2);
                                s3d.params.facial_features.head.scale_xyz[axis_idx] = next_s;
                            }
                            misa_rin_creative::Scene3dGizmoMode::Rotate => {
                                let delta_deg = (proj_total * 0.35) as f32;
                                match drag.axis {
                                    'x' => {
                                        s3d.params.camera.pitch_deg =
                                            (drag.initial_camera.pitch_deg - delta_deg)
                                                .clamp(-84.0, 84.0);
                                    }
                                    'y' => {
                                        let mut yaw = drag.initial_camera.yaw_deg + delta_deg;
                                        while yaw > 180.0 {
                                            yaw -= 360.0;
                                        }
                                        while yaw < -180.0 {
                                            yaw += 360.0;
                                        }
                                        s3d.params.camera.yaw_deg = yaw;
                                    }
                                    _ => {
                                        s3d.params.camera.roll_deg =
                                            drag.initial_camera.roll_deg + delta_deg;
                                    }
                                }
                            }
                            misa_rin_creative::Scene3dGizmoMode::Translate => match drag.axis {
                                'x' => {
                                    s3d.params.camera.pan_x =
                                        drag.initial_camera.pan_x + total_dx as f32;
                                }
                                'y' => {
                                    s3d.params.camera.pan_y =
                                        drag.initial_camera.pan_y + total_dy as f32;
                                }
                                _ => {
                                    let factor = (1.0 - proj_total * 0.004).clamp(0.4, 2.5) as f32;
                                    s3d.params.camera.distance =
                                        (drag.initial_camera.distance * factor).clamp(0.45, 20.0);
                                }
                            },
                            misa_rin_creative::Scene3dGizmoMode::None => {}
                        }
                        drag.moved = true;
                        changed = true;
                    }
                }
                if changed {
                    let doc_id = self.active_doc().id.clone();
                    self.pending_scene3d_interactive_render = Some((doc_id, drag.layer_id.clone()));
                    let doc = self.active_doc_mut();
                    doc.pixel_revision = doc.pixel_revision.saturating_add(1);
                    doc.mark_overlay_changed();
                    crate::native_bridge::bump_pixel_revision();
                }
            }
            self.scene3d_gizmo_drag = Some(drag);
            return changed;
        }

        // Active 3D layer camera orbit / pan / zoom drag.
        if let Some(mut drag) = self.scene3d_camera_drag.take() {
            let ddx = pos.x - drag.last_pos.x;
            let ddy = pos.y - drag.last_pos.y;
            drag.last_pos = pos;
            let mut changed = false;
            if ddx.abs() > 1e-4 || ddy.abs() > 1e-4 {
                let view_zoom = self.active_doc().view_zoom.clamp(0.05, 16.0) as f32;
                let screen_dx = (ddx as f32) * view_zoom;
                let screen_dy = (ddy as f32) * view_zoom;
                if let Some(idx) = self.active_doc().layer_index(&drag.layer_id) {
                    if let Some(s3d) = self.active_doc_mut().layers[idx].scene_3d.as_deref_mut() {
                        if (modifiers & MOD_SHIFT) != 0 {
                            s3d.params.camera.pan_x += ddx as f32;
                            s3d.params.camera.pan_y += ddy as f32;
                        } else if (modifiers & MOD_ALT) != 0 {
                            let factor = (1.0 + screen_dy * 0.005).clamp(0.5, 2.0);
                            s3d.params.camera.distance =
                                (s3d.params.camera.distance * factor).clamp(0.45, 20.0);
                        } else {
                            let mut yaw = s3d.params.camera.yaw_deg - screen_dx * 0.22;
                            while yaw > 180.0 {
                                yaw -= 360.0;
                            }
                            while yaw < -180.0 {
                                yaw += 360.0;
                            }
                            s3d.params.camera.yaw_deg = yaw;
                            s3d.params.camera.pitch_deg =
                                (s3d.params.camera.pitch_deg - screen_dy * 0.22).clamp(-84.0, 84.0);
                        }
                        drag.moved = true;
                        changed = true;
                    }
                }
                if changed {
                    let doc_id = self.active_doc().id.clone();
                    self.pending_scene3d_interactive_render = Some((doc_id, drag.layer_id.clone()));
                    // 仅推进 pixel_revision 唤醒渲染线程在下一 VSync 合并渲染最新相机视角，
                    // 彻底解耦 UI 线程输入与 3D 软光栅，消除队列积压与松手延迟。
                    let doc = self.active_doc_mut();
                    doc.pixel_revision = doc.pixel_revision.saturating_add(1);
                    crate::native_bridge::bump_pixel_revision();
                }
            }
            self.scene3d_camera_drag = Some(drag);
            return changed;
        }

        // PerspectivePen alignment preview updates even without an active_stroke session.
        if tool == CanvasTool::PerspectivePen {
            if let Some(anchor) = self
                .active_doc()
                .perspective_pen_preview
                .as_ref()
                .map(|p| p.anchor)
            {
                let snap = self.active_doc().perspective.preview_snap(anchor, pos);
                let (snapped, valid) = match snap {
                    Some(res) => (res.snapped, res.within_tolerance),
                    None => (pos, false),
                };
                let doc = self.active_doc_mut();
                doc.perspective_pen_preview = Some(PerspectivePenPreview {
                    anchor,
                    target: pos,
                    snapped,
                    valid,
                });
                doc.mark_overlay_changed();
                return true;
            }
            return false;
        }

        // Polygon selection rubber-band preview updates during move as well as hover.
        if tool == CanvasTool::Selection
            && self.selection_shape == SelectionShape::Polygon
            && !self.active_doc().polygon_selection_points.is_empty()
        {
            let pts = self.active_doc().polygon_selection_points.clone();
            let additive = self.active_doc().polygon_selection_additive;
            let mut preview_pts = pts.clone();
            preview_pts.push(pos);
            let doc = self.active_doc_mut();
            doc.selection_preview = Some(SelectionPreviewOverlay {
                shape: SelectionPreviewKind::Polygon,
                additive,
                subtract: false,
                fill: true,
                start: pts[0],
                end: pos,
                closed: false,
                points: preview_pts,
                hover: Some(pos),
            });
            doc.mark_overlay_changed();
            return true;
        }

        let Some(mut session) = self.active_doc_mut().active_stroke.take() else {
            return false;
        };

        if let Some(pending) = session.pending_touch_action.as_mut() {
            let drag_thresh = 14.0 / self.active_doc().view_zoom.max(0.05);
            match pending {
                PendingTouchAction::Bucket {
                    down_pos,
                    max_move_dist,
                }
                | PendingTouchAction::MagicWand {
                    down_pos,
                    max_move_dist,
                    ..
                } => {
                    *max_move_dist = max_move_dist.max(pos.distance(*down_pos));
                }
                PendingTouchAction::TextInteriorTap {
                    down_pos, moved, ..
                }
                | PendingTouchAction::TextLayerTap {
                    down_pos, moved, ..
                }
                | PendingTouchAction::TextBlankTap { down_pos, moved } => {
                    if pos.distance(*down_pos) > drag_thresh {
                        *moved = true;
                    }
                }
                PendingTouchAction::PolygonTap { .. }
                | PendingTouchAction::PerspectivePenTap { .. }
                | PendingTouchAction::CurvePenFirstTap { .. }
                | PendingTouchAction::CurvePenFinishChain
                | PendingTouchAction::TextLayerGuard { .. }
                | PendingTouchAction::BrushShiftLine { .. } => {}
            }
            session.last_point = pos;
            self.active_doc_mut().active_stroke = Some(session);
            return false;
        }

        let changed = match tool {
            CanvasTool::Hand => {
                // Anchored residual projected to screen space via zoom & view rotation:
                // converges in 1 frame with zero (-1/z)^k positive feedback explosion.
                let doc = self.active_doc_mut();
                let dcx = pos.x - session.drag_origin.x;
                let dcy = pos.y - session.drag_origin.y;
                if dcx.is_finite() && dcy.is_finite() {
                    let z = doc.view_zoom.clamp(0.05, 64.0);
                    let (sin_r, cos_r) = doc.view_rotation_deg.to_radians().sin_cos();
                    let sx = (dcx * cos_r - dcy * sin_r) * z;
                    let sy = (dcx * sin_r + dcy * cos_r) * z;
                    if sx.is_finite() && sy.is_finite() {
                        doc.view_pan_x = (doc.view_pan_x + sx).clamp(-1e6, 1e6);
                        doc.view_pan_y = (doc.view_pan_y + sy).clamp(-1e6, 1e6);
                        doc.view_user_adjusted = true;
                    }
                }
                true
            }
            CanvasTool::Rotate => {
                // Anchored angle around canvas center: zero rotation feedback explosion.
                let doc = self.active_doc_mut();
                let center = Point2::new(doc.width as f64 * 0.5, doc.height as f64 * 0.5);
                if pos.distance(center) >= 4.0 {
                    let cur_angle = (pos.y - center.y).atan2(pos.x - center.x);
                    if let Some(anchor_angle) = session.rotate_anchor_angle {
                        let mut delta_rad = cur_angle - anchor_angle;
                        while delta_rad > std::f64::consts::PI {
                            delta_rad -= std::f64::consts::TAU;
                        }
                        while delta_rad <= -std::f64::consts::PI {
                            delta_rad += std::f64::consts::TAU;
                        }
                        if delta_rad.is_finite() {
                            let mut deg =
                                (doc.view_rotation_deg + delta_rad.to_degrees()).rem_euclid(360.0);
                            if deg > 180.0 {
                                deg -= 360.0;
                            }
                            doc.view_rotation_deg = deg;
                            doc.view_user_adjusted = true;
                        }
                    } else {
                        session.rotate_anchor_angle = Some(cur_angle);
                    }
                }
                true
            }
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::IntersectEraser
            | CanvasTool::SelectionPen => {
                if session.intersect_eraser_active {
                    let target = self
                        .active_doc_mut()
                        .perspective
                        .snap_stroke_point(pos, Some(session.anchor_point));
                    let should_push = session.intersect_eraser_points.last().is_none_or(|last| {
                        let dx = target.x as f32 - last.x;
                        let dy = target.y as f32 - last.y;
                        dx * dx + dy * dy >= 0.25
                    });
                    if should_push {
                        session.intersect_eraser_points.push(
                            misa_rin_engine::api::intersect_eraser::IntersectErasePoint {
                                x: target.x as f32,
                                y: target.y as f32,
                                radius: (session.base_radius as f32).max(1.0),
                            },
                        );
                        session.last_point = target;
                        crate::native_bridge::bump_pixel_revision();
                    }
                    self.active_doc_mut().active_stroke = Some(session);
                    return should_push;
                }
                // Dynamic stylus promotion: if pointerdown fell back to `DEVICE_MOUSE` (e.g.
                // Wayland/AppKit missed initial proximity) and pointermove now delivers real
                // stylus pressure, upgrade the active stroke cleanly instead of staying locked
                // at constant full-width mouse radius.
                if let Some(start_raw) = promoted_start
                    && !session.has_curve_control
                {
                    self.stroke_smoother.is_mouse = false;
                    self.stroke_smoother.pending_mouse_pos = None;
                    self.stroke_smoother.disable_mouse_filter();
                    let init_p = self.map_pressure(start_raw);
                    if let Some(first) = self
                        .actions
                        .stroke_capture
                        .as_mut()
                        .and_then(|capture| capture.points.first_mut())
                    {
                        first.pressure = start_raw;
                    }
                    session.smoothed_stylus_pressure = Some(init_p);
                    session
                        .stabilizer
                        .start_with_pressure(session.anchor_point, init_p);
                    if session.tile_undo_active {
                        if let Some((tx0, ty0, tx1, ty1)) =
                            self.active_doc_mut().restore_tile_undo_in_place()
                        {
                            if tx0 < tx1 && ty0 < ty1 {
                                if tool == CanvasTool::SelectionPen {
                                    self.active_doc_mut()
                                        .sync_selection_brush((tx0, ty0, tx1, ty1));
                                } else {
                                    self.active_doc_mut().mark_layer_changed_rect(
                                        &session.layer_id,
                                        tx0,
                                        ty0,
                                        tx1,
                                        ty1,
                                        true,
                                    );
                                }
                            }
                        }
                        let upgrade_info = StrokeSampleInfo {
                            pressure: init_p,
                            drawing_speed: session.last_drawing_speed,
                            x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
                            y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
                            barrel_rotation_deg,
                            canvas_rotation_deg: self.active_doc().view_rotation_deg,
                            ..StrokeSampleInfo::default()
                        };
                        let upgraded_r = (session.base_radius
                            * session.brush_dynamics.eval_size(&upgrade_info))
                        .max(0.02) as f32;
                        session.last_radius = upgraded_r;
                        session.prev_control_radius = upgraded_r;
                        session.last_mapped_pressure = init_p;
                        session.start_raw_pressure = start_raw;
                        session.pending_start_stamp = true;
                        session.stroke_residual = 0.0;
                        if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                            prev.pressure = init_p;
                            prev.tilt_x = tilt_x;
                            prev.tilt_y = tilt_y;
                            prev.barrel_rotation_deg = barrel_rotation_deg;
                            prev.radius = upgraded_r;
                        }
                    }
                }

                // Spatial stair-step suppression for raw mouse input at zoom >= 1:1 when
                // stabilizer == 0 and brush is NOT snap_to_pixel (eliminates Windows 150% DPI
                // 0.67px 90-degree stairs). At zoom < 1:1, the per-sample low-pass filter below
                // takes over instead.
                let use_mouse_stair_filter = !self.stroke_smoother.mouse_filter_enabled
                    && session.streamline.is_none()
                    && self.stroke_smoother.cubic_enabled
                    && self.stroke_smoother.is_mouse
                    && self.prefs.stroke_stabilizer_strength <= 0.0001;
                if use_mouse_stair_filter {
                    let zoom = self.active_doc().view_zoom.clamp(0.05, 64.0);
                    let min_step = (1.5 / zoom).max(0.35);
                    if let Some(last_raw) = self.stroke_smoother.last_accepted_raw_pos
                        && pos.distance(last_raw) < min_step
                    {
                        self.stroke_smoother.pending_mouse_pos = Some(pos);
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    self.stroke_smoother.last_accepted_raw_pos = Some(pos);
                    self.stroke_smoother.pending_mouse_pos = None;
                }

                let filtered_pos = if self.stroke_smoother.mouse_filter_enabled
                    && self.prefs.stroke_stabilizer_strength <= 0.0001
                    && session.streamline.is_none()
                {
                    self.stroke_smoother.filter_mouse_position(pos)
                } else {
                    pos
                };

                let (stabilized, stab_pressure) = if session.pending_start_stamp
                    && filtered_pos.distance(session.anchor_point) < 0.05
                {
                    // Preserve live stationary pressure ramps without smoothing against
                    // a zero-pressure pointerdown placeholder.
                    (filtered_pos, pressure.clamp(0.0, 1.0))
                } else {
                    if session.pending_start_stamp
                        && (session.start_raw_pressure <= 0.001
                            || ((session.start_raw_pressure - 0.5).abs() < 0.015
                                && raw_pressure > 0.001
                                && raw_pressure < 0.48))
                    {
                        // Seed initial stabilizer pressure from the first real pressure sample
                        // rather than dragging a bogus 0.0 / 0.5 pointerdown placeholder.
                        session
                            .stabilizer
                            .start_with_pressure(session.anchor_point, pressure.clamp(0.0, 1.0));
                    }
                    session.stabilizer.filter_with_pressure_and_raw_strength(
                        filtered_pos,
                        pressure,
                        self.prefs.stroke_stabilizer_strength,
                    )
                };
                // Global perspective ruler snapping when perspective guide is active.
                let target = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(stabilized, Some(session.anchor_point));
                let raw_dt = timestamp_ms - session.last_timestamp_ms;
                let advanced = raw_dt.is_finite() && raw_dt > 0.05;
                if advanced {
                    session.last_timestamp_ms = timestamp_ms;
                }
                let dt = if let Some(line) = session.streamline.as_mut() {
                    line.packet_interval(raw_dt)
                } else if advanced {
                    let clamped = raw_dt.clamp(1.0, 140.0);
                    let prev_valid = self.stroke_smoother.last_valid_dt_ms;
                    self.stroke_smoother.last_valid_dt_ms = if prev_valid > 0.0 {
                        prev_valid * 0.7 + clamped * 0.3
                    } else {
                        clamped
                    };
                    clamped
                } else if self.stroke_smoother.last_valid_dt_ms > 0.0 {
                    self.stroke_smoother.last_valid_dt_ms.max(1.0)
                } else {
                    16.0
                };
                self.stroke_smoother.effective_ts_ms += dt;
                let sample_ts = self.stroke_smoother.effective_ts_ms;

                let view_zoom = self.active_doc().view_zoom;
                let canvas_rot = self.active_doc().view_rotation_deg;
                let cur_speed = session.speed_smoother.next_speed(
                    target.x * view_zoom,
                    target.y * view_zoom,
                    sample_ts,
                );
                let move_dx = target.x - session.prev_control_point.x;
                let move_dy = target.y - session.prev_control_point.y;
                let cur_angle = if move_dx * move_dx + move_dy * move_dy > 1e-6 {
                    move_dy.atan2(move_dx)
                } else {
                    session.last_drawing_angle
                };

                let (target_r, sample_pressure) = if session.pressure_source.enabled() {
                    let effective_p = if self.prefs.stroke_stabilizer_strength > 0.0001 {
                        // Stabilizer already smoothed position & pressure in lockstep.
                        session.smoothed_stylus_pressure = Some(stab_pressure);
                        stab_pressure
                    } else {
                        // Distance- & gradient-adaptive hardware pressure filter (distance-domain
                        // smoothing): stays ultra-responsive for normal continuous pressure curves while
                        // unfolding abrupt single-frame pressure cliffs (e.g. rapid flick / nib-switch
                        // rat-tail drops from 0.55 -> 0.02 in one 60Hz frame) into a smooth natural taper.
                        let cur_p = pressure.clamp(0.0, 1.0);
                        let filtered_p = if let Some(prev_p) = session.smoothed_stylus_pressure {
                            if session.pending_start_stamp
                                && (session.start_raw_pressure <= 0.001
                                    || ((session.start_raw_pressure - 0.5).abs() < 0.015
                                        && raw_pressure > 0.001
                                        && raw_pressure < 0.48))
                            {
                                // Seed directly from first real pressure sample rather than
                                // dragging a bogus 0.0 / 0.5 pointerdown placeholder.
                                cur_p
                            } else {
                                let step_dist =
                                    session.prev_control_point.distance(target).max(0.0);
                                // Engage shock unfolding only on abrupt single-frame descending cliff
                                // drops (e.g. rapid flick / nib-switch rat-tail drops) so rising
                                // pressure and delicate light-pressure handwriting stay crisp.
                                let drop = (prev_p - cur_p).max(0.0);
                                let shock = ((drop - 0.08) / 0.25).clamp(0.0, 1.0);
                                let shock_lambda = (session.base_radius * 2.4).clamp(20.0, 76.0);
                                let lambda = 2.5 + (shock_lambda - 2.5) * shock;
                                let alpha_dist = if step_dist > 0.05 {
                                    1.0 - (-step_dist / lambda).exp()
                                } else {
                                    1.0 - (-dt / 5.0).exp()
                                };
                                // Prevent single-frame cliff drops from slamming straight to the floor
                                // and dragging a long thin rat-tail across subsequent sparse frames.
                                let max_alpha = 0.98 - 0.42 * shock;
                                let alpha = alpha_dist.clamp(0.22, max_alpha);
                                (prev_p + (cur_p - prev_p) * alpha).clamp(0.0, 1.0)
                            }
                        } else {
                            cur_p
                        };
                        session.smoothed_stylus_pressure = Some(filtered_p);
                        filtered_p
                    };
                    let info = StrokeSampleInfo {
                        pressure: effective_p.clamp(0.0, 1.0),
                        drawing_speed: cur_speed,
                        x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
                        y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
                        drawing_angle_rad: cur_angle,
                        barrel_rotation_deg,
                        stroke_distance_px: session.stroke_distance_px,
                        dab_index: session.dab_index,
                        fuzzy_dab: 0.5,
                        fuzzy_stroke: session.fuzzy_stroke,
                        canvas_rotation_deg: canvas_rot,
                        ..StrokeSampleInfo::default()
                    };
                    let size_mult = session.brush_dynamics.eval_size(&info);
                    (
                        (session.base_radius * size_mult).max(0.02) as f32,
                        effective_p.clamp(0.0, 1.0),
                    )
                } else {
                    (session.base_radius.max(0.5) as f32, 1.0)
                };
                session.last_tilt_x = tilt_x;
                session.last_tilt_y = tilt_y;
                session.last_barrel_rotation_deg = barrel_rotation_deg;
                session.last_mapped_pressure = sample_pressure;
                session.last_drawing_speed = cur_speed;
                session.last_drawing_angle = cur_angle;

                // Resolve deferred stylus start dab once real movement / pressure arrives.
                if session.pending_start_stamp {
                    let dist_from_start = session.anchor_point.distance(target);
                    let start_was_half = (session.start_raw_pressure - 0.5).abs() < 0.015;
                    let is_w3c_placeholder_half =
                        start_was_half && raw_pressure > 0.001 && raw_pressure < 0.48;
                    let still_placeholder_half = start_was_half
                        && (raw_pressure - 0.5).abs() < 0.015
                        && dist_from_start < 4.0;
                    if dist_from_start < 0.05 || still_placeholder_half {
                        let contact_changed = raw_pressure > 0.001
                            && (raw_pressure > session.start_raw_pressure
                                || is_w3c_placeholder_half);
                        if contact_changed {
                            session.start_raw_pressure = raw_pressure;
                            if !self.active_doc().in_brush_preview()
                                && self.stroke_point_may_touch_canvas(
                                    &session,
                                    params,
                                    session.last_point,
                                    target_r.max(session.last_radius),
                                    0.0,
                                )
                            {
                                crate::native_bridge::bump_pixel_revision();
                            }
                            session.smoothed_stylus_pressure = Some(pressure.clamp(0.0, 1.0));
                            session.stabilizer.start_with_pressure(
                                session.anchor_point,
                                pressure.clamp(0.0, 1.0),
                            );
                            session.last_radius = target_r;
                            session.prev_control_radius = target_r;
                            if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                                prev.radius = target_r;
                                if session.streamline.is_some() {
                                    prev.pressure = sample_pressure;
                                }
                            }
                        }
                        self.active_doc_mut().active_stroke = Some(session);
                        return contact_changed;
                    }

                    let resolved_start_r = if session.start_raw_pressure <= 0.001 {
                        0.02f32
                    } else if is_w3c_placeholder_half {
                        (target_r * 0.5).max(0.02)
                    } else {
                        session.last_radius.max(0.02)
                    };
                    session.last_radius = resolved_start_r;
                    session.prev_control_radius = resolved_start_r;
                    if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                        prev.radius = resolved_start_r;
                        prev.pressure = if session.start_raw_pressure <= 0.001 {
                            0.0
                        } else if is_w3c_placeholder_half {
                            (sample_pressure * 0.5).clamp(0.0, 1.0)
                        } else if session.streamline.is_some() {
                            prev.pressure
                        } else {
                            sample_pressure
                        };
                        prev.speed = cur_speed;
                        prev.tilt_x = tilt_x;
                        prev.tilt_y = tilt_y;
                        prev.barrel_rotation_deg = barrel_rotation_deg;
                    }
                    session.pending_start_stamp = false;
                    if resolved_start_r > 0.05 {
                        self.commit_start_stamp_for_session(&mut session, resolved_start_r, params);
                    }
                }

                if !self.stroke_smoother.cubic_enabled && session.streamline.is_none() {
                    // Pixel-art (`snap_to_pixel`) brush: keep exact pixel grid with residual spacing,
                    // without cubic smoothing or subpixel blurring.
                    if target.distance(session.last_point) < 0.05 {
                        false
                    } else {
                        let start_pt = session.last_point;
                        let start_r = session.last_radius;
                        let ok = self.draw_segment_with_residual(
                            &mut session,
                            start_pt,
                            target,
                            start_r,
                            target_r,
                            params,
                        );
                        session.last_point = target;
                        session.last_radius = target_r;
                        session.prev_control_point = target;
                        session.prev_control_radius = target_r;
                        session.has_curve_control = true;
                        ok
                    }
                } else {
                    session.prev_control_point = target;
                    session.prev_control_radius = target_r;
                    let current = CubicSmoothSample {
                        pos: target,
                        radius: target_r,
                        timestamp_ms: sample_ts,
                        pressure: sample_pressure,
                        speed: cur_speed,
                        tilt_x,
                        tilt_y,
                        barrel_rotation_deg,
                    };
                    self.feed_stroke_sample(&mut session, current, params)
                }
            }
            CanvasTool::CurvePen => {
                if self.active_doc().curve_pen_state.placing_segment {
                    let anchor = self.active_doc().curve_pen_state.anchor;
                    let drag_origin = self.active_doc().curve_pen_state.drag_origin;
                    let pending_end = self.active_doc().curve_pen_state.pending_end;
                    if let (Some(start), Some(origin), Some(end)) =
                        (anchor, drag_origin, pending_end)
                    {
                        let snapped = self
                            .active_doc_mut()
                            .perspective
                            .snap_stroke_point(pos, Some(start));
                        let drag_delta = snapped.sub(origin);
                        let ctrl =
                            CurvePenPath::compute_quadratic_control_point(start, end, drag_delta);
                        let bounds = CanvasBounds::new(
                            self.active_doc().width as f64,
                            self.active_doc().height as f64,
                        );
                        let sampled = CurvePenPath::sample_quadratic_segment(
                            start,
                            ctrl,
                            end,
                            2.5,
                            Some(bounds),
                        );
                        let preview_points: Vec<Point2> =
                            sampled.iter().map(|s| s.position).collect();
                        let doc = self.active_doc_mut();
                        doc.curve_pen_state.drag_delta = drag_delta;
                        doc.curve_pen_state.control_point = Some(ctrl);
                        doc.curve_pen_state.preview_points = preview_points;
                        doc.mark_overlay_changed();
                        session.last_point = snapped;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            CanvasTool::VectorPen => {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let changed = self
                    .active_doc_mut()
                    .vector_pen
                    .pointer_move(pos, zoom, modifiers);
                if changed {
                    self.active_doc_mut().mark_overlay_changed();
                }
                session.last_point = pos;
                changed
            }
            CanvasTool::Grab if session.grab_device.is_some() => {
                // Coalesce input naturally. The presenter computes one warp for
                // the latest endpoint, even when several packets arrive per frame.
                if pos.is_finite() && pos != session.last_point {
                    session.last_point = pos;
                    crate::native_bridge::bump_present_revision();
                    true
                } else {
                    false
                }
            }
            CanvasTool::Spray | CanvasTool::Scatter | CanvasTool::Smudge | CanvasTool::Liquify => {
                self.move_direct_tool(&mut session, pos, pressure, timestamp_ms)
            }
            CanvasTool::Selection => {
                // Only update `selection_preview` during drag; commit to `selection_mask` on pointer_up.
                let shift = (modifiers & MOD_SHIFT) != 0;
                let end = if shift
                    && matches!(
                        self.selection_shape,
                        SelectionShape::Rectangle | SelectionShape::Ellipse
                    ) {
                    Self::constrain_square(session.drag_origin, pos)
                } else {
                    pos
                };
                let shape = self.selection_shape.clone();
                let pts = Self::build_selection_preview_points(&shape, session.drag_origin, end);
                let doc = self.active_doc_mut();
                doc.selection_preview = Some(SelectionPreviewOverlay {
                    shape: SelectionPreviewKind::from(shape),
                    additive: session.selection_additive_drag,
                    subtract: false,
                    fill: true,
                    start: session.drag_origin,
                    end,
                    closed: true,
                    points: pts,
                    hover: None,
                });
                doc.mark_overlay_changed();
                session.last_point = end;
                true
            }
            CanvasTool::Lasso | CanvasTool::EncloseFill => {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let min_step = (1.5 / zoom).clamp(0.5, 2.5);
                // Keep the sampled centre line, including reversals in narrow cells.
                let min_step_sq = if session.cross_fill.is_some() {
                    f64::EPSILON
                } else {
                    min_step * min_step
                };
                let fill = tool == CanvasTool::Lasso && self.prefs.lasso_mask_enabled;
                let doc = self.active_doc_mut();
                let mut changed = false;
                if let Some(ref mut sp) = doc.selection_preview
                    && sp.shape == SelectionPreviewKind::Lasso
                {
                    let should_push = sp.points.last().is_none_or(|last| {
                        let dx = pos.x - last.x;
                        let dy = pos.y - last.y;
                        dx * dx + dy * dy >= min_step_sq
                    });
                    if should_push {
                        sp.points.push(pos);
                        sp.start.x = sp.start.x.min(pos.x);
                        sp.start.y = sp.start.y.min(pos.y);
                        sp.end.x = sp.end.x.max(pos.x);
                        sp.end.y = sp.end.y.max(pos.y);
                        changed = true;
                    }
                } else {
                    let p0 = session.drag_origin;
                    doc.selection_preview = Some(SelectionPreviewOverlay {
                        shape: SelectionPreviewKind::Lasso,
                        additive: session.selection_additive_drag,
                        subtract: session.selection_subtract_drag,
                        fill,
                        start: Point2::new(p0.x.min(pos.x), p0.y.min(pos.y)),
                        end: Point2::new(p0.x.max(pos.x), p0.y.max(pos.y)),
                        closed: false,
                        points: vec![p0, pos],
                        hover: None,
                    });
                    changed = true;
                }
                if changed {
                    if let Some(cross) = &mut session.cross_fill
                        && let Some(rect) = cross
                            .extend([session.last_point.x, session.last_point.y], [pos.x, pos.y])
                    {
                        doc.mark_selection_present_dirty(rect);
                    }
                    doc.mark_overlay_changed();
                    session.last_point = pos;
                }
                changed
            }
            CanvasTool::LayerAdjust => {
                let dx = (pos.x - session.drag_origin.x).round() as i32;
                let dy = (pos.y - session.drag_origin.y).round() as i32;
                if dx == session.layer_drag_dx && dy == session.layer_drag_dy {
                    session.last_point = pos;
                    false
                } else {
                    session.layer_drag_dx = dx;
                    session.layer_drag_dy = dy;
                    session.last_point = pos;
                    self.active_doc_mut().update_layer_adjust_preview(dx, dy)
                }
            }
            CanvasTool::Shape => {
                let variant = self.shape_variant.clone();
                let creative_v = Self::shape_variant_to_creative(&variant);
                let shift = (modifiers & MOD_SHIFT) != 0;
                let from_center = self.prefs.shape_tool_origin == ShapeOriginPreference::Center;
                let mut end = if shift {
                    ShapeGenerator::apply_shift_constraint(session.drag_origin, pos, creative_v)
                } else {
                    pos
                };
                end = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(end, Some(session.drag_origin));
                let start =
                    ShapeGenerator::resolve_start_point(session.drag_origin, end, from_center);
                let pts = ShapeGenerator::build_stroke_points(start, end, creative_v, false);
                let filled = self.prefs.shape_tool_fill_enabled;
                let width = self.prefs.pen_stroke_width;
                let doc = self.active_doc_mut();
                doc.shape_preview = Some(ShapePreviewOverlay {
                    variant,
                    filled,
                    start,
                    end,
                    stroke_width: width,
                    color_argb: primary_color,
                    points: pts,
                });
                doc.mark_overlay_changed();
                session.last_point = end;
                true
            }
            CanvasTool::Text => {
                if !self.text_tool.session_active {
                    return false;
                }
                let zoom = self.active_doc().view_zoom.max(0.05);
                let shift = (modifiers & MOD_SHIFT) != 0;
                match self.text_editor.pointer_mode {
                    TextPointerMode::Moving {
                        start_pointer,
                        start_origin,
                        ..
                    } => {
                        let new_ox = start_origin.x + (pos.x - start_pointer.x);
                        let new_oy = start_origin.y + (pos.y - start_pointer.y);
                        if (new_ox - self.text_tool.origin_x).abs() > 0.1
                            || (new_oy - self.text_tool.origin_y).abs() > 0.1
                        {
                            self.text_tool.origin_x = new_ox;
                            self.text_tool.origin_y = new_oy;
                            self.text_editor.pointer_mode = TextPointerMode::Moving {
                                start_pointer,
                                start_origin,
                                moved: true,
                            };
                            session.text_drag_moved = true;
                            session.last_point = pos;
                            let drag_dx = (new_ox - start_origin.x).round() as i32;
                            let drag_dy = (new_oy - start_origin.y).round() as i32;
                            let doc = self.active_doc_mut();
                            let _ = doc.offset_active_text_preview(drag_dx, drag_dy);
                            doc.mark_overlay_changed();
                            true
                        } else {
                            false
                        }
                    }
                    TextPointerMode::Selecting => {
                        let (dx, dy) = self.active_text_drag_offset();
                        if let Some(geom) = self.text_editor.geometry.as_ref() {
                            let raw_off =
                                geom.hit_test_canvas(pos.x as f32 - dx, pos.y as f32 - dy);
                            let offset =
                                TextEditorState::clamp_char_boundary(&self.text_tool.text, raw_off);
                            if offset != self.text_editor.cursor_byte {
                                self.text_editor.cursor_byte = offset;
                                self.text_editor.preferred_axis = None;
                                self.text_editor.bump_caret_rev();
                                session.last_point = pos;
                                self.active_doc_mut().mark_overlay_changed();
                                return true;
                            }
                        }
                        false
                    }
                    TextPointerMode::CreatingBox { start, is_box, .. } => {
                        let threshold = 8.0 / zoom;
                        let now_box = is_box || start.distance(pos) > threshold;
                        self.text_editor.pointer_mode = TextPointerMode::CreatingBox {
                            start,
                            current: pos,
                            is_box: now_box,
                        };
                        session.last_point = pos;
                        if now_box {
                            self.active_doc_mut().mark_overlay_changed();
                            true
                        } else {
                            false
                        }
                    }
                    TextPointerMode::Rotating {
                        center,
                        start_angle_rad,
                        start_rotation_deg,
                    } => {
                        let angle = (pos.y - center[1]).atan2(pos.x - center[0]);
                        let delta_deg = (angle - start_angle_rad).to_degrees();
                        let mut deg = start_rotation_deg + delta_deg;
                        if shift {
                            deg = (deg / 15.0).round() * 15.0;
                        }
                        deg = normalize_rotation_deg(deg);
                        if (deg - self.text_tool.rotation_deg).abs() > 1e-3 {
                            self.text_tool.rotation_deg = deg;
                            session.last_point = pos;
                            self.rebuild_active_text_preview();
                            true
                        } else {
                            false
                        }
                    }
                    TextPointerMode::Resizing {
                        handle,
                        start_origin,
                        start_box_w,
                        start_box_h,
                        start_font_size,
                        start_rotation_deg,
                        start_is_box_mode,
                        start_box_width_opt,
                        start_box_height_opt,
                        anchor_canvas,
                        scale_font,
                        ..
                    } => {
                        // Inverse-rotate pointer into the starting box's local coordinate frame.
                        let lcx = start_box_w * 0.5;
                        let lcy = start_box_h * 0.5;
                        let rx = pos.x - (start_origin.x + lcx);
                        let ry = pos.y - (start_origin.y + lcy);
                        let (sin, cos) = start_rotation_deg.to_radians().sin_cos();
                        let px = lcx + rx * cos + ry * sin;
                        let py = lcy - rx * sin + ry * cos;

                        let min_dim = self.text_tool.font_size.clamp(6.0, 1000.0).max(12.0);
                        let new_w = match handle {
                            TextHandleKind::NorthWest
                            | TextHandleKind::West
                            | TextHandleKind::SouthWest => (start_box_w - px).max(min_dim),
                            TextHandleKind::NorthEast
                            | TextHandleKind::East
                            | TextHandleKind::SouthEast => px.max(min_dim),
                            _ => start_box_w,
                        };
                        let new_h = match handle {
                            TextHandleKind::NorthWest
                            | TextHandleKind::North
                            | TextHandleKind::NorthEast => (start_box_h - py).max(min_dim),
                            TextHandleKind::SouthWest
                            | TextHandleKind::South
                            | TextHandleKind::SouthEast => py.max(min_dim),
                            _ => start_box_h,
                        };

                        if scale_font {
                            let sx = new_w / start_box_w.max(1.0);
                            let sy = new_h / start_box_h.max(1.0);
                            let raw_scale = ((sx + sy) * 0.5).max(0.05);
                            let new_fs = (start_font_size * raw_scale).clamp(6.0, 1000.0);
                            let actual_scale = new_fs / start_font_size.max(1.0);
                            self.text_tool.font_size = new_fs;
                            if start_is_box_mode {
                                self.text_tool.is_box_mode = true;
                                self.text_tool.box_width =
                                    start_box_width_opt.map(|w| (w * actual_scale).max(16.0));
                                self.text_tool.box_height =
                                    start_box_height_opt.map(|h| (h * actual_scale).max(16.0));
                            }
                        } else {
                            self.text_tool.is_box_mode = true;
                            match handle {
                                TextHandleKind::East | TextHandleKind::West => {
                                    self.text_tool.box_width = Some(new_w.max(min_dim));
                                    self.text_tool.box_height = start_box_height_opt;
                                }
                                TextHandleKind::North | TextHandleKind::South => {
                                    self.text_tool.box_height = Some(new_h.max(min_dim));
                                    self.text_tool.box_width = start_box_width_opt;
                                }
                                _ => {
                                    self.text_tool.box_width = Some(new_w.max(min_dim));
                                    self.text_tool.box_height = Some(new_h.max(min_dim));
                                }
                            }
                        }

                        // Compute exact post-reflow box dimensions, then solve origin so opposite anchor stays pinned.
                        let td_probe = self.current_display_text_data();
                        let probe_geom =
                            LiveDocument::layout_text_geometry(&mut self.text_engine, &td_probe);
                        let actual_w = (probe_geom.box_width as f64).max(1.0);
                        let actual_h = (probe_geom.box_height as f64).max(1.0);
                        let new_anchor_local = resize_anchor_local(handle, actual_w, actual_h);
                        let (new_ox, new_oy) = solve_origin_for_fixed_anchor(
                            actual_w,
                            actual_h,
                            start_rotation_deg,
                            new_anchor_local[0],
                            new_anchor_local[1],
                            anchor_canvas,
                        );
                        self.text_tool.origin_x = new_ox;
                        self.text_tool.origin_y = new_oy;
                        session.last_point = pos;
                        self.rebuild_active_text_preview();
                        true
                    }
                    TextPointerMode::Idle => false,
                }
            }
            CanvasTool::Eyedropper => {
                session.last_point = pos;
                self.sample_eyedropper_at(pos)
            }
            _ => false,
        };

        self.active_doc_mut().active_stroke = Some(session);
        changed
    }
}
