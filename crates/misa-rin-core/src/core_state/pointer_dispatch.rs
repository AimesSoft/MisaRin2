//! Top-level canvas pointer/pencil event routing, hover previews, hold shortcuts, and timelapse/action hooks.

use super::*;

impl CoreState {
    // -------------------------------------------------------------------------
    // NativeView Pointer & Gesture Event Handling
    // -------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> bool {
        self.handle_pointer_event_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            0.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_ext(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> bool {
        self.handle_pointer_event_with_wake_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rotation_deg,
            device_type,
            modifiers,
            timestamp_ms,
        )
        .0
    }

    /// Dispatch a pointer event and return `(canvas_or_state_changed, should_wake_ui)`.
    ///
    /// During `POINTER_MOVE` (active stroke dragging), `should_wake_ui` stays `false`
    /// except for UI-mutating tools like `Eyedropper`, preventing full Bern UI tree
    /// rebuilds from stalling high-frequency 120Hz/240Hz brush sampling.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_with_wake(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool) {
        self.handle_pointer_event_with_wake_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            0.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_with_wake_ext(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool) {
        let (changed, should_wake_ui, _) = self.handle_pointer_event_detailed_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rotation_deg,
            device_type,
            modifiers,
            timestamp_ms,
        );
        (changed, should_wake_ui)
    }

    /// Extended pointer handler returning `(changed, should_wake_ui, overlay_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_detailed(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool, bool) {
        self.handle_pointer_event_detailed_ext(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            0.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    /// Extended pointer handler with stylus barrel rotation (`barrel_rotation_deg`)
    /// returning `(changed, should_wake_ui, overlay_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_detailed_ext(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool, bool) {
        self.handle_pointer_event_detailed_pencil(
            kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            barrel_rotation_deg,
            0.0,
            -1.0,
            -1.0,
            device_type,
            modifiers,
            timestamp_ms,
        )
    }

    /// Full Apple Pencil & stylus pointer handler supporting hover height (`hover_z`),
    /// altitude/azimuth angles (`altitude_deg`, `azimuth_deg`), normalized barrel rotation,
    /// live telemetry, and hover-pose overlay invalidation.
    /// Returns `(changed, should_wake_ui, overlay_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_event_detailed_pencil(
        &mut self,
        kind: u32,
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
        hover_z: f64,
        altitude_deg: f64,
        azimuth_deg: f64,
        device_type: u32,
        modifiers: u32,
        timestamp_ms: f64,
    ) -> (bool, bool, bool) {
        // Ignore touch drawing when disabled (except view pan/hover).
        if device_type == DEVICE_TOUCH
            && !self.prefs.touch_drawing_enabled
            && !matches!(
                self.active_tool,
                CanvasTool::Hand | CanvasTool::Rotate | CanvasTool::Crop
            )
        {
            return (false, false, false);
        }

        let hardware_modifiers = modifiers;
        let modifiers = hardware_modifiers | self.effective_touch_modifiers();

        let barrel_rot = normalize_barrel_rotation_deg(barrel_rotation_deg);
        let mut tilt_x = if tilt_x.is_finite() {
            tilt_x.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let mut tilt_y = if tilt_y.is_finite() {
            tilt_y.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let has_altitude = altitude_deg.is_finite() && altitude_deg >= 0.0;
        let (eff_alt, eff_az) = if has_altitude {
            let alt = altitude_deg.clamp(0.0, 90.0);
            let az = if azimuth_deg.is_finite() {
                let wrapped = azimuth_deg.rem_euclid(360.0);
                if wrapped >= 360.0 { 0.0 } else { wrapped }
            } else {
                0.0
            };
            if tilt_x.abs() <= 1e-6 && tilt_y.abs() <= 1e-6 {
                let (dx, dy) = altitude_azimuth_to_tilt(alt, az);
                tilt_x = dx;
                tilt_y = dy;
            }
            (alt, az)
        } else {
            tilt_to_altitude_azimuth(tilt_x, tilt_y)
        };
        let clears_hover =
            kind == POINTER_CANCEL || (kind == POINTER_UP && device_type == DEVICE_TOUCH);
        let eff_hover_z = if clears_hover {
            0.0
        } else if hover_z.is_finite() {
            hover_z.clamp(0.0, 1.0)
        } else {
            0.0
        };

        #[cfg(not(target_family = "wasm"))]
        let t0 = MonotonicInstant::now();
        #[cfg(target_family = "wasm")]
        let t0 = crate::clock::performance_now_ms();

        let prev_hover_active = self.hover_active;
        let prev_hover_x = self.hover_x;
        let prev_hover_y = self.hover_y;
        let prev_hover_z = self.hover_z;
        let prev_hover_tilt_x = self.hover_tilt_x;
        let prev_hover_tilt_y = self.hover_tilt_y;
        let prev_hover_alt = self.hover_altitude_deg;
        let prev_hover_az = self.hover_azimuth_deg;
        let prev_hover_roll = self.hover_barrel_rotation_deg;

        self.hover_x = x;
        self.hover_y = y;
        self.hover_active = !clears_hover;
        if kind == POINTER_HOVER
            && matches!(
                device_type,
                DEVICE_MOUSE | DEVICE_STYLUS | DEVICE_STYLUS_ERASER
            )
            && x.is_finite()
            && y.is_finite()
        {
            self.live_hover_cursor = Some(Point2::new(x, y));
        } else {
            self.live_hover_cursor = None;
        }
        if clears_hover {
            self.hover_z = 0.0;
        } else {
            self.hover_z = eff_hover_z;
            self.hover_tilt_x = tilt_x;
            self.hover_tilt_y = tilt_y;
            self.hover_altitude_deg = eff_alt;
            self.hover_azimuth_deg = eff_az;
            self.hover_barrel_rotation_deg = barrel_rot;
        }

        let hover_pose_changed = (self.hover_z - prev_hover_z).abs() > 1e-4
            || (self.hover_tilt_x - prev_hover_tilt_x).abs() > 1e-4
            || (self.hover_tilt_y - prev_hover_tilt_y).abs() > 1e-4
            || (self.hover_altitude_deg - prev_hover_alt).abs() > 1e-3
            || (self.hover_azimuth_deg - prev_hover_az).abs() > 1e-3
            || (self.hover_barrel_rotation_deg - prev_hover_roll).abs() > 1e-3
            || (matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
                && (prev_hover_active != self.hover_active
                    || (self.hover_x - prev_hover_x).abs() > 1e-4
                    || (self.hover_y - prev_hover_y).abs() > 1e-4));

        let raw_p_init = if kind == POINTER_HOVER || !pressure.is_finite() {
            0.0
        } else {
            pressure.clamp(0.0, 1.0)
        };
        let mapped_p_init = if kind == POINTER_HOVER {
            0.0
        } else if matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
            && self.prefs.stylus_pressure_enabled
        {
            self.map_pressure(raw_p_init)
        } else {
            raw_p_init
        };
        self.stylus_last_kind = pointer_kind_name(kind).to_string();
        self.stylus_last_device = device_type_name(device_type).to_string();
        self.stylus_last_raw_pressure = raw_p_init;
        self.stylus_last_mapped_pressure = mapped_p_init;
        self.stylus_last_tilt_x = tilt_x;
        self.stylus_last_tilt_y = tilt_y;
        self.stylus_last_altitude_deg = eff_alt;
        self.stylus_last_azimuth_deg = eff_az;
        self.stylus_last_barrel_rotation_deg = barrel_rot;
        self.stylus_last_timestamp_ms = if timestamp_ms.is_finite() {
            timestamp_ms
        } else {
            0.0
        };
        self.stylus_sample_count = self.stylus_sample_count.saturating_add(1);

        if self.crop.is_some() {
            return self.crop_pointer(kind, Point2::new(x, y), modifiers, timestamp_ms);
        }
        if let Some(result) =
            self.handle_brush_resize(kind, Point2::new(x, y), device_type, modifiers)
        {
            crate::native_bridge::sync_freehand_stroke_active_flag(
                self.is_freehand_stroke_active(),
            );
            return result;
        }

        // Right-click during an active Plan B bucket plaid drag cancels the preview cleanly
        // without switching to Eyedropper or touching Undo history.
        if self.bucket_drag_session.is_some()
            && kind == POINTER_DOWN
            && (modifiers & MOD_SECONDARY) != 0
        {
            self.cancel_bucket_drag_session();
            self.thumb_debouncer.set_stroke_active(false);
            self.bridge_mutated = true;
            return (true, true, true);
        }

        // Log stylus diagnostics (capped at 64 entries) when stylus events arrive.
        if matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
            && matches!(kind, POINTER_DOWN | POINTER_UP)
        {
            let tag = if kind == POINTER_DOWN { "DOWN" } else { "UP" };
            let entry = if has_altitude || eff_hover_z > 1e-4 {
                format!(
                    "{tag} ({x:.1},{y:.1}) p={raw_p_init:.3} tilt=({tilt_x:.2},{tilt_y:.2}) alt={eff_alt:.1}° az={eff_az:.1}° roll={barrel_rot:.1}° t={timestamp_ms:.0}ms"
                )
            } else {
                format!(
                    "{tag} ({x:.1},{y:.1}) p={raw_p_init:.3} tilt=({tilt_x:.2},{tilt_y:.2}) roll={barrel_rot:.1}° t={timestamp_ms:.0}ms"
                )
            };
            self.push_stylus_diagnostic(&entry);
        }

        if kind == POINTER_HOVER {
            let pos = Point2::new(x, y);
            self.last_hover_canvas_pos = Some(pos);
            #[cfg(not(target_family = "wasm"))]
            {
                self.hover_copy =
                    if matches!(self.active_tool, CanvasTool::Pen | CanvasTool::Eraser)
                        && matches!(
                            device_type,
                            DEVICE_MOUSE | DEVICE_STYLUS | DEVICE_STYLUS_ERASER
                        )
                        && x >= 0.0
                        && y >= 0.0
                        && x < self.active_doc().width as f64
                        && y < self.active_doc().height as f64
                    {
                        self.active_doc_mut().hover_brush_copy()
                    } else {
                        None
                    };
            }
            let mut guard_unhovered = false;
            if let Some(g) = self.text_layer_guard.as_ref() {
                if g.hovered {
                    let (vx, vy) = self.canvas_to_view(pos);
                    let outside = vx < g.x - 6.0
                        || vx > g.x + g.width + 6.0
                        || vy < g.y - 6.0
                        || vy > g.y + g.height + 6.0;
                    if outside {
                        self.set_text_layer_guard_hovered(false);
                        self.bridge_mutated = true;
                        guard_unhovered = true;
                    }
                }
            }
            // Update rubber-band polygon selection preview while hovering.
            if self.active_tool == CanvasTool::Selection
                && self.selection_shape == SelectionShape::Polygon
                && !self.active_doc().polygon_selection_points.is_empty()
            {
                let pts = self.active_doc().polygon_selection_points.clone();
                let additive = self.active_doc().polygon_selection_additive;
                let start = pts[0];
                let mut preview_pts = pts.clone();
                preview_pts.push(pos);
                let doc = self.active_doc_mut();
                doc.selection_preview = Some(SelectionPreviewOverlay {
                    shape: SelectionPreviewKind::Polygon,
                    additive,
                    subtract: false,
                    fill: true,
                    start,
                    end: pos,
                    closed: false,
                    points: preview_pts,
                    hover: Some(pos),
                });
                doc.mark_overlay_changed();
                return (true, guard_unhovered, true);
            }
            // Update 2-click PerspectivePen alignment preview while hovering.
            if self.active_tool == CanvasTool::PerspectivePen {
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
                    return (true, guard_unhovered, true);
                }
            }
            // Update PS-style VectorPen hover cursor hints & rubber-band preview while hovering.
            if self.active_tool == CanvasTool::VectorPen {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let auto_add_delete = self.vector_pen_auto_add_delete;
                let changed = self.active_doc_mut().vector_pen.update_hover(
                    pos,
                    zoom,
                    modifiers,
                    auto_add_delete,
                );
                if changed {
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                if hover_pose_changed {
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                return (guard_unhovered, guard_unhovered, false);
            }
            // Active text session hover: resolve Photoshop-grade cursor (rotate / 8 resize handles / border move / interior ibeam or Cmd+move).
            if self.active_tool == CanvasTool::Text && self.text_tool.session_active {
                let zoom = self.active_doc().view_zoom.max(0.05);
                let (dx, dy) = self.active_text_drag_offset();
                let new_cursor = self
                    .text_editor
                    .resolve_hover_cursor(pos, zoom, modifiers, dx, dy);
                if new_cursor != self.text_editor.hover_cursor {
                    self.text_editor.hover_cursor = new_cursor;
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                if hover_pose_changed {
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
                return (guard_unhovered, guard_unhovered, false);
            }
            // Hover-highlight unlocked text layers when Text tool is idle (no active session).
            if self.active_tool == CanvasTool::Text && !self.text_tool.session_active {
                let hit = self.active_doc().hit_test_text_layer(pos);
                if hit != self.hover_text_layer_id {
                    self.hover_text_layer_id = hit;
                    self.active_doc_mut().mark_overlay_changed();
                    return (true, guard_unhovered, true);
                }
            } else if self.hover_text_layer_id.is_some() {
                self.hover_text_layer_id = None;
                self.active_doc_mut().mark_overlay_changed();
                return (true, guard_unhovered, true);
            }
            if hover_pose_changed {
                self.active_doc_mut().mark_overlay_changed();
                return (true, guard_unhovered, true);
            }
            return (guard_unhovered, guard_unhovered, false);
        }

        // Temporary hold shortcuts:
        // - Space -> Hand (except while repositioning a VectorPen anchor during drag)
        // - Alt -> Eyedropper (disabled for VectorPen Convert Point, SelectionPen Add/Erase toggle,
        //   Lasso modifiers, and 3D camera orbit/zoom)
        let vector_pen_dragging = self.active_tool == CanvasTool::VectorPen
            && self.active_doc().vector_pen.drag.is_some();
        let active_is_3d_layer = self
            .active_doc()
            .selected_layer()
            .is_some_and(|l| l.scene_3d.is_some());
        let scene3d_camera_mode = self.scene3d_camera_drag.is_some()
            || self.scene3d_gizmo_drag.is_some()
            || (active_is_3d_layer
                && (self.active_tool == CanvasTool::LayerAdjust
                    || (self.scene3d_orbit_mode
                        && !matches!(
                            self.active_tool,
                            CanvasTool::Hand
                                | CanvasTool::Rotate
                                | CanvasTool::Eyedropper
                                | CanvasTool::Selection
                                | CanvasTool::Lasso
                                | CanvasTool::SelectionPen
                                | CanvasTool::MagicWand
                                | CanvasTool::Text
                        ))));
        let color_range_active = self.active_doc().color_range.is_some();
        let lasso_alt_reserved = self.active_tool == CanvasTool::Lasso
            && !self.touch_eyedropper_oneshot
            && (hardware_modifiers & MOD_ALT) != 0
            && (hardware_modifiers & MOD_SECONDARY) == 0
            && (crate::shortcuts::lasso_modifier_bit(&self.shortcut_profile.lasso.add) == MOD_ALT
                || crate::shortcuts::lasso_modifier_bit(&self.shortcut_profile.lasso.subtract)
                    == MOD_ALT);
        let alt_reserved_by_tool = matches!(
            self.active_tool,
            CanvasTool::VectorPen | CanvasTool::SelectionPen
        ) || lasso_alt_reserved
            || scene3d_camera_mode
            || color_range_active;
        let effective_tool = if self.bucket_drag_session.is_some() {
            CanvasTool::Bucket
        } else if matches!(kind, POINTER_MOVE | POINTER_UP | POINTER_CANCEL)
            && self
                .active_doc()
                .active_stroke
                .as_ref()
                .is_some_and(|s| s.grab_device.is_some())
        {
            CanvasTool::Grab
        } else if matches!(kind, POINTER_MOVE | POINTER_UP | POINTER_CANCEL)
            && self.active_doc().layer_adjust_preview.is_some()
        {
            // A modifier change during a drag must not strand its preview.
            CanvasTool::LayerAdjust
        } else if self.active_doc().painting_selection()
            && matches!(kind, POINTER_MOVE | POINTER_UP | POINTER_CANCEL)
        {
            CanvasTool::SelectionPen
        } else if matches!(
            self.active_tool,
            CanvasTool::Lasso | CanvasTool::EncloseFill
        ) && matches!(kind, POINTER_MOVE | POINTER_UP | POINTER_CANCEL)
            && self
                .active_doc()
                .selection_preview
                .as_ref()
                .is_some_and(|p| p.shape == SelectionPreviewKind::Lasso)
        {
            self.active_tool.clone()
        } else if (modifiers & MOD_SPACE) != 0 && !vector_pen_dragging {
            CanvasTool::Hand
        } else if (modifiers & MOD_ALT) != 0 && !alt_reserved_by_tool {
            CanvasTool::Eyedropper
        } else if device_type == DEVICE_STYLUS_ERASER
            && self.active_tool != CanvasTool::SelectionPen
        {
            CanvasTool::Eraser
        } else {
            self.active_tool.clone()
        };

        let history_limit = self.prefs.history_limit as usize;
        let brush_params = self.stroke_draw_params(effective_tool == CanvasTool::SelectionPen);
        let primary_color = self.prefs.primary_color;
        let is_erase_tool = matches!(
            effective_tool,
            CanvasTool::Eraser | CanvasTool::IntersectEraser
        ) || (effective_tool != CanvasTool::SelectionPen
            && self.prefs.brush_tools_eraser_mode)
            || (matches!(effective_tool, CanvasTool::Pen | CanvasTool::Shape)
                && brush_params.is_eraser);

        // Pressure source selection ends here. Keep the original pointer identity
        // for shortcuts, erasers and touch policy. Only the raw signal is replaced.
        let tool_supports_pressure = match effective_tool {
            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::Spray
            | CanvasTool::Scatter
            | CanvasTool::Smudge
            | CanvasTool::Liquify => true,
            CanvasTool::SelectionPen => self.prefs.selection_pen_pressure_enabled,
            _ => false,
        };
        let hardware = tool_supports_pressure
            && matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
            && self.prefs.stylus_pressure_enabled;
        let mut contacts = Vec::new();
        let mut virtual_move = false;
        let mut raw_p = pressure.clamp(0.0, 1.0);
        let mut source = if hardware {
            PressureSource::Stylus(raw_p)
        } else {
            PressureSource::Constant
        };
        let mut uses_pressure = source.enabled();
        let mut promoted_start = None;
        if tool_supports_pressure && !(scene3d_camera_mode && (modifiers & MOD_SPACE) == 0) {
            let position = Point2::new(x, y);
            if kind == POINTER_DOWN
                && matches!(device_type, DEVICE_MOUSE | DEVICE_TOUCH)
                && self.appearance_tuning.feature_virtual_pressure
                && self.prefs.simulate_pen_pressure
            {
                source = PressureSource::Virtual(VirtualPressure::new(
                    position,
                    timestamp_ms,
                    self.active_doc().view_zoom,
                ));
                // A radial click acts at contact. There is no velocity yet
                // to estimate its pressure, so use the selected size and force.
                raw_p = if effective_tool == CanvasTool::Liquify
                    && self.prefs.liquify_options.mode != PrefLiquifyMode::Push
                {
                    1.0
                } else {
                    0.0
                };
                uses_pressure = true;
            } else if matches!(kind, POINTER_MOVE | POINTER_UP)
                && let Some(stroke) = self.active_doc_mut().active_stroke.as_mut()
            {
                if hardware {
                    if let PressureSource::Virtual(pen) = &mut stroke.pressure_source {
                        contacts = pen.take_contacts();
                    }
                    if !stroke.has_curve_control {
                        // XI2 can report zero at contact on a logical mouse,
                        // then identify the pen on its first nonzero sample.
                        // Don't move that later pressure back to the anchor.
                        promoted_start = match stroke.pressure_source {
                            PressureSource::Stylus(_) => None,
                            PressureSource::Constant if stroke.start_raw_pressure == 0.0 => {
                                Some(0.0)
                            }
                            _ => Some(raw_p),
                        };
                    }
                    stroke.pressure_source = PressureSource::Stylus(raw_p);
                } else {
                    let direct = stroke.uses_direct_input();
                    match &mut stroke.pressure_source {
                        PressureSource::Virtual(pen) => {
                            (contacts, raw_p) =
                                pen.sample(position, timestamp_ms, kind == POINTER_UP);
                            virtual_move = kind == POINTER_MOVE;
                            // Wet ink, displacement and particle emission depend on
                            // the previous result. Consume each contact exactly once.
                            if virtual_move && direct {
                                contacts.extend(pen.take_contacts());
                            }
                        }
                        PressureSource::Stylus(last) => {
                            raw_p = if kind == POINTER_UP { 0.0 } else { *last };
                        }
                        PressureSource::Constant => {}
                    }
                }
                uses_pressure = stroke.pressure_source.enabled();
            }
        }
        let mapped_pressure = if uses_pressure {
            self.map_pressure(raw_p)
        } else {
            1.0
        };
        self.stylus_last_raw_pressure = raw_p;
        self.stylus_last_mapped_pressure = if matches!(kind, POINTER_UP | POINTER_CANCEL) {
            if uses_pressure { mapped_pressure } else { 0.0 }
        } else {
            mapped_pressure
        };

        let is_eyedropper = effective_tool == CanvasTool::Eyedropper
            || (color_range_active
                && !matches!(effective_tool, CanvasTool::Hand | CanvasTool::Rotate));
        let is_painting_tool_down = !color_range_active
            && matches!(
                effective_tool,
                CanvasTool::Pen
                    | CanvasTool::Eraser
                    | CanvasTool::IntersectEraser
                    | CanvasTool::PerspectivePen
                    | CanvasTool::Spray
                    | CanvasTool::Scatter
                    | CanvasTool::Smudge
                    | CanvasTool::Grab
                    | CanvasTool::Liquify
                    | CanvasTool::LayerAdjust
            );
        let is_viewport_tool = matches!(effective_tool, CanvasTool::Hand | CanvasTool::Rotate);
        let is_overlay_tool = matches!(
            effective_tool,
            CanvasTool::Selection
                | CanvasTool::Lasso
                | CanvasTool::EncloseFill
                | CanvasTool::SelectionPen
                | CanvasTool::Shape
                | CanvasTool::PerspectivePen
                | CanvasTool::CurvePen
                | CanvasTool::VectorPen
                | CanvasTool::Text
        ) || self.active_doc().free_transform.is_some()
            || self.active_doc().perspective.active_handle().is_some()
            || self.bucket_drag_session.is_some()
            || color_range_active;

        let is_pure_paint_tool = !color_range_active
            && matches!(
                effective_tool,
                CanvasTool::Pen
                    | CanvasTool::Eraser
                    | CanvasTool::IntersectEraser
                    | CanvasTool::Spray
                    | CanvasTool::Scatter
                    | CanvasTool::Smudge
                    | CanvasTool::Grab
                    | CanvasTool::Liquify
                    | CanvasTool::LayerAdjust
            )
            && !is_overlay_tool;

        // Suspend background thumbnail worker during active stroke/drag to prevent
        // mid-stroke `Arc<Vec<u32>>` cloning & WinUI 3 `wake_ui()` stalls.
        if kind == POINTER_DOWN && is_painting_tool_down {
            self.thumb_debouncer.set_stroke_active(true);
        }

        let prev_overlay_rev = self.active_doc().overlay_revision;
        let prev_guard_gen = self.text_layer_guard_gen;
        let prev_actions_rev = self.actions.mutation_revision;
        let prev_history_rev = self.active_doc().history_revision;
        let prev_touch_assist_sig = self.touch_assist_signature();
        let prev_notice = if kind != POINTER_MOVE {
            Some(self.status_notice.clone())
        } else {
            None
        };
        // The virtual pen can release several finalized samples in one
        // packet. Replay each sample for pressure and recording, then paint
        // the combined hollow stroke before the next input transition.
        let hollow = if contacts.len() > 1 && brush_params.is_hollow_active(is_erase_tool) {
            self.active_doc_mut()
                .active_stroke
                .as_mut()
                .and_then(|s| s.begin_hollow_batch(brush_params))
        } else {
            None
        };
        let mut contact_changed = false;
        for sample in contacts {
            self.actions.push_stroke_capture_point(
                sample.position.x,
                sample.position.y,
                sample.pressure,
                0.0,
                0.0,
                sample.timestamp_ms,
            );
            contact_changed |=
                self.apply_virtual_contact(effective_tool.clone(), sample, brush_params);
        }
        if hollow.is_some()
            && let Some(mut session) = self.active_doc_mut().active_stroke.take()
        {
            self.finish_hollow_batch(&mut session, brush_params, hollow);
            self.active_doc_mut().active_stroke = Some(session);
        }
        let stroke_recordable_tool = matches!(
            effective_tool,
            CanvasTool::Pen
                | CanvasTool::Eraser
                | CanvasTool::IntersectEraser
                | CanvasTool::Spray
                | CanvasTool::Scatter
                | CanvasTool::Smudge
                | CanvasTool::Grab
                | CanvasTool::Liquify
                | CanvasTool::SelectionPen
        );
        // Recorded points re-enter as raw stylus samples on playback.
        let capture_pressure = if uses_pressure {
            raw_p
        } else {
            mapped_pressure
        };
        // Replay feeds every captured point back through MOVE. A stationary
        // liquify release keeps the last visible pressure and must not add
        // a zero-pressure move. Some hosts do send a final position on UP.
        let record_lift = kind == POINTER_UP
            && if effective_tool == CanvasTool::Liquify {
                self.active_doc()
                    .active_stroke
                    .as_ref()
                    .is_some_and(|s| s.last_point.distance(Point2::new(x, y)) > 0.001)
            } else {
                uses_pressure
            };
        if self.actions.stroke_capture.is_some()
            && !virtual_move
            // Grab records only contact and release, regardless of detours.
            && effective_tool != CanvasTool::Grab
            && (kind == POINTER_MOVE || record_lift)
        {
            self.actions.push_stroke_capture_point(
                x,
                y,
                capture_pressure,
                tilt_x,
                tilt_y,
                timestamp_ms,
            );
        } else if kind == POINTER_CANCEL {
            self.actions.cancel_stroke_capture();
        }

        let active_stroke = self.active_doc().active_stroke.as_ref();
        let had_active_stroke_before_up = kind == POINTER_UP && active_stroke.is_some();
        let moved_selection = kind == POINTER_UP
            && self
                .active_doc()
                .layer_adjust_preview
                .as_ref()
                .is_some_and(|p| p.moves_selection());
        let fill_mode = active_stroke
            .and_then(|s| s.enclose_settings)
            .unwrap_or(self.prefs.enclose)
            .mode;

        let changed = match kind {
            POINTER_DOWN => self.pointer_down_impl(
                effective_tool.clone(),
                Point2::new(x, y),
                mapped_pressure,
                raw_p,
                tilt_x,
                tilt_y,
                barrel_rot,
                source,
                device_type,
                modifiers,
                hardware_modifiers,
                timestamp_ms,
                brush_params,
                primary_color,
                is_erase_tool,
                history_limit,
            ),
            POINTER_MOVE if virtual_move => {
                crate::native_bridge::bump_pixel_revision();
                true
            }
            POINTER_MOVE => self.pointer_move_impl(
                effective_tool.clone(),
                Point2::new(x, y),
                mapped_pressure,
                raw_p,
                tilt_x,
                tilt_y,
                barrel_rot,
                promoted_start,
                modifiers,
                timestamp_ms,
                brush_params,
                primary_color,
            ),
            POINTER_UP | POINTER_CANCEL => self.pointer_up_impl(
                effective_tool.clone(),
                Point2::new(x, y),
                mapped_pressure,
                timestamp_ms,
                modifiers,
                hardware_modifiers,
                brush_params,
                primary_color,
                is_erase_tool,
                history_limit,
                kind == POINTER_CANCEL,
            ),
            _ => false,
        };

        let mut has_pending_touch = false;
        if kind == POINTER_DOWN {
            if let Some(session) = self.active_doc_mut().active_stroke.as_mut() {
                has_pending_touch = session.pending_touch_action.is_some();
                session.is_freehand_paint = stroke_recordable_tool && !has_pending_touch;
            }
        }

        // Start stroke capture ONLY after `pointer_down_impl` confirmed an active drawing stroke
        // (avoids false captures during Free Transform, perspective handle drags, 3D camera/gizmo
        // drags, locked/text layer rejections, or deferred touch taps).
        if kind == POINTER_DOWN
            && changed
            && !has_pending_touch
            && self.active_doc().active_stroke.is_some()
        {
            let doc_id = self.active_doc().id.clone();
            self.timelapse
                .begin_stroke_tracking(&doc_id, x, y, timestamp_ms);
        }
        if kind == POINTER_DOWN
            && changed
            && !has_pending_touch
            && stroke_recordable_tool
            && self.actions.is_tool_recording_active()
            && self.active_doc().active_stroke.is_some()
        {
            let stroke_size = match effective_tool {
                CanvasTool::Eraser | CanvasTool::IntersectEraser => self.prefs.eraser_stroke_width,
                CanvasTool::Spray => self.prefs.spray_stroke_width,
                CanvasTool::Scatter => self.prefs.scatter_stroke_width,
                CanvasTool::Smudge => self.prefs.smudge_stroke_width,
                CanvasTool::Grab => self.prefs.grab_stroke_width,
                CanvasTool::Liquify => self.prefs.liquify_stroke_width,
                CanvasTool::SelectionPen => self.selection_pen_size,
                _ => self.prefs.pen_stroke_width,
            };
            let capture_erase = if effective_tool == CanvasTool::SelectionPen {
                self.active_doc()
                    .active_stroke
                    .as_ref()
                    .is_some_and(|s| s.selection_pen_erase)
            } else {
                is_erase_tool
            };
            let hardness = self.effective_brush_preset().hardness;
            let opacity = Self::stroke_color_opacity(primary_color);
            let meta = self.build_stroke_record_meta(&effective_tool, false);
            self.actions.begin_stroke_capture(
                effective_tool.clone(),
                primary_color,
                stroke_size,
                opacity,
                hardness,
                capture_erase,
                meta,
                misa_rin_formats::actions::RecordedStrokePoint {
                    x,
                    y,
                    pressure: capture_pressure,
                    tilt_x,
                    tilt_y,
                    dt_ms: 0.0,
                },
                timestamp_ms,
            );
        }

        let hover_cleared = (prev_hover_active && !self.hover_active)
            || (kind == POINTER_CANCEL && prev_hover_z > 1e-4);
        if hover_cleared {
            self.active_doc_mut().mark_overlay_changed();
        }
        let stylus_hover_cancel_cleared = kind == POINTER_CANCEL
            && (prev_hover_z > 1e-4
                || (matches!(device_type, DEVICE_STYLUS | DEVICE_STYLUS_ERASER)
                    && prev_hover_active));
        let changed = changed || contact_changed || stylus_hover_cancel_cleared;
        if kind == POINTER_UP {
            if changed && had_active_stroke_before_up {
                self.actions.finish_stroke_capture(Some(Point2::new(x, y)));
            } else {
                self.actions.cancel_stroke_capture();
            }
        }

        // Dual-track Timelapse capture:
        // - Mid-stroke: distance + time throttled dirty-rect incremental capture for smooth stroke growth.
        // - Commit (pointer up / instant pointer down commits): full commit frame + active layer 32x32 thumb.
        if changed && !self.actions.is_replaying {
            let is_mid_stroke_paint = kind == POINTER_MOVE
                && matches!(
                    effective_tool,
                    CanvasTool::Pen
                        | CanvasTool::Eraser
                        | CanvasTool::Spray
                        | CanvasTool::Scatter
                        | CanvasTool::Smudge
                        | CanvasTool::Liquify
                )
                && self.active_doc().active_stroke.is_some();
            if is_mid_stroke_paint {
                let dirty_hint = self.active_doc().recording_dirty_rect;
                let evt = self.build_active_tool_timelapse_event(
                    &effective_tool,
                    primary_color,
                    fill_mode,
                );
                self.ensure_active_doc_timelapse();
                let doc = &mut self.documents[self.active_doc_index];
                self.timelapse.maybe_capture_mid_stroke(
                    doc,
                    x,
                    y,
                    timestamp_ms,
                    dirty_hint,
                    Some(evt),
                );
            } else if matches!(kind, POINTER_DOWN | POINTER_UP)
                && self.active_doc().history_revision != prev_history_rev
            {
                // The display may have already consumed the final move.
                let dirty_hint = self.active_doc().recording_dirty_rect;
                let evt = if moved_selection {
                    crate::timelapse::make_simple_action_event(
                        misa_rin_formats::timelapse::TimelapseActionCategory::Selection,
                        "移动选区内容",
                        "",
                        "tool:layer_adjust_selection",
                    )
                } else {
                    self.build_active_tool_timelapse_event(
                        &effective_tool,
                        primary_color,
                        fill_mode,
                    )
                };
                self.capture_active_timelapse_commit(0, dirty_hint, Some(evt), true);
            }
        }

        if kind != POINTER_MOVE {
            let active_now = self.active_doc().active_stroke.is_some()
                || self.active_doc().layer_adjust_preview.is_some()
                || self.bucket_drag_session.is_some()
                || self.scene3d_camera_drag.is_some()
                || self.scene3d_gizmo_drag.is_some();
            self.thumb_debouncer.set_stroke_active(active_now);
        }
        self.sync_thumbnail_refresh_if_needed();

        if is_pure_paint_tool && changed && matches!(kind, POINTER_DOWN | POINTER_MOVE | POINTER_UP)
        {
            #[cfg(not(target_family = "wasm"))]
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            #[cfg(target_family = "wasm")]
            let ms = crate::clock::performance_now_ms() - t0;
            self.last_stroke_latency_ms = Some(ms);
        }
        let notice_changed = prev_notice
            .as_deref()
            .is_some_and(|prev| prev != self.status_notice.as_str());
        let guard_changed = self.text_layer_guard_gen != prev_guard_gen;
        let actions_changed = self.actions.mutation_revision != prev_actions_rev;
        let touch_assist_changed = self.touch_assist_signature() != prev_touch_assist_sig;
        let should_wake_ui = match kind {
            POINTER_MOVE => {
                if changed && is_eyedropper {
                    let elapsed = (timestamp_ms - self.last_eyedropper_wake_ms).abs();
                    if elapsed >= 70.0 || self.last_eyedropper_wake_ms < 0.0 {
                        self.last_eyedropper_wake_ms = timestamp_ms;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            POINTER_DOWN => {
                if notice_changed || guard_changed || actions_changed || touch_assist_changed {
                    true
                } else if changed && (is_painting_tool_down || is_viewport_tool) {
                    false
                } else {
                    changed
                }
            }
            POINTER_UP | POINTER_CANCEL => {
                if is_eyedropper {
                    self.last_eyedropper_wake_ms = timestamp_ms;
                    true
                } else {
                    changed
                        || notice_changed
                        || guard_changed
                        || actions_changed
                        || touch_assist_changed
                }
            }
            _ => false,
        };
        let doc_overlay_bumped = self.active_doc().overlay_revision != prev_overlay_rev;
        let overlay_changed = if is_pure_paint_tool || is_viewport_tool {
            doc_overlay_bumped
        } else {
            doc_overlay_bumped || (changed && (kind != POINTER_MOVE || is_overlay_tool))
        };
        if should_wake_ui {
            self.bridge_mutated = true;
        }
        crate::native_bridge::sync_freehand_stroke_active_flag(self.is_freehand_stroke_active());
        crate::native_bridge::sync_live_brush_cursor_diameter(self.live_brush_cursor_diameter());
        (changed, should_wake_ui, overlay_changed)
    }
}
