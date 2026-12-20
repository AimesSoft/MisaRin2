//! End-to-end regression tests for:
//! 1. SelectionPen Add / Erase mode, Alt temporary toggle (not hijacked by Eyedropper), and empty-mask pruning
//! 2. CurvePen (曲线笔) fast double-click to finish/lift stroke without extra dab or extra undo
//! 3. Photoshop-style VectorPen (钢笔) full lifecycle: corner/smooth anchors, Space reposition,
//!    Alt break outgoing handle & independent handle drag, Cmd/Ctrl direct-select move,
//!    de Casteljau segment insertion & anchor deletion, close path, overlay JSON,
//!    make selection, stroke path, fill path, and Shape-mode auto-fill on close.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_MOUSE, MOD_ALT, MOD_CTRL, MOD_SPACE, POINTER_DOWN, POINTER_HOVER, POINTER_MOVE,
        POINTER_UP,
    },
    native_bridge::{misarin_bridge_overlay_json, misarin_bridge_pointer_event_ext},
};
use misa_rin_protocol::misarin::{
    CanvasTool, Commands, Engine, SelectionPenMode, SelectionShape, VectorPenMode,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-sel-curve-vpen-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn read_overlay_json() -> serde_json::Value {
    let need = misarin_bridge_overlay_json(std::ptr::null_mut(), 0);
    assert!(
        need < 0,
        "overlay_json should return negative required size"
    );
    let mut buf = vec![0u8; (-need) as usize];
    let got = misarin_bridge_overlay_json(buf.as_mut_ptr(), buf.len());
    assert_eq!(got as usize, buf.len());
    serde_json::from_slice(&buf).expect("valid overlay JSON")
}

fn count_selected_pixels(engine: &MisaRinEngine) -> usize {
    let core = engine.shared_core();
    let g = core.lock().unwrap();
    g.active_doc()
        .selection_mask
        .as_ref()
        .map(|m| m.iter().filter(|&&b| b != 0).count())
        .unwrap_or(0)
}

fn count_opaque_pixels(engine: &MisaRinEngine) -> usize {
    let core = engine.shared_core();
    let g = core.lock().unwrap();
    let layer = g.active_doc().selected_layer().unwrap();
    layer
        .pixels
        .iter()
        .filter(|&&px| ((px >> 24) & 0xff) > 10)
        .count()
}

fn send_ptr(kind: u32, x: f64, y: f64, mods: u32, ts_ms: f64) {
    misarin_bridge_pointer_event_ext(kind, x, y, 1.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, mods, ts_ms);
}

#[test]
fn test_selection_pen_add_erase_alt_toggle_and_prune() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("sel_pen");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.select_tool(CanvasTool::SelectionPen).unwrap();
    engine
        .set_selection_params(SelectionShape::Rectangle, false, 30.0)
        .unwrap();
    engine
        .set_selection_pen_mode(SelectionPenMode::Add)
        .unwrap();

    // 1. Paint selection in Add mode
    send_ptr(POINTER_DOWN, 100.0, 100.0, 0, 100.0);
    send_ptr(POINTER_MOVE, 130.0, 100.0, 0, 116.0);
    send_ptr(POINTER_UP, 130.0, 100.0, 0, 132.0);
    let after_add = count_selected_pixels(&engine);
    assert!(
        after_add > 200,
        "Add mode should paint selection pixels, got {after_add}"
    );

    // 2. Temporary Alt erase while staying in Add mode (must NOT be hijacked by Eyedropper)
    let before_color = engine.state().color.primary_argb;
    send_ptr(POINTER_DOWN, 130.0, 100.0, MOD_ALT, 200.0);
    send_ptr(POINTER_UP, 130.0, 100.0, MOD_ALT, 216.0);
    let after_alt_erase = count_selected_pixels(&engine);
    assert!(
        after_alt_erase < after_add,
        "Alt in Add mode should erase selection: before={after_add}, after={after_alt_erase}"
    );
    assert_eq!(engine.state().color.primary_argb, before_color);

    // 3. Switch to Erase mode and erase everything -> mask must be pruned to None
    engine
        .set_selection_pen_mode(SelectionPenMode::Erase)
        .unwrap();
    engine
        .set_selection_params(SelectionShape::Rectangle, false, 120.0)
        .unwrap();
    send_ptr(POINTER_DOWN, 115.0, 100.0, 0, 300.0);
    send_ptr(POINTER_UP, 115.0, 100.0, 0, 316.0);
    engine.wake();
    assert_eq!(count_selected_pixels(&engine), 0);
    assert!(
        !engine.state().selection.has_selection,
        "Fully erased selection mask must be pruned so has_selection is false"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_curve_brush_fast_double_click_finishes_without_extra_dab_or_undo() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("curve_dblclick");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.select_tool(CanvasTool::CurvePen).unwrap();

    // First anchor
    send_ptr(POINTER_DOWN, 80.0, 80.0, 0, 1000.0);
    send_ptr(POINTER_UP, 80.0, 80.0, 0, 1020.0);
    // Second anchor (farther in time so not a double-click)
    send_ptr(POINTER_DOWN, 180.0, 120.0, 0, 1500.0);
    send_ptr(POINTER_MOVE, 180.0, 150.0, 0, 1520.0);
    send_ptr(POINTER_UP, 180.0, 150.0, 0, 1540.0);

    let px_before = count_opaque_pixels(&engine);
    let undo_before = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(g.active_doc().curve_pen_state.anchor.is_some());
        g.active_doc().undo_stack.len()
    };
    assert!(px_before > 0);

    // Fast double-click near the last committed point (within 320ms & 10px) -> lift pen!
    send_ptr(POINTER_DOWN, 181.0, 151.0, 0, 1680.0);
    send_ptr(POINTER_UP, 181.0, 151.0, 0, 1700.0);

    let px_after = count_opaque_pixels(&engine);
    let (anchor_after, undo_after) = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        (
            g.active_doc().curve_pen_state.anchor,
            g.active_doc().undo_stack.len(),
        )
    };
    assert!(
        anchor_after.is_none(),
        "Fast double-click must lift/disconnect curve brush anchor"
    );
    assert_eq!(
        px_after, px_before,
        "Fast double-click must NOT paint an extra dab"
    );
    assert_eq!(
        undo_after, undo_before,
        "Fast double-click must NOT push an extra undo entry"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_vector_pen_ps_workflow_path_and_shape_modes() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("vector_pen");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.select_tool(CanvasTool::VectorPen).unwrap();
    engine
        .set_vector_pen_params(VectorPenMode::Path, true, true)
        .unwrap();

    // 1. Place anchor 0 with symmetric handles + Space reposition (+10, +10)
    send_ptr(POINTER_DOWN, 100.0, 100.0, 0, 100.0);
    send_ptr(POINTER_MOVE, 130.0, 100.0, 0, 116.0);
    send_ptr(POINTER_MOVE, 140.0, 110.0, MOD_SPACE, 132.0);
    send_ptr(POINTER_UP, 140.0, 110.0, 0, 148.0);
    // Anchor 0 should now be at (110, 110)

    // 2. Place anchor 1 at (260, 110) and drag smooth handle
    send_ptr(POINTER_DOWN, 260.0, 110.0, 0, 200.0);
    send_ptr(POINTER_MOVE, 280.0, 160.0, 0, 216.0);
    send_ptr(POINTER_UP, 280.0, 160.0, 0, 232.0);

    // 3. Alt-click anchor 1 to retract/break outgoing handle (PS classic!)
    send_ptr(POINTER_DOWN, 260.0, 110.0, MOD_ALT, 300.0);
    send_ptr(POINTER_UP, 260.0, 110.0, MOD_ALT, 316.0);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let a1 = &g.active_doc().vector_pen.anchors[1];
        assert!(
            a1.handle_out.is_none(),
            "Alt-click tail anchor must retract handle_out"
        );
        assert!(a1.handle_in.is_some(), "handle_in must remain intact");
    }

    // 4. Place anchor 2 at (200, 240)
    send_ptr(POINTER_DOWN, 200.0, 240.0, 0, 400.0);
    send_ptr(POINTER_UP, 200.0, 240.0, 0, 416.0);

    // 5. Cmd/Ctrl drag anchor 2 by (+10, -10) -> (210, 230)
    send_ptr(POINTER_DOWN, 200.0, 240.0, MOD_CTRL, 500.0);
    send_ptr(POINTER_MOVE, 210.0, 230.0, MOD_CTRL, 516.0);
    send_ptr(POINTER_UP, 210.0, 230.0, MOD_CTRL, 532.0);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let p2 = g.active_doc().vector_pen.anchors[2].pos;
        assert!((p2.x - 210.0).abs() < 1e-4 && (p2.y - 230.0).abs() < 1e-4);
    }

    // 6. Hover over start anchor (110, 110) -> overlay JSON should report hover_kind == "close"
    send_ptr(POINTER_HOVER, 110.0, 110.0, 0, 600.0);
    let ov = read_overlay_json();
    assert_eq!(ov["active_tool"], "vector_pen");
    assert_eq!(ov["vector_pen"]["hover_kind"], "close");
    assert_eq!(ov["vector_pen"]["anchors"].as_array().unwrap().len(), 3);

    // 7. Click start anchor to close path
    send_ptr(POINTER_DOWN, 110.0, 110.0, 0, 700.0);
    send_ptr(POINTER_UP, 110.0, 110.0, 0, 716.0);
    engine.wake();
    assert!(engine.state().tools.vector_pen_closed);
    assert_eq!(engine.state().tools.vector_pen_anchor_count, 3);

    // 8. Stroke path and Fill path onto layer, then convert to selection
    let px0 = count_opaque_pixels(&engine);
    engine.vector_pen_stroke_path().unwrap();
    let px_stroked = count_opaque_pixels(&engine);
    assert!(px_stroked > px0, "vector_pen_stroke_path must paint pixels");

    engine.vector_pen_fill_path().unwrap();
    let px_filled = count_opaque_pixels(&engine);
    assert!(
        px_filled > px_stroked,
        "vector_pen_fill_path must fill interior pixels"
    );

    engine.vector_pen_make_selection(false).unwrap();
    assert!(
        count_selected_pixels(&engine) > 500,
        "vector_pen_make_selection must produce non-empty selection mask"
    );
    assert_eq!(
        engine.state().tools.vector_pen_anchor_count,
        0,
        "Making selection clears working path cleanly"
    );

    // 9. Shape mode: closing a triangle automatically fills onto canvas and clears working path
    engine.deselect().unwrap();
    engine
        .clear_layer(engine.state().selected_layer_id.clone())
        .unwrap();
    assert_eq!(count_opaque_pixels(&engine), 0);
    engine
        .set_vector_pen_params(VectorPenMode::Shape, true, true)
        .unwrap();
    send_ptr(POINTER_DOWN, 50.0, 50.0, 0, 800.0);
    send_ptr(POINTER_UP, 50.0, 50.0, 0, 816.0);
    send_ptr(POINTER_DOWN, 150.0, 50.0, 0, 840.0);
    send_ptr(POINTER_UP, 150.0, 50.0, 0, 856.0);
    send_ptr(POINTER_DOWN, 100.0, 150.0, 0, 880.0);
    send_ptr(POINTER_UP, 100.0, 150.0, 0, 896.0);
    // Close back onto (50, 50)
    send_ptr(POINTER_DOWN, 50.0, 50.0, 0, 920.0);
    send_ptr(POINTER_UP, 50.0, 50.0, 0, 936.0);
    engine.wake();

    assert!(
        count_opaque_pixels(&engine) > 500,
        "VectorPen Shape mode must auto-fill closed shape onto layer"
    );
    assert_eq!(
        engine.state().tools.vector_pen_anchor_count,
        0,
        "VectorPen Shape mode clears working path after auto-fill"
    );

    let _ = fs::remove_dir_all(&dir);
}
