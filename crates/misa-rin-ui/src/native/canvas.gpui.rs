// Co-located GPUI native high-refresh painting canvas surface (`id: canvas_surface`).
// Calls `misa_rin_core::native_bridge` directly in-process and renders via a
// cached viewport `gpui::RenderImage` plus crisp GPU vector overlays and rulers.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{
    self, Bounds, ClipboardItem, Corners, CursorStyle, DispatchPhase, FocusHandle, HitboxBehavior,
    InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, Modifiers,
    ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, PinchEvent, Pixels, ScrollDelta, ScrollEvent, Styled as _,
    StylusDevice, StylusPhase, Subscription, TouchPhase, Window, div, point, px, size,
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

use compositor::{CanvasFrame, CompositeParams, GpuFrame, SourceCanvasCache, ViewportCompositor};
use overlay_model::OverlayData;

pub(self) const RULER_SIZE: f64 = 18.0;

/// Resolved chrome colors for the painter viewport and its rulers.
///
/// When system dynamic color is disabled these reproduce the historical
/// neutral grayscale formula exactly. When enabled they follow the active
/// Bern theme roles so the canvas stage matches the surrounding shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(self) struct CanvasChrome {
    pub(self) backdrop: [u8; 3],
    pub(self) paper_border: [u8; 3],
    pub(self) ruler_bg: [u8; 3],
    pub(self) ruler_border: [u8; 3],
    pub(self) ruler_major: [u8; 3],
    pub(self) ruler_minor: [u8; 3],
    pub(self) ruler_text: [u8; 3],
}

impl CanvasChrome {
    pub(self) fn backdrop_rgb(&self) -> u32 {
        rgb24(self.backdrop)
    }

    pub(self) fn paper_border_rgb(&self) -> u32 {
        rgb24(self.paper_border)
    }

    fn neutral(is_dark: bool) -> Self {
        if is_dark {
            let canvas = (native_bridge::dark_canvas_bg_rgb() & 0xFF) as u8;
            let ruler = (native_bridge::dark_ruler_bg_rgb() & 0xFF) as u8;
            let border = canvas.saturating_add(46);
            let gray = |v: u8| [v, v, v];
            Self {
                backdrop: gray(canvas),
                paper_border: gray(border),
                ruler_bg: gray(ruler),
                ruler_border: gray(ruler.saturating_add(36)),
                ruler_major: gray(ruler.saturating_add(64)),
                ruler_minor: gray(ruler.saturating_add(30)),
                ruler_text: gray(ruler.saturating_add(128)),
            }
        } else {
            Self {
                backdrop: [236, 236, 239],
                paper_border: [188, 188, 198],
                ruler_bg: [229, 229, 233],
                ruler_border: [188, 188, 198],
                ruler_major: [142, 142, 152],
                ruler_minor: [184, 184, 194],
                ruler_text: [82, 82, 92],
            }
        }
    }

    fn from_theme(theme: &Theme) -> Self {
        let dark = theme.dark;
        let base_bg = if dark {
            [0x1E, 0x1F, 0x25]
        } else {
            [0xF7, 0xF7, 0xFA]
        };
        let canvas_surface = over_rgb(rgba_components(theme.surface), base_bg);
        let surface_text_primary = over_rgb(rgba_components(theme.text_primary), canvas_surface);
        // GPUI's generated Theme exposes the core roles only; approximate the
        // elevated panel color used by the surrounding chrome.
        let panel = mix_rgb(
            canvas_surface,
            surface_text_primary,
            if dark { 0.06 } else { 0.045 },
        );
        let accent = over_rgb(rgba_components(theme.accent), panel);
        let border = over_rgb(rgba_components(theme.border), panel);
        let text_primary = over_rgb(rgba_components(theme.text_primary), panel);
        // The raw canvas role is the window background (near black in dark
        // dynamic palettes). Build a slightly tinted canvas from the panel
        // tone, and keep rulers one visible elevation step lighter/darker.
        let backdrop = mix_rgb(panel, accent, if dark { 0.06 } else { 0.05 });
        let ruler_bg = mix_rgb(panel, text_primary, if dark { 0.12 } else { 0.07 });
        let text_secondary = over_rgb(rgba_components(theme.text_secondary), ruler_bg);
        let paper_border = mix_rgb(border, text_secondary, 0.15);
        let ruler_major = mix_rgb(ruler_bg, text_secondary, 0.55);
        let ruler_minor = mix_rgb(ruler_bg, paper_border, 0.82);
        Self {
            backdrop,
            paper_border,
            ruler_bg,
            ruler_border: paper_border,
            ruler_major,
            ruler_minor,
            ruler_text: text_secondary,
        }
    }
}

fn rgb24(rgb: [u8; 3]) -> u32 {
    ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32
}

fn rgba_components(color: gpui::Rgba) -> ([u8; 3], f32) {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        [channel(color.r), channel(color.g), channel(color.b)],
        color.a.clamp(0.0, 1.0),
    )
}

fn over_rgb(fg: ([u8; 3], f32), bg: [u8; 3]) -> [u8; 3] {
    mix_rgb(bg, fg.0, fg.1)
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(a[0], b[0]),
        channel(a[1], b[1]),
        channel(a[2], b[2]),
    ]
}

fn packed_rgb_color(rgb: u32) -> gpui::Hsla {
    let channel = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    gpui::Rgba {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
    .into()
}

fn scale_rgb_shifts(rgb: u32, keep1: u32, keep2: u32) -> u32 {
    let scale = |shift: u32| {
        let c = (rgb >> shift) & 0xFF;
        ((c * keep1) >> 8) * keep2 >> 8
    };
    (scale(16) << 16) | (scale(8) << 8) | scale(0)
}

fn paint_gpu_rect(
    window: &mut Window,
    origin: gpui::Point<Pixels>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: gpui::Hsla,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let bounds = Bounds::new(
        point(origin.x + px(x), origin.y + px(y)),
        size(px(w), px(h)),
    );
    window.paint_quad(gpui::fill(bounds, color));
}

fn paint_gpu_frame(frame: GpuFrame, paint_bounds: Bounds<Pixels>, window: &mut Window) -> bool {
    let GpuFrame {
        image,
        nearest,
        x,
        y,
        w,
        h,
        backdrop_rgb,
        paper_border_rgb,
        is_dark,
    } = frame;
    let origin = paint_bounds.origin;
    window.paint_quad(gpui::fill(paint_bounds, packed_rgb_color(backdrop_rgb)));

    // Two-step paper shadow, matching the CPU compositor's constants.
    let keep1 = if is_dark { 199 } else { 240 };
    let keep2 = if is_dark { 168 } else { 230 };
    let shadow1 = scale_rgb_shifts(backdrop_rgb, keep1, 256);
    let shadow2 = scale_rgb_shifts(backdrop_rgb, keep1, keep2);
    paint_gpu_rect(
        window,
        origin,
        x - 4.0,
        y - 4.0 + 2.5,
        w + 8.0,
        h + 8.0,
        packed_rgb_color(shadow1),
    );
    paint_gpu_rect(
        window,
        origin,
        x - 1.5,
        y - 1.5 + 1.25,
        w + 3.0,
        h + 3.0,
        packed_rgb_color(shadow2),
    );

    let image_bounds = Bounds::new(
        point(origin.x + px(x), origin.y + px(y)),
        size(px(w), px(h)),
    );
    let painted = if nearest {
        window.paint_image_nearest(
            image_bounds,
            image_bounds,
            Corners::default(),
            image,
            0,
            false,
        )
    } else {
        window.paint_image(
            image_bounds,
            image_bounds,
            Corners::default(),
            image,
            0,
            false,
        )
    };
    if painted.is_err() {
        return false;
    }

    let border_color = packed_rgb_color(paper_border_rgb);
    paint_gpu_rect(window, origin, x - 0.5, y - 0.5, 1.0, h + 1.0, border_color);
    paint_gpu_rect(
        window,
        origin,
        x + w - 0.5,
        y - 0.5,
        1.0,
        h + 1.0,
        border_color,
    );
    paint_gpu_rect(window, origin, x - 0.5, y - 0.5, w + 1.0, 1.0, border_color);
    paint_gpu_rect(
        window,
        origin,
        x - 0.5,
        y + h - 0.5,
        w + 1.0,
        1.0,
        border_color,
    );
    true
}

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

#[derive(Clone, Copy, Debug, PartialEq)]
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

const MOUSE_FAST_FLICK_THRESHOLD_PX: f64 = 6.0;
const MOUSE_ARC_STEP_PX: f64 = 3.0;
const MOUSE_MIN_END_GAP_PX: f64 = 0.5 * MOUSE_ARC_STEP_PX;

#[derive(Clone, Copy, Debug, PartialEq)]
struct PendingMouseMove {
    kind: u32,
    vx: f64,
    vy: f64,
    cx_pos: f64,
    cy_pos: f64,
    pointer: PointerDetails,
    mods: u32,
    ts: f64,
    freehand: bool,
}

fn coalesce_freehand_mouse_run(
    run: &[PendingMouseMove],
    last_stroke_view_pos: &mut Option<(f64, f64)>,
    out: &mut Vec<PendingMouseMove>,
) {
    let last = *run.last().unwrap();
    let (mut anchor_x, mut anchor_y) = last_stroke_view_pos.unwrap_or((run[0].vx, run[0].vy));

    let mut prev_x = anchor_x;
    let mut prev_y = anchor_y;
    let mut total_arc = 0.0;
    let mut max_reach_sq = 0.0_f64;
    for pt in run {
        if !pt.vx.is_finite() || !pt.vy.is_finite() {
            continue;
        }
        let seg_dx = pt.vx - prev_x;
        let seg_dy = pt.vy - prev_y;
        total_arc += seg_dx.hypot(seg_dy);
        prev_x = pt.vx;
        prev_y = pt.vy;
        let rdx = pt.vx - anchor_x;
        let rdy = pt.vy - anchor_y;
        max_reach_sq = max_reach_sq.max(rdx * rdx + rdy * rdy);
    }

    let fast_flick_sq = MOUSE_FAST_FLICK_THRESHOLD_PX * MOUSE_FAST_FLICK_THRESHOLD_PX;
    if total_arc <= MOUSE_FAST_FLICK_THRESHOLD_PX || max_reach_sq <= fast_flick_sq {
        out.push(last);
        if last.vx.is_finite() && last.vy.is_finite() {
            *last_stroke_view_pos = Some((last.vx, last.vy));
        }
        return;
    }

    let arc_step_sq = MOUSE_ARC_STEP_PX * MOUSE_ARC_STEP_PX;
    let min_end_gap_sq = MOUSE_MIN_END_GAP_PX * MOUSE_MIN_END_GAP_PX;
    let end_x = last.vx;
    let end_y = last.vy;

    let mut walk_x = anchor_x;
    let mut walk_y = anchor_y;
    let mut accum_arc = 0.0;

    for &cand in &run[..run.len() - 1] {
        if !cand.vx.is_finite() || !cand.vy.is_finite() {
            continue;
        }
        let seg_dx = cand.vx - walk_x;
        let seg_dy = cand.vy - walk_y;
        accum_arc += seg_dx.hypot(seg_dy);
        walk_x = cand.vx;
        walk_y = cand.vy;

        if accum_arc < MOUSE_ARC_STEP_PX {
            continue;
        }
        let anchor_dx = cand.vx - anchor_x;
        let anchor_dy = cand.vy - anchor_y;
        if (anchor_dx * anchor_dx + anchor_dy * anchor_dy) < arc_step_sq {
            continue;
        }
        let end_dx = end_x - cand.vx;
        let end_dy = end_y - cand.vy;
        if (end_dx * end_dx + end_dy * end_dy) < min_end_gap_sq {
            continue;
        }
        out.push(cand);
        anchor_x = cand.vx;
        anchor_y = cand.vy;
        accum_arc = 0.0;
    }

    out.push(last);
    if end_x.is_finite() && end_y.is_finite() {
        *last_stroke_view_pos = Some((end_x, end_y));
    }
}

/// Coalesce a frame's queued mouse events without fabricating averaged points:
/// - Split runs at every `(kind, mods, freehand)` boundary so modifiers and
///   tool/event transitions dispatch in strict chronological order.
/// - `POINTER_HOVER`: keep only the last real event in each run.
/// - Non-freehand `POINTER_MOVE` (eyedropper, transform, vector/curve pen,
///   shape/selection preview, text handles, brush resize, 3D gizmo): keep only
///   the last real sample and timestamp.
/// - Freehand `POINTER_MOVE`: dispatch only the last real sample for short
///   movements (`<= 6.0` logical px); for fast flicks, sample original points
///   at `>= 3.0` logical px arc-length spacing while always preserving the real
///   final sample and its timestamp.
fn coalesce_pending_mouse_moves(
    pending: &[PendingMouseMove],
    last_stroke_view_pos: &mut Option<(f64, f64)>,
    out: &mut Vec<PendingMouseMove>,
) {
    out.clear();
    if pending.is_empty() {
        return;
    }

    let mut run_start = 0usize;
    while run_start < pending.len() {
        let first = pending[run_start];
        let mut run_end = run_start + 1;
        while run_end < pending.len() {
            let item = pending[run_end];
            if item.kind != first.kind || item.mods != first.mods || item.freehand != first.freehand
            {
                break;
            }
            run_end += 1;
        }

        let run = &pending[run_start..run_end];
        if first.kind == POINTER_HOVER {
            out.push(*run.last().unwrap());
        } else if first.kind == POINTER_MOVE {
            let last = *run.last().unwrap();
            if !first.freehand || run.len() <= 1 {
                out.push(last);
                if last.vx.is_finite() && last.vy.is_finite() {
                    *last_stroke_view_pos = Some((last.vx, last.vy));
                }
            } else {
                coalesce_freehand_mouse_run(run, last_stroke_view_pos, out);
            }
        } else {
            out.extend_from_slice(run);
        }

        run_start = run_end;
    }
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
                "pen" | "eraser" | "intersect_eraser" | "spray" | "scatter" | "smudge" | "grab" | "liquify" | "selection_pen"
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

fn parse_env_flag(value: Option<&std::ffi::OsStr>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let Some(text) = value.to_str() else {
        return true;
    };
    let trimmed = text.trim();
    !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("0")
        && !trimmed.eq_ignore_ascii_case("false")
        && !trimmed.eq_ignore_ascii_case("off")
        && !trimmed.eq_ignore_ascii_case("no")
}

fn active_drawing_gpu_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| parse_env_flag(std::env::var_os("MISA_GPU_ACTIVE_DRAW").as_deref()))
}

const FRAME_PROFILE_MAX_GAP_US: u64 = 1_000_000;

#[derive(Default)]
struct FrameProfileState {
    last_paint: Option<Instant>,
    frames: u64,
    gap_samples: u64,
    gap_us: u64,
    paint_us: u64,
    sync_us: u64,
    compositor_us: u64,
    overlay_us: u64,
}

fn frame_profile_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| parse_env_flag(std::env::var_os("MISA_FRAME_PROFILE").as_deref()))
}

fn frame_profile_record(
    paint_us: u64,
    sync_us: u64,
    compositor_us: u64,
    overlay_us: u64,
    frame_start: Instant,
) {
    thread_local! {
        static PROFILE: RefCell<FrameProfileState> = RefCell::new(FrameProfileState::default());
    }
    PROFILE.with(|cell| {
        let mut p = cell.borrow_mut();
        if let Some(last) = p.last_paint {
            let gap_us = frame_start.saturating_duration_since(last).as_micros() as u64;
            // Skip >1000 ms idle gaps so paused windows never skew active frame cadence.
            if gap_us <= FRAME_PROFILE_MAX_GAP_US {
                p.gap_us += gap_us;
                p.gap_samples += 1;
            }
        }
        p.last_paint = Some(frame_start);
        p.paint_us += paint_us;
        p.sync_us += sync_us;
        p.compositor_us += compositor_us;
        p.overlay_us += overlay_us;
        p.frames += 1;
        if p.frames >= 240 {
            let n = p.frames;
            let gap_ms = if p.gap_samples > 0 {
                p.gap_us as f64 / p.gap_samples as f64 / 1000.0
            } else {
                0.0
            };
            let fps = if p.gap_samples > 0 && p.gap_us > 0 {
                p.gap_samples as f64 * 1_000_000.0 / p.gap_us as f64
            } else {
                0.0
            };
            eprintln!(
                "[MISA_FRAME_PROFILE] frames={} gap_ms={:.2} paint_ms={:.2} sync_ms={:.2} compositor_ms={:.2} overlay_ms={:.2} fps={:.1}",
                n,
                gap_ms,
                p.paint_us as f64 / n as f64 / 1000.0,
                p.sync_us as f64 / n as f64 / 1000.0,
                p.compositor_us as f64 / n as f64 / 1000.0,
                p.overlay_us as f64 / n as f64 / 1000.0,
                fps,
            );
            p.frames = 0;
            p.gap_samples = 0;
            p.gap_us = 0;
            p.paint_us = 0;
            p.sync_us = 0;
            p.compositor_us = 0;
            p.overlay_us = 0;
        }
    });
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
                    st.note_pointer_entered_window();
                    st.clear_pending_mouse_moves();
                    st.last_mouse_stroke_view_pos = None;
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
                        st.clear_pending_rotate();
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
                    if pointer.device == DEVICE_MOUSE {
                        st.last_mouse_stroke_view_pos = Some((lx, ly));
                    }
                    if st.active_tool_is("spray") || st.active_tool_is("scatter") {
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
                    st.note_pointer_input();
                    st.modifiers = modifiers_to_core_bits(event.modifiers);

                    if pointer.is_proximity_end() && st.active_button.is_none() {
                        st.clear_pending_mouse_moves();
                        st.last_mouse_stroke_view_pos = None;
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
                            st.flush_pending_rotate();
                            st.clear_pending_rotate();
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
                                st.clear_pending_mouse_moves();
                                st.last_mouse_stroke_view_pos = None;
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
                                st.last_mouse_stroke_view_pos = None;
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
                            } else {
                                st.clear_pending_mouse_moves();
                                st.last_mouse_stroke_view_pos = None;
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
                        if (0.0..vw).contains(&lx) && (0.0..vh).contains(&ly) {
                            st.note_pointer_entered_window();
                            st.hover_view_pos = Some((lx, ly));
                        } else {
                            st.hover_view_pos = None;
                        }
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
                                    if d_angle.abs() > 1e-6 {
                                        st.pending_rotate_rad += d_angle;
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
                                let freehand = st.is_freehand_mouse_move(mods);
                                st.pending_mouse_moves.push(PendingMouseMove {
                                    kind: POINTER_MOVE,
                                    vx: lx,
                                    vy: ly,
                                    cx_pos,
                                    cy_pos,
                                    pointer,
                                    mods,
                                    ts,
                                    freehand,
                                });
                                cx.stop_propagation();
                                st.request_canvas_redraw(window, cx);
                                return;
                            }
                            if !st.pending_mouse_moves.is_empty() {
                                st.flush_pending_mouse_moves();
                            }
                            st.last_mouse_stroke_view_pos = None;
                            let _ = native_bridge::dispatch_pointer_event_ext(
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
                            st.request_canvas_redraw(window, cx);
                            return;
                        }
                    }

                    // Hover path (occlusion-aware via root hitbox)
                    if hitbox.is_hovered(window) {
                        st.note_pointer_entered_window();
                        st.hover_view_pos = hover_pos_in_paint_area(lx, ly, vw, vh);
                        let (cx_pos, cy_pos) = st.view_to_canvas(lx, ly, vw, vh);
                        st.hover_canvas_pos = st.hover_view_pos.map(|_| (cx_pos, cy_pos));
                        let mods = st.current_modifiers();
                        let ts = st.now_ms();
                        if pointer.device == DEVICE_MOUSE {
                            st.pending_mouse_moves.push(PendingMouseMove {
                                kind: POINTER_HOVER,
                                vx: lx,
                                vy: ly,
                                cx_pos,
                                cy_pos,
                                pointer,
                                mods,
                                ts,
                                freehand: false,
                            });
                            st.request_canvas_redraw(window, cx);
                        } else {
                            st.clear_pending_mouse_moves();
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
                        st.clear_pending_mouse_moves();
                        st.last_mouse_stroke_view_pos = None;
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
                    } else if !st.pending_mouse_moves.is_empty() {
                        st.clear_pending_mouse_moves();
                    }
                });
            }

            // 6b. Mouse exit listener (pointer left the window; drop stale ruler indicator/chain)
            {
                let state = Rc::clone(&state_paint);
                window.on_mouse_event(move |_event: &MouseExitEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let pointer = PointerDetails::from_window(window);
                    let mut st = state.borrow_mut();
                    if st.clear_hover_on_pointer_exit(pointer) {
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
                    st.note_pointer_input();
                    let Some(active_btn) = st.active_button else {
                        return;
                    };
                    if active_btn != event.button {
                        return;
                    }
                    st.modifiers = modifiers_to_core_bits(event.modifiers);
                    if st.active_drawing {
                        st.flush_pending_mouse_moves();
                    } else {
                        st.clear_pending_mouse_moves();
                    }
                    st.last_mouse_stroke_view_pos = None;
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
                        st.flush_pending_rotate();
                        st.clear_pending_rotate();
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

                    {
                        let mut st = state.borrow_mut();
                        st.flush_pending_pan();
                        st.flush_pending_rotate();
                        if st.active_drawing {
                            st.flush_pending_mouse_moves();
                        } else {
                            st.clear_pending_mouse_moves();
                        }
                    }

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
                            st.note_pointer_entered_window();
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
                    {
                        let mut st = state.borrow_mut();
                        st.flush_pending_pan();
                        st.flush_pending_rotate();
                        if st.active_drawing {
                            st.flush_pending_mouse_moves();
                        } else {
                            st.clear_pending_mouse_moves();
                        }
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

    fn mouse_pending(
        kind: u32,
        vx: f64,
        vy: f64,
        mods: u32,
        ts: f64,
        freehand: bool,
    ) -> PendingMouseMove {
        PendingMouseMove {
            kind,
            vx,
            vy,
            cx_pos: vx * 2.0,
            cy_pos: vy * 2.0,
            pointer: PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Move)),
            mods,
            ts,
            freehand,
        }
    }

    #[test]
    fn hover_coalescing_keeps_only_last_real_event() {
        let mut st = CanvasState::new();
        for i in 1..=12 {
            let x = i as f64 * 5.0;
            st.pending_mouse_moves
                .push(mouse_pending(POINTER_HOVER, x, 10.0, 0, i as f64, false));
        }

        let mut dispatched = Vec::new();
        st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

        assert_eq!(dispatched.len(), 1);
        assert_eq!(dispatched[0].kind, POINTER_HOVER);
        assert_eq!((dispatched[0].cx_pos, dispatched[0].cy_pos), (120.0, 20.0));
        assert_eq!(dispatched[0].ts, 12.0);
        assert!(st.pending_mouse_moves.is_empty());
    }

    #[test]
    fn freehand_short_move_and_jitter_dispatch_last_real_point_without_averaging() {
        let mut st = CanvasState::new();
        st.last_mouse_stroke_view_pos = Some((100.0, 100.0));
        for i in 1..=5 {
            st.pending_mouse_moves.push(mouse_pending(
                POINTER_MOVE,
                100.0 + i as f64,
                100.0,
                0,
                10.0 + i as f64,
                true,
            ));
        }
        let mut dispatched = Vec::new();
        st.flush_pending_mouse_moves_with(|item| dispatched.push(item));
        assert_eq!(dispatched.len(), 1);
        assert_eq!((dispatched[0].vx, dispatched[0].vy), (105.0, 100.0));
        assert_eq!((dispatched[0].cx_pos, dispatched[0].cy_pos), (210.0, 200.0));
        assert_eq!(dispatched[0].ts, 15.0);
        assert_eq!(st.last_mouse_stroke_view_pos, Some((105.0, 100.0)));

        // High-rate micro-jitter around anchor (total_arc > 6.0 but reach <= 6.0).
        dispatched.clear();
        for i in 0..16 {
            let x = if i % 2 == 0 { 106.0 } else { 105.0 };
            st.pending_mouse_moves.push(mouse_pending(
                POINTER_MOVE,
                x,
                100.0,
                0,
                20.0 + i as f64,
                true,
            ));
        }
        st.flush_pending_mouse_moves_with(|item| dispatched.push(item));
        assert_eq!(dispatched.len(), 1);
        assert_eq!(dispatched[0].vx, 105.0);
        assert_eq!(dispatched[0].ts, 35.0);
    }

    #[test]
    fn freehand_fast_flick_arc_samples_real_points_and_keeps_exact_endpoint() {
        let mut st = CanvasState::new();
        st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
        for i in 1..=15 {
            st.pending_mouse_moves.push(mouse_pending(
                POINTER_MOVE,
                i as f64,
                0.0,
                0,
                100.0 + i as f64,
                true,
            ));
        }

        let mut dispatched = Vec::new();
        st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

        let xs: Vec<f64> = dispatched.iter().map(|p| p.vx).collect();
        let ts: Vec<f64> = dispatched.iter().map(|p| p.ts).collect();
        assert_eq!(xs, vec![3.0, 6.0, 9.0, 12.0, 15.0]);
        assert_eq!(ts, vec![103.0, 106.0, 109.0, 112.0, 115.0]);
        assert_eq!(st.last_mouse_stroke_view_pos, Some((15.0, 0.0)));
    }

    #[test]
    fn freehand_fast_curved_uturn_preserves_apex_and_endpoint() {
        let mut st = CanvasState::new();
        st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
        let path = [
            (3.0, 3.0, 1.0),
            (6.0, 6.0, 2.0),
            (9.0, 9.0, 3.0),
            (12.0, 12.0, 4.0),
            (9.0, 8.0, 5.0),
            (6.0, 4.0, 6.0),
            (2.0, 0.0, 7.0),
        ];
        for (vx, vy, ts) in path {
            st.pending_mouse_moves
                .push(mouse_pending(POINTER_MOVE, vx, vy, 0, ts, true));
        }

        let mut dispatched = Vec::new();
        st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

        assert!(dispatched.iter().any(|p| (p.vx, p.vy) == (12.0, 12.0)));
        let last = dispatched.last().unwrap();
        assert_eq!((last.vx, last.vy, last.ts), (2.0, 0.0, 7.0));
    }

    #[test]
    fn non_freehand_move_always_dispatches_only_last_real_point() {
        let mut st = CanvasState::new();
        st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
        for i in 1..=20 {
            st.pending_mouse_moves.push(mouse_pending(
                POINTER_MOVE,
                i as f64 * 4.0,
                i as f64 * 2.0,
                0,
                50.0 + i as f64,
                false,
            ));
        }

        let mut dispatched = Vec::new();
        st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

        assert_eq!(dispatched.len(), 1);
        assert_eq!((dispatched[0].vx, dispatched[0].vy), (80.0, 40.0));
        assert_eq!((dispatched[0].cx_pos, dispatched[0].cy_pos), (160.0, 80.0));
        assert_eq!(dispatched[0].ts, 70.0);
    }

    #[test]
    fn modifier_and_kind_changes_split_into_ordered_segments() {
        let mut st = CanvasState::new();
        st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, 2.0, 0.0, 0, 1.0, true));
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, 4.0, 0.0, 0, 2.0, true));
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, 6.0, 0.0, MOD_SHIFT, 3.0, true));
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, 8.0, 0.0, MOD_SHIFT, 4.0, true));
        st.pending_mouse_moves.push(mouse_pending(
            POINTER_HOVER,
            10.0,
            0.0,
            MOD_SHIFT,
            5.0,
            false,
        ));
        st.pending_mouse_moves.push(mouse_pending(
            POINTER_HOVER,
            12.0,
            0.0,
            MOD_SHIFT,
            6.0,
            false,
        ));

        let mut dispatched = Vec::new();
        st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

        assert_eq!(dispatched.len(), 3);
        assert_eq!(
            (
                dispatched[0].kind,
                dispatched[0].mods,
                dispatched[0].vx,
                dispatched[0].ts
            ),
            (POINTER_MOVE, 0, 4.0, 2.0)
        );
        assert_eq!(
            (
                dispatched[1].kind,
                dispatched[1].mods,
                dispatched[1].vx,
                dispatched[1].ts
            ),
            (POINTER_MOVE, MOD_SHIFT, 8.0, 4.0)
        );
        assert_eq!(
            (
                dispatched[2].kind,
                dispatched[2].mods,
                dispatched[2].vx,
                dispatched[2].ts
            ),
            (POINTER_HOVER, MOD_SHIFT, 12.0, 6.0)
        );
    }

    #[test]
    fn queue_clears_on_modal_proximity_cancel_and_bridge_invalidation() {
        let mut st = CanvasState::new();
        st.last_mouse_stroke_view_pos = Some((10.0, 20.0));
        st.pending_pan_dx = 5.0;
        st.pending_rotate_rad = 0.25;
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_HOVER, 12.0, 24.0, 0, 1.0, false));

        st.set_modal_open(true);
        assert!(st.pending_mouse_moves.is_empty());
        assert_eq!(st.last_mouse_stroke_view_pos, None);
        assert_eq!(st.pending_pan_dx, 0.0);
        assert_eq!(st.pending_rotate_rad, 0.0);

        // Proximity cancel clears queued events and anchor.
        st.set_modal_open(false);
        st.last_mouse_stroke_view_pos = Some((15.0, 25.0));
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, 16.0, 26.0, 0, 2.0, true));
        let pen_out =
            PointerDetails::from_sample(sample(StylusDevice::Pen, StylusPhase::ProximityOut));
        st.dispatch_proximity_cancel(pen_out);
        assert!(st.pending_mouse_moves.is_empty());
        assert_eq!(st.last_mouse_stroke_view_pos, None);

        // Normal post-flush bridge rev bump keeps anchor intact when queue is empty.
        st.last_mouse_stroke_view_pos = Some((30.0, 40.0));
        st.invalidate_pending_mouse_moves_on_bridge_change(true, false, false);
        assert_eq!(st.last_mouse_stroke_view_pos, Some((30.0, 40.0)));

        // External rev bump while queue is non-empty clears stale events and anchor.
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, 32.0, 42.0, 0, 3.0, true));
        st.invalidate_pending_mouse_moves_on_bridge_change(true, false, false);
        assert!(st.pending_mouse_moves.is_empty());
        assert_eq!(st.last_mouse_stroke_view_pos, None);

        // Tool or dimension change clears queue and anchor even when queue was empty.
        st.last_mouse_stroke_view_pos = Some((50.0, 60.0));
        st.invalidate_pending_mouse_moves_on_bridge_change(false, true, false);
        assert_eq!(st.last_mouse_stroke_view_pos, None);
    }

    #[test]
    fn continuous_frames_require_active_gesture_or_hover_and_recent_input() {
        let mut st = CanvasState::new();
        assert!(!st.pointer_input_is_recent());
        st.note_pointer_input();
        assert!(st.pointer_input_is_recent());
        assert!(!st.continuous_input_active());

        st.hover_view_pos = Some((10.0, 20.0));
        assert!(st.continuous_input_active());

        st.active_drawing = true;
        assert!(st.pointer_gesture_is_active());
        st.last_pointer_input_at
            .set(Some(Instant::now() - Duration::from_millis(121)));
        assert!(!st.pointer_input_is_recent());
        assert!(!st.continuous_input_active());

        st.active_drawing = false;
        st.view_panning = true;
        st.note_pointer_input();
        assert!(st.pointer_gesture_is_active());
        st.hover_view_pos = None;
        assert!(st.continuous_input_active());

        st.view_panning = false;
        assert!(!st.continuous_input_active());
    }

    #[test]
    fn recent_pointer_hover_chains_frames_and_stops_when_idle_or_hover_cleared() {
        let mut st = CanvasState::new();
        st.hover_view_pos = Some((10.0, 20.0));
        st.note_pointer_input();
        assert!(st.continuous_input_active());

        // Moving over the canvas, then resting briefly, keeps chaining until
        // input goes stale; clearing hover stops immediately.
        st.note_pointer_input();
        assert!(st.continuous_input_active());
        st.last_pointer_input_at
            .set(Some(Instant::now() - Duration::from_millis(121)));
        assert!(!st.continuous_input_active());

        st.note_pointer_input();
        st.hover_view_pos = None;
        assert!(!st.continuous_input_active());

        st.hover_view_pos = Some((10.0, 20.0));
        assert!(st.continuous_input_active());
    }

    #[test]
    fn frame_chain_decision_tracks_spray_hover_gesture_and_timeout() {
        let mut st = CanvasState::new();
        assert!(!st.frame_chain_requested(false));
        // Spraying sustains its own cadence regardless of pointer state.
        assert!(st.frame_chain_requested(true));

        // Recent input alone without hover/gesture is not enough.
        st.note_pointer_input();
        assert!(!st.frame_chain_requested(false));

        st.hover_view_pos = Some((120.0, 90.0));
        assert!(st.frame_chain_requested(false));

        st.hover_view_pos = None;
        st.active_drawing = true;
        assert!(st.frame_chain_requested(false));

        st.active_drawing = false;
        assert!(!st.frame_chain_requested(false));

        st.view_panning = true;
        assert!(st.frame_chain_requested(false));

        // After 120 ms without pointer movement, gesture chaining stops too.
        st.last_pointer_input_at
            .set(Some(Instant::now() - Duration::from_millis(121)));
        assert!(!st.frame_chain_requested(false));
        assert!(st.frame_chain_requested(true));
    }

    #[test]
    fn pointer_exit_clears_hover_indicator_and_stops_frame_chain() {
        let pointer =
            || PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
        let mut st = CanvasState::new();
        st.hover_view_pos = Some((120.0, 90.0));
        st.hover_canvas_pos = Some((240.0, 180.0));
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_HOVER, 120.0, 90.0, 0, 1.0, false));
        st.note_pointer_input();
        assert_eq!(
            st.ruler_indicator_view_pos(800.0, 600.0),
            Some((120.0, 90.0))
        );
        assert!(st.frame_chain_requested(false));

        // Leaving the window directly clears the indicator/queued hover and
        // requests one redraw without waiting for the 120 ms timeout.
        assert!(st.clear_hover_on_pointer_exit(pointer()));
        assert_eq!(st.hover_view_pos, None);
        assert_eq!(st.hover_canvas_pos, None);
        assert!(st.pending_mouse_moves.is_empty());
        assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), None);
        assert!(st.pointer_input_is_recent());
        assert!(!st.continuous_input_active());
        assert!(!st.frame_chain_requested(false));

        // Repeating exit with no restored hover does not request another redraw.
        assert!(!st.clear_hover_on_pointer_exit(pointer()));
    }

    #[test]
    fn pointer_exit_during_drag_clears_indicator_but_preserves_stroke_chain() {
        let pointer =
            || PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
        let mut st = CanvasState::new();
        st.active_button = Some(MouseButton::Left);
        st.active_drawing = true;
        st.hover_view_pos = Some((120.0, 90.0));
        st.hover_canvas_pos = Some((240.0, 180.0));
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, 120.0, 90.0, 0, 1.0, true));
        st.note_pointer_input();

        assert!(st.clear_hover_on_pointer_exit(pointer()));
        assert_eq!(st.hover_view_pos, None);
        assert_eq!(st.hover_canvas_pos, None);
        assert_eq!(st.pending_mouse_moves.len(), 1);
        // The stored sample and recent active gesture keep the drag chain alive.
        assert!(st.frame_chain_requested(false));
    }

    #[test]
    fn pointer_exit_suppresses_visible_overlay_cursor_until_reentry() {
        let pointer =
            || PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
        let mut st = brush_cursor_state();
        st.overlay.as_mut().expect("brush overlay").cursor_visible = true;
        let (cursor_visible, fallback) = {
            let overlay = st.overlay.as_ref().expect("brush overlay");
            (
                overlay.cursor_visible,
                st.canvas_to_view(overlay.cursor_x, overlay.cursor_y, 800.0, 600.0),
            )
        };
        assert!(cursor_visible);
        assert_eq!(
            st.ruler_indicator_view_pos(800.0, 600.0),
            Some((100.0, 120.0))
        );
        st.hover_view_pos = None;
        assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), Some(fallback));
        assert!(st.cursor_view_position(800.0, 600.0).is_some());

        assert!(st.clear_hover_on_pointer_exit(pointer()));
        assert!(st.pointer_outside_window);
        assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), None);
        assert_eq!(st.cursor_view_position(800.0, 600.0), None);
        assert!(!st.clear_hover_on_pointer_exit(pointer()));

        st.note_pointer_entered_window();
        assert!(!st.pointer_outside_window);
        assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), Some(fallback));
        assert!(st.cursor_view_position(800.0, 600.0).is_some());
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
        // Generic redraw scheduling must NOT refresh `last_pointer_input_at`,
        // otherwise non-pointer events (Space/wheel) would keep the 120ms frame chain alive.
        assert!(!st.pointer_input_is_recent());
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
    fn pending_pan_and_rotate_deltas_accumulate_and_clear_coalesced_motion() {
        let mut st = CanvasState::new();
        st.pending_pan_dx += 3.5;
        st.pending_pan_dy -= 1.25;
        st.pending_pan_dx += -0.5;
        st.pending_pan_dy += 2.0;
        st.pending_rotate_rad += 0.15;
        st.pending_rotate_rad -= 0.05;
        assert_eq!(st.pending_pan_dx, 3.0);
        assert_eq!(st.pending_pan_dy, 0.75);
        assert!((st.pending_rotate_rad - 0.10).abs() < 1e-12);
        st.clear_pending_pan();
        st.clear_pending_rotate();
        assert_eq!(st.pending_pan_dx, 0.0);
        assert_eq!(st.pending_pan_dy, 0.0);
        assert_eq!(st.pending_rotate_rad, 0.0);
        // Zero pending delta is a no-op and must not touch bridge state.
        st.flush_pending_pan();
        st.flush_pending_rotate();
        assert_eq!(st.pending_pan_dx, 0.0);
        assert_eq!(st.pending_pan_dy, 0.0);
        assert_eq!(st.pending_rotate_rad, 0.0);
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
