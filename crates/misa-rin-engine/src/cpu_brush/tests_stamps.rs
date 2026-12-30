use super::circle_stamp::*;
use super::dab_resources::*;
use super::primitives::*;
use super::sampled_stamp::*;
use super::segment_sampling::*;
use super::*;
use crate::brush_math::EllipticalTipMask;

// Reference the scalar, per-pixel reductions, including their rounding and
// saturation threshold. Comparing only final ARGB hides small edge changes.
fn reference_coverage(samples: impl Iterator<Item = f32>, accumulate: bool) -> f32 {
    if !accumulate {
        return samples.fold(0.0, f32::max);
    }
    let mut remain = 1.0;
    for a in samples {
        remain *= 1.0 - a;
        if remain <= 0.0001 {
            return 1.0;
        }
    }
    1.0 - remain
}

fn overlapping_points() -> impl Iterator<Item = BrushPoint> {
    (0..84).map(|i| BrushPoint {
        x: (i % 28) as f32 * 4.75 + (i / 28) as f32 * 0.375 - 1.5,
        y: 8.25 + (i % 3) as f32 * 0.25,
        radius: [0.3, 0.6, 0.601, 1.249, 1.25, 4.99, 5.0, 9.125, 21.0][i % 9],
        alpha: [1.0, 0.93, 0.025, 0.5, 0.12][i % 5],
        rot_sin: 0.0,
        rot_cos: 1.0,
    })
}

#[test]
fn shared_row_stripes_preserve_old_ink_and_absolute_coordinates() {
    // Cross several eight-row work units, with an uneven last unit.
    let (width, height) = (384, 43);
    let source: Vec<u32> = (0..width * height).map(|p| p as u32).collect();
    let mut expected = source.clone();
    let mut saved = vec![Vec::new(); height];
    for y in [2, 9, 31, 41] {
        saved[y] = vec![0x77123456; width];
        expected[y * width..(y + 1) * width].copy_from_slice(&saved[y]);
    }
    let paint = |target: BrushTarget<'_>| {
        target.for_rows(width, 5, 40, width, |y, row, _| {
            for (x, px) in row.iter_mut().enumerate() {
                *px ^= (y as u32) << 16 | x as u32;
            }
        });
    };
    for _ in 0..3 {
        paint(BrushTarget::Direct(&mut expected));
        paint(BrushTarget::Rows {
            source: &source,
            rows: &mut saved,
        });
        for (y, row) in saved.iter().enumerate() {
            assert_eq!(
                row.is_empty(),
                !(5..40).contains(&y) && !matches!(y, 2 | 41)
            );
            let range = y * width..(y + 1) * width;
            let actual = if row.is_empty() {
                &source[range.clone()]
            } else {
                row.as_slice()
            };
            assert_eq!(&expected[range], actual, "row {y}");
        }
    }
    assert!(source.iter().enumerate().all(|(i, &p)| i as u32 == p));
}

#[test]
fn circle_spans_match_the_pixel_loop_in_stroke_order() {
    for (aa, soft) in [(0, 0.0), (1, 0.0), (2, 0.37), (9, 1.0)] {
        let stamps: Vec<_> = overlapping_points()
            .filter_map(|p| {
                CircleStamp::from_point(&p, soft, antialias_feather(aa), aa, 128, 24)
            })
            .collect();
        let row: Vec<_> = (0..stamps.len()).rev().collect();
        for accumulate in [true, false] {
            assert!(circle_row_coverage(&stamps, &row[..2], 0, 127, 8.5, accumulate).is_none());
            assert!(circle_row_coverage(&stamps, &row, 0, 63, 8.5, accumulate).is_none());
            let sparse = [0, 11, 23];
            for (x0, x1, row) in [
                (0, 127, row.as_slice()),
                (13, 109, row.as_slice()),
                (0, 127, &sparse),
            ] {
                let spans = circle_row_coverage(&stamps, row, x0, x1, 8.5, accumulate).unwrap();
                for (x, actual) in (x0..=x1).zip(spans) {
                    let alpha = row.iter().map(|&i| {
                        let s = &stamps[i];
                        let dx = x as f32 + 0.5 - s.x;
                        let dy = 8.5 - s.y;
                        s.coverage_at(dx, dy, dx * dx + dy * dy) * s.alpha
                    });
                    assert_eq!(
                        actual,
                        reference_coverage(alpha, accumulate),
                        "aa={aa} x={x}"
                    );
                }
            }
        }
    }
}

#[test]
fn plain_square_matches_general_supersampling_at_edges_and_overlaps() {
    let points: Vec<_> = overlapping_points()
        .map(|p| BoundedPoint {
            p,
            alpha: p.alpha,
            min_x: 0,
            max_x: 127,
            min_y: 0,
            max_y: 23,
            masked: None,
        })
        .collect();
    assert!(points.iter().all(BoundedPoint::plain_square));
    let mut rotated = points[0];
    rotated.p.rot_sin = 0.001;
    assert!(!rotated.plain_square());
    let row: Vec<_> = (0..points.len()).rev().collect();
    for (aa, soft) in [(1, 0.0), (2, 0.37), (9, 1.0)] {
        let n = antialias_samples_per_axis(aa).min(MAX_GENERAL_SUPERSAMPLE_AXIS);
        let feather = antialias_feather(aa);
        for accumulate in [true, false] {
            for cy in [0.5, 8.5, 19.5] {
                for x in 0..128 {
                    let mut sum = 0.0;
                    for j in 0..n {
                        for k in 0..n {
                            let sx = x as f32 + (k as f32 + 0.5) / n as f32;
                            let sy = cy - 0.5 + (j as f32 + 0.5) / n as f32;
                            let alpha = row.iter().map(|&i| {
                                let p = points[i].p;
                                let d = shape_distance_to_point(
                                    sx, sy, p.x, p.y, p.radius, 0.0, 1.0, 2,
                                );
                                brush_alpha(d, p.radius, soft, aa) * p.alpha
                            });
                            sum += reference_coverage(alpha, accumulate);
                        }
                    }
                    let expected = sum / (n * n) as f32;
                    let actual = if n == 2 {
                        square_coverage(
                            &points,
                            &row,
                            x,
                            cy,
                            feather,
                            soft,
                            accumulate,
                            [-0.25, 0.25],
                        )
                    } else {
                        square_coverage(
                            &points,
                            &row,
                            x,
                            cy,
                            feather,
                            soft,
                            accumulate,
                            [-0.375, -0.125, 0.125, 0.375],
                        )
                    };
                    assert_eq!(actual, expected, "aa={aa} x={x} cy={cy}");
                }
            }
        }
    }
}

#[test]
fn tighter_dab_bounds_only_skip_zero_coverage() {
    let mut seed = 0x41e2_u32;
    let mut sample = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    for i in 0..600 {
        let diameter = [0.03, 0.999, 1.0, 3.2, 9.999, 10.0, 14.5, 27.3][i % 8];
        let mut dab =
            BrushDab::simple_circle(sample() * 48.0 - 4.0, sample() * 40.0 - 4.0, diameter);
        dab.ratio = [1.0, 0.03, sample(), 0.7, 0.0001][i % 5];
        dab.softness = if i % 3 == 0 { 0.42 } else { 1.0 };
        let mask =
            EllipticalTipMask::new(diameter, dab.ratio, 1.0, 1.0, dab.softness, 2, i % 7 != 0);
        let bound = diameter * 0.5 + 2.5;
        let (left, right, top, bottom) = dab_bounds(&dab, true, bound, 40, 32);
        let (x0, x1, y0, y1) = dab_bounds(&dab, false, bound, 40, 32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if x < left || x > right || y < top || y > bottom {
                    let dx = x as f32 + 0.5 - dab.x;
                    let dy = y as f32 + 0.5 - dab.y;
                    assert_eq!(mask.pixel_coverage(dx, dy, 0.0, 1.0), 0.0, "{dab:?}");
                }
            }
        }
    }
}

#[test]
fn dab_bounds_keep_the_original_limits_for_transformed_or_degenerate_tips() {
    let base = BrushDab::simple_circle(35.5, 11.7, 16.0);
    for dab in [
        BrushDab { ratio: 0.0, ..base },
        BrushDab {
            ratio: 1e-9,
            ..base
        },
        BrushDab { spikes: 5, ..base },
        BrushDab {
            rot_sin: 1.0,
            rot_cos: 0.0,
            ..base
        },
        BrushDab { x: 66000.0, ..base },
        BrushDab {
            diameter: 70000.0,
            x: 42000.0,
            ..base
        },
    ] {
        let bound = dab.diameter * 0.5 + 2.0;
        let limits = |ellipse| dab_bounds(&dab, ellipse, bound, 100000, 100000);
        assert_eq!(limits(true), limits(false));
    }
}

pub(super) struct FlatWashStore {
    width: usize,
    height: usize,
    before: Vec<u32>,
    cov: Vec<u8>,
}

impl FlatWashStore {
    pub(super) fn from_pixels(pixels: &[u32], width: u32, height: u32) -> Self {
        let len = (width as usize) * (height as usize);
        let mut before = vec![0u32; len];
        before.copy_from_slice(&pixels[..len]);
        Self {
            width: width as usize,
            height: height as usize,
            before,
            cov: vec![0u8; len],
        }
    }
}

impl WashTileStore for FlatWashStore {
    fn tile_size(&self) -> u32 {
        self.width.max(self.height).max(1) as u32
    }

    fn tile_row_mut(&mut self, tx: u32, ty: u32, ly: usize) -> Option<(&[u32], &mut [u8])> {
        if tx != 0 || ty != 0 || ly >= self.height {
            return None;
        }
        let off = ly * self.width;
        Some((
            &self.before[off..off + self.width],
            &mut self.cov[off..off + self.width],
        ))
    }
}

#[test]
fn test_masked_brush_four_modes_and_custom_mask() {
    let w = 48u32;
    let h = 48u32;
    let mut dab = BrushDab::simple_circle(24.0, 24.0, 28.0);
    dab.opacity = 1.0;
    dab.flow = 1.0;
    dab.seed = 12345;
    let color = 0xFFFF_0000;

    // Baseline without masked brush
    let mut base = vec![0u32; (w * h) as usize];
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut base,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &BrushRenderExtras::default(),
    ));
    let center_idx = (24 * w + 24) as usize;
    let outer_idx = (24 * w + 34) as usize; // r=10px from center (inside main d=28, outside mask d=11.2)
    assert_eq!((base[center_idx] >> 24) & 0xff, 255);
    assert_eq!((base[outer_idx] >> 24) & 0xff, 255);

    // Mode 0 (Multiply) with smaller secondary circle (size_scale=0.4 -> d=11.2):
    // center stays opaque, outer ring is masked out to transparent
    let make_tip = |mode: u32, opacity: f32| MaskedBrushTip {
        shape: 0,
        custom_mask: None,
        size_scale: 0.4,
        hardness: 1.0,
        ratio: 1.0,
        rotation_rad: 0.0,
        rotation_jitter: 0.0,
        scatter: 0.0,
        blend_mode: mode,
        opacity,
    };

    let mut mul_buf = vec![0u32; (w * h) as usize];
    let extras_mul = BrushRenderExtras {
        masked_brush: Some(make_tip(0, 1.0)),
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut mul_buf,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &extras_mul,
    ));
    assert_eq!((mul_buf[center_idx] >> 24) & 0xff, 255);
    assert_eq!((mul_buf[outer_idx] >> 24) & 0xff, 0);

    // Mode 1 (Subtract): center is carved out (0), outer ring remains opaque (255)!
    let mut sub_buf = vec![0u32; (w * h) as usize];
    let extras_sub = BrushRenderExtras {
        masked_brush: Some(make_tip(1, 1.0)),
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut sub_buf,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &extras_sub,
    ));
    assert_eq!((sub_buf[center_idx] >> 24) & 0xff, 0);
    assert_eq!((sub_buf[outer_idx] >> 24) & 0xff, 255);

    // Mode 2 (Darken) at opacity=0.5 vs Mode 3 (AlphaDarken) at opacity=0.5 on soft coverage:
    // Verify all 4 modes produce valid modulated alphas and opacity=0 is exact identity.
    let mut darken_buf = vec![0u32; (w * h) as usize];
    let extras_darken = BrushRenderExtras {
        masked_brush: Some(make_tip(2, 0.5)),
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut darken_buf,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &extras_darken,
    ));
    let outer_a_darken = (darken_buf[outer_idx] >> 24) & 0xff;
    assert!(
        outer_a_darken > 100 && outer_a_darken < 160,
        "darken outer alpha={outer_a_darken}"
    );

    let mut ad_buf = vec![0u32; (w * h) as usize];
    let extras_ad = BrushRenderExtras {
        masked_brush: Some(make_tip(3, 0.5)),
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut ad_buf,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &extras_ad,
    ));
    let outer_a_ad = (ad_buf[outer_idx] >> 24) & 0xff;
    assert!(
        outer_a_ad > 100 && outer_a_ad < 160,
        "alpha_darken outer alpha={outer_a_ad}"
    );

    // Opacity = 0 is exact identity with baseline
    let mut id_buf = vec![0u32; (w * h) as usize];
    let extras_zero = BrushRenderExtras {
        masked_brush: Some(make_tip(0, 0.0)),
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut id_buf,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &extras_zero,
    ));
    assert_eq!(id_buf, base);

    // Single-channel 4x4 quadrant custom mask on MaskedBrushTip:
    // top-left 2x2 = 255, top-right 2x2 = 0, bottom-left 2x2 = 0, bottom-right 2x2 = 255
    let mask_1ch: [u8; 16] = [
        255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255,
    ];
    let mut cm_buf = vec![0u32; (w * h) as usize];
    let extras_cm = BrushRenderExtras {
        masked_brush: Some(MaskedBrushTip {
            shape: 0,
            custom_mask: Some((4, 4, &mask_1ch)),
            size_scale: 1.0,
            hardness: 1.0,
            ratio: 1.0,
            rotation_rad: 0.0,
            rotation_jitter: 0.0,
            scatter: 0.0,
            blend_mode: 0,
            opacity: 1.0,
        }),
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut cm_buf,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &extras_cm,
    ));
    let tl_a = (cm_buf[(18 * w + 18) as usize] >> 24) & 0xff;
    let tr_a = (cm_buf[(18 * w + 30) as usize] >> 24) & 0xff;
    assert!(
        tl_a > 220 && tr_a < 35,
        "1ch custom mask should modulate quadrants: tl={tl_a}, tr={tr_a}"
    );

    // Two-channel custom mask (hard/soft interleaved) works identically when hardness=1.0
    let mut mask_2ch = Vec::with_capacity(32);
    for &v in &mask_1ch {
        mask_2ch.push(v);
        mask_2ch.push(v / 2);
    }
    let mut cm2_buf = vec![0u32; (w * h) as usize];
    let extras_cm2 = BrushRenderExtras {
        masked_brush: Some(MaskedBrushTip {
            shape: 0,
            custom_mask: Some((4, 4, &mask_2ch)),
            size_scale: 1.0,
            hardness: 1.0,
            ratio: 1.0,
            rotation_rad: 0.0,
            rotation_jitter: 0.0,
            scatter: 0.0,
            blend_mode: 0,
            opacity: 1.0,
        }),
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut cm2_buf,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &extras_cm2,
    ));
    assert_eq!(cm2_buf, cm_buf);
}

#[test]
fn test_pattern_texture_three_modes_and_invert() {
    let w = 32u32;
    let h = 32u32;
    // 4x4 striped pattern: left 2 cols = 255 (paper peak), right 2 cols = 0 (paper valley)
    let mut pat_gray = vec![0u8; 16];
    for y in 0..4 {
        for x in 0..4 {
            pat_gray[y * 4 + x] = if x < 2 { 255 } else { 0 };
        }
    }
    let dab = BrushDab::simple_circle(16.0, 16.0, 24.0);
    let color = 0xFF20_80FF;

    // Strength = 0 must match no-pattern baseline identically
    let mut no_pat = vec![0u32; (w * h) as usize];
    let mut zero_pat = vec![0u32; (w * h) as usize];
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut no_pat,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &BrushRenderExtras::default(),
    ));
    let pat_zero = PatternTexture {
        width: 4,
        height: 4,
        gray: &pat_gray,
        scale: 2.0,
        strength: 0.0,
        mode: 2,
        invert: false,
        offset_x: 0.0,
        offset_y: 0.0,
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut zero_pat,
        w,
        h,
        &[dab],
        color,
        1.0,
        0,
        1,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &BrushRenderExtras {
            pattern: Some(pat_zero),
            ..Default::default()
        },
    ));
    assert_eq!(zero_pat, no_pat);

    // Test all 3 modes at strength=1.0: peaks (x=16 -> u=8.25 -> col 0) > valleys (x=20 -> u=10.25 -> col 2)
    let peak_idx = (16 * w + 16) as usize;
    let valley_idx = (16 * w + 20) as usize;
    for mode in 0..=2u32 {
        let mut buf = vec![0u32; (w * h) as usize];
        let pat = PatternTexture {
            width: 4,
            height: 4,
            gray: &pat_gray,
            scale: 2.0,
            strength: 1.0,
            mode,
            invert: false,
            offset_x: 0.0,
            offset_y: 0.0,
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras {
                pattern: Some(pat),
                ..Default::default()
            },
        ));
        let peak_a = (buf[peak_idx] >> 24) & 0xff;
        let valley_a = (buf[valley_idx] >> 24) & 0xff;
        assert!(
            peak_a >= 240 && valley_a <= 20,
            "pattern mode {mode} failed: peak_a={peak_a}, valley_a={valley_a}"
        );

        // Inverted pattern swaps peak and valley!
        let mut inv_buf = vec![0u32; (w * h) as usize];
        let inv_pat = PatternTexture {
            invert: true,
            ..pat
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut inv_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras {
                pattern: Some(inv_pat),
                ..Default::default()
            },
        ));
        let inv_peak_a = (inv_buf[peak_idx] >> 24) & 0xff;
        let inv_valley_a = (inv_buf[valley_idx] >> 24) & 0xff;
        assert!(
            inv_valley_a >= 240 && inv_peak_a <= 20,
            "inverted pattern mode {mode} failed: peak_a={inv_peak_a}, valley_a={inv_valley_a}"
        );
    }
}

#[test]
fn selection_coverage_scales_paint_and_erase_once_per_wash_stroke() {
    // Exercise every coverage value, including 1 (the lightest possible edge).
    let selection: Vec<u8> = (0..=255).collect();
    let mask = Some(selection.as_slice());
    let dab = BrushDab::simple_circle(128.0, 0.5, 512.0);
    for erase in [false, true] {
        let initial = vec![if erase { 0xFF12_3456 } else { 0 }; 256];
        let expected: Vec<u8> = selection
            .iter()
            .map(|&a| if erase { 255 - a } else { a })
            .collect();
        let alpha = |pixels: &[u32]| pixels.iter().map(|p| (p >> 24) as u8).collect::<Vec<_>>();
        let mut build = initial.clone();
        assert!(cpu_brush_draw_dabs_buildup(
            &mut build,
            256,
            1,
            &[dab],
            0xFF12_3456,
            1.0,
            0,
            3,
            erase,
            None,
            mask,
            false,
            0.0,
            0.0,
            0.0,
            0.0,
            0,
        ));
        assert_eq!(alpha(&build), expected);

        let mut pixels = initial;
        let mut wash = FlatBrushWashStore::from_pixels(&pixels, 256, 1);
        for _ in 0..2 {
            assert!(cpu_brush_draw_dabs_wash(
                &mut pixels,
                256,
                1,
                &[dab; 4],
                0xFF12_3456,
                1.0,
                0,
                3,
                erase,
                true,
                None,
                mask,
                false,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                &mut wash,
            ));
            assert_eq!(alpha(&pixels), expected);
        }
    }
}

#[test]
fn selection_coverage_modulates_single_and_overlapping_stamps() {
    let mask: &[u8] = &[0, 1, 64, 128, 192, 254, 255];
    for shape in [0, 1] {
        let point =
            cpu_brush_single_stamp_point(3.5, 0.5, 16.0, shape, false, 0, 0.0, false, false);
        let mut wash_pixels = vec![0; mask.len()];
        let mut wash = FlatWashStore::from_pixels(&wash_pixels, 7, 1);
        for points in [&[point][..], &[point, point][..]] {
            let mut direct = vec![0; mask.len()];
            assert!(cpu_brush_draw_points(
                &mut direct,
                7,
                1,
                points,
                0xFFFF_FFFF,
                shape,
                1,
                0.0,
                false,
                true,
                None,
                Some(mask),
                false,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
            ));
            assert!(cpu_brush_draw_points_wash(
                &mut wash_pixels,
                7,
                1,
                points,
                0xFFFF_FFFF,
                shape,
                1,
                0.0,
                false,
                None,
                Some(mask),
                false,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                &mut wash,
            ));
            assert_eq!(direct, wash_pixels);
            for (&pixel, &coverage) in direct.iter().zip(mask) {
                assert_eq!((pixel >> 24) as u8, coverage);
            }
        }
    }
}
