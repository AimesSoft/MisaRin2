use std::collections::VecDeque;

use super::*;

#[test]
fn test_cubic_curve_size_and_flow_natural_spline() {
    let size_c = CubicCurve::default_size_taper();
    assert!((size_c.value(0.0) - 0.0).abs() < 1e-6);
    assert!((size_c.value(0.35) - 0.1).abs() < 1e-6);
    assert!((size_c.value(1.0) - 1.0).abs() < 1e-6);
    assert!(size_c.value(0.20) < 0.06);
    assert!(size_c.value(0.70) > 0.45 && size_c.value(0.70) < 0.65);

    let parsed = CubicCurve::parse_str(&size_c.to_curve_string());
    assert!((parsed.eval_lut(0.35) - 0.1).abs() < 0.005);

    let flow_c = CubicCurve::default_flow_ramp();
    assert!((flow_c.value(0.0) - 0.0).abs() < 1e-6);
    assert!((flow_c.value(0.0361991) - 0.266332).abs() < 1e-4);
    assert!((flow_c.value(0.0678731) - 0.994975).abs() < 1e-4);
    assert!((flow_c.value(1.0) - 1.0).abs() < 1e-6);
}

#[test]
fn test_cubic_curve_corner_point_c0() {
    let c = CubicCurve::parse_str("0,0;0.5,0.2@;1,1;");
    assert!((c.value(0.0) - 0.0).abs() < 1e-6);
    assert!((c.value(0.5) - 0.2).abs() < 1e-6);
    assert!((c.value(1.0) - 1.0).abs() < 1e-6);
    // Each side of a 3-point C0 corner is an independent 2-point straight segment.
    assert!((c.value(0.25) - 0.1).abs() < 1e-6);
    assert!((c.value(0.75) - 0.6).abs() < 1e-6);
}

#[test]
fn test_alpha_darken_creamy_wash_cap_and_flow() {
    let mut a = 0.0f32;
    let mut avg = 0.0f32;
    for _ in 0..20 {
        avg = update_average_opacity(avg, 0.5);
        a = alpha_darken_wash_alpha(a, 0.5, 0.5, 1.0, avg, true);
    }
    assert!((a - 0.5).abs() < 1e-3, "wash cap failed: a={a}");

    let a1 = alpha_darken_wash_alpha(0.0, 1.0, 1.0, 0.2, 1.0, true);
    assert!((a1 - 0.2).abs() < 1e-5);
    let a2 = alpha_darken_wash_alpha(a1, 1.0, 1.0, 0.2, 1.0, true);
    assert!((a2 - 0.36).abs() < 1e-5);
}

#[test]
fn test_auto_spacing_and_floor() {
    assert!((calc_auto_spacing(40.0, 0.8) - 0.8 * 40.0f32.sqrt()).abs() < 1e-5);
    assert!((calc_auto_spacing(0.5, 0.8) - 0.4).abs() < 1e-5);
    let (sx, sy) = effective_spacing_2d(0.5, 0.5, true, 0.8, 0.1, false, 1.0);
    assert_eq!(sx, MIN_DISTANCE_SPACING);
    assert_eq!(sy, MIN_DISTANCE_SPACING);
}

#[test]
fn test_elliptical_tip_mask_hard_aa_and_supersampling() {
    let m40 = EllipticalTipMask::new(40.0, 1.0, 1.0, 1.0, 1.0, 2, true);
    assert_eq!(m40.supersample, 1);
    assert_eq!(m40.coverage_at_point(0.0, 0.0), 1.0);
    assert_eq!(m40.coverage_at_point(20.5, 0.0), 0.0);
    let edge = m40.coverage_at_point(19.5, 0.0);
    assert!(edge > 0.1 && edge < 0.9, "edge AA should be smooth: {edge}");

    let m5 = EllipticalTipMask::new(5.0, 1.0, 1.0, 1.0, 1.0, 2, true);
    assert_eq!(m5.supersample, 3);
    let m05 = EllipticalTipMask::new(0.5, 1.0, 1.0, 1.0, 1.0, 2, true);
    assert_eq!(m05.supersample, 6);
}

#[test]
fn test_elliptical_tip_mask_zero_fade_soft_airbrush_all_sizes() {
    // Airbrush / Gaussian tips with hfade=0, vfade=0 must stay centered at 1.0
    // and decay monotonically to 0.0 at every diameter (from 0.5px to 300px).
    for &(diam, aa) in &[
        (0.5f32, true),
        (1.5, false),
        (5.0, false),
        (5.0, true),
        (60.0, false),
        (100.0, false),
        (100.0, true),
        (300.0, false),
    ] {
        let mask = EllipticalTipMask::new(diam, 1.0, 0.0, 0.0, 1.0, 2, aa);
        let center = mask.coverage_at_point(0.0, 0.0);
        assert!(
            (center - 1.0).abs() < 1e-5,
            "center coverage must be 1.0 for diam={diam}, aa={aa}, got {center}"
        );
        let r = diam * 0.5;
        let q1 = mask.coverage_at_point(r * 0.25, 0.0);
        let q2 = mask.coverage_at_point(r * 0.50, 0.0);
        let q3 = mask.coverage_at_point(r * 0.75, 0.0);
        let outside = mask.coverage_at_point(r * 1.02, 0.0);
        assert!(
            q1.is_finite() && q2.is_finite() && q3.is_finite(),
            "non-finite soft mask coverage for diam={diam}"
        );
        assert!(
            center > q1 && q1 > q2 && q2 > q3 && q3 > 0.0 && outside == 0.0,
            "expected strict smooth decay for diam={diam}, aa={aa}: c={center}, q1={q1}, q2={q2}, q3={q3}, out={outside}"
        );
        let px_center = mask.pixel_coverage(0.0, 0.0, 0.0, 1.0);
        let min_expected = if diam >= 2.0 { 0.5 } else { 0.03 };
        assert!(
            px_center > min_expected && px_center.is_finite(),
            "pixel center coverage must remain positive for diam={diam}, got {px_center}"
        );
    }
}

#[test]
fn test_tilt_elevation_and_direction() {
    assert!((compute_tilt_elevation(0.0, 0.0, 60.0, 60.0) - 1.0).abs() < 1e-6);
    assert!((compute_tilt_elevation(60.0, 0.0, 60.0, 60.0) - 0.0).abs() < 1e-6);
    assert!((compute_tilt_direction(0.0, 0.0, 0.0) - 0.25).abs() < 1e-6);
}

#[test]
fn subpixel_hard_tips_keep_their_area_across_pixel_edges() {
    for (width, ratio) in [(0.04, 1.0), (0.535, 1.0), (0.75, 0.4), (0.999, 1.0)] {
        let m = EllipticalTipMask::new(width, ratio, 1.0, 1.0, 1.0, 2, true);
        let area = std::f32::consts::PI * width * (width * ratio) * 0.25;
        let cov = |x, y| m.pixel_coverage(x, y, 0.0, 1.0);
        assert!((cov(0.0, 0.0) - area).abs() < 1e-6);
        assert!((cov(0.5, 0.0) - 0.5 * area).abs() < 1e-6);
        assert!((cov(0.5, 0.5) - 0.25 * area).abs() < 1e-6);
        for i in 0..=64 {
            for j in 0..=64 {
                let x = i as f32 / 64.0;
                let y = j as f32 / 64.0;
                let total =
                    cov(x, y) + cov(x - 1.0, y) + cov(x, y - 1.0) + cov(x - 1.0, y - 1.0);
                assert!((total - area).abs() < 1e-6);
                assert_eq!(cov(x, y), cov(-x, -y));
            }
        }
    }
}

#[test]
fn subpixel_hard_tip_matches_independent_strip_integration() {
    // Integrate vertical slices at a much finer resolution than the old
    // point grid, including the four different ways a pixel clips a tip.
    let mask = EllipticalTipMask::new(0.9, 0.6, 1.0, 1.0, 1.0, 2, true);
    let rx = 0.5 * f64::from(mask.effective_w);
    let ry = 0.5 * f64::from(mask.effective_h);
    const N: usize = 4096;
    for dx in [0.1, 0.42, 0.55, 0.73, 0.93] {
        for dy in [0.13, 0.35, 0.52, 0.65, 0.75] {
            let mut sum = 0.0;
            for i in 0..N {
                let x = f64::from(dx) - 0.5 + (i as f64 + 0.5) / N as f64;
                let h = ry * (1.0 - (x / rx).powi(2)).max(0.0).sqrt();
                let top = h.min(f64::from(dy) + 0.5);
                let bottom = (-h).max(f64::from(dy) - 0.5);
                sum += (top - bottom).max(0.0);
            }
            let actual = mask.pixel_coverage(dx, dy, 0.0, 1.0);
            assert!((f64::from(actual) - sum / N as f64).abs() < 1e-5);
        }
    }
}

#[test]
fn hard_ellipse_grid_matches_individual_subpixel_coverage() {
    for (width, ratio) in [
        (1.0, 1.0),
        (1.0, 0.4),
        (1.2, 0.7),
        (1.6, 0.5),
        (3.4, 1.0),
        (9.999, 0.92),
        (13.0, 0.7),
        (24.0, 0.02),
    ] {
        let m = EllipticalTipMask::new(width, ratio, 1.0, 1.0, 1.0, 2, true);
        let n = m.supersample;
        assert!(n == 3 || n == 6);
        let inv = 1.0 / n as f32;
        let reference = |dx: f32, dy: f32| {
            let mut acc = 0.0;
            for sy in 0..n {
                let y = dy - 0.5 + 0.5 * inv + sy as f32 * inv;
                for sx in 0..n {
                    let x = dx - 0.5 + 0.5 * inv + sx as f32 * inv;
                    acc += m.coverage_at_point(x, y);
                }
            }
            acc / (n * n) as f32
        };
        for i in 0..5000 {
            let a = i as f32 * 0.073;
            let t = match i % 4 {
                0 => 1.0,
                1 => 1.0 - f32::EPSILON,
                2 => 1.0 + f32::EPSILON,
                _ => (i % 173) as f32 * 0.012,
            };
            let sub = (i % n) as f32 * inv + 0.5 * inv - 0.5;
            let dx = a.cos() * t * m.effective_w * 0.5 - sub;
            let dy = a.sin() * t * m.effective_h * 0.5 + sub;
            assert_eq!(m.pixel_coverage(dx, dy, 0.0, 1.0), reference(dx, dy));
        }
    }
}

#[test]
fn rolling_speed_retains_the_exact_sorted_window() {
    let mut sm = StrokeSpeedSmoother::new();
    for _ in 0..2 {
        let mut t = 0.0;
        let mut history = VecDeque::new();
        sm.next_speed(0.0, 0.0, t);
        for i in 1..=1100 {
            let dt = match i % 43 {
                0 => -1.0,
                1 => 0.0,
                2 => 2300.0,
                _ if i < 400 => 4.0,
                _ => (i % 31) as f64 / 3.0,
            };
            let last = t;
            t += dt;
            if t > last && t - last < 2000.0 {
                history.push_back(t - last);
                if history.len() > 200 {
                    history.pop_front();
                }
            }
            sm.next_speed(i as f64, 0.0, t);
            let mut sorted = history.iter().copied().collect::<Vec<_>>();
            sorted.sort_by(f64::total_cmp);
            assert_eq!(sm.sorted_diffs, sorted);
            assert_eq!(sm.history.len(), i.min(512));
        }
        sm.reset();
        assert!(sm.sorted_diffs.is_empty());
    }
}

#[test]
fn test_speed_smoother_monotonic_and_clamped() {
    let mut sm = StrokeSpeedSmoother::new();
    assert_eq!(sm.next_speed(0.0, 0.0, 0.0), 0.0);
    let mut s = 0.0;
    for i in 1..=10 {
        s = sm.next_speed(i as f64 * 12.0, 0.0, i as f64 * 8.0);
    }
    assert!(s > 0.02 && s <= 1.0, "unexpected smoothed speed: {s}");
}

#[test]
fn test_rgb_hsv_roundtrip_and_jitter() {
    for &(r, g, b) in &[
        (1.0, 0.0, 0.0),
        (0.0, 1.0, 0.0),
        (0.0, 0.0, 1.0),
        (0.8, 0.4, 0.2),
        (0.5, 0.5, 0.5),
        (0.0, 0.0, 0.0),
    ] {
        let (h, s, v) = rgb_to_hsv(r, g, b);
        let (rr, gg, bb) = hsv_to_rgb(h, s, v);
        assert!((r - rr).abs() < 1e-5);
        assert!((g - gg).abs() < 1e-5);
        assert!((b - bb).abs() < 1e-5);
    }

    let red = 0xCCFF_0000u32;
    let green = apply_hsv_jitter(red, 120.0, 0.0, 0.0);
    assert_eq!(green >> 24, 0xCC);
    assert_eq!((green >> 8) & 0xff, 255);
    assert_eq!((green >> 16) & 0xff, 0);
}

#[test]
fn test_normalize_barrel_rotation_deg_and_rotation_sensor_wrap() {
    assert_eq!(normalize_barrel_rotation_deg(0.0), 0.0);
    assert_eq!(normalize_barrel_rotation_deg(-0.0), 0.0);
    assert_eq!(normalize_barrel_rotation_deg(90.0), 90.0);
    assert_eq!(normalize_barrel_rotation_deg(-90.0), -90.0);
    assert_eq!(normalize_barrel_rotation_deg(180.0), 180.0);
    assert_eq!(normalize_barrel_rotation_deg(-180.0), 180.0);
    assert!((normalize_barrel_rotation_deg(270.0) - (-90.0)).abs() < 1e-9);
    assert!((normalize_barrel_rotation_deg(360.0) - 0.0).abs() < 1e-9);
    assert!((normalize_barrel_rotation_deg(450.0) - 90.0).abs() < 1e-9);
    assert!((normalize_barrel_rotation_deg(-270.0) - 90.0).abs() < 1e-9);
    assert!((normalize_barrel_rotation_deg(540.0) - 180.0).abs() < 1e-9);
    assert_eq!(normalize_barrel_rotation_deg(f64::NAN), 0.0);
    assert_eq!(normalize_barrel_rotation_deg(f64::INFINITY), 0.0);
    assert_eq!(normalize_barrel_rotation_deg(f64::NEG_INFINITY), 0.0);

    // Verify Apple Pencil Pro 0..360 roll angles wrap smoothly instead of clamping at 180 deg.
    let opt = DynamicsCurveOption {
        enabled: true,
        use_curve: true,
        strength_value: 1.0,
        curve_mode: CurveCombineMode::Multiply,
        sensors: vec![SensorCurveConfig {
            sensor: DynamicsSensorId::Rotation,
            enabled: true,
            curve: CubicCurve::identity(),
            param: 0.0,
        }],
    };
    let info_neg90 = StrokeSampleInfo {
        barrel_rotation_deg: -90.0,
        ..StrokeSampleInfo::default()
    };
    let info_270 = StrokeSampleInfo {
        barrel_rotation_deg: 270.0,
        ..StrokeSampleInfo::default()
    };
    let info_180 = StrokeSampleInfo {
        barrel_rotation_deg: 180.0,
        ..StrokeSampleInfo::default()
    };
    let rot_neg90 = opt.compute_rotation_rad(&info_neg90);
    let rot_270 = opt.compute_rotation_rad(&info_270);
    let rot_180 = opt.compute_rotation_rad(&info_180);
    assert!(
        (rot_270 - rot_neg90).abs() < 1e-6,
        "270 deg roll must equal -90 deg roll: rot_270={rot_270}, rot_neg90={rot_neg90}"
    );
    assert!(
        (rot_270 - rot_180).abs() > 0.5,
        "270 deg roll must NOT clamp to 180 deg: rot_270={rot_270}, rot_180={rot_180}"
    );
}
