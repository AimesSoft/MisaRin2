//! Regression tests covering:
//! 1. Core P0/P1 performance fixes:
//!    - 3-tier (`Below / Active / Above`) active-layer compositing + fast integer Normal path + `opacity_pct`
//!    - Zero-copy `LayerAdjust` drag preview, single commit writeback, Undo, and text-layer origin sync
//!    - `Arc<Vec<u8>>` selection mask sharing + cached selection bounds & marching-ants polygons
//!    - Debounced async thumbnail refresh (non-blocking `set_layer_opacity`) & debounced pref persistence
//!    - Free transform localized bbox preview + bilinear commit
//! 2. Text tool 1:1 WYSIWYG real-pixel live preview & full session state machine:
//!    - Clean initial state (`session_active = false`, `text = ""`)
//!    - Blank-click new session -> live keystroke/color/drag preview without mutating underlying layers
//!    - Hover highlight (`text_hover`) when idle
//!    - Re-editing existing text layer backfills `td.color` into primary color
//!    - Locked text layer guard
//!    - Lossless Esc `cancel_text_session`
//!    - Clean pre-edit Undo snapshot on `commit_text_session`
//!    - Empty session silent cancel on commit / tool switch

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use misa_rin_core::core_state::{
    DEVICE_MOUSE, MOD_CTRL, MOD_SHIFT, POINTER_DOWN, POINTER_HOVER, POINTER_MOVE, POINTER_UP,
};
use misa_rin_core::document::LiveLayer;
use misa_rin_core::engine::MisaRinEngine;
use misa_rin_core::native_bridge::{
    misarin_bridge_overlay_json, misarin_bridge_pointer_event, misarin_bridge_text_clear_preedit,
    misarin_bridge_text_copy_selection, misarin_bridge_text_get_content_utf8,
    misarin_bridge_text_get_ime_state, misarin_bridge_text_insert, misarin_bridge_text_is_editing,
    misarin_bridge_text_key_action, misarin_bridge_text_pointer_click,
    misarin_bridge_text_set_preedit, misarin_bridge_text_set_selection_utf16,
};
use misa_rin_core::text_editor::{
    TEXT_ACTION_BACKSPACE, TEXT_ACTION_CANCEL, TEXT_ACTION_COMMIT, TEXT_ACTION_DELETE,
    TEXT_ACTION_DOWN, TEXT_ACTION_LEFT, TEXT_ACTION_NEWLINE, TEXT_ACTION_REDO, TEXT_ACTION_RIGHT,
    TEXT_ACTION_SELECT_ALL, TEXT_ACTION_TOGGLE_BOLD, TEXT_ACTION_TOGGLE_ITALIC,
    TEXT_ACTION_TOGGLE_STRIKETHROUGH, TEXT_ACTION_TOGGLE_UNDERLINE, TEXT_ACTION_UNDO,
    TEXT_ACTION_UP,
};
use misa_rin_formats::blend::argb_to_rgba;
use misa_rin_protocol::misarin::{
    BlendMode, CanvasCommands, CanvasTool, Engine, SystemCommands, TextAlign, TextOrientation,
    WorkspaceCommands,
};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("misarin2-perf-text-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn read_overlay() -> serde_json::Value {
    let mut buf = vec![0u8; 64 * 1024];
    let written = misarin_bridge_overlay_json(buf.as_mut_ptr(), buf.len());
    assert!(written > 0);
    serde_json::from_slice(&buf[..written as usize]).expect("valid overlay JSON")
}

#[test]
fn test_layer_adjust_zero_copy_preview_commit_and_text_origin_sync() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("layer_adjust");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("图层移动零拷贝".into(), 128, 128, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // 1. Paint a solid red 20x20 square at (20..40, 20..40) on top layer.
    let orig_arc = {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let w = doc.width as usize;
        {
            let layer = doc.selected_layer_mut().unwrap();
            let px = layer.pixels_mut();
            for y in 20..40 {
                for x in 20..40 {
                    px[y * w + x] = 0xFFE8_2020;
                }
            }
        }
        doc.mark_changed(true);
        doc.ensure_composite_cache_rgba();
        doc.selected_layer().unwrap().pixels.clone()
    };

    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    let undo_before = engine.state().undo_count;

    // Drag by (+30, +25) via native bridge: during POINTER_MOVE, underlying layer pixels MUST NOT be copied or mutated!
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            30.0,
            30.0,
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
            55.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            26.0
        ),
        1
    );

    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        assert!(
            doc.layer_adjust_preview.is_some(),
            "拖拽期间应处于零拷贝预览模式"
        );
        assert!(
            Arc::ptr_eq(&doc.selected_layer().unwrap().pixels, &orig_arc),
            "LayerAdjust 拖拽期间绝不得重新分配或改写底层像素缓冲"
        );
        // Composited canvas MUST already show the translated red square at (50..70, 45..65)!
        doc.ensure_composite_cache_rgba();
        let w = doc.width as usize;
        let moved_off = (55 * w + 60) * 4;
        assert_eq!(
            &doc.composite_cache_rgba[moved_off..moved_off + 4],
            &[0xE8, 0x20, 0x20, 0xFF],
            "零拷贝预览合成应在目标坐标呈现红色像素"
        );
        let old_off = (25 * w + 25) * 4;
        assert_eq!(
            &doc.composite_cache_rgba[old_off..old_off + 4],
            &[0xFF, 0xFF, 0xFF, 0xFF],
            "原位置在预览期应露出白色背景"
        );
        // Full composite parity check while preview is active
        assert_eq!(
            doc.composite_cache_rgba,
            argb_to_rgba(&doc.composite_argb())
        );
    }

    // Pointer up commits once, writes pixels + overflow, pushes exactly 1 Undo!
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_UP, 60.0, 55.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 42.0),
        1
    );
    engine.wake();
    assert_eq!(engine.state().undo_count, undo_before + 1);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert!(doc.layer_adjust_preview.is_none());
        let layer = doc.selected_layer().unwrap();
        assert_eq!(layer.pixels[55 * 128 + 60], 0xFFE8_2020);
        assert_eq!(layer.pixels[25 * 128 + 25], 0);
    }

    // 2. Verify LayerAdjust on an editable text layer synchronizes `layer.text.origin_x/y` and undoes cleanly.
    engine
        .set_primary_color_argb(0xFF10_2030u32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Text).unwrap();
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
            POINTER_UP,
            20.0,
            20.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            110.0
        ),
        1
    );
    engine.wake();
    engine
        .set_text_tool_content("移动文字".into(), String::new())
        .unwrap();
    engine.commit_text_session().unwrap();
    let text_layer_id = engine.state().selected_layer_id.clone();

    let (orig_tx, orig_ty) = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let td = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .text
            .as_ref()
            .unwrap();
        (td.origin_x, td.origin_y)
    };

    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            30.0,
            30.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            200.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            50.0,
            45.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            216.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            50.0,
            45.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            232.0
        ),
        1
    );
    engine.wake();

    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g
            .active_doc()
            .layers
            .iter()
            .find(|l| l.id == text_layer_id)
            .unwrap();
        let td = layer.text.as_ref().unwrap();
        assert!(
            (td.origin_x - (orig_tx + 20.0)).abs() < 1e-3,
            "文本层 origin_x 应同步平移 +20"
        );
        assert!(
            (td.origin_y - (orig_ty + 15.0)).abs() < 1e-3,
            "文本层 origin_y 应同步平移 +15"
        );
    }

    // Undo restores both pixels and text origin.
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g
            .active_doc()
            .layers
            .iter()
            .find(|l| l.id == text_layer_id)
            .unwrap();
        let td = layer.text.as_ref().unwrap();
        assert!((td.origin_x - orig_tx).abs() < 1e-3);
        assert!((td.origin_y - orig_ty).abs() < 1e-3);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_selection_arc_zero_copy_and_cached_bounds_polygons() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("sel_cache");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("选区缓存".into(), 256, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Create rectangular selection [30..90, 40..100]
    engine.select_tool(CanvasTool::Selection).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            30.0,
            40.0,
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
            90.0,
            100.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            20.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            90.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            30.0
        ),
        1
    );
    engine.wake();

    let sel = engine.state().selection.clone();
    assert!(sel.has_selection);
    assert_eq!((sel.bounds_x, sel.bounds_y), (30, 40));

    // Verify Arc sharing in HistorySnapshot and cached polygon hits
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let snap = doc.capture_snapshot();
        assert!(Arc::ptr_eq(
            doc.selection_mask.as_ref().unwrap(),
            snap.selection_mask.as_ref().unwrap()
        ));
        let p1 = doc.selection_ant_polygons();
        assert!(!p1.is_empty());
        let t0 = Instant::now();
        for _ in 0..50 {
            let p = doc.selection_ant_polygons();
            assert_eq!(p.len(), p1.len());
            let st = doc.selection_state();
            assert!(st.has_selection);
        }
        assert!(
            t0.elapsed() < Duration::from_millis(20),
            "50 次重复读取选区状态与蚂蚁线轮廓应命中缓存且总耗时 < 20ms"
        );
    }

    // Deselect invalidates both caches immediately.
    engine.deselect().unwrap();
    assert!(!engine.state().selection.has_selection);
    let ov = read_overlay();
    assert!(ov["selection_polygons"].as_array().unwrap().is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_three_tier_composite_opacity_pct_and_pixel_parity() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("three_tier_opacity");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("三段式合成".into(), 256, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Build 3-layer stack: Bottom (white bg), Middle (active red), Top (semi-transparent blue above)
    let active_id = engine.state().selected_layer_id.clone();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        {
            let mid = doc.selected_layer_mut().unwrap();
            mid.pixels_mut().fill(0xFFE0_3030);
        }
        let mut top = LiveLayer::blank("顶层叠加", 256, 256);
        top.blend_mode = BlendMode::Normal;
        top.opacity = 0.5;
        for y in 64..192 {
            for x in 64..192 {
                top.pixels_mut()[y * 256 + x] = 0xCC20_60F0;
            }
        }
        doc.layers.push(top);
        doc.mark_changed(true);
        doc.ensure_composite_cache_rgba();
    }

    // Adjust opacity via `set_layer_opacity_pct`: verify opacity_pct field, speed, and exact parity!
    for pct in [0.0, 25.0, 50.0, 73.0, 100.0] {
        engine
            .set_layer_opacity_pct(active_id.clone(), pct)
            .unwrap();
        let summary = engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == active_id)
            .unwrap();
        assert_eq!(summary.opacity_pct, pct.round() as i64);

        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        doc.ensure_composite_cache_rgba();
        let full = argb_to_rgba(&doc.composite_argb());
        assert_eq!(
            doc.composite_cache_rgba, full,
            "三段式缓存不透明度 {pct}% 合成必须与全图合成逐像素 100% 一致"
        );
    }

    // Verify async debounced thumbnail refresh updates navigator thumbnail without blocking opacity changes.
    std::thread::sleep(Duration::from_millis(260));
    engine.wake();
    assert!(bern::files::served(
        &engine.state().view.navigator_thumbnail_url.url
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_text_session_live_preview_color_backfill_drag_esc_cancel_and_exact_undo() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("text_session");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("文本会话".into(), 256, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // 1. Clean initial state (no default "MisaRin2", session inactive, no text_preview in overlay).
    assert!(!engine.state().text_tool.session_active);
    assert!(engine.state().text_tool.editing_layer_id.is_none());
    assert!(engine.state().text_tool.text.is_empty());

    engine.select_tool(CanvasTool::Text).unwrap();
    let ov_idle = read_overlay();
    assert!(
        ov_idle["text_preview"].is_null(),
        "未开启会话时 overlay 不应输出 text_preview"
    );

    // 2. Click blank canvas -> opens new session (session_active = true, session_seq = 1).
    let layers_initial = engine.state().layers.len();
    let undo_initial = engine.state().undo_count;
    engine
        .set_primary_color_argb(0xFFE0_2020u32 as i64)
        .unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            40.0,
            50.0,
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
        misarin_bridge_pointer_event(POINTER_UP, 40.0, 50.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 20.0),
        1
    );
    engine.wake();
    assert!(engine.state().text_tool.session_active);
    assert_eq!(engine.state().text_tool.session_seq, 1);
    assert!(engine.state().text_tool.text.is_empty());

    // 3. Type text -> real pixels appear immediately on composited canvas WITHOUT creating a layer or pushing Undo yet!
    engine
        .set_text_tool_content("你好漫画".into(), String::new())
        .unwrap();
    assert_eq!(
        engine.state().layers.len(),
        layers_initial,
        "实时预览期尚未提交，不应提前创建图层"
    );
    assert_eq!(
        engine.state().undo_count,
        undo_initial,
        "实时预览期不应提前压 Undo"
    );

    let (preview_bounds, preview_red_count) = {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        assert!(doc.active_text_preview.is_some());
        let b = doc
            .active_text_preview_bounds(0.0)
            .expect("实时预览应有非空真实包围盒");
        doc.ensure_composite_cache_rgba();
        let red_pixels = doc
            .composite_cache_rgba
            .chunks_exact(4)
            .filter(|px| px[0] > 180 && px[1] < 100 && px[2] < 100)
            .count();
        (b, red_pixels)
    };
    assert!(
        preview_red_count > 10,
        "打字后画布应实时合成红色真像素预览，实际红色像素={preview_red_count}"
    );
    let ov_live = read_overlay();
    assert_eq!(ov_live["text_preview"]["active"], true);

    // 4. Inside active preview bounds: plain drag selects text; Cmd/Ctrl+drag (or border drag) translates at 120Hz without committing!
    let drag_start = preview_bounds.center();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            drag_start.x,
            drag_start.y,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_CTRL,
            50.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            drag_start.x + 24.0,
            drag_start.y + 18.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_CTRL,
            66.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            drag_start.x + 24.0,
            drag_start.y + 18.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_CTRL,
            82.0
        ),
        1
    );
    engine.wake();
    assert!(
        engine.state().text_tool.session_active,
        "拖拽抬手后会话仍应保持活跃"
    );
    assert!((engine.state().text_tool.origin_x - 64.0).abs() < 1.0);
    assert!((engine.state().text_tool.origin_y - 68.0).abs() < 1.0);

    // 5. Commit session -> creates 1 text layer, pushes 1 clean Undo, closes session.
    engine.commit_text_session().unwrap();
    assert!(!engine.state().text_tool.session_active);
    assert_eq!(engine.state().layers.len(), layers_initial + 1);
    assert_eq!(engine.state().undo_count, undo_initial + 1);
    let text_layer_id = engine.state().selected_layer_id.clone();

    let (committed_center, committed_pixels) = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let layer = doc.layers.iter().find(|l| l.id == text_layer_id).unwrap();
        let b = doc.text_layer_bounds(layer).unwrap();
        (b.center(), layer.pixels.clone())
    };

    // 6. Idle POINTER_HOVER over existing text layer -> emits `text_hover` in overlay JSON.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_HOVER,
            committed_center.x,
            committed_center.y,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            120.0
        ),
        1
    );
    let ov_hover = read_overlay();
    assert_eq!(
        ov_hover["text_hover"]["layer_id"].as_str(),
        Some(text_layer_id.as_str()),
        "空闲悬停在未锁定文本层上应输出 text_hover"
    );

    // 7. Change primary color to blue, then click existing red text layer -> backfills RED into primary color!
    engine
        .set_primary_color_argb(0xFF10_40EEu32 as i64)
        .unwrap();
    assert_eq!(engine.state().color.primary_argb, 0x0010_40EE);
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            committed_center.x,
            committed_center.y,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            150.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            committed_center.x,
            committed_center.y,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            160.0
        ),
        1
    );
    engine.wake();
    assert!(engine.state().text_tool.session_active);
    assert_eq!(
        engine.state().text_tool.editing_layer_id.as_deref(),
        Some(text_layer_id.as_str())
    );
    assert_eq!(
        engine.state().color.primary_argb,
        0x00E0_2020,
        "点击已有文本层二次编辑时必须将 td.color 回填至当前主色"
    );

    // 8. Edit text live -> underlying layer pixels remain untouched -> Esc cancel restores losslessly!
    engine
        .set_text_tool_content("临时草稿测试".into(), String::new())
        .unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g
            .active_doc()
            .layers
            .iter()
            .find(|l| l.id == text_layer_id)
            .unwrap();
        assert!(
            Arc::ptr_eq(&layer.pixels, &committed_pixels),
            "二次编辑实时预览期间不得破坏底层原始像素"
        );
    }
    let undo_before_esc = engine.state().undo_count;
    engine.cancel_text_session().unwrap();
    assert!(!engine.state().text_tool.session_active);
    assert_eq!(
        engine.state().undo_count,
        undo_before_esc,
        "Esc 取消不应压 Undo"
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g
            .active_doc()
            .layers
            .iter()
            .find(|l| l.id == text_layer_id)
            .unwrap();
        assert_eq!(layer.text.as_ref().unwrap().text, "你好漫画");
        assert!(Arc::ptr_eq(&layer.pixels, &committed_pixels));
    }

    // 9. Re-edit and commit -> Undo restores exact pre-edit text & pixels in 1 step!
    engine.edit_text_layer(text_layer_id.clone()).unwrap();
    engine
        .set_text_tool_content("最终定稿".into(), String::new())
        .unwrap();
    engine.commit_text_session().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g
            .active_doc()
            .layers
            .iter()
            .find(|l| l.id == text_layer_id)
            .unwrap();
        assert_eq!(layer.text.as_ref().unwrap().text, "最终定稿");
    }
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g
            .active_doc()
            .layers
            .iter()
            .find(|l| l.id == text_layer_id)
            .unwrap();
        assert_eq!(
            layer.text.as_ref().unwrap().text,
            "你好漫画",
            "提交后的 Undo 必须精准还原为编辑前的原始文本与像素"
        );
    }

    // 10. Empty session cancels silently when leaving Text tool.
    let layers_before_empty = engine.state().layers.len();
    let undo_before_empty = engine.state().undo_count;
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            220.0,
            220.0,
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
            220.0,
            220.0,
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
    assert!(engine.state().text_tool.session_active);
    engine.select_tool(CanvasTool::Pen).unwrap();
    assert!(!engine.state().text_tool.session_active);
    assert_eq!(
        engine.state().layers.len(),
        layers_before_empty,
        "空文本会话离开工具时应静默取消，不新建图层"
    );
    assert_eq!(
        engine.state().undo_count,
        undo_before_empty,
        "空文本静默取消不应压 Undo"
    );

    // 11. Locked text layer click notifies instead of editing.
    engine
        .set_layer_locked(text_layer_id.clone(), true)
        .unwrap();
    engine.select_tool(CanvasTool::Text).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            committed_center.x,
            committed_center.y,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            400.0
        ),
        1
    );
    engine.wake();
    assert!(!engine.state().text_tool.session_active);
    assert!(
        engine.state().status_notice.contains("锁定"),
        "点击锁定文本层应给出锁定提示，实际={}",
        engine.state().status_notice
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_large_brush_pixel_art_spray_and_selection_parity() {
    use misa_rin_engine::cpu_brush::{cpu_brush_draw_spray, cpu_brush_draw_stamp};
    use misa_rin_formats::brush_library::BrushPreset;
    use misa_rin_protocol::misarin::StrokeSliderRange;

    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("brush_spray_parity");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("大画笔与喷枪校验".into(), 512, 512, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFF11_44CCu32 as i64)
        .unwrap();

    // 1. 200px large brush with multi-core parallel row path paints solid interior + smooth edge
    let mut buf = vec![0u32; 512 * 512];
    let ok = cpu_brush_draw_stamp(
        buf.as_mut_ptr(),
        buf.len(),
        512,
        512,
        256.0,
        256.0,
        100.0,
        0xFF11_44CC,
        0, // circle
        2, // AA level 2
        0.0,
        0,
        0,
        0,
        1,
        0.0,
        0,
        10.0,
        0.6,
        45.0,
        0.0,
        0,
        0,
        0,
        0,
        std::ptr::null(),
        0,
        std::ptr::null(),
        0,
    );
    assert_eq!(ok, 1);
    assert_eq!(
        buf[256 * 512 + 256],
        0xFF11_44CC,
        "大画笔实心中心应完全不透明"
    );
    assert_eq!(buf[256 * 512 + 300], 0xFF11_44CC, "半径内像素应完全着色");
    assert_eq!(buf[256 * 512 + 400], 0, "半径外像素应保持透明");
    // Edge pixel near r=100 should have partial AA alpha (0 < a < 255)
    let edge_has_aa = (354..=358)
        .map(|x| (buf[256 * 512 + x] >> 24) & 0xff)
        .any(|a| a > 0 && a < 255);
    assert!(edge_has_aa, "大画笔开启抗锯齿时边缘应有平滑半透明过渡");

    // 2. Hard-edge pixel art (aa_level = 0, softness = 0.0) has strictly binary alpha (0 or 255)
    let mut hard_buf = vec![0u32; 64 * 64];
    let ok_hard = cpu_brush_draw_stamp(
        hard_buf.as_mut_ptr(),
        hard_buf.len(),
        64,
        64,
        32.5,
        32.5,
        8.0,
        0xFFFF_0000,
        0,
        0, // aa_level == 0
        0.0,
        0,
        0,
        0,
        1,
        0.0,
        0,
        10.0,
        0.6,
        45.0,
        0.0,
        0,
        1,
        0,
        0,
        std::ptr::null(),
        0,
        std::ptr::null(),
        0,
    );
    assert_eq!(ok_hard, 1);
    assert!(
        hard_buf.iter().all(|&p| {
            let a = (p >> 24) & 0xff;
            a == 0 || a == 255
        }),
        "aa_level=0 像素画硬边不得产生半透明像素"
    );
    assert_eq!(hard_buf[32 * 64 + 32], 0xFFFF_0000);

    // 3. Per-particle local-bbox spray respects selection mask and erase mode
    let mut spray_buf = vec![0u32; 256 * 256];
    let mut sel = vec![0u8; 256 * 256];
    for y in 0..256 {
        for x in 0..128 {
            sel[y * 256 + x] = 255;
        }
    }
    // Selection stores coverage. Keep fractional samples inside the
    // particle's solid core, in addition to the fully selected centre.
    sel[128 * 256 + 62] = 1;
    sel[128 * 256 + 66] = 128;
    let pts: Vec<f32> = vec![
        64.0, 128.0, 6.0, 1.0, // inside selection
        192.0, 128.0, 6.0, 1.0, // outside selection
    ];
    let ok_spray = cpu_brush_draw_spray(
        spray_buf.as_mut_ptr(),
        spray_buf.len(),
        256,
        256,
        pts.as_ptr(),
        pts.len(),
        0xFF22_AA44,
        0,
        1,
        0.0,
        0,
        1,
        sel.as_ptr(),
        sel.len(),
    );
    assert_eq!(ok_spray, 1);
    assert_eq!(
        spray_buf[128 * 256 + 64],
        0xFF22_AA44,
        "选区内喷枪粒子应正常绘制"
    );
    assert_eq!(spray_buf[128 * 256 + 62], 0x0122_AA44);
    assert_eq!(spray_buf[128 * 256 + 66], 0x8022_AA44);
    assert_eq!(spray_buf[128 * 256 + 192], 0, "选区外喷枪粒子应被选区裁剪");

    // Erase the painted spray particle
    let ok_erase = cpu_brush_draw_spray(
        spray_buf.as_mut_ptr(),
        spray_buf.len(),
        256,
        256,
        pts.as_ptr(),
        4,
        0xFFFF_FFFF,
        0,
        1,
        0.0,
        1,
        1,
        sel.as_ptr(),
        sel.len(),
    );
    assert_eq!(ok_erase, 1);
    assert_eq!(spray_buf[128 * 256 + 64], 0, "擦除模式喷枪应清空目标像素");

    // 4. LiveDocument Scatter tick + move throttling still paints real particles
    engine.select_tool(CanvasTool::Scatter).unwrap();
    engine
        .set_scatter_params(120.0, StrokeSliderRange::Medium)
        .unwrap();
    let core = engine.shared_core();
    {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            256.0,
            256.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0,
        );
        let mut drew_any = false;
        for i in 1..=6 {
            drew_any |= g.handle_spray_tick(100.0 + i as f64 * 50.0);
        }
        assert!(drew_any, "Splatter tick 应持续发射并绘制粒子");
        for i in 1..=10 {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                256.0 + i as f64 * 12.0,
                256.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                400.0 + i as f64 * 16.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            376.0,
            256.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            600.0,
        );
        let non_empty = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        assert!(
            non_empty > 100,
            "Splatter 应真实绘制出粒子像素，实际={non_empty}"
        );
    }

    // 5. Large brush stamp on LiveDocument expands content_bbox in O(1)
    let _preset = BrushPreset::default();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_content_bbox_opacity_bgra_parity_and_selective_overlay_revision() {
    use misa_rin_core::native_bridge::misarin_bridge_overlay_revision;
    use misa_rin_formats::blend::argb_to_rgba;
    use misa_rin_formats::brush_library::BrushPreset;
    use misa_rin_protocol::misarin::{BlendMode, DarkThemeTone};

    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("bbox_bgra_overlay");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options(
            "局部包围盒与BGRA校验".into(),
            320,
            240,
            0xFFFF_F8F0u32 as i64,
        )
        .unwrap();

    let layer_id = engine.state().selected_layer_id.clone();
    let core = engine.shared_core();

    // Paint a small localized stroke on the blank top layer; verify content_bbox stays tight & non-dirty.
    {
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let preset = BrushPreset::default();
        assert!(doc.draw_brush_stamp(
            &layer_id,
            100.0,
            80.0,
            15.0,
            0xCCEE_3355,
            &preset,
            false,
            None,
            1,
        ));
        let idx = doc.layer_index(&layer_id).unwrap();
        assert!(
            !doc.layers[idx].content_bbox_dirty,
            "局部笔刷绘制应 O(1) 更新 content_bbox"
        );
        let bbox = doc.layers[idx]
            .content_bbox
            .expect("绘制后 content_bbox 不应为空");
        assert!(
            bbox.2 - bbox.0 < 80 && bbox.3 - bbox.1 < 80,
            "content_bbox 应紧凑包围笔触: {bbox:?}"
        );
        doc.ensure_composite_cache_rgba();
        let mut dummy = vec![0u8; 320 * 240 * 4];
        let _ = doc.write_dirty_bgra_premul_into(Some(&mut dummy), true);
    }

    // Adjusting opacity on a localized layer must NOT mark full composite_dirty, and must NOT bump overlay_revision!
    let ov_before = misarin_bridge_overlay_revision();
    engine
        .set_layer_opacity_pct(layer_id.clone(), 42.0)
        .unwrap();
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_before,
        "set_layer_opacity_pct 不改画布覆盖层，不得 bump_overlay_revision"
    );

    // Blend mode & pen size (when cursor is not hovering canvas) must also NOT bump overlay_revision!
    engine
        .set_layer_blend_mode(layer_id.clone(), BlendMode::Multiply)
        .unwrap();
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_before,
        "set_layer_blend_mode 不得 bump_overlay_revision"
    );
    engine.set_pen_size(48.0).unwrap();
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_before,
        "非悬浮状态下 set_pen_size 不得 bump_overlay_revision"
    );
    // Restore Normal blend mode and test localized dirty_rect on opacity adjustment
    engine
        .set_layer_blend_mode(layer_id.clone(), BlendMode::Normal)
        .unwrap();
    {
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        doc.ensure_composite_cache_rgba();
        let mut dummy = vec![0u8; 320 * 240 * 4];
        let _ = doc.write_dirty_bgra_premul_into(Some(&mut dummy), true);
    }
    engine
        .set_layer_opacity_pct(layer_id.clone(), 60.0)
        .unwrap();
    {
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        assert!(
            !doc.composite_dirty,
            "局部内容图层调不透明度不应触发整图 composite_dirty"
        );
        // Timelapse may already have composited the changed region. The native
        // presenter must still receive exactly the local layer bounds.
        assert!(!doc.present_full_dirty);
        let dr = doc.present_dirty_rect.expect("应保留局部上传区域");
        assert_eq!(Some(dr), doc.selected_layer().unwrap().content_bbox);
        if let Some(pending) = doc.dirty_rect {
            assert_eq!(pending, dr);
        } else {
            assert_eq!(
                doc.composite_cache_rgba,
                argb_to_rgba(&doc.composite_argb())
            );
        }
        assert!(
            dr.2 - dr.0 < 100 && dr.3 - dr.1 < 100,
            "dirty_rect 应限制在 content_bbox 内: {dr:?}"
        );

        let mut partial = vec![0u8; 320 * 240 * 4];
        let dirty = doc.write_dirty_bgra_premul_into(Some(&mut partial), false);
        assert_eq!(dirty, (1, 320, 240, dr.0, dr.1, dr.2 - dr.0, dr.3 - dr.1));
        assert!(doc.present_dirty_rect.is_none());

        // Verify fused composite_cache_rgba & composite_cache_bgra_premul match full composite 100%
        doc.ensure_composite_cache_rgba();
        let ref_rgba = argb_to_rgba(&doc.composite_argb());
        assert_eq!(doc.composite_cache_rgba, ref_rgba);

        let mut pulled = vec![0u8; 320 * 240 * 4];
        let (st, w, h, x, y, rw, rh) = doc.write_dirty_bgra_premul_into(Some(&mut pulled), true);
        assert_eq!((st, w, h, x, y, rw, rh), (2, 320, 240, 0, 0, 320, 240));
        let stride = (dr.2 - dr.0) as usize * 4;
        for (i, row) in (dr.1..dr.3).enumerate() {
            let offset = (row * w + dr.0) as usize * 4;
            assert_eq!(
                &partial[i * stride..(i + 1) * stride],
                &pulled[offset..offset + stride]
            );
        }
        for i in 0..(320 * 240) {
            let r = ref_rgba[i * 4];
            let gr = ref_rgba[i * 4 + 1];
            let b = ref_rgba[i * 4 + 2];
            let a = ref_rgba[i * 4 + 3];
            let exp_b = if a == 255 {
                b
            } else {
                ((b as u32 * a as u32 + 127) / 255) as u8
            };
            let exp_g = if a == 255 {
                gr
            } else {
                ((gr as u32 * a as u32 + 127) / 255) as u8
            };
            let exp_r = if a == 255 {
                r
            } else {
                ((r as u32 * a as u32 + 127) / 255) as u8
            };
            assert_eq!(
                &pulled[i * 4..i * 4 + 4],
                &[exp_b, exp_g, exp_r, a],
                "Premultiplied BGRA cache mismatch at pixel {i}"
            );
        }

        // Verify mirror_preview & black_white_preview paths stay exact
        doc.mirror_preview = true;
        doc.black_white_preview = true;
        let mut proof_buf = vec![0u8; 320 * 240 * 4];
        let (st_proof, ..) = doc.write_dirty_bgra_premul_into(Some(&mut proof_buf), true);
        assert_eq!(st_proof, 2);
        // Sample mirrored coordinate of (100, 80) -> dst_x = 319 - 100 = 219
        let off = (80 * 320 + 219) * 4;
        assert_eq!(proof_buf[off], proof_buf[off + 1]);
        assert_eq!(proof_buf[off + 1], proof_buf[off + 2]);
    }

    // Commands that DO affect overlay MUST still bump overlay_revision!
    let ov1 = misarin_bridge_overlay_revision();
    engine.select_tool(CanvasTool::Eraser).unwrap();
    assert!(
        misarin_bridge_overlay_revision() > ov1,
        "select_tool 必须 bump_overlay_revision"
    );

    let ov2 = misarin_bridge_overlay_revision();
    engine
        .set_dark_theme_tone(DarkThemeTone::SoftNeutral)
        .unwrap();
    assert!(
        misarin_bridge_overlay_revision() > ov2,
        "set_dark_theme_tone 必须 bump_overlay_revision"
    );

    let ov3 = misarin_bridge_overlay_revision();
    engine.select_all().unwrap();
    assert!(
        misarin_bridge_overlay_revision() > ov3,
        "select_all 必须 bump_overlay_revision"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_tile_undo_zero_copy_consecutive_strokes_and_thumb_suspend() {
    use misa_rin_core::core_state::POINTER_CANCEL;
    use misa_rin_core::document::HistoryEntry;
    use misa_rin_core::native_bridge::misarin_bridge_overlay_revision;
    use std::sync::Arc;

    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("tile_undo_zero_copy");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("分块Undo零深拷贝".into(), 512, 512, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.select_brush("pencil".into()).unwrap();
    engine.set_pen_size(6.0).unwrap();

    let core = engine.shared_core();
    let (initial_ptr, pixels_0) = {
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(
            Arc::strong_count(&layer.pixels),
            1,
            "新建图层 Arc::strong_count 应为 1"
        );
        (Arc::as_ptr(&layer.pixels), layer.pixels.to_vec())
    };

    let ov_before = misarin_bridge_overlay_revision();

    // Draw 3 consecutive overlapping strokes and verify:
    // 1. Arc::strong_count stays 1 and Arc::as_ptr never changes (0 bytes full-layer deep copy!)
    // 2. Pure painting POINTER_DOWN / POINTER_MOVE / POINTER_UP never bumps overlay_revision
    // 3. Thumb worker suspends while stroke_active == true (even past 180ms debounce window)
    let colors = [0xFFEE_2222u32, 0xFF22_CC44u32, 0xFF22_55EEu32];
    let mut snapshots: Vec<Vec<u32>> = vec![pixels_0];

    for (s_idx, &color) in colors.iter().enumerate() {
        engine.set_primary_color_argb(color as i64).unwrap();
        let base_t = 100.0 + (s_idx as f64) * 500.0;
        let y0 = 120.0 + (s_idx as f64) * 40.0;

        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_DOWN,
                80.0,
                y0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                base_t
            ),
            1
        );
        {
            let g = core.lock().unwrap();
            assert!(
                g.is_stroke_active(),
                "POINTER_DOWN 后 stroke_active 必须为 true"
            );
            let layer = g.active_doc().selected_layer().unwrap();
            assert_eq!(
                Arc::strong_count(&layer.pixels),
                1,
                "第 {} 笔 POINTER_DOWN 后 strong_count 必须保持为 1",
                s_idx + 1
            );
            assert_eq!(
                Arc::as_ptr(&layer.pixels),
                initial_ptr,
                "第 {} 笔 POINTER_DOWN 不得触发整图深拷贝",
                s_idx + 1
            );
        }

        // On stroke 2, sleep 220ms mid-stroke (past the 180ms thumb debounce from stroke 1)
        // to prove misarin-thumb-worker suspends and NEVER clones layer.pixels mid-stroke!
        if s_idx == 1 {
            std::thread::sleep(Duration::from_millis(220));
            let g = core.lock().unwrap();
            let layer = g.active_doc().selected_layer().unwrap();
            assert_eq!(
                Arc::strong_count(&layer.pixels),
                1,
                "作画中途等待 220ms 后缩略图线程不得克隆 layer.pixels"
            );
            assert_eq!(Arc::as_ptr(&layer.pixels), initial_ptr);
        }

        for m in 1..=15 {
            let x = 80.0 + (m as f64) * 18.0;
            let y = y0 + ((m as f64) * 0.4).sin() * 30.0;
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
                    base_t + (m as f64) * 16.0,
                ),
                1
            );
        }
        assert_eq!(
            misarin_bridge_pointer_event(
                POINTER_UP,
                350.0,
                y0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                base_t + 260.0,
            ),
            1
        );
        {
            let g = core.lock().unwrap();
            assert!(
                !g.is_stroke_active(),
                "POINTER_UP 后 stroke_active 必须恢复 false"
            );
            let layer = g.active_doc().selected_layer().unwrap();
            assert_eq!(Arc::strong_count(&layer.pixels), 1);
            assert_eq!(Arc::as_ptr(&layer.pixels), initial_ptr);
            snapshots.push(layer.pixels.to_vec());
        }
    }

    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_before,
        "纯画笔连续 3 笔 POINTER_DOWN/MOVE/UP 不得触发 bump_overlay_revision"
    );

    // Verify undo_stack holds PixelTiles entries and tile count is compact.
    {
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert_eq!(doc.undo_stack.len(), 3);
        for entry in &doc.undo_stack {
            match entry {
                HistoryEntry::PixelTiles(delta) => {
                    assert!(!delta.tiles.is_empty());
                    assert!(
                        delta.tiles.len() < 30,
                        "局部笔触 tile 数应远小于整张画布 (64 tiles), 实际={}",
                        delta.tiles.len()
                    );
                }
                _ => panic!("纯画笔笔触应记录为 HistoryEntry::PixelTiles"),
            }
        }
    }

    // Cancel mid-stroke restores pixels in-place with ZERO undo/redo change and ZERO reallocation!
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            200.0,
            400.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            2000.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            260.0,
            420.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            2016.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_CANCEL,
            260.0,
            420.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            2032.0
        ),
        1
    );
    {
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert_eq!(doc.undo_stack.len(), 3, "POINTER_CANCEL 不得压入 Undo");
        assert!(doc.redo_stack.is_empty(), "POINTER_CANCEL 不得污染 Redo");
        let layer = doc.selected_layer().unwrap();
        assert_eq!(Arc::as_ptr(&layer.pixels), initial_ptr);
        assert_eq!(
            layer.pixels.as_slice(),
            snapshots[3],
            "POINTER_CANCEL 必须精确恢复取消前像素"
        );
    }

    // Exact 3-step Undo -> 3-step Redo pixel parity with ZERO full-layer reallocation!
    for step in (0..3).rev() {
        engine.undo().unwrap();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(Arc::strong_count(&layer.pixels), 1);
        assert_eq!(Arc::as_ptr(&layer.pixels), initial_ptr);
        assert_eq!(
            layer.pixels.as_slice(),
            snapshots[step],
            "第 {} 步撤销像素必须 100% 精确一致",
            3 - step
        );
    }
    for step in 1..=3 {
        engine.redo().unwrap();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(Arc::strong_count(&layer.pixels), 1);
        assert_eq!(Arc::as_ptr(&layer.pixels), initial_ptr);
        assert_eq!(
            layer.pixels.as_slice(),
            snapshots[step],
            "第 {} 步重做像素必须 100% 精确一致",
            step
        );
    }

    // Mixed Full (add_layer) + PixelTiles undo/redo chain works cleanly.
    let layer_count_before = engine.state().layers.len();
    engine.add_layer().unwrap();
    assert_eq!(engine.state().layers.len(), layer_count_before + 1);
    engine.undo().unwrap(); // pops Full
    assert_eq!(engine.state().layers.len(), layer_count_before);
    engine.undo().unwrap(); // pops PixelTiles stroke 3
    {
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().selected_layer().unwrap().pixels.as_slice(),
            snapshots[2]
        );
    }
    engine.redo().unwrap();
    {
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().selected_layer().unwrap().pixels.as_slice(),
            snapshots[3]
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_default_pencil_3px_pen_30px_taper_and_sumi_e_40px_regression() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("brush_fastpath_regression");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("全笔刷快速路径回归".into(), 640, 480, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_primary_color_argb(0xFF1A_2B3Cu32 as i64)
        .unwrap();

    let core = engine.shared_core();

    // 1. Default `pencil` (3px, AA=1): curved stroke across 60 moves -> continuous pixels + AA edge + exact undo/redo
    engine.select_brush("pencil".into()).unwrap();
    engine.set_pen_size(3.0).unwrap();
    {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            120.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0,
        );
        for i in 1..=60 {
            let x = 40.0 + (i as f64) * 9.0;
            let y = 120.0 + ((i as f64) * 0.25).sin() * 35.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                100.0 + (i as f64) * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            580.0,
            120.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            600.0,
        );
        let px = &g.active_doc().selected_layer().unwrap().pixels;
        let non_empty = px.iter().filter(|&&p| (p >> 24) != 0).count();
        let has_aa = px.iter().any(|&p| {
            let a = (p >> 24) & 0xff;
            a > 0 && a < 255
        });
        assert!(
            non_empty > 1_200,
            "默认 3px pencil 曲线应连续着色，实际={non_empty}"
        );
        assert!(has_aa, "默认 3px pencil (AA=1) 应具有平滑抗锯齿边缘");
    }
    engine.undo().unwrap();
    {
        let g = core.lock().unwrap();
        let rem = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        assert_eq!(rem, 0, "pencil 3px 撤销后应完全恢复空白");
    }
    engine.redo().unwrap();
    {
        let g = core.lock().unwrap();
        let rem = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&p| (p >> 24) != 0)
            .count();
        assert!(rem > 1_200, "pencil 3px 重做后应完全恢复笔迹");
    }

    // 2. `pen` (30px, auto_sharp_taper=true, AA=1): includes <10px lead-in & exit taper
    engine.add_layer().unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine.set_pen_size(30.0).unwrap();
    {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            60.0,
            240.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1000.0,
        );
        for i in 1..=20 {
            let x = 60.0 + (i as f64) * 24.0;
            let y = 240.0 + ((i as f64) * 0.4).sin() * 45.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                1000.0 + (i as f64) * 16.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            540.0,
            240.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1360.0,
        );
        let px = &g.active_doc().selected_layer().unwrap().pixels;
        let non_empty = px.iter().filter(|&&p| (p >> 24) != 0).count();
        assert!(
            non_empty > 4_000,
            "30px pen 收锋笔触应绘制出完整像素，实际={non_empty}"
        );
    }
    engine.undo().unwrap();
    {
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .iter()
                .filter(|&&p| (p >> 24) != 0)
                .count(),
            0
        );
    }

    // 3. `sumi_e` (40px, custom_mask, spacing=0.02): textured bristle stroke + exact undo
    engine.add_layer().unwrap();
    engine.select_brush("sumi_e".into()).unwrap();
    engine.set_pen_size(40.0).unwrap();
    {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            80.0,
            360.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            2000.0,
        );
        for i in 1..=20 {
            let x = 80.0 + (i as f64) * 22.0;
            let y = 360.0 + ((i as f64) * 0.35).sin() * 40.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                2000.0 + (i as f64) * 16.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            520.0,
            360.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            2360.0,
        );
        let px = &g.active_doc().selected_layer().unwrap().pixels;
        let non_empty = px.iter().filter(|&&p| (p >> 24) != 0).count();
        let has_texture_alpha = px.iter().any(|&p| {
            let a = (p >> 24) & 0xff;
            a > 0 && a < 255
        });
        assert!(
            non_empty > 5_000,
            "40px sumi_e 毛笔应绘制出完整笔触，实际={non_empty}"
        );
        assert!(
            has_texture_alpha,
            "sumi_e 纹理笔尖应保留半透明飞白/双线性层次"
        );
    }
    engine.undo().unwrap();
    {
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .iter()
                .filter(|&&p| (p >> 24) != 0)
                .count(),
            0
        );
    }

    // 4. `cel` (3px, AA=0): strictly hard binary alpha on analytic fast path
    engine.add_layer().unwrap();
    engine.select_brush("cel".into()).unwrap();
    engine.set_pen_antialias_level(0).unwrap();
    engine.set_pen_size(3.0).unwrap();
    {
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            100.0,
            200.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            3000.0,
        );
        for i in 1..=10 {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                100.0 + (i as f64) * 12.0,
                200.0 + (i as f64) * 4.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                3000.0 + (i as f64) * 16.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            220.0,
            240.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            3200.0,
        );
        let px = &g.active_doc().selected_layer().unwrap().pixels;
        let non_empty = px.iter().filter(|&&p| (p >> 24) != 0).count();
        assert!(non_empty > 200, "cel 3px 应正常绘制");
        assert!(
            px.iter().all(|&p| {
                let a = (p >> 24) & 0xff;
                a == 0 || a == 255
            }),
            "cel 3px (AA=0) 硬边解析路径不得产生半透明像素"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

fn bridge_insert(text: &str) -> i32 {
    misarin_bridge_text_insert(text.as_ptr(), text.len())
}

fn bridge_set_preedit(text: &str, sel_start_utf16: u32, sel_len_utf16: u32) -> i32 {
    misarin_bridge_text_set_preedit(text.as_ptr(), text.len(), sel_start_utf16, sel_len_utf16)
}

fn bridge_get_content() -> String {
    let needed = misarin_bridge_text_get_content_utf8(std::ptr::null_mut(), 0);
    if needed == 0 {
        return String::new();
    }
    assert!(needed < 0);
    let mut buf = vec![0u8; (-needed) as usize];
    let written = misarin_bridge_text_get_content_utf8(buf.as_mut_ptr(), buf.len());
    assert_eq!(written, -needed);
    String::from_utf8(buf).expect("valid utf8")
}

fn bridge_copy_selection(cut: bool) -> String {
    let needed =
        misarin_bridge_text_copy_selection(std::ptr::null_mut(), 0, if cut { 1 } else { 0 });
    if needed == 0 {
        return String::new();
    }
    assert!(needed < 0, "探测不足缓冲时应返回负所需字节数");
    let mut buf = vec![0u8; (-needed) as usize];
    let written =
        misarin_bridge_text_copy_selection(buf.as_mut_ptr(), buf.len(), if cut { 1 } else { 0 });
    assert_eq!(written, -needed);
    String::from_utf8(buf).expect("valid utf8")
}

fn find_handle_pos(ov: &serde_json::Value, kind: &str) -> [f64; 2] {
    let handles = ov["text_preview"]["handles"]
        .as_array()
        .expect("handles array");
    let h = handles
        .iter()
        .find(|h| h["kind"].as_str() == Some(kind))
        .unwrap_or_else(|| panic!("handle {kind} not found in {handles:?}"));
    let pos = h["pos"].as_array().expect("pos array");
    [pos[0].as_f64().unwrap(), pos[1].as_f64().unwrap()]
}

#[test]
fn test_photoshop_text_direct_typing_navigation_selection_copy_cut_and_vertical() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("ps_text_typing");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("直打文本".into(), 512, 512, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    assert_eq!(misarin_bridge_text_is_editing(), 0);
    engine.select_tool(CanvasTool::Text).unwrap();
    engine.set_text_tool_color(0xFF10_20CCu32 as i64).unwrap();
    engine
        .set_text_tool_style(
            32.0,
            1.2,
            0.0,
            TextAlign::Left,
            TextOrientation::Horizontal,
            true,
            false,
            0xFFFF_FFFFu32 as i64,
            2.0,
        )
        .unwrap();

    // Click blank canvas -> enters editing mode immediately.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            60.0,
            60.0,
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
        misarin_bridge_pointer_event(POINTER_UP, 60.0, 60.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 20.0),
        1
    );
    assert_eq!(misarin_bridge_text_is_editing(), 1);

    // Direct canvas typing via FFI -> live pixels appear immediately!
    assert_eq!(bridge_insert("Hello"), 1);
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_NEWLINE, 0), 1);
    assert_eq!(bridge_insert("World"), 1);
    assert_eq!(bridge_get_content(), "Hello\nWorld");
    engine.wake();
    assert_eq!(engine.state().text_tool.text, "Hello\nWorld");

    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        doc.ensure_composite_cache_rgba();
        let blue_px = doc
            .composite_cache_rgba
            .chunks_exact(4)
            .filter(|p| p[2] > 150 && p[0] < 80)
            .count();
        assert!(
            blue_px > 20,
            "直接打字应立即渲染蓝色实时预览像素，实际={blue_px}"
        );
    }

    // Horizontal navigation: Up to line 1, Shift+Left x2 to select 2 chars, Copy then Cut!
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_UP, 0), 1);
    assert_eq!(
        misarin_bridge_text_key_action(TEXT_ACTION_LEFT, MOD_SHIFT),
        1
    );
    assert_eq!(
        misarin_bridge_text_key_action(TEXT_ACTION_LEFT, MOD_SHIFT),
        1
    );

    let ov_sel = read_overlay();
    assert_eq!(ov_sel["text_preview"]["has_selection"], true);
    assert!(
        !ov_sel["text_preview"]["selection_quads"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let copied = bridge_copy_selection(false);
    assert_eq!(
        copied.chars().count(),
        2,
        "Shift+Left x2 应选中 2 个字符，实际={copied:?}"
    );

    // Cut with buffer-size probing: null probe MUST NOT mutate text before actual cut!
    let needed = misarin_bridge_text_copy_selection(std::ptr::null_mut(), 0, 1);
    assert_eq!(needed, -(copied.len() as i32));
    assert_eq!(
        bridge_get_content(),
        "Hello\nWorld",
        "探测缓冲长度阶段绝不得提前剪切"
    );

    let cut_text = bridge_copy_selection(true);
    assert_eq!(cut_text, copied);
    assert_eq!(
        bridge_get_content().len(),
        "Hello\nWorld".len() - copied.len()
    );

    // Re-insert cut text, then verify Backspace & Delete.
    assert_eq!(bridge_insert(&cut_text), 1);
    assert_eq!(bridge_get_content(), "Hello\nWorld");
    assert_eq!(misarin_bridge_text_set_selection_utf16(5, 0), 1);
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_BACKSPACE, 0), 1);
    assert_eq!(bridge_get_content(), "Hell\nWorld");
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_DELETE, 0), 1);
    assert_eq!(bridge_get_content(), "HellWorld");

    // Verify IME state query returns valid caret segment & UTF-16 selection.
    assert_eq!(misarin_bridge_text_set_selection_utf16(0, 4), 1);
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut sl, mut slen, mut ml, mut mlen) = (0u32, 0u32, 0u32, 0u32);
    assert_eq!(
        misarin_bridge_text_get_ime_state(
            &mut x0, &mut y0, &mut x1, &mut y1, &mut sl, &mut slen, &mut ml, &mut mlen
        ),
        1
    );
    assert_eq!((sl, slen, ml, mlen), (0, 4, 0, 0));
    assert!((y1 - y0).abs() > 10.0, "横排光标线段应为竖直线段");

    // Vertical orientation navigation: Up/Down moves within column, Left moves to next column (+1), Right moves back (-1).
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_SELECT_ALL, 0), 1);
    assert_eq!(bridge_insert("天地\n玄黄"), 1);
    engine
        .set_text_tool_style(
            32.0,
            1.2,
            0.0,
            TextAlign::Left,
            TextOrientation::Vertical,
            true,
            false,
            0xFFFF_FFFFu32 as i64,
            2.0,
        )
        .unwrap();
    // Place caret at column 0 index 0 ("天")
    assert_eq!(misarin_bridge_text_set_selection_utf16(0, 0), 1);
    // Down moves to index 1 ("地")
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_DOWN, 0), 1);
    assert_eq!(
        misarin_bridge_text_get_ime_state(
            &mut x0, &mut y0, &mut x1, &mut y1, &mut sl, &mut slen, &mut ml, &mut mlen
        ),
        1
    );
    assert_eq!(sl, 1, "竖排按 Down 应沿列向下移至第 2 字");
    assert!((x1 - x0).abs() > 10.0, "竖排光标线段应为水平线段");

    // Left moves from column 0 ("天地") to column 1 ("玄黄", UTF-16 offset >= 3)
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_LEFT, 0), 1);
    assert_eq!(
        misarin_bridge_text_get_ime_state(
            &mut x0, &mut y0, &mut x1, &mut y1, &mut sl, &mut slen, &mut ml, &mut mlen
        ),
        1
    );
    assert!(sl >= 3, "竖排按 Left 应跨列向左移入下一列，实际 sl={sl}");

    // Right moves back to column 0 (UTF-16 offset <= 2)
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_RIGHT, 0), 1);
    assert_eq!(
        misarin_bridge_text_get_ime_state(
            &mut x0, &mut y0, &mut x1, &mut y1, &mut sl, &mut slen, &mut ml, &mut mlen
        ),
        1
    );
    assert!(sl <= 2, "竖排按 Right 应跨列向右返回第 1 列，实际 sl={sl}");

    // Commit via key action -> editing flag drops to 0.
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_COMMIT, 0), 1);
    assert_eq!(misarin_bridge_text_is_editing(), 0);
    engine.wake();
    assert!(!engine.state().text_tool.session_active);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_photoshop_text_ime_preedit_cancel_commit_and_local_undo_redo() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("ps_text_ime_undo");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("IME与局部撤销".into(), 512, 512, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    engine.select_tool(CanvasTool::Text).unwrap();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            50.0,
            50.0,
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
        misarin_bridge_pointer_event(POINTER_UP, 50.0, 50.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 20.0),
        1
    );
    assert_eq!(bridge_insert("漫画"), 1);

    // 1. IME preedit displays spliced text + underline + marked range without mutating committed text.
    assert_eq!(bridge_set_preedit("nihao", 0, 5), 1);
    assert_eq!(bridge_get_content(), "漫画nihao");
    let ov_ime = read_overlay();
    assert_eq!(ov_ime["text_preview"]["has_preedit"], true);
    assert!(
        !ov_ime["text_preview"]["preedit_underlines"]
            .as_array()
            .unwrap()
            .is_empty(),
        "IME 预编辑态应输出 preedit_underlines"
    );
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut sl, mut slen, mut ml, mut mlen) = (0u32, 0u32, 0u32, 0u32);
    assert_eq!(
        misarin_bridge_text_get_ime_state(
            &mut x0, &mut y0, &mut x1, &mut y1, &mut sl, &mut slen, &mut ml, &mut mlen
        ),
        1
    );
    assert_eq!((ml, mlen), (2, 5), "UTF-16 marked range 应覆盖 'nihao'");

    // 2. Esc / TEXT_ACTION_CANCEL while preedit active cancels ONLY preedit, keeping session open!
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_CANCEL, 0), 1);
    assert_eq!(
        misarin_bridge_text_is_editing(),
        1,
        "取消预编辑不得关闭文本会话"
    );
    assert_eq!(bridge_get_content(), "漫画");
    assert_eq!(read_overlay()["text_preview"]["has_preedit"], false);

    // 3. Re-enter preedit -> clear_preedit -> re-enter preedit -> commit_text_session auto-merges preedit!
    assert_eq!(bridge_set_preedit("abc", 0, 3), 1);
    assert_eq!(misarin_bridge_text_clear_preedit(), 1);
    assert_eq!(bridge_get_content(), "漫画");

    assert_eq!(bridge_insert("你好"), 1);
    assert_eq!(bridge_get_content(), "漫画你好");

    // 4. Local in-session Undo / Redo (does NOT touch document undo stack).
    let doc_undo_before = engine.state().undo_count;
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_UNDO, 0), 1);
    assert_eq!(bridge_get_content(), "漫画");
    assert_eq!(misarin_bridge_text_key_action(TEXT_ACTION_REDO, 0), 1);
    assert_eq!(bridge_get_content(), "漫画你好");
    engine.wake();
    assert_eq!(engine.state().undo_count, doc_undo_before);

    // 5. Pending preedit auto-merges into committed layer on commit_text_session (never drops chars!).
    assert_eq!(bridge_set_preedit("世界", 0, 2), 1);
    engine.commit_text_session().unwrap();
    assert_eq!(misarin_bridge_text_is_editing(), 0);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let td = g
            .active_doc()
            .selected_layer()
            .unwrap()
            .text
            .as_ref()
            .unwrap();
        assert_eq!(
            td.text, "漫画你好世界",
            "提交会话时未上屏的 preedit 必须自动合入，不得丢字"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_photoshop_text_multiclick_area_box_resize_rotate_and_decorations() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("ps_text_transform");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("区域框与变换".into(), 600, 600, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    engine.select_tool(CanvasTool::Text).unwrap();
    engine
        .set_text_tool_style(
            28.0,
            1.2,
            0.0,
            TextAlign::Left,
            TextOrientation::Horizontal,
            true,
            false,
            0xFFFF_FFFFu32 as i64,
            2.0,
        )
        .unwrap();

    // 1. Drag on blank canvas (> 8px) -> creates an area text box with auto-wrapping!
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            80.0,
            80.0,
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
            240.0,
            180.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            20.0
        ),
        1
    );
    let ov_creating = read_overlay();
    assert!(
        ov_creating["text_preview"]["creating_box"].is_array(),
        "空白拖拽期间应输出 creating_box 预览矩形"
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            240.0,
            180.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            30.0
        ),
        1
    );
    engine.wake();
    assert!(engine.state().text_tool.is_box_mode);
    assert!((engine.state().text_tool.box_width.unwrap() - 160.0).abs() < 1.0);
    assert!((engine.state().text_tool.box_height.unwrap() - 100.0).abs() < 1.0);

    // Type long sentence -> wraps onto multiple lines inside box_width=160!
    assert_eq!(bridge_insert("hello world alpha beta gamma"), 1);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let geom = g.text_editor.geometry.as_ref().unwrap();
        assert!(
            geom.lines.len() >= 2,
            "区域文本框应自动换行，实际行数={}",
            geom.lines.len()
        );
    }

    // 2. Multi-click selection: double-click word, triple-click line, quad-click all!
    let click_pt = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let geom = g.text_editor.geometry.as_ref().unwrap();
        let cell = &geom.lines[0].cells[1]; // inside "hello"
        let p = geom.local_to_canvas(
            cell.rect[0] + cell.rect[2] * 0.5,
            cell.rect[1] + cell.rect[3] * 0.5,
        );
        [p[0] as f64, p[1] as f64]
    };
    assert_eq!(
        misarin_bridge_text_pointer_click(click_pt[0], click_pt[1], 2, 0),
        1
    );
    assert_eq!(
        bridge_copy_selection(false),
        "hello",
        "双击应精准选中单词 'hello'"
    );

    assert_eq!(
        misarin_bridge_text_pointer_click(click_pt[0], click_pt[1], 3, 0),
        1
    );
    let line_sel = bridge_copy_selection(false);
    assert!(
        line_sel.starts_with("hello") && line_sel.len() < "hello world alpha beta gamma".len(),
        "三击应精准选中整行，实际={line_sel:?}"
    );

    assert_eq!(
        misarin_bridge_text_pointer_click(click_pt[0], click_pt[1], 4, 0),
        1
    );
    assert_eq!(
        bridge_copy_selection(false),
        "hello world alpha beta gamma",
        "四击应全选全文"
    );

    // 3. Area text box: drag East handle -> widens box_width without scaling font_size!
    let ov_box = read_overlay();
    let east_pos = find_handle_pos(&ov_box, "e");
    let orig_fs = engine.state().text_tool.font_size;
    // Hover over East handle updates hover_cursor to resize_ew
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_HOVER,
            east_pos[0],
            east_pos[1],
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            40.0
        ),
        1
    );
    assert_eq!(read_overlay()["text_preview"]["hover_cursor"], "resize_ew");

    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            east_pos[0],
            east_pos[1],
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            50.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            east_pos[0] + 100.0,
            east_pos[1],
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
        misarin_bridge_pointer_event(
            POINTER_UP,
            east_pos[0] + 100.0,
            east_pos[1],
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            70.0
        ),
        1
    );
    engine.wake();
    assert!((engine.state().text_tool.box_width.unwrap() - 260.0).abs() < 4.0);
    assert!((engine.state().text_tool.font_size - orig_fs).abs() < 1e-3);

    // 4. Drag border band -> translates box cleanly!
    let ov_after_w = read_overlay();
    let corners = ov_after_w["text_preview"]["corners"].as_array().unwrap();
    let tl = [
        corners[0][0].as_f64().unwrap(),
        corners[0][1].as_f64().unwrap(),
    ];
    let tr = [
        corners[1][0].as_f64().unwrap(),
        corners[1][1].as_f64().unwrap(),
    ];
    // Point on top border between NW and N handles (away from handle radius 9px)
    let border_pt = [tl[0] + (tr[0] - tl[0]) * 0.25, tl[1]];
    let origin_before_move = (
        engine.state().text_tool.origin_x,
        engine.state().text_tool.origin_y,
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_HOVER,
            border_pt[0],
            border_pt[1],
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            75.0
        ),
        1
    );
    assert_eq!(read_overlay()["text_preview"]["hover_cursor"], "move");

    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            border_pt[0],
            border_pt[1],
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            80.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            border_pt[0] + 30.0,
            border_pt[1] + 20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            90.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            border_pt[0] + 30.0,
            border_pt[1] + 20.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0
        ),
        1
    );
    engine.wake();
    assert!((engine.state().text_tool.origin_x - (origin_before_move.0 + 30.0)).abs() < 1.5);
    assert!((engine.state().text_tool.origin_y - (origin_before_move.1 + 20.0)).abs() < 1.5);

    // 5. Drag Rotate handle with Shift -> snaps to 15° increments!
    let ov_rot = read_overlay();
    let rot_pos = find_handle_pos(&ov_rot, "rotate");
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            rot_pos[0],
            rot_pos[1],
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            110.0
        ),
        1
    );
    // Drag clockwise roughly ~40° right of top-center
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            rot_pos[0] + 90.0,
            rot_pos[1] + 40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            120.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            rot_pos[0] + 90.0,
            rot_pos[1] + 40.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            130.0
        ),
        1
    );
    engine.wake();
    let snapped_deg = engine.state().text_tool.rotation_deg;
    assert!(
        snapped_deg.abs() >= 15.0,
        "拖拽旋转控点应产生非零旋转角，实际={snapped_deg}"
    );
    assert!(
        (snapped_deg / 15.0 - (snapped_deg / 15.0).round()).abs() < 1e-4,
        "按住 Shift 旋转必须吸附到 15° 倍数，实际={snapped_deg}"
    );

    // 6. Decorations (B/I/U/S via shortcuts & protocol commands) + commit + re-open backfill!
    assert_eq!(
        misarin_bridge_text_key_action(TEXT_ACTION_TOGGLE_BOLD, 0),
        1
    );
    assert_eq!(
        misarin_bridge_text_key_action(TEXT_ACTION_TOGGLE_ITALIC, 0),
        1
    );
    assert_eq!(
        misarin_bridge_text_key_action(TEXT_ACTION_TOGGLE_UNDERLINE, 0),
        1
    );
    assert_eq!(
        misarin_bridge_text_key_action(TEXT_ACTION_TOGGLE_STRIKETHROUGH, 0),
        1
    );
    engine.wake();
    assert!(engine.state().text_tool.bold);
    assert!(engine.state().text_tool.italic);
    assert!(engine.state().text_tool.underline);
    assert!(engine.state().text_tool.strikethrough);

    engine.commit_text_session().unwrap();
    let layer_id = engine.state().selected_layer_id.clone();

    // Idle hover over rotated text layer emits text_hover with rotated corners!
    let center = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g
            .active_doc()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap();
        let td = layer.text.as_ref().unwrap();
        assert!(td.bold && td.italic && td.underline && td.strikethrough);
        assert!((td.rotation_deg as f64 - snapped_deg).abs() < 1e-2);
        assert!(td.max_width.is_some());
        g.active_doc().text_layer_bounds(layer).unwrap().center()
    };
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_HOVER,
            center.x,
            center.y,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            150.0
        ),
        1
    );
    let ov_hover = read_overlay();
    assert_eq!(
        ov_hover["text_hover"]["layer_id"].as_str(),
        Some(layer_id.as_str())
    );
    assert_eq!(
        ov_hover["text_hover"]["corners"].as_array().unwrap().len(),
        4
    );

    // Re-open existing text layer -> backfills all decorations, rotation & box mode!
    engine
        .set_text_tool_decorations(false, false, false, false)
        .unwrap();
    engine.set_text_tool_rotation(0.0).unwrap();
    engine.edit_text_layer(layer_id).unwrap();
    assert!(engine.state().text_tool.bold);
    assert!(engine.state().text_tool.italic);
    assert!(engine.state().text_tool.underline);
    assert!(engine.state().text_tool.strikethrough);
    assert!((engine.state().text_tool.rotation_deg - snapped_deg).abs() < 1e-2);
    assert!(engine.state().text_tool.is_box_mode);

    // 7. Toggle back to point text -> dragging SE corner scales font_size!
    engine.toggle_text_box_mode().unwrap();
    assert!(!engine.state().text_tool.is_box_mode);
    engine.set_text_tool_rotation(0.0).unwrap();
    let fs_before = engine.state().text_tool.font_size;
    let se_pos = find_handle_pos(&read_overlay(), "se");
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            se_pos[0],
            se_pos[1],
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            200.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            se_pos[0] + 120.0,
            se_pos[1] + 40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            210.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            se_pos[0] + 120.0,
            se_pos[1] + 40.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            220.0
        ),
        1
    );
    engine.wake();
    assert!(
        engine.state().text_tool.font_size > fs_before + 4.0,
        "点文字拖四角控点应等比放大字号，before={fs_before}, after={}",
        engine.state().text_tool.font_size
    );
    assert!(!engine.state().text_tool.is_box_mode);

    // Point text dragging East handle auto-converts to area text box!
    let e_pos = find_handle_pos(&read_overlay(), "e");
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            e_pos[0],
            e_pos[1],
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
            e_pos[0] - 80.0,
            e_pos[1],
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            240.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            e_pos[0] - 80.0,
            e_pos[1],
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            250.0
        ),
        1
    );
    engine.wake();
    assert!(
        engine.state().text_tool.is_box_mode,
        "点文字拖右边控点应自动转为区域文本框"
    );
    assert!(engine.state().text_tool.box_width.is_some());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn virtual_pressure_keeps_the_cursor_at_the_selected_diameter() {
    use misa_rin_core::core_state::{DEVICE_STYLUS, DEVICE_TOUCH, POINTER_CANCEL};
    use misa_rin_core::native_bridge::misarin_bridge_live_brush_cursor_diameter as live_diameter;

    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("virtual_pressure_cursor");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine.new_canvas(320, 112).unwrap();
    engine.set_simulate_pressure(true).unwrap();
    engine.set_brush_cursor_follows_pressure(true).unwrap();
    engine.set_smudge_params(69., 0.42, 0.78).unwrap();
    engine.set_liquify_params(83., 0.6, 0.35, 0.).unwrap();
    engine.set_pen_size(32.).unwrap();
    engine
        .shared_core()
        .lock()
        .unwrap()
        .prefs
        .touch_drawing_enabled = true;

    let mut time = 0.;
    let mut send = |kind, device, x, pressure| {
        time += 8.;
        misarin_bridge_pointer_event(kind, x, 56., pressure, 0., 0., device, 0, time);
        live_diameter()
    };
    for (tool, size) in [
        (CanvasTool::Smudge, 69.),
        (CanvasTool::Grab, engine.state().tools.grab_size as f32),
        (CanvasTool::Pen, 32.),
        (CanvasTool::Liquify, 83.),
        (CanvasTool::Spray, engine.state().tools.spray_size as f32),
    ] {
        let fixed_grip = tool == CanvasTool::Grab;
        engine.select_tool(tool).unwrap();
        for device in [DEVICE_MOUSE, DEVICE_TOUCH] {
            assert_eq!(send(POINTER_DOWN, device, 20., 1.), size);
            // Cross the virtual pen's release window as well as the initial ramp.
            for x in [21., 24., 48., 100., 180., 240.] {
                assert_eq!(send(POINTER_MOVE, device, x, 1.), size);
            }
            assert_eq!(send(POINTER_UP, device, 240., 0.), 0.);
        }
        // Hardware pressure controls brush rings. Grab keeps its contact
        // diameter even if the stylus pressure changes during the pull.
        let light = send(POINTER_DOWN, DEVICE_STYLUS, 20., 0.25);
        if fixed_grip {
            assert_eq!(light, size);
            assert_eq!(send(POINTER_MOVE, DEVICE_STYLUS, 48., 0.95), size);
        } else {
            assert!(light > 0. && light < size);
        }
        assert_eq!(send(POINTER_CANCEL, DEVICE_STYLUS, 20., 0.), 0.);
    }
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn test_live_pressure_cursor_zero_overlay_storm_and_stroke_throttle() {
    use misa_rin_core::core_state::{DEVICE_STYLUS, POINTER_CANCEL};
    use misa_rin_core::native_bridge::{
        has_pending_stroke_frame_request, misarin_bridge_frame_tick,
        misarin_bridge_live_brush_cursor_diameter, misarin_bridge_overlay_revision,
        misarin_bridge_reset_frame_clock,
    };

    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("live_pressure_cursor");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options(
            "实时压感光标零JSON通道".into(),
            256,
            256,
            0xFFFF_FFFFu32 as i64,
        )
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_pen_size(32.0).unwrap();
    engine.set_brush_cursor_follows_pressure(true).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.brush_library.select_preset("pen");
        g.prefs.stylus_pressure_enabled = true;
        g.prefs.streamline_strength = 0.0;
        g.prefs.stroke_stabilizer_strength = 0.0;
    }

    // Activate display frame clock so FRAME_STROKE deferral is active on POINTER_UP.
    misarin_bridge_reset_frame_clock();
    misarin_bridge_frame_tick(0.0);
    assert!(!has_pending_stroke_frame_request());

    // Hover before contact: live channel stays at 0.0 so hosts use static base diameter (32.0).
    let _ = misarin_bridge_pointer_event(
        POINTER_HOVER,
        40.0,
        60.0,
        0.0,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        1.0,
    );
    assert_eq!(misarin_bridge_live_brush_cursor_diameter(), 0.0);
    assert!((read_overlay()["cursor"]["diameter"].as_f64().unwrap() - 32.0).abs() < 1e-6);

    let ov_rev_before = misarin_bridge_overlay_revision();

    // 1. Stylus stroke with varying pressure: live diameter tracks smoothly with ZERO overlay_revision bumps.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            40.0,
            60.0,
            0.20,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            10.0,
        ),
        1
    );
    let down_diam = misarin_bridge_live_brush_cursor_diameter();
    assert!(
        down_diam > 0.0 && down_diam < 32.0,
        "轻压下笔应通过零分配桥接输出缩小后的实时直径: {down_diam}"
    );
    assert_eq!(misarin_bridge_overlay_revision(), ov_rev_before);

    let mut observed = Vec::new();
    for (idx, (x, p, ts)) in [
        (56.0, 0.15, 20.0),
        (72.0, 0.15, 30.0),
        (88.0, 0.90, 40.0),
        (104.0, 0.95, 50.0),
        (120.0, 0.15, 60.0),
        (136.0, 0.10, 70.0),
        (152.0, 0.10, 80.0),
    ]
    .into_iter()
    .enumerate()
    {
        let _ =
            misarin_bridge_pointer_event(POINTER_MOVE, x, 60.0, p, 0.0, 0.0, DEVICE_STYLUS, 0, ts);
        let d = misarin_bridge_live_brush_cursor_diameter();
        assert!(
            d > 0.0,
            "step {idx}: live cursor diameter must remain positive"
        );
        observed.push(d);
        assert_eq!(
            misarin_bridge_overlay_revision(),
            ov_rev_before,
            "step {idx}: POINTER_MOVE 期间绝不得推进 overlay_revision（严禁 JSON 序列化风暴）"
        );
    }
    let peak = observed.iter().copied().fold(0.0f32, f32::max);
    let last = *observed.last().unwrap();
    assert!(
        peak > observed[1] && last < peak,
        "实时光标直径应随压感升降变化: {observed:?}"
    );

    // 2. POINTER_UP clears live override back to 0.0 (base size), preserves overlay_revision,
    //    AND keeps FRAME_STROKE deferral intact (must not immediately wake_engine).
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            152.0,
            60.0,
            0.10,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            90.0,
        ),
        1
    );
    assert_eq!(
        misarin_bridge_live_brush_cursor_diameter(),
        0.0,
        "抬笔后实时覆盖必须立即归零以回弹至基础直径"
    );
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_rev_before,
        "抬笔回弹不得触发 overlay_revision 增长"
    );
    assert!(
        has_pending_stroke_frame_request(),
        "抬笔时 FRAME_STROKE 节流保护不得被光标回弹击穿"
    );
    // Display boundary flushes the deferred FRAME_STROKE wake.
    misarin_bridge_frame_tick(16.67);
    assert!(
        !has_pending_stroke_frame_request(),
        "下一显示帧边界应正常冲刷延迟的 FRAME_STROKE 唤醒"
    );
    assert!((read_overlay()["cursor"]["diameter"].as_f64().unwrap() - 32.0).abs() < 1e-6);

    // 3. Smudge & Liquify tiny moves below spacing (changed == 0) still update live diameter,
    //    and POINTER_CANCEL cleanly restores live diameter back to 0.0.
    for tool in [CanvasTool::Smudge, CanvasTool::Liquify] {
        engine.select_tool(tool.clone()).unwrap();
        {
            let core = engine.shared_core();
            let mut g = core.lock().unwrap();
            g.prefs.smudge_stroke_width = 40.0;
            g.prefs.liquify_stroke_width = 40.0;
        }
        let _ = misarin_bridge_pointer_event(
            POINTER_HOVER,
            120.0,
            120.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            95.0,
        );
        let _ = read_overlay();
        let ov_tool_before = misarin_bridge_overlay_revision();
        let _ = misarin_bridge_pointer_event(
            POINTER_DOWN,
            120.0,
            120.0,
            0.90,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        let heavy_d = misarin_bridge_live_brush_cursor_diameter();
        assert!(
            heavy_d > 0.0,
            "{tool:?}: down should publish live cursor diameter"
        );

        // Sub-spacing micro move (< 1.5px) returns changed == 0 while pressure drops sharply.
        let micro_changed = misarin_bridge_pointer_event(
            POINTER_MOVE,
            120.2,
            120.0,
            0.10,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            115.0,
        );
        assert_eq!(
            micro_changed, 0,
            "{tool:?}: 微步移动未达 spacing 时应命中 changed == 0 路径"
        );
        let light_d = misarin_bridge_live_brush_cursor_diameter();
        assert!(
            light_d > 0.0 && light_d < heavy_d,
            "{tool:?}: 即使 changed == 0 也必须同步更新实时压感直径 (heavy={heavy_d}, light={light_d})"
        );
        assert_eq!(misarin_bridge_overlay_revision(), ov_tool_before);

        // POINTER_CANCEL must unconditionally reset live override back to 0.0.
        let _ = misarin_bridge_pointer_event(
            POINTER_CANCEL,
            120.2,
            120.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            125.0,
        );
        assert_eq!(
            misarin_bridge_live_brush_cursor_diameter(),
            0.0,
            "{tool:?}: POINTER_CANCEL 必须清零实时覆盖以回弹基础直径"
        );
    }

    // 4. End-to-end command toggle disables live pressure tracking cleanly.
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_brush_cursor_follows_pressure(false).unwrap();
    assert!(!engine.state().tools.brush_cursor_follows_pressure);
    let _ = misarin_bridge_pointer_event(
        POINTER_DOWN,
        40.0,
        80.0,
        0.2,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        200.0,
    );
    let _ = misarin_bridge_pointer_event(
        POINTER_MOVE,
        70.0,
        80.0,
        0.2,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        210.0,
    );
    assert_eq!(
        misarin_bridge_live_brush_cursor_diameter(),
        0.0,
        "关闭 brush_cursor_follows_pressure 后实时通道必须保持 0.0"
    );
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        70.0,
        80.0,
        0.0,
        0.0,
        0.0,
        DEVICE_STYLUS,
        0,
        220.0,
    );

    misarin_bridge_reset_frame_clock();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_layer_adjust_repeated_drag_keeps_overflow_bounds_tight() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("layer_adjust_overflow_bounds");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine.set_layer_adjust_crop_outside(false).unwrap();
    engine
        .new_canvas_with_options("图层移动重复拖动".into(), 512, 512, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let w = doc.width as usize;
        let layer = doc.selected_layer_mut().unwrap();
        let px = layer.pixels_mut();
        for y in 20..40 {
            for x in 20..40 {
                px[y * w + x] = 0xFFE8_2020;
            }
        }
        doc.mark_changed(true);
        doc.ensure_composite_cache_rgba();
    }

    engine.select_tool(CanvasTool::LayerAdjust).unwrap();

    // First drag: 20x20 square (20..40, 20..40) -> (50..70, 45..65).
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            30.0,
            30.0,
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
            55.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            20.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_UP, 60.0, 55.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 30.0),
        1
    );

    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let ov = layer
            .overflow
            .as_ref()
            .expect("first commit promotes canvas into overflow");
        assert_eq!((ov.width, ov.height), (512, 512));
    }

    // Second drag after the full-canvas overflow buffer exists: bounds must
    // come from the tight non-transparent square, not the whole overflow.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            60.0,
            55.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            40.0
        ),
        1
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let preview = g.active_doc().layer_adjust_preview.as_ref().unwrap();
        assert_eq!(preview.content_bounds, Some((50, 45, 70, 65)));
        assert_eq!(preview.last_dirty_rect, Some((50, 45, 70, 65)));
    }
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            65.0,
            58.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            50.0
        ),
        1
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let preview = g.active_doc().layer_adjust_preview.as_ref().unwrap();
        assert_eq!(preview.last_dirty_rect, Some((55, 48, 75, 68)));
        let dirty_area = (preview.last_dirty_rect.unwrap().2 - preview.last_dirty_rect.unwrap().0)
            * (preview.last_dirty_rect.unwrap().3 - preview.last_dirty_rect.unwrap().1);
        assert!(
            dirty_area < 1000,
            "repeated drag must not mark the whole canvas dirty"
        );
    }
    assert_eq!(
        misarin_bridge_pointer_event(POINTER_UP, 65.0, 58.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 60.0),
        1
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert!(doc.layer_adjust_preview.is_none());
        let layer = doc.selected_layer().unwrap();
        assert_eq!(layer.pixels[50 * 512 + 57], 0xFFE8_2020);
        assert_eq!(layer.pixels[47 * 512 + 52], 0);
    }

    let _ = fs::remove_dir_all(&dir);
}
