//! End-to-end tests for ScanPaperDrawing (3 params + Reset + Action),
//! 5-language brush localization + preview rendering, Studio workflow,
//! and real two-pass hollow stroke rendering.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    misarin_bridge_pointer_event, misarin_bridge_render_composite_rgba,
};
use misa_rin_protocol::misarin::{
    ActionLabelColor, AppLocale, AppThemeMode, CanvasCommands, CanvasTool, DialogKind, Engine,
    FilterKind, ShapeVariant, SystemCommands, WorkspaceCommands,
};

static BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-brush-lineart-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn read_canvas_rgba(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let mut out_w = 0u32;
    let mut out_h = 0u32;
    let mut out_rev = 0u64;
    let written = misarin_bridge_render_composite_rgba(
        buf.as_mut_ptr(),
        buf.len(),
        &mut out_w,
        &mut out_h,
        &mut out_rev,
    );
    assert_eq!(written as usize, buf.len());
    assert_eq!((out_w, out_h), (w, h));
    buf
}

fn px_at(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

fn wait_filter_settled(engine: &mut MisaRinEngine) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while engine.state().filter_session.is_preview_pending && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        engine.wake();
    }
    assert!(!engine.state().filter_session.is_preview_pending);
}

#[test]
fn test_scan_paper_drawing_three_params_clamp_reset_and_action_playback() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("scan-paper");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    engine
        .new_canvas_with_options("LineArtScan".into(), 64, 64, 0x0000_0000)
        .unwrap();

    // Paint white paper background + dark ink + pure R/G/B cel color lines on the active layer
    let paint_test_lines = |eng: &mut MisaRinEngine| {
        let active_id = eng.state().selected_layer_id.clone();
        eng.set_primary_color_argb(0xFFFF_FFFFu32 as i64).unwrap();
        eng.fill_layer(active_id).unwrap();
        // Black ink patch at (8..18, 8..18)
        eng.set_primary_color_argb(0xFF18_1818u32 as i64).unwrap();
        eng.canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            8.0,
            8.0,
            18.0,
            18.0,
            1.0,
            false,
        )
        .unwrap();
        // Pure red cel line at (24..34, 8..18)
        eng.set_primary_color_argb(0xFFFF_0000u32 as i64).unwrap();
        eng.canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            24.0,
            8.0,
            34.0,
            18.0,
            1.0,
            false,
        )
        .unwrap();
        // Pure green cel line at (40..50, 8..18)
        eng.set_primary_color_argb(0xFF00_FF00u32 as i64).unwrap();
        eng.canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            40.0,
            8.0,
            50.0,
            18.0,
            1.0,
            false,
        )
        .unwrap();
        // Pure blue cel line at (8..18, 28..38)
        eng.set_primary_color_argb(0xFF00_00FFu32 as i64).unwrap();
        eng.canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            8.0,
            28.0,
            18.0,
            38.0,
            1.0,
            false,
        )
        .unwrap();
    };
    paint_test_lines(&mut engine);

    engine.begin_filter(FilterKind::ScanPaperDrawing).unwrap();
    let s0 = engine.state().filter_session.clone();
    assert!(s0.active);
    assert_eq!(s0.kind, FilterKind::ScanPaperDrawing);
    assert!((s0.bw_black - 0.0).abs() < 1e-4);
    assert!((s0.bw_white - 100.0).abs() < 1e-4);
    assert!((s0.bw_midtone - 0.0).abs() < 1e-4);

    // Enforces white >= black + 1
    engine.set_filter_params(60.0, 50.0, 20.0, 0).unwrap();
    let s1 = engine.state().filter_session.clone();
    assert!(s1.bw_white >= s1.bw_black + 1.0);
    assert!((s1.bw_midtone - 20.0).abs() < 1e-4);

    // Adjust 3 params and verify live canvas output: white paper becomes transparent, R/G/B/dark lines stay opaque
    engine.set_filter_params(15.0, 85.0, -10.0, 0).unwrap();
    wait_filter_settled(&mut engine);
    let rgba = read_canvas_rgba(64, 64);
    let paper_px = px_at(&rgba, 64, 56, 56);
    assert_eq!(
        paper_px[3], 0,
        "white paper background should be transparent"
    );
    let black_px = px_at(&rgba, 64, 13, 13);
    assert_eq!(black_px[3], 255, "dark ink should remain opaque");
    assert!(black_px[0] < 40 && black_px[1] < 40 && black_px[2] < 40);
    let red_px = px_at(&rgba, 64, 29, 13);
    assert!(red_px[3] > 200 && red_px[0] > 200 && red_px[1] < 40);
    let green_px = px_at(&rgba, 64, 45, 13);
    assert!(green_px[3] > 200 && green_px[1] > 200 && green_px[0] < 40);
    let blue_px = px_at(&rgba, 64, 13, 33);
    assert!(blue_px[3] > 200 && blue_px[2] > 200 && blue_px[0] < 40);

    // Reset via begin_filter restores defaults (0, 100, 0)
    engine.begin_filter(FilterKind::ScanPaperDrawing).unwrap();
    let s_reset = engine.state().filter_session.clone();
    assert!((s_reset.bw_black - 0.0).abs() < 1e-4);
    assert!((s_reset.bw_white - 100.0).abs() < 1e-4);
    assert!((s_reset.bw_midtone - 0.0).abs() < 1e-4);
    engine.cancel_filter().unwrap();

    // Record Action with custom ScanPaperDrawing 3 params and play back on a fresh canvas
    engine.create_action_set("LineArtActions".into()).unwrap();
    let set_id = engine.state().actions.sets.last().unwrap().id.clone();
    engine
        .create_action(
            set_id,
            "ExtractLineArt".into(),
            String::new(),
            ActionLabelColor::None,
            true,
        )
        .unwrap();
    engine.begin_filter(FilterKind::ScanPaperDrawing).unwrap();
    engine.set_filter_params(12.0, 88.0, 15.0, 0).unwrap();
    wait_filter_settled(&mut engine);
    engine.commit_filter().unwrap();
    engine.stop_action_recording().unwrap();

    let action_id = engine.state().actions.selected_action_id.clone();
    assert!(!action_id.is_empty());

    // Replay on a fresh white + ink canvas
    engine
        .new_canvas_with_options("ReplayTarget".into(), 64, 64, 0x0000_0000)
        .unwrap();
    paint_test_lines(&mut engine);
    engine.play_action(action_id).unwrap();

    let replayed = read_canvas_rgba(64, 64);
    assert_eq!(px_at(&replayed, 64, 56, 56)[3], 0);
    assert_eq!(px_at(&replayed, 64, 13, 13)[3], 255);
    assert!(px_at(&replayed, 64, 29, 13)[0] > 200);

    let _ = fs::remove_dir_all(&dir);
}

fn mean_opaque_luma(png_bytes: &[u8]) -> f64 {
    let img = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png)
        .expect("decode PNG preview")
        .to_rgba8();
    let mut sum = 0.0_f64;
    let mut count = 0_u64;
    for px in img.pixels() {
        if px[3] > 32 {
            let luma = 0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64;
            sum += luma;
            count += 1;
        }
    }
    assert!(count > 0, "preview PNG must have visible opaque pixels");
    sum / count as f64
}

#[test]
fn test_brush_localization_stroke_previews_and_studio_workflow() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("brush-studio");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let st_zh = engine.state();
    assert_eq!(st_zh.brushes.len(), 11);
    assert!(st_zh.brush_shapes.len() >= 4);
    assert!(!st_zh.selected_brush_name.is_empty());
    assert!(
        st_zh
            .selected_brush_preview_url
            .url
            .starts_with("misarin-mem:/")
    );
    assert!(
        bern::files::read_served(&st_zh.selected_brush_preview_url.url)
            .unwrap()
            .starts_with(b"\x89PNG")
    );

    for brush in &st_zh.brushes {
        assert!(
            brush.preview_url.url.starts_with("misarin-mem:/"),
            "missing preview URL for {}",
            brush.id
        );
        assert!(
            brush.active_preview_url.url.starts_with("misarin-mem:/"),
            "missing active preview URL for {}",
            brush.id
        );
        assert_ne!(
            brush.preview_url.url, brush.active_preview_url.url,
            "active preview URL must differ from normal preview URL for {}",
            brush.id
        );
        let bytes = bern::files::read_served(&brush.preview_url.url).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
        let active_bytes = bern::files::read_served(&brush.active_preview_url.url).unwrap();
        assert!(active_bytes.starts_with(b"\x89PNG"));
    }

    for shape in &st_zh.brush_shapes {
        assert!(shape.tip_preview_url.url.starts_with("misarin-mem:/"));
        let bytes = bern::files::read_served(&shape.tip_preview_url.url).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
    }

    let pencil_zh = st_zh
        .brushes
        .iter()
        .find(|b| b.id == "pencil")
        .unwrap()
        .name
        .clone();

    // Verify Dark vs Light theme polarity inversion between preview_url and active_preview_url
    engine.set_theme_mode(AppThemeMode::Dark).unwrap();
    let st_dark = engine.state();
    let dark_pencil = st_dark
        .brushes
        .iter()
        .find(|b| b.id == "pencil")
        .expect("pencil brush in dark mode");
    let dark_normal_bytes = bern::files::read_served(&dark_pencil.preview_url.url).unwrap();
    let dark_active_bytes = bern::files::read_served(&dark_pencil.active_preview_url.url).unwrap();
    assert!(
        mean_opaque_luma(&dark_normal_bytes) > 180.0,
        "dark normal preview should be bright"
    );
    assert!(
        mean_opaque_luma(&dark_active_bytes) < 80.0,
        "dark active preview should be dark (inverted for bright accent)"
    );

    engine.set_theme_mode(AppThemeMode::Light).unwrap();
    let st_light = engine.state();
    let light_pencil = st_light
        .brushes
        .iter()
        .find(|b| b.id == "pencil")
        .expect("pencil brush in light mode");
    let light_normal_bytes = bern::files::read_served(&light_pencil.preview_url.url).unwrap();
    let light_active_bytes =
        bern::files::read_served(&light_pencil.active_preview_url.url).unwrap();
    assert!(
        mean_opaque_luma(&light_normal_bytes) < 80.0,
        "light normal preview should be dark"
    );
    assert!(
        mean_opaque_luma(&light_active_bytes) > 180.0,
        "light active preview should be bright (inverted for dark accent)"
    );

    // Repeated theme toggles (>= 6 flips, exceeding mem_images MAX_RECENT_URLS_PER_SLOT = 3)
    // must never serve evicted URLs from brush_preview_cache.
    for flip in 0..6 {
        let is_dark = flip % 2 == 0;
        let mode = if is_dark {
            AppThemeMode::Dark
        } else {
            AppThemeMode::Light
        };
        engine.set_theme_mode(mode).unwrap();
        let st = engine.state();
        let selected_bytes = bern::files::read_served(&st.selected_brush_preview_url.url)
            .expect("selected_brush_preview_url must remain resident after repeated theme flips");
        assert!(selected_bytes.starts_with(b"\x89PNG"));
        let pencil = st
            .brushes
            .iter()
            .find(|b| b.id == "pencil")
            .expect("pencil brush present");
        let normal_bytes = bern::files::read_served(&pencil.preview_url.url)
            .expect("preview_url must remain resident after repeated theme flips");
        let active_bytes = bern::files::read_served(&pencil.active_preview_url.url)
            .expect("active_preview_url must remain resident after repeated theme flips");
        if is_dark {
            assert!(mean_opaque_luma(&normal_bytes) > 180.0);
            assert!(mean_opaque_luma(&active_bytes) < 80.0);
        } else {
            assert!(mean_opaque_luma(&normal_bytes) < 80.0);
            assert!(mean_opaque_luma(&active_bytes) > 180.0);
        }
        for sh in &st.brush_shapes {
            let tip_bytes = bern::files::read_served(&sh.tip_preview_url.url)
                .expect("tip_preview_url must remain resident after repeated theme flips");
            assert!(tip_bytes.starts_with(b"\x89PNG"));
        }
    }
    engine.set_theme_mode(AppThemeMode::Dark).unwrap();

    engine.set_locale(AppLocale::En).unwrap();
    let pencil_en = engine
        .state()
        .brushes
        .iter()
        .find(|b| b.id == "pencil")
        .unwrap()
        .name
        .clone();
    assert_ne!(pencil_zh, pencil_en);

    engine.set_locale(AppLocale::Ja).unwrap();
    let pencil_ja = engine
        .state()
        .brushes
        .iter()
        .find(|b| b.id == "pencil")
        .unwrap()
        .name
        .clone();
    assert!(!pencil_ja.is_empty());

    // Edit draft via Brush Studio commands, verify preview_url + is_modified update & Reset restores
    engine.open_dialog(DialogKind::BrushLibrary).unwrap();
    engine.select_brush_for_editing("pencil".into()).unwrap();
    let preview_before = engine.state().brush_editor_draft.preview_url.url.clone();
    assert!(!engine.state().brush_editor_draft.is_modified);

    engine.set_brush_draft_hollow(true, 0.6, false).unwrap();
    let draft_after = engine.state().brush_editor_draft.clone();
    assert!(draft_after.is_modified);
    assert_ne!(draft_after.preview_url.url, preview_before);
    assert!(
        bern::files::read_served(&draft_after.preview_url.url)
            .unwrap()
            .starts_with(b"\x89PNG")
    );

    // Save modifies built-in in-place; Reset restores factory defaults
    engine.save_brush_draft().unwrap();
    let s_saved = engine.state();
    assert_eq!(s_saved.brushes.len(), 11);
    assert!(
        s_saved
            .brushes
            .iter()
            .find(|b| b.id == "pencil")
            .unwrap()
            .is_modified
    );

    engine.reset_brush_preset("pencil".into()).unwrap();
    let s_reset = engine.state();
    assert!(
        !s_reset
            .brushes
            .iter()
            .find(|b| b.id == "pencil")
            .unwrap()
            .is_modified
    );
    assert!(!s_reset.brush_editor_draft.hollow_enabled);

    // Create new brush -> select star shape -> save -> delete
    engine.create_new_brush().unwrap();
    assert_eq!(engine.state().brushes.len(), 12);
    let created_id = engine.state().brush_editor_draft.id.clone();
    engine.select_brush_draft_shape("star".into()).unwrap();
    assert_eq!(engine.state().brush_editor_draft.shape_id, "star");
    engine.save_brush_draft().unwrap();
    engine.delete_brush(created_id).unwrap();
    assert_eq!(engine.state().brushes.len(), 11);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_real_hollow_stroke_rendering_both_occluded_modes() {
    let _guard = BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("hollow-stroke");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    for erase_occluded in [false, true] {
        engine
            .new_canvas_with_options("Hollow".into(), 128, 128, 0x0000_0000)
            .unwrap();
        // Pre-paint solid blue band in middle (y = 56..72, x = 16..112)
        engine
            .set_primary_color_argb(0xFF00_00FFu32 as i64)
            .unwrap();
        engine
            .canvas_draw_shape(
                ShapeVariant::Rectangle,
                true,
                16.0,
                56.0,
                112.0,
                72.0,
                1.0,
                false,
            )
            .unwrap();

        engine.select_tool(CanvasTool::Pen).unwrap();
        engine.select_brush("pen".into()).unwrap();
        engine.select_brush_for_editing("pen".into()).unwrap();
        engine
            .set_brush_draft_hollow(true, 0.55, erase_occluded)
            .unwrap();
        engine.save_brush_draft().unwrap();
        engine.set_pen_size(36.0).unwrap();
        engine
            .set_primary_color_argb(0xFFFF_0000u32 as i64)
            .unwrap();

        // Draw vertical hollow stroke along x = 64 from y = 20 to y = 108
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_DOWN,
                64.0,
                20.0,
                1.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                10.0
            ),
            1
        );
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_MOVE,
                64.0,
                64.0,
                1.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                20.0
            ),
            1
        );
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_MOVE,
                64.0,
                108.0,
                1.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                30.0
            ),
            1
        );
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_UP,
                64.0,
                108.0,
                0.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                40.0
            ),
            1
        );
        engine.wake();

        let rgba = read_canvas_rgba(128, 128);
        // Hollow interior away from blue band must stay transparent
        let hollow_clear = px_at(&rgba, 128, 64, 32);
        assert!(
            hollow_clear[3] < 30,
            "hollow core at (64, 32) should be carved out (erase={erase_occluded}), got {:?}",
            hollow_clear
        );
        // Outer stroke ring (~14px left & right of center) must contain opaque red ink
        let left_ring = px_at(&rgba, 128, 50, 32);
        let right_ring = px_at(&rgba, 128, 78, 32);
        assert!(
            left_ring[0] > 180 && left_ring[3] > 180,
            "left outer ring should be red, got {:?}",
            left_ring
        );
        assert!(
            right_ring[0] > 180 && right_ring[3] > 180,
            "right outer ring should be red, got {:?}",
            right_ring
        );

        // Overlap with pre-existing blue band at (64, 64):
        let overlap_center = px_at(&rgba, 128, 64, 64);
        if erase_occluded {
            assert!(
                overlap_center[3] < 30,
                "erase_occluded=true should carve underlying blue pixels at (64,64), got {:?}",
                overlap_center
            );
        } else {
            assert!(
                overlap_center[2] > 180 && overlap_center[3] > 180,
                "erase_occluded=false should preserve underlying blue pixels at (64,64), got {:?}",
                overlap_center
            );
        }
    }

    let _ = fs::remove_dir_all(&dir);
}
