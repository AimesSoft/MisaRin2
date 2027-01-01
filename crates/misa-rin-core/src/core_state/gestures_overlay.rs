//! Canvas viewport fitting, multi-touch/Apple Pencil gesture handling, and native overlay JSON builder.

use super::*;

impl CoreState {
    /// Automatically fit the active document centered inside `(view_w, view_h)` on first open
    /// or canvas dimension change, without overriding any user-initiated zoom/pan/rotate.
    pub fn fit_active_view_to_viewport(&mut self, view_w: f64, view_h: f64) -> bool {
        if !view_w.is_finite() || !view_h.is_finite() || view_w <= 64.0 || view_h <= 64.0 {
            return false;
        }
        let next_w = view_w + self.canvas_ruler_px;
        let next_h = view_h + self.canvas_ruler_px;
        if !self.canvas_viewport_explicit
            || (self.canvas_view_w - next_w).abs() > 0.5
            || (self.canvas_view_h - next_h).abs() > 0.5
        {
            self.canvas_view_w = next_w;
            self.canvas_view_h = next_h;
        }
        let doc = self.active_doc_mut();
        if doc.view_user_adjusted || doc.view_auto_fitted {
            return false;
        }
        if (doc.view_zoom - 1.0).abs() > 1e-4
            || doc.view_pan_x.abs() > 1e-4
            || doc.view_pan_y.abs() > 1e-4
            || doc.view_rotation_deg.abs() > 1e-4
        {
            doc.view_user_adjusted = true;
            return false;
        }
        let avail_w = (view_w - 64.0).max(64.0);
        let avail_h = (view_h - 64.0).max(64.0);
        let fit_zoom = (avail_w / (doc.width.max(1) as f64))
            .min(avail_h / (doc.height.max(1) as f64))
            .clamp(0.15, 1.0);
        doc.view_zoom = fit_zoom;
        doc.view_pan_x = 0.0;
        doc.view_pan_y = 0.0;
        doc.view_rotation_deg = 0.0;
        doc.view_auto_fitted = true;
        self.bridge_mutated = true;
        true
    }

    /// Handle multi-touch & Apple Pencil gestures from `native_bridge` (default focal point = center `(0, 0)`).
    pub fn handle_gesture(
        &mut self,
        kind: u32,
        scale: f64,
        rotation_rad: f64,
        dx: f64,
        dy: f64,
    ) -> bool {
        self.handle_gesture_at(kind, scale, rotation_rad, dx, dy, 0.0, 0.0)
    }

    /// Handle multi-touch / trackpad / mouse-wheel / screen-space Hand & Rotate gestures
    /// anchored at viewport-center-relative focal point `(focal_dx, focal_dy)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_gesture_at(
        &mut self,
        kind: u32,
        scale: f64,
        rotation_rad: f64,
        dx: f64,
        dy: f64,
        focal_dx: f64,
        focal_dy: f64,
    ) -> bool {
        let rotation_rad = if self.crop.is_some() {
            0.
        } else {
            rotation_rad
        };
        let changed = match kind {
            GESTURE_PINCH_PAN_ROTATE => {
                let doc = self.active_doc_mut();
                let old_zoom = doc.view_zoom.max(0.05);
                let new_zoom = if scale.is_finite() && scale > 0.0 {
                    (old_zoom * scale).clamp(0.05, 64.0)
                } else {
                    old_zoom
                };
                let ratio = new_zoom / old_zoom;
                doc.view_zoom = new_zoom;

                let fx = if focal_dx.is_finite() { focal_dx } else { 0.0 };
                let fy = if focal_dy.is_finite() { focal_dy } else { 0.0 };
                let mut rx = doc.view_pan_x - fx;
                let mut ry = doc.view_pan_y - fy;

                if rotation_rad.is_finite() && rotation_rad.abs() > 1e-6 {
                    let (sin_r, cos_r) = rotation_rad.sin_cos();
                    let rrx = rx * cos_r - ry * sin_r;
                    let rry = rx * sin_r + ry * cos_r;
                    rx = rrx;
                    ry = rry;

                    let mut deg =
                        (doc.view_rotation_deg + rotation_rad.to_degrees()).rem_euclid(360.0);
                    if deg > 180.0 {
                        deg -= 360.0;
                    }
                    doc.view_rotation_deg = deg;
                }

                let pan_dx = if dx.is_finite() { dx } else { 0.0 };
                let pan_dy = if dy.is_finite() { dy } else { 0.0 };
                doc.view_pan_x = (fx + pan_dx + rx * ratio).clamp(-1e6, 1e6);
                doc.view_pan_y = (fy + pan_dy + ry * ratio).clamp(-1e6, 1e6);
                doc.view_user_adjusted = true;
                true
            }
            GESTURE_TWO_FINGER_TAP_UNDO => self.perform_undo(),
            GESTURE_THREE_FINGER_TAP_REDO => self.perform_redo(),
            GESTURE_TWO_FINGER_FLICK_RESET => {
                let crop_rotation = self.crop_view_rotation();
                let doc = self.active_doc_mut();
                doc.view_zoom = 1.0;
                doc.view_pan_x = 0.0;
                doc.view_pan_y = 0.0;
                doc.view_rotation_deg = crop_rotation;
                doc.view_user_adjusted = true;
                self.status_notice = "视图已复位".to_string();
                true
            }
            GESTURE_PENCIL_DOUBLE_TAP => self.handle_pencil_interaction(
                PENCIL_INTERACTION_DOUBLE_TAP,
                PENCIL_PHASE_ENDED,
                PENCIL_ACTION_DEFAULT,
                false,
                self.hover_x,
                self.hover_y,
                self.hover_z,
                -1.0,
                -1.0,
                self.hover_barrel_rotation_deg,
            ),
            GESTURE_PENCIL_SQUEEZE => self.handle_pencil_interaction(
                PENCIL_INTERACTION_SQUEEZE,
                PENCIL_PHASE_ENDED,
                PENCIL_ACTION_DEFAULT,
                false,
                self.hover_x,
                self.hover_y,
                self.hover_z,
                -1.0,
                -1.0,
                self.hover_barrel_rotation_deg,
            ),
            _ => false,
        };
        if changed {
            let is_pure_pan = kind == GESTURE_PINCH_PAN_ROTATE
                && (scale - 1.0).abs() < 1e-6
                && rotation_rad.abs() < 1e-6;
            if !is_pure_pan {
                self.bridge_mutated = true;
            }
        }
        changed
    }

    /// Map a protocol `PencilAction` to its numeric FFI code.
    pub fn pencil_action_to_code(action: &PencilAction) -> u32 {
        match action {
            PencilAction::Default => PENCIL_ACTION_DEFAULT,
            PencilAction::SwitchEraser => PENCIL_ACTION_SWITCH_ERASER,
            PencilAction::SwitchPrevious => PENCIL_ACTION_SWITCH_PREVIOUS,
            PencilAction::ToggleColorPanel => PENCIL_ACTION_TOGGLE_COLOR_PANEL,
            PencilAction::Undo => PENCIL_ACTION_UNDO,
            PencilAction::Eyedropper => PENCIL_ACTION_EYEDROPPER,
            PencilAction::Ignore => PENCIL_ACTION_IGNORE,
        }
    }

    /// Map a numeric FFI code to a protocol `PencilAction`.
    pub fn pencil_action_from_code(code: u32) -> PencilAction {
        match code {
            PENCIL_ACTION_SWITCH_ERASER => PencilAction::SwitchEraser,
            PENCIL_ACTION_SWITCH_PREVIOUS => PencilAction::SwitchPrevious,
            PENCIL_ACTION_TOGGLE_COLOR_PANEL => PencilAction::ToggleColorPanel,
            PENCIL_ACTION_UNDO => PencilAction::Undo,
            PENCIL_ACTION_EYEDROPPER => PencilAction::Eyedropper,
            PENCIL_ACTION_IGNORE => PencilAction::Ignore,
            _ => PencilAction::Default,
        }
    }

    /// Handle Apple Pencil 2nd-gen Double-Tap and Apple Pencil Pro Squeeze interactions,
    /// optionally updating hover pose first.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pencil_interaction(
        &mut self,
        interaction_kind: u32,
        phase: u32,
        preferred_action: u32,
        has_hover_pose: bool,
        x: f64,
        y: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        barrel_rotation_deg: f64,
    ) -> bool {
        let kind_str = match interaction_kind {
            PENCIL_INTERACTION_DOUBLE_TAP => "double_tap",
            PENCIL_INTERACTION_SQUEEZE => "squeeze",
            _ => return false,
        };
        let phase_str = match phase {
            PENCIL_PHASE_BEGAN => "began",
            PENCIL_PHASE_CHANGED => "changed",
            PENCIL_PHASE_ENDED => "ended",
            PENCIL_PHASE_CANCELLED => "cancelled",
            _ => return false,
        };

        if has_hover_pose {
            if x.is_finite() && y.is_finite() {
                self.hover_x = x;
                self.hover_y = y;
                self.hover_active = true;
                self.last_hover_canvas_pos = Some(Point2::new(x, y));
                self.live_hover_cursor = Some(Point2::new(x, y));
            }
            if hover_z.is_finite() {
                self.hover_z = hover_z.clamp(0.0, 1.0);
            }
            if altitude_deg.is_finite() && altitude_deg >= 0.0 {
                let eff_alt = altitude_deg.clamp(0.0, 90.0);
                let eff_az = if azimuth_deg.is_finite() {
                    let wrapped = azimuth_deg.rem_euclid(360.0);
                    if wrapped >= 360.0 { 0.0 } else { wrapped }
                } else {
                    0.0
                };
                let (tx, ty) = altitude_azimuth_to_tilt(eff_alt, eff_az);
                self.hover_altitude_deg = eff_alt;
                self.hover_azimuth_deg = eff_az;
                self.hover_tilt_x = tx;
                self.hover_tilt_y = ty;
            }
            if barrel_rotation_deg.is_finite() {
                self.hover_barrel_rotation_deg = normalize_barrel_rotation_deg(barrel_rotation_deg);
            }
        }

        let explicit_action = Self::pencil_action_from_code(preferred_action);
        let resolved_action = match interaction_kind {
            PENCIL_INTERACTION_DOUBLE_TAP => {
                if explicit_action == PencilAction::Default {
                    match &self.apple_pencil_double_tap_action {
                        PencilAction::Default => PencilAction::SwitchEraser,
                        other => other.clone(),
                    }
                } else {
                    explicit_action
                }
            }
            PENCIL_INTERACTION_SQUEEZE => {
                if explicit_action == PencilAction::Default {
                    match &self.apple_pencil_squeeze_action {
                        PencilAction::Default => PencilAction::ToggleColorPanel,
                        other => other.clone(),
                    }
                } else {
                    explicit_action
                }
            }
            _ => return false,
        };

        let should_execute = match interaction_kind {
            PENCIL_INTERACTION_DOUBLE_TAP => phase == PENCIL_PHASE_ENDED,
            PENCIL_INTERACTION_SQUEEZE => match phase {
                PENCIL_PHASE_BEGAN | PENCIL_PHASE_CHANGED => {
                    self.stylus_squeeze_active = true;
                    false
                }
                PENCIL_PHASE_ENDED => {
                    self.stylus_squeeze_active = false;
                    true
                }
                PENCIL_PHASE_CANCELLED => {
                    self.stylus_squeeze_active = false;
                    false
                }
                _ => false,
            },
            _ => false,
        };

        if should_execute {
            let old_tool = self.active_tool.clone();
            match resolved_action {
                PencilAction::Default | PencilAction::Ignore => {}
                PencilAction::SwitchEraser => {
                    if self.active_tool == CanvasTool::Eraser {
                        self.previous_tool = CanvasTool::Eraser;
                        self.active_tool = self.previous_non_eraser_tool.clone();
                    } else {
                        self.previous_tool = self.active_tool.clone();
                        self.previous_non_eraser_tool = self.active_tool.clone();
                        self.active_tool = CanvasTool::Eraser;
                    }
                }
                PencilAction::SwitchPrevious => {
                    if self.previous_tool != self.active_tool {
                        let next = self.previous_tool.clone();
                        self.previous_tool = self.active_tool.clone();
                        if next != CanvasTool::Eraser {
                            self.previous_non_eraser_tool = next.clone();
                        }
                        self.active_tool = next;
                    } else if self.active_tool == CanvasTool::Eraser {
                        self.previous_tool = CanvasTool::Eraser;
                        self.active_tool = self.previous_non_eraser_tool.clone();
                    } else {
                        self.previous_tool = self.active_tool.clone();
                        self.previous_non_eraser_tool = self.active_tool.clone();
                        self.active_tool = CanvasTool::Eraser;
                    }
                }
                PencilAction::ToggleColorPanel => {
                    self.panels.color_panel_open = !self.panels.color_panel_open;
                }
                PencilAction::Undo => {
                    let _ = self.perform_undo();
                }
                PencilAction::Eyedropper => {
                    let doc_w = self.active_doc().width as f64;
                    let doc_h = self.active_doc().height as f64;
                    let in_bounds = has_hover_pose
                        && self.hover_x.is_finite()
                        && self.hover_y.is_finite()
                        && self.hover_x >= 0.0
                        && self.hover_y >= 0.0
                        && self.hover_x < doc_w
                        && self.hover_y < doc_h;
                    if in_bounds {
                        let _ = self.sample_eyedropper_at(Point2::new(self.hover_x, self.hover_y));
                    } else if self.active_tool != CanvasTool::Eyedropper {
                        self.previous_tool = self.active_tool.clone();
                        if self.active_tool != CanvasTool::Eraser {
                            self.previous_non_eraser_tool = self.active_tool.clone();
                        }
                        self.active_tool = CanvasTool::Eyedropper;
                    } else {
                        let next = self.previous_tool.clone();
                        self.previous_tool = CanvasTool::Eyedropper;
                        self.active_tool = next;
                    }
                }
            }
            if self.active_tool != old_tool {
                // Match toolbar switches. A latched straight-line modifier
                // must not invert the next fill gesture after a Pencil tap.
                self.clear_touch_modifiers();
            }
        }

        let action_str = match resolved_action {
            PencilAction::Default => "default",
            PencilAction::SwitchEraser => "switch_eraser",
            PencilAction::SwitchPrevious => "switch_previous",
            PencilAction::ToggleColorPanel => "toggle_color_panel",
            PencilAction::Undo => "undo",
            PencilAction::Eyedropper => "eyedropper",
            PencilAction::Ignore => "ignore",
        };
        self.stylus_last_interaction = format!("{kind_str}:{phase_str}:{action_str}");
        let diag = if has_hover_pose {
            format!(
                "PENCIL {kind_str} {phase_str} -> {action_str} ({:.1},{:.1}) z={:.2} roll={:.1}°",
                self.hover_x, self.hover_y, self.hover_z, self.hover_barrel_rotation_deg
            )
        } else {
            format!("PENCIL {kind_str} {phase_str} -> {action_str}")
        };
        self.push_stylus_diagnostic(&diag);
        self.bridge_mutated = true;
        self.active_doc_mut().mark_overlay_changed();
        true
    }

    /// Build lightweight JSON overlay drawing instructions for 120Hz `NativeView` rendering:
    /// active tool & cursor kind, marching-ants polygons, live selection/shape/perspective-pen/curve/text
    /// previews, 1/2/3-point perspective lines & VP handles, free-transform 10-handle quad,
    /// brush cursor diameter, pixel grid step, and view matrix.
    pub fn build_overlay_json(&self) -> String {
        let contours = self.visible_selection_contours();
        self.build_overlay_json_with_polygons(contours.as_ref().map_or(&[], |c| &c.polygons))
    }

    pub(crate) fn build_overlay_json_with_polygons(&self, ants: &[Vec<[u32; 2]>]) -> String {
        let doc = self.active_doc();

        let perspective_lines: Vec<serde_json::Value> =
            if doc.perspective.visible && doc.perspective.mode != CreativePerspectiveMode::Off {
                doc.perspective
                    .generate_guide_lines(doc.width as f64, doc.height as f64)
                    .into_iter()
                    .map(|seg| {
                        json!({
                            "x0": seg.start.x,
                            "y0": seg.start.y,
                            "x1": seg.end.x,
                            "y1": seg.end.y,
                            "is_horizon": seg.is_horizon,
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            };

        let mut perspective_handles = Vec::new();
        if doc.perspective.visible && doc.perspective.mode != CreativePerspectiveMode::Off {
            perspective_handles
                .push(json!({"id": "vp1", "x": doc.perspective.vp1.x, "y": doc.perspective.vp1.y}));
            if doc.perspective.mode != CreativePerspectiveMode::OnePoint {
                if let Some(vp2) = doc.perspective.vp2 {
                    perspective_handles.push(json!({"id": "vp2", "x": vp2.x, "y": vp2.y}));
                }
            }
            if doc.perspective.mode == CreativePerspectiveMode::ThreePoint {
                if let Some(vp3) = doc.perspective.vp3 {
                    perspective_handles.push(json!({"id": "vp3", "x": vp3.x, "y": vp3.y}));
                }
            }
        }

        let free_transform = doc.free_transform.as_ref().map(|ft| {
            let corners = ft.state.corners();
            let rot_dist = ft.state.rotation_handle_distance(doc.view_zoom);
            let handles: Vec<serde_json::Value> = [
                misa_rin_creative::FreeTransformHandle::TopLeft,
                misa_rin_creative::FreeTransformHandle::Top,
                misa_rin_creative::FreeTransformHandle::TopRight,
                misa_rin_creative::FreeTransformHandle::Right,
                misa_rin_creative::FreeTransformHandle::BottomRight,
                misa_rin_creative::FreeTransformHandle::Bottom,
                misa_rin_creative::FreeTransformHandle::BottomLeft,
                misa_rin_creative::FreeTransformHandle::Left,
                misa_rin_creative::FreeTransformHandle::Rotation,
            ]
            .into_iter()
            .map(|h| {
                let pt = ft.state.handle_position(h, Some(rot_dist));
                json!({"kind": format!("{h:?}"), "x": pt.x, "y": pt.y})
            })
            .collect();
            json!({
                "active": true,
                "corners": corners.iter().map(|c| [c.x, c.y]).collect::<Vec<_>>(),
                "handles": handles,
            })
        });

        let curve_points: Vec<serde_json::Value> = doc
            .curve_pen
            .points()
            .iter()
            .map(|pt| json!({"x": pt.position.x, "y": pt.position.y, "pressure": pt.pressure}))
            .collect();

        let curve_pen = {
            let cs = &doc.curve_pen_state;
            let active = cs.anchor.is_some() || cs.placing_segment;
            json!({
                "active": active,
                "placing": cs.placing_segment,
                "anchor": cs.anchor.map(|p| [p.x, p.y]),
                "end": cs.pending_end.map(|p| [p.x, p.y]),
                "control": cs.control_point.map(|p| [p.x, p.y]),
                "preview_points": cs.preview_points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
            })
        };

        let vector_pen = doc.vector_pen.to_overlay_json(
            self.active_tool == CanvasTool::VectorPen,
            self.vector_pen_rubber_band,
        );

        let preview = doc
            .selection_preview
            .as_ref()
            .filter(|_| self.active_tool != CanvasTool::SelectionPen);
        let selection_preview = preview.map(|sp| {
            let shape_str = match sp.shape {
                SelectionPreviewKind::Rectangle => "rectangle",
                SelectionPreviewKind::Ellipse => "ellipse",
                SelectionPreviewKind::Polygon => "polygon",
                SelectionPreviewKind::Lasso => "lasso",
            };
            let min_x = sp.start.x.min(sp.end.x);
            let min_y = sp.start.y.min(sp.end.y);
            let max_x = sp.start.x.max(sp.end.x);
            let max_y = sp.start.y.max(sp.end.y);
            json!({
                "shape": shape_str,
                "additive": sp.additive,
                "subtract": sp.subtract,
                "fill": sp.fill,
                "closed": sp.closed,
                "bounds": [min_x, min_y, max_x, max_y],
                "points": sp.points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
                "hover": sp.hover.map(|p| [p.x, p.y]),
            })
        });

        let shape_preview = doc.shape_preview.as_ref().map(|sp| {
            let variant_str = match sp.variant {
                ShapeVariant::Rectangle => "rectangle",
                ShapeVariant::Ellipse => "ellipse",
                ShapeVariant::Triangle => "triangle",
                ShapeVariant::Line => "line",
            };
            json!({
                "variant": variant_str,
                "filled": sp.filled,
                "stroke_width": sp.stroke_width,
                "color_argb": sp.color_argb,
                "start": [sp.start.x, sp.start.y],
                "end": [sp.end.x, sp.end.y],
                "points": sp.points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
            })
        });

        let perspective_pen_preview = doc.perspective_pen_preview.as_ref().map(|pp| {
            json!({
                "anchor": [pp.anchor.x, pp.anchor.y],
                "target": [pp.target.x, pp.target.y],
                "snapped": [pp.snapped.x, pp.snapped.y],
                "valid": pp.valid,
            })
        });

        let text_preview = if self.active_tool == CanvasTool::Text && self.text_tool.session_active
        {
            let (drag_dx, drag_dy) = self.active_text_drag_offset();
            let bounds = doc
                .active_text_preview_bounds(3.0)
                .unwrap_or_else(|| self.text_placeholder_bounds(3.0));
            let zoom = doc.view_zoom.max(0.05);
            let rot_offset = TextEditorState::rotate_handle_offset_canvas(zoom);
            let (_, caret_byte, sel_opt, preedit_opt) =
                self.text_editor.display_text(&self.text_tool.text);

            let (corners, caret, selection_quads, preedit_underlines, handles) =
                if let Some(ref geom) = self.text_editor.geometry {
                    let c = geom.box_corners_canvas();
                    let corners: [[f32; 2]; 4] = [
                        [c[0][0] + drag_dx, c[0][1] + drag_dy],
                        [c[1][0] + drag_dx, c[1][1] + drag_dy],
                        [c[2][0] + drag_dx, c[2][1] + drag_dy],
                        [c[3][0] + drag_dx, c[3][1] + drag_dy],
                    ];
                    let (c0, c1) = geom.caret_segment_canvas(caret_byte);
                    let caret = [
                        [c0[0] + drag_dx, c0[1] + drag_dy],
                        [c1[0] + drag_dx, c1[1] + drag_dy],
                    ];
                    let selection_quads: Vec<[[f32; 2]; 4]> = sel_opt
                        .map(|(s, e)| {
                            geom.selection_quads_canvas(s, e)
                                .into_iter()
                                .map(|q| {
                                    [
                                        [q[0][0] + drag_dx, q[0][1] + drag_dy],
                                        [q[1][0] + drag_dx, q[1][1] + drag_dy],
                                        [q[2][0] + drag_dx, q[2][1] + drag_dy],
                                        [q[3][0] + drag_dx, q[3][1] + drag_dy],
                                    ]
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let preedit_underlines: Vec<[[f32; 2]; 2]> = preedit_opt
                        .map(|(ps, pe)| {
                            geom.preedit_underlines_canvas(ps, pe)
                                .into_iter()
                                .map(|(p0, p1)| {
                                    [
                                        [p0[0] + drag_dx, p0[1] + drag_dy],
                                        [p1[0] + drag_dx, p1[1] + drag_dy],
                                    ]
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let handles: Vec<serde_json::Value> = geom
                        .handles_canvas(rot_offset)
                        .into_iter()
                        .map(|h| {
                            json!({
                                "kind": handle_kind_str(h.kind),
                                "pos": [h.pos[0] + drag_dx, h.pos[1] + drag_dy],
                            })
                        })
                        .collect();
                    (corners, caret, selection_quads, preedit_underlines, handles)
                } else {
                    let corners = [
                        [bounds.left as f32, bounds.top as f32],
                        [bounds.right as f32, bounds.top as f32],
                        [bounds.right as f32, bounds.bottom as f32],
                        [bounds.left as f32, bounds.bottom as f32],
                    ];
                    let caret = [
                        [
                            self.text_tool.origin_x as f32,
                            self.text_tool.origin_y as f32,
                        ],
                        [
                            self.text_tool.origin_x as f32,
                            (self.text_tool.origin_y + self.text_tool.font_size) as f32,
                        ],
                    ];
                    (corners, caret, Vec::new(), Vec::new(), Vec::new())
                };

            let creating_box = match self.text_editor.pointer_mode {
                TextPointerMode::CreatingBox {
                    start,
                    current,
                    is_box: true,
                } => Some([
                    start.x.min(current.x),
                    start.y.min(current.y),
                    start.x.max(current.x),
                    start.y.max(current.y),
                ]),
                _ => None,
            };

            Some(json!({
                "active": true,
                "session_seq": self.text_tool.session_seq,
                "editing_layer_id": self.text_tool.editing_layer_id,
                "origin": [self.text_tool.origin_x, self.text_tool.origin_y],
                "bounds": [bounds.left, bounds.top, bounds.right, bounds.bottom],
                "corners": corners,
                "caret": caret,
                "selection_quads": selection_quads,
                "preedit_underlines": preedit_underlines,
                "handles": handles,
                "hover_cursor": self.text_editor.hover_cursor,
                "is_box_mode": self.text_tool.is_box_mode,
                "rotation_deg": self.text_tool.rotation_deg,
                "has_preedit": self.text_editor.has_preedit(),
                "has_selection": self.text_editor.has_selection(&self.text_tool.text),
                "creating_box": creating_box,
                "caret_rev": self.text_editor.caret_rev,
                "text": self.text_tool.text,
                "font_size": self.text_tool.font_size,
                "vertical": self.text_tool.orientation == TextOrientation::Vertical,
            }))
        } else {
            None
        };

        let text_hover = if self.active_tool == CanvasTool::Text && !self.text_tool.session_active {
            self.hover_text_layer_id
                .as_deref()
                .and_then(|id| doc.layers.iter().find(|l| l.id == id))
                .filter(|l| l.visible && !l.locked && l.text.is_some())
                .and_then(|layer| {
                    let b = doc.text_layer_bounds(layer)?;
                    let corners = doc.text_layer_corners(layer).unwrap_or([
                        [b.left, b.top],
                        [b.right, b.top],
                        [b.right, b.bottom],
                        [b.left, b.bottom],
                    ]);
                    Some(json!({
                        "layer_id": layer.id,
                        "bounds": [b.left, b.top, b.right, b.bottom],
                        "corners": corners,
                    }))
                })
        } else {
            None
        };

        let active_tool_str = Self::active_tool_id(&self.active_tool);
        let (cursor_center, cursor_diameter, resizing) = self.static_brush_cursor();
        let cursor_kind_str = if let Some(cursor) = self.crop_cursor() {
            cursor
        } else if resizing {
            "brush"
        } else if doc.color_range.is_some()
            && !matches!(self.active_tool, CanvasTool::Hand | CanvasTool::Rotate)
        {
            "eyedropper"
        } else {
            Self::cursor_kind_id(&self.active_tool, doc.free_transform.is_some())
        };

        let sym_mode_str = match self.symmetry.mode {
            SymmetryMode::Off => "off",
            SymmetryMode::Vertical => "vertical",
            SymmetryMode::Horizontal => "horizontal",
            SymmetryMode::Both => "both",
            SymmetryMode::Radial => "radial",
        };
        let sym_visible = self.symmetry.enabled
            && self.symmetry.visible
            && self.symmetry.mode != SymmetryMode::Off;
        let sym_lines: Vec<serde_json::Value> = if sym_visible {
            symmetry_guide_lines(&self.symmetry, doc.width as f64, doc.height as f64)
                .into_iter()
                .map(|(x0, y0, x1, y1)| {
                    json!({
                        "x0": x0,
                        "y0": y0,
                        "x1": x1,
                        "y1": y1,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };

        let scene3d_gizmo = if self.scene3d_gizmo_mode != misa_rin_creative::Scene3dGizmoMode::None
        {
            doc.selected_layer().and_then(|l| {
                let s3d = l.scene_3d.as_deref()?;
                let ov = compute_scene3d_gizmo_overlay(
                    s3d,
                    doc.width,
                    doc.height,
                    self.scene3d_gizmo_mode,
                    self.scene3d_gizmo_active_axis,
                )?;
                Some(json!({
                    "active": true,
                    "mode": gizmo_mode_to_str(ov.mode),
                    "active_axis": ov.active_axis.map(|c| c.to_string()),
                    "center": ov.center,
                    "axes": {
                        "x": ov.x_end,
                        "y": ov.y_end,
                        "z": ov.z_end,
                    }
                }))
            })
        } else {
            None
        };

        let bucket_plaid_drag_preview = self
            .bucket_drag_session
            .as_ref()
            .filter(|s| s.doc_id == doc.id)
            .map(|s| {
                json!({
                    "origin_x": s.anchor.x,
                    "origin_y": s.anchor.y,
                    "current_x": s.current.x,
                    "current_y": s.current.y,
                    "angle_deg": f64::from(s.angle_deg),
                    "tile_size": f64::from(s.tile_size),
                    "dragged": s.dragged,
                    "scale_unlocked": s.scale_unlocked,
                })
            });

        json!({
            "doc_id": doc.id,
            "revision": doc.revision,
            "pixel_revision": doc.pixel_revision,
            "canvas_width": doc.width,
            "canvas_height": doc.height,
            "active_tool": active_tool_str,
            "cursor_kind": cursor_kind_str,
            "dark_canvas_bg_rgb": dark_canvas_bg_rgb(self.appearance_tuning.dark_brightness),
            "dark_ruler_bg_rgb": dark_ruler_bg_rgb(self.appearance_tuning.dark_brightness),
            "view": {
                "zoom": doc.view_zoom,
                "pan_x": doc.view_pan_x,
                "pan_y": doc.view_pan_y,
                "rotation_deg": doc.view_rotation_deg,
                "pixel_grid_visible": doc.pixel_grid_visible,
                "pixel_grid_step": if doc.pixel_grid_visible && doc.view_zoom >= 4.0 { 1.0 } else { 0.0 },
                "black_white_preview": doc.black_white_preview,
                "mirror_preview": doc.mirror_preview,
                "tile_preview": doc.tile_preview,
            },
            "cursor": {
                "visible": self.hover_active,
                "x": cursor_center.x,
                "y": cursor_center.y,
                "resizing": resizing,
                "diameter": cursor_diameter,
                "kind": cursor_kind_str,
                "hover_z": self.hover_z,
                "tilt_x": self.hover_tilt_x,
                "tilt_y": self.hover_tilt_y,
                "altitude_deg": self.hover_altitude_deg,
                "azimuth_deg": self.hover_azimuth_deg,
                "barrel_rotation_deg": self.hover_barrel_rotation_deg,
                "hover_preview_enabled": self.apple_pencil_hover_preview_enabled,
            },
            "selection_polygons": ants,
            "selection_fill_alpha": self.active_selection_fill_alpha(),
            "selection_preview": selection_preview,
            "shape_preview": shape_preview,
            "perspective": {
                "visible": doc.perspective.visible,
                "horizon_y": doc.perspective.horizon_y,
                "lines": perspective_lines,
                "handles": perspective_handles,
            },
            "symmetry": {
                "visible": sym_visible,
                "mode": sym_mode_str,
                "axisX": self.symmetry.axis_x,
                "axisY": self.symmetry.axis_y,
                "radialCount": self.symmetry.radial_count,
                "lines": sym_lines,
            },
            "perspective_pen_preview": perspective_pen_preview,
            "crop": self.crop_overlay(),
            "crop_extension": self.crop_extension(),
            "free_transform": free_transform,
            "curve_points": curve_points,
            "curve_pen": curve_pen,
            "vector_pen": vector_pen,
            "text_preview": text_preview,
            "text_hover": text_hover,
            "scene3d_gizmo": scene3d_gizmo,
            "bucket_plaid_drag_preview": bucket_plaid_drag_preview,
        })
        .to_string()
    }
}
