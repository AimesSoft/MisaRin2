use super::chrome::{
    CanvasWidgets, RULER_SIZE, controller_event_button, hover_pos_in_paint_area,
    normalize_gdk_rotation_deg, wrap_angle_rad,
};
use super::CanvasState;
use bern_gtk::glib;
use bern_gtk::gtk::{self, gdk, prelude::*};
use misa_rin_core::core_state::{
    DEVICE_STYLUS, DEVICE_STYLUS_ERASER, GESTURE_PINCH_PAN_ROTATE, MOD_ALT, MOD_SECONDARY,
    POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
};
use misa_rin_core::native_bridge;
use misa_rin_core::native_bridge::gtk_input::{StylusCancelAction, StylusDownAction};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn attach_stylus_controller(
    root: &gtk::Overlay,
    widgets: &CanvasWidgets,
    state: &Rc<RefCell<CanvasState>>,
    im: &gtk::IMMulticontext,
) {
    // 1. Stylus controller (Wacom / Huion / XP-Pen pressure + tilt + eraser end)
    let stylus = gtk::GestureStylus::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        stylus.connect_down(move |g, x, y| {
            widgets_c.grab_focus();
            {
                let mut st = state.borrow_mut();
                match st.stylus_contact.down_action() {
                    StylusDownAction::IgnoreDuplicate => return,
                    StylusDownAction::StartStroke => {}
                    StylusDownAction::ResumeCancelledStroke => {
                        if !native_bridge::is_freehand_stroke_active() {
                            st.stylus_contact.reset();
                            st.active_drawing = false;
                            st.stylus_button = 0;
                            st.last_stylus_pressure = 0.0;
                        } else {
                            // The stylus gesture was cancelled while the pen crossed
                            // outside the canvas/window surface, and the pen re-entered
                            // while still pressed. Resume the same stroke cleanly.
                            g.set_state(gtk::EventSequenceState::Claimed);
                            st.stylus_contact.resume_cancelled();
                            st.pen_hover_active = true;
                            let vw = widgets_c.width() as f64;
                            let vh = widgets_c.height() as f64;
                            st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
                            st.last_drag_x = x;
                            st.last_drag_y = y;
                            let is_eraser = g
                                .device_tool()
                                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
                            let dev = if is_eraser {
                                DEVICE_STYLUS_ERASER
                            } else {
                                DEVICE_STYLUS
                            };
                            let mut mods = st.current_modifiers();
                            if st.stylus_button == 3 {
                                mods |= MOD_ALT | MOD_SECONDARY;
                            }
                            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
                            st.hover_canvas_pos = Some((cx, cy));
                            st.stylus_contact.record_contact(cx, cy, dev);
                            let pressure = if st.stylus_pressure_enabled {
                                match g.axis(gdk::AxisUse::Pressure) {
                                    Some(raw_p) if raw_p.is_finite() => {
                                        let p = raw_p.clamp(0.0, 1.0);
                                        st.last_stylus_pressure = p;
                                        p
                                    }
                                    _ => st.last_stylus_pressure,
                                }
                            } else {
                                1.0
                            };
                            let tx = g.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0).clamp(-1.0, 1.0);
                            let ty = g.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0).clamp(-1.0, 1.0);
                            let barrel_rot = g
                                .axis(gdk::AxisUse::Rotation)
                                .map(normalize_gdk_rotation_deg)
                                .unwrap_or(0.0);
                            let now = st.now_ms();
                            let ts = st
                                .event_clock
                                .sample(g.current_event_time(), now)
                                .unwrap_or(now);
                            if native_bridge::dispatch_pointer_event_ext(
                                POINTER_MOVE,
                                cx,
                                cy,
                                pressure,
                                tx,
                                ty,
                                barrel_rot,
                                dev,
                                mods,
                                ts,
                            ) {
                                st.pending_sync = true;
                            }
                            st.pending_dirty.canvas = true;
                            st.pending_dirty.rulers = true;
                            st.sync_widget_cursor(&widgets_c.root);
                            return;
                        }
                    }
                }
            }
            if x < RULER_SIZE || y < RULER_SIZE {
                return;
            }
            g.set_state(gtk::EventSequenceState::Claimed);
            let mut st = state.borrow_mut();
            st.clear_single_tap_state(true);
            let btn = controller_event_button(g);
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            st.stylus_contact.begin(dev);
            st.pen_hover_active = true;
            st.stylus_button = btn;
            st.hover_view_pos = Some((x, y));
            st.last_drag_x = x;
            st.last_drag_y = y;
            let mods_base = st.current_modifiers();
            let alt_held = btn == 3 || (mods_base & MOD_ALT) != 0;

            if btn == 2
                || (!is_eraser
                    && !alt_held
                    && ((st.space_pressed && !native_bridge::text_is_editing())
                        || st.active_tool_is("hand")))
            {
                st.view_panning = true;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            if !is_eraser && !alt_held && st.active_tool_is("rotate") {
                st.view_rotating = true;
                let (cx, cy) = CanvasState::viewport_paint_center(
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                st.rotate_last_angle = Some((y - cy).atan2(x - cx));
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }

            let mut mods = mods_base;
            if btn == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (cx, cy) =
                st.view_to_canvas(x, y, widgets_c.width() as f64, widgets_c.height() as f64);
            st.hover_canvas_pos = Some((cx, cy));
            st.stylus_contact.record_contact(cx, cy, dev);
            // When GTK/Wayland omits the Pressure axis on initial down, pass 0.0 (not 1.0)
            // so CoreState's deferred start stamp waits for the first real pressure sample
            // instead of baking a full-width blob.
            let pressure = if st.stylus_pressure_enabled {
                g.axis(gdk::AxisUse::Pressure)
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0)
            } else {
                1.0
            };
            st.last_stylus_pressure = pressure;
            let tx = g.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let ty = g.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let barrel_rot = g
                .axis(gdk::AxisUse::Rotation)
                .map(normalize_gdk_rotation_deg)
                .unwrap_or(0.0);
            let ts = st.now_ms();
            st.event_clock.begin(g.current_event_time(), ts);
            st.active_drawing = true;
            if native_bridge::dispatch_pointer_event_ext(
                POINTER_DOWN,
                cx,
                cy,
                pressure,
                tx,
                ty,
                barrel_rot,
                dev,
                mods,
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        stylus.connect_motion(move |g, x, y| {
            let mut st = state.borrow_mut();
            if !st.stylus_contact.touch_motion() {
                return;
            }
            st.pen_hover_active = true;
            st.hover_view_pos = Some((x, y));
            if st.view_panning {
                let dx = x - st.last_drag_x;
                let dy = y - st.last_drag_y;
                st.last_drag_x = x;
                st.last_drag_y = y;
                if native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    0.0,
                    dx,
                    dy,
                    0.0,
                    0.0,
                ) {
                    st.pending_sync = true;
                    st.pending_dirty.canvas = true;
                    st.pending_dirty.rulers = true;
                    if st.has_vector_overlay() {
                        st.pending_dirty.overlay = true;
                    }
                }
                return;
            }
            if st.view_rotating {
                let (cx, cy) = CanvasState::viewport_paint_center(
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                if (x - cx).hypot(y - cy) >= 4.0 {
                    let angle = (y - cy).atan2(x - cx);
                    if let Some(prev) = st.rotate_last_angle {
                        let d_angle = wrap_angle_rad(angle - prev);
                        if d_angle.abs() > 1e-6
                            && native_bridge::dispatch_gesture_at(
                                GESTURE_PINCH_PAN_ROTATE,
                                1.0,
                                d_angle,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                            )
                        {
                            st.pending_sync = true;
                            st.pending_dirty.canvas = true;
                            st.pending_dirty.rulers = true;
                            if st.has_vector_overlay() {
                                st.pending_dirty.overlay = true;
                            }
                        }
                    }
                    st.rotate_last_angle = Some(angle);
                }
                return;
            }
            let view_w = widgets_c.width() as f64;
            let view_h = widgets_c.height() as f64;
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            let mut mods = st.current_modifiers();
            if st.stylus_button == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let now = st.now_ms();
            let now_ts = st
                .event_clock
                .sample(g.current_event_time(), now)
                .unwrap_or(now);
            let mut any_changed = false;

            // Consume all coalesced high-frequency tablet samples from GTK4's stylus backlog
            // (200-300Hz Wayland/X11 tablet events compressed between 60Hz frames).
            // Skip backlog draining during 3D layer camera drag so only the latest pose is dispatched.
            if !native_bridge::is_scene3d_camera_dragging()
                && let Some(backlog) = g.backlog()
            {
                if !backlog.is_empty() {
                    // GDK4 `GdkTimeCoord.axes` is indexed by `GdkAxisUse` integer values:
                    // Ignore=0, X=1, Y=2, DeltaX=3, DeltaY=4, Pressure=5, Xtilt=6, Ytilt=7.
                    use glib::translate::IntoGlib;
                    let x_idx = gdk::AxisUse::X.into_glib() as usize;
                    let y_idx = gdk::AxisUse::Y.into_glib() as usize;
                    let p_idx = gdk::AxisUse::Pressure.into_glib() as usize;
                    let xt_idx = gdk::AxisUse::Xtilt.into_glib() as usize;
                    let yt_idx = gdk::AxisUse::Ytilt.into_glib() as usize;
                    let rot_idx = gdk::AxisUse::Rotation.into_glib() as usize;
                    for coord in backlog.iter() {
                        let Some(bts) = st.event_clock.sample(coord.time(), now) else {
                            continue;
                        };
                        let flags = coord.flags();
                        if !flags.contains(gdk::AxisFlags::X | gdk::AxisFlags::Y) {
                            continue;
                        }
                        let axes = coord.axes();
                        let bx = axes[x_idx];
                        let by = axes[y_idx];
                        if !bx.is_finite() || !by.is_finite() {
                            continue;
                        }
                        // GDK history excludes the current motion. Stationary
                        // samples can still carry a pressure peak. X11 tools can
                        // have an empty axis mask despite populated axis values.
                        let bp = if st.stylus_pressure_enabled {
                            if axes[p_idx].is_finite()
                                && (flags.contains(gdk::AxisFlags::PRESSURE)
                                    || flags == (gdk::AxisFlags::X | gdk::AxisFlags::Y))
                            {
                                let p = axes[p_idx].clamp(0.0, 1.0);
                                st.last_stylus_pressure = p;
                                p
                            } else {
                                st.last_stylus_pressure
                            }
                        } else {
                            1.0
                        };
                        let btx =
                            if flags.contains(gdk::AxisFlags::XTILT) && axes[xt_idx].is_finite() {
                                axes[xt_idx].clamp(-1.0, 1.0)
                            } else {
                                0.0
                            };
                        let bty =
                            if flags.contains(gdk::AxisFlags::YTILT) && axes[yt_idx].is_finite() {
                                axes[yt_idx].clamp(-1.0, 1.0)
                            } else {
                                0.0
                            };
                        let brot = if flags.contains(gdk::AxisFlags::ROTATION) {
                            axes.get(rot_idx)
                                .copied()
                                .map(normalize_gdk_rotation_deg)
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        let (bcx, bcy) = st.view_to_canvas(bx, by, view_w, view_h);
                        if native_bridge::dispatch_pointer_event_ext(
                            POINTER_MOVE,
                            bcx,
                            bcy,
                            bp,
                            btx,
                            bty,
                            brot,
                            dev,
                            mods,
                            bts,
                        ) {
                            any_changed = true;
                        }
                    }
                }
            }

            let (cx, cy) = st.view_to_canvas(x, y, view_w, view_h);
            st.hover_canvas_pos = Some((cx, cy));
            st.stylus_contact.record_contact(cx, cy, dev);
            let pressure = if st.stylus_pressure_enabled {
                match g.axis(gdk::AxisUse::Pressure) {
                    Some(raw_p) if raw_p.is_finite() => {
                        let p = raw_p.clamp(0.0, 1.0);
                        st.last_stylus_pressure = p;
                        p
                    }
                    _ => st.last_stylus_pressure,
                }
            } else {
                1.0
            };
            let tx = g.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let ty = g.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0).clamp(-1.0, 1.0);
            let barrel_rot = g
                .axis(gdk::AxisUse::Rotation)
                .map(normalize_gdk_rotation_deg)
                .unwrap_or(0.0);
            if native_bridge::dispatch_pointer_event_ext(
                POINTER_MOVE,
                cx,
                cy,
                pressure,
                tx,
                ty,
                barrel_rot,
                dev,
                mods,
                now_ts,
            ) {
                any_changed = true;
            }
            if any_changed {
                // Coalesce pixel sync & GPU upload strictly to the VSync tick callback.
                st.pending_sync = true;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            } else {
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        stylus.connect_up(move |g, x, y| {
            let mut st = state.borrow_mut();
            if !st.stylus_contact.is_active() {
                return;
            }
            let was_cancelled = st.stylus_contact.is_cancelled();
            let saved_contact_pos = st.stylus_contact.last_canvas_pos();
            let btn = st.stylus_button;
            st.stylus_contact.finish_up();
            st.stylus_button = 0;
            st.active_drawing = false;
            st.arm_ui_touch_guard_cooldown();
            let vw = widgets_c.width() as f64;
            let vh = widgets_c.height() as f64;
            st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
            if st.hover_view_pos.is_none() {
                st.hover_canvas_pos = None;
            }
            if st.view_panning || st.view_rotating {
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                st.sync_widget_cursor(&widgets_c.root);
                let _ = native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                );
                st.sync_metadata_from_bridge(false);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            let (cx, cy) = if was_cancelled {
                saved_contact_pos.unwrap_or_else(|| st.view_to_canvas(x, y, vw, vh))
            } else {
                st.view_to_canvas(x, y, vw, vh)
            };
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            let mut mods = st.current_modifiers();
            if btn == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let ts = st.event_ms(g.current_event_time());
            let up_p = if st.stylus_pressure_enabled {
                g.axis(gdk::AxisUse::Pressure)
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let up_rot = g
                .axis(gdk::AxisUse::Rotation)
                .map(normalize_gdk_rotation_deg)
                .unwrap_or(0.0);
            st.last_stylus_pressure = 0.0;
            if native_bridge::dispatch_pointer_event_ext(
                POINTER_UP, cx, cy, up_p, 0.0, 0.0, up_rot, dev, mods, ts,
            ) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                widgets_c.apply_dirty(&mut st);
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        stylus.connect_proximity(move |_g, _x, _y| {
            let mut st = state.borrow_mut();
            if st.finalize_cancelled_stylus_stroke(&widgets_c.root) {
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        stylus.connect_cancel(move |g, _seq| {
            let mut st = state.borrow_mut();
            if !st.stylus_contact.is_active() {
                return;
            }
            let keep_stroke_alive = native_bridge::is_freehand_stroke_active()
                && !st.view_panning
                && !st.view_rotating
                && st.stylus_button == 1;
            if st.stylus_contact.cancel(keep_stroke_alive) == StylusCancelAction::KeepStrokeAlive {
                // Keep the active freehand stroke alive across a cancelled gesture
                // (e.g. pen tip leaving and re-entering the canvas/window surface).
                // Re-entering while pressed (`down`/`motion`) resumes it; lifting
                // (`up`, hover `proximity`, mouse/touch takeover, tool change, or
                // unmap) finalizes it at the last contact coordinate.
                st.arm_ui_touch_guard_cooldown();
                st.sync_widget_cursor(&widgets_c.root);
                return;
            }
            st.stylus_button = 0;
            st.active_drawing = false;
            st.arm_ui_touch_guard_cooldown();
            st.last_stylus_pressure = 0.0;
            st.hover_view_pos = None;
            let (cx, cy) = st.hover_canvas_pos.take().unwrap_or((0.0, 0.0));
            if st.view_panning || st.view_rotating {
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            let is_eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            let dev = if is_eraser {
                DEVICE_STYLUS_ERASER
            } else {
                DEVICE_STYLUS
            };
            let ts = st.now_ms();
            if native_bridge::dispatch_pointer_event(
                POINTER_CANCEL,
                cx,
                cy,
                0.0,
                0.0,
                0.0,
                dev,
                st.current_modifiers(),
                ts,
            ) {
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    root.add_controller(stylus);

}
