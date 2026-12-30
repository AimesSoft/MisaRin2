// Co-located GTK 4 native high-refresh painting canvas surface (`id: canvas_surface`).
// Calls `misa_rin_core::native_bridge` directly in-process without C FFI boilerplate.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, gdk, prelude::*};
use misa_rin_core::core_state::{
    DEVICE_STYLUS, DEVICE_TOUCH, MOD_SPACE, POINTER_CANCEL, POINTER_UP,
};
use misa_rin_core::native_bridge;
use misa_rin_core::native_bridge::gtk_input::{DragInput, EventClock, StylusContactState};

#[path = "canvas.gtk/cairo_mip.rs"]
mod cairo_mip;
#[path = "canvas.gtk/chrome.rs"]
mod chrome;
#[path = "canvas.gtk/drag_touch_gestures.rs"]
mod drag_touch_gestures;
#[path = "canvas.gtk/gl_crop.rs"]
mod gl_crop;
#[path = "canvas.gtk/gl_renderer.rs"]
mod gl_renderer;
#[path = "canvas.gtk/hover_scroll_keyboard.rs"]
mod hover_scroll_keyboard;
#[path = "canvas.gtk/overlay_model.rs"]
mod overlay_model;
#[path = "canvas.gtk/render_pipeline.rs"]
mod render_pipeline;
#[path = "canvas.gtk/stylus_controller.rs"]
mod stylus_controller;
#[path = "canvas.gtk/surface_wiring.rs"]
mod surface_wiring;
#[path = "canvas.gtk/vector_overlays.rs"]
mod vector_overlays;

use cairo_mip::CanvasMipCache;
#[cfg(test)]
use chrome::hover_pos_in_paint_area;
use chrome::{
    ActiveTouchPoint, CARET_BLINK_INTERVAL, CanvasChrome, CanvasWidgets, PendingTap1Finalize,
    PrevSingleTap, RULER_SIZE, RulerCache, SingleTapCandidate, SyncDirty, UI_TOUCH_GUARD_COOLDOWN,
    is_single_tap_undo_skipped_tool, report_gtk_render_backend,
};
use gl_crop::{canvas_backdrop_css, next_canvas_backdrop_class};
use gl_renderer::GlCanvasRenderer;
use overlay_model::OverlayData;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

struct CanvasState {
    dirty_buf: Vec<u8>,
    surface: Option<cairo::ImageSurface>,
    checker_surface: Option<cairo::ImageSurface>,
    /// Cached box-filtered mip chain for downscaled Cairo fallback painting.
    cairo_mip: CanvasMipCache,
    surface_w: u32,
    surface_h: u32,
    last_bridge_rev: u64,
    last_pixel_rev: u64,
    last_overlay_rev: u64,
    last_viewport_rev: u64,
    last_prop_rev: i64,
    last_prop_zoom: f64,
    last_prop_rot: f64,
    overlay: Option<OverlayData>,
    marching_phase: f64,
    started_at: Instant,

    canvas_width: u32,
    canvas_height: u32,
    last_auto_fit_dims: (u32, u32),
    last_reported_viewport: (f64, f64, f64),
    hover_view_pos: Option<(f64, f64)>,
    hover_canvas_pos: Option<(f64, f64)>,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    rotation_deg: f64,
    show_pixel_grid: bool,
    monochrome_preview: bool,
    mirror_preview: bool,
    canvas_filter_mode: i64,
    modal_open: bool,
    touch_drawing_enabled: bool,
    stylus_pressure_enabled: bool,
    block_ui_touch_while_drawing: bool,
    pen_hover_active: bool,
    ui_touch_guard_cooldown_until: Option<Instant>,
    blocked_touch_sequences: HashSet<gdk::EventSequence>,
    touch_active_points: HashMap<gdk::EventSequence, ActiveTouchPoint>,
    touch_multitouch_active: bool,
    touch_gesture_cancelled: bool,
    touch_multitouch_transformed: bool,
    touch_multitouch_ever_released: bool,
    touch_multi_initial: Option<(f64, f64, f64, f64)>,
    last_multitouch_transform_end_ms: f64,
    touch_max_fingers: usize,
    touch_gesture_start_ms: f64,
    touch_max_travel: f64,
    single_tap_candidate: Option<SingleTapCandidate>,
    prev_single_tap: Option<PrevSingleTap>,
    pending_tap1_finalize: Option<PendingTap1Finalize>,
    is_dark: bool,
    chrome: CanvasChrome,

    space_pressed: bool,
    modifiers: u32,
    stylus_contact: StylusContactState,
    stylus_button: u32,
    last_stylus_pressure: f64,
    drag_gesture_active: bool,
    last_drag_canvas_pos: Option<(f64, f64)>,
    drag_input: DragInput,
    event_clock: EventClock,
    active_drawing: bool,
    view_panning: bool,
    view_rotating: bool,
    rotate_last_angle: Option<f64>,
    last_pinch_scale: f64,
    last_pinch_angle: f64,
    drag_start_x: f64,
    drag_start_y: f64,
    last_drag_x: f64,
    last_drag_y: f64,
    last_cursor_name: Option<Option<&'static str>>,

    // Direct canvas text editing, caret blink (0.53s) & GTK IMMulticontext state
    caret_visible: bool,
    caret_blink_at: Instant,
    last_text_session_active: bool,
    last_text_session_seq: u64,
    last_text_caret_rev: u64,
    im_has_preedit: bool,
    im_focused: bool,
    last_im_cursor_rect: Option<(i32, i32, i32, i32)>,
    text_multiclick_active: bool,

    // GPU GLArea pipeline, cached rulers & layered dirty tracking
    gl_active: bool,
    gl_renderer: Option<GlCanvasRenderer>,
    gl_backend_label: Option<String>,
    gl_fallback_reason: Option<String>,
    gl_fb_w: i32,
    gl_fb_h: i32,
    gl_area_x: i32,
    gl_area_y: i32,
    gl_area_w: i32,
    gl_area_h: i32,
    last_root_w: i32,
    last_root_h: i32,
    ruler_cache: RulerCache,
    marching_last_tick: Instant,
    last_marching_quant: i32,
    pending_dirty: SyncDirty,
    pending_sync: bool,
}

impl CanvasState {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            dirty_buf: Vec::new(),
            surface: None,
            checker_surface: None,
            cairo_mip: CanvasMipCache::new(),
            surface_w: 0,
            surface_h: 0,
            last_bridge_rev: 0,
            last_pixel_rev: 0,
            last_overlay_rev: 0,
            last_viewport_rev: 0,
            last_prop_rev: -1,
            last_prop_zoom: -1.0,
            last_prop_rot: -9999.0,
            overlay: None,
            marching_phase: 0.0,
            started_at: now,
            canvas_width: 1024,
            canvas_height: 1024,
            last_auto_fit_dims: (0, 0),
            last_reported_viewport: (-1.0, -1.0, -1.0),
            hover_view_pos: None,
            hover_canvas_pos: None,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            rotation_deg: 0.0,
            show_pixel_grid: false,
            monochrome_preview: false,
            mirror_preview: false,
            canvas_filter_mode: 0,
            modal_open: false,
            touch_drawing_enabled: true,
            stylus_pressure_enabled: true,
            block_ui_touch_while_drawing: true,
            pen_hover_active: false,
            ui_touch_guard_cooldown_until: None,
            blocked_touch_sequences: HashSet::new(),
            touch_active_points: HashMap::new(),
            touch_multitouch_active: false,
            touch_gesture_cancelled: false,
            touch_multitouch_transformed: false,
            touch_multitouch_ever_released: false,
            touch_multi_initial: None,
            last_multitouch_transform_end_ms: -1e9,
            touch_max_fingers: 0,
            touch_gesture_start_ms: 0.0,
            touch_max_travel: 0.0,
            single_tap_candidate: None,
            prev_single_tap: None,
            pending_tap1_finalize: None,
            is_dark: true,
            chrome: CanvasChrome::neutral(true),
            space_pressed: false,
            modifiers: 0,
            stylus_contact: StylusContactState::default(),
            stylus_button: 0,
            last_stylus_pressure: 0.0,
            drag_gesture_active: false,
            last_drag_canvas_pos: None,
            drag_input: DragInput::default(),
            event_clock: EventClock::default(),
            active_drawing: false,
            view_panning: false,
            view_rotating: false,
            rotate_last_angle: None,
            last_pinch_scale: 1.0,
            last_pinch_angle: 0.0,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
            last_drag_x: 0.0,
            last_drag_y: 0.0,
            last_cursor_name: None,
            caret_visible: true,
            caret_blink_at: now,
            last_text_session_active: false,
            last_text_session_seq: 0,
            last_text_caret_rev: 0,
            im_has_preedit: false,
            im_focused: false,
            last_im_cursor_rect: None,
            text_multiclick_active: false,
            gl_active: true,
            gl_renderer: None,
            gl_backend_label: None,
            gl_fallback_reason: None,
            gl_fb_w: 0,
            gl_fb_h: 0,
            gl_area_x: RULER_SIZE as i32,
            gl_area_y: RULER_SIZE as i32,
            gl_area_w: 1,
            gl_area_h: 1,
            last_root_w: 0,
            last_root_h: 0,
            ruler_cache: RulerCache::default(),
            marching_last_tick: now,
            last_marching_quant: -1,
            pending_dirty: SyncDirty::ALL,
            pending_sync: true,
        }
    }

    fn reset_caret_blink(&mut self) {
        self.caret_visible = true;
        self.caret_blink_at = Instant::now();
    }

    fn arm_ui_touch_guard_cooldown(&mut self) {
        self.ui_touch_guard_cooldown_until = Some(Instant::now() + UI_TOUCH_GUARD_COOLDOWN);
    }

    fn is_ui_touch_guard_active(&self) -> bool {
        let live_drawing = self.active_drawing && !self.stylus_contact.is_cancelled();
        self.block_ui_touch_while_drawing
            && (self.stylus_contact.is_live_contact()
                || live_drawing
                || self.view_panning
                || self.view_rotating
                || self.pen_hover_active
                || self
                    .ui_touch_guard_cooldown_until
                    .is_some_and(|t| Instant::now() < t))
    }

    /// Commits a freehand stylus stroke suspended across a GTK gesture cancel
    /// using its true last contact coordinate (never `(0, 0)` or hover pos).
    fn finalize_cancelled_stylus_stroke(&mut self, root_widget: &impl IsA<gtk::Widget>) -> bool {
        let Some(fin) = self.stylus_contact.take_cancelled_finalization() else {
            return false;
        };
        self.active_drawing = false;
        self.stylus_button = 0;
        self.last_stylus_pressure = 0.0;
        self.arm_ui_touch_guard_cooldown();
        let ts = self.now_ms();
        if native_bridge::dispatch_pointer_event(
            POINTER_UP,
            fin.canvas_x,
            fin.canvas_y,
            0.0,
            0.0,
            0.0,
            fin.device_type,
            self.current_modifiers(),
            ts,
        ) {
            self.sync_metadata_from_bridge(false);
        }
        self.sync_widget_cursor(root_widget);
        true
    }

    fn has_active_text_preedit(&self) -> bool {
        self.im_has_preedit
            || self
                .overlay
                .as_ref()
                .and_then(|o| o.text_preview.as_ref())
                .is_some_and(|tp| tp.active && tp.has_preedit)
    }

    /// Synchronize text editing session lifecycle, 0.53s caret blink phase, and IMMulticontext
    /// focus / cursor-location state. Returns `true` when the canvas needs a redraw.
    fn sync_text_editing_state(
        &mut self,
        area: &impl IsA<gtk::Widget>,
        im: &gtk::IMMulticontext,
    ) -> bool {
        let mut needs_redraw = false;
        let tp_meta = self.overlay.as_ref().and_then(|o| {
            o.text_preview.as_ref().filter(|tp| tp.active).map(|tp| {
                (
                    tp.session_seq,
                    tp.caret_rev,
                    tp.has_selection,
                    tp.has_preedit,
                )
            })
        });
        let editing = native_bridge::text_is_editing();
        let active = editing && tp_meta.is_some();

        if active {
            let (seq, caret_rev, has_sel, has_preedit) = tp_meta.unwrap();
            let newly_activated =
                !self.last_text_session_active || (seq != 0 && seq != self.last_text_session_seq);
            if newly_activated {
                self.space_pressed = false;
                self.view_panning = false;
                self.last_text_session_active = true;
                self.last_text_session_seq = seq;
                self.last_text_caret_rev = caret_rev;
                self.last_im_cursor_rect = None;
                self.reset_caret_blink();
                if !area.has_focus() {
                    area.grab_focus();
                }
                if !self.im_focused {
                    im.focus_in();
                    self.im_focused = true;
                }
                needs_redraw = true;
            } else if caret_rev != self.last_text_caret_rev {
                self.last_text_caret_rev = caret_rev;
                if !self.caret_visible {
                    needs_redraw = true;
                }
                self.reset_caret_blink();
            } else if has_sel && !has_preedit {
                if !self.caret_visible {
                    self.caret_visible = true;
                    needs_redraw = true;
                }
                self.caret_blink_at = Instant::now();
            } else if self.caret_blink_at.elapsed() >= CARET_BLINK_INTERVAL {
                self.caret_visible = !self.caret_visible;
                self.caret_blink_at = Instant::now();
                needs_redraw = true;
            }

            if !self.im_focused && area.has_focus() {
                im.focus_in();
                self.im_focused = true;
            }
            self.update_im_cursor_location(im, area.width() as f64, area.height() as f64);
        } else if self.last_text_session_active || self.im_focused || self.im_has_preedit {
            self.last_text_session_active = false;
            self.last_text_session_seq = 0;
            self.last_text_caret_rev = 0;
            self.last_im_cursor_rect = None;
            if self.im_has_preedit {
                self.im_has_preedit = false;
                im.reset();
            }
            if self.im_focused {
                im.focus_out();
                self.im_focused = false;
            }
            if !self.caret_visible {
                self.caret_visible = true;
                needs_redraw = true;
            }
        }

        needs_redraw
    }

    fn desired_gl_area_rect(&self, vw: i32, vh: i32) -> (i32, i32, i32, i32) {
        let vwf = vw.max(1) as f64;
        let vhf = vh.max(1) as f64;
        let cw = self.canvas_width.max(1) as f64;
        let ch = self.canvas_height.max(1) as f64;
        let corners = [
            self.canvas_to_view(0.0, 0.0, vwf, vhf),
            self.canvas_to_view(cw, 0.0, vwf, vhf),
            self.canvas_to_view(0.0, ch, vwf, vhf),
            self.canvas_to_view(cw, ch, vwf, vhf),
        ];
        let (cursor_pos, cursor_radius, cursor_kind) = self.cursor_shader_params(vwf, vhf);
        gl_crop::desired_gl_area_rect(
            vw,
            vh,
            RULER_SIZE,
            corners,
            cursor_pos,
            cursor_radius,
            cursor_kind,
        )
    }

    fn update_gl_area_geometry(&mut self, widgets: &CanvasWidgets, vw: i32, vh: i32) {
        if vw <= RULER_SIZE as i32 || vh <= RULER_SIZE as i32 {
            return;
        }
        let (x, y, w, h) = self.desired_gl_area_rect(vw, vh);
        if self.gl_area_x == x && self.gl_area_y == y && self.gl_area_w == w && self.gl_area_h == h
        {
            return;
        }
        self.gl_area_x = x;
        self.gl_area_y = y;
        self.gl_area_w = w;
        self.gl_area_h = h;
        widgets.gl_area.set_size_request(w, h);
        widgets.gl_area.set_margin_start(x);
        widgets.gl_area.set_margin_top(y);
        if self.gl_active {
            self.pending_dirty.canvas = true;
        }
    }

    fn update_im_cursor_location(&mut self, im: &gtk::IMMulticontext, vw: f64, vh: f64) {
        if !native_bridge::text_is_editing() || vw <= 1.0 || vh <= 1.0 {
            return;
        }
        let caret_seg = self
            .overlay
            .as_ref()
            .and_then(|o| o.text_preview.as_ref())
            .filter(|tp| tp.active)
            .and_then(|tp| tp.caret)
            .or_else(|| {
                native_bridge::text_ime_state().map(|(x0, y0, x1, y1, _, _, _, _)| {
                    [(x0 as f64, y0 as f64), (x1 as f64, y1 as f64)]
                })
            });
        let Some([(cx0, cy0), (cx1, cy1)]) = caret_seg else {
            return;
        };
        let (vx0, vy0) = self.canvas_to_view(cx0, cy0, vw, vh);
        let (vx1, vy1) = self.canvas_to_view(cx1, cy1, vw, vh);
        let min_x = vx0.min(vx1).clamp(RULER_SIZE, vw).round() as i32;
        let min_y = vy0.min(vy1).clamp(RULER_SIZE, vh).round() as i32;
        let max_x = vx0.max(vx1).clamp(RULER_SIZE, vw).round() as i32;
        let max_y = vy0.max(vy1).clamp(RULER_SIZE, vh).round() as i32;
        let rect_w = (max_x - min_x).max(2);
        let rect_h = (max_y - min_y).max(16);
        let key = (min_x, min_y, rect_w, rect_h);
        if self.last_im_cursor_rect != Some(key) {
            self.last_im_cursor_rect = Some(key);
            let rect = gdk::Rectangle::new(min_x, min_y, rect_w, rect_h);
            im.set_cursor_location(&rect);
        }
    }

    fn now_ms(&self) -> f64 {
        self.started_at.elapsed().as_secs_f64() * 1000.0
    }

    fn event_ms(&self, time: u32) -> f64 {
        let now = self.now_ms();
        self.event_clock.sample(time, now).unwrap_or(now)
    }

    fn drag_sample(&mut self, g: &gtk::GestureDrag, release: bool) -> (u32, f64, f64, f64) {
        let event = g.current_event();
        let axis = |a| {
            event
                .as_ref()
                .and_then(|ev| ev.axis(a))
                .filter(|v| v.is_finite())
        };
        let (device, pressure) = self
            .drag_input
            .sample(axis(gdk::AxisUse::Pressure), release);
        if device != DEVICE_STYLUS {
            return (device, pressure, 0.0, 0.0);
        }
        let tilt = |a| axis(a).unwrap_or(0.0).clamp(-1.0, 1.0);
        (
            device,
            pressure,
            tilt(gdk::AxisUse::Xtilt),
            tilt(gdk::AxisUse::Ytilt),
        )
    }

    fn current_modifiers(&self) -> u32 {
        if self.space_pressed && !native_bridge::text_is_editing() {
            self.modifiers | MOD_SPACE
        } else {
            self.modifiers
        }
    }

    fn active_tool_is(&self, tool: &str) -> bool {
        self.overlay.as_ref().is_some_and(|o| o.active_tool == tool)
    }

    fn active_tool_name(&self) -> &str {
        self.overlay
            .as_ref()
            .map(|o| o.active_tool.as_str())
            .unwrap_or("pen")
    }

    fn clear_single_tap_state(&mut self, clear_prev: bool) {
        self.single_tap_candidate = None;
        self.pending_tap1_finalize = None;
        if clear_prev {
            self.prev_single_tap = None;
        }
    }

    fn reset_touch_tracking(&mut self) {
        self.touch_active_points.clear();
        self.touch_multitouch_active = false;
        self.touch_gesture_cancelled = false;
        self.touch_multitouch_transformed = false;
        self.touch_multitouch_ever_released = false;
        self.touch_multi_initial = None;
        self.touch_max_fingers = 0;
        self.touch_gesture_start_ms = 0.0;
        self.touch_max_travel = 0.0;
        self.clear_single_tap_state(true);
    }

    fn current_touch_pair_metrics(&self) -> Option<(f64, f64, f64, f64)> {
        let mut iter = self.touch_active_points.values();
        let a = iter.next()?;
        let b = iter.next()?;
        let cx = (a.cur_x + b.cur_x) * 0.5;
        let cy = (a.cur_y + b.cur_y) * 0.5;
        let dx = b.cur_x - a.cur_x;
        let dy = b.cur_y - a.cur_y;
        let span = dx.hypot(dy).max(1.0);
        let angle = dy.atan2(dx);
        Some((cx, cy, span, angle))
    }

    fn is_single_tap_undo_allowed_at(&self, x: f64, y: f64) -> bool {
        if self.modal_open || native_bridge::text_is_editing() {
            return false;
        }
        if x < RULER_SIZE || y < RULER_SIZE {
            return false;
        }
        if self.touch_drawing_enabled && is_single_tap_undo_skipped_tool(self.active_tool_name()) {
            return false;
        }
        true
    }

    fn did_touch_tap_commit_undo(
        &self,
        tool: &str,
        start_pixel_rev: u64,
        start_overlay_rev: u64,
    ) -> bool {
        if !self.touch_drawing_enabled {
            return false;
        }
        if matches!(tool, "hand" | "rotate" | "eyedropper") {
            return false;
        }
        if matches!(tool, "selection_pen" | "magic_wand") {
            return native_bridge::current_overlay_revision() != start_overlay_rev;
        }
        native_bridge::current_pixel_revision() != start_pixel_rev
    }

    fn cancel_active_touch_drag_for_gesture(&mut self, root_widget: &impl IsA<gtk::Widget>) {
        if self.stylus_contact.is_live_contact() || !self.drag_gesture_active {
            return;
        }
        self.text_multiclick_active = false;
        self.drag_gesture_active = false;
        let was_nav = self.view_panning || self.view_rotating;
        self.view_panning = false;
        self.view_rotating = false;
        self.rotate_last_angle = None;
        let was_drawing = self.active_drawing;
        self.active_drawing = false;
        self.arm_ui_touch_guard_cooldown();
        let fallback_pos = self.hover_canvas_pos.unwrap_or((0.0, 0.0));
        let (cx, cy) = self.last_drag_canvas_pos.take().unwrap_or(fallback_pos);
        if was_drawing && !was_nav {
            let mods = self.current_modifiers();
            let ts = self.now_ms();
            if native_bridge::dispatch_pointer_event(
                POINTER_CANCEL,
                cx,
                cy,
                0.0,
                0.0,
                0.0,
                DEVICE_TOUCH,
                mods,
                ts,
            ) {
                self.sync_metadata_from_bridge(false);
            }
        }
        self.pending_dirty.canvas = true;
        self.pending_dirty.rulers = true;
        if self.has_vector_overlay() {
            self.pending_dirty.overlay = true;
        }
        self.sync_widget_cursor(root_widget);
    }

    fn viewport_paint_center(vw: f64, vh: f64) -> (f64, f64) {
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        (RULER_SIZE + paint_w * 0.5, RULER_SIZE + paint_h * 0.5)
    }

    fn is_hovering_active_text_bounds(&self) -> bool {
        let Some((cx, cy)) = self.hover_canvas_pos else {
            return false;
        };
        let Some(tp) = self.overlay.as_ref().and_then(|o| o.text_preview.as_ref()) else {
            return false;
        };
        if !tp.active {
            return false;
        }
        let min_x = tp.bounds[0].min(tp.bounds[2]);
        let max_x = tp.bounds[0].max(tp.bounds[2]);
        let min_y = tp.bounds[1].min(tp.bounds[3]);
        let max_y = tp.bounds[1].max(tp.bounds[3]);
        cx >= min_x && cx <= max_x && cy >= min_y && cy <= max_y
    }

    fn set_modal_open(&mut self, open: bool) {
        if self.modal_open == open {
            return;
        }
        self.modal_open = open;
        if open {
            self.clear_single_tap_state(true);
            self.hover_view_pos = None;
            self.hover_canvas_pos = None;
            self.space_pressed = false;
            self.view_panning = false;
            self.view_rotating = false;
            self.rotate_last_angle = None;
        }
        // Both GL and Cairo paint the cursor into the canvas. Ruler indicators
        // are painted separately, even when there is no vector overlay.
        self.pending_dirty.canvas = true;
        self.pending_dirty.rulers = true;
    }

    fn desired_cursor_name(&self) -> Option<&'static str> {
        if self.modal_open {
            return Some("default");
        }
        if self.view_panning || self.view_rotating {
            return Some("grabbing");
        }
        if self.space_pressed && !native_bridge::text_is_editing() {
            return Some("grab");
        }
        if let Some(tp) = self
            .overlay
            .as_ref()
            .and_then(|o| o.text_preview.as_ref())
            .filter(|tp| tp.active)
        {
            return match tp.hover_cursor.as_str() {
                "move" | "rotate" => Some(if self.active_drawing {
                    "grabbing"
                } else {
                    "grab"
                }),
                "resize_ew" => Some("ew-resize"),
                "resize_ns" => Some("ns-resize"),
                "resize_nwse" => Some("nwse-resize"),
                "resize_nesw" => Some("nesw-resize"),
                "crosshair" => Some("crosshair"),
                _ => Some(if tp.vertical { "vertical-text" } else { "text" }),
            };
        }
        let kind = self
            .overlay
            .as_ref()
            .map(|o| o.cursor_kind.as_str())
            .unwrap_or("brush");
        match kind {
            "hand" | "rotate" => Some("grab"),
            "text" => {
                if self.is_hovering_active_text_bounds() {
                    Some(if self.active_drawing {
                        "grabbing"
                    } else {
                        "grab"
                    })
                } else {
                    Some("text")
                }
            }
            "brush" | "crosshair" | "eyedropper" | "bucket" | "wand" => {
                // These tools draw their own cursor overlay (brush ring / crosshair)
                // on the canvas. Hide the OS pointer while it is over the paint area
                // (the rulers still show the default cursor) so it does not sit on top
                // of the tool cursor.
                let on_canvas = self.hover_view_pos.is_some()
                    || (self.active_drawing && !self.stylus_contact.is_cancelled())
                    || self.overlay.as_ref().is_some_and(|o| o.cursor_resizing);
                if on_canvas { Some("none") } else { None }
            }
            _ => None,
        }
    }

    fn sync_widget_cursor(&mut self, area: &impl IsA<gtk::Widget>) {
        let next = self.desired_cursor_name();
        if self.last_cursor_name != Some(next) {
            self.last_cursor_name = Some(next);
            match next {
                Some("vertical-text") => {
                    let cursor = gdk::Cursor::from_name("vertical-text", None)
                        .or_else(|| gdk::Cursor::from_name("text", None));
                    area.set_cursor(cursor.as_ref());
                }
                Some("none") => {
                    let cursor = bern_gtk::hidden_cursor();
                    area.set_cursor(Some(&cursor));
                }
                Some(name) => {
                    let cursor = gdk::Cursor::from_name(name, None);
                    area.set_cursor(cursor.as_ref());
                }
                None => area.set_cursor(None),
            }
        }
    }

    fn view_to_canvas(&self, vx: f64, vy: f64, vw: f64, vh: f64) -> (f64, f64) {
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let cx = RULER_SIZE + paint_w * 0.5 + self.pan_x;
        let cy = RULER_SIZE + paint_h * 0.5 + self.pan_y;
        let dx = vx - cx;
        let dy = vy - cy;
        let rad = -self.rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let inv_z = 1.0 / self.zoom.max(0.05);
        let rx = (dx * cos_r - dy * sin_r) * inv_z;
        let ry = (dx * sin_r + dy * cos_r) * inv_z;
        let mut x = rx + self.canvas_width as f64 * 0.5;
        let y = ry + self.canvas_height as f64 * 0.5;
        if self.mirror_preview {
            x = self.canvas_width as f64 - x;
        }
        (x, y)
    }

    fn canvas_to_view(&self, px: f64, py: f64, vw: f64, vh: f64) -> (f64, f64) {
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let lx = if self.mirror_preview {
            self.canvas_width as f64 - px
        } else {
            px
        };
        let ox = (lx - self.canvas_width as f64 * 0.5) * self.zoom;
        let oy = (py - self.canvas_height as f64 * 0.5) * self.zoom;
        let rad = self.rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let vx = RULER_SIZE + paint_w * 0.5 + self.pan_x + (ox * cos_r - oy * sin_r);
        let vy = RULER_SIZE + paint_h * 0.5 + self.pan_y + (ox * sin_r + oy * cos_r);
        (vx, vy)
    }

    fn report_viewport_size_if_needed(&mut self, vw: f64, vh: f64) {
        if !vw.is_finite() || !vh.is_finite() || vw < 1.0 || vh < 1.0 {
            return;
        }
        let rw = vw.round() as i32;
        let rh = vh.round() as i32;
        if rw != self.last_root_w || rh != self.last_root_h {
            self.last_root_w = rw;
            self.last_root_h = rh;
            self.pending_dirty.rulers = true;
            if self.has_vector_overlay() {
                self.pending_dirty.overlay = true;
            }
        }
        let r = RULER_SIZE;
        let (lw, lh, lr) = self.last_reported_viewport;
        if (vw - lw).abs() > 1e-3 || (vh - lh).abs() > 1e-3 || (r - lr).abs() > 1e-3 {
            self.last_reported_viewport = (vw, vh, r);
            native_bridge::dispatch_canvas_viewport_size(vw, vh, r);
        }
    }

    fn maybe_auto_fit_viewport(&mut self, vw: f64, vh: f64) -> bool {
        self.report_viewport_size_if_needed(vw, vh);
        let paint_w = vw - RULER_SIZE;
        let paint_h = vh - RULER_SIZE;
        if paint_w <= 64.0 || paint_h <= 64.0 {
            return false;
        }
        let dims = (self.canvas_width, self.canvas_height);
        if self.last_auto_fit_dims == dims {
            return false;
        }
        self.last_auto_fit_dims = dims;
        if native_bridge::dispatch_fit_view(paint_w, paint_h) {
            self.sync_overlay_if_dirty(true);
            self.sync_viewport_if_dirty(true);
            return true;
        }
        false
    }

}

pub fn build(props: Props, actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    let root = gtk::Overlay::new();
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_focusable(true);
    root.set_can_focus(true);
    root.set_size_request(320, 240);
    root.set_overflow(gtk::Overflow::Hidden);

    // Full-size Cairo fallback layer, hidden while GPU rendering is active. The GLArea
    // above only covers the visible paper/shadow/cursor bounds; the backdrop outside it
    // is a lightweight per-instance CSS background on the root (no full-window Cairo
    // repaint every frame and no shared global selector conflicts).
    let fallback_area = gtk::DrawingArea::new();
    fallback_area.set_hexpand(true);
    fallback_area.set_vexpand(true);
    fallback_area.set_can_target(false);
    fallback_area.set_visible(false);
    root.set_child(Some(&fallback_area));

    let initial_dark = theme.is_dark();
    let initial_chrome = CanvasChrome::neutral(initial_dark);
    let backdrop_class = next_canvas_backdrop_class();
    let backdrop_css = gtk::CssProvider::new();
    backdrop_css.load_from_string(&canvas_backdrop_css(
        &backdrop_class,
        initial_chrome.backdrop_rgb(),
        initial_dark,
    ));
    root.add_css_class(&backdrop_class);
    let backdrop_provider_display: Rc<RefCell<Option<gdk::Display>>> = Rc::new(RefCell::new(None));

    let gl_area = gtk::GLArea::new();
    gl_area.set_hexpand(false);
    gl_area.set_vexpand(false);
    gl_area.set_halign(gtk::Align::Start);
    gl_area.set_valign(gtk::Align::Start);
    gl_area.set_size_request(1, 1);
    gl_area.set_margin_start(RULER_SIZE as i32);
    gl_area.set_margin_top(RULER_SIZE as i32);
    gl_area.set_allowed_apis(gdk::GLAPI::GL | gdk::GLAPI::GLES);
    gl_area.set_auto_render(false);
    gl_area.set_has_depth_buffer(false);
    gl_area.set_has_stencil_buffer(false);
    gl_area.set_can_target(false);
    root.add_overlay(&gl_area);

    // Transparent vector overlay layer (hidden when empty so steady-state painting does 0 Cairo work).
    let overlay_area = gtk::DrawingArea::new();
    overlay_area.set_hexpand(true);
    overlay_area.set_vexpand(true);
    overlay_area.set_can_target(false);
    overlay_area.set_visible(false);
    root.add_overlay(&overlay_area);

    // Dedicated 18px cached ruler strips (<2% viewport area; zero full-viewport Cairo uploads).
    let top_ruler = gtk::DrawingArea::new();
    top_ruler.set_halign(gtk::Align::Fill);
    top_ruler.set_valign(gtk::Align::Start);
    top_ruler.set_content_height(RULER_SIZE as i32);
    top_ruler.set_can_target(false);
    root.add_overlay(&top_ruler);

    let left_ruler = gtk::DrawingArea::new();
    left_ruler.set_halign(gtk::Align::Start);
    left_ruler.set_valign(gtk::Align::Fill);
    left_ruler.set_content_width(RULER_SIZE as i32);
    left_ruler.set_margin_top(RULER_SIZE as i32);
    left_ruler.set_can_target(false);
    root.add_overlay(&left_ruler);

    let widgets = CanvasWidgets {
        root: root.clone(),
        backdrop_css: backdrop_css.clone(),
        backdrop_class: backdrop_class.clone(),
        gl_area: gl_area.clone(),
        fallback_area: fallback_area.clone(),
        overlay_area: overlay_area.clone(),
        top_ruler: top_ruler.clone(),
        left_ruler: left_ruler.clone(),
    };
    report_gtk_render_backend(&root, Some("OpenGL"), None);

    let state = Rc::new(RefCell::new(CanvasState::new()));
    {
        let mut st = state.borrow_mut();
        st.is_dark = initial_dark;
        st.chrome = initial_chrome;
    }

    let im = surface_wiring::setup_ime_and_surfaces(
        &root,
        &widgets,
        &state,
        backdrop_provider_display,
    );
    stylus_controller::attach_stylus_controller(&root, &widgets, &state, &im);
    drag_touch_gestures::attach_drag_and_touch_gestures(&root, &widgets, &state, &im, &actions);
    hover_scroll_keyboard::attach_hover_scroll_and_keyboard(&root, &widgets, &state, &im);
    surface_wiring::attach_reactive_props_and_tick(&root, &widgets, &state, &im, props, theme);

    root
}

#[cfg(test)]
mod cursor_tests {
    use super::*;

    const SELF_DRAWN_CURSOR_KINDS: [&str; 5] =
        ["brush", "crosshair", "eyedropper", "bucket", "wand"];

    fn state_with_cursor_kind(kind: &str) -> CanvasState {
        let mut st = CanvasState::new();
        st.overlay = OverlayData::parse_json(&format!(r#"{{"cursor_kind":"{kind}"}}"#));
        assert!(st.overlay.is_some(), "overlay JSON should parse");
        st
    }

    #[test]
    fn modal_transitions_invalidate_canvas_and_rulers_and_hide_cached_cursor() {
        let mut st = state_with_cursor_kind("brush");
        st.hover_view_pos = Some((120.0, 140.0));
        st.hover_canvas_pos = Some((100.0, 120.0));
        let ov = st.overlay.as_mut().unwrap();
        ov.cursor_visible = true;
        ov.cursor_x = 512.0;
        ov.cursor_y = 512.0;
        assert_eq!(st.cursor_shader_params(800.0, 600.0).2, 1.0);
        assert_eq!(st.desired_cursor_name(), Some("none"));

        st.pending_dirty = SyncDirty::default();
        st.set_modal_open(true);
        assert!(st.pending_dirty.canvas && st.pending_dirty.rulers);
        assert!(st.hover_view_pos.is_none() && st.hover_canvas_pos.is_none());
        assert_eq!(st.desired_cursor_name(), Some("default"));
        assert_eq!(st.cursor_shader_params(800.0, 600.0).2, 0.0);
        assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), None);

        st.pending_dirty = SyncDirty::default();
        st.set_modal_open(true);
        assert!(!st.pending_dirty.any());
        st.set_modal_open(false);
        assert!(st.pending_dirty.canvas && st.pending_dirty.rulers);
        assert_eq!(st.cursor_shader_params(800.0, 600.0).2, 1.0);
        assert!(st.ruler_indicator_view_pos(800.0, 600.0).is_some());
    }

    #[test]
    fn self_drawn_cursor_tools_hide_pointer_inside_canvas() {
        for kind in SELF_DRAWN_CURSOR_KINDS {
            let mut st = state_with_cursor_kind(kind);
            st.hover_view_pos = Some((120.0, 140.0));
            assert_eq!(
                st.desired_cursor_name(),
                Some("none"),
                "{kind} should hide the OS pointer over the paint area"
            );
        }
    }

    #[test]
    fn self_drawn_cursor_tools_restore_default_cursor_on_ruler() {
        for kind in SELF_DRAWN_CURSOR_KINDS {
            let mut st = state_with_cursor_kind(kind);
            st.hover_view_pos = Some((120.0, 140.0));
            assert_eq!(st.desired_cursor_name(), Some("none"), "{kind} on canvas");

            st.hover_view_pos = None;
            assert_eq!(
                st.desired_cursor_name(),
                None,
                "{kind} on ruler should restore the default OS cursor"
            );
        }
    }

    #[test]
    fn self_drawn_cursor_stays_hidden_while_drawing_or_resizing() {
        let mut st = state_with_cursor_kind("brush");
        st.hover_view_pos = None;

        st.active_drawing = true;
        assert_eq!(st.desired_cursor_name(), Some("none"));

        st.active_drawing = false;
        st.overlay.as_mut().unwrap().cursor_resizing = true;
        assert_eq!(st.desired_cursor_name(), Some("none"));

        st.overlay.as_mut().unwrap().cursor_resizing = false;
        assert_eq!(st.desired_cursor_name(), None);
    }

    #[test]
    fn system_cursor_tools_keep_their_semantic_cursors() {
        for (kind, expected) in [
            ("hand", Some("grab")),
            ("rotate", Some("grab")),
            ("text", Some("text")),
        ] {
            let mut st = state_with_cursor_kind(kind);
            st.hover_view_pos = Some((120.0, 140.0));
            assert_eq!(st.desired_cursor_name(), expected, "cursor kind {kind}");
        }

        let mut st = state_with_cursor_kind("brush");
        st.space_pressed = true;
        assert_eq!(st.desired_cursor_name(), Some("grab"));

        st.space_pressed = false;
        st.view_panning = true;
        assert_eq!(st.desired_cursor_name(), Some("grabbing"));
    }

    #[test]
    fn hover_pos_in_paint_area_excludes_rulers_and_out_of_bounds() {
        let (w, h) = (800.0, 600.0);

        // Paint area interior and inclusive top-left boundary
        assert_eq!(
            hover_pos_in_paint_area(RULER_SIZE, RULER_SIZE, w, h),
            Some((RULER_SIZE, RULER_SIZE))
        );
        assert_eq!(
            hover_pos_in_paint_area(120.0, 240.0, w, h),
            Some((120.0, 240.0))
        );
        assert_eq!(
            hover_pos_in_paint_area(799.5, 599.5, w, h),
            Some((799.5, 599.5))
        );

        // Top ruler, left ruler, corner, and negative coordinates
        assert_eq!(hover_pos_in_paint_area(0.0, 0.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(RULER_SIZE - 0.1, 100.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(100.0, RULER_SIZE - 0.1, w, h), None);
        assert_eq!(hover_pos_in_paint_area(-10.0, 100.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(100.0, -10.0, w, h), None);

        // Exclusive right/bottom edges and past-widget release coordinates
        assert_eq!(hover_pos_in_paint_area(w, 100.0, w, h), None);
        assert_eq!(hover_pos_in_paint_area(100.0, h, w, h), None);
        assert_eq!(hover_pos_in_paint_area(w + 40.0, h + 40.0, w, h), None);

        // Releasing a drag on a ruler or outside the widget restores default cursor
        let mut st = state_with_cursor_kind("brush");
        st.hover_view_pos = hover_pos_in_paint_area(100.0, 100.0, w, h);
        st.active_drawing = true;
        assert_eq!(st.desired_cursor_name(), Some("none"));

        st.active_drawing = false;
        st.hover_view_pos = hover_pos_in_paint_area(w + 25.0, 100.0, w, h);
        assert_eq!(st.desired_cursor_name(), None);
    }
}
