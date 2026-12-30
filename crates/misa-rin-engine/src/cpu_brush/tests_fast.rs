use super::primitives::{blend_erase_u8, blend_paint_u8};
use super::*;

#[test]
fn solid_rows_match_scalar_even_with_hidden_rgb_and_partial_tails() {
    let mut pixels: Vec<u32> = (0..311u32)
        .map(|i| 0xff000000 | i.wrapping_mul(12343))
        .collect();
    pixels[4] = 0x00abcdee;
    pixels[123] = 0x7fabcdee;
    for alpha in 0..=255 {
        for erase in [false, true] {
            let mut row = pixels.clone();
            dab_fast::solid_span(&mut row, 0x5080e134, alpha, erase);
            for (&p, &actual) in pixels.iter().zip(&row) {
                let expected = if erase {
                    blend_erase_u8(p, alpha)
                } else {
                    blend_paint_u8(p, 128, 225, 52, alpha)
                };
                assert_eq!(actual, expected);
            }
        }
    }
}

#[test]
fn small_circle_spans_preserve_the_supersample_boundary() {
    use crate::brush_math::EllipticalTipMask;
    for d in [6., 6.1, 8., 9.9999, 10., 10.25, 15.99] {
        for edge in [false, true] {
            for fade in [0.5, 0.65, 0.8, 1.] {
                let mask = EllipticalTipMask::new(d, 1., fade, fade, 1., 2, edge);
                for i in 0..27 {
                    let dab = BrushDab {
                        hfade: fade,
                        vfade: fade,
                        ..BrushDab::simple_circle(
                            10. + i as f32 / 27.,
                            10. + (i * 7 % 27) as f32 / 27.,
                            d,
                        )
                    };
                    let circle = dab_fast::Circle::new(&dab).unwrap();
                    for y in 0..21 {
                        let dy = y as f32 + 0.5 - dab.y;
                        let (outer, inner) = circle.spans(dy, 0, 20).unwrap_or_default();
                        for x in 0..21 {
                            let exact = mask.pixel_coverage(x as f32 + 0.5 - dab.x, dy, 0., 1.);
                            if inner.contains(&x) {
                                assert_eq!(exact, 1.);
                            } else if !outer.contains(&x) {
                                assert_eq!(exact, 0.);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn large_and_clipped_circles_match_generic_including_wash_coverage() {
    let (w, h) = (273, 204);
    let all = vec![255; (w * h) as usize];
    let dabs: Vec<_> = [8., 16., 31.1, 48., 64.25, 188., 232., 191., 260.]
        .into_iter()
        .enumerate()
        .map(|(i, d)| {
            let fade = [1., 0.65, 0.87][i % 3];
            BrushDab {
                hfade: fade,
                vfade: fade,
                ..BrushDab::simple_circle(i as f32 * 42. - 23.75, i as f32 * 23. + 0.125, d)
            }
        })
        .collect();
    for erase in [false, true] {
        for alpha in [1., 0.55] {
            for wash in [false, true] {
                let draw = |sel: Option<&[u8]>| {
                    let mut pixels: Vec<u32> = (0..w * h)
                        .map(|i: u32| {
                            if i % 7 == 0 {
                                0x003366ff
                            } else {
                                i.wrapping_mul(0xa6167ca1)
                            }
                        })
                        .collect();
                    let mut store = FlatBrushWashStore::from_pixels(&pixels, w, h);
                    let ok = if wash {
                        cpu_brush_draw_dabs_wash(
                            &mut pixels,
                            w,
                            h,
                            &dabs,
                            0xffaa5566,
                            alpha,
                            0,
                            1,
                            erase,
                            true,
                            None,
                            sel,
                            false,
                            10.,
                            0.5,
                            0.,
                            0.,
                            0,
                            &mut store,
                        )
                    } else {
                        cpu_brush_draw_dabs_buildup(
                            &mut pixels,
                            w,
                            h,
                            &dabs,
                            0xffaa5566,
                            alpha,
                            0,
                            1,
                            erase,
                            None,
                            sel,
                            false,
                            10.,
                            0.5,
                            0.,
                            0.,
                            0,
                        )
                    };
                    assert!(ok);
                    (pixels, store.alpha16)
                };
                let (actual, coverage) = draw(None);
                let (expected, reference) = draw(Some(&all));
                assert_eq!(
                    actual.iter().zip(expected).position(|(&a, b)| a != b),
                    None,
                    "erase {erase}, alpha {alpha}, wash {wash}"
                );
                assert!(coverage == reference);
            }
        }
    }
}

#[test]
fn unrotated_wash_stamp_matches_general_sampling() {
    let (w, h) = (157, 118);
    let all = vec![255; (w * h) as usize];
    let dabs: Vec<_> = [32., 46.75, 67.2, 92.5, 156.]
        .into_iter()
        .enumerate()
        .map(|(i, d)| BrushDab {
            flow: if i == 0 { 1. } else { 0.87 },
            opacity: 1. - 0.12 * i as f32,
            ..BrushDab::simple_circle(i as f32 * 36. - 2.375, 7.5 + i as f32 * 24.625, d)
        })
        .collect();
    for (mw, mh) in [(1, 1), (39, 23), (11, 45), (64, 64)] {
        let mask: Vec<_> = (0..mw * mh * 2).map(|x| (x * 29 + 13) as u8).collect();
        for creamy in [false, true] {
            for erase in [false, true] {
                let draw = |selection: Option<&[u8]>| {
                    let mut px = vec![0x909fe241; (w * h) as usize];
                    let mut store = FlatBrushWashStore::from_pixels(&px, w, h);
                    assert!(cpu_brush_draw_dabs_wash(
                        &mut px,
                        w,
                        h,
                        &dabs,
                        0xff318836,
                        0.81,
                        0,
                        2,
                        erase,
                        creamy,
                        Some((mw, mh, &mask)),
                        selection,
                        false,
                        10.,
                        0.5,
                        0.,
                        0.,
                        0,
                        &mut store
                    ));
                    (px, store.alpha16)
                };
                assert!(draw(None) == draw(Some(&all)));
            }
        }
    }
}

#[test]
fn custom_tips_match_individual_stamps_including_phase_and_random_density() {
    let (w, h) = (281, 253);
    let data: Vec<_> = (0..2 * 43 * 43).map(|i| (i * 53 + 11) as u8).collect();
    let tip = Some((43, 43, data.as_slice()));
    for diameter in [25., 137.5] {
        for dynamic in [false, true] {
            let dabs: Vec<_> = (0..9)
                .map(|i| {
                    let (sin, cos) = if dynamic {
                        (i as f32 * 0.22).sin_cos()
                    } else {
                        0.3f32.sin_cos()
                    };
                    let phase = if dynamic { i as f32 * 0.13 } else { 0. };
                    BrushDab {
                        rot_sin: sin,
                        rot_cos: cos,
                        ratio: 0.75,
                        seed: i,
                        opacity: 0.45 + 0.03 * i as f32,
                        randomness: 0.25,
                        density: 0.85,
                        ..BrushDab::simple_circle(
                            i as f32 * 37. - 8.25 + phase,
                            12.125 + i as f32 * 31.,
                            diameter,
                        )
                    }
                })
                .collect();
            let draw = |group: usize| {
                let mut px = vec![0x9988aabb; (w * h) as usize];
                for dabs in dabs.chunks(group) {
                    assert!(cpu_brush_draw_dabs_buildup(
                        &mut px, w, h, dabs, 0xff8167aa, 0.78, 0, 2, false, tip, None, false, 10.,
                        0.5, 0., 0., 0
                    ));
                }
                px
            };
            let reference = draw(1);
            assert_eq!(
                draw(9).iter().zip(&reference).position(|(a, b)| a != b),
                None
            );
            #[cfg(not(target_family = "wasm"))]
            for n in [1, 4] {
                let pool = rayon::ThreadPoolBuilder::new()
                    .num_threads(n)
                    .build()
                    .unwrap();
                assert!(pool.install(|| draw(9)) == reference);
            }
        }
    }
}
