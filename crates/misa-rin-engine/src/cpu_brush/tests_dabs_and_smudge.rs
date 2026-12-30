use crate::blend::BrushBlendMode;
use crate::brush_math::apply_hsv_jitter;

use super::dab_resources::*;
use super::smudge::MAX_SMUDGE_BUFFER_DIM;
use super::tests_stamps::FlatWashStore;
use super::*;

#[test]
fn plain_wash_matches_the_masked_loop_in_pixels_and_alpha() {
    let (w, h) = (37, 31);
    let all = vec![255; (w * h) as usize];
    let dabs: Vec<_> = (0..47)
        .map(|i| {
            let angle = if i % 3 == 0 { i as f32 * 0.17 } else { 0.0 };
            BrushDab {
                opacity: [0.13, 0.9, 1.0, 0.5][i % 4],
                flow: [1.0, 0.7, 0.05][i % 3],
                ratio: [1.0, 0.33][i % 2],
                hfade: if i % 5 == 0 { 0.5 } else { 1.0 },
                rot_sin: angle.sin(),
                rot_cos: angle.cos(),
                ..BrushDab::simple_circle(
                    i as f32 * 0.875 - 2.0,
                    11.4 + angle.sin(),
                    [0.9, 7.4, 18.0][i % 3],
                )
            }
        })
        .collect();
    for erase in [true, false] {
        for creamy in [true, false] {
            for aa in [0, 3] {
                let draw = |selection: Option<&[u8]>| {
                    let mut px: Vec<_> = (0..w * h)
                        .map(|i: u32| i.wrapping_mul(0x5abe_9101))
                        .collect();
                    let mut wash = FlatBrushWashStore::from_pixels(&px, w, h);
                    assert!(cpu_brush_draw_dabs_wash_ex(
                        &mut px,
                        w,
                        h,
                        &dabs,
                        0xc0a8_f290,
                        0.81,
                        0,
                        aa,
                        erase,
                        creamy,
                        None,
                        selection,
                        false,
                        10.0,
                        0.5,
                        0.0,
                        0.0,
                        0,
                        None,
                        &BrushRenderExtras::default(),
                        &mut wash,
                    ));
                    assert!(wash.alpha16.iter().any(|a| *a > 0));
                    (px, wash.alpha16, wash.average_opacity)
                };
                assert_eq!(draw(None), draw(Some(&all)));
            }
        }
    }
}

#[test]
fn test_wash_and_buildup_blend_mode_consistency_and_alpha_lock() {
    let w = 32u32;
    let h = 32u32;
    // Left half opaque warm gray, right half transparent (alpha=0)
    let mut bg = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..16 {
            bg[(y * w + x) as usize] = 0xC0B4_783C; // alpha=192
        }
    }
    let dab = BrushDab::simple_circle(16.0, 16.0, 20.0);
    let brush_color = 0xFF64_C896;

    for mode in [
        BrushBlendMode::Normal.as_u8(),
        BrushBlendMode::Multiply.as_u8(),
        BrushBlendMode::Screen.as_u8(),
        BrushBlendMode::Overlay.as_u8(),
        BrushBlendMode::Difference.as_u8(),
        BrushBlendMode::Color.as_u8(),
    ] {
        let extras = BrushRenderExtras {
            blend_mode: mode,
            alpha_lock: false,
            ..Default::default()
        };
        let mut wash_px = bg.clone();
        let mut store = FlatBrushWashStore::from_pixels(&wash_px, w, h);
        assert!(cpu_brush_draw_dabs_wash_ex(
            &mut wash_px,
            w,
            h,
            &[dab],
            brush_color,
            0.75,
            0,
            1,
            false,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras,
            &mut store,
        ));

        let mut buildup_px = bg.clone();
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buildup_px,
            w,
            h,
            &[dab],
            brush_color,
            0.75,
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
            &extras,
        ));

        // For a single dab at flow=1.0, Wash and BuildUp must produce identical pixels!
        assert_eq!(
            wash_px, buildup_px,
            "Wash vs BuildUp mismatch on blend mode {mode}"
        );
    }

    // Alpha Lock test on Wash + BuildUp + Erase
    let locked_extras = BrushRenderExtras {
        blend_mode: BrushBlendMode::Multiply.as_u8(),
        alpha_lock: true,
        ..Default::default()
    };
    let mut locked_wash = bg.clone();
    let mut store = FlatBrushWashStore::from_pixels(&locked_wash, w, h);
    assert!(cpu_brush_draw_dabs_wash_ex(
        &mut locked_wash,
        w,
        h,
        &[dab],
        brush_color,
        1.0,
        0,
        1,
        false,
        true,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &locked_extras,
        &mut store,
    ));
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            assert_eq!(
                (locked_wash[idx] >> 24) & 0xff,
                (bg[idx] >> 24) & 0xff,
                "Alpha Lock violated at ({x},{y})"
            );
        }
    }
    // Verify left-side RGB actually changed under Multiply
    assert_ne!(
        locked_wash[(16 * w + 12) as usize],
        bg[(16 * w + 12) as usize]
    );

    // Erase under Alpha Lock must leave pixels 100% untouched
    let mut erase_locked = bg.clone();
    let mut store_e = FlatBrushWashStore::from_pixels(&erase_locked, w, h);
    assert!(cpu_brush_draw_dabs_wash_ex(
        &mut erase_locked,
        w,
        h,
        &[dab],
        0xFFFF_FFFF,
        1.0,
        0,
        1,
        true,
        true,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        None,
        &locked_extras,
        &mut store_e,
    ));
    assert_eq!(erase_locked, bg);
}

#[test]
fn test_per_dab_hsv_jitter_in_wash_and_buildup() {
    let w = 48u32;
    let h = 24u32;
    let mut d0 = BrushDab::simple_circle(16.0, 12.0, 14.0);
    let mut d1 = BrushDab::simple_circle(28.0, 12.0, 14.0);
    d0.opacity = 0.5;
    d1.opacity = 0.5;
    let base_color = 0xFFFF_0000; // pure red
    let c0 = apply_hsv_jitter(base_color, 0.0, 0.0, 0.0); // red
    let c1 = apply_hsv_jitter(base_color, 240.0, 0.0, 0.0); // blue

    // Wash mode with per-dab colors: left dab red, right dab blue, overlap never exceeds 0.5 Wash alpha cap
    let mut wash_px = vec![0u32; (w * h) as usize];
    let mut store = FlatBrushWashStore::from_pixels(&wash_px, w, h);
    assert!(cpu_brush_draw_dabs_wash_ex(
        &mut wash_px,
        w,
        h,
        &[d0, d1],
        base_color,
        1.0,
        0,
        1,
        false,
        true,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        Some(&[c0, c1]),
        &BrushRenderExtras::default(),
        &mut store,
    ));

    let left_px = wash_px[(12 * w + 12) as usize];
    let right_px = wash_px[(12 * w + 32) as usize];
    let mid_px = wash_px[(12 * w + 22) as usize];
    assert!(
        ((left_px >> 16) & 0xff) > 200 && (left_px & 0xff) < 30,
        "left should be red: {left_px:#010x}"
    );
    assert!(
        (right_px & 0xff) > 200 && ((right_px >> 16) & 0xff) < 30,
        "right should be blue: {right_px:#010x}"
    );
    let mid_a = (mid_px >> 24) & 0xff;
    assert!(
        mid_a <= 130,
        "Wash alpha cap violated in overlap: alpha={mid_a}"
    );

    // BuildUp mode with per-dab colors
    let mut buildup_px = vec![0u32; (w * h) as usize];
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut buildup_px,
        w,
        h,
        &[d0, d1],
        base_color,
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
        Some(&[c0, c1]),
        &BrushRenderExtras::default(),
    ));
    let b_left = buildup_px[(12 * w + 12) as usize];
    let b_right = buildup_px[(12 * w + 32) as usize];
    assert!(((b_left >> 16) & 0xff) > 200 && (b_left & 0xff) < 30);
    assert!((b_right & 0xff) > 200 && ((b_right >> 16) & 0xff) < 30);
}

#[test]
fn test_points_wash_ex_points_ex_and_spray_ex_blend_and_alpha_lock() {
    let w = 32u32;
    let h = 32u32;
    let mut bg = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..16 {
            bg[(y * w + x) as usize] = 0xFF80_8080;
        }
    }
    let pt = StampPoint {
        x: 16.0,
        y: 16.0,
        radius: 8.0,
        alpha: 1.0,
        rot_sin: 0.0,
        rot_cos: 1.0,
    };
    let extras = BrushRenderExtras {
        blend_mode: BrushBlendMode::Multiply.as_u8(),
        alpha_lock: true,
        ..Default::default()
    };

    // cpu_brush_draw_points_wash_ex
    let mut p_wash = bg.clone();
    let mut store = FlatWashStore::from_pixels(&p_wash, w, h);
    assert!(cpu_brush_draw_points_wash_ex(
        &mut p_wash,
        w,
        h,
        &[pt],
        0xFFFF_0000,
        0,
        1,
        0.0,
        false,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        &extras,
        &mut store,
    ));
    assert_eq!(p_wash[(16 * w + 20) as usize], 0); // transparent side locked
    let hit = p_wash[(16 * w + 12) as usize];
    assert_eq!(hit, 0xFF80_0000); // Multiply(128,128,128 with 255,0,0) = (128,0,0)

    // cpu_brush_draw_points_ex
    let mut p_direct = bg.clone();
    assert!(cpu_brush_draw_points_ex(
        &mut p_direct,
        w,
        h,
        &[pt],
        0xFFFF_0000,
        0,
        1,
        0.0,
        false,
        true,
        None,
        None,
        false,
        10.0,
        0.5,
        0.0,
        0.0,
        0,
        &extras,
    ));
    assert_eq!(p_direct[(16 * w + 20) as usize], 0);
    assert_eq!(p_direct[(16 * w + 12) as usize], 0xFF80_0000);

    // cpu_brush_draw_spray_ex
    let spray_pts = [16.0f32, 16.0, 8.0, 1.0];
    let mut p_spray = bg.clone();
    assert!(cpu_brush_draw_spray_ex(
        &mut p_spray,
        w,
        h,
        &spray_pts,
        0xFFFF_0000,
        0,
        1,
        0.0,
        false,
        true,
        None,
        BrushBlendMode::Multiply.as_u8(),
        true,
    ));
    assert_eq!(p_spray[(16 * w + 20) as usize], 0);
    assert_eq!(p_spray[(16 * w + 12) as usize], 0xFF80_0000);
}

#[test]
fn smudge_resampling_preserves_straight_color_and_clears_hidden_rgb() {
    for alpha in 0..=255u32 {
        let p = alpha << 24 | 0x00e2_1a93;
        let expected = if alpha == 0 { 0 } else { p };
        let sample = |x, y| if (x, y) == (1, 1) { p } else { 0x8874_32ba };
        assert_eq!(sample_argb_bilinear(sample, 3, 3, 1.0, 1.0), expected);
        assert_eq!(sample_argb_bilinear(|_, _| p, 2, 2, 0.37, 0.61), expected);
    }
    // Neighbouring transparent RGB must not tint a partially covered sample.
    let edge = |x, _| if x == 0 { 0xffff_0000 } else { 0x0000_00ff };
    assert_eq!(sample_argb_bilinear(edge, 2, 1, 0.5, 0.0), 0x80ff_0000);
}

#[test]
fn test_smudge_smearing_smooth_gradient_across_color_boundary() {
    let w = 80u32;
    let h = 32u32;
    let mut bg = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            bg[(y * w + x) as usize] = if x < 32 { 0xFFFF_0000 } else { 0xFF00_00FF };
        }
    }
    let dabs: Vec<BrushDab> = (0..10)
        .map(|i| BrushDab::simple_circle(22.0 + i as f32 * 4.0, 16.0, 14.0))
        .collect();
    let params = SmudgeBrushParams {
        smudge_rate: 0.8,
        color_rate: 0.0,
        dulling: false,
        overlay: false,
    };

    // Single-batch render
    let mut pixels_batch = bg.clone();
    let mut state_batch = SmudgeStrokeState::default();
    assert!(cpu_brush_draw_smudge(
        &mut pixels_batch,
        w,
        h,
        &dabs,
        0xFF00_FF00,
        1.0,
        0,
        1,
        None,
        None,
        &BrushRenderExtras::default(),
        params,
        None,
        &mut state_batch,
    ));
    assert!(state_batch.initialized);

    // Incremental 1-dab-per-call render with shared state must match bit-for-bit
    let mut pixels_inc = bg.clone();
    let mut state_inc = SmudgeStrokeState::default();
    for dab in &dabs {
        assert!(cpu_brush_draw_smudge(
            &mut pixels_inc,
            w,
            h,
            &[*dab],
            0xFF00_FF00,
            1.0,
            0,
            1,
            None,
            None,
            &BrushRenderExtras::default(),
            params,
            None,
            &mut state_inc,
        ));
    }
    assert_eq!(pixels_batch, pixels_inc);

    // Verify smooth red-to-blue smear dragged into the right (blue) half
    let r_at = |x: u32| ((pixels_batch[(16 * w + x) as usize] >> 16) & 0xff) as i32;
    let b_at = |x: u32| (pixels_batch[(16 * w + x) as usize] & 0xff) as i32;
    let a_at = |x: u32| (pixels_batch[(16 * w + x) as usize] >> 24) & 0xff;
    assert_eq!(a_at(34), 255);
    assert_eq!(a_at(42), 255);
    assert!(
        r_at(34) > 120 && r_at(34) > r_at(40) && r_at(40) > r_at(48) && r_at(48) > 10,
        "Expected monotonic red smear decay: r(34)={}, r(40)={}, r(48)={}",
        r_at(34),
        r_at(40),
        r_at(48)
    );
    assert!(
        b_at(34) < b_at(40) && b_at(40) < b_at(48) && b_at(70) == 255,
        "Expected monotonic blue rise: b(34)={}, b(40)={}, b(48)={}",
        b_at(34),
        b_at(40),
        b_at(48)
    );

    // Verify oversized brush diameter caps local buffer dimension at <= 128
    let mut big_state = SmudgeStrokeState::default();
    let big_dab = BrushDab::simple_circle(40.0, 16.0, 320.0);
    let mut big_px = bg.clone();
    assert!(cpu_brush_draw_smudge(
        &mut big_px,
        w,
        h,
        &[big_dab],
        0xFFFF_FFFF,
        1.0,
        0,
        1,
        None,
        None,
        &BrushRenderExtras::default(),
        params,
        None,
        &mut big_state,
    ));
    assert!(
        big_state.width <= MAX_SMUDGE_BUFFER_DIM && big_state.height <= MAX_SMUDGE_BUFFER_DIM
    );
}

#[test]
fn test_smudge_dulling_smooth_blend_preserves_tip_shape() {
    let w = 64u32;
    let h = 48u32;
    let mut bg = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            bg[(y * w + x) as usize] = if x < 28 { 0xFFFF_0000 } else { 0xFF00_00FF };
        }
    }
    // Build a 2-channel 4x4 top-half-only custom mask to verify Dulling preserves exact tip silhouette.
    let mut top_mask_2ch = Vec::with_capacity(4 * 4 * 2);
    for y in 0..4 {
        for _x in 0..4 {
            let v = if y < 2 { 255u8 } else { 0u8 };
            top_mask_2ch.push(v);
            top_mask_2ch.push(v);
        }
    }

    let dabs = [
        BrushDab::simple_circle(20.0, 24.0, 16.0),
        BrushDab::simple_circle(28.0, 24.0, 16.0),
        BrushDab::simple_circle(36.0, 24.0, 16.0),
    ];
    let params = SmudgeBrushParams {
        smudge_rate: 0.75,
        color_rate: 0.0,
        dulling: true,
        overlay: false,
    };
    let mut px = bg.clone();
    let mut state = SmudgeStrokeState::default();
    assert!(cpu_brush_draw_smudge(
        &mut px,
        w,
        h,
        &dabs,
        0xFF00_FF00,
        1.0,
        0,
        1,
        Some((4, 4, &top_mask_2ch)),
        None,
        &BrushRenderExtras::default(),
        params,
        None,
        &mut state,
    ));
    assert!(state.initialized);

    // Top half of dab 2 (y=19, x=36) was painted with mixed red+blue dull color
    let blended = px[(19 * w + 36) as usize];
    let br = (blended >> 16) & 0xff;
    let bb = blended & 0xff;
    assert!(
        br > 60 && bb > 60,
        "Dulling should blend red and blue in top half: pixel={blended:#010x}"
    );
    // Bottom half of dab 2 (y=29, x=36) was masked out -> remains untouched pure blue!
    assert_eq!(
        px[(29 * w + 36) as usize],
        0xFF00_00FF,
        "Dulling must preserve custom tip silhouette"
    );
}

#[test]
fn test_smudge_transparent_canvas_with_color_rate_paints_foreground() {
    let w = 48u32;
    let h = 32u32;
    let fg = 0xFF20_A0FF;
    let dabs = [
        BrushDab::simple_circle(16.0, 16.0, 14.0),
        BrushDab::simple_circle(24.0, 16.0, 14.0),
        BrushDab::simple_circle(32.0, 16.0, 14.0),
    ];

    for dulling in [false, true] {
        // With color_rate > 0 on empty transparent canvas -> must visibly paint foreground!
        let mut px = vec![0u32; (w * h) as usize];
        let mut state = SmudgeStrokeState::default();
        let params = SmudgeBrushParams {
            smudge_rate: 0.7,
            color_rate: 0.5,
            dulling,
            overlay: false,
        };
        assert!(cpu_brush_draw_smudge(
            &mut px,
            w,
            h,
            &dabs,
            fg,
            1.0,
            0,
            1,
            None,
            None,
            &BrushRenderExtras::default(),
            params,
            None,
            &mut state,
        ));
        for x in [16u32, 24, 32] {
            let p = px[(16 * w + x) as usize];
            let a = (p >> 24) & 0xff;
            let r = (p >> 16) & 0xff;
            let g = (p >> 8) & 0xff;
            let b = p & 0xff;
            assert!(
                a >= 110 && r <= 40 && g >= 145 && b >= 240,
                "dulling={dulling} failed to paint fg on transparent canvas at x={x}: {p:#010x}"
            );
        }

        // With color_rate == 0 on empty transparent canvas -> stays transparent
        let mut empty_px = vec![0u32; (w * h) as usize];
        let mut empty_state = SmudgeStrokeState::default();
        let pure_smudge = SmudgeBrushParams {
            smudge_rate: 0.8,
            color_rate: 0.0,
            dulling,
            overlay: false,
        };
        assert!(cpu_brush_draw_smudge(
            &mut empty_px,
            w,
            h,
            &dabs,
            fg,
            1.0,
            0,
            1,
            None,
            None,
            &BrushRenderExtras::default(),
            pure_smudge,
            None,
            &mut empty_state,
        ));
        assert!(empty_px.iter().all(|&p| p == 0));
    }
}

#[test]
fn test_smudge_overlay_backdrop_and_alpha_lock() {
    let w = 64u32;
    let h = 32u32;
    let mut backdrop = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            backdrop[(y * w + x) as usize] = if x < 32 { 0xFFFF_0000 } else { 0xFF00_00FF };
        }
    }
    let dabs = [
        BrushDab::simple_circle(22.0, 16.0, 14.0),
        BrushDab::simple_circle(30.0, 16.0, 14.0),
        BrushDab::simple_circle(38.0, 16.0, 14.0),
    ];

    // 1) Overlay backdrop cross-layer sampling onto an empty active layer (both Smearing & Dulling)
    for dulling in [false, true] {
        let mut layer = vec![0u32; (w * h) as usize];
        let mut state = SmudgeStrokeState::default();
        let params = SmudgeBrushParams {
            smudge_rate: 0.8,
            color_rate: 0.0,
            dulling,
            overlay: true,
        };
        assert!(cpu_brush_draw_smudge(
            &mut layer,
            w,
            h,
            &dabs,
            0xFF00_FF00,
            1.0,
            0,
            1,
            None,
            None,
            &BrushRenderExtras::default(),
            params,
            Some(&backdrop),
            &mut state,
        ));
        let p_left = layer[(16 * w + 22) as usize];
        let p_right = layer[(16 * w + 38) as usize];
        assert!(
            ((p_left >> 24) & 0xff) > 150 && ((p_left >> 16) & 0xff) > 200,
            "overlay dulling={dulling} should sample red from backdrop: {p_left:#010x}"
        );
        assert!(
            ((p_right >> 24) & 0xff) > 150 && ((p_right >> 16) & 0xff) > 80,
            "overlay dulling={dulling} should drag red across to x=38: {p_right:#010x}"
        );

        // With overlay=false, backdrop is ignored and empty layer stays empty
        let mut no_ov = vec![0u32; (w * h) as usize];
        let mut no_ov_state = SmudgeStrokeState::default();
        assert!(cpu_brush_draw_smudge(
            &mut no_ov,
            w,
            h,
            &dabs,
            0xFF00_FF00,
            1.0,
            0,
            1,
            None,
            None,
            &BrushRenderExtras::default(),
            SmudgeBrushParams {
                overlay: false,
                ..params
            },
            Some(&backdrop),
            &mut no_ov_state,
        ));
        assert!(no_ov.iter().all(|&p| p == 0));
    }

    // 2) Alpha Lock protection: top half opaque (red left / blue right), bottom half transparent
    let mut half_bg = vec![0u32; (w * h) as usize];
    for y in 0..16 {
        for x in 0..w {
            half_bg[(y * w + x) as usize] = if x < 32 { 0xC0FF_0000 } else { 0xC000_00FF };
        }
    }
    let locked_extras = BrushRenderExtras {
        alpha_lock: true,
        ..Default::default()
    };
    for dulling in [false, true] {
        let mut px = half_bg.clone();
        let mut state = SmudgeStrokeState::default();
        let params = SmudgeBrushParams {
            smudge_rate: 0.8,
            color_rate: 0.3,
            dulling,
            overlay: false,
        };
        assert!(cpu_brush_draw_smudge(
            &mut px,
            w,
            h,
            &dabs,
            0xFF00_FF00,
            1.0,
            0,
            1,
            None,
            None,
            &locked_extras,
            params,
            None,
            &mut state,
        ));
        for i in 0..px.len() {
            assert_eq!(
                (px[i] >> 24) & 0xff,
                (half_bg[i] >> 24) & 0xff,
                "Smudge dulling={dulling} violated alpha_lock at pixel {i}"
            );
        }
        // Verify opaque region RGB actually blended
        assert_ne!(px[(14 * w + 34) as usize], half_bg[(14 * w + 34) as usize]);
    }
}
