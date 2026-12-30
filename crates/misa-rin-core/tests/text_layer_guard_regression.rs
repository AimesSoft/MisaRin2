//! End-to-end regression tests for Direction A cursor-adjacent frozen Text Layer Guard HUD:
//! - Spawns to the right of cursor on normal clicks (`flipped_left == false`, `notch_x == 0`)
//! - Stays frozen in place when pointer moves afterward
//! - Mirrors to the left of cursor when clicking near the right viewport edge (`flipped_left == true`, `notch_x == width - 3`)
//! - Pauses countdown on hover, resumes when pointer hovers back onto canvas outside the HUD
//! - Guards previously unprotected pixel-destructive commands (`fill_layer`, `clear_layer`, `begin_filter`, `begin_free_transform`) without losing `layer.text`
//! - One-click `rasterize_text_layer_from_guard` dismisses HUD, converts layer to bitmap, and unlocks immediate painting.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_HOVER, POINTER_MOVE, POINTER_UP},
    native_bridge::{misarin_bridge_pointer_event_ext, misarin_bridge_set_canvas_viewport},
};
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, Engine, FilterKind, WorkspaceCommands,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-text-guard-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn send_ptr(kind: u32, x: f64, y: f64, ts_ms: f64) {
    misarin_bridge_pointer_event_ext(kind, x, y, 1.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, ts_ms);
}

fn create_committed_text_layer(engine: &mut MisaRinEngine) -> String {
    engine.select_tool(CanvasTool::Text).unwrap();
    // Click canvas at (200, 200) to begin text session, set content, and commit
    send_ptr(POINTER_DOWN, 200.0, 200.0, 100.0);
    send_ptr(POINTER_UP, 200.0, 200.0, 116.0);
    engine.wake();
    engine
        .set_text_tool_content("MisaRin2".to_string(), String::new())
        .unwrap();
    engine.commit_text_session().unwrap();
    let tid = engine.state().selected_layer_id.clone();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert!(
            layer.text.is_some(),
            "Committed text layer must carry editable text data"
        );
    }
    tid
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

#[test]
fn test_text_layer_guard_spawn_freeze_flip_hover_and_rasterize() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("flow");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // Set known viewport (800 x 600, ruler 18px) and zoom = 1.0 centered pan
    misarin_bridge_set_canvas_viewport(800.0, 600.0, 18.0);
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        doc.view_zoom = 1.0;
        doc.view_pan_x = 0.0;
        doc.view_pan_y = 0.0;
        doc.view_rotation_deg = 0.0;
    }

    let text_layer_id = create_committed_text_layer(&mut engine);
    engine.select_tool(CanvasTool::Pen).unwrap();

    // 1. Attempt to paint near canvas center -> spawns to the RIGHT of cursor
    let (doc_w, doc_h) = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        (g.active_doc().width as f64, g.active_doc().height as f64)
    };
    let click_center_x = doc_w * 0.5;
    let click_center_y = doc_h * 0.5;
    send_ptr(POINTER_DOWN, click_center_x, click_center_y, 200.0);
    send_ptr(POINTER_UP, click_center_x, click_center_y, 216.0);
    engine.wake();

    let g1 = engine.state().text_layer_guard.clone();
    assert!(g1.visible, "Painting on text layer must spawn guard HUD");
    assert!(
        !g1.flipped_left,
        "Center click should spawn on right side of cursor"
    );
    assert_eq!(g1.height, 32.0);
    assert_eq!(g1.notch_x, 0.0);
    assert_eq!(g1.layer_id, text_layer_id);
    assert!(g1.progress_width > 0.0 && g1.progress_width <= g1.width);
    // View center x is 18 + (800 - 18) * 0.5 = 409; widget x should be around 409 + 16 = 425
    assert!(
        (g1.x - 425.0).abs() <= 1.5,
        "Expected spawn right of cursor ~425, got {}",
        g1.x
    );

    // 2. Moving pointer elsewhere must NOT move the frozen HUD
    send_ptr(POINTER_HOVER, 100.0, 100.0, 260.0);
    engine.wake();
    let g_after_move = engine.state().text_layer_guard.clone();
    assert!(g_after_move.visible);
    assert_eq!(
        g_after_move.x, g1.x,
        "Guard HUD must stay frozen in place after spawn"
    );
    assert_eq!(
        g_after_move.y, g1.y,
        "Guard HUD must stay frozen in place after spawn"
    );

    // 3. Clicking near right edge of viewport (vx ~ 760) must flip to LEFT side of cursor
    let right_edge_canvas_x = doc_w * 0.5 + 350.0; // vx = 409 + 350 = 759
    send_ptr(POINTER_DOWN, right_edge_canvas_x, click_center_y, 400.0);
    send_ptr(POINTER_UP, right_edge_canvas_x, click_center_y, 416.0);
    engine.wake();

    let g2 = engine.state().text_layer_guard.clone();
    assert!(g2.visible);
    assert!(
        g2.flipped_left,
        "Click near right edge must auto-flip HUD to left of cursor"
    );
    assert_eq!(g2.notch_x, g2.width - 3.0);
    assert!(
        g2.x + g2.width < 759.0,
        "Flipped HUD right edge ({}) must sit left of cursor (759)",
        g2.x + g2.width
    );

    // 4. Hover pauses countdown; hovering outside on canvas auto-resumes countdown
    engine.set_text_layer_guard_hovered(true).unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(g.text_layer_guard.as_ref().unwrap().hovered);
    }
    send_ptr(POINTER_HOVER, doc_w * 0.5 - 250.0, click_center_y, 500.0);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(
            !g.text_layer_guard.as_ref().unwrap().hovered,
            "Hovering canvas outside guard rect must resume countdown"
        );
    }

    // 5. Pixel-destructive commands must also trigger guard and preserve `layer.text`
    engine.dismiss_text_layer_guard().unwrap();
    assert!(!engine.state().text_layer_guard.visible);

    engine.fill_layer(text_layer_id.clone()).unwrap();
    assert!(
        engine.state().text_layer_guard.visible,
        "fill_layer on text layer must trigger guard"
    );

    engine.dismiss_text_layer_guard().unwrap();
    engine.clear_layer(text_layer_id.clone()).unwrap();
    assert!(
        engine.state().text_layer_guard.visible,
        "clear_layer on text layer must trigger guard"
    );

    engine.dismiss_text_layer_guard().unwrap();
    engine.begin_filter(FilterKind::GaussianBlur).unwrap();
    assert!(
        engine.state().text_layer_guard.visible,
        "begin_filter on text layer must trigger guard"
    );
    assert!(!engine.state().filter_session.active);

    engine.dismiss_text_layer_guard().unwrap();
    engine.begin_free_transform().unwrap();
    assert!(
        engine.state().text_layer_guard.visible,
        "begin_free_transform on text layer must trigger guard"
    );
    assert!(!engine.state().free_transform.active);

    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(
            g.active_doc().selected_layer().unwrap().text.is_some(),
            "Editable text data must remain intact after all blocked commands"
        );
    }

    // 6. One-click Rasterize from guard converts layer, dismisses HUD, and unlocks painting
    let px_before = count_opaque_pixels(&engine);
    engine.rasterize_text_layer_from_guard().unwrap();
    assert!(
        !engine.state().text_layer_guard.visible,
        "Rasterizing must dismiss guard HUD"
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(
            g.active_doc().selected_layer().unwrap().text.is_none(),
            "Layer must be plain bitmap after rasterize_text_layer_from_guard"
        );
    }
    send_ptr(POINTER_DOWN, 60.0, 60.0, 800.0);
    send_ptr(POINTER_MOVE, 160.0, 60.0, 820.0);
    send_ptr(POINTER_UP, 160.0, 60.0, 840.0);
    engine.wake();
    assert!(!engine.state().text_layer_guard.visible);
    assert!(
        count_opaque_pixels(&engine) > px_before,
        "Painting must immediately work after clicking Rasterize"
    );

    let _ = fs::remove_dir_all(&dir);
}
