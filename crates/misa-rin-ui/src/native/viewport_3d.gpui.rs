// Co-located GPUI native interactive 3D Viewport (`id: viewport_3d`).
// Reads premultiplied BGRA frames directly via `misa_rin_core::native_bridge`
// (`read_viewport3d_frame`), composites them onto an opaque checkerboard BGRA8
// `RenderImage`, and dispatches orbit / zoom / reset / resize gestures in-process.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{
    self, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, FontWeight, HitboxBehavior,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Rgba,
    ScrollDelta, ScrollEvent, Styled, Window, canvas, div, fill, point, px, size,
};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const ORBIT_YAW_DEG_PER_PX: f64 = 0.6;
const ORBIT_PITCH_DEG_PER_PX: f64 = 0.5;
const POLL_INTERVAL: Duration = Duration::from_millis(33);
const DOUBLE_CLICK_DURATION: Duration = Duration::from_millis(320);
const DOUBLE_CLICK_MAX_DIST: f64 = 12.0;

// Matches `RenderViewMode::SixView` 2x3 cell order in `bedrock_renderer.rs`:
// col = idx % 2, row = idx / 2 -> (0,0) 正面, (1,0) 底面, (0,1) 背面, (1,1) 左侧, (0,2) 顶面, (1,2) 右侧
const SIX_VIEW_LABELS: [&str; 6] = ["正面", "底面", "背面", "左侧", "顶面", "右侧"];

struct Viewport3dState {
    viewport_id: String,
    fetched_rev: u64,
    last_prop_rev: i64,
    six_view: bool,
    is_dark: bool,
    frame_w: u32,
    frame_h: u32,
    cached_image: Option<Arc<gpui::RenderImage>>,
    cached_is_dark: bool,
    cached_tile_px: usize,

    dragging: bool,
    panning: bool,
    rolling: bool,
    pan_button: Option<MouseButton>,
    last_drag_x: f64,
    last_drag_y: f64,
    last_roll_angle: f64,
    pointer_captured: bool,
    last_ptr_u: f64,
    last_ptr_v: f64,
    last_click_time: Option<Instant>,
    last_click_pos: (f64, f64),

    last_reported_w: u32,
    last_reported_h: u32,
    last_poll: Instant,
}

thread_local! {
    static STATES: RefCell<HashMap<String, Rc<RefCell<Viewport3dState>>>> =
        RefCell::new(HashMap::new());
}

fn state_for(viewport_id: &str) -> (Rc<RefCell<Viewport3dState>>, bool) {
    STATES.with(|map| {
        let mut map = map.borrow_mut();
        if let Some(existing) = map.get(viewport_id) {
            return (Rc::clone(existing), false);
        }
        let fresh = Rc::new(RefCell::new(Viewport3dState::new(viewport_id.to_string())));
        map.insert(viewport_id.to_string(), Rc::clone(&fresh));
        (fresh, true)
    })
}

fn rgba_f(r: f32, g: f32, b: f32, a: f32) -> Rgba {
    Rgba { r, g, b, a }
}

impl Viewport3dState {
    fn new(viewport_id: String) -> Self {
        Self {
            viewport_id,
            fetched_rev: 0,
            last_prop_rev: -1,
            six_view: false,
            is_dark: true,
            frame_w: 0,
            frame_h: 0,
            cached_image: None,
            cached_is_dark: true,
            cached_tile_px: 8,
            dragging: false,
            panning: false,
            rolling: false,
            pan_button: None,
            last_drag_x: 0.0,
            last_drag_y: 0.0,
            last_roll_angle: 0.0,
            pointer_captured: false,
            last_ptr_u: 0.5,
            last_ptr_v: 0.5,
            last_click_time: None,
            last_click_pos: (0.0, 0.0),
            last_reported_w: 0,
            last_reported_h: 0,
            last_poll: Instant::now() - POLL_INTERVAL,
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

    fn report_resize_if_needed(&mut self, width: i32, height: i32, scale_factor: f32, force: bool) {
        if self.viewport_id.is_empty() || width <= 0 || height <= 0 {
            return;
        }
        let sf = scale_factor.round().clamp(1.0, 3.0) as u32;
        let pw = (width as u32).saturating_mul(sf).clamp(64, 1600);
        let ph = (height as u32).saturating_mul(sf).clamp(64, 1600);
        if !force && self.last_reported_w == pw && self.last_reported_h == ph {
            return;
        }
        self.last_reported_w = pw;
        self.last_reported_h = ph;
        let _ = native_bridge::dispatch_viewport3d_resize(&self.viewport_id, pw, ph);
    }

    /// Reads the latest `Viewport3dFrame` and composites its `bgra_premul` pixels onto
    /// an 8px-logical checkerboard to produce an opaque Straight BGRA8 (A=255) `RenderImage`.
    /// Drops any replaced GPU image via `window.drop_image(old)`.
    fn refresh_frame_if_needed(
        &mut self,
        force: bool,
        tile_px: usize,
        window: &mut Window,
    ) -> bool {
        if self.viewport_id.is_empty() {
            if self.cached_image.is_some() || self.fetched_rev != 0 {
                if let Some(old) = self.cached_image.take() {
                    let _ = window.drop_image(old);
                }
                self.frame_w = 0;
                self.frame_h = 0;
                self.fetched_rev = 0;
                return true;
            }
            return false;
        }

        let cur_rev = native_bridge::viewport3d_revision(&self.viewport_id);
        let theme_or_tile_changed =
            self.is_dark != self.cached_is_dark || tile_px != self.cached_tile_px;
        if !force
            && !theme_or_tile_changed
            && cur_rev == self.fetched_rev
            && (cur_rev == 0 || self.cached_image.is_some())
        {
            return false;
        }

        if let Some(old) = self.cached_image.take() {
            let _ = window.drop_image(old);
        }

        let Some(frame) = native_bridge::read_viewport3d_frame(&self.viewport_id) else {
            self.frame_w = 0;
            self.frame_h = 0;
            self.fetched_rev = 0;
            self.cached_is_dark = self.is_dark;
            self.cached_tile_px = tile_px;
            return true;
        };
        if frame.width == 0 || frame.height == 0 {
            self.frame_w = 0;
            self.frame_h = 0;
            self.fetched_rev = frame.revision;
            self.cached_is_dark = self.is_dark;
            self.cached_tile_px = tile_px;
            return true;
        }

        let w = frame.width as usize;
        let h = frame.height as usize;
        let expected = w.saturating_mul(h).saturating_mul(4);
        if frame.bgra_premul.len() < expected {
            return false;
        }

        let (c_a, c_b): (u32, u32) = if self.is_dark { (42, 34) } else { (218, 236) };
        let tile = tile_px.max(1);
        let src = frame.bgra_premul.as_slice();
        let mut out = vec![0u8; expected];

        for y in 0..h {
            let row_parity = (y / tile) & 1;
            let row_off = y * w * 4;
            for x in 0..w {
                let off = row_off + x * 4;
                let a = src[off + 3];
                if a == 255 {
                    out[off] = src[off];
                    out[off + 1] = src[off + 1];
                    out[off + 2] = src[off + 2];
                    out[off + 3] = 255;
                } else {
                    let bg = if ((row_parity + ((x / tile) & 1)) & 1) == 0 {
                        c_a
                    } else {
                        c_b
                    };
                    if a == 0 {
                        let bg_u8 = bg as u8;
                        out[off] = bg_u8;
                        out[off + 1] = bg_u8;
                        out[off + 2] = bg_u8;
                        out[off + 3] = 255;
                    } else {
                        let inv_a = 255 - (a as u32);
                        let bg_term = (bg * inv_a + 127) / 255;
                        out[off] = (src[off] as u32 + bg_term).min(255) as u8;
                        out[off + 1] = (src[off + 1] as u32 + bg_term).min(255) as u8;
                        out[off + 2] = (src[off + 2] as u32 + bg_term).min(255) as u8;
                        out[off + 3] = 255;
                    }
                }
            }
        }

        self.frame_w = frame.width;
        self.frame_h = frame.height;
        self.fetched_rev = frame.revision;
        self.cached_is_dark = self.is_dark;
        self.cached_tile_px = tile_px;
        self.cached_image = bern_gpui::bgra_render_image(frame.width, frame.height, out);
        true
    }
}

fn gpui_modifiers_mask(m: &gpui::Modifiers) -> u32 {
    let mut mask = 0u32;
    if m.shift {
        mask |= 1;
    }
    if m.control {
        mask |= 2;
    }
    if m.alt {
        mask |= 4;
    }
    if m.platform {
        mask |= 8;
    }
    mask
}

fn six_view_overlay() -> impl IntoElement {
    let badge_bg = rgba_f(16.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0, 0.66);
    let badge_fg = rgba_f(245.0 / 255.0, 247.0 / 255.0, 252.0 / 255.0, 0.94);

    let mut grid = div().absolute().inset_0().flex().flex_col();
    for row in 0..3 {
        let mut row_el = div().flex_1().flex().flex_row().min_h(px(0.0));
        for col in 0..2 {
            let label = SIX_VIEW_LABELS[row * 2 + col];
            row_el = row_el.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_start()
                    .justify_start()
                    .child(
                        div()
                            .mt(px(6.0))
                            .ml(px(6.0))
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(badge_bg)
                            .text_color(badge_fg)
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .whitespace_nowrap()
                            .child(label),
                    ),
            );
        }
        grid = grid.child(row_el);
    }
    grid
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl IntoElement {
    let (state, is_new) = state_for(&props.viewport_id);
    let force_sync = {
        let mut st = state.borrow_mut();
        st.is_dark = theme.dark;
        let prop_rev_changed = props.revision != st.last_prop_rev;
        st.last_prop_rev = props.revision;
        st.six_view = props.six_view;
        is_new || prop_rev_changed
    };

    let state_paint = Rc::clone(&state);
    let on_reset = Rc::clone(&actions.reset_camera);
    let show_six_view = props.six_view;

    let mut root = div().relative().size_full().overflow_hidden().child(
        canvas(
            move |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _cx| {
                let w_i32 = f32::from(bounds.size.width).round() as i32;
                let h_i32 = f32::from(bounds.size.height).round() as i32;
                let vw = f32::from(bounds.size.width).max(1.0) as f64;
                let vh = f32::from(bounds.size.height).max(1.0) as f64;
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let sf = window.scale_factor();
                let tile_px = (8.0 * sf.round().clamp(1.0, 3.0)) as usize;

                // Report resize, refresh frame, and schedule throttled async-render polling
                {
                    let mut st = state_paint.borrow_mut();
                    st.report_resize_if_needed(w_i32, h_i32, sf, is_new);
                    let mut should_refresh = force_sync;
                    if !st.viewport_id.is_empty() {
                        if st.last_poll.elapsed() >= POLL_INTERVAL {
                            st.last_poll = Instant::now();
                            if native_bridge::viewport3d_revision(&st.viewport_id) != st.fetched_rev
                            {
                                should_refresh = true;
                            }
                        }
                        window.request_animation_frame();
                    }
                    let _ = st.refresh_frame_if_needed(should_refresh, tile_px, window);
                }

                // Cursor style
                {
                    let st = state_paint.borrow();
                    let cursor = if st.six_view {
                        CursorStyle::Arrow
                    } else if st.dragging || st.panning || st.rolling || st.pointer_captured {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    };
                    window.set_cursor_style(cursor, &hitbox);
                    if (st.dragging || st.panning || st.rolling || st.pointer_captured)
                        && !st.six_view
                    {
                        window.set_window_cursor_style(CursorStyle::ClosedHand);
                    }
                }

                // Paint backdrop + fitted opaque 3D RenderImage clipped to bounds
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let st = state_paint.borrow();
                    let bg = if st.is_dark {
                        rgba_f(28.0 / 255.0, 29.0 / 255.0, 34.0 / 255.0, 1.0)
                    } else {
                        rgba_f(232.0 / 255.0, 234.0 / 255.0, 238.0 / 255.0, 1.0)
                    };
                    window.paint_quad(fill(bounds, bg));

                    if let Some(ref img) = st.cached_image {
                        if st.frame_w > 0 && st.frame_h > 0 {
                            let fw = st.frame_w as f64;
                            let fh = st.frame_h as f64;
                            let scale = (vw / fw).min(vh / fh);
                            let dw = fw * scale;
                            let dh = fh * scale;
                            let dx = (vw - dw) * 0.5;
                            let dy = (vh - dh) * 0.5;
                            let draw_bounds = Bounds::new(
                                point(px(ox + dx as f32), px(oy + dy as f32)),
                                size(px(dw as f32), px(dh as f32)),
                            );
                            let _ = window.paint_image(
                                draw_bounds,
                                draw_bounds,
                                Corners::default(),
                                Arc::clone(img),
                                0,
                                false,
                            );
                        }
                    }
                });

                // Left mouse down: pointer picking first, fallback to double-click reset / orbit drag
                {
                    let state_down = Rc::clone(&state_paint);
                    let hb = hitbox.clone();
                    let on_reset_cb = Rc::clone(&on_reset);
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
                            return;
                        }
                        let is_roll_trigger =
                            event.button == MouseButton::Left && event.modifiers.alt;
                        let is_pan_trigger =
                            matches!(event.button, MouseButton::Right | MouseButton::Middle)
                                || (event.button == MouseButton::Left && event.modifiers.shift);
                        if !is_roll_trigger && !is_pan_trigger && event.button != MouseButton::Left
                        {
                            return;
                        }
                        let x = (f32::from(event.position.x) - ox) as f64;
                        let y = (f32::from(event.position.y) - oy) as f64;
                        let mods = gpui_modifiers_mask(&event.modifiers);

                        if is_roll_trigger {
                            let mut st = state_down.borrow_mut();
                            if !st.six_view && !st.viewport_id.is_empty() {
                                st.pointer_captured = false;
                                st.dragging = false;
                                st.panning = false;
                                st.rolling = true;
                                st.last_roll_angle = (y - vh * 0.5).atan2(x - vw * 0.5);
                                st.last_click_time = None;
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                            }
                            return;
                        }
                        if is_pan_trigger {
                            let mut st = state_down.borrow_mut();
                            if !st.six_view && !st.viewport_id.is_empty() {
                                st.pointer_captured = false;
                                st.dragging = false;
                                st.panning = true;
                                st.pan_button = Some(event.button);
                                st.last_drag_x = x;
                                st.last_drag_y = y;
                                st.last_click_time = None;
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                            }
                            return;
                        }

                        let (vp_id, six_view, uv) = {
                            let st = state_down.borrow();
                            (
                                st.viewport_id.clone(),
                                st.six_view,
                                st.compute_normalized_uv(x, y, vw, vh),
                            )
                        };

                        if !six_view && !vp_id.is_empty() {
                            if native_bridge::dispatch_viewport3d_pointer(
                                &vp_id, 0, uv.0, uv.1, 0, mods,
                            ) {
                                let mut st = state_down.borrow_mut();
                                st.pointer_captured = true;
                                st.dragging = false;
                                st.last_click_time = None;
                                st.last_ptr_u = uv.0;
                                st.last_ptr_v = uv.1;
                                let _ = st.refresh_frame_if_needed(false, tile_px, window);
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                                return;
                            }
                        }

                        let now = Instant::now();

                        let (is_double, vp_id, six_view) = {
                            let mut st = state_down.borrow_mut();
                            st.pointer_captured = false;
                            let manual_double = st
                                .last_click_time
                                .is_some_and(|t| now.duration_since(t) <= DOUBLE_CLICK_DURATION)
                                && (x - st.last_click_pos.0).hypot(y - st.last_click_pos.1)
                                    <= DOUBLE_CLICK_MAX_DIST;
                            let dbl = event.click_count >= 2 || manual_double;
                            if dbl {
                                st.last_click_time = None;
                                st.dragging = false;
                            } else {
                                st.last_click_time = Some(now);
                                st.last_click_pos = (x, y);
                                if !st.six_view {
                                    st.dragging = true;
                                    st.last_drag_x = x;
                                    st.last_drag_y = y;
                                }
                            }
                            (dbl, st.viewport_id.clone(), st.six_view)
                        };

                        if is_double && !six_view {
                            if !vp_id.is_empty() {
                                let _ = native_bridge::dispatch_viewport3d_reset(&vp_id);
                            }
                            (on_reset_cb)();
                            let _ = state_down
                                .borrow_mut()
                                .refresh_frame_if_needed(false, tile_px, window);
                        }
                        cx.stop_propagation();
                        window.refresh();
                    });
                }

                // Global mouse move: captured pointer drag or orbit drag when `!six_view`
                {
                    let state_move = Rc::clone(&state_paint);
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let x = (f32::from(event.position.x) - ox) as f64;
                        let y = (f32::from(event.position.y) - oy) as f64;

                        let captured_info = {
                            let mut st = state_move.borrow_mut();
                            if st.pointer_captured {
                                let uv = st.compute_normalized_uv(x, y, vw, vh);
                                st.last_ptr_u = uv.0;
                                st.last_ptr_v = uv.1;
                                Some((st.viewport_id.clone(), uv))
                            } else {
                                None
                            }
                        };
                        if let Some((vp_id, uv)) = captured_info {
                            let mods = gpui_modifiers_mask(&event.modifiers);
                            if !vp_id.is_empty()
                                && native_bridge::dispatch_viewport3d_pointer(
                                    &vp_id, 1, uv.0, uv.1, 0, mods,
                                )
                            {
                                let _ = state_move
                                    .borrow_mut()
                                    .refresh_frame_if_needed(false, tile_px, window);
                            }
                            cx.stop_propagation();
                            window.refresh();
                            return;
                        }

                        let mut st = state_move.borrow_mut();
                        if st.rolling {
                            let angle = (y - vh * 0.5).atan2(x - vw * 0.5);
                            let mut d = angle - st.last_roll_angle;
                            while d > std::f64::consts::PI {
                                d -= std::f64::consts::TAU;
                            }
                            while d < -std::f64::consts::PI {
                                d += std::f64::consts::TAU;
                            }
                            st.last_roll_angle = angle;
                            if !st.six_view && !st.viewport_id.is_empty() && d.abs() > 1e-5 {
                                let _ = native_bridge::dispatch_viewport3d_roll(
                                    &st.viewport_id,
                                    d.to_degrees(),
                                );
                                let _ = st.refresh_frame_if_needed(false, tile_px, window);
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                            }
                            return;
                        }
                        if st.panning {
                            let dx = x - st.last_drag_x;
                            let dy = y - st.last_drag_y;
                            st.last_drag_x = x;
                            st.last_drag_y = y;
                            if !st.six_view
                                && !st.viewport_id.is_empty()
                                && (dx.abs() > 1e-6 || dy.abs() > 1e-6)
                            {
                                let (dw, dh) = st.compute_draw_size(vw, vh);
                                let _ = native_bridge::dispatch_viewport3d_pan(
                                    &st.viewport_id,
                                    dx / dw,
                                    dy / dh,
                                );
                                let _ = st.refresh_frame_if_needed(false, tile_px, window);
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                            }
                            return;
                        }
                        if !st.dragging {
                            return;
                        }
                        let dx = x - st.last_drag_x;
                        let dy = y - st.last_drag_y;
                        st.last_drag_x = x;
                        st.last_drag_y = y;
                        if !st.six_view
                            && !st.viewport_id.is_empty()
                            && (dx.abs() > 1e-6 || dy.abs() > 1e-6)
                        {
                            let _ = native_bridge::dispatch_viewport3d_orbit(
                                &st.viewport_id,
                                dx * ORBIT_YAW_DEG_PER_PX,
                                dy * ORBIT_PITCH_DEG_PER_PX,
                            );
                            let _ = st.refresh_frame_if_needed(false, tile_px, window);
                            drop(st);
                            cx.stop_propagation();
                            window.refresh();
                        }
                    });
                }

                // Global mouse up: end pan drag, captured pointer drag, or orbit drag
                {
                    let state_up = Rc::clone(&state_paint);
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        {
                            let mut st = state_up.borrow_mut();
                            if st.rolling && event.button == MouseButton::Left {
                                st.rolling = false;
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                                return;
                            }
                            if st.panning && st.pan_button == Some(event.button) {
                                st.panning = false;
                                st.pan_button = None;
                                drop(st);
                                cx.stop_propagation();
                                window.refresh();
                                return;
                            }
                        }
                        if event.button != MouseButton::Left {
                            return;
                        }
                        let x = (f32::from(event.position.x) - ox) as f64;
                        let y = (f32::from(event.position.y) - oy) as f64;

                        let captured_info = {
                            let mut st = state_up.borrow_mut();
                            if st.pointer_captured {
                                st.pointer_captured = false;
                                let uv = st.compute_normalized_uv(x, y, vw, vh);
                                st.last_ptr_u = uv.0;
                                st.last_ptr_v = uv.1;
                                Some((st.viewport_id.clone(), uv))
                            } else {
                                None
                            }
                        };
                        if let Some((vp_id, uv)) = captured_info {
                            let mods = gpui_modifiers_mask(&event.modifiers);
                            if !vp_id.is_empty()
                                && native_bridge::dispatch_viewport3d_pointer(
                                    &vp_id, 2, uv.0, uv.1, 0, mods,
                                )
                            {
                                let _ = state_up
                                    .borrow_mut()
                                    .refresh_frame_if_needed(false, tile_px, window);
                            }
                            cx.stop_propagation();
                            window.refresh();
                            return;
                        }

                        let mut st = state_up.borrow_mut();
                        if st.dragging {
                            st.dragging = false;
                            drop(st);
                            cx.stop_propagation();
                            window.refresh();
                        }
                    });
                }

                // Scroll wheel zoom
                {
                    let state_scroll = Rc::clone(&state_paint);
                    let hb = hitbox.clone();
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || !hb.should_handle_scroll(window) {
                            return;
                        }
                        let mut st = state_scroll.borrow_mut();
                        if st.six_view || st.viewport_id.is_empty() {
                            drop(st);
                            cx.stop_propagation();
                            return;
                        }
                        let scroll_y = match event.delta {
                            ScrollDelta::Lines(delta) => delta.y as f64,
                            ScrollDelta::Pixels(delta) => f32::from(delta.y) as f64 / 24.0,
                        };
                        if scroll_y.is_finite() && scroll_y.abs() > 1e-6 {
                            let factor = 1.12_f64.powf(scroll_y.clamp(-6.0, 6.0));
                            let _ =
                                native_bridge::dispatch_viewport3d_zoom(&st.viewport_id, factor);
                            let _ = st.refresh_frame_if_needed(false, tile_px, window);
                            drop(st);
                            cx.stop_propagation();
                            window.refresh();
                            return;
                        }
                        drop(st);
                        cx.stop_propagation();
                    });
                }
            },
        )
        .size_full(),
    );

    if show_six_view {
        root = root.child(six_view_overlay());
    }
    root
}
