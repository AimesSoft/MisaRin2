// Co-located GPUI native Reference Image Viewer (`id: reference_viewer`).
// Uses `misa_rin_core::native_bridge` directly in-process for cached RGBA fetch,
// cursor-anchored zoom/pan, nearest-neighbor compositing over an 8px checkerboard,
// and pixel-accurate eyedropper sampling with live 30Hz canvas synchronization.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{
    self, BorderStyle, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Edges,
    HitboxBehavior, IntoElement, ModifiersChangedEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Rgba, ScrollDelta, ScrollEvent, Styled,
    Window, canvas, div, fill, outline, point, px, quad, size, transparent_black,
};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const REF_MIN_ZOOM: f64 = 0.35;
const REF_MAX_ZOOM: f64 = 8.0;
const POLL_INTERVAL: Duration = Duration::from_millis(33);
const MAX_COMPOSITE_PIXELS: f64 = 1024.0 * 1024.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Pan,
    Eyedrop,
}

#[derive(Clone, Copy)]
struct DrawRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    eff_scale: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct RenderKey {
    bridge_rev: u64,
    src_w: u32,
    src_h: u32,
    is_dark: bool,
    vx0_bits: u64,
    vy0_bits: u64,
    vx1_bits: u64,
    vy1_bits: u64,
    out_w: u32,
    out_h: u32,
    dr_x_bits: u64,
    dr_y_bits: u64,
    eff_scale_bits: u64,
}

struct ReferenceViewerState {
    card_id: String,
    fetched_bridge_rev: u64,
    last_prop_rev: i64,
    src_w: u32,
    src_h: u32,
    src_rgba: Vec<u8>,
    cached_image: Option<Arc<gpui::RenderImage>>,
    cached_key: Option<RenderKey>,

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

    last_poll: Instant,
}

thread_local! {
    static STATES: RefCell<HashMap<String, Rc<RefCell<ReferenceViewerState>>>> =
        RefCell::new(HashMap::new());
}

fn state_for(card_id: &str) -> (Rc<RefCell<ReferenceViewerState>>, bool) {
    STATES.with(|map| {
        let mut map = map.borrow_mut();
        if let Some(existing) = map.get(card_id) {
            return (Rc::clone(existing), false);
        }
        let fresh = Rc::new(RefCell::new(ReferenceViewerState::new(card_id.to_string())));
        map.insert(card_id.to_string(), Rc::clone(&fresh));
        (fresh, true)
    })
}

fn rgba_f(r: f32, g: f32, b: f32, a: f32) -> Rgba {
    Rgba { r, g, b, a }
}

fn paint_ring(
    window: &mut Window,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke_w: f32,
    color: Rgba,
) {
    let outer_r = radius + stroke_w * 0.5;
    let d = outer_r * 2.0;
    window.paint_quad(quad(
        Bounds::new(point(px(cx - outer_r), px(cy - outer_r)), size(px(d), px(d))),
        Corners::all(px(outer_r)),
        transparent_black(),
        Edges::all(px(stroke_w)),
        color,
        BorderStyle::Solid,
    ));
}

impl ReferenceViewerState {
    fn new(card_id: String) -> Self {
        Self {
            card_id,
            fetched_bridge_rev: 0,
            last_prop_rev: -1,
            src_w: 0,
            src_h: 0,
            src_rgba: Vec::new(),
            cached_image: None,
            cached_key: None,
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
            last_poll: Instant::now() - POLL_INTERVAL,
        }
    }

    fn is_eyedropper_active(&self) -> bool {
        self.eyedropper_prop || self.alt_held
    }

    fn refresh_pixels_if_needed(&mut self, force: bool) -> bool {
        if self.card_id.is_empty() {
            if self.src_w != 0 || self.src_h != 0 || !self.src_rgba.is_empty() {
                self.src_w = 0;
                self.src_h = 0;
                self.src_rgba.clear();
                self.cached_key = None;
                self.fetched_bridge_rev = 0;
                return true;
            }
            return false;
        }
        let cur_rev = native_bridge::current_ref_revision();
        if !force && cur_rev == self.fetched_bridge_rev && !self.src_rgba.is_empty() {
            return false;
        }
        if let Some((w, h, rev, rgba)) = native_bridge::read_ref_rgba_vec(&self.card_id) {
            self.src_w = w;
            self.src_h = h;
            self.fetched_bridge_rev = rev;
            self.src_rgba = rgba;
            self.cached_key = None;
            true
        } else {
            self.src_w = 0;
            self.src_h = 0;
            self.src_rgba.clear();
            self.cached_key = None;
            self.fetched_bridge_rev = cur_rev;
            true
        }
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
        px_x: f64,
        px_y: f64,
        vw: f64,
        vh: f64,
        clamp_to_img: bool,
    ) -> Option<(f64, f64)> {
        let dr = self.compute_draw_rect(vw, vh)?;
        let u = (px_x - dr.x) / dr.w;
        let v = (px_y - dr.y) / dr.h;
        if !clamp_to_img && (!(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v)) {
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
        if !self.card_id.is_empty() {
            let _ = native_bridge::dispatch_ref_view_update(
                &self.card_id,
                self.zoom,
                self.pan_x,
                self.pan_y,
            );
        }
    }

    fn perform_eyedrop(
        &mut self,
        px_x: f64,
        px_y: f64,
        vw: f64,
        vh: f64,
        commit: bool,
        clamp_to_img: bool,
    ) -> bool {
        let Some((u, v)) = self.local_to_uv(px_x, px_y, vw, vh, clamp_to_img) else {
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

    /// Ensures `cached_image` holds an opaque Straight BGRA8 (A=255) nearest-neighbor
    /// composite of the visible portion of `src_rgba` over an 8px screen-space checkerboard.
    /// Drops any replaced GPU image via `window.drop_image(old)` to avoid VRAM leaks.
    fn ensure_composite_image(
        &mut self,
        dr: DrawRect,
        vw: f64,
        vh: f64,
        window: &mut Window,
    ) -> Option<(Bounds<Pixels>, Arc<gpui::RenderImage>)> {
        let vx0 = dr.x.max(0.0);
        let vy0 = dr.y.max(0.0);
        let vx1 = (dr.x + dr.w).min(vw);
        let vy1 = (dr.y + dr.h).min(vh);
        let vis_w = vx1 - vx0;
        let vis_h = vy1 - vy0;
        if vis_w < 0.5 || vis_h < 0.5 || self.src_w == 0 || self.src_h == 0 {
            if let Some(old) = self.cached_image.take() {
                let _ = window.drop_image(old);
            }
            self.cached_key = None;
            return None;
        }

        let dpr = (window.scale_factor() as f64).clamp(1.0, 2.0);
        let raw_pixels = (vis_w * dpr) * (vis_h * dpr);
        let out_scale = if raw_pixels > MAX_COMPOSITE_PIXELS {
            dpr * (MAX_COMPOSITE_PIXELS / raw_pixels).sqrt()
        } else {
            dpr
        };
        let out_w = (vis_w * out_scale).round().max(1.0) as u32;
        let out_h = (vis_h * out_scale).round().max(1.0) as u32;

        let key = RenderKey {
            bridge_rev: self.fetched_bridge_rev,
            src_w: self.src_w,
            src_h: self.src_h,
            is_dark: self.is_dark,
            vx0_bits: vx0.to_bits(),
            vy0_bits: vy0.to_bits(),
            vx1_bits: vx1.to_bits(),
            vy1_bits: vy1.to_bits(),
            out_w,
            out_h,
            dr_x_bits: dr.x.to_bits(),
            dr_y_bits: dr.y.to_bits(),
            eff_scale_bits: dr.eff_scale.to_bits(),
        };

        let vis_rect = Bounds::new(
            point(px(vx0 as f32), px(vy0 as f32)),
            size(px(vis_w as f32), px(vis_h as f32)),
        );

        if self.cached_key == Some(key) {
            if let Some(ref img) = self.cached_image {
                return Some((vis_rect, Arc::clone(img)));
            }
        }

        if let Some(old) = self.cached_image.take() {
            let _ = window.drop_image(old);
        }

        let sw = self.src_w as usize;
        let sh = self.src_h as usize;
        if self.src_rgba.len() < sw.saturating_mul(sh).saturating_mul(4) {
            self.cached_key = None;
            return None;
        }

        let ow = out_w as usize;
        let oh = out_h as usize;
        let step_x = vis_w / (ow as f64);
        let step_y = vis_h / (oh as f64);
        let inv_scale = 1.0 / dr.eff_scale;

        let mut sx_offsets = Vec::with_capacity(ow);
        let mut checker_cols = Vec::with_capacity(ow);
        for ox in 0..ow {
            let lx = vx0 + (ox as f64 + 0.5) * step_x;
            let sx = (((lx - dr.x) * inv_scale).floor() as isize)
                .clamp(0, sw.saturating_sub(1) as isize) as usize;
            sx_offsets.push(sx * 4);
            checker_cols.push(((lx / 8.0).floor() as i32) & 1);
        }

        let (c_a, c_b): (u32, u32) = if self.is_dark { (48, 38) } else { (216, 236) };
        let mut bgra = vec![0u8; ow * oh * 4];
        let src = self.src_rgba.as_slice();

        for oy in 0..oh {
            let ly = vy0 + (oy as f64 + 0.5) * step_y;
            let sy = (((ly - dr.y) * inv_scale).floor() as isize)
                .clamp(0, sh.saturating_sub(1) as isize) as usize;
            let src_row_off = sy * sw * 4;
            let dst_row_off = oy * ow * 4;
            let checker_row = ((ly / 8.0).floor() as i32) & 1;

            for ox in 0..ow {
                let s_off = src_row_off + sx_offsets[ox];
                let d_off = dst_row_off + ox * 4;
                let r = src[s_off];
                let g = src[s_off + 1];
                let b = src[s_off + 2];
                let a = src[s_off + 3];
                if a == 255 {
                    bgra[d_off] = b;
                    bgra[d_off + 1] = g;
                    bgra[d_off + 2] = r;
                    bgra[d_off + 3] = 255;
                } else {
                    let bg = if ((checker_row + checker_cols[ox]) & 1) == 0 {
                        c_a
                    } else {
                        c_b
                    };
                    if a == 0 {
                        let bg_u8 = bg as u8;
                        bgra[d_off] = bg_u8;
                        bgra[d_off + 1] = bg_u8;
                        bgra[d_off + 2] = bg_u8;
                        bgra[d_off + 3] = 255;
                    } else {
                        let au = a as u32;
                        let inv_a = 255 - au;
                        bgra[d_off] = ((b as u32 * au + bg * inv_a + 127) / 255) as u8;
                        bgra[d_off + 1] = ((g as u32 * au + bg * inv_a + 127) / 255) as u8;
                        bgra[d_off + 2] = ((r as u32 * au + bg * inv_a + 127) / 255) as u8;
                        bgra[d_off + 3] = 255;
                    }
                }
            }
        }

        let img = bern_gpui::bgra_render_image(out_w, out_h, bgra)?;
        self.cached_key = Some(key);
        self.cached_image = Some(Arc::clone(&img));
        Some((vis_rect, img))
    }
}

pub fn render(props: Props, _actions: Actions, theme: Theme) -> impl IntoElement {
    let (state, is_new) = state_for(&props.card_id);
    {
        let mut st = state.borrow_mut();
        st.is_dark = theme.dark;
        st.dark_brightness = if props.dark_brightness.is_finite() {
            props.dark_brightness.clamp(0.0, 1.0)
        } else {
            0.50
        };
        st.eyedropper_prop = props.eyedropper_active;

        let next_zoom = if props.zoom.is_finite() {
            props.zoom.clamp(REF_MIN_ZOOM, REF_MAX_ZOOM)
        } else {
            1.0
        };
        let next_pan_x = if props.pan_x.is_finite() {
            props.pan_x
        } else {
            0.0
        };
        let next_pan_y = if props.pan_y.is_finite() {
            props.pan_y
        } else {
            0.0
        };
        let prop_rev_changed = props.revision != st.last_prop_rev;
        let _ = (props.img_width, props.img_height);

        st.refresh_pixels_if_needed(is_new);
        if st.drag_mode == DragMode::None && (is_new || prop_rev_changed) {
            st.zoom = next_zoom;
            st.pan_x = next_pan_x;
            st.pan_y = next_pan_y;
            st.last_prop_rev = props.revision;
        } else if prop_rev_changed {
            st.last_prop_rev = props.revision;
        }
    }

    let state_paint = Rc::clone(&state);

    div().size_full().overflow_hidden().child(
        canvas(
            move |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _cx| {
                let vw = f32::from(bounds.size.width).max(1.0) as f64;
                let vh = f32::from(bounds.size.height).max(1.0) as f64;
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);

                // Sync Alt modifier and run throttled 33ms bridge revision check for live updates.
                {
                    let mut st = state_paint.borrow_mut();
                    st.alt_held = window.modifiers().alt;
                    if !st.card_id.is_empty() {
                        if st.last_poll.elapsed() >= POLL_INTERVAL {
                            st.last_poll = Instant::now();
                            if native_bridge::current_ref_revision() != st.fetched_bridge_rev {
                                st.refresh_pixels_if_needed(false);
                            }
                        }
                        window.request_animation_frame();
                    }
                }

                // Cursor feedback
                {
                    let st = state_paint.borrow();
                    let cursor = if st.is_eyedropper_active() {
                        CursorStyle::Crosshair
                    } else if st.drag_mode == DragMode::Pan {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    };
                    window.set_cursor_style(cursor, &hitbox);
                    if st.drag_mode != DragMode::None {
                        window.set_window_cursor_style(cursor);
                    }
                }

                // Paint surface strictly clipped to widget bounds
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let mut st = state_paint.borrow_mut();

                    let dark_bg =
                        ((20.0 + st.dark_brightness.clamp(0.0, 1.0) * 40.0) / 255.0) as f32;
                    let bg = if st.is_dark { dark_bg } else { 234.0 / 255.0 };
                    window.paint_quad(fill(bounds, rgba_f(bg, bg, bg, 1.0)));

                    if let Some(dr) = st.compute_draw_rect(vw, vh) {
                        if let Some((vis_local, img)) =
                            st.ensure_composite_image(dr, vw, vh, window)
                        {
                            let vis_bounds = Bounds::new(
                                point(
                                    px(ox + f32::from(vis_local.origin.x)),
                                    px(oy + f32::from(vis_local.origin.y)),
                                ),
                                vis_local.size,
                            );
                            let _ = window.paint_image(
                                vis_bounds,
                                vis_bounds,
                                Corners::default(),
                                img,
                                0,
                                false,
                            );
                        }

                        // 1px subtle image border
                        let border_bounds = Bounds::new(
                            point(px(ox + dr.x as f32), px(oy + dr.y as f32)),
                            size(px(dr.w.max(1.0) as f32), px(dr.h.max(1.0) as f32)),
                        );
                        window.paint_quad(outline(
                            border_bounds,
                            rgba_f(1.0, 1.0, 1.0, if st.is_dark { 0.10 } else { 0.18 }),
                            BorderStyle::Solid,
                        ));
                    } else if let Some(old) = st.cached_image.take() {
                        let _ = window.drop_image(old);
                        st.cached_key = None;
                    }

                    // Eyedropper crosshair & sampled color ring
                    if st.hover_active && st.is_eyedropper_active() && st.src_w > 0 && st.src_h > 0
                    {
                        let x = ox + st.hover_x as f32;
                        let y = oy + st.hover_y as f32;
                        let arm: f32 = 9.0;

                        if let Some((u, v)) = st.local_to_uv(
                            st.hover_x,
                            st.hover_y,
                            vw,
                            vh,
                            st.drag_mode == DragMode::Eyedrop,
                        ) {
                            let col =
                                if st.drag_mode == DragMode::Eyedrop && st.has_sampled_color {
                                    st.sampled_argb
                                } else {
                                    st.sample_local_argb(u, v)
                                };
                            if col != 0 {
                                let rf = ((col >> 16) & 0xFF) as f32 / 255.0;
                                let gf = ((col >> 8) & 0xFF) as f32 / 255.0;
                                let bf = (col & 0xFF) as f32 / 255.0;
                                paint_ring(window, x, y, 17.0, 8.0, rgba_f(0.04, 0.04, 0.06, 0.88));
                                paint_ring(window, x, y, 17.0, 5.0, rgba_f(rf, gf, bf, 1.0));
                                paint_ring(window, x, y, 14.5, 1.2, rgba_f(1.0, 1.0, 1.0, 0.92));
                            }
                        }

                        // Crosshair dark halo
                        let dark_halo = rgba_f(0.04, 0.04, 0.06, 0.88);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(x - arm), px(y - 1.5)),
                                size(px(arm * 2.0), px(3.0)),
                            ),
                            dark_halo,
                        ));
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(x - 1.5), px(y - arm)),
                                size(px(3.0), px(arm * 2.0)),
                            ),
                            dark_halo,
                        ));

                        // Crosshair inner white stroke
                        let white_line = rgba_f(1.0, 1.0, 1.0, 0.96);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(x - arm), px(y - 0.6)),
                                size(px(arm * 2.0), px(1.2)),
                            ),
                            white_line,
                        ));
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(x - 0.6), px(y - arm)),
                                size(px(1.2), px(arm * 2.0)),
                            ),
                            white_line,
                        ));
                    }
                });

                // Track Alt key changes for eyedropper mode preview
                {
                    let state_mod = Rc::clone(&state_paint);
                    window.on_modifiers_changed(move |event: &ModifiersChangedEvent, window, _| {
                        let mut st = state_mod.borrow_mut();
                        if st.alt_held != event.modifiers.alt {
                            st.alt_held = event.modifiers.alt;
                            window.refresh();
                        }
                    });
                }

                // Left mouse down: begin pan or eyedropper sampling
                {
                    let state_down = Rc::clone(&state_paint);
                    let hb = hitbox.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.button != MouseButton::Left
                            || !hb.is_hovered(window)
                        {
                            return;
                        }
                        let sx = (f32::from(event.position.x) - ox) as f64;
                        let sy = (f32::from(event.position.y) - oy) as f64;
                        let mut st = state_down.borrow_mut();
                        st.alt_held = event.modifiers.alt;
                        st.hover_active = true;
                        st.hover_x = sx;
                        st.hover_y = sy;
                        st.drag_start_x = sx;
                        st.drag_start_y = sy;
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
                        drop(st);
                        cx.stop_propagation();
                        window.refresh();
                    });
                }

                // Global mouse move: pan/eyedrop drag + hover tracking
                {
                    let state_move = Rc::clone(&state_paint);
                    let hb = hitbox.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let x = (f32::from(event.position.x) - ox) as f64;
                        let y = (f32::from(event.position.y) - oy) as f64;
                        let mut st = state_move.borrow_mut();
                        let prev_alt = st.alt_held;
                        st.alt_held = event.modifiers.alt;

                        match st.drag_mode {
                            DragMode::Eyedrop => {
                                st.hover_active = true;
                                st.hover_x = x;
                                st.hover_y = y;
                                st.perform_eyedrop(x, y, vw, vh, false, true);
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                            }
                            DragMode::Pan => {
                                st.hover_active = true;
                                st.hover_x = x;
                                st.hover_y = y;
                                if !st.is_eyedropper_active() {
                                    let dx = x - st.drag_start_x;
                                    let dy = y - st.drag_start_y;
                                    st.pan_x = st.drag_origin_pan_x + dx;
                                    st.pan_y = st.drag_origin_pan_y + dy;
                                    st.sync_view_to_bridge();
                                }
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                            }
                            DragMode::None => {
                                if hb.is_hovered(window) {
                                    st.hover_active = true;
                                    st.hover_x = x;
                                    st.hover_y = y;
                                    let needs_redraw =
                                        st.is_eyedropper_active() || prev_alt != st.alt_held;
                                    drop(st);
                                    if needs_redraw {
                                        window.refresh();
                                    }
                                } else if st.hover_active || prev_alt != st.alt_held {
                                    st.hover_active = false;
                                    drop(st);
                                    window.refresh();
                                }
                            }
                        }
                    });
                }

                // Global left mouse up: commit eyedropper or finish pan
                {
                    let state_up = Rc::clone(&state_paint);
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                            return;
                        }
                        let mut st = state_up.borrow_mut();
                        if st.drag_mode == DragMode::None {
                            return;
                        }
                        let x = (f32::from(event.position.x) - ox) as f64;
                        let y = (f32::from(event.position.y) - oy) as f64;
                        st.hover_x = x;
                        st.hover_y = y;
                        if st.drag_mode == DragMode::Eyedrop {
                            st.perform_eyedrop(x, y, vw, vh, true, true);
                        } else if st.drag_mode == DragMode::Pan {
                            st.sync_view_to_bridge();
                        }
                        st.drag_mode = DragMode::None;
                        drop(st);
                        cx.stop_propagation();
                        window.refresh();
                    });
                }

                // Cursor-anchored scroll wheel zoom
                {
                    let state_scroll = Rc::clone(&state_paint);
                    let hb = hitbox.clone();
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || !hb.should_handle_scroll(window) {
                            return;
                        }
                        let mut st = state_scroll.borrow_mut();
                        st.alt_held = event.modifiers.alt;
                        if st.is_eyedropper_active() {
                            drop(st);
                            cx.stop_propagation();
                            return;
                        }
                        let mx = (f32::from(event.position.x) - ox) as f64;
                        let my = (f32::from(event.position.y) - oy) as f64;
                        let scroll_y = match event.delta {
                            ScrollDelta::Lines(delta) => delta.y as f64,
                            ScrollDelta::Pixels(delta) => f32::from(delta.y) as f64 / 24.0,
                        };
                        if scroll_y.is_finite() && scroll_y.abs() > 1e-6 {
                            let factor = 1.12_f64.powf(scroll_y.clamp(-6.0, 6.0));
                            if st.zoom_at(mx, my, factor, vw, vh) {
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                                return;
                            }
                        }
                        drop(st);
                        cx.stop_propagation();
                    });
                }
            },
        )
        .size_full(),
    )
}
