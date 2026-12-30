//! Brush/spray/scatter/smudge/grab/liquify stroke stamping, shape stroke rendering, and symmetry helpers.

use super::*;

impl CoreState {

    pub(super) fn sample_eyedropper_at(&mut self, pos: Point2) -> bool {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return false;
        }
        let x = pos.x.floor() as i32;
        let y = pos.y.floor() as i32;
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

    pub(super) fn constrain_square(start: Point2, current: Point2) -> Point2 {
        let dx = current.x - start.x;
        let dy = current.y - start.y;
        let side = dx.abs().max(dy.abs());
        if side <= 0.0 {
            return current;
        }
        let sx = if dx >= 0.0 { side } else { -side };
        let sy = if dy >= 0.0 { side } else { -side };
        Point2::new(start.x + sx, start.y + sy)
    }

    pub(super) fn build_selection_preview_points(
        shape: &SelectionShape,
        start: Point2,
        end: Point2,
    ) -> Vec<Point2> {
        let left = start.x.min(end.x);
        let right = start.x.max(end.x);
        let top = start.y.min(end.y);
        let bottom = start.y.max(end.y);
        match shape {
            SelectionShape::Rectangle => vec![
                Point2::new(left, top),
                Point2::new(right, top),
                Point2::new(right, bottom),
                Point2::new(left, bottom),
                Point2::new(left, top),
            ],
            SelectionShape::Ellipse => {
                let cx = (left + right) * 0.5;
                let cy = (top + bottom) * 0.5;
                let rx = (right - left) * 0.5;
                let ry = (bottom - top) * 0.5;
                let segs = 64usize;
                let mut pts = Vec::with_capacity(segs + 1);
                for i in 0..=segs {
                    let t = (i as f64 / segs as f64) * std::f64::consts::TAU;
                    pts.push(Point2::new(cx + rx * t.cos(), cy + ry * t.sin()));
                }
                pts
            }
            SelectionShape::Polygon => vec![start, end],
        }
    }

    pub(super) fn shape_variant_to_creative(v: &ShapeVariant) -> ShapeToolVariant {
        match v {
            ShapeVariant::Rectangle => ShapeToolVariant::Rectangle,
            ShapeVariant::Ellipse => ShapeToolVariant::Ellipse,
            ShapeVariant::Triangle => ShapeToolVariant::Triangle,
            ShapeVariant::Line => ShapeToolVariant::Line,
        }
    }

    pub(super) fn build_new_stroke_session(
        &mut self,
        layer_id: String,
        is_erase: bool,
        start_pt: Point2,
        start_r: f32,
        base_radius: f64,
        timestamp_ms: f64,
        pressure_source: PressureSource,
        primary_color: u32,
        custom_mask: Option<(u32, u32, Vec<u8>)>,
        pre_stroke_pixels: Option<std::sync::Arc<Vec<u32>>>,
        layer_drag_backup: Option<std::sync::Arc<Vec<u32>>>,
        overflow_backup: Option<LayerOverflowBuffer>,
        history_pushed: bool,
    ) -> ActiveStrokeSession {
        let mut stabilizer = StrokeStabilizer::new();
        stabilizer.start(start_pt);
        let spray_engine = SplatterSprayEngine::new(
            default_spray_settings(self.prefs.spray_stroke_width),
            (timestamp_ms.to_bits() ^ 0x517C_C1B7_2722_0A95).max(1),
        );
        let brush_dynamics = self.effective_brush_preset().build_dynamics();
        let fuzzy_stroke = pixel_rand01(
            (timestamp_ms.to_bits() & 0xFFFF_FFFF) as u32,
            (timestamp_ms.to_bits() >> 32) as u32,
            0xA5A5_1357,
        ) as f64;
        ActiveStrokeSession {
            layer_id,
            is_erase,
            is_freehand_paint: false,
            last_point: start_pt,
            last_radius: start_r,
            last_timestamp_ms: timestamp_ms,
            pressure_source,
            prev_control_point: start_pt,
            prev_control_radius: start_r,
            has_curve_control: false,
            custom_mask,
            custom_rgba_tip: None,
            custom_extra_masks: Vec::new(),
            custom_frame_selection_mode: 0,
            masked_custom_mask: None,
            pattern_raster: None,
            smudge_state: SmudgeStrokeState::default(),
            marker: None,
            liquify: None,
            grab_device: None,
            stroke_color_argb: primary_color,
            base_radius,
            anchor_point: start_pt,
            pending_start_stamp: false,
            start_raw_pressure: 1.0,
            smoothed_stylus_pressure: None,
            streamline: None,
            pre_stroke_pixels,
            scratch_stamp_points: Vec::new(),
            hollow_stamp_points: Vec::new(),
            defer_hollow: false,
            brush_dynamics,
            speed_smoother: StrokeSpeedSmoother::new(),
            scratch_dabs: Vec::new(),
            scratch_colors: Vec::new(),
            last_tilt_x: 0.0,
            last_tilt_y: 0.0,
            last_barrel_rotation_deg: 0.0,
            last_mapped_pressure: 1.0,
            last_drawing_speed: 0.0,
            last_drawing_angle: 0.0,
            stroke_distance_px: 0.0,
            dab_index: 0,
            fuzzy_stroke,
            stabilizer,
            spray_engine,
            spray_active: false,
            scatter_active: false,
            spray_last_tick_ms: timestamp_ms,
            spray_emission_accum: 0.0,
            spray_last_pressure: 1.0,
            stroke_residual: 0.0,
            drag_origin: start_pt,
            rotate_anchor_angle: None,
            selection_additive_drag: false,
            enclose_settings: None,
            cross_fill: None,
            selection_pen_erase: false,
            polygon_points: vec![start_pt],
            layer_drag_backup,
            overflow_backup,
            layer_drag_dx: 0,
            layer_drag_dy: 0,
            text_drag_offset: Point2::ZERO,
            text_drag_moved: false,
            history_pushed,
            tile_undo_active: false,
            seed: 1,
            eyedropper_backup: None,
            vector_pen_backup: None,
            pending_touch_action: None,
            intersect_eraser_active: false,
            intersect_eraser_points: Vec::new(),
        }
    }

    /// Draw a shape (`rectangle` / `ellipse` / `triangle` / `line`, filled or stroked)
    /// using the active brush preset, full custom tip/mask/pattern assets, symmetry,
    /// and virtual pressure dynamics when enabled.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_shape_with_brush(
        &mut self,
        variant: ShapeVariant,
        filled: bool,
        start: Point2,
        end: Point2,
        stroke_width: f64,
        color_argb: u32,
        erase: bool,
        shift_constrained: bool,
        history_limit: usize,
        timestamp_ms: f64,
    ) -> bool {
        let preset = self.effective_brush_preset();
        let params = BrushDrawParams::from_preset(&preset);
        let effective_erase = erase || params.is_eraser;

        if filled && variant != ShapeVariant::Line {
            return self.active_doc_mut().apply_shape(
                variant,
                true,
                start,
                end,
                stroke_width,
                color_argb,
                &preset,
                effective_erase,
                shift_constrained,
                history_limit,
            );
        }

        let Some((layer_id, is_3d_layer, missing_3d)) = self
            .active_doc()
            .selected_layer_index()
            .and_then(|idx| {
                let doc = self.active_doc();
                let l = &doc.layers[idx];
                if l.is_group || doc.is_effective_locked(idx) || l.text.is_some() {
                    return None;
                }
                Some((
                    l.id.clone(),
                    l.scene_3d.is_some(),
                    l.scene_3d
                        .as_ref()
                        .is_some_and(|s| s.missing_asset || s.asset.is_none()),
                ))
            })
        else {
            return false;
        };
        if missing_3d {
            return false;
        }

        let creative_variant = Self::shape_variant_to_creative(&variant);
        let effective_end = if shift_constrained {
            ShapeGenerator::apply_shift_constraint(start, end, creative_variant)
        } else {
            end
        };
        let check_pts =
            ShapeGenerator::build_stroke_points(start, effective_end, creative_variant, false);
        if check_pts.len() < 2 {
            return false;
        }

        let sim_p = self.appearance_tuning.feature_virtual_pressure
            && self.prefs.simulate_pen_pressure;
        let spacing = if sim_p {
            (stroke_width * 0.15).clamp(0.75, 2.5)
        } else {
            (stroke_width * 0.5).clamp(1.0, 4.0)
        };

        // Densify each segment while preserving exact corner vertices and tracking arc distance.
        let mut sampled: Vec<(Point2, f64)> = Vec::with_capacity(check_pts.len() * 4);
        let mut total_len = 0.0f64;
        sampled.push((check_pts[0], 0.0));
        for pair in check_pts.windows(2) {
            let a = pair[0];
            let b = pair[1];
            let seg_len = a.distance(b);
            if seg_len <= 1e-6 {
                continue;
            }
            let steps = (seg_len / spacing).ceil().max(1.0) as usize;
            let step_len = seg_len / steps as f64;
            for k in 1..=steps {
                let t = k as f64 / steps as f64;
                total_len += step_len;
                sampled.push((a.lerp(b, t), total_len));
            }
        }
        if sampled.len() < 2 || total_len <= 1e-6 {
            return false;
        }

        let base_r = (stroke_width * 0.5).max(0.5);
        let mut session = self.build_new_stroke_session(
            layer_id.clone(),
            effective_erase,
            sampled[0].0,
            base_r as f32,
            base_r,
            timestamp_ms,
            if sim_p {
                PressureSource::Stylus(0.0)
            } else {
                PressureSource::Constant
            },
            color_argb,
            None,
            None,
            None,
            None,
            false,
        );
        if let Some(tip) = self.resolve_active_brush_tip() {
            session.custom_mask = Some(tip.custom_mask);
            session.custom_rgba_tip = tip.rgba_tip;
            session.custom_extra_masks = tip.extra_masks;
            session.custom_frame_selection_mode = tip.frame_selection_mode;
        }
        session.masked_custom_mask = self.resolve_active_masked_brush_mask();
        session.pattern_raster = self.resolve_active_pattern_raster();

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
                let mut fallback_preset = preset.clone();
                fallback_preset.size_dynamics_enabled = true;
                fallback_preset.size_curve = "0,0;1,1;".to_string();
                fallback_preset.size_sensor = "pressure".to_string();
                session.brush_dynamics = fallback_preset.build_dynamics();
            }
        }

        let min_r: f32 = if sim_p { 0.02 } else { 0.5 };
        let sample_angles: Vec<f64> = (0..sampled.len())
            .map(|idx| {
                let cur = sampled[idx].0;
                for &(next_pos, _) in &sampled[idx + 1..] {
                    let d = next_pos.sub(cur);
                    if d.length_squared() > 1e-10 {
                        return d.y.atan2(d.x);
                    }
                }
                for &(prev_pos, _) in sampled[..idx].iter().rev() {
                    let d = cur.sub(prev_pos);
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
            .map(|(&(_, dist), angle_rad)| {
                if !sim_p {
                    (1.0, (base_r as f32).max(0.5))
                } else {
                    let raw_p = CurvePenPath::virtual_pressure_at(dist, total_len);
                    let mp = self.map_pressure(raw_p.clamp(0.0, 1.0));
                    let info = StrokeSampleInfo {
                        pressure: mp,
                        drawing_angle_rad: angle_rad,
                        canvas_rotation_deg: canvas_rot,
                        ..StrokeSampleInfo::default()
                    };
                    let r = ((base_r * session.brush_dynamics.eval_size(&info)) as f32).max(min_r);
                    (mp, r)
                }
            })
            .collect();

        if is_3d_layer {
            let mode = if effective_erase {
                Scene3dProxyMode::Replace
            } else {
                Scene3dProxyMode::Overlay
            };
            if !self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode) {
                return false;
            }
        }

        let tile_undo_started = self
            .active_doc_mut()
            .begin_tile_undo(&layer_id, history_limit);
        if tile_undo_started && !is_3d_layer {
            self.active_doc_mut().prepare_shared_brush(&layer_id);
        }

        let drew = if !params.is_hollow_active(effective_erase) && !params.snap_to_pixel {
            session.scratch_dabs.clear();
            session.scratch_colors.clear();
            let mut residual = 0.0f32;
            let (p_first, r_first) = sample_eval[0];
            if !sim_p || r_first > 0.05 {
                let (dab, dab_col) = make_brush_dab_for_session(
                    &mut session,
                    sampled[0].0.x as f32,
                    sampled[0].0.y as f32,
                    r_first * 2.0,
                    p_first,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    sample_angles[0],
                    canvas_rot,
                    params,
                    color_argb,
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
                    sampled[i].0.x as f32,
                    sampled[i].0.y as f32,
                    sampled[i + 1].0.x as f32,
                    sampled[i + 1].0.y as f32,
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
                    color_argb,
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
                if residual >= (end_step * 0.25).min(0.5) || session.scratch_dabs.is_empty() {
                    let last_pt = sampled.last().unwrap().0;
                    let last_angle = *sample_angles.last().unwrap_or(&0.0);
                    let (dab, dab_col) = make_brush_dab_for_session(
                        &mut session,
                        last_pt.x as f32,
                        last_pt.y as f32,
                        last_r * 2.0,
                        p_last,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                        last_angle,
                        canvas_rot,
                        params,
                        color_argb,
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
                    sampled[mid_idx].0.x as f32,
                    sampled[mid_idx].0.y as f32,
                    r_mid.max(0.02) * 2.0,
                    p_mid,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    sample_angles[mid_idx],
                    canvas_rot,
                    params,
                    color_argb,
                );
                session.scratch_dabs.push(dab);
                if let Some(col) = dab_col {
                    session.scratch_colors.push(col);
                }
            }

            self.draw_sampled_dabs(&mut session, params)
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
                    pair[0].0.x as f32,
                    pair[0].0.y as f32,
                    pair[1].0.x as f32,
                    pair[1].0.y as f32,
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
                (last_r.abs().max(min_r) * 2.0 * params.spacing.clamp(0.02, 2.5)).max(0.25);
            if (!sim_p || last_r > 0.05)
                && (residual >= (end_step * 0.25).min(0.5) || batch.is_empty())
                && let Some(&(last_pt, _)) = sampled.last()
            {
                let pt = cpu_brush_single_stamp_point(
                    last_pt.x as f32,
                    last_pt.y as f32,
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
                    sampled[mid_idx].0.x as f32,
                    sampled[mid_idx].0.y as f32,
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
            if params.is_hollow_active(effective_erase) {
                self.render_hollow_stroke_points_sym(
                    &layer_id,
                    &batch,
                    color_argb,
                    params,
                    custom_mask_ref,
                    false,
                    assets,
                )
            } else {
                self.draw_brush_points_sym(
                    &layer_id,
                    &batch,
                    color_argb,
                    params,
                    effective_erase,
                    custom_mask_ref,
                    assets,
                )
            }
        };

        if drew {
            self.finish_stroke_undo_or_3d_proxy(&layer_id, tile_undo_started, history_limit);
            true
        } else {
            self.cancel_stroke_undo_or_3d_proxy(&layer_id, tile_undo_started, false);
            false
        }
    }

    pub(super) fn draw_sampled_dabs(
        &mut self,
        session: &mut ActiveStrokeSession,
        params: BrushDrawParams,
    ) -> bool {
        if session.scratch_dabs.is_empty() {
            return false;
        }
        if session.pressure_source.enabled() && self.active_doc().in_brush_preview() {
            // Apply after pressure dynamics so curvature, spacing, seeds and
            // the eventual recorded stroke still use the original diameter.
            let min_diameter = 2.0 * streamline::preview_tip_radius(params);
            for dab in &mut session.scratch_dabs {
                dab.diameter = dab.diameter.max(min_diameter);
            }
        }
        let dab_colors =
            (!session.scratch_colors.is_empty()).then_some(session.scratch_colors.as_slice());
        let mut smudge_state = std::mem::take(&mut session.smudge_state);
        let ok = self.draw_brush_dabs_sym(
            &session.layer_id,
            &session.scratch_dabs,
            dab_colors,
            session.stroke_color_argb,
            params,
            session.is_erase,
            session.custom_mask.as_ref(),
            session.brush_assets(),
            Some(&mut smudge_state),
        );
        session.smudge_state = smudge_state;
        ok
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_brush_dabs_sym(
        &mut self,
        layer_id: &str,
        dabs: &[BrushDab],
        dab_colors: Option<&[u32]>,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
        smudge_state: Option<&mut SmudgeStrokeState>,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            self.active_doc_mut().draw_brush_dabs_ex_with_smudge(
                layer_id,
                dabs,
                color_argb,
                params,
                erase,
                custom_mask,
                dab_colors,
                assets,
                smudge_state,
            )
        } else {
            let (exp_dabs, exp_colors) =
                expand_brush_dabs_with_symmetry(dabs, dab_colors, &self.symmetry);
            self.active_doc_mut().draw_brush_dabs_ex_with_smudge(
                layer_id,
                &exp_dabs,
                color_argb,
                params,
                erase,
                custom_mask,
                exp_colors.as_deref(),
                assets,
                smudge_state,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_brush_points_sym(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            self.active_doc_mut().draw_brush_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                erase,
                custom_mask,
                assets,
            )
        } else {
            let exp_pts = expand_stamp_points_with_symmetry(points, &self.symmetry);
            self.active_doc_mut().draw_brush_points_ex(
                layer_id,
                &exp_pts,
                color_argb,
                params,
                erase,
                custom_mask,
                assets,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_hollow_stroke_points_sym(
        &mut self,
        layer_id: &str,
        points: &[StampPoint],
        color_argb: u32,
        params: BrushDrawParams,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        restore_tile_undo: bool,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            self.active_doc_mut().render_hollow_stroke_points_ex(
                layer_id,
                points,
                color_argb,
                params,
                custom_mask,
                restore_tile_undo,
                assets,
            )
        } else {
            let exp_pts = expand_stamp_points_with_symmetry(points, &self.symmetry);
            self.active_doc_mut().render_hollow_stroke_points_ex(
                layer_id,
                &exp_pts,
                color_argb,
                params,
                custom_mask,
                restore_tile_undo,
                assets,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_brush_stamp_sym(
        &mut self,
        layer_id: &str,
        x: f32,
        y: f32,
        radius: f32,
        color_argb: u32,
        params: BrushDrawParams,
        erase: bool,
        custom_mask: Option<&(u32, u32, Vec<u8>)>,
        seed: u32,
        assets: BrushRenderAssets<'_>,
    ) -> bool {
        let pt = cpu_brush_single_stamp_point(
            x,
            y,
            radius.max(0.02),
            params.shape,
            params.random_rotation,
            seed,
            params.rotation_jitter,
            params.snap_to_pixel,
            custom_mask.is_some(),
        );
        self.draw_brush_points_sym(
            layer_id,
            &[pt],
            color_argb,
            params,
            erase,
            custom_mask,
            assets,
        )
    }

    pub(super) fn draw_spray_particles_sym(
        &mut self,
        layer_id: &str,
        points: Vec<f32>,
        color_argb: u32,
        softness: f32,
        erase: bool,
    ) -> bool {
        let final_pts = if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            points
        } else {
            expand_spray_particles_with_symmetry(&points, &self.symmetry)
        };
        self.active_doc_mut()
            .draw_spray_particles(layer_id, final_pts, color_argb, softness, erase)
    }

    pub(super) fn draw_spray_dabs_sym(
        &mut self,
        layer_id: &str,
        points: Vec<f32>,
        color_argb: u32,
        erase: bool,
    ) -> bool {
        let softness = (100u8.saturating_sub(self.prefs.spray_hardness) as f32) * 0.01;
        match self.prefs.spray_texture {
            SprayTexturePreference::Solid => {
                self.draw_spray_particles_sym(layer_id, points, color_argb, softness, erase)
            }
            SprayTexturePreference::Screentone => {
                let final_pts =
                    if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
                        points
                    } else {
                        expand_spray_particles_with_symmetry(&points, &self.symmetry)
                    };
                let params = SprayHalftoneParams {
                    spacing: self.prefs.spray_screentone_spacing as f32,
                    angle_deg: f32::from(self.prefs.spray_screentone_angle),
                    dot_softness: f32::from(self.prefs.spray_screentone_softness) * 0.01,
                    brush_softness: softness,
                };
                self.active_doc_mut()
                    .draw_spray_halftone(layer_id, final_pts, color_argb, params, erase)
            }
        }
    }

    pub(super) fn draw_scatter_particles_sym(
        &mut self,
        layer_id: &str,
        particles: Vec<ScatterParticle>,
        kind: ScatterTextureKind,
        erase: bool,
    ) -> bool {
        let final_pts = if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            particles
        } else {
            expand_scatter_particles_with_symmetry(&particles, &self.symmetry)
        };
        self.active_doc_mut()
            .draw_scatter_particles(layer_id, &final_pts, kind, erase)
    }

    pub(super) fn move_direct_tool(
        &mut self,
        session: &mut ActiveStrokeSession,
        pos: Point2,
        pressure: f64,
        timestamp_ms: f64,
    ) -> bool {
        let base = session.base_radius;
        let prev = session.last_point;
        let dist = pos.distance(prev);
        if !dist.is_finite() {
            return false;
        }
        let dt_ms = (timestamp_ms - session.last_timestamp_ms).max(1.0);
        session.last_timestamp_ms = timestamp_ms;
        if session.pending_start_stamp
            && dist <= 0.001
            && let Some(options) = session.liquify
        {
            // Some tablets report zero on contact and the peak just before
            // lift. Re-evaluate the same tap, never add a dab per packet.
            if pressure > session.last_mapped_pressure {
                session.last_mapped_pressure = pressure;
                session.smoothed_stylus_pressure = Some(pressure);
                session.last_radius =
                    self.liquify_params_for_pressure(base, options, pressure).0 as f32;
                crate::native_bridge::bump_present_revision();
            }
            return false;
        }
        let (prev_p, curr_p) = Self::smooth_pressure_for_tool(session, pos, pressure, dt_ms);
        if session.scatter_active {
            session.spray_last_pressure = curr_p;
            let radius = session.spray_engine.settings().radius_for_pressure(curr_p);
            session.last_radius = radius as f32;
            session.last_point = pos;
            session.spray_last_tick_ms = timestamp_ms;
            let step = (radius.min(base) * 0.18).max(4.0);
            let density_scale = (f64::from(self.prefs.scatter_density) / 45.0).clamp(0.05, 2.8);
            let size_scale = (22.0 / f64::from(self.prefs.scatter_particle_size).max(3.0))
                .powf(0.72)
                .clamp(0.32, 3.2);
            let base_count = (8.0 * density_scale * size_scale).clamp(1.0, 36.0);
            let count = Self::spray_splatter_count_for_pressure(base_count.round() as usize, curr_p);
            let budget = (dist / step).min(3.0) * count as f64;
            return self.emit_scatter(session, budget, curr_p);
        }
        if session.spray_active {
            session.spray_last_pressure = curr_p;
        }

        let (radius, spacing) = if session.spray_active {
            let (r, _) = Self::spray_smudge_params_for_pressure(base, curr_p);
            (r, (r * 0.28).max(0.45))
        } else if let Some(options) = session.liquify {
            let (r, _) = self.liquify_params_for_pressure(base, options, curr_p);
            (r, (r * 0.18).max(1.0))
        } else {
            let (r, _) = Self::smudge_params_for_pressure(base, self.prefs.smudge_strength, curr_p);
            (r, (r * 0.14).max(1.5))
        };
        session.last_radius = radius as f32;
        if dist <= 0.001 {
            if session.stroke_residual > 0.001 && prev_p != curr_p {
                crate::native_bridge::bump_present_revision();
            }
            return false;
        }

        // Keep the last full dab as the displacement origin across short
        // pointer packets. Only the fractional interval at the tip is revisable.
        let mut cursor = (spacing - session.stroke_residual).max(0.0);
        let mut changed = false;
        if session.pending_start_stamp {
            changed = self.apply_pixel_effect(session, prev, prev_p, 1.0);
            session.pending_start_stamp = false;
        }
        let spray_flow_scale = self.spray_dab_flow_scale(false);
        let mut mist = Vec::new();
        while cursor <= dist {
            let t = cursor / dist;
            let pressure = prev_p + (curr_p - prev_p) * t;
            let point = prev.lerp(pos, t);
            if session.spray_active {
                let (r, opacity) = Self::spray_smudge_params_for_pressure(base, pressure);
                mist.extend([
                    point.x as f32,
                    point.y as f32,
                    r as f32,
                    (opacity * spray_flow_scale).clamp(0.0, 1.0),
                ]);
            } else {
                changed |= self.apply_pixel_effect(session, point, pressure, 1.0);
            }
            session.prev_control_point = point;
            cursor += spacing;
        }
        if !mist.is_empty() {
            changed = self.draw_spray_dabs_sym(
                &session.layer_id,
                mist,
                session.stroke_color_argb,
                session.is_erase,
            );
        }
        session.stroke_residual = (dist + spacing - cursor).clamp(0.0, spacing);
        session.last_point = pos;
        if !changed {
            crate::native_bridge::bump_present_revision();
        }
        changed
    }

    // A display pull and a release paint the same fractional interval. Splatter
    // particles are already final and only input or timer ticks advance the RNG.
    pub(super) fn draw_direct_tip(&mut self, session: &mut ActiveStrokeSession) {
        if !session.pending_start_stamp && session.stroke_residual <= 0.001 {
            return;
        }
        let pos = session.last_point;
        let pressure = session.last_mapped_pressure;
        if session.spray_active {
            let (r, opacity) =
                Self::spray_smudge_params_for_pressure(session.base_radius, pressure);
            let fraction = (session.stroke_residual / (r * 0.28).max(0.45)).min(1.0);
            let flow_scale = self.spray_dab_flow_scale(false);
            self.draw_spray_dabs_sym(
                &session.layer_id,
                vec![
                    pos.x as f32,
                    pos.y as f32,
                    r as f32,
                    (opacity * flow_scale * fraction as f32).clamp(0.0, 1.0),
                ],
                session.stroke_color_argb,
                session.is_erase,
            );
        } else if !session.scatter_active {
            let spacing = (session.last_radius as f64 * 0.14).max(1.5);
            let fraction = (session.stroke_residual / spacing).min(1.0);
            self.apply_pixel_effect(session, pos, pressure, fraction);
        }
    }

    pub(super) fn apply_pixel_effect(
        &mut self,
        session: &mut ActiveStrokeSession,
        point: Point2,
        pressure: f64,
        fraction: f64,
    ) -> bool {
        if let Some(options) = session.liquify {
            if !session.pending_start_stamp && session.prev_control_point.distance(point) <= 0.0001
            {
                return false;
            }
            let (radius, strength) =
                self.liquify_params_for_pressure(session.base_radius, options, pressure);
            self.apply_liquify_dab_sym(
                &session.layer_id,
                session.prev_control_point,
                point,
                radius,
                strength,
                options.mode,
            )
        } else {
            let (r, flow) = Self::smudge_params_for_pressure(
                session.base_radius,
                self.prefs.smudge_strength,
                pressure,
            );
            self.apply_smudge_dab_sym(session, point, r, flow * fraction)
        }
    }

    pub(super) fn apply_smudge_dab_sym(
        &mut self,
        session: &mut ActiveStrokeSession,
        curr: Point2,
        radius: f64,
        strength: f64,
    ) -> bool {
        let Some(marker) = session.marker.as_mut() else {
            return false;
        };
        let softness = self.prefs.smudge_softness;
        // Last deposited dab, not the previous pointer event. A tablet can
        // report many subpixel moves between two deposits.
        let prev = session.prev_control_point;
        let mut paint = |doc: &mut LiveDocument, copy, from, to| {
            marker.apply(
                doc,
                &session.layer_id,
                copy,
                from,
                to,
                radius,
                strength,
                softness,
            )
        };
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            return paint(self.active_doc_mut(), 0, prev, curr);
        }
        let prevs = symmetry_transform_points(prev, &self.symmetry);
        let currs = symmetry_transform_points(curr, &self.symmetry);
        let mut ok = false;
        let doc = self.active_doc_mut();
        for (copy, (p, c)) in prevs.into_iter().zip(currs).enumerate() {
            ok |= paint(doc, copy, p, c);
        }
        ok
    }

    pub(super) fn apply_grab_sym(&mut self, session: &ActiveStrokeSession, target: Point2) -> bool {
        let origin = session.drag_origin;
        let radius = session.base_radius;
        let layer = &session.layer_id;
        if !self.symmetry.enabled || self.symmetry.mode == SymmetryMode::Off {
            return self
                .active_doc_mut()
                .apply_grab(layer, origin, target, radius, false);
        }
        let origins = symmetry_transform_points(origin, &self.symmetry);
        let targets = symmetry_transform_points(target, &self.symmetry);
        let doc = self.active_doc_mut();
        let mut changed = false;
        for (i, (&from, &to)) in origins.iter().zip(&targets).enumerate() {
            // A drag along a mirror axis is its own reflection. Applying it
            // twice would move the grabbed point past the pointer.
            if (0..i).any(|j| origins[j] == from && targets[j] == to) {
                continue;
            }
            changed |= doc.apply_grab(layer, from, to, radius, true);
        }
        changed
    }

    pub(super) fn apply_liquify_dab_sym(
        &mut self,
        layer_id: &str,
        prev: Point2,
        curr: Point2,
        radius: f64,
        strength: f64,
        mode: PrefLiquifyMode,
    ) -> bool {
        if strength <= 0.0001 {
            return false;
        }
        let softness = self.prefs.liquify_softness;
        let mix = self.prefs.liquify_mix;
        let has_symmetry = self.symmetry.enabled && self.symmetry.mode != SymmetryMode::Off;
        let apply = |doc: &mut LiveDocument, previous, center, reflected| {
            let mode = match (mode, reflected) {
                (PrefLiquifyMode::TwirlClockwise, true) => PrefLiquifyMode::TwirlCounterclockwise,
                (PrefLiquifyMode::TwirlCounterclockwise, true) => PrefLiquifyMode::TwirlClockwise,
                _ => mode,
            };
            doc.apply_liquify(
                layer_id,
                crate::document::LiquifyDab {
                    mode,
                    previous,
                    center,
                    radius,
                    strength,
                    softness,
                    mix,
                    has_symmetry,
                },
            )
        };
        if !has_symmetry {
            return apply(self.active_doc_mut(), prev, curr, false);
        }
        let prevs = symmetry_transform_points(prev, &self.symmetry);
        let currs = symmetry_transform_points(curr, &self.symmetry);
        let radial = self.symmetry.mode == SymmetryMode::Radial;
        let doc = self.active_doc_mut();
        let mut changed = false;
        for (i, (p, c)) in prevs.into_iter().zip(currs).enumerate() {
            // In Both, copy 3 flips both axes and preserves handedness.
            changed |= apply(doc, p, c, !radial && matches!(i, 1 | 2));
        }
        changed
    }

    #[inline]
    pub(super) fn spray_dab_flow_scale(&self, is_initial_tap: bool) -> f32 {
        let flow = (f32::from(self.prefs.spray_flow) * 0.01).clamp(0.01, 1.0);
        match self.prefs.spray_texture {
            SprayTexturePreference::Solid => flow,
            // Screentone accumulates continuous intensity across overlapping dabs;
            // scaling per-dab density ensures a smooth dot-size gradient instead of instant solid saturation.
            SprayTexturePreference::Screentone => {
                flow * if is_initial_tap { 0.42 } else { 0.26 }
            }
        }
    }

    pub(super) fn emit_scatter(
        &mut self,
        session: &mut ActiveStrokeSession,
        budget: f64,
        pressure: f64,
    ) -> bool {
        // Carry fractional particles between short moves and stationary ticks.
        session.spray_emission_accum += budget;
        let count = session.spray_emission_accum.floor() as usize;
        if count == 0 {
            return false;
        }
        session.spray_emission_accum -= count as f64;
        let capped = count.min(48);
        let raw_particles = session.spray_engine.generate_particles(
            session.last_point,
            capped,
            pressure,
            crate::document::argb_to_rgba_arr(session.stroke_color_argb),
            None,
        );
        if raw_particles.is_empty() {
            return false;
        }

        let base_p_r = (self.prefs.scatter_stroke_width
            * 0.5
            * (f64::from(self.prefs.scatter_particle_size) * 0.01))
            .max(0.75);
        let size_jitter = f64::from(self.prefs.scatter_size_jitter) * 0.01;
        let base_angle_rad = f64::from(self.prefs.scatter_angle).to_radians();
        let rot_jitter_rad =
            f64::from(self.prefs.scatter_rotation_jitter) * 0.01 * std::f64::consts::PI;
        let op_jitter = f64::from(self.prefs.scatter_opacity_jitter) * 0.01;
        let hue_jitter = f32::from(self.prefs.scatter_hue_jitter) * 0.01;
        let light_jitter = f32::from(self.prefs.scatter_lightness_jitter) * 0.01;
        let aspect_ratio = (f32::from(self.prefs.scatter_aspect_ratio) * 0.01).clamp(0.2, 1.0);
        let pressure_op = Self::spray_splatter_opacity_scale(pressure);
        let kind = scatter_texture_kind_from_pref(self.prefs.scatter_texture);

        let mut out = Vec::with_capacity(raw_particles.len());
        for p in raw_particles {
            let r_sz = session.spray_engine.next_random_f64();
            let r_rot = session.spray_engine.next_random_f64();
            let r_op = session.spray_engine.next_random_f64();
            let r_hue = session.spray_engine.next_random_f64() as f32;
            let r_val = session.spray_engine.next_random_f64() as f32;
            let r_var = session.spray_engine.next_random_f64();

            let sz_mult = 1.0 + (r_sz * 2.0 - 1.0) * 0.72 * size_jitter;
            let radius = (base_p_r * sz_mult).max(0.75) as f32;
            let rotation_rad = (base_angle_rad + (r_rot * 2.0 - 1.0) * rot_jitter_rad) as f32;
            let opacity = ((1.0 - r_op * op_jitter * 0.85) * pressure_op).clamp(0.02, 1.0) as f32;
            let color_argb = if session.is_erase || (hue_jitter <= 1e-4 && light_jitter <= 1e-4) {
                session.stroke_color_argb
            } else {
                let dh = (r_hue * 2.0 - 1.0) * 180.0 * hue_jitter;
                let ds = (r_hue * 2.0 - 1.0) * 0.18 * hue_jitter;
                let dv = (r_val * 2.0 - 1.0) * 0.65 * light_jitter;
                apply_hsv_jitter(session.stroke_color_argb, dh, ds, dv)
            };
            let variant = ((r_var * 3.0).floor() as u8) % 3;

            out.push(ScatterParticle {
                x: p.position.x as f32,
                y: p.position.y as f32,
                radius,
                aspect_ratio,
                rotation_rad,
                opacity,
                color_argb,
                variant,
            });
        }

        !out.is_empty()
            && self.draw_scatter_particles_sym(&session.layer_id, out, kind, session.is_erase)
    }

    /// Continuous scatter particle emission tick while holding pointer still.
    pub fn handle_spray_tick(&mut self, timestamp_ms: f64) -> bool {
        let Some(mut session) = self.active_doc_mut().active_stroke.take() else {
            return false;
        };
        if !session.scatter_active {
            self.active_doc_mut().active_stroke = Some(session);
            return false;
        }
        let dt_ms = if timestamp_ms.is_finite() && session.spray_last_tick_ms.is_finite() {
            timestamp_ms - session.spray_last_tick_ms
        } else {
            16.0
        };
        if dt_ms <= 0.0 {
            self.active_doc_mut().active_stroke = Some(session);
            return false;
        }
        session.spray_last_tick_ms = timestamp_ms;
        // Clamp dt_sec to 50ms to prevent hitch-induced particle burst snowballs.
        let dt_sec = (dt_ms / 1000.0).clamp(0.0, 0.05);
        let density_scale = (f64::from(self.prefs.scatter_density) / 45.0).clamp(0.06, 2.8);
        let size_scale = (22.0 / f64::from(self.prefs.scatter_particle_size).max(3.0))
            .powf(0.72)
            .clamp(0.32, 3.2);
        let base_rate =
            (self.prefs.scatter_stroke_width.clamp(1.0, 5000.0) * 0.12 + 24.0).clamp(24.0, 320.0);
        let rate = (base_rate * density_scale * size_scale).clamp(6.0, 480.0);
        let pressure = session.spray_last_pressure.clamp(0.02, 1.0);
        let drew = self.emit_scatter(&mut session, rate * pressure * dt_sec, pressure);
        let dwell_pos = session.last_point;
        self.active_doc_mut().active_stroke = Some(session);
        if drew && self.actions.stroke_capture.is_some() {
            self.actions
                .push_spray_dwell_point(dwell_pos.x, dwell_pos.y, pressure, timestamp_ms);
        }
        drew
    }

}
