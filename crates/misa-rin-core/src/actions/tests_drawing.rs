//! Unit tests for canvas tool recording/replay, deferred recording persistence,
//! and large AI-generated drawing actions with tile-based undo.

use std::sync::atomic::Ordering;

use misa_rin_formats::actions::{ActionStepKind, RecordedStrokePoint};
use misa_rin_protocol::misarin::{
    ActionExecutionStatus, ActionLabelColor, CanvasCommands as _, CanvasTool, Engine,
    SelectionPenMode, SystemCommands as _, WorkspaceCommands as _,
};
use serde_json::json;

use crate::core_state::{DEVICE_MOUSE, POINTER_DOWN, POINTER_MOVE, POINTER_UP};
use crate::engine::MisaRinEngine;

use super::tests_core::temp_test_dir;
use super::*;

#[test]
fn canvas_drawing_recording_and_replay_covers_all_tools_and_guards() {
    use crate::core_state::{MOD_ALT, MOD_SHIFT};

    let dir = temp_test_dir("canvas_draw_all_tools");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(96, 96).unwrap();

    // Default library MUST enable canvas tool recording out of the box.
    assert!(engine.state().actions.allow_tool_recording);

    // Set painting color BEFORE starting recording so the action contains no explicit
    // `set_primary_color_argb` step, allowing us to verify that BrushStroke replay
    // paints with the recorded color while restoring the user's current primary color.
    engine
        .set_primary_color_argb(0xFFFF_1122u32 as i64)
        .unwrap();

    let set_id = engine.state().actions.sets[0].id.clone();
    engine
        .create_action(
            set_id,
            "全工具画布作画测试".to_string(),
            String::new(),
            ActionLabelColor::Blue,
            true,
        )
        .unwrap();
    let action_id = engine.state().actions.selected_action_id.clone();

    // Add a transparent painting layer so pixel diffs are easy to verify.
    engine.add_layer().unwrap();

    // 1. Freehand Pen stroke with non-zero stabilizer + Shift straight line
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_tool = CanvasTool::Pen;
        g.prefs.pen_stroke_width = 6.0;
        g.prefs.stroke_stabilizer_strength = 0.4;
        g.prefs.streamline_strength = 0.2;
        g.handle_pointer_event(
            POINTER_DOWN,
            10.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0,
        );
        g.handle_pointer_event(
            POINTER_MOVE,
            24.0,
            10.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            26.0,
        );
        g.handle_pointer_event(POINTER_UP, 30.0, 10.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 42.0);

        // Shift + click straight line from (30, 10) -> (30, 40)
        let (changed, should_wake_ui, _) = g.handle_pointer_event_detailed(
            POINTER_DOWN,
            30.0,
            40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            60.0,
        );
        assert!(changed);
        assert!(
            should_wake_ui,
            "Shift-line recorded on POINTER_DOWN must wake UI immediately"
        );
        g.handle_pointer_event(
            POINTER_UP,
            30.0,
            40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_SHIFT,
            76.0,
        );
    }

    // 2. CurvePen: 1st click anchor dot + 2nd drag-bend commit
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_tool = CanvasTool::CurvePen;
        g.handle_pointer_event(
            POINTER_DOWN,
            12.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            12.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            116.0,
        );
        g.handle_pointer_event(
            POINTER_DOWN,
            52.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            132.0,
        );
        g.handle_pointer_event(
            POINTER_MOVE,
            52.0,
            62.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            148.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            52.0,
            62.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            164.0,
        );
    }

    // 2b. PerspectivePen: 1st click anchor + 2nd click aligned horizontal line
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        let doc = g.active_doc_mut();
        doc.perspective.enabled = true;
        doc.perspective.visible = true;
        doc.perspective.mode = misa_rin_creative::PerspectiveGuideMode::OnePoint;
        g.active_tool = CanvasTool::PerspectivePen;
        g.handle_pointer_event(
            POINTER_DOWN,
            10.0,
            28.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            180.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            10.0,
            28.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            184.0,
        );
        let (changed, should_wake_ui, _) = g.handle_pointer_event_detailed(
            POINTER_DOWN,
            46.0,
            28.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            190.0,
        );
        assert!(changed);
        assert!(
            should_wake_ui,
            "PerspectivePen line recorded on POINTER_DOWN must wake UI immediately"
        );
        g.handle_pointer_event(
            POINTER_UP,
            46.0,
            28.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            194.0,
        );
        let doc = g.active_doc_mut();
        doc.perspective.enabled = false;
        doc.perspective.visible = false;
    }

    // 3. Scatter with stationary dwell ticks
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_tool = CanvasTool::Scatter;
        g.prefs.scatter_stroke_width = 16.0;
        g.handle_pointer_event(
            POINTER_DOWN,
            72.0,
            22.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            200.0,
        );
        let _ = g.handle_spray_tick(232.0);
        let _ = g.handle_spray_tick(264.0);
        let _ = g.handle_spray_tick(296.0);
        g.handle_pointer_event(
            POINTER_UP,
            72.0,
            22.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            312.0,
        );
    }

    // 4. LayerAdjust drag -> misarin.canvas_translate_layer
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_tool = CanvasTool::LayerAdjust;
        g.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            20.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            400.0,
        );
        g.handle_pointer_event(
            POINTER_MOVE,
            24.0,
            22.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            416.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            24.0,
            22.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            432.0,
        );
    }

    // 5. SelectionPen add + Alt-erase strokes
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_tool = CanvasTool::SelectionPen;
        g.selection_pen_mode = SelectionPenMode::Add;
        g.selection_pen_size = 14.0;
        g.handle_pointer_event(
            POINTER_DOWN,
            60.0,
            70.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            500.0,
        );
        g.handle_pointer_event(
            POINTER_MOVE,
            76.0,
            70.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            516.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            76.0,
            70.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            532.0,
        );

        // Alt-drag erases part of the selection
        g.handle_pointer_event(
            POINTER_DOWN,
            76.0,
            70.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_ALT,
            550.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            76.0,
            70.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            MOD_ALT,
            566.0,
        );
    }

    // Clear selection before VectorPen drawing so VectorPen isn't clipped by selection
    engine.deselect().unwrap();

    // 6. VectorPen stroke & fill
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_tool = CanvasTool::VectorPen;
        g.handle_pointer_event(
            POINTER_DOWN,
            8.0,
            72.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            600.0,
        );
        g.handle_pointer_event(POINTER_UP, 8.0, 72.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 608.0);
        g.handle_pointer_event(
            POINTER_DOWN,
            28.0,
            72.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            616.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            28.0,
            72.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            624.0,
        );
        g.handle_pointer_event(
            POINTER_DOWN,
            18.0,
            88.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            632.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            18.0,
            88.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            640.0,
        );
    }
    engine.vector_pen_stroke_path().unwrap();
    engine.vector_pen_fill_path().unwrap();

    // 7. Guard: dragging with Pen while layer is locked must NOT record a BrushStroke!
    let step_count_before_locked = {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        g.actions.find_action(&action_id).unwrap().steps.len()
    };
    let cur_lid = engine.state().selected_layer_id.clone();
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        // Lock layer directly without recording a command so we isolate the stroke guard.
        let idx = g.active_doc().layer_index(&cur_lid).unwrap();
        g.active_doc_mut().layers[idx].locked = true;
        g.active_tool = CanvasTool::Pen;
        g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            40.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            700.0,
        );
        g.handle_pointer_event(
            POINTER_MOVE,
            50.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            716.0,
        );
        g.handle_pointer_event(
            POINTER_UP,
            50.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            732.0,
        );
        g.active_doc_mut().layers[idx].locked = false;
    }
    let step_count_after_locked = {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        g.actions.find_action(&action_id).unwrap().steps.len()
    };
    assert_eq!(
        step_count_after_locked, step_count_before_locked,
        "Locked-layer drag must not falsely record a BrushStroke"
    );

    engine.stop_action_recording().unwrap();

    // Inspect recorded step kinds and verify metadata fidelity
    {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        let act = g.actions.find_action(&action_id).unwrap();
        let brush_steps: Vec<_> = act
            .steps
            .iter()
            .filter(|s| matches!(s.kind, ActionStepKind::BrushStroke { .. }))
            .collect();
        // Pen freehand + Shift line + CurvePen dot + CurvePen curve + PerspectivePen + Spray + SelectionPen add + SelectionPen erase = 8
        assert_eq!(
            brush_steps.len(),
            8,
            "Expected 8 recorded BrushStroke steps, got {}: {:?}",
            brush_steps.len(),
            act.steps.iter().map(|s| &s.name).collect::<Vec<_>>()
        );
        // First Pen stroke preserved stabilizer & brush_id
        if let ActionStepKind::BrushStroke {
            brush_id,
            stabilizer_strength,
            streamline_strength,
            ..
        } = &brush_steps[0].kind
        {
            assert!(brush_id.is_some());
            assert_eq!(*stabilizer_strength, Some(0.4));
            assert_eq!(*streamline_strength, Some(0.2));
        }
        // Scatter dwell stroke preserved dt_ms > 40ms
        if let ActionStepKind::BrushStroke { tool, points, .. } = &brush_steps[5].kind {
            assert_eq!(tool, "Scatter");
            let total_dt: f64 = points.iter().map(|p| p.dt_ms).sum();
            assert!(total_dt >= 60.0, "Scatter dwell duration lost: {total_dt}");
        }
        // LayerAdjust + VectorPen commands present
        assert!(act.steps.iter().any(|s| matches!(
            &s.kind,
            ActionStepKind::Command { target, .. } if target == "misarin.canvas_translate_layer"
        )));
        assert!(act.steps.iter().any(|s| matches!(
            &s.kind,
            ActionStepKind::Command { target, .. } if target == "misarin.canvas_stroke_polyline"
        )));
        assert!(act.steps.iter().any(|s| matches!(
            &s.kind,
            ActionStepKind::Command { target, .. } if target == "misarin.canvas_fill_polygon"
        )));
    }

    // Replay the entire recorded action on a fresh blank canvas!
    engine.new_canvas(96, 96).unwrap();
    // Change current user settings first so we prove replay restores them cleanly.
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_tool = CanvasTool::Hand;
        g.prefs.primary_color = 0xFF00_FF00;
        g.prefs.stroke_stabilizer_strength = 0.0;
    }
    engine.play_action(action_id).unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert!(
        engine.state().actions.last_error.is_empty(),
        "Replay error: {}",
        engine.state().actions.last_error
    );

    // Verify pixels were actually painted onto the new layer and user settings restored
    {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        assert_eq!(g.active_tool, CanvasTool::Hand);
        assert_eq!(g.prefs.primary_color, 0xFF00_FF00);
        assert_eq!(g.prefs.stroke_stabilizer_strength, 0.0);
        let layer = g.active_doc().selected_layer().unwrap();
        let painted_pixels = layer.pixels.iter().filter(|&&px| (px >> 24) > 0).count();
        assert!(
            painted_pixels > 200,
            "Expected rich painted pixels after replay, got only {painted_pixels}"
        );
        let red_pixels = layer
            .pixels
            .iter()
            .filter(|&&px| {
                (px >> 24) > 128 && ((px >> 16) & 0xff) > 200 && ((px >> 8) & 0xff) < 80
            })
            .count();
        assert!(
            red_pixels > 100,
            "Expected recorded red color pixels to be replayed despite green user color, got {red_pixels}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recording_defers_disk_writes_until_stop_or_drop() {
    let dir = temp_test_dir("deferred_recording_save");
    let action_id;
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.new_canvas(64, 64).unwrap();
        let set_id = engine.state().actions.sets[0].id.clone();
        engine
            .create_action(
                set_id,
                "高频排线落盘测试".to_string(),
                String::new(),
                ActionLabelColor::Green,
                true,
            )
            .unwrap();
        action_id = engine.state().actions.selected_action_id.clone();

        let writes_before = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            g.actions.save_write_count.load(Ordering::Relaxed)
        };

        // Draw 15 strokes rapidly while recording -> MUST perform 0 disk writes mid-recording.
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.active_tool = CanvasTool::Pen;
            for i in 0..15 {
                let y = 4.0 + (i as f64) * 3.0;
                let t = (i as f64) * 50.0;
                g.handle_pointer_event(POINTER_DOWN, 6.0, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, t);
                g.handle_pointer_event(
                    POINTER_MOVE,
                    30.0,
                    y,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    t + 16.0,
                );
                g.handle_pointer_event(
                    POINTER_UP,
                    50.0,
                    y,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    t + 32.0,
                );
            }
            assert_eq!(
                g.actions.save_write_count.load(Ordering::Relaxed),
                writes_before,
                "Recording rapid strokes must not trigger synchronous disk writes per stroke"
            );
            assert_eq!(g.actions.find_action(&action_id).unwrap().steps.len(), 15);
        }

        // Stopping recording flushes exactly once.
        engine.stop_action_recording().unwrap();
        let writes_after_stop = {
            let shared = engine.shared_core();
            let g = shared.lock().unwrap();
            g.actions.save_write_count.load(Ordering::Relaxed)
        };
        assert_eq!(writes_after_stop, writes_before + 1);

        // Start recording one more stroke and drop WITHOUT calling stop_recording -> Drop must flush.
        engine.start_action_recording(action_id.clone()).unwrap();
        {
            let shared = engine.shared_core();
            let mut g = shared.lock().unwrap();
            g.handle_pointer_event(
                POINTER_DOWN,
                10.0,
                58.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                900.0,
            );
            g.handle_pointer_event(
                POINTER_UP,
                40.0,
                58.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                920.0,
            );
            assert_eq!(
                g.actions.save_write_count.load(Ordering::Relaxed),
                writes_after_stop
            );
        }
    }

    // Reload from disk and verify all 16 strokes persisted cleanly in compact JSON.
    let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let shared = reloaded.shared_core();
    let g = shared.lock().unwrap();
    let act = g.actions.find_action(&action_id).unwrap();
    assert_eq!(act.steps.len(), 16);
    let raw_file =
        std::fs::read_to_string(dir.join("actions").join("actions_library.json")).unwrap();
    assert!(
        !raw_file.contains("\"tilt_x\""),
        "Persisted brush strokes should use compact array encoding"
    );
    drop(g);
    drop(shared);
    drop(reloaded);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn large_ai_drawing_action_uses_tile_undo_and_slim_protocol_state() {
    use crate::document::HistoryEntry;

    let dir = temp_test_dir("large_ai_drawing_action_perf");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(512, 512).unwrap();
    engine.add_layer().unwrap();
    let set_id = engine.state().actions.sets[0].id.clone();

    // Clear undo stack so we inspect only entries produced by the AI action playback.
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.active_doc_mut().undo_stack.clear();
        g.active_doc_mut().redo_stack.clear();
    }

    // Build a 150-step AI-style drawing action mixing shape, polyline, brush stroke, and a script step.
    engine
        .create_action(
            set_id.clone(),
            "AI 大规模绘图回归".to_string(),
            String::new(),
            ActionLabelColor::Blue,
            false,
        )
        .unwrap();
    let action_id = engine.state().actions.selected_action_id.clone();

    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        let act = g.actions.find_action_mut(&action_id).unwrap();
        act.expanded = false;
        for i in 0..149usize {
            let x = 20.0 + ((i * 19) % 420) as f64;
            let y = 20.0 + ((i * 23) % 420) as f64;
            let step = match i % 3 {
                0 => ActionStep {
                    id: format!("ai_step_{i}"),
                    name: format!("绘制图形 #{i}"),
                    summary: format!("rect ({x:.0},{y:.0})"),
                    detail_lines: vec![
                        format!("x1: {x:.0}"),
                        format!("y1: {y:.0}"),
                        "filled: true".to_string(),
                    ],
                    enabled: true,
                    modal_control: false,
                    has_dialog: false,
                    expanded: false,
                    kind: ActionStepKind::Command {
                        target: "misarin.canvas_draw_shape".to_string(),
                        params: json!({
                            "variant": if i % 2 == 0 { "rectangle" } else { "ellipse" },
                            "filled": true,
                            "x1": x,
                            "y1": y,
                            "x2": x + 28.0,
                            "y2": y + 22.0,
                            "stroke_width": 3.0,
                            "color_argb": 0xFF2B_74E4u32 as i64,
                        }),
                        layer_target: None,
                    },
                },
                1 => ActionStep {
                    id: format!("ai_step_{i}"),
                    name: format!("绘制折线 #{i}"),
                    summary: format!("polyline #{i}"),
                    detail_lines: vec!["points: 3".to_string()],
                    enabled: true,
                    modal_control: false,
                    has_dialog: false,
                    expanded: false,
                    kind: ActionStepKind::Command {
                        target: "misarin.canvas_stroke_polyline".to_string(),
                        params: json!({
                            "points_json": format!("[{{\"x\":{x},\"y\":{y}}},{{\"x\":{},\"y\":{}}},{{\"x\":{},\"y\":{}}}]", x + 15.0, y + 10.0, x + 32.0, y + 4.0),
                            "stroke_width": 4.0,
                            "color_argb": 0xFFE4_4D2Bu32 as i64,
                        }),
                        layer_target: None,
                    },
                },
                _ => ActionStep {
                    id: format!("ai_step_{i}"),
                    name: format!("画笔笔触 #{i}"),
                    summary: format!("stroke #{i}"),
                    detail_lines: vec!["tool: pen".to_string(), "points: 3".to_string()],
                    enabled: true,
                    modal_control: false,
                    has_dialog: false,
                    expanded: false,
                    kind: ActionStepKind::BrushStroke {
                        tool: "pen".to_string(),
                        color_argb: 0xFF1F_A971,
                        brush_size: 6.0,
                        opacity: 1.0,
                        hardness: 0.9,
                        erase: false,
                        brush_id: None,
                        stabilizer_strength: None,
                        stabilizer_curve: None,
                        streamline_strength: None,
                        spray_mode: None,
                        smudge_strength: None,
                        smudge_softness: None,
                        liquify_strength: None,
                        liquify_softness: None,
                        liquify_mix: None,
                        liquify_options: None,
                        points: vec![
                            RecordedStrokePoint {
                                x,
                                y,
                                pressure: 0.8,
                                tilt_x: 0.0,
                                tilt_y: 0.0,
                                dt_ms: 0.0,
                            },
                            RecordedStrokePoint {
                                x: x + 16.0,
                                y: y + 12.0,
                                pressure: 0.9,
                                tilt_x: 0.0,
                                tilt_y: 0.0,
                                dt_ms: 12.0,
                            },
                            RecordedStrokePoint {
                                x: x + 30.0,
                                y: y + 6.0,
                                pressure: 0.6,
                                tilt_x: 0.0,
                                tilt_y: 0.0,
                                dt_ms: 12.0,
                            },
                        ],
                    },
                },
            };
            act.steps.push(step);
        }
        // Add one disabled script step carrying a large script body to verify script_code is not shipped in UI state.
        act.steps.push(ActionStep {
            id: "ai_step_script".to_string(),
            name: "大脚本文本测试".to_string(),
            summary: String::new(),
            detail_lines: vec!["line1".to_string(), "line2".to_string()],
            enabled: false,
            modal_control: false,
            has_dialog: false,
            expanded: false,
            kind: ActionStepKind::Script {
                title: "大脚本".to_string(),
                code: "/* huge payload */\n".repeat(500),
            },
        });
        g.actions.mutation_revision = g.actions.mutation_revision.wrapping_add(1);
    }

    // 1) Collapsed large action (> 32 steps) must omit `steps` from ActionsState while keeping `step_count`.
    {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        let proto = g.actions.build_protocol_state();
        let act_summary = proto
            .sets
            .iter()
            .flat_map(|s| s.actions.iter())
            .find(|a| a.id == action_id)
            .unwrap();
        assert_eq!(act_summary.step_count, 150);
        assert!(
            act_summary.steps.is_empty(),
            "Collapsed large action (>32 steps) should omit steps from FFI state"
        );
    }

    // 2) Expanded large action emits steps WITHOUT script_code and with deferred details.
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        g.actions.find_action_mut(&action_id).unwrap().expanded = true;
        let proto = g.actions.build_protocol_state();
        let act_summary = proto
            .sets
            .iter()
            .flat_map(|s| s.actions.iter())
            .find(|a| a.id == action_id)
            .unwrap();
        assert_eq!(act_summary.steps.len(), 150);
        let script_step = act_summary
            .steps
            .iter()
            .find(|s| s.id == "ai_step_script")
            .unwrap();
        assert!(
            script_step.script_code.is_empty(),
            "ActionStepSummary.script_code should not ship raw script bodies to UI"
        );
        assert_eq!(
            script_step.details, " ",
            "Collapsed step with empty summary + detail_lines should keep minimal placeholder"
        );
        let shape_step = &act_summary.steps[0];
        assert!(
            shape_step.details.is_empty(),
            "Collapsed step with non-empty summary should skip joining detail_lines"
        );

        // Expand step 0 and verify detail_lines are now projected.
        g.actions.find_action_mut(&action_id).unwrap().steps[0].expanded = true;
        let proto_expanded = g.actions.build_protocol_state();
        let shape_step_expanded = &proto_expanded
            .sets
            .iter()
            .flat_map(|s| s.actions.iter())
            .find(|a| a.id == action_id)
            .unwrap()
            .steps[0];
        assert!(shape_step_expanded.details.contains("filled: true"));

        // Restore collapsed state before playback.
        g.actions.find_action_mut(&action_id).unwrap().expanded = false;
        g.actions.mutation_revision = g.actions.mutation_revision.wrapping_add(1);
    }

    // 3) Play the 150-step AI drawing action and assert tile-based undo (0 Full snapshots).
    engine.play_action(action_id.clone()).unwrap();
    assert_eq!(engine.state().actions.status, ActionExecutionStatus::Idle);
    assert!(
        engine.state().actions.last_error.is_empty(),
        "Playback error: {}",
        engine.state().actions.last_error
    );

    let painted_after_play = {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        let doc = g.active_doc();
        assert!(
            !doc.undo_stack.is_empty(),
            "Drawing steps should record undo history"
        );
        let full_count = doc
            .undo_stack
            .iter()
            .filter(|e| matches!(e, HistoryEntry::Full(_)))
            .count();
        let tile_count = doc
            .undo_stack
            .iter()
            .filter(|e| matches!(e, HistoryEntry::PixelTiles(_)))
            .count();
        assert_eq!(
            full_count, 0,
            "Shape / polyline / brush action playback must use tile undo instead of full-layer snapshots"
        );
        assert_eq!(tile_count, doc.undo_stack.len());
        doc.selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&px| (px >> 24) > 0)
            .count()
    };
    assert!(
        painted_after_play > 5_000,
        "Expected substantial painted area from 149 drawing steps, got {painted_after_play}"
    );

    // 4) Undo several times and confirm pixels roll back accurately, then redo restores them.
    engine.undo().unwrap();
    engine.undo().unwrap();
    let painted_after_undo = {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        g.active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&px| (px >> 24) > 0)
            .count()
    };
    assert!(
        painted_after_undo < painted_after_play,
        "Tile undo must revert painted pixels ({painted_after_undo} < {painted_after_play})"
    );
    engine.redo().unwrap();
    engine.redo().unwrap();
    let painted_after_redo = {
        let shared = engine.shared_core();
        let g = shared.lock().unwrap();
        g.active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .iter()
            .filter(|&&px| (px >> 24) > 0)
            .count()
    };
    assert_eq!(painted_after_redo, painted_after_play);

    // 5) Verify build_protocol_state_reusing reuses ActionsState in O(1) when fingerprint matches.
    {
        let shared = engine.shared_core();
        let mut g = shared.lock().unwrap();
        let mut fonts_rev = 0u64;
        let mut actions_fp = 0u64;
        let mut state1 = g.build_protocol_state_reusing(None, &mut fonts_rev, &mut actions_fp);
        // Mutate sentinel inside state1.actions to prove state2 moved it rather than rebuilding.
        state1.actions.status_message = "__reused_sentinel__".to_string();
        let state2 =
            g.build_protocol_state_reusing(Some(&mut state1), &mut fonts_rev, &mut actions_fp);
        assert_eq!(state2.actions.status_message, "__reused_sentinel__");

        // After an actions mutation, fingerprint changes and state3 rebuilds cleanly.
        g.actions.status_message = "fresh".to_string();
        let mut state2_mut = state2;
        let state3 = g.build_protocol_state_reusing(
            Some(&mut state2_mut),
            &mut fonts_rev,
            &mut actions_fp,
        );
        assert_eq!(state3.actions.status_message, "fresh");
    }

    let _ = std::fs::remove_dir_all(&dir);
}
