//! Exercise gap closing through the public bucket, with binary ink and AA off
//! so every paper pixel must belong to exactly one side of a predicted seam.
use misa_rin_engine::api::bucket_fill::flood_fill_in_place;

const W: usize = 41;
const H: usize = 37;
const INK: u32 = 0xff00_0000;
const PAINT: u32 = 0xff64_abdc;

fn drawing(ink: impl Fn(usize, usize) -> bool) -> Vec<u32> {
    (0..W * H)
        .map(|i| if ink(i % W, i / W) { INK } else { 0 })
        .collect()
}

fn fill(art: &[u32], x: usize, y: usize, gap: i32) -> Vec<u32> {
    let mut out = art.to_vec();
    flood_fill_in_place(
        out.as_mut_ptr() as usize,
        W as i32,
        H as i32,
        None,
        x as i32,
        y as i32,
        PAINT,
        None,
        true,
        0,
        gap,
        None,
        None,
        0,
    );
    out
}

#[test]
fn offset_facing_tips_separate_both_sides_without_leaving_a_blank_seam() {
    // Two vertical strokes, offset by two pixels where they almost meet.
    let art = drawing(|x, y| (x == 19 && y <= 14) || (x == 21 && y >= 21));
    assert_eq!(fill(&art, 8, 18, 0)[18 * W + 32], PAINT);
    let left = fill(&art, 8, 18, 9);
    let right = fill(&art, 32, 18, 9);
    assert_eq!(left[18 * W + 32], 0);
    assert_eq!(right[18 * W + 8], 0);
    for i in 0..art.len() {
        if art[i] == INK {
            assert_eq!((left[i], right[i]), (INK, INK));
        } else {
            assert!(
                matches!((left[i], right[i]), (0, PAINT) | (PAINT, 0)),
                "unclaimed or double-painted paper at ({}, {})",
                i % W,
                i / W
            );
        }
    }
}

#[test]
fn an_interrupted_arch_follows_the_tip_tangents_instead_of_the_chord() {
    // Both drawings end at (10, 18) and (30, 18). Flipping the slanted
    // strands reverses the bow without moving either endpoint.
    for upward in [true, false] {
        let art = drawing(|x, y| {
            let dx = x.abs_diff(20);
            dx >= 10 && y == if upward { 8 + dx } else { 28 - dx }
        });
        let out = fill(&art, 20, 30, 20);
        assert_eq!(out[10 * W + 20], 0);
        assert_eq!(out[26 * W + 20], PAINT);
        // Points two pixels above and below the chord must lie on the
        // same side of the arc. A straight bridge would split them.
        for y in [16, 20] {
            assert_eq!(out[y * W + 20], if upward { PAINT } else { 0 });
        }
    }
}

#[test]
fn straight_break_respects_the_number_of_missing_pixels() {
    let art = drawing(|x, y| y == 18 && !(19..23).contains(&x));
    for gap in [0, 1, 3] {
        assert_eq!(fill(&art, 20, 8, gap)[28 * W + 20], PAINT);
    }
    assert_eq!(fill(&art, 20, 8, 4)[28 * W + 20], 0);
}

#[test]
fn a_stem_pointing_at_a_continuous_wall_completes_a_t_junction() {
    let art = drawing(|x, y| y == 7 || (x == 20 && y >= 12));
    assert_eq!(fill(&art, 8, 25, 3)[25 * W + 32], PAINT);
    let out = fill(&art, 8, 25, 4);
    assert_eq!(out[9 * W + 16], PAINT);
    assert_eq!(out[25 * W + 32], 0);
    assert_eq!(out[4 * W + 8], 0);
}

#[test]
fn the_narrow_waist_of_a_closed_lock_of_hair_is_not_a_break() {
    // The outline bends inward until just three pixels of paper remain.
    // There is no stroke ending anywhere along this waist.
    let art = drawing(|x, y| {
        let radius = 2 + y.abs_diff(18).min(7);
        (3..=33).contains(&y)
            && (x.abs_diff(20) == radius || (matches!(y, 3 | 33) && x.abs_diff(20) <= radius))
    });
    let out = fill(&art, 20, 8, 8);
    assert_eq!(out[18 * W + 20], PAINT);
    assert_eq!(out[27 * W + 20], PAINT);
    assert_eq!(out[18 * W + 8], 0);
}

#[test]
fn nearby_parallel_tips_do_not_seal_the_end_of_a_channel() {
    // Both tips point down. A sideways bridge would trap the seed.
    let art = drawing(|x, y| matches!(x, 18 | 22) && y <= 28);
    let out = fill(&art, 20, 18, 8);
    assert_eq!(out[3 * W + 20], PAINT);
    assert_eq!(out[33 * W + 20], PAINT);
    assert_eq!(out[18 * W + 8], PAINT);
}

#[test]
fn a_row_of_isolated_specks_has_no_direction_to_extrapolate() {
    let art = drawing(|x, y| x == 20 && y % 4 == 0);
    let out = fill(&art, 8, 18, 6);
    for (i, &ink) in art.iter().enumerate() {
        assert_eq!(out[i], if ink == INK { INK } else { PAINT });
    }
}
