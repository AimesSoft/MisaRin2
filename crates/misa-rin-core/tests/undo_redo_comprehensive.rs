//! Comprehensive regression tests for the root-cause Undo/Redo architecture:
//! - Dual-track lightweight deltas (`LayerMeta`, `Selection`, `Perspective`, `PixelTiles`) + `Full` snapshots
//! - Continuous drag transactions (`preview_*` / `commit_*`) and auto-flush safety
//! - Save-point revision tracking & automatic `dirty` reset across undo/redo/branching
//! - Filter preview & Free Transform lossless backup (`pixels` + `overflow` + `text` + `text_box_size`),
//!   identity free-transform no-op cancellation, and undo-cancels-preview without polluting `redo_stack`
//! - Local in-session text undo/redo (font, color, stroke, style, rotation, preview+commit drag coalescing,
//!   `can_undo`/`can_redo`/`has_preedit` alignment) without destroying the text draft or canvas history
//! - Cancelled gesture rollback without polluting `redo_stack` + empty-op guards (Smudge click, text handle click)
//! - Canvas dimension undo/redo syncing `export_options.width/height` & `view_auto_fitted`
//! - Immediate `set_history_limit` trimming, non-zero monotonic `pixel_gen` after `restore_snapshot`,
//!   defensive `apply_tile_delta`, and `merge_layer_down`/`clear_layer`/`fill_layer` metadata cleanup.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_MOUSE, GESTURE_THREE_FINGER_TAP_REDO, GESTURE_TWO_FINGER_TAP_UNDO, POINTER_CANCEL,
        POINTER_DOWN, POINTER_MOVE, POINTER_UP,
    },
    document::{HistoryEntry, LayerOverflowBuffer, LiveDocument, PixelTileDelta},
    native_bridge::{
        misarin_bridge_gesture_at, misarin_bridge_pointer_event, misarin_bridge_text_clear_preedit,
        misarin_bridge_text_insert, misarin_bridge_text_set_preedit,
    },
};
use misa_rin_protocol::misarin::{
    BlendMode, CanvasAnchor, CanvasCommands, CanvasTool, DialogKind, Engine, FilterKind,
    PerspectiveMode, ResampleMode, SystemCommands, TextAlign, TextOrientation, WorkspaceCommands,
};

static UNDO_TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-undo-test-{tag}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn test_layer_meta_undo_redo_and_opacity_preview_commit_transaction() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("layer_meta");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("图层属性撤销".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    let layer_id = engine.state().selected_layer_id.clone();
    let initial_name = engine
        .state()
        .layers
        .iter()
        .find(|l| l.id == layer_id)
        .unwrap()
        .name
        .clone();

    // Capture Arc pointer to ensure metadata edits & undo/redo never clone pixel buffers.
    let initial_px_ptr = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        Arc::as_ptr(&g.active_doc().selected_layer().unwrap().pixels)
    };

    // 1. Visibility
    engine
        .set_layer_visibility(layer_id.clone(), false)
        .unwrap();
    // Duplicate no-op call must NOT push an empty undo entry.
    engine
        .set_layer_visibility(layer_id.clone(), false)
        .unwrap();
    assert_eq!(engine.state().undo_count, 1);

    // 2. Continuous opacity preview (100 drag steps) + single commit -> ONLY 1 undo entry!
    for i in 1..=100 {
        let pct = 100.0 - (i as f64) * 0.5;
        engine
            .preview_layer_opacity_pct(layer_id.clone(), pct)
            .unwrap();
    }
    assert_eq!(
        engine.state().undo_count,
        1,
        "连续 preview_layer_opacity_pct 拖动期间不得压栈"
    );
    assert!(
        (engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .opacity
            - 0.5)
            .abs()
            < 1e-4
    );
    engine
        .commit_layer_opacity_pct(layer_id.clone(), 40.0)
        .unwrap();
    assert_eq!(
        engine.state().undo_count,
        2,
        "松手 commit_layer_opacity_pct 应合并为单条 LayerMeta 历史"
    );

    // Preview then commit back to start (40%) -> no net change, must NOT push empty undo!
    engine
        .preview_layer_opacity_pct(layer_id.clone(), 80.0)
        .unwrap();
    engine
        .commit_layer_opacity_pct(layer_id.clone(), 40.0)
        .unwrap();
    assert_eq!(
        engine.state().undo_count,
        2,
        "拖回起点后 commit 不得压空记录"
    );

    // 3. Blend mode
    engine
        .set_layer_blend_mode(layer_id.clone(), BlendMode::Multiply)
        .unwrap();
    engine
        .set_layer_blend_mode(layer_id.clone(), BlendMode::Multiply)
        .unwrap();
    assert_eq!(engine.state().undo_count, 3);

    // 4. Clipping mask
    engine
        .set_layer_clipping_mask(layer_id.clone(), true)
        .unwrap();
    engine
        .set_layer_clipping_mask(layer_id.clone(), true)
        .unwrap();
    assert_eq!(engine.state().undo_count, 4);

    // 5. Rename
    engine
        .rename_layer(layer_id.clone(), "线稿层".into())
        .unwrap();
    engine
        .rename_layer(layer_id.clone(), "线稿层".into())
        .unwrap();
    assert_eq!(engine.state().undo_count, 5);

    // 6. Lock
    engine.set_layer_locked(layer_id.clone(), true).unwrap();
    engine.set_layer_locked(layer_id.clone(), true).unwrap();
    assert_eq!(engine.state().undo_count, 6);

    // Verify all 6 entries are lightweight HistoryEntry::LayerMeta!
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert_eq!(doc.undo_stack.len(), 6);
        for entry in &doc.undo_stack {
            assert!(
                matches!(entry, HistoryEntry::LayerMeta(_)),
                "图层元数据改动必须记录为轻量级 HistoryEntry::LayerMeta"
            );
        }
    }

    // Undo all 6 steps and verify exact restoration at each step.
    engine.undo().unwrap(); // lock -> false
    assert!(
        !engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .locked
    );

    engine.undo().unwrap(); // name -> initial_name
    assert_eq!(
        engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .name,
        initial_name
    );

    engine.undo().unwrap(); // clipping_mask -> false
    assert!(
        !engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .clipping_mask
    );

    engine.undo().unwrap(); // blend_mode -> Normal
    assert_eq!(
        engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .blend_mode,
        BlendMode::Normal
    );

    engine.undo().unwrap(); // opacity -> 1.0 (from 0.4 in a single step!)
    assert!(
        (engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .opacity
            - 1.0)
            .abs()
            < 1e-6
    );

    engine.undo().unwrap(); // visible -> true
    assert!(
        engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == layer_id)
            .unwrap()
            .visible
    );
    assert_eq!(engine.state().undo_count, 0);
    assert_eq!(engine.state().redo_count, 6);

    // Redo all 6 steps and verify full restoration!
    for _ in 0..6 {
        engine.redo().unwrap();
    }
    let layer = engine
        .state()
        .layers
        .iter()
        .find(|l| l.id == layer_id)
        .unwrap();
    assert!(!layer.visible);
    assert!((layer.opacity - 0.4).abs() < 1e-6);
    assert_eq!(layer.blend_mode, BlendMode::Multiply);
    assert!(layer.clipping_mask);
    assert_eq!(layer.name, "线稿层");
    assert!(layer.locked);

    // Pixel Arc pointer must remain completely untouched (zero pixel cloning!).
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(
            Arc::as_ptr(&g.active_doc().selected_layer().unwrap().pixels),
            initial_px_ptr,
            "图层元数据修改与撤销/恢复不得复制像素 Arc"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_selection_select_all_deselect_invert_undo_redo() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("selection_undo");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("选区撤销".into(), 32, 32, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Deselect when no selection -> no-op, must NOT push undo.
    engine.deselect().unwrap();
    assert_eq!(engine.state().undo_count, 0);

    // Select all -> 1 SelectionDelta
    engine.select_all().unwrap();
    assert!(engine.state().selection.has_selection);
    assert_eq!(engine.state().selection.bounds_w, 32);
    assert_eq!(engine.state().selection.bounds_h, 32);
    assert_eq!(engine.state().undo_count, 1);

    // Duplicate select_all -> no-op
    engine.select_all().unwrap();
    assert_eq!(engine.state().undo_count, 1);

    // Invert selection (full -> empty) -> 2 SelectionDelta
    engine.invert_selection().unwrap();
    assert!(!engine.state().selection.has_selection);
    assert_eq!(engine.state().undo_count, 2);

    // Invert again (empty -> full) -> 3
    engine.invert_selection().unwrap();
    assert!(engine.state().selection.has_selection);
    assert_eq!(engine.state().undo_count, 3);

    // Deselect -> 4
    engine.deselect().unwrap();
    assert!(!engine.state().selection.has_selection);
    assert_eq!(engine.state().undo_count, 4);

    // Undo step by step
    engine.undo().unwrap();
    assert!(engine.state().selection.has_selection);
    engine.undo().unwrap();
    assert!(!engine.state().selection.has_selection);
    engine.undo().unwrap();
    assert!(engine.state().selection.has_selection);
    engine.undo().unwrap();
    assert!(!engine.state().selection.has_selection);

    // Redo back to selected
    engine.redo().unwrap();
    assert!(engine.state().selection.has_selection);
    assert_eq!(engine.state().selection.bounds_w, 32);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_perspective_commands_and_canvas_handle_drag_undo_redo() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("perspective_undo");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("透视撤销".into(), 400, 400, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // 1. Set mode -> TwoPoint
    engine
        .set_perspective_mode(PerspectiveMode::TwoPoint)
        .unwrap();
    assert_eq!(engine.state().perspective.mode, PerspectiveMode::TwoPoint);
    assert_eq!(engine.state().undo_count, 1);

    // 2. Continuous preview_perspective_horizon + commit_perspective_horizon -> 1 undo step
    for step in 1..=25 {
        engine
            .preview_perspective_horizon(0.5 - (step as f64) * 0.01)
            .unwrap();
    }
    assert_eq!(engine.state().undo_count, 1);
    engine.commit_perspective_horizon(0.25).unwrap();
    assert_eq!(engine.state().undo_count, 2);
    assert!((engine.state().perspective.horizon_y - 0.25).abs() < 1e-4);

    // 3. Canvas VP1 handle drag -> 1 undo step on pointer up
    let vp1_before = (
        engine.state().perspective.vp1_x,
        engine.state().perspective.vp1_y,
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            vp1_before.0,
            vp1_before.1,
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
            vp1_before.0 + 40.0,
            vp1_before.1 - 20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            26.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            vp1_before.0 + 40.0,
            vp1_before.1 - 20.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            42.0
        ),
        1
    );
    engine.wake();
    assert_eq!(engine.state().undo_count, 3);
    assert!((engine.state().perspective.vp1_x - (vp1_before.0 + 40.0)).abs() < 1e-3);

    // 4. Cancelled VP1 handle drag restores VP1 and does NOT push undo or pollute redo.
    let vp1_after_drag = (
        engine.state().perspective.vp1_x,
        engine.state().perspective.vp1_y,
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            vp1_after_drag.0,
            vp1_after_drag.1,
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
            POINTER_MOVE,
            vp1_after_drag.0 + 50.0,
            vp1_after_drag.1,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            76.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_CANCEL,
            vp1_after_drag.0 + 50.0,
            vp1_after_drag.1,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            92.0
        ),
        1
    );
    engine.wake();
    assert_eq!(engine.state().undo_count, 3);
    assert_eq!(engine.state().redo_count, 0);
    assert!((engine.state().perspective.vp1_x - vp1_after_drag.0).abs() < 1e-3);

    // 5. Reset perspective -> 4
    engine.reset_perspective().unwrap();
    assert_eq!(engine.state().undo_count, 4);

    // Undo all 4 steps and verify exact restoration.
    engine.undo().unwrap(); // undo reset
    assert!((engine.state().perspective.vp1_x - vp1_after_drag.0).abs() < 1e-3);
    engine.undo().unwrap(); // undo VP1 drag
    assert!((engine.state().perspective.vp1_x - vp1_before.0).abs() < 1e-3);
    engine.undo().unwrap(); // undo horizon commit
    assert!((engine.state().perspective.horizon_y - 0.5).abs() < 1e-4);
    engine.undo().unwrap(); // undo mode change
    assert_eq!(engine.state().perspective.mode, PerspectiveMode::Off);
    assert!(!engine.state().perspective.visible);

    // Redo back to TwoPoint + horizon 0.25
    engine.redo().unwrap();
    engine.redo().unwrap();
    assert_eq!(engine.state().perspective.mode, PerspectiveMode::TwoPoint);
    assert!((engine.state().perspective.horizon_y - 0.25).abs() < 1e-4);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_save_point_dirty_auto_reset_across_undo_redo_and_branching() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("dirty_rev");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("脏状态测试".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    let active_tab_dirty = |e: &MisaRinEngine| -> bool {
        let id = &e.state().active_tab_id;
        e.state().tabs.iter().find(|t| &t.id == id).unwrap().dirty
    };

    assert!(
        !active_tab_dirty(&engine),
        "新建画布初始应为未修改 (dirty=false)"
    );

    let layer_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(layer_id.clone(), "步骤 1".into())
        .unwrap();
    assert!(active_tab_dirty(&engine));

    // Undo back to initial clean state -> dirty auto-resets to false!
    engine.undo().unwrap();
    assert!(
        !active_tab_dirty(&engine),
        "撤销回初始干净状态时 dirty 必须自动复位为 false"
    );

    // Redo -> dirty becomes true again!
    engine.redo().unwrap();
    assert!(active_tab_dirty(&engine));

    // Save at step 1 -> dirty becomes false at revision 1!
    let save_path = dir.join("saved.rin");
    engine
        .save_project_as(save_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(!active_tab_dirty(&engine));

    // Edit step 2 -> dirty = true
    engine
        .rename_layer(layer_id.clone(), "步骤 2".into())
        .unwrap();
    assert!(active_tab_dirty(&engine));

    // Undo back to saved step 1 -> dirty = false!
    engine.undo().unwrap();
    assert!(
        !active_tab_dirty(&engine),
        "撤销回保存点时 dirty 必须自动复位为 false"
    );

    // Undo past saved step 1 to step 0 -> dirty = true (differs from saved step 1)!
    engine.undo().unwrap();
    assert!(active_tab_dirty(&engine), "撤销越过保存点后应为 dirty=true");

    // Redo back to saved step 1 -> dirty = false!
    engine.redo().unwrap();
    assert!(!active_tab_dirty(&engine));

    // Undo to step 0 then branch with a new edit -> must get a fresh revision != saved step 1, so dirty = true!
    engine.undo().unwrap();
    engine
        .rename_layer(layer_id.clone(), "分支步骤".into())
        .unwrap();
    assert!(
        active_tab_dirty(&engine),
        "从保存点前分支产生的新历史 revision 不得与旧保存点碰撞"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_filter_and_free_transform_undo_overflow_preservation_and_identity_cancel() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("filter_ft_undo");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("滤镜变换撤销".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    let layer_id = engine.state().selected_layer_id.clone();

    // Seed a red patch and a non-destructive overflow buffer on the active layer.
    let overflow_marker = LayerOverflowBuffer {
        origin_x: -10,
        origin_y: -8,
        width: 8,
        height: 8,
        pixels: Arc::new(vec![0xFF11_2233u32; 64]),
    };
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        doc.push_undo(50);
        let layer = doc.selected_layer_mut().unwrap();
        for y in 10..30 {
            for x in 10..30 {
                layer.pixels_mut()[y * 64 + x] = 0xFFFF_2020;
            }
        }
        layer.overflow = Some(overflow_marker.clone());
        doc.mark_changed(true);
    }
    engine.wake();

    // Also create a redo entry by pushing a rename and undoing it, so we can verify
    // cancelling filter/transform via Undo does NOT pollute or destroy redo_stack!
    engine
        .rename_layer(layer_id.clone(), "已改名".into())
        .unwrap();
    engine.undo().unwrap();
    assert_eq!(engine.state().redo_count, 1);
    let undo_before_filter = engine.state().undo_count;

    // 1. Begin Filter (non-modal floating overlay) -> preview -> Undo cancels preview WITHOUT touching redo_stack and restores overflow!
    engine.begin_filter(FilterKind::BrightnessContrast).unwrap();
    assert!(engine.state().filter_session.active);
    assert_eq!(engine.state().active_dialog, DialogKind::None);
    assert!(engine.state().can_undo);
    assert!(!engine.state().can_redo);
    engine.set_filter_params(40.0, 20.0, 0.0, 0).unwrap();

    engine.undo().unwrap();
    assert!(
        !engine.state().filter_session.active,
        "滤镜预览期间 Undo 应取消滤镜预览"
    );
    assert_eq!(engine.state().active_dialog, DialogKind::None);
    assert_eq!(engine.state().undo_count, undo_before_filter);
    assert_eq!(
        engine.state().redo_count,
        1,
        "取消滤镜预览不得污染或清空原有 redo_stack"
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(layer.pixels[15 * 64 + 15], 0xFFFF_2020);
        let ov = layer
            .overflow
            .as_ref()
            .expect("取消滤镜后 overflow 必须无损恢复");
        assert_eq!(
            (ov.origin_x, ov.origin_y, ov.width, ov.height),
            (-10, -8, 8, 8)
        );
        assert_eq!(ov.pixels[0], 0xFF11_2233);
    }

    // 2. Commit Filter -> Undo restores both pixels AND overflow!
    engine.begin_filter(FilterKind::Invert).unwrap();
    // apply_invert_immediately commits right away!
    assert!(!engine.state().filter_session.active);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_ne!(layer.pixels[15 * 64 + 15], 0xFFFF_2020);
        assert!(layer.overflow.is_none());
    }
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(layer.pixels[15 * 64 + 15], 0xFFFF_2020);
        let ov = layer
            .overflow
            .as_ref()
            .expect("提交滤镜后 Undo 必须完整还原 overflow");
        assert_eq!(ov.pixels[0], 0xFF11_2233);
    }

    // 3. Identity Free Transform commit -> cancels losslessly, does NOT push undo, preserves overflow!
    let undo_before_ft = engine.state().undo_count;
    let redo_before_ft = engine.state().redo_count;
    engine.begin_free_transform().unwrap();
    assert!(engine.state().free_transform.active);
    engine.apply_free_transform().unwrap();
    assert!(!engine.state().free_transform.active);
    assert_eq!(
        engine.state().undo_count,
        undo_before_ft,
        "恒等自由变换提交不得压空撤销记录"
    );
    assert_eq!(engine.state().redo_count, redo_before_ft);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert!(
            layer.overflow.is_some(),
            "恒等自由变换取消不得丢失 overflow"
        );
    }

    // 4. Non-identity Free Transform -> Undo while active cancels preview without polluting redo_stack!
    engine.begin_free_transform().unwrap();
    engine
        .update_free_transform(8.0, 6.0, 1.2, 1.2, 15.0)
        .unwrap();
    engine.undo().unwrap();
    assert!(!engine.state().free_transform.active);
    assert_eq!(engine.state().undo_count, undo_before_ft);
    assert_eq!(engine.state().redo_count, redo_before_ft);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(layer.pixels[15 * 64 + 15], 0xFFFF_2020);
        assert!(layer.overflow.is_some());
    }

    // 5. Commit non-identity Free Transform -> Undo restores pixels + overflow!
    engine.begin_free_transform().unwrap();
    engine
        .update_free_transform(8.0, 6.0, 1.0, 1.0, 0.0)
        .unwrap();
    engine.apply_free_transform().unwrap();
    assert_eq!(engine.state().undo_count, undo_before_ft + 1);
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(layer.pixels[15 * 64 + 15], 0xFFFF_2020);
        let ov = layer
            .overflow
            .as_ref()
            .expect("自由变换提交后 Undo 必须完整还原 overflow");
        assert_eq!(ov.pixels[0], 0xFF11_2233);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_text_session_local_undo_redo_all_attributes_and_drag_transactions() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("text_local_undo");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("文本局部撤销".into(), 256, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Push 1 canvas edit beforehand so we can prove canvas undo stack is NEVER touched during text session.
    let init_layer_id = engine.state().selected_layer_id.clone();
    engine
        .rename_layer(init_layer_id.clone(), "底层画布".into())
        .unwrap();
    assert_eq!(engine.state().undo_count, 1);

    // Start text session.
    engine.select_tool(CanvasTool::Text).unwrap();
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
    assert!(
        !engine.state().can_undo,
        "刚开启空文本会话时当前上下文 can_undo 应为 false（不误触画布撤销）"
    );
    assert!(!engine.state().text_tool.can_undo);
    assert!(!engine.state().text_tool.has_preedit);

    // IME preedit sets text_tool.has_preedit = true!
    let pre = "pinyin";
    assert_eq!(
        misarin_bridge_text_set_preedit(pre.as_ptr(), pre.len(), 0, 6),
        1
    );
    engine.wake();
    assert!(engine.state().text_tool.has_preedit);
    assert_eq!(misarin_bridge_text_clear_preedit(), 1);
    engine.wake();
    assert!(!engine.state().text_tool.has_preedit);

    // 1. Insert text
    let txt = "漫画测试";
    assert_eq!(misarin_bridge_text_insert(txt.as_ptr(), txt.len()), 1);
    engine.wake();
    assert!(engine.state().can_undo);
    assert!(engine.state().text_tool.can_undo);

    // 2. Change font
    let initial_font = engine.state().text_tool.font_family.clone();
    engine.set_text_tool_font("TestCustomFont".into()).unwrap();
    assert_eq!(engine.state().text_tool.font_family, "TestCustomFont");

    // 3. Change text color
    let initial_color = engine.state().color.primary_argb;
    engine.set_text_tool_color(0xFFFF_1122u32 as i64).unwrap();
    assert_eq!(engine.state().color.primary_argb, 0x00FF_1122);

    // 4. Continuous preview_text_tool_style (100 times) + commit_text_tool_style -> 1 local undo!
    let initial_size = engine.state().text_tool.font_size;
    for i in 1..=100 {
        engine
            .preview_text_tool_style(
                initial_size + i as f64 * 0.5,
                1.4,
                4.0,
                TextAlign::Center,
                TextOrientation::Horizontal,
                true,
                true,
                0xFF00_AAFFu32 as i64,
                3.5,
            )
            .unwrap();
    }
    engine
        .commit_text_tool_style(
            initial_size + 50.0,
            1.4,
            4.0,
            TextAlign::Center,
            TextOrientation::Horizontal,
            true,
            true,
            0xFF00_AAFFu32 as i64,
            3.5,
        )
        .unwrap();
    assert!((engine.state().text_tool.font_size - (initial_size + 50.0)).abs() < 1e-4);
    assert!(engine.state().text_tool.stroke_enabled);

    // 5. Continuous preview_text_tool_rotation (50 times) + commit_text_tool_rotation -> 1 local undo!
    for i in 1..=50 {
        engine.preview_text_tool_rotation(i as f64).unwrap();
    }
    engine.commit_text_tool_rotation(45.0).unwrap();
    assert!((engine.state().text_tool.rotation_deg - 45.0).abs() < 1e-4);

    // Canvas undo stack MUST still be untouched (count == 1, layer still named "底层画布")!
    assert_eq!(engine.state().undo_count, 1);

    // Now invoke engine.undo() step-by-step: must ONLY undo local text attributes and NEVER destroy session!
    engine.undo().unwrap(); // undo rotation -> 0.0
    assert!(engine.state().text_tool.session_active);
    assert!((engine.state().text_tool.rotation_deg - 0.0).abs() < 1e-4);

    engine.undo().unwrap(); // undo style (100 previews + commit reverted in ONE step!)
    assert!(engine.state().text_tool.session_active);
    assert!((engine.state().text_tool.font_size - initial_size).abs() < 1e-4);
    assert!(!engine.state().text_tool.stroke_enabled);

    engine.undo().unwrap(); // undo color -> initial_color
    assert!(engine.state().text_tool.session_active);
    assert_eq!(engine.state().color.primary_argb, initial_color);

    engine.undo().unwrap(); // undo font -> initial_font
    assert!(engine.state().text_tool.session_active);
    assert_eq!(engine.state().text_tool.font_family, initial_font);

    // Also test two-finger tap gesture undo/redo routes through unified perform_undo/perform_redo!
    assert_eq!(
        misarin_bridge_gesture_at(GESTURE_TWO_FINGER_TAP_UNDO, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        1
    );
    engine.wake();
    assert!(engine.state().text_tool.session_active);
    assert!(engine.state().text_tool.text.is_empty());
    assert!(!engine.state().can_undo);
    assert!(engine.state().can_redo);

    // Calling undo again at bottom of local text stack must be a safe no-op and NOT destroy session or canvas!
    engine.undo().unwrap();
    assert!(engine.state().text_tool.session_active);
    assert_eq!(engine.state().undo_count, 1);
    assert_eq!(
        engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == init_layer_id)
            .unwrap()
            .name,
        "底层画布"
    );

    // Redo via three-finger tap gesture restores text!
    assert_eq!(
        misarin_bridge_gesture_at(GESTURE_THREE_FINGER_TAP_REDO, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        1
    );
    engine.wake();
    assert_eq!(engine.state().text_tool.text, "漫画测试");

    // Redo remaining 4 steps via engine.redo()
    for _ in 0..4 {
        engine.redo().unwrap();
    }
    assert!((engine.state().text_tool.rotation_deg - 45.0).abs() < 1e-4);
    assert!(engine.state().text_tool.stroke_enabled);
    assert_eq!(engine.state().color.primary_argb, 0x00FF_1122);
    assert_eq!(engine.state().text_tool.font_family, "TestCustomFont");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_cancelled_gesture_no_redo_pollution_and_empty_op_guards() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("cancel_no_pollute");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("取消手势测试".into(), 128, 128, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // 1. SelectionPen uses `history_pushed = true` (non-tile path): POINTER_CANCEL must rollback WITHOUT polluting redo_stack!
    engine.select_tool(CanvasTool::SelectionPen).unwrap();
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
            10.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            60.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            26.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_CANCEL,
            60.0,
            50.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            42.0
        ),
        1
    );
    engine.wake();
    assert_eq!(
        engine.state().undo_count,
        0,
        "取消选区笔手势不应保留撤销条目"
    );
    assert_eq!(
        engine.state().redo_count,
        0,
        "取消选区笔手势必须使用 rollback_last_undo，绝不得污染 redo_stack"
    );
    assert!(!engine.state().selection.has_selection);

    // 2. Smudge click-in-place (no movement) must NOT push an empty undo entry!
    engine.select_tool(CanvasTool::Smudge).unwrap();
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
            100.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            30.0,
            30.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            120.0
        ),
        1
    );
    engine.wake();
    assert_eq!(
        engine.state().undo_count,
        0,
        "Smudge 原地点击未移动不得压空撤销记录"
    );

    // 3. Text rotate/resize/border handle click without dragging must NOT push duplicate local undo!
    engine.select_tool(CanvasTool::Text).unwrap();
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
            POINTER_UP,
            30.0,
            30.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            210.0
        ),
        1
    );
    engine
        .set_text_tool_content("ABC".into(), String::new())
        .unwrap();
    let local_undo_before_click = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.text_editor.undo_stack.len()
    };
    let border_pt = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let geom = g.text_editor.geometry.as_ref().unwrap();
        let p = geom.local_to_canvas(0.0, 0.0);
        (p[0] as f64, p[1] as f64)
    };
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            border_pt.0,
            border_pt.1,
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
            POINTER_UP,
            border_pt.0,
            border_pt.1,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            240.0
        ),
        1
    );
    engine.wake();
    let local_undo_after_click = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.text_editor.undo_stack.len()
    };
    assert_eq!(
        local_undo_after_click, local_undo_before_click,
        "文本控点原地点击未发生拖动不得压重复局部撤销快照"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_canvas_dimension_undo_syncs_export_options_and_auto_fit() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("dim_sync");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("尺寸同步".into(), 200, 100, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    assert_eq!(engine.state().canvas_width, 200);
    assert_eq!(engine.state().canvas_height, 100);
    assert_eq!(engine.state().export_options.width, 200);
    assert_eq!(engine.state().export_options.height, 100);

    // 1. Rotate 90 CW -> 100x200
    engine.rotate_canvas_90_cw().unwrap();
    assert_eq!(engine.state().canvas_width, 100);
    assert_eq!(engine.state().canvas_height, 200);
    assert_eq!(engine.state().export_options.width, 100);
    assert_eq!(engine.state().export_options.height, 200);

    // Mark view_auto_fitted = true, then Undo -> must restore 200x100 AND reset view_auto_fitted = false!
    {
        let core = engine.shared_core();
        core.lock().unwrap().active_doc_mut().view_auto_fitted = true;
    }
    engine.undo().unwrap();
    assert_eq!(engine.state().canvas_width, 200);
    assert_eq!(engine.state().canvas_height, 100);
    assert_eq!(engine.state().export_options.width, 200);
    assert_eq!(engine.state().export_options.height, 100);
    {
        let core = engine.shared_core();
        assert!(!core.lock().unwrap().active_doc().view_auto_fitted);
    }

    // 2. Resize image -> 320x180, then Undo -> 200x100, then Redo -> 320x180!
    engine
        .resize_image(320, 180, ResampleMode::Bilinear)
        .unwrap();
    assert_eq!(engine.state().export_options.width, 320);
    assert_eq!(engine.state().export_options.height, 180);
    engine.undo().unwrap();
    assert_eq!(engine.state().export_options.width, 200);
    assert_eq!(engine.state().export_options.height, 100);
    engine.redo().unwrap();
    assert_eq!(engine.state().export_options.width, 320);
    assert_eq!(engine.state().export_options.height, 180);

    // 3. Resize canvas while filter preview active safely cancels filter first.
    engine.begin_filter(FilterKind::HueSaturation).unwrap();
    assert!(engine.state().filter_session.active);
    engine
        .resize_canvas(400, 240, CanvasAnchor::Center)
        .unwrap();
    assert!(!engine.state().filter_session.active);
    assert_eq!(engine.state().export_options.width, 400);
    assert_eq!(engine.state().export_options.height, 240);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_set_history_limit_trims_immediately_and_low_level_history_invariants() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("limit_and_invariants");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("上限与底层不变量".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    let layer_id = engine.state().selected_layer_id.clone();

    // Push 12 distinct undo entries.
    for i in 1..=12 {
        engine
            .rename_layer(layer_id.clone(), format!("名称 {i}"))
            .unwrap();
    }
    assert_eq!(engine.state().undo_count, 12);

    // Lower history_limit to 6 -> existing stack must trim IMMEDIATELY to 6!
    engine.set_history_limit(6).unwrap();
    assert_eq!(
        engine.state().undo_count,
        6,
        "set_history_limit 调小时必须立即裁剪已有 undo_stack"
    );

    // Verify restore_snapshot never resets pixel_gen to 0, and defensive apply_tile_delta
    // never silently swallows a mismatched entry!
    let mut doc = LiveDocument::new("底层测试", 64, 64, 0xFFFF_FFFF);
    let lid = doc.selected_layer_id.clone();
    assert!(doc.selected_layer().unwrap().pixel_gen > 0);
    doc.push_undo(20);
    doc.selected_layer_mut().unwrap().pixels_mut()[0] = 0xFFAA_BBCC;
    let gen_before_undo = doc.selected_layer().unwrap().pixel_gen;
    assert!(doc.undo(20));
    let gen_after_undo = doc.selected_layer().unwrap().pixel_gen;
    assert!(
        gen_after_undo > 0 && gen_after_undo != gen_before_undo,
        "restore_snapshot 不得将 pixel_gen 归零，应保持严格递增非零版本号"
    );

    // Push a synthetic mismatched PixelTiles delta (missing layer) -> undo returns false AND preserves the entry!
    doc.undo_stack
        .push_back(HistoryEntry::PixelTiles(PixelTileDelta {
            layer_id: "non-existent-layer".to_string(),
            width: 64,
            height: 64,
            tiles: Vec::new(),
            content_bbox: None,
            content_bbox_dirty: false,
            overflow: None,
            transform_source: None,
            revision: doc.history_revision,
        }));
    let len_before = doc.undo_stack.len();
    assert!(!doc.undo(20));
    assert_eq!(
        doc.undo_stack.len(),
        len_before,
        "apply_tile_delta 目标层缺失时不得静默吞掉历史条目"
    );

    // Test clear_layer, fill_layer, merge_layer_down clear overflow/text_box_size properly!
    engine.select_layer(layer_id.clone()).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let d = g.active_doc_mut();
        let ov = LayerOverflowBuffer {
            origin_x: 0,
            origin_y: 0,
            width: 4,
            height: 4,
            pixels: Arc::new(vec![0xFF11_2233; 16]),
        };
        for l in &mut d.layers {
            l.overflow = Some(ov.clone());
            l.text_box_size = Some((20.0, 10.0));
        }
    }
    engine.fill_layer(layer_id.clone()).unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let l = g.active_doc().selected_layer().unwrap();
        assert!(l.overflow.is_none());
        assert!(l.text.is_none());
        assert!(l.text_box_size.is_none());
    }
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let d = g.active_doc_mut();
        d.selected_layer_mut().unwrap().overflow = Some(LayerOverflowBuffer {
            origin_x: 0,
            origin_y: 0,
            width: 4,
            height: 4,
            pixels: Arc::new(vec![0xFF11_2233; 16]),
        });
    }
    engine.clear_layer(layer_id.clone()).unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!(g.active_doc().selected_layer().unwrap().overflow.is_none());
    }
    engine.merge_layer_down(layer_id.clone()).unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let lower = g.active_doc().selected_layer().unwrap();
        assert!(lower.overflow.is_none());
        assert!(lower.text_box_size.is_none());
        assert!(lower.text.is_none());
    }

    // Verify redo() cancels stray tile_undo_recorder instead of clearing redo_stack!
    let mut doc2 = LiveDocument::new("redo测试", 64, 64, 0xFFFF_FFFF);
    let l2 = doc2.selected_layer_id.clone();
    doc2.push_undo(20);
    doc2.selected_layer_mut().unwrap().pixels_mut()[0] = 0xFF12_3456;
    assert!(doc2.undo(20));
    assert_eq!(doc2.redo_stack.len(), 1);
    assert!(doc2.begin_tile_undo(&l2, 20));
    doc2.record_tile_undo_rect(&l2, 0, 0, 4, 4);
    doc2.selected_layer_mut().unwrap().pixels_mut()[0] = 0xFF99_8877;
    assert!(
        doc2.redo(20),
        "redo() 遇到未关闭的 tile_undo_recorder 应 cancel_tile_undo 而非清空 redo_stack"
    );
    assert_eq!(doc2.selected_layer().unwrap().pixels[0], 0xFF12_3456);
    assert!(doc2.tile_undo_recorder.is_none());

    let _ = lid;
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_auto_history_budget_dual_gate_shared_arc_and_multi_doc_eviction() {
    let _guard = UNDO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("auto_history_budget");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // Default preference is Auto (0) with track position at max (254.0).
    assert_eq!(engine.state().preferences.history_limit, 0);
    assert!((engine.state().preferences.history_limit_track_pos - 254.0).abs() < 1e-6);

    // Light edits in Auto mode exceed the legacy 30-step cap and can reach up to 200 steps.
    engine
        .new_canvas_with_options("自动撤回上限".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    let layer_id = engine.state().selected_layer_id.clone();
    for i in 1..=45 {
        engine
            .rename_layer(layer_id.clone(), format!("步 {i}"))
            .unwrap();
    }
    assert_eq!(
        engine.state().undo_count,
        45,
        "自动模式下轻量操作应突破旧 30 步上限"
    );

    // Switching to manual 10 trims immediately; switching back to Auto (0) persists cleanly.
    engine.set_history_limit(10).unwrap();
    assert_eq!(engine.state().preferences.history_limit, 10);
    assert_eq!(engine.state().undo_count, 10);
    engine.set_history_limit(0).unwrap();
    assert_eq!(engine.state().preferences.history_limit, 0);

    // Direct dual-gate budget test on LiveDocument:
    // 256×256 ARGB layer = 256 KiB per unique full snapshot.
    let mut doc = LiveDocument::new("预算测试", 256, 256, 0xFFFF_FFFF);
    let layer_bytes = 256 * 256 * 4;
    // Push 12 unique full-layer modifications (~3 MiB extra RAM).
    for i in 0..12u32 {
        doc.push_undo(0);
        let px = doc.selected_layer_mut().unwrap().pixels_mut();
        px.fill(0xFF00_0000 | (i + 1));
    }
    assert_eq!(doc.undo_stack.len(), 12);
    let extra_before = doc.history_extra_memory_bytes();
    assert!(
        extra_before >= 11 * layer_bytes,
        "每步独立全量像素应被真实计入历史内存 (got {extra_before})"
    );

    // Apply a tight byte budget (~1.1 MiB, min_steps = 5): should trim to keep <= budget
    // (roughly 4–5 steps, never below min_steps = 5).
    let tight = misa_rin_core::document::history_budget::AutoHistoryBudget {
        max_steps: 200,
        min_steps: 5,
        max_bytes: layer_bytes * 4 + 64 * 1024,
    };
    doc.trim_undo_stack_with_budget(tight);
    assert_eq!(
        doc.undo_stack.len(),
        5,
        "超出字节预算时应淘汰最老重快照，同时守住 min_steps 保底"
    );

    // Shared-Arc deduplication: pushing Full snapshots without modifying layer pixels must NOT
    // double-charge layer pixel memory.
    let mut shared_doc = LiveDocument::new("共享Arc测试", 256, 256, 0xFFFF_FFFF);
    for _ in 0..20 {
        shared_doc.push_undo(0);
    }
    let shared_extra = shared_doc.history_extra_memory_bytes();
    assert!(
        shared_extra < layer_bytes / 2,
        "未改像素的 Full 快照共享 Arc，不应重复计费 (got {shared_extra}, layer_bytes {layer_bytes})"
    );

    // Multi-document global budget prioritizes active doc and trims background docs first.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let mut bg = LiveDocument::new("后台文档", 256, 256, 0xFFFF_FFFF);
        for i in 0..15u32 {
            bg.push_undo(0);
            bg.selected_layer_mut()
                .unwrap()
                .pixels_mut()
                .fill(0xFF10_0000 | i);
        }
        let mut fg = LiveDocument::new("前台文档", 256, 256, 0xFFFF_FFFF);
        for i in 0..10u32 {
            fg.push_undo(0);
            fg.selected_layer_mut()
                .unwrap()
                .pixels_mut()
                .fill(0xFF20_0000 | i);
        }
        g.documents = vec![bg, fg];
        g.active_doc_index = 1;
        // Budget enough for ~14 layers total (< 25 layers currently held).
        g.enforce_auto_history_global_budget_with_bytes(layer_bytes * 14);
        let bg_len = g.documents[0].undo_stack.len();
        let fg_len = g.documents[1].undo_stack.len();
        assert!(
            bg_len < 15,
            "总预算吃紧时后台文档历史应优先被裁剪 (bg_len={bg_len})"
        );
        assert!(
            bg_len >= 5,
            "后台文档仍应保留保底步数 (bg_len={bg_len})"
        );
        assert!(
            fg_len >= bg_len,
            "前台活跃文档应优先保留更多历史 (fg_len={fg_len}, bg_len={bg_len})"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}
