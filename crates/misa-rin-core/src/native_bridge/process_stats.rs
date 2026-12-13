//! Process-wide CPU usage for the performance HUD.
//!
//! Sampling is throttled to twice a second and never wakes the engine. The
//! value is the share of one CPU core, so a multithreaded rasterizer may
//! legitimately report more than 100%.

#[cfg(not(target_family = "wasm"))]
mod imp {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const SAMPLE_INTERVAL: Duration = Duration::from_millis(500);

    struct CpuWindow {
        last_at: Option<Instant>,
        last_cpu: Option<(Instant, Duration)>,
        cached_x10: u32,
    }

    impl CpuWindow {
        const fn new() -> Self {
            Self {
                last_at: None,
                last_cpu: None,
                cached_x10: 0,
            }
        }

        fn sample(&mut self) -> f64 {
            let now = Instant::now();
            if let Some(last) = self.last_at {
                if now.saturating_duration_since(last) < SAMPLE_INTERVAL {
                    return f64::from(self.cached_x10) / 10.0;
                }
            }
            let Some(cpu) = process_cpu_time() else {
                return f64::from(self.cached_x10) / 10.0;
            };
            self.last_at = Some(now);
            let Some((prev_at, prev_cpu)) = self.last_cpu.replace((now, cpu)) else {
                return 0.0;
            };
            let wall = now.saturating_duration_since(prev_at).as_secs_f64();
            let delta = cpu.saturating_sub(prev_cpu).as_secs_f64();
            self.cached_x10 = percent_x10(delta, wall);
            f64::from(self.cached_x10) / 10.0
        }
    }

    static WINDOW: Mutex<CpuWindow> = Mutex::new(CpuWindow::new());

    pub(crate) fn reset() {
        let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        *window = CpuWindow::new();
    }

    pub(crate) fn cpu_percent() -> f64 {
        WINDOW
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sample()
    }

    fn percent_x10(cpu_delta: f64, wall_delta: f64) -> u32 {
        if !cpu_delta.is_finite()
            || !wall_delta.is_finite()
            || cpu_delta <= 0.0
            || wall_delta <= 0.0
        {
            return 0;
        }
        ((cpu_delta / wall_delta * 100.0).clamp(0.0, 999.9) * 10.0).round() as u32
    }

    #[cfg(unix)]
    fn process_cpu_time() -> Option<Duration> {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
            return None;
        }
        let user = usage.ru_utime;
        let system = usage.ru_stime;
        let seconds = user.tv_sec as f64 + system.tv_sec as f64;
        let micros = user.tv_usec as f64 + system.tv_usec as f64;
        if !seconds.is_finite() || seconds < 0.0 {
            return None;
        }
        Some(Duration::from_secs_f64(seconds + micros * 1e-6))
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
        Some(Duration::from_nanos(
            ticks(times.kernel).saturating_add(ticks(times.user)) * 100,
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
        fn percent_x10_reports_one_core_shares() {
            assert_eq!(percent_x10(0.5, 1.0), 500);
            assert_eq!(percent_x10(1.5, 1.0), 1500);
            assert_eq!(percent_x10(0.0, 1.0), 0);
        }

        #[test]
        fn percent_x10_clamps_and_ignores_invalid_windows() {
            assert_eq!(percent_x10(20.0, 1.0), 9999);
            assert_eq!(percent_x10(-1.0, 1.0), 0);
            assert_eq!(percent_x10(1.0, 0.0), 0);
            assert_eq!(percent_x10(f64::NAN, 1.0), 0);
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) use imp::{cpu_percent, reset};

#[cfg(target_family = "wasm")]
pub(crate) fn cpu_percent() -> f64 {
    0.0
}

#[cfg(target_family = "wasm")]
pub(crate) fn reset() {}
