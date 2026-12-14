//! One sample per visible canvas frame callback. A sample never requests a redraw.
use std::sync::Mutex;

/// Longer tick gaps mean the frame clock went to sleep (idle window), not a slow frame.
const IDLE_GAP_MS: f64 = 250.0;

#[derive(Default)]
struct FrameWindow {
    start_ms: f64,
    last_ms: Option<f64>,
    intervals: u32,
}

impl FrameWindow {
    fn tick(&mut self, now_ms: f64) -> Option<(u32, u32)> {
        if !now_ms.is_finite() {
            return None;
        }
        let last = self.last_ms.replace(now_ms);
        // A suspended window, changed screen clock or newly mounted view needs
        // a fresh baseline. Do not count time asleep as a slow frame: the platform
        // frame clock stops ticking while nothing redraws, so an idle window would
        // otherwise report the sleep length as the frame interval.
        if last.is_none_or(|prev| now_ms < prev || now_ms - prev > IDLE_GAP_MS) {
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
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = FrameWindow::default();
}

/// Headless bridges and hosts waiting for their first tick still need an
/// immediate wake when a stroke ends.
pub(super) fn has_clock() -> bool {
    WINDOW.lock().unwrap_or_else(|e| e.into_inner()).last_ms.is_some()
}

/// The supplied timestamp is the platform frame clock in milliseconds.
pub fn frame_tick(now_ms: f64) -> u32 {
    let sample = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).tick(now_ms);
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
    fn resume_and_clock_changes_discard_the_old_window() {
        let mut clock = FrameWindow::default();
        for ms in [100.0, 400.0, 8000.0, 8050.0, 5.0, f64::NAN, 255.0] {
            assert_eq!(clock.tick(ms), None);
        }
        assert_eq!(clock.tick(755.0), None);
        assert_eq!(clock.tick(775.0), None);

        // A steady 50 fps stream after any of those gaps still samples correctly.
        let mut clock = FrameWindow::default();
        assert_eq!(clock.tick(0.0), None);
        let mut sample = None;
        for i in 1..=30 {
            sample = clock.tick(f64::from(i) * 20.0);
            if sample.is_some() {
                break;
            }
        }
        assert_eq!(sample, Some((500, 20_000)));

        // A 300 ms gap is an idle frame clock, not a 3 fps frame.
        let mut clock = FrameWindow::default();
        assert_eq!(clock.tick(0.0), None);
        assert_eq!(clock.tick(300.0), None);
        assert_eq!(clock.tick(320.0), None);
    }
}
