//! Regression tests verifying 1:1 original MisaRin parity for:
//! - Focal zoom (`set_view_zoom`, `misarin_bridge_gesture_at`, overlay revision bump)
//! - Feedback-free `Hand` & `Rotate` dragging + `active_tool` / `cursor_kind` in `overlay_json`
//! - Pen / Eraser real-dt pressure, AA, streamline, sharp peak, Shift straight line, selection/text guards
//! - Smudge / Liquify / SelectionPen spacing interpolation & Spray Smudge + Splatter `spray_tick`
//! - Eyedropper drag + transparent->eraser toggle, LayerAdjust non-destructive overflow + no empty undo
//! - FreeTransform compact bbox, rotation handle distance, paint blocking, commit/cancel
//! - Selection preview separation, Shift square, Polygon lasso, `delete_selection_pixels`
//! - Shape preview + Shift constraint, PerspectivePen 2-click preview/commit, CurvePen drag-bend/chain/disconnect, Text hit-edit/preview

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_MOUSE, DEVICE_STYLUS, GESTURE_PINCH_PAN_ROTATE, MOD_ALT, MOD_CTRL, MOD_SECONDARY,
        MOD_SHIFT, MOD_SPACE, POINTER_DOWN, POINTER_HOVER, POINTER_MOVE, POINTER_UP,
    },
    native_bridge::{
        misarin_bridge_gesture_at, misarin_bridge_overlay_json, misarin_bridge_overlay_revision,
        misarin_bridge_pointer_event, misarin_bridge_spray_tick, misarin_bridge_viewport_revision,
    },
};
use misa_rin_protocol::misarin::{
    ActionLabelColor, CanvasCommands, CanvasTool, Engine, LassoModifier, PerspectiveMode,
    SelectionShape, ShapeOrigin, ShapeVariant, SprayMode, StrokeSliderRange, SystemCommands,
    WorkspaceCommands,
};

static TEST_BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-parity-reg-{tag}-{}-{}",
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
fn test_focal_zoom_and_set_view_zoom_formula() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("focal_zoom");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("缩放测试".into(), 200, 200, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // 1. set_view_zoom scales pan by new_zoom / old_zoom around viewport center.
    engine.set_view_pan(100.0, -40.0).unwrap();
    engine.set_view_zoom(2.0).unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert!((doc.view_zoom - 2.0).abs() < 1e-9);
        assert!((doc.view_pan_x - 200.0).abs() < 1e-6);
        assert!((doc.view_pan_y - -80.0).abs() < 1e-6);
        assert!(doc.view_user_adjusted);
    }

    // 2. misarin_bridge_gesture_at with focal point + rotation + pan bumps ONLY viewport_revision (never overlay_revision).
    engine.reset_view().unwrap();
    engine.set_view_pan(50.0, 20.0).unwrap();
    let vp_rev_before = misarin_bridge_viewport_revision();
    let ov_rev_before = misarin_bridge_overlay_revision();
    let focal_dx = 100.0;
    let focal_dy = -50.0;
    let scale = 2.0;
    let rot_rad = std::f64::consts::FRAC_PI_2; // +90 deg
    let dx = 10.0;
    let dy = -5.0;
    assert_eq!(
        misarin_bridge_gesture_at(
            GESTURE_PINCH_PAN_ROTATE,
            scale,
            rot_rad,
            dx,
            dy,
            focal_dx,
            focal_dy,
        ),
        1
    );
    assert!(
        misarin_bridge_viewport_revision() > vp_rev_before,
        "gesture_at 必须递增 viewport_revision 以便原生画布零拷贝同步权威视图矩阵"
    );
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_rev_before,
        "gesture_at 平移/缩放/旋转绝不得递增 overlay_revision"
    );

    // Expected: rx0 = 50 - 100 = -50, ry0 = 20 - (-50) = 70
    // R(+90°)(rx0, ry0) = (-ry0, rx0) = (-70, -50)
    // pan_x = 100 + 10 + (-70)*2 = -30; pan_y = -50 + (-5) + (-50)*2 = -155
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert!((doc.view_zoom - 2.0).abs() < 1e-9);
        assert!(
            (doc.view_pan_x - -30.0).abs() < 1e-6,
            "pan_x={}",
            doc.view_pan_x
        );
        assert!(
            (doc.view_pan_y - -155.0).abs() < 1e-6,
            "pan_y={}",
            doc.view_pan_y
        );
        assert!((doc.view_rotation_deg - 90.0).abs() < 1e-6);
    }

    // 3. Clamped zoom (at 64x max) keeps pan stationary when further zooming in.
    engine.set_view_zoom(64.0).unwrap();
    let (pan_x_before, pan_y_before) = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        (g.active_doc().view_pan_x, g.active_doc().view_pan_y)
    };
    assert_eq!(
        misarin_bridge_gesture_at(GESTURE_PINCH_PAN_ROTATE, 2.0, 0.0, 0.0, 0.0, 120.0, 80.0),
        1
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!((g.active_doc().view_zoom - 64.0).abs() < 1e-9);
        assert!((g.active_doc().view_pan_x - pan_x_before).abs() < 1e-6);
        assert!((g.active_doc().view_pan_y - pan_y_before).abs() < 1e-6);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_hand_and_rotate_no_feedback_explosion_and_cursor_metadata() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("hand_rotate");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("抓手防爆".into(), 200, 200, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Set low zoom = 0.2 where the old `(-1/z)^k` feedback bug exploded to >10^11 within 20 frames!
    engine.set_view_zoom(0.2).unwrap();
    engine.select_tool(CanvasTool::Hand).unwrap();

    let ov_hand = read_overlay_json();
    assert_eq!(ov_hand["active_tool"], "hand");
    assert_eq!(ov_hand["cursor_kind"], "hand");
    assert_eq!(ov_hand["cursor"]["kind"], "hand");

    // Simulate live native screen->canvas inverse transform feedback across 60 move frames.
    let screen_to_canvas = |sx: f64, sy: f64, engine: &MisaRinEngine| -> (f64, f64) {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let cx = doc.width as f64 * 0.5;
        let cy = doc.height as f64 * 0.5;
        let dx = (sx - doc.view_pan_x) / doc.view_zoom;
        let dy = (sy - doc.view_pan_y) / doc.view_zoom;
        let (s, c) = (-doc.view_rotation_deg.to_radians()).sin_cos();
        (cx + dx * c - dy * s, cy + dx * s + dy * c)
    };

    let (c0x, c0y) = screen_to_canvas(10.0, 20.0, &engine);
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_DOWN, c0x, c0y, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 0.0),
        1
    );
    for step in 1..=60 {
        let sx = 10.0 + step as f64 * 2.0;
        let sy = 20.0 - step as f64 * 1.5;
        let (cx, cy) = screen_to_canvas(sx, sy, &engine);
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_MOVE,
                cx,
                cy,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                step as f64 * 16.0,
            ),
            1
        );
    }
    let _ =
        misarin_bridge_pointer_event(POINTER_UP, 0.0, 0.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 1000.0);

    // Exact screen displacement: +120, -90! Zero explosion!
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert!(doc.view_pan_x.is_finite() && doc.view_pan_y.is_finite());
        assert!(
            (doc.view_pan_x - 120.0).abs() < 1e-4,
            "pan_x={}",
            doc.view_pan_x
        );
        assert!(
            (doc.view_pan_y - -90.0).abs() < 1e-4,
            "pan_y={}",
            doc.view_pan_y
        );
    }

    // Rotate tool live feedback loop across 30 frames rotating +45 deg around canvas center.
    engine.reset_view().unwrap();
    engine.select_tool(CanvasTool::Rotate).unwrap();
    let ov_rot = read_overlay_json();
    assert_eq!(ov_rot["active_tool"], "rotate");
    assert_eq!(ov_rot["cursor_kind"], "rotate");

    let (r0x, r0y) = screen_to_canvas(80.0, 0.0, &engine);
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_DOWN, r0x, r0y, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 0.0),
        1
    );
    for step in 1..=30 {
        let angle = (step as f64 / 30.0) * std::f64::consts::FRAC_PI_4;
        let (rx, ry) = screen_to_canvas(80.0 * angle.cos(), 80.0 * angle.sin(), &engine);
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_MOVE,
                rx,
                ry,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                step as f64 * 16.0,
            ),
            1
        );
    }
    let _ =
        misarin_bridge_pointer_event(POINTER_UP, 0.0, 0.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 500.0);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(
            (g.active_doc().view_rotation_deg - 45.0).abs() < 0.2,
            "rot={}",
            g.active_doc().view_rotation_deg
        );
    }

    // Verify cursor_kind switches cleanly for brush vs non-brush tools.
    for (tool, expected_id, expected_cursor) in [
        (CanvasTool::Pen, "pen", "brush"),
        (CanvasTool::Eyedropper, "eyedropper", "eyedropper"),
        (CanvasTool::Bucket, "bucket", "bucket"),
        (CanvasTool::MagicWand, "magic_wand", "wand"),
        (CanvasTool::Selection, "selection", "crosshair"),
        (CanvasTool::Lasso, "lasso", "crosshair"),
        (CanvasTool::Text, "text", "text"),
    ] {
        engine.select_tool(tool).unwrap();
        let ov = read_overlay_json();
        assert_eq!(ov["active_tool"], expected_id);
        assert_eq!(ov["cursor_kind"], expected_cursor);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn streamline_defaults_on_and_preserves_explicit_off_after_restart() {
    let _bridge = TEST_BRIDGE_LOCK.lock().unwrap();
    let dir = temp_dir("streamline-default");
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(engine.state().tools.streamline_enabled);
        assert_eq!(engine.state().tools.streamline_strength, 1.0);
        engine.set_streamline_enabled(false).unwrap();
        assert!(!engine.state().tools.streamline_enabled);
    }
    let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert!(!reloaded.state().tools.streamline_enabled);
    assert_eq!(reloaded.state().tools.streamline_strength, 0.0);
    drop(reloaded);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn test_pen_streamline_virtual_pressure_shift_line_and_guards() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("pen_feel");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("画笔手感".into(), 128, 128, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFF10_20F0u32 as i64)
        .unwrap();
    engine.set_pen_size(10.0).unwrap();
    engine.set_pen_antialias_level(4).unwrap();
    engine.set_streamline_strength(0.6).unwrap();
    engine.set_simulate_pressure(true).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // 1. Stroke with streamline + virtual pressure + real monotonic timestamps.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            16.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0
        ),
        1
    );
    for i in 1..=6 {
        let x = 16.0 + i as f64 * 10.0;
        let y = 20.0 + (i as f64 * 0.5).sin() * 6.0;
        let _ = misarin_bridge_pointer_event(
            POINTER_MOVE,
            x,
            y,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0 + i as f64 * 12.0,
        );
    }
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            76.0,
            20.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            185.0
        ),
        1
    );
    let px_after_stroke1 = count_opaque_pixels(&engine);
    assert!(
        px_after_stroke1 > 40,
        "画笔落笔应产生足够像素: {px_after_stroke1}"
    );

    // 2. Shift + click connects a straight line from previous anchor (76, 20) to (76, 100).
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            76.0,
            100.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            250.0,
        ),
        1
    );
    let px_after_shift = count_opaque_pixels(&engine);
    assert!(
        px_after_shift > px_after_stroke1 + 100,
        "Shift 直线应从上次终点连线到当前点: before={px_after_stroke1}, after={px_after_shift}"
    );

    // 3. Clicking outside active selection must be blocked with ZERO empty undo pushed.
    engine.select_tool(CanvasTool::Selection).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            300.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            20.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            316.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            20.0,
            20.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            332.0
        ),
        1
    );
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.wake();
    let undo_before = engine.state().undo_count;
    let pixels_before_outside = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .as_slice()
            .to_vec()
    };
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            100.0,
            100.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            360.0
        ),
        1,
        "选区外起笔应允许开启笔触会话（以便大笔刷或拖入选区时正常作画）"
    );
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        100.0,
        100.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        376.0,
    );
    engine.wake();
    assert_eq!(
        engine.state().undo_count,
        undo_before,
        "全程在选区外的空笔触不得压入空 Undo"
    );
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        assert_eq!(
            guard
                .active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_slice(),
            pixels_before_outside.as_slice(),
            "全程在选区外的笔触不得修改任何像素"
        );
    }
    engine.deselect().unwrap();

    // 4. Drawing on a text layer must be blocked and prompt to rasterize.
    engine.create_or_update_text_layer().unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    let undo_before_text = engine.state().undo_count;
    let _ = misarin_bridge_pointer_event(
        POINTER_DOWN,
        64.0,
        64.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        400.0,
    );
    engine.wake();
    assert_eq!(engine.state().undo_count, undo_before_text);
    assert!(
        engine.state().status_notice.contains("栅格化"),
        "在文字图层上绘制应提示先栅格化，实际={}",
        engine.state().status_notice
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_smudge_liquify_selection_pen_and_spray_modes() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("smudge_spray");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("涂抹喷枪".into(), 128, 128, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFFFF_0000u32 as i64)
        .unwrap();

    // 1. SprayMode::Smudge paints smooth soft airbrush along fast drag.
    engine
        .set_spray_params(24.0, StrokeSliderRange::Medium, SprayMode::Smudge)
        .unwrap();
    engine.select_tool(CanvasTool::Spray).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            64.0,
            0.9,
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
            90.0,
            64.0,
            0.9,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            26.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            90.0,
            64.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            42.0
        ),
        1
    );
    let smudge_spray_px = count_opaque_pixels(&engine);
    assert!(
        smudge_spray_px > 400,
        "柔和喷涂沿轨迹应盖印连续柔和气笔: {smudge_spray_px}"
    );

    // 2. Scatter emits continuously via misarin_bridge_spray_tick while stationary.
    engine.add_layer().unwrap();
    engine.select_tool(CanvasTool::Scatter).unwrap();
    engine
        .set_scatter_params(40.0, StrokeSliderRange::Medium)
        .unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            64.0,
            64.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0
        ),
        1
    );
    let px_before_ticks = count_opaque_pixels(&engine);
    let mut tick_drew = false;
    for t in 1..=5 {
        if misarin_bridge_spray_tick(100.0 + t as f64 * 60.0) != 0 {
            tick_drew = true;
        }
    }
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        64.0,
        64.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        450.0,
    );
    assert!(tick_drew, "Splatter 按住静止调用 spray_tick 应持续发射粒子");
    assert!(
        count_opaque_pixels(&engine) > px_before_ticks,
        "spray_tick 发射后粒子像素应增长"
    );

    // 3. SelectionPen interpolates fast drag without gaps AND records undo.
    engine.select_tool(CanvasTool::SelectionPen).unwrap();
    let display_before = misa_rin_core::native_bridge::current_pixel_revision();
    engine
        .set_selection_params(SelectionShape::Rectangle, false, 16.0)
        .unwrap();
    engine.wake();
    let undo_before = engine.state().undo_count;
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            500.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            100.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            516.0
        ),
        1
    );
    assert!(misa_rin_core::native_bridge::current_pixel_revision() > display_before);
    assert!(
        read_overlay_json()["selection_polygons"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            100.0,
            10.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            532.0
        ),
        1
    );
    engine.wake();
    assert_eq!(
        engine.state().undo_count,
        undo_before + 1,
        "选区笔应记录 Undo"
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let mask = g.active_doc().selection_mask.as_ref().unwrap();
        // Midpoint (55, 10) must be covered by sub-step interpolation!
        assert_eq!(
            mask[10 * 128 + 55],
            255,
            "选区笔快拖中点必须插值闭合，不能断圆"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_eyedropper_layer_adjust_and_free_transform_parity() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("eyedropper_ft");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    // Transparent canvas so we can test sampling transparent vs opaque pixels!
    engine
        .new_canvas_with_options("透明画布".into(), 100, 100, 0x0000_0000i64)
        .unwrap();

    // Paint a compact 20x20 green square at (40..60, 30..50) on active layer.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let layer = doc.selected_layer_mut().unwrap();
        for y in 30..50 {
            for x in 40..60 {
                layer.pixels_mut()[y * 100 + x] = 0xFF00_CC44;
            }
        }
        doc.mark_changed(true);
    }

    // 1. Eyedropper drag: transparent pixel -> enables global eraser mode; opaque -> disables & picks color.
    engine.select_tool(CanvasTool::Eyedropper).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_DOWN, 5.0, 5.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 10.0),
        1
    );
    engine.wake();
    assert!(
        engine.state().tools.global_eraser_mode,
        "吸取透明像素应自动开启画笔透明擦除模式"
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            50.0,
            40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            26.0
        ),
        1
    );
    let _ =
        misarin_bridge_pointer_event(POINTER_UP, 50.0, 40.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 40.0);
    engine.wake();
    assert!(
        !engine.state().tools.global_eraser_mode,
        "拖动吸取不透明像素应自动关闭擦除模式"
    );
    assert_eq!(engine.state().color.primary_hex, "#00CC44");

    // 2. LayerAdjust: click without moving pushes ZERO undo; off-canvas move with crop_outside=false preserves pixels!
    engine.set_layer_adjust_crop_outside(false).unwrap();
    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    let undo_before_click = engine.state().undo_count;
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            50.0,
            40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            60.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_UP, 50.0, 40.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 80.0),
        0
    );
    engine.wake();
    assert_eq!(
        engine.state().undo_count,
        undo_before_click,
        "未发生位移不得压空 Undo"
    );

    // Move +55px right (partial off-canvas: x=95..115 -> only 95..100 visible), then release, then move -55px left back!
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            65.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            116.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            65.0,
            10.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            132.0
        ),
        1
    );
    assert_eq!(
        count_opaque_pixels(&engine),
        5 * 20,
        "移出画布后仅 5x20 可见"
    );

    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            65.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            160.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            176.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            10.0,
            10.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            192.0
        ),
        1
    );
    assert_eq!(
        count_opaque_pixels(&engine),
        20 * 20,
        "关闭裁剪超界时，移回画布后原 20x20 像素必须完整恢复"
    );

    // 3. FreeTransform: compact bbox (40,30)-(60,50), correct rotation handle distance, blocks painting, commit & cancel!
    engine.set_view_zoom(2.0).unwrap();
    engine.begin_free_transform().unwrap();
    let ov_ft = read_overlay_json();
    let corners = ov_ft["free_transform"]["corners"].as_array().unwrap();
    assert!((corners[0][0].as_f64().unwrap() - 40.0).abs() < 1e-6);
    assert!((corners[0][1].as_f64().unwrap() - 30.0).abs() < 1e-6);
    assert!((corners[2][0].as_f64().unwrap() - 60.0).abs() < 1e-6);
    assert!((corners[2][1].as_f64().unwrap() - 50.0).abs() < 1e-6);

    // Rotation handle should be at top-center (50, 30 - rot_dist), where rot_dist = min(36/2, 20*0.6) = 12.0!
    // Old bug passed `view_zoom = 2.0`, placing rotation handle at y = 28.0 instead of y = 18.0!
    let handles = ov_ft["free_transform"]["handles"].as_array().unwrap();
    let rot_h = handles.iter().find(|h| h["kind"] == "Rotation").unwrap();
    assert!(
        (rot_h["y"].as_f64().unwrap() - 18.0).abs() < 1e-6,
        "旋转手柄应位于 y=18.0 (rot_dist=12.0)，实际={}",
        rot_h["y"]
    );

    // Pen click outside handles while free transform active must be blocked!
    engine.select_tool(CanvasTool::Pen).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            5.0,
            5.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            220.0
        ),
        0,
        "自由变换期间应阻止其他画笔穿透绘制"
    );

    // commit_free_transform & cancel_free_transform work cleanly.
    engine.commit_free_transform().unwrap();
    assert!(!engine.state().free_transform.active);
    engine.begin_free_transform().unwrap();
    assert!(engine.state().free_transform.active);
    engine.cancel_free_transform().unwrap();
    assert!(!engine.state().free_transform.active);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_selection_preview_separation_shift_polygon_and_delete() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("selection_p0");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("选区测试".into(), 120, 120, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Fill active layer with solid blue.
    engine
        .set_primary_color_argb(0xFF00_44FFu32 as i64)
        .unwrap();
    let active_id = engine.state().selected_layer_id.clone();
    engine.fill_layer(active_id).unwrap();

    // 1. Shift-constrained square selection: preview only during drag, committed on pointer_up.
    engine.select_tool(CanvasTool::Selection).unwrap();
    engine
        .set_selection_params(SelectionShape::Rectangle, true, 16.0)
        .unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            50.0,
            25.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            26.0,
        ),
        1
    );
    // During drag, selection_mask must still be None while selection_preview shows a 40x40 square!
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(
            g.active_doc().selection_mask.is_none(),
            "拖拽选区期间不得提前写入正式 selection_mask（消灭叠加残影）"
        );
    }
    let ov = read_overlay_json();
    let b = ov["selection_preview"]["bounds"].as_array().unwrap();
    let pw = b[2].as_f64().unwrap() - b[0].as_f64().unwrap();
    let ph = b[3].as_f64().unwrap() - b[1].as_f64().unwrap();
    assert!(
        (pw - 40.0).abs() < 1e-6 && (ph - 40.0).abs() < 1e-6,
        "Shift 矩形应约束为 40x40 正方形"
    );

    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            50.0,
            25.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            40.0,
        ),
        1
    );
    engine.wake();
    assert!(engine.state().selection.has_selection);
    assert_eq!(
        engine.state().selection.bounds_w,
        engine.state().selection.bounds_h
    );

    // 2. delete_selection_pixels clears only pixels inside selection and records Undo.
    let before_del = count_opaque_pixels(&engine);
    engine.delete_selection_pixels().unwrap();
    let after_del = count_opaque_pixels(&engine);
    assert!(after_del < before_del && after_del > 0);
    engine.undo().unwrap();
    assert_eq!(count_opaque_pixels(&engine), before_del);

    // 3. Polygon selection: 3 clicks + hover rubber-band + click near vertex 0 (<= 8px) closes & commits!
    engine.deselect().unwrap();
    engine
        .set_selection_params(SelectionShape::Polygon, false, 16.0)
        .unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            80.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            500.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            50.0,
            80.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            900.0
        ),
        1
    );
    // Hover updates rubber-band preview.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_HOVER,
            30.0,
            50.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            950.0
        ),
        1
    );
    let ov_poly = read_overlay_json();
    assert_eq!(ov_poly["selection_preview"]["shape"], "polygon");
    assert_eq!(
        ov_poly["selection_preview"]["points"]
            .as_array()
            .unwrap()
            .len(),
        4
    );

    // Click within 8px of first vertex (20, 20) -> closes and commits polygon mask!
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            22.0,
            21.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1300.0
        ),
        1
    );
    engine.wake();
    assert!(
        engine.state().selection.has_selection,
        "多边形闭合后应提交选区"
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let mask = g.active_doc().selection_mask.as_ref().unwrap();
        assert_eq!(
            mask[40 * 120 + 50],
            255,
            "三角形内部质心 (50, 40) 应在选区内"
        );
        assert_eq!(mask[5 * 120 + 5], 0, "三角形外部 (5, 5) 应在选区外");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_shape_perspective_pen_curve_pen_and_text_parity() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("p0_tools");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("五大工具".into(), 160, 160, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFFDD_2222u32 as i64)
        .unwrap();
    engine.set_pen_size(6.0).unwrap();

    // 1. Shape tool: live preview in overlay_json + Shift square constraint.
    engine
        .set_shape_params(ShapeVariant::Rectangle, true)
        .unwrap();
    engine.select_tool(CanvasTool::Shape).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            60.0,
            35.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            26.0,
        ),
        1
    );
    let ov_shape = read_overlay_json();
    assert_eq!(ov_shape["shape_preview"]["variant"], "rectangle");
    let end = ov_shape["shape_preview"]["end"].as_array().unwrap();
    assert!((end[0].as_f64().unwrap() - 60.0).abs() < 1e-6);
    assert!(
        (end[1].as_f64().unwrap() - 60.0).abs() < 1e-6,
        "Shift 形状应约束为正方形 (60, 60)"
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            60.0,
            35.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            40.0,
        ),
        1
    );
    assert!(
        count_opaque_pixels(&engine) > 1000,
        "填充正方形应写入约 40x40 像素"
    );

    // 1b. Shape tool drawing origin: defaults to TopLeft, switchable to Center so shapes
    // expand symmetrically around the initial press point (both live preview & rasterized pixels).
    assert_eq!(engine.state().tools.shape_origin, ShapeOrigin::TopLeft);
    engine.add_layer().unwrap();
    engine.set_shape_origin(ShapeOrigin::Center).unwrap();
    assert_eq!(engine.state().tools.shape_origin, ShapeOrigin::Center);
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            100.0,
            80.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            50.0,
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            120.0,
            90.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            66.0,
        ),
        1
    );
    let ov_center = read_overlay_json();
    let c_start = ov_center["shape_preview"]["start"].as_array().unwrap();
    let c_end = ov_center["shape_preview"]["end"].as_array().unwrap();
    assert!((c_start[0].as_f64().unwrap() - 80.0).abs() < 1e-6);
    assert!((c_start[1].as_f64().unwrap() - 70.0).abs() < 1e-6);
    assert!((c_end[0].as_f64().unwrap() - 120.0).abs() < 1e-6);
    assert!((c_end[1].as_f64().unwrap() - 90.0).abs() < 1e-6);

    // Hold Shift while in Center mode: square centered at (100, 80) -> [80..120] x [60..100].
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            120.0,
            90.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            82.0,
        ),
        1
    );
    let ov_center_shift = read_overlay_json();
    let cs_start = ov_center_shift["shape_preview"]["start"]
        .as_array()
        .unwrap();
    let cs_end = ov_center_shift["shape_preview"]["end"].as_array().unwrap();
    assert!((cs_start[0].as_f64().unwrap() - 80.0).abs() < 1e-6);
    assert!((cs_start[1].as_f64().unwrap() - 60.0).abs() < 1e-6);
    assert!((cs_end[0].as_f64().unwrap() - 120.0).abs() < 1e-6);
    assert!((cs_end[1].as_f64().unwrap() - 100.0).abs() < 1e-6);
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            120.0,
            90.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            96.0,
        ),
        1
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let w = doc.width as usize;
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (usize::MAX, 0usize, usize::MAX, 0usize);
        for (idx, &px) in layer.pixels.iter().enumerate() {
            if ((px >> 24) & 0xff) > 128 {
                let x = idx % w;
                let y = idx / w;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
        assert!(
            min_x < max_x && min_y < max_y,
            "中心模式填充正方形应写入像素"
        );
        let cx = (min_x + max_x) as f64 * 0.5;
        let cy = (min_y + max_y) as f64 * 0.5;
        assert!(
            (cx - 100.0).abs() <= 1.5 && (cy - 80.0).abs() <= 1.5,
            "中心模式像素质心应位于起点 (100, 80)，实际 ({cx}, {cy}), bbox=({min_x}..={max_x}, {min_y}..={max_y})"
        );
    }
    engine.set_shape_origin(ShapeOrigin::TopLeft).unwrap();
    assert_eq!(engine.state().tools.shape_origin, ShapeOrigin::TopLeft);

    // 2. PerspectivePen: off -> warns & no stroke; on -> 1st click anchor, hover preview, 2nd click stroke!
    engine.add_layer().unwrap();
    engine.select_tool(CanvasTool::PerspectivePen).unwrap();
    let _ = misarin_bridge_pointer_event(
        POINTER_DOWN,
        20.0,
        80.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        100.0,
    );
    engine.wake();
    assert_eq!(
        count_opaque_pixels(&engine),
        0,
        "未开透视尺时透视笔不得静默落笔"
    );
    assert!(engine.state().status_notice.contains("透视"));

    engine
        .set_perspective_mode(PerspectiveMode::OnePoint)
        .unwrap();
    // 1st click places anchor only.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            80.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            120.0
        ),
        1
    );
    assert_eq!(
        count_opaque_pixels(&engine),
        0,
        "透视笔第 1 次点击仅设锚点，不落笔"
    );
    // Hover horizontally (aligned with horizon direction -> valid: true).
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_HOVER,
            120.0,
            81.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            136.0
        ),
        1
    );
    let ov_pp_ok = read_overlay_json();
    assert_eq!(ov_pp_ok["perspective_pen_preview"]["valid"], true);
    // Hover at ~45 deg off VP/axes -> invalid (valid: false).
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_HOVER,
            60.0,
            120.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            152.0
        ),
        1
    );
    let ov_pp_bad = read_overlay_json();
    assert_eq!(ov_pp_bad["perspective_pen_preview"]["valid"], false);
    // Clicking at invalid angle warns without drawing!
    let _ = misarin_bridge_pointer_event(
        POINTER_DOWN,
        60.0,
        120.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        168.0,
    );
    assert_eq!(
        count_opaque_pixels(&engine),
        0,
        "未对齐透视方向时点击不得落笔"
    );
    // 2nd click aligned horizontally commits full line and clears anchor!
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            120.0,
            81.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            190.0
        ),
        1
    );
    assert!(
        count_opaque_pixels(&engine) > 200,
        "有效透视点击应一次性落笔整条透视线"
    );
    let ov_pp_done = read_overlay_json();
    assert!(ov_pp_done["perspective_pen_preview"].is_null());

    // 3. CurvePen: 1st click anchor+dot, 2nd press+drag bends quadratic Bézier, up strokes & chains, Ctrl+click disconnects!
    engine.set_perspective_mode(PerspectiveMode::Off).unwrap();
    engine.add_layer().unwrap();
    engine.select_tool(CanvasTool::CurvePen).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            80.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            200.0
        ),
        1
    );
    let px_after_dot = count_opaque_pixels(&engine);
    assert!(px_after_dot > 0, "曲线钢笔第 1 次点击应落起点");

    // 2nd press at (120, 80) and drag down to (120, 130) -> ctrl = end - drag_delta = (120, 30)!
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            120.0,
            80.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            230.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            120.0,
            130.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            250.0
        ),
        1
    );
    let ov_curve = read_overlay_json();
    assert_eq!(ov_curve["curve_pen"]["placing"], true);
    let ctrl = ov_curve["curve_pen"]["control"].as_array().unwrap();
    assert!((ctrl[0].as_f64().unwrap() - 120.0).abs() < 1e-6);
    assert!(
        (ctrl[1].as_f64().unwrap() - 30.0).abs() < 1e-6,
        "ctrl = end - drag_delta 应为 (120, 30)"
    );
    assert!(
        ov_curve["curve_pen"]["preview_points"]
            .as_array()
            .unwrap()
            .len()
            >= 10,
        "curve_pen 应下发采样后的平滑曲线预览点集"
    );

    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            120.0,
            130.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            270.0
        ),
        1
    );
    let px_after_seg1 = count_opaque_pixels(&engine);
    assert!(
        px_after_seg1 > px_after_dot + 200,
        "抬起应立即落笔弯曲后的二次贝塞尔曲线"
    );
    let ov_chained = read_overlay_json();
    let chained_anchor = ov_chained["curve_pen"]["anchor"].as_array().unwrap();
    assert!((chained_anchor[0].as_f64().unwrap() - 120.0).abs() < 1e-6);
    assert!(
        (chained_anchor[1].as_f64().unwrap() - 80.0).abs() < 1e-6,
        "锚点应自动推进至终点支持连续续画"
    );
    assert!(
        ov_chained["curve_points"].as_array().unwrap().is_empty(),
        "交互式曲线钢笔落笔后不应向旧 curve_points 追加直线折线顶点（防止叠加橙色三角折线）"
    );
    engine.wake();
    assert_eq!(
        engine.state().canvas_controls.curve_point_count,
        1,
        "存在活动锚点时 curve_point_count 应为 1 以支持 Esc / 断开锚点"
    );

    // 2nd & 3rd drags forming a closed curved loop back to (20, 80) must never populate legacy curve_points
    // nor stamp an unbent Catmull-Rom triangle if curve_pen_commit() is invoked.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            70.0,
            160.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            280.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            110.0,
            190.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            285.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            110.0,
            190.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            290.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            80.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            292.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            -10.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            295.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            -10.0,
            50.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            298.0
        ),
        1
    );
    let ov_loop = read_overlay_json();
    assert!(
        ov_loop["curve_points"].as_array().unwrap().is_empty(),
        "连续拉三次形成闭合曲线后，overlay.curve_points 必须为空（不残留未弯曲的橙色三角形）"
    );
    let px_after_loop = count_opaque_pixels(&engine);
    engine.curve_pen_commit().unwrap();
    assert_eq!(
        count_opaque_pixels(&engine),
        px_after_loop,
        "交互式曲线钢笔已逐段落笔，调用 curve_pen_commit 不得额外叠加未弯曲的三角形"
    );
    assert_eq!(read_overlay_json()["curve_pen"]["active"], false);
    assert_eq!(engine.state().canvas_controls.curve_point_count, 0);

    // Start a new anchor and verify Ctrl + click disconnects anchor cleanly.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            40.0,
            40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            299.0
        ),
        1
    );
    assert_eq!(read_overlay_json()["curve_pen"]["active"], true);
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            50.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_CTRL,
            300.0
        ),
        1
    );
    let ov_disc = read_overlay_json();
    assert_eq!(ov_disc["curve_pen"]["active"], false);
    engine.wake();
    assert_eq!(engine.state().canvas_controls.curve_point_count, 0);

    // 4. Text tool: click existing text layer enters re-edit; click blank clears editing_layer_id & sets new origin + text_preview.
    engine
        .set_text_tool_content("Hi".into(), String::new())
        .unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.text_tool.origin_x = 20.0;
        g.text_tool.origin_y = 20.0;
    }
    engine.create_or_update_text_layer().unwrap();
    let text_layer_id = engine.state().selected_layer_id.clone();

    engine.select_tool(CanvasTool::Text).unwrap();
    // Click blank far corner -> clears editing_layer_id and moves origin.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            140.0,
            140.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            350.0
        ),
        1
    );
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        140.0,
        140.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        366.0,
    );
    engine.wake();
    assert!(engine.state().text_tool.editing_layer_id.is_none());
    let ov_txt = read_overlay_json();
    assert_eq!(ov_txt["text_preview"]["active"], true);
    assert!((ov_txt["text_preview"]["origin"][0].as_f64().unwrap() - 140.0).abs() < 1e-6);

    // Click inside existing text layer bounds -> loads that text layer for re-editing!
    let hit_pt = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let l = doc.layers.iter().find(|l| l.id == text_layer_id).unwrap();
        let b = doc.text_layer_bounds(l).unwrap();
        b.center()
    };
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            hit_pt.x,
            hit_pt.y,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            400.0
        ),
        1
    );
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        hit_pt.x,
        hit_pt.y,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        416.0,
    );
    engine.wake();
    assert_eq!(
        engine.state().text_tool.editing_layer_id.as_deref(),
        Some(text_layer_id.as_str()),
        "点击已有文本图层应直接进入重编辑"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selection_fill_alpha_matches_misarin1_per_tool() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("selection-fill-alpha");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("sel-fill".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_all().unwrap();

    // Magic wand -> MisaRin1 0x558A2BE2 (~33.3%)
    let rev0 = misarin_bridge_overlay_revision();
    engine.select_tool(CanvasTool::MagicWand).unwrap();
    let rev1 = misarin_bridge_overlay_revision();
    assert!(rev1 > rev0, "切换至魔棒应刷新 overlay_revision");
    let ov_wand = read_overlay_json();
    assert!(!ov_wand["selection_polygons"].as_array().unwrap().is_empty());
    assert!(
        (ov_wand["selection_fill_alpha"].as_f64().unwrap() - (85.0 / 255.0)).abs() < 1e-6,
        "魔棒下应使用 MisaRin1 的 0x55/255 半透明紫填充"
    );

    // Selection pen -> MisaRin1 0x338A2BE2 (20.0%)
    engine.select_tool(CanvasTool::SelectionPen).unwrap();
    let rev2 = misarin_bridge_overlay_revision();
    assert!(rev2 > rev1, "切换至选区笔应刷新 overlay_revision");
    let ov_sel_pen = read_overlay_json();
    assert!(
        ov_sel_pen["selection_polygons"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        (ov_sel_pen["selection_fill_alpha"].as_f64().unwrap() - (51.0 / 255.0)).abs() < 1e-6,
        "选区笔下应使用 MisaRin1 的 0x33/255 半透明紫填充"
    );
    let snap_sel_pen = misa_rin_core::native_bridge::overlay_snapshot().expect("overlay snapshot");
    assert!(snap_sel_pen.selection_polygons.is_empty());
    assert!((snap_sel_pen.selection_fill_alpha - (51.0 / 255.0)).abs() < 1e-6);

    // Lasso tool defaults to mask ON (85/255), and switches cleanly to 0.0 when mask is OFF.
    let mut prev_rev = rev2;
    engine.select_tool(CanvasTool::Lasso).unwrap();
    let lasso_rev = misarin_bridge_overlay_revision();
    assert!(lasso_rev > prev_rev, "切到套索工具应刷新 overlay_revision");
    prev_rev = lasso_rev;
    let ov_lasso_on = read_overlay_json();
    assert!(
        !ov_lasso_on["selection_polygons"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        (ov_lasso_on["selection_fill_alpha"].as_f64().unwrap() - (85.0 / 255.0)).abs() < 1e-6,
        "套索默认开启遮罩时应返回 85/255 半透明遮罩"
    );

    engine.set_lasso_mask_enabled(false).unwrap();
    let lasso_off_rev = misarin_bridge_overlay_revision();
    assert!(
        lasso_off_rev > prev_rev,
        "关闭套索遮罩应刷新 overlay_revision"
    );
    prev_rev = lasso_off_rev;
    let ov_lasso_off = read_overlay_json();
    assert!(
        !ov_lasso_off["selection_polygons"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        ov_lasso_off["selection_fill_alpha"].as_f64().unwrap(),
        0.0,
        "套索关闭遮罩时仅显示蚂蚁线"
    );

    // Selection tool (committed) & Pen / Eraser -> 0.0 (marching ants only)
    for tool in [CanvasTool::Selection, CanvasTool::Pen, CanvasTool::Eraser] {
        engine.select_tool(tool).unwrap();
        let next_rev = misarin_bridge_overlay_revision();
        assert!(next_rev > prev_rev, "切回其他工具应刷新 overlay_revision");
        prev_rev = next_rev;
        let ov = read_overlay_json();
        assert!(!ov["selection_polygons"].as_array().unwrap().is_empty());
        assert_eq!(
            ov["selection_fill_alpha"].as_f64().unwrap(),
            0.0,
            "非魔棒/选区笔/开启遮罩的套索工具下已确认选区仅显示蚂蚁线"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_lasso_freehand_selection_marching_ants_and_mask_toggle() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("lasso_tool");
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();
        engine
            .new_canvas_with_options("套索测试".into(), 128, 128, 0xFFFF_FFFFu32 as i64)
            .unwrap();
        engine.select_tool(CanvasTool::Lasso).unwrap();
        engine
            .set_selection_params(SelectionShape::Rectangle, false, 16.0)
            .unwrap();

        // Default: lasso mask switch is ON.
        assert!(engine.state().brush_options.lasso_mask_enabled);
        assert!(engine.state().tools.lasso_mask_enabled);

        // 1. Drag a freehand lasso loop with mask ON: preview has shape="lasso" and fill=true.
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_DOWN,
                16.0,
                16.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                100.0
            ),
            1
        );
        for (idx, (x, y)) in [
            (36.0, 16.0),
            (64.0, 20.0),
            (58.0, 56.0),
            (24.0, 60.0),
            (18.0, 34.0),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                misarin_bridge_pointer_event(
                    POINTER_MOVE,
                    x,
                    y,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    110.0 + idx as f64 * 10.0
                ),
                1
            );
        }

        let mid_ov = read_overlay_json();
        assert_eq!(mid_ov["active_tool"], "lasso");
        assert_eq!(mid_ov["cursor_kind"], "crosshair");
        assert!((mid_ov["selection_fill_alpha"].as_f64().unwrap() - (85.0 / 255.0)).abs() < 1e-6);
        assert_eq!(mid_ov["selection_preview"]["shape"], "lasso");
        assert_eq!(mid_ov["selection_preview"]["fill"], true);
        assert_eq!(mid_ov["selection_preview"]["closed"], false);
        assert!(
            mid_ov["selection_preview"]["points"]
                .as_array()
                .is_some_and(|pts| pts.len() >= 5)
        );

        // 2. Release closes the loop into selection_mask: marching ants + translucent mask (85/255).
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_UP,
                18.0,
                34.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                180.0
            ),
            1
        );
        engine.wake();
        assert!(engine.state().selection.has_selection);
        let post_ov = read_overlay_json();
        assert!(post_ov["selection_preview"].is_null());
        assert!((post_ov["selection_fill_alpha"].as_f64().unwrap() - (85.0 / 255.0)).abs() < 1e-6);
        assert!(
            post_ov["selection_polygons"]
                .as_array()
                .is_some_and(|polys| !polys.is_empty())
        );
        let initial_w = engine.state().selection.bounds_w;
        assert!(
            initial_w >= 40,
            "expected lasso bounds_w >= 40, got {initial_w}"
        );

        // 3. Turn OFF lasso mask: committed overlay drops fill alpha to 0.0, and Shift-drag preview has fill=false.
        engine.set_lasso_mask_enabled(false).unwrap();
        assert!(!engine.state().brush_options.lasso_mask_enabled);
        assert!(!engine.state().tools.lasso_mask_enabled);
        let off_ov = read_overlay_json();
        assert_eq!(off_ov["selection_fill_alpha"], 0.0);
        assert!(
            off_ov["selection_polygons"]
                .as_array()
                .is_some_and(|polys| !polys.is_empty())
        );

        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_DOWN,
                80.0,
                72.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_SHIFT,
                200.0
            ),
            1
        );
        for (idx, (x, y)) in [(112.0, 72.0), (112.0, 108.0), (80.0, 108.0)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                misarin_bridge_pointer_event(
                    POINTER_MOVE,
                    x,
                    y,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    MOD_SHIFT,
                    210.0 + idx as f64 * 10.0
                ),
                1
            );
        }
        let off_drag_ov = read_overlay_json();
        assert_eq!(off_drag_ov["selection_preview"]["shape"], "lasso");
        assert_eq!(off_drag_ov["selection_preview"]["fill"], false);

        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_UP,
                80.0,
                108.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_SHIFT,
                250.0
            ),
            1
        );
        engine.wake();
        assert!(engine.state().selection.bounds_w > initial_w);

        // 4. Undo restores previous selection; non-additive click clears selection.
        engine.undo().unwrap();
        assert_eq!(engine.state().selection.bounds_w, initial_w);
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_DOWN,
                5.0,
                5.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                300.0
            ),
            1
        );
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_UP,
                5.0,
                5.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                310.0
            ),
            1
        );
        engine.wake();
        assert!(!engine.state().selection.has_selection);
    }

    // 5. Persistence: lasso_mask_enabled=false survives restart via v50 preferences.
    let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert!(!reloaded.state().brush_options.lasso_mask_enabled);
    assert!(!reloaded.state().tools.lasso_mask_enabled);
    drop(reloaded);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lasso_subtract_latches_modifier_and_short_jitter_deselects() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("lasso_subtract");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("Lasso".into(), 128, 128, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Lasso).unwrap();
    engine.set_view_zoom(0.25).unwrap();
    assert_eq!(
        engine.state().preferences.lasso_add_modifier,
        LassoModifier::Shift
    );
    assert_eq!(
        engine.state().preferences.lasso_subtract_modifier,
        LassoModifier::Alt
    );

    let mut time = 100.0;
    let mut drag = |points: &[(f64, f64)], press_mods, later_mods, step_ms| {
        for (i, &(x, y)) in points.iter().enumerate() {
            let (kind, mods) = match i {
                0 => (POINTER_DOWN, press_mods),
                i if i + 1 == points.len() => (POINTER_UP, later_mods),
                _ => (POINTER_MOVE, later_mods),
            };
            time += step_ms;
            misarin_bridge_pointer_event(kind, x, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, mods, time);
        }
    };
    let selection = [
        (16.0, 16.0),
        (64.0, 16.0),
        (64.0, 64.0),
        (16.0, 64.0),
        (16.0, 16.0),
    ];
    let cut = [
        (40.0, 8.0),
        (80.0, 8.0),
        (80.0, 72.0),
        (40.0, 72.0),
        (40.0, 8.0),
    ];
    let miss = [(80.0, 80.0), (112.0, 80.0), (112.0, 112.0), (80.0, 80.0)];
    let jitter = [(96.0, 96.0), (99.0, 96.0), (96.0, 99.0), (96.0, 96.0)];
    drag(&selection, 0, 0, 8.0);
    engine.wake();
    let width = engine.state().selection.bounds_w;
    let undo = engine.state().undo_count;
    assert!(width > 0);
    drag(&cut, MOD_ALT | MOD_SHIFT, MOD_ALT | MOD_SHIFT, 8.0);
    drag(&miss, MOD_ALT, MOD_ALT, 8.0);
    drag(&jitter, MOD_ALT, 0, 8.0);
    engine.wake();
    assert_eq!(engine.state().selection.bounds_w, width);
    assert_eq!(engine.state().undo_count, undo);

    drag(&cut, MOD_ALT, 0, 8.0);
    engine.wake();
    assert!(engine.state().selection.bounds_w < width);
    assert!(engine.state().selection.has_selection);
    assert_eq!(engine.state().undo_count, undo + 1);
    engine.undo().unwrap();
    assert_eq!(engine.state().selection.bounds_w, width);

    drag(&jitter, 0, 0, 8.0);
    engine.wake();
    assert!(!engine.state().selection.has_selection);
    drag(&jitter, 0, 0, 110.0);
    engine.wake();
    assert!(engine.state().selection.has_selection);

    engine
        .set_lasso_subtract_modifier(LassoModifier::Shift)
        .unwrap();
    assert_eq!(
        engine.state().preferences.lasso_add_modifier,
        LassoModifier::Alt
    );
    drop(engine);
    let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert_eq!(
        engine.state().preferences.lasso_subtract_modifier,
        LassoModifier::Shift
    );
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn lasso_review_regressions_touch_eyedropper_space_lock_rebind_high_zoom_and_touch_subtract() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("lasso_review_regressions");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("LassoReg".into(), 128, 128, 0xFF11_2233u32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFFFF_0000u32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Lasso).unwrap();

    // 1. Touch single-shot eyedropper works under Lasso and disarms cleanly without getting stuck.
    engine.touch_eyedropper_trigger().unwrap();
    assert!(engine.state().touch_assist.alt_active);
    misarin_bridge_pointer_event(
        POINTER_DOWN,
        32.0,
        32.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        10.0,
    );
    misarin_bridge_pointer_event(POINTER_UP, 32.0, 32.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 20.0);
    engine.wake();
    assert_eq!(
        engine.state().color.primary_argb as u32 & 0x00FF_FFFF,
        0x0011_2233
    );
    assert!(
        !engine.state().touch_assist.alt_active,
        "touch_eyedropper_oneshot must disarm after picking under Lasso"
    );

    // 2. Subtracting with no active selection early-returns without creating a futile preview.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_ALT,
            30.0
        ),
        0
    );
    let ov = read_overlay_json();
    assert!(
        ov["selection_preview"].is_null(),
        "no selection_preview should be emitted when subtracting without an existing selection"
    );

    // 3. Mid-drag Space or secondary button release must stay locked to Lasso and clear preview.
    misarin_bridge_pointer_event(
        POINTER_DOWN,
        16.0,
        16.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        40.0,
    );
    misarin_bridge_pointer_event(
        POINTER_MOVE,
        64.0,
        16.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_SPACE,
        50.0,
    );
    misarin_bridge_pointer_event(
        POINTER_MOVE,
        64.0,
        64.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_SPACE,
        60.0,
    );
    misarin_bridge_pointer_event(
        POINTER_UP,
        16.0,
        64.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_SPACE | MOD_SECONDARY,
        70.0,
    );
    engine.wake();
    let ov = read_overlay_json();
    assert!(
        ov["selection_preview"].is_null(),
        "selection_preview must not linger when Space/right-click is held on Lasso release"
    );
    assert!(engine.state().selection.has_selection);
    let orig_w = engine.state().selection.bounds_w;

    // 4. Subtract preview carries `subtract: true` in overlay JSON and records "减选" summary.
    let default_set_id = engine.state().actions.sets[0].id.clone();
    engine
        .create_action(
            default_set_id,
            "LassoRec".into(),
            String::new(),
            ActionLabelColor::None,
            true,
        )
        .unwrap();
    let rec_action_id = engine.state().actions.selected_action_id.clone();
    misarin_bridge_pointer_event(
        POINTER_DOWN,
        40.0,
        8.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_ALT,
        100.0,
    );
    misarin_bridge_pointer_event(
        POINTER_MOVE,
        80.0,
        8.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_ALT,
        110.0,
    );
    let ov_sub = read_overlay_json();
    assert_eq!(
        ov_sub["selection_preview"]["subtract"],
        serde_json::json!(true)
    );
    misarin_bridge_pointer_event(
        POINTER_MOVE,
        80.0,
        72.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_ALT,
        120.0,
    );
    misarin_bridge_pointer_event(
        POINTER_UP,
        40.0,
        72.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        130.0,
    );
    engine.wake();
    assert!(engine.state().selection.bounds_w < orig_w);
    let recorded_step_id = engine
        .state()
        .actions
        .sets
        .iter()
        .flat_map(|s| s.actions.iter())
        .find(|a| a.id == rec_action_id)
        .unwrap()
        .steps
        .last()
        .expect("subtract step recorded")
        .id
        .clone();
    engine
        .toggle_action_step_expanded(rec_action_id.clone(), recorded_step_id.clone())
        .unwrap();
    let recorded_step = engine
        .state()
        .actions
        .sets
        .iter()
        .flat_map(|s| s.actions.iter())
        .find(|a| a.id == rec_action_id)
        .unwrap()
        .steps
        .iter()
        .find(|s| s.id == recorded_step_id)
        .unwrap()
        .clone();
    assert_eq!(recorded_step.name, "套索减选");
    assert!(
        recorded_step.details.contains("减选"),
        "expected subtract details to contain '减选', got: {}",
        recorded_step.details
    );
    engine.stop_action_recording().unwrap();

    // 5. High-zoom slow stationary click (< 1px span) deselects cleanly instead of creating 1x1 mask.
    engine.set_view_zoom(8.0).unwrap();
    engine
        .start_action_recording(rec_action_id.clone())
        .unwrap();
    let step_count_before = engine
        .state()
        .actions
        .sets
        .iter()
        .flat_map(|s| s.actions.iter())
        .find(|a| a.id == rec_action_id)
        .unwrap()
        .steps
        .len();
    misarin_bridge_pointer_event(
        POINTER_DOWN,
        20.0,
        20.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        200.0,
    );
    misarin_bridge_pointer_event(
        POINTER_MOVE,
        20.4,
        20.1,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        400.0,
    );
    misarin_bridge_pointer_event(
        POINTER_MOVE,
        20.2,
        20.4,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        600.0,
    );
    misarin_bridge_pointer_event(
        POINTER_UP,
        20.0,
        20.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        800.0,
    );
    engine.wake();
    assert!(
        !engine.state().selection.has_selection,
        "high-zoom sub-pixel slow click should deselect rather than create a 1x1 selection"
    );
    let new_step = &engine
        .state()
        .actions
        .sets
        .iter()
        .flat_map(|s| s.actions.iter())
        .find(|a| a.id == rec_action_id)
        .unwrap()
        .steps[step_count_before];
    assert_eq!(new_step.name, "取消选择");
    engine.stop_action_recording().unwrap();

    // 6. Rebinding subtract to Ctrl frees Alt for temporary eyedropper and stops hardcoding Shift+Alt.
    engine.set_view_zoom(1.0).unwrap();
    engine
        .set_lasso_subtract_modifier(LassoModifier::Ctrl)
        .unwrap();
    // Create a selection first.
    for (kind, x, y, t) in [
        (POINTER_DOWN, 16.0, 16.0, 900.0),
        (POINTER_MOVE, 80.0, 16.0, 910.0),
        (POINTER_MOVE, 80.0, 80.0, 920.0),
        (POINTER_UP, 16.0, 80.0, 930.0),
    ] {
        misarin_bridge_pointer_event(kind, x, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, t);
    }
    engine.wake();
    assert!(engine.state().selection.has_selection);
    // Shift+Ctrl (the active add+subtract pair) is blocked and returns 0.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            24.0,
            24.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT | MOD_CTRL,
            950.0
        ),
        0
    );
    // Alt is no longer bound to Lasso, so Alt triggers temporary eyedropper!
    engine
        .set_primary_color_argb(0xFF00_FF00u32 as i64)
        .unwrap();
    misarin_bridge_pointer_event(
        POINTER_DOWN,
        10.0,
        10.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_ALT,
        960.0,
    );
    misarin_bridge_pointer_event(
        POINTER_UP,
        10.0,
        10.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        MOD_ALT,
        970.0,
    );
    engine.wake();
    assert_eq!(
        engine.state().color.primary_argb as u32 & 0x00FF_FFFF,
        0x0011_2233
    );

    // 7. Touch bar subtract toggle is mutually exclusive with additive and subtracts cleanly.
    engine.set_selection_additive(true).unwrap();
    assert!(engine.state().brush_options.selection_additive);
    assert!(!engine.state().brush_options.selection_subtract);
    engine.set_selection_subtract(true).unwrap();
    assert!(!engine.state().brush_options.selection_additive);
    assert!(engine.state().brush_options.selection_subtract);
    let w_before_touch_sub = engine.state().selection.bounds_w;
    for (kind, x, y, t) in [
        (POINTER_DOWN, 50.0, 8.0, 1000.0),
        (POINTER_MOVE, 96.0, 8.0, 1010.0),
        (POINTER_MOVE, 96.0, 96.0, 1020.0),
        (POINTER_UP, 50.0, 96.0, 1030.0),
    ] {
        misarin_bridge_pointer_event(kind, x, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, t);
    }
    engine.wake();
    assert!(engine.state().selection.bounds_w < w_before_touch_sub);
    // Touch eyedropper still works while touch subtract toggle is active.
    engine
        .set_primary_color_argb(0xFFAA_BBCCu32 as i64)
        .unwrap();
    engine.touch_eyedropper_trigger().unwrap();
    misarin_bridge_pointer_event(
        POINTER_DOWN,
        5.0,
        5.0,
        1.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        1050.0,
    );
    misarin_bridge_pointer_event(POINTER_UP, 5.0, 5.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 1060.0);
    engine.wake();
    assert_eq!(
        engine.state().color.primary_argb as u32 & 0x00FF_FFFF,
        0x0011_2233
    );
    assert!(!engine.state().touch_assist.alt_active);
    assert!(engine.state().brush_options.selection_subtract);

    drop(engine);
    let _ = fs::remove_dir_all(dir);
}
