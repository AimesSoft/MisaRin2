//! Input state shared by the GTK canvas and the pressure test pad.
use crate::core_state::{DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH};

#[cfg(target_os = "linux")]
pub mod xi2;

/// Whether a stylus `down` should start a new stroke, resume the stroke kept
/// alive across a cancelled gesture, or be ignored as a duplicate press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylusDownAction {
    StartStroke,
    ResumeCancelledStroke,
    IgnoreDuplicate,
}

/// What a cancelled GTK stylus gesture means for the active stylus contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylusCancelAction {
    Ignored,
    KeepStrokeAlive,
    CancelStroke,
}

/// Last genuine contact payload used when finalizing a cancelled freehand
/// stroke with `POINTER_UP` so the stroke commits at its last contact point
/// rather than connecting to `(0, 0)` or a new hover coordinate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StylusFinalization {
    pub canvas_x: f64,
    pub canvas_y: f64,
    pub device_type: u32,
}

/// Tracks GTK stylus contact ownership across `down` / `motion` / `cancel` /
/// `up` and hover (`proximity`) events.
///
/// GTK4 / Wayland compositors can cancel `GtkGestureStylus` when the pen tip
/// crosses outside the canvas or window surface while still pressed. When a
/// freehand stroke is active in core, we keep it alive in the `cancelled`
/// suspended state:
/// - A subsequent `down` or `motion` resumes the exact same stroke.
/// - A hover-only `proximity`, `up`, mouse/touch takeover, tool change, or
///   unmap finalizes the suspended stroke at `last_canvas_pos` via
///   `take_cancelled_finalization()` so nothing gets stuck or draws a stray
///   line.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StylusContactState {
    active: bool,
    cancelled: bool,
    last_canvas_pos: Option<(f64, f64)>,
    last_device: u32,
}

impl StylusContactState {
    pub fn is_active(self) -> bool {
        self.active
    }

    /// True only while the stylus is actively touching the canvas (not suspended
    /// after a gesture cancel). Use this for touch-guard and spray ticking so a
    /// pen lifted outside the canvas can never stall UI touch or spray forever.
    pub fn is_live_contact(self) -> bool {
        self.active && !self.cancelled
    }

    pub fn is_cancelled(self) -> bool {
        self.active && self.cancelled
    }

    pub fn last_canvas_pos(self) -> Option<(f64, f64)> {
        self.last_canvas_pos
    }

    pub fn last_device(self) -> u32 {
        if self.last_device == 0 {
            DEVICE_STYLUS
        } else {
            self.last_device
        }
    }

    pub fn down_action(self) -> StylusDownAction {
        if !self.active {
            StylusDownAction::StartStroke
        } else if self.cancelled {
            StylusDownAction::ResumeCancelledStroke
        } else {
            StylusDownAction::IgnoreDuplicate
        }
    }

    pub fn begin(&mut self, device_type: u32) {
        self.active = true;
        self.cancelled = false;
        self.last_canvas_pos = None;
        self.last_device = device_type;
    }

    pub fn record_contact(&mut self, canvas_x: f64, canvas_y: f64, device_type: u32) {
        if canvas_x.is_finite() && canvas_y.is_finite() {
            self.last_canvas_pos = Some((canvas_x, canvas_y));
        }
        self.last_device = device_type;
    }

    /// Returns true when an existing cancelled stroke was resumed.
    pub fn resume_cancelled(&mut self) -> bool {
        if self.active && self.cancelled {
            self.cancelled = false;
            true
        } else {
            false
        }
    }

    pub fn cancel(&mut self, keep_stroke_alive: bool) -> StylusCancelAction {
        if !self.active {
            return StylusCancelAction::Ignored;
        }
        if keep_stroke_alive {
            self.cancelled = true;
            StylusCancelAction::KeepStrokeAlive
        } else {
            *self = Self::default();
            StylusCancelAction::CancelStroke
        }
    }

    /// A `motion` signal is only emitted while the stylus tip is pressed.
    /// Returns true when there is an active stroke to continue.
    pub fn touch_motion(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.cancelled = false;
        true
    }

    /// Consumes a suspended (cancelled) freehand stroke so the caller can commit
    /// it via `POINTER_UP` at the exact last contact coordinate.
    pub fn take_cancelled_finalization(&mut self) -> Option<StylusFinalization> {
        if self.active && self.cancelled {
            let (canvas_x, canvas_y) = self.last_canvas_pos.unwrap_or((0.0, 0.0));
            let device_type = self.last_device();
            *self = Self::default();
            Some(StylusFinalization {
                canvas_x,
                canvas_y,
                device_type,
            })
        } else {
            None
        }
    }

    /// Finalizes the active contact on `up`. Returns true if a stroke was active.
    pub fn finish_up(&mut self) -> bool {
        let was_active = self.active;
        *self = Self::default();
        was_active
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// XInput2 may supply Abs Pressure on a logical mouse without a GdkDeviceTool.
/// A real mouse also has an axis slot, zero-filled by GDK. Only a positive
/// pressure identifies a pen in that case. Keep that identity through lift.
#[derive(Default)]
pub struct DragInput {
    touch: bool,
    pressure: Option<f64>,
}

impl DragInput {
    pub fn begin(&mut self, touch: bool, pen: bool) {
        self.touch = touch;
        self.pressure = pen.then_some(0.0);
    }

    pub fn sample(&mut self, axis: Option<f64>, release: bool) -> (u32, f64) {
        let fallback = if release { 0.0 } else { 1.0 };
        if self.touch {
            return (DEVICE_TOUCH, fallback);
        }
        if let Some(p) = axis.filter(|p| p.is_finite() && *p >= 0.0)
            && (p > 0.0 || self.pressure.is_some())
        {
            self.pressure = Some(p.min(1.0));
        } else if release && self.pressure.is_some() {
            self.pressure = Some(0.0);
        }
        match self.pressure {
            Some(p) => (DEVICE_STYLUS, p),
            // Constant-width mouse strokes ignore raw pressure. Preserve an
            // explicit zero in case the next motion identifies a tablet.
            None => (DEVICE_MOUSE, if axis == Some(0.0) { 0.0 } else { fallback }),
        }
    }
}

/// Anchor a gesture to the canvas clock once. GDK timestamps are wrapping
/// millisecond counters. Dispatch time varies with frame batching and UI load.
#[derive(Default)]
pub struct EventClock {
    start: u32,
    origin_ms: f64,
}

impl EventClock {
    pub fn begin(&mut self, time: u32, now_ms: f64) {
        self.start = time;
        self.origin_ms = now_ms;
    }

    pub fn sample(&self, time: u32, now_ms: f64) -> Option<f64> {
        if self.start == 0 || time == 0 {
            return Some(now_ms);
        }
        let elapsed = time.wrapping_sub(self.start) as i32;
        // The first coalesced motion can still contain pre-contact hover.
        (elapsed >= 0).then_some(self.origin_ms + f64::from(elapsed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_can_arrive_after_down_and_reach_zero_before_release() {
        let mut drag = DragInput::default();
        drag.begin(false, false);
        assert_eq!(drag.sample(Some(0.0), false), (DEVICE_MOUSE, 0.0));
        assert_eq!(drag.sample(Some(0.4), false), (DEVICE_STYLUS, 0.4));
        assert_eq!(drag.sample(None, false), (DEVICE_STYLUS, 0.4));
        assert_eq!(drag.sample(Some(0.0), false), (DEVICE_STYLUS, 0.0));
        assert_eq!(drag.sample(None, true), (DEVICE_STYLUS, 0.0));
        drag.begin(false, false);
        assert_eq!(drag.sample(Some(0.0), false), (DEVICE_MOUSE, 0.0));
        assert_eq!(drag.sample(None, true), (DEVICE_MOUSE, 0.0));
    }

    #[test]
    fn touch_pressure_and_invalid_axes_do_not_promote_a_drag() {
        let mut drag = DragInput::default();
        drag.begin(true, false);
        assert_eq!(drag.sample(Some(0.8), false), (DEVICE_TOUCH, 1.0));
        drag.begin(false, false);
        assert_eq!(drag.sample(Some(f64::NAN), false), (DEVICE_MOUSE, 1.0));
        drag.begin(false, true);
        assert_eq!(drag.sample(None, false), (DEVICE_STYLUS, 0.0));
        assert_eq!(drag.sample(Some(0.7), false), (DEVICE_STYLUS, 0.7));
        assert_eq!(drag.sample(None, true), (DEVICE_STYLUS, 0.0));
    }

    #[test]
    fn coalesced_samples_use_device_intervals_and_exclude_hover_across_wrap() {
        let mut clock = EventClock::default();
        clock.begin(u32::MAX - 5, 150.0);
        assert_eq!(clock.sample(u32::MAX - 8, 210.0), None);
        assert_eq!(clock.sample(u32::MAX - 1, 210.0), Some(154.0));
        assert_eq!(clock.sample(2, 210.0), Some(158.0));
        clock.begin(0, 220.0);
        assert_eq!(clock.sample(0, 225.0), Some(225.0));
    }

    #[test]
    fn stylus_reenter_down_and_motion_after_cancel_resume_same_stroke() {
        let mut state = StylusContactState::default();
        assert_eq!(state.down_action(), StylusDownAction::StartStroke);
        assert!(!state.is_live_contact());

        state.begin(DEVICE_STYLUS);
        state.record_contact(120.0, 80.0, DEVICE_STYLUS);
        assert!(state.is_active());
        assert!(state.is_live_contact());
        assert!(!state.is_cancelled());

        assert_eq!(state.cancel(true), StylusCancelAction::KeepStrokeAlive);
        assert!(state.is_active());
        assert!(state.is_cancelled());
        // Cancelled state must not hold touch guard or spray ticking forever.
        assert!(!state.is_live_contact());

        assert_eq!(state.down_action(), StylusDownAction::ResumeCancelledStroke);
        assert!(state.resume_cancelled());
        state.record_contact(150.0, 95.0, DEVICE_STYLUS);
        assert!(state.is_live_contact());
        assert!(!state.is_cancelled());
        assert_eq!(state.down_action(), StylusDownAction::IgnoreDuplicate);

        assert_eq!(state.cancel(true), StylusCancelAction::KeepStrokeAlive);
        assert!(state.touch_motion());
        assert!(state.is_live_contact());
        assert!(!state.is_cancelled());

        assert!(state.finish_up());
        assert!(!state.is_active());
        assert_eq!(state.down_action(), StylusDownAction::StartStroke);
    }

    #[test]
    fn stylus_finalization_preserves_last_contact_point_and_device() {
        use crate::core_state::DEVICE_STYLUS_ERASER;

        let mut state = StylusContactState::default();
        state.begin(DEVICE_STYLUS_ERASER);
        state.record_contact(240.5, 310.25, DEVICE_STYLUS_ERASER);
        assert_eq!(state.cancel(true), StylusCancelAction::KeepStrokeAlive);

        let fin = state
            .take_cancelled_finalization()
            .expect("cancelled stroke should finalize at last contact point");
        assert_eq!(
            fin,
            StylusFinalization {
                canvas_x: 240.5,
                canvas_y: 310.25,
                device_type: DEVICE_STYLUS_ERASER,
            }
        );
        assert!(!state.is_active());
        assert!(!state.is_cancelled());
        assert_eq!(state.down_action(), StylusDownAction::StartStroke);
        assert_eq!(state.take_cancelled_finalization(), None);
    }

    #[test]
    fn stylus_non_freehand_cancel_and_live_finalization_noop() {
        let mut state = StylusContactState::default();
        assert_eq!(state.cancel(true), StylusCancelAction::Ignored);

        state.begin(DEVICE_STYLUS);
        state.record_contact(40.0, 50.0, DEVICE_STYLUS);
        // Active uncancelled contact must not be finalized by proximity/takeover check.
        assert_eq!(state.take_cancelled_finalization(), None);
        assert!(state.is_live_contact());

        // Non-freehand cancel resets immediately.
        assert_eq!(state.cancel(false), StylusCancelAction::CancelStroke);
        assert!(!state.is_active());
        assert_eq!(state.down_action(), StylusDownAction::StartStroke);

        // Reset clears suspended state cleanly (e.g. on unmap).
        state.begin(DEVICE_STYLUS);
        assert_eq!(state.cancel(true), StylusCancelAction::KeepStrokeAlive);
        state.reset();
        assert!(!state.is_active());
    }

    #[test]
    fn core_freehand_stroke_flag_tracks_tools_eraser_and_prevents_stray_line_on_finalize() {
        use crate::MisaRinEngine;
        use crate::core_state::{
            DEVICE_STYLUS_ERASER, MOD_ALT, MOD_CTRL, POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE,
            POINTER_UP,
        };
        use misa_rin_protocol::misarin::{CanvasTool, WorkspaceCommands as _};

        let dir =
            std::env::temp_dir().join(format!("misarin-freehand-flag-test-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine
            .new_canvas_with_options("freehand".into(), 200, 200, 0x0000_0000)
            .unwrap();
        let core_arc = engine.shared_core();
        let mut core = core_arc.lock().unwrap();
        core.prefs.primary_color = 0xFFFF_0000;
        core.prefs.pen_stroke_width = 6.0;
        assert!(!core.is_freehand_stroke_active());

        // 1. Freehand Pen stroke activates the flag and stays alive across edge cancel
        //    when finalized at the last real contact point (never drawing to (0, 0)).
        core.active_tool = CanvasTool::Pen;
        core.handle_pointer_event_detailed_ext(
            POINTER_DOWN,
            100.0,
            100.0,
            0.8,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            10.0,
        );
        assert!(core.is_freehand_stroke_active());
        core.handle_pointer_event_detailed_ext(
            POINTER_MOVE,
            160.0,
            100.0,
            0.8,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            20.0,
        );
        assert!(core.is_freehand_stroke_active());

        // Finalize at the saved last contact point (160, 100).
        core.handle_pointer_event_detailed_ext(
            POINTER_UP,
            160.0,
            100.0,
            0.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            30.0,
        );
        assert!(!core.is_freehand_stroke_active());

        let layer = core.active_doc().selected_layer().unwrap();
        // Stroke pixels exist along y=100, and top-left corner (0, 0) / (20, 20) stayed untouched.
        assert!(
            (layer.pixels[100 * 200 + 130] >> 24) > 0,
            "committed freehand stroke should keep painted pixels"
        );
        assert_eq!(
            layer.pixels[0] >> 24,
            0,
            "finalizing at last contact point must not draw a stray line to (0, 0)"
        );
        assert_eq!(
            layer.pixels[20 * 200 + 20] >> 24,
            0,
            "finalizing at last contact point must not draw a stray line across canvas"
        );

        // 2. Stylus tail eraser under a non-freehand tool (Shape) still counts as freehand.
        core.active_tool = CanvasTool::Shape;
        core.handle_pointer_event_detailed_ext(
            POINTER_DOWN,
            120.0,
            100.0,
            0.8,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS_ERASER,
            0,
            40.0,
        );
        assert!(core.is_freehand_stroke_active());
        core.handle_pointer_event_detailed_ext(
            POINTER_UP,
            120.0,
            100.0,
            0.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS_ERASER,
            0,
            50.0,
        );
        assert!(!core.is_freehand_stroke_active());

        // 3. Non-freehand tools (Shape, Alt eyedropper, Ctrl+Alt brush resize) must stay false.
        core.active_tool = CanvasTool::Shape;
        core.handle_pointer_event_detailed_ext(
            POINTER_DOWN,
            50.0,
            50.0,
            0.8,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            60.0,
        );
        assert!(!core.is_freehand_stroke_active());
        core.handle_pointer_event_detailed_ext(
            POINTER_CANCEL,
            50.0,
            50.0,
            0.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            70.0,
        );

        core.active_tool = CanvasTool::Pen;
        core.handle_pointer_event_detailed_ext(
            POINTER_DOWN,
            50.0,
            50.0,
            0.8,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            MOD_ALT,
            80.0,
        );
        assert!(!core.is_freehand_stroke_active());
        core.handle_pointer_event_detailed_ext(
            POINTER_CANCEL,
            50.0,
            50.0,
            0.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            MOD_ALT,
            90.0,
        );

        core.handle_pointer_event_detailed_ext(
            POINTER_DOWN,
            50.0,
            50.0,
            0.8,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            MOD_CTRL | MOD_ALT,
            100.0,
        );
        assert!(!core.is_freehand_stroke_active());
        core.handle_pointer_event_detailed_ext(
            POINTER_CANCEL,
            50.0,
            50.0,
            0.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            MOD_CTRL | MOD_ALT,
            110.0,
        );
        drop(core);
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
