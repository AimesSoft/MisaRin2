use super::chrome::{
    CanvasWidgets, hover_pos_in_paint_area, report_gtk_render_backend, wrap_angle_rad,
};
use super::CanvasState;
use bern_gtk::{gio, glib};
use bern_gtk::gtk::{self, gdk, prelude::*};
use misa_rin_core::core_state::{
    DEVICE_MOUSE, GESTURE_PINCH_PAN_ROTATE, MOD_ALT, MOD_CTRL, MOD_META, MOD_SHIFT,
    POINTER_CANCEL, POINTER_HOVER, POINTER_UP,
};
use misa_rin_core::native_bridge;
use misa_rin_core::text_editor::{
    TEXT_ACTION_BACKSPACE, TEXT_ACTION_CANCEL, TEXT_ACTION_COMMIT, TEXT_ACTION_DECREASE_FONT_SIZE,
    TEXT_ACTION_DECREASE_LETTER_SPACING, TEXT_ACTION_DECREASE_LINE_HEIGHT, TEXT_ACTION_DELETE,
    TEXT_ACTION_DOC_END, TEXT_ACTION_DOC_START, TEXT_ACTION_DOWN, TEXT_ACTION_END,
    TEXT_ACTION_HOME, TEXT_ACTION_INCREASE_FONT_SIZE, TEXT_ACTION_INCREASE_LETTER_SPACING,
    TEXT_ACTION_INCREASE_LINE_HEIGHT, TEXT_ACTION_LEFT, TEXT_ACTION_NEWLINE, TEXT_ACTION_REDO,
    TEXT_ACTION_RIGHT, TEXT_ACTION_SELECT_ALL, TEXT_ACTION_TAB, TEXT_ACTION_TOGGLE_BOLD,
    TEXT_ACTION_TOGGLE_ITALIC, TEXT_ACTION_TOGGLE_UNDERLINE, TEXT_ACTION_UNDO, TEXT_ACTION_UP,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

pub(super) fn attach_hover_scroll_and_keyboard(
    root: &gtk::Overlay,
    widgets: &CanvasWidgets,
    state: &Rc<RefCell<CanvasState>>,
    im: &gtk::IMMulticontext,
) {
    // 3. Hover motion controller (GPU cursor & 18px cached ruler hairlines — zero full-viewport Cairo redraw)
    let motion = gtk::EventControllerMotion::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        motion.connect_motion(move |ctrl, x, y| {
            let mut st = state.borrow_mut();
            let is_pen = ctrl
                .current_event()
                .is_some_and(|ev| ev.device_tool().is_some())
                || ctrl
                    .current_event_device()
                    .is_some_and(|d| d.source() == gdk::InputSource::Pen);
            if is_pen {
                st.pen_hover_active = true;
            } else if ctrl.current_event_device().is_some_and(|d| {
                matches!(
                    d.source(),
                    gdk::InputSource::Mouse
                        | gdk::InputSource::Touchpad
                        | gdk::InputSource::Trackpoint
                )
            }) {
                st.pen_hover_active = false;
            }
            let vw = widgets_c.width() as f64;
            let vh = widgets_c.height() as f64;
            st.hover_view_pos = hover_pos_in_paint_area(x, y, vw, vh);
            let (cx, cy) = st.view_to_canvas(x, y, vw, vh);
            st.hover_canvas_pos = if st.hover_view_pos.is_some() {
                Some((cx, cy))
            } else {
                None
            };
            let mods = st.current_modifiers();
            let ts = st.now_ms();
            let _ = native_bridge::dispatch_pointer_event(
                POINTER_HOVER,
                cx,
                cy,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                mods,
                ts,
            );
            let prev_has_ov = st.has_vector_overlay();
            if st.sync_overlay_if_dirty(false) && (prev_has_ov || st.has_vector_overlay()) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(&widgets_c.root);
            st.pending_dirty.canvas = true;
            st.pending_dirty.rulers = true;
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        motion.connect_leave(move |_| {
            let mut st = state.borrow_mut();
            if st.pen_hover_active {
                st.pen_hover_active = false;
                st.arm_ui_touch_guard_cooldown();
            }
            st.hover_view_pos = None;
            st.hover_canvas_pos = None;
            if !st.active_drawing
                && !st.stylus_contact.is_active()
                && !st.drag_gesture_active
                && !st.view_panning
                && !st.view_rotating
            {
                let ts = st.now_ms();
                let _ = native_bridge::dispatch_pointer_event(
                    POINTER_CANCEL,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    ts,
                );
            }
            let prev_has_ov = st.has_vector_overlay();
            if st.sync_overlay_if_dirty(false) && (prev_has_ov || st.has_vector_overlay()) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(&widgets_c.root);
            st.pending_dirty.canvas = true;
            st.pending_dirty.rulers = true;
            widgets_c.apply_dirty(&mut st);
        });
    }
    root.add_controller(motion);

    // 4. Focal scroll wheel zoom controller (anchored at pointer relative to viewport center)
    let scroll_settle: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let scroll_settle = Rc::clone(&scroll_settle);
        scroll.connect_scroll(move |_, _dx, dy| {
            if dy.abs() < 1e-4 {
                return glib::Propagation::Proceed;
            }
            state.borrow_mut().clear_single_tap_state(true);
            let factor = 1.12f64.powf(-dy.clamp(-3.0, 3.0));
            let (center_x, center_y) = CanvasState::viewport_paint_center(
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            let (focal_dx, focal_dy) = {
                let st = state.borrow();
                match st.hover_view_pos {
                    Some((hx, hy)) => (hx - center_x, hy - center_y),
                    None => (0.0, 0.0),
                }
            };
            if native_bridge::dispatch_gesture_at(
                GESTURE_PINCH_PAN_ROTATE,
                factor,
                0.0,
                0.0,
                0.0,
                focal_dx,
                focal_dy,
            ) {
                let mut st = state.borrow_mut();
                st.sync_viewport_if_dirty(true);
                if st.gl_active {
                    let rw = widgets_c.root.width();
                    let rh = widgets_c.root.height();
                    if rw >= 1 && rh >= 1 {
                        st.update_gl_area_geometry(&widgets_c, rw, rh);
                    }
                }
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                if st.has_vector_overlay() {
                    st.pending_dirty.overlay = true;
                }
                if let Some(prev) = scroll_settle.borrow_mut().take() {
                    prev.remove();
                }
                let settle_slot = Rc::clone(&scroll_settle);
                *scroll_settle.borrow_mut() = Some(glib::timeout_add_local_once(
                    Duration::from_millis(120),
                    move || {
                        let _ = settle_slot.borrow_mut().take();
                        let _ = native_bridge::dispatch_gesture_at(
                            GESTURE_PINCH_PAN_ROTATE,
                            1.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        );
                    },
                ));
            }
            glib::Propagation::Stop
        });
    }
    root.add_controller(scroll);

    // 4b. Touchpad / touchscreen pinch-to-zoom controller anchored at gesture centroid
    let pinch_zoom = gtk::GestureZoom::new();
    {
        let state = state.clone();
        pinch_zoom.connect_begin(move |_, _| {
            state.borrow_mut().last_pinch_scale = 1.0;
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_zoom.connect_scale_changed(move |g, scale| {
            if !scale.is_finite() || scale <= 0.0 {
                return;
            }
            let (center_x, center_y) = CanvasState::viewport_paint_center(
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            let (step, focal_dx, focal_dy) = {
                let mut st = state.borrow_mut();
                if st.touch_multitouch_active && (scale - 1.0).abs() > 0.03 {
                    st.touch_gesture_cancelled = true;
                    st.touch_multitouch_transformed = true;
                }
                let step = scale / st.last_pinch_scale.max(1e-4);
                st.last_pinch_scale = scale;
                let focal = g.bounding_box_center().or(st.hover_view_pos);
                let (fx, fy) = match focal {
                    Some((hx, hy)) => (hx - center_x, hy - center_y),
                    None => (0.0, 0.0),
                };
                (step, fx, fy)
            };
            if (step - 1.0).abs() > 1e-5
                && native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    step,
                    0.0,
                    0.0,
                    0.0,
                    focal_dx,
                    focal_dy,
                )
            {
                let mut st = state.borrow_mut();
                st.pending_sync = true;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                if st.has_vector_overlay() {
                    st.pending_dirty.overlay = true;
                }
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_zoom.connect_end(move |_, _| {
            state.borrow_mut().last_pinch_scale = 1.0;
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
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    root.add_controller(pinch_zoom);

    // 4c. Touchpad / touchscreen two-finger rotate controller anchored at gesture centroid
    let pinch_rot = gtk::GestureRotate::new();
    {
        let state = state.clone();
        pinch_rot.connect_begin(move |_, _| {
            state.borrow_mut().last_pinch_angle = 0.0;
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_rot.connect_angle_changed(move |g, _angle, angle_delta| {
            if !angle_delta.is_finite() {
                return;
            }
            let (center_x, center_y) = CanvasState::viewport_paint_center(
                widgets_c.width() as f64,
                widgets_c.height() as f64,
            );
            let (d_angle, focal_dx, focal_dy) = {
                let mut st = state.borrow_mut();
                if st.touch_multitouch_active && angle_delta.abs() > 0.05 {
                    st.touch_gesture_cancelled = true;
                    st.touch_multitouch_transformed = true;
                }
                let d_angle = wrap_angle_rad(angle_delta - st.last_pinch_angle);
                st.last_pinch_angle = angle_delta;
                let focal = g.bounding_box_center().or(st.hover_view_pos);
                let (fx, fy) = match focal {
                    Some((hx, hy)) => (hx - center_x, hy - center_y),
                    None => (0.0, 0.0),
                };
                (d_angle, fx, fy)
            };
            if d_angle.abs() > 1e-5
                && native_bridge::dispatch_gesture_at(
                    GESTURE_PINCH_PAN_ROTATE,
                    1.0,
                    d_angle,
                    0.0,
                    0.0,
                    focal_dx,
                    focal_dy,
                )
            {
                let mut st = state.borrow_mut();
                st.pending_sync = true;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
                if st.has_vector_overlay() {
                    st.pending_dirty.overlay = true;
                }
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        pinch_rot.connect_end(move |_, _| {
            state.borrow_mut().last_pinch_angle = 0.0;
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
                st.sync_metadata_from_bridge(false);
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    root.add_controller(pinch_rot);

    // 5. Keyboard modifiers, direct canvas text editing (IME + navigation + clipboard + styles),
    //    and non-text canvas Space pan (Ctrl+Z/Shift+Z/0 are owned by the global MenuBar).
    let key_ctrl = gtk::EventControllerKey::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        key_ctrl.connect_key_pressed(move |ctrl, key, _, mod_state| {
            let mut m = 0u32;
            if mod_state.contains(gdk::ModifierType::SHIFT_MASK) {
                m |= MOD_SHIFT;
            }
            if mod_state.contains(gdk::ModifierType::ALT_MASK) {
                m |= MOD_ALT;
            }
            if mod_state.contains(gdk::ModifierType::CONTROL_MASK) {
                m |= MOD_CTRL;
            }
            if mod_state.contains(gdk::ModifierType::SUPER_MASK) {
                m |= MOD_META;
            }
            {
                let mut st = state.borrow_mut();
                st.modifiers = m;
                st.clear_single_tap_state(true);
            }

            if native_bridge::text_is_editing() {
                let shift = (m & MOD_SHIFT) != 0;
                let alt = (m & MOD_ALT) != 0;
                let ctrl_down = (m & MOD_CTRL) != 0;
                let super_down = (m & MOD_META) != 0;
                let has_preedit = {
                    let mut st = state.borrow_mut();
                    st.space_pressed = false;
                    if !st.im_focused {
                        im_c.focus_in();
                        st.im_focused = true;
                    }
                    st.has_active_text_preedit()
                };

                let finish_text_mut = |changed: bool| {
                    let mut st = state.borrow_mut();
                    if changed {
                        st.sync_metadata_from_bridge(false);
                        if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                            st.pending_dirty.overlay = true;
                        }
                        st.sync_widget_cursor(&widgets_c.root);
                        st.pending_dirty.overlay = true;
                        widgets_c.apply_dirty(&mut st);
                    } else {
                        st.reset_caret_blink();
                        st.pending_dirty.overlay = true;
                        widgets_c.apply_dirty(&mut st);
                    }
                };

                // When NOT in active IME preedit composition, handle control/style/clipboard
                // shortcuts before IM so system IM backends never swallow Ctrl shortcuts.
                if !has_preedit {
                    // Keypad Enter commits the active text session (Photoshop convention)
                    if key == gdk::Key::KP_Enter && !shift && !alt {
                        finish_text_mut(native_bridge::dispatch_text_key_action(
                            TEXT_ACTION_COMMIT,
                            m,
                        ));
                        return glib::Propagation::Stop;
                    }

                    // Ctrl+Alt+Arrow: letter spacing & line height adjustments
                    if ctrl_down && alt && !super_down {
                        let spacing_action = match key {
                            gdk::Key::Left => Some(TEXT_ACTION_DECREASE_LETTER_SPACING),
                            gdk::Key::Right => Some(TEXT_ACTION_INCREASE_LETTER_SPACING),
                            gdk::Key::Up => Some(TEXT_ACTION_DECREASE_LINE_HEIGHT),
                            gdk::Key::Down => Some(TEXT_ACTION_INCREASE_LINE_HEIGHT),
                            _ => None,
                        };
                        if let Some(act) = spacing_action {
                            finish_text_mut(native_bridge::dispatch_text_key_action(act, m));
                            return glib::Propagation::Stop;
                        }
                    }

                    if ctrl_down && !alt && !super_down {
                        if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
                            finish_text_mut(native_bridge::dispatch_text_key_action(
                                TEXT_ACTION_COMMIT,
                                m,
                            ));
                            return glib::Propagation::Stop;
                        }
                        if shift {
                            let shift_action = match key {
                                gdk::Key::z | gdk::Key::Z => Some(TEXT_ACTION_REDO),
                                gdk::Key::less | gdk::Key::comma => {
                                    Some(TEXT_ACTION_DECREASE_FONT_SIZE)
                                }
                                gdk::Key::greater | gdk::Key::period => {
                                    Some(TEXT_ACTION_INCREASE_FONT_SIZE)
                                }
                                _ => None,
                            };
                            if let Some(act) = shift_action {
                                finish_text_mut(native_bridge::dispatch_text_key_action(act, m));
                                return glib::Propagation::Stop;
                            }
                        } else {
                            match key {
                                gdk::Key::a | gdk::Key::A => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_SELECT_ALL,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::z | gdk::Key::Z => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_UNDO,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::y | gdk::Key::Y => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_REDO,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::b | gdk::Key::B => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_TOGGLE_BOLD,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::i | gdk::Key::I => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_TOGGLE_ITALIC,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::u | gdk::Key::U => {
                                    finish_text_mut(native_bridge::dispatch_text_key_action(
                                        TEXT_ACTION_TOGGLE_UNDERLINE,
                                        m,
                                    ));
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::c | gdk::Key::C => {
                                    if let Some(selected) =
                                        native_bridge::dispatch_text_copy_selection(false)
                                    {
                                        if !selected.is_empty() {
                                            widgets_c
                                                .root
                                                .display()
                                                .clipboard()
                                                .set_text(&selected);
                                        }
                                    }
                                    finish_text_mut(false);
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::x | gdk::Key::X => {
                                    let cut_text =
                                        native_bridge::dispatch_text_copy_selection(true);
                                    if let Some(ref selected) = cut_text {
                                        if !selected.is_empty() {
                                            widgets_c.root.display().clipboard().set_text(selected);
                                        }
                                    }
                                    finish_text_mut(cut_text.is_some());
                                    return glib::Propagation::Stop;
                                }
                                gdk::Key::v | gdk::Key::V => {
                                    let state_paste = state.clone();
                                    let widgets_paste = widgets_c.clone();
                                    let im_paste = im_c.clone();
                                    widgets_c.root.display().clipboard().read_text_async(
                                        gio::Cancellable::NONE,
                                        move |res| {
                                            if let Ok(Some(gstr)) = res {
                                                let normalized = gstr
                                                    .as_str()
                                                    .replace("\r\n", "\n")
                                                    .replace('\r', "\n");
                                                if !normalized.is_empty()
                                                    && native_bridge::dispatch_text_insert(
                                                        &normalized,
                                                    )
                                                {
                                                    let mut st = state_paste.borrow_mut();
                                                    st.sync_metadata_from_bridge(false);
                                                    if st.sync_text_editing_state(
                                                        &widgets_paste.root,
                                                        &im_paste,
                                                    ) {
                                                        st.pending_dirty.overlay = true;
                                                    }
                                                    st.sync_widget_cursor(&widgets_paste.root);
                                                    st.pending_dirty.overlay = true;
                                                    widgets_paste.apply_dirty(&mut st);
                                                }
                                            }
                                        },
                                    );
                                    return glib::Propagation::Stop;
                                }
                                _ => {}
                            }
                        }
                    }
                }

                // Feed key event to GTK4 IMMulticontext (handles CJK preedit, dead keys, Space,
                // printable characters, and candidate navigation during active composition).
                if let Some(ev) = ctrl.current_event() {
                    if im_c.filter_keypress(&ev) {
                        let mut st = state.borrow_mut();
                        st.update_im_cursor_location(
                            &im_c,
                            widgets_c.width() as f64,
                            widgets_c.height() as f64,
                        );
                        return glib::Propagation::Stop;
                    }
                }

                // Unconsumed navigation / editing actions
                let nav_action = match key {
                    gdk::Key::Left => Some(TEXT_ACTION_LEFT),
                    gdk::Key::Right => Some(TEXT_ACTION_RIGHT),
                    gdk::Key::Up => Some(TEXT_ACTION_UP),
                    gdk::Key::Down => Some(TEXT_ACTION_DOWN),
                    gdk::Key::Home => Some(if ctrl_down {
                        TEXT_ACTION_DOC_START
                    } else {
                        TEXT_ACTION_HOME
                    }),
                    gdk::Key::End => Some(if ctrl_down {
                        TEXT_ACTION_DOC_END
                    } else {
                        TEXT_ACTION_END
                    }),
                    gdk::Key::BackSpace => Some(TEXT_ACTION_BACKSPACE),
                    gdk::Key::Delete | gdk::Key::KP_Delete => Some(TEXT_ACTION_DELETE),
                    gdk::Key::Return => Some(if ctrl_down || super_down {
                        TEXT_ACTION_COMMIT
                    } else {
                        TEXT_ACTION_NEWLINE
                    }),
                    gdk::Key::KP_Enter => Some(TEXT_ACTION_COMMIT),
                    gdk::Key::Tab | gdk::Key::ISO_Left_Tab => Some(TEXT_ACTION_TAB),
                    gdk::Key::Escape => Some(TEXT_ACTION_CANCEL),
                    _ => None,
                };
                if let Some(act) = nav_action {
                    finish_text_mut(native_bridge::dispatch_text_key_action(act, m));
                    return glib::Propagation::Stop;
                }

                // Fallback printable character insertion if an IM backend did not consume it
                if !ctrl_down && !alt && !super_down {
                    if let Some(ch) = key.to_unicode() {
                        if !ch.is_control() {
                            let mut buf = [0u8; 4];
                            let s = ch.encode_utf8(&mut buf);
                            finish_text_mut(native_bridge::dispatch_text_insert(s));
                            return glib::Propagation::Stop;
                        }
                    }
                }

                // Prevent single-key tool shortcuts from firing while editing text
                if !ctrl_down && !alt && !super_down {
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }

            let mut st = state.borrow_mut();
            if key == gdk::Key::space {
                if !st.space_pressed {
                    st.space_pressed = true;
                    st.sync_widget_cursor(&widgets_c.root);
                    st.pending_dirty.canvas = true;
                    widgets_c.apply_dirty(&mut st);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        key_ctrl.connect_key_released(move |ctrl, key, _, mod_state| {
            let mut m = 0u32;
            if mod_state.contains(gdk::ModifierType::SHIFT_MASK) {
                m |= MOD_SHIFT;
            }
            if mod_state.contains(gdk::ModifierType::ALT_MASK) {
                m |= MOD_ALT;
            }
            if mod_state.contains(gdk::ModifierType::CONTROL_MASK) {
                m |= MOD_CTRL;
            }
            if mod_state.contains(gdk::ModifierType::SUPER_MASK) {
                m |= MOD_META;
            }
            {
                let mut st = state.borrow_mut();
                st.modifiers = m;
                st.clear_single_tap_state(true);
            }
            if native_bridge::text_is_editing() {
                if let Some(ev) = ctrl.current_event() {
                    let _ = im_c.filter_keypress(&ev);
                }
            }
            if key == gdk::Key::space {
                let mut st = state.borrow_mut();
                if st.space_pressed || st.view_panning {
                    st.space_pressed = false;
                    st.view_panning = false;
                    st.sync_widget_cursor(&widgets_c.root);
                    st.pending_dirty.canvas = true;
                    widgets_c.apply_dirty(&mut st);
                }
            }
        });
    }
    root.add_controller(key_ctrl);

    // 5b. Window-level capture-phase Spacebar interception so focused toolbar/panel buttons
    // never fire Click when holding Space to temporarily activate Hand panning.
    // Releases Space immediately whenever direct canvas text editing is active.
    // Also tracks toplevel SUSPENDED / MINIMIZED transitions so throttled Wayland fallback
    // frame callbacks (e.g. 1 Hz / ~997 ms in niri) never pollute the FPS window.
    {
        let root_key_ctrl: Rc<RefCell<Option<(gtk::Widget, gtk::EventControllerKey)>>> =
            Rc::new(RefCell::new(None));
        let root_touch_guard_ctrl: Rc<RefCell<Option<(gtk::Widget, gtk::EventControllerLegacy)>>> =
            Rc::new(RefCell::new(None));
        let toplevel_state_sig: Rc<RefCell<Option<(gdk::Toplevel, glib::SignalHandlerId)>>> =
            Rc::new(RefCell::new(None));
        let state_map = state.clone();
        let widgets_map = widgets.clone();
        let ctrl_slot_map = root_key_ctrl.clone();
        let touch_guard_slot_map = root_touch_guard_ctrl.clone();
        let toplevel_slot_map = toplevel_state_sig.clone();
        root.connect_map(move |w| {
            native_bridge::reset_frame_clock();
            {
                let st = state_map.borrow();
                report_gtk_render_backend(
                    w,
                    st.gl_backend_label.as_deref(),
                    st.gl_fallback_reason.as_deref(),
                );
            }
            if let Some((old_top, old_id)) = toplevel_slot_map.borrow_mut().take() {
                old_top.disconnect(old_id);
            }
            if let Some(surface) = w.native().and_then(|n| n.surface()) {
                if let Ok(toplevel) = surface.downcast::<gdk::Toplevel>() {
                    let was_suspended =
                        std::cell::Cell::new(toplevel.state().intersects(
                            gdk::ToplevelState::SUSPENDED | gdk::ToplevelState::MINIMIZED,
                        ));
                    let handler_id = toplevel.connect_state_notify(move |top| {
                        let suspended = top.state().intersects(
                            gdk::ToplevelState::SUSPENDED | gdk::ToplevelState::MINIMIZED,
                        );
                        if suspended != was_suspended.replace(suspended) {
                            native_bridge::reset_frame_clock();
                        }
                    });
                    *toplevel_slot_map.borrow_mut() = Some((toplevel, handler_id));
                }
            }
            let Some(win_root) = w.root() else {
                return;
            };
            let root_widget: gtk::Widget = win_root.upcast();
            if let Some((old_w, old_c)) = ctrl_slot_map.borrow_mut().take() {
                old_w.remove_controller(&old_c);
            }
            if let Some((old_w, old_c)) = touch_guard_slot_map.borrow_mut().take() {
                old_w.remove_controller(&old_c);
            }
            let cap = gtk::EventControllerKey::new();
            cap.set_propagation_phase(gtk::PropagationPhase::Capture);
            let focus_uses_space = |w: &gtk::Widget| -> bool {
                let Some(root) = w.root() else {
                    return false;
                };
                let Some(focused) = root.focus() else {
                    return false;
                };
                focused.is::<gtk::Editable>()
                    || focused.is::<gtk::TextView>()
                    || focused.is::<gtk::Text>()
                    || focused.has_css_class("misa-streamline")
            };
            {
                let st = state_map.clone();
                let widgets_cap = widgets_map.clone();
                let root_w_ref = root_widget.clone();
                cap.connect_key_pressed(move |_, key, _, mod_state| {
                    if key != gdk::Key::space {
                        return glib::Propagation::Proceed;
                    }
                    if native_bridge::text_is_editing() {
                        return glib::Propagation::Proceed;
                    }
                    if mod_state.contains(gdk::ModifierType::CONTROL_MASK)
                        || mod_state.contains(gdk::ModifierType::ALT_MASK)
                        || mod_state.contains(gdk::ModifierType::SUPER_MASK)
                    {
                        return glib::Propagation::Proceed;
                    }
                    if focus_uses_space(&root_w_ref) {
                        return glib::Propagation::Proceed;
                    }
                    let mut s = st.borrow_mut();
                    if !s.space_pressed {
                        s.space_pressed = true;
                        s.sync_widget_cursor(&widgets_cap.root);
                        s.pending_dirty.canvas = true;
                        widgets_cap.apply_dirty(&mut s);
                    }
                    glib::Propagation::Stop
                });
            }
            {
                let st = state_map.clone();
                let widgets_cap = widgets_map.clone();
                cap.connect_key_released(move |_, key, _, _| {
                    if key != gdk::Key::space {
                        return;
                    }
                    let was_panning = {
                        let mut s = st.borrow_mut();
                        if native_bridge::text_is_editing() && !s.space_pressed && !s.view_panning {
                            return;
                        }
                        let wp = s.view_panning;
                        s.space_pressed = false;
                        s.view_panning = false;
                        s.sync_widget_cursor(&widgets_cap.root);
                        s.pending_dirty.canvas = true;
                        widgets_cap.apply_dirty(&mut s);
                        wp
                    };
                    if was_panning {
                        let _ = native_bridge::dispatch_gesture_at(
                            GESTURE_PINCH_PAN_ROTATE,
                            1.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        );
                    }
                });
            }
            root_widget.add_controller(cap.clone());
            *ctrl_slot_map.borrow_mut() = Some((root_widget.clone(), cap));

            // Capture-phase window-level touch guard: blocks finger/palm touches on non-canvas UI
            // (toolbars, sidebars, floating HUD buttons) while drawing or hovering a stylus,
            // without ever affecting real mouse or stylus events.
            let touch_guard = gtk::EventControllerLegacy::new();
            touch_guard.set_propagation_phase(gtk::PropagationPhase::Capture);
            {
                let st = state_map.clone();
                let canvas_widget: gtk::Widget = widgets_map.root.clone().upcast();
                let root_w_ref = root_widget.clone();
                touch_guard.connect_event(move |_, ev| {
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
                    let seq = ev.event_sequence();
                    let mut s = st.borrow_mut();
                    match ev_type {
                        gdk::EventType::TouchBegin => {
                            if !canvas_widget.is_mapped() || !s.is_ui_touch_guard_active() {
                                return glib::Propagation::Proceed;
                            }
                            let is_inside_canvas = ev.position().is_some_and(|(sx, sy)| {
                                let (tx, ty) = root_w_ref
                                    .native()
                                    .map(|n| n.surface_transform())
                                    .unwrap_or((0.0, 0.0));
                                root_w_ref
                                    .pick(sx - tx, sy - ty, gtk::PickFlags::DEFAULT)
                                    .is_some_and(|picked| {
                                        picked == canvas_widget
                                            || picked.is_ancestor(&canvas_widget)
                                    })
                            });
                            if !is_inside_canvas {
                                s.blocked_touch_sequences.insert(seq);
                                return glib::Propagation::Stop;
                            }
                            glib::Propagation::Proceed
                        }
                        gdk::EventType::TouchUpdate => {
                            if s.blocked_touch_sequences.contains(&seq) {
                                glib::Propagation::Stop
                            } else {
                                glib::Propagation::Proceed
                            }
                        }
                        gdk::EventType::TouchEnd | gdk::EventType::TouchCancel => {
                            if s.blocked_touch_sequences.remove(&seq) {
                                glib::Propagation::Stop
                            } else {
                                glib::Propagation::Proceed
                            }
                        }
                        _ => glib::Propagation::Proceed,
                    }
                });
            }
            root_widget.add_controller(touch_guard.clone());
            *touch_guard_slot_map.borrow_mut() = Some((root_widget, touch_guard));
        });

        let state_unmap = state.clone();
        let im_unmap = im.clone();
        let scroll_settle_unmap = Rc::clone(&scroll_settle);
        root.connect_unmap(move |w| {
            native_bridge::reset_frame_clock();
            if let Some((old_top, old_id)) = toplevel_state_sig.borrow_mut().take() {
                old_top.disconnect(old_id);
            }
            if let Some(prev) = scroll_settle_unmap.borrow_mut().take() {
                prev.remove();
            }
            {
                let mut s = state_unmap.borrow_mut();
                if s.stylus_contact.is_cancelled() {
                    let _ = s.finalize_cancelled_stylus_stroke(w);
                } else if s.active_drawing && !s.view_panning && !s.view_rotating {
                    let (cx, cy, dev) = if s.stylus_contact.is_active() {
                        let (cx, cy) = s.stylus_contact.last_canvas_pos().unwrap_or((0.0, 0.0));
                        (cx, cy, s.stylus_contact.last_device())
                    } else {
                        let (cx, cy) = s
                            .last_drag_canvas_pos
                            .or(s.hover_canvas_pos)
                            .unwrap_or((0.0, 0.0));
                        (cx, cy, DEVICE_MOUSE)
                    };
                    let ptr_kind = if native_bridge::is_freehand_stroke_active() {
                        POINTER_UP
                    } else {
                        POINTER_CANCEL
                    };
                    let ts = s.now_ms();
                    let _ = native_bridge::dispatch_pointer_event(
                        ptr_kind, cx, cy, 0.0, 0.0, 0.0, dev, 0, ts,
                    );
                }
                s.space_pressed = false;
                s.view_panning = false;
                s.view_rotating = false;
                s.rotate_last_angle = None;
                s.active_drawing = false;
                s.stylus_contact.reset();
                s.stylus_button = 0;
                s.last_stylus_pressure = 0.0;
                s.pen_hover_active = false;
                s.ui_touch_guard_cooldown_until = None;
                s.blocked_touch_sequences.clear();
                s.reset_touch_tracking();
                s.drag_gesture_active = false;
                s.last_drag_canvas_pos = None;
                s.hover_view_pos = None;
                s.hover_canvas_pos = None;
                s.text_multiclick_active = false;
                s.im_focused = false;
                s.im_has_preedit = false;
                s.last_im_cursor_rect = None;
                s.sync_widget_cursor(w);
            }
            im_unmap.reset();
            im_unmap.focus_out();
            if let Some((old_w, old_c)) = root_key_ctrl.borrow_mut().take() {
                old_w.remove_controller(&old_c);
            }
            if let Some((old_w, old_c)) = root_touch_guard_ctrl.borrow_mut().take() {
                old_w.remove_controller(&old_c);
            }
        });
    }

}
