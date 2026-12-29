//! Regression tests for the selection-aware free transform transaction.
use misa_rin_core::document::LiveDocument;
use misa_rin_formats::rin::{decode, encode};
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
