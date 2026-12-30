use super::input::{
    PendingMouseMove, PointerDetails, hover_pos_in_paint_area, local_pos, modifiers_to_core_bits,
    schedule_scroll_settle, wrap_angle_rad,
};
use super::{CanvasState, RULER_SIZE};
use bern_gpui::gpui::{
    Bounds, DispatchPhase, FocusHandle, Hitbox, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, ScrollDelta, ScrollEvent, TouchPhase, Window,
};
use misa_rin_core::core_state::{
    DEVICE_MOUSE, GESTURE_PINCH_PAN_ROTATE, MOD_ALT, MOD_SECONDARY, POINTER_CANCEL, POINTER_DOWN,
    POINTER_HOVER, POINTER_MOVE, POINTER_UP,
};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::rc::Rc;

#[allow(clippy::too_many_arguments)]
pub(super) fn register_canvas_pointer_listeners(
    state_paint: Rc<RefCell<CanvasState>>,
    bounds: Bounds<Pixels>,
    root_hitbox: Hitbox,
    focus_handle: Option<FocusHandle>,
    vw: f64,
    vh: f64,
    window: &mut Window,
) {
    // 5. Mouse down listener
    {
        let state = Rc::clone(&state_paint);
        let hitbox = root_hitbox.clone();
        let focus_down = focus_handle.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                return;
            }
            let pointer = PointerDetails::from_window(window);
            let (lx, ly) = local_pos(bounds, event.position);
            if lx < RULER_SIZE || ly < RULER_SIZE {
                return;
            }
            if let Some(ref fh) = focus_down {
                window.focus(fh, cx);
            }

            let mut st = state.borrow_mut();
            st.note_pointer_entered_window();
            st.clear_pending_mouse_moves();
            st.last_mouse_stroke_view_pos = None;
            st.note_pointer_input();
            st.modifiers = modifiers_to_core_bits(event.modifiers);
            st.hover_view_pos = Some((lx, ly));
            st.last_drag_x = lx;
            st.last_drag_y = ly;

            // Multi-click text selection (2=word, 3=line/column, 4+=select all)
            if event.button == MouseButton::Left
                && event.click_count >= 2
                && native_bridge::text_is_editing()
                && !st.active_tool_is("hand")
                && !st.active_tool_is("rotate")
            {
                let (cx_pos, cy_pos) = st.view_to_canvas(lx, ly, vw, vh);
                st.hover_canvas_pos = Some((cx_pos, cy_pos));
                let mods = st.current_modifiers();
                let count = (event.click_count as u32).clamp(2, 4);
                if native_bridge::dispatch_text_pointer_click(cx_pos, cy_pos, count, mods) {
                    st.text_multiclick_active = true;
                    st.active_button = Some(event.button);
                    st.sync_from_bridge(false);
                    let _ = st.sync_text_editing_state();
                    cx.stop_propagation();
                    window.refresh();
                    return;
                }
            }
            st.text_multiclick_active = false;

            let mods_base = st.current_modifiers();
            let is_right = event.button == MouseButton::Right;
            let is_middle = event.button == MouseButton::Middle;
            let alt_held = is_right || (mods_base & MOD_ALT) != 0;

            if is_middle
                || (!alt_held
                    && event.button == MouseButton::Left
                    && ((st.space_pan_active()) || st.active_tool_is("hand")))
            {
                st.active_button = Some(event.button);
                st.view_panning = true;
                st.clear_pending_pan();
                cx.stop_propagation();
                st.request_canvas_redraw(window, cx);
                return;
            }
            if !alt_held && event.button == MouseButton::Left && st.active_tool_is("rotate")
            {
                st.active_button = Some(event.button);
                st.view_rotating = true;
                st.clear_pending_rotate();
                let (pcx, pcy) = CanvasState::viewport_paint_center(vw, vh);
                st.rotate_last_angle = Some((ly - pcy).atan2(lx - pcx));
                cx.stop_propagation();
                st.request_canvas_redraw(window, cx);
                return;
            }

            if event.button != MouseButton::Left && !is_right {
                return;
            }

            let mut mods = mods_base;
            if is_right {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (cx_pos, cy_pos) = st.view_to_canvas(lx, ly, vw, vh);
            st.hover_canvas_pos = Some((cx_pos, cy_pos));
            st.last_contact_canvas_pos = Some((cx_pos, cy_pos));
            let ts = st.now_ms();
            st.active_button = Some(event.button);
            st.active_drawing = true;

            let changed = native_bridge::dispatch_pointer_event_ext(
                POINTER_DOWN,
                cx_pos,
                cy_pos,
                pointer.pressure,
                pointer.tilt_x,
                pointer.tilt_y,
                pointer.rotation_deg,
                pointer.device,
                mods,
                ts,
            );
            if changed {
                st.sync_from_bridge(false);
                let _ = st.sync_text_editing_state();
            }
            if pointer.device == DEVICE_MOUSE {
                st.last_mouse_stroke_view_pos = Some((lx, ly));
            }
            if st.active_tool_is("spray") || st.active_tool_is("scatter") {
                st.request_tracked_animation_frame(window);
            }
            cx.stop_propagation();
            st.request_canvas_redraw(window, cx);
        });
    }

    // 6. Mouse move listener (tracks active drags even outside widget bounds + hover)
    {
        let state = Rc::clone(&state_paint);
        let hitbox = root_hitbox.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let pointer = PointerDetails::from_window(window);
            let (lx, ly) = local_pos(bounds, event.position);
            let mut st = state.borrow_mut();
            st.note_pointer_input();
            st.modifiers = modifiers_to_core_bits(event.modifiers);

            if pointer.is_proximity_end() && st.active_button.is_none() {
                st.clear_pending_mouse_moves();
                st.last_mouse_stroke_view_pos = None;
                if st.hover_view_pos.is_some() || st.hover_canvas_pos.is_some() {
                    st.dispatch_proximity_cancel(pointer);
                    st.request_canvas_redraw(window, cx);
                }
                return;
            }

            // Active drag path (continues cleanly outside widget bounds)
            if let Some(active_btn) = st.active_button {
                // Recover cleanly if the button was released outside the OS window
                // or the stylus left digitizer proximity mid-stroke/nav.
                let proximity_end = pointer.is_proximity_end();
                if event.pressed_button != Some(active_btn) || proximity_end {
                    st.flush_pending_pan();
                    st.clear_pending_pan();
                    st.flush_pending_rotate();
                    st.clear_pending_rotate();
                    st.active_button = None;
                    let was_drawing = st.active_drawing;
                    let was_nav = st.view_panning || st.view_rotating;
                    st.active_drawing = false;
                    st.view_panning = false;
                    st.view_rotating = false;
                    st.rotate_last_angle = None;
                    st.text_multiclick_active = false;
                    let last_contact = st.last_contact_canvas_pos.take();
                    if proximity_end {
                        st.hover_view_pos = None;
                        st.hover_canvas_pos = None;
                    }
                    if was_nav {
                        st.clear_pending_mouse_moves();
                        st.last_mouse_stroke_view_pos = None;
                        let _ = native_bridge::dispatch_gesture_at(
                            GESTURE_PINCH_PAN_ROTATE,
                            1.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        );
                        st.sync_from_bridge(false);
                    } else if was_drawing {
                        st.flush_pending_mouse_moves();
                        st.last_mouse_stroke_view_pos = None;
                        let (cx_pos, cy_pos) = last_contact
                            .unwrap_or_else(|| st.view_to_canvas(lx, ly, vw, vh));
                        let ts = st.now_ms();
                        let mut mods = st.current_modifiers();
                        if active_btn == MouseButton::Right {
                            mods |= MOD_ALT | MOD_SECONDARY;
                        }
                        if native_bridge::dispatch_pointer_event_ext(
                            POINTER_UP,
                            cx_pos,
                            cy_pos,
                            0.0,
                            pointer.tilt_x,
                            pointer.tilt_y,
                            pointer.rotation_deg,
                            pointer.device,
                            mods,
                            ts,
                        ) {
                            st.sync_from_bridge(false);
                            let _ = st.sync_text_editing_state();
                        }
                    } else {
                        st.clear_pending_mouse_moves();
                        st.last_mouse_stroke_view_pos = None;
                    }
                    if proximity_end {
                        st.dispatch_proximity_cancel(pointer);
                    }
                    st.request_canvas_redraw(window, cx);
                    return;
                }
                if st.text_multiclick_active {
                    return;
                }
                if (0.0..vw).contains(&lx) && (0.0..vh).contains(&ly) {
                    st.note_pointer_entered_window();
                    st.hover_view_pos = Some((lx, ly));
                } else {
                    st.hover_view_pos = None;
                }
                if st.view_panning {
                    let dx = lx - st.last_drag_x;
                    let dy = ly - st.last_drag_y;
                    st.last_drag_x = lx;
                    st.last_drag_y = ly;
                    // Coalesce both high-rate mouse and tablet pan
                    // deltas into one gesture update per painted frame.
                    st.pending_pan_dx += dx;
                    st.pending_pan_dy += dy;
                    cx.stop_propagation();
                    st.request_canvas_redraw(window, cx);
                    return;
                }
                if st.view_rotating {
                    let (pcx, pcy) = CanvasState::viewport_paint_center(vw, vh);
                    if (lx - pcx).hypot(ly - pcy) >= 4.0 {
                        let angle = (ly - pcy).atan2(lx - pcx);
                        if let Some(prev) = st.rotate_last_angle {
                            let d_angle = wrap_angle_rad(angle - prev);
                            if d_angle.abs() > 1e-6 {
                                st.pending_rotate_rad += d_angle;
                            }
                        }
                        st.rotate_last_angle = Some(angle);
                    }
                    cx.stop_propagation();
                    st.request_canvas_redraw(window, cx);
                    return;
                }
                if st.active_drawing {
                    let mut mods = st.current_modifiers();
                    if st.active_button == Some(MouseButton::Right) {
                        mods |= MOD_ALT | MOD_SECONDARY;
                    }
                    let (cx_pos, cy_pos) = st.view_to_canvas(lx, ly, vw, vh);
                    st.hover_canvas_pos = Some((cx_pos, cy_pos));
                    st.last_contact_canvas_pos = Some((cx_pos, cy_pos));
                    let ts = st.now_ms();
                    if pointer.device == DEVICE_MOUSE {
                        let freehand = st.is_freehand_mouse_move(mods);
                        st.pending_mouse_moves.push(PendingMouseMove {
                            kind: POINTER_MOVE,
                            vx: lx,
                            vy: ly,
                            cx_pos,
                            cy_pos,
                            pointer,
                            mods,
                            ts,
                            freehand,
                        });
                        cx.stop_propagation();
                        st.request_canvas_redraw(window, cx);
                        return;
                    }
                    if !st.pending_mouse_moves.is_empty() {
                        st.flush_pending_mouse_moves();
                    }
                    st.last_mouse_stroke_view_pos = None;
                    let _ = native_bridge::dispatch_pointer_event_ext(
                        POINTER_MOVE,
                        cx_pos,
                        cy_pos,
                        pointer.pressure,
                        pointer.tilt_x,
                        pointer.tilt_y,
                        pointer.rotation_deg,
                        pointer.device,
                        mods,
                        ts,
                    );
                    cx.stop_propagation();
                    st.request_canvas_redraw(window, cx);
                    return;
                }
            }

            // Hover path (occlusion-aware via root hitbox)
            if hitbox.is_hovered(window) {
                st.note_pointer_entered_window();
                st.hover_view_pos = hover_pos_in_paint_area(lx, ly, vw, vh);
                let (cx_pos, cy_pos) = st.view_to_canvas(lx, ly, vw, vh);
                st.hover_canvas_pos = st.hover_view_pos.map(|_| (cx_pos, cy_pos));
                let mods = st.current_modifiers();
                let ts = st.now_ms();
                if pointer.device == DEVICE_MOUSE {
                    st.pending_mouse_moves.push(PendingMouseMove {
                        kind: POINTER_HOVER,
                        vx: lx,
                        vy: ly,
                        cx_pos,
                        cy_pos,
                        pointer,
                        mods,
                        ts,
                        freehand: false,
                    });
                    st.request_canvas_redraw(window, cx);
                } else {
                    st.clear_pending_mouse_moves();
                    let _ = native_bridge::dispatch_pointer_event_ext(
                        POINTER_HOVER,
                        cx_pos,
                        cy_pos,
                        0.0,
                        pointer.tilt_x,
                        pointer.tilt_y,
                        pointer.rotation_deg,
                        pointer.device,
                        mods,
                        ts,
                    );
                    st.sync_overlay_if_dirty(false);
                    st.request_canvas_redraw(window, cx);
                }
            } else if st.hover_view_pos.is_some() || st.hover_canvas_pos.is_some() {
                st.clear_pending_mouse_moves();
                st.last_mouse_stroke_view_pos = None;
                st.hover_view_pos = None;
                st.hover_canvas_pos = None;
                let ts = st.now_ms();
                let _ = native_bridge::dispatch_pointer_event_ext(
                    POINTER_CANCEL,
                    0.0,
                    0.0,
                    0.0,
                    pointer.tilt_x,
                    pointer.tilt_y,
                    pointer.rotation_deg,
                    pointer.device,
                    0,
                    ts,
                );
                st.sync_overlay_if_dirty(false);
                st.request_canvas_redraw(window, cx);
            } else if !st.pending_mouse_moves.is_empty() {
                st.clear_pending_mouse_moves();
            }
        });
    }

    // 6b. Mouse exit listener (pointer left the window; drop stale ruler indicator/chain)
    {
        let state = Rc::clone(&state_paint);
        window.on_mouse_event(move |_event: &MouseExitEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let pointer = PointerDetails::from_window(window);
            let mut st = state.borrow_mut();
            if st.clear_hover_on_pointer_exit(pointer) {
                st.request_canvas_redraw(window, cx);
            }
        });
    }

    // 7. Mouse up listener (always closes active drags even outside widget bounds)
    {
        let state = Rc::clone(&state_paint);
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let pointer = PointerDetails::from_window(window);
            let mut st = state.borrow_mut();
            st.note_pointer_input();
            let Some(active_btn) = st.active_button else {
                return;
            };
            if active_btn != event.button {
                return;
            }
            st.modifiers = modifiers_to_core_bits(event.modifiers);
            if st.active_drawing {
                st.flush_pending_mouse_moves();
            } else {
                st.clear_pending_mouse_moves();
            }
            st.last_mouse_stroke_view_pos = None;
            st.active_button = None;
            st.active_drawing = false;
            st.last_contact_canvas_pos = None;

            let (lx, ly) = local_pos(bounds, event.position);
            let proximity_end = pointer.is_proximity_end();
            if proximity_end {
                st.hover_view_pos = None;
                st.hover_canvas_pos = None;
            } else {
                st.hover_view_pos = hover_pos_in_paint_area(lx, ly, vw, vh);
                if st.hover_view_pos.is_none() {
                    st.hover_canvas_pos = None;
                }
            }

            if st.text_multiclick_active {
                st.text_multiclick_active = false;
                if proximity_end {
                    st.dispatch_proximity_cancel(pointer);
                }
                cx.stop_propagation();
                st.request_canvas_redraw(window, cx);
                return;
            }

            if st.view_panning || st.view_rotating {
                st.flush_pending_pan();
                st.clear_pending_pan();
                st.flush_pending_rotate();
                st.clear_pending_rotate();
                st.view_panning = false;
                st.view_rotating = false;
                st.rotate_last_angle = None;
                let _ = native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                );
                st.sync_from_bridge(false);
                if proximity_end {
                    st.dispatch_proximity_cancel(pointer);
                }
                cx.stop_propagation();
                st.request_canvas_redraw(window, cx);
                return;
            }

            let mut mods = st.current_modifiers();
            if event.button == MouseButton::Right {
                mods |= MOD_ALT | MOD_SECONDARY;
            }
            let (cx_pos, cy_pos) = st.view_to_canvas(lx, ly, vw, vh);
            let ts = st.now_ms();
            if native_bridge::dispatch_pointer_event_ext(
                POINTER_UP,
                cx_pos,
                cy_pos,
                0.0,
                pointer.tilt_x,
                pointer.tilt_y,
                pointer.rotation_deg,
                pointer.device,
                mods,
                ts,
            ) {
                st.sync_from_bridge(false);
                let _ = st.sync_text_editing_state();
            }
            if proximity_end {
                st.dispatch_proximity_cancel(pointer);
            }
            cx.stop_propagation();
            st.request_canvas_redraw(window, cx);
        });
    }

    // 8. Scroll wheel zoom anchored at mouse position + 120 ms settle flush
    {
        let state = Rc::clone(&state_paint);
        let hitbox = root_hitbox.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                return;
            }
            let dy_steps = match event.delta {
                ScrollDelta::Lines(lines) => lines.y as f64,
                ScrollDelta::Pixels(pixels) => f32::from(pixels.y) as f64 / 36.0,
            };
            if dy_steps.abs() < 1e-4 {
                return;
            }
            let factor = 1.12_f64.powf(dy_steps.clamp(-3.0, 3.0));
            let (lx, ly) = local_pos(bounds, event.position);
            let (center_x, center_y) = CanvasState::viewport_paint_center(vw, vh);
            let focal_dx = lx - center_x;
            let focal_dy = ly - center_y;

            {
                let mut st = state.borrow_mut();
                st.flush_pending_pan();
                st.flush_pending_rotate();
                if st.active_drawing {
                    st.flush_pending_mouse_moves();
                } else {
                    st.clear_pending_mouse_moves();
                }
            }

            if native_bridge::dispatch_gesture_at(
                GESTURE_PINCH_PAN_ROTATE,
                factor,
                0.0,
                0.0,
                0.0,
                focal_dx,
                focal_dy,
            ) {
                {
                    let mut st = state.borrow_mut();
                    st.note_pointer_entered_window();
                    st.hover_view_pos = hover_pos_in_paint_area(lx, ly, vw, vh);
                    st.sync_viewport_if_dirty(true);
                }
                schedule_scroll_settle(&state, cx);
                cx.stop_propagation();
                state.borrow().request_canvas_redraw(window, cx);
            }
        });
    }

    // 9. Trackpad pinch-to-zoom anchored at pinch center
    {
        let state = Rc::clone(&state_paint);
        let hitbox = root_hitbox.clone();
        window.on_mouse_event(move |event: &PinchEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                return;
            }
            {
                let mut st = state.borrow_mut();
                st.flush_pending_pan();
                st.flush_pending_rotate();
                if st.active_drawing {
                    st.flush_pending_mouse_moves();
                } else {
                    st.clear_pending_mouse_moves();
                }
            }
            match event.phase {
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    if native_bridge::dispatch_gesture_at(
                        GESTURE_PINCH_PAN_ROTATE,
                        1.0,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                    ) {
                        let mut st = state.borrow_mut();
                        st.sync_from_bridge(false);
                        cx.stop_propagation();
                        st.request_canvas_redraw(window, cx);
                    }
                }
                TouchPhase::Started | TouchPhase::Moved => {
                    let step = (1.0 + event.delta as f64).clamp(0.5, 2.0);
                    if (step - 1.0).abs() > 1e-5 {
                        let (lx, ly) = local_pos(bounds, event.position);
                        let (center_x, center_y) =
                            CanvasState::viewport_paint_center(vw, vh);
                        if native_bridge::dispatch_gesture_at(
                            GESTURE_PINCH_PAN_ROTATE,
                            step,
                            0.0,
                            0.0,
                            0.0,
                            lx - center_x,
                            ly - center_y,
                        ) {
                            let mut st = state.borrow_mut();
                            st.sync_viewport_if_dirty(true);
                            cx.stop_propagation();
                            st.request_canvas_redraw(window, cx);
                        }
                    }
                }
            }
        });
    }

}
