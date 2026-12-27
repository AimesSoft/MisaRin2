// Co-located GTK 4 native professional HSV color wheel + inscribed SV square (`id: color_wheel`).
// Calls `misa_rin_core::native_bridge::dispatch_set_hsv` directly in-process at 120Hz.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, prelude::*};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    None,
    HueRing,
    SvSquare,
}

struct WheelGeometry {
    cx: f64,
    cy: f64,
    outer_r: f64,
    inner_r: f64,
    ring_w: f64,
    sv_left: f64,
    sv_top: f64,
    sv_side: f64,
}

impl WheelGeometry {
    fn compute(w: f64, h: f64) -> Self {
        let min_side = w.min(h);
        let diam = (min_side - 12.0).clamp(84.0, 168.0);
        let outer_r = diam * 0.5;
        let ring_w = (diam * (18.0 / 168.0)).clamp(12.0, 18.0);
        let inner_r = (outer_r - ring_w).max(24.0);
        let half_sv = ((inner_r - 5.0).max(16.0) * std::f64::consts::FRAC_1_SQRT_2).floor();
        let cx = w * 0.5;
        let cy = h * 0.5;
        Self {
            cx,
            cy,
            outer_r,
            inner_r,
            ring_w,
            sv_left: cx - half_sv,
            sv_top: cy - half_sv,
            sv_side: half_sv * 2.0,
        }
    }
}

fn hsv_to_rgb(h_deg: f64, s: f64, v: f64) -> (f64, f64, f64) {
    let h = h_deg.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (r1 + m, g1 + m, b1 + m)
}

struct ColorWheelState {
    hue: f64,
    saturation: f64,
    value: f64,
    is_dark: bool,
    bg_rgb: (f64, f64, f64),
    drag_target: DragTarget,
    drag_start_x: f64,
    drag_start_y: f64,
    ring_surface: Option<cairo::ImageSurface>,
    ring_size: i32,
    sv_surface: Option<cairo::ImageSurface>,
    sv_surface_side: i32,
    sv_surface_hue: f64,
}

impl ColorWheelState {
    fn new() -> Self {
        Self {
            hue: 346.0,
            saturation: 0.67,
            value: 0.91,
            is_dark: true,
            bg_rgb: (58.0 / 255.0, 58.0 / 255.0, 58.0 / 255.0),
            drag_target: DragTarget::None,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
            ring_surface: None,
            ring_size: 0,
            sv_surface: None,
            sv_surface_side: 0,
            sv_surface_hue: -999.0,
        }
    }

    fn ensure_ring_surface(&mut self, outer_r: f64, inner_r: f64) {
        let side = ((outer_r.ceil() as i32) + 2) * 2;
        if self.ring_surface.is_some() && self.ring_size == side {
            return;
        }
        let Ok(mut surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, side, side) else {
            return;
        };
        let stride = surf.stride() as usize;
        let center = side as f64 * 0.5;
        if let Ok(mut data) = surf.data() {
            for y in 0..(side as usize) {
                let dy = (y as f64 + 0.5) - center;
                for x in 0..(side as usize) {
                    let dx = (x as f64 + 0.5) - center;
                    let dist = dx.hypot(dy);
                    if dist < inner_r - 1.5 || dist > outer_r + 1.5 {
                        continue;
                    }
                    let outer_cov = (outer_r + 0.5 - dist).clamp(0.0, 1.0);
                    let inner_cov = (dist - (inner_r - 0.5)).clamp(0.0, 1.0);
                    let a = outer_cov * inner_cov;
                    if a <= 0.0 {
                        continue;
                    }
                    let deg = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                    let (r, g, b) = hsv_to_rgb(deg, 1.0, 1.0);
                    let off = y * stride + x * 4;
                    // Cairo ARgb32 little-endian premultiplied BGRA
                    data[off] = (b * a * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[off + 1] = (g * a * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[off + 2] = (r * a * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[off + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        surf.mark_dirty();
        self.ring_surface = Some(surf);
        self.ring_size = side;
    }

    fn ensure_sv_surface(&mut self, side_f: f64) {
        let side = (side_f.round() as i32).max(16);
        if self.sv_surface.is_some()
            && self.sv_surface_side == side
            && (self.sv_surface_hue - self.hue).abs() < 0.05
        {
            return;
        }
        let Ok(mut surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, side, side) else {
            return;
        };
        let stride = surf.stride() as usize;
        let (hr, hg, hb) = hsv_to_rgb(self.hue, 1.0, 1.0);
        let denom = (side - 1).max(1) as f64;
        if let Ok(mut data) = surf.data() {
            for y in 0..(side as usize) {
                let v = 1.0 - (y as f64 / denom);
                for x in 0..(side as usize) {
                    let s = x as f64 / denom;
                    let r = ((1.0 - s) + s * hr) * v;
                    let g = ((1.0 - s) + s * hg) * v;
                    let b = ((1.0 - s) + s * hb) * v;
                    let off = y * stride + x * 4;
                    data[off] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[off + 1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[off + 2] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[off + 3] = 255;
                }
            }
        }
        surf.mark_dirty();
        self.sv_surface = Some(surf);
        self.sv_surface_side = side;
        self.sv_surface_hue = self.hue;
    }

    fn begin_drag(&mut self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let g = WheelGeometry::compute(w, h);
        if x >= g.sv_left - 4.0
            && x <= g.sv_left + g.sv_side + 4.0
            && y >= g.sv_top - 4.0
            && y <= g.sv_top + g.sv_side + 4.0
        {
            self.drag_target = DragTarget::SvSquare;
            return self.update_drag(x, y, w, h);
        }
        let dist = (x - g.cx).hypot(y - g.cy);
        if dist >= g.inner_r - 6.0 && dist <= g.outer_r + 10.0 {
            self.drag_target = DragTarget::HueRing;
            return self.update_drag(x, y, w, h);
        }
        self.drag_target = DragTarget::None;
        false
    }

    fn update_drag(&mut self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let g = WheelGeometry::compute(w, h);
        match self.drag_target {
            DragTarget::HueRing => {
                self.hue = (y - g.cy).atan2(x - g.cx).to_degrees().rem_euclid(360.0);
                let _ = native_bridge::dispatch_set_hsv(self.hue, self.saturation, self.value);
                true
            }
            DragTarget::SvSquare => {
                self.saturation = ((x - g.sv_left) / g.sv_side.max(1.0)).clamp(0.0, 1.0);
                self.value = 1.0 - ((y - g.sv_top) / g.sv_side.max(1.0)).clamp(0.0, 1.0);
                let _ = native_bridge::dispatch_set_hsv(self.hue, self.saturation, self.value);
                true
            }
            DragTarget::None => false,
        }
    }

    fn draw_dual_cursor(cr: &cairo::Context, x: f64, y: f64, radius: f64, r: f64, g: f64, b: f64) {
        cr.arc(x, y, radius, 0.0, std::f64::consts::TAU);
        cr.set_source_rgb(r, g, b);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.05, 0.05, 0.07, 0.85);
        cr.set_line_width(3.2);
        let _ = cr.stroke_preserve();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
        cr.set_line_width(1.6);
        let _ = cr.stroke();
    }

    fn draw(&mut self, cr: &cairo::Context, width: i32, height: i32) {
        let w = width.max(1) as f64;
        let h = height.max(1) as f64;

        // 1. Live panel surface backdrop synchronized with runtime palette (`surface.raised`)
        let (br, bg, bb) = self.bg_rgb;
        cr.set_source_rgb(br, bg, bb);
        let _ = cr.paint();

        let g = WheelGeometry::compute(w, h);
        self.ensure_ring_surface(g.outer_r, g.inner_r);
        self.ensure_sv_surface(g.sv_side);

        // 2. Smooth 360° rainbow HSV Hue ring
        if let Some(ref surf) = self.ring_surface {
            let half = self.ring_size as f64 * 0.5;
            let _ = cr.set_source_surface(surf, g.cx - half, g.cy - half);
            let _ = cr.paint();
        }
        cr.set_line_width(1.0);
        cr.arc(g.cx, g.cy, g.outer_r, 0.0, std::f64::consts::TAU);
        cr.set_source_rgba(1.0, 1.0, 1.0, if self.is_dark { 0.08 } else { 0.14 });
        let _ = cr.stroke();
        cr.arc(g.cx, g.cy, g.inner_r, 0.0, std::f64::consts::TAU);
        cr.set_source_rgba(0.0, 0.0, 0.0, if self.is_dark { 0.45 } else { 0.18 });
        let _ = cr.stroke();

        // 3. Inscribed SV square
        if let Some(ref sv) = self.sv_surface {
            let _ = cr.save();
            cr.rectangle(g.sv_left, g.sv_top, g.sv_side, g.sv_side);
            cr.clip();
            let _ = cr.set_source_surface(sv, g.sv_left, g.sv_top);
            let _ = cr.paint();
            let _ = cr.restore();
        }
        cr.set_source_rgba(1.0, 1.0, 1.0, if self.is_dark { 0.16 } else { 0.24 });
        cr.set_line_width(1.0);
        cr.rectangle(
            g.sv_left + 0.5,
            g.sv_top + 0.5,
            g.sv_side - 1.0,
            g.sv_side - 1.0,
        );
        let _ = cr.stroke();

        // 4. Outer Hue Ring Cursor
        let hue_rad = self.hue.to_radians();
        let r_mid = (g.inner_r + g.outer_r) * 0.5;
        let hx = g.cx + hue_rad.cos() * r_mid;
        let hy = g.cy + hue_rad.sin() * r_mid;
        let (hr, hg, hb) = hsv_to_rgb(self.hue, 1.0, 1.0);
        Self::draw_dual_cursor(cr, hx, hy, (g.ring_w * 0.42).max(5.5), hr, hg, hb);

        // 5. Central SV Square Cursor
        let sx = g.sv_left + self.saturation * g.sv_side;
        let sy = g.sv_top + (1.0 - self.value) * g.sv_side;
        let (cr_c, cg_c, cb_c) = hsv_to_rgb(self.hue, self.saturation, self.value);
        Self::draw_dual_cursor(cr, sx, sy, 5.5, cr_c, cg_c, cb_c);
    }
}

pub fn build(props: Props, actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_content_width(180);
    area.set_content_height(184);

    let state = Rc::new(RefCell::new(ColorWheelState::new()));

    {
        let state = state.clone();
        area.set_draw_func(move |_da, cr, w, h| {
            state.borrow_mut().draw(cr, w, h);
        });
    }

    let drag = gtk::GestureDrag::new();
    drag.set_button(0);
    {
        let state = state.clone();
        let area_c = area.clone();
        let on_swap = actions.swap_colors.clone();
        drag.connect_drag_begin(move |g, sx, sy| {
            if g.current_button() == 3 {
                g.set_state(gtk::EventSequenceState::Claimed);
                on_swap();
                return;
            }
            let mut st = state.borrow_mut();
            st.drag_start_x = sx;
            st.drag_start_y = sy;
            if st.begin_drag(sx, sy, area_c.width() as f64, area_c.height() as f64) {
                g.set_state(gtk::EventSequenceState::Claimed);
                area_c.queue_draw();
            }
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_update(move |_, ox, oy| {
            let mut st = state.borrow_mut();
            let x = st.drag_start_x + ox;
            let y = st.drag_start_y + oy;
            if st.update_drag(x, y, area_c.width() as f64, area_c.height() as f64) {
                area_c.queue_draw();
            }
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        drag.connect_drag_end(move |_, _, _| {
            state.borrow_mut().drag_target = DragTarget::None;
            area_c.queue_draw();
        });
    }
    area.add_controller(drag);

    {
        let state = state.clone();
        let area_c = area.clone();
        bern_gtk::reactive::effect(move || {
            let mut st = state.borrow_mut();
            st.is_dark = theme.is_dark();
            let _ = (props.dark_brightness)();
            let raised = theme.role("surface.raised", area_c.upcast_ref());
            if raised.alpha() > 0.01 {
                st.bg_rgb = (
                    raised.red() as f64,
                    raised.green() as f64,
                    raised.blue() as f64,
                );
            } else if st.is_dark {
                let rv = ((misa_rin_core::native_bridge::dark_ruler_bg_rgb() & 0xFF) as f64 + 8.0)
                    .min(255.0)
                    / 255.0;
                st.bg_rgb = (rv, rv, rv);
            } else {
                st.bg_rgb = (244.0 / 255.0, 244.0 / 255.0, 246.0 / 255.0);
            }
            let h = (props.hue)();
            let s = (props.saturation)().clamp(0.0, 1.0);
            let v = (props.value)().clamp(0.0, 1.0);
            let _ = (props.primary_rgb)();
            let _ = (props.secondary_rgb)();
            if st.drag_target == DragTarget::None {
                st.hue = h;
                st.saturation = s;
                st.value = v;
            }
            area_c.queue_draw();
        });
    }

    area
}
