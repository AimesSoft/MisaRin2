use misa_rin_engine::api::cpu_filters::cpu_filters_apply_filter_rgba_bytes;

const NARROW: u32 = 5;
const EXPAND: u32 = 6;
const CLEAR: [u8; 4] = [0; 4];
const INK: [u8; 4] = [26, 134, 210, 255];

fn apply(input: &[[u8; 4]], width: u32, kind: u32, radius: f32) -> Vec<[u8; 4]> {
    let result = cpu_filters_apply_filter_rgba_bytes(
        input.as_flattened().to_vec(),
        width,
        input.len() as u32 / width,
        kind,
        radius,
        0.0,
        0.0,
        0.0,
    );
    assert_eq!(result.ok, radius.is_finite() && radius > 0.0);
    result.pixels.as_chunks::<4>().0.to_vec()
}

#[test]
fn hundredth_steps_change_coverage_without_darkening_a_thin_line() {
    let line = [[255, 0, 0, 0], INK, CLEAR];
    let mut previous_narrow = 255;
    let mut previous_expand = 0;
    for hundredths in 1..100 {
        let radius = hundredths as f32 / 100.0;
        let narrow = apply(&line, 3, NARROW, radius);
        let expand = apply(&line, 3, EXPAND, radius);
        assert_eq!(&narrow[1][..3], &INK[..3]);
        assert_eq!(&expand[0][..3], &INK[..3]);
        assert_eq!(expand[0], expand[2]);
        assert_eq!(expand[1], INK);
        assert!(narrow[1][3] < previous_narrow);
        assert!(expand[0][3] > previous_expand);
        previous_narrow = narrow[1][3];
        previous_expand = expand[0][3];
    }
    assert_eq!(previous_narrow, 3);
    assert_eq!(previous_expand, 252);
    assert_eq!(apply(&line, 3, NARROW, 1.0), [CLEAR; 3]);
    assert_eq!(apply(&line, 3, EXPAND, 1.0), [INK; 3]);
}

#[test]
fn fractional_pass_weights_both_colors_by_alpha() {
    let edge = [[255, 0, 0, 64], [0, 0, 255, 192]];
    let mixed = [64, 0, 191, 128];
    assert_eq!(apply(&edge, 2, EXPAND, 0.5), [mixed, edge[1]]);
    assert_eq!(apply(&edge, 2, NARROW, 0.5), [edge[0], mixed]);
}

#[test]
fn full_steps_keep_the_square_neighborhood_and_only_the_outer_ring_is_blended() {
    let mut dot = [CLEAR; 49];
    dot[24] = INK;
    let expanded = apply(&dot, 7, EXPAND, 1.25);
    for y in 0usize..7 {
        for x in 0usize..7 {
            let expected = match y.abs_diff(3).max(x.abs_diff(3)) {
                0 | 1 => INK,
                2 => [26, 134, 210, 64],
                _ => CLEAR,
            };
            assert_eq!(expanded[y * 7 + x], expected);
        }
    }
}

#[test]
fn opaque_paper_uses_updated_ink_coverage_at_each_radius() {
    let black = [0, 0, 0, 255];
    let white = [255; 4];
    let gray = [128, 128, 128, 255];
    let dot = [white, white, white, black, white, white, white];
    let stroke = [white, black, black, black, black, black, white];
    assert_eq!(apply(&dot, 7, EXPAND, 2.0), stroke);
    assert_eq!(apply(&stroke, 7, NARROW, 2.0), dot);
    assert_eq!(
        apply(&dot, 7, EXPAND, 1.5),
        [white, gray, black, black, black, gray, white]
    );
    assert_eq!(
        apply(&stroke, 7, NARROW, 1.5),
        [white, white, gray, black, gray, white, white]
    );
}

#[test]
fn zero_and_invalid_radii_are_identity_and_large_values_stop_at_twenty() {
    let mut line = [CLEAR; 43];
    line[21] = INK;
    for kind in [NARROW, EXPAND] {
        for radius in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(apply(&line, 43, kind, radius), line);
        }
    }
    let expanded = apply(&line, 43, EXPAND, 100.0);
    assert_eq!(expanded[0], CLEAR);
    assert_eq!(&expanded[1..42], &[INK; 41]);
    assert_eq!(expanded[42], CLEAR);
    assert_eq!(apply(&expanded, 43, NARROW, 100.0), line);
}
