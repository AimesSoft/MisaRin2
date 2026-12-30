// Co-located GPUI native high-refresh painting canvas surface (`id: canvas_surface`).
// Calls `misa_rin_core::native_bridge` directly in-process and renders via a
// cached viewport `gpui::RenderImage` plus crisp GPU vector overlays and rulers.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{
    self, Bounds, Corners, CursorStyle, FocusHandle, HitboxBehavior, InteractiveElement as _,
    IntoElement, KeyDownEvent, KeyUpEvent, ModifiersChangedEvent, MouseButton, ParentElement as _,
    Pixels, Styled as _, Subscription, Window, div, point, px, size,
};
#[cfg(test)]
use bern_gpui::gpui::{StylusDevice, StylusPhase};
use misa_rin_core::core_state::{
    DEVICE_MOUSE, GESTURE_PINCH_PAN_ROTATE, MOD_ALT, MOD_SECONDARY, MOD_SPACE, POINTER_CANCEL,
    POINTER_HOVER, POINTER_MOVE,
};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[path = "canvas.gpui/chrome.rs"]
mod chrome;
#[path = "canvas.gpui/compositor.rs"]
mod compositor;
#[path = "canvas.gpui/input.rs"]
mod input;
#[path = "canvas.gpui/overlay_model.rs"]
mod overlay_model;
#[path = "canvas.gpui/pointer_events.rs"]
mod pointer_events;
#[path = "canvas.gpui/vector_overlay.rs"]
mod vector_overlay;

use chrome::{
    CanvasChrome, active_drawing_gpu_enabled, frame_profile_enabled, frame_profile_record,
    paint_gpu_frame,
};
use compositor::{CanvasFrame, CompositeParams, SourceCanvasCache, ViewportCompositor};
use input::{
    CARET_BLINK_INTERVAL, MARCHING_ANTS_INTERVAL, PendingMouseMove, PointerDetails, ResolvedCursor,
    VectorCursorKind, coalesce_pending_mouse_moves, handle_text_key_down, hover_pos_in_paint_area,
    modifiers_to_core_bits, schedule_caret_blink_timer, schedule_marching_ants_timer,
};
#[cfg(test)]
use input::{MOUSE_ARC_STEP_PX, MOUSE_FAST_FLICK_THRESHOLD_PX};
use overlay_model::OverlayData;

pub(self) const RULER_SIZE: f64 = 18.0;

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
    /// Set on window pointer leave so stale overlay-cursor positions cannot
    /// keep drawing the ruler indicator or vector cursor while outside.
    pointer_outside_window: bool,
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
    chrome: CanvasChrome,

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
    /// Last dispatched logical view position for an active mouse drag, used as
    /// the display-space anchor for fast-flick arc-length sampling.
    last_mouse_stroke_view_pos: Option<(f64, f64)>,
    /// Pointer pan deltas coalesced into one gesture update per painted frame.
    pending_pan_dx: f64,
    pending_pan_dy: f64,
    /// Pointer rotation delta (radians) coalesced into one gesture update per painted frame.
    pending_rotate_rad: f64,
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
    ruler_glyphs: Option<vector_overlay::RulerGlyphCache>,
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
            pointer_outside_window: false,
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
            chrome: CanvasChrome::neutral(true),
            space_pressed: false,
            modifiers: 0,
            active_button: None,
            active_drawing: false,
            last_contact_canvas_pos: None,
            last_pointer_input_at: std::cell::Cell::new(None),
            pending_mouse_moves: Vec::new(),
            last_mouse_stroke_view_pos: None,
            pending_pan_dx: 0.0,
            pending_pan_dy: 0.0,
            pending_rotate_rad: 0.0,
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
            ruler_glyphs: None,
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

    fn clear_pending_mouse_moves(&mut self) {
        self.pending_mouse_moves.clear();
    }

    fn is_freehand_mouse_move(&self, mods: u32) -> bool {
        if !native_bridge::is_freehand_stroke_active() {
            return false;
        }
        if (mods & MOD_SPACE) != 0 {
            return false;
        }
        let alt_or_secondary = (mods & (MOD_ALT | MOD_SECONDARY)) != 0;
        if alt_or_secondary && !self.active_tool_is("selection_pen") {
            return false;
        }
        if let Some(ov) = self.overlay.as_ref() {
            if ov.cursor_resizing || ov.free_transform_corners.is_some() {
                return false;
            }
            if !matches!(
                ov.active_tool.as_str(),
                "pen"
                    | "eraser"
                    | "intersect_eraser"
                    | "spray"
                    | "scatter"
                    | "smudge"
                    | "grab"
                    | "liquify"
                    | "selection_pen"
            ) {
                return false;
            }
        }
        true
    }

    fn flush_pending_mouse_moves_with(&mut self, mut dispatch: impl FnMut(PendingMouseMove)) {
        if self.pending_mouse_moves.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_mouse_moves);
        let mut coalesced = Vec::with_capacity(pending.len().min(16));
        coalesce_pending_mouse_moves(
            &pending,
            &mut self.last_mouse_stroke_view_pos,
            &mut coalesced,
        );
        for item in coalesced {
            dispatch(item);
        }
    }

    fn flush_pending_mouse_moves(&mut self) {
        self.flush_pending_mouse_moves_with(|item| {
            let pressure = if item.kind == POINTER_HOVER {
                0.0
            } else {
                item.pointer.pressure
            };
            let _ = native_bridge::dispatch_pointer_event_ext(
                item.kind,
                item.cx_pos,
                item.cy_pos,
                pressure,
                item.pointer.tilt_x,
                item.pointer.tilt_y,
                item.pointer.rotation_deg,
                item.pointer.device,
                item.mods,
                item.ts,
            );
        });
    }

    fn invalidate_pending_mouse_moves_on_bridge_change(
        &mut self,
        bridge_rev_changed: bool,
        tool_changed: bool,
        dims_changed: bool,
    ) {
        if tool_changed
            || dims_changed
            || (bridge_rev_changed && !self.pending_mouse_moves.is_empty())
        {
            self.clear_pending_mouse_moves();
            self.last_mouse_stroke_view_pos = None;
        }
    }

    fn set_modal_open(&mut self, open: bool) {
        if open != self.modal_open {
            self.modal_open = open;
            if self.modal_open {
                self.clear_pending_mouse_moves();
                self.last_mouse_stroke_view_pos = None;
                self.hover_view_pos = None;
                self.hover_canvas_pos = None;
                self.space_pressed = false;
                self.view_panning = false;
                self.view_rotating = false;
                self.rotate_last_angle = None;
                self.clear_pending_pan();
                self.clear_pending_rotate();
            }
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

    /// Dispatch accumulated canvas rotation delta once per painted frame.
    fn flush_pending_rotate(&mut self) {
        let d_angle = std::mem::take(&mut self.pending_rotate_rad);
        if d_angle.abs() <= 1e-6 {
            return;
        }
        if native_bridge::dispatch_gesture_at(
            GESTURE_PINCH_PAN_ROTATE,
            1.0,
            d_angle,
            0.0,
            0.0,
            0.0,
            0.0,
        ) {
            self.sync_viewport_if_dirty(true);
        }
    }

    fn clear_pending_rotate(&mut self) {
        self.pending_rotate_rad = 0.0;
    }

    fn note_pointer_input(&self) {
        self.last_pointer_input_at.set(Some(Instant::now()));
    }

    fn note_pointer_entered_window(&mut self) {
        self.pointer_outside_window = false;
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
        // While an active gesture (drawing, panning, rotating) is in flight or
        // the pointer is hovering/moving over the canvas, keep a tracked
        // next-frame chain so both the canvas and the ruler position indicator
        // follow every frame even when input events arrive unevenly. The chain
        // stops 120 ms after the last pointer movement and when hover is gone.
        let gesture_active = self.pointer_gesture_is_active();
        self.pointer_input_is_recent() && (gesture_active || self.hover_view_pos.is_some())
    }

    /// Whether this painted frame must schedule the next tracked frame.
    /// Spraying sustains its own cadence while the tool is held; otherwise
    /// recent pointer input with an active gesture or hover chains frames.
    fn frame_chain_requested(&self, spraying: bool) -> bool {
        spraying || self.continuous_input_active()
    }

    /// Clear hover tracking when the pointer leaves the window. Returns `true`
    /// when visible hover state changed and the canvas should redraw once.
    /// Active drags keep their queued stroke samples and are not cancelled.
    fn clear_hover_on_pointer_exit(&mut self, pointer: PointerDetails) -> bool {
        let was_outside = self.pointer_outside_window;
        self.pointer_outside_window = true;
        let had_hover = self.hover_view_pos.is_some() || self.hover_canvas_pos.is_some();
        let had_overlay_cursor = !was_outside
            && self
                .overlay
                .as_ref()
                .is_some_and(|overlay| overlay.cursor_visible || overlay.cursor_resizing);
        self.hover_view_pos = None;
        self.hover_canvas_pos = None;
        if self.active_button.is_some() {
            return had_hover || had_overlay_cursor;
        }
        let had_pending_hover = self
            .pending_mouse_moves
            .iter()
            .any(|item| item.kind == POINTER_HOVER);
        self.clear_pending_mouse_moves();
        self.last_mouse_stroke_view_pos = None;
        if !had_hover && !had_pending_hover && !had_overlay_cursor {
            return false;
        }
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
        true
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
        self.clear_pending_mouse_moves();
        self.last_mouse_stroke_view_pos = None;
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
        let f = |c: [u8; 3]| {
            [
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
            ]
        };
        (
            f(self.chrome.ruler_bg),
            f(self.chrome.ruler_border),
            f(self.chrome.ruler_major),
            f(self.chrome.ruler_minor),
            f(self.chrome.ruler_text),
        )
    }

    pub(self) fn ruler_indicator_view_pos(&self, vw: f64, vh: f64) -> Option<(f64, f64)> {
        if self.pointer_outside_window {
            return None;
        }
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
        if self.pointer_outside_window {
            return None;
        }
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
                let live_diam = native_bridge::live_brush_cursor_diameter() as f64;
                let base_diam = self
                    .overlay
                    .as_ref()
                    .map(|o| o.cursor_diameter)
                    .unwrap_or(0.0);
                let canvas_diam = if live_diam.is_finite() && live_diam > 0.0 {
                    live_diam
                } else {
                    base_diam
                };
                let diameter = canvas_diam.max(0.0) * self.zoom.max(0.05);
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
        self.set_modal_open(props.modal_open);
        let _ = props.dark_brightness;

        // `sync_from_bridge` already tracks independent document, overlay, and
        // viewport revisions. Avoid forcing an overlay JSON re-parse on every
        // document revision; only force a lightweight viewport sync when view
        // props (zoom/rotation) changed directly.
        self.sync_from_bridge(false);
        self.chrome = if props.system_dynamic_color {
            CanvasChrome::from_theme(theme)
        } else {
            CanvasChrome::neutral(self.is_dark)
        };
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
        let prev_tool = self.overlay.as_ref().map(|o| o.active_tool.clone());
        let prev_dims = (self.canvas_width, self.canvas_height);
        let bridge_rev_changed =
            rev != self.last_bridge_rev && (self.last_bridge_rev != 0 || self.overlay.is_some());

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
        let next_tool = self.overlay.as_ref().map(|o| o.active_tool.as_str());
        let tool_changed = prev_tool.is_some() && prev_tool.as_deref() != next_tool;
        let dims_changed = prev_dims != (self.canvas_width, self.canvas_height);
        self.invalidate_pending_mouse_moves_on_bridge_change(
            bridge_rev_changed,
            tool_changed,
            dims_changed,
        );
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

pub fn render(props: Props, _actions: Actions, theme: Theme) -> impl IntoElement {
    bern_gpui::set_tooltips_enabled(props.show_tooltips);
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
            let profile_enabled = frame_profile_enabled();
            let frame_start = profile_enabled.then(Instant::now);
            let mut profile_sync_done: Option<Instant> = None;
            let mut profile_comp_done: Option<Instant> = None;

            // 1. Frame tick, viewport sync, spray tick, dirty BGRA8 pull & tiled composite RenderImage
            let window_active = window.is_window_active();
            let (
                canvas_frame,
                frame_params,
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
                st.begin_canvas_frame(window.window_handle().window_id(), window.current_view());
                st.flush_pending_mouse_moves();
                let ts = st.now_ms();
                native_bridge::set_display_refresh_hz(
                    window
                        .refresh_interval(cx)
                        .map(|interval| 1.0 / interval.as_secs_f64()),
                );
                native_bridge::set_presented_fps(window.presented_fps());
                native_bridge::frame_tick(ts);
                st.flush_pending_pan();
                st.flush_pending_rotate();
                st.maybe_auto_fit_viewport(vw, vh);

                let spraying = st.active_drawing
                    && (st.active_tool_is("spray") || st.active_tool_is("scatter"));
                if spraying {
                    let _ = native_bridge::dispatch_spray_tick(ts);
                }

                st.sync_from_bridge(false);
                let ants_active = st.advance_marching_ants();
                let (needs_text_focus, needs_caret_blink) = st.sync_text_editing_state();
                if profile_enabled {
                    profile_sync_done = Some(Instant::now());
                }

                let show_grid = st.show_pixel_grid;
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
                    backdrop_rgb: st.chrome.backdrop_rgb(),
                    paper_border_rgb: st.chrome.paper_border_rgb(),
                };
                let allow_gpu = !st.mirror_preview
                    && !st.monochrome_preview
                    && (!st.active_drawing || active_drawing_gpu_enabled());
                let CanvasState {
                    ref mut source,
                    ref mut compositor,
                    ..
                } = *st;
                let frame = compositor.render_frame(source, &params, allow_gpu, window);
                if profile_enabled {
                    profile_comp_done = Some(Instant::now());
                }
                let cursor = st.resolve_cursor(vw, vh);
                let request_raf = st.frame_chain_requested(spraying);
                (
                    frame,
                    params,
                    cursor,
                    ants_active,
                    needs_caret_blink,
                    request_raf,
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
                state_paint.borrow().request_tracked_animation_frame(window);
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
                |window| match canvas_frame {
                    CanvasFrame::Cpu(tiles) => {
                        for tile in tiles {
                            let tile_origin = point(
                                paint_bounds.origin.x + px(tile.x),
                                paint_bounds.origin.y + px(tile.y),
                            );
                            let tile_bounds =
                                Bounds::new(tile_origin, size(px(tile.w), px(tile.h)));
                            let _ = window.paint_image(
                                tile_bounds,
                                tile_bounds,
                                Corners::default(),
                                tile.image,
                                0,
                                false,
                            );
                        }
                    }
                    CanvasFrame::Gpu(frame) => {
                        if !paint_gpu_frame(frame, paint_bounds, window) {
                            let fallback_tiles = {
                                let mut st = state_paint.borrow_mut();
                                let failed_dim = frame_params
                                    .canvas_w
                                    .max(frame_params.canvas_h)
                                    .max(st.source.width.max(st.source.height));
                                let CanvasState {
                                    ref mut source,
                                    ref mut compositor,
                                    ..
                                } = *st;
                                compositor.mark_gpu_upload_failed(failed_dim, window);
                                compositor.ensure_tiles(source, &frame_params, window)
                            };
                            for tile in fallback_tiles {
                                let tile_origin = point(
                                    paint_bounds.origin.x + px(tile.x),
                                    paint_bounds.origin.y + px(tile.y),
                                );
                                let tile_bounds =
                                    Bounds::new(tile_origin, size(px(tile.w), px(tile.h)));
                                let _ = window.paint_image(
                                    tile_bounds,
                                    tile_bounds,
                                    Corners::default(),
                                    tile.image,
                                    0,
                                    false,
                                );
                            }
                        }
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
            if let Some(start) = frame_start {
                let now = Instant::now();
                let sync_us = profile_sync_done
                    .map(|t| t.saturating_duration_since(start).as_micros() as u64)
                    .unwrap_or(0);
                let compositor_us = match (profile_sync_done, profile_comp_done) {
                    (Some(a), Some(b)) => b.saturating_duration_since(a).as_micros() as u64,
                    _ => 0,
                };
                let overlay_us = profile_comp_done
                    .map(|t| now.saturating_duration_since(t).as_micros() as u64)
                    .unwrap_or(0);
                frame_profile_record(
                    now.saturating_duration_since(start).as_micros() as u64,
                    sync_us,
                    compositor_us,
                    overlay_us,
                    start,
                );
            }

            pointer_events::register_canvas_pointer_listeners(
                Rc::clone(&state_paint),
                bounds,
                root_hitbox,
                focus_handle,
                vw,
                vh,
                window,
            );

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
#[path = "canvas.gpui/tests.rs"]
mod tests;
