// Co-located GPUI native professional HSV color wheel + inscribed SV square (`id: color_wheel`).
// Renders high-DPI cached Straight-BGRA8 bitmaps via `bern_gpui::bgra_render_image`,
// tracks window-global mouse drags (never drops outside bounds), throttles HSV updates
// at 120Hz via `misa_rin_core::native_bridge::dispatch_set_hsv`, and swaps colors on right-click.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{self, prelude::*};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

const DISPATCH_INTERVAL: Duration = Duration::from_micros(8_333); // ~120Hz
const POST_DRAG_GUARD: Duration = Duration::from_millis(140);
const MAX_BITMAP_DIM: f64 = 1024.0;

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

fn rgba_f(r: f64, g: f64, b: f64, a: f64) -> gpui::Rgba {
    gpui::Rgba {
        r: r.clamp(0.0, 1.0) as f32,
        g: g.clamp(0.0, 1.0) as f32,
        b: b.clamp(0.0, 1.0) as f32,
        a: a.clamp(0.0, 1.0) as f32,
    }
}

struct ColorWheelState {
    hue: f64,
    saturation: f64,
    value: f64,
    last_prop_hsv: Option<(f64, f64, f64)>,

    drag_target: DragTarget,
    last_dispatch: Option<Instant>,
    pending_dispatch: bool,
    last_drag_end: Option<Instant>,

    ring_image: Option<Arc<gpui::RenderImage>>,
    ring_logical_side: i32,
    ring_phys_side: u32,
    ring_outer_bits: u64,
    ring_inner_bits: u64,

    sv_image: Option<Arc<gpui::RenderImage>>,
    sv_phys_side: u32,
    sv_hue: f64,
}

impl ColorWheelState {
    fn new() -> Self {
        Self {
            hue: 346.0,
            saturation: 0.67,
            value: 0.91,
            last_prop_hsv: None,
            drag_target: DragTarget::None,
            last_dispatch: None,
            pending_dispatch: false,
            last_drag_end: None,
            ring_image: None,
            ring_logical_side: 0,
            ring_phys_side: 0,
            ring_outer_bits: 0,
            ring_inner_bits: 0,
            sv_image: None,
            sv_phys_side: 0,
            sv_hue: -999.0,
        }
    }

    fn sync_external_props(&mut self, h: f64, s: f64, v: f64) {
        let h = if h.is_finite() { h.rem_euclid(360.0) } else { self.hue };
        let s = if s.is_finite() { s.clamp(0.0, 1.0) } else { self.saturation };
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { self.value };
        let props_changed = match self.last_prop_hsv {
            None => true,
            Some((ph, ps, pv)) => {
                (ph - h).abs() > 1e-4 || (ps - s).abs() > 1e-4 || (pv - v).abs() > 1e-4
            }
        };
        self.last_prop_hsv = Some((h, s, v));
        if self.drag_target != DragTarget::None {
            return;
        }
        let guard_active = self
            .last_drag_end
            .is_some_and(|t| t.elapsed() < POST_DRAG_GUARD);
        if props_changed || !guard_active {
            self.hue = h;
            self.saturation = s;
            self.value = v;
        }
    }

    fn ensure_ring_image(
        &mut self,
        window: &mut gpui::Window,
        outer_r: f64,
        inner_r: f64,
        scale: f64,
    ) -> Option<(Arc<gpui::RenderImage>, f64)> {
        let logical_side = ((outer_r.ceil() as i32) + 2) * 2;
        let phys_side = ((logical_side as f64) * scale)
            .round()
            .clamp(16.0, MAX_BITMAP_DIM) as u32;
        let outer_bits = (outer_r * 10.0).round() as u64;
        let inner_bits = (inner_r * 10.0).round() as u64;

        if let Some(ref img) = self.ring_image
            && self.ring_logical_side == logical_side
            && self.ring_phys_side == phys_side
            && self.ring_outer_bits == outer_bits
            && self.ring_inner_bits == inner_bits
        {
            return Some((Arc::clone(img), logical_side as f64));
        }

        let side_usize = phys_side as usize;
        let mut bgra = vec![0u8; side_usize.saturating_mul(side_usize).saturating_mul(4)];
        let center_px = phys_side as f64 * 0.5;
        let px_per_logical = phys_side as f64 / (logical_side as f64).max(1.0);
        let aa_width = (1.0 / px_per_logical).max(0.5);

        for y in 0..side_usize {
            let dy = ((y as f64 + 0.5) - center_px) / px_per_logical;
            let row_off = y * side_usize * 4;
            for x in 0..side_usize {
                let dx = ((x as f64 + 0.5) - center_px) / px_per_logical;
                let dist = dx.hypot(dy);
                if dist < inner_r - aa_width * 1.5 || dist > outer_r + aa_width * 1.5 {
                    continue;
                }
                let outer_cov = ((outer_r + aa_width * 0.5 - dist) / aa_width).clamp(0.0, 1.0);
                let inner_cov = ((dist - (inner_r - aa_width * 0.5)) / aa_width).clamp(0.0, 1.0);
                let a = outer_cov * inner_cov;
                if a <= 0.0 {
                    continue;
                }
                let deg = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                let (r, g, b) = hsv_to_rgb(deg, 1.0, 1.0);
                let off = row_off + x * 4;
                // Straight BGRA8
                bgra[off] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
                bgra[off + 1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
                bgra[off + 2] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
                bgra[off + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }

        let rendered = bern_gpui::bgra_render_image(phys_side, phys_side, bgra)?;
        if let Some(old) = self.ring_image.replace(Arc::clone(&rendered)) {
            let _ = window.drop_image(old);
        }
        self.ring_logical_side = logical_side;
        self.ring_phys_side = phys_side;
        self.ring_outer_bits = outer_bits;
        self.ring_inner_bits = inner_bits;
        Some((rendered, logical_side as f64))
    }

    fn ensure_sv_image(
        &mut self,
        window: &mut gpui::Window,
        side_logical: f64,
        scale: f64,
    ) -> Option<Arc<gpui::RenderImage>> {
        let phys_side = (side_logical * scale)
            .round()
            .clamp(16.0, MAX_BITMAP_DIM) as u32;
        if let Some(ref img) = self.sv_image
            && self.sv_phys_side == phys_side
            && (self.sv_hue - self.hue).abs() < 0.05
        {
            return Some(Arc::clone(img));
        }

        let side_usize = phys_side as usize;
        let mut bgra = vec![0u8; side_usize.saturating_mul(side_usize).saturating_mul(4)];
        let (hr, hg, hb) = hsv_to_rgb(self.hue, 1.0, 1.0);
        let denom = (phys_side - 1).max(1) as f64;

        for y in 0..side_usize {
            let v = 1.0 - (y as f64 / denom);
            let row_off = y * side_usize * 4;
            for x in 0..side_usize {
                let s = x as f64 / denom;
                let r = ((1.0 - s) + s * hr) * v;
                let g = ((1.0 - s) + s * hg) * v;
                let b = ((1.0 - s) + s * hb) * v;
                let off = row_off + x * 4;
                // Opaque Straight BGRA8 (A = 255)
                bgra[off] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
                bgra[off + 1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
                bgra[off + 2] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
                bgra[off + 3] = 255;
            }
        }

        let rendered = bern_gpui::bgra_render_image(phys_side, phys_side, bgra)?;
        if let Some(old) = self.sv_image.replace(Arc::clone(&rendered)) {
            let _ = window.drop_image(old);
        }
        self.sv_phys_side = phys_side;
        self.sv_hue = self.hue;
        Some(rendered)
    }

    fn begin_drag(&mut self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let g = WheelGeometry::compute(w, h);
        if x >= g.sv_left - 4.0
            && x <= g.sv_left + g.sv_side + 4.0
            && y >= g.sv_top - 4.0
            && y <= g.sv_top + g.sv_side + 4.0
        {
            self.drag_target = DragTarget::SvSquare;
            return self.update_hsv_from_local(x, y, w, h);
        }
        let dist = (x - g.cx).hypot(y - g.cy);
        if dist >= g.inner_r - 6.0 && dist <= g.outer_r + 10.0 {
            self.drag_target = DragTarget::HueRing;
            return self.update_hsv_from_local(x, y, w, h);
        }
        self.drag_target = DragTarget::None;
        false
    }

    fn update_hsv_from_local(&mut self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let g = WheelGeometry::compute(w, h);
        match self.drag_target {
            DragTarget::HueRing => {
                self.hue = (y - g.cy).atan2(x - g.cx).to_degrees().rem_euclid(360.0);
                true
            }
            DragTarget::SvSquare => {
                self.saturation = ((x - g.sv_left) / g.sv_side.max(1.0)).clamp(0.0, 1.0);
                self.value = 1.0 - ((y - g.sv_top) / g.sv_side.max(1.0)).clamp(0.0, 1.0);
                true
            }
            DragTarget::None => false,
        }
    }

    fn dispatch_throttled(&mut self, force: bool) {
        let due = force
            || self
                .last_dispatch
                .map_or(true, |t| t.elapsed() >= DISPATCH_INTERVAL);
        if due {
            let _ = native_bridge::dispatch_set_hsv(self.hue, self.saturation, self.value);
            self.last_dispatch = Some(Instant::now());
            self.pending_dispatch = false;
        } else {
            self.pending_dispatch = true;
        }
    }
}

thread_local! {
    static STATE: RefCell<ColorWheelState> = RefCell::new(ColorWheelState::new());
}

fn paint_dual_cursor(
    window: &mut gpui::Window,
    cx: f32,
    cy: f32,
    radius: f32,
    r: f64,
    g: f64,
    b: f64,
) {
    // 1. Center fill disc
    let fill_bounds = gpui::Bounds {
        origin: gpui::point(gpui::px(cx - radius), gpui::px(cy - radius)),
        size: gpui::size(gpui::px(radius * 2.0), gpui::px(radius * 2.0)),
    };
    window.paint_quad(
        gpui::fill(fill_bounds, rgba_f(r, g, b, 1.0)).corner_radii(gpui::px(radius)),
    );

    // 2. Dark outer ring stroke (width 3.2 centered at `radius`)
    let dark_r = radius + 1.6;
    let dark_bounds = gpui::Bounds {
        origin: gpui::point(gpui::px(cx - dark_r), gpui::px(cy - dark_r)),
        size: gpui::size(gpui::px(dark_r * 2.0), gpui::px(dark_r * 2.0)),
    };
    window.paint_quad(gpui::quad(
        dark_bounds,
        gpui::px(dark_r),
        gpui::transparent_black(),
        gpui::px(3.2),
        rgba_f(0.05, 0.05, 0.07, 0.85),
        gpui::BorderStyle::Solid,
    ));

    // 3. White inner ring stroke (width 1.6 centered at `radius`)
    let white_r = radius + 0.8;
    let white_bounds = gpui::Bounds {
        origin: gpui::point(gpui::px(cx - white_r), gpui::px(cy - white_r)),
        size: gpui::size(gpui::px(white_r * 2.0), gpui::px(white_r * 2.0)),
    };
    window.paint_quad(gpui::quad(
        white_bounds,
        gpui::px(white_r),
        gpui::transparent_black(),
        gpui::px(1.6),
        rgba_f(1.0, 1.0, 1.0, 0.98),
        gpui::BorderStyle::Solid,
    ));
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl gpui::IntoElement {
    let hue = props.hue;
    let saturation = props.saturation;
    let value = props.value;
    let _ = (props.primary_rgb, props.secondary_rgb, props.dark_brightness);
    let swap_colors = actions.swap_colors.clone();

    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            let w = f32::from(bounds.size.width).max(1.0) as f64;
            let h = f32::from(bounds.size.height).max(1.0) as f64;
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let scale = (window.scale_factor() as f64).clamp(1.0, 4.0);

            window.set_cursor_style(gpui::CursorStyle::PointingHand, &hitbox);

            // Transparent backdrop so the parent panel surface shows through seamlessly
            let g = WheelGeometry::compute(w, h);

            let (cur_hue, cur_sat, cur_val, ring_entry, sv_img, need_raf) = STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.sync_external_props(hue, saturation, value);
                if st.pending_dispatch {
                    st.dispatch_throttled(false);
                }
                let ring = st.ensure_ring_image(window, g.outer_r, g.inner_r, scale);
                let sv = st.ensure_sv_image(window, g.sv_side, scale);
                (
                    st.hue,
                    st.saturation,
                    st.value,
                    ring,
                    sv,
                    st.pending_dispatch,
                )
            });

            if need_raf {
                window.request_animation_frame();
            }

            // 2. Smooth 360° rainbow HSV Hue ring
            if let Some((ring_img, logical_side)) = ring_entry {
                let half = logical_side * 0.5;
                let ring_bounds = gpui::Bounds {
                    origin: gpui::point(
                        gpui::px(ox + (g.cx - half) as f32),
                        gpui::px(oy + (g.cy - half) as f32),
                    ),
                    size: gpui::size(
                        gpui::px(logical_side as f32),
                        gpui::px(logical_side as f32),
                    ),
                };
                let _ = window.paint_image(
                    ring_bounds,
                    ring_bounds,
                    Default::default(),
                    ring_img,
                    0,
                    false,
                );
            }

            // Subtle outer & inner ring borders
            let outer_b_r = (g.outer_r + 0.5) as f32;
            window.paint_quad(gpui::quad(
                gpui::Bounds {
                    origin: gpui::point(
                        gpui::px(ox + g.cx as f32 - outer_b_r),
                        gpui::px(oy + g.cy as f32 - outer_b_r),
                    ),
                    size: gpui::size(gpui::px(outer_b_r * 2.0), gpui::px(outer_b_r * 2.0)),
                },
                gpui::px(outer_b_r),
                gpui::transparent_black(),
                gpui::px(1.0),
                rgba_f(1.0, 1.0, 1.0, if theme.dark { 0.08 } else { 0.14 }),
                gpui::BorderStyle::Solid,
            ));

            let inner_b_r = (g.inner_r + 0.5) as f32;
            window.paint_quad(gpui::quad(
                gpui::Bounds {
                    origin: gpui::point(
                        gpui::px(ox + g.cx as f32 - inner_b_r),
                        gpui::px(oy + g.cy as f32 - inner_b_r),
                    ),
                    size: gpui::size(gpui::px(inner_b_r * 2.0), gpui::px(inner_b_r * 2.0)),
                },
                gpui::px(inner_b_r),
                gpui::transparent_black(),
                gpui::px(1.0),
                rgba_f(0.0, 0.0, 0.0, if theme.dark { 0.45 } else { 0.18 }),
                gpui::BorderStyle::Solid,
            ));

            // 3. Inscribed SV square
            let sv_bounds = gpui::Bounds {
                origin: gpui::point(
                    gpui::px(ox + g.sv_left as f32),
                    gpui::px(oy + g.sv_top as f32),
                ),
                size: gpui::size(gpui::px(g.sv_side as f32), gpui::px(g.sv_side as f32)),
            };
            if let Some(sv_img) = sv_img {
                let _ = window.paint_image(
                    sv_bounds,
                    sv_bounds,
                    Default::default(),
                    sv_img,
                    0,
                    false,
                );
            }
            window.paint_quad(gpui::quad(
                sv_bounds,
                gpui::px(0.0),
                gpui::transparent_black(),
                gpui::px(1.0),
                rgba_f(1.0, 1.0, 1.0, if theme.dark { 0.16 } else { 0.24 }),
                gpui::BorderStyle::Solid,
            ));

            // 4. Outer Hue Ring Cursor
            let hue_rad = cur_hue.to_radians();
            let r_mid = (g.inner_r + g.outer_r) * 0.5;
            let hx = ox + (g.cx + hue_rad.cos() * r_mid) as f32;
            let hy = oy + (g.cy + hue_rad.sin() * r_mid) as f32;
            let (hr, hg, hb) = hsv_to_rgb(cur_hue, 1.0, 1.0);
            paint_dual_cursor(
                window,
                hx,
                hy,
                ((g.ring_w * 0.42).max(5.5)) as f32,
                hr,
                hg,
                hb,
            );

            // 5. Central SV Square Cursor
            let sx = ox + (g.sv_left + cur_sat * g.sv_side) as f32;
            let sy = oy + (g.sv_top + (1.0 - cur_val) * g.sv_side) as f32;
            let (cr, cg, cb) = hsv_to_rgb(cur_hue, cur_sat, cur_val);
            paint_dual_cursor(window, sx, sy, 5.5, cr, cg, cb);

            // 6. Window-level mouse tracking (global drag never drops outside bounds)
            let swap_down = swap_colors.clone();
            let hb_down = hitbox.clone();
            window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble || !hb_down.is_hovered(window) {
                    return;
                }
                if ev.button == gpui::MouseButton::Right {
                    cx.stop_propagation();
                    (swap_down)();
                    return;
                }
                if ev.button != gpui::MouseButton::Left {
                    return;
                }
                let lx = f32::from(ev.position.x - bounds.origin.x) as f64;
                let ly = f32::from(ev.position.y - bounds.origin.y) as f64;
                let started = STATE.with(|cell| {
                    let mut st = cell.borrow_mut();
                    if st.begin_drag(lx, ly, w, h) {
                        st.dispatch_throttled(true);
                        true
                    } else {
                        false
                    }
                });
                if started {
                    cx.stop_propagation();
                    window.refresh();
                }
            });

            window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, window, _| {
                if phase != gpui::DispatchPhase::Capture {
                    return;
                }
                let updated = STATE.with(|cell| {
                    let mut st = cell.borrow_mut();
                    if st.drag_target == DragTarget::None {
                        return false;
                    }
                    if ev.pressed_button != Some(gpui::MouseButton::Left) {
                        if st.pending_dispatch {
                            st.dispatch_throttled(true);
                        }
                        st.drag_target = DragTarget::None;
                        st.last_drag_end = Some(Instant::now());
                        return true;
                    }
                    let lx = f32::from(ev.position.x - bounds.origin.x) as f64;
                    let ly = f32::from(ev.position.y - bounds.origin.y) as f64;
                    if st.update_hsv_from_local(lx, ly, w, h) {
                        st.dispatch_throttled(false);
                        true
                    } else {
                        false
                    }
                });
                if updated {
                    window.refresh();
                }
            });

            window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, window, _| {
                if phase != gpui::DispatchPhase::Capture || ev.button != gpui::MouseButton::Left {
                    return;
                }
                let finished = STATE.with(|cell| {
                    let mut st = cell.borrow_mut();
                    if st.drag_target == DragTarget::None {
                        return false;
                    }
                    let lx = f32::from(ev.position.x - bounds.origin.x) as f64;
                    let ly = f32::from(ev.position.y - bounds.origin.y) as f64;
                    let _ = st.update_hsv_from_local(lx, ly, w, h);
                    st.dispatch_throttled(true);
                    st.drag_target = DragTarget::None;
                    st.last_drag_end = Some(Instant::now());
                    true
                });
                if finished {
                    window.refresh();
                }
            });
        },
    )
    .size_full()
}
