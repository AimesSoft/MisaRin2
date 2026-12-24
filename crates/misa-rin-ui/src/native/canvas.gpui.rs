// Co-located GPUI native high-refresh painting canvas surface (`id: canvas_surface`).
// Calls `misa_rin_core::native_bridge` directly in-process and renders via a
// cached viewport `gpui::RenderImage` plus crisp GPU vector overlays and rulers.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{
    self, Bounds, ClipboardItem, Corners, CursorStyle, DispatchPhase, FocusHandle, HitboxBehavior,
    InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, Modifiers,
    ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, PinchEvent, Pixels, ScrollDelta, ScrollEvent, Styled as _, StylusDevice,
    StylusPhase, Subscription, TouchPhase, Window, div, point, px, size,
};
use misa_rin_core::core_state::{
    DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER, GESTURE_PINCH_PAN_ROTATE, MOD_ALT, MOD_CTRL,
    MOD_META, MOD_SECONDARY, MOD_SHIFT, MOD_SPACE, POINTER_CANCEL, POINTER_DOWN, POINTER_HOVER,
    POINTER_MOVE, POINTER_UP,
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
use std::time::{Duration, Instant};

#[path = "canvas.gpui/compositor.rs"]
mod compositor;
#[path = "canvas.gpui/overlay_model.rs"]
mod overlay_model;
#[path = "canvas.gpui/vector_overlay.rs"]
mod vector_overlay;

use compositor::{CompositeParams, SourceCanvasCache, ViewportCompositor};
use overlay_model::OverlayData;

pub(self) const RULER_SIZE: f64 = 18.0;
const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(530);
const MARCHING_ANTS_INTERVAL: Duration = Duration::from_millis(33);
const SCROLL_SETTLE_DELAY: Duration = Duration::from_millis(120);

fn wrap_angle_rad(mut rad: f64) -> f64 {
    while rad > std::f64::consts::PI {
        rad -= std::f64::consts::TAU;
    }
    while rad <= -std::f64::consts::PI {
        rad += std::f64::consts::TAU;
    }
    rad
}

fn hover_pos_in_paint_area(x: f64, y: f64, width: f64, height: f64) -> Option<(f64, f64)> {
    if x >= RULER_SIZE && y >= RULER_SIZE && x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}

fn modifiers_to_core_bits(m: Modifiers) -> u32 {
    let mut bits = 0u32;
    if m.shift {
        bits |= MOD_SHIFT;
    }
    if m.alt {
        bits |= MOD_ALT;
    }
    if m.control {
        bits |= MOD_CTRL;
    }
    if m.platform {
        bits |= MOD_META;
    }
    bits
}

fn local_pos(bounds: Bounds<Pixels>, pos: gpui::Point<Pixels>) -> (f64, f64) {
    (
        f32::from(pos.x - bounds.origin.x) as f64,
        f32::from(pos.y - bounds.origin.y) as f64,
    )
}

fn sanitize_finite(v: f32) -> f64 {
    let v = f64::from(v);
    if v.is_finite() { v } else { 0.0 }
}

#[derive(Clone, Copy, Debug)]
struct PointerDetails {
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    rotation_deg: f64,
    device: u32,
    #[cfg(test)]
    is_stylus: bool,
    phase: Option<StylusPhase>,
}

impl PointerDetails {
    fn from_sample(sample: gpui::StylusSample) -> Self {
        match sample.device {
            StylusDevice::Mouse => Self {
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
                rotation_deg: 0.0,
                device: DEVICE_MOUSE,
                #[cfg(test)]
                is_stylus: false,
                phase: Some(sample.phase),
            },
            // `StylusDevice` is non-exhaustive. Any future tool is treated as
            // a stylus tool; only the eraser has a distinct core device id.
            _ => Self {
                pressure: sanitize_finite(sample.pressure).clamp(0.0, 1.0),
                tilt_x: sanitize_finite(sample.tilt_x).clamp(-1.0, 1.0),
                tilt_y: sanitize_finite(sample.tilt_y).clamp(-1.0, 1.0),
                rotation_deg: sanitize_finite(sample.rotation_deg),
                device: if sample.device == StylusDevice::Eraser {
                    DEVICE_STYLUS_ERASER
                } else {
                    DEVICE_STYLUS
                },
                #[cfg(test)]
                is_stylus: true,
                phase: Some(sample.phase),
            },
        }
    }

    fn from_window(window: &Window) -> Self {
        Self::from_sample(window.stylus_sample())
    }

    fn is_proximity_end(self) -> bool {
        matches!(self.phase, Some(StylusPhase::ProximityOut))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VectorCursorKind {
    Brush,
    Crosshair,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ResolvedCursor {
    System(CursorStyle),
    Vector {
        kind: VectorCursorKind,
        pos: (f64, f64),
        diameter: f64,
    },
}

#[derive(Clone, Copy)]
struct PendingMouseMove {
    kind: u32,
    cx_pos: f64,
    cy_pos: f64,
    pointer: PointerDetails,
    mods: u32,
    ts: f64,
}

pub(self) struct CanvasState {
    source: SourceCanvasCache,
    compositor: ViewportCompositor,
    focus_handle: Option<FocusHandle>,
    focus_out_sub: Option<Subscription>,

    last_bridge_rev: u64,
    last_overlay_rev: u64,
    last_viewport_rev: u64,
    last_prop_zoom: f64,
    last_prop_rot: f64,
    pub(self) overlay: Option<OverlayData>,
    pub(self) marching_phase: f64,
    marching_last_tick: Instant,
    ants_timer_scheduled: bool,
    started_at: Instant,

    pub(self) canvas_width: u32,
    pub(self) canvas_height: u32,
    last_auto_fit_dims: (u32, u32),
    last_reported_viewport: (f64, f64, f64),
    pub(self) hover_view_pos: Option<(f64, f64)>,
    pub(self) hover_canvas_pos: Option<(f64, f64)>,
    pub(self) zoom: f64,
    pub(self) pan_x: f64,
    pub(self) pan_y: f64,
    pub(self) rotation_deg: f64,
    pub(self) show_pixel_grid: bool,
    pub(self) monochrome_preview: bool,
    pub(self) mirror_preview: bool,
    pub(self) canvas_filter_mode: i64,
    pub(self) modal_open: bool,
    pub(self) touch_drawing_enabled: bool,
    pub(self) stylus_pressure_enabled: bool,
    pub(self) block_ui_touch_while_drawing: bool,
    pub(self) is_dark: bool,
    last_dark_canvas_rgb: u32,
    last_dark_ruler_rgb: u32,

    pub(self) space_pressed: bool,
    modifiers: u32,
    active_button: Option<MouseButton>,
    pub(self) active_drawing: bool,
    last_contact_canvas_pos: Option<(f64, f64)>,
    /// Last time a pointer event was delivered to the canvas. While a drawing
    /// or navigation gesture is active and this is recent, paint keeps
    /// requesting animation frames instead of stopping after one coalesced
    /// pointer event, so low-rate devices do not cap the uncapped frame rate.
    last_pointer_input_at: std::cell::Cell<Option<Instant>>,
    pending_mouse_moves: Vec<PendingMouseMove>,
    /// Mouse pan deltas coalesced into one gesture update per painted frame.
    pending_pan_dx: f64,
    pending_pan_dy: f64,
    frame_chain_active: bool,
    last_pointer_was_mouse: bool,
    /// Owning window paired with `redraw_view`, captured during paint so
    /// tracked notifications only fire on the matching window.
    redraw_window_id: Option<gpui::WindowId>,
    /// Root view captured during paint so pointer/gesture-driven frames can
    /// issue `cx.notify_tracked(view)` (preserving Bern's `#[component(cached)]`
    /// subtrees) instead of an untracked `window.refresh()`.
    redraw_view: Option<gpui::EntityId>,
    pub(self) view_panning: bool,
    pub(self) view_rotating: bool,
    rotate_last_angle: Option<f64>,
    last_drag_x: f64,
    last_drag_y: f64,
    text_multiclick_active: bool,
    scroll_settle_gen: u64,

    // Text editing caret blink (530 ms)
    pub(self) caret_visible: bool,
    caret_blink_at: Instant,
    caret_timer_gen: u64,
    last_text_session_active: bool,
    last_text_session_seq: u64,
    last_text_caret_rev: u64,
    backend_reported: bool,
    ruler_top_image: Option<std::sync::Arc<gpui::RenderImage>>,
    ruler_left_image: Option<std::sync::Arc<gpui::RenderImage>>,
    ruler_cache_key: Option<vector_overlay::RulerCacheKey>,
}

impl CanvasState {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            source: SourceCanvasCache::new(),
            compositor: ViewportCompositor::new(),
            focus_handle: None,
            focus_out_sub: None,
            last_bridge_rev: 0,
            last_overlay_rev: 0,
            last_viewport_rev: 0,
            last_prop_zoom: -1.0,
            last_prop_rot: -9999.0,
            overlay: None,
            marching_phase: 0.0,
            marching_last_tick: now,
            ants_timer_scheduled: false,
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
            is_dark: true,
            last_dark_canvas_rgb: 0x282828,
            last_dark_ruler_rgb: 0x323232,
            space_pressed: false,
            modifiers: 0,
            active_button: None,
            active_drawing: false,
            last_contact_canvas_pos: None,
            last_pointer_input_at: std::cell::Cell::new(None),
            pending_mouse_moves: Vec::new(),
            pending_pan_dx: 0.0,
            pending_pan_dy: 0.0,
            frame_chain_active: false,
            last_pointer_was_mouse: false,
            redraw_window_id: None,
            redraw_view: None,
            view_panning: false,
            view_rotating: false,
            rotate_last_angle: None,
            last_drag_x: 0.0,
            last_drag_y: 0.0,
            text_multiclick_active: false,
            scroll_settle_gen: 0,
            caret_visible: true,
            caret_blink_at: now,
            caret_timer_gen: 0,
            last_text_session_active: false,
            last_text_session_seq: 0,
            last_text_caret_rev: 0,
            backend_reported: false,
            ruler_top_image: None,
            ruler_left_image: None,
            ruler_cache_key: None,
        }
    }

    fn now_ms(&self) -> f64 {
        self.started_at.elapsed().as_secs_f64() * 1000.0
    }

    /// Called when the canvas paint closure runs: bind the painted view entity
    /// to its owning `WindowId` for tracked invalidation.
    fn begin_canvas_frame(&mut self, window_id: gpui::WindowId, view: gpui::EntityId) {
        self.redraw_window_id = Some(window_id);
        self.redraw_view = Some(view);
    }

    fn flush_pending_mouse_moves(&mut self) {
        let pending = std::mem::take(&mut self.pending_mouse_moves);
        if pending.is_empty() {
            return;
        }
        // Resample active-drag mouse motion to one sample per painted frame
        // (the output cadence) by averaging the raw 1000 Hz reports inside the
        // frame. Forwarding every report made the cubic knot tangents follow
        // sensor/position ticks; averaging is a box prefilter before the
        // per-frame sample and keeps tablet input on its immediate path.
        let mut motion_count = 0usize;
        let mut sum_x = 0.0;
        let mut sum_y = 0.0;
        let mut last_motion: Option<PendingMouseMove> = None;
        // Hover is positional state, not stroke geometry: only the last raw
        // sample in the frame matters. Dispatching every 1000 Hz hover event
        // made the core rebuild the hover overlay multiple times per frame
        // and dropped idle/hover frame rate.
        let mut last_hover: Option<PendingMouseMove> = None;
        for item in pending {
            if item.kind == POINTER_MOVE {
                motion_count += 1;
                sum_x += item.cx_pos;
                sum_y += item.cy_pos;
                last_motion = Some(item);
            } else if item.kind == POINTER_HOVER {
                last_hover = Some(item);
            } else {
                let _ = native_bridge::dispatch_pointer_event_ext(
                    item.kind,
                    item.cx_pos,
                    item.cy_pos,
                    item.pointer.pressure,
                    item.pointer.tilt_x,
                    item.pointer.tilt_y,
                    item.pointer.rotation_deg,
                    item.pointer.device,
                    item.mods,
                    item.ts,
                );
            }
        }
        if let Some(last) = last_motion {
            let inv = 1.0 / motion_count as f64;
            let _ = native_bridge::dispatch_pointer_event_ext(
                POINTER_MOVE,
                sum_x * inv,
                sum_y * inv,
                last.pointer.pressure,
                last.pointer.tilt_x,
                last.pointer.tilt_y,
                last.pointer.rotation_deg,
                last.pointer.device,
                last.mods,
                last.ts,
            );
        }
        if let Some(hover) = last_hover {
            let _ = native_bridge::dispatch_pointer_event_ext(
                POINTER_HOVER,
                hover.cx_pos,
                hover.cy_pos,
                0.0,
                hover.pointer.tilt_x,
                hover.pointer.tilt_y,
                hover.pointer.rotation_deg,
                hover.pointer.device,
                hover.mods,
                hover.ts,
            );
        }
    }

    /// Dispatch accumulated mouse pan movement once per painted frame instead
    /// of forwarding every 1000 Hz pointer report to the core.
    fn flush_pending_pan(&mut self) {
        let dx = std::mem::take(&mut self.pending_pan_dx);
        let dy = std::mem::take(&mut self.pending_pan_dy);
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        if native_bridge::dispatch_gesture_at(GESTURE_PINCH_PAN_ROTATE, 1.0, 0.0, dx, dy, 0.0, 0.0)
        {
            self.sync_viewport_if_dirty(true);
        }
    }

    fn clear_pending_pan(&mut self) {
        self.pending_pan_dx = 0.0;
        self.pending_pan_dy = 0.0;
    }

    fn note_pointer_input(&self) {
        self.last_pointer_input_at.set(Some(Instant::now()));
    }

    fn pointer_gesture_is_active(&self) -> bool {
        self.active_drawing || self.view_panning || self.view_rotating
    }

    fn pointer_input_is_recent(&self) -> bool {
        const CONTINUOUS_INPUT_WINDOW: Duration = Duration::from_millis(120);
        self.last_pointer_input_at
            .get()
            .is_some_and(|at| at.elapsed() <= CONTINUOUS_INPUT_WINDOW)
    }

    fn continuous_input_active(&self) -> bool {
        // While an active gesture (drawing, panning, rotating) is in flight,
        // keep a tracked next-frame chain so both mouse and stylus drags
        // present every frame even across high-rate input gaps. Mouse hover
        // stays event-driven so its own tracked invalidations keep the canvas
        // at output cadence without burning idle frames or breaking cached
        // panel subtrees.
        let gesture_active = self.active_drawing || self.view_panning || self.view_rotating;
        self.pointer_input_is_recent()
            && (gesture_active || (!self.last_pointer_was_mouse && self.hover_view_pos.is_some()))
    }

    /// Resolve whether `window_id` has a registered tracked view target.
    fn tracked_redraw_view_for(&self, window_id: gpui::WindowId) -> Option<gpui::EntityId> {
        if self.redraw_window_id == Some(window_id) {
            self.redraw_view
        } else {
            None
        }
    }

    fn dispatch_canvas_redraw(
        &self,
        window_id: gpui::WindowId,
        notify_tracked: impl FnOnce(gpui::EntityId),
        refresh_window: impl FnOnce(),
    ) {
        if let Some(view) = self.tracked_redraw_view_for(window_id) {
            notify_tracked(view);
        } else {
            refresh_window();
        }
    }

    fn request_tracked_animation_frame(&self, window: &mut Window) {
        if let Some(view) = self.tracked_redraw_view_for(window.window_handle().window_id()) {
            window.on_next_frame(move |_, cx| cx.notify_tracked(view));
        } else {
            window.request_animation_frame();
        }
    }

    /// Schedule a canvas redraw for pointer/gesture updates.
    ///
    /// Calls `cx.notify_tracked(view)` only when `window` matches the
    /// `(redraw_window_id, redraw_view)` captured during paint so Bern's
    /// `#[component(cached)]` subtrees remain intact instead of being blown
    /// away by an untracked `window.refresh()`; falls back safely to
    /// `window.refresh()` before the first paint or on any other window.
    ///
    /// Intentionally does not gate invalidation with a manual boolean lock:
    /// GPUI's `WindowInvalidator` already coalesces repeated invalidations
    /// before the next frame, while letting every input event reach GPUI so
    /// `InputRateTracker` (ProMotion/VRR) ramps normally and redraws can never
    /// wedge permanently if a paint is skipped.
    fn request_canvas_redraw(&self, window: &mut Window, cx: &mut gpui::App) {
        self.note_pointer_input();
        self.dispatch_canvas_redraw(
            window.window_handle().window_id(),
            |view| cx.notify_tracked(view),
            || window.refresh(),
        );
    }

    fn reset_caret_blink(&mut self) {
        self.caret_visible = true;
        self.caret_blink_at = Instant::now();
    }

    /// Update Space-pan state without cancelling an ongoing pan drag.
    /// A pan drag finishes only on pointer up/cancel.
    fn sync_space_pan(&mut self, held: bool) {
        self.space_pressed = held;
    }

    /// Clear hover state on stylus proximity-out and notify core so any
    /// residual cursor/hover overlay is dismissed cleanly.
    fn dispatch_proximity_cancel(&mut self, pointer: PointerDetails) {
        self.hover_view_pos = None;
        self.hover_canvas_pos = None;
        let ts = self.now_ms();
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
        self.sync_overlay_if_dirty(false);
    }

    /// Space held while the canvas is focused temporarily pans with the Hand cursor.
    fn space_pan_active(&self) -> bool {
        self.space_pressed && !native_bridge::text_is_editing()
    }

    fn current_modifiers(&self) -> u32 {
        if self.space_pan_active() {
            self.modifiers | MOD_SPACE
        } else {
            self.modifiers
        }
    }

    fn active_tool_is(&self, tool: &str) -> bool {
        self.overlay.as_ref().is_some_and(|o| o.active_tool == tool)
    }

    fn viewport_paint_center(vw: f64, vh: f64) -> (f64, f64) {
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        (RULER_SIZE + paint_w * 0.5, RULER_SIZE + paint_h * 0.5)
    }

    pub(self) fn view_to_canvas(&self, vx: f64, vy: f64, vw: f64, vh: f64) -> (f64, f64) {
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

    pub(self) fn canvas_to_view(&self, px: f64, py: f64, vw: f64, vh: f64) -> (f64, f64) {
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

    pub(self) fn ruler_colors(&self) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
        let ruler_rgb = native_bridge::dark_ruler_bg_rgb();
        let rv = (ruler_rgb & 0xFF) as f32;
        let d_bg = rv / 255.0;
        let d_bd = (rv + 36.0).min(255.0) / 255.0;
        let d_mj = (rv + 64.0).min(255.0) / 255.0;
        let d_mn = (rv + 30.0).min(255.0) / 255.0;
        let d_tx = (rv + 128.0).min(255.0) / 255.0;

        if self.is_dark {
            (
                [d_bg, d_bg, d_bg],
                [d_bd, d_bd, d_bd],
                [d_mj, d_mj, d_mj],
                [d_mn, d_mn, d_mn],
                [d_tx, d_tx, d_tx],
            )
        } else {
            (
                [229.0 / 255.0, 229.0 / 255.0, 233.0 / 255.0],
                [188.0 / 255.0, 188.0 / 255.0, 198.0 / 255.0],
                [142.0 / 255.0, 142.0 / 255.0, 152.0 / 255.0],
                [184.0 / 255.0, 184.0 / 255.0, 194.0 / 255.0],
                [82.0 / 255.0, 82.0 / 255.0, 92.0 / 255.0],
            )
        }
    }

    pub(self) fn ruler_indicator_view_pos(&self, vw: f64, vh: f64) -> Option<(f64, f64)> {
        self.hover_view_pos.or_else(|| {
            self.overlay.as_ref().and_then(|ov| {
                if ov.cursor_visible {
                    Some(self.canvas_to_view(ov.cursor_x, ov.cursor_y, vw, vh))
                } else {
                    None
                }
            })
        })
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

    fn cursor_view_position(&self, vw: f64, vh: f64) -> Option<(f64, f64)> {
        self.hover_view_pos
            .filter(|_| !self.overlay.as_ref().is_some_and(|o| o.cursor_resizing))
            .or_else(|| {
                self.overlay.as_ref().and_then(|ov| {
                    if ov.cursor_visible {
                        Some(self.canvas_to_view(ov.cursor_x, ov.cursor_y, vw, vh))
                    } else {
                        None
                    }
                })
            })
    }

    /// Single source of truth for the canvas pointer. A frame renders either
    /// the platform cursor (hand, I-beam, resize, ...) or one self-drawn
    /// vector cursor (brush ring, crosshair), never both.
    pub(super) fn resolve_cursor(&self, vw: f64, vh: f64) -> ResolvedCursor {
        if self.modal_open {
            return ResolvedCursor::System(CursorStyle::Arrow);
        }
        if self.view_panning || self.view_rotating {
            return ResolvedCursor::System(CursorStyle::ClosedHand);
        }
        if self.space_pan_active() {
            return ResolvedCursor::System(CursorStyle::OpenHand);
        }
        if let Some(tp) = self
            .overlay
            .as_ref()
            .and_then(|o| o.text_preview.as_ref())
            .filter(|tp| tp.active)
        {
            let style = match tp.hover_cursor.as_str() {
                "move" | "rotate" => {
                    if self.active_drawing {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    }
                }
                "resize_ew" => CursorStyle::ResizeLeftRight,
                "resize_ns" => CursorStyle::ResizeUpDown,
                "resize_nwse" => CursorStyle::ResizeUpLeftDownRight,
                "resize_nesw" => CursorStyle::ResizeUpRightDownLeft,
                "crosshair" => CursorStyle::Crosshair,
                _ => {
                    if tp.vertical {
                        CursorStyle::IBeamCursorForVerticalLayout
                    } else {
                        CursorStyle::IBeam
                    }
                }
            };
            return ResolvedCursor::System(style);
        }
        let kind = self
            .overlay
            .as_ref()
            .map(|o| o.cursor_kind.as_str())
            .unwrap_or("brush");
        match kind {
            "hand" | "rotate" => ResolvedCursor::System(CursorStyle::OpenHand),
            "text" => {
                if self.is_hovering_active_text_bounds() {
                    ResolvedCursor::System(if self.active_drawing {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    })
                } else {
                    ResolvedCursor::System(CursorStyle::IBeam)
                }
            }
            "brush" | "crosshair" | "eyedropper" | "bucket" | "wand" => {
                let on_canvas = self.hover_view_pos.is_some()
                    || self.active_drawing
                    || self.overlay.as_ref().is_some_and(|o| o.cursor_resizing);
                if !on_canvas {
                    return ResolvedCursor::System(CursorStyle::Arrow);
                }
                let Some(pos) = self.cursor_view_position(vw, vh) else {
                    return ResolvedCursor::System(CursorStyle::Arrow);
                };
                let vector_kind = if kind == "brush" {
                    VectorCursorKind::Brush
                } else {
                    VectorCursorKind::Crosshair
                };
                let diameter = self
                    .overlay
                    .as_ref()
                    .map(|o| o.cursor_diameter)
                    .unwrap_or(0.0)
                    .max(0.0)
                    * self.zoom.max(0.05);
                ResolvedCursor::Vector {
                    kind: vector_kind,
                    pos,
                    diameter,
                }
            }
            _ => ResolvedCursor::System(CursorStyle::Arrow),
        }
    }

    fn apply_props_and_theme(&mut self, props: &Props, theme: &Theme) {
        if !self.backend_reported {
            self.backend_reported = true;
            native_bridge::set_render_backend_info("gpui", "GPUI RenderImage + Vector Overlay");
        }
        self.is_dark = theme.dark;
        if props.canvas_width > 0 {
            self.canvas_width = props.canvas_width as u32;
        }
        if props.canvas_height > 0 {
            self.canvas_height = props.canvas_height as u32;
        }
        let prop_zoom = props.zoom.max(0.05);
        let prop_rot = props.rotation_deg;
        let view_prop_changed = (prop_zoom - self.last_prop_zoom).abs() > 1e-6
            || (prop_rot - self.last_prop_rot).abs() > 1e-6;
        self.last_prop_zoom = prop_zoom;
        self.last_prop_rot = prop_rot;
        if self.overlay.is_none() {
            self.zoom = prop_zoom;
            self.rotation_deg = prop_rot;
        }
        self.show_pixel_grid = props.show_pixel_grid;
        self.monochrome_preview = props.monochrome_preview;
        self.mirror_preview = props.mirror_preview;
        self.touch_drawing_enabled = props.touch_drawing_enabled;
        self.stylus_pressure_enabled = props.stylus_pressure_enabled;
        self.block_ui_touch_while_drawing = props.block_ui_touch_while_drawing;
        self.canvas_filter_mode = props.canvas_filter_mode;
        if props.modal_open != self.modal_open {
            self.modal_open = props.modal_open;
            if self.modal_open {
                self.hover_view_pos = None;
                self.hover_canvas_pos = None;
                self.space_pressed = false;
                self.view_panning = false;
                self.view_rotating = false;
                self.clear_pending_pan();
            }
        }
        let _ = props.dark_brightness;

        // `sync_from_bridge` already tracks independent document, overlay, and
        // viewport revisions. Avoid forcing an overlay JSON re-parse on every
        // document revision; only force a lightweight viewport sync when view
        // props (zoom/rotation) changed directly.
        self.sync_from_bridge(false);
        if view_prop_changed {
            self.sync_viewport_if_dirty(true);
        }
    }

    fn report_viewport_size_if_needed(&mut self, vw: f64, vh: f64) {
        if !vw.is_finite() || !vh.is_finite() || vw < 1.0 || vh < 1.0 {
            return;
        }
        let r = RULER_SIZE;
        let (lw, lh, lr) = self.last_reported_viewport;
        if (vw - lw).abs() > 1e-3 || (vh - lh).abs() > 1e-3 || (r - lr).abs() > 1e-3 {
            self.last_reported_viewport = (vw, vh, r);
            native_bridge::dispatch_canvas_viewport_size(vw, vh, r);
        }
    }

    fn maybe_auto_fit_viewport(&mut self, vw: f64, vh: f64) {
        self.report_viewport_size_if_needed(vw, vh);
        let paint_w = vw - RULER_SIZE;
        let paint_h = vh - RULER_SIZE;
        if paint_w <= 64.0 || paint_h <= 64.0 {
            return;
        }
        let dims = (self.canvas_width, self.canvas_height);
        if self.last_auto_fit_dims == dims {
            return;
        }
        self.last_auto_fit_dims = dims;
        if native_bridge::dispatch_fit_view(paint_w, paint_h) {
            self.sync_overlay_if_dirty(true);
            self.sync_viewport_if_dirty(true);
        }
    }

    fn sync_viewport_if_dirty(&mut self, force: bool) -> bool {
        let vp_rev = native_bridge::current_viewport_revision();
        if !force && vp_rev == self.last_viewport_rev {
            return false;
        }
        let Some(vp) = native_bridge::read_viewport() else {
            return false;
        };
        self.zoom = vp.zoom.max(0.05);
        self.pan_x = vp.pan_x;
        self.pan_y = vp.pan_y;
        self.rotation_deg = vp.rotation_deg;
        if vp.canvas_w > 0 && vp.canvas_h > 0 {
            self.canvas_width = vp.canvas_w;
            self.canvas_height = vp.canvas_h;
        }
        self.show_pixel_grid = (vp.flags & native_bridge::VIEWPORT_FLAG_SHOW_PIXEL_GRID) != 0;
        self.mirror_preview = (vp.flags & native_bridge::VIEWPORT_FLAG_MIRROR_PREVIEW) != 0;
        self.monochrome_preview =
            (vp.flags & native_bridge::VIEWPORT_FLAG_BLACK_WHITE_PREVIEW) != 0;
        self.last_viewport_rev = vp.viewport_rev;
        true
    }

    fn sync_overlay_if_dirty(&mut self, force: bool) -> bool {
        let ov_rev = native_bridge::current_overlay_revision();
        if !force && self.overlay.is_some() && ov_rev == self.last_overlay_rev {
            return false;
        }
        let json = native_bridge::overlay_json_string();
        if json.is_empty() {
            return false;
        }
        if let Some(ov) = OverlayData::parse_json(&json) {
            self.zoom = ov.zoom.max(0.05);
            self.pan_x = ov.pan_x;
            self.pan_y = ov.pan_y;
            self.rotation_deg = ov.rotation_deg;
            self.mirror_preview = ov.mirror_preview;
            self.monochrome_preview = ov.black_white_preview;
            if ov.canvas_width > 0 && ov.canvas_height > 0 {
                self.canvas_width = ov.canvas_width;
                self.canvas_height = ov.canvas_height;
            }
            self.overlay = Some(ov);
            self.last_overlay_rev = ov_rev;
            true
        } else {
            false
        }
    }

    fn sync_from_bridge(&mut self, force: bool) {
        let rev = native_bridge::current_revision();
        let ov_rev = native_bridge::current_overlay_revision();
        let vp_rev = native_bridge::current_viewport_revision();
        let cur_canvas_rgb = native_bridge::dark_canvas_bg_rgb();
        let cur_ruler_rgb = native_bridge::dark_ruler_bg_rgb();
        self.last_dark_canvas_rgb = cur_canvas_rgb;
        self.last_dark_ruler_rgb = cur_ruler_rgb;

        if self.source.pull_dirty_if_needed() {
            self.canvas_width = self.source.width.max(1);
            self.canvas_height = self.source.height.max(1);
        }

        if force || rev != self.last_bridge_rev || ov_rev != self.last_overlay_rev {
            self.sync_overlay_if_dirty(force);
        }
        if force || rev != self.last_bridge_rev || vp_rev != self.last_viewport_rev {
            self.sync_viewport_if_dirty(force);
        }
        self.last_bridge_rev = rev;
    }

    fn has_marching_ants(&self) -> bool {
        self.overlay
            .as_ref()
            .is_some_and(|o| !o.selection_polygons.is_empty() || o.selection_preview.is_some())
    }

    fn advance_marching_ants(&mut self) -> bool {
        let now = Instant::now();
        if self.has_marching_ants() {
            let dt = now
                .saturating_duration_since(self.marching_last_tick)
                .as_secs_f64()
                .min(0.1);
            self.marching_last_tick = now;
            self.marching_phase = (self.marching_phase + dt * 14.0) % 12.0;
            true
        } else {
            self.marching_last_tick = now;
            false
        }
    }

    /// Synchronize text editing session lifecycle & caret blink state.
    /// Returns `(needs_focus, needs_blink_timer)`.
    fn sync_text_editing_state(&mut self) -> (bool, bool) {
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
        let active = native_bridge::text_is_editing() && tp_meta.is_some();

        if active {
            let (seq, caret_rev, has_sel, has_preedit) = tp_meta.unwrap();
            let newly_activated =
                !self.last_text_session_active || (seq != 0 && seq != self.last_text_session_seq);
            let mut needs_focus = false;
            if newly_activated {
                self.space_pressed = false;
                self.view_panning = false;
                self.last_text_session_active = true;
                self.last_text_session_seq = seq;
                self.last_text_caret_rev = caret_rev;
                self.reset_caret_blink();
                needs_focus = true;
            } else if caret_rev != self.last_text_caret_rev {
                self.last_text_caret_rev = caret_rev;
                self.reset_caret_blink();
            } else if has_sel && !has_preedit {
                self.caret_visible = true;
                self.caret_blink_at = Instant::now();
            } else if self.caret_blink_at.elapsed() >= CARET_BLINK_INTERVAL {
                self.caret_visible = !self.caret_visible;
                self.caret_blink_at = Instant::now();
            }
            let needs_blink = !has_sel || has_preedit;
            (needs_focus, needs_blink)
        } else {
            if self.last_text_session_active {
                self.last_text_session_active = false;
                self.last_text_session_seq = 0;
                self.last_text_caret_rev = 0;
                self.caret_visible = true;
            }
            (false, false)
        }
    }
}

thread_local! {
    static CANVAS_STATE: Rc<RefCell<CanvasState>> = Rc::new(RefCell::new(CanvasState::new()));
}

fn shared_state() -> Rc<RefCell<CanvasState>> {
    CANVAS_STATE.with(Rc::clone)
}

fn schedule_marching_ants_timer(state: &Rc<RefCell<CanvasState>>, cx: &mut gpui::App) {
    let should_spawn = {
        let mut st = state.borrow_mut();
        if st.ants_timer_scheduled {
            false
        } else {
            st.ants_timer_scheduled = true;
            true
        }
    };
    if !should_spawn {
        return;
    }
    let state_c = Rc::clone(state);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(MARCHING_ANTS_INTERVAL).await;
        let still_active = {
            let mut st = state_c.borrow_mut();
            st.ants_timer_scheduled = false;
            st.has_marching_ants()
        };
        if still_active {
            cx.update(|_| bern_gpui::redraw());
        }
    })
    .detach();
}

fn schedule_caret_blink_timer(state: &Rc<RefCell<CanvasState>>, cx: &mut gpui::App) {
    let (token, remaining) = {
        let mut st = state.borrow_mut();
        st.caret_timer_gen = st.caret_timer_gen.wrapping_add(1);
        let rem = CARET_BLINK_INTERVAL
            .saturating_sub(st.caret_blink_at.elapsed())
            .max(Duration::from_millis(16));
        (st.caret_timer_gen, rem)
    };
    let state_c = Rc::clone(state);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(remaining).await;
        let still_valid =
            state_c.borrow().caret_timer_gen == token && native_bridge::text_is_editing();
        if still_valid {
            cx.update(|_| bern_gpui::redraw());
        }
    })
    .detach();
}

fn schedule_scroll_settle(state: &Rc<RefCell<CanvasState>>, cx: &mut gpui::App) {
    let token = {
        let mut st = state.borrow_mut();
        st.scroll_settle_gen = st.scroll_settle_gen.wrapping_add(1);
        st.scroll_settle_gen
    };
    let state_c = Rc::clone(state);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SCROLL_SETTLE_DELAY).await;
        if state_c.borrow().scroll_settle_gen == token {
            let _ = native_bridge::dispatch_gesture_at(
                GESTURE_PINCH_PAN_ROTATE,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            );
            cx.update(|_| bern_gpui::redraw());
        }
    })
    .detach();
}

fn finish_text_mutation(state: &Rc<RefCell<CanvasState>>, changed: bool, window: &mut Window) {
    let mut st = state.borrow_mut();
    if changed {
        st.sync_from_bridge(false);
        let _ = st.sync_text_editing_state();
    } else {
        st.reset_caret_blink();
    }
    window.refresh();
}

fn handle_text_key_down(
    state: &Rc<RefCell<CanvasState>>,
    event: &KeyDownEvent,
    m: u32,
    window: &mut Window,
    cx: &mut gpui::App,
) -> bool {
    let mods = event.keystroke.modifiers;
    let primary = mods.secondary(cx);
    let shift = mods.shift;
    let alt = mods.alt;
    let key = event.keystroke.key.as_str();

    {
        state.borrow_mut().space_pressed = false;
    }

    // Primary+Alt+Arrows: letter spacing & line height
    if primary && alt {
        let spacing_action = match key {
            "left" => Some(TEXT_ACTION_DECREASE_LETTER_SPACING),
            "right" => Some(TEXT_ACTION_INCREASE_LETTER_SPACING),
            "up" => Some(TEXT_ACTION_DECREASE_LINE_HEIGHT),
            "down" => Some(TEXT_ACTION_INCREASE_LINE_HEIGHT),
            _ => None,
        };
        if let Some(act) = spacing_action {
            let changed = native_bridge::dispatch_text_key_action(act, m);
            finish_text_mutation(state, changed, window);
            return true;
        }
    }

    // Primary shortcuts (Cmd on macOS, Ctrl on Windows/Linux)
    if primary && !alt {
        if key == "enter" {
            let changed = native_bridge::dispatch_text_key_action(TEXT_ACTION_COMMIT, m);
            finish_text_mutation(state, changed, window);
            return true;
        }
        if shift {
            let shift_action = match key {
                "z" => Some(TEXT_ACTION_REDO),
                "<" | "," => Some(TEXT_ACTION_DECREASE_FONT_SIZE),
                ">" | "." => Some(TEXT_ACTION_INCREASE_FONT_SIZE),
                _ => None,
            };
            if let Some(act) = shift_action {
                let changed = native_bridge::dispatch_text_key_action(act, m);
                finish_text_mutation(state, changed, window);
                return true;
            }
        } else {
            match key {
                "a" => {
                    let changed =
                        native_bridge::dispatch_text_key_action(TEXT_ACTION_SELECT_ALL, m);
                    finish_text_mutation(state, changed, window);
                    return true;
                }
                "z" => {
                    let changed = native_bridge::dispatch_text_key_action(TEXT_ACTION_UNDO, m);
                    finish_text_mutation(state, changed, window);
                    return true;
                }
                "y" => {
                    let changed = native_bridge::dispatch_text_key_action(TEXT_ACTION_REDO, m);
                    finish_text_mutation(state, changed, window);
                    return true;
                }
                "b" => {
                    let changed =
                        native_bridge::dispatch_text_key_action(TEXT_ACTION_TOGGLE_BOLD, m);
                    finish_text_mutation(state, changed, window);
                    return true;
                }
                "i" => {
                    let changed =
                        native_bridge::dispatch_text_key_action(TEXT_ACTION_TOGGLE_ITALIC, m);
                    finish_text_mutation(state, changed, window);
                    return true;
                }
                "u" => {
                    let changed =
                        native_bridge::dispatch_text_key_action(TEXT_ACTION_TOGGLE_UNDERLINE, m);
                    finish_text_mutation(state, changed, window);
                    return true;
                }
                "c" => {
                    if let Some(selected) = native_bridge::dispatch_text_copy_selection(false)
                        && !selected.is_empty()
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(selected));
                    }
                    finish_text_mutation(state, false, window);
                    return true;
                }
                "x" => {
                    let cut_text = native_bridge::dispatch_text_copy_selection(true);
                    if let Some(ref selected) = cut_text
                        && !selected.is_empty()
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(selected.clone()));
                    }
                    finish_text_mutation(state, cut_text.is_some(), window);
                    return true;
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(text) = item.text()
                    {
                        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                        if !normalized.is_empty() {
                            let changed = native_bridge::dispatch_text_insert(&normalized);
                            finish_text_mutation(state, changed, window);
                        }
                    }
                    return true;
                }
                _ => {}
            }
        }
    }

    // Navigation and editing keys
    let nav_action = match key {
        "left" => Some(TEXT_ACTION_LEFT),
        "right" => Some(TEXT_ACTION_RIGHT),
        "up" => Some(TEXT_ACTION_UP),
        "down" => Some(TEXT_ACTION_DOWN),
        "home" => Some(if primary {
            TEXT_ACTION_DOC_START
        } else {
            TEXT_ACTION_HOME
        }),
        "end" => Some(if primary {
            TEXT_ACTION_DOC_END
        } else {
            TEXT_ACTION_END
        }),
        "backspace" => Some(TEXT_ACTION_BACKSPACE),
        "delete" => Some(TEXT_ACTION_DELETE),
        "enter" => Some(if primary {
            TEXT_ACTION_COMMIT
        } else {
            TEXT_ACTION_NEWLINE
        }),
        "tab" => Some(TEXT_ACTION_TAB),
        "escape" => Some(TEXT_ACTION_CANCEL),
        _ => None,
    };
    if let Some(act) = nav_action {
        let changed = native_bridge::dispatch_text_key_action(act, m);
        finish_text_mutation(state, changed, window);
        return true;
    }

    // Printable character insertion
    if !mods.control && !mods.platform {
        if let Some(ref ch_str) = event.keystroke.key_char {
            if !ch_str.is_empty() && !ch_str.chars().all(char::is_control) {
                let changed = native_bridge::dispatch_text_insert(ch_str);
                finish_text_mutation(state, changed, window);
                return true;
            }
        } else if key == "space" && !alt {
            let changed = native_bridge::dispatch_text_insert(" ");
            finish_text_mutation(state, changed, window);
            return true;
        }
    }

    // Swallow bare single-key presses while editing text so global tool shortcuts don't fire
    !mods.control && !mods.platform && !alt
}

pub fn render(props: Props, _actions: Actions, theme: Theme) -> impl IntoElement {
    let state = shared_state();
    let focus_handle = {
        let mut st = state.borrow_mut();
        st.apply_props_and_theme(&props, &theme);
        st.focus_handle.clone()
    };

    let state_pre = Rc::clone(&state);
    let state_paint = Rc::clone(&state);

    let canvas_el = gpui::canvas(
        move |bounds, window, cx| {
            if state_pre.borrow().focus_handle.is_none() {
                let fh = cx.focus_handle();
                let state_blur = Rc::clone(&state_pre);
                let focus_out_sub = window.on_focus_out(&fh, cx, move |_event, window, _cx| {
                    let mut st = state_blur.borrow_mut();
                    if st.space_pressed {
                        st.space_pressed = false;
                        window.refresh();
                    }
                });
                let mut st = state_pre.borrow_mut();
                st.focus_handle = Some(fh);
                st.focus_out_sub = Some(focus_out_sub);
                window.refresh();
            }
            let focus = state_pre.borrow().focus_handle.clone();
            let root_hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            let paint_w = (f32::from(bounds.size.width) as f64 - RULER_SIZE).max(0.0);
            let paint_h = (f32::from(bounds.size.height) as f64 - RULER_SIZE).max(0.0);
            let paint_bounds = Bounds::new(
                point(
                    bounds.origin.x + px(RULER_SIZE as f32),
                    bounds.origin.y + px(RULER_SIZE as f32),
                ),
                size(px(paint_w as f32), px(paint_h as f32)),
            );
            let paint_hitbox = window.insert_hitbox(paint_bounds, HitboxBehavior::Normal);
            (root_hitbox, paint_hitbox, paint_bounds, focus)
        },
        move |bounds, (root_hitbox, paint_hitbox, paint_bounds, focus_handle), window, cx| {
            let vw = (f32::from(bounds.size.width) as f64).max(1.0);
            let vh = (f32::from(bounds.size.height) as f64).max(1.0);
            let paint_w = (vw - RULER_SIZE).max(1.0);
            let paint_h = (vh - RULER_SIZE).max(1.0);
            let scale = (window.scale_factor() as f64).max(1.0);
            let (output_w, output_h) =
                compositor::composite_output_dimensions(paint_w, paint_h, scale);

            // 1. Frame tick, viewport sync, spray tick, dirty BGRA8 pull & tiled composite RenderImage
            let window_active = window.is_window_active();
            let (
                render_tiles,
                resolved_cursor,
                schedule_ants,
                schedule_caret,
                request_raf,
                focus_for_text,
            ) = {
                let mut st = state_paint.borrow_mut();
                if !window_active {
                    st.space_pressed = false;
                }
                st.frame_chain_active = false;
                st.begin_canvas_frame(window.window_handle().window_id(), window.current_view());
                st.flush_pending_mouse_moves();
                let ts = st.now_ms();
                native_bridge::frame_tick(ts);
                st.flush_pending_pan();
                st.maybe_auto_fit_viewport(vw, vh);

                let spraying = st.active_drawing && st.active_tool_is("spray");
                if spraying {
                    let _ = native_bridge::dispatch_spray_tick(ts);
                }

                st.sync_from_bridge(false);
                let ants_active = st.advance_marching_ants();
                let (needs_text_focus, needs_caret_blink) = st.sync_text_editing_state();

                let show_grid =
                    st.show_pixel_grid || st.overlay.as_ref().is_some_and(|o| o.pixel_grid_visible);
                let params = CompositeParams {
                    paint_w,
                    paint_h,
                    scale_factor: scale,
                    canvas_w: st.canvas_width.max(1),
                    canvas_h: st.canvas_height.max(1),
                    zoom: st.zoom.max(0.05),
                    pan_x: st.pan_x,
                    pan_y: st.pan_y,
                    rotation_deg: st.rotation_deg,
                    show_pixel_grid: show_grid,
                    filter_mode: st.canvas_filter_mode,
                    is_dark: st.is_dark,
                    dark_canvas_rgb: native_bridge::dark_canvas_bg_rgb(),
                };
                let CanvasState {
                    ref mut source,
                    ref mut compositor,
                    ..
                } = *st;
                let tiles = compositor.ensure_tiles(source, &params, window);
                let cursor = st.resolve_cursor(vw, vh);
                let continuous_input = st.continuous_input_active();
                (
                    tiles,
                    cursor,
                    ants_active,
                    needs_caret_blink,
                    spraying || continuous_input,
                    needs_text_focus,
                )
            };

            if let Some(ref fh) = focus_handle
                && (focus_for_text
                    || (window.focused(cx).is_none() && !native_bridge::text_is_editing()))
            {
                window.focus(fh, cx);
            }
            if request_raf {
                let mut st = state_paint.borrow_mut();
                st.frame_chain_active = true;
                st.request_tracked_animation_frame(window);
            } else {
                state_paint.borrow_mut().frame_chain_active = false;
            }
            if schedule_ants {
                schedule_marching_ants_timer(&state_paint, cx);
            }
            if schedule_caret {
                schedule_caret_blink_timer(&state_paint, cx);
            }

            // 2. Cursor styling over the paintable canvas area (rulers keep normal arrow cursor)
            match resolved_cursor {
                ResolvedCursor::Vector { .. } => window.set_cursor_hidden(&paint_hitbox),
                ResolvedCursor::System(style) => {
                    window.set_cursor_style(style, &paint_hitbox);
                }
            }

            // 3. Paint cached composited viewport tiles (clipped to paint_bounds)
            window.with_content_mask(
                Some(gpui::ContentMask {
                    bounds: paint_bounds,
                }),
                |window| {
                    for tile in render_tiles {
                        let tile_origin = point(
                            paint_bounds.origin.x + px(tile.x),
                            paint_bounds.origin.y + px(tile.y),
                        );
                        let tile_bounds = Bounds::new(tile_origin, size(px(tile.w), px(tile.h)));
                        let _ = window.paint_image(
                            tile_bounds,
                            tile_bounds,
                            Corners::default(),
                            tile.image,
                            0,
                            false,
                        );
                    }
                },
            );

            // 4. Paint crisp screen-space vector overlays, cursor, and 18px studio rulers
            {
                let mut st = state_paint.borrow_mut();
                vector_overlay::paint_vector_overlays_and_cursor(
                    &st,
                    resolved_cursor,
                    bounds,
                    vw,
                    vh,
                    window,
                );
                vector_overlay::paint_rulers(&mut st, bounds, vw, vh, window);
            }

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
                    st.last_pointer_was_mouse = pointer.device == DEVICE_MOUSE;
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
                    st.pending_mouse_moves.clear();
                    st.frame_chain_active = false;
                    if st.active_tool_is("spray") {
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
                    st.last_pointer_was_mouse = pointer.device == DEVICE_MOUSE;
                    st.note_pointer_input();
                    st.modifiers = modifiers_to_core_bits(event.modifiers);

                    if pointer.is_proximity_end() && st.active_button.is_none() {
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
                        st.hover_view_pos = Some((lx, ly));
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
                                        st.sync_viewport_if_dirty(true);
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
                                st.pending_mouse_moves.push(PendingMouseMove {
                                    kind: POINTER_MOVE,
                                    cx_pos,
                                    cy_pos,
                                    pointer,
                                    mods,
                                    ts,
                                });
                                cx.stop_propagation();
                                if !st.frame_chain_active {
                                    st.request_canvas_redraw(window, cx);
                                }
                                return;
                            }
                            let changed = native_bridge::dispatch_pointer_event_ext(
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
                            if changed {
                                st.request_canvas_redraw(window, cx);
                            }
                            return;
                        }
                    }

                    // Hover path (occlusion-aware via root hitbox)
                    if hitbox.is_hovered(window) {
                        st.hover_view_pos = hover_pos_in_paint_area(lx, ly, vw, vh);
                        let (cx_pos, cy_pos) = st.view_to_canvas(lx, ly, vw, vh);
                        st.hover_canvas_pos = st.hover_view_pos.map(|_| (cx_pos, cy_pos));
                        let mods = st.current_modifiers();
                        let ts = st.now_ms();
                        if pointer.device == DEVICE_MOUSE {
                            st.pending_mouse_moves.push(PendingMouseMove {
                                kind: POINTER_HOVER,
                                cx_pos,
                                cy_pos,
                                pointer,
                                mods,
                                ts,
                            });
                            if !st.frame_chain_active {
                                st.request_canvas_redraw(window, cx);
                            }
                        } else {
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
                    st.last_pointer_was_mouse = pointer.device == DEVICE_MOUSE;
                    st.note_pointer_input();
                    let Some(active_btn) = st.active_button else {
                        return;
                    };
                    if active_btn != event.button {
                        return;
                    }
                    st.modifiers = modifiers_to_core_bits(event.modifiers);
                    st.flush_pending_mouse_moves();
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

            // Keyboard events are registered on the focused container below:
            // GPUI dispatches key events along the focus path (focused node ->
            // root), so listeners attached to the child canvas node never fire.
        },
    )
    .size_full();

    let key_state = Rc::clone(&state);
    let key_up_state = Rc::clone(&state);
    let mod_state = Rc::clone(&state);

    let mut container = div().size_full();
    if let Some(ref fh) = focus_handle {
        container = container.track_focus(fh);
    }
    container = container
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let mods = event.keystroke.modifiers;
            let m = modifiers_to_core_bits(mods);
            key_state.borrow_mut().modifiers = m;

            if native_bridge::text_is_editing() {
                if handle_text_key_down(&key_state, event, m, window, cx) {
                    cx.stop_propagation();
                }
            } else if event.keystroke.key == "space" && !mods.control && !mods.alt && !mods.platform
            {
                // Key repeat delivers repeated space-down events while panning.
                // Only the first press changes state; refreshing for every repeat
                // steals frame time from Space + drag.
                let mut st = key_state.borrow_mut();
                if !st.space_pressed {
                    st.space_pressed = true;
                    st.request_canvas_redraw(window, cx);
                }
                cx.stop_propagation();
            }
        })
        .on_key_up(move |event: &KeyUpEvent, window, cx| {
            let m = modifiers_to_core_bits(event.keystroke.modifiers);
            let mut st = key_up_state.borrow_mut();
            st.modifiers = m;
            if event.keystroke.key == "space" {
                st.sync_space_pan(false);
                st.request_canvas_redraw(window, cx);
            }
        })
        .on_modifiers_changed(move |event: &ModifiersChangedEvent, _, _| {
            mod_state.borrow_mut().modifiers = modifiers_to_core_bits(event.modifiers);
        });
    container.child(canvas_el)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(device: StylusDevice, phase: StylusPhase) -> gpui::StylusSample {
        gpui::StylusSample {
            device,
            phase,
            pressure: 0.6,
            tilt_x: 0.25,
            tilt_y: -0.5,
            rotation_deg: 45.0,
            distance: 0.3,
        }
    }

    #[test]
    fn pen_sample_carries_clamped_pressure_tilt_and_rotation() {
        let mut s = sample(StylusDevice::Pen, StylusPhase::Move);
        s.pressure = 1.5;
        s.tilt_x = -2.0;
        s.tilt_y = 0.5;
        let details = PointerDetails::from_sample(s);
        assert_eq!(details.pressure, 1.0);
        assert_eq!(details.tilt_x, -1.0);
        assert_eq!(details.tilt_y, 0.5);
        assert_eq!(details.rotation_deg, 45.0);
        assert_eq!(details.device, DEVICE_STYLUS);
        assert!(details.is_stylus);
        assert_eq!(details.phase, Some(StylusPhase::Move));
        assert!(!details.is_proximity_end());
    }

    #[test]
    fn eraser_and_mouse_samples_map_to_their_devices() {
        let eraser = PointerDetails::from_sample(sample(StylusDevice::Eraser, StylusPhase::Down));
        assert_eq!(eraser.device, DEVICE_STYLUS_ERASER);
        assert!(eraser.is_stylus);

        let mouse = PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
        assert_eq!(mouse.device, DEVICE_MOUSE);
        assert_eq!(mouse.pressure, 1.0);
        assert_eq!(mouse.tilt_x, 0.0);
        assert_eq!(mouse.tilt_y, 0.0);
        assert_eq!(mouse.rotation_deg, 0.0);
        assert!(!mouse.is_stylus);
        assert_eq!(mouse.phase, Some(StylusPhase::Hover));
    }

    #[test]
    fn only_stylus_proximity_out_ends_proximity() {
        let out = PointerDetails::from_sample(sample(StylusDevice::Pen, StylusPhase::ProximityOut));
        assert!(out.is_proximity_end());
        for phase in [
            StylusPhase::Hover,
            StylusPhase::Down,
            StylusPhase::Move,
            StylusPhase::Up,
        ] {
            let pen = PointerDetails::from_sample(sample(StylusDevice::Pen, phase));
            assert!(!pen.is_proximity_end());
        }
        // Tablet Mouse-class tools (Wayland cursor/lens/finger, X11 cursor)
        // still report proximity-out with DEVICE_MOUSE and must end hover.
        let mouse_out =
            PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::ProximityOut));
        assert_eq!(mouse_out.device, DEVICE_MOUSE);
        assert!(mouse_out.is_proximity_end());
        for phase in [
            StylusPhase::Hover,
            StylusPhase::Down,
            StylusPhase::Move,
            StylusPhase::Up,
        ] {
            let mouse = PointerDetails::from_sample(sample(StylusDevice::Mouse, phase));
            assert!(!mouse.is_proximity_end());
        }
    }

    fn brush_cursor_state() -> CanvasState {
        let mut st = CanvasState::new();
        st.overlay = OverlayData::parse_json(r#"{"cursor_kind":"brush","cursor":{"diameter":20}}"#);
        st.hover_view_pos = Some((100.0, 120.0));
        st.zoom = 2.0;
        st
    }

    #[test]
    fn non_finite_stylus_sample_values_fallback_to_zero() {
        let mut s = sample(StylusDevice::Pen, StylusPhase::Move);
        s.pressure = f32::NAN;
        s.tilt_x = f32::INFINITY;
        s.tilt_y = f32::NEG_INFINITY;
        s.rotation_deg = f32::NAN;
        let details = PointerDetails::from_sample(s);
        assert_eq!(details.pressure, 0.0);
        assert_eq!(details.tilt_x, 0.0);
        assert_eq!(details.tilt_y, 0.0);
        assert_eq!(details.rotation_deg, 0.0);
    }

    #[test]
    fn cursor_resolution_is_exclusive_between_system_and_vector() {
        let mut st = brush_cursor_state();
        match st.resolve_cursor(800.0, 600.0) {
            ResolvedCursor::Vector {
                kind: VectorCursorKind::Brush,
                pos: (x, y),
                diameter,
            } => {
                assert_eq!((x, y), (100.0, 120.0));
                assert_eq!(diameter, 40.0);
            }
            other => panic!("brush must resolve to one vector ring, got {other:?}"),
        }

        // Holding Space replaces the vector ring with the platform hand; it
        // must not return a vector variant at the same time.
        st.sync_space_pan(true);
        assert!(matches!(
            st.resolve_cursor(800.0, 600.0),
            ResolvedCursor::System(CursorStyle::OpenHand)
        ));

        // A pan drag is always the platform closed hand, even if Space is
        // released mid-drag.
        st.view_panning = true;
        st.sync_space_pan(false);
        assert!(matches!(
            st.resolve_cursor(800.0, 600.0),
            ResolvedCursor::System(CursorStyle::ClosedHand)
        ));
    }

    #[test]
    fn missing_vector_cursor_position_falls_back_to_system_arrow() {
        let mut st = brush_cursor_state();
        st.hover_view_pos = None;
        st.active_drawing = true;
        assert!(matches!(
            st.resolve_cursor(800.0, 600.0),
            ResolvedCursor::System(CursorStyle::Arrow)
        ));

        // Even while cursor_resizing is active, if overlay has no visible cursor
        // coordinates, we must not hide the OS cursor without a drawable ring.
        let mut resizing = CanvasState::new();
        resizing.overlay = OverlayData::parse_json(
            r#"{"cursor_kind":"brush","cursor":{"diameter":20,"visible":false,"resizing":true}}"#,
        );
        resizing.hover_view_pos = Some((100.0, 120.0));
        assert!(matches!(
            resizing.resolve_cursor(800.0, 600.0),
            ResolvedCursor::System(CursorStyle::Arrow)
        ));
    }

    #[test]
    fn continuous_frames_require_active_gesture_and_recent_input() {
        let mut st = CanvasState::new();
        assert!(!st.pointer_input_is_recent());
        st.note_pointer_input();
        assert!(st.pointer_input_is_recent());
        assert!(!st.pointer_gesture_is_active());

        st.active_drawing = true;
        assert!(st.pointer_gesture_is_active());
        st.last_pointer_input_at
            .set(Some(Instant::now() - Duration::from_millis(121)));
        assert!(!st.pointer_input_is_recent());

        st.active_drawing = false;
        st.view_panning = true;
        st.note_pointer_input();
        assert!(st.pointer_gesture_is_active());

        st.view_panning = false;
        st.hover_view_pos = Some((10.0, 20.0));
        assert!(st.continuous_input_active());
        st.last_pointer_input_at
            .set(Some(Instant::now() - Duration::from_millis(121)));
        assert!(!st.continuous_input_active());
    }

    #[test]
    fn mouse_hover_stays_event_driven_while_gestures_use_frame_chain() {
        let mut st = CanvasState::new();
        st.last_pointer_was_mouse = true;
        st.note_pointer_input();
        st.view_panning = true;
        assert!(st.continuous_input_active());

        st.view_panning = false;
        st.hover_view_pos = Some((10.0, 20.0));
        assert!(!st.continuous_input_active());

        st.hover_view_pos = None;
        st.active_drawing = true;
        assert!(st.continuous_input_active());
        st.last_pointer_input_at
            .set(Some(Instant::now() - Duration::from_millis(121)));
        assert!(!st.continuous_input_active());

        st.note_pointer_input();
        st.active_drawing = false;
        st.hover_view_pos = Some((10.0, 20.0));
        assert!(!st.continuous_input_active());

        st.last_pointer_was_mouse = false;
        assert!(st.continuous_input_active());
    }

    #[test]
    fn canvas_redraw_falls_back_to_window_refresh_before_first_paint() {
        let st = CanvasState::new();
        let win_a = gpui::WindowId::from(1);
        let mut notified = Vec::new();
        let mut refreshed = 0usize;

        st.dispatch_canvas_redraw(win_a, |view| notified.push(view), || refreshed += 1);

        assert!(notified.is_empty());
        assert_eq!(refreshed, 1);
        assert_eq!(st.tracked_redraw_view_for(win_a), None);
    }

    #[test]
    fn canvas_redraw_uses_tracked_notify_only_for_matching_window() {
        let _: fn(&mut CanvasState, gpui::WindowId, gpui::EntityId) =
            CanvasState::begin_canvas_frame;
        let _: fn(&CanvasState, &mut Window, &mut gpui::App) = CanvasState::request_canvas_redraw;

        let mut st = CanvasState::new();
        let win_a = gpui::WindowId::from(1);
        let win_b = gpui::WindowId::from(2);
        let view_a = gpui::EntityId::from(10);
        let view_b = gpui::EntityId::from(20);

        st.begin_canvas_frame(win_a, view_a);
        assert_eq!(st.tracked_redraw_view_for(win_a), Some(view_a));
        assert_eq!(st.tracked_redraw_view_for(win_b), None);

        // Same window: every request reaches GPUI's tracked invalidation path
        // (no manual boolean lock suppressing repeated input notifications).
        let mut notified = Vec::new();
        let mut refreshed = 0usize;
        for _ in 0..3 {
            st.dispatch_canvas_redraw(win_a, |view| notified.push(view), || refreshed += 1);
        }
        assert_eq!(notified, vec![view_a, view_a, view_a]);
        assert_eq!(refreshed, 0);

        // Cross-window request must fall back safely to `window.refresh()`.
        st.dispatch_canvas_redraw(win_b, |view| notified.push(view), || refreshed += 1);
        assert_eq!(notified.len(), 3);
        assert_eq!(refreshed, 1);

        // Painting on another window rebinds the tracked pair to that window.
        st.begin_canvas_frame(win_b, view_b);
        notified.clear();
        refreshed = 0;
        st.dispatch_canvas_redraw(win_b, |view| notified.push(view), || refreshed += 1);
        st.dispatch_canvas_redraw(win_a, |view| notified.push(view), || refreshed += 1);
        assert_eq!(notified, vec![view_b]);
        assert_eq!(refreshed, 1);
    }

    #[test]
    fn pending_pan_delta_accumulates_and_clears_coalesced_mouse_motion() {
        let mut st = CanvasState::new();
        st.pending_pan_dx += 3.5;
        st.pending_pan_dy -= 1.25;
        st.pending_pan_dx += -0.5;
        st.pending_pan_dy += 2.0;
        assert_eq!(st.pending_pan_dx, 3.0);
        assert_eq!(st.pending_pan_dy, 0.75);
        st.clear_pending_pan();
        assert_eq!(st.pending_pan_dx, 0.0);
        assert_eq!(st.pending_pan_dy, 0.0);
        // Zero pending delta is a no-op and must not touch bridge state.
        st.flush_pending_pan();
        assert_eq!(st.pending_pan_dx, 0.0);
        assert_eq!(st.pending_pan_dy, 0.0);
    }

    #[test]
    fn releasing_space_does_not_cancel_an_ongoing_pan_drag() {
        let mut st = brush_cursor_state();
        st.sync_space_pan(true);
        st.view_panning = true;

        st.sync_space_pan(false);
        assert!(st.view_panning, "Space release must not end the pan drag");
        assert!(matches!(
            st.resolve_cursor(800.0, 600.0),
            ResolvedCursor::System(CursorStyle::ClosedHand)
        ));

        // Only the pointer-up path clears view_panning; the cursor then
        // returns to the brush ring.
        st.view_panning = false;
        assert!(matches!(
            st.resolve_cursor(800.0, 600.0),
            ResolvedCursor::Vector {
                kind: VectorCursorKind::Brush,
                ..
            }
        ));
    }
}
