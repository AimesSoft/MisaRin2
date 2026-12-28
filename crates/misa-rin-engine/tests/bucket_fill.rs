use misa_rin_engine::api::bucket_fill::{flood_fill_in_place, flood_fill_patch};

const RED: u32 = 0xffff_0000;
const GREEN: u32 = 0xff00_ff00;
const BLACK: u32 = 0xff00_0000;
const WHITE: u32 = 0xffff_ffff;

fn row(pixels: &[u32], tolerance: i32, aa: i32) -> Vec<u32> {
    let mut out = pixels.to_vec();
    flood_fill_in_place(
        out.as_mut_ptr() as usize,
        pixels.len() as i32,
        1,
        None,
        0,
        0,
        RED,
        None,
        true,
        tolerance,
        0,
        None,
        None,
        aa,
    );
    out
}

#[test]
fn tolerance_uses_visible_colour_and_stays_relative_to_the_seed() {
    let transparent = [0x00ff_00ff, 0x0000_ffff, 0, BLACK, 0];
    assert_eq!(row(&transparent, 0, 0), [RED, RED, RED, BLACK, 0]);
    let dark = [0xff00_0000, 0xff08_0000, 0xff10_0000, 0xff10_0000];
    assert_eq!(row(&dark, 8, 0), [RED, RED, dark[2], dark[3]]);
    let faint = [0x1000_0000, 0x10ff_ffff, WHITE, 0];
    assert_eq!(row(&faint, 15, 0), [RED, faint[1], WHITE, 0]);
    assert_eq!(row(&faint, 16, 0), [RED, RED, WHITE, 0]);
    assert_eq!(row(&faint, 255, 0), [RED; 4]);
}

#[test]
fn no_halo_or_solid_line_loss_even_with_antialias_off() {
    let ink = [
        0,
        0x1000_0000,
        0x8000_0000,
        0xf400_0000,
        BLACK,
        0x7000_0000,
        0,
    ];
    for level in [0, 2, 5, 9] {
        assert_eq!(
            row(&ink, 0, level),
            [RED, 0xffef_0000, 0xff7f_0000, 0xff0b_0000, BLACK, ink[5], 0]
        );
        assert_eq!(row(&[0, BLACK, 0], 244, level), [RED, BLACK, 0]);
    }
}

#[test]
fn opaque_backing_is_replaced_without_destroying_coloured_ink() {
    // 25% / 75% blue over white and the same edge over green.
    for input in [
        [WHITE, 0xffbf_bfff, 0xff40_40ff, 0xff00_00ff, WHITE],
        [GREEN, 0xff00_bf40, 0xff00_40bf, 0xff00_00ff, GREEN],
    ] {
        assert_eq!(
            row(&input, 0, 2),
            [RED, 0xffbf_0040, 0xff40_00bf, 0xff00_00ff, input[4]]
        );
    }
    // Hard-edged grey ink is not a partially covered black stroke.
    let grey = 0xff70_7070;
    assert_eq!(row(&[WHITE, grey, WHITE], 0, 2), [RED, grey, WHITE]);
}

#[test]
fn reference_ink_stays_on_the_reference_layer() {
    let reference = vec![WHITE, 0xffdf_dfdf, 0xff40_4040, BLACK, 0xff40_4040, WHITE];
    let patch = flood_fill_patch(
        6,
        1,
        vec![0; 6],
        Some(reference),
        0,
        0,
        RED,
        None,
        true,
        0,
        0,
        None,
        None,
        2,
    );
    assert_eq!(
        (patch.left, patch.top, patch.width, patch.height),
        (0, 0, 3, 1)
    );
    assert_eq!(patch.pixels, [RED; 3]);
}

#[test]
fn alpha_is_composited_once_with_translucent_paint() {
    let patch = flood_fill_patch(
        4,
        1,
        vec![0, 0x8000_00ff, BLACK, 0],
        None,
        0,
        0,
        0x80ff_0000,
        None,
        true,
        0,
        0,
        None,
        None,
        9,
    );
    assert_eq!(patch.pixels, [0x80ff_0000, 0xc055_00aa]);
}

#[test]
fn disconnected_regions_and_guide_lines_respect_selection() {
    let patch = flood_fill_patch(
        7,
        1,
        vec![0, GREEN, GREEN, GREEN, 0, BLACK, 0],
        None,
        0,
        0,
        RED,
        None,
        false,
        0,
        64,
        Some(vec![255, 255, 0, 255, 255, 255, 0]),
        Some(vec![GREEN]),
        9,
    );
    assert_eq!(patch.pixels, [RED, RED, GREEN, RED, RED]);
    let untouched = flood_fill_patch(
        3,
        1,
        vec![0, 0x8000_0000, BLACK],
        None,
        0,
        0,
        RED,
        None,
        true,
        0,
        0,
        Some(vec![0, 1, 1]),
        None,
        9,
    );
    assert!(untouched.pixels.is_empty());
}

#[test]
fn only_the_inner_steps_are_smoothed_on_a_hard_diagonal() {
    let w = 15;
    let input: Vec<_> = (0..w * w)
        .map(|i| if i % w + i / w < w { WHITE } else { BLACK })
        .collect();
    for level in [0, 2, 5, 9] {
        let mut out = input.clone();
        flood_fill_in_place(
            out.as_mut_ptr() as usize,
            w,
            w,
            None,
            0,
            0,
            RED,
            None,
            true,
            0,
            0,
            None,
            None,
            level,
        );
        let middle = (w * w / 2) as usize;
        assert_eq!(out[middle - 1], RED);
        assert_eq!(out[middle], if level == 0 { RED } else { 0xff7f_0000 });
        for (i, &c) in input.iter().enumerate() {
            if c == BLACK {
                assert_eq!(out[i], BLACK);
            }
            assert_eq!(out[i] >> 24, 255);
        }
        // The same boundary supplied by a different layer must not punch
        // a row of translucent pixels into the new backing.
        let mut under = vec![0; input.len()];
        flood_fill_in_place(
            under.as_mut_ptr() as usize,
            w,
            w,
            Some(input.clone()),
            0,
            0,
            RED,
            None,
            true,
            0,
            0,
            None,
            None,
            level,
        );
        for (i, &c) in input.iter().enumerate() {
            assert_eq!(under[i], if c == BLACK { 0 } else { RED });
        }
    }
}

#[test]
fn gap_and_selection_do_not_turn_an_inner_ramp_into_a_passage() {
    let w = 31usize;
    let mut pixels = vec![0; w * w];
    for y in 0..w {
        if y == 15 {
            continue;
        }
        pixels[y * w + 14] = 0x8000_0000;
        pixels[y * w + 15] = BLACK;
        pixels[y * w + 16] = 0x8000_0000;
    }
    let mut selection = vec![255; w * w];
    selection[14] = 0;
    for gap in [0, 1, 4] {
        let mut out = pixels.clone();
        flood_fill_in_place(
            out.as_mut_ptr() as usize,
            w as i32,
            w as i32,
            None,
            0,
            0,
            RED,
            None,
            true,
            0,
            gap,
            Some(selection.clone()),
            None,
            9,
        );
        assert_eq!(out[14], pixels[14]);
        assert_eq!(out[12 * w + 14], 0xff7f_0000);
        assert_eq!(out[12 * w + 15], BLACK);
        assert_eq!(
            out[12 * w + 16],
            if gap == 0 {
                0xff7f_0000
            } else {
                pixels[12 * w + 16]
            }
        );
        assert_eq!(out[w - 1], if gap == 0 { RED } else { 0 });
    }
}

#[test]
fn swallowing_a_binary_guide_keeps_its_hard_silhouette() {
    let w = 25;
    // A one-pixel eight-connected diamond. Every side touches the fill,
    // but its four tips are connected to the rest only diagonally.
    let radius = |i: i32| (i % w - 12).abs() + (i / w - 12).abs();
    let input: Vec<_> = (0..w * w)
        .map(|i| if radius(i) == 8 { GREEN } else { 0 })
        .collect();
    for level in [0, 2, 5, 9] {
        let mut out = input.clone();
        let rect = flood_fill_in_place(
            out.as_mut_ptr() as usize,
            w,
            w,
            None,
            12,
            12,
            RED,
            None,
            true,
            0,
            0,
            None,
            Some(vec![GREEN]),
            level,
        );
        assert_eq!(
            (rect.left, rect.top, rect.width, rect.height),
            (4, 4, 17, 17)
        );
        for (i, &p) in out.iter().enumerate() {
            assert_eq!(p, if radius(i as i32) <= 8 { RED } else { 0 });
        }
    }
}

#[test]
fn swallow_recolours_every_outer_sample_and_opaques_only_the_fill_side() {
    let input = [
        0,
        0x0100_ff00,
        0x8000_ff00,
        0xfe00_ff00,
        GREEN,
        0xc000_ff00,
        0x0800_ff00,
        0x0100_ff00,
        0x0000_ff00,
        GREEN,
    ];
    for (level, tolerance) in [(0, 0), (2, 12), (5, 244), (9, 0)] {
        let mut out = input;
        let rect = flood_fill_in_place(
            out.as_mut_ptr() as usize,
            input.len() as i32,
            1,
            None,
            0,
            0,
            RED,
            None,
            true,
            tolerance,
            0,
            None,
            Some(vec![GREEN]),
            level,
        );
        assert_eq!(rect.width, 8);
        assert_eq!(
            out,
            [
                RED,
                RED,
                RED,
                RED,
                RED,
                0xc0ff_0000,
                0x08ff_0000,
                0x01ff_0000,
                0x0000_ff00,
                GREEN,
            ]
        );
    }
}

#[test]
fn swallowed_soft_guide_needs_no_solid_pixel_and_respects_fill_direction() {
    let source = [0, 0x2000_ff00, 0x9000_ff00, 0x9000_ff00, 0x2000_ff00, 0];
    for start in [0, 5] {
        let mut out = source;
        flood_fill_in_place(
            out.as_mut_ptr() as usize,
            6,
            1,
            None,
            start,
            0,
            RED,
            None,
            true,
            244,
            0,
            None,
            Some(vec![GREEN]),
            2,
        );
        if start == 5 {
            out.reverse();
        }
        assert_eq!(out, [RED, RED, RED, 0x90ff_0000, 0x20ff_0000, 0]);
    }
}

#[test]
fn flattened_guide_replaces_the_ink_not_the_paper() {
    let source = [
        WHITE,
        0xffff_bfbf,
        0xffff_4040,
        RED,
        0xffff_4040,
        0xffff_bfbf,
        WHITE,
    ];
    let patch = flood_fill_patch(
        7,
        1,
        source.to_vec(),
        None,
        0,
        0,
        GREEN,
        None,
        true,
        0,
        0,
        None,
        Some(vec![RED]),
        2,
    );
    assert_eq!(
        patch.pixels,
        [GREEN, GREEN, GREEN, GREEN, 0xff40_ff40, 0xffbf_ffbf]
    );
    let patch = flood_fill_patch(
        7,
        1,
        vec![0; 7],
        Some(source.to_vec()),
        0,
        0,
        GREEN,
        None,
        true,
        0,
        0,
        None,
        Some(vec![RED]),
        2,
    );
    assert_eq!(
        patch.pixels,
        [GREEN, GREEN, GREEN, GREEN, 0xbf00_ff00, 0x4000_ff00]
    );
}

#[test]
fn swallow_does_not_cross_a_selection_break_or_follow_another_guide() {
    let mut pixels = [0, 0x40ff_0000, RED, 0x80ff_0000, GREEN, 0x8000_ff00, 0];
    flood_fill_in_place(
        pixels.as_mut_ptr() as usize,
        7,
        1,
        None,
        0,
        0,
        WHITE,
        None,
        true,
        0,
        0,
        None,
        Some(vec![RED, GREEN]),
        9,
    );
    assert_eq!(
        pixels,
        [WHITE, WHITE, WHITE, 0x80ff_ffff, GREEN, 0x8000_ff00, 0]
    );

    let mut pixels = [0, 0x40ff_0000, RED, 0x80ff_0000, 0x20ff_0000, 0];
    flood_fill_in_place(
        pixels.as_mut_ptr() as usize,
        6,
        1,
        None,
        0,
        0,
        WHITE,
        None,
        true,
        0,
        0,
        Some(vec![255, 255, 255, 0, 255, 255]),
        Some(vec![RED]),
        9,
    );
    assert_eq!(pixels, [WHITE, WHITE, WHITE, 0x80ff_0000, 0x20ff_0000, 0]);
}

#[test]
fn turning_swallow_on_after_an_ordinary_fill_removes_the_old_fringe() {
    let paint = 0xff93_4c21;
    let mut out = [0, 0x21ff_0000, 0xe6ff_0000, RED, 0x79ff_0000, 0];
    let bucket = |pixels: &mut [u32], swallow| {
        flood_fill_in_place(
            pixels.as_mut_ptr() as usize,
            6,
            1,
            None,
            0,
            0,
            paint,
            None,
            true,
            0,
            0,
            None,
            swallow,
            2,
        )
    };
    bucket(&mut out, None);
    assert_eq!(out[2], 0xfff4_0703); // rounded red ink over the new backing
    bucket(&mut out, Some(vec![RED]));
    assert_eq!(out, [paint, paint, paint, paint, 0x7993_4c21, 0]);
    assert_eq!(bucket(&mut out, Some(vec![RED])).width, 0);
}

#[test]
fn transparent_bucket_fill_erases_solid_and_swallowed_guide_without_black_stain() {
    // 25% / 75% blue line over white backing: erasing the white backing keeps blue ink transparency.
    let mut ramp = [WHITE, 0xffbf_bfff, 0xff40_40ff, 0xff00_00ff, WHITE];
    flood_fill_in_place(
        ramp.as_mut_ptr() as usize,
        ramp.len() as i32,
        1,
        None,
        0,
        0,
        0,
        None,
        true,
        0,
        0,
        None,
        None,
        2,
    );
    assert_eq!(ramp[0], 0);
    assert_eq!(ramp[3], 0xff00_00ff);
    assert_eq!(ramp[4], WHITE);
    assert_eq!(ramp[1] & 0x00ff_ffff, 0x0000_00ff);
    assert_eq!(ramp[2] & 0x00ff_ffff, 0x0000_00ff);
    assert!(ramp[1] >> 24 > 0 && (ramp[1] >> 24) < (ramp[2] >> 24));

    // With swallow_colors enabled, erasing must clear swallowed guide pixels to transparent instead of black.
    let mut with_guide = [GREEN, GREEN, RED, 0x80ff_0000, 0];
    flood_fill_in_place(
        with_guide.as_mut_ptr() as usize,
        with_guide.len() as i32,
        1,
        None,
        0,
        0,
        0,
        None,
        true,
        0,
        0,
        None,
        Some(vec![RED]),
        0,
    );
    assert_eq!(with_guide, [0, 0, 0, 0, 0]);
}
