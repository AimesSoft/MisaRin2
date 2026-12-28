// Co-located GTK 4 native interactive 3D Viewport (`id: viewport_3d`).
// Reads zero-copy premultiplied BGRA frames directly via `misa_rin_core::native_bridge`
// (`read_viewport3d_frame`), renders with crisp `cairo::Filter::Nearest`, and dispatches
// orbit / zoom / reset / resize gestures in-process.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, gdk, prelude::*};
use misa_rin_core::native_bridge;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ORBIT_YAW_DEG_PER_PX: f64 = 0.6;
const ORBIT_PITCH_DEG_PER_PX: f64 = 0.5;
// Matches `RenderViewMode::SixView` 2x3 cell order in `bedrock_renderer.rs`:
// col = idx % 2, row = idx / 2 -> (0,0) 正面, (1,0) 底面, (0,1) 背面, (1,1) 左侧, (0,2) 顶面, (1,2) 右侧
const SIX_VIEW_LABELS: [&str; 6] = ["正面", "底面", "背面", "左侧", "顶面", "右侧"];

thread_local! {
    static VIEWPORT3D_CSS_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

fn ensure_badge_css() {
    VIEWPORT3D_CSS_INSTALLED.with(|installed| {
        if installed.get() {
            return;
        }
        if let Some(display) = gdk::Display::default() {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(
                ".misarin-vp3d-badge {\
                    background-color: rgba(16, 18, 24, 0.66);\
                    color: rgba(245, 247, 252, 0.94);\
                    font-size: 10px;\
                    font-weight: 600;\
                    padding: 2px 6px;\
                    border-radius: 4px;\
                    margin-top: 6px;\
                    margin-start: 6px;\
                }",
            );
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
            installed.set(true);
        }
    });
}

struct Viewport3dState {
    viewport_id: String,
    fetched_rev: u64,
    last_prop_rev: i64,
    six_view: bool,
    is_dark: bool,
    frame_w: u32,
    frame_h: u32,
    surface: Option<cairo::ImageSurface>,
    dragging: bool,
    panning: bool,
    rolling: bool,
    pointer_captured: bool,
    drag_start_x: f64,
    drag_start_y: f64,
    last_drag_ox: f64,
    last_drag_oy: f64,
    last_roll_angle: f64,
    last_gesture_rot_angle: f64,
    last_ptr_u: f64,
    last_ptr_v: f64,
    last_reported_w: u32,
    last_reported_h: u32,
}

impl Viewport3dState {
    fn new() -> Self {
        Self {
            viewport_id: String::new(),
            fetched_rev: 0,
            last_prop_rev: -1,
            six_view: false,
            is_dark: true,
            frame_w: 0,
            frame_h: 0,
            surface: None,
            dragging: false,
            panning: false,
            rolling: false,
            pointer_captured: false,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
            last_drag_ox: 0.0,
            last_drag_oy: 0.0,
            last_roll_angle: 0.0,
            last_gesture_rot_angle: 0.0,
            last_ptr_u: 0.5,
            last_ptr_v: 0.5,
            last_reported_w: 0,
            last_reported_h: 0,
        }
    }

    fn compute_draw_size(&self, vw: f64, vh: f64) -> (f64, f64) {
        let vw = vw.max(1.0);
        let vh = vh.max(1.0);
        if self.frame_w > 0 && self.frame_h > 0 {
            let fw = self.frame_w as f64;
            let fh = self.frame_h as f64;
            let scale = (vw / fw).min(vh / fh);
            ((fw * scale).max(1.0), (fh * scale).max(1.0))
        } else {
            (vw, vh)
        }
    }

    fn compute_normalized_uv(&self, x: f64, y: f64, vw: f64, vh: f64) -> (f64, f64) {
        let vw = vw.max(1.0);
        let vh = vh.max(1.0);
        let (dx, dy, dw, dh) = if self.frame_w > 0 && self.frame_h > 0 {
            let fw = self.frame_w as f64;
            let fh = self.frame_h as f64;
            let scale = (vw / fw).min(vh / fh);
            let dw = (fw * scale).max(1.0);
            let dh = (fh * scale).max(1.0);
            ((vw - dw) * 0.5, (vh - dh) * 0.5, dw, dh)
        } else {
            (0.0, 0.0, vw, vh)
        };
        let u = ((x - dx) / dw).clamp(0.0, 1.0);
        let v = ((y - dy) / dh).clamp(0.0, 1.0);
        (u, v)
    }

    fn refresh_frame_if_needed(&mut self, force: bool) -> bool {
        if self.viewport_id.is_empty() {
            if self.surface.is_some() || self.fetched_rev != 0 {
                self.surface = None;
                self.frame_w = 0;
                self.frame_h = 0;
                self.fetched_rev = 0;
                return true;
            }
            return false;
        }
        let cur_rev = native_bridge::viewport3d_revision(&self.viewport_id);
        if !force && cur_rev == self.fetched_rev && (cur_rev == 0 || self.surface.is_some()) {
            return false;
        }
        let Some(frame) = native_bridge::read_viewport3d_frame(&self.viewport_id) else {
            self.surface = None;
            self.frame_w = 0;
            self.frame_h = 0;
            self.fetched_rev = 0;
            return true;
        };
        if frame.width == 0 || frame.height == 0 {
            self.surface = None;
            self.frame_w = 0;
            self.frame_h = 0;
            self.fetched_rev = frame.revision;
            return true;
        }
        let w = frame.width as usize;
        let h = frame.height as usize;
        let row_bytes = w.saturating_mul(4);
        if frame.bgra_premul.len() < row_bytes.saturating_mul(h) {
            return false;
        }
        let Ok(mut surf) = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            frame.width as i32,
            frame.height as i32,
        ) else {
            return false;
        };
        let stride = surf.stride() as usize;
        if let Ok(mut dst) = surf.data() {
            let src = frame.bgra_premul.as_slice();
            for y in 0..h {
                let s_off = y * row_bytes;
                let d_off = y * stride;
                dst[d_off..d_off + row_bytes].copy_from_slice(&src[s_off..s_off + row_bytes]);
            }
        }
        surf.mark_dirty();
        self.frame_w = frame.width;
        self.frame_h = frame.height;
        self.fetched_rev = frame.revision;
        self.surface = Some(surf);
        true
    }

    fn report_resize_if_needed(&mut self, width: i32, height: i32, scale_factor: i32, force: bool) {
        if self.viewport_id.is_empty() || width <= 0 || height <= 0 {
            return;
        }
        let sf = scale_factor.clamp(1, 3) as u32;
        let pw = (width as u32).saturating_mul(sf).clamp(64, 1600);
        let ph = (height as u32).saturating_mul(sf).clamp(64, 1600);
        if !force && self.last_reported_w == pw && self.last_reported_h == ph {
            return;
        }
        self.last_reported_w = pw;
        self.last_reported_h = ph;
        let _ = native_bridge::dispatch_viewport3d_resize(&self.viewport_id, pw, ph);
    }

    fn draw(&self, cr: &cairo::Context, width: i32, height: i32) {
        let vw = width.max(1) as f64;
        let vh = height.max(1) as f64;

        let _ = cr.save();
        cr.rectangle(0.0, 0.0, vw, vh);
        cr.clip();

        // Neutral backdrop
        if self.is_dark {
            cr.set_source_rgb(28.0 / 255.0, 29.0 / 255.0, 34.0 / 255.0);
        } else {
            cr.set_source_rgb(232.0 / 255.0, 234.0 / 255.0, 238.0 / 255.0);
        }
        let _ = cr.paint();

        if let Some(ref surf) = self.surface {
            if self.frame_w > 0 && self.frame_h > 0 {
                let fw = self.frame_w as f64;
                let fh = self.frame_h as f64;
                let scale = (vw / fw).min(vh / fh);
                let dw = fw * scale;
                let dh = fh * scale;
                let dx = (vw - dw) * 0.5;
                let dy = (vh - dh) * 0.5;

                // Subtle checkerboard behind the rendered frame for transparent backgrounds
                let _ = cr.save();
                cr.rectangle(dx, dy, dw, dh);
                cr.clip();

                let tile = 8.0;
                let (c_a, c_b) = if self.is_dark {
                    (42.0 / 255.0, 34.0 / 255.0)
                } else {
                    (218.0 / 255.0, 236.0 / 255.0)
                };
                cr.set_source_rgb(c_b, c_b, c_b);
                cr.rectangle(dx, dy, dw, dh);
                let _ = cr.fill();

                cr.set_source_rgb(c_a, c_a, c_a);
                let col0 = (dx.max(0.0) / tile).floor() as i32;
                let col1 = ((dx + dw).min(vw) / tile).ceil() as i32;
                let row0 = (dy.max(0.0) / tile).floor() as i32;
                let row1 = ((dy + dh).min(vh) / tile).ceil() as i32;
                for row in row0..row1 {
                    for col in col0..col1 {
                        if ((row + col) & 1) == 0 {
                            cr.rectangle(col as f64 * tile, row as f64 * tile, tile, tile);
                        }
                    }
                }
                let _ = cr.fill();

                cr.translate(dx, dy);
                cr.scale(scale, scale);
                let _ = cr.set_source_surface(surf, 0.0, 0.0);
                cr.source().set_filter(cairo::Filter::Nearest);
                let _ = cr.paint();
                let _ = cr.restore();
            }
        }

        let _ = cr.restore();
    }
}

fn gdk_modifiers_mask(mods: gdk::ModifierType) -> u32 {
    let mut mask = 0u32;
    if mods.contains(gdk::ModifierType::SHIFT_MASK) {
        mask |= 1;
    }
    if mods.contains(gdk::ModifierType::CONTROL_MASK) {
        mask |= 2;
    }
    if mods.contains(gdk::ModifierType::ALT_MASK) {
        mask |= 4;
    }
    if mods.contains(gdk::ModifierType::SUPER_MASK) || mods.contains(gdk::ModifierType::META_MASK) {
        mask |= 8;
    }
    mask
}

fn update_cursor(area: &gtk::DrawingArea, six_view: bool, dragging: bool) {
    let name = if six_view {
        "default"
    } else if dragging {
        "grabbing"
    } else {
        "grab"
    };
    area.set_cursor(gdk::Cursor::from_name(name, None).as_ref());
}

pub fn build(props: Props, actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    ensure_badge_css();

    let overlay = gtk::Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_vexpand(true);
    overlay.set_overflow(gtk::Overflow::Hidden);

    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_focusable(true);
    area.set_overflow(gtk::Overflow::Hidden);
    overlay.set_child(Some(&area));

    // Native Pango 2x3 badge grid overlay for `six_view == true` (100% mouse-transparent).
    let badge_grid = gtk::Grid::new();
    badge_grid.set_hexpand(true);
    badge_grid.set_vexpand(true);
    badge_grid.set_row_homogeneous(true);
    badge_grid.set_column_homogeneous(true);
    badge_grid.set_can_target(false);
    badge_grid.set_visible(false);
    for (idx, text) in SIX_VIEW_LABELS.iter().enumerate() {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        cell.set_hexpand(true);
        cell.set_vexpand(true);
        cell.set_can_target(false);
        let badge = gtk::Label::new(Some(text));
        badge.set_halign(gtk::Align::Start);
        badge.set_valign(gtk::Align::Start);
        badge.set_can_target(false);
        badge.add_css_class("misarin-vp3d-badge");
        cell.append(&badge);
        badge_grid.attach(&cell, col, row, 1, 1);
    }
    overlay.add_overlay(&badge_grid);

    let state = Rc::new(RefCell::new(Viewport3dState::new()));

    {
        let state = state.clone();
        area.set_draw_func(move |_da, cr, w, h| {
            state.borrow().draw(cr, w, h);
        });
    }

    {
        let state = state.clone();
        area.connect_resize(move |da, w, h| {
            state
                .borrow_mut()
                .report_resize_if_needed(w, h, da.scale_factor(), false);
        });
    }

    // Multi-button drag: right/middle/Shift+left pan, left pointer picking with orbit fallback
    let drag = gtk::GestureDrag::new();
    drag.set_button(0);
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_begin(move |gesture, start_x, start_y| {
            area_c.grab_focus();
            let btn = gesture.current_button();
            let mods = gdk_modifiers_mask(gesture.current_event_state());
            let vw = area_c.width().max(1) as f64;
            let vh = area_c.height().max(1) as f64;
            let mut st = state.borrow_mut();
            st.drag_start_x = start_x;
            st.drag_start_y = start_y;
            st.last_drag_ox = 0.0;
            st.last_drag_oy = 0.0;

            let is_roll_trigger = !st.six_view && btn == 1 && (mods & 4) != 0;
            if is_roll_trigger {
                st.pointer_captured = false;
                st.dragging = false;
                st.panning = false;
                st.rolling = true;
                st.last_roll_angle = (start_y - vh * 0.5).atan2(start_x - vw * 0.5);
                update_cursor(&area_c, st.six_view, true);
                return;
            }
            let is_pan_trigger =
                !st.six_view && (btn == 2 || btn == 3 || (btn == 1 && (mods & 1) != 0));
            if is_pan_trigger {
                st.pointer_captured = false;
                st.dragging = false;
                st.rolling = false;
                st.panning = true;
                update_cursor(&area_c, st.six_view, true);
                return;
            }
            if btn != 1 {
                st.pointer_captured = false;
                st.dragging = false;
                st.panning = false;
                st.rolling = false;
                return;
            }

            if !st.six_view && !st.viewport_id.is_empty() {
                let (u, v) = st.compute_normalized_uv(start_x, start_y, vw, vh);
                if native_bridge::dispatch_viewport3d_pointer(&st.viewport_id, 0, u, v, 0, mods) {
                    st.pointer_captured = true;
                    st.dragging = false;
                    st.panning = false;
                    st.rolling = false;
                    st.last_ptr_u = u;
                    st.last_ptr_v = v;
                    if st.refresh_frame_if_needed(false) {
                        area_c.queue_draw();
                    }
                    update_cursor(&area_c, st.six_view, true);
                    return;
                }
            }

            st.pointer_captured = false;
            st.panning = false;
            st.rolling = false;
            st.dragging = true;
            update_cursor(&area_c, st.six_view, true);
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_update(move |gesture, ox, oy| {
            let mut st = state.borrow_mut();
            if st.rolling {
                let vw = area_c.width().max(1) as f64;
                let vh = area_c.height().max(1) as f64;
                let cur_x = st.drag_start_x + ox;
                let cur_y = st.drag_start_y + oy;
                let angle = (cur_y - vh * 0.5).atan2(cur_x - vw * 0.5);
                let mut d = angle - st.last_roll_angle;
                while d > std::f64::consts::PI {
                    d -= std::f64::consts::TAU;
                }
                while d < -std::f64::consts::PI {
                    d += std::f64::consts::TAU;
                }
                st.last_roll_angle = angle;
                if !st.six_view && !st.viewport_id.is_empty() && d.abs() > 1e-5 {
                    let _ =
                        native_bridge::dispatch_viewport3d_roll(&st.viewport_id, d.to_degrees());
                    if st.refresh_frame_if_needed(false) {
                        area_c.queue_draw();
                    }
                }
                return;
            }
            if st.panning {
                let dx = ox - st.last_drag_ox;
                let dy = oy - st.last_drag_oy;
                st.last_drag_ox = ox;
                st.last_drag_oy = oy;
                if !st.six_view
                    && !st.viewport_id.is_empty()
                    && (dx.abs() > 1e-6 || dy.abs() > 1e-6)
                {
                    let vw = area_c.width().max(1) as f64;
                    let vh = area_c.height().max(1) as f64;
                    let (dw, dh) = st.compute_draw_size(vw, vh);
                    let _ =
                        native_bridge::dispatch_viewport3d_pan(&st.viewport_id, dx / dw, dy / dh);
                    if st.refresh_frame_if_needed(false) {
                        area_c.queue_draw();
                    }
                }
                return;
            }
            if st.pointer_captured {
                let vw = area_c.width().max(1) as f64;
                let vh = area_c.height().max(1) as f64;
                let (u, v) =
                    st.compute_normalized_uv(st.drag_start_x + ox, st.drag_start_y + oy, vw, vh);
                st.last_ptr_u = u;
                st.last_ptr_v = v;
                let mods = gdk_modifiers_mask(gesture.current_event_state());
                if !st.viewport_id.is_empty()
                    && native_bridge::dispatch_viewport3d_pointer(&st.viewport_id, 1, u, v, 0, mods)
                    && st.refresh_frame_if_needed(false)
                {
                    area_c.queue_draw();
                }
                return;
            }
            if !st.dragging {
                return;
            }
            let dx = ox - st.last_drag_ox;
            let dy = oy - st.last_drag_oy;
            st.last_drag_ox = ox;
            st.last_drag_oy = oy;
            if !st.six_view && !st.viewport_id.is_empty() && (dx.abs() > 1e-6 || dy.abs() > 1e-6) {
                let _ = native_bridge::dispatch_viewport3d_orbit(
                    &st.viewport_id,
                    dx * ORBIT_YAW_DEG_PER_PX,
                    dy * ORBIT_PITCH_DEG_PER_PX,
                );
                if st.refresh_frame_if_needed(false) {
                    area_c.queue_draw();
                }
            }
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_end(move |gesture, ox, oy| {
            let mut st = state.borrow_mut();
            if st.pointer_captured {
                let vw = area_c.width().max(1) as f64;
                let vh = area_c.height().max(1) as f64;
                let (u, v) =
                    st.compute_normalized_uv(st.drag_start_x + ox, st.drag_start_y + oy, vw, vh);
                st.last_ptr_u = u;
                st.last_ptr_v = v;
                st.pointer_captured = false;
                let mods = gdk_modifiers_mask(gesture.current_event_state());
                if !st.viewport_id.is_empty()
                    && native_bridge::dispatch_viewport3d_pointer(&st.viewport_id, 2, u, v, 0, mods)
                    && st.refresh_frame_if_needed(false)
                {
                    area_c.queue_draw();
                }
            }
            st.dragging = false;
            st.panning = false;
            st.rolling = false;
            update_cursor(&area_c, st.six_view, false);
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_cancel(move |_, _| {
            let mut st = state.borrow_mut();
            if st.pointer_captured {
                st.pointer_captured = false;
                let u = st.last_ptr_u;
                let v = st.last_ptr_v;
                if !st.viewport_id.is_empty()
                    && native_bridge::dispatch_viewport3d_pointer(&st.viewport_id, 3, u, v, 0, 0)
                    && st.refresh_frame_if_needed(false)
                {
                    area_c.queue_draw();
                }
            }
            st.dragging = false;
            st.panning = false;
            st.rolling = false;
            update_cursor(&area_c, st.six_view, false);
        });
    }
    area.add_controller(drag);

    // Two-finger touchscreen/touchpad rotate gesture -> camera roll
    let rotate = gtk::GestureRotate::new();
    {
        let state = state.clone();
        rotate.connect_begin(move |_, _| {
            let mut st = state.borrow_mut();
            st.last_gesture_rot_angle = 0.0;
            st.dragging = false;
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        rotate.connect_angle_changed(move |_, _angle, angle_delta| {
            if !angle_delta.is_finite() {
                return;
            }
            let mut st = state.borrow_mut();
            let mut d = angle_delta - st.last_gesture_rot_angle;
            while d > std::f64::consts::PI {
                d -= std::f64::consts::TAU;
            }
            while d < -std::f64::consts::PI {
                d += std::f64::consts::TAU;
            }
            st.last_gesture_rot_angle = angle_delta;
            if !st.six_view && !st.viewport_id.is_empty() && d.abs() > 1e-5 {
                let _ = native_bridge::dispatch_viewport3d_roll(&st.viewport_id, d.to_degrees());
                if st.refresh_frame_if_needed(false) {
                    area_c.queue_draw();
                }
            }
        });
    }
    area.add_controller(rotate);

    // Scroll wheel zoom
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let state = state.clone();
        let area_c = area.clone();
        scroll.connect_scroll(move |_, _dx, dy| {
            let mut st = state.borrow_mut();
            if !st.viewport_id.is_empty() && dy.is_finite() && dy.abs() > 1e-6 {
                let factor = 1.12_f64.powf((-dy).clamp(-6.0, 6.0));
                let _ = native_bridge::dispatch_viewport3d_zoom(&st.viewport_id, factor);
                if st.refresh_frame_if_needed(false) {
                    area_c.queue_draw();
                }
            }
            gtk::glib::Propagation::Stop
        });
    }
    area.add_controller(scroll);

    // Double-click camera reset
    let click = gtk::GestureClick::new();
    click.set_button(1);
    {
        let state = state.clone();
        let area_c = area.clone();
        let on_reset = actions.reset_camera.clone();
        click.connect_pressed(move |_, n_press, _, _| {
            if n_press == 2 {
                let (captured, vp_id) = {
                    let st = state.borrow();
                    (st.pointer_captured, st.viewport_id.clone())
                };
                if captured {
                    return;
                }
                if !vp_id.is_empty() {
                    let _ = native_bridge::dispatch_viewport3d_reset(&vp_id);
                }
                (on_reset)();
                if state.borrow_mut().refresh_frame_if_needed(false) {
                    area_c.queue_draw();
                }
            }
        });
    }
    area.add_controller(click);

    // Reactive prop synchronization
    {
        let state = state.clone();
        let area_c = area.clone();
        let badge_grid_c = badge_grid.clone();
        bern_gtk::reactive::effect(move || {
            let mut st = state.borrow_mut();
            st.is_dark = theme.is_dark();
            let next_vp_id = (props.viewport_id)();
            let next_rev = (props.revision)();
            let next_six = (props.six_view)();

            let vp_changed = next_vp_id != st.viewport_id;
            let prop_rev_changed = next_rev != st.last_prop_rev;
            st.viewport_id = next_vp_id;
            st.last_prop_rev = next_rev;
            st.six_view = next_six;

            badge_grid_c.set_visible(next_six);
            update_cursor(&area_c, next_six, st.dragging || st.panning || st.rolling);

            if vp_changed && area_c.width() > 0 && area_c.height() > 0 {
                st.report_resize_if_needed(
                    area_c.width(),
                    area_c.height(),
                    area_c.scale_factor(),
                    true,
                );
            }
            let _ = st.refresh_frame_if_needed(vp_changed || prop_rev_changed);
            area_c.queue_draw();
        });
    }

    // Lightweight 30Hz revision poller for async 3D render updates; auto-stops on widget drop.
    {
        let weak_state = Rc::downgrade(&state);
        let weak_area = area.downgrade();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(33), move || {
            let (Some(st_rc), Some(area_c)) = (weak_state.upgrade(), weak_area.upgrade()) else {
                return gtk::glib::ControlFlow::Break;
            };
            if !area_c.is_mapped() {
                return gtk::glib::ControlFlow::Continue;
            }
            let Ok(mut st) = st_rc.try_borrow_mut() else {
                return gtk::glib::ControlFlow::Continue;
            };
            if !st.viewport_id.is_empty()
                && native_bridge::viewport3d_revision(&st.viewport_id) != st.fetched_rev
                && st.refresh_frame_if_needed(false)
            {
                area_c.queue_draw();
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    overlay
}
