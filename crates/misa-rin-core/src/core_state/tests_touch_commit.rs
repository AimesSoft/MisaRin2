//! Unit tests for touch cancel/commit behavior and stroke/pending touch action semantics.

use super::*;

#[cfg(test)]
mod touch_cancel_and_commit_tests {
    use super::*;
    use crate::MisaRinEngine;
    use misa_rin_protocol::misarin::WorkspaceCommands;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

    fn make_test_engine(name: &str, w: i64, h: i64, bg: i64) -> (MisaRinEngine, PathBuf) {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "misarin-touch-cancel-{name}-{}-{seq}",
            std::process::id()
        ));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine
            .new_canvas_with_options(name.into(), w, h, bg)
            .unwrap();
        (engine, dir)
    }

    fn touch_evt(core: &mut CoreState, kind: u32, x: f64, y: f64, mods: u32, ts: f64) -> bool {
        core.handle_pointer_event(kind, x, y, 1.0, 0.0, 0.0, DEVICE_TOUCH, mods, ts)
    }

    fn mouse_evt(core: &mut CoreState, kind: u32, x: f64, y: f64, mods: u32, ts: f64) -> bool {
        core.handle_pointer_event(kind, x, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, mods, ts)
    }

    fn active_pixels(core: &CoreState) -> Vec<u32> {
        core.active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .as_ref()
            .clone()
    }

    #[test]
    fn bucket_touch_defers_to_up_and_cancels_cleanly_while_mouse_stays_instant() {
        let (engine, dir) = make_test_engine("bucket", 32, 32, 0xFFFF_FFFFu32 as i64);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::Bucket;
            core.prefs.primary_color = 0xFFFF_0000;
            let before_px = active_pixels(&core);
            let before_undo = core.active_doc().undo_stack.len();
            let before_redo = core.active_doc().redo_stack.len();

            // Touch DOWN must NOT fill or push undo yet.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 16.0, 16.0, 0, 10.0));
            assert_eq!(active_pixels(&core), before_px);
            assert_eq!(core.active_doc().undo_stack.len(), before_undo);
            assert_eq!(core.active_doc().redo_stack.len(), before_redo);

            // Touch CANCEL discards pending fill with zero side effects.
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 16.0, 16.0, 0, 20.0));
            assert_eq!(active_pixels(&core), before_px);
            assert_eq!(core.active_doc().undo_stack.len(), before_undo);
            assert_eq!(core.active_doc().redo_stack.len(), before_redo);

            // Touch DOWN -> UP fills cleanly and pushes undo.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 16.0, 16.0, 0, 30.0));
            assert!(touch_evt(&mut core, POINTER_UP, 16.0, 16.0, 0, 40.0));
            assert_eq!(active_pixels(&core)[16 * 32 + 16], 0xFFFF_0000);
            assert_eq!(core.active_doc().undo_stack.len(), before_undo + 1);

            // Mouse DOWN stays immediate.
            core.prefs.primary_color = 0xFF00_FF00;
            assert!(mouse_evt(&mut core, POINTER_DOWN, 16.0, 16.0, 0, 50.0));
            assert_eq!(active_pixels(&core)[16 * 32 + 16], 0xFF00_FF00);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn magic_wand_touch_defers_to_up_and_cancels_cleanly_while_mouse_stays_instant() {
        let (engine, dir) = make_test_engine("wand", 32, 32, 0xFFFF_FFFFu32 as i64);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::MagicWand;
            let before_undo = core.active_doc().undo_stack.len();

            // Touch DOWN -> CANCEL leaves selection & undo untouched.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 10.0, 10.0, 0, 10.0));
            assert!(core.active_doc().selection_mask.is_none());
            assert_eq!(core.active_doc().undo_stack.len(), before_undo);
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 10.0, 10.0, 0, 20.0));
            assert!(core.active_doc().selection_mask.is_none());
            assert_eq!(core.active_doc().undo_stack.len(), before_undo);

            // Touch DOWN -> UP creates selection cleanly.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 10.0, 10.0, 0, 30.0));
            assert!(touch_evt(&mut core, POINTER_UP, 10.0, 10.0, 0, 40.0));
            assert!(core.active_doc().selection_mask.is_some());
            assert_eq!(core.active_doc().undo_stack.len(), before_undo + 1);

            // Clear selection, then verify mouse DOWN stays immediate.
            core.active_doc_mut().set_selection_mask_owned(None);
            assert!(mouse_evt(&mut core, POINTER_DOWN, 10.0, 10.0, 0, 50.0));
            assert!(core.active_doc().selection_mask.is_some());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn eyedropper_cancel_restores_color_and_eraser_mode() {
        let (engine, dir) = make_test_engine("eyedropper", 32, 32, 0);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            {
                let doc = core.active_doc_mut();
                let layer = doc.selected_layer_mut().unwrap();
                let px = layer.pixels_mut();
                px[5 * 32 + 5] = 0xFF11_2233;
                px[20 * 32 + 20] = 0x0000_0000;
            }
            core.active_tool = CanvasTool::Eyedropper;
            core.prefs.primary_color = 0xFFAA_BBCC;
            core.prefs.brush_tools_eraser_mode = false;
            let orig_recent = core.recent_colors_argb.clone();

            // Sample color on DOWN, move onto transparent pixel (flips eraser mode), then CANCEL.
            assert!(touch_evt(&mut core, POINTER_DOWN, 5.0, 5.0, 0, 10.0));
            assert_eq!(core.prefs.primary_color, 0xFF11_2233);
            assert!(touch_evt(&mut core, POINTER_MOVE, 20.0, 20.0, 0, 20.0));
            assert!(core.prefs.brush_tools_eraser_mode);

            assert!(touch_evt(&mut core, POINTER_CANCEL, 20.0, 20.0, 0, 30.0));
            assert_eq!(core.prefs.primary_color, 0xFFAA_BBCC);
            assert!(!core.prefs.brush_tools_eraser_mode);
            assert_eq!(core.recent_colors_argb, orig_recent);

            // Non-cancelled DOWN -> UP keeps sampled color.
            assert!(touch_evt(&mut core, POINTER_DOWN, 5.0, 5.0, 0, 40.0));
            let _ = touch_evt(&mut core, POINTER_UP, 5.0, 5.0, 0, 50.0);
            assert_eq!(core.prefs.primary_color, 0xFF11_2233);
            assert!(!core.prefs.brush_tools_eraser_mode);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn polygon_selection_touch_cancel_preserves_existing_vertices() {
        let (engine, dir) = make_test_engine("polygon", 64, 64, 0xFFFF_FFFFu32 as i64);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::Selection;
            core.selection_shape = SelectionShape::Polygon;

            // Cancel on empty polygon does nothing.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 10.0, 10.0, 0, 10.0));
            assert!(core.active_doc().polygon_selection_points.is_empty());
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 10.0, 10.0, 0, 20.0));
            assert!(core.active_doc().polygon_selection_points.is_empty());

            // Place 2 vertices via DOWN -> UP.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 10.0, 10.0, 0, 30.0));
            assert!(touch_evt(&mut core, POINTER_UP, 10.0, 10.0, 0, 40.0));
            assert!(!touch_evt(&mut core, POINTER_DOWN, 40.0, 10.0, 0, 50.0));
            assert!(touch_evt(&mut core, POINTER_UP, 40.0, 10.0, 0, 60.0));
            assert_eq!(core.active_doc().polygon_selection_points.len(), 2);

            // Accidental 3rd finger DOWN -> MOVE -> CANCEL must NOT wipe the 2 existing vertices!
            assert!(!touch_evt(&mut core, POINTER_DOWN, 25.0, 40.0, 0, 70.0));
            let _ = touch_evt(&mut core, POINTER_MOVE, 28.0, 42.0, 0, 75.0);
            let _ = touch_evt(&mut core, POINTER_CANCEL, 28.0, 42.0, 0, 80.0);
            assert_eq!(core.active_doc().polygon_selection_points.len(), 2);

            // Place 3rd vertex and close on 1st vertex via DOWN -> UP.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 25.0, 45.0, 0, 100.0));
            assert!(touch_evt(&mut core, POINTER_UP, 25.0, 45.0, 0, 110.0));
            assert_eq!(core.active_doc().polygon_selection_points.len(), 3);
            assert!(!touch_evt(&mut core, POINTER_DOWN, 10.0, 10.0, 0, 500.0));
            assert!(touch_evt(&mut core, POINTER_UP, 10.0, 10.0, 0, 510.0));
            assert!(core.active_doc().polygon_selection_points.is_empty());
            assert!(core.active_doc().selection_mask.is_some());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn perspective_pen_touch_cancel_preserves_placed_anchor() {
        let (engine, dir) = make_test_engine("persp", 64, 64, 0);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::PerspectivePen;
            core.prefs.primary_color = 0xFFFF_0000;
            {
                let doc = core.active_doc_mut();
                doc.perspective.enabled = true;
                doc.perspective.visible = true;
                doc.perspective.mode = CreativePerspectiveMode::OnePoint;
                doc.perspective.vp1 = Point2::new(56.0, 32.0);
            }
            let before_px = active_pixels(&core);
            let before_undo = core.active_doc().undo_stack.len();

            // 1st touch DOWN -> CANCEL leaves preview None.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 12.0, 32.0, 0, 10.0));
            assert!(core.active_doc().perspective_pen_preview.is_none());
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 12.0, 32.0, 0, 20.0));
            assert!(core.active_doc().perspective_pen_preview.is_none());

            // 1st touch DOWN -> UP places anchor.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 12.0, 32.0, 0, 30.0));
            assert!(touch_evt(&mut core, POINTER_UP, 12.0, 32.0, 0, 40.0));
            assert_eq!(
                core.active_doc()
                    .perspective_pen_preview
                    .as_ref()
                    .map(|p| p.anchor),
                Some(Point2::new(12.0, 32.0))
            );

            // 2nd touch DOWN -> MOVE -> CANCEL must preserve placed anchor and not paint!
            assert!(!touch_evt(&mut core, POINTER_DOWN, 24.0, 32.0, 0, 50.0));
            let _ = touch_evt(&mut core, POINTER_MOVE, 26.0, 32.0, 0, 55.0);
            let _ = touch_evt(&mut core, POINTER_CANCEL, 26.0, 32.0, 0, 60.0);
            assert_eq!(
                core.active_doc()
                    .perspective_pen_preview
                    .as_ref()
                    .map(|p| p.anchor),
                Some(Point2::new(12.0, 32.0))
            );
            assert_eq!(active_pixels(&core), before_px);
            assert_eq!(core.active_doc().undo_stack.len(), before_undo);

            // 2nd touch DOWN -> UP aligned with VP commits line and clears preview.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 26.0, 32.0, 0, 70.0));
            assert!(touch_evt(&mut core, POINTER_UP, 26.0, 32.0, 0, 80.0));
            assert!(core.active_doc().perspective_pen_preview.is_none());
            assert_ne!(active_pixels(&core), before_px);
            assert_eq!(core.active_doc().undo_stack.len(), before_undo + 1);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn curve_pen_touch_defers_first_tap_and_cancel_preserves_anchor_and_commit_state() {
        let (engine, dir) = make_test_engine("curvepen", 64, 64, 0);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::CurvePen;
            core.prefs.primary_color = 0xFFFF_0000;
            core.prefs.simulate_pen_pressure = false;
            let before_px = active_pixels(&core);
            let before_undo = core.active_doc().undo_stack.len();

            // 1st touch DOWN -> CANCEL must NOT stamp dot, push undo, or set anchor.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 12.0, 12.0, 0, 10.0));
            assert!(core.active_doc().curve_pen_state.anchor.is_none());
            assert_eq!(active_pixels(&core), before_px);
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 12.0, 12.0, 0, 20.0));
            assert!(core.active_doc().curve_pen_state.anchor.is_none());
            assert_eq!(active_pixels(&core), before_px);
            assert_eq!(core.active_doc().undo_stack.len(), before_undo);

            // 1st touch DOWN -> UP establishes anchor.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 12.0, 12.0, 0, 30.0));
            assert!(touch_evt(&mut core, POINTER_UP, 12.0, 12.0, 0, 40.0));
            let anchor1 = core.active_doc().curve_pen_state.anchor;
            let commit_ms1 = core.active_doc().curve_pen_state.last_commit_ms;
            let commit_pos1 = core.active_doc().curve_pen_state.last_commit_pos;
            assert_eq!(anchor1, Some(Point2::new(12.0, 12.0)));
            assert!(commit_ms1.is_some());
            assert!(commit_pos1.is_some());
            let after_first_px = active_pixels(&core);
            let after_first_undo = core.active_doc().undo_stack.len();

            // 2nd touch DOWN -> MOVE -> CANCEL cancels only preview and keeps anchor + commit metadata!
            assert!(touch_evt(&mut core, POINTER_DOWN, 48.0, 12.0, 0, 500.0));
            assert!(core.active_doc().curve_pen_state.placing_segment);
            let _ = touch_evt(&mut core, POINTER_MOVE, 48.0, 28.0, 0, 510.0);
            assert!(touch_evt(&mut core, POINTER_CANCEL, 48.0, 28.0, 0, 520.0));
            assert!(!core.active_doc().curve_pen_state.placing_segment);
            assert!(core.active_doc().curve_pen_state.preview_points.is_empty());
            assert_eq!(core.active_doc().curve_pen_state.anchor, anchor1);
            assert_eq!(core.active_doc().curve_pen_state.last_commit_ms, commit_ms1);
            assert_eq!(
                core.active_doc().curve_pen_state.last_commit_pos,
                commit_pos1
            );
            assert_eq!(active_pixels(&core), after_first_px);
            assert_eq!(core.active_doc().undo_stack.len(), after_first_undo);

            // 2nd touch DOWN -> UP commits segment and advances anchor.
            assert!(touch_evt(&mut core, POINTER_DOWN, 48.0, 48.0, 0, 600.0));
            assert!(touch_evt(&mut core, POINTER_UP, 48.0, 48.0, 0, 620.0));
            assert_eq!(
                core.active_doc().curve_pen_state.anchor,
                Some(Point2::new(48.0, 48.0))
            );
            assert_ne!(active_pixels(&core), after_first_px);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn vector_pen_cancel_restores_full_state_for_add_delete_close_and_clear() {
        let (engine, dir) = make_test_engine("vecpen", 128, 128, 0);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::VectorPen;
            core.vector_pen_auto_add_delete = true;
            core.active_doc_mut().view_zoom = 1.0;

            // Place 2 anchors cleanly.
            assert!(touch_evt(&mut core, POINTER_DOWN, 20.0, 20.0, 0, 10.0));
            let _ = touch_evt(&mut core, POINTER_UP, 20.0, 20.0, 0, 20.0);
            assert!(touch_evt(&mut core, POINTER_DOWN, 80.0, 20.0, 0, 30.0));
            let _ = touch_evt(&mut core, POINTER_UP, 80.0, 20.0, 0, 40.0);
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 2);

            // Add 3rd anchor then CANCEL -> back to 2 anchors.
            assert!(touch_evt(&mut core, POINTER_DOWN, 80.0, 80.0, 0, 50.0));
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 3);
            assert!(touch_evt(&mut core, POINTER_CANCEL, 80.0, 80.0, 0, 60.0));
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 2);

            // Place 3rd anchor cleanly so we have 3 anchors (0, 1, 2).
            assert!(touch_evt(&mut core, POINTER_DOWN, 80.0, 80.0, 0, 70.0));
            let _ = touch_evt(&mut core, POINTER_UP, 80.0, 80.0, 0, 80.0);
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 3);

            // Click anchor 1 (delete-anchor branch, drag == None) then CANCEL -> anchor 1 restored!
            assert!(touch_evt(&mut core, POINTER_DOWN, 80.0, 20.0, 0, 90.0));
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 2);
            assert!(touch_evt(&mut core, POINTER_CANCEL, 80.0, 20.0, 0, 100.0));
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 3);

            // Click anchor 0 (close path) then CANCEL -> path remains open!
            assert!(touch_evt(&mut core, POINTER_DOWN, 20.0, 20.0, 0, 110.0));
            assert!(core.active_doc().vector_pen.closed);
            assert!(touch_evt(&mut core, POINTER_CANCEL, 20.0, 20.0, 0, 120.0));
            assert!(!core.active_doc().vector_pen.closed);
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 3);

            // Close path cleanly, then click outside (which clears closed path) and CANCEL -> closed path restored!
            core.vector_pen_mode = VectorPenMode::Path;
            assert!(touch_evt(&mut core, POINTER_DOWN, 20.0, 20.0, 0, 130.0));
            let _ = touch_evt(&mut core, POINTER_UP, 20.0, 20.0, 0, 140.0);
            assert!(core.active_doc().vector_pen.closed);
            assert!(touch_evt(&mut core, POINTER_DOWN, 110.0, 110.0, 0, 150.0));
            assert!(!core.active_doc().vector_pen.closed);
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 1);
            assert!(touch_evt(&mut core, POINTER_CANCEL, 110.0, 110.0, 0, 160.0));
            assert!(core.active_doc().vector_pen.closed);
            assert_eq!(core.active_doc().vector_pen.anchors.len(), 3);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn text_tool_touch_defers_blank_layer_and_interior_taps_and_cancels_cleanly() {
        let (engine, dir) = make_test_engine("text", 256, 256, 0xFFFF_FFFFu32 as i64);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::Text;

            // Blank canvas touch DOWN -> CANCEL must NOT start a text session.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 50.0, 50.0, 0, 10.0));
            assert!(!core.text_tool.session_active);
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 50.0, 50.0, 0, 20.0));
            assert!(!core.text_tool.session_active);

            // Blank canvas touch drag (> 14px) -> UP must NOT start a text session.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 50.0, 50.0, 0, 30.0));
            let _ = touch_evt(&mut core, POINTER_MOVE, 90.0, 50.0, 0, 35.0);
            assert!(!touch_evt(&mut core, POINTER_UP, 90.0, 50.0, 0, 40.0));
            assert!(!core.text_tool.session_active);

            // Blank canvas touch tap DOWN -> UP starts a text session cleanly.
            assert!(!touch_evt(&mut core, POINTER_DOWN, 50.0, 50.0, 0, 50.0));
            assert!(touch_evt(&mut core, POINTER_UP, 50.0, 50.0, 0, 60.0));
            assert!(core.text_tool.session_active);
            let seq1 = core.text_tool.session_seq;

            // Put text in active session; blank touch DOWN -> CANCEL must keep active session alive!
            core.text_tool.text = "Hello".to_string();
            core.text_editor.anchor_byte = 5;
            core.text_editor.cursor_byte = 5;
            core.rebuild_active_text_preview();
            assert!(!touch_evt(&mut core, POINTER_DOWN, 220.0, 220.0, 0, 70.0));
            assert!(core.text_tool.session_active);
            assert_eq!(core.text_tool.session_seq, seq1);
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 220.0, 220.0, 0, 80.0));
            assert!(core.text_tool.session_active);
            assert_eq!(core.text_tool.session_seq, seq1);
            assert_eq!(core.text_tool.text, "Hello");

            // Interior touch DOWN -> CANCEL must NOT commit preedit or move caret.
            core.text_editor.preedit_text = "abc".to_string();
            assert!(!touch_evt(&mut core, POINTER_DOWN, 55.0, 58.0, 0, 90.0));
            assert_eq!(core.text_editor.preedit_text, "abc");
            assert_eq!(core.text_editor.cursor_byte, 5);
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 55.0, 58.0, 0, 100.0));
            assert_eq!(core.text_editor.preedit_text, "abc");
            assert_eq!(core.text_editor.cursor_byte, 5);

            // Commit the text session to create a text layer, then verify Case 2 (layer tap) cancel vs commit.
            let _ = core.commit_text_session();
            assert!(!core.text_tool.session_active);
            let hit_pos = Point2::new(56.0, 58.0);
            if core.active_doc().hit_test_text_layer_any(hit_pos).is_some() {
                assert!(!touch_evt(
                    &mut core,
                    POINTER_DOWN,
                    hit_pos.x,
                    hit_pos.y,
                    0,
                    110.0
                ));
                assert!(!core.text_tool.session_active);
                assert!(!touch_evt(
                    &mut core,
                    POINTER_CANCEL,
                    hit_pos.x,
                    hit_pos.y,
                    0,
                    120.0
                ));
                assert!(!core.text_tool.session_active);

                assert!(!touch_evt(
                    &mut core,
                    POINTER_DOWN,
                    hit_pos.x,
                    hit_pos.y,
                    0,
                    130.0
                ));
                assert!(touch_evt(
                    &mut core, POINTER_UP, hit_pos.x, hit_pos.y, 0, 140.0
                ));
                assert!(core.text_tool.session_active);
                assert_eq!(core.text_editor.pointer_mode, TextPointerMode::Idle);
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn free_transform_cancel_restores_initial_transform_and_pixels() {
        let (engine, dir) = make_test_engine("freetransform", 64, 64, 0);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            {
                let doc = core.active_doc_mut();
                let layer = doc.selected_layer_mut().unwrap();
                let px = layer.pixels_mut();
                for y in 20..40 {
                    for x in 20..40 {
                        px[y * 64 + x] = 0xFF00_88FF;
                    }
                }
            }
            core.active_doc_mut().begin_free_transform().unwrap();
            let ft_before = core
                .active_doc()
                .free_transform
                .as_ref()
                .unwrap()
                .state
                .clone();
            let corners_before = ft_before.corners();
            let px_before = active_pixels(&core);

            // Drag inside FreeTransform box then CANCEL -> full restoration.
            assert!(touch_evt(&mut core, POINTER_DOWN, 30.0, 30.0, 0, 10.0));
            assert!(touch_evt(&mut core, POINTER_MOVE, 45.0, 42.0, 0, 20.0));
            let moved_t = core
                .active_doc()
                .free_transform
                .as_ref()
                .unwrap()
                .state
                .translation;
            assert!((moved_t.x - ft_before.translation.x).abs() > 10.0);

            assert!(touch_evt(&mut core, POINTER_CANCEL, 45.0, 42.0, 0, 30.0));
            let ft_after = &core.active_doc().free_transform.as_ref().unwrap().state;
            assert_eq!(ft_after.translation, ft_before.translation);
            assert_eq!(ft_after.rotation, ft_before.rotation);
            assert_eq!(ft_after.scale_x, ft_before.scale_x);
            assert_eq!(ft_after.scale_y, ft_before.scale_y);
            assert_eq!(ft_after.corners(), corners_before);
            assert_eq!(active_pixels(&core), px_before);

            // Non-cancelled drag keeps updated translation.
            assert!(touch_evt(&mut core, POINTER_DOWN, 30.0, 30.0, 0, 40.0));
            assert!(touch_evt(&mut core, POINTER_MOVE, 40.0, 35.0, 0, 50.0));
            assert!(touch_evt(&mut core, POINTER_UP, 40.0, 35.0, 0, 60.0));
            let ft_kept = &core.active_doc().free_transform.as_ref().unwrap().state;
            assert!((ft_kept.translation.x - (ft_before.translation.x + 10.0)).abs() < 1e-6);
            assert!((ft_kept.translation.y - (ft_before.translation.y + 5.0)).abs() < 1e-6);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pen_touch_defers_text_guard_and_shift_line_and_selection_pen_preserves_redo_stack() {
        let (engine, dir) = make_test_engine("pen-edge", 64, 64, 0);
        let shared = engine.shared_core();
        {
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::Pen;
            core.prefs.primary_color = 0xFFFF_0000;
            core.active_doc_mut().last_brush_anchor = Some(Point2::new(8.0, 8.0));
            let before_px = active_pixels(&core);
            let before_undo = core.active_doc().undo_stack.len();

            // Shift+touch DOWN -> CANCEL draws nothing and keeps anchor.
            assert!(!touch_evt(
                &mut core,
                POINTER_DOWN,
                40.0,
                40.0,
                MOD_SHIFT,
                10.0
            ));
            assert_eq!(active_pixels(&core), before_px);
            assert!(!touch_evt(
                &mut core,
                POINTER_CANCEL,
                40.0,
                40.0,
                MOD_SHIFT,
                20.0
            ));
            assert_eq!(active_pixels(&core), before_px);
            assert_eq!(
                core.active_doc().last_brush_anchor,
                Some(Point2::new(8.0, 8.0))
            );
            assert_eq!(core.active_doc().undo_stack.len(), before_undo);

            // Shift+touch DOWN -> UP draws the straight line.
            assert!(!touch_evt(
                &mut core,
                POINTER_DOWN,
                40.0,
                40.0,
                MOD_SHIFT,
                30.0
            ));
            assert!(touch_evt(
                &mut core, POINTER_UP, 40.0, 40.0, MOD_SHIFT, 40.0
            ));
            assert_ne!(active_pixels(&core), before_px);
            assert_eq!(
                core.active_doc().last_brush_anchor,
                Some(Point2::new(40.0, 40.0))
            );

            // Undo once so redo_stack has 1 entry, then verify SelectionPen cancel preserves redo_stack!
            assert!(core.perform_undo());
            assert_eq!(core.active_doc().redo_stack.len(), 1);
            core.active_tool = CanvasTool::SelectionPen;
            assert!(touch_evt(&mut core, POINTER_DOWN, 20.0, 20.0, 0, 50.0));
            assert!(core.active_doc().selection_mask.is_some());
            assert!(touch_evt(&mut core, POINTER_CANCEL, 20.0, 20.0, 0, 60.0));
            assert!(core.active_doc().selection_mask.is_none());
            assert_eq!(core.active_doc().redo_stack.len(), 1);

            // Text layer guard deferred on touch DOWN -> CANCEL, fires on DOWN -> UP.
            core.active_tool = CanvasTool::Text;
            assert!(core.apply_text_blank_tap(Point2::new(16.0, 16.0), false));
            core.text_tool.text = "Guard".to_string();
            let _ = core.commit_text_session();
            core.active_tool = CanvasTool::Pen;
            assert!(core.text_layer_guard.is_none());
            assert!(!touch_evt(&mut core, POINTER_DOWN, 20.0, 20.0, 0, 70.0));
            assert!(core.text_layer_guard.is_none());
            assert!(!touch_evt(&mut core, POINTER_CANCEL, 20.0, 20.0, 0, 80.0));
            assert!(core.text_layer_guard.is_none());
            assert!(!touch_evt(&mut core, POINTER_DOWN, 20.0, 20.0, 0, 90.0));
            assert!(touch_evt(&mut core, POINTER_UP, 20.0, 20.0, 0, 100.0));
            assert!(core.text_layer_guard.is_some());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn touch_up_and_non_stylus_cancel_clear_hover_active_and_bump_overlay() {
        let (engine, dir) = make_test_engine("touch-hover-clear", 96, 96, 0xFFFF_FFFF);
        {
            let shared = engine.shared_core();
            let mut core = shared.lock().unwrap();
            core.active_tool = CanvasTool::Pen;
            core.prefs.pen_stroke_width = 16.0;

            // Finger touch DOWN enables active cursor while touching, then UP immediately clears
            // hover_active and marks overlay changed so stale canvas-space cursors cannot linger.
            assert!(!core.hover_active);
            let (_, _, _) = core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                24.0,
                28.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                90.0,
                0.0,
                DEVICE_TOUCH,
                0,
                10.0,
            );
            assert!(core.hover_active);
            let ov_before_up = core.active_doc().overlay_revision;
            let (_, _, overlay_changed_up) = core.handle_pointer_event_detailed_pencil(
                POINTER_UP,
                28.0,
                30.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                90.0,
                0.0,
                DEVICE_TOUCH,
                0,
                20.0,
            );
            assert!(!core.hover_active);
            assert!(overlay_changed_up);
            assert!(core.active_doc().overlay_revision > ov_before_up);
            let overlay: serde_json::Value =
                serde_json::from_str(&core.build_overlay_json()).unwrap();
            assert_eq!(overlay["cursor"]["visible"], false);

            // Touch CANCEL (e.g. second finger starting pinch-zoom) also clears hover_active and
            // bumps overlay_revision even when the cancelled touch did not mutate pixels.
            let _ = core.handle_pointer_event_detailed_pencil(
                POINTER_DOWN,
                32.0,
                32.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                90.0,
                0.0,
                DEVICE_TOUCH,
                0,
                30.0,
            );
            assert!(core.hover_active);
            let ov_before_cancel = core.active_doc().overlay_revision;
            let (_, _, overlay_changed_cancel) = core.handle_pointer_event_detailed_pencil(
                POINTER_CANCEL,
                32.0,
                32.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                90.0,
                0.0,
                DEVICE_TOUCH,
                0,
                40.0,
            );
            assert!(!core.hover_active);
            assert!(overlay_changed_cancel);
            assert!(core.active_doc().overlay_revision > ov_before_cancel);

            // Mouse exit (POINTER_CANCEL with DEVICE_MOUSE) clears hover_active and bumps overlay.
            let _ = core.handle_pointer_event_detailed_pencil(
                POINTER_HOVER,
                40.0,
                40.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                90.0,
                0.0,
                DEVICE_MOUSE,
                0,
                50.0,
            );
            assert!(core.hover_active);
            let ov_before_mouse_cancel = core.active_doc().overlay_revision;
            let (_, _, overlay_changed_mouse_cancel) = core.handle_pointer_event_detailed_pencil(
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
                DEVICE_MOUSE,
                0,
                60.0,
            );
            assert!(!core.hover_active);
            assert!(overlay_changed_mouse_cancel);
            assert!(core.active_doc().overlay_revision > ov_before_mouse_cancel);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
