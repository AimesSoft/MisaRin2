//! Unit tests for Actions CRUD, persistence, recording, playback, modal pauses, stop prompts,
//! `.mra`/`.atn` import-export, batch processing, and stabilizer timing.

use std::path::{Path, PathBuf};

use misa_rin_formats::actions::{ActionStepKind, LayerTargetRef};
use misa_rin_formats::export::encode_png_rgba;
use misa_rin_protocol::misarin::{
    ActionExecutionStatus, ActionLabelColor, ActionPlaybackMode, BatchDestinationKind,
    BatchSourceKind, BitmapExportFormat, BlendMode, CanvasCommands as _, CanvasTool, DialogKind,
    Engine, FilterKind, ShapeVariant, SystemCommands as _, WorkspaceCommands as _,
};

use crate::core_state::{DEVICE_MOUSE, DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP};
use crate::engine::MisaRinEngine;

use super::*;

pub(super) fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2_actions_test_{tag}_{}_{}",
        std::process::id(),
        next_action_uid("dir")
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn write_solid_png(path: &Path, w: u32, h: u32, rgba: [u8; 4]) {
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        buf.extend_from_slice(&rgba);
    }
    let png = encode_png_rgba(&buf, w, h).expect("encode png");
    std::fs::write(path, png).expect("write png");
}

/// Build a minimal valid Photoshop v16 `.atn` binary containing an action with:
/// 1. Duplicate Layer (`Dplc`)
/// 2. Invert (`Invr`)
/// 3. Set Layer Opacity 50% (`setd`)
fn build_synthetic_atn_bytes() -> Vec<u8> {
    let mut buf = Vec::new();
    let push_u16 = |b: &mut Vec<u8>, v: u16| b.extend_from_slice(&v.to_be_bytes());
    let push_u32 = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_be_bytes());
    let push_i32 = |b: &mut Vec<u8>, v: i32| b.extend_from_slice(&v.to_be_bytes());
    let push_f64 = |b: &mut Vec<u8>, v: f64| b.extend_from_slice(&v.to_be_bytes());
    let push_unicode = |b: &mut Vec<u8>, s: &str| {
        let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        push_u32(b, units.len() as u32);
        for u in units {
            push_u16(b, u);
        }
    };
    let push_len_ascii = |b: &mut Vec<u8>, s: &str| {
        push_u32(b, s.len() as u32);
        b.extend_from_slice(s.as_bytes());
    };
    let push_string_id = |b: &mut Vec<u8>, id: &str| {
        if id.len() == 4 {
            push_u32(b, 0);
            b.extend_from_slice(id.as_bytes());
        } else {
            push_u32(b, id.len() as u32);
            b.extend_from_slice(id.as_bytes());
        }
    };

    // Header: v16, set name "Synthetic PS Pack", expanded = true, 1 action
    push_u32(&mut buf, 16);
    push_unicode(&mut buf, "Synthetic PS Pack");
    buf.push(1);
    push_u32(&mut buf, 1);

    // Action 1: F2, shift=false, cmd=false, color=Green(4), name="PS Duplicate & Invert", 3 items
    push_u16(&mut buf, 2);
    buf.push(0);
    buf.push(0);
    push_u16(&mut buf, 4);
    push_unicode(&mut buf, "PS Duplicate & Invert");
    buf.push(1);
    push_u32(&mut buf, 3);

    // Item 1: Dplc (no descriptor)
    buf.extend_from_slice(&[0, 1, 0, 0]);
    buf.extend_from_slice(b"long");
    buf.extend_from_slice(b"Dplc");
    push_len_ascii(&mut buf, "Duplicate");
    push_i32(&mut buf, 0);

    // Item 2: Invr (no descriptor)
    buf.extend_from_slice(&[0, 1, 0, 0]);
    buf.extend_from_slice(b"long");
    buf.extend_from_slice(b"Invr");
    push_len_ascii(&mut buf, "Invert");
    push_i32(&mut buf, 0);

    // Item 3: setd Opct 50% on target layer
    buf.extend_from_slice(&[0, 1, 0, 0]);
    buf.extend_from_slice(b"long");
    buf.extend_from_slice(b"setd");
    push_len_ascii(&mut buf, "Set");
    push_i32(&mut buf, -1); // has descriptor
    push_unicode(&mut buf, "");
    push_string_id(&mut buf, "setd");
    push_u32(&mut buf, 2);
    // null -> obj [Enmr Lyr  Ordn Trgt]
    push_string_id(&mut buf, "null");
    buf.extend_from_slice(b"obj ");
    push_u32(&mut buf, 1);
    buf.extend_from_slice(b"Enmr");
    push_unicode(&mut buf, "");
    push_string_id(&mut buf, "Lyr ");
    push_string_id(&mut buf, "Ordn");
    push_string_id(&mut buf, "Trgt");
    // T    -> Objc Lyr  { Opct: UntF #Prc 50.0 }
    push_string_id(&mut buf, "T   ");
    buf.extend_from_slice(b"Objc");
    push_unicode(&mut buf, "Layer");
    push_string_id(&mut buf, "Lyr ");
    push_u32(&mut buf, 1);
    push_string_id(&mut buf, "Opct");
    buf.extend_from_slice(b"UntF");
    buf.extend_from_slice(b"#Prc");
    push_f64(&mut buf, 50.0);

    buf
}

#[test]
fn crud_reordering_defaults_and_disk_persistence_roundtrip() {
    let dir = temp_test_dir("crud");
    let created_action_id: String;
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(engine.state().actions.sets.len(), 1);
        assert_eq!(engine.state().actions.sets[0].actions.len(), 4);

        // Soft Glow has 1 modal_control=true out of 1 dialog step => modal_state == 2
        assert_eq!(engine.state().actions.sets[0].actions[0].modal_state, 2);

        engine.create_action_set("测试组".to_string()).unwrap();
        let set_id = engine.state().actions.selected_set_id.clone();
        assert_eq!(engine.state().actions.sets.len(), 2);

        engine
            .rename_action_set(set_id.clone(), "我的工作流".to_string())
            .unwrap();
        assert_eq!(engine.state().actions.sets[1].name, "我的工作流");

        engine
            .create_action(
                set_id.clone(),
                "一键处理".to_string(),
                "Shift+F4".to_string(),
                ActionLabelColor::Orange,
                false,
            )
            .unwrap();
        created_action_id = engine.state().actions.selected_action_id.clone();
        assert_eq!(engine.state().actions.shortcut_slots.len(), 1);
        assert_eq!(
            engine.state().actions.shortcut_slots[0].shortcut,
            "Shift+F4"
        );

        engine
            .insert_action_menu_item("misarin.add_layer".to_string(), "新建图层".to_string())
            .unwrap();
        engine
            .insert_action_stop("检查一下".to_string(), true)
            .unwrap();
        engine
            .insert_action_script("测试脚本".to_string(), "return 1;".to_string())
            .unwrap();
        assert_eq!(engine.state().actions.sets[1].actions[0].steps.len(), 3);

        // Reorder step 2 -> 0
        engine
            .reorder_action_step(created_action_id.clone(), 2, 0)
            .unwrap();
        assert_eq!(
            engine.state().actions.sets[1].actions[0].steps[0].kind_tag,
            "script"
        );

        // Duplicate and delete step
        let step0_id = engine.state().actions.sets[1].actions[0].steps[0]
            .id
            .clone();
        engine
            .duplicate_action_step(created_action_id.clone(), step0_id.clone())
            .unwrap();
        assert_eq!(engine.state().actions.sets[1].actions[0].steps.len(), 4);
        engine
            .delete_action_step(created_action_id.clone(), step0_id)
            .unwrap();
        assert_eq!(engine.state().actions.sets[1].actions[0].steps.len(), 3);
    }

    // Reload from same user_data_dir and verify persistence!
    let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert_eq!(reloaded.state().actions.sets.len(), 2);
    assert_eq!(reloaded.state().actions.sets[1].name, "我的工作流");
    assert_eq!(
        reloaded.state().actions.sets[1].actions[0].id,
        created_action_id
    );
    assert_eq!(reloaded.state().actions.sets[1].actions[0].steps.len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recorder_captures_commands_relative_layers_track_b_and_brush_toggle() {
    let dir = temp_test_dir("recorder");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(64, 64).unwrap();
    let set_id = engine.state().actions.sets[0].id.clone();

    engine
        .create_action(
            set_id,
            "录制测试".to_string(),
            String::new(),
            ActionLabelColor::Red,
            true,
        )
        .unwrap();
    let action_id = engine.state().actions.selected_action_id.clone();
    assert_eq!(
        engine.state().actions.status,
        ActionExecutionStatus::Recording
    );

    // 1. Standard layer + Track B commands
    engine.add_layer().unwrap();
    let active_layer_id = engine.state().selected_layer_id.clone();
    engine.set_layer_opacity(active_layer_id, 0.5).unwrap();
    engine
        .set_primary_color_argb(0xFFFF_0000u32 as i64)
        .unwrap();
    engine
        .canvas_select_rect(4.0, 4.0, 24.0, 24.0, false, false)
        .unwrap();
    engine
        .canvas_bucket_fill(10, 10, 12, 0, 0, false, true, false)
        .unwrap();
    engine.canvas_magic_wand(10, 10, 12, false).unwrap();
    engine
        .canvas_draw_shape(
            ShapeVariant::Rectangle,
            true,
            2.0,
            2.0,
            16.0,
            16.0,
            2.0,
            false,
        )
        .unwrap();

    // 2. Default allow_tool_recording is true -> pointer stroke IS recorded immediately!
    assert!(engine.state().actions.allow_tool_recording);
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.handle_pointer_event(
            POINTER_DOWN,
            8.0,
            8.0,
            0.8,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        g.handle_pointer_event(
            POINTER_MOVE,
            30.0,
            30.0,
            0.9,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            120.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            40.0,
            40.0,
            0.5,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            140.0,
        );
    }
    let steps_after_default_brush = {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        g.actions.find_action(&action_id).unwrap().steps.len()
    };
    assert_eq!(steps_after_default_brush, 8);

    // 3. Explicitly disabling allow_tool_recording suppresses further brush strokes.
    engine.set_allow_tool_recording(false).unwrap();
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.handle_pointer_event(
            POINTER_DOWN,
            5.0,
            5.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            200.0,
        );
        g.handle_pointer_event(
            POINTER_MOVE,
            20.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            216.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            25.0,
            25.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            232.0,
        );
    }
    engine.stop_action_recording().unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);

    {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        let act = g.actions.find_action(&action_id).unwrap();
        assert_eq!(act.steps.len(), 8);
        // Verify relative layer target on set_layer_opacity is Active
        match &act.steps[1].kind {
            ActionStepKind::Command {
                target,
                layer_target,
                ..
            } => {
                assert_eq!(target, "misarin.set_layer_opacity");
                assert_eq!(*layer_target, Some(LayerTargetRef::Active));
            }
            other => panic!("unexpected step[1]: {other:?}"),
        }
        assert!(matches!(
            act.steps[7].kind,
            ActionStepKind::BrushStroke { .. }
        ));
    }

    // Replay recorded action on a fresh blank canvas!
    engine.new_canvas(64, 64).unwrap();
    let base_layers = engine.state().layers.len();
    engine.play_action(action_id).unwrap();
    assert_eq!(engine.state().layers.len(), base_layers + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn playback_preserves_one_undo_per_step() {
    let dir = temp_test_dir("undo_per_step");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(32, 32).unwrap();
    let initial_undo = engine.state().undo_count;

    // Play built-in B&W Contrast (2 steps: BlackWhite + BrightnessContrast)
    engine
        .play_action("builtin_bw_contrast".to_string())
        .unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert_eq!(engine.state().undo_count, initial_undo + 2);

    // Undo 1st time -> 1 undo remaining
    engine.undo().unwrap();
    assert_eq!(engine.state().undo_count, initial_undo + 1);
    // Undo 2nd time -> back to initial
    engine.undo().unwrap();
    assert_eq!(engine.state().undo_count, initial_undo);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn modal_control_pauses_and_resumes_or_cancels() {
    let dir = temp_test_dir("modal_control");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(32, 32).unwrap();

    let base_layers = engine.state().layers.len();

    // Builtin Soft Glow has step 2 (GaussianBlur) with modal_control=true.
    // Step 1: duplicate_layer -> Step 2: pauses in WaitingDialog(Filter(GaussianBlur))
    // Step 3: set blend mode Screen -> Step 4: set opacity 0.65
    engine.play_action("builtin_soft_glow".to_string()).unwrap();
    assert_eq!(
        engine.state().actions.status,
        ActionExecutionStatus::WaitingDialog
    );
    assert!(engine.state().filter_session.active);
    assert_eq!(engine.state().filter_session.kind, FilterKind::GaussianBlur);
    assert_eq!(engine.state().layers.len(), base_layers + 1);

    // Confirm filter -> automatically resumes step 3 (Screen) & step 4 (0.65)!
    engine.commit_filter().unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert!(!engine.state().filter_session.active);
    assert_eq!(engine.state().layers[0].blend_mode, BlendMode::Screen);
    assert!((engine.state().layers[0].opacity - 0.65).abs() < 1e-3);

    // Now test cancel path: play again, cancel filter -> aborts before Screen/0.65!
    engine.new_canvas(32, 32).unwrap();
    engine.play_action("builtin_soft_glow".to_string()).unwrap();
    assert_eq!(
        engine.state().actions.status,
        ActionExecutionStatus::WaitingDialog
    );
    engine.cancel_filter().unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert_eq!(engine.state().layers[0].blend_mode, BlendMode::Normal);
    assert!((engine.state().layers[0].opacity - 1.0).abs() < 1e-3);

    // Test Resize Image dialog modal prefill + close_dialog cancel
    engine
        .toggle_action_step_modal_control(
            "builtin_resize_1024".to_string(),
            "builtin_resize_1024_s1".to_string(),
        )
        .unwrap();
    engine
        .play_action("builtin_resize_1024".to_string())
        .unwrap();
    assert_eq!(
        engine.state().actions.status,
        ActionExecutionStatus::WaitingDialog
    );
    assert_eq!(engine.state().active_dialog, DialogKind::ImageSize);
    assert!(engine.state().actions.modal_prefill.active);
    assert_eq!(engine.state().actions.modal_prefill.width, 1024);
    engine.close_dialog().unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert!(!engine.state().actions.modal_prefill.active);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn insert_stop_pauses_then_continues_or_aborts() {
    let dir = temp_test_dir("stop_step");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(32, 32).unwrap();
    let set_id = engine.state().actions.sets[0].id.clone();

    engine
        .create_action(
            set_id,
            "停止测试".to_string(),
            String::new(),
            ActionLabelColor::Yellow,
            false,
        )
        .unwrap();
    let action_id = engine.state().actions.selected_action_id.clone();
    engine
        .insert_action_menu_item("misarin.add_layer".to_string(), "图层A".to_string())
        .unwrap();
    engine
        .insert_action_stop("请确认图层A".to_string(), true)
        .unwrap();
    engine
        .insert_action_menu_item("misarin.add_layer".to_string(), "图层B".to_string())
        .unwrap();

    let base_layers = engine.state().layers.len();

    // Play -> pauses after 1st add_layer
    engine.play_action(action_id.clone()).unwrap();
    assert_eq!(
        engine.state().actions.status,
        ActionExecutionStatus::WaitingStop
    );
    assert_eq!(engine.state().active_dialog, DialogKind::ActionStopPrompt);
    assert!(engine.state().actions.stop_prompt.active);
    assert_eq!(engine.state().actions.stop_prompt.message, "请确认图层A");
    assert_eq!(engine.state().layers.len(), base_layers + 1);

    // Continue -> runs 2nd add_layer
    engine.continue_action_after_stop().unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert_eq!(engine.state().active_dialog, DialogKind::None);
    assert_eq!(engine.state().layers.len(), base_layers + 2);

    // Play again and abort at stop -> adds only 1st layer, not 2nd
    engine.play_action(action_id).unwrap();
    assert_eq!(
        engine.state().actions.status,
        ActionExecutionStatus::WaitingStop
    );
    assert_eq!(engine.state().layers.len(), base_layers + 3);
    engine.abort_action_at_stop().unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert_eq!(engine.state().layers.len(), base_layers + 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mra_roundtrip_and_synthetic_atn_import_playback() {
    let dir = temp_test_dir("mra_atn");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(16, 16).unwrap();

    // 1. Export default set to .mra and re-import
    let mra_path = dir.join("default_export.mra");
    let set_id = engine.state().actions.sets[0].id.clone();
    engine
        .export_action_set(set_id, mra_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(mra_path.is_file());
    engine
        .import_actions_file(mra_path.to_string_lossy().into_owned())
        .unwrap();
    assert_eq!(engine.state().actions.sets.len(), 2);

    // 2. Write synthetic Photoshop .atn and open via `open_file` (tests open_file_into_core hook!)
    let atn_path = dir.join("synthetic.atn");
    std::fs::write(&atn_path, build_synthetic_atn_bytes()).unwrap();
    let prev_open_rev = engine.state().actions.panel_open_revision;
    engine
        .open_file(atn_path.to_string_lossy().into_owned())
        .unwrap();
    assert_eq!(engine.state().actions.sets.len(), 3);
    assert!(engine.state().actions.panel_open_revision > prev_open_rev);
    let atn_set = &engine.state().actions.sets[2];
    assert_eq!(atn_set.name, "Synthetic PS Pack");
    assert_eq!(atn_set.actions.len(), 1);
    let atn_action_id = atn_set.actions[0].id.clone();

    // Play imported .atn action directly!
    let base_layers = engine.state().layers.len();
    engine.play_action(atn_action_id).unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert_eq!(engine.state().layers.len(), base_layers + 1);
    assert!((engine.state().layers[0].opacity - 0.5).abs() < 1e-3);

    // Also test StepByStep playback via wake()
    engine
        .set_action_playback_options(ActionPlaybackMode::StepByStep, 0.5)
        .unwrap();
    let before_step = engine.state().undo_count;
    engine
        .play_action("builtin_bw_contrast".to_string())
        .unwrap();
    // Executed step 1 only, paused for wake() before step 2
    assert_eq!(
        engine.state().actions.status,
        ActionExecutionStatus::Playing
    );
    assert_eq!(engine.state().undo_count, before_step + 1);
    engine.wake();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert_eq!(engine.state().undo_count, before_step + 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn batch_processor_folder_and_opened_files_modes() {
    let dir = temp_test_dir("batch");
    let src_dir = dir.join("input_imgs");
    let dst_dir = dir.join("output_imgs");
    std::fs::create_dir_all(&src_dir).unwrap();
    write_solid_png(&src_dir.join("red.png"), 16, 16, [255, 0, 0, 255]);
    write_solid_png(&src_dir.join("green.png"), 16, 16, [0, 255, 0, 255]);

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. Folder -> Folder batch with builtin_invert
    engine
        .run_batch_action(
            "builtin_default_actions".to_string(),
            "builtin_invert".to_string(),
            BatchSourceKind::Folder,
            src_dir.to_string_lossy().into_owned(),
            false,
            BatchDestinationKind::Folder,
            dst_dir.to_string_lossy().into_owned(),
            BitmapExportFormat::Png,
            "inv_".to_string(),
            "_out".to_string(),
            true,
        )
        .unwrap();

    assert!(!engine.state().actions.batch.running);
    assert_eq!(engine.state().actions.batch.total_files, 2);
    assert_eq!(engine.state().actions.batch.processed_files, 2);
    assert_eq!(engine.state().actions.batch.failed_files, 0);
    assert!(dst_dir.join("inv_red_out.png").is_file());
    assert!(dst_dir.join("inv_green_out.png").is_file());
    // Temp tabs closed cleanly
    assert_eq!(engine.state().tabs.len(), 1);

    // Verify inverted pixel color in inv_red_out.png (red [255,0,0] -> cyan [0,255,255])
    let out_bytes = std::fs::read(dst_dir.join("inv_red_out.png")).unwrap();
    let decoded = misa_rin_formats::export::decode_bitmap_or_svg(&out_bytes, None).unwrap();
    assert_eq!(&decoded.rgba[0..4], &[0, 255, 255, 255]);

    // 2. OpenedFiles -> None batch
    engine.new_canvas(16, 16).unwrap();
    assert_eq!(engine.state().tabs.len(), 2);
    engine
        .run_batch_action(
            "builtin_default_actions".to_string(),
            "builtin_invert".to_string(),
            BatchSourceKind::OpenedFiles,
            String::new(),
            false,
            BatchDestinationKind::None,
            String::new(),
            BitmapExportFormat::Png,
            String::new(),
            String::new(),
            true,
        )
        .unwrap();
    assert!(!engine.state().actions.batch.running);
    assert_eq!(engine.state().actions.batch.total_files, 2);
    assert_eq!(engine.state().actions.batch.processed_files, 2);
    assert_eq!(engine.state().tabs.len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fast_recorded_strokes_keep_the_live_stabilizer_timing() {
    let dir = temp_test_dir("fast_strokes");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let shared = engine.shared_core();
    for (tool, strength, flow, untimed, moves) in [
        (CanvasTool::Pen, 0.0, 1.0, false, 80),
        (CanvasTool::Pen, 0.20, 0.0, false, 80),
        (CanvasTool::Pen, 0.53, 1.0, false, 80),
        (CanvasTool::Eraser, 0.04, 0.0, false, 80),
        (CanvasTool::Eraser, 0.52, 1.0, false, 80),
        (CanvasTool::Pen, 0.20, 0.0, true, 80),
        (CanvasTool::Pen, 0.52, 0.0, false, 640),
        (CanvasTool::Eraser, 0.20, 1.0, false, 640),
    ] {
        let blank = |engine: &mut MisaRinEngine| {
            engine.new_canvas(192, 80).unwrap();
            if tool == CanvasTool::Eraser {
                engine
                    .fill_layer(engine.state().selected_layer_id.clone())
                    .unwrap();
            }
            let mut core = shared.lock().unwrap();
            core.active_doc_mut().view_zoom = 1.0;
            core.brush_library.select_preset("pen");
            core.active_tool = tool.clone();
            core.prefs.pen_stroke_width = 6.0;
            core.prefs.eraser_stroke_width = 6.0;
            core.prefs.stylus_pressure_enabled = true;
            core.prefs.simulate_pen_pressure = false;
        };
        let pixels = || {
            let core = shared.lock().unwrap();
            core.active_doc().selected_layer().unwrap().pixels.to_vec()
        };
        blank(&mut engine);
        let before = pixels();
        let set = engine.state().actions.sets[0].id.clone();
        engine
            .create_action(
                set,
                "fast ink".into(),
                String::new(),
                ActionLabelColor::None,
                true,
            )
            .unwrap();
        let id = engine.state().actions.selected_action_id.clone();
        {
            let mut core = shared.lock().unwrap();
            core.prefs.stroke_stabilizer_strength = strength;
            core.prefs.streamline_strength = flow;
            let mut t = 100.0;
            for i in 0_u32..=moves + 1 {
                let k = f64::from(i.min(moves));
                let (x, y, pressure) = if moves == 640 {
                    // A dense, straight stroke still carries a pressure curve.
                    (16.0 + 0.25 * k, 40.0, 0.7 + 0.2 * (k * 0.03).sin())
                } else {
                    let y = 40.0 + (3.0 * (k * std::f64::consts::TAU / 20.0).sin()).round();
                    (16.0 + 2.0 * k, y, 0.75)
                };
                let phase = match i {
                    0 => POINTER_DOWN,
                    _ if i > moves => POINTER_UP,
                    _ => POINTER_MOVE,
                };
                t += if untimed {
                    4.0
                } else {
                    [1.0, 2.0, 0.0, 1.0][(i % 4) as usize]
                };
                core.handle_pointer_event(phase, x, y, pressure, 0.0, 0.0, DEVICE_STYLUS, 0, t);
            }
        }
        engine.stop_action_recording().unwrap();
        {
            let mut core = shared.lock().unwrap();
            core.actions = ActionsRuntime::load(&dir);
            let action = core.actions.find_action_mut(&id).unwrap();
            let ActionStepKind::BrushStroke {
                points,
                stabilizer_curve,
                stabilizer_strength,
                ..
            } = &mut action.steps[0].kind
            else {
                panic!("missing recorded stroke");
            };
            assert_eq!(*stabilizer_strength, Some(strength));
            assert_eq!(
                *stabilizer_curve,
                Some(misa_rin_creative::StrokeStabilizer::CURVE_VERSION)
            );
            assert_eq!(points.len(), moves as usize + 1);
            if untimed {
                // A legacy action can omit every dt_ms. Its historical cadence is 4 ms.
                for point in points {
                    point.dt_ms = 0.0;
                }
            }
        }
        let direct = pixels();
        assert!(direct != before);
        blank(&mut engine);
        engine.set_stabilizer_pct(17.0).unwrap();
        engine.set_streamline_pct(37.0).unwrap();
        engine.play_action(id.clone()).unwrap();
        assert!(engine.state().actions.last_error.is_empty());
        assert_eq!(engine.state().tools.stabilizer_pct, 17);
        let replay = pixels();
        assert!(
            direct == replay,
            "{tool:?} at {strength} / {flow} changed during replay"
        );

        if untimed {
            // Legacy actions without `stabilizer_curve` must still deserialize and replay cleanly.
            let set_curve = |revision| {
                let mut core = shared.lock().unwrap();
                let action = core.actions.find_action_mut(&id).unwrap();
                let ActionStepKind::BrushStroke {
                    stabilizer_curve, ..
                } = &mut action.steps[0].kind
                else {
                    unreachable!()
                };
                *stabilizer_curve = revision;
            };
            set_curve(None);
            blank(&mut engine);
            engine.play_action(id.clone()).unwrap();
            assert!(engine.state().actions.last_error.is_empty());
            assert!(
                pixels() == direct,
                "unversioned stroke should replay cleanly with restored stabilizer"
            );
            set_curve(Some(misa_rin_creative::StrokeStabilizer::CURVE_VERSION));
        }

        blank(&mut engine);
        engine
            .set_optional_feature("streamline".into(), false)
            .unwrap();
        engine.play_action(id).unwrap();
        assert!(engine.state().actions.last_error.is_empty());
        assert!(
            direct == pixels(),
            "{tool:?} at {strength} / {flow} changed with flow hidden"
        );
        assert!(!engine.state().tools.streamline_enabled);
        assert_eq!(engine.state().tools.stabilizer_pct, 17);
        assert!(shared.lock().unwrap().actions.replay_smoothing.is_none());
        engine
            .set_optional_feature("streamline".into(), true)
            .unwrap();
        assert_eq!(engine.state().tools.streamline_pct, 37);
    }
    drop(shared);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}

