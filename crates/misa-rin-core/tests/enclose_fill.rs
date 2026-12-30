use misa_rin_core::{
    MisaRinEngine,
    actions::{CommandExecOutcome, execute_action_command},
    core_state::{
        CoreState, DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH, MOD_SHIFT, POINTER_CANCEL,
        POINTER_DOWN, POINTER_MOVE, POINTER_UP,
    },
};
use misa_rin_formats::{
    actions::ActionStepKind,
    preferences::{AppPreferences, EncloseTarget as TargetPref},
};
use misa_rin_protocol::misarin::{
    ActionLabelColor, CanvasCommands, CanvasTool, CreativeCommands, EncloseMode, EncloseTarget,
    SystemCommands, WorkspaceCommands,
};
use std::fs;

const W: usize = 80;
const H: usize = 64;
const FILL: u32 = 0xffd6_8156;
const POINTS: &str = "[[2,2],[78,2],[78,62],[2,62]]";

fn with_line_art(name: &str, test: impl FnOnce(&mut MisaRinEngine)) {
    let dir = std::env::temp_dir().join(format!("misarin-enclose-{}-{name}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("围住涂抹".into(), W as i64, H as i64, u32::MAX.into())
        .unwrap();
    let shared = engine.shared_core();
    let under = shared
        .lock()
        .unwrap()
        .active_doc()
        .selected_layer_id
        .clone();
    engine.add_layer().unwrap();
    {
        let mut core = shared.lock().unwrap();
        core.prefs.touch_drawing_enabled = true;
        let doc = core.active_doc_mut();
        doc.view_zoom = 1.;
        let mut pixels = vec![0; W * H];
        for x in [10, 45] {
            for i in 0..=25 {
                for j in [0, 25] {
                    pixels[(14 + i) * W + x + j] = 0xff00_0000;
                    pixels[(14 + j) * W + x + i] = 0xff00_0000;
                }
            }
        }
        let top = doc.selected_layer_mut().unwrap();
        top.locked = true;
        top.set_pixels_owned(pixels);
        doc.mark_changed(true);
    }
    engine.select_layer(under).unwrap();
    engine.select_tool(CanvasTool::EncloseFill).unwrap();
    engine.set_primary_color_argb(FILL.into()).unwrap();
    test(&mut engine);
    drop(shared);
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

fn pixels(engine: &MisaRinEngine) -> misa_rin_core::document::LayerPixels {
    engine
        .shared_core()
        .lock()
        .unwrap()
        .active_doc()
        .selected_layer()
        .unwrap()
        .pixels
        .clone()
}

fn gesture(core: &mut CoreState, device: u32, finish: Option<u32>) {
    let before = core.active_doc().history_revision;
    for (kind, x, y, t) in [
        (POINTER_DOWN, 2., 2., 0.),
        (POINTER_MOVE, 78., 2., 40.),
        (POINTER_MOVE, 78., 62., 80.),
        (POINTER_MOVE, 2., 62., 120.),
    ] {
        core.handle_pointer_event(kind, x, y, 1., 0., 0., device, 0, 1000. + t);
    }
    let doc = core.active_doc();
    let preview = doc.selection_preview.as_ref().expect("live lasso");
    assert!(!preview.fill && !preview.additive && preview.points.len() >= 4);
    assert_eq!(doc.history_revision, before);
    assert!(
        doc.selected_layer()
            .unwrap()
            .pixels
            .iter()
            .all(|&px| px == 0)
    );
    if let Some(event) = finish {
        core.handle_pointer_event(event, 2., 2., 0., 0., 0., device, 0, 1200.);
        assert!(core.active_doc().selection_preview.is_none());
        assert!(core.active_doc().active_stroke.is_none());
    }
}

#[test]
fn mouse_stylus_and_touch_commit_once_on_lift_and_keep_the_reference() {
    for device in [DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH] {
        with_line_art(&format!("input-{device}"), |engine| {
            let shared = engine.shared_core();
            let (steps, ink) = {
                let mut core = shared.lock().unwrap();
                let doc = core.active_doc();
                let steps = doc.undo_stack.len();
                let ink = doc.layers.last().unwrap().pixels.clone();
                gesture(&mut core, device, Some(POINTER_UP));
                (steps, ink)
            };
            let flat = pixels(engine);
            assert_eq!(flat[26 * W + 23], FILL);
            assert_eq!(flat[26 * W + 59], FILL);
            assert_eq!(flat[26 * W + 40], 0);
            {
                let core = shared.lock().unwrap();
                let doc = core.active_doc();
                assert_eq!(doc.undo_stack.len(), steps + 1);
                assert!(doc.selection_mask.is_none());
                assert_eq!(doc.layers.last().unwrap().pixels, ink);
            }
            engine.undo().unwrap();
            assert!(pixels(engine).iter().all(|&p| p == 0));
            engine.redo().unwrap();
            assert_eq!(pixels(engine), flat);
        })
    }
}

#[test]
fn cancel_switch_and_single_tap_do_not_leave_a_transaction_or_a_selection() {
    with_line_art("cancel", |engine| {
        let shared = engine.shared_core();
        let before = shared.lock().unwrap().active_doc().history_revision;
        {
            let mut core = shared.lock().unwrap();
            gesture(&mut core, DEVICE_TOUCH, Some(POINTER_CANCEL));
            for kind in [POINTER_DOWN, POINTER_UP] {
                core.handle_pointer_event(kind, 25., 23., 1., 0., 0., DEVICE_MOUSE, 0, 1350.);
            }
            gesture(&mut core, DEVICE_MOUSE, None);
        }
        engine.select_tool(CanvasTool::Bucket).unwrap();
        let core = shared.lock().unwrap();
        let doc = core.active_doc();
        assert_eq!(doc.history_revision, before);
        assert!(
            doc.selection_mask.is_none()
                && doc.selection_preview.is_none()
                && doc.active_stroke.is_none()
        );
    });
}

#[test]
fn preexisting_selection_clips_only_the_writes_and_survives_undo() {
    with_line_art("selection", |engine| {
        let shared = engine.shared_core();
        let mut mask = vec![0; W * H];
        let at = 22 * W + 18;
        mask[at..at + 4].copy_from_slice(&[0, 1, 128, 255]);
        {
            let mut core = shared.lock().unwrap();
            core.active_doc_mut()
                .set_selection_mask_owned(Some(mask.clone()));
            gesture(&mut core, DEVICE_STYLUS, Some(POINTER_UP));
        }
        let flat = pixels(engine);
        assert_eq!(flat[at..at + 4], [0, 0x01d6_8156, 0x80d6_8156, FILL]);
        assert_eq!(flat.iter().filter(|&&p| p != 0).count(), 3);
        for undo in [false, true] {
            if undo {
                engine.undo().unwrap();
            }
            let core = shared.lock().unwrap();
            assert_eq!(
                core.active_doc()
                    .selection_mask
                    .as_ref()
                    .unwrap()
                    .as_slice(),
                mask
            );
        }
    })
}

#[test]
fn empty_locked_and_alpha_locked_destinations_are_noops() {
    with_line_art("noop", |engine| {
        let shared = engine.shared_core();
        let rev = shared.lock().unwrap().active_doc().history_revision;
        assert!(engine.canvas_enclose_fill("[]".into()).is_err());
        engine.set_enclose_all_layers(false).unwrap();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        engine.set_enclose_all_layers(true).unwrap();
        for (locked, alpha_lock) in [(true, false), (false, true)] {
            {
                let mut core = shared.lock().unwrap();
                let layer = core.active_doc_mut().selected_layer_mut().unwrap();
                layer.locked = locked;
                layer.alpha_lock = alpha_lock;
            }
            engine.canvas_enclose_fill(POINTS.into()).unwrap();
        }
        assert_eq!(shared.lock().unwrap().active_doc().history_revision, rev);
        assert!(pixels(engine).iter().all(|&p| p == 0));
    })
}

#[test]
fn replay_uses_the_recorded_path_color_and_options() {
    with_line_art("replay", |engine| {
        let shared = engine.shared_core();
        let action = {
            let mut core = shared.lock().unwrap();
            let id = core
                .actions
                .create_action("", "围住涂抹", "", ActionLabelColor::None, true)
                .unwrap();
            gesture(&mut core, DEVICE_MOUSE, Some(POINTER_UP));
            core.actions.stop_recording();
            let steps = &core.actions.find_action(&id).unwrap().steps;
            assert_eq!(steps.len(), 1);
            steps[0].kind.clone()
        };
        let expected = pixels(engine);
        engine.undo().unwrap();
        engine.set_primary_color_argb(0xff00_0000).unwrap();
        engine.set_enclose_all_layers(false).unwrap();
        engine.set_enclose_expand_pos(0.).unwrap();
        let ActionStepKind::Command {
            target,
            params,
            layer_target,
        } = action
        else {
            panic!("expected fill command")
        };
        assert_eq!(target, "misarin.canvas_enclose_fill");
        let mut core = shared.lock().unwrap();
        assert!(matches!(
            execute_action_command(&mut core, &target, &params, layer_target.as_ref()),
            CommandExecOutcome::Completed
        ));
        assert_eq!(core.active_doc().selected_layer().unwrap().pixels, expected);
        assert!(!core.prefs.enclose.all_layers);
        assert_eq!(core.prefs.primary_color, 0xff00_0000);
    });
}

#[test]
fn controls_are_independent_of_the_point_bucket_and_persist() {
    with_line_art("settings", |engine| {
        engine
            .set_enclose_target(EncloseTarget::Transparent)
            .unwrap();
        engine.set_enclose_tolerance_pos(100.).unwrap();
        engine.set_enclose_gap_pos(50.).unwrap();
        engine.set_enclose_expand_pos(25.).unwrap();
        engine.set_enclose_antialias(9).unwrap();
        engine.set_enclose_all_layers(false).unwrap();
        engine.set_enclose_canvas_edge(false).unwrap();
        engine.select_tool(CanvasTool::Bucket).unwrap();
        let shared = engine.shared_core();
        let core = shared.lock().unwrap();
        core.flush_preferences_sync();
        let prefs = AppPreferences::load_from_path(&core.preferences_path).unwrap();
        assert_eq!(prefs.enclose, core.prefs.enclose);
        assert_eq!(prefs.enclose.target, TargetPref::Transparent);
        assert_eq!(
            (
                prefs.enclose.tolerance,
                prefs.enclose.gap,
                prefs.enclose.expand,
                prefs.enclose.antialias
            ),
            (255, 32, -8, 9)
        );
        assert!(!prefs.enclose.all_layers && !prefs.enclose.canvas_edge);
        assert_eq!(
            (
                prefs.bucket_fill_gap,
                prefs.bucket_tolerance,
                prefs.bucket_antialias_level
            ),
            (0, 0, 2)
        );
    });
}

#[test]
fn a_paint_layer_above_the_ink_does_not_hide_it() {
    with_line_art("over", |engine| {
        let shared = engine.shared_core();
        let line = shared
            .lock()
            .unwrap()
            .active_doc()
            .layers
            .last()
            .unwrap()
            .id
            .clone();
        engine.select_layer(line).unwrap();
        engine.add_layer().unwrap();
        let paint = shared
            .lock()
            .unwrap()
            .active_doc()
            .selected_layer_id
            .clone();
        engine.add_layer().unwrap();
        engine.select_layer(paint).unwrap();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        let out = pixels(engine);
        assert_eq!(out[25 * W + 10], 0);
        assert_eq!(out[25 * W + 11], FILL);
        assert_eq!(out[25 * W + 35], 0);
        assert_eq!(out[25 * W + 59], FILL);
        let rev = shared.lock().unwrap().active_doc().history_revision;
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        assert_eq!(shared.lock().unwrap().active_doc().history_revision, rev);

        // The empty layer above the paint must not hide the lower reference.
        engine.set_enclose_mode(EncloseMode::Cross).unwrap();
        engine.set_primary_color_argb(0xff80_bce6).unwrap();
        engine.canvas_enclose_fill("[[22,25]]".into()).unwrap();
        let recolored = pixels(engine);
        assert_eq!(recolored[25 * W + 22], 0xff80_bce6);
        assert_eq!(recolored[25 * W + 10], 0);
        assert_eq!(recolored[25 * W + 59], FILL);
    });
}

#[test]
fn grouped_ink_obeys_visibility_and_group_locks_protect_the_flat() {
    with_line_art("groups", |engine| {
        let shared = engine.shared_core();
        let selected = || {
            shared
                .lock()
                .unwrap()
                .active_doc()
                .selected_layer_id
                .clone()
        };
        let rev = || shared.lock().unwrap().active_doc().history_revision;
        let flat = selected();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        let ungrouped = pixels(engine);
        engine.undo().unwrap();
        let line = shared
            .lock()
            .unwrap()
            .active_doc()
            .layers
            .last()
            .unwrap()
            .id
            .clone();
        engine.group_selected_layers().unwrap();
        let flats = selected();
        let before = rev();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        assert_eq!(rev(), before);

        engine.select_layer(line).unwrap();
        engine.group_selected_layers().unwrap();
        let ink = selected();
        engine.select_layer(flat).unwrap();
        engine.set_layer_locked(flats.clone(), true).unwrap();
        let before = rev();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        assert_eq!(rev(), before);

        engine.set_layer_locked(flats, false).unwrap();
        engine.set_layer_visibility(ink.clone(), false).unwrap();
        let before = rev();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        assert_eq!(rev(), before);
        assert!(pixels(engine).iter().all(|&p| p == 0));
        engine.set_layer_visibility(ink, true).unwrap();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        let result = pixels(engine);
        assert_eq!(result, ungrouped);
        assert_ne!(result[25 * W + 10] >> 24, 0);
        assert_eq!(result[25 * W + 21], FILL);
        assert_eq!(result[25 * W + 39], 0);
    });
}

#[test]
fn cross_uses_upper_ink_when_painting_on_a_new_layer_over_the_flat() {
    with_line_art("cross-over-flat", |engine| {
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        let flat = pixels(engine);
        assert_eq!(flat[25 * W + 22], FILL);
        engine.add_layer().unwrap();
        engine.set_enclose_mode(EncloseMode::Cross).unwrap();
        engine.set_primary_color_argb(0xff80_bce6).unwrap();
        engine.canvas_enclose_fill("[[22,25]]".into()).unwrap();

        let shared = engine.shared_core();
        let core = shared.lock().unwrap();
        let doc = core.active_doc();
        let idx = doc.selected_layer_index().unwrap();
        assert_eq!(doc.layers[idx - 1].pixels, flat);
        assert_eq!(doc.layers[idx].pixels[25 * W + 22], 0xff80_bce6);
        assert_eq!(doc.layers[idx].pixels[25 * W + 55], 0);
        assert_eq!(doc.layers[idx + 1].pixels[25 * W + 10], 0xff00_0000);
    });
}

#[test]
fn transparent_colour_cannot_repaint_an_alpha_locked_flat() {
    with_line_art("transparent-lock", |engine| {
        engine.set_primary_color_argb(u32::MAX.into()).unwrap();
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        let before = pixels(engine);
        assert_eq!(before[25 * W + 22], u32::MAX);
        let shared = engine.shared_core();
        let id = shared
            .lock()
            .unwrap()
            .active_doc()
            .selected_layer_id
            .clone();
        engine.set_layer_alpha_lock(id, true).unwrap();
        let rev = shared.lock().unwrap().active_doc().history_revision;
        engine.set_primary_color_hsv(240., 1., 1., 0).unwrap();
        for (mode, points) in [
            (EncloseMode::Enclose, POINTS),
            (EncloseMode::Cross, "[[22,25]]"),
        ] {
            engine.set_enclose_mode(mode).unwrap();
            engine.canvas_enclose_fill(points.into()).unwrap();
            assert_eq!(pixels(engine), before);
            assert_eq!(shared.lock().unwrap().active_doc().history_revision, rev);
        }
    });
}

#[test]
fn cross_recolors_existing_flats_between_sparse_samples_in_one_undo() {
    with_line_art("cross-flats", |engine| {
        const HAIR: u32 = 0xff80_bce6;
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        let before = pixels(engine);
        assert_eq!(before[25 * W + 22], FILL);
        assert_eq!(before[25 * W + 55], FILL);
        engine.set_primary_color_argb(HAIR.into()).unwrap();
        engine.set_enclose_mode(EncloseMode::Cross).unwrap();
        let shared = engine.shared_core();
        let (steps, ink) = {
            let core = shared.lock().unwrap();
            let doc = core.active_doc();
            (
                doc.undo_stack.len(),
                doc.layers.last().unwrap().pixels.clone(),
            )
        };

        // Both samples are on the background. Only the segment between them hits the boxes.
        engine
            .canvas_enclose_fill("[[3,25],[77,25]]".into())
            .unwrap();
        let after = pixels(engine);
        for x in [22, 55] {
            for y in [18, 25, 36] {
                assert_eq!(after[y * W + x], HAIR);
            }
        }
        for x in [3, 40, 77] {
            assert_eq!(after[25 * W + x], 0);
        }
        {
            let core = shared.lock().unwrap();
            let doc = core.active_doc();
            assert_eq!(doc.undo_stack.len(), steps + 1);
            assert_eq!(doc.layers.last().unwrap().pixels, ink);
        }
        engine.undo().unwrap();
        assert_eq!(pixels(engine), before);
        engine.redo().unwrap();
        assert_eq!(pixels(engine), after);
    });
}

#[test]
fn cross_stylus_uses_the_flat_for_broken_strands_and_keeps_the_face_clear() {
    with_line_art("cross-broken-strands", |engine| {
        const HAIR: u32 = 0xff7e_8da8;
        const SKIN: u32 = 0xffff_e2d0;
        let shared = engine.shared_core();
        let (base, line) = {
            let mut core = shared.lock().unwrap();
            let doc = core.active_doc_mut();
            let layer = doc.selected_layer_mut().unwrap();
            for y in 14..=39 {
                layer.pixels_mut()[y * W + 10..=y * W + 70].fill(SKIN);
            }
            let base = layer.id.clone();
            let ink = doc.layers.last_mut().unwrap().pixels_mut();
            for x in [16, 51] {
                ink[14 * W + x..14 * W + x + 12].fill(0);
            }
            doc.mark_changed(true);
            (base, doc.layers.last().unwrap().pixels.clone())
        };
        engine.add_layer().unwrap();
        engine.set_primary_color_argb(HAIR.into()).unwrap();
        engine.set_enclose_mode(EncloseMode::Cross).unwrap();
        // The open strip between the two strands is also backed by the
        // flat. Stop at the second strand by crossing above the silhouette.
        for (gap, tolerance) in [(0, 0), (2, 20), (20, 20), (0, 70)] {
            let mut core = shared.lock().unwrap();
            core.prefs.enclose.gap = gap;
            core.prefs.enclose.tolerance = tolerance;
            let steps = core.active_doc().undo_stack.len();
            for (event, x, y, time) in [
                (POINTER_DOWN, 22., 25., 1000.),
                (POINTER_MOVE, 22., 6., 1030.),
                (POINTER_MOVE, 59., 6., 1060.),
                (POINTER_UP, 59., 25., 1090.),
            ] {
                core.handle_pointer_event(event, x, y, 1., 0., 0., DEVICE_STYLUS, 0, time);
            }
            let doc = core.active_doc();
            let dst = &doc.selected_layer().unwrap().pixels;
            assert_eq!(doc.undo_stack.len(), steps + 1);
            assert_eq!(doc.layers.last().unwrap().pixels, line);
            assert_eq!(dst[35 * W + 22], HAIR);
            assert_eq!(dst[35 * W + 59], HAIR);
            assert_eq!(dst[25 * W + 40], 0);
            assert_eq!(dst[12 * W + 22], 0);
            assert_eq!(dst[0], 0);
            drop(core);
            engine.undo().unwrap();
            assert!(pixels(engine).iter().all(|&p| p == 0));
        }
        // Reuse the same ink partition after hiding and restoring the base.
        engine.set_layer_visibility(base.clone(), false).unwrap();
        engine.canvas_enclose_fill("[[22,25]]".into()).unwrap();
        assert!(pixels(engine).iter().all(|&p| p == 0));
        engine.set_layer_visibility(base, true).unwrap();
        engine.canvas_enclose_fill("[[22,25]]".into()).unwrap();
        assert_eq!(pixels(engine)[35 * W + 22], HAIR);
        assert_eq!(pixels(engine)[35 * W + 59], 0);
    });
}

#[test]
fn cross_keeps_the_path_open_and_supports_single_point_fills() {
    with_line_art("cross-open", |engine| {
        assert!(engine.canvas_enclose_fill("[[22,25]]".into()).is_err());
        engine.set_enclose_mode(EncloseMode::Cross).unwrap();
        engine.set_enclose_gap_pos(0.).unwrap();
        assert!(engine.canvas_enclose_fill("[]".into()).is_err());
        // A closing segment from the last point to the first would cross the left box.
        engine
            .canvas_enclose_fill("[[4,25],[4,5],[40,5],[40,25]]".into())
            .unwrap();
        assert!(pixels(engine).iter().all(|&p| p == 0));
        engine.canvas_enclose_fill("[[22,25]]".into()).unwrap();
        let left = pixels(engine);
        assert_eq!(left[18 * W + 22], FILL);
        assert_eq!(left[25 * W + 55], 0);

        engine.set_enclose_ignore_exterior(false).unwrap();
        engine.canvas_enclose_fill("[[4,25]]".into()).unwrap();
        let outside = pixels(engine);
        assert_eq!(outside[50 * W + 75], FILL);
        assert_eq!(outside[25 * W + 55], 0);
    });
}

#[test]
fn cross_cancel_restores_the_layer_and_preserves_a_feathered_selection() {
    with_line_art("cross-cancel", |engine| {
        engine.set_enclose_mode(EncloseMode::Cross).unwrap();
        let shared = engine.shared_core();
        let mut core = shared.lock().unwrap();
        let at = 25 * W + 22;
        let mut mask = vec![0; W * H];
        mask[at] = 128;
        core.active_doc_mut()
            .set_selection_mask_owned(Some(mask.clone()));
        let rev = core.active_doc().history_revision;
        for (kind, x, t) in [
            (POINTER_DOWN, 22., 1000.),
            (POINTER_MOVE, 55., 1030.),
            (POINTER_CANCEL, 55., 1060.),
        ] {
            core.handle_pointer_event(kind, x, 25., 1., 0., 0., DEVICE_STYLUS, 0, t);
        }
        let doc = core.active_doc();
        assert_eq!(doc.history_revision, rev);
        assert!(doc.active_stroke.is_none() && doc.selection_preview.is_none());
        assert!(doc.selected_layer().unwrap().pixels.iter().all(|&p| p == 0));
        for kind in [POINTER_DOWN, POINTER_UP] {
            core.handle_pointer_event(kind, 22., 25., 1., 0., 0., DEVICE_MOUSE, 0, 1200.);
        }
        let doc = core.active_doc();
        assert_eq!(doc.selection_mask.as_deref(), Some(&mask));
        let out = &doc.selected_layer().unwrap().pixels;
        assert_eq!(out[at], 0x80d6_8156);
        assert_eq!(out.iter().filter(|&&p| p != 0).count(), 1);
    });
}

#[test]
fn shift_latches_cross_on_press_and_records_it_without_changing_the_default() {
    with_line_art("cross-shift", |engine| {
        engine.set_enclose_mode(EncloseMode::Enclose).unwrap();
        let shared = engine.shared_core();
        let action = {
            let mut core = shared.lock().unwrap();
            let prefs = core.prefs.enclose;
            let id = core
                .actions
                .create_action("", "穿线涂抹", "", ActionLabelColor::None, true)
                .unwrap();
            for (kind, x, mods, t) in [
                (POINTER_DOWN, 3., MOD_SHIFT, 1000.),
                (POINTER_UP, 40., 0, 1020.),
            ] {
                core.handle_pointer_event(kind, x, 25., 1., 0., 0., DEVICE_MOUSE, mods, t);
            }
            assert_eq!(core.prefs.enclose, prefs);
            core.actions.stop_recording();
            let steps = &core.actions.find_action(&id).unwrap().steps;
            assert_eq!(steps.len(), 1);
            steps[0].kind.clone()
        };
        let expected = pixels(engine);
        assert_eq!(expected[25 * W + 22], FILL);
        assert_eq!(expected[25 * W + 55], 0);
        engine.undo().unwrap();
        engine.set_enclose_ignore_exterior(false).unwrap();
        engine.set_primary_color_argb(0xff00_0000).unwrap();
        let ActionStepKind::Command {
            target,
            params,
            layer_target,
        } = action
        else {
            panic!("expected fill command")
        };
        let mut core = shared.lock().unwrap();
        assert!(matches!(
            execute_action_command(&mut core, &target, &params, layer_target.as_ref()),
            CommandExecOutcome::Completed
        ));
        assert_eq!(core.active_doc().selected_layer().unwrap().pixels, expected);
    });
}

#[test]
fn pencil_switch_previous_clears_virtual_shift_before_cross_fill() {
    use misa_rin_protocol::misarin::{Engine, TouchModifierKind};

    with_line_art("cross-pencil-previous", |engine| {
        engine.set_enclose_mode(EncloseMode::Cross).unwrap();
        engine.select_tool(CanvasTool::Pen).unwrap();
        engine
            .set_touch_modifier(TouchModifierKind::Shift, true)
            .unwrap();
        assert!(engine.state().touch_assist.shift_active);
        engine
            .stylus_pencil_interaction(
                "double_tap".into(),
                "switch_previous".into(),
                -1.,
                -1.,
                0.,
                -1.,
                -1.,
                0.,
            )
            .unwrap();
        assert_eq!(engine.state().tools.active_tool, CanvasTool::EncloseFill);
        assert!(!engine.state().touch_assist.shift_active);

        // An open stroke through the left box must fill it even away from the path.
        {
            let shared = engine.shared_core();
            let mut core = shared.lock().unwrap();
            for (kind, x, t) in [(POINTER_DOWN, 3., 1000.), (POINTER_UP, 40., 1020.)] {
                core.handle_pointer_event(kind, x, 25., 1., 0., 0., DEVICE_STYLUS, 0, t);
            }
        }
        let flat = pixels(engine);
        assert_eq!(flat[18 * W + 22], FILL);
        assert_eq!(flat[25 * W + 40], 0);
        assert_eq!(flat[25 * W + 55], 0);
    });
}

fn check_enclose_over_flat(engine: &mut MisaRinEngine) {
    const LEFT: &str = "[[4,8],[41,8],[41,46],[4,46]]";
    const HAIR: u32 = 0xff80_bce6;
    let flat = pixels(engine);
    assert_eq!(flat[25 * W + 22], FILL);
    assert_eq!(flat[25 * W + 55], FILL);
    engine.add_layer().unwrap();
    engine.set_primary_color_argb(HAIR.into()).unwrap();
    engine.set_enclose_antialias(0).unwrap();
    let shared = engine.shared_core();
    let (idx, ink, steps) = {
        let core = shared.lock().unwrap();
        let doc = core.active_doc();
        let idx = doc.selected_layer_index().unwrap();
        assert!(doc.layers[idx + 1].locked);
        (
            idx,
            doc.layers[idx + 1].pixels.clone(),
            doc.undo_stack.len(),
        )
    };
    for tolerance in [0, 20] {
        engine
            .set_enclose_tolerance_pos(f64::from(tolerance) * 100. / 255.)
            .unwrap();
        engine.canvas_enclose_fill(LEFT.into()).unwrap();
        {
            let core = shared.lock().unwrap();
            assert_eq!(core.prefs.enclose.tolerance, tolerance);
            let doc = core.active_doc();
            assert_eq!(doc.undo_stack.len(), steps + 1);
            assert_eq!(doc.layers[idx - 1].pixels, flat);
            assert_eq!(doc.layers[idx + 1].pixels, ink);
            for (i, &px) in doc.layers[idx].pixels.iter().enumerate() {
                let (x, y) = (i % W, i / W);
                if (11..35).contains(&x) && (15..39).contains(&y) {
                    assert_eq!(px, HAIR, "missing fill at ({x}, {y})");
                } else if !(10..=35).contains(&x) || !(14..=39).contains(&y) {
                    assert_eq!(px, 0, "spill at ({x}, {y})");
                }
            }
        }
        engine.undo().unwrap();
        assert!(pixels(engine).iter().all(|&px| px == 0));
    }
}

#[test]
fn enclose_on_a_new_layer_uses_the_ink_above_the_first_flat() {
    with_line_art("enclose-over-flat", |engine| {
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        check_enclose_over_flat(engine);
    });
}

#[test]
fn enclose_predicts_a_six_pixel_break_in_the_ink_over_an_opaque_flat() {
    with_line_art("enclose-over-opaque", |engine| {
        {
            let shared = engine.shared_core();
            let mut core = shared.lock().unwrap();
            let doc = core.active_doc_mut();
            doc.selected_layer_mut().unwrap().pixels_mut().fill(FILL);
            let ink = doc.layers.last_mut().unwrap().pixels_mut();
            ink[14 * W + 20..14 * W + 26].fill(0);
            doc.mark_changed(true);
        }
        engine.set_enclose_gap_pos(6. * 100. / 64.).unwrap();
        check_enclose_over_flat(engine);
    });
}

#[test]
fn hidden_or_blank_ink_does_not_turn_a_flat_into_a_fill_target() {
    with_line_art("enclose-no-ink", |engine| {
        engine.canvas_enclose_fill(POINTS.into()).unwrap();
        let flat = pixels(engine);
        assert_eq!(flat[25 * W + 22], FILL);
        engine.add_layer().unwrap();
        engine.set_primary_color_argb(0xff80_bce6).unwrap();
        let shared = engine.shared_core();
        let line = shared
            .lock()
            .unwrap()
            .active_doc()
            .layers
            .last()
            .unwrap()
            .id
            .clone();
        for visible in [false, true] {
            if visible {
                let mut core = shared.lock().unwrap();
                let doc = core.active_doc_mut();
                doc.layers.last_mut().unwrap().pixels_mut().fill(0);
                doc.mark_changed(true);
            }
            engine.set_layer_visibility(line.clone(), visible).unwrap();
            let rev = shared.lock().unwrap().active_doc().history_revision;
            engine.canvas_enclose_fill(POINTS.into()).unwrap();
            let core = shared.lock().unwrap();
            let doc = core.active_doc();
            assert_eq!(doc.history_revision, rev);
            assert_eq!(
                doc.layers[doc.selected_layer_index().unwrap() - 1].pixels,
                flat
            );
            assert!(
                doc.selected_layer()
                    .unwrap()
                    .pixels
                    .iter()
                    .all(|&px| px == 0)
            );
        }
    });
}
