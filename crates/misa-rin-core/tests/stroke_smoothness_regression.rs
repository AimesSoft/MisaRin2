//! Regression tests verifying root-cause fixes for `stabilizer == 0` stroke smoothness:
//! 1. Cross-segment `stroke_residual` arc-length phase accumulation (`cpu_brush_sample_segment_points_with_residual`
//!    + `CoreState` Pen/Eraser pipeline) eliminates 3–5× micro-segment ink stacking / beading.
//! 2. Windows 150% DPI mouse stair-step input `(0,0)->(0.67,0)->(1.33,0)->(1.33,0.67)...` at `stabilizer == 0`
//!    produces smooth cubic-Bezier curves without 90° hard kinks or tail drop on `POINTER_UP`.
//! 3. Same-timestamp (`dt == 0`) batched pointer input does not decay `VelocitySmoother::avg_delta_time`
//!    or jump back to `16.0ms`, keeping virtual pressure smooth.
//! 4. Pixel-art (`snap_to_pixel == true`) brush preserves crisp binary pixels without blurring,
//!    and Undo/Redo + `stabilizer > 0` + `streamline > 0` remain regression-free.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{DEVICE_MOUSE, DEVICE_STYLUS, POINTER_DOWN, POINTER_MOVE, POINTER_UP},
};
use misa_rin_creative::{Point2, VelocitySmoother};
use misa_rin_engine::cpu_brush::{
    StampPoint, cpu_brush_sample_segment_points, cpu_brush_sample_segment_points_with_residual,
};
use misa_rin_protocol::misarin::{CanvasCommands, CanvasTool, SystemCommands, WorkspaceCommands};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-smoothness-reg-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn test_residual_sampling_eliminates_micro_segment_beading() {
    // Simulate 90 micro-segments of 0.67px each (60.3px total) with radius=5.0, spacing=0.20 (step=2.0px).
    let radius = 5.0f32;
    let spacing = 0.20f32;
    let expected_step = radius * 2.0 * spacing; // 2.0px

    let mut legacy_pts: Vec<StampPoint> = Vec::new();
    let mut residual_pts: Vec<StampPoint> = Vec::new();
    let mut residual = 0.0f32;

    let mut x = 10.0f32;
    let y = 50.0f32;
    for i in 0..90u32 {
        let next_x = x + 0.67;
        cpu_brush_sample_segment_points(
            &mut legacy_pts,
            x,
            y,
            next_x,
            y,
            radius,
            radius,
            0,
            i == 0,
            false,
            false,
            i + 1,
            0.0,
            spacing,
            0.0,
            false,
            None,
        );
        cpu_brush_sample_segment_points_with_residual(
            &mut residual_pts,
            x,
            y,
            next_x,
            y,
            radius,
            radius,
            0,
            i == 0,
            false,
            false,
            i + 1,
            0.0,
            spacing,
            0.0,
            false,
            None,
            &mut residual,
        );
        x = next_x;
    }

    // Legacy emits 1 stamp per 0.67px micro-segment (~91 stamps, ~3x over-stamping).
    assert!(legacy_pts.len() >= 90, "legacy count={}", legacy_pts.len());
    // Residual sampling emits strictly uniform 2.0px spacing (~31 stamps: start + 30 steps).
    assert!(
        (29..=32).contains(&residual_pts.len()),
        "residual stamp count should match total_len/step (~31), got {}",
        residual_pts.len()
    );
    for pair in residual_pts.windows(2) {
        let d = ((pair[1].x - pair[0].x).powi(2) + (pair[1].y - pair[0].y).powi(2)).sqrt();
        assert!(
            (d - expected_step).abs() < 0.02,
            "every consecutive residual stamp distance must be ~{expected_step}px, got {d}"
        );
    }
}

#[test]
fn test_windows_150dpi_mouse_stairstep_smooth_and_uniform_at_stabilizer_zero() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("win150_stairstep");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("阶梯平滑测试".into(), 256, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Semi-transparent black brush (`alpha = 0x55`) makes 3-5x over-stamping immediately visible in pixel alpha!
    engine
        .set_primary_color_argb(0x5500_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(12.0).unwrap();
    engine.set_pen_antialias_level(2).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.simulate_pen_pressure = false;
        g.active_doc_mut().view_zoom = 1.0;
    }

    // Build Windows 150% DPI diagonal stair-step sequence:
    // (20,20) -> (20.67,20) -> (21.33,20) -> (21.33,20.67) -> (22.0,20.67) -> ...
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut cx = 20.0f64;
    let mut cy = 20.0f64;
    pts.push((cx, cy));
    for _ in 0..45 {
        cx += 2.0 / 3.0;
        pts.push((cx, cy));
        cx += 2.0 / 3.0;
        pts.push((cx, cy));
        cy += 2.0 / 3.0;
        pts.push((cx, cy));
    }
    let end_pt = *pts.last().unwrap();

    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            pts[0].0,
            pts[0].1,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0,
        );
        for (i, &(px, py)) in pts.iter().enumerate().skip(1) {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                px,
                py,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                100.0 + i as f64 * 4.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            end_pt.0,
            end_pt.1,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0 + pts.len() as f64 * 4.0,
        );
    }

    // Inspect centerline alpha & vertical cross-section across the middle interior of the diagonal.
    let (center_alphas, col_heights, end_alpha) = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();

        let mut alphas = Vec::new();
        let mut heights = Vec::new();
        for x in 32usize..=68 {
            // Ideal diagonal: slope = (1/3) / (2/3) = 0.5 -> y = 20 + (x - 20) * 0.5
            let ideal_y = (20.0 + (x as f64 - 20.0) * 0.5).round() as usize;
            let a = (layer.pixels[ideal_y * w + x] >> 24) & 0xff;
            alphas.push(a);

            let mut min_y = usize::MAX;
            let mut max_y = 0usize;
            for y in ideal_y.saturating_sub(14)..=(ideal_y + 14).min(255) {
                if ((layer.pixels[y * w + x] >> 24) & 0xff) >= 24 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
            if max_y >= min_y {
                heights.push((max_y - min_y + 1) as i32);
            }
        }
        let ex = end_pt.0.round() as usize;
        let ey = end_pt.1.round() as usize;
        let end_a = (layer.pixels[ey * w + ex] >> 24) & 0xff;
        (alphas, heights, end_a)
    };

    assert!(
        end_alpha > 40,
        "抬笔端点必须完整落墨不断尾, got alpha={end_alpha}"
    );
    assert!(!center_alphas.is_empty());
    let min_a = *center_alphas.iter().min().unwrap();
    let max_a = *center_alphas.iter().max().unwrap();
    assert!(min_a > 60, "线条中段不得断裂, min_a={min_a}");
    // Uniform spacing keeps semi-transparent alpha buildup tight without 3-5x beaded dark blobs.
    assert!(
        max_a - min_a <= 45,
        "跨段 residual 采样应消除叠墨念珠尖峰: min_a={min_a}, max_a={max_a}, profile={center_alphas:?}"
    );
    let min_h = *col_heights.iter().min().unwrap();
    let max_h = *col_heights.iter().max().unwrap();
    assert!(
        max_h - min_h <= 2,
        "对角线中段粗细应平滑无锯齿凹凸: min_h={min_h}, max_h={max_h}, heights={col_heights:?}"
    );

    // Also verify a very short mouse stroke (< min_step = 1.5px) still lands its tail cleanly on POINTER_UP.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            180.0,
            180.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            900.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            180.67,
            180.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            904.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            181.33,
            180.67,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            908.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_UP,
            181.33,
            180.67,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            912.0,
        );

        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let tail_a = (layer.pixels[181 * doc.width as usize + 181] >> 24) & 0xff;
        assert!(tail_a > 40, "短促微步抬笔不得断尾: tail_a={tail_a}");
    }

    // Verify Eraser + stabilizer > 0 + streamline > 0 also remain regression-free.
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Eraser).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.eraser_stroke_width = 16.0;
        g.prefs.stroke_stabilizer_strength = 0.4;
        g.prefs.streamline_strength = 0.3;
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            30.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1200.0,
        );
        for i in 1..=12 {
            let x = 40.0 + i as f64 * 2.0;
            let y = 30.0 + i as f64 * 1.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                1200.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            64.0,
            42.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            1310.0,
        );

        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let erased_a = (layer.pixels[36 * doc.width as usize + 52] >> 24) & 0xff;
        assert!(
            erased_a < 20,
            "橡皮擦应平滑擦除中心区域, got alpha={erased_a}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_dt_zero_batch_velocity_smoother_and_radius_stability() {
    // 1. Direct VelocitySmoother test: 8ms cadence followed by 30 same-timestamp (`dt == 0`) samples.
    let mut smoother = VelocitySmoother::default();
    assert_eq!(smoother.add_sample(Point2::new(0.0, 0.0), 100.0), 0.0);
    let mut steady_speed = 0.0;
    for i in 1..=6 {
        steady_speed =
            smoother.add_sample(Point2::new(i as f64 * 4.0, 0.0), 100.0 + i as f64 * 8.0);
    }
    assert!(
        steady_speed > 0.05 && steady_speed < 0.6,
        "steady_speed={steady_speed}"
    );

    let base_raw = smoother.last_raw_speed();
    let mut max_burst_raw = 0.0f64;
    let base_x = 24.0;
    let burst_ts = 148.0;
    for i in 1..=30 {
        let _ = smoother.add_sample(Point2::new(base_x + i as f64 * 4.0, 0.0), burst_ts);
        max_burst_raw = max_burst_raw.max(smoother.last_raw_speed());
    }
    assert!(
        max_burst_raw <= base_raw * 1.35 + 1e-6,
        "dt==0 批次不得衰减 avg_dt 导致速度算爆: base_raw={base_raw}, max_burst_raw={max_burst_raw}"
    );

    // Also test stroke starting with dt==0 samples before first real 8ms sample.
    let mut cold_smoother = VelocitySmoother::default();
    cold_smoother.add_sample(Point2::new(0.0, 0.0), 50.0);
    assert_eq!(cold_smoother.add_sample(Point2::new(3.0, 0.0), 50.0), 0.0);
    assert_eq!(cold_smoother.add_sample(Point2::new(6.0, 0.0), 50.0), 0.0);
    let after_real = cold_smoother.add_sample(Point2::new(10.0, 0.0), 58.0);
    assert!(
        after_real < 0.4,
        "首帧 dt==0 不得将 avg_dt 污染为 0 导致后续首帧速度飙升: after_real={after_real}"
    );

    // 2. End-to-end CoreState Pen stroke with virtual pressure + dense dt==0 bursts.
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("dt_zero_batch");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("同时间戳压感稳定".into(), 320, 128, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(14.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.simulate_pen_pressure = true;
    }

    // Feed 50 horizontal moves at 4px/step: every 4th event advances +4ms, the other 3 arrive with dt == 0.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let mut ts = 1000.0;
        let _ =
            g.handle_pointer_event(POINTER_DOWN, 30.0, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, ts);
        for i in 1..=50 {
            if i % 4 == 1 {
                ts += 4.0;
            }
            let x = 30.0 + i as f64 * 4.0;
            let _ =
                g.handle_pointer_event(POINTER_MOVE, x, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, ts);
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            230.0,
            64.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            ts + 4.0,
        );
    }

    // Measure vertical stroke height across the steady middle region [70..=190].
    let heights: Vec<i32> = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        (70..=190)
            .step_by(2)
            .map(|x| {
                let mut min_y = usize::MAX;
                let mut max_y = 0usize;
                for y in 20..108 {
                    if ((layer.pixels[y * w + x] >> 24) & 0xff) >= 128 {
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                }
                if max_y >= min_y {
                    (max_y - min_y + 1) as i32
                } else {
                    0
                }
            })
            .collect()
    };

    assert!(
        heights.iter().all(|&h| h >= 4),
        "中段线条不应断裂: {heights:?}"
    );
    let max_step_jump = heights
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .max()
        .unwrap_or(0);
    assert!(
        max_step_jump <= 3,
        "dt==0 密集批次下线条粗细应平滑过渡无突变尖峰: max_step_jump={max_step_jump}, heights={heights:?}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_pixel_brush_snap_and_undo_redo_zero_regression() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("pixel_and_undo");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("像素与撤销回归".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFFCC_1122u32 as i64)
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // Select built-in pixel brush preset (`snap_to_pixel == true`, crisp binary pixels).
    let pixel_id = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.brush_library
            .presets()
            .iter()
            .find(|p| p.snap_to_pixel)
            .map(|p| p.id.clone())
    }
    .unwrap_or_else(|| "pixel".to_string());
    engine.select_brush(pixel_id).unwrap();
    engine.set_pen_size(1.0).unwrap();
    engine.set_pen_antialias_level(0).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.simulate_pen_pressure = false;
        g.prefs.auto_sharp_peak_enabled = false;
    }

    let snapshot_before = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .as_ref()
            .clone()
    };

    // Draw exact 1px stair-step pixel stroke (10,10)->(11,10)->(11,11)->(12,11)->(12,12)->(13,12).
    let pixel_path = [
        (10.2, 10.2),
        (11.2, 10.2),
        (11.2, 11.2),
        (12.2, 11.2),
        (12.2, 12.2),
        (13.2, 12.2),
    ];
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            pixel_path[0].0,
            pixel_path[0].1,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0,
        );
        for (i, &(x, y)) in pixel_path.iter().enumerate().skip(1) {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                10.0 + i as f64 * 10.0,
            );
        }
        let last = *pixel_path.last().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            last.0,
            last.1,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            80.0,
        );
    }

    let snapshot_after = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();

        // Every pixel must be binary alpha (0 or 255) — no AA halo or cubic blur.
        let semi_transparent = layer
            .pixels
            .iter()
            .filter(|&&px| {
                let a = (px >> 24) & 0xff;
                a > 0 && a < 255
            })
            .count();
        assert_eq!(semi_transparent, 0, "像素画笔刷不得出现半透明糊化像素");

        for &(x, y) in &pixel_path {
            let px = layer.pixels[(y.floor() as usize) * w + (x.floor() as usize)];
            assert_eq!(
                (px >> 24) & 0xff,
                255,
                "像素画路径点 ({}, {}) 必须精确落点",
                x.floor(),
                y.floor()
            );
        }
        layer.pixels.as_ref().clone()
    };

    // Undo restores exact clean snapshot; Redo restores exact painted pixel snapshot.
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().selected_layer().unwrap().pixels.as_slice(),
            snapshot_before,
            "Undo 必须精确恢复原始空白像素"
        );
    }
    engine.redo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().selected_layer().unwrap().pixels.as_slice(),
            snapshot_after,
            "Redo 必须精确恢复像素画笔触"
        );
    }

    // Stylus stroke with smooth cubic curve also Undo/Redoes cleanly.
    let smooth_id = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.brush_library
            .presets()
            .iter()
            .find(|p| !p.snap_to_pixel)
            .map(|p| p.id.clone())
    }
    .unwrap_or_else(|| "pen".to_string());
    engine.select_brush(smooth_id).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.pen_stroke_width = 6.0;
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            40.0,
            0.7,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            200.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            32.0,
            36.0,
            0.85,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            208.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            46.0,
            42.0,
            0.65,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            216.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_UP,
            46.0,
            42.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            224.0,
        );
    }
    let after_stylus = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .as_ref()
            .clone()
    };
    assert_ne!(after_stylus, snapshot_after);
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().selected_layer().unwrap().pixels.as_slice(),
            snapshot_after
        );
    }
    engine.redo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().selected_layer().unwrap().pixels.as_slice(),
            after_stylus
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_virtual_pressure_speed_and_acceleration() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("virtual_pressure");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let measure_col_heights =
        |pixels: &[u32], w: usize, h: usize, xs: std::ops::RangeInclusive<usize>| -> Vec<i32> {
            xs.step_by(2)
                .map(|x| {
                    let mut min_y = usize::MAX;
                    let mut max_y = 0usize;
                    for y in 0..h {
                        if ((pixels[y * w + x] >> 24) & 0xff) >= 96 {
                            min_y = min_y.min(y);
                            max_y = max_y.max(y);
                        }
                    }
                    if max_y >= min_y {
                        (max_y - min_y + 1) as i32
                    } else {
                        0
                    }
                })
                .collect()
        };

    let draw_bell_stroke = |engine: &mut MisaRinEngine| {
        engine
            .new_canvas_with_options("模拟压感轻重变化".into(), 640, 128, 0xFFFF_FFFFu32 as i64)
            .unwrap();
        engine.select_brush("pen".into()).unwrap();
        engine
            .set_primary_color_argb(0xFF00_0000u32 as i64)
            .unwrap();
        engine.set_pen_size(14.0).unwrap();
        engine.set_pen_antialias_level(1).unwrap();
        engine.set_simulate_pressure(true).unwrap();
        engine.select_tool(CanvasTool::Pen).unwrap();
        {
            let core = engine.shared_core();
            let mut g = core.lock().unwrap();
            g.prefs.stroke_stabilizer_strength = 0.0;
            let mut x = 40.0;
            let mut ts = 1000.0;
            let _ =
                g.handle_pointer_event(POINTER_DOWN, x, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, ts);
            ts += 160.0; // Deliberate hold before moving.
            // Slow entry: 20 steps of 2px / 25ms (x: 40 -> 80)
            for _ in 0..20 {
                x += 2.0;
                ts += 25.0;
                let _ = g.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    64.0,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    ts,
                );
            }
            // Fast middle: 10 steps of 40px / 10ms (x: 80 -> 480)
            for _ in 0..10 {
                x += 40.0;
                ts += 10.0;
                let _ = g.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    64.0,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    ts,
                );
            }
            // Slow exit: 40 steps of 2px / 25ms (x: 480 -> 560)
            for _ in 0..40 {
                x += 2.0;
                ts += 25.0;
                let _ = g.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    64.0,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_MOUSE,
                    0,
                    ts,
                );
            }
            let _ = g.handle_pointer_event(
                POINTER_UP,
                x,
                64.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                ts + 160.0,
            );
        }
    };

    let draw_constant = |engine: &mut MisaRinEngine,
                         dx: f64,
                         dt: f64,
                         steps: usize,
                         pause: f64|
     -> (f64, f64, f64) {
        engine
            .new_canvas_with_options("模拟压感速度对比".into(), 640, 128, 0xFFFF_FFFFu32 as i64)
            .unwrap();
        engine.select_brush("pen".into()).unwrap();
        engine
            .set_primary_color_argb(0xFF00_0000u32 as i64)
            .unwrap();
        engine.set_pen_size(14.0).unwrap();
        engine.set_pen_antialias_level(1).unwrap();
        engine.set_simulate_pressure(true).unwrap();
        engine.select_tool(CanvasTool::Pen).unwrap();
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        let mut x = 40.0;
        let mut ts = 1000.0;
        let _ = g.handle_pointer_event(POINTER_DOWN, x, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, ts);
        for _ in 0..steps {
            x += dx;
            ts += dt;
            let _ =
                g.handle_pointer_event(POINTER_MOVE, x, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, ts);
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            x,
            64.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            ts + pause,
        );
        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let end_x = x.round() as usize;
        let start_hs = measure_col_heights(&layer.pixels, w, h, 40..=48);
        let mid_start = 40 + (end_x - 40) / 3;
        let mid_end = 40 + (end_x - 40) * 2 / 3;
        let mid_hs = measure_col_heights(&layer.pixels, w, h, mid_start..=mid_end);
        let end_hs = measure_col_heights(&layer.pixels, w, h, end_x.saturating_sub(8)..=end_x);
        let avg = |v: &[i32]| v.iter().sum::<i32>() as f64 / v.len().max(1) as f64;
        (avg(&start_hs), avg(&mid_hs), avg(&end_hs))
    };

    let (start, slow, end) = draw_constant(&mut engine, 2.0, 25.0, 120, 160.0);
    let (_, fast, _) = draw_constant(&mut engine, 35.0, 10.0, 12, 10.0);
    assert!(slow > fast + 6.0, "slow {slow}, fast {fast}");
    assert!(
        slow > start && end >= slow - 1.5,
        "a deliberate hold should retain its load"
    );
    let (start, mid, end) = draw_constant(&mut engine, 2.0, 25.0, 120, 25.0);
    assert!(
        start < mid * 0.25 && end < mid * 0.25,
        "slow movement alone should allow two fine tips: {start}, {mid}, {end}"
    );

    draw_bell_stroke(&mut engine);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let start_h = measure_col_heights(&layer.pixels, w, h, 46..=68);
        let mid_h = measure_col_heights(&layer.pixels, w, h, 260..=400);
        let end_h = measure_col_heights(&layer.pixels, w, h, 520..=554);
        let start_avg = start_h.iter().sum::<i32>() as f64 / start_h.len() as f64;
        let mid_avg = mid_h.iter().sum::<i32>() as f64 / mid_h.len() as f64;
        let end_avg = end_h.iter().sum::<i32>() as f64 / end_h.len() as f64;
        assert!(
            start_avg > mid_avg + 6.0 && end_avg > mid_avg + 6.0,
            "先慢后快再减速应呈现两端重中间细: start_avg={start_avg:.2}, mid_avg={mid_avg:.2}, end_avg={end_avg:.2}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_variable_radius_residual_sampling_no_gap_at_fine_tip() {
    // 1. Growing taper: 0.35px -> 20.0px over 30px at spacing=0.12.
    //    Previously `max(r0, r1)` forced a 4.8px gap right after the 0.35px tip!
    let mut grow_pts: Vec<StampPoint> = Vec::new();
    let mut residual = 0.0f32;
    cpu_brush_sample_segment_points_with_residual(
        &mut grow_pts,
        0.0,
        0.0,
        30.0,
        0.0,
        0.35,
        20.0,
        0,
        true,
        false,
        false,
        1,
        0.0,
        0.12,
        0.0,
        false,
        None,
        &mut residual,
    );
    assert!(
        grow_pts.len() >= 10,
        "变径渐粗段应产生足够密集的过渡点: {}",
        grow_pts.len()
    );
    let first_gap = grow_pts[1].x - grow_pts[0].x;
    assert!(
        first_gap <= 0.6,
        "细尖起笔后的第一个间距必须紧贴局部细半径，不得按大端跳空: first_gap={first_gap}"
    );

    // 2. Shrinking taper: 20.0px -> 0.35px over 30px at spacing=0.12.
    //    Spacing must tighten smoothly as radius narrows all the way to the needle tip.
    let mut shrink_pts: Vec<StampPoint> = Vec::new();
    let mut shrink_res = 0.0f32;
    cpu_brush_sample_segment_points_with_residual(
        &mut shrink_pts,
        0.0,
        0.0,
        30.0,
        0.0,
        20.0,
        0.35,
        0,
        true,
        false,
        false,
        2,
        0.0,
        0.12,
        0.0,
        false,
        None,
        &mut shrink_res,
    );
    assert!(
        shrink_pts.len() >= 10,
        "变径渐细段应平滑收尖: {}",
        shrink_pts.len()
    );
    let last_x = shrink_pts.last().unwrap().x;
    assert!(
        last_x >= 29.0,
        "收笔细尖不得因 max_radius 步长过大而提前截断: last_x={last_x}"
    );
    let tail_gap = shrink_pts[shrink_pts.len() - 1].x - shrink_pts[shrink_pts.len() - 2].x;
    assert!(
        tail_gap <= 1.0,
        "收笔末端步长应随半径收紧: tail_gap={tail_gap}"
    );
}

#[test]
fn test_stylus_deferred_start_eliminates_entry_blob_and_tapers_exit() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("stylus_deferred_start");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let measure_col_height = |pixels: &[u32], w: usize, h: usize, x: usize| -> i32 {
        let mut min_y = usize::MAX;
        let mut max_y = 0usize;
        for y in 0..h {
            if ((pixels[y * w + x] >> 24) & 0xff) >= 32 {
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
        if max_y >= min_y {
            (max_y - min_y + 1) as i32
        } else {
            0
        }
    };

    let setup_canvas = |engine: &mut MisaRinEngine, brush_id: &str| {
        engine
            .new_canvas_with_options("数位板起收笔测试".into(), 360, 200, 0xFFFF_FFFFu32 as i64)
            .unwrap();
        engine.select_brush(brush_id.into()).unwrap();
        engine
            .set_primary_color_argb(0xFF00_0000u32 as i64)
            .unwrap();
        engine.set_pen_size(66.0).unwrap();
        engine.set_pen_antialias_level(1).unwrap();
        engine.set_streamline_strength(0.0).unwrap();
        engine.select_tool(CanvasTool::Pen).unwrap();
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
    };

    // Case A: pointerdown reports pressure=0.0 (typical Web/tablet onset) on both `cel` and `pen`.
    for brush_id in ["cel", "pen"] {
        setup_canvas(&mut engine, brush_id);
        {
            let core = engine.shared_core();
            let mut g = core.lock().unwrap();
            let samples = [
                (40.0, 0.00),
                (52.0, 0.03),
                (70.0, 0.08),
                (100.0, 0.25),
                (145.0, 0.60),
                (190.0, 0.85),
                (235.0, 0.50),
                (268.0, 0.16),
                (288.0, 0.04),
            ];
            let _ = g.handle_pointer_event(
                POINTER_DOWN,
                samples[0].0,
                100.0,
                samples[0].1,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                1000.0,
            );
            for (i, &(x, p)) in samples.iter().enumerate().skip(1) {
                let _ = g.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    100.0,
                    p,
                    0.0,
                    0.0,
                    DEVICE_STYLUS,
                    0,
                    1000.0 + i as f64 * 8.0,
                );
            }
            let _ = g.handle_pointer_event(
                POINTER_UP,
                302.0,
                100.0,
                0.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                1080.0,
            );

            let doc = g.active_doc();
            let layer = doc.selected_layer().unwrap();
            let w = doc.width as usize;
            let h = doc.height as usize;

            let mut first_x = None;
            let mut last_x = None;
            for x in 40..=302 {
                if measure_col_height(&layer.pixels, w, h, x) > 0 {
                    if first_x.is_none() {
                        first_x = Some(x);
                    }
                    last_x = Some(x);
                }
            }
            let fx = first_x.expect("应产生可见笔触");
            let lx = last_x.expect("应产生可见笔触");
            let entry_h = measure_col_height(&layer.pixels, w, h, fx);
            let mid_h = measure_col_height(&layer.pixels, w, h, 185);
            let exit_h = measure_col_height(&layer.pixels, w, h, lx);

            assert!(
                fx <= 75 && entry_h > 0 && entry_h <= 8,
                "[{brush_id}] 0压感起笔不得出现大圆圈: first_x={fx}, entry_h={entry_h}"
            );
            assert!(
                mid_h >= 36,
                "[{brush_id}] 中段应达到正常饱满粗细: mid_h={mid_h}"
            );
            assert!(
                lx >= 280 && exit_h > 0 && exit_h <= 16,
                "[{brush_id}] 抬笔段应自然收锋而非粗圆头: last_x={lx}, exit_h={exit_h}"
            );
            for x in fx..=lx {
                let ch = measure_col_height(&layer.pixels, w, h, x);
                assert!(ch > 0, "[{brush_id}] 起笔到收笔沿线不得跳空断裂: x={x}");
            }
        }
    }

    // Case B: Browser/driver sends W3C default 0.5 placeholder on pointerdown before real light move.
    setup_canvas(&mut engine, "cel");
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            100.0,
            0.5,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2000.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            50.0,
            100.0,
            0.04,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2008.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            90.0,
            100.0,
            0.20,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2016.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            160.0,
            100.0,
            0.75,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2024.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_UP,
            175.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2032.0,
        );

        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let w = doc.width as usize;
        let h = doc.height as usize;

        let entry_h = measure_col_height(&layer.pixels, w, h, 40);
        let mid_h = measure_col_height(&layer.pixels, w, h, 155);
        assert!(
            entry_h > 0 && entry_h <= 10,
            "W3C 0.5 占位首帧后接轻压移动不得留下大圆圈: entry_h={entry_h}"
        );
        assert!(mid_h >= 34, "中段真实高压应正常加粗: mid_h={mid_h}");
    }

    // Case C: Stationary pressure-only move before dragging (0px delta) also clears 0.5 placeholder.
    setup_canvas(&mut engine, "cel");
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            100.0,
            0.5,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2500.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            40.0,
            100.0,
            0.03,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2502.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            55.0,
            100.0,
            0.08,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2510.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            130.0,
            100.0,
            0.70,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2518.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_UP,
            145.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            2526.0,
        );

        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let entry_h = measure_col_height(&layer.pixels, w, h, 40);
        assert!(
            entry_h > 0 && entry_h <= 10,
            "原地压感更新后再移动不得留下 0.5 大圆圈: entry_h={entry_h}"
        );
    }

    // Case D: Stationary stylus taps (with p=0.0 and with p=0.7) still stamp visible dots.
    setup_canvas(&mut engine, "cel");
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            80.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            3000.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_UP,
            80.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            3020.0,
        );

        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            180.0,
            100.0,
            0.7,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            3100.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_UP,
            180.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            3120.0,
        );

        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let light_dot_h = measure_col_height(&layer.pixels, w, h, 80);
        let heavy_dot_h = measure_col_height(&layer.pixels, w, h, 180);
        assert!(
            light_dot_h >= 4,
            "0压感原地轻点抬笔时仍应落点可见: light_dot_h={light_dot_h}"
        );
        assert!(
            heavy_dot_h > light_dot_h + 15,
            "重压原地轻点应比轻点更大: light={light_dot_h}, heavy={heavy_dot_h}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_stylus_no_fake_sharp_taper_and_subpixel_taper_no_black_wire() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("stylus_no_fake_taper_subpixel");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options(
            "真压感禁假出锋与亚像素尖端".into(),
            480,
            200,
            0xFFFF_FFFFu32 as i64,
        )
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(40.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
        // Default hardware pressure curve should stay linear (1.0), matching standard studio defaults.
        assert!((g.prefs.stylus_pressure_curve - 1.0).abs() < 1e-6);

        // 1. High-pressure stroke lifting off at x=300: must NOT synthesize a 6.5x fake exit tail
        //    or backwards lead-in spike beyond the actual pointer endpoints.
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            80.0,
            60.0,
            0.35,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for i in 1..=22 {
            let x = 80.0 + i as f64 * 10.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                60.0,
                0.70,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 5.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            300.0,
            60.0,
            0.65,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            220.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        // Beyond end_x + base_radius (300 + 20 = 320), there must be zero fake tail ink.
        for x in 326..420 {
            let a = (layer.pixels[60 * w + x] >> 24) & 0xff;
            assert_eq!(a, 0, "真实压感抬笔不得伪造外延尖尾: x={x}, alpha={a}");
        }
        // Before start_x - start_r (80 - 14 = 66), there must be zero backwards lead-in spike.
        for x in 10..60 {
            let a = (layer.pixels[60 * w + x] >> 24) & 0xff;
            assert_eq!(a, 0, "真实压感起笔不得向后倒推尖刺: x={x}, alpha={a}");
        }
    }

    // 2. Subpixel light-pressure sweep (p = 0.005 -> r = 0.1px): must fade softly instead of
    //    becoming a 100% opaque ~2px black wire.
    engine
        .new_canvas_with_options("亚像素轻压测试".into(), 300, 120, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(40.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            60.0,
            0.004,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            500.0,
        );
        for i in 1..=20 {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                40.0 + i as f64 * 4.0,
                60.0,
                0.004,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                500.0 + i as f64 * 5.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            120.0,
            60.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            610.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        let mid_alpha = (layer.pixels[60 * w + 80] >> 24) & 0xff;
        assert!(
            mid_alpha < 140,
            "r=0.08px 亚像素笔尖应柔和半透明渐隐，不得画成纯黑实心铁丝: mid_alpha={mid_alpha}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_stylus_dynamic_promotion_and_stabilizer_pressure_sync() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("stylus_promo_and_stab");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("动态压感升级测试".into(), 320, 160, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(40.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // First event erroneously classified as DEVICE_MOUSE (p=1.0), followed by real DEVICE_STYLUS moves.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stylus_pressure_enabled = true;
        g.prefs.stroke_stabilizer_strength = 0.35;

        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            80.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            100.0,
        );
        for i in 1..=25 {
            let t = i as f64 / 25.0;
            let p = (std::f64::consts::PI * t).sin() * 0.55;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                40.0 + t * 220.0,
                80.0,
                p,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 6.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            260.0,
            80.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            260.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let layer = doc.selected_layer().unwrap();
        let col_height = |x: usize| -> i32 {
            let mut min_y = usize::MAX;
            let mut max_y = 0usize;
            for y in 0..h {
                if ((layer.pixels[y * w + x] >> 24) & 0xff) >= 24 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
            if max_y >= min_y {
                (max_y - min_y + 1) as i32
            } else {
                0
            }
        };
        let entry_h = col_height(44);
        let mid_h = col_height(150);
        let exit_h = col_height(256);
        assert!(
            entry_h < 14,
            "首帧误报 mouse 后应动态升级并回滚大圆头: entry_h={entry_h}"
        );
        assert!(
            mid_h >= 8 && mid_h <= 16,
            "中段应按默认沾水笔压感曲线 (p=0.55 -> ~0.293*40 ≈ 11.7px) 绘制而非锁死 40px 满宽: mid_h={mid_h}"
        );
        assert!(
            exit_h < 14,
            "开启防抖时收笔减压应同步衰减不拖粗尾: exit_h={exit_h}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_streamline_live_tail_dirty_rect_zero_pixel_mismatch() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("streamline_dirty_sync");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("脏区Tile对齐校验".into(), 512, 384, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(40.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.set_streamline_strength(0.75).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    let mut presented = vec![0u8; 512 * 384 * 4];
    let mut scratch = Vec::new();
    let sync_dirty = |engine: &mut MisaRinEngine,
                      presented: &mut [u8],
                      scratch: &mut Vec<u8>,
                      force_full: bool| {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let (mut st, w, _, mut rx, mut ry, mut rw, mut rh) =
            g.write_canvas_dirty_bgra(Some(scratch.as_mut_slice()), force_full);
        if st < 0 {
            scratch.resize((-st) as usize, 0);
            let res = g.write_canvas_dirty_bgra(Some(scratch.as_mut_slice()), force_full);
            st = res.0;
            rx = res.3;
            ry = res.4;
            rw = res.5;
            rh = res.6;
        }
        if st > 0 && rw > 0 && rh > 0 {
            let src_stride = (rw as usize) * 4;
            let dst_stride = (w as usize) * 4;
            for row in 0..(rh as usize) {
                let s0 = row * src_stride;
                let d0 = (ry as usize + row) * dst_stride + (rx as usize) * 4;
                presented[d0..d0 + src_stride].copy_from_slice(&scratch[s0..s0 + src_stride]);
            }
        }
    };

    sync_dirty(&mut engine, &mut presented, &mut scratch, true);

    // Draw a fast high-curvature zig-zag crossing multiple 64x64 tile boundaries so
    // Each frame must remove the old streamline tail and the extrapolated tip.
    let pts = [
        (40.0, 200.0, 0.1),
        (110.0, 70.0, 0.8),
        (180.0, 310.0, 0.9),
        (260.0, 60.0, 0.85),
        (340.0, 320.0, 0.9),
        (430.0, 90.0, 0.5),
        (470.0, 190.0, 0.0),
    ];
    for (i, &(x, y, p)) in pts.iter().enumerate() {
        let kind = if i == 0 {
            POINTER_DOWN
        } else if i + 1 == pts.len() {
            POINTER_UP
        } else {
            POINTER_MOVE
        };
        let changed = {
            let core = engine.shared_core();
            let mut g = core.lock().unwrap();
            g.handle_pointer_event(
                kind,
                x,
                y,
                p,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 12.0,
            )
        };
        if changed {
            sync_dirty(&mut engine, &mut presented, &mut scratch, false);
        }
    }
    sync_dirty(&mut engine, &mut presented, &mut scratch, false);

    let mut full = vec![0u8; 512 * 384 * 4];
    sync_dirty(&mut engine, &mut full, &mut scratch, true);

    let mismatch = presented
        .chunks_exact(4)
        .zip(full.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        mismatch, 0,
        "流线抬笔后增量脏区呈现必须与全量画布 0 像素误差，不得留下 Tile 竖直切边残片"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_stylus_cliff_pressure_drop_smooth_taper_no_shoulder_kink() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("stylus_cliff_taper");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("断崖减压防折角鼠尾".into(), 640, 200, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pencil".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(40.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;

        // Reproduce abrupt single-frame 60Hz pressure drop (0.65 -> 0.55 -> 0.025 -> 0.015 -> 0.0)
        // across 48px intervals: previously slammed to 0.5px in one step and dragged a 96px rat-tail
        // with a sharp C0 shoulder kink.
        let pts = [
            (60.0, 0.05, 100.0),
            (110.0, 0.35, 116.0),
            (165.0, 0.65, 132.0),
            (220.0, 0.68, 148.0),
            (275.0, 0.55, 164.0),
            (325.0, 0.025, 180.0),
            (375.0, 0.015, 196.0),
            (425.0, 0.00, 212.0),
        ];
        for (i, &(x, p, ts)) in pts.iter().enumerate() {
            let kind = if i == 0 {
                POINTER_DOWN
            } else if i + 1 == pts.len() {
                POINTER_UP
            } else {
                POINTER_MOVE
            };
            let _ = g.handle_pointer_event(kind, x, 100.0, p, 0.0, 0.0, DEVICE_STYLUS, 0, ts);
        }

        let doc = g.active_doc();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let layer = doc.selected_layer().unwrap();
        let col_height = |x: usize| -> i32 {
            let mut min_y = usize::MAX;
            let mut max_y = 0usize;
            for y in 0..h {
                if ((layer.pixels[y * w + x] >> 24) & 0xff) >= 24 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
            if max_y >= min_y {
                (max_y - min_y + 1) as i32
            } else {
                0
            }
        };

        // At x=325 (1 frame after 0.55->0.025 cliff), width must taper smoothly (still ~8-14px)
        // rather than collapsing straight to a <=2px rat-tail wire with a hard shoulder kink.
        let h_peak = col_height(220);
        let h_drop1 = col_height(325);
        let h_drop2 = col_height(375);
        let h_tip = col_height(423);
        assert!(h_peak >= 16, "中段峰宽应正常饱满: h_peak={h_peak}");
        assert!(
            h_drop1 >= 4 && h_drop1 < h_peak,
            "单帧断崖减压处应平滑过渡而非瞬间砸成 <=2px 鼠尾肩部: h_drop1={h_drop1}, h_peak={h_peak}"
        );
        assert!(
            h_drop2 >= 1 && h_drop2 < h_drop1,
            "后续收笔段应继续单调平滑收细: h_drop2={h_drop2}, h_drop1={h_drop1}"
        );
        assert!(h_tip <= 3, "收笔末端应自然收尖: h_tip={h_tip}");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_stylus_light_pressure_handwriting_thin_not_bloated() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("stylus_light_pressure_thin");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("轻压细线验收".into(), 512, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(48.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;

        // 1. Very light touch (p = 0.06..0.10) on a 48px brush — must produce a clean fine line
        //    (<= 6px under linear 1.0), NOT a bloated 16–24px stroke.
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            80.0,
            0.05,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for i in 1..=20 {
            let t = i as f64 / 20.0;
            let x = 40.0 + t * 240.0;
            let p = 0.06 + 0.04 * (std::f64::consts::PI * t).sin();
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                80.0,
                p,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            280.0,
            80.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            270.0,
        );

        // 2. Firefox W3C double-0.5 placeholder (pointerdown=0.5, tiny move1=0.5, then real light 0.08):
        //    must NOT bake a fat 18–24px blob at the start!
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            170.0,
            0.5,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            400.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            42.0,
            170.0,
            0.5,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            408.0,
        );
        for i in 1..=16 {
            let x = 45.0 + i as f64 * 12.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                170.0,
                0.08,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                416.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            240.0,
            170.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            560.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        let col_height = |x: usize, y_lo: usize, y_hi: usize| -> i32 {
            let mut min_y = usize::MAX;
            let mut max_y = 0usize;
            for y in y_lo..y_hi {
                if ((layer.pixels[y * w + x] >> 24) & 0xff) >= 16 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
            if max_y >= min_y {
                (max_y - min_y + 1) as i32
            } else {
                0
            }
        };

        let light_mid = col_height(160, 40, 120);
        assert!(
            light_mid >= 2 && light_mid <= 7,
            "48px 笔刷极轻压 (0.06–0.10) 应保持细线 (2–7px)，不得过粗: light_mid={light_mid}"
        );
        let start_blob = col_height(41, 130, 210);
        assert!(
            start_blob <= 7,
            "Firefox 双帧 0.5 占位后跟轻压不得在起点烙下粗圆头: start_blob={start_blob}"
        );
    }

    // 3. Default 3px linear pencil with comfortable Apple Pencil light pressure (p=0.22 -> d=0.66px)
    //    drawn across a shallow diagonal MUST be continuous under 6x6 supersampling (never dashed!).
    engine
        .new_canvas_with_options("亚像素连续性校验".into(), 320, 120, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pencil".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(3.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            30.0,
            40.0,
            0.22,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for i in 1..=30 {
            let t = i as f64 / 30.0;
            let x = 30.0 + t * 240.0;
            let y = 40.0 + t * 40.0; // shallow angle crossing pixel boundaries continuously
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                y,
                0.22,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            270.0,
            80.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            360.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        let mut min_col_energy = u32::MAX;
        let mut max_col_energy = 0u32;
        for x in 50..250 {
            let mut col_sum = 0u32;
            for y in 20..100 {
                col_sum += (layer.pixels[y * w + x] >> 24) & 0xff;
            }
            min_col_energy = min_col_energy.min(col_sum);
            max_col_energy = max_col_energy.max(col_sum);
        }
        assert!(
            min_col_energy >= 50 && min_col_energy * 100 >= max_col_energy * 75,
            "3px 默认铅笔轻压 (p=0.22) 斜线在 6x6 超采样下必须连贯实线，不得出现虚线/断续感: min_col_energy={min_col_energy}, max_col_energy={max_col_energy}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_wash_mode_brush_antialias_preserves_smooth_edge_and_light_hairline() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("wash_mode_brush_aa");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("Wash抗锯齿校验".into(), 400, 400, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(48.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // 1. Incremental diagonal stroke with pen (spacing=0.08, hardness=0.9, AA=1):
    //    Wash mode must keep smooth intermediate AA edge pixels instead of crushing them
    //    into binary 0/255 stair-steps via 1-(1-a)^12 buildup.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;

        let steps = 40;
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            60.0,
            60.0,
            0.55,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let xy = 60.0 + t * 240.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                xy,
                xy,
                0.55,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            300.0,
            300.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            500.0,
        );

        // 2. Very light subpixel hairline stroke on default `pen` cubic taper (p=0.10 -> d≈0.52px on 48px brush):
        //    Wash mode must preserve delicate gray subpixel coverage (continuous, not crushed
        //    to solid 255 black AND not faint dashed dots).
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            60.0,
            350.0,
            0.10,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            700.0,
        );
        for i in 1..=30 {
            let t = i as f64 / 30.0;
            let x = 60.0 + t * 240.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                350.0,
                0.10,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                700.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            300.0,
            350.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            960.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();

        let mut rows_checked = 0usize;
        let mut rows_with_smooth_aa = 0usize;
        let mut total_mid_gray_px = 0usize;
        for y in 120..240 {
            rows_checked += 1;
            let mut mid_px = 0usize;
            for x in 80..280 {
                let a = (layer.pixels[y * w + x] >> 24) & 0xff;
                if (20..=225).contains(&a) {
                    mid_px += 1;
                }
            }
            if mid_px >= 2 {
                rows_with_smooth_aa += 1;
            }
            total_mid_gray_px += mid_px;
        }
        assert!(
            rows_with_smooth_aa >= rows_checked * 9 / 10,
            "斜线笔触在 Wash 抗锯齿模式下每行两侧应有平滑过渡灰阶，不得被多次叠加压死成锯齿: smooth_rows={rows_with_smooth_aa}/{rows_checked}, total_mid_px={total_mid_gray_px}"
        );

        let mut light_peak_alpha = 0u32;
        for y in 340..360 {
            for x in 100..260 {
                let a = (layer.pixels[y * w + x] >> 24) & 0xff;
                light_peak_alpha = light_peak_alpha.max(a);
            }
        }
        assert!(
            light_peak_alpha >= 20 && light_peak_alpha <= 180,
            "轻压亚像素细线在 Wash 模式下应保留细腻灰阶，不得被重叠印章压黑: light_peak_alpha={light_peak_alpha}"
        );
    }

    // 3. AA=0 must remain crisp binary (0 or 255) — Wash must NOT blur hard pixel strokes.
    engine
        .new_canvas_with_options("AA关闭校验".into(), 200, 200, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("cel".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(20.0).unwrap();
    engine.set_pen_antialias_level(0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            30.0,
            30.0,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_MOVE,
            150.0,
            150.0,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            120.0,
        );
        let _ = g.handle_pointer_event(
            POINTER_UP,
            150.0,
            150.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            140.0,
        );
        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        let partial = layer
            .pixels
            .iter()
            .filter(|&&p| {
                let a = (p >> 24) & 0xff;
                a > 0 && a < 255
            })
            .count();
        assert_eq!(partial, 0, "AA=0 必须严格保持二值硬边，不得产生半透明像素");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_pixel_brush_dynamics_and_wash_buildup_parity() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("pixel_brush_parity");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. Default `pen` cubic size curve (0,0;0.35,0.1;1,1;) at 40px:
    //    p=0.35 -> ~4px width, p=0.55 -> ~11-12px width, p=1.0 -> ~40px width.
    engine
        .new_canvas_with_options("曲线精度".into(), 320, 240, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(40.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
        for (y, p, ts0) in [
            (40.0, 0.35, 100.0),
            (110.0, 0.55, 500.0),
            (190.0, 1.0, 900.0),
        ] {
            let _ =
                g.handle_pointer_event(POINTER_DOWN, 40.0, y, p, 0.0, 0.0, DEVICE_STYLUS, 0, ts0);
            for i in 1..=20 {
                let x = 40.0 + (i as f64) * 10.0;
                let _ = g.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    y,
                    p,
                    0.0,
                    0.0,
                    DEVICE_STYLUS,
                    0,
                    ts0 + i as f64 * 8.0,
                );
            }
            let _ = g.handle_pointer_event(
                POINTER_UP,
                240.0,
                y,
                0.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                ts0 + 200.0,
            );
        }
        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        let band_height = |y_min: usize, y_max: usize| -> i32 {
            let mut top = usize::MAX;
            let mut bot = 0usize;
            for y in y_min..y_max {
                if ((layer.pixels[y * w + 140] >> 24) & 0xff) >= 32 {
                    top = top.min(y);
                    bot = bot.max(y);
                }
            }
            if bot >= top {
                (bot - top + 1) as i32
            } else {
                0
            }
        };
        let h_035 = band_height(20, 60);
        let h_055 = band_height(80, 140);
        let h_100 = band_height(155, 225);
        assert!(
            (2..=6).contains(&h_035),
            "Basic-5 Size p=0.35 应约 4px: h_035={h_035}"
        );
        assert!(
            (9..=14).contains(&h_055),
            "Basic-5 Size p=0.55 应约 11.7px: h_055={h_055}"
        );
        assert!(
            (37..=42).contains(&h_100),
            "Basic-5 Size p=1.00 应约 40px: h_100={h_100}"
        );
    }

    // 2. Wash mode (paint_mode=0) opacity=0.5 cap vs BuildUp mode (paint_mode=1) accumulation.
    engine
        .new_canvas_with_options("Wash与BuildUp校验".into(), 260, 160, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(24.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
        // Configure Wash mode with opacity=0.5, flow=0.35
        let mut p = g.effective_brush_preset();
        p.paint_mode = 0;
        p.opacity = 0.5;
        p.flow = 0.35;
        p.flow_dynamics_enabled = false;
        p.size_dynamics_enabled = false;
        let _ = g.brush_library.save_preset(p.clone()).unwrap();
        // Scrub back and forth 6 times in a single Wash stroke
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            50.0,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for pass in 0..6 {
            let (x0, x1) = if pass % 2 == 0 {
                (40.0, 200.0)
            } else {
                (200.0, 40.0)
            };
            for i in 1..=20 {
                let x = x0 + (x1 - x0) * (i as f64 / 20.0);
                let _ = g.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    50.0,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_STYLUS,
                    0,
                    100.0 + (pass * 20 + i) as f64 * 4.0,
                );
            }
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            40.0,
            50.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            900.0,
        );

        // Now switch to BuildUp mode (paint_mode=1) with opacity=0.5, flow=0.35
        p.paint_mode = 1;
        let _ = g.brush_library.save_preset(p).unwrap();
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            115.0,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            1000.0,
        );
        for pass in 0..6 {
            let (x0, x1) = if pass % 2 == 0 {
                (40.0, 200.0)
            } else {
                (200.0, 40.0)
            };
            for i in 1..=20 {
                let x = x0 + (x1 - x0) * (i as f64 / 20.0);
                let _ = g.handle_pointer_event(
                    POINTER_MOVE,
                    x,
                    115.0,
                    1.0,
                    0.0,
                    0.0,
                    DEVICE_STYLUS,
                    0,
                    1000.0 + (pass * 20 + i) as f64 * 4.0,
                );
            }
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            40.0,
            115.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            1900.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        let wash_a = (layer.pixels[50 * w + 120] >> 24) & 0xff;
        let buildup_a = (layer.pixels[115 * w + 120] >> 24) & 0xff;
        assert!(
            (120..=130).contains(&wash_a),
            "Wash 模式单笔往返叠画绝不可突破 opacity=0.5 上限 (~128): wash_a={wash_a}"
        );
        assert!(
            buildup_a >= 245,
            "BuildUp 模式往返叠画应持续叠加至接近 255: buildup_a={buildup_a}"
        );
    }

    // 3. Elliptical brush tip (ratio=0.25) with drawingAngle rotation dynamics:
    //    Horizontal stroke should be thin vertically (~7px), vertical stroke should be thin horizontally (~7px).
    engine
        .new_canvas_with_options("椭圆与方向旋转校验".into(), 260, 260, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(32.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
        let mut p = g.effective_brush_preset();
        p.ratio = 0.25;
        p.opacity = 1.0;
        p.flow = 1.0;
        p.size_dynamics_enabled = false;
        p.flow_dynamics_enabled = false;
        p.rotation_dynamics_enabled = true;
        p.rotation_sensor = "drawingAngle".to_string();
        p.rotation_curve = "0,0;1,1;".to_string();
        let _ = g.brush_library.save_preset(p).unwrap();

        // Horizontal stroke at y=60
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            40.0,
            60.0,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for i in 1..=20 {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                40.0 + i as f64 * 8.0,
                60.0,
                1.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            200.0,
            60.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            300.0,
        );

        // Vertical stroke at x=210
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            210.0,
            90.0,
            1.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            400.0,
        );
        for i in 1..=20 {
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                210.0,
                90.0 + i as f64 * 7.0,
                1.0,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                400.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            210.0,
            230.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            600.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        let mut h_thick = 0i32;
        for y in 20..100 {
            if ((layer.pixels[y * w + 120] >> 24) & 0xff) >= 32 {
                h_thick += 1;
            }
        }
        let mut v_thick = 0i32;
        for x in 170..250 {
            if ((layer.pixels[160 * w + x] >> 24) & 0xff) >= 32 {
                v_thick += 1;
            }
        }
        assert!(
            (6..=12).contains(&h_thick) && (6..=12).contains(&v_thick),
            "椭圆笔尖 (ratio=0.25, 32px) 跟随 drawingAngle 旋转时横/竖笔触法向厚度均应约 8px: h_thick={h_thick}, v_thick={v_thick}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_light_pressure_pencil_and_custom_mask_never_dash() {
    use misa_rin_engine::cpu_brush::{
        BrushDab, FlatBrushWashStore, cpu_brush_draw_dabs_buildup, cpu_brush_draw_dabs_wash,
    };

    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("light_pressure_no_dash");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options(
            "轻压铅笔与自定义蒙版防虚线".into(),
            200,
            140,
            0xFFFF_FFFFu32 as i64,
        )
        .unwrap();
    engine.select_brush("pencil".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(30.5).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // 1. Light Apple Pencil diagonal stroke with 30.5px pencil at p=0.04 (diameter ~ 1.22px)
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.streamline_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
        g.prefs.stylus_pressure_curve = 1.0;

        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            20.0,
            0.04,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for i in 1..=60 {
            let t = i as f64 / 60.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                20.0 + t * 140.0,
                20.0 + t * 80.0,
                0.04,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            160.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            600.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let layer = doc.selected_layer().unwrap();
        let mut empty_cols = 0usize;
        let mut aa_gray_pixels = 0usize;
        for x in 30..150 {
            let mut col_max_a = 0u32;
            for y in 0..h {
                let a = (layer.pixels[y * w + x] >> 24) & 0xff;
                if a > col_max_a {
                    col_max_a = a;
                }
                if (8..=245).contains(&a) {
                    aa_gray_pixels += 1;
                }
            }
            if col_max_a < 10 {
                empty_cols += 1;
            }
        }
        assert_eq!(
            empty_cols, 0,
            "30.5px 铅笔轻压斜线不应出现任何断裂空列(虚线): empty_cols={empty_cols}"
        );
        assert!(
            aa_gray_pixels >= 100,
            "30.5px 铅笔标准抗锯齿应产生平滑灰度过渡，不得退化成纯黑二值点: aa_gray_pixels={aa_gray_pixels}"
        );
    }

    // 2. Direct test of hard 128x128 custom mask at subpixel diameter (0.85px) in BOTH Wash and BuildUp modes
    let mask_dim = 128u32;
    let mut packed_mask = vec![0u8; (mask_dim * mask_dim * 2) as usize];
    for y in 0..mask_dim {
        for x in 0..mask_dim {
            let dx = x as f32 + 0.5 - 64.0;
            let dy = y as f32 + 0.5 - 64.0;
            let inside = if (dx * dx + dy * dy).sqrt() <= 57.6 {
                255u8
            } else {
                0u8
            };
            let idx = ((y * mask_dim + x) * 2) as usize;
            packed_mask[idx] = inside;
            packed_mask[idx + 1] = inside;
        }
    }
    let mut dabs = Vec::new();
    for i in 0..=160 {
        let t = i as f32 / 160.0;
        dabs.push(BrushDab {
            x: 15.0 + t * 80.0,
            y: 15.0 + t * 48.0,
            diameter: 0.85,
            ratio: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            softness: 1.0,
            spikes: 2,
            rot_sin: 0.0,
            rot_cos: 1.0,
            opacity: 1.0,
            flow: 1.0,
            randomness: 0.0,
            density: 1.0,
            seed: i as u32,
        });
    }

    for mode in ["wash", "buildup"] {
        let mut pixels = vec![0x0000_0000u32; 120 * 80];
        if mode == "wash" {
            let mut wash = FlatBrushWashStore::from_pixels(&pixels, 120, 80);
            assert!(cpu_brush_draw_dabs_wash(
                &mut pixels,
                120,
                80,
                &dabs,
                0xFF00_0000,
                1.0,
                0,
                1,
                false,
                true,
                Some((mask_dim, mask_dim, &packed_mask)),
                None,
                false,
                12.0,
                0.5,
                45.0,
                0.0,
                0,
                &mut wash,
            ));
        } else {
            assert!(cpu_brush_draw_dabs_buildup(
                &mut pixels,
                120,
                80,
                &dabs,
                0xFF00_0000,
                1.0,
                0,
                1,
                false,
                Some((mask_dim, mask_dim, &packed_mask)),
                None,
                false,
                12.0,
                0.5,
                45.0,
                0.0,
                0,
            ));
        }
        let mut empty_cols = 0usize;
        let mut aa_gray = 0usize;
        for x in 20..90 {
            let mut max_a = 0u32;
            for y in 0..80 {
                let a = (pixels[y * 120 + x] >> 24) & 0xff;
                max_a = max_a.max(a);
                if (8..=245).contains(&a) {
                    aa_gray += 1;
                }
            }
            if max_a < 10 {
                empty_cols += 1;
            }
        }
        assert_eq!(
            empty_cols, 0,
            "[{mode}] 自定义蒙版亚像素 (0.85px) 斜线不应断裂成虚线: empty_cols={empty_cols}"
        );
        assert!(
            aa_gray >= 60,
            "[{mode}] 自定义蒙版亚像素 (0.85px) 应有 6x6 超采样平滑灰度抗锯齿: aa_gray={aa_gray}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_ipad_calibrated_pressure_and_legacy_185_curve_migration() {
    use misa_rin_core::core_state::migrate_legacy_wasm_stylus_curve;

    // 1. Legacy 1.85 persisted default resets to 1.0, while intentional curves stay untouched.
    assert!((migrate_legacy_wasm_stylus_curve(1.85) - 1.0).abs() < 1e-6);
    assert!((migrate_legacy_wasm_stylus_curve(1.0) - 1.0).abs() < 1e-6);
    assert!((migrate_legacy_wasm_stylus_curve(0.65) - 0.65).abs() < 1e-6);
    assert!((migrate_legacy_wasm_stylus_curve(2.2) - 2.2).abs() < 1e-6);

    // 2. Simulate iPadOS Safari Apple Pencil normalized pressures:
    //    raw 0.04 (very light) -> (0.04/0.50)^0.55 ≈ 0.249
    //    raw 0.18 (normal)     -> (0.18/0.50)^0.55 ≈ 0.570
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("ipad_calibrated_pressure");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("iPad压感校准回归".into(), 220, 160, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.select_brush("pen".into()).unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(24.0).unwrap();
    engine.set_pen_antialias_level(1).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    let norm_ipad = |raw: f64| (raw / 0.50).min(1.0).powf(0.55);

    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.streamline_strength = 0.0;
        g.prefs.stylus_pressure_enabled = true;
        g.prefs.stylus_pressure_curve = 1.0;

        // Very light stroke (y=40, raw=0.04)
        let p_light = norm_ipad(0.04);
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            40.0,
            p_light,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            100.0,
        );
        for i in 1..=40 {
            let t = i as f64 / 40.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                20.0 + t * 160.0,
                40.0,
                p_light,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                100.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            180.0,
            40.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            440.0,
        );

        // Normal stroke (y=100, raw=0.18)
        let p_normal = norm_ipad(0.18);
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            100.0,
            p_normal,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            600.0,
        );
        for i in 1..=40 {
            let t = i as f64 / 40.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                20.0 + t * 160.0,
                100.0,
                p_normal,
                0.0,
                0.0,
                DEVICE_STYLUS,
                0,
                600.0 + i as f64 * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            180.0,
            100.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            940.0,
        );

        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();

        let mut light_visible_cols = 0usize;
        let mut normal_thickness = 0usize;
        for x in 40..160 {
            let mut max_a_light = 0u32;
            for y in 30..50 {
                max_a_light = max_a_light.max((layer.pixels[y * w + x] >> 24) & 0xff);
            }
            if max_a_light >= 50 {
                light_visible_cols += 1;
            }
        }
        for y in 80..120 {
            if ((layer.pixels[y * w + 100] >> 24) & 0xff) >= 32 {
                normal_thickness += 1;
            }
        }
        assert_eq!(
            light_visible_cols, 120,
            "iPad 轻画 (raw=0.04) 经硬件压感校准后应在每列都清晰出线: light_visible_cols={light_visible_cols}"
        );
        assert!(
            normal_thickness >= 6 && normal_thickness <= 12,
            "iPad 正常画 (raw=0.18, 24px 钢笔) 应清晰画出适中线宽而非几乎无迹: normal_thickness={normal_thickness}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_low_zoom_mouse_filter_reaches_exact_pointer_up_and_skips_when_stabilizer_active() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("low_zoom_mouse_filter");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("低缩放鼠标滤波测试".into(), 256, 256, 0x0000_0000)
        .unwrap();
    engine
        .set_primary_color_argb(0xFFFF_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(4.0).unwrap();
    engine.set_pen_antialias_level(2).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    // 1. At zoom < 1.0 with stabilizer == 0, pointer-up must reach the exact
    // release coordinate instead of stopping 45% short via EMA truncation.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.simulate_pen_pressure = false;
        g.active_doc_mut().view_zoom = 0.5;
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            60.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0,
        );
        for i in 1..=8 {
            let x = 20.0 + i as f64 * 10.0;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                x,
                60.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                10.0 + i as f64 * 8.0,
            );
        }
        // Final release leaps to x = 140 (40px past the last move at x = 100).
        // With 0.55 EMA on pointer-up, ink would stop around x ~= 118 instead of 140.
        let _ = g.handle_pointer_event(
            POINTER_UP,
            140.0,
            60.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            90.0,
        );
        let doc = g.active_doc();
        let w = doc.width as usize;
        let layer = doc.selected_layer().unwrap();
        let end_alpha = (layer.pixels[60 * w + 140] >> 24) & 0xff;
        assert!(
            end_alpha >= 180,
            "低缩放鼠标抬笔必须直达真实松手坐标 x=140，不得被 0.55 EMA 截短: end_alpha={end_alpha}"
        );
    }

    // 2. When stabilizer > 0, low-zoom mouse EMA must stay disabled so it never
    // stacks double lag on top of the stabilizer. Drawing the same mouse path
    // with stabilizer = 0.4 at zoom = 0.5 vs zoom = 1.0 must produce identical pixels.
    let mut draw_with_stabilizer = |zoom: f64| -> Vec<u32> {
        engine
            .new_canvas_with_options("防抖不叠加测试".into(), 256, 256, 0x0000_0000)
            .unwrap();
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.4;
        g.prefs.simulate_pen_pressure = false;
        g.active_doc_mut().view_zoom = zoom;
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            20.0,
            100.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0,
        );
        for i in 1..=12 {
            let t = i as f64;
            let _ = g.handle_pointer_event(
                POINTER_MOVE,
                20.0 + t * 12.0,
                100.0 + (t * 0.6).sin() * 20.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                10.0 + t * 8.0,
            );
        }
        let _ = g.handle_pointer_event(
            POINTER_UP,
            164.0,
            100.0 + (12.0 * 0.6_f64).sin() * 20.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            120.0,
        );
        g.active_doc().selected_layer().unwrap().pixels.to_vec()
    };
    let px_zoom_half = draw_with_stabilizer(0.5);
    let px_zoom_one = draw_with_stabilizer(1.0);
    assert!(
        px_zoom_half.iter().any(|&p| (p >> 24) > 0),
        "stabilized stroke must render ink"
    );
    assert_eq!(
        px_zoom_half, px_zoom_one,
        "防抖开启时 zoom < 0.999 不得再叠加鼠标 EMA 双重平滑"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_low_zoom_mouse_stroke_capture_and_replay_matches_pixels() {
    use misa_rin_protocol::misarin::{ActionLabelColor, Engine};

    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("low_zoom_mouse_replay");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("低缩放录制回放测试".into(), 256, 256, 0x0000_0000)
        .unwrap();
    engine
        .set_primary_color_argb(0xFF11_2233u32 as i64)
        .unwrap();
    engine.set_pen_size(6.0).unwrap();
    engine.set_pen_antialias_level(2).unwrap();
    engine.set_streamline_strength(0.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    let set_id = engine.state().actions.sets[0].id.clone();
    engine
        .create_action(
            set_id,
            "低缩放鼠标笔划".to_string(),
            String::new(),
            ActionLabelColor::None,
            true,
        )
        .unwrap();
    let action_id = engine.state().actions.selected_action_id.clone();

    let direct_pixels = {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.prefs.stroke_stabilizer_strength = 0.0;
        g.prefs.simulate_pen_pressure = false;
        g.active_doc_mut().view_zoom = 0.5;
        let pts = [
            (20.0, 40.0, 10.0),
            (38.0, 46.0, 18.0),
            (56.0, 58.0, 26.0),
            (80.0, 62.0, 34.0),
            (108.0, 54.0, 42.0),
            (136.0, 64.0, 50.0),
        ];
        let _ = g.handle_pointer_event(
            POINTER_DOWN,
            pts[0].0,
            pts[0].1,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            pts[0].2,
        );
        for &(x, y, ts) in &pts[1..] {
            let _ = g.handle_pointer_event(POINTER_MOVE, x, y, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, ts);
        }
        let last = *pts.last().unwrap();
        let _ = g.handle_pointer_event(
            POINTER_UP,
            last.0,
            last.1,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            last.2 + 8.0,
        );
        g.active_doc().selected_layer().unwrap().pixels.to_vec()
    };
    engine.stop_action_recording().unwrap();
    assert!(direct_pixels.iter().any(|&p| (p >> 24) > 0));

    engine
        .new_canvas_with_options("低缩放录制回放目标".into(), 256, 256, 0x0000_0000)
        .unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.active_doc_mut().view_zoom = 0.5;
    }
    engine.play_action(action_id).unwrap();
    let replayed_pixels = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.active_doc().selected_layer().unwrap().pixels.to_vec()
    };
    assert_eq!(
        direct_pixels, replayed_pixels,
        "zoom < 0.999 鼠标笔划录制与回放必须逐像素一致"
    );

    let _ = fs::remove_dir_all(&dir);
}
