//! Process-wide CPU usage for the performance HUD.
//!
//! Sampled on the same 500 ms beat as `frame_stats` while the HUD is enabled.
//! The reported value is the share of one CPU core, so a multithreaded
//! rasterizer (e.g. rayon) may legitimately report more than 100%.

#[cfg(not(target_family = "wasm"))]
mod imp {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// Minimum wall-clock gap between OS CPU queries.
    ///
    /// Chosen below `frame_stats`'s 500 ms window so a baseline primed when the
    /// HUD opens still produces a live sample on the very first 500 ms window
    /// even if the display clock lands at 499.5 ms, while still throttling rapid
    /// `report_perf` calls or repeated failed OS queries.
    const MIN_SAMPLE_INTERVAL: Duration = Duration::from_millis(250);
    const MAX_CPU_PERCENT: f64 = 9999.9;

    #[derive(Debug, Default)]
    struct CpuWindow {
        last_attempt: Option<Instant>,
        last_cpu: Option<Duration>,
        cached_x10: u32,
    }

    impl CpuWindow {
        const fn new() -> Self {
            Self {
                last_attempt: None,
                last_cpu: None,
                cached_x10: 0,
            }
        }

        fn prime_at(&mut self, now: Instant, read_cpu: impl FnOnce() -> Option<Duration>) {
            self.last_attempt = Some(now);
            self.last_cpu = read_cpu();
            self.cached_x10 = 0;
        }

        fn sample_at(
            &mut self,
            now: Instant,
            read_cpu: impl FnOnce() -> Option<Duration>,
        ) -> u32 {
            let elapsed = if let Some(prev_at) = self.last_attempt {
                match now.checked_duration_since(prev_at) {
                    Some(delta) if delta < MIN_SAMPLE_INTERVAL => return self.cached_x10,
                    Some(delta) => Some(delta),
                    // Non-monotonic / backwards wall timestamp: discard old baseline
                    // and re-anchor without emitting a bogus spike.
                    None => {
                        self.last_attempt = Some(now);
                        self.last_cpu = read_cpu();
                        return self.cached_x10;
                    }
                }
            } else {
                None
            };

            self.last_attempt = Some(now);
            let Some(cpu) = read_cpu() else {
                // Drop the prior baseline so a later recovery never divides a
                // multi-window CPU delta by a shorter wall interval, while
                // `last_attempt` still throttles retries for MIN_SAMPLE_INTERVAL.
                self.last_cpu = None;
                return self.cached_x10;
            };

            let Some(prev_cpu) = self.last_cpu.replace(cpu) else {
                self.cached_x10 = 0;
                return 0;
            };
            let Some(wall) = elapsed else {
                self.cached_x10 = 0;
                return 0;
            };
            let delta = cpu.checked_sub(prev_cpu).unwrap_or(Duration::ZERO);
            self.cached_x10 = percent_x10(delta.as_secs_f64(), wall.as_secs_f64());
            self.cached_x10
        }
    }

    static WINDOW: Mutex<CpuWindow> = Mutex::new(CpuWindow::new());

    pub(crate) fn reset() {
        let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        *window = CpuWindow::new();
    }

    pub(crate) fn prime() {
        let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        window.prime_at(Instant::now(), process_cpu_time);
    }

    pub(crate) fn sample_x10() -> u32 {
        WINDOW
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sample_at(Instant::now(), process_cpu_time)
    }

    fn percent_x10(cpu_delta: f64, wall_delta: f64) -> u32 {
        if !cpu_delta.is_finite()
            || !wall_delta.is_finite()
            || cpu_delta <= 0.0
            || wall_delta <= 0.0
        {
            return 0;
        }
        ((cpu_delta / wall_delta * 100.0).clamp(0.0, MAX_CPU_PERCENT) * 10.0).round() as u32
    }

    #[cfg(unix)]
    fn timeval_to_duration(tv: libc::timeval) -> Option<Duration> {
        if tv.tv_sec < 0 || tv.tv_usec < 0 {
            return None;
        }
        let secs = u64::try_from(tv.tv_sec).ok()?;
        let micros = u64::try_from(tv.tv_usec).ok()?;
        let extra_secs = micros / 1_000_000;
        let rem_micros = (micros % 1_000_000) as u32;
        Some(Duration::new(secs.checked_add(extra_secs)?, rem_micros * 1_000))
    }

    #[cfg(unix)]
    fn process_cpu_time() -> Option<Duration> {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
            return None;
        }
        let user = timeval_to_duration(usage.ru_utime)?;
        let system = timeval_to_duration(usage.ru_stime)?;
        user.checked_add(system)
    }

    #[cfg(any(windows, test))]
    fn filetime_ticks_to_duration(kernel_ticks: u64, user_ticks: u64) -> Duration {
        let total = u128::from(kernel_ticks) + u128::from(user_ticks);
        let secs = (total / 10_000_000).min(u128::from(u64::MAX)) as u64;
        let nanos = ((total % 10_000_000) * 100) as u32;
        Duration::new(secs, nanos)
    }

    #[cfg(windows)]
    fn process_cpu_time() -> Option<Duration> {
        #[repr(C)]
        #[derive(Default)]
        struct FileTime {
            low: u32,
            high: u32,
        }

        #[repr(C)]
        #[derive(Default)]
        struct ProcessTimes {
            creation: FileTime,
            exit: FileTime,
            kernel: FileTime,
            user: FileTime,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn GetProcessTimes(
                process: *mut core::ffi::c_void,
                creation: *mut FileTime,
                exit: *mut FileTime,
                kernel: *mut FileTime,
                user: *mut FileTime,
            ) -> i32;
        }

        fn ticks(value: FileTime) -> u64 {
            (u64::from(value.high) << 32) | u64::from(value.low)
        }

        let mut times = ProcessTimes::default();
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut times.creation,
                &mut times.exit,
                &mut times.kernel,
                &mut times.user,
            )
        };
        if ok == 0 {
            return None;
        }
        Some(filetime_ticks_to_duration(
            ticks(times.kernel),
            ticks(times.user),
        ))
    }

    #[cfg(not(any(unix, windows)))]
    fn process_cpu_time() -> Option<Duration> {
        None
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn percent_x10_reports_one_core_and_multicore_shares() {
            assert_eq!(percent_x10(0.5, 1.0), 500);
            assert_eq!(percent_x10(1.5, 1.0), 1500);
            assert_eq!(percent_x10(16.0, 1.0), 16_000);
            assert_eq!(percent_x10(0.0, 1.0), 0);
        }

        #[test]
        fn percent_x10_clamps_and_ignores_invalid_windows() {
            assert_eq!(percent_x10(120.0, 1.0), 99_999);
            assert_eq!(percent_x10(-1.0, 1.0), 0);
            assert_eq!(percent_x10(1.0, 0.0), 0);
            assert_eq!(percent_x10(f64::NAN, 1.0), 0);
            assert_eq!(percent_x10(f64::INFINITY, 1.0), 0);
        }

        #[test]
        fn window_prime_samples_on_first_beat_even_slightly_under_500ms() {
            let base = Instant::now();
            let mut win = CpuWindow::new();

            win.prime_at(base, || Some(Duration::from_millis(100)));
            assert_eq!(win.cached_x10, 0);

            // First 500 ms display beat arrives slightly early at 499 ms: must NOT be skipped.
            let sample = win.sample_at(base + Duration::from_millis(499), || {
                Some(Duration::from_millis(349))
            });
            // 249 ms CPU / 499 ms wall ~= 49.9% -> 499
            assert_eq!(sample, 499);
        }

        #[test]
        fn window_baseline_throttling_multicore_and_reset() {
            let base = Instant::now();
            let mut win = CpuWindow::new();

            // First sample without prime establishes baseline and returns 0.
            assert_eq!(win.sample_at(base, || Some(Duration::from_millis(10))), 0);

            // Calls within MIN_SAMPLE_INTERVAL must be throttled without calling read_cpu.
            let mut called = false;
            assert_eq!(
                win.sample_at(base + Duration::from_millis(100), || {
                    called = true;
                    Some(Duration::from_millis(999))
                }),
                0
            );
            assert!(!called, "throttled call must not invoke OS CPU reader");

            // 500 ms later with 200 ms CPU -> 40.0% (400).
            assert_eq!(
                win.sample_at(base + Duration::from_millis(500), || {
                    Some(Duration::from_millis(210))
                }),
                400
            );

            // Throttled call returns cached reading (400) without invoking read_cpu.
            let mut called = false;
            assert_eq!(
                win.sample_at(base + Duration::from_millis(700), || {
                    called = true;
                    Some(Duration::from_millis(999))
                }),
                400
            );
            assert!(!called);

            // 16-core full load over 500 ms = 8000 ms CPU -> 1600.0% (16000).
            assert_eq!(
                win.sample_at(base + Duration::from_millis(1000), || {
                    Some(Duration::from_millis(8210))
                }),
                16_000
            );

            // Reset clears baseline and cached value.
            win = CpuWindow::new();
            assert_eq!(
                win.sample_at(base + Duration::from_millis(1500), || {
                    Some(Duration::from_millis(9000))
                }),
                0
            );
        }

        #[test]
        fn window_failed_reader_still_throttles_and_rebaselines_cleanly() {
            let base = Instant::now();
            let mut win = CpuWindow::new();
            win.prime_at(base, || Some(Duration::from_millis(100)));
            assert_eq!(
                win.sample_at(base + Duration::from_millis(500), || {
                    Some(Duration::from_millis(350))
                }),
                500
            );

            // OS query fails at t=1000ms: keeps cached value (500) and records attempt time.
            assert_eq!(
                win.sample_at(base + Duration::from_millis(1000), || None),
                500
            );

            // Retry at t=1100ms must be throttled (no syscall storm).
            let mut called = false;
            assert_eq!(
                win.sample_at(base + Duration::from_millis(1100), || {
                    called = true;
                    Some(Duration::from_millis(400))
                }),
                500
            );
            assert!(!called, "failed OS query must still be throttled");

            // Recovery at t=1500ms re-establishes baseline instead of dividing against t=500ms.
            assert_eq!(
                win.sample_at(base + Duration::from_millis(1500), || {
                    Some(Duration::from_millis(900))
                }),
                0
            );
            // Next window at t=2000ms measures cleanly from t=1500ms (150ms / 500ms = 30.0%).
            assert_eq!(
                win.sample_at(base + Duration::from_millis(2000), || {
                    Some(Duration::from_millis(1050))
                }),
                300
            );
        }

        #[test]
        fn window_handles_backwards_wall_and_cpu_clocks_gracefully() {
            let base = Instant::now();
            let t1 = base + Duration::from_secs(10);
            let t0 = base + Duration::from_secs(5);
            let mut win = CpuWindow::new();

            win.prime_at(t1, || Some(Duration::from_millis(500)));
            // Backwards wall clock (t0 < t1) re-anchors without panic or bogus spike.
            assert_eq!(win.sample_at(t0, || Some(Duration::from_millis(600))), 0);
            // Subsequent forward sample from t0 works normally (100ms / 500ms = 20.0%).
            assert_eq!(
                win.sample_at(t0 + Duration::from_millis(500), || {
                    Some(Duration::from_millis(700))
                }),
                200
            );

            // Backwards CPU reading saturates to 0% rather than panicking.
            assert_eq!(
                win.sample_at(t0 + Duration::from_millis(1000), || {
                    Some(Duration::from_millis(400))
                }),
                0
            );
        }

        #[cfg(unix)]
        #[test]
        fn unix_timeval_conversion_rejects_negative_and_normalizes_micros() {
            assert_eq!(
                timeval_to_duration(libc::timeval {
                    tv_sec: -1,
                    tv_usec: 0,
                }),
                None
            );
            assert_eq!(
                timeval_to_duration(libc::timeval {
                    tv_sec: 1,
                    tv_usec: -5,
                }),
                None
            );
            assert_eq!(
                timeval_to_duration(libc::timeval {
                    tv_sec: 2,
                    tv_usec: 1_250_000,
                }),
                Some(Duration::new(3, 250_000_000))
            );
        }

        #[test]
        fn windows_filetime_ticks_conversion_avoids_u64_nanos_overflow() {
            // 10_000_000 ticks = 1 second.
            assert_eq!(
                filetime_ticks_to_duration(15_000_000, 25_000_005),
                Duration::new(4, 500)
            );
            // Very large tick count that would overflow `u64 * 100` nanoseconds.
            let huge = u64::MAX / 10;
            let dur = filetime_ticks_to_duration(huge, huge);
            let expected_total = u128::from(huge) * 2;
            assert_eq!(dur.as_secs(), (expected_total / 10_000_000) as u64);
            assert_eq!(
                dur.subsec_nanos(),
                ((expected_total % 10_000_000) * 100) as u32
            );
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) use imp::{prime, reset, sample_x10};

#[cfg(target_family = "wasm")]
pub(crate) fn reset() {}

#[cfg(target_family = "wasm")]
pub(crate) fn prime() {}

#[cfg(target_family = "wasm")]
pub(crate) fn sample_x10() -> u32 {
    0
}
