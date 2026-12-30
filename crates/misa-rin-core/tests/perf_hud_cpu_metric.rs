//! Integration tests for HUD CPU sampling lifecycle, steady-FPS wake behavior,
//! and explicit frame-clock reset across surface suspend/resume transitions.

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    native_bridge::{
        is_cpu_sampling_enabled, live_cpu_percent, misarin_bridge_frame_tick,
        misarin_bridge_pointer_event, misarin_bridge_reset_frame_clock, set_display_refresh_hz,
        set_presented_fps,
    },
};
use misa_rin_protocol::misarin::{SystemCommands, WorkspaceCommands, DialogKind, Engine};

static TEST_BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-perf-hud-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Burn real CPU time past `process_stats::MIN_SAMPLE_INTERVAL` (250 ms) so
/// OS process CPU counters (`getrusage` / `GetProcessTimes`) advance measurably.
fn burn_cpu(min_wall: Duration) {
    let start = Instant::now();
    let mut acc: u64 = 1;
    while start.elapsed() < min_wall {
        for i in 1u64..=10_000 {
            acc = acc.wrapping_mul(6364136223846793005).wrapping_add(i);
        }
        black_box(acc);
    }
}

#[test]
fn steady_fps_wakes_engine_on_cpu_change_when_hud_enabled_and_stays_quiet_when_disabled() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("cpu_steady_fps");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. HUD disabled: zero CPU sampling, steady 60 FPS remains quiet even under CPU work.
    engine.set_perf_overlay(false).unwrap();
    assert!(!is_cpu_sampling_enabled());
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    for i in 0..=30 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(!engine.quiet());
    assert_eq!(engine.state().perf.fps, 60.0);
    assert_eq!(engine.state().perf.frame_interval_ms, 16.7);
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    burn_cpu(Duration::from_millis(270));
    for i in 31..=60 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(engine.quiet(), "关闭 HUD 时稳帧不应因 CPU 变化而唤醒引擎");
    assert_eq!(engine.state().perf.cpu_percent, 0.0);
    assert_eq!(live_cpu_percent(), 0.0);

    // 2. Enable HUD: primes fresh baseline and clears published CPU to 0.0.
    engine.set_perf_overlay(true).unwrap();
    assert!(is_cpu_sampling_enabled());
    assert!(engine.state().perf.enabled);
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    // Burn CPU past MIN_SAMPLE_INTERVAL while keeping display ticks at an identical 60.0 FPS
    // with zero pointer events or stroke latency changes.
    burn_cpu(Duration::from_millis(270));
    for i in 61..=90 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(
        !engine.quiet(),
        "开启 HUD 后即使稳帧 60 FPS 且无笔触，CPU 变化也必须唤醒引擎刷新"
    );
    assert_eq!(engine.state().perf.fps, 60.0);
    assert_eq!(engine.state().perf.render_fps_label, "60.0 FPS");
    assert_eq!(engine.state().perf.frame_interval_ms, 16.7);
    assert!(
        engine.state().perf.cpu_percent > 0.0,
        "开启 HUD 并执行计算后 cpu_percent 应大于 0，实得 {}",
        engine.state().perf.cpu_percent
    );
    assert_eq!(engine.state().perf.cpu_percent, live_cpu_percent());
    assert!(
        engine.state().perf.cpu_machine_percent > 0.0
            && engine.state().perf.cpu_machine_percent <= 100.0,
        "整机 CPU 百分比应归一化到 (0, 100]，实得 {}",
        engine.state().perf.cpu_machine_percent
    );
    assert!(
        engine.state().perf.cpu_machine_percent_label.ends_with('%'),
        "HUD CPU 标签应带百分号，实得 {:?}",
        engine.state().perf.cpu_machine_percent_label
    );

    // 3. Disable HUD: stops sampling, clears cpu_percent immediately, restores quiet steady FPS.
    engine.set_perf_overlay(false).unwrap();
    assert!(!is_cpu_sampling_enabled());
    assert!(!engine.state().perf.enabled);
    assert_eq!(engine.state().perf.cpu_percent, 0.0);
    assert_eq!(live_cpu_percent(), 0.0);

    burn_cpu(Duration::from_millis(270));
    for i in 91..=120 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(engine.quiet(), "关闭 HUD 后稳帧 60 FPS 必须恢复静默");
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn preferences_lifecycle_and_reset_frame_clock_keep_perf_state_consistent() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("prefs_and_clock_reset");

    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(!is_cpu_sampling_enabled());

        // Cancel in preferences rolls back both show_fps_overlay and CPU sampling switch.
        engine.open_dialog(DialogKind::Preferences).unwrap();
        engine.set_perf_overlay(true).unwrap();
        assert!(is_cpu_sampling_enabled());
        engine.cancel_preferences().unwrap();
        assert!(!engine.state().perf.enabled);
        assert!(!is_cpu_sampling_enabled());
        assert_eq!(live_cpu_percent(), 0.0);

        // Commit enabled HUD, then reset preferences to default -> disables CPU sampling.
        engine.open_dialog(DialogKind::Preferences).unwrap();
        engine.set_perf_overlay(true).unwrap();
        engine.close_dialog().unwrap();
        assert!(is_cpu_sampling_enabled());

        engine.reset_preferences_to_default().unwrap();
        assert!(!engine.state().perf.enabled);
        assert!(!is_cpu_sampling_enabled());

        // Commit enabled HUD again for persistence reload verification.
        engine.set_perf_overlay(true).unwrap();
        assert!(is_cpu_sampling_enabled());
    }

    // Reloading persisted preferences with show_fps_overlay == true initializes CPU sampling.
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(engine.state().perf.enabled);
        assert!(is_cpu_sampling_enabled());

        // Verify explicit reset_frame_clock prevents a 997 ms suspend gap from reporting 1 FPS.
        for i in 0..=30 {
            misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
        }
        engine.wake();
        assert_eq!(engine.state().perf.fps, 60.0);

        misarin_bridge_reset_frame_clock();
        // Resume 997 ms later (simulating Wayland/niri 1 Hz suspended fallback interval).
        let resume_ms = 500.0 + 997.0;
        misarin_bridge_frame_tick(resume_ms);
        for i in 1..=30 {
            misarin_bridge_frame_tick(resume_ms + 1000.0 * i as f64 / 60.0);
        }
        engine.wake();
        assert_eq!(engine.state().perf.fps, 60.0);
        assert_eq!(engine.state().perf.frame_interval_ms, 16.7);

        engine.set_perf_overlay(false).unwrap();
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn drawing_frames_do_not_churn_perf_hud_snapshot_between_samples() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("perf_hud_cadence");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.set_perf_overlay(true).unwrap();

    for i in 0..=30 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    let baseline = engine.state().perf.clone();
    assert_eq!(baseline.fps, 60.0);
    assert_eq!(baseline.canvas_revision, engine.state().canvas_revision);

    // Active drawing advances the live canvas revision with every pointer frame.
    // While a freehand stroke is active, the HUD PerfMetrics snapshot must stay
    // frozen until the next 2 Hz perf sample (even if a mid-stroke wake occurs),
    // otherwise the changing Rev/latency text forces cosmic-text relayout every frame.
    let _ = misarin_bridge_pointer_event(
        POINTER_DOWN,
        20.0,
        36.0,
        0.5,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        1010.0,
    );
    for step in 0..4 {
        let x = 28.0 + step as f64 * 6.0;
        let _ = misarin_bridge_pointer_event(
            POINTER_MOVE,
            x,
            36.0,
            0.5,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1012.0 + step as f64 * 2.0,
        );
        // Simulate an unrelated mid-stroke UI wake triggering `changed = true`.
        engine
            .shared_core()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .bridge_mutated = true;
        engine.wake();
    }
    assert!(
        engine.state().canvas_revision > baseline.canvas_revision,
        "drawing must advance live canvas revision"
    );
    assert_eq!(engine.state().perf.fps, baseline.fps);
    assert_eq!(
        engine.state().perf.canvas_revision,
        baseline.canvas_revision
    );
    assert_eq!(
        engine.state().perf.stroke_latency_label,
        baseline.stroke_latency_label
    );
    // Next 2 Hz perf sample mid-stroke must refresh the HUD snapshot to the live revision.
    for i in 0..=35 {
        misarin_bridge_frame_tick(1500.0 + 1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert_eq!(
        engine.state().perf.canvas_revision,
        engine.state().canvas_revision,
        "next perf sample must refresh the HUD snapshot to the live revision"
    );
    assert!(engine.state().perf.canvas_revision > baseline.canvas_revision);

    // Committing the stroke (`POINTER_UP`) publishes the final committed revision cleanly.
    let mid_stroke_rev = engine.state().canvas_revision;
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        52.0,
        36.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        2150.0,
    );
    engine.wake();
    assert!(engine.state().canvas_revision >= mid_stroke_rev);
    assert_eq!(
        engine.state().perf.canvas_revision,
        engine.state().canvas_revision
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn display_refresh_and_presented_fps_wake_stationary_engine_and_reset_on_bind() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("display_refresh_and_presented");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // Stationary document: display refresh rate change must set PERF_WAKE_PENDING
    // so `engine.wake()` recomputes `state.perf` immediately.
    engine.wake();
    assert!(engine.quiet());
    set_display_refresh_hz(Some(120.0));
    engine.wake();
    assert!(
        !engine.quiet(),
        "静止文档下屏幕刷新率变化必须触发 PerfMetrics 刷新"
    );
    assert_eq!(engine.state().perf.display_refresh_hz, 120.0);
    assert_eq!(engine.state().perf.display_refresh_label, "120 Hz");

    // Re-reporting identical refresh rate stays quiet.
    set_display_refresh_hz(Some(120.0));
    engine.wake();
    assert!(engine.quiet());

    // Prime steady 60 FPS window, then change presented_fps while render FPS stays steady.
    for i in 0..=30 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert_eq!(engine.state().perf.render_fps_label, "60.0 FPS");
    assert_eq!(engine.state().perf.presented_fps, 0.0);

    set_presented_fps(Some(59.6));
    for i in 31..=60 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(
        !engine.quiet(),
        "稳帧渲染下 presented_fps 变化必须纳入 2 Hz 脏检测并推送"
    );
    assert_eq!(engine.state().perf.presented_fps, 59.6);
    assert_eq!(engine.state().perf.presented_fps_label, "59.6 FPS");

    // Re-binding core clears presented_fps and display_refresh_hz cleanly.
    engine.bind_native_bridge();
    assert_eq!(misa_rin_core::native_bridge::live_presented_fps(), 0.0);
    assert_eq!(misa_rin_core::native_bridge::live_display_refresh_hz(), 0.0);

    let _ = fs::remove_dir_all(&dir);
}
