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

        fn sample_at(&mut self, now: Instant, read_cpu: impl FnOnce() -> Option<Duration>) -> u32 {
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
        Some(Duration::new(
            secs.checked_add(extra_secs)?,
            rem_micros * 1_000,
        ))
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

/// Converts the process-wide CPU share stored in tenths of a percent into
/// logical CPU cores (100% = one full logical CPU).
pub(crate) fn cpu_cores_from_percent_x10(percent_x10: u32) -> f64 {
    f64::from(percent_x10) / 1000.0
}

/// Returns the number of online logical CPUs in the machine (or container
/// cgroup quota/cpuset limit on Linux).
///
/// Deliberately ignores per-thread affinity masks so the HUD's normalized
/// machine percentage means the same thing on every thread configuration.
/// Falls back to `available_parallelism` when the platform cannot report
/// online CPUs.
#[cfg(any(target_os = "linux", test))]
fn parse_cpu_list_cpus(list: &str) -> Option<u32> {
    let mut total: u32 = 0;
    for part in list.trim().split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mut bounds = part.split('-');
        let start: u32 = bounds.next()?.trim().parse().ok()?;
        let end: u32 = match bounds.next() {
            Some(end) => end.trim().parse().ok()?,
            None => start,
        };
        if bounds.next().is_some() || end < start {
            return None;
        }
        total = total.checked_add(end.checked_sub(start)?.checked_add(1)?)?;
    }
    (total > 0).then_some(total)
}

#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Default, PartialEq, Eq)]
struct CgroupPaths {
    unified: Option<String>,
    cpuset_v1: Option<String>,
    cpu_v1: Option<String>,
}

#[cfg(any(target_os = "linux", test))]
fn normalize_cgroup_rel_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return Some(String::new());
    }
    if trimmed
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    Some(trimmed.to_string())
}

#[cfg(any(target_os = "linux", test))]
fn parse_proc_self_cgroup(content: &str) -> CgroupPaths {
    let mut paths = CgroupPaths::default();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut fields = line.splitn(3, ':');
        let (Some(hierarchy), Some(controllers), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Some(rel) = normalize_cgroup_rel_path(path) else {
            continue;
        };
        if hierarchy == "0" && controllers.is_empty() {
            paths.unified = Some(rel);
            continue;
        }
        for controller in controllers.split(',') {
            match controller.trim() {
                "cpuset" => paths.cpuset_v1 = Some(rel.clone()),
                "cpu" => paths.cpu_v1 = Some(rel.clone()),
                _ => {}
            }
        }
    }
    paths
}

#[cfg(any(target_os = "linux", test))]
fn parse_cgroup_v2_cpu_max(content: &str) -> Option<u32> {
    let mut parts = content.split_whitespace();
    let quota_str = parts.next()?;
    if quota_str == "max" {
        return None;
    }
    let period_str = parts.next()?;
    let quota: u64 = quota_str.parse().ok()?;
    let period: u64 = period_str.parse().ok()?;
    if quota == 0 || period == 0 {
        return None;
    }
    Some(quota.div_ceil(period).clamp(1, u64::from(u32::MAX)) as u32)
}

#[cfg(any(target_os = "linux", test))]
fn parse_cgroup_v1_cpu_quota(quota_content: &str, period_content: &str) -> Option<u32> {
    let quota: i64 = quota_content.trim().parse().ok()?;
    let period: i64 = period_content.trim().parse().ok()?;
    if quota <= 0 || period <= 0 {
        return None;
    }
    let quota = quota as u64;
    let period = period as u64;
    Some(quota.div_ceil(period).clamp(1, u64::from(u32::MAX)) as u32)
}

#[cfg(any(target_os = "linux", test))]
fn combine_cgroup_cpu_limits(cpuset: Option<u32>, quota: Option<u32>) -> Option<u32> {
    match (cpuset.filter(|&v| v > 0), quota.filter(|&v| v > 0)) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

#[cfg(target_os = "linux")]
fn cgroup_ancestor_dirs(root: &str, rel: &str) -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    let root_path = PathBuf::from(root);
    let mut dirs = Vec::new();
    if !rel.is_empty() {
        let mut current = root_path.join(rel);
        loop {
            dirs.push(current.clone());
            if current == root_path {
                break;
            }
            let Some(parent) = current.parent() else {
                break;
            };
            current = parent.to_path_buf();
            if !current.starts_with(&root_path) {
                break;
            }
        }
    } else {
        dirs.push(root_path);
    }
    dirs
}

#[cfg(target_os = "linux")]
fn cgroup_logical_cpu_count() -> Option<u32> {
    let paths = std::fs::read_to_string("/proc/self/cgroup")
        .map(|text| parse_proc_self_cgroup(&text))
        .unwrap_or_default();

    let mut cpuset_limit: Option<u32> = None;
    if let Some(rel) = paths.unified.as_deref() {
        for dir in cgroup_ancestor_dirs("/sys/fs/cgroup", rel) {
            for name in ["cpuset.cpus.effective", "cpuset.cpus"] {
                if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
                    if let Some(count) = parse_cpu_list_cpus(&text) {
                        cpuset_limit = Some(count);
                        break;
                    }
                }
            }
            if cpuset_limit.is_some() {
                break;
            }
        }
    }
    if cpuset_limit.is_none() {
        let v1_rel = paths.cpuset_v1.as_deref().unwrap_or("");
        for dir in cgroup_ancestor_dirs("/sys/fs/cgroup/cpuset", v1_rel) {
            for name in ["cpuset.effective_cpus", "cpuset.cpus"] {
                if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
                    if let Some(count) = parse_cpu_list_cpus(&text) {
                        cpuset_limit = Some(count);
                        break;
                    }
                }
            }
            if cpuset_limit.is_some() {
                break;
            }
        }
    }
    if cpuset_limit.is_none() {
        for path in [
            "/sys/fs/cgroup/cpuset.cpus.effective",
            "/sys/fs/cgroup/cpuset.cpus",
            "/sys/fs/cgroup/cpuset/cpuset.effective_cpus",
            "/sys/fs/cgroup/cpuset/cpuset.cpus",
        ] {
            if let Ok(text) = std::fs::read_to_string(path) {
                if let Some(count) = parse_cpu_list_cpus(&text) {
                    cpuset_limit = Some(count);
                    break;
                }
            }
        }
    }

    let mut quota_limit: Option<u32> = None;
    if let Some(rel) = paths.unified.as_deref() {
        for dir in cgroup_ancestor_dirs("/sys/fs/cgroup", rel) {
            if let Ok(text) = std::fs::read_to_string(dir.join("cpu.max")) {
                if let Some(limit) = parse_cgroup_v2_cpu_max(&text) {
                    quota_limit = Some(quota_limit.map_or(limit, |prev| prev.min(limit)));
                }
            }
        }
    }
    if quota_limit.is_none() {
        let v1_rel = paths.cpu_v1.as_deref().unwrap_or("");
        for root in ["/sys/fs/cgroup/cpu", "/sys/fs/cgroup/cpu,cpuacct"] {
            for dir in cgroup_ancestor_dirs(root, v1_rel) {
                let (Ok(quota_text), Ok(period_text)) = (
                    std::fs::read_to_string(dir.join("cpu.cfs_quota_us")),
                    std::fs::read_to_string(dir.join("cpu.cfs_period_us")),
                ) else {
                    continue;
                };
                if let Some(limit) = parse_cgroup_v1_cpu_quota(&quota_text, &period_text) {
                    quota_limit = Some(quota_limit.map_or(limit, |prev| prev.min(limit)));
                }
            }
            if quota_limit.is_some() {
                break;
            }
        }
    }
    if quota_limit.is_none() {
        if let Ok(text) = std::fs::read_to_string("/sys/fs/cgroup/cpu.max") {
            quota_limit = parse_cgroup_v2_cpu_max(&text);
        }
    }

    combine_cgroup_cpu_limits(cpuset_limit, quota_limit)
}

pub(crate) fn logical_cpu_count() -> u32 {
    #[cfg(target_family = "wasm")]
    {
        1
    }
    #[cfg(not(target_family = "wasm"))]
    {
        use std::sync::OnceLock;
        static COUNT: OnceLock<u32> = OnceLock::new();
        *COUNT.get_or_init(|| {
            #[cfg(unix)]
            let host_online: Option<u32> = {
                // SAFETY: sysconf has no pointer arguments or memory-safety preconditions.
                let online = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
                (online > 0).then(|| u32::try_from(online).unwrap_or(u32::MAX).max(1))
            };
            #[cfg(target_os = "linux")]
            if let Some(cgroup_count) = cgroup_logical_cpu_count() {
                let bounded = host_online.map_or(cgroup_count, |online| cgroup_count.min(online));
                return bounded.max(1);
            }
            #[cfg(unix)]
            if let Some(online) = host_online {
                return online;
            }
            std::thread::available_parallelism()
                .map(|n| n.get().min(u32::MAX as usize) as u32)
                .unwrap_or(1)
                .max(1)
        })
    }
}

/// Normalizes process CPU cores against the machine's online logical CPUs.
pub(crate) fn machine_percent_from_cores(cores: f64, logical_cpus: u32) -> f64 {
    if !cores.is_finite() || cores <= 0.0 {
        return 0.0;
    }
    let cpus = logical_cpus.max(1) as f64;
    (cores / cpus * 100.0).clamp(0.0, 100.0)
}

/// Process-wide CPU normalized to online logical CPUs (0..=100).
pub(crate) fn machine_percent_from_percent_x10(percent_x10: u32) -> f64 {
    machine_percent_from_cores(cpu_cores_from_percent_x10(percent_x10), logical_cpu_count())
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

#[cfg(test)]
mod portability_tests {
    use super::*;

    #[test]
    fn cpu_cores_and_machine_percent_are_presentation_independent() {
        assert!((cpu_cores_from_percent_x10(0) - 0.0).abs() < 1e-9);
        assert!((cpu_cores_from_percent_x10(1_100) - 1.10).abs() < 1e-9);
        assert!((machine_percent_from_cores(1.10, 20) - 5.5).abs() < 1e-9);
        assert!((machine_percent_from_cores(1.10, 2) - 55.0).abs() < 1e-9);
        assert!((machine_percent_from_cores(1.10, 1) - 100.0).abs() < 1e-9);
        assert!(
            (machine_percent_from_percent_x10(1_500)
                - 1500.0 / 1000.0 / logical_cpu_count() as f64 * 100.0)
                .abs()
                < 1e-9
        );
        assert_eq!(machine_percent_from_cores(f64::NAN, 20), 0.0);
        assert_eq!(machine_percent_from_cores(-1.0, 20), 0.0);
        assert_eq!(logical_cpu_count(), logical_cpu_count());
        assert!(logical_cpu_count() >= 1);
    }

    #[test]
    fn cgroup_cpu_list_parses_ranges_and_lists() {
        assert_eq!(parse_cpu_list_cpus("0-3,8,10-11"), Some(7));
        assert_eq!(parse_cpu_list_cpus(" 4 "), Some(1));
        assert_eq!(parse_cpu_list_cpus("3-1"), None);
        assert_eq!(parse_cpu_list_cpus(""), None);
    }

    #[test]
    fn cgroup_proc_self_and_quota_parsers_handle_v2_v1_and_limits() {
        let proc_v2 = "0::/user.slice/user-1000.slice/session-2.scope\n";
        assert_eq!(
            parse_proc_self_cgroup(proc_v2),
            CgroupPaths {
                unified: Some("user.slice/user-1000.slice/session-2.scope".into()),
                cpuset_v1: None,
                cpu_v1: None,
            }
        );

        let proc_v1 = "\
12:cpuset:/kubepods/burstable/pod123
4:cpu,cpuacct:/kubepods/burstable/pod123
0::/
";
        assert_eq!(
            parse_proc_self_cgroup(proc_v1),
            CgroupPaths {
                unified: Some(String::new()),
                cpuset_v1: Some("kubepods/burstable/pod123".into()),
                cpu_v1: Some("kubepods/burstable/pod123".into()),
            }
        );

        // Path traversal segments must be ignored safely.
        assert_eq!(parse_proc_self_cgroup("0::/../escape\n").unified, None);

        // cgroup v2 cpu.max
        assert_eq!(parse_cgroup_v2_cpu_max("max 100000\n"), None);
        assert_eq!(parse_cgroup_v2_cpu_max("200000 100000\n"), Some(2));
        assert_eq!(parse_cgroup_v2_cpu_max("150000 100000\n"), Some(2));
        assert_eq!(parse_cgroup_v2_cpu_max("50000 100000\n"), Some(1));
        assert_eq!(parse_cgroup_v2_cpu_max("0 100000"), None);
        assert_eq!(parse_cgroup_v2_cpu_max("100000 0"), None);

        // cgroup v1 cfs quota / period
        assert_eq!(parse_cgroup_v1_cpu_quota("-1\n", "100000\n"), None);
        assert_eq!(parse_cgroup_v1_cpu_quota("400000\n", "100000\n"), Some(4));
        assert_eq!(parse_cgroup_v1_cpu_quota("50000\n", "100000\n"), Some(1));
        assert_eq!(parse_cgroup_v1_cpu_quota("0", "100000"), None);
        assert_eq!(parse_cgroup_v1_cpu_quota("100000", "0"), None);

        // Combining cpuset and quota picks the smaller positive bound.
        assert_eq!(combine_cgroup_cpu_limits(Some(8), Some(2)), Some(2));
        assert_eq!(combine_cgroup_cpu_limits(Some(2), Some(8)), Some(2));
        assert_eq!(combine_cgroup_cpu_limits(Some(4), None), Some(4));
        assert_eq!(combine_cgroup_cpu_limits(None, Some(3)), Some(3));
        assert_eq!(combine_cgroup_cpu_limits(Some(0), Some(3)), Some(3));
        assert_eq!(combine_cgroup_cpu_limits(None, None), None);
    }
}
