//! Input state shared by the GTK canvas and the pressure test pad.
use crate::core_state::{DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH};

#[cfg(target_os = "linux")]
pub mod xi2;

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
}
