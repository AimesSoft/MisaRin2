//! Raster-level contract for edge softening. All masks here are generated
//! independently of the offline pencil coverage samples.
use misa_rin_engine::{
    api::cpu_filters::cpu_filters_apply_antialias_rgba as soften,
    cpu_filters::cpu_filters_apply_antialias,
};

const INK: u32 = 0xff00_0000;
const PAPER: u32 = 0xffff_ffff;

fn render(w: u32, h: u32, f: impl Fn(u32, u32) -> u32) -> Vec<u32> {
    (0..w * h).map(|i| f(i % w, i / w)).collect()
}

fn line(w: u32, h: u32) -> Vec<u32> {
    render(w, h, |x, y| if y.abs_diff(3 + x / 5) < 3 { INK } else { 0 })
}

#[test]
fn identity_invalid_sizes_and_preview_are_non_destructive() {
    let (w, h) = (67, 37);
    let original = line(w, h);
    for (a, b, level) in [(w, h, 0), (w + 1, h, 1), (w, 0, 1), (u32::MAX, u32::MAX, 1)] {
        let res = soften(original.clone(), a, b, level, false);
        assert!(!res.ok);
        assert_eq!(res.pixels, original);
    }
    assert_eq!(
        cpu_filters_apply_antialias(std::ptr::null_mut(), 1, 1, 1, 1, 0),
        0
    );
    let preview = soften(original.clone(), w, h, 1, true);
    assert!(preview.ok);
    assert_eq!(preview.pixels, original);
    let res = soften(original.clone(), w, h, 1, false);
    assert!(res.ok);
    assert_ne!(res.pixels, original);
    assert_eq!(
        soften(original.clone(), w, h, 9, false).pixels,
        soften(original, w, h, 999, false).pixels
    );
}

#[test]
fn flat_fields_hidden_rgb_and_single_dots_are_untouched() {
    for (w, h) in [(1, 1), (1, 7), (15, 1), (2, 2), (17, 11), (409, 369)] {
        for mut p in [
            vec![0xc02e_5766; (w * h) as usize],
            render(w, h, |x, y| x * 37 + y * 999),
        ] {
            if w > 5 && h > 5 {
                p[((h / 2) * w + w / 2) as usize] = INK;
            }
            let out = soften(p.clone(), w, h, 1, false);
            assert!(!out.ok, "{w} x {h}");
            assert_eq!(out.pixels, p);
            assert!(!soften(p, w, h, 1, true).ok);
        }
    }
}

#[test]
fn straight_stems_keep_their_weight_and_gaps_stay_open() {
    let (w, h) = (257, 79);
    let mut src = render(w, h, |_, y| {
        if matches!(y,5|8|14..=15|17..=21|39..=63) {
            INK
        } else {
            0
        }
    });
    assert_eq!(soften(src.clone(), w, h, 1, false).pixels, src);
    src.fill(0);
    for (y, x0, x1) in [
        (16, 12, 64),
        (16, 66, 94),
        (17, 97, 139),
        (44, 36, 58),
        (45, 60, 117),
    ] {
        src[y * w as usize + x0..=y * w as usize + x1].fill(INK);
    }
    let dst = soften(src, w, h, 1, false).pixels;
    for (x, y) in [(64, 16), (66, 16), (97, 17), (58, 44), (60, 45)] {
        assert!(dst[y * w as usize + x] >> 24 > 0, "lost a cap near {x},{y}");
    }
    for (x, y) in [(65, 16), (95, 16), (96, 17), (59, 44), (59, 45)] {
        assert!(
            dst[y * w as usize + x] >> 24 < 128,
            "joined two strokes at {x},{y}"
        );
    }
}

#[test]
fn shallow_hairlines_have_continuous_coverage_across_subpixel_steps() {
    let (w, h) = (160, 42);
    let mut src = vec![0; (w * h) as usize];
    for k in 0..6 {
        let start = (14 + k) * w + 7 + 23 * k;
        src[start as usize..(start + 21) as usize].fill(INK);
    }
    let dst = soften(src, w, h, 1, false).pixels;
    for x in 9..139 {
        let coverage: u32 = (12..22).map(|y| dst[(y * w + x) as usize] >> 24).sum();
        assert!(
            (112..=210).contains(&coverage),
            "column {x} has alpha sum {coverage}"
        );
    }
}

#[test]
fn sparse_taper_uses_both_neighbors_and_leaves_dotted_lines_alone() {
    let (w, h) = (87, 65);
    let mut src = vec![0; (w * h) as usize];
    for (x, y) in [
        (13, 37),
        (16, 35),
        (17, 34),
        (19, 33),
        (22, 31),
        (24, 30),
        (25, 29),
        (27, 28),
        (29, 27),
        (32, 25),
        (34, 24),
        (36, 23),
        (38, 22),
        (40, 21),
        (41, 21),
        (43, 20),
        (45, 19),
    ] {
        src[(y * w + x) as usize] = INK;
    }
    for i in 0..11 {
        src[((16 + i) * w + 59 + i * 2) as usize] = INK;
    }
    let dst = soften(src.clone(), w, h, 1, false).pixels;
    for x in 19..=38 {
        let peak = (16..40)
            .map(|y| dst[(y * w + x) as usize] >> 24)
            .max()
            .unwrap();
        assert!(
            (20..128).contains(&peak),
            "discontinuous taper at {x} ({peak})"
        );
    }
    for y in 0..h {
        let end = ((y + 1) * w) as usize;
        let dots = (y * w + 54) as usize..end;
        assert_eq!(&src[dots.clone()], &dst[dots]);
    }
    for op in 1..8 {
        let (a, b) = if op & 4 == 0 { (w, h) } else { (h, w) };
        let turned = soften(transform(&src, w, h, op), a, b, 1, false).pixels;
        assert!(turned == transform(&dst, w, h, op), "direction {op}");
    }
    assert!(!soften(dst, w, h, 1, false).ok);
}

#[test]
fn subpixel_coverage_preserves_hue_and_matches_opaque_export() {
    let (w, h) = (181, 75);
    let src = line(w, h);
    let trans = soften(src.clone(), w, h, 1, false).pixels;
    let flat = soften(
        src.iter()
            .map(|&p| if p == INK { INK } else { PAPER })
            .collect(),
        w,
        h,
        1,
        false,
    )
    .pixels;
    let color = 0xfff5_2166;
    let colored = soften(
        src.iter()
            .map(|&p| if p == INK { color } else { 0x00ff_efcc })
            .collect(),
        w,
        h,
        1,
        false,
    )
    .pixels;
    let mut fractional = 0;
    for i in 0..src.len() {
        let a = trans[i] >> 24;
        assert_eq!(flat[i], INK | ((255 - a) * 0x10101));
        assert_eq!(colored[i] >> 24, a);
        if a > 0 {
            assert_eq!(colored[i] & 0xffffff, color & 0xffffff);
        }
        if a > 0 && a < 255 {
            fractional += 1;
        }
    }
    assert!(fractional > 150);
    assert_eq!(trans[14 * w as usize + 55], INK);
    let semi = soften(
        src.iter()
            .map(|&p| if p == INK { 0x8017_843f } else { 0 })
            .collect(),
        w,
        h,
        1,
        false,
    )
    .pixels;
    for (p, q) in trans.iter().zip(semi) {
        assert_eq!(q >> 24, ((p >> 24) * 128 + 127) / 255);
        if q >> 24 > 0 {
            assert_eq!(q & 0xffffff, 0x17843f);
        }
    }
}

#[test]
fn equal_luminance_colors_get_a_clean_edge_and_gradients_are_preserved() {
    let (w, h) = (136, 75);
    let src = render(w, h, |x, y| {
        if x + y / 2 < 85 {
            0xffc4_0000
        } else {
            0xff00_6400
        }
    });
    let res = soften(src, w, h, 1, false);
    assert!(res.ok);
    assert!(res.pixels.iter().all(|p| p >> 24 == 255 && p & 255 == 0));
    assert!(
        res.pixels
            .iter()
            .filter(|&&p| ((p >> 16) & 255) > 0 && ((p >> 8) & 255) > 0)
            .count()
            > 40
    );
    for pixels in [
        render(w, h, |x, _| INK | (x * 0x10101)),
        render(w, h, |x, _| x << 24),
        render(w, h, |x, y| match (x + y / 2).saturating_sub(84) {
            0 => 0,
            1 => 0x8000_0000,
            _ => INK,
        }),
    ] {
        for level in [1, 2, 9] {
            let out = soften(pixels.clone(), w, h, level, false);
            assert_eq!(out.pixels, pixels);
        }
    }
}

fn transform(src: &[u32], w: u32, h: u32, op: u32) -> Vec<u32> {
    let (a, b) = if op & 4 == 0 { (w, h) } else { (h, w) };
    render(a, b, |x, y| {
        let (x, y) = if op & 4 == 0 { (x, y) } else { (y, x) };
        let x = if op & 1 != 0 { w - 1 - x } else { x };
        let y = if op & 2 != 0 { h - 1 - y } else { y };
        src[(y * w + x) as usize]
    })
}

#[test]
fn quarter_turns_and_mirrors_commute_including_three_color_junctions() {
    let (w, h) = (319, 225);
    for src in [
        render(w, h, |x, y| {
            let r = x.abs_diff(120).pow(2) + y.abs_diff(75).pow(2);
            if (2850..3410).contains(&r) || y.abs_diff(2 + x / 2) <= 1 || x.abs_diff(w - y / 4) < 2
            {
                INK
            } else {
                0
            }
        }),
        render(w, h, |x, y| {
            let r = x.abs_diff(92).pow(2) + y.abs_diff(86).pow(2);
            if r > 6800 {
                PAPER
            } else if x + 2 * y > 257 {
                0x880c_a035
            } else {
                0xffea_264f
            }
        }),
    ] {
        let expected = soften(src.clone(), w, h, 1, false).pixels;
        for op in 1..8 {
            let (a, b) = if op & 4 == 0 { (w, h) } else { (h, w) };
            let result = soften(transform(&src, w, h, op), a, b, 1, false).pixels;
            let turned = transform(&expected, w, h, op);
            if let Some(i) = result.iter().zip(&turned).position(|(p, q)| p != q) {
                panic!(
                    "symmetry {op} at {i}: {:08x} != {:08x}",
                    result[i], turned[i]
                );
            }
        }
    }
}

#[test]
fn native_slice_owned_buffer_and_in_place_filter_agree() {
    use misa_rin_engine::api::cpu_filters::antialias_argb;
    let (w, h) = (109, 81);
    let src = render(w, h, |x, y| match y.abs_diff(10 + x * 3 / 7) {
        0..=2 => 0xff17_85b8,
        3..=6 => 0xffaf_444a,
        _ => 0,
    });
    for level in 0..=9 {
        let expected = antialias_argb(&src, w, h, level);
        let changed = src != expected;
        assert_eq!(changed, level != 0);
        for preview in [true, false] {
            let result = soften(src.clone(), w, h, level, preview);
            assert_eq!(result.ok, changed);
            let mut buf = src.clone();
            let reported = cpu_filters_apply_antialias(
                buf.as_mut_ptr(),
                buf.len() as u64,
                w,
                h,
                level,
                preview as u8,
            );
            assert_eq!(reported, changed as u8);
            assert!(buf == result.pixels);
            assert_eq!(&buf, if preview { &src } else { &expected });
        }
    }
}

#[test]
fn separate_flat_inks_use_the_same_coverage_as_a_single_ink() {
    let (w, h) = (320, 320);
    let inks = [0xff1b_2c58, 0xff36_82a6, 0xffde_6545, 0xff95_246b];
    let src = render(w, h, |x, y| {
        let k = y / 32;
        let v = (x + 13 * k) % 98;
        if (12..305).contains(&x) && (y % 32).abs_diff(7 + v.min(98 - v) / 3) <= 1 + k % 3 {
            inks[k as usize % 4]
        } else {
            0
        }
    });
    let mono = src.iter().map(|&p| p & 0xff00_0000).collect::<Vec<_>>();
    let expected = soften(mono, w, h, 1, false).pixels;
    let output = soften(src, w, h, 1, false).pixels;
    assert!(output.iter().any(|&p| (1..255).contains(&(p >> 24))));
    for (index, (&p, &q)) in output.iter().zip(&expected).enumerate() {
        assert_eq!(p >> 24, q >> 24, "pixel {index}");
        if p >> 24 != 0 {
            assert!(inks.contains(&(p | 0xff00_0000)));
        }
    }
}

#[test]
fn subpixel_hairlines_have_no_preferred_direction() {
    let (w, h) = (211, 97);
    let mut src = render(w, h, |x, y| (x + y * 413) * 17);
    for k in 0..7 {
        let start = (23 + k) * w + 14 + k * 24;
        src[start as usize..(start + 22) as usize].fill(0xffab_3456);
    }
    for (y, x0, x1) in [(47, 0, 28), (48, 29, 65), (49, 66, 80)] {
        src[(y * w + x0) as usize..(y * w + x1) as usize].fill(0xffab_3456);
    }
    let expected = soften(src.clone(), w, h, 1, false).pixels;
    for (orig, p) in src.iter().zip(&expected) {
        if p >> 24 == 0 {
            assert_eq!(orig, p);
        }
    }
    for op in 1..8 {
        let (a, b) = if op & 4 == 0 { (w, h) } else { (h, w) };
        let result = soften(transform(&src, w, h, op), a, b, 1, false).pixels;
        let dst = transform(&expected, w, h, op);
        assert!(result == dst, "transform {op} altered a thin line");
    }
}

#[test]
fn parallel_hairlines_share_the_gap_without_erasing_each_others_fringe() {
    let (w, h) = (148, 54);
    for skip in [0, 1, 2, 3] {
        let src = render(w, h, |x, y| {
            if !(8..w - 8).contains(&x) || (x - 8) % 11 < skip {
                return 0;
            }
            let top = 5 + (x - 8) / 11;
            if y == top {
                INK
            } else if y == top + 2 {
                0xffaa_cc00
            } else {
                0
            }
        });
        let dst = soften(src.clone(), w, h, 1, false).pixels;
        let gap = (20..120).map(|x| dst[((6 + (x - 8) / 11) * w + x) as usize] >> 24);
        assert!(gap.clone().all(|a| a < 128));
        assert!(gap.filter(|&a| a > 0).count() > 24);
        for op in 1..8 {
            let (a, b) = if op & 4 == 0 { (w, h) } else { (h, w) };
            let transformed = soften(transform(&src, w, h, op), a, b, 1, false).pixels;
            assert!(
                transformed == transform(&dst, w, h, op),
                "skip={skip}, op={op}"
            );
        }
        assert_eq!(soften(dst.clone(), w, h, 1, false).pixels, dst);
    }
}

#[test]
fn wide_curves_preserve_the_core_and_are_independent_of_orientation() {
    // This shallow arc crosses several of the parallel scratch bands.
    let (w, h) = (387, 281);
    let src = render(w, h, |x, y| {
        let t = (x as f64 - 188.7) / 153.;
        let center = 134.7 + 74.6 * (t * 2.91).sin();
        if (17..362).contains(&x) && (y as f64 - center).abs() < 16.3 {
            INK
        } else {
            0x0053_317a
        }
    });
    let dst = soften(src.clone(), w, h, 1, false);
    assert!(dst.ok);
    let mut shoulder = 0;
    for (i, &c) in dst.pixels.iter().enumerate() {
        let original = src[i];
        if c >> 24 == 0 && original >> 24 == 0 {
            assert_eq!(c, original);
        }
        if original == INK && (1..255).contains(&(c >> 24)) {
            shoulder += 1;
        }
    }
    assert!(shoulder > 950, "found {shoulder} antialiased core pixels");
    for x in 34..343 {
        let t = (x as f64 - 188.7) / 153.;
        let y = (134.7 + 74.6 * (t * 2.91).sin()).round() as u32;
        assert_eq!(dst.pixels[(y * w + x) as usize], INK);
    }
    for op in 1..8 {
        let (a, b) = if op & 4 == 0 { (w, h) } else { (h, w) };
        let rotated = soften(transform(&src, w, h, op), a, b, 1, false).pixels;
        let expected = transform(&dst.pixels, w, h, op);
        if let Some(i) = rotated.iter().zip(&expected).position(|(p, q)| p != q) {
            panic!(
                "wide stroke symmetry {op} at {i}: {:08x} != {:08x}",
                rotated[i], expected[i]
            );
        }
    }
    assert!(!soften(dst.pixels, w, h, 1, false).ok);
}

#[test]
fn small_round_caps_have_no_dark_ring_outside_the_shoulder() {
    // A large fitting window contains both shoulders of a narrow cap.
    // Check each end separately so a long straight body cannot hide a dip.
    let (w, h) = (252, 192);
    let src = render(w, h, |x, y| {
        let row = y / 32;
        let radius = 6. + f64::from(row);
        let (u, v) = (f64::from(x) - 22.3, f64::from(y % 32) - 15.7);
        let t = (u / 207.).clamp(0., 1.);
        if (u - t * 207.).hypot(v - 4.5 * (t * std::f64::consts::PI * 4.).sin()) < radius {
            INK
        } else {
            0
        }
    });
    let out = soften(src, w, h, 1, false).pixels;
    for row in 0..6 {
        for (start, y, step) in [(6, 16, 1), (246, 16, -1)] {
            for dy in -2..=2 {
                let mut peak = 0;
                let mut partial = false;
                for t in 0..=16 {
                    let x = start + step * t;
                    let a = out[((row * 32 + y + dy) * w as i32 + x) as usize] >> 24;
                    assert!(peak <= a + 16, "cap {row} x={x}, dy={dy}: {peak} to {a}");
                    partial |= (1..255).contains(&a);
                    peak = peak.max(a);
                }
                assert!(partial && peak == 255, "cap {row} at y={y}, dy={dy}");
            }
        }
    }
}

#[test]
fn changing_ink_between_broad_strokes_preserves_tip_coverage() {
    let (w, h) = (430, 320);
    let inks = [0xff06_2a4a, 0xffb4_3628, 0xff27_9f72, 0xff9b_41a2];
    let src = render(w, h, |x, y| {
        let row = (y / 80) as usize;
        let middle = 40. + 11. * (x as f64 * 0.027).sin();
        if (16..w - 16).contains(&x) && (f64::from(y % 80) - middle).abs() <= 10. + 3. * row as f64
        {
            inks[row]
        } else {
            0
        }
    });
    let mono = src.iter().map(|&c| c & INK).collect();
    let reference = soften(mono, w, h, 1, false).pixels;
    let out = soften(src, w, h, 1, false).pixels;
    let mut partial = 0;
    for (i, (&p, &q)) in out.iter().zip(&reference).enumerate() {
        assert_eq!(p >> 24, q >> 24, "coverage at {i}");
        if p >> 24 != 0 {
            assert_eq!(p | INK, inks[i / (80 * w as usize)]);
            partial += usize::from(p >> 24 < 255);
        }
    }
    assert!(partial > 4_000);
    assert!(!soften(out, w, h, 1, false).ok);
}

#[test]
fn compact_fills_keep_area_and_already_smoothed_edges() {
    let (w, h) = (291, 274);
    for variant in 0..5 {
        let pixels = render(w, h, |x, y| {
            let (dx, dy) = (x as i32 - 145, y as i32 - 137);
            let x = x.abs_diff(145);
            let y = y.abs_diff(137);
            if match variant {
                0 => x * x + y * y <= 52 * 52,
                1 => x * x + 3 * y * y <= 70 * 70,
                2 => x <= 73 && y <= 31,
                3 => x <= 19 && y <= 108,
                _ => (3 * dx + 2 * dy).abs() < 62 && (3 * dy - 2 * dx).abs() < 401,
            } {
                0xff9a_2d1c
            } else {
                0
            }
        });
        let out = soften(pixels.clone(), w, h, 1, false).pixels;
        let mass = |p: &[u32]| p.iter().map(|&c| u64::from(c >> 24)).sum::<u64>();
        assert!(
            mass(&out).abs_diff(mass(&pixels)) * 200 < mass(&pixels),
            "changed fill {variant}"
        );
        assert!(out.iter().all(|&p| p == 0 || p & 0xffffff == 0x9a2d1c));
        assert!(!soften(out, w, h, 1, false).ok);
    }
}

#[test]
fn a_distant_partial_pixel_does_not_restart_a_long_edge() {
    let (w, h) = (431, 47);
    let src = render(w, h, |x, y| match y {
        0..=16 => 0,
        17 if (134..=296).contains(&x) => 0x8c00_0000,
        17 if x < 134 => INK,
        17 => 0,
        _ => INK,
    });
    let output = soften(src.clone(), w, h, 1, false);
    assert!(!output.ok);
    assert_eq!(output.pixels, src);
}

#[test]
fn existing_faint_tips_at_the_canvas_boundary_keep_their_coverage() {
    let (w, h) = (32, 32);
    for opaque in [true, false] {
        let src = render(w, h, |x, y| {
            let alpha = match (x, y) {
                (6..=20, 0..=6) => (x - 6) * 17,
                (31, 19) => 62,
                (4..=5, 31) => 7,
                _ => 0,
            };
            if opaque {
                INK | ((255 - alpha) * 0x10101)
            } else {
                alpha << 24
            }
        });
        let out = soften(src.clone(), w, h, 1, false).pixels;
        for (x, y) in [(31, 19), (4, 31), (5, 31)] {
            for j in y - 1..=(y + 1).min(h - 1) {
                for i in x - 1..=(x + 1).min(w - 1) {
                    let index = (j * w + i) as usize;
                    assert_eq!(out[index], src[index], "at {i},{j}");
                }
            }
        }
    }
}

#[test]
fn sparse_ramps_and_disconnected_dots_do_not_grow_a_fringe() {
    let (w, h) = (384, 384);
    for opaque in [false, true] {
        // Keep the entire opacity ramp between rows of the sampling grid.
        let src = render(w, h, |x, y| {
            let a = match (x, y) {
                (56..=87, 48) => (x - 55) * 7,
                (275, 307..=316) | (276, 317..=318) => 5,
                (219 | 221 | 223 | 225, 299) => 255,
                _ => 0,
            };
            if opaque {
                INK | ((255 - a) * 0x10101)
            } else {
                a << 24
            }
        });
        let out = soften(src.clone(), w, h, 1, false).pixels;
        assert!(out == src);
        assert!(!soften(src, w, h, 1, true).ok);
    }
}

#[test]
fn adjacent_curves_keep_a_one_pixel_paper_gap() {
    let (w, h) = (354, 227);
    let center = |x: u32| (113. + (x as f64 * 0.021).sin() * 33.).round() as u32;
    for diameter in [1, 2, 4, 12, 24, 48] {
        let src = render(w, h, |x, y| {
            if (12..w - 12).contains(&x) && (1..=diameter).contains(&y.abs_diff(center(x))) {
                INK
            } else {
                0
            }
        });
        for level in [1, 5, 9] {
            let dst = soften(src.clone(), w, h, level, false).pixels;
            for x in 40..w - 40 {
                let i = (center(x) * w + x) as usize;
                assert!(
                    dst[i] >> 24 < 128,
                    "closed the gap at x={x} for width {diameter}"
                );
                if diameter >= 6 {
                    let half = (diameter * w / 2) as usize;
                    assert_eq!(dst[i + half], INK);
                    assert_eq!(dst[i - half], INK);
                }
            }
        }
    }
}

#[test]
fn every_strength_samples_one_contour_without_losing_ink() {
    // Cross multiple parallel bands and include both a thin and a full tip.
    let (w, h) = (479, 279);
    let src = render(w, h, |x, y| {
        let mid = 132.7 + 101.1 * (f64::from(x) * 0.0137).sin();
        let d = (f64::from(y) - mid).abs();
        if d < 2.2 || (15.9..17.6).contains(&d) {
            INK
        } else {
            0x00de_4b21
        }
    });
    let flat: Vec<_> = src
        .iter()
        .map(|&p| if p == INK { INK } else { PAPER })
        .collect();
    let filters = |level| soften(src.clone(), w, h, level, false).pixels;
    let pencil = filters(1);
    let widest = filters(9);
    let mass = |image: &[u32]| image.iter().map(|p| u64::from(p >> 24)).sum::<u64>();
    let total = mass(&pencil);
    let mut previous = 0;
    for level in 1..=9 {
        let out = filters(level);
        let white = soften(flat.clone(), w, h, level, false).pixels;
        let mut softness = 0;
        for (i, &p) in out.iter().enumerate() {
            let a = p >> 24;
            // Strength is linear in coverage, to within the final rounding.
            let expected =
                ((9 - level) * (pencil[i] >> 24) + (level - 1) * (widest[i] >> 24) + 4) / 8;
            assert!(
                a.abs_diff(expected) <= 1,
                "nonlinear step at level {level}, pixel {i}"
            );
            assert_eq!(
                white[i],
                INK | ((255 - a) * 0x10101),
                "paper at level {level}, pixel {i}"
            );
            if a > 0 {
                assert_eq!(p & 0x00ff_ffff, 0);
            } else if src[i] >> 24 == 0 {
                assert_eq!(p, src[i]);
            }
            softness += u64::from(a * (255 - a));
        }
        assert!(softness > previous, "no progression at level {level}");
        previous = softness;
        assert!(
            mass(&out).abs_diff(total) * 500 < total,
            "ink at level {level}"
        );
        assert!(
            !soften(out, w, h, level, false).ok,
            "second pass at level {level}"
        );
    }
    for op in [1, 2, 4, 7] {
        let (a, b) = if op & 4 == 0 { (w, h) } else { (h, w) };
        let rotated = soften(transform(&src, w, h, op), a, b, 9, false).pixels;
        assert!(
            rotated == transform(&widest, w, h, op),
            "band boundary, direction {op}"
        );
    }
}

#[test]
fn all_strengths_composite_paper_once_at_coloured_crossings() {
    let (w, h) = (311, 256);
    let src = render(w, h, |x, y| {
        if y.abs_diff(8 + x * 2 / 3) < 3 {
            0xff17_65bb
        } else if y.abs_diff(216 - x / 2) < 4 {
            0xffaf_2d59
        } else if y.abs_diff(17 + x / 3) < 1 {
            0xff26_3455
        } else {
            0
        }
    });
    for bg in [PAPER, 0xffff_eac3] {
        let over = |p: u32| {
            let a = p >> 24;
            let ch =
                |bit: u32| (((p >> bit) & 255) * a + ((bg >> bit) & 255) * (255 - a) + 127) / 255;
            INK | (ch(16) << 16) | (ch(8) << 8) | ch(0)
        };
        let merged: Vec<_> = src.iter().copied().map(over).collect();
        for level in 1..=9 {
            let layer = soften(src.clone(), w, h, level, false).pixels;
            let paper = soften(merged.clone(), w, h, level, false).pixels;
            for (i, (&p, &q)) in layer.iter().zip(&paper).enumerate() {
                assert_eq!(over(p), q, "level {level}, paper {bg:08x}, pixel {i}");
            }
        }
    }
}

#[test]
fn live_strength_changes_match_independent_renders() {
    use misa_rin_engine::api::cpu_filters::{antialias_argb, EdgeSofteningPreview};
    use std::sync::Arc;

    let (w, h) = (343, 234);
    for paper in [0x00ff_eecc, PAPER, 0xffef_b560] {
        let src = Arc::new(render(w, h, |x, y| {
            if (y.abs_diff(21 + x / 2) < 13) && (9..w - 9).contains(&x) {
                0xff36_4d7b
            } else if y.abs_diff(194 - x / 4) < 2 {
                0xffe5_1951
            } else {
                paper
            }
        }));
        let preview = EdgeSofteningPreview::new(Arc::clone(&src), w, h);
        assert!(preview.matches(&src, w, h));
        assert!(!preview.matches(&src, h, w));
        assert!(!preview.matches(&Arc::new(src.to_vec()), w, h));
        for level in [1, 9, 3, 0, 7, 2, 5, 1, 99] {
            let expected = antialias_argb(&src, w, h, level);
            assert!(
                preview.render(level) == expected,
                "paper {paper:08x}, level {level}"
            );
        }
    }
    let tiny = Arc::new(vec![0, INK, INK, 0]);
    for (w, h) in [(2, 2), (3, 1), (0, 1), (u32::MAX, u32::MAX)] {
        let preview = EdgeSofteningPreview::new(Arc::clone(&tiny), w, h);
        for level in [9, 1, 0] {
            assert_eq!(preview.render(level), antialias_argb(&tiny, w, h, level));
        }
    }
}

fn layered(
    paint: &[u32],
    ink: &[u32],
    w: u32,
    h: u32,
) -> misa_rin_engine::api::cpu_filters::EdgeSofteningPreview {
    use misa_rin_engine::api::cpu_filters::EdgeSofteningPreview;
    EdgeSofteningPreview::new(paint.to_vec().into(), w, h).with_overlays(vec![ink.to_vec().into()])
}

#[test]
fn upper_stroke_separates_paint_faces_at_every_level() {
    // At each diagonal step two different colours can touch at one corner.
    // The lower layer is either empty under the ink or already painted.
    let (w, h) = (155, 119);
    let (left, right) = (0xffed_7840, 0xff28_b3c5);
    let line = |y| 23 + y * 3 / 5;
    for thickness in [1, 2, 5] {
        let ink = render(w, h, |x, y| {
            if (line(y)..line(y) + thickness).contains(&x) {
                INK
            } else {
                0
            }
        });
        let paint = render(w, h, |x, y| {
            if x < line(y) {
                left
            } else if x >= line(y) + thickness {
                right
            } else if y % 9 < 6 {
                0x00ff_00ff
            } else {
                right
            }
        });
        let preview = layered(&paint, &ink, w, h);
        assert_eq!(preview.render(0), paint);
        for level in 1..=9 {
            let out = preview.render(level);
            for (i, &p) in out.iter().enumerate() {
                if ink[i] == 0 || paint[i] >> 24 != 0 {
                    assert_eq!(
                        p, paint[i],
                        "line width {thickness}, level {level}, index {i}"
                    );
                } else {
                    assert_eq!(p >> 24, 255, "gap under the line at {i}");
                    assert!((0x40..=0xc5).contains(&(p & 255)));
                }
            }
        }
    }
}

#[test]
fn protected_pinholes_and_uncovered_silhouettes_do_not_bleed() {
    let (w, h) = (143, 104);
    let hue = 0xffa8_7393;
    let line = |y| 38 + y * 3 / 7;
    let ink = render(w, h, |x, y| if x == line(y) { INK } else { 0 });
    let paint = render(w, h, |x, y| {
        if x < line(y) && !(y == 44 && x + 1 == line(y)) {
            hue
        } else {
            0x0088_ff44
        }
    });
    let preview = layered(&paint, &ink, w, h);
    for level in [1, 5, 9] {
        let out = preview.render(level);
        for (i, &p) in out.iter().enumerate() {
            if ink[i] == 0 {
                assert_eq!(p, paint[i], "level {level}, pixel {i}");
            }
        }
    }
}

#[test]
fn nearby_shading_remains_softenable_behind_ink() {
    let (w, h) = (241, 127);
    let (a, b, c) = (0xffcd_4221, 0xffdc_ee8a, 0xff12_734e);
    let start = |y| 22 + y / 3;
    let ink = render(w, h, |x, y| if x == start(y) { 0xff81_205e } else { 0 });
    let next = |y| start(y) + 4;
    let paint = render(w, h, |x, y| {
        if x < start(y) {
            a
        } else if x == start(y) {
            0
        } else if x < next(y) {
            b
        } else {
            c
        }
    });
    let preview = layered(&paint, &ink, w, h);
    for level in [1, 3, 9] {
        let out = preview.render(level);
        let mut softened = 0;
        for (i, &p) in out.iter().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            assert_eq!(p >> 24, 255);
            if x < start(y) {
                assert_eq!(p, a);
            }
            if x > start(y) && p != paint[i] {
                assert!(x.abs_diff(next(y)) <= 3);
                assert!((0x4e..=0x8a).contains(&(p & 255)));
                softened += 1;
            }
        }
        assert!(softened > 90, "only {softened} real transitions");
        for op in 1..8 {
            let (u, v) = if op & 4 == 0 { (w, h) } else { (h, w) };
            let result = layered(
                &transform(&paint, w, h, op),
                &transform(&ink, w, h, op),
                u,
                v,
            )
            .render(level);
            assert!(result == transform(&out, w, h, op), "op {op} level {level}");
        }
    }
}

#[test]
fn previously_softened_ink_keeps_internal_fills_opaque() {
    let (w, h) = (171, 123);
    let ink = line(w, h);
    let color = 0xffb8_6422;
    let paint = ink
        .iter()
        .map(|&c| if c == 0 { color } else { 0 })
        .collect::<Vec<_>>();
    for level in [1, 5, 9] {
        let soft = soften(ink.clone(), w, h, level, false).pixels;
        for mask in [&ink, &soft] {
            let out = layered(&paint, mask, w, h).render(level);
            for i in 0..out.len() {
                if mask[i] >> 24 != 255 {
                    assert_eq!(out[i], color, "level {level}, visible sample {i}");
                }
            }
        }
    }
}

#[test]
fn unrelated_opaque_fields_and_invalid_guides_leave_strokes_alone() {
    let (w, h) = (137, 111);
    let paint = render(w, h, |x, y| {
        if (34..100).contains(&x) && y.abs_diff(43 + x / 7) <= 2 {
            INK
        } else {
            0
        }
    });
    for overlay in [
        vec![],
        vec![INK; 12],
        vec![INK; paint.len()],
        vec![0; paint.len()],
        render(w, h, |x, y| {
            if x > 15 && x + 15 < w && y > 10 && y + 10 < h {
                PAPER
            } else {
                0
            }
        }),
        render(w, h, |x, y| if x % 2 == y % 2 { 0x1000_2211 } else { 0 }),
    ] {
        let preview = layered(&paint, &overlay, w, h);
        for level in [1, 9] {
            let out = preview.render(level);
            assert!(out == soften(paint.clone(), w, h, level, false).pixels);
        }
    }
}

#[test]
fn a_flat_colour_step_inside_gentle_shading_gets_coverage() {
    let (w, h) = (293, 182);
    let face = |y| 105 + y / 5;
    let paint = render(w, h, |x, y| {
        if !(76..218).contains(&x) || !(45..142).contains(&y) {
            return 0;
        }
        if x < face(y) {
            0xffe1_b799
        } else {
            0xffbb_cca3 + ((x - 76) / 9) * 0x10000
        }
    });
    let out = soften(paint.clone(), w, h, 1, false).pixels;
    let mut aa = 0;
    for y in 55..132 {
        for x in 88..205 {
            let i = (y * w + x) as usize;
            assert_eq!(out[i] >> 24, 255);
            if out[i] != paint[i] {
                assert!(x.abs_diff(face(y)) <= 1, "untouched gradient at {x},{y}");
                aa += 1;
            }
        }
    }
    assert!(aa > 45, "only {aa} edge samples");
}

#[test]
fn broad_pencil_falloff_is_backed_by_solid_paint() {
    let (w, h) = (437, 334);
    let fill = 0xff47_a889;
    let ink = render(w, h, |x, y| {
        let center = 56. + 12. * (x as f64 * 0.035).sin();
        if (15..w - 15).contains(&x) && (f64::from(y % 112) - center).abs() < 30. {
            INK
        } else {
            0
        }
    });
    let paint: Vec<_> = ink.iter().map(|&p| if p == 0 { fill } else { 0 }).collect();
    let preview = layered(&paint, &ink, w, h);
    for level in [1, 5, 9] {
        let out = preview.render(level);
        let soft = soften(ink.clone(), w, h, level, false).pixels;
        let mut backed = 0;
        for (i, (&p, &stroke)) in out.iter().zip(&soft).enumerate() {
            if stroke >> 24 < 255 {
                assert_eq!(p, fill, "level {level}, index {i}");
                backed += usize::from(ink[i] != 0);
            }
        }
        assert!(backed > 5000, "missing broad tip transitions");
    }
}

#[test]
fn translucent_tints_and_gradual_shadows_do_not_guide_the_fill() {
    let (w, h) = (168, 125);
    let paint = render(w, h, |x, y| if x < 28 + y / 3 { 0xffdb_9956 } else { 0 });
    for upper in [
        render(w, h, |x, y| {
            if (28 + y / 3..65 + y / 3).contains(&x) {
                0x8000_4cff
            } else {
                0
            }
        }),
        render(w, h, |x, _| {
            128_u32.saturating_sub(x.abs_diff(60) * 3) << 24
        }),
    ] {
        let guided = layered(&paint, &upper, w, h);
        for level in [1, 9] {
            let reference = soften(paint.clone(), w, h, level, false).pixels;
            assert!(reference != paint);
            assert!(guided.render(level) == reference);
        }
    }
}
