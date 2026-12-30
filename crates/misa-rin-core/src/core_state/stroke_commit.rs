//! Hollow stroke rendering, residual segment/cubic Bezier stamp commits, and stroke end flush.

use super::*;

impl CoreState {

    pub(super) fn render_session_hollow(
        &mut self,
        session: &ActiveStrokeSession,
        params: BrushDrawParams,
        restore: bool,
    ) -> bool {
        session.defer_hollow
            || self.render_hollow_stroke_points_sym(
                &session.layer_id,
                &session.hollow_stamp_points,
                session.stroke_color_argb,
                params,
                session.custom_mask.as_ref(),
                restore,
                session.brush_assets(),
            )
    }

    pub(super) fn finish_hollow_batch(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
        start: Option<usize>,
    ) {
        let Some(start) = start else { return };
        session.defer_hollow = false;
        if session.hollow_stamp_points.len() > start {
            self.render_session_hollow(session, params, start != 0);
        }
    }

    pub(super) fn commit_start_stamp_for_session(
        &mut self,
        session: &mut ActiveStrokeSession,
        radius: f32,
        params: BrushDrawParams,
    ) {
        let r = if session.pressure_source.enabled() {
            radius.max(0.02)
        } else {
            radius.max(0.25)
        };
        if params.is_hollow_active(session.is_erase) {
            session.hollow_stamp_points.push(StampPoint {
                x: session.anchor_point.x as f32,
                y: session.anchor_point.y as f32,
                radius: r,
                alpha: 1.0,
                rot_sin: 0.0,
                rot_cos: 1.0,
            });
            self.render_session_hollow(session, params, false);
        } else if !params.snap_to_pixel {
            let canvas_rot = self.active_doc().view_rotation_deg;
            let (dab, dab_col) = make_brush_dab_for_session(
                session,
                session.anchor_point.x as f32,
                session.anchor_point.y as f32,
                r * 2.0,
                session.last_mapped_pressure,
                session.last_drawing_speed,
                session.last_tilt_x,
                session.last_tilt_y,
                session.last_barrel_rotation_deg,
                session.last_drawing_angle,
                canvas_rot,
                params,
                session.stroke_color_argb,
            );
            let single_col = dab_col.map(|c| [c]);
            let mut smudge_state = std::mem::take(&mut session.smudge_state);
            self.draw_brush_dabs_sym(
                &session.layer_id,
                &[dab],
                single_col.as_ref().map(|a| a.as_slice()),
                session.stroke_color_argb,
                params,
                session.is_erase,
                session.custom_mask.as_ref(),
                session.brush_assets(),
                Some(&mut smudge_state),
            );
            session.smudge_state = smudge_state;
        } else {
            self.draw_brush_stamp_sym(
                &session.layer_id,
                session.anchor_point.x as f32,
                session.anchor_point.y as f32,
                r,
                session.stroke_color_argb,
                params,
                session.is_erase,
                session.custom_mask.as_ref(),
                session.seed,
                session.brush_assets(),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_segment_with_residual(
        &mut self,
        session: &mut ActiveStrokeSession,
        p0: Point2,
        p1: Point2,
        r0: f32,
        r1: f32,
        params: BrushDrawParams,
    ) -> bool {
        let dist = p0.distance(p1);
        if !dist.is_finite() || dist <= 1.0e-4 {
            return false;
        }
        let subdivs = if (r0 - r1).abs() > 1.0 && dist > 2.0 {
            4usize
        } else {
            1usize
        };
        let min_r = if session.pressure_source.enabled() {
            0.02
        } else {
            0.25
        };
        let record_ink = params.scatter == 0. && !session.brush_dynamics.scatter.enabled;
        if !params.is_hollow_active(session.is_erase) && !params.snap_to_pixel {
            if record_ink {
                let sym = self.symmetry.clone();
                self.active_doc_mut().record_ink_segment(
                    &session.layer_id,
                    p0,
                    p1,
                    r0,
                    r1,
                    Some(&sym),
                );
            }
            let canvas_rot = self.active_doc().view_rotation_deg;
            session.scratch_dabs.clear();
            session.scratch_colors.clear();
            let mut residual = session.stroke_residual as f32;
            let mut cur_pt = p0;
            let mut cur_r = r0.max(min_r);
            for step_idx in 1..=subdivs {
                let t = step_idx as f64 / subdivs as f64;
                let next_pt = p0.lerp(p1, t);
                let next_r = (r0 + (r1 - r0) * t as f32).max(min_r);
                sample_brush_dabs_along_chord(
                    session,
                    cur_pt.x as f32,
                    cur_pt.y as f32,
                    next_pt.x as f32,
                    next_pt.y as f32,
                    cur_r,
                    next_r,
                    session.last_mapped_pressure,
                    session.last_mapped_pressure,
                    session.last_drawing_speed,
                    session.last_drawing_speed,
                    session.last_tilt_x,
                    session.last_tilt_x,
                    session.last_tilt_y,
                    session.last_tilt_y,
                    session.last_barrel_rotation_deg,
                    session.last_barrel_rotation_deg,
                    canvas_rot,
                    params,
                    session.stroke_color_argb,
                    &mut residual,
                );
                cur_pt = next_pt;
                cur_r = next_r;
            }
            session.stroke_residual = residual as f64;
            return self.draw_sampled_dabs(session, params);
        }
        session.scratch_stamp_points.clear();
        let cm_dims = session.custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
        let mut residual = session.stroke_residual as f32;
        let mut cur_pt = p0;
        let mut cur_r = r0;
        for step_idx in 1..=subdivs {
            let t = step_idx as f64 / subdivs as f64;
            let next_pt = p0.lerp(p1, t);
            let next_r = (r0 + (r1 - r0) * t as f32).max(min_r);
            if record_ink {
                // Keep the exact sub-chords used for large pressure changes,
                // before the pixel pen snaps the generated samples.
                let sym = self.symmetry.clone();
                self.active_doc_mut().record_ink_segment(
                    &session.layer_id,
                    cur_pt,
                    next_pt,
                    cur_r,
                    next_r,
                    Some(&sym),
                );
            }
            session.seed = session.seed.wrapping_add(1);
            cpu_brush_sample_segment_points_with_residual(
                &mut session.scratch_stamp_points,
                cur_pt.x as f32,
                cur_pt.y as f32,
                next_pt.x as f32,
                next_pt.y as f32,
                cur_r,
                next_r,
                params.shape,
                false,
                params.random_rotation,
                params.smooth_rotation,
                session.seed,
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                cm_dims,
                &mut residual,
            );
            cur_pt = next_pt;
            cur_r = next_r;
        }
        session.stroke_residual = residual as f64;
        if session.scratch_stamp_points.is_empty() {
            return false;
        }
        self.commit_or_append_stroke_stamps(session, params)
    }

    pub(super) fn commit_or_append_stroke_stamps(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
    ) -> bool {
        if params.is_hollow_active(session.is_erase) {
            session
                .hollow_stamp_points
                .extend_from_slice(&session.scratch_stamp_points);
            self.render_session_hollow(session, params, true)
        } else {
            self.draw_brush_points_sym(
                &session.layer_id,
                &session.scratch_stamp_points,
                session.stroke_color_argb,
                params,
                session.is_erase,
                session.custom_mask.as_ref(),
                session.brush_assets(),
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_cubic_bezier_with_residual(
        &mut self,
        session: &mut ActiveStrokeSession,
        p0: CubicSmoothSample,
        p1: CubicSmoothSample,
        tangent1: Point2,
        tangent2: Point2,
        r_slope0: f32,
        r_slope1: f32,
        params: BrushDrawParams,
    ) -> bool {
        let (c1, c2) = bezier_controls_from_tangents(p0.pos, p1.pos, tangent1, tangent2);
        self.draw_cubic_controls(session, p0, p1, c1, c2, Some((r_slope0, r_slope1)), params)
    }

    pub(super) fn draw_cubic_controls(
        &mut self,
        session: &mut ActiveStrokeSession,
        p0: CubicSmoothSample,
        p1: CubicSmoothSample,
        c1: Point2,
        c2: Point2,
        radius_slopes: Option<(f32, f32)>,
        params: BrushDrawParams,
    ) -> bool {
        let length = cubic_bezier_length_approx(p0.pos, c1, c2, p1.pos);
        if !length.is_finite() || length <= 1.0e-4 {
            return false;
        }
        let max_r = p0.radius.abs().max(p1.radius.abs()).max(0.5);
        let approx_step = directional_spacing(
            max_r * 2.0,
            max_r * 2.0 * params.ratio,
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
        // Always tessellate the cubic Bezier into smooth sub-chords (min 4) and walk
        // exact arc-length spacing with `session.stroke_residual` (never degenerates to `steps = 1`).
        let chord_target = (approx_step * 0.5).clamp(0.5, 2.0) as f64;
        let subdivs = ((length / chord_target).ceil() as usize).clamp(4, 64);

        let seg_len_f32 = length as f32;
        let linear_slope = (p1.radius - p0.radius) / seg_len_f32;
        let (r_slope0, r_slope1) = radius_slopes.unwrap_or((linear_slope, linear_slope));
        let (m0, m1) =
            clamp_monotone_hermite_slopes(p0.radius, p1.radius, seg_len_f32, r_slope0, r_slope1);
        if params.scatter == 0. && !session.brush_dynamics.scatter.enabled {
            let sym = self.symmetry.clone();
            self.active_doc_mut().record_ink_curve(
                &session.layer_id,
                [p0.pos, c1, c2, p1.pos],
                [p0.radius, p1.radius],
                [m0 * seg_len_f32, m1 * seg_len_f32],
                Some(&sym),
            );
        }
        let min_r = if session.pressure_source.enabled() {
            0.02
        } else {
            0.25
        };

        if !params.is_hollow_active(session.is_erase) && !params.snap_to_pixel {
            let canvas_rot = self.active_doc().view_rotation_deg;
            session.scratch_dabs.clear();
            session.scratch_colors.clear();
            let mut residual = session.stroke_residual as f32;
            let mut cur_pt = p0.pos;
            let mut cur_r = p0.radius.max(min_r);
            let mut prev_t = 0.0f64;
            for i in 1..=subdivs {
                let t = i as f64 / subdivs as f64;
                let next_pt = cubic_bezier_point(p0.pos, c1, c2, p1.pos, t);
                let next_r =
                    eval_cubic_hermite_radius(p0.radius, p1.radius, m0, m1, seg_len_f32, t as f32)
                        .max(min_r);
                let pr0 = p0.pressure + (p1.pressure - p0.pressure) * prev_t;
                let pr1 = p0.pressure + (p1.pressure - p0.pressure) * t;
                let sp0 = p0.speed + (p1.speed - p0.speed) * prev_t;
                let sp1 = p0.speed + (p1.speed - p0.speed) * t;
                let tx0 = p0.tilt_x + (p1.tilt_x - p0.tilt_x) * prev_t;
                let tx1 = p0.tilt_x + (p1.tilt_x - p0.tilt_x) * t;
                let ty0 = p0.tilt_y + (p1.tilt_y - p0.tilt_y) * prev_t;
                let ty1 = p0.tilt_y + (p1.tilt_y - p0.tilt_y) * t;
                let br0 = p0.barrel_rotation_deg
                    + (p1.barrel_rotation_deg - p0.barrel_rotation_deg) * prev_t;
                let br1 =
                    p0.barrel_rotation_deg + (p1.barrel_rotation_deg - p0.barrel_rotation_deg) * t;
                sample_brush_dabs_along_chord(
                    session,
                    cur_pt.x as f32,
                    cur_pt.y as f32,
                    next_pt.x as f32,
                    next_pt.y as f32,
                    cur_r,
                    next_r,
                    pr0,
                    pr1,
                    sp0,
                    sp1,
                    tx0,
                    tx1,
                    ty0,
                    ty1,
                    br0,
                    br1,
                    canvas_rot,
                    params,
                    session.stroke_color_argb,
                    &mut residual,
                );
                cur_pt = next_pt;
                cur_r = next_r;
                prev_t = t;
            }
            session.stroke_residual = residual as f64;
            return self.draw_sampled_dabs(session, params);
        }

        session.scratch_stamp_points.clear();
        let cm_dims = session.custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
        let mut residual = session.stroke_residual as f32;
        let mut cur_pt = p0.pos;
        let mut cur_r = p0.radius.max(min_r);
        for i in 1..=subdivs {
            let t = i as f64 / subdivs as f64;
            let next_pt = cubic_bezier_point(p0.pos, c1, c2, p1.pos, t);
            let next_r =
                eval_cubic_hermite_radius(p0.radius, p1.radius, m0, m1, seg_len_f32, t as f32)
                    .max(min_r);
            session.seed = session.seed.wrapping_add(1);
            cpu_brush_sample_segment_points_with_residual(
                &mut session.scratch_stamp_points,
                cur_pt.x as f32,
                cur_pt.y as f32,
                next_pt.x as f32,
                next_pt.y as f32,
                cur_r,
                next_r,
                params.shape,
                false,
                params.random_rotation,
                params.smooth_rotation,
                session.seed,
                params.rotation_jitter,
                params.spacing,
                params.scatter,
                params.snap_to_pixel,
                cm_dims,
                &mut residual,
            );
            cur_pt = next_pt;
            cur_r = next_r;
        }
        session.stroke_residual = residual as f64;
        if session.scratch_stamp_points.is_empty() {
            return false;
        }
        self.commit_or_append_stroke_stamps(session, params)
    }

    /// Conservative check whether any point in `samples` (expanded by brush radius, feather,
    /// scatter, and caller margin such as Bezier control bulge or streamline prediction) can
    /// intersect the active document canvas `[0, w) × [0, h)`.
    pub(super) fn stroke_samples_may_touch_canvas(
        &self,
        session: &ActiveStrokeSession,
        params: BrushDrawParams,
        samples: &[CubicSmoothSample],
        extra_margin: f64,
    ) -> bool {
        let doc = self.active_doc();
        if doc.width == 0 || doc.height == 0 {
            return false;
        }
        // Symmetry can mirror an off-canvas stroke back inside the canvas.
        if self.symmetry.enabled && self.symmetry.mode != SymmetryMode::Off {
            return true;
        }
        let w = doc.width as f64;
        let h = doc.height as f64;
        let scatter_mult = if session.brush_dynamics.scatter.enabled {
            (params.scatter.max(1.0) as f64) * 2.0
        } else {
            (params.scatter.max(0.0) as f64) * 2.0
        };
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut max_r = session.last_radius.max(0.5) as f64;
        let mut any_finite = false;
        for s in samples {
            if !s.pos.is_finite() {
                continue;
            }
            any_finite = true;
            min_x = min_x.min(s.pos.x);
            min_y = min_y.min(s.pos.y);
            max_x = max_x.max(s.pos.x);
            max_y = max_y.max(s.pos.y);
            if s.radius.is_finite() {
                max_r = max_r.max(s.radius as f64);
            }
        }
        if !any_finite {
            return false;
        }
        let pad = max_r * (2.0 + scatter_mult) + 6.0 + extra_margin.max(0.0);
        max_x + pad >= 0.0 && max_y + pad >= 0.0 && min_x - pad < w && min_y - pad < h
    }

    pub(super) fn stroke_point_may_touch_canvas(
        &self,
        session: &ActiveStrokeSession,
        params: BrushDrawParams,
        pos: Point2,
        radius: f32,
        extra_margin: f64,
    ) -> bool {
        let sample = CubicSmoothSample {
            pos,
            radius,
            timestamp_ms: 0.0,
            pressure: 0.0,
            speed: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            barrel_rotation_deg: 0.0,
        };
        self.stroke_samples_may_touch_canvas(session, params, &[sample], extra_margin)
    }

    pub(super) fn feed_stroke_sample(
        &mut self,
        session: &mut ActiveStrokeSession,
        current: CubicSmoothSample,
        params: BrushDrawParams,
    ) -> bool {
        // A pressure increase at rest changes the endpoint of the buffered
        // span. Do not insert a second knot at the same position.
        if session.pressure_source.enabled()
            && let Some(last) = self.stroke_smoother.smooth_previous.as_mut()
            && current.pos.distance(last.pos) <= 0.05
        {
            if current.pressure > last.pressure {
                last.pressure = current.pressure;
                last.radius = current.radius;
                let updated = *last;
                if let Some(line) = session.streamline.as_mut() {
                    line.update_contact(updated);
                }
                if !self.active_doc().in_brush_preview() {
                    let may_touch = if let Some(line) = session.streamline.as_ref() {
                        line.may_touch_canvas(self, session, params)
                    } else if let Some(older) = self.stroke_smoother.smooth_older {
                        self.stroke_samples_may_touch_canvas(
                            session,
                            params,
                            &[older, updated],
                            older.pos.distance(updated.pos) / 3.0,
                        )
                    } else {
                        self.stroke_samples_may_touch_canvas(session, params, &[updated], 0.0)
                    };
                    if may_touch {
                        crate::native_bridge::bump_pixel_revision();
                    }
                }
                return true;
            }
            return false;
        }
        if session.streamline.is_some() {
            self.feed_streamline(session, current, params);
            return true;
        }
        let Some(prev) = self.stroke_smoother.smooth_previous else {
            self.stroke_smoother.smooth_previous = Some(current);
            return false;
        };
        if current.pos.distance(prev.pos) < 0.05 {
            return false;
        }
        if !self.stroke_smoother.smooth_have_tangent {
            self.stroke_smoother.smooth_prev_tangent = cubic_tangent_between(prev, current);
            let h0 = prev.pos.distance(current.pos) as f32;
            self.stroke_smoother.smooth_prev_r_slope = if h0 > 1.0e-4 {
                (current.radius - prev.radius) / h0
            } else {
                0.0
            };
            self.stroke_smoother.smooth_have_tangent = true;
            self.stroke_smoother.smooth_older = Some(prev);
            self.stroke_smoother.smooth_previous = Some(current);
            session.has_curve_control = true;
            if !self.active_doc().in_brush_preview()
                && self.stroke_samples_may_touch_canvas(
                    session,
                    params,
                    &[prev, current],
                    (h0 as f64) / 3.0,
                )
            {
                crate::native_bridge::bump_pixel_revision();
            }
            return true;
        }
        let Some(older) = self.stroke_smoother.smooth_older else {
            self.stroke_smoother.smooth_previous = Some(current);
            return false;
        };
        let prev_tangent = self.stroke_smoother.smooth_prev_tangent;
        let new_tangent = cubic_tangent_between(older, current);
        let h0 = older.pos.distance(prev.pos) as f32;
        let h1 = prev.pos.distance(current.pos) as f32;
        let prev_r_slope = self.stroke_smoother.smooth_prev_r_slope;
        let new_r_slope = pchip_radius_slope(older.radius, prev.radius, current.radius, h0, h1);
        let ok = if cubic_tangent_is_zero(new_tangent) || cubic_tangent_is_zero(prev_tangent) {
            self.draw_segment_with_residual(
                session,
                older.pos,
                prev.pos,
                older.radius,
                prev.radius,
                params,
            )
        } else {
            self.draw_cubic_bezier_with_residual(
                session,
                older,
                prev,
                prev_tangent,
                new_tangent,
                prev_r_slope,
                new_r_slope,
                params,
            )
        };
        session.last_point = prev.pos;
        session.last_radius = prev.radius;
        self.stroke_smoother.smooth_prev_tangent = new_tangent;
        self.stroke_smoother.smooth_prev_r_slope = new_r_slope;
        self.stroke_smoother.smooth_older = Some(prev);
        self.stroke_smoother.smooth_previous = Some(current);
        // The committed span can be shorter than the remaining dab spacing.
        // The pending cubic still has a new endpoint for this frame.
        if !ok
            && !self.active_doc().in_brush_preview()
            && self.stroke_samples_may_touch_canvas(
                session,
                params,
                &[older, prev, current],
                (h0.max(h1) as f64) / 3.0,
            )
        {
            crate::native_bridge::bump_pixel_revision();
        }
        true
    }

    pub(super) fn finish_cubic_smoothing(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
    ) -> bool {
        if !self.stroke_smoother.smooth_have_tangent {
            return false;
        }
        let (Some(older), Some(prev)) = (
            self.stroke_smoother.smooth_older,
            self.stroke_smoother.smooth_previous,
        ) else {
            return false;
        };
        let prev_tangent = self.stroke_smoother.smooth_prev_tangent;
        let new_tangent = cubic_tangent_between(older, prev);
        let h0 = older.pos.distance(prev.pos) as f32;
        let prev_r_slope = self.stroke_smoother.smooth_prev_r_slope;
        let end_r_slope = if h0 > 1.0e-4 {
            (prev.radius - older.radius) / h0
        } else {
            0.0
        };
        let ok = if cubic_tangent_is_zero(new_tangent) || cubic_tangent_is_zero(prev_tangent) {
            self.draw_segment_with_residual(
                session,
                older.pos,
                prev.pos,
                older.radius,
                prev.radius,
                params,
            )
        } else {
            self.draw_cubic_bezier_with_residual(
                session,
                older,
                prev,
                prev_tangent,
                new_tangent,
                prev_r_slope,
                end_r_slope,
                params,
            )
        };
        session.last_point = prev.pos;
        session.last_radius = prev.radius;
        self.stroke_smoother.smooth_have_tangent = false;
        ok
    }

    pub(super) fn flush_stroke_end_stamp(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
        force: bool,
    ) {
        let min_r = if session.pressure_source.enabled() {
            0.02
        } else {
            0.5
        };
        let r = session.last_radius.abs().max(min_r);
        let step = directional_spacing(
            r * 2.0,
            r * 2.0 * params.ratio,
            params.use_auto_spacing,
            params.auto_spacing_coeff,
            params.spacing,
            params.isotropic_spacing,
            1.0,
            1.0,
            0.0,
            0.0,
            1.0,
        ) as f64;
        let close_thresh = (step * 0.25).min(0.5);
        if force || session.stroke_residual >= close_thresh {
            session.seed = session.seed.wrapping_add(1);
            if params.is_hollow_active(session.is_erase) {
                session.hollow_stamp_points.push(StampPoint {
                    x: session.last_point.x as f32,
                    y: session.last_point.y as f32,
                    radius: r,
                    alpha: 1.0,
                    rot_sin: 0.0,
                    rot_cos: 1.0,
                });
                self.render_session_hollow(session, params, true);
            } else if !params.snap_to_pixel {
                let canvas_rot = self.active_doc().view_rotation_deg;
                let (dab, dab_col) = make_brush_dab_for_session(
                    session,
                    session.last_point.x as f32,
                    session.last_point.y as f32,
                    r * 2.0,
                    session.last_mapped_pressure,
                    session.last_drawing_speed,
                    session.last_tilt_x,
                    session.last_tilt_y,
                    session.last_barrel_rotation_deg,
                    session.last_drawing_angle,
                    canvas_rot,
                    params,
                    session.stroke_color_argb,
                );
                let single_col = dab_col.map(|c| [c]);
                let mut smudge_state = std::mem::take(&mut session.smudge_state);
                self.draw_brush_dabs_sym(
                    &session.layer_id,
                    &[dab],
                    single_col.as_ref().map(|a| a.as_slice()),
                    session.stroke_color_argb,
                    params,
                    session.is_erase,
                    session.custom_mask.as_ref(),
                    session.brush_assets(),
                    Some(&mut smudge_state),
                );
                session.smudge_state = smudge_state;
            } else {
                if params.scatter == 0. && !session.brush_dynamics.scatter.enabled {
                    let sym = self.symmetry.clone();
                    // A terminal stamp is conditional on the actual residual
                    // at lift. Keep it even if it snapped to a duplicate pixel.
                    self.active_doc_mut().record_ink_segment(
                        &session.layer_id,
                        session.last_point,
                        session.last_point,
                        r,
                        r,
                        Some(&sym),
                    );
                }
                self.draw_brush_stamp_sym(
                    &session.layer_id,
                    session.last_point.x as f32,
                    session.last_point.y as f32,
                    r,
                    session.stroke_color_argb,
                    params,
                    session.is_erase,
                    session.custom_mask.as_ref(),
                    session.seed,
                    session.brush_assets(),
                );
            }
            session.stroke_residual = 0.0;
        }
    }

}
