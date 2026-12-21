//! One sample per visible canvas frame callback. A sample never requests a redraw.
use std::sync::Mutex;

/// Safety bound for OS sleep / unnotified clock jumps. Platform hosts also call
/// `reset_frame_clock()` explicitly whenever a surface is hidden, suspended,
/// minimized, unmapped, or switching display clocks, so genuine slow frames
/// down to 1 FPS (<= 1000 ms) remain observable.
const CLOCK_DISCONTINUITY_MS: f64 = 1000.0;

#[derive(Default)]
struct FrameWindow {
    start_ms: f64,
    last_ms: Option<f64>,
    intervals: u32,
}

impl FrameWindow {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn tick(&mut self, now_ms: f64) -> Option<(u32, u32)> {
        if !now_ms.is_finite() {
            return None;
        }
        let last = self.last_ms.replace(now_ms);
        // A newly mounted view, resumed clock, changed screen clock, or OS sleep
        // needs a fresh baseline. Do not count time asleep as a slow frame.
        if last.is_none_or(|prev| now_ms < prev || now_ms - prev > CLOCK_DISCONTINUITY_MS) {
            self.start_ms = now_ms;
            self.intervals = 0;
            return None;
        }
        if last == Some(now_ms) {
            return None;
        }
        self.intervals += 1;
        let elapsed = now_ms - self.start_ms;
        if elapsed < 500.0 {
            return None;
        }
        let ms = elapsed / f64::from(self.intervals);
        self.start_ms = now_ms;
        self.intervals = 0;
        Some(((10_000.0 / ms).round() as u32, (ms * 1000.0).round() as u32))
    }
}

// The bridge owns one active canvas. Never hold its engine lock on a display tick.
static WINDOW: Mutex<FrameWindow> = Mutex::new(FrameWindow {
    start_ms: 0.0,
    last_ms: None,
    intervals: 0,
});

pub(super) fn reset() {
    WINDOW.lock().unwrap_or_else(|e| e.into_inner()).reset();
}

/// Clear the active display-clock baseline when the canvas surface is hidden,
/// suspended, minimized, unmapped, or switching monitors, without erasing the
/// last published status bar reading.
pub fn reset_frame_clock() {
    reset();
}

/// Headless bridges and hosts waiting for their first tick still need an
/// immediate wake when a stroke ends.
pub(super) fn has_clock() -> bool {
    WINDOW
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .last_ms
        .is_some()
}

/// The supplied timestamp is the platform frame clock in milliseconds.
pub fn frame_tick(now_ms: f64) -> u32 {
    let sample = WINDOW
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .tick(now_ms);
    let publish = super::take_frame_requests();
    let perf = sample.is_some_and(|(fps, us)| super::queue_perf_sample(fps, us));
    if publish || perf {
        super::wake_engine();
    }
    super::live_sample().0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_frame_intervals_including_idle_and_dropped_frames() {
        let mut clock = FrameWindow::default();
        assert_eq!(clock.tick(0.0), None);
        for hz in [60, 120, 30, 144] {
            let start = clock.start_ms;
            for i in 1..hz / 2 {
                let ms = start + f64::from(i) * 1000.0 / f64::from(hz);
                assert_eq!(clock.tick(ms), None);
                assert_eq!(clock.tick(ms), None);
            }
            assert_eq!(
                clock.tick(start + 500.0),
                Some((hz * 10, (1_000_000.0 / f64::from(hz)).round() as u32))
            );
        }
    }

    #[test]
    fn resume_and_clock_changes_discard_the_old_window_while_preserving_slow_frames() {
        let mut clock = FrameWindow::default();
        for ms in [100.0, 400.0, 8000.0, 8050.0, 5.0, f64::NAN, 255.0] {
            assert_eq!(clock.tick(ms), None);
        }
        // Genuine 4 FPS slow frames (250 ms/frame) must still be reported accurately.
        assert_eq!(clock.tick(505.0), Some((40, 250_000)));

        // Genuine 2 FPS slow frames (500 ms/frame) must also be reported accurately.
        let mut slow = FrameWindow::default();
        assert_eq!(slow.tick(0.0), None);
        assert_eq!(slow.tick(500.0), Some((20, 500_000)));
    }

    #[test]
    fn explicit_reset_drops_suspended_gap_such_as_997ms_compositor_throttle() {
        let mut clock = FrameWindow::default();
        assert_eq!(clock.tick(1000.0), None);
        assert_eq!(clock.tick(1016.0), None);

        // Window enters SUSPENDED / hidden / unmapped: host resets the clock
        // instead of feeding throttled 1 Hz (~997 ms) compositor fallback ticks.
        clock.reset();
        assert!(clock.last_ms.is_none());

        // First visible tick after resume re-establishes the baseline cleanly,
        // even if 997 ms elapsed since the last active frame.
        assert_eq!(clock.tick(2013.0), None);

        // Subsequent steady 60 FPS stream samples cleanly with zero 997 ms spike.
        let mut sample = None;
        for i in 1..=30 {
            sample = clock.tick(2013.0 + f64::from(i) * 1000.0 / 60.0);
        }
        assert_eq!(sample, Some((600, 16_667)));
    }
}
