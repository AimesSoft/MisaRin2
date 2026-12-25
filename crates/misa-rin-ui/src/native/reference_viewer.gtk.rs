// Co-located GTK 4 native Reference Image Viewer (`id: reference_viewer`).
// Uses `misa_rin_core::native_bridge` directly in-process for cached RGBA fetch,
// cursor-anchored zoom/pan, and pixel-accurate eyedropper sampling.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, gdk, prelude::*};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::rc::Rc;

const REF_MIN_ZOOM: f64 = 0.35;
const REF_MAX_ZOOM: f64 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Pan,
    Eyedrop,
}

struct DrawRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    eff_scale: f64,
}

struct ReferenceViewerState {
    card_id: String,
    fetched_bridge_rev: u64,
    last_prop_rev: i64,
    src_w: u32,
    src_h: u32,
    src_rgba: Vec<u8>,
    surface: Option<cairo::ImageSurface>,

    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    is_dark: bool,
    dark_brightness: f64,
    eyedropper_prop: bool,
    alt_held: bool,

    drag_mode: DragMode,
    drag_start_x: f64,
    drag_start_y: f64,
    drag_origin_pan_x: f64,
    drag_origin_pan_y: f64,
    hover_active: bool,
    hover_x: f64,
    hover_y: f64,
    sampled_argb: u32,
    has_sampled_color: bool,
}

impl ReferenceViewerState {
    fn new() -> Self {
        Self {
            card_id: String::new(),
            fetched_bridge_rev: 0,
            last_prop_rev: -1,
            src_w: 0,
            src_h: 0,
            src_rgba: Vec::new(),
            surface: None,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            is_dark: true,
            dark_brightness: 0.50,
            eyedropper_prop: false,
            alt_held: false,
            drag_mode: DragMode::None,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
            drag_origin_pan_x: 0.0,
            drag_origin_pan_y: 0.0,
            hover_active: false,
            hover_x: 0.0,
            hover_y: 0.0,
            sampled_argb: 0,
            has_sampled_color: false,
        }
    }

    fn is_eyedropper_active(&self) -> bool {
        self.eyedropper_prop || self.alt_held
    }

    fn refresh_pixels_if_needed(&mut self, force: bool) -> bool {
        let cur_rev = native_bridge::current_ref_revision();
        if !force && cur_rev == self.fetched_bridge_rev && self.surface.is_some() {
            return false;
        }
        if let Some((w, h, rev, rgba)) = native_bridge::read_ref_rgba_vec(&self.card_id) {
            self.src_w = w;
            self.src_h = h;
            self.fetched_bridge_rev = rev;
            self.src_rgba = rgba;
            self.rebuild_surface();
            true
        } else {
            self.src_w = 0;
            self.src_h = 0;
            self.src_rgba.clear();
            self.surface = None;
            self.fetched_bridge_rev = cur_rev;
            true
        }
    }

    fn rebuild_surface(&mut self) {
        if self.src_w == 0 || self.src_h == 0 {
            self.surface = None;
            return;
        }
        let Ok(mut surf) = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            self.src_w as i32,
            self.src_h as i32,
        ) else {
            self.surface = None;
            return;
        };
        let stride = surf.stride() as usize;
        let w = self.src_w as usize;
        let h = self.src_h as usize;
        if let Ok(mut dst) = surf.data() {
            for y in 0..h {
                for x in 0..w {
                    let s_off = (y * w + x) * 4;
                    let r = self.src_rgba[s_off] as u32;
                    let g = self.src_rgba[s_off + 1] as u32;
                    let b = self.src_rgba[s_off + 2] as u32;
                    let a = self.src_rgba[s_off + 3] as u32;
                    let d_off = y * stride + x * 4;
                    // Cairo ARgb32 little-endian premultiplied BGRA
                    dst[d_off] = ((b * a + 127) / 255) as u8;
                    dst[d_off + 1] = ((g * a + 127) / 255) as u8;
                    dst[d_off + 2] = ((r * a + 127) / 255) as u8;
                    dst[d_off + 3] = a as u8;
                }
            }
        }
        surf.mark_dirty();
        self.surface = Some(surf);
    }

    fn compute_draw_rect(&self, vw: f64, vh: f64) -> Option<DrawRect> {
        if self.src_w == 0 || self.src_h == 0 || vw <= 1.0 || vh <= 1.0 {
            return None;
        }
        let iw = self.src_w as f64;
        let ih = self.src_h as f64;
        let base_scale = (vw / iw).min(vh / ih);
        let eff_scale = base_scale * self.zoom;
        let w = iw * eff_scale;
        let h = ih * eff_scale;
        if w <= 0.5 || h <= 0.5 {
            return None;
        }
        let x = (vw - w) * 0.5 + self.pan_x;
        let y = (vh - h) * 0.5 + self.pan_y;
        Some(DrawRect {
            x,
            y,
            w,
            h,
            eff_scale,
        })
    }

    fn local_to_uv(
        &self,
        px: f64,
        py: f64,
        vw: f64,
        vh: f64,
        clamp_to_img: bool,
    ) -> Option<(f64, f64)> {
        let dr = self.compute_draw_rect(vw, vh)?;
        let u = (px - dr.x) / dr.w;
        let v = (py - dr.y) / dr.h;
        if !clamp_to_img && !(0.0..=1.0).contains(&u) || !clamp_to_img && !(0.0..=1.0).contains(&v)
        {
            return None;
        }
        Some((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
    }

    fn sample_local_argb(&self, u: f64, v: f64) -> u32 {
        if self.src_w == 0 || self.src_h == 0 {
            return 0;
        }
        let sx = ((u.clamp(0.0, 1.0) * self.src_w as f64).floor() as usize)
            .min(self.src_w.saturating_sub(1) as usize);
        let sy = ((v.clamp(0.0, 1.0) * self.src_h as f64).floor() as usize)
            .min(self.src_h.saturating_sub(1) as usize);
        let off = (sy * self.src_w as usize + sx) * 4;
        if off + 3 >= self.src_rgba.len() {
            return 0;
        }
        0xFF00_0000
            | ((self.src_rgba[off] as u32) << 16)
            | ((self.src_rgba[off + 1] as u32) << 8)
            | (self.src_rgba[off + 2] as u32)
    }

    fn sync_view_to_bridge(&self) {
        let _ = native_bridge::dispatch_ref_view_update(
            &self.card_id,
            self.zoom,
            self.pan_x,
            self.pan_y,
        );
    }

    fn perform_eyedrop(
        &mut self,
        px: f64,
        py: f64,
        vw: f64,
        vh: f64,
        commit: bool,
        clamp_to_img: bool,
    ) -> bool {
        let Some((u, v)) = self.local_to_uv(px, py, vw, vh, clamp_to_img) else {
            return false;
        };
        let argb = native_bridge::dispatch_ref_eyedrop(&self.card_id, u, v, commit);
        if argb != 0 {
            self.sampled_argb = argb;
            self.has_sampled_color = true;
            true
        } else {
            false
        }
    }

    fn zoom_at(&mut self, mx: f64, my: f64, factor: f64, vw: f64, vh: f64) -> bool {
        if self.is_eyedropper_active() || self.drag_mode == DragMode::Eyedrop {
            return false;
        }
        let old_zoom = self.zoom;
        let new_zoom = (old_zoom * factor).clamp(REF_MIN_ZOOM, REF_MAX_ZOOM);
        if (new_zoom - old_zoom).abs() <= 1e-6 {
            return false;
        }
        let ratio = new_zoom / old_zoom;
        let cx = vw * 0.5;
        let cy = vh * 0.5;
        self.pan_x = (mx - cx) - ((mx - cx) - self.pan_x) * ratio;
        self.pan_y = (my - cy) - ((my - cy) - self.pan_y) * ratio;
        self.zoom = new_zoom;
        self.sync_view_to_bridge();
        true
    }

    fn draw(&self, cr: &cairo::Context, width: i32, height: i32) {
        let vw = width.max(1) as f64;
        let vh = height.max(1) as f64;

        // Strictly clip all drawing to the DrawingArea bounds.
        let _ = cr.save();
        cr.rectangle(0.0, 0.0, vw, vh);
        cr.clip();

        let dark_bg = (20.0 + self.dark_brightness.clamp(0.0, 1.0) * 40.0) / 255.0;
        let bg = if self.is_dark { dark_bg } else { 234.0 / 255.0 };
        cr.set_source_rgb(bg, bg, bg);
        let _ = cr.paint();

        if let (Some(dr), Some(surf)) = (self.compute_draw_rect(vw, vh), &self.surface) {
            let _ = cr.save();
            cr.rectangle(dr.x, dr.y, dr.w, dr.h);
            cr.clip();

            let tile = 8.0;
            let c_a = if self.is_dark {
                48.0 / 255.0
            } else {
                216.0 / 255.0
            };
            let c_b = if self.is_dark {
                38.0 / 255.0
            } else {
                236.0 / 255.0
            };
            cr.set_source_rgb(c_b, c_b, c_b);
            cr.rectangle(dr.x, dr.y, dr.w, dr.h);
            let _ = cr.fill();

            cr.set_source_rgb(c_a, c_a, c_a);
            let col0 = (dr.x.max(0.0) / tile).floor() as i32;
            let col1 = ((dr.x + dr.w).min(vw) / tile).ceil() as i32;
            let row0 = (dr.y.max(0.0) / tile).floor() as i32;
            let row1 = ((dr.y + dr.h).min(vh) / tile).ceil() as i32;
            for row in row0..row1 {
                for col in col0..col1 {
                    if ((row + col) & 1) == 0 {
                        cr.rectangle(col as f64 * tile, row as f64 * tile, tile, tile);
                    }
                }
            }
            let _ = cr.fill();

            cr.translate(dr.x, dr.y);
            cr.scale(dr.eff_scale, dr.eff_scale);
            let _ = cr.set_source_surface(surf, 0.0, 0.0);
            cr.source().set_filter(cairo::Filter::Nearest);
            let _ = cr.paint();
            let _ = cr.restore();

            cr.set_source_rgba(1.0, 1.0, 1.0, if self.is_dark { 0.10 } else { 0.18 });
            cr.set_line_width(1.0);
            cr.rectangle(
                dr.x + 0.5,
                dr.y + 0.5,
                (dr.w - 1.0).max(0.0),
                (dr.h - 1.0).max(0.0),
            );
            let _ = cr.stroke();
        }

        if self.hover_active && self.is_eyedropper_active() && self.src_w > 0 && self.src_h > 0 {
            let x = self.hover_x;
            let y = self.hover_y;
            let arm = 9.0;

            if let Some((u, v)) =
                self.local_to_uv(x, y, vw, vh, self.drag_mode == DragMode::Eyedrop)
            {
                let col = if self.drag_mode == DragMode::Eyedrop && self.has_sampled_color {
                    self.sampled_argb
                } else {
                    self.sample_local_argb(u, v)
                };
                if col != 0 {
                    let rf = ((col >> 16) & 0xFF) as f64 / 255.0;
                    let gf = ((col >> 8) & 0xFF) as f64 / 255.0;
                    let bf = (col & 0xFF) as f64 / 255.0;
                    cr.arc(x, y, 17.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.04, 0.04, 0.06, 0.88);
                    cr.set_line_width(8.0);
                    let _ = cr.stroke();

                    cr.arc(x, y, 17.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgb(rf, gf, bf);
                    cr.set_line_width(5.0);
                    let _ = cr.stroke();

                    cr.arc(x, y, 14.5, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.92);
                    cr.set_line_width(1.2);
                    let _ = cr.stroke();
                }
            }

            cr.set_source_rgba(0.04, 0.04, 0.06, 0.88);
            cr.set_line_width(3.0);
            cr.move_to(x - arm, y);
            cr.line_to(x + arm, y);
            cr.move_to(x, y - arm);
            cr.line_to(x, y + arm);
            let _ = cr.stroke();

            cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
            cr.set_line_width(1.2);
            cr.move_to(x - arm, y);
            cr.line_to(x + arm, y);
            cr.move_to(x, y - arm);
            cr.line_to(x, y + arm);
            let _ = cr.stroke();
        }
        let _ = cr.restore();
    }
}

pub fn build(props: Props, _actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_focusable(true);
    area.set_overflow(gtk::Overflow::Hidden);

    let state = Rc::new(RefCell::new(ReferenceViewerState::new()));

    {
        let state = state.clone();
        area.set_draw_func(move |_da, cr, w, h| {
            state.borrow().draw(cr, w, h);
        });
    }

    // Hover motion & Alt modifier tracking
    let motion = gtk::EventControllerMotion::new();
    {
        let state = state.clone();
        let area_c = area.clone();
        motion.connect_motion(move |ctrl, x, y| {
            let mut st = state.borrow_mut();
            st.hover_active = true;
            st.hover_x = x;
            st.hover_y = y;
            let alt = ctrl
                .current_event_state()
                .contains(gdk::ModifierType::ALT_MASK);
            let changed = alt != st.alt_held;
            st.alt_held = alt;
            if st.is_eyedropper_active() || changed {
                area_c.queue_draw();
            }
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        motion.connect_leave(move |_| {
            let mut st = state.borrow_mut();
            if st.drag_mode == DragMode::None {
                st.hover_active = false;
                area_c.queue_draw();
            }
        });
    }
    area.add_controller(motion);

    // Keyboard Alt key press/release
    let key_ctrl = gtk::EventControllerKey::new();
    {
        let state = state.clone();
        let area_c = area.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R) {
                state.borrow_mut().alt_held = true;
                area_c.queue_draw();
            }
            gtk::glib::Propagation::Proceed
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        key_ctrl.connect_key_released(move |_, key, _, _| {
            if matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R) {
                state.borrow_mut().alt_held = false;
                area_c.queue_draw();
            }
        });
    }
    area.add_controller(key_ctrl);

    // Cursor-anchored scroll zoom
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let state = state.clone();
        let area_c = area.clone();
        scroll.connect_scroll(move |ctrl, _dx, dy| {
            let mut st = state.borrow_mut();
            st.alt_held = ctrl
                .current_event_state()
                .contains(gdk::ModifierType::ALT_MASK);
            if st.is_eyedropper_active() {
                return gtk::glib::Propagation::Stop;
            }
            let vw = area_c.width().max(1) as f64;
            let vh = area_c.height().max(1) as f64;
            let mx = if st.hover_active {
                st.hover_x
            } else {
                vw * 0.5
            };
            let my = if st.hover_active {
                st.hover_y
            } else {
                vh * 0.5
            };
            let factor = 1.12_f64.powf((-dy).clamp(-6.0, 6.0));
            if st.zoom_at(mx, my, factor, vw, vh) {
                area_c.queue_draw();
            }
            gtk::glib::Propagation::Stop
        });
    }
    area.add_controller(scroll);

    // Left-button drag (Pan or Eyedropper)
    let drag = gtk::GestureDrag::new();
    drag.set_button(1);
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_begin(move |g, sx, sy| {
            area_c.grab_focus();
            let mut st = state.borrow_mut();
            st.alt_held = g
                .current_event_state()
                .contains(gdk::ModifierType::ALT_MASK);
            st.hover_active = true;
            st.hover_x = sx;
            st.hover_y = sy;
            st.drag_start_x = sx;
            st.drag_start_y = sy;
            let vw = area_c.width().max(1) as f64;
            let vh = area_c.height().max(1) as f64;
            if st.is_eyedropper_active() {
                if st.perform_eyedrop(sx, sy, vw, vh, false, false) {
                    st.drag_mode = DragMode::Eyedrop;
                } else {
                    st.drag_mode = DragMode::None;
                }
            } else {
                st.drag_mode = DragMode::Pan;
                st.drag_origin_pan_x = st.pan_x;
                st.drag_origin_pan_y = st.pan_y;
            }
            area_c.queue_draw();
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_update(move |g, ox, oy| {
            let mut st = state.borrow_mut();
            st.alt_held = g
                .current_event_state()
                .contains(gdk::ModifierType::ALT_MASK);
            let x = st.drag_start_x + ox;
            let y = st.drag_start_y + oy;
            st.hover_active = true;
            st.hover_x = x;
            st.hover_y = y;
            let vw = area_c.width().max(1) as f64;
            let vh = area_c.height().max(1) as f64;
            match st.drag_mode {
                DragMode::Eyedrop => {
                    st.perform_eyedrop(x, y, vw, vh, false, true);
                    area_c.queue_draw();
                }
                DragMode::Pan => {
                    if !st.is_eyedropper_active() {
                        st.pan_x = st.drag_origin_pan_x + ox;
                        st.pan_y = st.drag_origin_pan_y + oy;
                        st.sync_view_to_bridge();
                        area_c.queue_draw();
                    }
                }
                DragMode::None => {}
            }
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_end(move |_, ox, oy| {
            let mut st = state.borrow_mut();
            let x = st.drag_start_x + ox;
            let y = st.drag_start_y + oy;
            st.hover_x = x;
            st.hover_y = y;
            let vw = area_c.width().max(1) as f64;
            let vh = area_c.height().max(1) as f64;
            if st.drag_mode == DragMode::Eyedrop {
                st.perform_eyedrop(x, y, vw, vh, true, true);
            } else if st.drag_mode == DragMode::Pan {
                st.sync_view_to_bridge();
            }
            st.drag_mode = DragMode::None;
            area_c.queue_draw();
        });
    }
    area.add_controller(drag);

    // Reactive prop synchronization
    {
        let state = state.clone();
        let area_c = area.clone();
        bern_gtk::reactive::effect(move || {
            let mut st = state.borrow_mut();
            st.is_dark = theme.is_dark();
            let next_card_id = (props.card_id)();
            let next_zoom = (props.zoom)().clamp(REF_MIN_ZOOM, REF_MAX_ZOOM);
            let next_pan_x = (props.pan_x)();
            let next_pan_y = (props.pan_y)();
            let next_rev = (props.revision)();
            let _ = (props.img_width)();
            let _ = (props.img_height)();
            let next_eye = (props.eyedropper_active)();
            let next_db = (props.dark_brightness)();
            st.dark_brightness = if next_db.is_finite() {
                next_db.clamp(0.0, 1.0)
            } else {
                0.50
            };

            let card_changed = next_card_id != st.card_id;
            let prop_rev_changed = next_rev != st.last_prop_rev;
            st.card_id = next_card_id;
            st.eyedropper_prop = next_eye;

            st.refresh_pixels_if_needed(card_changed);
            if st.drag_mode == DragMode::None && (card_changed || prop_rev_changed) {
                st.zoom = next_zoom;
                st.pan_x = next_pan_x;
                st.pan_y = next_pan_y;
                st.last_prop_rev = next_rev;
            } else if prop_rev_changed {
                st.last_prop_rev = next_rev;
            }
            area_c.queue_draw();
        });
    }

    // Lightweight 30Hz revision poller for live canvas-linked reference updates; auto-stops on widget drop.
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
            if !st.card_id.is_empty()
                && native_bridge::current_ref_revision() != st.fetched_bridge_rev
                && st.refresh_pixels_if_needed(false)
            {
                area_c.queue_draw();
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    area
}
