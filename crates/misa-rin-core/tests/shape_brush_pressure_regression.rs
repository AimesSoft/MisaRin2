//! Regression tests for Shape tool:
//! 1. Full active brush preset & custom tip mask rendering on stroked shapes.
//! 2. Virtual pressure (`simulate_pen_pressure`) tapering on Line and closed shapes.
//! 3. Fast & accurate filled shape rasterization (ellipse / rectangle / triangle).

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    misarin_bridge_pointer_event,
};
use misa_rin_protocol::misarin::{CanvasTool, CanvasCommands, WorkspaceCommands, ShapeVariant};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-shape-regression-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn setup_engine(tag: &str, w: u32, h: u32) -> (MisaRinEngine, PathBuf) {
    let dir = temp_test_dir(tag);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("ShapeTest".into(), w as i64, h as i64, 0x0000_0000)
        .unwrap();
    engine.set_streamline_enabled(false).unwrap();
    engine
        .set_primary_color_argb(0xFF11_2233u32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Shape).unwrap();
    (engine, dir)
}

fn selected_pixels(engine: &MisaRinEngine) -> Vec<u32> {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    guard
        .active_doc()
        .selected_layer()
        .unwrap()
        .pixels
        .as_slice()
        .to_vec()
}

fn column_ink_height(pixels: &[u32], w: usize, h: usize, x: usize) -> usize {
    (0..h)
        .filter(|&y| ((pixels[y * w + x] >> 24) & 0xFF) >= 64)
        .count()
}

fn draw_shape_drag(x0: f64, y0: f64, x1: f64, y1: f64) {
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_DOWN, x0, y0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 10.0),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_MOVE, x1, y1, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 26.0),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_UP, x1, y1, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 42.0),
        1
    );
}

#[test]
fn shape_tool_applies_virtual_pressure_taper_when_enabled() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_engine("virtual-pressure", 360, 160);

    engine
        .set_optional_feature("virtual_pressure".into(), true)
        .unwrap();
    engine.set_pen_size(24.0).unwrap();
    engine.set_shape_params(ShapeVariant::Line, false).unwrap();

    // 1. Virtual pressure OFF -> uniform line thickness at ends and midpoint.
    engine.set_simulate_pressure(false).unwrap();
    draw_shape_drag(30.0, 80.0, 330.0, 80.0);
    let uniform_px = selected_pixels(&engine);
    let uniform_start = column_ink_height(&uniform_px, 360, 160, 38);
    let uniform_mid = column_ink_height(&uniform_px, 360, 160, 180);
    let uniform_end = column_ink_height(&uniform_px, 360, 160, 322);
    assert!(
        uniform_mid >= 20,
        "uniform line midpoint should match ~24px width, got {uniform_mid}"
    );
    assert!(
        uniform_start >= 18 && uniform_end >= 18,
        "uniform line ends should stay thick without virtual pressure (start={uniform_start}, end={uniform_end})"
    );
    engine.undo().unwrap();

    // 2. Virtual pressure ON -> ends taper cleanly while midpoint reaches full width.
    engine.set_simulate_pressure(true).unwrap();
    draw_shape_drag(30.0, 80.0, 330.0, 80.0);
    let tapered_px = selected_pixels(&engine);
    let tapered_start = column_ink_height(&tapered_px, 360, 160, 38);
    let tapered_mid = column_ink_height(&tapered_px, 360, 160, 180);
    let tapered_end = column_ink_height(&tapered_px, 360, 160, 322);
    assert!(
        tapered_mid >= 20,
        "tapered line midpoint should still reach full width (~24px), got {tapered_mid}"
    );
    assert!(
        tapered_start * 2 < tapered_mid && tapered_end * 2 < tapered_mid,
        "virtual pressure ON must visibly taper both ends (start={tapered_start}, mid={tapered_mid}, end={tapered_end})"
    );
    engine.undo().unwrap();

    // 3. Closed rectangle with virtual pressure ON also renders cleanly with tapered entry/exit.
    engine
        .set_shape_params(ShapeVariant::Rectangle, false)
        .unwrap();
    draw_shape_drag(40.0, 30.0, 320.0, 130.0);
    let rect_px = selected_pixels(&engine);
    let rect_mid_top = column_ink_height(&rect_px, 360, 160, 180);
    let rect_near_start = column_ink_height(&rect_px, 360, 160, 48);
    assert!(
        rect_mid_top >= 18,
        "rectangle top edge midpoint should be full width, got {rect_mid_top}"
    );
    assert!(
        rect_near_start < rect_mid_top,
        "rectangle start segment should taper with virtual pressure (near_start={rect_near_start}, mid_top={rect_mid_top})"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn shape_tool_uses_selected_brush_preset_and_custom_tip() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_engine("custom-brush", 240, 160);

    engine.set_simulate_pressure(false).unwrap();
    engine.set_pen_size(28.0).unwrap();
    engine.set_shape_params(ShapeVariant::Line, false).unwrap();

    // Draw baseline with default solid brush.
    draw_shape_drag(30.0, 80.0, 210.0, 80.0);
    let default_px = selected_pixels(&engine);
    engine.undo().unwrap();

    // Install a custom SVG bitmap brush tip (a thin horizontal bar — top/bottom thirds empty)
    // with manual spacing disabled auto-spacing, and select it as the active brush preset.
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="0" y="6" width="16" height="4" fill="black"/></svg>"#;
        let shape_id = guard
            .brush_library
            .shape_library_mut()
            .register_embedded_shape(
                "test_stripe_tip",
                svg.to_vec(),
                misa_rin_formats::brush_library::BrushShapeFileType::Svg,
            );
        let mut preset = guard.effective_brush_preset();
        preset.id = "test_shape_custom_stripe".to_string();
        preset.name = "Custom Stripe".to_string();
        preset.shape_id = Some(shape_id);
        preset.use_auto_spacing = false;
        preset.spacing = 1.2;
        preset.hardness = 1.0;

        let saved = guard.brush_library.save_preset(preset).unwrap();
        assert!(guard.brush_library.select_preset(&saved.id));
    }

    draw_shape_drag(30.0, 80.0, 210.0, 80.0);
    let custom_px = selected_pixels(&engine);

    let default_ink: usize = default_px
        .iter()
        .filter(|&&p| ((p >> 24) & 0xFF) > 0)
        .count();
    let custom_ink: usize = custom_px
        .iter()
        .filter(|&&p| ((p >> 24) & 0xFF) > 0)
        .count();
    let default_mid_h = column_ink_height(&default_px, 240, 160, 120);
    let custom_mid_h = column_ink_height(&custom_px, 240, 160, 120);
    assert!(
        custom_ink > 200,
        "custom tip shape stroke must still paint ink, got {custom_ink}"
    );
    assert!(
        custom_ink * 2 < default_ink && custom_mid_h * 2 < default_mid_h,
        "custom thin horizontal tip must paint dramatically thinner/fewer pixels than solid round brush (custom_ink={custom_ink}, default_ink={default_ink}, custom_h={custom_mid_h}, default_h={default_mid_h})"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn shape_tool_filled_ellipse_is_fast_and_accurate() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_engine("filled-perf", 1024, 1024);

    engine.set_pen_size(16.0).unwrap();
    engine
        .set_shape_params(ShapeVariant::Ellipse, true)
        .unwrap();

    let t0 = std::time::Instant::now();
    draw_shape_drag(32.0, 48.0, 992.0, 976.0);
    let elapsed = t0.elapsed();

    let px = selected_pixels(&engine);
    assert_eq!(px[512 * 1024 + 512], 0xFF11_2233);
    assert_eq!(px[0], 0);
    assert_eq!(px[1023], 0);
    assert!(
        elapsed.as_millis() < 2000,
        "1024x1024 filled ellipse via Shape tool took {elapsed:?}"
    );

    engine.undo().unwrap();
    let undone = selected_pixels(&engine);
    assert_eq!(undone[512 * 1024 + 512], 0);

    let _ = fs::remove_dir_all(dir);
}
