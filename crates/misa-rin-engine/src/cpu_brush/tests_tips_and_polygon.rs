use super::polygon::polygon_coverage_at_point;
use super::dab_resources::hash_u32;
use super::primitives::*;
use super::*;

#[test]
fn test_rgba_tip_colored_stamp_wash_and_buildup() {
    let w = 48u32;
    let h = 48u32;
    // 4x4 straight ARGB8888 colored brush tip:
    // TL = red, TR = green, BL = blue, BR = transparent
    const R: u32 = 0xFFFF_0000;
    const G: u32 = 0xFF00_FF00;
    const B: u32 = 0xFF00_00FF;
    const T: u32 = 0x0000_0000;
    let tip_px: [u32; 16] = [R, R, G, G, R, R, G, G, B, B, T, T, B, B, T, T];
    let dab = BrushDab::simple_circle(24.0, 24.0, 24.0);
    let extras = BrushRenderExtras {
        rgba_tip: Some((4, 4, &tip_px)),
        ..Default::default()
    };

    // BuildUp mode
    let mut buildup = vec![0u32; (w * h) as usize];
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut buildup,
        w,
        h,
        &[dab],
        0xFF10_1010, // should be superseded by rgba_tip pixel RGB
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
        &extras,
    ));

    // Wash mode
    let mut wash = vec![0u32; (w * h) as usize];
    let mut store = FlatBrushWashStore::from_pixels(&wash, w, h);
    assert!(cpu_brush_draw_dabs_wash_ex(
        &mut wash,
        w,
        h,
        &[dab],
        0xFF10_1010,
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
        &extras,
        &mut store,
    ));

    for (label, buf) in [("buildup", &buildup), ("wash", &wash)] {
        let tl = buf[(16 * w + 16) as usize];
        let tr = buf[(16 * w + 31) as usize];
        let bl = buf[(31 * w + 16) as usize];
        let br = buf[(31 * w + 31) as usize];
        assert!(
            ((tl >> 24) & 0xff) >= 240
                && ((tl >> 16) & 0xff) >= 240
                && ((tl >> 8) & 0xff) <= 15,
            "{label} TL should be red: {tl:#010x}"
        );
        assert!(
            ((tr >> 24) & 0xff) >= 240
                && ((tr >> 8) & 0xff) >= 240
                && ((tr >> 16) & 0xff) <= 15,
            "{label} TR should be green: {tr:#010x}"
        );
        assert!(
            ((bl >> 24) & 0xff) >= 240 && (bl & 0xff) >= 240 && ((bl >> 16) & 0xff) <= 15,
            "{label} BL should be blue: {bl:#010x}"
        );
        assert_eq!(
            (br >> 24) & 0xff,
            0,
            "{label} BR should remain transparent: {br:#010x}"
        );
    }

    // Pattern modulation applies to rgba_tip coverage as well
    let zero_pat = vec![0u8; 16];
    let extras_pat = BrushRenderExtras {
        rgba_tip: Some((4, 4, &tip_px)),
        pattern: Some(PatternTexture {
            width: 4,
            height: 4,
            gray: &zero_pat,
            scale: 1.0,
            strength: 1.0,
            mode: 0,
            invert: false,
            offset_x: 0.0,
            offset_y: 0.0,
        }),
        ..Default::default()
    };
    let mut pat_buf = vec![0u32; (w * h) as usize];
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut pat_buf,
        w,
        h,
        &[dab],
        0xFFFF_FFFF,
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
        &extras_pat,
    ));
    assert!(pat_buf.iter().all(|&p| p == 0));
}

#[test]
fn test_gih_extra_masks_incremental_random_angular_modes() {
    // 4 rotation-invariant 2-channel 4x4 frames with distinct uniform intensities:
    // frame 0 = 60, frame 1 = 125, frame 2 = 190, frame 3 = 255
    let make_const_2ch = |val: u8| -> Vec<u8> { vec![val; 4 * 4 * 2] };
    let f0 = make_const_2ch(60);
    let f1 = make_const_2ch(125);
    let f2 = make_const_2ch(190);
    let f3 = make_const_2ch(255);
    let frames: [(u32, u32, &[u8]); 4] = [(4, 4, &f0), (4, 4, &f1), (4, 4, &f2), (4, 4, &f3)];
    let expected_vals = [60u32, 125, 190, 255];

    let w = 128u32;
    let h = 32u32;
    let centers = [16.0f32, 48.0, 80.0, 112.0];

    // 1) Mode 1 (Incremental): dab 0..3 -> frames 0, 1, 2, 3 in both BuildUp and Wash
    let inc_dabs: Vec<BrushDab> = centers
        .iter()
        .map(|&cx| BrushDab::simple_circle(cx, 16.0, 16.0))
        .collect();
    let extras_inc = BrushRenderExtras {
        extra_masks: Some(&frames),
        frame_selection_mode: 1,
        ..Default::default()
    };
    let mut buf_inc = vec![0u32; (w * h) as usize];
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut buf_inc,
        w,
        h,
        &inc_dabs,
        0xFFFF_0000,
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
        &extras_inc,
    ));
    let mut buf_inc_wash = vec![0u32; (w * h) as usize];
    let mut wash_store = FlatBrushWashStore::from_pixels(&buf_inc_wash, w, h);
    assert!(cpu_brush_draw_dabs_wash_ex(
        &mut buf_inc_wash,
        w,
        h,
        &inc_dabs,
        0xFFFF_0000,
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
        &extras_inc,
        &mut wash_store,
    ));
    for (i, &cx) in centers.iter().enumerate() {
        let a_b = (buf_inc[(16 * w + cx as u32) as usize] >> 24) & 0xff;
        let a_w = (buf_inc_wash[(16 * w + cx as u32) as usize] >> 24) & 0xff;
        let exp = expected_vals[i];
        assert!(
            a_b.abs_diff(exp) <= 2 && a_w.abs_diff(exp) <= 2,
            "Incremental dab {i}: expected ~{exp}, buildup={a_b}, wash={a_w}"
        );
    }

    // 2) Mode 2 (Random): deterministic selection matching hash_u32(seed ^ 0xA5A5_1234) % 4
    let mut rand_dabs = Vec::new();
    let mut rand_expected = Vec::new();
    let w_rand = 256u32;
    for i in 0..8usize {
        let mut d = BrushDab::simple_circle(16.0 + i as f32 * 32.0, 16.0, 16.0);
        d.seed = (i as u32 + 1) * 7919;
        let fidx = (hash_u32(d.seed ^ 0xA5A5_1234) as usize) % frames.len();
        rand_expected.push(expected_vals[fidx]);
        rand_dabs.push(d);
    }
    let mut buf_rand = vec![0u32; (w_rand * h) as usize];
    let extras_rand = BrushRenderExtras {
        extra_masks: Some(&frames),
        frame_selection_mode: 2,
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut buf_rand,
        w_rand,
        h,
        &rand_dabs,
        0xFFFF_0000,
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
        &extras_rand,
    ));
    let mut distinct_alphas = std::collections::HashSet::new();
    for (i, &exp) in rand_expected.iter().enumerate() {
        let cx = 16 + i as u32 * 32;
        let a = (buf_rand[(16 * w_rand + cx) as usize] >> 24) & 0xff;
        assert!(
            a.abs_diff(exp) <= 2,
            "Random dab {i}: expected ~{exp}, got {a}"
        );
        distinct_alphas.insert(exp);
    }
    assert!(
        distinct_alphas.len() >= 3,
        "Random mode should switch across multiple frames: {distinct_alphas:?}"
    );

    // 3) Mode 3 (Angular): 45°, 135°, 225°, 315° -> frames 0, 1, 2, 3
    let angles_deg = [45.0f32, 135.0, 225.0, 315.0];
    let ang_dabs: Vec<BrushDab> = centers
        .iter()
        .zip(angles_deg.iter())
        .map(|(&cx, &deg)| {
            let rad = deg.to_radians();
            let mut d = BrushDab::simple_circle(cx, 16.0, 16.0);
            d.rot_sin = rad.sin();
            d.rot_cos = rad.cos();
            d
        })
        .collect();
    let mut buf_ang = vec![0u32; (w * h) as usize];
    let extras_ang = BrushRenderExtras {
        extra_masks: Some(&frames),
        frame_selection_mode: 3,
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut buf_ang,
        w,
        h,
        &ang_dabs,
        0xFFFF_0000,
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
        &extras_ang,
    ));
    for (i, &cx) in centers.iter().enumerate() {
        let a = (buf_ang[(16 * w + cx as u32) as usize] >> 24) & 0xff;
        let exp = expected_vals[i];
        assert!(
            a.abs_diff(exp) <= 2,
            "Angular dab {i}: expected ~{exp}, got {a}"
        );
    }

    // 4) Mode 0 (Constant): all 4 dabs select frame 0 (60)
    let mut buf_const = vec![0u32; (w * h) as usize];
    let extras_const = BrushRenderExtras {
        extra_masks: Some(&frames),
        frame_selection_mode: 0,
        ..Default::default()
    };
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut buf_const,
        w,
        h,
        &inc_dabs,
        0xFFFF_0000,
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
        &extras_const,
    ));
    for &cx in &centers {
        let a = (buf_const[(16 * w + cx as u32) as usize] >> 24) & 0xff;
        assert!(a.abs_diff(60) <= 2, "Constant mode expected ~60, got {a}");
    }
}

#[test]
fn test_soft_zero_fade_airbrush_eraser_buildup_and_wash() {
    // Airbrush_eraser style: erase=true, BuildUp, hfade=0, vfade=0, opacity=1.0, flow=1.0
    let w = 64u32;
    let h = 64u32;
    let mut pixels = vec![0xFF33_66CCu32; (w * h) as usize];
    let mut dab = BrushDab::simple_circle(32.5, 32.5, 40.0);
    dab.hfade = 0.0;
    dab.vfade = 0.0;
    dab.softness = 1.0;
    dab.opacity = 1.0;
    dab.flow = 1.0;

    // Even with transparent foreground color_argb, erase=true must still erase!
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut pixels,
        w,
        h,
        &[dab],
        0x0000_0000,
        1.0,
        0,
        0,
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
        &BrushRenderExtras::default(),
    ));

    let center_a = (pixels[(32 * w + 32) as usize] >> 24) & 0xff;
    let mid_a = (pixels[(32 * w + 42) as usize] >> 24) & 0xff;
    let outer_a = (pixels[(32 * w + 55) as usize] >> 24) & 0xff;
    assert_eq!(center_a, 0, "soft airbrush eraser center must fully erase");
    assert!(
        mid_a > 60 && mid_a < 200,
        "soft airbrush eraser mid-radius should smoothly partially erase, got alpha={mid_a}"
    );
    assert_eq!(outer_a, 255, "pixels outside tip must remain untouched");

    // Low-flow BuildUp repeated soft erase accumulates smoothly
    let mut low_flow_px = vec![0xFF33_66CCu32; (w * h) as usize];
    let mut low_dab = dab;
    low_dab.flow = 0.25;
    assert!(cpu_brush_draw_dabs_buildup_ex(
        &mut low_flow_px,
        w,
        h,
        &[low_dab, low_dab, low_dab],
        0xFFFF_FFFF,
        1.0,
        0,
        1,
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
        &BrushRenderExtras::default(),
    ));
    let lf_center_a = (low_flow_px[(32 * w + 32) as usize] >> 24) & 0xff;
    assert!(
        lf_center_a < 120 && lf_center_a > 70,
        "3x 0.25 flow buildup erase expected ~108 alpha remaining, got {lf_center_a}"
    );

    // Wash mode soft eraser (hfade=0, vfade=0) also smoothly erases
    let mut wash_px = vec![0xFF33_66CCu32; (w * h) as usize];
    let mut wash_store = FlatBrushWashStore::from_pixels(&wash_px, w, h);
    assert!(cpu_brush_draw_dabs_wash_ex(
        &mut wash_px,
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
        &BrushRenderExtras::default(),
        &mut wash_store,
    ));
    let wash_center_a = (wash_px[(32 * w + 32) as usize] >> 24) & 0xff;
    let wash_mid_a = (wash_px[(32 * w + 42) as usize] >> 24) & 0xff;
    assert_eq!(wash_center_a, 0, "wash soft eraser center must fully erase");
    assert!(
        wash_mid_a > 60 && wash_mid_a < 200,
        "wash soft eraser mid-radius should smoothly partially erase, got {wash_mid_a}"
    );
}

fn naive_fill_polygon_ref(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    vertices: &[(f32, f32)],
    radius: f32,
    color_argb: u32,
    antialias_level: u32,
    softness: f32,
    erase: u8,
    selection: Option<&[u8]>,
) {
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &(x, y) in vertices {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let aa_level = antialias_level.min(9);
    let base_feather = antialias_feather(aa_level);
    let soft = clamp01(softness);
    let softness_feather = radius * soft;
    let feather = if aa_level > 0 {
        base_feather.max(softness_feather)
    } else {
        softness_feather
    };
    let padding = feather + 1.5;
    let min_px = (min_x - padding).floor().max(0.0) as i32;
    let max_px = (max_x + padding).ceil().min((width as f32) - 1.0) as i32;
    let min_py = (min_y - padding).floor().max(0.0) as i32;
    let max_py = (max_y + padding).ceil().min((height as f32) - 1.0) as i32;
    let mut supersample = 1;
    let mut step = 1.0;
    let mut start = 0.0;
    let mut inv_sample_count = 1.0;
    if aa_level > 0 {
        let requires_supersampling = needs_supersampling(radius, aa_level);
        let adaptive_samples = if requires_supersampling {
            supersample_factor(radius).clamp(1, 6)
        } else {
            1
        };
        let desired_samples = (aa_level + 1) as i32 * 2;
        supersample = adaptive_samples.max(desired_samples).clamp(2, 6);
        if feather >= 4.0 && supersample > 2 {
            supersample = 2;
        }
        step = 1.0 / supersample as f32;
        start = -0.5 + step * 0.5;
        inv_sample_count = 1.0 / (supersample * supersample) as f32;
    }
    let src_a = unpack_a(color_argb);
    let src_r = unpack_r(color_argb);
    let src_g = unpack_g(color_argb);
    let src_b = unpack_b(color_argb);
    for y in min_py..=max_py {
        let py = y as f32 + 0.5;
        let row = (y as usize) * (width as usize);
        for x in min_px..=max_px {
            let idx = row + (x as usize);
            let selected = selection_alpha(selection, idx);
            if selected == 0.0 {
                continue;
            }
            let coverage = if supersample <= 1 {
                polygon_coverage_at_point(x as f32 + 0.5, py, vertices, feather)
            } else {
                let mut acc = 0.0;
                for sy in 0..supersample {
                    let sample_py = py + start + sy as f32 * step;
                    for sx in 0..supersample {
                        let sample_px = x as f32 + 0.5 + start + sx as f32 * step;
                        acc += polygon_coverage_at_point(sample_px, sample_py, vertices, feather);
                    }
                }
                acc * inv_sample_count
            };
            if coverage <= 0.0 {
                continue;
            }
            let dst = pixels[idx];
            let alpha = if coverage >= 0.999 {
                src_a
            } else {
                clamp01(coverage * src_a)
            } * selected;
            if alpha <= 0.0 {
                continue;
            }
            pixels[idx] = if erase != 0 {
                blend_erase(dst, alpha)
            } else {
                blend_paint(dst, src_r, src_g, src_b, alpha)
            };
        }
    }
}

fn max_channel_diff(a: u32, b: u32) -> u32 {
    let mut m = 0u32;
    for shift in [0, 8, 16, 24] {
        let ca = (a >> shift) & 0xff;
        let cb = (b >> shift) & 0xff;
        m = m.max(ca.abs_diff(cb));
    }
    m
}

#[test]
fn optimized_fill_polygon_matches_reference_across_shapes_and_modes() {
    let w = 160u32;
    let h = 140u32;
    let n = (w * h) as usize;

    // 1. Axis-aligned rectangle
    let rect = vec![(18.3f32, 22.7), (134.2, 22.7), (134.2, 118.4), (18.3, 118.4)];
    // 2. 64-segment ellipse
    let mut ellipse = Vec::with_capacity(64);
    for i in 0..64 {
        let t = (i as f32 / 64.0) * std::f32::consts::TAU;
        ellipse.push((80.0 + 58.3 * t.cos(), 70.0 + 44.7 * t.sin()));
    }
    // 3. Triangle
    let tri = vec![(80.0f32, 12.5), (144.2, 126.3), (15.8, 126.3)];
    // 4. Concave 10-point star
    let mut star = Vec::with_capacity(10);
    for i in 0..10 {
        let t = (i as f32 / 10.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let r = if i % 2 == 0 { 56.0 } else { 24.0 };
        star.push((80.0 + r * t.cos(), 70.0 + r * t.sin()));
    }

    let mut sel = vec![0u8; n];
    for y in 30..110 {
        for x in 25..135 {
            sel[y * w as usize + x] = if (x + y) % 3 == 0 { 180 } else { 255 };
        }
    }

    let shapes: &[(&str, &[(f32, f32)])] = &[
        ("rect", &rect),
        ("ellipse", &ellipse),
        ("triangle", &tri),
        ("concave_star", &star),
    ];

    for &(name, poly) in shapes {
        let flat: Vec<f32> = poly.iter().flat_map(|&(x, y)| [x, y]).collect();
        for &(aa, radius, soft, color, erase, use_sel) in &[
            (0u32, 4.0f32, 0.0f32, 0xFFE6_3946u32, 0u8, false),
            (1, 6.0, 0.0, 0xCC2A_9D8F, 0, false),
            (2, 10.0, 0.25, 0xFF45_7B9D, 0, true),
            (1, 14.0, 0.5, 0xFFFF_FFFF, 1, false),
            (2, 20.0, 0.6, 0xDD1D_3557, 0, true),
        ] {
            let bg = if erase != 0 { 0xFFAA_BBCC } else { 0x3311_2233 };
            let mut fast = vec![bg; n];
            let mut naive = vec![bg; n];
            let (sel_ptr, sel_len, sel_opt) = if use_sel {
                (sel.as_ptr(), sel.len(), Some(sel.as_slice()))
            } else {
                (std::ptr::null(), 0, None)
            };
            assert_eq!(
                cpu_brush_fill_polygon(
                    fast.as_mut_ptr(),
                    fast.len(),
                    w,
                    h,
                    flat.as_ptr(),
                    flat.len(),
                    radius,
                    color,
                    aa,
                    soft,
                    erase,
                    sel_ptr,
                    sel_len,
                ),
                1
            );
            naive_fill_polygon_ref(
                &mut naive, w, h, poly, radius, color, aa, soft, erase, sel_opt,
            );
            let mut worst = 0u32;
            let mut diff_count = 0usize;
            for i in 0..n {
                let d = max_channel_diff(fast[i], naive[i]);
                if d > worst {
                    worst = d;
                }
                if d > 1 {
                    diff_count += 1;
                }
            }
            assert!(
                worst <= 1,
                "fill_polygon parity mismatch for {name} (aa={aa}, soft={soft}, erase={erase}, sel={use_sel}): worst_diff={worst}, pixels_over_1={diff_count}"
            );
        }
    }
}

#[test]
fn large_filled_ellipse_rasterizes_without_stalling() {
    let w = 1024u32;
    let h = 1024u32;
    let mut pixels = vec![0u32; (w * h) as usize];
    let mut flat = Vec::with_capacity(64 * 2);
    for i in 0..64 {
        let t = (i as f32 / 64.0) * std::f32::consts::TAU;
        flat.push(512.0 + 480.0 * t.cos());
        flat.push(512.0 + 460.0 * t.sin());
    }
    let t0 = std::time::Instant::now();
    assert_eq!(
        cpu_brush_fill_polygon(
            pixels.as_mut_ptr(),
            pixels.len(),
            w,
            h,
            flat.as_ptr(),
            flat.len(),
            12.0,
            0xFF22_66EE,
            2,
            0.0,
            0,
            std::ptr::null(),
            0,
        ),
        1
    );
    let elapsed = t0.elapsed();
    assert_eq!(pixels[(512 * w + 512) as usize], 0xFF22_66EE);
    assert_eq!(pixels[0], 0);
    // Previously ~5–20s in release (and >60s in debug); now milliseconds.
    assert!(
        elapsed.as_millis() < 2000,
        "1024x1024 filled ellipse took {elapsed:?}, expected fast scanline rasterization"
    );
}
