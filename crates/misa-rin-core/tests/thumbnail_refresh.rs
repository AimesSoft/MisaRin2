use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
    },
    mem_images,
};
use misa_rin_protocol::misarin::{CanvasCommands, CanvasTool, SystemCommands, WorkspaceCommands};
use std::{
    fs,
    time::{Duration, Instant},
};

const RED: u32 = 0xffff_0000;
const BLUE: u32 = 0xff00_00ff;

fn create_test_engine(tag: &str) -> (MisaRinEngine, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("misarin-thumb-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("缩略图测试".into(), 64, 64, 0xffff_ffff)
        .unwrap();
    (engine, dir)
}

fn current_thumb_urls(engine: &MisaRinEngine) -> (String, String) {
    let shared = engine.shared_core();
    let core = shared.lock().unwrap();
    let doc = core.active_doc();
    let layer_url = doc.selected_layer().unwrap().thumbnail_url.url.clone();
    let nav_url = doc.navigator_thumbnail_url.url.clone();
    (layer_url, nav_url)
}

fn wait_for_both_thumbs_updated(
    engine: &MisaRinEngine,
    old_layer_url: &str,
    old_nav_url: &str,
    timeout: Duration,
) -> (String, String) {
    let deadline = Instant::now() + timeout;
    loop {
        let (layer_url, nav_url) = current_thumb_urls(engine);
        if layer_url != old_layer_url && nav_url != old_nav_url {
            return (layer_url, nav_url);
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for thumbnails to refresh: layer={layer_url} (was {old_layer_url}), nav={nav_url} (was {old_nav_url})"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn assert_thumb_contains_rgb(url: &str, expected_r: u8, expected_g: u8, expected_b: u8) {
    let (w, h, rgba) = mem_images::read_raw_rgba(url)
        .unwrap_or_else(|| panic!("expected raw thumbnail RGBA for {url}"));
    assert!(w > 0 && h > 0);
    let has_expected = rgba.chunks_exact(4).any(|px| {
        px[3] > 200
            && px[0].abs_diff(expected_r) <= 2
            && px[1].abs_diff(expected_g) <= 2
            && px[2].abs_diff(expected_b) <= 2
    });
    assert!(
        has_expected,
        "thumbnail {url} ({w}x{h}) did not reflect expected rgb=({expected_r},{expected_g},{expected_b})"
    );
}

#[test]
fn bucket_fill_pointer_refreshes_layer_and_navigator_thumbnails_promptly_with_hover() {
    let (mut engine, dir) = create_test_engine("bucket-mouse-hover");
    engine.select_tool(CanvasTool::Bucket).unwrap();
    engine.set_primary_color_argb(i64::from(RED)).unwrap();

    let (old_layer_url, old_nav_url) = current_thumb_urls(&engine);

    // Click with bucket tool on pointer down, then simulate presenter compositing + high-frequency
    // pointer hover moves to ensure hover traffic never starves the 180ms thumbnail debounce timer.
    let shared = engine.shared_core();
    {
        let mut core = shared.lock().unwrap();
        core.handle_pointer_event(
            POINTER_DOWN,
            32.0,
            32.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0,
        );
        core.handle_pointer_event(
            POINTER_UP,
            32.0,
            32.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            116.0,
        );
        // Simulate normal canvas frame presentation consuming dirty_rect.
        core.active_doc_mut().ensure_composite_cache_rgba();
    }

    let hover_start = Instant::now();
    let mut t = 130.0;
    while hover_start.elapsed() < Duration::from_millis(320) {
        {
            let mut core = shared.lock().unwrap();
            core.handle_pointer_event(
                POINTER_MOVE,
                16.0 + (t % 32.0),
                24.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                t,
            );
        }
        t += 16.0;
        std::thread::sleep(Duration::from_millis(16));
    }

    let (new_layer_url, new_nav_url) = wait_for_both_thumbs_updated(
        &engine,
        &old_layer_url,
        &old_nav_url,
        Duration::from_millis(1500),
    );
    assert_thumb_contains_rgb(&new_layer_url, 255, 0, 0);
    assert_thumb_contains_rgb(&new_nav_url, 255, 0, 0);

    drop(shared);
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn bucket_fill_touch_and_headless_navigator_fallback_refresh_without_presenter() {
    let (mut engine, dir) = create_test_engine("bucket-touch-fallback");
    engine.select_tool(CanvasTool::Bucket).unwrap();
    engine.set_primary_color_argb(i64::from(BLUE)).unwrap();

    let (old_layer_url, old_nav_url) = current_thumb_urls(&engine);

    // Touch bucket triggers on POINTER_UP; intentionally do NOT call ensure_composite_cache_rgba()
    // so the worker's idle fallback path must refresh the navigator thumbnail on its own.
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_TOUCH,
            0,
            200.0,
        );
        core.handle_pointer_event(
            POINTER_UP,
            20.0,
            20.0,
            0.0,
            0.0,
            0.0,
            DEVICE_TOUCH,
            0,
            220.0,
        );
    }

    let (new_layer_url, new_nav_url) = wait_for_both_thumbs_updated(
        &engine,
        &old_layer_url,
        &old_nav_url,
        Duration::from_millis(2500),
    );
    assert_thumb_contains_rgb(&new_layer_url, 0, 0, 255);
    assert_thumb_contains_rgb(&new_nav_url, 0, 0, 255);

    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cancelled_action_replay_and_direct_mutations_still_refresh_thumbnails() {
    let (mut engine, dir) = create_test_engine("replay-stop-refresh");
    engine.select_tool(CanvasTool::Bucket).unwrap();
    engine.set_primary_color_argb(i64::from(RED)).unwrap();

    let (old_layer_url, old_nav_url) = current_thumb_urls(&engine);

    // Simulate a mutation happening while action replay suppressed per-step thumbnail scheduling,
    // followed by stopping playback via the standard command boundary.
    {
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        core.actions.is_replaying = true;
        core.handle_pointer_event(
            POINTER_DOWN,
            32.0,
            32.0,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            300.0,
        );
        core.handle_pointer_event(
            POINTER_UP,
            32.0,
            32.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            310.0,
        );
        assert!(core.active_doc().has_pending_thumbnail_update());
    }

    engine.stop_action_playback().unwrap();

    let (new_layer_url, new_nav_url) = wait_for_both_thumbs_updated(
        &engine,
        &old_layer_url,
        &old_nav_url,
        Duration::from_millis(2500),
    );
    assert_thumb_contains_rgb(&new_layer_url, 255, 0, 0);
    assert_thumb_contains_rgb(&new_nav_url, 255, 0, 0);

    drop(engine);
    let _ = fs::remove_dir_all(dir);
}
