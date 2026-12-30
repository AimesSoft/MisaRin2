use misa_rin_core::{
    MisaRinEngine,
    actions::{CommandExecOutcome, execute_action_command},
    document::{
        FilterRegion, LiveDocument, apply_filter_pixels_with_meta, merge_filtered_with_selection,
    },
};
use misa_rin_creative::Point2;
use misa_rin_protocol::misarin::{
    CanvasCommands, FilterKind, SwallowColorLineMode, WorkspaceCommands,
};
use serde_json::json;

const RED: u32 = 0xffff_0000;
const BLUE: u32 = 0xff00_00ff;
const MASK: [u8; 4] = [0, 1, 128, 255];
const FILLED: [u32; 4] = [0, 0x01ff_0000, 0x80ff_0000, RED];

#[test]
fn selection_coverage_survives_commands_replay_and_undo() {
    let dir = std::env::temp_dir().join(format!("misarin-coverage-{}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("选区".into(), 4, 1, BLUE.into())
        .unwrap();
    let shared = engine.shared_core();
    let mask = || {
        shared
            .lock()
            .unwrap()
            .active_doc()
            .selection_mask
            .clone()
            .unwrap()
    };
    let pixels = || {
        shared
            .lock()
            .unwrap()
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .clone()
    };
    let set_mask = |values: [u8; 4]| {
        shared
            .lock()
            .unwrap()
            .active_doc_mut()
            .set_selection_mask_owned(Some(values.to_vec()));
    };
    set_mask([1, 64, 128, 255]);
    engine.select_all().unwrap();
    assert_eq!(mask().as_slice(), [255; 4]);
    engine.undo().unwrap();
    assert_eq!(mask().as_slice(), [1, 64, 128, 255]);

    set_mask(MASK);
    engine.invert_selection().unwrap();
    assert_eq!(mask().as_slice(), [255, 254, 127, 0]);
    engine.undo().unwrap();
    assert_eq!(mask().as_slice(), MASK);
    engine.redo().unwrap();
    {
        let mut core = shared.lock().unwrap();
        for action in [
            "misarin.invert_selection",
            "misarin.fill_layer",
            "misarin.copy_selection",
        ] {
            assert!(matches!(
                execute_action_command(&mut core, action, &json!({"argb": RED}), None),
                CommandExecOutcome::Completed
            ));
        }
        let clip = core.clipboard.as_ref().unwrap();
        assert_eq!(
            (clip.origin_x, clip.origin_y, clip.width, clip.height),
            (1, 0, 3, 1)
        );
        assert_eq!(clip.pixels, [0, 0x40ff_0000, RED]);
    }
    assert_eq!(pixels().as_slice(), FILLED);
    engine.delete_selection_pixels().unwrap();
    assert_eq!(pixels().as_slice(), [0, 0x01ff_0000, 0x40ff_0000, 0]);
    engine.undo().unwrap();
    engine.undo().unwrap();
    assert_eq!(pixels().as_slice(), [0; 4]);
    engine.select_all_layers().unwrap();
    engine.set_primary_color_argb(RED.into()).unwrap();
    engine.fill_selected_layers().unwrap();
    {
        let core = shared.lock().unwrap();
        let layers = &core.active_doc().layers;
        assert_eq!(
            layers[0].pixels.as_slice(),
            [BLUE, 0xff01_00fe, 0xff80_007f, RED]
        );
        assert_eq!(layers[1].pixels.as_slice(), FILLED);
    }
    drop(shared);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bucket_clips_to_coverage_and_hard_selections_preserve_unrelated_edges() {
    let mut doc = LiveDocument::new("油漆桶", 4, 1, 0);
    doc.set_selection_mask_owned(Some(MASK.to_vec()));
    assert!(doc.apply_bucket_fill(
        3,
        0,
        RED,
        0,
        0,
        0,
        false,
        true,
        false,
        SwallowColorLineMode::All,
        16
    ));
    assert_eq!(doc.selected_layer().unwrap().pixels.as_slice(), FILLED);
    assert!(doc.apply_magic_wand(0, 0, 0, true, 16));
    assert_eq!(
        doc.selection_mask.as_ref().unwrap().as_slice(),
        [255, 1, 128, 255]
    );
    assert!(doc.apply_magic_wand(3, 0, 0, false, 16));
    assert_eq!(
        doc.selection_mask.as_ref().unwrap().as_slice(),
        [0, 0, 0, 255]
    );
    doc.set_selection_mask_owned(Some(MASK.to_vec()));
    doc.set_selection_rect(Point2::new(0., 0.), Point2::new(1., 1.), false, true);
    assert_eq!(
        doc.selection_mask.as_ref().unwrap().as_slice(),
        [255, 255, 128, 255]
    );
}

#[test]
fn filter_paths_mix_fractional_coverage_in_premultiplied_space() {
    let mut doc = LiveDocument::new("滤镜", 4, 1, 0);
    let session = doc.begin_filter_session(FilterKind::Invert).unwrap();
    for region in [FilterRegion::Full, FilterRegion::Rect(1, 0, 4, 1)] {
        let (out, _) =
            apply_filter_pixels_with_meta(&[0xff00_0000; 4], 4, 1, &session, region, Some(&MASK));
        assert_eq!(out, [0xff00_0000, 0xff01_0101, 0xff80_8080, 0xffff_ffff]);
    }
    assert_eq!(
        merge_filtered_with_selection(&[0; 4], vec![RED; 4], 4, Some(&MASK)),
        FILLED
    );
}

#[test]
fn smudge_and_liquify_mix_only_the_selected_fraction() {
    let mut doc = LiveDocument::new("涂抹与液化", 3, 1, 0);
    let idx = doc.selected_layer_index().unwrap();
    let id = doc.selected_layer_id.clone();
    let from = Point2::new(0., 0.);
    let to = Point2::new(1., 0.);
    // A wet nib mixes red and blue even at full strength. Measure the full
    // deposit first, then check the exact 128/255 coverage of that color.
    doc.layers[idx].set_pixels_owned(vec![RED, BLUE, BLUE]);
    assert!(doc.apply_smudge_dab(&id, from, to, 2., 1., 0.));
    let full = doc.layers[idx].pixels[1];
    assert_ne!(full, BLUE);
    let half = |channel: u32, before: u32| (channel * 128 + before * 127 + 127) / 255;
    let partial = 0xff00_0000 | (half((full >> 16) & 255, 0) << 16) | half(full & 255, 255);
    doc.set_selection_mask_owned(Some(vec![0, 128, 0]));
    for liquify in [false, true] {
        doc.layers[idx].set_pixels_owned(vec![RED, BLUE, BLUE]);
        let expected = if liquify {
            assert!(doc.apply_liquify_dab(&id, from, to, 2., 1., 0., 0.));
            0xff80_007f
        } else {
            assert!(doc.apply_smudge_dab(&id, from, to, 2., 1., 0.));
            partial
        };
        assert_eq!(doc.layers[idx].pixels.as_slice(), [RED, expected, BLUE]);
    }
}
