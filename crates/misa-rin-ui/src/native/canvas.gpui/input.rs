use super::{CanvasState, RULER_SIZE};
use bern_gpui::gpui::{
    self, Bounds, ClipboardItem, CursorStyle, KeyDownEvent, Modifiers, Pixels, StylusDevice,
    StylusPhase, Window,
};
use misa_rin_core::core_state::{
    DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER, GESTURE_PINCH_PAN_ROTATE, MOD_ALT, MOD_CTRL,
    MOD_META, MOD_SHIFT, POINTER_HOVER, POINTER_MOVE,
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

pub(super) const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(530);
pub(super) const MARCHING_ANTS_INTERVAL: Duration = Duration::from_millis(33);
pub(super) const SCROLL_SETTLE_DELAY: Duration = Duration::from_millis(120);

pub(super) fn wrap_angle_rad(mut rad: f64) -> f64 {
    while rad > std::f64::consts::PI {
        rad -= std::f64::consts::TAU;
    }
    while rad <= -std::f64::consts::PI {
        rad += std::f64::consts::TAU;
    }
    rad
}

pub(super) fn hover_pos_in_paint_area(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Option<(f64, f64)> {
    if x >= RULER_SIZE && y >= RULER_SIZE && x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}

pub(super) fn modifiers_to_core_bits(m: Modifiers) -> u32 {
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

pub(super) fn local_pos(bounds: Bounds<Pixels>, pos: gpui::Point<Pixels>) -> (f64, f64) {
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
pub(super) struct PointerDetails {
    pub(super) pressure: f64,
    pub(super) tilt_x: f64,
    pub(super) tilt_y: f64,
    pub(super) rotation_deg: f64,
    pub(super) device: u32,
    #[cfg(test)]
    pub(super) is_stylus: bool,
    pub(super) phase: Option<StylusPhase>,
}

impl PointerDetails {
    pub(super) fn from_sample(sample: gpui::StylusSample) -> Self {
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

    pub(super) fn from_window(window: &Window) -> Self {
        Self::from_sample(window.stylus_sample())
    }

    pub(super) fn is_proximity_end(self) -> bool {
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

pub(super) const MOUSE_FAST_FLICK_THRESHOLD_PX: f64 = 6.0;
pub(super) const MOUSE_ARC_STEP_PX: f64 = 3.0;
const MOUSE_MIN_END_GAP_PX: f64 = 0.5 * MOUSE_ARC_STEP_PX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PendingMouseMove {
    pub(super) kind: u32,
    pub(super) vx: f64,
    pub(super) vy: f64,
    pub(super) cx_pos: f64,
    pub(super) cy_pos: f64,
    pub(super) pointer: PointerDetails,
    pub(super) mods: u32,
    pub(super) ts: f64,
    pub(super) freehand: bool,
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
pub(super) fn coalesce_pending_mouse_moves(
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

pub(super) fn schedule_marching_ants_timer(state: &Rc<RefCell<CanvasState>>, cx: &mut gpui::App) {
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

pub(super) fn schedule_caret_blink_timer(state: &Rc<RefCell<CanvasState>>, cx: &mut gpui::App) {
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

pub(super) fn schedule_scroll_settle(state: &Rc<RefCell<CanvasState>>, cx: &mut gpui::App) {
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

pub(super) fn handle_text_key_down(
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
