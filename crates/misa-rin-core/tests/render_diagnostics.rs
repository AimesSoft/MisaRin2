//! Integration tests for Rendering Diagnostics:
//! - `native_bridge` backend reporting (Rust + C ABI) and generation-gated `wake()`
//! - On-demand CPU sampling when Preferences StorageDiagnostics / RenderDiagnostics search is visible
//! - Clipboard diagnostic text formatting via `copy_render_diagnostics`

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bern::platform::{self, Services};
use bern::prelude::CommandError;
use misa_rin_core::{
    MisaRinEngine,
    native_bridge::{
        is_cpu_sampling_enabled, live_cpu_percent, misarin_bridge_frame_tick,
        misarin_bridge_set_render_backend, render_backend_generation, set_display_refresh_hz,
        set_presented_fps, set_render_backend_info,
    },
};
use misa_rin_protocol::misarin::{
    DialogKind, Engine, PreferenceItemId, PreferencesTab, SystemCommands, WorkspaceCommands,
};

static TEST_BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-render-diag-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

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
fn render_backend_reporting_updates_state_only_on_generation_change() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("backend_gen");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    assert!(!engine.state().render_diag.platform.is_empty());
    assert_eq!(engine.state().render_diag.backend, "");

    // Initial idle wake with unchanged backend stays quiet.
    engine.wake();
    assert!(engine.quiet());

    // Rust API report bumps generation and updates `state.render_diag` on wake.
    let gen0 = render_backend_generation();
    set_render_backend_info("Linux", "Cairo · GskNglRenderer");
    let gen1 = render_backend_generation();
    assert_eq!(gen1, gen0 + 1);

    engine.wake();
    assert!(!engine.quiet());
    assert_eq!(engine.state().render_diag.platform, "Linux");
    assert_eq!(engine.state().render_diag.backend, "Cairo · GskNglRenderer");

    // Re-reporting identical values must not bump generation or wake engine.
    set_render_backend_info("Linux", "Cairo · GskNglRenderer");
    assert_eq!(render_backend_generation(), gen1);
    engine.wake();
    assert!(engine.quiet());

    // C ABI report updates platform (e.g. iPadOS override) and backend.
    let platform = "iPadOS";
    let backend = "Metal (Apple M4)";
    unsafe {
        misarin_bridge_set_render_backend(
            platform.as_ptr(),
            platform.len(),
            backend.as_ptr(),
            backend.len(),
        );
    }
    assert_eq!(render_backend_generation(), gen1 + 1);
    engine.wake();
    assert!(!engine.quiet());
    assert_eq!(engine.state().render_diag.platform, "iPadOS");
    assert_eq!(engine.state().render_diag.backend, "Metal (Apple M4)");

    // Subsequent idle wake stays quiet.
    engine.wake();
    assert!(engine.quiet());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn diagnostics_visibility_drives_on_demand_cpu_sampling_without_hud() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("diag_cpu");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine.set_perf_overlay(false).unwrap();
    assert!(!engine.state().perf.enabled);
    assert!(!is_cpu_sampling_enabled());

    // Prime steady 60 FPS window.
    for i in 0..=30 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert_eq!(engine.state().perf.fps, 60.0);
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    // Opening Preferences defaults to General -> CPU sampling stays off.
    engine.open_dialog(DialogKind::Preferences).unwrap();
    assert_eq!(
        engine.state().preferences.active_tab,
        PreferencesTab::General
    );
    assert!(!is_cpu_sampling_enabled());

    // Switching to StorageDiagnostics enables on-demand CPU sampling.
    engine
        .set_preferences_tab(PreferencesTab::StorageDiagnostics)
        .unwrap();
    assert!(is_cpu_sampling_enabled());
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    // Under steady 60 FPS + CPU work, wake refreshes perf.cpu_percent > 0.
    burn_cpu(Duration::from_millis(270));
    for i in 31..=60 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(
        !engine.quiet(),
        "打开渲染诊断页后稳帧下 CPU 变化应唤醒引擎刷新"
    );
    assert!(
        engine.state().perf.cpu_percent > 0.0,
        "打开渲染诊断页并运行计算后 cpu_percent 应大于 0，实得 {}",
        engine.state().perf.cpu_percent
    );
    assert_eq!(engine.state().perf.cpu_percent, live_cpu_percent());

    // Switching away to General disables CPU sampling and clears cpu_percent.
    engine.set_preferences_tab(PreferencesTab::General).unwrap();
    assert!(!is_cpu_sampling_enabled());
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    // Global search hitting RenderDiagnostics re-enables CPU sampling.
    engine
        .set_preferences_search_query("渲染诊断".to_string())
        .unwrap();
    assert!(is_cpu_sampling_enabled());

    // Unrelated search disables CPU sampling again.
    engine
        .set_preferences_search_query("主题模式".to_string())
        .unwrap();
    assert!(!is_cpu_sampling_enabled());

    // Revealing RenderDiagnostics jumps to StorageDiagnostics, highlights it, and enables CPU sampling.
    engine
        .reveal_preference_item("storage.render_diagnostics".to_string())
        .unwrap();
    assert_eq!(
        engine.state().preferences.active_tab,
        PreferencesTab::StorageDiagnostics
    );
    assert_eq!(
        engine.state().preferences.highlighted_item,
        PreferenceItemId::RenderDiagnostics
    );
    assert!(is_cpu_sampling_enabled());

    // Closing Preferences immediately disables CPU sampling and keeps steady FPS quiet.
    engine.close_dialog().unwrap();
    assert!(!is_cpu_sampling_enabled());
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    burn_cpu(Duration::from_millis(270));
    for i in 61..=90 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(
        engine.quiet(),
        "关闭偏好设置且 HUD 未开启时稳帧必须保持静默"
    );
    assert_eq!(engine.state().perf.cpu_percent, 0.0);

    // Cancel path from StorageDiagnostics also disables CPU sampling.
    engine.open_dialog(DialogKind::Preferences).unwrap();
    engine
        .set_preferences_tab(PreferencesTab::StorageDiagnostics)
        .unwrap();
    assert!(is_cpu_sampling_enabled());
    engine.cancel_preferences().unwrap();
    assert!(!is_cpu_sampling_enabled());

    let _ = fs::remove_dir_all(&dir);
}

struct CopyCaptureHost {
    copied: Mutex<Option<String>>,
}

impl Services for CopyCaptureHost {
    fn request(&self, op: &str, first: &str, _second: &str) -> Result<String, CommandError> {
        if op == "copy_text" {
            *self.copied.lock().unwrap() = Some(first.to_string());
            Ok(String::new())
        } else {
            Err(CommandError::new("platform_unavailable", "unsupported"))
        }
    }
}

struct ForwardCopyHost(Arc<CopyCaptureHost>);
impl Services for ForwardCopyHost {
    fn request(&self, op: &str, first: &str, second: &str) -> Result<String, CommandError> {
        self.0.request(op, first, second)
    }
}

#[test]
fn copy_render_diagnostics_formats_plain_text_summary_to_clipboard() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("copy_diag");
    let host = Arc::new(CopyCaptureHost {
        copied: Mutex::new(None),
    });
    platform::install(ForwardCopyHost(Arc::clone(&host)));

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. Before any backend/FPS report: fallback dashes are emitted cleanly.
    engine.copy_render_diagnostics().unwrap();
    let initial = host
        .copied
        .lock()
        .unwrap()
        .clone()
        .expect("copy_render_diagnostics should invoke bern::platform::copy_text");
    assert!(initial.contains("Rendering Diagnostics"));
    assert!(initial.contains("Backend: —"));
    assert!(initial.contains("Render: —"));
    assert!(initial.contains("Presented: —"));
    assert!(initial.contains("Display: —"));
    assert!(initial.contains("CPU: —"));
    assert!(initial.contains("Stroke Latency: —"));
    assert!(initial.contains("Canvas Revision:"));

    // 2. After backend + FPS + presented FPS + display refresh + CPU sampling:
    //    live values appear cleanly in the clipboard summary.
    engine.set_perf_overlay(true).unwrap();
    set_render_backend_info("macOS", "Metal (Apple M3)");
    set_display_refresh_hz(Some(120.0));
    set_presented_fps(Some(59.8));
    burn_cpu(Duration::from_millis(270));
    for i in 0..=30 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    engine.copy_render_diagnostics().unwrap();
    let populated = host.copied.lock().unwrap().clone().unwrap();
    assert!(populated.contains("Platform: macOS"));
    assert!(populated.contains("Backend: Metal (Apple M3)"));
    assert!(populated.contains("Render: 60.0 FPS (16.7 ms)"));
    assert!(populated.contains("Presented: 59.8 FPS"));
    assert!(populated.contains("Display: 120 Hz"));
    assert!(
        populated.contains("(whole machine)"),
        "CPU diagnostic line should report whole-machine percentage, got:\n{populated}"
    );
    assert!(populated.contains("Canvas: "));

    engine.set_perf_overlay(false).unwrap();
    let _ = fs::remove_dir_all(&dir);
}
