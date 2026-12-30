//! Exercise the public commands and the same canvas-space input as native views.
use misa_rin_core::{
    MisaRinEngine,
    actions::{CommandExecOutcome, execute_action_command},
    core_state::{
        DEVICE_MOUSE, MOD_ALT, MOD_SHIFT, POINTER_CANCEL, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
    },
    document::LiveDocument,
};
use misa_rin_formats::rin::{decode, encode};
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, CropGuide, CropRatio, Engine, WorkspaceCommands,
};
use serde_json::Value;
use std::sync::Arc;

fn run(test: impl FnOnce(&mut MisaRinEngine)) {
    let dir = std::env::temp_dir().join(format!(
        "misarin-crop-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut e = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    e.new_canvas_with_options("裁剪".into(), 120, 80, 0)
        .unwrap();
    {
        let shared = e.shared_core();
        let mut core = shared.lock().unwrap();
        core.set_canvas_viewport(800., 600., 18.);
        let d = core.active_doc_mut();
        d.view_zoom = 1.;
        d.selected_layer_mut()
            .unwrap()
            .set_pixels_owned((0..120 * 80).map(|p| 0xff000000 | p).collect());
        d.mark_changed(true);
    }
    test(&mut e);
    drop(e);
    let _ = std::fs::remove_dir_all(dir);
}

fn input(e: &MisaRinEngine, kind: u32, x: f64, y: f64, mods: u32, time: f64) {
    assert!(e.shared_core().lock().unwrap().handle_pointer_event(
        kind,
        x,
        y,
        1.,
        0.,
        0.,
        DEVICE_MOUSE,
        mods,
        time
    ));
}
fn overlay(e: &MisaRinEngine) -> Value {
    serde_json::from_str(&e.shared_core().lock().unwrap().build_overlay_json()).unwrap()
}

#[test]
fn preserves_all_layers_history_export_and_hidden_pixels_across_save() {
    run(|e| {
        let shared = e.shared_core();
        let start;
        {
            let mut c = shared.lock().unwrap();
            let d = c.active_doc_mut();
            let mut second = d.selected_layer().unwrap().clone();
            second.id = "hidden".into();
            second.locked = true;
            second.visible = false;
            d.layers.push(second);
            start = d.undo_stack.len();
        }
        e.select_tool(CanvasTool::Crop).unwrap();
        assert!(e.state().crop.active);
        assert_eq!(e.state().keymap.tool_crop, "c");
        assert_eq!(e.state().keymap.tool_curve_pen, "shift+c");
        assert!(!e.state().crop.delete_pixels);
        let lines = overlay(e)["crop"].as_array().unwrap().len();
        e.set_crop_guide(CropGuide::Hidden).unwrap();
        assert!(overlay(e)["crop"].as_array().unwrap().len() < lines);
        input(e, POINTER_DOWN, 0., 0., 0, 10.);
        input(e, POINTER_MOVE, 11., 7., 0, 20.);
        assert_eq!(shared.lock().unwrap().active_doc().undo_stack.len(), start);
        input(e, POINTER_UP, 11., 7., 0, 25.);
        e.apply_crop().unwrap();
        assert!(!e.state().crop.active);
        {
            let mut core = shared.lock().unwrap();
            assert_eq!(
                (core.export_options.width, core.export_options.height),
                (109, 73)
            );
            let d = core.active_doc_mut();
            assert_eq!(
                (d.width, d.height, d.undo_stack.len()),
                (109, 73, start + 1)
            );
            assert!(d.layers.last().unwrap().locked && !d.layers.last().unwrap().visible);
            for (i, layer) in d.layers.iter().enumerate() {
                if !layer.is_group {
                    assert_eq!(layer.pixels.len(), 109 * 73);
                    assert_eq!(
                        layer.pixels[0],
                        if i == 0 { 0 } else { 0xff000000 + 7 * 120 + 11 }
                    );
                }
            }
            let bytes = encode(&d.to_project_document()).unwrap();
            let mut reopened = LiveDocument::from_project_document(decode(&bytes, None).unwrap());
            reopened.resize_canvas(
                120,
                80,
                misa_rin_protocol::misarin::CanvasAnchor::BottomRight,
                10,
            );
            assert_eq!(reopened.selected_layer().unwrap().pixels[0], 0xff000000);
            assert_eq!(reopened.layers.last().unwrap().pixels[0], 0xff000000);
        }
        e.undo().unwrap();
        assert_eq!(shared.lock().unwrap().active_doc().width, 120);
        e.redo().unwrap();
        assert_eq!(shared.lock().unwrap().active_doc().width, 109);
    });
}

#[test]
fn delete_pixels_then_expand_and_recorded_crop_replay() {
    run(|e| {
        let shared = e.shared_core();
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_crop_width(80).unwrap();
        e.set_crop_height(60).unwrap();
        e.set_crop_delete_pixels(true).unwrap();
        e.apply_crop().unwrap();
        let expected = shared
            .lock()
            .unwrap()
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .clone();
        e.undo().unwrap();
        {
            let mut c = shared.lock().unwrap();
            let cmd = serde_json::json!({"frame":{"center":{"x":60.,"y":40.},"width":80,"height":60,"angle":0.},"delete_pixels":true});
            assert!(matches!(
                execute_action_command(&mut c, "misarin.crop_canvas", &cmd, None),
                CommandExecOutcome::Completed
            ));
            let d = c.active_doc();
            assert_eq!(&d.selected_layer().unwrap().pixels[..], &expected[..]);
            assert!(d.selected_layer().unwrap().transform_source.is_none());
        }
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_crop_width(120).unwrap();
        e.set_crop_height(80).unwrap();
        e.apply_crop().unwrap();
        let c = shared.lock().unwrap();
        let p = &c.active_doc().selected_layer().unwrap().pixels;
        assert_eq!(p[0], 0);
        assert_eq!(p[120 * 10 + 20], expected[0]);
        assert_eq!(p[120 * 80 - 1], 0);
    });
}

#[test]
fn ratios_modifiers_reset_cancel_and_double_click() {
    run(|e| {
        let shared = e.shared_core();
        e.select_tool(CanvasTool::Pen).unwrap();
        let original = shared
            .lock()
            .unwrap()
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .clone();
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_crop_ratio(CropRatio::Wide).unwrap();
        e.set_crop_width(96).unwrap();
        assert_eq!((e.state().crop.width, e.state().crop.height), (96, 54));
        e.swap_crop_dimensions().unwrap();
        assert_eq!((e.state().crop.width, e.state().crop.height), (54, 96));
        e.reset_crop().unwrap();
        let mods = MOD_ALT | MOD_SHIFT;
        input(e, POINTER_DOWN, 120., 40., mods, 50.);
        input(e, POINTER_MOVE, 105., 40., mods, 60.);
        input(e, POINTER_CANCEL, 105., 40., mods, 70.);
        e.set_crop_guide(CropGuide::Grid).unwrap();
        assert_eq!(e.state().crop.width, 120);
        input(e, POINTER_DOWN, 120., 40., mods, 90.);
        input(e, POINTER_UP, 105., 40., mods, 100.);
        e.set_crop_guide(CropGuide::Thirds).unwrap();
        assert_eq!((e.state().crop.width, e.state().crop.height), (90, 60));
        e.cancel_crop().unwrap();
        assert_eq!(e.state().canvas_controls.active_tool, CanvasTool::Pen);
        assert!(Arc::ptr_eq(
            &original,
            &shared
                .lock()
                .unwrap()
                .active_doc()
                .selected_layer()
                .unwrap()
                .pixels
        ));
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_crop_width(80).unwrap();
        e.nudge_crop(1, 0).unwrap();
        for i in [201., 351.] {
            input(e, POINTER_DOWN, 55., 40., 0, i);
            if i == 201. {
                input(e, POINTER_UP, 55., 40., 0, i + 10.);
            }
        }
        let c = shared.lock().unwrap();
        assert_eq!(c.active_doc().width, 80);
        assert_eq!(
            c.active_doc().selected_layer().unwrap().pixels[0],
            original[19]
        );
    });
}

#[test]
fn straighten_rotation_and_moving_image_preserve_preview_then_undo() {
    run(|e| {
        let shared = e.shared_core();
        e.select_tool(CanvasTool::Crop).unwrap();
        input(e, POINTER_DOWN, 135., 40., 0, 1.);
        input(e, POINTER_UP, 133., 60., 0, 11.);
        assert!(overlay(e)["view"]["rotation_deg"].as_f64().unwrap() > 10.);
        e.reset_crop().unwrap();
        e.set_crop_straighten(true).unwrap();
        input(e, POINTER_DOWN, 5., 10., 0, 21.);
        input(e, POINTER_MOVE, 105., 30., 0, 31.);
        input(e, POINTER_UP, 105., 30., 0, 41.);
        let angle = overlay(e)["view"]["rotation_deg"].as_f64().unwrap();
        assert!((angle + 0.2_f64.atan().to_degrees()).abs() < 1e-5);
        assert_eq!(shared.lock().unwrap().active_doc().width, 120);
        e.apply_crop().unwrap();
        {
            let c = shared.lock().unwrap();
            let d = c.active_doc();
            assert!(d.width < 120 && d.height < 80);
            assert!(
                d.selected_layer()
                    .unwrap()
                    .pixels
                    .iter()
                    .all(|&p| p >> 24 != 0)
            );
        }
        e.undo().unwrap();
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_crop_width(60).unwrap();
        input(e, POINTER_DOWN, 50., 40., 0, 100.);
        input(e, POINTER_MOVE, 60., 40., 0, 200.);
        assert_eq!(overlay(e)["view"]["pan_x"], 10.);
        // The host converts the same screen position back using the new pan.
        input(e, POINTER_UP, 50., 40., 0, 300.);
        e.apply_crop().unwrap();
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .active_doc()
                .selected_layer()
                .unwrap()
                .pixels[0],
            0xff000014
        );
    });
}

#[test]
fn selection_path_and_original_view_roundtrip_and_tab_switch_cancels_preview() {
    use misa_rin_core::vector_pen::VectorPenAnchor;
    use misa_rin_creative::Point2;
    run(|e| {
        let shared = e.shared_core();
        let id;
        {
            let mut c = shared.lock().unwrap();
            let d = c.active_doc_mut();
            id = d.id.clone();
            d.view_rotation_deg = 25.;
            d.view_pan_x = 9.;
            d.mirror_preview = true;
            let mut mask = vec![0; 120 * 80];
            for y in 12..60 {
                mask[120 * y + 20..120 * y + 100].fill(255);
            }
            d.set_selection_mask_arc(Some(Arc::new(mask)));
            d.vector_pen
                .anchors
                .push(VectorPenAnchor::corner(Point2::new(30., 22.)));
        }
        e.select_tool(CanvasTool::Crop).unwrap();
        assert_eq!((e.state().crop.width, e.state().crop.height), (80, 48));
        assert_eq!(overlay(e)["view"]["rotation_deg"], 0.);
        e.apply_crop().unwrap();
        {
            let c = shared.lock().unwrap();
            let d = c.active_doc();
            assert!(d.selection_mask.is_none());
            assert_eq!(d.vector_pen.anchors[0].pos, Point2::new(10., 10.));
        }
        e.undo().unwrap();
        assert_eq!(
            shared.lock().unwrap().active_doc().vector_pen.anchors[0].pos,
            Point2::new(30., 22.)
        );
        assert!(e.state().selection.has_selection);
        e.redo().unwrap();
        assert_eq!(
            shared.lock().unwrap().active_doc().vector_pen.anchors[0].pos,
            Point2::new(10., 10.)
        );
        e.undo().unwrap();
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_crop_ratio(CropRatio::Square).unwrap();
        e.new_canvas_with_options("第二张画布".into(), 150, 160, 0)
            .unwrap();
        assert!(!e.state().crop.active);
        e.switch_tab(id).unwrap();
        let c = shared.lock().unwrap();
        assert_eq!(c.active_doc().view_rotation_deg, 25.);
        assert!(c.active_doc().mirror_preview);
        assert_eq!(c.active_doc().width, 120);
    });
}

#[test]
fn custom_ratio_is_independent_of_pixel_size_and_reset_is_a_noop() {
    run(|e| {
        let shared = e.shared_core();
        let initial = shared.lock().unwrap().active_doc().undo_stack.len();
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_custom_crop_ratio(5, 4).unwrap();
        assert_eq!((e.state().crop.width, e.state().crop.height), (100, 80));
        e.set_crop_height(40).unwrap();
        assert_eq!((e.state().crop.width, e.state().crop.height), (50, 40));
        e.swap_crop_dimensions().unwrap();
        assert_eq!(
            (e.state().crop.ratio_width, e.state().crop.ratio_height),
            (4, 5)
        );
        e.reset_crop().unwrap();
        e.apply_crop().unwrap();
        assert_eq!(
            shared.lock().unwrap().active_doc().undo_stack.len(),
            initial
        );
        e.select_tool(CanvasTool::Crop).unwrap();
        e.set_crop_height(35).unwrap();
        e.undo().unwrap();
        assert!(!e.state().crop.active);
        assert_eq!(
            shared.lock().unwrap().active_doc().undo_stack.len(),
            initial
        );
    });
}

#[test]
fn reversing_rotation_restores_the_frame_and_nudging_keeps_its_screen_position() {
    run(|e| {
        e.select_tool(CanvasTool::Crop).unwrap();
        // Two separate drags, both in the image coordinate system.
        input(e, POINTER_DOWN, 145., 40., MOD_SHIFT, 10.);
        input(e, POINTER_UP, 145., 63., MOD_SHIFT, 20.);
        assert_eq!(overlay(e)["view"]["rotation_deg"], 15.);
        input(e, POINTER_DOWN, 145., 40., MOD_SHIFT, 30.);
        input(e, POINTER_UP, 145., 17., MOD_SHIFT, 40.);
        assert_eq!(overlay(e)["view"]["rotation_deg"], 0.);
        e.set_crop_guide(CropGuide::Golden).unwrap();
        assert_eq!((e.state().crop.width, e.state().crop.height), (120, 80));
        input(e, POINTER_DOWN, 0., 40., 0, 50.);
        input(e, POINTER_UP, 30., 40., 0, 60.);
        let before = overlay(e);
        e.nudge_crop(1, 0).unwrap();
        let after = overlay(e);
        let right =
            |v: &Value| v["crop"][3][0].as_f64().unwrap() + v["view"]["pan_x"].as_f64().unwrap();
        assert_eq!(right(&before), right(&after));
        assert_eq!(after["view"]["pan_x"], 1.);
        e.apply_crop().unwrap();
        let core = e.shared_core();
        let c = core.lock().unwrap();
        assert_eq!(
            c.active_doc().selected_layer().unwrap().pixels[0],
            0xff000000 | 29
        );
    });
}
