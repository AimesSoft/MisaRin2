use misa_rin_engine::api::bucket_fill::{
    enclose_fill_patch, CrossReference, EncloseOptions, EncloseTarget,
};

const W: usize = 48;
const H: usize = 32;
const INK: u32 = 0xff00_0000;
const WHITE: u32 = 0xffff_ffff;
const FILL: u32 = 0xffe9_9854;

fn options() -> EncloseOptions {
    EncloseOptions {
        target: EncloseTarget::WhiteOrTransparent,
        tolerance: 0,
        gap: 0,
        expand: 0,
        antialias: 0,
        canvas_edge: true,
    }
}

fn outline(p: &mut [u32], x: usize, y: usize, w: usize, h: usize, color: u32) {
    for row in [y, y + h - 1] {
        p[row * W + x..row * W + x + w].fill(color);
    }
    for row in y..y + h {
        p[row * W + x] = color;
        p[row * W + x + w - 1] = color;
    }
}

fn scope(left: usize, top: usize, right: usize, bottom: usize) -> Vec<u8> {
    let mut s = vec![0; W * H];
    for y in top..bottom {
        s[y * W + left..y * W + right].fill(255);
    }
    s
}

fn run(p: &[u32], reference: Option<&[u32]>, s: &[u8], opts: EncloseOptions) -> Vec<u32> {
    let patch = enclose_fill_patch(W, p.to_vec(), reference, s, FILL, opts, |_| true);
    let mut out = p.to_vec();
    let w = patch.width as usize;
    if w > 0 {
        for (r, row) in patch.pixels.chunks_exact(w).enumerate() {
            let first = (patch.top as usize + r) * W + patch.left as usize;
            out[first..first + w].copy_from_slice(row);
        }
    }
    out
}

#[test]
fn the_lasso_is_an_exit_not_an_extra_wall() {
    let mut p = vec![0; W * H];
    for x in [4, 17, 31] {
        outline(&mut p, x, 6, 11, 19, INK);
    }
    let mut s = scope(2, 3, 37, 28);
    // A lasso may be encoded by any non-zero value.
    for v in &mut s {
        *v = u8::from(*v != 0);
    }
    let out = run(&p, None, &s, options());
    assert_eq!(out[10 * W + 8], FILL);
    assert_eq!(out[10 * W + 23], FILL);
    assert_eq!(out[10 * W + 34], 0);
    assert_eq!(out[10 * W + 16], 0);
    assert_eq!(out.iter().filter(|&&v| v == FILL).count(), 2 * 9 * 17);
}

#[test]
fn gap_closes_only_the_requested_width_and_keeps_small_cells() {
    for width in 1..=5 {
        let mut p = vec![0; W * H];
        outline(&mut p, 9, 5, 28, 22, INK);
        p[5 * W + 20..5 * W + 20 + width].fill(0);
        outline(&mut p, 1, 11, 3, 3, INK);
        for gap in [width - 1, width] {
            let out = run(
                &p,
                None,
                &scope(0, 0, 46, 30),
                EncloseOptions {
                    gap: gap as u8,
                    ..options()
                },
            );
            assert_eq!(
                out[14 * W + 20],
                if gap == width { FILL } else { 0 },
                "gap {gap}, opening {width}"
            );
            assert_eq!(out[3 * W + 20], 0);
            assert_eq!(out[12 * W + 2], FILL);
        }
    }
}

#[test]
fn real_canvas_edge_can_complete_a_shape_but_blank_paper_stays_blank() {
    let mut p = vec![WHITE; W * H];
    let s = scope(0, 0, W, H);
    assert_eq!(run(&p, None, &s, options()), p);
    outline(&mut p, 13, 8, 20, H - 8, INK);
    p[(H - 1) * W + 14..(H - 1) * W + 32].fill(WHITE);
    for gap in [0, 4, 20] {
        let opt = EncloseOptions { gap, ..options() };
        let out = run(&p, None, &s, opt);
        assert_eq!(out[(H - 1) * W + 22], FILL);
        assert_eq!(out[21 * W + 22], FILL);
        assert_eq!(out[W + 10], WHITE);
        assert_eq!(out[(H - 1) * W + 8], WHITE);
        let open = run(
            &p,
            None,
            &s,
            EncloseOptions {
                canvas_edge: false,
                ..opt
            },
        );
        assert_eq!(open, p);
    }
}

#[test]
fn a_single_open_line_and_a_tight_crop_do_not_create_a_fill() {
    let mut p = vec![0; W * H];
    p[W + 3..2 * W - 4].fill(INK);
    for gap in [0, 10, 20, 64] {
        let out = run(
            &p,
            None,
            &scope(0, 0, W, H),
            EncloseOptions { gap, ..options() },
        );
        assert!(out == p, "single open line, gap {gap}");
    }
}

#[test]
fn reference_lines_back_a_continuous_flat_without_copying_the_ink() {
    let mut reference = vec![WHITE; W * H];
    outline(&mut reference, 6, 6, 35, 20, INK);
    for y in 7..25 {
        reference[y * W + 20..y * W + 24].fill(INK);
    }
    let mut p = vec![0; W * H];
    p[13 * W + 10] = 0xff00_aaff;
    let out = run(&p, Some(&reference), &scope(2, 2, W - 2, H - 2), options());
    assert!(out[12 * W + 7..12 * W + 40].iter().all(|&c| c == FILL));
    assert_eq!(out[13 * W + 10], p[13 * W + 10]);
    assert_eq!(out[12 * W + 5], 0);
    assert!(!out.contains(&INK));
}

#[test]
fn excluded_background_is_not_mistaken_for_ink() {
    for (base, island, target) in [
        (WHITE, 0, EncloseTarget::Transparent),
        (0, WHITE, EncloseTarget::White),
    ] {
        let mut reference = vec![base; W * H];
        for y in 10..20 {
            reference[y * W + 10..y * W + 20].fill(island);
        }
        let out = run(
            &vec![0; W * H],
            Some(&reference),
            &scope(2, 2, W - 2, H - 2),
            EncloseOptions {
                target,
                ..options()
            },
        );
        assert_eq!(out.iter().filter(|&&p| p == FILL).count(), 100);
        assert_eq!(out[14 * W + 14], FILL);
    }
}

#[test]
fn tolerance_selects_an_off_white_paper_but_keeps_the_original_ink() {
    let mut p = vec![0xfff0_faff; W * H];
    outline(&mut p, 6, 6, 35, 20, INK);
    let s = scope(2, 2, W - 2, H - 2);
    assert_eq!(
        run(
            &p,
            None,
            &s,
            EncloseOptions {
                tolerance: 14,
                ..options()
            }
        ),
        p
    );
    let out = run(
        &p,
        None,
        &s,
        EncloseOptions {
            tolerance: 15,
            ..options()
        },
    );
    assert_eq!(out[10 * W + 20], FILL);
    assert_eq!(out[6 * W + 20], INK);
    assert_eq!(out[5 * W + 20], p[5 * W + 20]);
}

#[test]
fn antialiased_white_and_transparent_ink_keep_their_inside_slope() {
    for (base, fringe) in [(WHITE, 0xff7f_7f7f), (0, 0x8000_0000)] {
        let mut p = vec![base; W * H];
        outline(&mut p, 9, 4, 26, 24, fringe);
        outline(&mut p, 10, 5, 24, 22, INK);
        outline(&mut p, 11, 6, 22, 20, fringe);
        let out = run(&p, None, &scope(2, 2, W - 2, H - 2), options());
        assert_eq!(out[12 * W + 9], fringe);
        assert_eq!(out[12 * W + 10], INK);
        let edge = out[12 * W + 11];
        assert_eq!(edge >> 24, 255);
        for shift in [0, 8, 16] {
            assert!(
                ((edge >> shift) & 255).abs_diff(((FILL >> shift) & 255) / 2) <= 1,
                "inside ramp {edge:08x}"
            );
        }
        assert_eq!(out[12 * W + 12], FILL);
    }
}

#[test]
fn expand_and_contract_are_bounded_by_the_lasso() {
    let mut reference = vec![0; W * H];
    outline(&mut reference, 8, 6, 30, 21, INK);
    let s = scope(6, 3, W - 6, H - 3);
    for (expand, left) in [(-2, 10), (0, 8), (1, 7), (8, 6)] {
        let out = run(
            &vec![0; W * H],
            Some(&reference),
            &s,
            EncloseOptions {
                expand,
                ..options()
            },
        );
        assert_eq!(
            out[15 * W..16 * W].iter().position(|&px| px == FILL),
            Some(left)
        );
    }
}

#[test]
fn malformed_or_tiny_inputs_are_safe() {
    for (w, h) in [(0, 0), (1, 1), (1, 5), (4, 1), (4, 4)] {
        let mut p = vec![0; w * h];
        if !p.is_empty() {
            p[0] = INK
        }
        let out = enclose_fill_patch(
            w,
            p,
            None,
            &vec![255; w * h],
            FILL,
            EncloseOptions {
                gap: 64,
                antialias: 9,
                ..options()
            },
            |_| false,
        );
        assert!(out.pixels.is_empty());
    }
    assert!(
        enclose_fill_patch(4, vec![0; 15], None, &[1; 15], FILL, options(), |_| false)
            .pixels
            .is_empty()
    );
    assert!(
        enclose_fill_patch(4, vec![0; 16], Some(&[]), &[1; 16], FILL, options(), |_| {
            false
        })
        .pixels
        .is_empty()
    );
}

#[test]
fn white_hole_in_a_colored_surface_does_not_back_the_entire_surface() {
    let mut reference = vec![0xff32_598d; W * H];
    for y in 10..20 {
        reference[y * W + 10..y * W + 20].fill(WHITE);
    }
    let out = run(
        &vec![0; W * H],
        Some(&reference),
        &scope(2, 2, W - 2, H - 2),
        options(),
    );
    assert_eq!(out.iter().filter(|&&p| p != 0).count(), 100);
}

#[test]
fn antialias_smooths_diagonals_without_expanding_past_the_contour() {
    let mut p = vec![0; W * H];
    for y in 4usize..=26 {
        for x in 4usize..=26 {
            if x.abs_diff(15usize) + y.abs_diff(15usize) == 11 {
                p[y * W + x] = INK;
            }
        }
    }
    let s = scope(1, 1, W - 1, H - 1);
    let binary = run(&p, None, &s, options());
    let smooth = run(
        &p,
        None,
        &s,
        EncloseOptions {
            antialias: 2,
            ..options()
        },
    );
    assert!(binary.iter().all(|&v| v == FILL || v == 0 || v == INK));
    assert!(smooth.iter().any(|&v| (1..255).contains(&(v >> 24))));
    for (&old, &new) in binary.iter().zip(&smooth) {
        if old != FILL {
            assert_eq!(old, new);
        }
    }
}

#[test]
fn cross_hits_one_pixel_strands_once_and_leaves_the_ink_untouched() {
    use misa_rin_engine::api::bucket_fill::CrossFillCache;
    let mut art = vec![WHITE; W * H];
    outline(&mut art, 4, 6, 37, 18, INK);
    for row in 7..23 {
        for x in (6..40).step_by(2) {
            art[row * W + x] = INK;
        }
    }
    let opts = EncloseOptions {
        gap: 20,
        ..options()
    };
    let paper = art.iter().map(|&px| u8::from(opts.accepts(px))).collect();
    let mut stroke = CrossFillCache::default()
        .start(W, paper, opts, true, CrossReference::Current)
        .unwrap();
    assert_eq!(stroke.extend([4., 8.], [4., 21.]), None);
    assert_eq!(
        stroke.extend([-500., 12.], [500., 12.]),
        Some((5, 7, 40, 23))
    );
    assert_eq!(stroke.extend([45., 16.], [1., 16.]), None);
    let patch = stroke.into_patch(&art, FILL);
    assert_eq!((patch.width, patch.height), (35, 16));
    for (i, &p) in patch.pixels.iter().enumerate() {
        assert_eq!(p, if (i % 35) % 2 == 0 { FILL } else { INK });
    }
}

#[test]
fn cross_reuses_only_matching_boundaries_and_keeps_visits_local_to_each_stroke() {
    use misa_rin_engine::api::bucket_fill::CrossFillCache;
    let mut cache = CrossFillCache::default();
    let mut art = vec![WHITE; W * H];
    outline(&mut art, 8, 5, 31, 23, INK);
    let mut chosen = |art: &[u32], gap, ignore| {
        let opts = EncloseOptions { gap, ..options() };
        let paper = art.iter().map(|&px| u8::from(opts.accepts(px))).collect();
        let mut fill = cache
            .start(W, paper, opts, ignore, CrossReference::Above)
            .unwrap();
        fill.extend([10., 10.], [10., 10.]);
        (fill.mask()[10 * W + 10], fill.mask()[0])
    };
    assert_eq!(chosen(&art, 0, true), (255, 0));
    assert_eq!(chosen(&art, 0, true), (255, 0));
    art[5 * W + 25] = WHITE;
    assert_eq!(chosen(&art, 0, true), (0, 0));
    assert_eq!(chosen(&art, 0, false), (255, 255));
    assert_eq!(chosen(&art, 1, true), (255, 0));
    assert_eq!(chosen(&art, 1, true), (255, 0));
}

#[test]
fn cross_recovers_only_bounded_flats_next_to_ink_and_keeps_closed_cells_whole() {
    use misa_rin_engine::api::bucket_fill::CrossFillCache;
    let mut paper = vec![1; W * H];
    let mut flat = vec![0; W * H];
    for y in 6..24 {
        paper[y * W + 12] = 0;
        flat[y * W + 6..y * W + 19].fill(1);
        flat[y * W + 23..y * W + 26].fill(1); // unrelated swatch
        flat[y * W + 31..y * W + 34].fill(1); // partial paint in a closed cell
    }
    for x in 29..=42 {
        paper[5 * W + x] = 0;
        paper[24 * W + x] = 0;
    }
    for y in 6..24 {
        paper[y * W + 29] = 0;
        paper[y * W + 42] = 0;
    }
    let mut cache = CrossFillCache::default();
    let mut pick = |flat, ignore| {
        let mut stroke = cache
            .start_with_flat(
                W,
                paper.clone(),
                options(),
                ignore,
                CrossReference::Above,
                Some(flat),
            )
            .unwrap();
        stroke.extend([15., 15.], [44., 15.]);
        [0, 8, 15, 20, 24, 31, 40].map(|x| stroke.mask()[15 * W + x])
    };
    assert_eq!(pick(flat.clone(), true), [0, 0, 255, 0, 0, 255, 255]);
    assert_eq!(pick(flat.clone(), false), [255; 7]);
    assert_eq!(pick(vec![1; W * H], true), [0, 0, 0, 0, 0, 255, 255]);
    // Even a narrow channel to a canvas exit disqualifies the connected flat.
    for y in 0..6 {
        flat[y * W + 15] = 1;
    }
    assert_eq!(pick(flat, true), [0, 0, 0, 0, 0, 255, 255]);
}

#[test]
fn predicted_divider_stops_an_edge_connected_flat_from_excluding_both_sides() {
    use misa_rin_engine::api::bucket_fill::CrossFillCache;
    let mut paper = vec![1; W * H];
    let mut flat = vec![0; W * H];
    for y in 4..28 {
        if !(14..17).contains(&y) {
            paper[y * W + 20] = 0;
        }
        if (6..26).contains(&y) {
            flat[y * W + 8..(y + 1) * W].fill(1);
        }
    }
    for gap in [2, 3] {
        let mut stroke = CrossFillCache::default()
            .start_with_flat(
                W,
                paper.clone(),
                EncloseOptions { gap, ..options() },
                true,
                CrossReference::Above,
                Some(flat.clone()),
            )
            .unwrap();
        stroke.extend([10., 15.], [41., 15.]);
        assert_eq!(stroke.mask()[12 * W + 15], if gap == 3 { 255 } else { 0 });
        assert_eq!(stroke.mask()[12 * W + 25], 0);
    }
}

#[test]
fn cross_does_not_cover_lower_ink_on_expansion() {
    use misa_rin_engine::api::bucket_fill::CrossFillCache;
    let mut art = vec![WHITE; W * H];
    outline(&mut art, 6, 7, 31, 19, INK);
    let opts = EncloseOptions {
        expand: 1,
        ..options()
    };
    let paper = art.iter().map(|&px| u8::from(opts.accepts(px))).collect();
    let mut fill = CrossFillCache::default()
        .start(W, paper, opts, true, CrossReference::Below)
        .unwrap();
    fill.extend([21., 12.], [21., 12.]);
    let patch = fill.into_patch(&vec![0; W * H], FILL);
    assert_eq!(
        (patch.left, patch.top, patch.width, patch.height),
        (7, 8, 29, 17)
    );
}

#[test]
fn cross_preview_and_commit_shrink_the_same_thin_region() {
    use misa_rin_engine::api::bucket_fill::CrossFillCache;
    let mut art = vec![WHITE; W * H];
    outline(&mut art, 10, 5, 5, 21, INK);
    let mut cache = CrossFillCache::default();
    for (shrink, width) in [(-1, 1), (-2, 0)] {
        let opts = EncloseOptions {
            expand: shrink,
            ..options()
        };
        let paper = art.iter().map(|&px| u8::from(opts.accepts(px))).collect();
        let mut fill = cache
            .start(W, paper, opts, true, CrossReference::Current)
            .unwrap();
        fill.extend([12., 15.], [12., 15.]);
        let shown = &fill.mask()[15 * W..16 * W];
        assert_eq!(shown.iter().filter(|&&m| m != 0).count(), width);
        let patch = fill.into_patch(&art, FILL);
        assert_eq!(patch.width as usize, width);
    }
}
