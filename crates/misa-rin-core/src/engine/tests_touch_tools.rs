//! Touch modifiers, polygon/perspective tools, touch eyedropper, erase-to-intersection, and timelapse modal tests.

use std::fs;

use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, DialogKind, Engine, PerspectiveMode, SelectionShape,
    SystemCommands, TouchModifierKind, WorkspaceCommands,
};

use crate::core_state::{
    CoreState, DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH, POINTER_CANCEL, POINTER_DOWN,
    POINTER_HOVER, POINTER_MOVE, POINTER_UP,
};

use super::MisaRinEngine;
use super::tests_platform_layers::test_temp_dir;

#[test]
fn touch_modifiers_polygon_selection_and_perspective_anchor_commands() {
    let dir = test_temp_dir("touch-assist-ops");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. VectorPen Alt/Ctrl mutual exclusion & tool switch auto-clear.
    engine.select_tool(CanvasTool::VectorPen).unwrap();
    engine
        .set_touch_modifier(TouchModifierKind::Shift, true)
        .unwrap();
    engine
        .set_touch_modifier(TouchModifierKind::Alt, true)
        .unwrap();
    assert!(engine.state().touch_assist.shift_active);
    assert!(engine.state().touch_assist.alt_active);
    assert!(!engine.state().touch_assist.ctrl_active);

    engine
        .set_touch_modifier(TouchModifierKind::Ctrl, true)
        .unwrap();
    assert!(engine.state().touch_assist.ctrl_active);
    assert!(!engine.state().touch_assist.alt_active);

    engine.select_tool(CanvasTool::Selection).unwrap();
    assert!(!engine.state().touch_assist.shift_active);
    assert!(!engine.state().touch_assist.alt_active);
    assert!(!engine.state().touch_assist.ctrl_active);

    // 2. Selection square constraint (`touch_mod_shift`) does NOT hijack additive mode,
    //    whereas `set_selection_additive(true)` combines selections.
    engine
        .set_selection_params(SelectionShape::Rectangle, false, 24.0)
        .unwrap();
    // First selection at (10, 10) -> (40, 40).
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            10.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_MOVE,
            40.0,
            40.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            20.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_UP,
            40.0,
            40.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            30.0,
        );
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    assert!(engine.state().selection.has_selection);

    // Enable virtual Shift (1:1 aspect) with additive OFF: drawing a non-square drag (100,100)->(160,120)
    // must constrain to a square AND replace the old selection (not add to it).
    engine
        .set_touch_modifier(TouchModifierKind::Shift, true)
        .unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            100.0,
            100.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            110.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_MOVE,
            160.0,
            120.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            120.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_UP,
            160.0,
            120.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            130.0,
        );
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    let sel = engine.state().selection.clone();
    assert!(sel.has_selection);
    assert_eq!(
        sel.bounds_w, sel.bounds_h,
        "touch Shift must constrain selection to square"
    );
    assert!(
        sel.bounds_x >= 99,
        "touch Shift alone must not force additive selection"
    );

    // Now turn on additive (`set_selection_additive`) and draw at (10,10)->(30,30); bounds should expand to cover both.
    engine.set_selection_additive(true).unwrap();
    engine
        .set_touch_modifier(TouchModifierKind::Shift, false)
        .unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            210.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_MOVE,
            30.0,
            30.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            220.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_UP,
            30.0,
            30.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            230.0,
        );
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    assert!(engine.state().selection.bounds_x <= 11);
    assert!(engine.state().selection.bounds_x + engine.state().selection.bounds_w >= 159);

    // Copy bumps clipboard_revision and sets has_clipboard.
    let prev_clip_rev = engine.state().touch_assist.clipboard_revision;
    engine.copy_selection().unwrap();
    assert!(engine.state().touch_assist.has_clipboard);
    assert_eq!(
        engine.state().touch_assist.clipboard_revision,
        prev_clip_rev + 1
    );

    // 3. Polygon selection undo_point / commit / cancel.
    engine.deselect().unwrap();
    engine
        .set_selection_params(SelectionShape::Polygon, false, 24.0)
        .unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        for (i, (px, py)) in [(20.0, 20.0), (80.0, 20.0), (80.0, 80.0), (20.0, 80.0)]
            .into_iter()
            .enumerate()
        {
            core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                px,
                py,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_STYLUS,
                0,
                300.0 + (i as f64) * 500.0,
            );
        }
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 4);

    engine.polygon_selection_undo_point().unwrap();
    assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 3);

    engine.polygon_selection_commit().unwrap();
    assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 0);
    assert!(engine.state().selection.has_selection);

    // Cancel in-progress polygon selection.
    engine.deselect().unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            3000.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            50.0,
            10.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            3500.0,
        );
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 2);
    engine.polygon_selection_cancel().unwrap();
    assert_eq!(engine.state().touch_assist.polygon_selection_point_count, 0);
    assert!(!engine.state().selection.has_selection);

    // 4. PerspectivePen 1st anchor wake & clear command.
    engine
        .set_perspective_mode(PerspectiveMode::OnePoint)
        .unwrap();
    engine.select_tool(CanvasTool::PerspectivePen).unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        let (_changed, should_wake, _overlay) = core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            40.0,
            40.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            4000.0,
        );
        assert!(
            should_wake,
            "placing 1st PerspectivePen anchor must wake UI"
        );
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    assert!(engine.state().touch_assist.perspective_pen_has_anchor);
    engine.perspective_pen_clear_anchor().unwrap();
    assert!(!engine.state().touch_assist.perspective_pen_has_anchor);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn touch_eyedropper_trigger_samples_live_hover_or_arms_oneshot() {
    let dir = test_temp_dir("touch-eyedropper-smart");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // Paint distinct colored pixels on the active layer:
    // (30, 30) = red (0xFFFF0000), (60, 60) = green (0xFF00FF00), (90, 90) = blue (0xFF0000FF).
    {
        let mut core = engine.inner.lock().unwrap();
        let doc = core.active_doc_mut();
        let w = doc.width as usize;
        let layer = doc.selected_layer_mut().expect("active layer");
        let pixels = std::sync::Arc::make_mut(&mut layer.pixels);
        for (x, y, argb) in [
            (30usize, 30usize, 0xFFFF_0000u32),
            (60, 60, 0xFF00_FF00),
            (90, 90, 0xFF00_00FF),
        ] {
            pixels[y * w + x] = argb;
        }
        doc.mark_full_dirty();
    }
    engine.set_primary_color_argb(0xFF11_2233).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // 1. Live stylus hover inside canvas -> immediate sample at hover cursor without arming Alt.
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_HOVER,
            30.0,
            30.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.5,
            60.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
    }
    engine.touch_eyedropper_trigger().unwrap();
    assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x00FF_0000);
    assert!(
        !engine.state().touch_assist.alt_active,
        "direct hover sample must not leave single-shot Alt armed"
    );

    // 2. After hover ends (POINTER_CANCEL) -> arms single-shot mode; tapping again cancels it.
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_CANCEL,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            90.0,
            0.0,
            DEVICE_STYLUS,
            0,
            120.0,
        );
    }
    engine.touch_eyedropper_trigger().unwrap();
    assert!(engine.state().touch_assist.alt_active);
    engine.touch_eyedropper_trigger().unwrap();
    assert!(
        !engine.state().touch_assist.alt_active,
        "second tap while armed must cancel single-shot eyedropper"
    );

    // 3. Pure touch stroke (no hover) must NOT create a stale live hover cursor.
    engine.select_tool(CanvasTool::Bucket).unwrap();
    engine.set_primary_color_argb(0xFF11_2233).unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            90.0,
            90.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_TOUCH,
            0,
            200.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_CANCEL,
            90.0,
            90.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_TOUCH,
            0,
            210.0,
        );
    }
    engine.touch_eyedropper_trigger().unwrap();
    assert!(
        engine.state().touch_assist.alt_active,
        "pure touch without live hover must arm single-shot eyedropper"
    );

    // 4. POINTER_CANCEL during armed eyedropper rolls back color and keeps single-shot armed.
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            60.0,
            60.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_TOUCH,
            0,
            300.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_CANCEL,
            60.0,
            60.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_TOUCH,
            0,
            310.0,
        );
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x0011_2233);
    assert!(
        engine.state().touch_assist.alt_active,
        "cancelled eyedropper touch must keep single-shot armed"
    );

    // 5. Completed canvas pick samples color and auto-disarms on POINTER_UP while waking UI.
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            60.0,
            60.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_TOUCH,
            0,
            400.0,
        );
        let (_changed, should_wake, _overlay) = core.handle_pointer_event_detailed_pencil(
            POINTER_UP,
            60.0,
            60.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_TOUCH,
            0,
            420.0,
        );
        assert!(should_wake, "eyedropper POINTER_UP must wake UI");
    }
    engine.state = engine.inner.lock().unwrap().build_protocol_state();
    assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x0000_FF00);
    assert!(
        !engine.state().touch_assist.alt_active,
        "single-shot eyedropper must auto-disarm after completed canvas pick"
    );

    // 6. Works with CurvePen & PerspectivePen while preserving pending anchor.
    engine
        .set_perspective_mode(PerspectiveMode::OnePoint)
        .unwrap();
    engine.select_tool(CanvasTool::PerspectivePen).unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            40.0,
            40.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_STYLUS,
            0,
            500.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_HOVER,
            90.0,
            90.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.4,
            70.0,
            0.0,
            DEVICE_STYLUS,
            0,
            520.0,
        );
    }
    engine.touch_eyedropper_trigger().unwrap();
    assert_eq!(engine.state().color.primary_argb & 0x00FF_FFFF, 0x0000_00FF);
    assert!(
        engine.state().touch_assist.perspective_pen_has_anchor,
        "direct hover eyedropper must preserve PerspectivePen anchor"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn eraser_erase_to_intersection_e2e_preview_release_and_undo() {
    let dir = std::env::temp_dir().join(format!(
        "misa_rin_intersect_eraser_e2e_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(160, 160).unwrap();

    // 1. 切换交叉线橡皮工具时同步到协议状态
    engine.select_tool(CanvasTool::IntersectEraser).unwrap();
    assert_eq!(
        engine.state().tools.active_tool,
        CanvasTool::IntersectEraser
    );
    assert_eq!(
        engine.state().canvas_controls.active_tool,
        CanvasTool::IntersectEraser
    );

    // 2. 用真实画笔在透明图层上画两条抗锯齿交叉线：水平线 y=80，竖线 x=80
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_pen_size(6.0).unwrap();
    engine.set_pen_antialias_level(2).unwrap();
    engine.set_primary_color_argb(0xFF10_1018).unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        // 水平线 (20, 80) -> (140, 80)
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            20.0,
            80.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_MOUSE,
            0,
            10.0,
        );
        for step in 1..=12 {
            core.handle_pointer_event_detailed_pencil(
                POINTER_MOVE,
                20.0 + step as f64 * 10.0,
                80.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_MOUSE,
                0,
                10.0 + step as f64 * 10.0,
            );
        }
        core.handle_pointer_event_detailed_pencil(
            POINTER_UP,
            140.0,
            80.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_MOUSE,
            0,
            150.0,
        );

        // 竖线 (80, 20) -> (80, 140)
        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            80.0,
            20.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_MOUSE,
            0,
            200.0,
        );
        for step in 1..=12 {
            core.handle_pointer_event_detailed_pencil(
                POINTER_MOVE,
                80.0,
                20.0 + step as f64 * 10.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                -1.0,
                -1.0,
                DEVICE_MOUSE,
                0,
                200.0 + step as f64 * 10.0,
            );
        }
        core.handle_pointer_event_detailed_pencil(
            POINTER_UP,
            80.0,
            140.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_MOUSE,
            0,
            350.0,
        );
    }

    let alpha_at = |core: &CoreState, x: u32, y: u32| -> u8 {
        let doc = core.active_doc();
        let layer = doc.selected_layer().unwrap();
        (layer.pixels[(y * doc.width + x) as usize] >> 24) as u8
    };

    // 3. 切到独立的「交叉线橡皮」工具，按住划过上方竖线出头 (70, 45) -> (90, 45)
    engine.select_tool(CanvasTool::IntersectEraser).unwrap();
    engine.set_eraser_size(12.0).unwrap();
    {
        let mut core = engine.inner.lock().unwrap();
        assert_eq!(alpha_at(&core, 80, 45), 255, "擦除前上方竖线必须存在");
        let before_pixels = core.active_doc().selected_layer().unwrap().pixels.clone();

        core.handle_pointer_event_detailed_pencil(
            POINTER_DOWN,
            70.0,
            45.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_MOUSE,
            0,
            400.0,
        );
        core.handle_pointer_event_detailed_pencil(
            POINTER_MOVE,
            90.0,
            45.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_MOUSE,
            0,
            420.0,
        );

        // 拖拽中（松手前）：真实图层像素必须保持纹丝不动！
        assert_eq!(
            core.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_slice(),
            before_pixels.as_slice(),
            "松手前不得提前破坏真实图层像素"
        );

        // 拉取一次预览帧：确认预览回调生效且结束后图层像素依然无损还原
        let preview_had_tint = core.with_canvas_preview(|doc| {
            let w = doc.width;
            let comp = doc.composite_argb();
            let px = comp[(45 * w + 72) as usize];
            let r = (px >> 16) & 0xFF;
            let g = (px >> 8) & 0xFF;
            let a = (px >> 24) & 0xFF;
            // 白色画纸上叠加半透明珊瑚红，R 显著高于 G
            a > 0 && r > g + 30
        });
        assert!(preview_had_tint, "拖拽期间画布预览应展示半透明红色轨迹提示");
        assert_eq!(
            core.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_slice(),
            before_pixels.as_slice(),
            "预览结束后必须 100% 还原真实图层像素"
        );

        // 松手：正式执行交叉线条擦除
        core.handle_pointer_event_detailed_pencil(
            POINTER_UP,
            90.0,
            45.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            DEVICE_MOUSE,
            0,
            450.0,
        );

        // 上方整段出头（含 AA 边缘）应被彻底清除
        for y in 20..=72 {
            for x in 72..=88 {
                assert_eq!(
                    alpha_at(&core, x, y),
                    0,
                    "松手后上方出头 ({x},{y}) 不得残留像素或 AA 灰边"
                );
            }
        }
        // 横线与下方竖线必须完整保留
        assert_eq!(alpha_at(&core, 40, 80), 255);
        assert_eq!(alpha_at(&core, 80, 80), 255);
        assert_eq!(alpha_at(&core, 120, 80), 255);
        assert_eq!(alpha_at(&core, 80, 115), 255);
    }

    // 4. 单步 Undo 必须完整还原上方竖线，Redo 必须重新擦除
    engine.undo().unwrap();
    {
        let core = engine.inner.lock().unwrap();
        assert_eq!(alpha_at(&core, 80, 45), 255, "Undo 后上方竖线应完整还原");
    }
    engine.redo().unwrap();
    {
        let core = engine.inner.lock().unwrap();
        assert_eq!(alpha_at(&core, 80, 45), 0, "Redo 后上方竖线应重新被擦除");
        assert_eq!(alpha_at(&core, 80, 80), 255, "Redo 后交叉点横线保持完整");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn timelapse_export_blocks_modal_close_and_window_exit() {
    let dir = std::env::temp_dir().join(format!(
        "misarin_tl_lock_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    {
        let mut guard = engine.inner.lock().unwrap();
        guard.appearance_tuning.exit_confirm_mode =
            misa_rin_formats::preferences::ExitConfirmMode::Never;
        guard.active_doc_mut().dirty = false;
        guard.active_dialog = DialogKind::Timelapse;
        guard.timelapse.exporting = true;
        guard.timelapse.export_stage = misa_rin_protocol::misarin::TimelapseExportStage::Encoding;
        guard.timelapse.export_progress = 0.64;
        guard.timelapse.export_current_frame = 576;
        guard.timelapse.export_total_frames = 900;
        assert!(guard.should_confirm_exit());
        assert!(!guard.exit_confirm_message().is_empty());
    }

    // 导出中：close_dialog 不得关闭弹窗
    engine.close_dialog().expect("close_dialog should be no-op");
    {
        let guard = engine.inner.lock().unwrap();
        assert_eq!(guard.active_dialog, DialogKind::Timelapse);
    }

    // 导出中：save_before_exit 必须拒绝退出
    let exit_err = engine
        .save_before_exit()
        .expect_err("save_before_exit should block exit during export");
    assert_eq!(exit_err.code, "timelapse_export_in_progress");

    // 导出完成后恢复正常关闭
    {
        let mut guard = engine.inner.lock().unwrap();
        guard.timelapse.exporting = false;
        guard.timelapse.export_stage = misa_rin_protocol::misarin::TimelapseExportStage::Idle;
        assert!(!guard.should_confirm_exit());
    }
    engine.close_dialog().expect("close_dialog after export");
    {
        let guard = engine.inner.lock().unwrap();
        assert_eq!(guard.active_dialog, DialogKind::None);
    }
    let _ = fs::remove_dir_all(&dir);
}
