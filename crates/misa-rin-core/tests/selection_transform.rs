//! Selection transactions shared by free transform and the layer move tool.
use misa_rin_core::{
    MisaRinEngine,
    actions::{CommandExecOutcome, execute_action_command},
    core_state::{
        DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_TOUCH, MOD_ALT, POINTER_CANCEL, POINTER_DOWN,
        POINTER_MOVE, POINTER_UP,
    },
    document::LiveDocument,
};
use misa_rin_formats::actions::ActionStepKind;
use misa_rin_formats::rin::{decode, encode};
use misa_rin_protocol::misarin::{
    ActionLabelColor, CanvasCommands, CanvasTool, Engine, SystemCommands, WorkspaceCommands,
};
use std::sync::Arc;

const W: usize = 63;
const H: usize = 47;
const RED: u32 = 0xffd84020;
const BLUE: u32 = 0xff0044bb;
const GREEN: u32 = 0xff228844;

fn page() -> LiveDocument {
    LiveDocument::new("选区自由变换", W as u32, H as u32, 0)
}
fn at(x: usize, y: usize) -> usize {
    y * W + x
}
fn pixels(doc: &LiveDocument) -> &[u32] {
    &doc.selected_layer().unwrap().pixels
}
fn draw(doc: &mut LiveDocument, x: usize, y: usize, color: u32) {
    doc.selected_layer_mut().unwrap().pixels_mut()[at(x, y)] = color;
}
fn mask(doc: &LiveDocument) -> &[u8] {
    doc.selection_mask.as_deref().unwrap()
}
fn rect(x: usize, y: usize, w: usize, h: usize) -> Vec<u8> {
    let mut result = vec![0; W * H];
    for row in y..y + h {
        result[at(x, row)..at(x + w, row)].fill(255);
    }
    result
}
fn transform(doc: &mut LiveDocument, dx: f64, dy: f64, angle: f64) {
    let start = doc.begin_free_transform().unwrap();
    doc.update_free_transform(
        start.translate_x + dx,
        start.translate_y + dy,
        1.,
        1.,
        angle,
    )
    .unwrap();
    let p = doc.selected_layer().unwrap().pixels.clone();
    assert!(doc.apply_free_transform(16));
    assert!(Arc::ptr_eq(&p, &doc.selected_layer().unwrap().pixels));
}
fn reopen(d: &mut LiveDocument) -> LiveDocument {
    let project = d.to_project_document();
    let saved = decode(&encode(&project).unwrap(), None).unwrap();
    let restored = LiveDocument::from_project_document(saved);
    assert!(
        restored
            .selected_layer()
            .unwrap()
            .transform_source
            .is_some()
    );
    assert_eq!(pixels(&restored), pixels(d));
    restored
}
fn sample() -> LiveDocument {
    let mut d = page();
    draw(&mut d, 4, 6, RED);
    draw(&mut d, 6, 7, GREEN);
    draw(&mut d, 10, 10, BLUE);
    draw(&mut d, 54, 39, GREEN);
    let mut s = rect(3, 5, 9, 8);
    s[at(6, 7)] = 0;
    d.set_selection_mask_owned(Some(s));
    d
}

#[test]
fn handles_follow_the_outline_not_the_ink_or_the_layer() {
    let mut d = sample();
    let start = d.begin_free_transform().unwrap();
    assert_eq!((start.translate_x, start.translate_y), (3., 5.));
    let b = d.free_transform.as_ref().unwrap().state.bounds;
    assert_eq!((b.width(), b.height()), (9., 8.));
    let orig = d.selection_ant_polygons();
    d.update_free_transform(22., 15., 1., 1., 0.).unwrap();
    assert_ne!(orig, d.selection_ant_polygons());
    let s = d.selection_state();
    assert_eq!(
        (s.bounds_x, s.bounds_y, s.bounds_w, s.bounds_h),
        (22, 15, 9, 8)
    );
    assert_eq!(mask(&d)[at(25, 17)], 0);
    let mut expected = vec![0; W * H];
    expected[at(23, 16)] = RED;
    expected[at(29, 20)] = BLUE;
    expected[at(6, 7)] = GREEN;
    expected[at(54, 39)] = GREEN;
    assert_eq!(pixels(&d), expected);
}

#[test]
fn every_preview_uses_the_same_page_including_through_overlap_and_reset() {
    let mut d = sample();
    let original = d.selected_layer().unwrap().pixels.clone();
    let selected = d.selection_mask.clone().unwrap();
    let history = d.undo_stack.len();
    d.begin_free_transform().unwrap();
    for &(x, y, s, a) in &[
        (30., 18., 1.5, 37.),
        (4., 5., 1., 0.),
        (-90., -30., 0.6, 12.),
        (12., 6., 2.4, 104.),
        (23., 18., 1., 0.),
    ] {
        d.update_free_transform(x, y, s, 1., a).unwrap();
    }
    let mut expected = sample();
    transform(&mut expected, 20., 13., 0.);
    assert_eq!(pixels(&d), pixels(&expected));
    assert_eq!(mask(&d), mask(&expected));
    d.reset_free_transform().unwrap();
    assert!(Arc::ptr_eq(&original, &d.selected_layer().unwrap().pixels));
    assert!(Arc::ptr_eq(&selected, d.selection_mask.as_ref().unwrap()));
    assert!(!d.apply_free_transform(16));
    d.begin_free_transform().unwrap();
    d.update_free_transform(15., 16., 0.8, 2., 18.).unwrap();
    assert!(d.cancel_free_transform());
    assert!(Arc::ptr_eq(&original, &d.selected_layer().unwrap().pixels));
    assert!(Arc::ptr_eq(&selected, d.selection_mask.as_ref().unwrap()));
    assert_eq!(history, d.undo_stack.len());
    assert!(d.selected_layer().unwrap().transform_source.is_none());
}

#[test]
fn undo_and_redo_swap_one_history_entry_with_mask_pixels_and_reusable_lift() {
    let mut d = sample();
    let before = pixels(&d).to_vec();
    let old = mask(&d).to_vec();
    let history = d.undo_stack.len();
    transform(&mut d, 0., 0., 33.);
    let after = pixels(&d).to_vec();
    let new = mask(&d).to_vec();
    assert_ne!(old, new);
    assert_eq!(d.undo_stack.len(), history + 1);
    assert!(d.undo(16));
    assert_eq!(pixels(&d), before);
    assert_eq!(mask(&d), old);
    assert!(d.redo(16));
    assert_eq!(pixels(&d), after);
    assert_eq!(mask(&d), new);
    transform(&mut d, 0., 0., -33.);
    assert_eq!(pixels(&d), before);
    assert_eq!(mask(&d), old);
}

#[test]
fn transparent_area_and_holes_do_not_clear_destination_and_repeated_lifts_reveal_it() {
    let mut d = sample();
    draw(&mut d, 24, 16, BLUE); // red will occlude blue
    draw(&mut d, 26, 17, RED); // inside the hole
    draw(&mut d, 27, 18, BLUE); // transparent part of the selection
    let raw = pixels(&d).to_vec();
    transform(&mut d, 20., 10., 0.);
    assert_eq!(pixels(&d)[at(24, 16)], RED);
    assert_eq!(pixels(&d)[at(26, 17)], RED);
    assert_eq!(pixels(&d)[at(27, 18)], BLUE);
    transform(&mut d, 8., 0., 0.);
    assert_eq!(pixels(&d)[at(24, 16)], BLUE);
    assert_eq!(pixels(&d)[at(27, 18)], BLUE);
    assert_eq!(pixels(&d)[at(35, 18)], 0);
    transform(&mut d, -28., -10., 0.);
    assert_eq!(pixels(&d), raw);
}

#[test]
fn a_new_selection_at_the_same_coordinates_uses_the_current_composite() {
    let mut d = sample();
    draw(&mut d, 27, 18, BLUE);
    transform(&mut d, 20., 10., 0.);
    d.set_selection_mask_owned(Some(mask(&d).to_vec()));
    transform(&mut d, 8., 0., 0.);
    assert_eq!(pixels(&d)[at(27, 18)], 0);
    assert_eq!(pixels(&d)[at(35, 18)], BLUE);
    assert_eq!(pixels(&d)[at(32, 16)], RED);
    let mut restored = reopen(&mut d);
    let raw = pixels(&restored).to_vec();
    transform(&mut restored, 0., 0., 21.);
    transform(&mut restored, 0., 0., -21.);
    assert_eq!(pixels(&restored), raw);
}

#[test]
fn feathered_edges_split_alpha_without_darkening_and_reunite_exactly() {
    let mut d = page();
    let mut m = vec![0; W * H];
    for (i, c) in [1, 64, 128, 193, 255].into_iter().enumerate() {
        m[at(5 + i, 8)] = c;
        draw(&mut d, 5 + i, 8, RED);
    }
    draw(&mut d, 27, 8, BLUE);
    d.set_selection_mask_owned(Some(m.clone()));
    let raw = pixels(&d).to_vec();
    transform(&mut d, 20., 0., 0.);
    for (i, c) in [1u32, 64, 128, 193, 255].into_iter().enumerate() {
        let remaining = pixels(&d)[at(5 + i, 8)];
        assert_eq!(remaining >> 24, 255 - c);
        if c != 255 {
            assert_eq!(remaining & 0xff_ffff, RED & 0xff_ffff);
        }
        let moved = pixels(&d)[at(25 + i, 8)];
        assert_eq!(mask(&d)[at(25 + i, 8)], c as u8);
        if i == 2 {
            assert_eq!(moved, 0xff6c426d);
        } else {
            assert_eq!(moved, (c << 24) | (RED & 0xff_ffff));
        }
    }
    transform(&mut d, -20., 0., 0.);
    assert_eq!(pixels(&d), raw);
    assert_eq!(mask(&d), m);
}

#[test]
fn empty_or_invalid_selection_cannot_transform_the_whole_layer() {
    let mut d = sample();
    let pixels_before = pixels(&d).to_vec();
    for m in [vec![0; W * H], vec![255; 4], rect(15, 9, 8, 9)] {
        d.set_selection_mask_owned(Some(m.clone()));
        assert!(d.begin_free_transform().is_err());
        assert!(!d.free_transform_view().active);
        assert_eq!(pixels(&d), pixels_before);
        assert_eq!(mask(&d), m);
    }
    d.set_selection_mask_owned(None);
    transform(&mut d, 1., 1., 0.);
    assert_eq!(pixels(&d)[at(55, 40)], GREEN);
    assert_eq!(pixels(&d)[at(5, 7)], RED);
}

#[test]
fn quarter_turns_with_odd_even_sides_permute_both_pixels_and_binary_mask() {
    let mut d = sample();
    let raw = pixels(&d).to_vec();
    let old = mask(&d).to_vec();
    for _ in 0..4 {
        transform(&mut d, 0., 0., 90.);
        assert_eq!(mask(&d).iter().filter(|&&p| p != 0).count(), 71);
        assert_eq!(pixels(&d).iter().filter(|&&p| p != 0).count(), 4);
        assert!(
            pixels(&d)
                .iter()
                .all(|&p| [0, RED, GREEN, BLUE].contains(&p))
        );
        assert_eq!(pixels(&d)[at(54, 39)], GREEN);
    }
    assert_eq!(pixels(&d), raw);
    assert_eq!(mask(&d), old);
}

#[test]
fn off_page_selection_survives_save_reopen_and_whole_layer_translation() {
    let mut d = sample();
    transform(&mut d, -20., 0., 0.);
    assert!(d.selection_mask.is_none());
    assert_eq!(pixels(&d).iter().filter(|&&p| p != 0).count(), 2);
    let mut restored = reopen(&mut d);
    transform(&mut restored, 20., 0., 0.);
    assert_eq!(pixels(&restored)[at(4, 6)], RED);
    assert_eq!(pixels(&restored)[at(10, 10)], BLUE);
    assert_eq!(pixels(&restored)[at(26, 7)], GREEN);
    assert_eq!(pixels(&restored)[at(24, 6)], 0);
    assert_eq!(pixels(&restored)[at(30, 10)], 0);
}

#[test]
fn partial_off_page_lift_can_be_adjusted_even_when_ink_is_out_of_view() {
    let mut d = sample();
    let raw = pixels(&d).to_vec();
    let before = mask(&d).to_vec();
    transform(&mut d, -11., 0., 0.);
    assert_eq!(d.selection_state().bounds_w, 1);
    assert!(!pixels(&d).contains(&RED));
    assert!(!pixels(&d).contains(&BLUE));
    transform(&mut d, 11., 0., 0.);
    assert_eq!(pixels(&d), raw);
    assert_eq!(mask(&d), before);
}

#[test]
fn irregular_mask_and_hairline_do_not_accumulate_resampling_between_confirmations() {
    let mut d = page();
    let mut m = rect(7, 7, 33, 33);
    for i in 0..25 {
        draw(&mut d, 11 + i, 35 - i, RED);
        m[at(8 + i, 9)] = 0;
    }
    draw(&mut d, 56, 4, GREEN);
    d.set_selection_mask_owned(Some(m.clone()));
    let raw = pixels(&d).to_vec();
    let mut single = page();
    single
        .selected_layer_mut()
        .unwrap()
        .set_pixels_owned(raw.clone());
    single.set_selection_mask_owned(Some(m.clone()));
    for angle in [13., -4., 30., 8., -41., 19.] {
        transform(&mut d, 0., 0., angle);
        assert!(pixels(&d).iter().all(|p| [0, RED, GREEN].contains(p)));
        assert!(mask(&d).iter().all(|&v| v == 0 || v == 255));
        assert_eq!(pixels(&d)[at(56, 4)], GREEN);
    }
    transform(&mut single, 0., 0., 25.);
    assert_eq!(pixels(&d), pixels(&single));
    assert_eq!(mask(&d), mask(&single));
    transform(&mut d, 0., 0., -25.);
    assert_eq!(pixels(&d), raw);
    assert_eq!(mask(&d), m);
}

#[test]
fn selecting_every_mark_preserves_the_exact_layer_source_and_pivot_on_disk() {
    let mut d = page();
    for x in 20..=40 {
        draw(&mut d, x, 11 + x - 20, RED);
    }
    let before = pixels(&d).to_vec();
    d.set_selection_mask_owned(Some(rect(17, 8, 27, 27)));
    transform(&mut d, 0., 0., 34.);
    let mut saved = reopen(&mut d);
    transform(&mut saved, 0., 0., -34.);
    assert_eq!(pixels(&saved), before);
}

#[test]
fn select_all_is_limited_to_the_page_even_for_a_layer_with_hidden_ink() {
    let mut d = page();
    draw(&mut d, 2, 8, RED);
    draw(&mut d, 40, 12, GREEN);
    transform(&mut d, -9., 0., 0.);
    assert!(!pixels(&d).contains(&RED));
    d.set_selection_mask_owned(Some(vec![255; W * H]));
    transform(&mut d, 3., 0., 0.);
    assert_eq!(pixels(&d)[at(34, 12)], GREEN);
    let mut saved = reopen(&mut d);
    transform(&mut saved, 9., 0., 0.);
    assert_eq!(pixels(&saved)[at(2, 8)], RED);
    assert_eq!(pixels(&saved)[at(43, 12)], GREEN);
    assert_eq!(pixels(&saved).iter().filter(|&&p| p != 0).count(), 2);
}

#[test]
fn the_dragged_outline_matches_a_fresh_full_mask_scan_after_every_step() {
    let mut live = sample();
    let mut reference = page();
    let mut m = mask(&live).to_vec();
    m[at(3, 5)] = 43;
    m[at(5, 9)] = 96;
    live.set_selection_mask_owned(Some(m));
    live.begin_free_transform().unwrap();
    for (x, y, sx, sy, a) in [
        (24., 7., 2.1, 1.2, 52.),
        (-3., -2., 1., 1., 10.),
        (73., 11., 1., 1., 0.),
        (47., 35., 1., 3., 19.),
        (4., 7., 1., 1., 90.),
    ] {
        live.update_free_transform(x, y, sx, sy, a).unwrap();
        reference.set_selection_mask_arc(live.selection_mask.clone());
        let state = |d: &LiveDocument| {
            let s = d.selection_state();
            (
                s.has_selection,
                s.bounds_x,
                s.bounds_y,
                s.bounds_w,
                s.bounds_h,
            )
        };
        assert_eq!(state(&live), state(&reference));
        assert_eq!(
            live.selection_ant_polygons(),
            reference.selection_ant_polygons()
        );
    }
}

#[test]
fn incomplete_or_invalid_lift_falls_back_to_the_visible_rin_layer() {
    let mut d = sample();
    transform(&mut d, 16., 5., 26.);
    let mut project = d.to_project_document();
    let source = project
        .layers
        .last_mut()
        .unwrap()
        .transform_source
        .take()
        .unwrap();
    // The mask, flag and optional ownership bits follow the cut pixels.
    // An invalid extension must not make the ordinary layer unreadable.
    let mut trailing = source.clone();
    trailing.push(0);
    for damaged in [
        source[..source.len() - 1].to_vec(),
        source[..source.len() - 72].to_vec(),
        trailing,
    ] {
        project.layers.last_mut().unwrap().transform_source = Some(damaged);
        let read = decode(&encode(&project).unwrap(), None).unwrap();
        let restored = LiveDocument::from_project_document(read);
        assert!(
            restored
                .selected_layer()
                .unwrap()
                .transform_source
                .is_none()
        );
        assert_eq!(pixels(&restored), pixels(&d));
    }
}

#[test]
fn scaling_a_selection_back_uses_the_original_and_keeps_its_holes() {
    let mut d = sample();
    let before = pixels(&d).to_vec();
    let old = mask(&d).to_vec();
    let change = |doc: &mut LiveDocument, sx: f64, sy: f64| {
        let v = doc.begin_free_transform().unwrap();
        doc.update_free_transform(v.translate_x, v.translate_y, sx, sy, 0.)
            .unwrap();
        assert!(doc.apply_free_transform(16));
    };
    change(&mut d, 2., 0.5);
    assert!(mask(&d).iter().all(|&p| p == 0 || p == 255));
    assert_eq!(pixels(&d)[at(6, 7)], GREEN);
    assert_eq!(pixels(&d)[at(54, 39)], GREEN);
    assert!(pixels(&d).iter().all(|p| [0, RED, GREEN, BLUE].contains(p)));
    change(&mut d, 0.5, 2.);
    assert_eq!(pixels(&d), before);
    assert_eq!(mask(&d), old);
}

#[test]
fn move_tool_drags_only_the_lifted_pixels_and_outline_in_one_undo_step() {
    let mut d = sample();
    let id = d.selected_layer_id.clone();
    let old_pixels = d.selected_layer().unwrap().pixels.clone();
    let old_mask = d.selection_mask.clone().unwrap();
    let history = d.undo_stack.len();
    let mut expected = sample();
    transform(&mut expected, 20., 10., 0.);

    assert!(d.begin_layer_adjust_preview(&id, false));
    assert!(d.update_layer_adjust_preview(3, 2));
    assert!(d.update_layer_adjust_preview(20, 10));
    assert!(!d.free_transform_view().active);
    assert_eq!(d.selection_state().bounds_x, 23);
    assert_eq!(
        d.selection_ant_polygons(),
        expected.selection_ant_polygons()
    );
    assert!(Arc::ptr_eq(
        &old_pixels,
        &d.selected_layer().unwrap().pixels
    ));
    assert_eq!(d.undo_stack.len(), history);
    assert!(d.commit_layer_adjust_preview(16));
    assert_eq!(pixels(&d), pixels(&expected));
    assert_eq!(mask(&d), mask(&expected));
    assert_eq!(d.undo_stack.len(), history + 1);
    assert!(d.undo(16));
    assert_eq!(pixels(&d), old_pixels.as_slice());
    assert_eq!(mask(&d), old_mask.as_slice());
    assert!(d.redo(16));
    assert_eq!(pixels(&d), pixels(&expected));
    assert_eq!(mask(&d), mask(&expected));
}

fn drag(d: &mut LiveDocument, dx: i32, dy: i32, crop: bool) {
    let id = d.selected_layer_id.clone();
    assert!(d.begin_layer_adjust_preview(&id, crop));
    assert!(d.update_layer_adjust_preview(dx, dy));
    let preview = d.composite_argb();
    assert!(d.commit_layer_adjust_preview(16));
    assert_eq!(d.composite_argb(), preview);
}

#[test]
fn move_tool_reuses_the_lift_across_overlaps_and_free_transform() {
    let mut d = sample();
    draw(&mut d, 24, 16, BLUE);
    draw(&mut d, 27, 18, GREEN);
    let original = pixels(&d).to_vec();
    let outline = mask(&d).to_vec();
    drag(&mut d, 20, 10, false);
    assert_eq!(pixels(&d)[at(24, 16)], RED);
    drag(&mut d, 8, 0, false);
    assert_eq!(pixels(&d)[at(24, 16)], BLUE);
    assert_eq!(pixels(&d)[at(27, 18)], GREEN);
    assert_eq!(pixels(&d)[at(35, 18)], 0);
    transform(&mut d, 0., 0., 31.);
    drag(&mut d, -28, -10, false);
    transform(&mut d, 0., 0., -31.);
    assert_eq!(pixels(&d), original);
    assert_eq!(mask(&d), outline);
}

#[test]
fn selection_move_cancel_tap_and_return_to_origin_preserve_history_and_preview() {
    let mut d = sample();
    transform(&mut d, 12., 5., 30.);
    assert!(d.undo(16));
    let id = d.selected_layer_id.clone();
    let original = d.selected_layer().unwrap().pixels.clone();
    let outline = d.selection_mask.clone().unwrap();
    let history = (d.undo_stack.len(), d.redo_stack.len(), d.dirty);
    d.ensure_composite_cache_rgba();
    let before = d.composite_cache_rgba.clone();
    for steps in [
        &[][..],
        &[(5, 1), (10, 20), (0, 0)],
        &[(1, 0), (-73, 5), (11, 8)],
    ] {
        assert!(d.begin_layer_adjust_preview(&id, false));
        for &(x, y) in steps {
            assert!(d.update_layer_adjust_preview(x, y));
            d.ensure_composite_cache_rgba();
            let rgba = d
                .composite_argb()
                .into_iter()
                .flat_map(|v| v.rotate_left(8).to_be_bytes())
                .collect::<Vec<_>>();
            assert_eq!(d.composite_cache_rgba, rgba);
        }
        if steps.last().is_some_and(|&p| p != (0, 0)) {
            assert!(d.cancel_layer_adjust_preview());
        } else {
            assert!(!d.commit_layer_adjust_preview(16));
        }
        d.ensure_composite_cache_rgba();
        assert_eq!(d.composite_cache_rgba, before);
        assert!(Arc::ptr_eq(&original, &d.selected_layer().unwrap().pixels));
        assert!(Arc::ptr_eq(&outline, d.selection_mask.as_ref().unwrap()));
        assert_eq!((d.undo_stack.len(), d.redo_stack.len(), d.dirty), history);
    }
}

#[test]
fn selected_content_stays_recoverable_off_page_and_after_save() {
    let mut d = sample();
    let raw = pixels(&d).to_vec();
    let old_mask = mask(&d).to_vec();
    drag(&mut d, -11, 0, false);
    assert_eq!(d.selection_state().bounds_w, 1);
    assert!(!pixels(&d).contains(&RED));
    drag(&mut d, 11, 0, false);
    assert_eq!(pixels(&d), raw);
    assert_eq!(mask(&d), old_mask);
    drag(&mut d, -22, 0, false);
    assert!(!d.selection_state().has_selection);
    assert!(d.selection_mask.is_none());
    assert!(d.undo(16));
    assert_eq!(mask(&d), old_mask);
    assert!(d.redo(16));
    let mut restored = reopen(&mut d);
    drag(&mut restored, 22, 0, false);
    assert_eq!(pixels(&restored)[at(4, 6)], RED);
    assert_eq!(pixels(&restored)[at(10, 10)], BLUE);
    assert_eq!(pixels(&restored)[at(28, 7)], GREEN);
}

#[test]
fn selection_protects_other_layers_even_if_current_layer_is_locked_or_empty() {
    let mut d = sample();
    d.layers[0].pixels_mut()[at(4, 6)] = BLUE;
    let other = d.layers[0].pixels.clone();
    let ids = d.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
    d.selected_layer_ids = ids.clone();
    d.selected_layer_mut().unwrap().locked = true;
    assert!(!d.begin_layers_adjust_preview(&ids, false));
    d.selected_layer_mut().unwrap().locked = false;
    let original = d.selection_mask.clone();
    for m in [rect(30, 20, 7, 6), vec![0; W * H], vec![255; 12]] {
        d.set_selection_mask_owned(Some(m));
        assert!(!d.begin_layers_adjust_preview(&ids, false));
    }
    assert!(d.layer_adjust_preview.is_none());
    d.set_selection_mask_arc(original);
    assert!(d.begin_layers_adjust_preview(&ids, false));
    assert!(d.update_layer_adjust_preview(20, 10));
    assert_eq!(d.composite_argb()[at(4, 6)], BLUE);
    assert!(d.commit_layer_adjust_preview(16));
    assert!(Arc::ptr_eq(&d.layers[0].pixels, &other));
    assert_eq!(pixels(&d)[at(24, 16)], RED);
    assert_eq!(d.effective_selected_layer_ids(), ids);
}

#[test]
fn move_tool_pointer_preview_cancel_release_and_action_replay_keep_their_target() {
    let dir = std::env::temp_dir().join(format!("misarin-move-selection-{}", std::process::id()));
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("移动选区".into(), W as i64, H as i64, 0)
        .unwrap();
    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    let shared = engine.shared_core();
    let mut expected = sample();
    {
        let mut c = shared.lock().unwrap();
        c.prefs.touch_drawing_enabled = true;
        let d = c.active_doc_mut();
        d.selected_layer_mut()
            .unwrap()
            .set_pixels_arc(std::sync::Arc::clone(
                &expected.selected_layer().unwrap().pixels,
            ));
        d.set_selection_mask_arc(expected.selection_mask.clone());
        d.mark_changed(true);
    }
    let set_id = engine.state().actions.sets[0].id.clone();
    engine
        .create_action(
            set_id,
            "移动选区".into(),
            String::new(),
            ActionLabelColor::Blue,
            true,
        )
        .unwrap();
    let action_id = engine.state().actions.selected_action_id.clone();
    let mut time = 10.;
    let mut pointer = |device, phase, x, y, mods| {
        time += 12.;
        shared
            .lock()
            .unwrap()
            .handle_pointer_event_detailed(phase, x, y, 1., 0., 0., device, mods, time)
    };
    for device in [DEVICE_STYLUS, DEVICE_TOUCH, DEVICE_MOUSE] {
        assert!(pointer(device, POINTER_DOWN, 4., 6., 0).0);
        let (changed, _, overlay) = pointer(device, POINTER_MOVE, 24., 16., 0);
        assert!(changed && overlay);
        {
            let c = shared.lock().unwrap();
            let d = c.active_doc();
            assert_eq!(d.composite_argb()[at(24, 16)], RED);
            assert_eq!(d.composite_argb()[at(6, 7)], GREEN);
            assert_eq!(pixels(d), pixels(&expected));
            assert_eq!(d.selection_state().bounds_x, 23);
            assert!(!d.free_transform_view().active);
        }
        assert!(pointer(device, POINTER_CANCEL, 25., 17., MOD_ALT).0);
        let c = shared.lock().unwrap();
        assert!(c.active_doc().layer_adjust_preview.is_none());
        assert_eq!(mask(c.active_doc()), mask(&expected));
        assert_eq!(pixels(c.active_doc()), pixels(&expected));
    }
    assert!(pointer(DEVICE_STYLUS, POINTER_DOWN, 4., 6., 0).0);
    assert!(pointer(DEVICE_STYLUS, POINTER_MOVE, 14., 16., 0).0);
    assert!(pointer(DEVICE_STYLUS, POINTER_UP, 4., 6., 0).2);
    assert_eq!(mask(shared.lock().unwrap().active_doc()), mask(&expected));

    // Starting outside the outline still targets the active selection.
    // The final position only arrives in UP.
    assert!(pointer(DEVICE_TOUCH, POINTER_DOWN, 30., 20., 0).0);
    assert!(pointer(DEVICE_TOUCH, POINTER_MOVE, 35., 25., 0).0);
    assert!(pointer(DEVICE_TOUCH, POINTER_UP, 49.8, 30.3, 0).0);
    transform(&mut expected, 20., 10., 0.);
    engine.stop_action_recording().unwrap();
    let recorded = {
        let c = shared.lock().unwrap();
        assert_eq!(pixels(c.active_doc()), pixels(&expected));
        assert_eq!(mask(c.active_doc()), mask(&expected));
        assert!(c.active_doc().layer_adjust_preview.is_none());
        let steps = &c.actions.find_action(&action_id).unwrap().steps;
        assert_eq!(steps.len(), 1);
        steps[0].kind.clone()
    };
    let ActionStepKind::Command {
        target,
        params,
        layer_target,
    } = recorded
    else {
        panic!("expected a move command")
    };
    assert_eq!(target, "misarin.canvas_translate_selection");
    engine.undo().unwrap();
    for redo in [false, true] {
        assert!(pointer(DEVICE_MOUSE, POINTER_DOWN, 4., 6., 0).0);
        assert!(pointer(DEVICE_MOUSE, POINTER_MOVE, 14., 16., 0).0);
        assert!(engine.begin_free_transform().is_err());
        assert!(engine.deselect().is_err());
        if redo {
            engine.redo().unwrap();
        } else {
            engine.undo().unwrap();
        }
        pointer(DEVICE_MOUSE, POINTER_UP, 14., 16., 0);
        let c = shared.lock().unwrap();
        let d = c.active_doc();
        assert_eq!(d.selection_state().bounds_x, 3);
        assert!(d.layer_adjust_preview.is_none() && d.active_stroke.is_none());
        assert_eq!(d.redo_stack.len(), 1);
    }
    {
        let mut c = shared.lock().unwrap();
        assert_eq!(c.active_doc().selection_state().bounds_x, 3);
        assert!(matches!(
            execute_action_command(&mut c, &target, &params, layer_target.as_ref()),
            CommandExecOutcome::Completed
        ));
        assert_eq!(pixels(c.active_doc()), pixels(&expected));
        assert_eq!(mask(c.active_doc()), mask(&expected));
        c.active_doc_mut().set_selection_mask_owned(None);
        assert!(matches!(
            execute_action_command(&mut c, &target, &params, layer_target.as_ref()),
            CommandExecOutcome::Failed(_)
        ));
        assert_eq!(pixels(c.active_doc()), pixels(&expected));
        c.active_doc_mut()
            .set_selection_mask_arc(expected.selection_mask.clone());
        assert!(matches!(
            execute_action_command(&mut c, "misarin.canvas_translate_layer", &params, None),
            CommandExecOutcome::Completed
        ));
        assert_eq!(mask(c.active_doc()), mask(&expected));
        assert_eq!(pixels(c.active_doc())[at(26, 17)], GREEN);
    }
    drop(shared);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn explicit_crop_only_discards_the_translated_fragment_outside_the_page() {
    let mut d = page();
    draw(&mut d, 3, 7, RED);
    draw(&mut d, 18, 8, GREEN);
    draw(&mut d, 27, 9, BLUE);
    // Leave a piece of unrelated ink outside the canvas before the selection.
    transform(&mut d, -10., 0., 0.);
    d.set_selection_mask_owned(Some(rect(6, 5, 15, 8)));
    drag(&mut d, -12, 0, true);
    assert!(!pixels(&d).contains(&GREEN));
    assert_eq!(pixels(&d)[at(5, 9)], BLUE);
    let mut saved = reopen(&mut d);
    drag(&mut saved, 10, 0, false);
    assert_eq!(pixels(&saved)[at(3, 7)], RED);
    assert!(!pixels(&saved).contains(&GREEN));
    assert_eq!(pixels(&saved)[at(15, 9)], BLUE);
    assert!(d.undo(16));
    assert_eq!(pixels(&d)[at(8, 8)], GREEN);
    assert_eq!(pixels(&d)[at(17, 9)], BLUE);
}

#[test]
fn cropped_selection_never_lifts_the_destination_on_a_second_drag() {
    let mut d = page();
    draw(&mut d, 12, 7, RED);
    draw(&mut d, 18, 8, BLUE);
    draw(&mut d, 3, 8, GREEN);
    draw(&mut d, 4, 7, GREEN);
    d.set_selection_mask_owned(Some(rect(10, 6, 11, 4)));
    drag(&mut d, -15, 0, true);
    assert_eq!(pixels(&d)[at(3, 8)], BLUE);
    drag(&mut d, 15, 0, true);
    assert_eq!(pixels(&d)[at(3, 8)], GREEN);
    assert_eq!(pixels(&d)[at(4, 7)], GREEN);
    assert_eq!(pixels(&d)[at(18, 8)], BLUE);
    assert_eq!(pixels(&d)[at(19, 7)], 0);
    assert!(!pixels(&d).contains(&RED));
}

#[test]
fn clipped_feathered_fragment_keeps_its_own_alpha_across_save_and_later_moves() {
    let mut d = page();
    draw(&mut d, 8, 8, RED);
    draw(&mut d, 17, 8, RED);
    draw(&mut d, 2, 8, BLUE);
    let mut m = rect(6, 6, 15, 6);
    m[at(17, 8)] = 128;
    d.set_selection_mask_owned(Some(m));
    drag(&mut d, -15, 0, true);
    assert_eq!(mask(&d)[at(2, 8)], 128);
    assert_eq!(pixels(&d)[at(2, 8)], 0xff6c426d);
    assert_eq!(pixels(&d)[at(17, 8)], 0x7fd84020);
    let mut saved = reopen(&mut d);
    drag(&mut saved, -8, 0, false);
    saved = reopen(&mut saved);
    drag(&mut saved, 8, 0, false);
    assert_eq!(pixels(&saved), pixels(&d));
    transform(&mut d, 20., 0., 0.);
    assert_eq!(pixels(&d)[at(2, 8)], BLUE);
    assert_eq!(pixels(&d)[at(22, 8)], 0x80d84020);
    assert_eq!(pixels(&d)[at(8, 8)], 0);
    assert!(d.undo(16));
    assert!(d.redo(16));
    drag(&mut d, -20, 0, true);
    assert_eq!(pixels(&d)[at(2, 8)], 0xff6c426d);
}

#[test]
fn clipped_rotation_can_be_dragged_without_changing_its_raster_or_outline() {
    let mut d = sample();
    transform(&mut d, 0., 0., 21.);
    drag(&mut d, -6, 2, true);
    let before = pixels(&d).to_vec();
    let outline = mask(&d).to_vec();
    drag(&mut d, 22, 0, false);
    for y in 0..H {
        for x in 0..18 {
            assert_eq!(mask(&d)[at(x + 22, y)], outline[at(x, y)]);
            let px = before[at(x, y)];
            if px == RED || px == BLUE {
                assert_eq!(pixels(&d)[at(x + 22, y)], px);
            }
        }
    }
    drag(&mut d, -22, 0, false);
    assert_eq!(pixels(&d), before);
    assert_eq!(mask(&d), outline);
}

#[test]
fn dragging_a_rotated_selection_preserves_every_landing_and_mask_cell() {
    // A half-cell pivot and exact angular ties must not round differently
    // because the cursor crossed into another part of the canvas.
    for (angle, w, h, partial) in [
        (90., 21, 22, false),
        (45., 23, 25, false),
        (60., 24, 25, true),
        (120., 21, 25, false),
        (135., 24, 22, true),
        (150., 23, 25, false),
        (315., 23, 22, false),
    ] {
        const N: usize = 101;
        let mut d = LiveDocument::new("旋转后移动", N as u32, N as u32, 0);
        let mut selection = vec![0; N * N];
        let layer = d.selected_layer_mut().unwrap().pixels_mut();
        if partial {
            layer[0] = BLUE;
        }
        for y in 0..h {
            for x in 0..w {
                let i = (34 + y) * N + 30 + x;
                if (x, y) != (4, 2) {
                    selection[i] = 255;
                }
                if x + y == 19
                    || (y == 9 && x <= 11)
                    || (y == 15 && x == 4)
                    || ((8..=11).contains(&x) && (4..=6).contains(&y))
                {
                    layer[i] = RED;
                }
            }
        }
        d.set_selection_mask_owned(Some(selection));
        transform(&mut d, 0., 0., angle);
        let ink = pixels(&d).to_vec();
        let outline = mask(&d).to_vec();
        let mut previous = (0, 0);
        for (x, y) in [(-13, -12), (27, 9), (15, 10), (-32, 0), (0, 0)] {
            drag(&mut d, x - previous.0, y - previous.1, false);
            previous = (x, y);
            for (i, (&p, &a)) in pixels(&d).iter().zip(mask(&d)).enumerate() {
                let u = (i % N) as i32 - x;
                let v = (i / N) as i32 - y;
                let (expected, coverage) = if i == 0 && partial {
                    (BLUE, 0)
                } else if (0..N as i32).contains(&u) && (0..N as i32).contains(&v) {
                    let j = v as usize * N + u as usize;
                    (if j == 0 { 0 } else { ink[j] }, outline[j])
                } else {
                    (0, 0)
                };
                assert_eq!((p, a), (expected, coverage), "{angle}° ({x},{y}) pixel {i}");
            }
        }
    }
}
