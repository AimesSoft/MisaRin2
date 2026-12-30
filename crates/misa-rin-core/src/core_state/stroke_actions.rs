//! Bucket/enclose/magic-wand fills, perspective/curve/polygon tap actions, shift-line, touch modifiers, and text taps.

use super::*;

impl CoreState {
    #[inline]
    pub(super) fn scene3d_proxy_mode_for_tool(
        tool: &CanvasTool,
        is_erase: bool,
        smudge_enabled: bool,
    ) -> Scene3dProxyMode {
        if is_erase
            || matches!(
                tool,
                CanvasTool::Eraser
                    | CanvasTool::IntersectEraser
                    | CanvasTool::Smudge
                    | CanvasTool::Grab
                    | CanvasTool::Liquify
            )
            || (*tool == CanvasTool::Pen && smudge_enabled)
        {
            Scene3dProxyMode::Replace
        } else {
            Scene3dProxyMode::Overlay
        }
    }

    pub(super) fn finish_stroke_undo_or_3d_proxy(
        &mut self,
        layer_id: &str,
        tile_undo_active: bool,
        history_limit: usize,
    ) {
        let doc = self.active_doc_mut();
        if doc.has_active_3d_stroke_proxy(layer_id) {
            let dirty = doc.tile_undo_dirty_canvas_rect();
            doc.discard_tile_undo();
            doc.commit_3d_stroke_proxy(layer_id, dirty, history_limit);
        } else if tile_undo_active {
            doc.commit_tile_undo(history_limit);
        }
    }

    pub(super) fn cancel_stroke_undo_or_3d_proxy(
        &mut self,
        layer_id: &str,
        tile_undo_active: bool,
        history_pushed: bool,
    ) {
        let is_3d_proxy = self.active_doc().has_active_3d_stroke_proxy(layer_id);
        if is_3d_proxy {
            let doc = self.active_doc_mut();
            doc.discard_tile_undo();
            doc.cancel_3d_stroke_proxy(layer_id);
        } else if tile_undo_active {
            let _ = self.active_doc_mut().cancel_tile_undo();
        } else if history_pushed {
            if self.active_doc_mut().rollback_last_undo() {
                self.schedule_thumbnail_refresh();
            }
        }
    }

    pub(super) fn build_pending_touch_session(
        &mut self,
        pos: Point2,
        timestamp_ms: f64,
        pressure_source: PressureSource,
        primary_color: u32,
        action: PendingTouchAction,
    ) -> ActiveStrokeSession {
        let mut session = self.build_new_stroke_session(
            String::new(),
            false,
            pos,
            1.0,
            1.0,
            timestamp_ms,
            pressure_source,
            primary_color,
            None,
            None,
            None,
            None,
            false,
        );
        session.pending_touch_action = Some(action);
        session
    }

    pub(crate) fn execute_enclose_fill(
        &mut self,
        points: &[Point2],
        color: u32,
        settings: EncloseFillPreferences,
        preview: Option<Box<misa_rin_engine::api::bucket_fill::CrossFill>>,
    ) -> bool {
        let limit = usize::from(self.prefs.history_limit);
        let doc = self.active_doc_mut();
        let changed = if preview.is_some() {
            doc.commit_enclose_fill(points, color, settings, limit, preview)
        } else {
            doc.apply_enclose_fill(points, color, settings, limit)
        };
        if !changed {
            return false;
        }
        self.schedule_thumbnail_refresh();
        if self.actions.is_recording_active() {
            let coords: Vec<_> = points.iter().map(|p| [p.x, p.y]).collect();
            self.actions.record_command(
                "misarin.canvas_enclose_fill",
                json!({
                    "points_json": serde_json::to_string(&coords).unwrap_or_default(),
                    "settings": settings,
                    "color_argb": color,
                }),
                Some(misa_rin_formats::actions::LayerTargetRef::Active),
                if settings.mode == ModePref::Cross {
                    "穿线涂抹"
                } else {
                    "围住涂抹"
                },
                format!("{} 个采样点", points.len()),
                vec![format!(
                    "间隙 {} px，容差 {}，扩缩 {} px",
                    settings.gap, settings.tolerance, settings.expand
                )],
                false,
            );
        }
        true
    }

    pub(super) fn execute_bucket_fill_at(
        &mut self,
        pos: Point2,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
    ) -> bool {
        let Some((locked, is_text)) = self.active_doc().selected_layer_index().map(|idx| {
            let doc = self.active_doc();
            let l = &doc.layers[idx];
            (l.is_group || doc.is_effective_locked(idx), l.text.is_some())
        }) else {
            return false;
        };
        if locked {
            return false;
        }
        if is_text {
            self.trigger_text_layer_guard(Some(pos));
            return true;
        }
        if self.guard_active_scene3d_missing() || self.guard_active_scene3d_sublayer_locked() {
            return true;
        }
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return false;
        }
        let fx = pos.x.floor() as i32;
        let fy = pos.y.floor() as i32;
        if !self.active_doc().is_point_inside_selection(pos) {
            return false;
        }
        let tol = self.prefs.bucket_tolerance as i32;
        let gap = self.prefs.bucket_fill_gap as i32;
        let aa = self.prefs.bucket_antialias_level as i32;
        let all_layers = self.prefs.bucket_sample_all_layers;
        let contiguous = self.prefs.bucket_contiguous;
        let swallow = self.prefs.bucket_swallow_color_line;
        let swallow_mode = swallow_mode_from_pref(self.prefs.bucket_swallow_color_line_mode);
        let pattern = self.current_bucket_pattern();
        let texture_tag = bucket_texture_action_tag(self.prefs.bucket_texture);
        let fill_color = if is_erase { 0 } else { primary_color };
        let filled = self.active_doc_mut().apply_bucket_fill_with_pattern(
            fx,
            fy,
            fill_color,
            tol,
            gap,
            aa,
            all_layers,
            contiguous,
            swallow,
            swallow_mode,
            pattern,
            history_limit,
        );
        if filled && self.actions.is_recording_active() {
            self.actions.record_command(
                "misarin.canvas_bucket_fill",
                json!({
                    "x": fx as i64,
                    "y": fy as i64,
                    "tolerance": tol as i64,
                    "fill_gap": gap as i64,
                    "antialias_level": aa as i64,
                    "sample_all_layers": all_layers,
                    "contiguous": contiguous,
                    "swallow_color_line": swallow,
                    "texture": texture_tag,
                    "pattern_size": self.prefs.bucket_pattern_size,
                    "pattern_density": self.prefs.bucket_pattern_density as i64,
                    "erase": is_erase,
                }),
                Some(misa_rin_formats::actions::LayerTargetRef::Active),
                if is_erase {
                    "油漆桶擦除"
                } else {
                    "油漆桶填充"
                },
                format!("坐标 ({fx}, {fy}) · 容差 {tol}"),
                vec![
                    format!("位置: ({fx}, {fy})"),
                    format!("容差: {tol}, 间隙闭合: {gap}, 抗锯齿: {aa}"),
                    format!("连续: {}, 取样全部图层: {}", contiguous, all_layers),
                ],
                false,
            );
        }
        filled
    }

    pub(super) fn execute_magic_wand_at(
        &mut self,
        pos: Point2,
        additive: bool,
        history_limit: usize,
    ) -> bool {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return false;
        }
        let tol = self.prefs.magic_wand_tolerance as i32;
        let wx = pos.x.floor() as i32;
        let wy = pos.y.floor() as i32;
        let ok = self
            .active_doc_mut()
            .apply_magic_wand(wx, wy, tol, additive, history_limit);
        if ok && self.actions.is_recording_active() {
            self.actions.record_command(
                "misarin.canvas_magic_wand",
                json!({
                    "x": wx as i64,
                    "y": wy as i64,
                    "tolerance": tol as i64,
                    "additive": additive,
                }),
                None,
                "魔棒选区",
                format!("坐标 ({wx}, {wy}) · 容差 {tol}"),
                vec![
                    format!("位置: ({wx}, {wy})"),
                    format!("容差: {tol}, 累加: {additive}"),
                ],
                false,
            );
        }
        ok
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_perspective_pen_tap(
        &mut self,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        pressure_source: PressureSource,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
    ) -> bool {
        let perspective_active = self.active_doc().perspective.enabled
            && self.active_doc().perspective.visible
            && self.active_doc().perspective.mode != CreativePerspectiveMode::Off;
        if !perspective_active {
            self.status_notice =
                "请先开启透视辅助线（一点/两点/三点透视）后再使用透视笔".to_string();
            let doc = self.active_doc_mut();
            doc.perspective_pen_preview = None;
            doc.mark_overlay_changed();
            return true;
        }
        let Some((layer_id, locked, is_text)) =
            self.active_doc().selected_layer_index().map(|idx| {
                let doc = self.active_doc();
                let l = &doc.layers[idx];
                (
                    l.id.clone(),
                    l.is_group || doc.is_effective_locked(idx),
                    l.text.is_some(),
                )
            })
        else {
            return false;
        };
        if locked {
            return false;
        }
        if is_text {
            self.trigger_text_layer_guard(Some(pos));
            return true;
        }
        if self.guard_active_scene3d_missing() || self.guard_active_scene3d_sublayer_locked() {
            return true;
        }
        let existing_anchor = self
            .active_doc()
            .perspective_pen_preview
            .as_ref()
            .map(|p| p.anchor);
        match existing_anchor {
            None => {
                // 1st click: place start anchor only (no pixel stroke yet).
                let doc = self.active_doc_mut();
                doc.perspective_pen_preview = Some(PerspectivePenPreview {
                    anchor: pos,
                    target: pos,
                    snapped: pos,
                    valid: true,
                });
                doc.mark_overlay_changed();
                true
            }
            Some(anchor) => {
                let snap = self.active_doc().perspective.preview_snap(anchor, pos);
                let (snapped, valid) = match snap {
                    Some(res) => (res.snapped, res.within_tolerance),
                    None => (pos, false),
                };
                if !valid {
                    self.status_notice = "线段未对齐透视方向，请调整角度后再点击落笔".to_string();
                    let doc = self.active_doc_mut();
                    doc.perspective_pen_preview = Some(PerspectivePenPreview {
                        anchor,
                        target: pos,
                        snapped,
                        valid: false,
                    });
                    doc.mark_overlay_changed();
                    return true;
                }
                // 2nd click valid: commit full perspective-aligned line and clear anchor.
                let base_r = ((self.prefs.pen_stroke_width * 0.5) * pressure.clamp(0.05, 1.0))
                    .max(0.5) as f32;
                let brush_tip = self.resolve_active_brush_tip();
                let custom_mask = brush_tip.as_ref().map(|t| t.custom_mask.clone());
                let masked_custom_mask = self.resolve_active_masked_brush_mask();
                let pattern_raster = self.resolve_active_pattern_raster();
                let assets = BrushRenderAssets {
                    masked_custom_mask: masked_custom_mask
                        .as_ref()
                        .map(|(w, h, d)| (*w, *h, d.as_slice())),
                    pattern_raster: pattern_raster
                        .as_ref()
                        .map(|(w, h, d)| (*w, *h, d.as_slice())),
                    rgba_tip: brush_tip
                        .as_ref()
                        .and_then(|t| t.rgba_tip.as_ref())
                        .map(|(w, h, d)| (*w, *h, d.as_slice())),
                    extra_masks: brush_tip
                        .as_ref()
                        .filter(|t| !t.extra_masks.is_empty())
                        .map(|t| t.extra_masks.as_slice()),
                    frame_selection_mode: brush_tip
                        .as_ref()
                        .map(|t| t.frame_selection_mode)
                        .unwrap_or(0),
                };
                let max_seg = (self.prefs.pen_stroke_width * 0.5).clamp(2.0, 6.0);
                let pts = ShapeGenerator::densify_polyline(&[anchor, snapped], max_seg);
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
                self.active_doc_mut()
                    .begin_tile_undo(&layer_id, history_limit);
                if pts.len() < 2 {
                    self.draw_brush_stamp_sym(
                        &layer_id,
                        anchor.x as f32,
                        anchor.y as f32,
                        base_r,
                        primary_color,
                        params,
                        is_erase,
                        custom_mask.as_ref(),
                        1,
                        assets,
                    );
                } else {
                    let mut batch = Vec::new();
                    let mut residual = 0.0f32;
                    let cm_dims = custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
                    for (i, seg) in pts.windows(2).enumerate() {
                        cpu_brush_sample_segment_points_with_residual(
                            &mut batch,
                            seg[0].x as f32,
                            seg[0].y as f32,
                            seg[1].x as f32,
                            seg[1].y as f32,
                            base_r,
                            base_r,
                            params.shape,
                            i == 0,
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
                    let end_step =
                        (base_r.abs().max(0.5) * 2.0 * params.spacing.clamp(0.02, 2.5)).max(0.35);
                    if params.is_hollow_active(is_erase) {
                        if residual >= (end_step * 0.25).min(0.5) {
                            batch.push(StampPoint {
                                x: snapped.x as f32,
                                y: snapped.y as f32,
                                radius: base_r,
                                alpha: 1.0,
                                rot_sin: 0.0,
                                rot_cos: 1.0,
                            });
                        }
                        self.render_hollow_stroke_points_sym(
                            &layer_id,
                            &batch,
                            primary_color,
                            params,
                            custom_mask.as_ref(),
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
                            custom_mask.as_ref(),
                            assets,
                        );
                        if residual >= (end_step * 0.25).min(0.5) {
                            self.draw_brush_stamp_sym(
                                &layer_id,
                                snapped.x as f32,
                                snapped.y as f32,
                                base_r,
                                primary_color,
                                params,
                                is_erase,
                                custom_mask.as_ref(),
                                (pts.len() as u32).wrapping_add(1),
                                assets,
                            );
                        }
                    }
                }
                self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
                if self.actions.is_tool_recording_active() {
                    let rec_p = if pressure_source.enabled() {
                        raw_pressure.clamp(0.05, 1.0)
                    } else {
                        1.0
                    };
                    let hardness = self.effective_brush_preset().hardness;
                    let opacity = Self::stroke_color_opacity(primary_color);
                    let meta = self.build_stroke_record_meta(&CanvasTool::Pen, true);
                    self.actions.record_brush_stroke_with_meta(
                        &CanvasTool::Pen,
                        vec![
                            misa_rin_formats::actions::RecordedStrokePoint {
                                x: anchor.x,
                                y: anchor.y,
                                pressure: rec_p,
                                tilt_x,
                                tilt_y,
                                dt_ms: 0.0,
                            },
                            misa_rin_formats::actions::RecordedStrokePoint {
                                x: snapped.x,
                                y: snapped.y,
                                pressure: rec_p,
                                tilt_x,
                                tilt_y,
                                dt_ms: 16.0,
                            },
                        ],
                        primary_color,
                        self.prefs.pen_stroke_width,
                        opacity,
                        hardness,
                        is_erase,
                        meta,
                    );
                }
                let doc = self.active_doc_mut();
                doc.perspective_pen_preview = None;
                doc.last_brush_anchor = Some(snapped);
                doc.mark_overlay_changed();
                self.schedule_thumbnail_refresh();
                true
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_curve_pen_first_tap(
        &mut self,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        pressure_source: PressureSource,
        timestamp_ms: f64,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
    ) -> bool {
        let Some((layer_id, locked, is_text)) =
            self.active_doc().selected_layer_index().map(|idx| {
                let doc = self.active_doc();
                let l = &doc.layers[idx];
                (
                    l.id.clone(),
                    l.is_group || doc.is_effective_locked(idx),
                    l.text.is_some(),
                )
            })
        else {
            return false;
        };
        if locked {
            return false;
        }
        if is_text {
            self.trigger_text_layer_guard(Some(pos));
            return true;
        }
        if self.guard_active_scene3d_missing() || self.guard_active_scene3d_sublayer_locked() {
            return true;
        }
        self.active_doc_mut().perspective.reset_lock();
        let snapped = self
            .active_doc_mut()
            .perspective
            .snap_stroke_point(pos, None);
        let base_r = (self.prefs.pen_stroke_width * 0.5).max(0.5);
        let sim_p =
            self.appearance_tuning.feature_virtual_pressure && self.prefs.simulate_pen_pressure;
        if !sim_p {
            let custom_mask = self.resolve_active_custom_brush_mask();
            let start_r = (base_r * pressure.clamp(0.05, 1.0)).max(0.5) as f32;
            let is_3d_layer = self
                .active_doc()
                .layer_index(&layer_id)
                .is_some_and(|i| self.active_doc().layers[i].scene_3d.is_some());
            {
                let doc = self.active_doc_mut();
                if is_3d_layer {
                    let mode = if is_erase {
                        Scene3dProxyMode::Replace
                    } else {
                        Scene3dProxyMode::Overlay
                    };
                    doc.begin_3d_stroke_proxy(&layer_id, mode);
                }
                doc.begin_tile_undo(&layer_id, history_limit);
                doc.draw_brush_stamp_params(
                    &layer_id,
                    snapped.x as f32,
                    snapped.y as f32,
                    start_r,
                    primary_color,
                    params,
                    is_erase,
                    custom_mask.as_ref(),
                    1,
                );
            }
            self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
            if self.actions.is_tool_recording_active() {
                let rec_p = if pressure_source.enabled() {
                    raw_pressure.clamp(0.05, 1.0)
                } else {
                    1.0
                };
                let hardness = self.effective_brush_preset().hardness;
                let opacity = Self::stroke_color_opacity(primary_color);
                let meta = self.build_stroke_record_meta(&CanvasTool::Pen, true);
                self.actions.record_brush_stroke_with_meta(
                    &CanvasTool::Pen,
                    vec![misa_rin_formats::actions::RecordedStrokePoint {
                        x: snapped.x,
                        y: snapped.y,
                        pressure: rec_p,
                        tilt_x,
                        tilt_y,
                        dt_ms: 0.0,
                    }],
                    primary_color,
                    self.prefs.pen_stroke_width,
                    opacity,
                    hardness,
                    is_erase,
                    meta,
                );
            }
        }
        let doc = self.active_doc_mut();
        doc.curve_pen_state = CurvePenInteractiveState {
            anchor: Some(snapped),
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
        if !sim_p {
            self.schedule_thumbnail_refresh();
        }
        true
    }

    #[inline]
    pub fn effective_touch_modifiers(&self) -> u32 {
        let mut m = 0u32;
        if self.touch_mod_shift {
            m |= MOD_SHIFT;
        }
        if self.touch_mod_alt {
            m |= MOD_ALT;
        }
        if self.touch_mod_ctrl {
            m |= MOD_CTRL;
        }
        m
    }

    pub fn clear_touch_modifiers(&mut self) {
        self.touch_mod_shift = false;
        self.touch_mod_alt = false;
        self.touch_mod_ctrl = false;
        self.touch_eyedropper_oneshot = false;
    }

    pub fn set_touch_modifier(&mut self, modifier: TouchModifierKind, active: bool) {
        let in_scene3d_orbit = self
            .active_doc()
            .selected_layer()
            .is_some_and(|l| l.scene_3d.is_some())
            && self.scene3d_orbit_mode
            && self.active_doc().free_transform.is_none()
            && self.active_doc().filter_backup.is_none();
        match modifier {
            TouchModifierKind::Shift => {
                self.touch_mod_shift = active;
                if active && in_scene3d_orbit {
                    self.touch_mod_alt = false;
                    self.touch_eyedropper_oneshot = false;
                }
            }
            TouchModifierKind::Alt => {
                self.touch_mod_alt = active;
                self.touch_eyedropper_oneshot = false;
                if active {
                    if self.active_tool == CanvasTool::VectorPen {
                        self.touch_mod_ctrl = false;
                    }
                    if in_scene3d_orbit {
                        self.touch_mod_shift = false;
                    }
                }
            }
            TouchModifierKind::Ctrl => {
                self.touch_mod_ctrl = active;
                if active && self.active_tool == CanvasTool::VectorPen {
                    self.touch_mod_alt = false;
                    self.touch_eyedropper_oneshot = false;
                }
            }
        }
        self.active_doc_mut().mark_overlay_changed();
    }

    /// Smart touch eyedropper action for Brush / Bucket / CurvePen / PerspectivePen:
    /// - If single-shot eyedropper (or virtual Alt) is already armed, cancel it.
    /// - If a live hover cursor (e.g. Apple Pencil hover) is currently inside the canvas,
    ///   sample the color at that cursor immediately without changing tools.
    /// - Otherwise arm single-shot eyedropper mode (virtual Alt) so the next canvas tap/drag
    ///   samples a color and automatically disarms on pointer up.
    pub fn touch_eyedropper_trigger(&mut self) {
        if self.touch_eyedropper_oneshot || self.touch_mod_alt {
            self.touch_mod_alt = false;
            self.touch_eyedropper_oneshot = false;
            self.active_doc_mut().mark_overlay_changed();
            return;
        }

        if let Some(pos) = self.live_hover_cursor {
            let doc = self.active_doc();
            let doc_w = doc.width as f64;
            let doc_h = doc.height as f64;
            if pos.x.is_finite()
                && pos.y.is_finite()
                && pos.x >= 0.0
                && pos.y >= 0.0
                && pos.x < doc_w
                && pos.y < doc_h
                && self.sample_eyedropper_at(pos)
            {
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
                self.active_doc_mut().mark_overlay_changed();
                return;
            }
        }

        self.touch_mod_alt = true;
        self.touch_eyedropper_oneshot = true;
        self.active_doc_mut().mark_overlay_changed();
    }

    #[inline]
    pub(super) fn touch_assist_signature(
        &self,
    ) -> (usize, bool, bool, i64, usize, bool, bool, bool, bool) {
        let doc = self.active_doc();
        (
            doc.polygon_selection_points.len(),
            doc.perspective_pen_preview.is_some(),
            doc.last_brush_anchor.is_some(),
            doc.active_curve_point_count(),
            doc.vector_pen.anchor_count(),
            doc.vector_pen.closed,
            self.touch_mod_shift,
            self.touch_mod_alt,
            self.touch_mod_ctrl,
        )
    }

    /// Close and commit an in-progress polygon selection (>= 3 vertices).
    pub fn commit_polygon_selection(&mut self) -> bool {
        if self.active_doc().polygon_selection_points.len() < 3 {
            return false;
        }
        let pts = self.active_doc().polygon_selection_points.clone();
        let additive = self.active_doc().polygon_selection_additive;
        let history_limit = self.prefs.history_limit as usize;
        let doc = self.active_doc_mut();
        doc.push_undo(history_limit);
        doc.set_selection_polygon(&pts, additive);
        doc.polygon_selection_points.clear();
        doc.polygon_selection_additive = false;
        doc.polygon_last_tap_ms = None;
        doc.polygon_last_tap_pos = None;
        doc.selection_preview = None;
        doc.mark_overlay_changed();
        if self.actions.is_recording_active() {
            let coords: Vec<[f64; 2]> = pts.iter().map(|p| [p.x, p.y]).collect();
            let points_json = serde_json::to_string(&coords).unwrap_or_else(|_| "[]".to_string());
            self.actions.record_command(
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
        }
        true
    }

    /// Pop the most recently placed vertex of an in-progress polygon selection.
    pub fn undo_polygon_selection_point(&mut self) -> bool {
        let doc = self.active_doc_mut();
        if doc.polygon_selection_points.pop().is_none() {
            return false;
        }
        doc.polygon_last_tap_ms = None;
        doc.polygon_last_tap_pos = doc.polygon_selection_points.last().copied();
        if doc.polygon_selection_points.is_empty() {
            doc.polygon_selection_additive = false;
            doc.selection_preview = None;
        } else {
            let pts = doc.polygon_selection_points.clone();
            let additive = doc.polygon_selection_additive;
            let last = *pts.last().unwrap();
            doc.selection_preview = Some(SelectionPreviewOverlay {
                shape: SelectionPreviewKind::Polygon,
                additive,
                subtract: false,
                fill: true,
                start: pts[0],
                end: last,
                closed: false,
                points: pts,
                hover: Some(last),
            });
        }
        doc.mark_overlay_changed();
        true
    }

    /// Cancel an in-progress polygon selection without altering the existing selection mask.
    pub fn cancel_polygon_selection(&mut self) -> bool {
        let doc = self.active_doc_mut();
        let had = !doc.polygon_selection_points.is_empty()
            || doc
                .selection_preview
                .as_ref()
                .is_some_and(|p| p.shape == SelectionPreviewKind::Polygon);
        if !had {
            return false;
        }
        doc.polygon_selection_points.clear();
        doc.polygon_selection_additive = false;
        doc.polygon_last_tap_ms = None;
        doc.polygon_last_tap_pos = None;
        if doc
            .selection_preview
            .as_ref()
            .is_some_and(|p| p.shape == SelectionPreviewKind::Polygon)
        {
            doc.selection_preview = None;
        }
        doc.mark_overlay_changed();
        true
    }

    /// Cancel a pending 1st start anchor of Perspective Pen.
    pub fn clear_perspective_pen_anchor(&mut self) -> bool {
        let doc = self.active_doc_mut();
        if doc.perspective_pen_preview.take().is_none() {
            return false;
        }
        doc.mark_overlay_changed();
        true
    }

    pub(super) fn commit_polygon_selection_tap(
        &mut self,
        pos: Point2,
        modifiers: u32,
        timestamp_ms: f64,
        history_limit: usize,
    ) -> bool {
        const CLOSE_THRESH: f64 = 8.0;
        const DOUBLE_TAP_MS: f64 = 300.0;
        let is_double_tap = self
            .active_doc()
            .polygon_last_tap_ms
            .map(|t| (timestamp_ms - t).abs() <= DOUBLE_TAP_MS)
            .unwrap_or(false)
            && self
                .active_doc()
                .polygon_last_tap_pos
                .map(|p| p.distance(pos) <= CLOSE_THRESH)
                .unwrap_or(false);
        if self.active_doc().polygon_selection_points.is_empty() {
            let additive = (self.selection_additive || (modifiers & MOD_SHIFT) != 0)
                && self.active_doc().selection_mask.is_some();
            let doc = self.active_doc_mut();
            doc.polygon_selection_additive = additive;
            doc.polygon_selection_points.push(pos);
            doc.polygon_last_tap_ms = Some(timestamp_ms);
            doc.polygon_last_tap_pos = Some(pos);
            doc.selection_preview = Some(SelectionPreviewOverlay {
                shape: SelectionPreviewKind::Polygon,
                additive,
                subtract: false,
                fill: true,
                start: pos,
                end: pos,
                closed: false,
                points: vec![pos],
                hover: Some(pos),
            });
            doc.mark_overlay_changed();
            return true;
        }
        let first = self.active_doc().polygon_selection_points[0];
        let close_to_first = first.distance(pos) <= CLOSE_THRESH;
        let count = self.active_doc().polygon_selection_points.len();
        if (is_double_tap || close_to_first) && count >= 3 {
            let mut pts = self.active_doc().polygon_selection_points.clone();
            if !close_to_first && pts.last().map(|p| p.distance(pos) > 1.0).unwrap_or(true) {
                pts.push(pos);
            }
            let additive = self.active_doc().polygon_selection_additive;
            let doc = self.active_doc_mut();
            doc.push_undo(history_limit);
            doc.set_selection_polygon(&pts, additive);
            doc.polygon_selection_points.clear();
            doc.polygon_selection_additive = false;
            doc.polygon_last_tap_ms = None;
            doc.polygon_last_tap_pos = None;
            doc.selection_preview = None;
            doc.mark_overlay_changed();
            if self.actions.is_recording_active() {
                let coords: Vec<[f64; 2]> = pts.iter().map(|p| [p.x, p.y]).collect();
                let points_json =
                    serde_json::to_string(&coords).unwrap_or_else(|_| "[]".to_string());
                self.actions.record_command(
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
            }
            return true;
        }
        let doc = self.active_doc_mut();
        doc.polygon_selection_points.push(pos);
        doc.polygon_last_tap_ms = Some(timestamp_ms);
        doc.polygon_last_tap_pos = Some(pos);
        let pts = doc.polygon_selection_points.clone();
        let additive = doc.polygon_selection_additive;
        doc.selection_preview = Some(SelectionPreviewOverlay {
            shape: SelectionPreviewKind::Polygon,
            additive,
            subtract: false,
            fill: true,
            start: pts[0],
            end: pos,
            closed: false,
            points: pts,
            hover: Some(pos),
        });
        doc.mark_overlay_changed();
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn execute_brush_shift_line(
        &mut self,
        tool: CanvasTool,
        layer_id: String,
        anchor: Point2,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        pressure_source: PressureSource,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        is_3d_layer: bool,
        history_limit: usize,
    ) -> bool {
        let base_diam = if tool == CanvasTool::Eraser {
            self.prefs.eraser_stroke_width
        } else {
            self.prefs.pen_stroke_width
        };
        let r = ((base_diam * 0.5) * pressure.clamp(0.05, 1.0)).max(0.5) as f32;
        let brush_tip = self.resolve_active_brush_tip();
        let custom_mask = brush_tip.as_ref().map(|t| t.custom_mask.clone());
        let masked_custom_mask = self.resolve_active_masked_brush_mask();
        let pattern_raster = self.resolve_active_pattern_raster();
        let assets = BrushRenderAssets {
            masked_custom_mask: masked_custom_mask
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            pattern_raster: pattern_raster
                .as_ref()
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            rgba_tip: brush_tip
                .as_ref()
                .and_then(|t| t.rgba_tip.as_ref())
                .map(|(w, h, d)| (*w, *h, d.as_slice())),
            extra_masks: brush_tip
                .as_ref()
                .filter(|t| !t.extra_masks.is_empty())
                .map(|t| t.extra_masks.as_slice()),
            frame_selection_mode: brush_tip
                .as_ref()
                .map(|t| t.frame_selection_mode)
                .unwrap_or(0),
        };
        let max_seg = (base_diam * 0.5).clamp(2.0, 6.0);
        let pts = ShapeGenerator::densify_polyline(&[anchor, pos], max_seg);
        if is_3d_layer {
            let mode = Self::scene3d_proxy_mode_for_tool(&tool, is_erase, params.smudge_enabled);
            self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode);
        }
        self.active_doc_mut()
            .begin_tile_undo(&layer_id, history_limit);
        if pts.len() < 2 {
            self.draw_brush_stamp_sym(
                &layer_id,
                pos.x as f32,
                pos.y as f32,
                r,
                primary_color,
                params,
                is_erase,
                custom_mask.as_ref(),
                1,
                assets,
            );
        } else {
            let mut batch = Vec::new();
            let mut residual = 0.0f32;
            let cm_dims = custom_mask.as_ref().map(|(w, h, _)| (*w, *h));
            for (i, seg) in pts.windows(2).enumerate() {
                cpu_brush_sample_segment_points_with_residual(
                    &mut batch,
                    seg[0].x as f32,
                    seg[0].y as f32,
                    seg[1].x as f32,
                    seg[1].y as f32,
                    r,
                    r,
                    params.shape,
                    i == 0,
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
            let end_step = (r.abs().max(0.5) * 2.0 * params.spacing.clamp(0.02, 2.5)).max(0.35);
            if params.is_hollow_active(is_erase) {
                if residual >= (end_step * 0.25).min(0.5) {
                    batch.push(StampPoint {
                        x: pos.x as f32,
                        y: pos.y as f32,
                        radius: r,
                        alpha: 1.0,
                        rot_sin: 0.0,
                        rot_cos: 1.0,
                    });
                }
                self.render_hollow_stroke_points_sym(
                    &layer_id,
                    &batch,
                    primary_color,
                    params,
                    custom_mask.as_ref(),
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
                    custom_mask.as_ref(),
                    assets,
                );
                if residual >= (end_step * 0.25).min(0.5) {
                    self.draw_brush_stamp_sym(
                        &layer_id,
                        pos.x as f32,
                        pos.y as f32,
                        r,
                        primary_color,
                        params,
                        is_erase,
                        custom_mask.as_ref(),
                        (pts.len() as u32).wrapping_add(1),
                        assets,
                    );
                }
            }
        }
        self.finish_stroke_undo_or_3d_proxy(&layer_id, true, history_limit);
        if self.actions.is_tool_recording_active() {
            let rec_p = if pressure_source.enabled() {
                raw_pressure.clamp(0.05, 1.0)
            } else {
                1.0
            };
            let hardness = self.effective_brush_preset().hardness;
            let opacity = Self::stroke_color_opacity(primary_color);
            let meta = self.build_stroke_record_meta(&tool, true);
            self.actions.record_brush_stroke_with_meta(
                &tool,
                vec![
                    misa_rin_formats::actions::RecordedStrokePoint {
                        x: anchor.x,
                        y: anchor.y,
                        pressure: rec_p,
                        tilt_x,
                        tilt_y,
                        dt_ms: 0.0,
                    },
                    misa_rin_formats::actions::RecordedStrokePoint {
                        x: pos.x,
                        y: pos.y,
                        pressure: rec_p,
                        tilt_x,
                        tilt_y,
                        dt_ms: 16.0,
                    },
                ],
                primary_color,
                base_diam,
                opacity,
                hardness,
                is_erase,
                meta,
            );
        }
        self.active_doc_mut().last_brush_anchor = Some(pos);
        self.schedule_thumbnail_refresh();
        true
    }

    pub(super) fn apply_text_interior_tap(
        &mut self,
        pos: Point2,
        shift: bool,
        enter_selecting: bool,
    ) -> bool {
        if !self.text_tool.session_active {
            return false;
        }
        if self.text_editor.has_preedit() {
            self.commit_preedit_into_text();
            self.rebuild_active_text_preview();
        }
        let geom_opt = self.ensure_text_geometry();
        let (dx, dy) = self.active_text_drag_offset();
        if let Some(geom) = geom_opt {
            let hit_geom = self.text_editor.geometry.as_ref().unwrap_or(&geom);
            let raw_off = hit_geom.hit_test_canvas(pos.x as f32 - dx, pos.y as f32 - dy);
            let offset = TextEditorState::clamp_char_boundary(&self.text_tool.text, raw_off);
            if shift {
                self.text_editor.cursor_byte = offset;
            } else {
                self.text_editor.anchor_byte = offset;
                self.text_editor.cursor_byte = offset;
            }
            self.text_editor.preferred_axis = None;
            self.text_editor.bump_caret_rev();
        }
        self.text_editor.pointer_mode = if enter_selecting {
            TextPointerMode::Selecting
        } else {
            TextPointerMode::Idle
        };
        self.text_editor.hover_cursor = "ibeam";
        self.active_doc_mut().mark_overlay_changed();
        true
    }

    pub(super) fn apply_text_layer_tap(
        &mut self,
        hit_id: &str,
        is_locked: bool,
        pos: Point2,
        enter_selecting: bool,
    ) -> bool {
        if is_locked {
            self.status_notice = "该文本图层已锁定，无法编辑".to_string();
            return true;
        }
        if let Err(err) = self.begin_edit_text_layer(hit_id) {
            self.status_notice = err;
            return true;
        }
        if let Some(geom) = self.ensure_text_geometry() {
            let raw_off = geom.hit_test_canvas(pos.x as f32, pos.y as f32);
            let offset = TextEditorState::clamp_char_boundary(&self.text_tool.text, raw_off);
            self.text_editor.anchor_byte = offset;
            self.text_editor.cursor_byte = offset;
            self.text_editor.preferred_axis = None;
            self.text_editor.bump_caret_rev();
        }
        self.text_editor.pointer_mode = if enter_selecting {
            TextPointerMode::Selecting
        } else {
            TextPointerMode::Idle
        };
        self.text_editor.hover_cursor = "ibeam";
        self.active_doc_mut().mark_overlay_changed();
        true
    }

    pub(super) fn apply_text_blank_tap(&mut self, pos: Point2, enter_creating_box: bool) -> bool {
        let _ = self.commit_text_session();
        self.text_tool.session_active = true;
        self.text_tool.session_seq = self.text_tool.session_seq.saturating_add(1);
        self.text_tool.editing_layer_id = None;
        self.text_tool.text.clear();
        self.text_tool.origin_x = pos.x;
        self.text_tool.origin_y = pos.y;
        self.text_tool.rotation_deg = 0.0;
        self.text_tool.box_width = None;
        self.text_tool.box_height = None;
        self.text_tool.is_box_mode = false;
        self.hover_text_layer_id = None;
        self.text_editor.reset_for_text("", false);
        self.text_editor.pointer_mode = if enter_creating_box {
            TextPointerMode::CreatingBox {
                start: pos,
                current: pos,
                is_box: false,
            }
        } else {
            TextPointerMode::Idle
        };
        self.rebuild_active_text_preview();
        self.text_drag_start_origin = pos;
        self.sync_text_editing_flag();
        true
    }
}
