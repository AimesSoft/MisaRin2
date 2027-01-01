//! Pointer-down handlers for non-freehand canvas tools (nav, eyedropper, fills, paths, selection, text, layer, shape).

use super::*;

impl CoreState {
    #[cfg_attr(target_family = "wasm", inline(never))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pointer_down_non_freehand_tool(
        &mut self,
        tool: CanvasTool,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        pressure_source: PressureSource,
        device_type: u32,
        modifiers: u32,
        hardware_modifiers: u32,
        timestamp_ms: f64,
        params: BrushDrawParams,
        primary_color: u32,
        is_erase: bool,
        history_limit: usize,
    ) -> bool {
        #[cfg_attr(target_family = "wasm", inline(never))]
        #[cfg_attr(not(target_family = "wasm"), inline(always))]
        fn run_tool_handler<T>(handle: impl FnOnce() -> T) -> T {
            handle()
        }

        match tool {
            CanvasTool::Hand => run_tool_handler(|| {
                let session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Rotate => run_tool_handler(|| {
                let (w, h) = (
                    self.active_doc().width as f64,
                    self.active_doc().height as f64,
                );
                let center = Point2::new(w * 0.5, h * 0.5);
                let mut session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                if pos.distance(center) >= 4.0 {
                    session.rotate_anchor_angle = Some((pos.y - center.y).atan2(pos.x - center.x));
                }
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Eyedropper => run_tool_handler(|| {
                let backup = EyedropperCancelSnapshot {
                    primary_color: self.prefs.primary_color,
                    primary_hue_deg: self.primary_hue_deg,
                    eraser_mode: self.prefs.brush_tools_eraser_mode,
                    recent_colors_argb: self.recent_colors_argb.clone(),
                    status_notice: self.status_notice.clone(),
                    text_draft_snapshot: self
                        .text_tool
                        .session_active
                        .then(|| self.capture_text_draft_snapshot()),
                    text_undo_len: self.text_editor.undo_stack.len(),
                };
                let mut session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                session.eyedropper_backup = Some(backup);
                self.active_doc_mut().active_stroke = Some(session);
                self.sample_eyedropper_at(pos)
            }),
            CanvasTool::Bucket => run_tool_handler(|| {
                if device_type == DEVICE_TOUCH {
                    let session = self.build_pending_touch_session(
                        pos,
                        timestamp_ms,
                        PressureSource::Constant,
                        primary_color,
                        PendingTouchAction::Bucket {
                            down_pos: pos,
                            max_move_dist: 0.0,
                        },
                    );
                    self.active_doc_mut().active_stroke = Some(session);
                    return false;
                }
                let is_3d_layer = self
                    .active_doc()
                    .selected_layer()
                    .is_some_and(|l| l.scene_3d.is_some());
                if !is_erase
                    && !is_3d_layer
                    && self.prefs.bucket_texture == BucketTexturePreference::Plaid
                    && self.bucket_plaid_available()
                {
                    return self.begin_bucket_drag_at(pos, primary_color, history_limit);
                }
                self.execute_bucket_fill_at(pos, primary_color, is_erase, history_limit)
            }),
            CanvasTool::MagicWand => run_tool_handler(|| {
                let additive = self.selection_additive || (hardware_modifiers & MOD_SHIFT) != 0;
                if device_type == DEVICE_TOUCH {
                    let session = self.build_pending_touch_session(
                        pos,
                        timestamp_ms,
                        PressureSource::Constant,
                        primary_color,
                        PendingTouchAction::MagicWand {
                            down_pos: pos,
                            max_move_dist: 0.0,
                            additive,
                        },
                    );
                    self.active_doc_mut().active_stroke = Some(session);
                    return false;
                }
                self.execute_magic_wand_at(pos, additive, history_limit)
            }),
            CanvasTool::PerspectivePen => run_tool_handler(|| {
                if device_type == DEVICE_TOUCH {
                    let prev_preview = self.active_doc().perspective_pen_preview.clone();
                    let session = self.build_pending_touch_session(
                        pos,
                        timestamp_ms,
                        pressure_source,
                        primary_color,
                        PendingTouchAction::PerspectivePenTap {
                            pressure,
                            raw_pressure,
                            tilt_x,
                            tilt_y,
                            prev_preview,
                        },
                    );
                    self.active_doc_mut().active_stroke = Some(session);
                    return false;
                }
                self.execute_perspective_pen_tap(
                    pos,
                    pressure,
                    raw_pressure,
                    tilt_x,
                    tilt_y,
                    pressure_source,
                    params,
                    primary_color,
                    is_erase,
                    history_limit,
                )
            }),
            CanvasTool::CurvePen => run_tool_handler(|| {
                // Cmd/Ctrl + click disconnects active anchor cleanly.
                if (modifiers & (MOD_META | MOD_CTRL)) != 0
                    && (self.active_doc().curve_pen_state.anchor.is_some()
                        || self.active_doc().curve_pen_state.placing_segment)
                {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state = CurvePenInteractiveState::default();
                    doc.curve_pen.clear();
                    doc.mark_overlay_changed();
                    self.status_notice = "已断开曲线笔锚点".to_string();
                    return true;
                }
                // Rapid double-click finishes the active curve chain without stamping or creating undo.
                let zoom = self.active_doc().view_zoom.max(0.25);
                let dbl_dist = 10.0 / zoom;
                let is_double_click = {
                    let cs = &self.active_doc().curve_pen_state;
                    cs.anchor.is_some()
                        && cs
                            .last_commit_ms
                            .is_some_and(|t| (timestamp_ms - t).abs() <= 320.0)
                        && cs
                            .last_commit_pos
                            .is_some_and(|p| p.distance(pos) <= dbl_dist)
                };
                if is_double_click {
                    if device_type == DEVICE_TOUCH {
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            PressureSource::Constant,
                            primary_color,
                            PendingTouchAction::CurvePenFinishChain,
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state = CurvePenInteractiveState::default();
                    doc.curve_pen.clear();
                    doc.mark_overlay_changed();
                    self.status_notice = "已完成曲线落笔".to_string();
                    return true;
                }
                let current_anchor = self.active_doc().curve_pen_state.anchor;
                if current_anchor.is_none() {
                    if device_type == DEVICE_TOUCH {
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            pressure_source,
                            primary_color,
                            PendingTouchAction::CurvePenFirstTap {
                                pressure,
                                raw_pressure,
                                tilt_x,
                                tilt_y,
                            },
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    return self.execute_curve_pen_first_tap(
                        pos,
                        pressure,
                        raw_pressure,
                        tilt_x,
                        tilt_y,
                        pressure_source,
                        timestamp_ms,
                        params,
                        primary_color,
                        is_erase,
                        history_limit,
                    );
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
                    if device_type == DEVICE_TOUCH {
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            PressureSource::Constant,
                            primary_color,
                            PendingTouchAction::TextLayerGuard { down_pos: pos },
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                if self.guard_active_scene3d_missing()
                    || self.guard_active_scene3d_sublayer_locked()
                {
                    return true;
                }
                self.active_doc_mut().perspective.reset_lock();
                let snapped = self
                    .active_doc_mut()
                    .perspective
                    .snap_stroke_point(pos, current_anchor);
                let base_r = (self.prefs.pen_stroke_width * 0.5).max(0.5);
                // 2nd+ press: begin bending quadratic Bézier segment from anchor -> snapped.
                let start = current_anchor.unwrap();
                let ctrl =
                    CurvePenPath::compute_quadratic_control_point(start, snapped, Point2::ZERO);
                let bounds = CanvasBounds::new(
                    self.active_doc().width as f64,
                    self.active_doc().height as f64,
                );
                let sampled =
                    CurvePenPath::sample_quadratic_segment(start, ctrl, snapped, 2.5, Some(bounds));
                let preview_points: Vec<Point2> = sampled.iter().map(|s| s.position).collect();
                {
                    let doc = self.active_doc_mut();
                    doc.curve_pen_state.pending_end = Some(snapped);
                    doc.curve_pen_state.drag_origin = Some(snapped);
                    doc.curve_pen_state.drag_delta = Point2::ZERO;
                    doc.curve_pen_state.control_point = Some(ctrl);
                    doc.curve_pen_state.preview_points = preview_points;
                    doc.curve_pen_state.placing_segment = true;
                    doc.mark_overlay_changed();
                }
                let custom_mask = self.resolve_active_custom_brush_mask();
                let session = self.build_new_stroke_session(
                    layer_id,
                    is_erase,
                    snapped,
                    (base_r as f32).max(0.5),
                    base_r,
                    timestamp_ms,
                    pressure_source,
                    primary_color,
                    custom_mask,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::VectorPen => run_tool_handler(|| {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let auto_add_delete = self.vector_pen_auto_add_delete;
                let backup = self.active_doc().vector_pen.clone();
                let changed = self.active_doc_mut().vector_pen.pointer_down(
                    pos,
                    zoom,
                    modifiers,
                    auto_add_delete,
                );
                if changed {
                    self.active_doc_mut().mark_overlay_changed();
                }
                if changed || self.active_doc().vector_pen.drag.is_some() {
                    let mut session = self.build_new_stroke_session(
                        String::new(),
                        false,
                        pos,
                        1.0,
                        1.0,
                        timestamp_ms,
                        PressureSource::Constant,
                        primary_color,
                        None,
                        None,
                        None,
                        None,
                        false,
                    );
                    session.vector_pen_backup = Some(backup);
                    self.active_doc_mut().active_stroke = Some(session);
                }
                changed
            }),
            CanvasTool::Selection => run_tool_handler(|| {
                if self.selection_shape == SelectionShape::Polygon {
                    if device_type == DEVICE_TOUCH {
                        let prev_preview = self.active_doc().selection_preview.clone();
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            PressureSource::Constant,
                            primary_color,
                            PendingTouchAction::PolygonTap {
                                modifiers: hardware_modifiers,
                                prev_preview,
                            },
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    return self.commit_polygon_selection_tap(
                        pos,
                        hardware_modifiers,
                        timestamp_ms,
                        history_limit,
                    );
                }

                // Rectangle / Ellipse selection: update ONLY `selection_preview` during drag.
                let additive = (self.selection_additive || (hardware_modifiers & MOD_SHIFT) != 0)
                    && self.active_doc().selection_mask.is_some();
                let shape = self.selection_shape.clone();
                let preview_pts = Self::build_selection_preview_points(&shape, pos, pos);
                {
                    let doc = self.active_doc_mut();
                    doc.selection_preview = Some(SelectionPreviewOverlay {
                        shape: SelectionPreviewKind::from(shape),
                        additive,
                        subtract: false,
                        fill: true,
                        start: pos,
                        end: pos,
                        closed: true,
                        points: preview_pts,
                        hover: None,
                    });
                    doc.mark_overlay_changed();
                }
                let mut session = self.build_new_stroke_session(
                    String::new(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                session.selection_additive_drag = additive;
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Lasso | CanvasTool::EncloseFill => run_tool_handler(|| {
                let painting = tool == CanvasTool::EncloseFill;
                if painting {
                    let Some(idx) = self.active_doc().selected_layer_index() else {
                        return false;
                    };
                    let doc = self.active_doc();
                    let layer = &doc.layers[idx];
                    if layer.is_group || doc.is_effective_locked(idx) {
                        return false;
                    }
                    if layer.text.is_some() {
                        self.trigger_text_layer_guard(Some(pos));
                        return true;
                    }
                    if self.guard_active_scene3d_missing()
                        || self.guard_active_scene3d_sublayer_locked()
                    {
                        return true;
                    }
                }
                let mut subtract = false;
                let mut additive = false;
                if !painting {
                    let bindings = &self.shortcut_profile.lasso;
                    let add_held = hardware_modifiers
                        & crate::shortcuts::lasso_modifier_bit(&bindings.add)
                        != 0;
                    let subtract_held = hardware_modifiers
                        & crate::shortcuts::lasso_modifier_bit(&bindings.subtract)
                        != 0;
                    // Leave the combined add+subtract gesture available for intersection.
                    if add_held && subtract_held {
                        return false;
                    }
                    if subtract_held {
                        subtract = true;
                    } else if add_held {
                        additive = true;
                    } else if self.selection_subtract {
                        subtract = true;
                    } else if self.selection_additive {
                        additive = true;
                    }
                    if subtract && self.active_doc().selection_mask.is_none() {
                        return false;
                    }
                }
                let fill = !painting && self.prefs.lasso_mask_enabled;
                {
                    let doc = self.active_doc_mut();
                    doc.selection_preview = Some(SelectionPreviewOverlay {
                        shape: SelectionPreviewKind::Lasso,
                        additive,
                        subtract,
                        fill,
                        start: pos,
                        end: pos,
                        closed: false,
                        points: vec![pos],
                        hover: None,
                    });
                    doc.mark_overlay_changed();
                }
                let mut session = self.build_new_stroke_session(
                    if painting {
                        self.active_doc().selected_layer_id.clone()
                    } else {
                        String::new()
                    },
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                session.selection_additive_drag = additive;
                session.selection_subtract_drag = subtract;
                if painting {
                    let mut settings = self.prefs.enclose;
                    if modifiers & MOD_SHIFT != 0 {
                        settings.mode = match settings.mode {
                            ModePref::Enclose => ModePref::Cross,
                            ModePref::Cross => ModePref::Enclose,
                        };
                    }
                    session.enclose_settings = Some(settings);
                    if settings.mode == ModePref::Cross {
                        let doc = self.active_doc_mut();
                        session.cross_fill = doc.prepare_cross_fill(settings);
                        if let Some(cross) = &mut session.cross_fill
                            && let Some(rect) = cross.extend([pos.x, pos.y], [pos.x, pos.y])
                        {
                            doc.mark_selection_present_dirty(rect);
                        }
                    }
                }
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Text => run_tool_handler(|| {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let cmd_or_ctrl = (modifiers & (MOD_CTRL | MOD_META)) != 0;
                let shift = (modifiers & MOD_SHIFT) != 0;

                // Case 1: Active text session hit-testing (Rotate -> 8 Resize handles -> Border/Cmd+Interior Move -> Interior Caret/Select).
                if self.text_tool.session_active {
                    let geom_opt = self.ensure_text_geometry();
                    let (dx, dy) = self.active_text_drag_offset();
                    if let Some(geom) = geom_opt {
                        // 1a. Rotate handle
                        if let Some(handle) = self.text_editor.hit_test_handles(pos, zoom, dx, dy) {
                            if handle == TextHandleKind::Rotate {
                                self.text_editor.pointer_drag_initial_snapshot =
                                    Some(self.capture_text_draft_snapshot());
                                let c = geom
                                    .local_to_canvas(geom.box_width * 0.5, geom.box_height * 0.5);
                                let center = [(c[0] + dx) as f64, (c[1] + dy) as f64];
                                let start_angle = (pos.y - center[1]).atan2(pos.x - center[0]);
                                self.text_editor.pointer_mode = TextPointerMode::Rotating {
                                    center,
                                    start_angle_rad: start_angle,
                                    start_rotation_deg: self.text_tool.rotation_deg,
                                };
                                self.text_editor.hover_cursor = "rotate";
                                let session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                self.active_doc_mut().active_stroke = Some(session);
                                self.active_doc_mut().mark_overlay_changed();
                                return true;
                            }

                            // 1b. 8 resize handles
                            self.text_editor.pointer_drag_initial_snapshot =
                                Some(self.capture_text_draft_snapshot());
                            let bw = (geom.box_width as f64).max(1.0);
                            let bh = (geom.box_height as f64).max(1.0);
                            let anchor_local = resize_anchor_local(handle, bw, bh);
                            let ac = geom
                                .local_to_canvas(anchor_local[0] as f32, anchor_local[1] as f32);
                            let anchor_canvas = [(ac[0] + dx) as f64, (ac[1] + dy) as f64];
                            let is_corner = is_corner_handle(handle);
                            let scale_font = if !self.text_tool.is_box_mode {
                                is_corner
                            } else {
                                is_corner && cmd_or_ctrl
                            };
                            self.text_editor.pointer_mode = TextPointerMode::Resizing {
                                handle,
                                start_origin: Point2::new(
                                    self.text_tool.origin_x,
                                    self.text_tool.origin_y,
                                ),
                                start_box_w: bw,
                                start_box_h: bh,
                                start_font_size: self.text_tool.font_size.clamp(6.0, 1000.0),
                                start_rotation_deg: self.text_tool.rotation_deg,
                                start_is_box_mode: self.text_tool.is_box_mode,
                                start_box_width_opt: self.text_tool.box_width,
                                start_box_height_opt: self.text_tool.box_height,
                                anchor_local,
                                anchor_canvas,
                                scale_font,
                            };
                            self.text_editor.hover_cursor = crate::text_editor::cursor_for_handle(
                                handle,
                                self.text_tool.rotation_deg,
                            );
                            let session = self.build_new_stroke_session(
                                self.active_doc().selected_layer_id.clone(),
                                false,
                                pos,
                                1.0,
                                1.0,
                                timestamp_ms,
                                PressureSource::Constant,
                                primary_color,
                                None,
                                None,
                                None,
                                None,
                                false,
                            );
                            self.active_doc_mut().active_stroke = Some(session);
                            self.active_doc_mut().mark_overlay_changed();
                            return true;
                        }

                        // 1c & 1d. Border band or Interior hit
                        match self.text_editor.hit_test_box(pos, zoom, dx, dy) {
                            TextBoxHit::Border => {
                                self.text_editor.pointer_drag_initial_snapshot =
                                    Some(self.capture_text_draft_snapshot());
                                let start_origin =
                                    Point2::new(self.text_tool.origin_x, self.text_tool.origin_y);
                                self.text_drag_start_origin = start_origin;
                                self.text_editor.pointer_mode = TextPointerMode::Moving {
                                    start_pointer: pos,
                                    start_origin,
                                    moved: false,
                                };
                                self.text_editor.hover_cursor = "move";
                                let mut session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                session.text_drag_offset =
                                    Point2::new(start_origin.x - pos.x, start_origin.y - pos.y);
                                self.active_doc_mut().active_stroke = Some(session);
                                return true;
                            }
                            TextBoxHit::Interior if cmd_or_ctrl => {
                                self.text_editor.pointer_drag_initial_snapshot =
                                    Some(self.capture_text_draft_snapshot());
                                let start_origin =
                                    Point2::new(self.text_tool.origin_x, self.text_tool.origin_y);
                                self.text_drag_start_origin = start_origin;
                                self.text_editor.pointer_mode = TextPointerMode::Moving {
                                    start_pointer: pos,
                                    start_origin,
                                    moved: false,
                                };
                                self.text_editor.hover_cursor = "move";
                                let mut session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                session.text_drag_offset =
                                    Point2::new(start_origin.x - pos.x, start_origin.y - pos.y);
                                self.active_doc_mut().active_stroke = Some(session);
                                return true;
                            }
                            TextBoxHit::Interior => {
                                if device_type == DEVICE_TOUCH {
                                    let session = self.build_pending_touch_session(
                                        pos,
                                        timestamp_ms,
                                        PressureSource::Constant,
                                        primary_color,
                                        PendingTouchAction::TextInteriorTap {
                                            down_pos: pos,
                                            shift,
                                            moved: false,
                                        },
                                    );
                                    self.active_doc_mut().active_stroke = Some(session);
                                    return false;
                                }
                                let ok = self.apply_text_interior_tap(pos, shift, true);
                                let session = self.build_new_stroke_session(
                                    self.active_doc().selected_layer_id.clone(),
                                    false,
                                    pos,
                                    1.0,
                                    1.0,
                                    timestamp_ms,
                                    PressureSource::Constant,
                                    primary_color,
                                    None,
                                    None,
                                    None,
                                    None,
                                    false,
                                );
                                self.active_doc_mut().active_stroke = Some(session);
                                return ok;
                            }
                            TextBoxHit::Outside => {}
                        }
                    }
                }

                // Case 2: Hit-test existing visible text layers top-to-bottom (including locked check).
                if let Some((hit_id, is_locked)) = self.active_doc().hit_test_text_layer_any(pos) {
                    if device_type == DEVICE_TOUCH {
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            PressureSource::Constant,
                            primary_color,
                            PendingTouchAction::TextLayerTap {
                                down_pos: pos,
                                hit_id,
                                is_locked,
                                moved: false,
                            },
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    let ok = self.apply_text_layer_tap(&hit_id, is_locked, pos, true);
                    if !is_locked && self.text_tool.session_active {
                        let session = self.build_new_stroke_session(
                            self.active_doc().selected_layer_id.clone(),
                            false,
                            pos,
                            1.0,
                            1.0,
                            timestamp_ms,
                            PressureSource::Constant,
                            self.prefs.primary_color,
                            None,
                            None,
                            None,
                            None,
                            false,
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                    }
                    return ok;
                }

                // Case 3: Clicked blank canvas -> commit previous session (silently cancels if empty),
                // open a fresh empty text session, and enter CreatingBox (point text on click, area box on drag).
                if device_type == DEVICE_TOUCH {
                    let session = self.build_pending_touch_session(
                        pos,
                        timestamp_ms,
                        PressureSource::Constant,
                        primary_color,
                        PendingTouchAction::TextBlankTap {
                            down_pos: pos,
                            moved: false,
                        },
                    );
                    self.active_doc_mut().active_stroke = Some(session);
                    return false;
                }
                let ok = self.apply_text_blank_tap(pos, true);
                let session = self.build_new_stroke_session(
                    self.active_doc().selected_layer_id.clone(),
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                ok
            }),
            CanvasTool::LayerAdjust => run_tool_handler(|| {
                let doc = self.active_doc();
                if doc.selection_mask.is_some()
                    && doc.selected_layer_index().is_some_and(|i| {
                        doc.layers[i].text.is_some() && !doc.is_effective_locked(i)
                    })
                {
                    if device_type == DEVICE_TOUCH {
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            PressureSource::Constant,
                            primary_color,
                            PendingTouchAction::TextLayerGuard { down_pos: pos },
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                let ids = doc.effective_selected_layer_ids();
                let crop_outside = self.prefs.layer_adjust_crop_outside;
                let doc = self.active_doc_mut();
                if !doc.begin_layers_adjust_preview(&ids, crop_outside) {
                    return false;
                }
                let preview = doc.layer_adjust_preview.as_ref().unwrap();
                let primary_id = if preview.contains_layer(&doc.selected_layer_id) {
                    doc.selected_layer_id.clone()
                } else {
                    preview.layer_id.clone()
                };
                let session = self.build_new_stroke_session(
                    primary_id,
                    false,
                    pos,
                    1.0,
                    1.0,
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            CanvasTool::Shape => run_tool_handler(|| {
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
                    if device_type == DEVICE_TOUCH {
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            PressureSource::Constant,
                            primary_color,
                            PendingTouchAction::TextLayerGuard { down_pos: pos },
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    self.trigger_text_layer_guard(Some(pos));
                    return true;
                }
                if self.guard_active_scene3d_missing()
                    || self.guard_active_scene3d_sublayer_locked()
                {
                    return true;
                }
                self.active_doc_mut().perspective.reset_lock();
                let variant = self.shape_variant.clone();
                let filled = self.prefs.shape_tool_fill_enabled;
                let width = self.prefs.pen_stroke_width;
                {
                    let doc = self.active_doc_mut();
                    doc.shape_preview = Some(ShapePreviewOverlay {
                        variant,
                        filled,
                        start: pos,
                        end: pos,
                        stroke_width: width,
                        color_argb: primary_color,
                        points: Vec::new(),
                    });
                    doc.mark_overlay_changed();
                }
                let session = self.build_new_stroke_session(
                    layer_id,
                    is_erase,
                    pos,
                    (width * 0.5).max(0.5) as f32,
                    (width * 0.5).max(0.5),
                    timestamp_ms,
                    PressureSource::Constant,
                    primary_color,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
                self.active_doc_mut().active_stroke = Some(session);
                true
            }),
            _ => unreachable!("freehand tools handled in pointer_down_impl"),
        }
    }
}
