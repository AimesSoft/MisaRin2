//! Regression tests for painting/drawing when an active selection exists and strokes
//! start outside the selection boundary:
//! - Spray (`Smudge` soft airbrush & `Splatter` continuous particle tick), Pen, Eraser,
//!   Smudge, Liquify, Shape (filled & stroked), CurvePen, and PerspectivePen must all
//!   trigger and paint clipped to the selection when starting outside and overlapping or
//!   crossing the selection (including symmetry mirrors and Shift+click straight lines).
//! - Pixels outside the selection must remain strictly untouched.
//! - Strokes that stay completely outside the selection (never intersecting any selected
//!   pixel) must not modify pixels, push empty undo entries, or churn document revisions.
//! - Bucket fill clicked outside the selection must remain a no-op.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, DEVICE_STYLUS, MOD_SHIFT, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
    misarin_bridge_pointer_event,
    native_bridge::misarin_bridge_spray_tick,
};
use misa_rin_protocol::misarin::{
    CanvasTool, CanvasCommands, WorkspaceCommands, PerspectiveMode, ShapeVariant, SprayMode, StrokeSliderRange, SymmetryMode,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

const W: u32 = 240;
const H: u32 = 240;
// Active selection box: [80, 160) x [80, 160)
const SEL_X0: usize = 80;
const SEL_Y0: usize = 80;
const SEL_X1: usize = 160;
const SEL_Y1: usize = 160;

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-outside-sel-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn setup_engine_with_selection(tag: &str, bg_argb: u32) -> (MisaRinEngine, PathBuf) {
    let dir = temp_test_dir(tag);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options(
            "OutsideSelectionTest".into(),
            W as i64,
            H as i64,
            bg_argb as i64,
        )
        .unwrap();
    engine.set_streamline_enabled(false).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    install_center_selection(&engine);
    (engine, dir)
}

fn install_center_selection(engine: &MisaRinEngine) {
    let core = engine.shared_core();
    let mut guard = core.lock().unwrap();
    let doc = guard.active_doc_mut();
    let mut mask = vec![0u8; (W * H) as usize];
    for y in SEL_Y0..SEL_Y1 {
        for x in SEL_X0..SEL_X1 {
            mask[y * (W as usize) + x] = 255;
        }
    }
    doc.set_selection_mask_owned(Some(mask));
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

fn doc_counters(engine: &MisaRinEngine) -> (u64, u64) {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let doc = guard.active_doc();
    (doc.history_revision, doc.revision)
}

fn count_diff_inside_and_outside(before: &[u32], after: &[u32]) -> (usize, usize) {
    let mut inside = 0usize;
    let mut outside = 0usize;
    for y in 0..(H as usize) {
        for x in 0..(W as usize) {
            let idx = y * (W as usize) + x;
            if before[idx] != after[idx] {
                if (SEL_X0..SEL_X1).contains(&x) && (SEL_Y0..SEL_Y1).contains(&y) {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
    }
    (inside, outside)
}

fn send_stylus(kind: u32, x: f64, y: f64, pressure: f64, ts_ms: f64) {
    misarin_bridge_pointer_event(kind, x, y, pressure, 0.0, 0.0, DEVICE_STYLUS, 0, ts_ms);
}

fn send_mouse(kind: u32, x: f64, y: f64, mods: u32, ts_ms: f64) {
    misarin_bridge_pointer_event(kind, x, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, mods, ts_ms);
}

fn drag_stylus(x0: f64, y0: f64, x1: f64, y1: f64, steps: usize, t0_ms: f64) {
    send_stylus(POINTER_DOWN, x0, y0, 0.9, t0_ms);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        send_stylus(
            POINTER_MOVE,
            x0 + (x1 - x0) * t,
            y0 + (y1 - y0) * t,
            0.9,
            t0_ms + i as f64 * 16.0,
        );
    }
    send_stylus(POINTER_UP, x1, y1, 0.0, t0_ms + (steps + 1) as f64 * 16.0);
}

#[test]
fn spray_outside_selection_paints_inside_via_radius_drag_and_ticks() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_engine_with_selection("spray", 0xFFFF_FFFF);
    engine.select_tool(CanvasTool::Spray).unwrap();

    // 1. Soft airbrush (`SprayMode::Smudge`) pressed outside selection whose radius reaches inside.
    engine
        .set_spray_params(60.0, StrokeSliderRange::Compact, SprayMode::Smudge)
        .unwrap();
    let before = selected_pixels(&engine);
    let (hist_before, _) = doc_counters(&engine);

    send_mouse(POINTER_DOWN, 68.0, 120.0, 0, 100.0);
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        assert!(
            guard.is_spraying(),
            "spray must activate even when pointer_down starts outside selection"
        );
    }
    send_mouse(POINTER_UP, 68.0, 120.0, 0, 120.0);

    let after = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&before, &after);
    assert!(
        inside > 20,
        "soft airbrush pressed near outside edge must paint overlapping pixels inside selection, got {inside}"
    );
    assert_eq!(
        outside, 0,
        "airbrush must not modify pixels outside selection"
    );
    assert!(
        doc_counters(&engine).0 > hist_before,
        "airbrush painting into selection must commit history"
    );
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), before);

    // 2. Soft airbrush started far outside selection and dragged across selection.
    let before_drag = selected_pixels(&engine);
    drag_stylus(20.0, 120.0, 220.0, 120.0, 20, 500.0);
    let after_drag = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&before_drag, &after_drag);
    assert!(
        inside > 200,
        "dragging airbrush from outside into selection must paint inside selection, got {inside}"
    );
    assert_eq!(
        outside, 0,
        "dragged airbrush must stay clipped to selection"
    );
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), before_drag);

    // 3. Scatter tool pressed outside selection + continuous ticks.
    engine.select_tool(CanvasTool::Scatter).unwrap();
    engine
        .set_scatter_params(80.0, StrokeSliderRange::Compact)
        .unwrap();
    let before_splatter = selected_pixels(&engine);
    send_mouse(POINTER_DOWN, 65.0, 120.0, 0, 1000.0);
    for step in 1..=10 {
        misarin_bridge_spray_tick(1000.0 + step as f64 * 40.0);
    }
    send_mouse(POINTER_UP, 65.0, 120.0, 0, 1500.0);
    let after_splatter = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&before_splatter, &after_splatter);
    assert!(
        inside > 5,
        "scatter held near outside edge must emit particles into selection, got {inside}"
    );
    assert_eq!(
        outside, 0,
        "scatter particles must be clipped to selection"
    );
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), before_splatter);

    // 4. Scatter far outside selection (zero overlap) must not touch pixels or history.
    engine
        .set_scatter_params(16.0, StrokeSliderRange::Compact)
        .unwrap();
    let before_noop = selected_pixels(&engine);
    let counters_before = doc_counters(&engine);
    send_mouse(POINTER_DOWN, 12.0, 12.0, 0, 2000.0);
    for step in 1..=5 {
        misarin_bridge_spray_tick(2000.0 + step as f64 * 40.0);
    }
    send_mouse(POINTER_UP, 12.0, 12.0, 0, 2240.0);
    assert_eq!(selected_pixels(&engine), before_noop);
    assert_eq!(
        doc_counters(&engine),
        counters_before,
        "spray wholly outside selection must not push empty undo or churn revision"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pen_and_eraser_outside_selection_cross_radius_symmetry_and_shift_line() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_engine_with_selection("pen-eraser", 0xFFFF_FFFF);
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_pen_size(24.0).unwrap();

    // 1. Brush pressed outside selection whose radius overlaps selection edge.
    let before = selected_pixels(&engine);
    send_mouse(POINTER_DOWN, 74.0, 120.0, 0, 100.0);
    send_mouse(POINTER_UP, 74.0, 120.0, 0, 120.0);
    let after_edge = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&before, &after_edge);
    assert!(
        inside > 15,
        "brush pressed outside edge with overlapping radius must paint inside selection, got {inside}"
    );
    assert_eq!(outside, 0);
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), before);

    // 2. Brush dragged from far outside -> through selection -> outside up.
    drag_stylus(20.0, 120.0, 220.0, 120.0, 24, 300.0);
    let after_cross = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&before, &after_cross);
    assert!(
        inside > 500,
        "brush dragged across selection from outside must paint inside selection, got {inside}"
    );
    assert_eq!(outside, 0);

    // 3. Eraser dragged from outside through selection erases only inside selection.
    engine.select_tool(CanvasTool::Eraser).unwrap();
    engine.set_eraser_size(24.0).unwrap();
    drag_stylus(20.0, 120.0, 220.0, 120.0, 24, 800.0);
    let after_erase = selected_pixels(&engine);
    let (erased_inside, erased_outside) = count_diff_inside_and_outside(&after_cross, &after_erase);
    assert!(
        erased_inside > 500,
        "eraser dragged from outside through selection must erase inside selection, got {erased_inside}"
    );
    assert_eq!(
        erased_outside, 0,
        "eraser must not modify pixels outside selection"
    );
    engine.undo().unwrap();
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), before);

    // 4. Pen Shift+click straight line from outside anchor to outside endpoint crossing selection.
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_pen_size(12.0).unwrap();
    send_mouse(POINTER_DOWN, 20.0, 120.0, 0, 1200.0);
    send_mouse(POINTER_UP, 20.0, 120.0, 0, 1220.0);
    assert_eq!(selected_pixels(&engine), before);
    send_mouse(POINTER_DOWN, 220.0, 120.0, MOD_SHIFT, 1300.0);
    send_mouse(POINTER_UP, 220.0, 120.0, MOD_SHIFT, 1320.0);
    let after_shift = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&before, &after_shift);
    assert!(
        inside > 200,
        "Shift+click straight line crossing selection must paint inside selection, got {inside}"
    );
    assert_eq!(outside, 0);
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), before);

    // 5. Symmetry mirror: pointer outside selection, mirror lands inside selection.
    engine.set_symmetry_mode(SymmetryMode::Vertical).unwrap();
    engine.set_symmetry_axis(100.0, 120.0).unwrap();
    // Pointer at x=40..60 (outside [80..160)), mirror at x'=200-x = 140..160 (inside!).
    drag_stylus(45.0, 100.0, 55.0, 140.0, 12, 1600.0);
    let after_sym = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&before, &after_sym);
    assert!(
        inside > 100,
        "symmetry mirror landing inside selection must paint even when pointer stays outside, got {inside}"
    );
    assert_eq!(outside, 0);
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), before);

    // 6. Symmetry straddling selection: both pointer (x=20) and mirror (x'=220 with axis=120)
    // stay strictly outside [80..160) -> must NOT touch pixels or commit history!
    engine.set_symmetry_axis(120.0, 120.0).unwrap();
    let counters_before = doc_counters(&engine);
    drag_stylus(20.0, 100.0, 20.0, 140.0, 12, 2000.0);
    assert_eq!(selected_pixels(&engine), before);
    assert_eq!(
        doc_counters(&engine),
        counters_before,
        "symmetry stroke with neither copy touching selection must not push empty undo"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn smudge_and_liquify_outside_selection_cross_into_selection_and_noop_far_outside() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_engine_with_selection("smudge-liquify", 0xFFFF_FFFF);

    // Fill left half of canvas red, right half blue so smudging/liquifying across x=120 is visible.
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        let px = doc.layers[idx].pixels_mut();
        for y in 0..(H as usize) {
            for x in 0..(W as usize) {
                px[y * (W as usize) + x] = if x < 120 { 0xFFFF_0000 } else { 0xFF00_00FF };
            }
        }
        doc.mark_changed(true);
    }

    let base = selected_pixels(&engine);

    // 1. Smudge started outside selection, dragged across the red/blue seam inside selection.
    engine.select_tool(CanvasTool::Smudge).unwrap();
    engine.set_smudge_params(28.0, 0.9, 0.2).unwrap();
    drag_stylus(40.0, 120.0, 180.0, 120.0, 20, 100.0);
    let after_smudge = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&base, &after_smudge);
    assert!(
        inside > 50,
        "smudge dragged from outside into selection must modify pixels inside selection, got {inside}"
    );
    assert_eq!(
        outside, 0,
        "smudge must not modify pixels outside selection"
    );
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), base);

    // Smudge wholly outside selection -> no-op.
    let counters_before = doc_counters(&engine);
    drag_stylus(10.0, 20.0, 40.0, 20.0, 10, 500.0);
    assert_eq!(selected_pixels(&engine), base);
    assert_eq!(doc_counters(&engine), counters_before);

    // 2. Liquify started outside selection, dragged across the red/blue seam inside selection.
    engine.select_tool(CanvasTool::Liquify).unwrap();
    engine.set_liquify_params(28.0, 0.9, 0.2, 0.2).unwrap();
    drag_stylus(40.0, 120.0, 180.0, 120.0, 20, 900.0);
    let after_liquify = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&base, &after_liquify);
    assert!(
        inside > 50,
        "liquify dragged from outside into selection must modify pixels inside selection, got {inside}"
    );
    assert_eq!(
        outside, 0,
        "liquify must not modify pixels outside selection"
    );
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), base);

    // Liquify wholly outside selection -> no-op.
    let counters_before = doc_counters(&engine);
    drag_stylus(10.0, 20.0, 40.0, 20.0, 10, 1300.0);
    assert_eq!(selected_pixels(&engine), base);
    assert_eq!(doc_counters(&engine), counters_before);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shape_curve_pen_perspective_pen_and_bucket_with_outside_selection_starts() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut engine, dir) = setup_engine_with_selection("shape-curve-persp-bucket", 0xFFFF_FFFF);
    let base = selected_pixels(&engine);

    // 1. Shape (filled rectangle framing the selection from outside to outside).
    engine.select_tool(CanvasTool::Shape).unwrap();
    engine
        .set_shape_params(ShapeVariant::Rectangle, true)
        .unwrap();
    send_mouse(POINTER_DOWN, 40.0, 40.0, 0, 100.0);
    send_mouse(POINTER_MOVE, 200.0, 200.0, 0, 120.0);
    send_mouse(POINTER_UP, 200.0, 200.0, 0, 140.0);
    let after_rect = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&base, &after_rect);
    assert_eq!(
        inside,
        (SEL_X1 - SEL_X0) * (SEL_Y1 - SEL_Y0),
        "filled rectangle framing selection must fill every selected pixel"
    );
    assert_eq!(
        outside, 0,
        "filled rectangle must not paint outside selection"
    );
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), base);

    // Shape wholly outside selection -> no-op & no history entry.
    let (hist_before, _) = doc_counters(&engine);
    send_mouse(POINTER_DOWN, 10.0, 10.0, 0, 200.0);
    send_mouse(POINTER_MOVE, 50.0, 50.0, 0, 220.0);
    send_mouse(POINTER_UP, 50.0, 50.0, 0, 240.0);
    assert_eq!(selected_pixels(&engine), base);
    assert_eq!(
        doc_counters(&engine).0,
        hist_before,
        "shape wholly outside selection must not push empty undo entry"
    );

    // Shape (stroked line crossing selection from outside to outside).
    engine.set_shape_params(ShapeVariant::Line, false).unwrap();
    engine.set_pen_size(12.0).unwrap();
    send_mouse(POINTER_DOWN, 20.0, 120.0, 0, 300.0);
    send_mouse(POINTER_MOVE, 220.0, 120.0, 0, 320.0);
    send_mouse(POINTER_UP, 220.0, 120.0, 0, 340.0);
    let after_line = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&base, &after_line);
    assert!(
        inside > 200,
        "stroked line crossing selection must paint inside, got {inside}"
    );
    assert_eq!(outside, 0);
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), base);

    // 2. CurvePen with both anchors outside selection, curve crossing selection.
    engine.select_tool(CanvasTool::CurvePen).unwrap();
    engine.set_pen_size(12.0).unwrap();
    send_mouse(POINTER_DOWN, 20.0, 120.0, 0, 1000.0);
    send_mouse(POINTER_UP, 20.0, 120.0, 0, 1020.0);
    send_mouse(POINTER_DOWN, 220.0, 120.0, 0, 1500.0);
    send_mouse(POINTER_UP, 220.0, 120.0, 0, 1520.0);
    let after_curve = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&base, &after_curve);
    assert!(
        inside > 200,
        "CurvePen spanning across selection from outside anchors must paint inside, got {inside}"
    );
    assert_eq!(outside, 0);
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), base);

    // 3. PerspectivePen with both clicks outside selection along a horizontal ray through selection.
    engine
        .set_perspective_mode(PerspectiveMode::OnePoint)
        .unwrap();
    {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        let doc = guard.active_doc_mut();
        doc.perspective.enabled = true;
        doc.perspective.visible = true;
        doc.perspective.vp1 = misa_rin_creative::Point2::new(120.0, 120.0);
        doc.perspective.horizon_y = 120.0;
    }
    engine.select_tool(CanvasTool::PerspectivePen).unwrap();
    send_mouse(POINTER_DOWN, 20.0, 120.0, 0, 2000.0);
    send_mouse(POINTER_UP, 20.0, 120.0, 0, 2020.0);
    send_mouse(POINTER_DOWN, 220.0, 120.0, 0, 2200.0);
    send_mouse(POINTER_UP, 220.0, 120.0, 0, 2220.0);
    let after_persp = selected_pixels(&engine);
    let (inside, outside) = count_diff_inside_and_outside(&base, &after_persp);
    assert!(
        inside > 200,
        "PerspectivePen line crossing selection from outside anchors must paint inside, got {inside}"
    );
    assert_eq!(outside, 0);
    engine.undo().unwrap();
    assert_eq!(selected_pixels(&engine), base);

    // 4. Bucket clicked outside selection must still do nothing.
    engine.select_tool(CanvasTool::Bucket).unwrap();
    let counters_before = doc_counters(&engine);
    send_mouse(POINTER_DOWN, 20.0, 20.0, 0, 3000.0);
    send_mouse(POINTER_UP, 20.0, 20.0, 0, 3020.0);
    assert_eq!(selected_pixels(&engine), base);
    assert_eq!(doc_counters(&engine), counters_before);

    let _ = fs::remove_dir_all(&dir);
}
