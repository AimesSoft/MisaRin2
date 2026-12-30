use super::interior::pack_argb;
use super::*;
use crate::rin::CanvasLayerBlendMode;

#[test]
fn edt_2d_single_point_matches_euclidean_distance() {
    const INF: f32 = 1e19;
    let mut seeds = vec![INF; 9 * 9];
    seeds[4 * 9 + 4] = 0.0;
    let d = edt_2d(&seeds, 9, 9);
    assert!((d[4 * 9 + 4] - 0.0).abs() < 1e-4);
    assert!((d[4 * 9 + 7] - 3.0).abs() < 1e-4);
    assert!((d[7 * 9 + 8] - 5.0).abs() < 1e-4); // 3-4-5 right triangle
}

#[test]
fn expand_and_shrink_exact_on_feathered_ramp() {
    // 1D horizontal ramp: 0 at x<5, 0.25 at x=5, 1.0 at x>=6
    let w = 16;
    let h = 1;
    let mut a = vec![0.0f32; w];
    a[5] = 0.25;
    for x in 6..12 {
        a[x] = 1.0;
    }
    let exp3 = expand_alpha_field(&a, w, h, 3.0);
    // At x=2 (dist 3 from x=5 where a=0.25): 0.25 + 3 - 3 = 0.25
    assert!((exp3[2] - 0.25).abs() < 1e-4, "exp3[2]={}", exp3[2]);
    // At x=3 (dist 2 from x=5): min(1, 0.25 + 1) = 1.0
    assert!((exp3[3] - 1.0).abs() < 1e-4, "exp3[3]={}", exp3[3]);
    assert!((exp3[1] - 0.0).abs() < 1e-4, "exp3[1]={}", exp3[1]);

    let exp_half = expand_alpha_field(&a, w, h, 0.5);
    // Sharp right edge at x=11 (a=1.0), x=12 (a=0.0): dist 1 -> 1.0 + 0.5 - 1.0 = 0.5
    assert!(
        (exp_half[12] - 0.5).abs() < 1e-4,
        "exp_half[12]={}",
        exp_half[12]
    );
    assert!(
        (exp_half[13] - 0.0).abs() < 1e-4,
        "exp_half[13]={}",
        exp_half[13]
    );

    // Shrink is exact dual of expand (use 2D 7x7 square inside 16x16 so top/bottom aren't clipped)
    let mut sq = vec![0.0f32; 16 * 16];
    for y in 4..11 {
        for x in 4..11 {
            sq[y * 16 + x] = 1.0;
        }
    }
    let sh2 = shrink_alpha_field(&sq, 16, 16, 2.0);
    assert!(
        sh2[4 * 16 + 7] < 0.01,
        "edge pixel should shrink away: {}",
        sh2[4 * 16 + 7]
    );
    assert!(
        (sh2[7 * 16 + 7] - 1.0).abs() < 1e-4,
        "deep interior should remain 1.0: {}",
        sh2[7 * 16 + 7]
    );
}

#[test]
fn pattern_tiling_and_phase_offset() {
    // 2x2 checkerboard pattern: (10,20,30,255), (40,50,60,255) / (70,80,90,255), (100,110,120,0)
    let pat = psd::PatternData {
        id: "test-id".to_string(),
        name: "test".to_string(),
        width: 2,
        height: 2,
        rgba: vec![
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 0,
        ],
    };
    let fill = psd::PatternFillData {
        pattern_id: "test-id".to_string(),
        pattern_name: "test".to_string(),
        scale: 100.0,
        phase_x: 1.0,
        phase_y: 0.0,
        linked: true,
    };
    let out = render_pattern_rgba(&pat, &fill, 4, 2, 0.0, 0.0, None).unwrap();
    // With phase_x = 1.0, x=0 samples sx = (0 - 1) mod 2 = 1 -> (40,50,60,255)
    assert_eq!(&out[0..4], &[40, 50, 60, 255]);
    // x=1 samples sx = 0 -> (10,20,30,255)
    assert_eq!(&out[4..8], &[10, 20, 30, 255]);
    // row 1, x=0 samples (sx=1, sy=1) -> (100,110,120,0)
    assert_eq!(&out[16..20], &[100, 110, 120, 0]);
}

#[test]
fn drop_shadow_and_stroke_and_color_overlay_render_accurately() {
    // Build a minimal valid 16x16 8-bit RGB PSD in memory just to construct `EffectContext`
    let mut psd_bytes = Vec::new();
    psd_bytes.extend_from_slice(b"8BPS");
    psd_bytes.extend_from_slice(&1u16.to_be_bytes()); // v1
    psd_bytes.extend_from_slice(&[0u8; 6]);
    psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // 3 channels
    psd_bytes.extend_from_slice(&16u32.to_be_bytes()); // height
    psd_bytes.extend_from_slice(&16u32.to_be_bytes()); // width
    psd_bytes.extend_from_slice(&8u16.to_be_bytes()); // 8-bit
    psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // RGB
    psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // color mode data
    psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // image resources
    psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // layer & mask info
    psd_bytes.extend_from_slice(&0u16.to_be_bytes()); // raw compression
    psd_bytes.extend_from_slice(&vec![255u8; 16 * 16 * 3]); // image data
    let psd = psd::Psd::from_bytes(&psd_bytes).unwrap();

    let w = 16;
    let h = 16;
    let ctx = EffectContext {
        psd: &psd,
        icc: None,
        width: w,
        height: h,
        pad: 0,
        reference_point: None,
    };

    // 4x4 blue square at (4..8, 4..8)
    let mut body = vec![0u32; w * h];
    let mut sa = vec![0.0f32; w * h];
    for y in 4..8 {
        for x in 4..8 {
            body[y * w + x] = pack_argb(0, 0, 255, 255);
            sa[y * w + x] = 1.0;
        }
    }

    // 1. Color overlay (red) + Outside stroke (green, 2px) + Drop shadow (black, angle 180 -> +4px right, blur 0, layerConceals=true)
    let mut fx = psd::LayerEffects::default();
    fx.color_overlays.push(psd::ColorOverlayEffect {
        enabled: true,
        blend_mode: *b"norm",
        color: [200, 10, 10],
        opacity: 1.0,
    });
    fx.strokes.push(psd::StrokeEffect {
        enabled: true,
        position: psd::StrokePosition::Outside,
        blend_mode: *b"norm",
        opacity: 1.0,
        size: 2.0,
        paint: psd::StrokePaint::SolidColor([0, 255, 0]),
        overprint: false,
    });
    fx.drop_shadows.push(psd::DropShadowEffect {
        enabled: true,
        blend_mode: *b"norm",
        color: [0, 0, 0],
        opacity: 1.0,
        use_global_light: false,
        angle: 180.0,
        distance: 4.0,
        spread: 0.0,
        size: 0.0,
        layer_conceals: true,
    });

    let mut dst = vec![pack_argb(255, 255, 255, 255); w * h];
    composite_layer_with_effects(
        &ctx,
        &fx,
        &mut dst,
        &body,
        &sa,
        1.0,
        1.0,
        CanvasLayerBlendMode::Normal,
        false,
        false,
        None,
    );

    // Interior (5,5) should be red Color Overlay
    assert_eq!(dst[5 * w + 5], pack_argb(200, 10, 10, 255));
    // Outside stroke at (2,5) and (9,5) should be green
    assert_eq!(dst[5 * w + 2], pack_argb(0, 255, 0, 255));
    assert_eq!(dst[5 * w + 9], pack_argb(0, 255, 0, 255));
    // Drop shadow extends to x=8..12; x=10..12 (outside 2px stroke) should be black
    assert_eq!(dst[5 * w + 11], pack_argb(0, 0, 0, 255));
    // Beyond shadow at (13,5) should remain white
    assert_eq!(dst[5 * w + 13], pack_argb(255, 255, 255, 255));

    // 2. Verify `infx == true` scales Color Overlay with `fill_opacity = 0.0`, while stroke stays opaque!
    let mut dst_infx = vec![pack_argb(255, 255, 255, 255); w * h];
    composite_layer_with_effects(
        &ctx,
        &fx,
        &mut dst_infx,
        &body,
        &sa,
        1.0,
        0.0,
        CanvasLayerBlendMode::Normal,
        true,
        false,
        None,
    );
    // Interior (5,5) is white because fill_opacity=0 attenuated both body + infx Color Overlay!
    assert_eq!(dst_infx[5 * w + 5], pack_argb(255, 255, 255, 255));
    // Exterior stroke at (2,5) is STILL 100% green!
    assert_eq!(dst_infx[5 * w + 2], pack_argb(0, 255, 0, 255));
}
