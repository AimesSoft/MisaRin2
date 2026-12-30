use super::chrome::{
    ActiveTouchPoint, CanvasWidgets, DOUBLE_TAP_GAP_MAX_MS, DOUBLE_TAP_MAX_DIST_PX,
    MULTI_FINGER_TAP_MAX_CENTROID_PX, MULTI_FINGER_TAP_MAX_MS, MULTI_FINGER_TAP_MAX_ROTATION_RAD,
    MULTI_FINGER_TAP_MAX_SCALE_DELTA, MULTI_FINGER_TAP_MAX_SPAN_DELTA_PX,
    MULTI_FINGER_TAP_MAX_STAGGER_MS, MULTI_FINGER_TAP_MAX_TRAVEL_PX,
    MULTI_FINGER_TAP_MIN_SCALE_SPAN_PX, POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS,
    PendingTap1Finalize, PrevSingleTap, RULER_SIZE, SINGLE_TAP_MAX_MS, SINGLE_TAP_MAX_TRAVEL_PX,
    SingleTapCandidate, TouchGestureAction, controller_event_is_stylus, hover_pos_in_paint_area,
    is_instant_commit_touch_tool, touch_event_widget_pos, wrap_angle_rad,
};
use super::{Actions, CanvasState};
use bern_gtk::glib;
use bern_gtk::gtk::{self, gdk, prelude::*};
use misa_rin_core::core_state::{
    DEVICE_TOUCH, GESTURE_PINCH_PAN_ROTATE, GESTURE_TWO_FINGER_TAP_UNDO, MOD_ALT, MOD_SECONDARY,
    POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
};
use misa_rin_core::native_bridge;
use misa_rin_core::native_bridge::gtk_input::xi2::PressureHistory;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn attach_drag_and_touch_gestures(
    root: &gtk::Overlay,
    widgets: &CanvasWidgets,
    state: &Rc<RefCell<CanvasState>>,
    im: &gtk::IMMulticontext,
    actions: &Actions,
) {
    // 2. Multi-click text selection controller (Capture phase: 2=word, 3=line/column, 4+=select all)
    let text_click = gtk::GestureClick::new();
    text_click.set_button(1);
    text_click.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        text_click.connect_pressed(move |g, n_press, x, y| {
            let mut st = state.borrow_mut();
            if st.stylus_contact.is_cancelled() {
                if st.finalize_cancelled_stylus_stroke(&widgets_c.root) {
                    widgets_c.apply_dirty(&mut st);
                }
            }
            if n_press <= 1 {
                st.text_multiclick_active = false;
                return;
            }
            if !native_bridge::text_is_editing()
                || st.stylus_contact.is_live_contact()
                || controller_event_is_stylus(g)
                || x < RULER_SIZE
                || y < RULER_SIZE
                || st.active_tool_is("hand")
                || st.active_tool_is("rotate")
            {
                st.text_multiclick_active = false;
                return;
            }
            let is_touch = g
                .current_event_device()
                .is_some_and(|d| d.source() == gdk::InputSource::Touchscreen)
                || g.current_event()
                    .is_some_and(|ev| ev.event_type() == gdk::EventType::TouchBegin);
            if is_touch
                && (!st.touch_drawing_enabled
                    || (st.block_ui_touch_while_drawing
                        && (st.stylus_contact.is_live_contact() || st.pen_hover_active)))
            {
                st.text_multiclick_active = false;
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            widgets_c.grab_focus();
            let (cx, cy) =
                st.view_to_canvas(x, y, widgets_c.width() as f64, widgets_c.height() as f64);
            st.hover_view_pos = Some((x, y));
            st.hover_canvas_pos = Some((cx, cy));
            let mods = st.current_modifiers();
            let count = (n_press as u32).clamp(2, 4);
            if native_bridge::dispatch_text_pointer_click(cx, cy, count, mods) {
                st.text_multiclick_active = true;
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            } else {
                st.text_multiclick_active = false;
            }
        });
    }
    {
        let state = state.clone();
        text_click.connect_released(move |_, _, _, _| {
            state.borrow_mut().text_multiclick_active = false;
        });
    }
    root.add_controller(text_click);

    // 2b. Mouse, touch and XInput2 pens without a GdkDeviceTool.
    // The signal observes only events already delivered to this GTK display.
    // Returning false leaves all event delivery and gesture handling to GTK.
    let display = root.display();
    let xi_history = (display.type_().name() == "GdkX11Display")
        .then(PressureHistory::open)
        .flatten()
        .map(|history| {
            let history = Rc::new(RefCell::new(history));
            let observer = history.clone();
            let handler = display.connect_local("xevent", false, move |args| {
                if let Ok(ptr) = args[1].get::<glib::types::Pointer>()
                    && let Ok(mut queue) = observer.try_borrow_mut()
                {
                    // SAFETY: GDK owns this XEvent until the signal returns.
                    unsafe { queue.observe(ptr) };
                }
                Some(false.to_value())
            });
            let handler = RefCell::new(Some(handler));
            root.connect_destroy(move |_| {
                if let Some(id) = handler.take() {
                    display.disconnect(id);
                }
            });
            history
        });
    let drag = gtk::GestureDrag::new();
    drag.set_button(0);
    {
        let xi_history = xi_history.clone();
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        drag.connect_drag_begin(move |g, start_x, start_y| {
            if controller_event_is_stylus(g) {
                return;
            }
            widgets_c.grab_focus();
            if start_x < RULER_SIZE || start_y < RULER_SIZE {
                return;
            }
            let mut st = state.borrow_mut();
            if st.stylus_contact.is_cancelled() {
                // Pen lifted outside the canvas and the user switched to mouse/touch.
                // Commit the suspended stroke cleanly instead of locking input.
                if st.finalize_cancelled_stylus_stroke(&widgets_c.root) {
                    widgets_c.apply_dirty(&mut st);
                }
            }
            if st.stylus_contact.is_live_contact() || st.text_multiclick_active {
                return;
            }
            let source = g.current_event_device().map(|d| d.source());
            let touch = source == Some(gdk::InputSource::Touchscreen)
                || g.current_event()
                    .is_some_and(|ev| ev.event_type() == gdk::EventType::TouchBegin);
            if !touch {
                st.clear_single_tap_state(true);
            } else if st.touch_multitouch_active {
                return;
            }
            if touch
                && st.block_ui_touch_while_drawing
                && (st.stylus_contact.is_live_contact() || st.pen_hover_active)
            {
                st.clear_single_tap_state(true);
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            st.hover_view_pos = Some((start_x, start_y));
            st.drag_start_x = start_x;
            st.drag_start_y = start_y;
            st.last_drag_x = start_x;
            st.last_drag_y = start_y;
            let btn = g.current_button();
            let mods_base = st.current_modifiers();
            let alt_held = btn == 3 || (mods_base & MOD_ALT) != 0;

            if btn == 2
                || (!alt_held
                    && ((st.space_pressed && !native_bridge::text_is_editing())
                        || st.active_tool_is("hand")))
            {
                st.drag_gesture_active = true;
                st.view_panning = true;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            if !alt_held && st.active_tool_is("rotate") {
                st.drag_gesture_active = true;
                st.view_rotating = true;
                let (cx, cy) = CanvasState::viewport_paint_center(
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                st.rotate_last_angle = Some((start_y - cy).atan2(start_x - cx));
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }

            if touch && !st.touch_drawing_enabled {
                return;
            }
            // Unlike GDK's zero-filled axis slot, an XI2 pressure valuator
            // present on button press identifies a pen even at zero pressure.
            // Avoid stamping a mouse dot before a light stroke gains pressure.
            let xi_pen = xi_history.as_ref().is_some_and(|history| {
                let scale = widgets_c.scale_factor() as f64;
                g.current_event()
                    .and_then(|event| {
                        let (sx, sy) = event.position()?;
                        history
                            .borrow_mut()
                            .take(event.time(), sx * scale, sy * scale, true)
                    })
                    .is_some()
            });
            st.drag_input
                .begin(touch, xi_pen || source == Some(gdk::InputSource::Pen));
            let (dev, pressure, tx, ty) = st.drag_sample(g, false);
            let mut mods = mods_base;
            if btn == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (cx, cy) = st.view_to_canvas(
                start_x,
                start_y,
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            st.hover_canvas_pos = Some((cx, cy));
            st.last_drag_canvas_pos = Some((cx, cy));
            let ts = st.now_ms();
            st.event_clock.begin(g.current_event_time(), ts);
            st.drag_gesture_active = true;
            st.active_drawing = true;
            if native_bridge::dispatch_pointer_event(
                POINTER_DOWN,
                cx,
                cy,
                pressure,
                tx,
                ty,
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
        drag.connect_drag_update(move |g, off_x, off_y| {
            let mut st = state.borrow_mut();
            if st.stylus_contact.is_live_contact()
                || st.text_multiclick_active
                || !st.drag_gesture_active
            {
                return;
            }
            let x = st.drag_start_x + off_x;
            let y = st.drag_start_y + off_y;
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
            let mut mods = st.current_modifiers();
            if g.current_button() == 3 {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (vw, vh) = (widgets_c.width() as f64, widgets_c.height() as f64);
            let mut changed = false;
            // GTK coalesces pointer motion while waiting for a new frame.
            // Replay its position history on both Wayland and X11, even
            // when no tablet axes are available for this pointer.
            if let Some(event) = g.current_event()
                && event.event_type() == gdk::EventType::MotionNotify
                && let Some((sx, sy)) = event.position()
            {
                use glib::translate::IntoGlib;
                let scale = widgets_c.scale_factor() as f64;
                let mut queue = xi_history.as_ref().map(|history| history.borrow_mut());
                let now = st.now_ms();
                for coord in event.history() {
                    let flags = coord.flags();
                    if !flags.contains(gdk::AxisFlags::X | gdk::AxisFlags::Y) {
                        continue;
                    }
                    let axes = coord.axes();
                    let bx = axes[gdk::AxisUse::X.into_glib() as usize];
                    let by = axes[gdk::AxisUse::Y.into_glib() as usize];
                    if !bx.is_finite() || !by.is_finite() {
                        continue;
                    }
                    let Some(ts) = st.event_clock.sample(coord.time(), now) else {
                        continue;
                    };
                    let axis = queue
                        .as_mut()
                        .and_then(|q| q.take(coord.time(), bx * scale, by * scale, false))
                        .or_else(|| {
                            flags
                                .contains(gdk::AxisFlags::PRESSURE)
                                .then(|| axes[gdk::AxisUse::Pressure.into_glib() as usize])
                        });
                    let (dev, pressure) = st.drag_input.sample(axis, false);
                    // History is in surface coordinates, drag offsets in widget coordinates.
                    let (cx, cy) = st.view_to_canvas(x + bx - sx, y + by - sy, vw, vh);
                    changed |= native_bridge::dispatch_pointer_event(
                        POINTER_MOVE,
                        cx,
                        cy,
                        pressure,
                        0.0,
                        0.0,
                        dev,
                        mods,
                        ts,
                    );
                }
                if let Some(queue) = queue.as_mut() {
                    queue.take(event.time(), sx * scale, sy * scale, false);
                }
            }
            let (dev, pressure, tx, ty) = st.drag_sample(g, false);
            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
            st.hover_canvas_pos = Some((cx, cy));
            st.last_drag_canvas_pos = Some((cx, cy));
            let ts = st.event_ms(g.current_event_time());
            changed |= native_bridge::dispatch_pointer_event(
                POINTER_MOVE,
                cx,
                cy,
                pressure,
                tx,
                ty,
                dev,
                mods,
                ts,
            );
            if changed {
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
        drag.connect_drag_end(move |g, off_x, off_y| {
            let mut st = state.borrow_mut();
            if st.stylus_contact.is_live_contact() {
                return;
            }
            let x = st.drag_start_x + off_x;
            let y = st.drag_start_y + off_y;
            let vw = widgets_c.width() as f64;
            let vh = widgets_c.height() as f64;
            if st.text_multiclick_active {
                st.text_multiclick_active = false;
                st.drag_gesture_active = false;
                st.last_drag_canvas_pos = None;
                st.active_drawing = false;
                st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
                if st.hover_view_pos.is_none() {
                    st.hover_canvas_pos = None;
                }
                st.sync_widget_cursor(&widgets_c.root);
                return;
            }
            if !st.drag_gesture_active {
                return;
            }
            st.drag_gesture_active = false;
            st.last_drag_canvas_pos = None;
            st.active_drawing = false;
            st.arm_ui_touch_guard_cooldown();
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
            let (dev, pressure, tx, ty) = st.drag_sample(g, true);
            let mods = st.current_modifiers();
            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
            let ts = st.event_ms(g.current_event_time());
            if native_bridge::dispatch_pointer_event(
                POINTER_UP, cx, cy, pressure, tx, ty, dev, mods, ts,
            ) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                widgets_c.apply_dirty(&mut st);
            }
            if dev == DEVICE_TOUCH {
                if let Some(pending) = st.pending_tap1_finalize.take() {
                    let committed_undo = st.did_touch_tap_commit_undo(
                        &pending.tool,
                        pending.start_pixel_rev,
                        pending.start_overlay_rev,
                    );
                    st.prev_single_tap = Some(PrevSingleTap {
                        up_ms: pending.up_ms,
                        down_x: pending.down_x,
                        down_y: pending.down_y,
                        committed_undo,
                    });
                }
            } else {
                st.pending_tap1_finalize = None;
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        drag.connect_cancel(move |g, _seq| {
            let mut st = state.borrow_mut();
            if st.stylus_contact.is_live_contact() || !st.drag_gesture_active {
                return;
            }
            st.text_multiclick_active = false;
            st.drag_gesture_active = false;
            st.active_drawing = false;
            st.clear_single_tap_state(true);
            st.arm_ui_touch_guard_cooldown();
            st.hover_view_pos = None;
            let fallback_pos = st.hover_canvas_pos.take().unwrap_or((0.0, 0.0));
            let (cx, cy) = st.last_drag_canvas_pos.take().unwrap_or(fallback_pos);
            if st.view_panning || st.view_rotating {
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                st.sync_widget_cursor(&widgets_c.root);
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                widgets_c.apply_dirty(&mut st);
                return;
            }
            let (dev, _pressure, tx, ty) = st.drag_sample(g, true);
            let mods = st.current_modifiers();
            let ts = st.now_ms();
            let ptr_kind = if dev != DEVICE_TOUCH && native_bridge::is_freehand_stroke_active() {
                POINTER_UP
            } else {
                POINTER_CANCEL
            };
            if native_bridge::dispatch_pointer_event(ptr_kind, cx, cy, 0.0, tx, ty, dev, mods, ts) {
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
            st.sync_widget_cursor(&widgets_c.root);
        });
    }
    root.add_controller(drag);

    // 2c. Canvas-level touchscreen gesture tracker (Capture phase):
    // - Two-finger quick tap -> Undo (`actions.undo`), Three-finger+ quick tap -> Redo (`actions.redo`)
    // - Single-finger double-tap canvas Undo (touch-only, with zero-residue rollback when touch drawing is on)
    let touch_ctrl = gtk::EventControllerLegacy::new();
    touch_ctrl.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        let on_undo = actions.undo.clone();
        let on_redo = actions.redo.clone();
        touch_ctrl.connect_event(move |_, ev| {
            let ev_type = ev.event_type();
            if !matches!(
                ev_type,
                gdk::EventType::TouchBegin
                    | gdk::EventType::TouchUpdate
                    | gdk::EventType::TouchEnd
                    | gdk::EventType::TouchCancel
            ) {
                return glib::Propagation::Proceed;
            }
            if ev.device_tool().is_some()
                || !ev
                    .device()
                    .map_or(true, |d| d.source() == gdk::InputSource::Touchscreen)
            {
                return glib::Propagation::Proceed;
            }

            let seq = ev.event_sequence();
            let pos = touch_event_widget_pos(&widgets_c.root, ev);
            let gesture_action = {
                let mut st = state.borrow_mut();
                let now_ms = st.now_ms();
                let mut action = TouchGestureAction::None;

                if st.block_ui_touch_while_drawing
                    && (st.stylus_contact.is_live_contact() || st.pen_hover_active)
                {
                    st.touch_active_points.remove(&seq);
                    if st.touch_active_points.is_empty() {
                        st.reset_touch_tracking();
                    } else {
                        st.touch_gesture_cancelled = true;
                        st.clear_single_tap_state(true);
                    }
                    return glib::Propagation::Proceed;
                }

                match ev_type {
                    gdk::EventType::TouchBegin => {
                        let (x, y) = match pos {
                            Some(p) => p,
                            None => {
                                st.clear_single_tap_state(true);
                                return glib::Propagation::Proceed;
                            }
                        };
                        let was_empty = st.touch_active_points.is_empty();
                        st.touch_active_points.insert(
                            seq.clone(),
                            ActiveTouchPoint {
                                start_x: x,
                                start_y: y,
                                cur_x: x,
                                cur_y: y,
                            },
                        );
                        let count = st.touch_active_points.len();
                        if was_empty {
                            st.touch_multitouch_active = false;
                            st.touch_gesture_cancelled = false;
                            st.touch_multitouch_transformed = false;
                            st.touch_multitouch_ever_released = false;
                            st.touch_multi_initial = None;
                            st.touch_max_fingers = 1;
                            st.touch_gesture_start_ms = now_ms;
                            st.touch_max_travel = 0.0;
                            st.pending_tap1_finalize = None;
                        } else {
                            st.touch_max_fingers = st.touch_max_fingers.max(count);
                        }

                        if count >= 2 || st.touch_multitouch_active {
                            let rollback_instant_finger1 = if st.touch_drawing_enabled
                                && st.drag_gesture_active
                                && st.active_drawing
                                && !st.view_panning
                                && !st.view_rotating
                            {
                                st.single_tap_candidate.as_ref().is_some_and(|cand| {
                                    is_instant_commit_touch_tool(&cand.tool)
                                        && if cand.tool == "magic_wand" {
                                            native_bridge::current_overlay_revision()
                                                != cand.start_overlay_rev
                                        } else {
                                            native_bridge::current_pixel_revision()
                                                != cand.start_pixel_rev
                                        }
                                })
                            } else {
                                false
                            };
                            let entering_multi = !st.touch_multitouch_active;
                            st.touch_multitouch_active = true;
                            if entering_multi {
                                if (now_ms - st.touch_gesture_start_ms)
                                    > MULTI_FINGER_TAP_MAX_STAGGER_MS
                                    || st.touch_max_travel > MULTI_FINGER_TAP_MAX_TRAVEL_PX
                                {
                                    st.touch_gesture_cancelled = true;
                                }
                                st.touch_multi_initial = st.current_touch_pair_metrics();
                            } else if st.touch_multitouch_ever_released
                                || (now_ms - st.touch_gesture_start_ms)
                                    > MULTI_FINGER_TAP_MAX_STAGGER_MS
                            {
                                st.touch_gesture_cancelled = true;
                            }
                            st.clear_single_tap_state(true);
                            st.cancel_active_touch_drag_for_gesture(&widgets_c.root);
                            if rollback_instant_finger1 {
                                let _ = native_bridge::dispatch_gesture(
                                    GESTURE_TWO_FINGER_TAP_UNDO,
                                    1.0,
                                    0.0,
                                    0.0,
                                    0.0,
                                );
                                st.sync_metadata_from_bridge(false);
                                st.pending_dirty.canvas = true;
                                st.pending_dirty.rulers = true;
                                if st.has_vector_overlay() {
                                    st.pending_dirty.overlay = true;
                                }
                            }
                            widgets_c.apply_dirty(&mut st);
                        } else if was_empty && !st.touch_multitouch_active {
                            let in_post_transform_cooldown = (now_ms
                                - st.last_multitouch_transform_end_ms)
                                < POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS;
                            if !in_post_transform_cooldown && st.is_single_tap_undo_allowed_at(x, y)
                            {
                                let (paired_tap1, tap1_committed_undo) =
                                    if let Some(prev) = st.prev_single_tap.as_ref() {
                                        let gap_ms = now_ms - prev.up_ms;
                                        let dist_px = (x - prev.down_x).hypot(y - prev.down_y);
                                        if gap_ms >= 0.0
                                            && gap_ms <= DOUBLE_TAP_GAP_MAX_MS
                                            && dist_px <= DOUBLE_TAP_MAX_DIST_PX
                                        {
                                            (true, prev.committed_undo)
                                        } else {
                                            (false, false)
                                        }
                                    } else {
                                        (false, false)
                                    };
                                if !paired_tap1 {
                                    st.prev_single_tap = None;
                                }
                                let tool = st.active_tool_name().to_string();
                                st.single_tap_candidate = Some(SingleTapCandidate {
                                    seq,
                                    down_ms: now_ms,
                                    down_x: x,
                                    down_y: y,
                                    max_travel: 0.0,
                                    paired_tap1,
                                    tap1_committed_undo,
                                    tool,
                                    start_pixel_rev: native_bridge::current_pixel_revision(),
                                    start_overlay_rev: native_bridge::current_overlay_revision(),
                                });
                            } else {
                                st.clear_single_tap_state(true);
                            }
                        }
                    }
                    gdk::EventType::TouchUpdate => {
                        if let Some((x, y)) = pos {
                            if let Some(pt) = st.touch_active_points.get_mut(&seq) {
                                pt.cur_x = x;
                                pt.cur_y = y;
                                let travel = (x - pt.start_x).hypot(y - pt.start_y);
                                st.touch_max_travel = st.touch_max_travel.max(travel);
                            }
                            if st.touch_multitouch_active {
                                if st.touch_max_travel > MULTI_FINGER_TAP_MAX_TRAVEL_PX {
                                    st.touch_gesture_cancelled = true;
                                }
                                if let (
                                    Some((init_cx, init_cy, init_span, init_angle)),
                                    Some((cx, cy, span, angle)),
                                ) = (st.touch_multi_initial, st.current_touch_pair_metrics())
                                {
                                    let centroid_dist = (cx - init_cx).hypot(cy - init_cy);
                                    let span_delta = (span - init_span).abs();
                                    let scale_ratio =
                                        if init_span >= MULTI_FINGER_TAP_MIN_SCALE_SPAN_PX {
                                            (span / init_span).max(init_span / span.max(1.0))
                                        } else {
                                            1.0
                                        };
                                    let rot_delta = wrap_angle_rad(angle - init_angle).abs();
                                    if centroid_dist > MULTI_FINGER_TAP_MAX_CENTROID_PX
                                        || span_delta > MULTI_FINGER_TAP_MAX_SPAN_DELTA_PX
                                        || scale_ratio > (1.0 + MULTI_FINGER_TAP_MAX_SCALE_DELTA)
                                        || rot_delta > MULTI_FINGER_TAP_MAX_ROTATION_RAD
                                    {
                                        st.touch_gesture_cancelled = true;
                                        st.touch_multitouch_transformed = true;
                                    }
                                }
                            }
                            let invalidate_single =
                                if let Some(cand) = st.single_tap_candidate.as_mut() {
                                    if cand.seq == seq {
                                        let travel = (x - cand.down_x).hypot(y - cand.down_y);
                                        cand.max_travel = cand.max_travel.max(travel);
                                        cand.max_travel > SINGLE_TAP_MAX_TRAVEL_PX
                                            || (now_ms - cand.down_ms) > SINGLE_TAP_MAX_MS
                                    } else {
                                        true
                                    }
                                } else {
                                    false
                                };
                            if invalidate_single {
                                st.clear_single_tap_state(true);
                            }
                        }
                    }
                    gdk::EventType::TouchEnd => {
                        if let Some(pt) = st.touch_active_points.remove(&seq) {
                            if let Some((x, y)) = pos {
                                let travel = (x - pt.start_x).hypot(y - pt.start_y);
                                st.touch_max_travel = st.touch_max_travel.max(travel);
                            }
                        }
                        if st.touch_active_points.is_empty() {
                            if st.touch_multitouch_active {
                                let elapsed = now_ms - st.touch_gesture_start_ms;
                                let max_fingers = st.touch_max_fingers;
                                let max_travel = st.touch_max_travel;
                                let cancelled = st.touch_gesture_cancelled;
                                let transformed = st.touch_multitouch_transformed;
                                st.touch_multitouch_active = false;
                                st.touch_gesture_cancelled = false;
                                st.touch_multitouch_transformed = false;
                                st.touch_multitouch_ever_released = false;
                                st.touch_multi_initial = None;
                                st.touch_max_fingers = 0;
                                st.touch_max_travel = 0.0;
                                st.clear_single_tap_state(true);

                                if !cancelled
                                    && !transformed
                                    && !st.modal_open
                                    && !native_bridge::text_is_editing()
                                    && elapsed >= 0.0
                                    && elapsed <= MULTI_FINGER_TAP_MAX_MS
                                    && max_travel <= MULTI_FINGER_TAP_MAX_TRAVEL_PX
                                {
                                    if max_fingers == 2 {
                                        action = TouchGestureAction::Undo;
                                    } else if max_fingers >= 3 {
                                        action = TouchGestureAction::Redo;
                                    }
                                } else if transformed {
                                    st.last_multitouch_transform_end_ms = now_ms;
                                }
                            } else {
                                let cand_opt = st.single_tap_candidate.take();
                                let max_fingers = st.touch_max_fingers;
                                let cancelled = st.touch_gesture_cancelled;
                                st.touch_gesture_cancelled = false;
                                st.touch_max_fingers = 0;
                                st.touch_max_travel = 0.0;

                                if let Some(mut cand) = cand_opt {
                                    if cand.seq == seq {
                                        if let Some((x, y)) = pos {
                                            let travel = (x - cand.down_x).hypot(y - cand.down_y);
                                            cand.max_travel = cand.max_travel.max(travel);
                                        }
                                        let valid_quick_tap = !cancelled
                                            && max_fingers == 1
                                            && (now_ms - cand.down_ms) <= SINGLE_TAP_MAX_MS
                                            && cand.max_travel <= SINGLE_TAP_MAX_TRAVEL_PX
                                            && st.is_single_tap_undo_allowed_at(
                                                cand.down_x,
                                                cand.down_y,
                                            );
                                        if valid_quick_tap && cand.paired_tap1 {
                                            st.prev_single_tap = None;
                                            st.pending_tap1_finalize = None;

                                            // 1. Roll back active tap-2 stroke in-place via POINTER_CANCEL
                                            //    instead of letting GestureDrag dispatch POINTER_UP.
                                            st.cancel_active_touch_drag_for_gesture(
                                                &widgets_c.root,
                                            );

                                            // 2. Roll back tap-2 instant commit (bucket / magic_wand) if revision changed.
                                            if st.touch_drawing_enabled
                                                && is_instant_commit_touch_tool(&cand.tool)
                                            {
                                                let tap2_instant_changed =
                                                    if cand.tool == "magic_wand" {
                                                        native_bridge::current_overlay_revision()
                                                            != cand.start_overlay_rev
                                                    } else {
                                                        native_bridge::current_pixel_revision()
                                                            != cand.start_pixel_rev
                                                    };
                                                if tap2_instant_changed {
                                                    let _ = native_bridge::dispatch_gesture(
                                                        GESTURE_TWO_FINGER_TAP_UNDO,
                                                        1.0,
                                                        0.0,
                                                        0.0,
                                                        0.0,
                                                    );
                                                }
                                            }

                                            // 3. Roll back tap 1 if tap 1 committed an undo entry.
                                            if cand.tap1_committed_undo {
                                                let _ = native_bridge::dispatch_gesture(
                                                    GESTURE_TWO_FINGER_TAP_UNDO,
                                                    1.0,
                                                    0.0,
                                                    0.0,
                                                    0.0,
                                                );
                                            }

                                            // 4. Invoke Bern `actions.undo` after releasing RefCell borrow.
                                            action = TouchGestureAction::Undo;
                                        } else if valid_quick_tap && !cand.paired_tap1 {
                                            if st.drag_gesture_active
                                                && st.active_drawing
                                                && !st.view_panning
                                                && !st.view_rotating
                                            {
                                                // Defer revision check until GestureDrag::drag_end dispatches POINTER_UP.
                                                st.pending_tap1_finalize =
                                                    Some(PendingTap1Finalize {
                                                        up_ms: now_ms,
                                                        down_x: cand.down_x,
                                                        down_y: cand.down_y,
                                                        tool: cand.tool,
                                                        start_pixel_rev: cand.start_pixel_rev,
                                                        start_overlay_rev: cand.start_overlay_rev,
                                                    });
                                            } else {
                                                st.prev_single_tap = Some(PrevSingleTap {
                                                    up_ms: now_ms,
                                                    down_x: cand.down_x,
                                                    down_y: cand.down_y,
                                                    committed_undo: false,
                                                });
                                            }
                                        } else {
                                            st.clear_single_tap_state(true);
                                        }
                                    } else {
                                        st.clear_single_tap_state(true);
                                    }
                                } else {
                                    st.clear_single_tap_state(true);
                                }
                            }
                        } else if st.touch_multitouch_active {
                            st.touch_multitouch_ever_released = true;
                        }
                    }
                    gdk::EventType::TouchCancel => {
                        st.touch_active_points.remove(&seq);
                        st.touch_gesture_cancelled = true;
                        st.clear_single_tap_state(true);
                        if st.touch_active_points.is_empty() {
                            st.reset_touch_tracking();
                        }
                    }
                    _ => {}
                }

                action
            };

            match gesture_action {
                TouchGestureAction::Undo => {
                    on_undo();
                    let mut st = state.borrow_mut();
                    st.sync_metadata_from_bridge(true);
                    if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                        st.pending_dirty.overlay = true;
                    }
                    st.sync_widget_cursor(&widgets_c.root);
                    st.pending_dirty.canvas = true;
                    st.pending_dirty.rulers = true;
                    if st.has_vector_overlay() {
                        st.pending_dirty.overlay = true;
                    }
                    widgets_c.apply_dirty(&mut st);
                }
                TouchGestureAction::Redo => {
                    on_redo();
                    let mut st = state.borrow_mut();
                    st.sync_metadata_from_bridge(true);
                    if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                        st.pending_dirty.overlay = true;
                    }
                    st.sync_widget_cursor(&widgets_c.root);
                    st.pending_dirty.canvas = true;
                    st.pending_dirty.rulers = true;
                    if st.has_vector_overlay() {
                        st.pending_dirty.overlay = true;
                    }
                    widgets_c.apply_dirty(&mut st);
                }
                TouchGestureAction::None => {}
            }

            glib::Propagation::Proceed
        });
    }
    root.add_controller(touch_ctrl);

}
