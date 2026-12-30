//! Pointer-down entry handling modal overlays, 3D gizmos/camera, and freehand brush/deform stroke start.

use super::*;

impl CoreState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pointer_down_impl(
        &mut self,
        tool: CanvasTool,
        pos: Point2,
        pressure: f64,
        raw_pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        barrel_rotation_deg: f64,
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
        self.flush_pending_property_transactions();

        // When Color Range selection dialog is active, route canvas clicks/drags to its eyedropper.
        if self.active_doc().color_range.is_some()
            && !matches!(tool, CanvasTool::Hand | CanvasTool::Rotate)
        {
            let eff_mode = if (modifiers & MOD_SHIFT) != 0 || (hardware_modifiers & MOD_SHIFT) != 0
            {
                ColorRangeEyedropperMode::Add
            } else if (modifiers & MOD_ALT) != 0 || (hardware_modifiers & MOD_ALT) != 0 {
                ColorRangeEyedropperMode::Subtract
            } else {
                self.active_doc()
                    .color_range
                    .as_ref()
                    .map(|cr| cr.eyedropper_mode.clone())
                    .unwrap_or(ColorRangeEyedropperMode::Sample)
            };
            if let Some(cr) = self.active_doc_mut().color_range.as_mut() {
                cr.active_drag_mode = Some(eff_mode.clone());
                cr.last_drag_argb = None;
            }
            return self
                .active_doc_mut()
                .color_range_sample_at(pos, eff_mode, false);
        }

        // When Free Transform is active, route to its handles and block painting tools from bleeding through.
        if self.active_doc().free_transform.is_some()
            && !matches!(tool, CanvasTool::Hand | CanvasTool::Rotate)
        {
            let zoom = self.active_doc().view_zoom;
            if let Some(ft) = self.active_doc_mut().free_transform.as_mut() {
                if ft.state.begin_drag(pos, zoom).is_some() {
                    self.active_doc_mut().mark_overlay_changed();
                    return true;
                }
            }
            return false;
        }

        // Check perspective vanishing point drag if perspective guide is visible.
        if self.active_doc().perspective.visible
            && self.active_doc().perspective.mode != CreativePerspectiveMode::Off
            && !matches!(tool, CanvasTool::Hand | CanvasTool::Rotate)
        {
            let hit_r = 16.0 / self.active_doc().view_zoom.max(0.1);
            let before_guide = sanitize_perspective_guide(&self.active_doc().perspective);
            let doc_id = self.active_doc().id.clone();
            if self
                .active_doc_mut()
                .perspective
                .pointer_down(pos, hit_r)
                .is_some()
            {
                self.pending_perspective_undo = Some(PendingPerspectiveTransaction {
                    doc_id,
                    initial_guide: before_guide,
                });
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
        }

        // 3D 图层画布操纵器（Gizmo）手柄命中检测：支持 X/Y/Z 三轴非均匀缩放、单轴旋转与平移
        if self.scene3d_gizmo_mode != misa_rin_creative::Scene3dGizmoMode::None
            && !matches!(
                tool,
                CanvasTool::Hand | CanvasTool::Rotate | CanvasTool::Eyedropper
            )
        {
            let gizmo_hit = {
                let doc = self.active_doc();
                doc.selected_layer().filter(|l| !l.locked).and_then(|l| {
                    let s3d = l.scene_3d.as_deref()?;
                    let ov = compute_scene3d_gizmo_overlay(
                        s3d,
                        doc.width,
                        doc.height,
                        self.scene3d_gizmo_mode,
                        self.scene3d_gizmo_active_axis,
                    )?;
                    let (axis, dir) = hit_test_scene3d_gizmo(&ov, pos, doc.view_zoom)?;
                    Some((
                        l.id.clone(),
                        axis,
                        dir,
                        s3d.params.camera,
                        s3d.params.facial_features.head.scale_xyz,
                        s3d.meta_snapshot(),
                    ))
                })
            };
            if let Some((layer_id, axis, dir, initial_camera, initial_scale_xyz, initial_meta)) =
                gizmo_hit
            {
                self.scene3d_preview_initial_meta = None;
                self.scene3d_gizmo_active_axis = Some(axis);
                self.scene3d_gizmo_drag = Some(Scene3dGizmoDragSession {
                    layer_id,
                    mode: self.scene3d_gizmo_mode,
                    axis,
                    start_pos: pos,
                    last_pos: pos,
                    axis_dir_2d: dir,
                    initial_camera,
                    initial_scale_xyz,
                    initial_meta,
                    moved: false,
                });
                crate::native_bridge::sync_scene3d_camera_dragging_flag(true);
                self.active_doc_mut().mark_overlay_changed();
                return true;
            }
        }

        // 3D 图层相机操控：当活动图层是 3D 图层且（LayerAdjust 工具 或 悬浮条旋转模式）时接管拖拽
        let wants_scene3d_camera = self
            .active_doc()
            .selected_layer()
            .is_some_and(|l| l.scene_3d.is_some())
            && (tool == CanvasTool::LayerAdjust
                || (self.scene3d_orbit_mode
                    && !matches!(
                        tool,
                        CanvasTool::Hand
                            | CanvasTool::Rotate
                            | CanvasTool::Eyedropper
                            | CanvasTool::Selection
                            | CanvasTool::Lasso
                            | CanvasTool::SelectionPen
                            | CanvasTool::MagicWand
                            | CanvasTool::Text
                    )));
        if wants_scene3d_camera {
            let Some((layer_id, locked)) = self
                .active_doc()
                .selected_layer()
                .map(|l| (l.id.clone(), l.locked))
            else {
                return false;
            };
            if locked {
                return false;
            }
            if self.guard_active_scene3d_missing() {
                return true;
            }
            self.scene3d_preview_initial_meta = None;
            let Some((initial_camera, initial_meta)) = self
                .active_doc()
                .layer_index(&layer_id)
                .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                .map(|s| (s.params.camera, s.meta_snapshot()))
            else {
                return false;
            };
            self.scene3d_camera_drag = Some(Scene3dCameraDragSession {
                layer_id,
                start_pos: pos,
                last_pos: pos,
                initial_camera,
                initial_meta,
                moved: false,
            });
            crate::native_bridge::sync_scene3d_camera_dragging_flag(true);
            return true;
        }

        // Browsers can compile WebAssembly one function at a time. Isolate the
        // other tool handlers so a pencil tap doesn't compile text or paths.
        // Each closure runs synchronously on the current input event.
        #[cfg_attr(target_family = "wasm", inline(never))]
        #[cfg_attr(not(target_family = "wasm"), inline(always))]
        fn run_tool_handler<T>(handle: impl FnOnce() -> T) -> T {
            handle()
        }

        match tool {
            CanvasTool::Crop => false, // Routed by crop_pointer before painting.
            CanvasTool::Hand
            | CanvasTool::Rotate
            | CanvasTool::Eyedropper
            | CanvasTool::Bucket
            | CanvasTool::MagicWand
            | CanvasTool::PerspectivePen
            | CanvasTool::CurvePen
            | CanvasTool::VectorPen
            | CanvasTool::Selection
            | CanvasTool::Lasso
            | CanvasTool::EncloseFill
            | CanvasTool::Text
            | CanvasTool::LayerAdjust
            | CanvasTool::Shape => self.pointer_down_non_freehand_tool(
                tool,
                pos,
                pressure,
                raw_pressure,
                tilt_x,
                tilt_y,
                pressure_source,
                device_type,
                modifiers,
                hardware_modifiers,
                timestamp_ms,
                params,
                primary_color,
                is_erase,
                history_limit,
            ),

            CanvasTool::Pen
            | CanvasTool::Eraser
            | CanvasTool::IntersectEraser
            | CanvasTool::SelectionPen
            | CanvasTool::Spray
            | CanvasTool::Scatter
            | CanvasTool::Smudge
            | CanvasTool::Grab
            | CanvasTool::Liquify => {
                let selecting = tool == CanvasTool::SelectionPen;
                let selection_erase = selecting
                    && ((self.selection_pen_mode == SelectionPenMode::Erase
                        || device_type == DEVICE_STYLUS_ERASER)
                        ^ (modifiers & MOD_ALT != 0));
                let (layer_id, is_3d_layer) = if selecting {
                    // Selection strokes are independent of layer locks, text and the old mask.
                    (String::new(), false)
                } else {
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
                    let is_3d_layer = self
                        .active_doc()
                        .layer_index(&layer_id)
                        .is_some_and(|i| self.active_doc().layers[i].scene_3d.is_some());

                    (layer_id, is_3d_layer)
                };
                let is_erase = !selecting && is_erase;
                let primary_color = if selecting {
                    0xFFFF_FFFF
                } else {
                    primary_color
                };

                // Shift + click straight line from previous Pen/Eraser endpoint.
                if matches!(tool, CanvasTool::Pen | CanvasTool::Eraser)
                    && (modifiers & MOD_SHIFT) != 0
                    && let Some(anchor) = self.active_doc().last_brush_anchor
                {
                    if device_type == DEVICE_TOUCH {
                        let session = self.build_pending_touch_session(
                            pos,
                            timestamp_ms,
                            pressure_source,
                            primary_color,
                            PendingTouchAction::BrushShiftLine {
                                layer_id,
                                anchor,
                                pressure,
                                raw_pressure,
                                tilt_x,
                                tilt_y,
                                is_3d_layer,
                            },
                        );
                        self.active_doc_mut().active_stroke = Some(session);
                        return false;
                    }
                    return run_tool_handler(|| {
                        self.execute_brush_shift_line(
                            tool,
                            layer_id,
                            anchor,
                            pos,
                            pressure,
                            raw_pressure,
                            tilt_x,
                            tilt_y,
                            pressure_source,
                            params,
                            primary_color,
                            is_erase,
                            is_3d_layer,
                            history_limit,
                        )
                    });
                }

                let base_diam = self.tool_diameter(&tool);
                let base_radius = (base_diam * 0.5).max(0.5);
                let init_dynamics = self.effective_brush_preset().build_dynamics();
                let init_paint_info = StrokeSampleInfo {
                    pressure: pressure.clamp(0.0, 1.0),
                    drawing_speed: 0.0,
                    x_tilt_deg: (tilt_x * 90.0).clamp(-60.0, 60.0),
                    y_tilt_deg: (tilt_y * 90.0).clamp(-60.0, 60.0),
                    barrel_rotation_deg,
                    canvas_rotation_deg: self.active_doc().view_rotation_deg,
                    ..StrokeSampleInfo::default()
                };
                let uses_pressure = pressure_source.enabled();
                let start_r = if uses_pressure {
                    let size_mult = init_dynamics.eval_size(&init_paint_info);
                    (base_radius * size_mult).max(0.02) as f32
                } else {
                    base_radius.max(0.5) as f32
                };

                // 3D 图层落笔时无缝启用屏幕空间代理绘制，保证全笔刷 100% 兼容并抬笔精确回投到 UV 自绘子层
                if is_3d_layer {
                    let mode =
                        Self::scene3d_proxy_mode_for_tool(&tool, is_erase, params.smudge_enabled);
                    self.active_doc_mut().begin_3d_stroke_proxy(&layer_id, mode);
                }
                // Start incremental 64×64 tile-delta undo instead of cloning the full 8–33MB layer!
                let tile_undo_started = if selecting {
                    if !self
                        .active_doc_mut()
                        .begin_selection_brush(selection_erase, history_limit)
                    {
                        return false;
                    }
                    true
                } else {
                    self.active_doc_mut()
                        .begin_tile_undo(&layer_id, history_limit)
                };
                if tile_undo_started
                    && !is_3d_layer
                    && matches!(tool, CanvasTool::Pen | CanvasTool::Eraser)
                {
                    self.active_doc_mut().prepare_shared_brush(&layer_id);
                }
                #[cfg(not(target_family = "wasm"))]
                {
                    self.hover_copy = None;
                }
                self.active_doc_mut().perspective.reset_lock();

                let uses_brush = matches!(
                    tool,
                    CanvasTool::Pen
                        | CanvasTool::Eraser
                        | CanvasTool::IntersectEraser
                        | CanvasTool::SelectionPen
                );
                let cached_brush_tip = if uses_brush {
                    self.resolve_active_brush_tip()
                } else {
                    None
                };
                let (
                    cached_custom_mask,
                    cached_rgba_tip,
                    cached_extra_masks,
                    cached_frame_selection_mode,
                ) = match cached_brush_tip {
                    Some(tip) => (
                        Some(tip.custom_mask),
                        tip.rgba_tip,
                        tip.extra_masks,
                        tip.frame_selection_mode,
                    ),
                    None => (None, None, Vec::new(), 0),
                };
                let cached_masked_custom_mask = if uses_brush {
                    self.resolve_active_masked_brush_mask()
                } else {
                    None
                };
                let cached_pattern_raster = if uses_brush {
                    self.resolve_active_pattern_raster()
                } else {
                    None
                };

                let mut session = self.build_new_stroke_session(
                    layer_id.clone(),
                    is_erase,
                    pos,
                    start_r,
                    base_radius,
                    timestamp_ms,
                    pressure_source,
                    primary_color,
                    cached_custom_mask,
                    None,
                    None,
                    None,
                    false,
                );
                session.custom_rgba_tip = cached_rgba_tip;
                session.custom_extra_masks = cached_extra_masks;
                session.custom_frame_selection_mode = cached_frame_selection_mode;
                session.masked_custom_mask = cached_masked_custom_mask;
                session.pattern_raster = cached_pattern_raster;
                session.tile_undo_active = tile_undo_started;
                session.selection_pen_erase = selection_erase;
                let streamline = self
                    .actions
                    .replay_smoothing
                    .map(|(enabled, _)| enabled)
                    .unwrap_or(
                        self.appearance_tuning.feature_streamline
                            && self.prefs.streamline_strength > 0.0,
                    );
                if uses_brush && streamline {
                    session.streamline = Some(LiveStreamline::new(self.active_doc().view_zoom));
                }
                session.last_tilt_x = tilt_x;
                session.last_tilt_y = tilt_y;
                session.last_barrel_rotation_deg = barrel_rotation_deg;
                session.last_mapped_pressure = pressure;
                let init_zoom = self.active_doc().view_zoom;
                session.last_drawing_speed =
                    session
                        .speed_smoother
                        .next_speed(pos.x * init_zoom, pos.y * init_zoom, 0.0);

                match tool {
                    CanvasTool::IntersectEraser if !is_3d_layer => {
                        // 「交叉线橡皮」工具：按下与拖拽期间只记录轨迹并显示临时路径预览，
                        // 松手后再一次性擦除碰到的线条并止步于交叉点。
                        session.intersect_eraser_active = true;
                        session.streamline = None;
                        session.pending_start_stamp = false;
                        session.intersect_eraser_points.push(
                            misa_rin_engine::api::intersect_eraser::IntersectErasePoint {
                                x: pos.x as f32,
                                y: pos.y as f32,
                                radius: (base_radius as f32).max(1.0),
                            },
                        );
                        crate::native_bridge::bump_pixel_revision();
                    }
                    CanvasTool::Pen
                    | CanvasTool::Eraser
                    | CanvasTool::IntersectEraser
                    | CanvasTool::SelectionPen => {
                        let is_plain_mouse = device_type == DEVICE_MOUSE && !uses_pressure;
                        self.stroke_smoother.begin(
                            pos,
                            start_r,
                            !params.snap_to_pixel,
                            is_plain_mouse,
                        );
                        // Only when the view minifies canvas content (< 1:1) and
                        // the user stabilizer is off: each whole logical screen
                        // pixel spans several canvas pixels, so raw mouse samples
                        // trace a visible staircase. At >= 1:1 the spatial
                        // stair-step gate handles Windows 150% DPI staircases.
                        if is_plain_mouse
                            && !params.snap_to_pixel
                            && session.streamline.is_none()
                            && self.prefs.stroke_stabilizer_strength <= 0.0001
                            && self.active_doc().view_zoom < 0.999
                        {
                            self.stroke_smoother.enable_mouse_filter();
                        }
                        if let Some(prev) = self.stroke_smoother.smooth_previous.as_mut() {
                            prev.pressure = session.last_mapped_pressure;
                            prev.speed = session.last_drawing_speed;
                            prev.tilt_x = tilt_x;
                            prev.tilt_y = tilt_y;
                            prev.barrel_rotation_deg = barrel_rotation_deg;
                        }
                        session.start_raw_pressure = raw_pressure;
                        if uses_pressure {
                            // Display the first dab in the reversible preview immediately.
                            // Commit only when a move or lift confirms the initial pressure.
                            session.pending_start_stamp = true;
                            crate::native_bridge::bump_pixel_revision();
                            session.smoothed_stylus_pressure = Some(pressure.clamp(0.0, 1.0));
                            session
                                .stabilizer
                                .start_with_pressure(pos, pressure.clamp(0.0, 1.0));
                        } else {
                            self.commit_start_stamp_for_session(&mut session, start_r, params);
                        }
                    }
                    CanvasTool::Spray => {
                        let eff_p = if session.pressure_source.enabled() {
                            pressure.clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        session.last_mapped_pressure = eff_p;
                        session.smoothed_stylus_pressure =
                            session.pressure_source.enabled().then_some(eff_p);
                        session.spray_active = true;
                        session.spray_last_pressure = eff_p;
                        session.spray_last_tick_ms = timestamp_ms;
                        let base_r = (self.prefs.spray_stroke_width * 0.5).max(0.5);
                        let (r, opacity) = Self::spray_smudge_params_for_pressure(base_r, eff_p);
                        let flow_scale = self.spray_dab_flow_scale(true);
                        session.last_radius = r as f32;
                        self.draw_spray_dabs_sym(
                            &layer_id,
                            vec![
                                pos.x as f32,
                                pos.y as f32,
                                r as f32,
                                (opacity * flow_scale).clamp(0.0, 1.0),
                            ],
                            primary_color,
                            is_erase,
                        );
                    }
                    CanvasTool::Scatter => {
                        let eff_p = if session.pressure_source.enabled() {
                            pressure.clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        session.last_mapped_pressure = eff_p;
                        session.smoothed_stylus_pressure =
                            session.pressure_source.enabled().then_some(eff_p);
                        session.scatter_active = true;
                        session.spray_last_pressure = eff_p;
                        session.spray_last_tick_ms = timestamp_ms;
                        session.spray_engine.update_settings(
                            crate::document::default_spray_settings(
                                self.prefs.scatter_stroke_width,
                            ),
                        );
                        session.last_radius =
                            session.spray_engine.settings().radius_for_pressure(eff_p) as f32;
                        let density_scale =
                            (f64::from(self.prefs.scatter_density) / 45.0).clamp(0.05, 2.8);
                        let size_scale = (22.0
                            / f64::from(self.prefs.scatter_particle_size).max(3.0))
                        .powf(0.72)
                        .clamp(0.32, 3.2);
                        let base_init = (10.0 * density_scale * size_scale).clamp(1.0, 36.0);
                        let count = Self::spray_splatter_count_for_pressure(
                            base_init.round() as usize,
                            eff_p,
                        );
                        self.emit_scatter(&mut session, count as f64, eff_p);
                    }
                    CanvasTool::Grab => {
                        // Diameter is fixed at contact. No brush preset, virtual
                        // pressure, stabilizer or initial stamp participates.
                        session.grab_device = Some(device_type);
                    }
                    CanvasTool::Smudge | CanvasTool::Liquify => {
                        let eff_p = if session.pressure_source.enabled() {
                            pressure.clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        session.last_mapped_pressure = eff_p;
                        session.smoothed_stylus_pressure =
                            session.pressure_source.enabled().then_some(eff_p);
                        session.last_radius = match tool {
                            CanvasTool::Smudge => {
                                session.marker = Some(Box::default());
                                let base_r = (self.prefs.smudge_stroke_width * 0.5).max(2.0);
                                Self::smudge_params_for_pressure(
                                    base_r,
                                    self.prefs.smudge_strength,
                                    eff_p,
                                )
                                .0 as f32
                            }
                            _ => {
                                let options = self.prefs.liquify_options;
                                session.liquify = Some(options);
                                let (radius, strength) = self.liquify_params_for_pressure(
                                    session.base_radius,
                                    options,
                                    eff_p,
                                );
                                if options.mode != PrefLiquifyMode::Push {
                                    if matches!(session.pressure_source, PressureSource::Stylus(_))
                                        && (options.size_pressure || options.strength_pressure)
                                    {
                                        session.pending_start_stamp = true;
                                        crate::native_bridge::bump_pixel_revision();
                                    } else {
                                        self.apply_liquify_dab_sym(
                                            &layer_id,
                                            pos,
                                            pos,
                                            radius,
                                            strength,
                                            options.mode,
                                        );
                                    }
                                }
                                radius as f32
                            }
                        };
                    }
                    _ => {}
                }

                self.active_doc_mut().active_stroke = Some(session);
                true
            }
        }
    }
}
