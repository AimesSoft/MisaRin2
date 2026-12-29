//! Wave 2-B regression tests:
//! - Logarithmic zoom slider mapping (`zoom_to_log_pos` / `log_pos_to_zoom`) & `set_view_zoom_pos`
//! - Zero pixel/bridge revision churn on `set_view_zoom`, `set_view_zoom_pos`, `set_pen_size`, `set_perspective_horizon`
//! - Normalized `0.0..=1.0` `PerspectiveState.horizon_y` <-> canvas pixel Y conversion
//! - Parallel rayon per-pixel filter kernels bit-exact parity with `cpu_filters_apply_filter_rgba_bytes`
//! - Continuous HSV slider drag does not flood `recent_colors_argb`

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_MOUSE, GESTURE_PINCH_PAN_ROTATE, POINTER_DOWN, POINTER_MOVE, POINTER_UP,
        VIEW_ZOOM_SLIDER_MAX, VIEW_ZOOM_SLIDER_MIN, log_pos_to_zoom, zoom_to_log_pos,
    },
    document::apply_filter_pixels,
    native_bridge::{
        MisarinBridgeViewport, VIEWPORT_FLAG_BLACK_WHITE_PREVIEW, VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY,
        VIEWPORT_FLAG_IS_SPRAYING, VIEWPORT_FLAG_MIRROR_PREVIEW,
        VIEWPORT_FLAG_PERF_OVERLAY_ENABLED, VIEWPORT_FLAG_SHOW_PIXEL_GRID,
        VIEWPORT_FLAG_SHOW_RULERS, dispatch_gesture_at, live_frame_time_us,
        misarin_bridge_frame_tick, misarin_bridge_overlay_revision, misarin_bridge_pixel_revision,
        misarin_bridge_pointer_event, misarin_bridge_read_viewport, misarin_bridge_report_perf,
        misarin_bridge_revision, misarin_bridge_viewport_revision,
    },
};
use misa_rin_engine::api::cpu_filters::cpu_filters_apply_filter_rgba_bytes;
use misa_rin_formats::blend::{argb_to_rgba, rgba_to_argb};
use misa_rin_protocol::misarin::{
    CanvasTool, Commands, Engine, FilterKind, FilterSessionState, PerspectiveMode, SprayMode,
    StrokeSliderRange,
};

static TEST_BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-wave2b-{tag}-{}-{}",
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
fn test_zoom_log_pos_roundtrip_and_comfort_zone() {
    assert_eq!(zoom_to_log_pos(VIEW_ZOOM_SLIDER_MIN), 0.0);
    assert_eq!(zoom_to_log_pos(VIEW_ZOOM_SLIDER_MAX), 1.0);
    assert!((log_pos_to_zoom(0.0) - VIEW_ZOOM_SLIDER_MIN).abs() < 1e-12);
    assert!((log_pos_to_zoom(1.0) - VIEW_ZOOM_SLIDER_MAX).abs() < 1e-12);

    // 5%..=400% occupies ~68% of the slider comfort range.
    let pos_400 = zoom_to_log_pos(4.0);
    assert!(
        (pos_400 - 0.6782).abs() < 0.005,
        "expected 400% at ~0.68, got {pos_400}"
    );

    // Round-trip precision across the full zoom range.
    for &z in &[0.05, 0.1, 0.25, 0.5, 1.0, 1.5, 2.0, 4.0, 8.0, 16.0, 32.0] {
        let pos = zoom_to_log_pos(z);
        assert!(
            (0.0..=1.0).contains(&pos),
            "pos out of range for z={z}: {pos}"
        );
        let back = log_pos_to_zoom(pos);
        let rel_err = ((back - z) / z).abs();
        assert!(
            rel_err < 5e-4,
            "round-trip error too large for z={z}: pos={pos}, back={back}, rel_err={rel_err}"
        );
    }

    // Clamping & non-finite safety.
    assert_eq!(zoom_to_log_pos(0.001), 0.0);
    assert_eq!(zoom_to_log_pos(64.0), 1.0);
    assert_eq!(zoom_to_log_pos(f64::NAN), 0.0);
    assert!((log_pos_to_zoom(-1.0) - VIEW_ZOOM_SLIDER_MIN).abs() < 1e-12);
    assert!((log_pos_to_zoom(2.0) - VIEW_ZOOM_SLIDER_MAX).abs() < 1e-12);
    assert!((log_pos_to_zoom(f64::NAN) - 1.0).abs() < 1e-12);
}

#[test]
fn test_set_view_zoom_pos_and_lightweight_revisions() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("zoom_pos");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("对数缩放".into(), 256, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    engine.set_view_pan(40.0, -20.0).unwrap();

    let bridge_rev_before = misarin_bridge_revision();
    let pixel_rev_before = misarin_bridge_pixel_revision();
    let ov_rev_before = misarin_bridge_overlay_revision();
    let vp_rev_before = misarin_bridge_viewport_revision();
    let canvas_rev_before = engine.state().perf.canvas_revision;

    // 1. set_view_zoom_pos moves zoom logarithmically, scales pan around center, bumps ONLY viewport_revision.
    let target_pos = zoom_to_log_pos(4.0);
    engine.set_view_zoom_pos(target_pos).unwrap();

    assert!(
        (engine.state().view.zoom - 4.0).abs() <= 0.01,
        "zoom={}",
        engine.state().view.zoom
    );
    assert_eq!(engine.state().view.zoom_pct, 400);
    assert!((engine.state().view.zoom_pos - target_pos).abs() < 1e-4);
    assert!(
        misarin_bridge_viewport_revision() > vp_rev_before,
        "set_view_zoom_pos 必须推进 viewport_revision"
    );
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_rev_before,
        "set_view_zoom_pos 不得推进 overlay_revision"
    );
    assert_eq!(
        misarin_bridge_revision(),
        bridge_rev_before,
        "set_view_zoom_pos 不得推进 bridge_revision"
    );
    assert_eq!(
        misarin_bridge_pixel_revision(),
        pixel_rev_before,
        "set_view_zoom_pos 不得推进 pixel_revision"
    );
    assert_eq!(
        engine.state().perf.canvas_revision,
        canvas_rev_before,
        "set_view_zoom_pos 不得推进 canvas_revision 引发全树重刷"
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert!((doc.view_pan_x - 40.0 * doc.view_zoom).abs() < 1e-3);
        assert!((doc.view_pan_y - -20.0 * doc.view_zoom).abs() < 1e-3);
    }

    // 2. set_view_zoom also avoids bumping bridge_revision / canvas_revision.
    let vp_rev_mid = misarin_bridge_viewport_revision();
    let ov_rev_mid = misarin_bridge_overlay_revision();
    engine.set_view_zoom(2.0).unwrap();
    assert!(misarin_bridge_viewport_revision() > vp_rev_mid);
    assert_eq!(misarin_bridge_overlay_revision(), ov_rev_mid);
    assert_eq!(misarin_bridge_revision(), bridge_rev_before);
    assert_eq!(engine.state().perf.canvas_revision, canvas_rev_before);
    assert!((engine.state().view.zoom_pos - zoom_to_log_pos(2.0)).abs() < 1e-4);

    // 3. set_pen_size & set_pen_size_pos do NOT bump bridge_revision or canvas_revision.
    engine.set_pen_size(18.5).unwrap();
    engine.set_pen_size_pos(50.0).unwrap();
    assert_eq!(
        misarin_bridge_revision(),
        bridge_rev_before,
        "set_pen_size / set_pen_size_pos 不得推进 bridge_revision"
    );
    assert_eq!(engine.state().perf.canvas_revision, canvas_rev_before);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_perspective_horizon_normalized_conversion() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("persp_horizon");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("透视尺".into(), 800, 600, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    engine
        .set_perspective_mode(PerspectiveMode::TwoPoint)
        .unwrap();
    assert!(
        (engine.state().perspective.horizon_y - 0.5).abs() < 1e-6,
        "默认地平线应归一化为 0.5，实得 {}",
        engine.state().perspective.horizon_y
    );

    let bridge_rev_before = misarin_bridge_revision();
    let ov_rev_before = misarin_bridge_overlay_revision();
    let canvas_rev_before = engine.state().perf.canvas_revision;

    engine.set_perspective_horizon(0.25).unwrap();
    assert!((engine.state().perspective.horizon_y - 0.25).abs() < 1e-6);
    assert!(misarin_bridge_overlay_revision() > ov_rev_before);
    assert_eq!(misarin_bridge_revision(), bridge_rev_before);
    assert_eq!(engine.state().perf.canvas_revision, canvas_rev_before);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        assert!(
            (doc.perspective.horizon_y - 150.0).abs() < 1e-6,
            "600px 画布 0.25 归一化应换算为 150px，实得 {}",
            doc.perspective.horizon_y
        );
        assert!((doc.perspective.vp1.y - 150.0).abs() < 1e-6);
        assert!((doc.perspective.vp2.unwrap().y - 150.0).abs() < 1e-6);
    }

    engine.set_perspective_horizon(0.8).unwrap();
    assert!((engine.state().perspective.horizon_y - 0.8).abs() < 1e-6);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert!((g.active_doc().perspective.horizon_y - 480.0).abs() < 1e-6);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_parallel_per_pixel_filters_bit_exact_parity() {
    let w = 256u32;
    let h = 256u32;
    let total = (w * h) as usize;
    let mut src = Vec::with_capacity(total);
    for i in 0..total {
        let a = match i % 17 {
            0 => 0u32,
            1 => 64u32,
            2 => 128u32,
            3 => 200u32,
            _ => 255u32,
        };
        let r = ((i * 37) & 0xFF) as u32;
        let g = ((i * 73 + 19) & 0xFF) as u32;
        let b = ((i * 131 + 91) & 0xFF) as u32;
        src.push((a << 24) | (r << 16) | (g << 8) | b);
    }

    let base_session = FilterSessionState {
        active: true,
        kind: FilterKind::HueSaturation,
        hue: 42.0,
        saturation: 25.0,
        lightness: -15.0,
        brightness: 18.0,
        contrast: 32.0,
        gaussian_blur_radius: 0.0,
        leak_removal_px: 0,
        line_narrow_px: 0.0,
        fill_expand_px: 0.0,
        edge_softening_level: 0,
        bw_black: 12.0,
        bw_white: 88.0,
        bw_midtone: 24.0,
        binarize_threshold: 128,
        color_range_current_colors: 0,
        color_range_target_colors: 16,
        is_preview_pending: false,
    };

    let cases: &[(FilterKind, u32, f32, f32, f32, bool)] = &[
        (FilterKind::HueSaturation, 0, 42.0, 25.0, -15.0, false),
        (FilterKind::BrightnessContrast, 1, 18.0, 32.0, 0.0, false),
        (FilterKind::BlackWhite, 2, 12.0, 88.0, 24.0, false),
        (FilterKind::Binarize, 7, 128.0, 0.0, 0.0, false),
        (FilterKind::ScanPaperDrawing, 8, 12.0, 88.0, 24.0, false),
        (FilterKind::ScanPaperDrawing, 8, 0.0, 100.0, 0.0, true),
        (FilterKind::Invert, 9, 0.0, 0.0, 0.0, false),
    ];

    for (kind, filter_type, p0, p1, p2, reset_tone) in cases {
        let mut session = base_session.clone();
        session.kind = kind.clone();
        if *reset_tone {
            session.bw_black = 0.0;
            session.bw_white = 100.0;
            session.bw_midtone = 0.0;
        }
        let fast = apply_filter_pixels(&src, w, h, &session);
        let rgba = argb_to_rgba(&src);
        let reference = rgba_to_argb(
            &cpu_filters_apply_filter_rgba_bytes(rgba, w, h, *filter_type, *p0, *p1, *p2, 0.0)
                .pixels,
        );
        assert_eq!(
            fast, reference,
            "并行滤镜 {:?} (reset_tone={reset_tone}) 必须与 cpu_filters 逐比特一致",
            kind
        );
    }
}

#[test]
fn test_hsv_slider_drag_does_not_flood_recent_colors() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("hsv_drag");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    let initial_len = engine.state().color.recent_colors_argb.len();
    for step in 0..30 {
        let hue = (step as f64) * 11.0;
        engine.set_primary_color_hsv(hue, 0.85, 0.9, 255).unwrap();
    }

    let recent = &engine.state().color.recent_colors_argb;
    assert!(
        recent.len() <= initial_len + 1,
        "连续 HSV 拖动不应把 recent_colors 灌满中间色: before={initial_len}, after={}",
        recent.len()
    );
    let final_primary = engine.state().color.primary_argb;
    assert_eq!(
        recent[0] & 0x00FF_FFFF,
        final_primary & 0x00FF_FFFF,
        "slot 0 应保持为拖动最终色"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_bridge_read_viewport_fields_and_flag_bits() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(
        std::mem::size_of::<MisarinBridgeViewport>(),
        72,
        "MisarinBridgeViewport C ABI struct 必须严格为 72 字节"
    );
    assert_eq!(
        misarin_bridge_read_viewport(std::ptr::null_mut()),
        0,
        "空指针必须返回 0"
    );

    let dir = temp_dir("viewport_ffi");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("视口测试".into(), 640, 480, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine.set_view_zoom(2.5).unwrap();
    engine.set_view_pan(32.5, -18.25).unwrap();
    engine.set_view_rotation(15.0).unwrap();

    let mut vp = MisarinBridgeViewport::default();
    assert_eq!(misarin_bridge_read_viewport(&mut vp), 1);
    assert!((vp.zoom - 2.5).abs() < 1e-9);
    assert!((vp.pan_x - 32.5).abs() < 1e-9);
    assert!((vp.pan_y - -18.25).abs() < 1e-9);
    assert!((vp.rotation_deg - 15.0).abs() < 1e-9);
    assert_eq!(vp.canvas_w, 640);
    assert_eq!(vp.canvas_h, 480);
    assert_eq!(vp._pad, 0);
    assert_eq!(vp.viewport_rev, misarin_bridge_viewport_revision());
    assert_eq!(vp.overlay_rev, misarin_bridge_overlay_revision());
    assert_eq!(vp.pixel_rev, misarin_bridge_pixel_revision());
    assert_ne!(vp.flags & VIEWPORT_FLAG_SHOW_RULERS, 0, "bit 0 show_rulers");
    assert_eq!(
        vp.flags & VIEWPORT_FLAG_SHOW_PIXEL_GRID,
        0,
        "bit 1 默认关闭"
    );
    assert_eq!(vp.flags & VIEWPORT_FLAG_MIRROR_PREVIEW, 0, "bit 2 默认关闭");
    assert_eq!(
        vp.flags & VIEWPORT_FLAG_BLACK_WHITE_PREVIEW,
        0,
        "bit 3 默认关闭"
    );
    assert_eq!(
        vp.flags & VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY,
        0,
        "bit 4 纯普通画布应为 0"
    );
    assert_eq!(vp.flags & VIEWPORT_FLAG_IS_SPRAYING, 0, "bit 5 默认关闭");
    assert_eq!(
        vp.flags & VIEWPORT_FLAG_PERF_OVERLAY_ENABLED,
        0,
        "bit 6 默认关闭"
    );

    // Toggle pixel grid / mirror / black-white / perf overlay and verify each bumps viewport_rev.
    let mut prev_vp_rev = vp.viewport_rev;
    engine.toggle_pixel_grid().unwrap();
    assert!(misarin_bridge_viewport_revision() > prev_vp_rev);
    prev_vp_rev = misarin_bridge_viewport_revision();

    engine.toggle_mirror_preview().unwrap();
    assert!(misarin_bridge_viewport_revision() > prev_vp_rev);
    prev_vp_rev = misarin_bridge_viewport_revision();

    engine.toggle_black_white_preview().unwrap();
    assert!(misarin_bridge_viewport_revision() > prev_vp_rev);
    prev_vp_rev = misarin_bridge_viewport_revision();

    engine.set_perf_overlay(true).unwrap();
    assert!(misarin_bridge_viewport_revision() > prev_vp_rev);
    prev_vp_rev = misarin_bridge_viewport_revision();

    // Activate selection -> bit 4 has_active_overlay becomes 1.
    engine.select_all().unwrap();
    assert!(misarin_bridge_viewport_revision() > prev_vp_rev);
    assert_eq!(misarin_bridge_read_viewport(&mut vp), 1);
    assert_ne!(vp.flags & VIEWPORT_FLAG_SHOW_PIXEL_GRID, 0);
    assert_ne!(vp.flags & VIEWPORT_FLAG_MIRROR_PREVIEW, 0);
    assert_ne!(vp.flags & VIEWPORT_FLAG_BLACK_WHITE_PREVIEW, 0);
    assert_ne!(vp.flags & VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY, 0);
    assert_ne!(vp.flags & VIEWPORT_FLAG_PERF_OVERLAY_ENABLED, 0);

    // Clear selection -> bit 4 returns to 0.
    engine.deselect().unwrap();
    assert_eq!(misarin_bridge_read_viewport(&mut vp), 1);
    assert_eq!(vp.flags & VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY, 0);

    // Perspective guide visible -> bit 4 becomes 1 again.
    engine
        .set_perspective_mode(PerspectiveMode::OnePoint)
        .unwrap();
    assert_eq!(misarin_bridge_read_viewport(&mut vp), 1);
    assert_ne!(vp.flags & VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY, 0);
    engine.set_perspective_mode(PerspectiveMode::Off).unwrap();
    assert_eq!(misarin_bridge_read_viewport(&mut vp), 1);
    assert_eq!(vp.flags & VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY, 0);

    // Spray splatter held down -> bit 5 is_spraying becomes 1, then 0 on pointer up.
    engine.select_tool(CanvasTool::Spray).unwrap();
    engine
        .set_spray_params(36.0, StrokeSliderRange::Medium, SprayMode::Splatter)
        .unwrap();
    let rev_before_spray = misarin_bridge_viewport_revision();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            120.0,
            120.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0
        ),
        1
    );
    assert!(misarin_bridge_viewport_revision() > rev_before_spray);
    assert_eq!(misarin_bridge_read_viewport(&mut vp), 1);
    assert_ne!(
        vp.flags & VIEWPORT_FLAG_IS_SPRAYING,
        0,
        "喷枪按住时 bit 5 应为 1"
    );

    let rev_before_up = misarin_bridge_viewport_revision();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            120.0,
            120.0,
            0.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            30.0
        ),
        1
    );
    assert!(misarin_bridge_viewport_revision() > rev_before_up);
    assert_eq!(misarin_bridge_read_viewport(&mut vp), 1);
    assert_eq!(
        vp.flags & VIEWPORT_FLAG_IS_SPRAYING,
        0,
        "松开喷枪后 bit 5 应恢复 0"
    );

    engine.set_perf_overlay(false).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_gesture_pan_zoom_and_hand_only_bump_viewport_rev() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("gesture_vp_only");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine
        .new_canvas_with_options("手势零毛刺".into(), 512, 512, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    let ov_rev_before = misarin_bridge_overlay_revision();
    let px_rev_before = misarin_bridge_pixel_revision();
    let doc_rev_before = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.active_doc().revision
    };

    // 1. Pure pan via dispatch_gesture_at (20 frames + end flush):
    //    ONLY bumps viewport_rev; NEVER bumps overlay_rev, pixel_rev, doc.revision, or bridge_mutated.
    let mut last_vp_rev = misarin_bridge_viewport_revision();
    for _ in 0..20 {
        assert!(dispatch_gesture_at(
            GESTURE_PINCH_PAN_ROTATE,
            1.0,
            0.0,
            4.0,
            -2.5,
            0.0,
            0.0
        ));
        let cur_vp = misarin_bridge_viewport_revision();
        assert!(cur_vp > last_vp_rev, "纯平移每帧必须递增 viewport_rev");
        last_vp_rev = cur_vp;
    }
    assert!(dispatch_gesture_at(
        GESTURE_PINCH_PAN_ROTATE,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0
    ));
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_rev_before,
        "纯平移全过程绝不得递增 overlay_rev"
    );
    assert_eq!(misarin_bridge_pixel_revision(), px_rev_before);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().revision,
            doc_rev_before,
            "纯平移绝不得递增 doc.revision"
        );
        assert!(
            !g.bridge_mutated,
            "纯平移绝不得标记 bridge_mutated 触发 UI 重排"
        );
        assert!((g.active_doc().view_pan_x - 80.0).abs() < 1e-6);
        assert!((g.active_doc().view_pan_y - -50.0).abs() < 1e-6);
    }

    // 2. Continuous zoom + rotation gesture via dispatch_gesture_at:
    //    ONLY bumps viewport_rev, NEVER bumps overlay_rev or doc.revision; end flush syncs UI once.
    for _ in 0..8 {
        assert!(dispatch_gesture_at(
            GESTURE_PINCH_PAN_ROTATE,
            1.1,
            0.02,
            0.0,
            0.0,
            40.0,
            -20.0
        ));
        let cur_vp = misarin_bridge_viewport_revision();
        assert!(cur_vp > last_vp_rev, "缩放/旋转每帧必须递增 viewport_rev");
        last_vp_rev = cur_vp;
    }
    assert!(dispatch_gesture_at(
        GESTURE_PINCH_PAN_ROTATE,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0
    ));
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_rev_before,
        "缩放/旋转手势全过程绝不得递增 overlay_rev"
    );
    assert_eq!(misarin_bridge_pixel_revision(), px_rev_before);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(
            g.active_doc().revision,
            doc_rev_before,
            "缩放/旋转绝不得递增 doc.revision"
        );
    }
    engine.wake();
    assert!(
        !engine.quiet(),
        "缩放/旋转松手后 wake 应刷新状态栏缩放百分比"
    );
    assert!(engine.state().view.zoom > 2.0);

    // 3. Hand tool POINTER_MOVE fallback path: ONLY bumps viewport_rev, NEVER overlay_rev or doc.revision.
    engine.select_tool(CanvasTool::Hand).unwrap();
    let ov_after_tool = misarin_bridge_overlay_revision();
    let doc_rev_after_tool = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.active_doc().revision
    };
    let vp_before_hand = misarin_bridge_viewport_revision();
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            100.0,
            100.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            10.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            130.0,
            120.0,
            1.0,
            0.0,
            0.0,
            DEVICE_MOUSE,
            0,
            26.0
        ),
        1
    );
    let _ = misarin_bridge_pointer_event(
        POINTER_UP,
        130.0,
        120.0,
        0.0,
        0.0,
        0.0,
        DEVICE_MOUSE,
        0,
        42.0,
    );
    assert!(
        misarin_bridge_viewport_revision() > vp_before_hand,
        "Hand POINTER_MOVE 必须递增 viewport_rev"
    );
    assert_eq!(
        misarin_bridge_overlay_revision(),
        ov_after_tool,
        "Hand POINTER_MOVE 绝不得递增 overlay_rev"
    );
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        assert_eq!(g.active_doc().revision, doc_rev_after_tool);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_bridge_report_perf_updates_perf_state_fps() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("report_perf");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    // The status bar is always visible, independent of the optional HUD.
    engine.set_perf_overlay(false).unwrap();
    misarin_bridge_report_perf(1445, 6920);
    engine.wake();
    assert!(!engine.quiet());
    assert!(!engine.state().perf.enabled);
    assert_eq!(engine.state().perf.fps, 144.5);
    assert_eq!(engine.state().perf.frame_interval_ms, 6.9);
    assert_eq!(live_frame_time_us(), 6920);

    // Enable perf overlay and report 240.0 FPS (2400 x10, 4160 us) -> PerfState.fps == 240.0.
    engine.set_perf_overlay(true).unwrap();
    misarin_bridge_report_perf(2400, 4160);
    engine.wake();
    assert!(
        !engine.quiet(),
        "开启性能浮层时 report_perf 应唤醒刷新 PerfState"
    );
    assert!(
        (engine.state().perf.fps - 240.0).abs() < 1e-6,
        "PerfState.fps 应为 240.0，实得 {}",
        engine.state().perf.fps
    );
    assert_eq!(live_frame_time_us(), 4160);

    // Reset back to disabled & clean up.
    engine.set_perf_overlay(false).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn display_ticks_keep_status_live_without_dirtying_the_idle_canvas() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("frame_clock");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert_eq!(engine.state().perf.fps, 0.0);
    engine.set_perf_overlay(false).unwrap();
    assert!(engine.state().status_notice.is_empty());
    assert_eq!(engine.state().perf.stroke_latency_label, "—");
    let revisions = || {
        (
            misarin_bridge_revision(),
            misarin_bridge_pixel_revision(),
            misarin_bridge_overlay_revision(),
            misarin_bridge_viewport_revision(),
        )
    };
    let before = revisions();
    for i in 0..=30 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(!engine.quiet());
    assert_eq!(engine.state().perf.fps, 60.0);
    assert_eq!(engine.state().perf.frame_interval_ms, 16.7);
    assert_eq!(revisions(), before);
    for i in 31..=60 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert!(engine.quiet(), "重复读数不应触发界面刷新");
    for (kind, x) in [(POINTER_DOWN, 5.0), (POINTER_MOVE, 30.0)] {
        misarin_bridge_pointer_event(kind, x, 36.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, x);
    }
    for i in 61..=90 {
        misarin_bridge_frame_tick(1000.0 * i as f64 / 60.0);
    }
    engine.wake();
    assert_eq!(engine.state().perf.fps, 60.0);
    assert!(engine.state().perf.stroke_latency_label.ends_with(" ms"));
    misarin_bridge_pointer_event(POINTER_UP, 60.0, 36.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 60.0);
    engine.wake();
    let latency = engine.state().perf.stroke_latency_label.clone();
    assert!(latency.ends_with(" ms"), "{latency}");
    let after = revisions();
    let history = engine.state().undo_count;
    for i in 1..=60 {
        misarin_bridge_frame_tick(1500.0 + 1000.0 * i as f64 / 120.0);
    }
    engine.wake();
    assert_eq!(engine.state().perf.fps, 120.0);
    assert_eq!(engine.state().perf.frame_interval_ms, 8.3);
    assert_eq!(engine.state().perf.stroke_latency_label, latency);
    assert_eq!(revisions(), after);
    assert_eq!(engine.state().undo_count, history);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn strokes_commit_before_the_frame_and_share_one_ui_snapshot_with_size_and_perf() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("stroke_frame");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let core = engine.shared_core();
    let stroke = |y: f64, start: f64| {
        let pixels = misarin_bridge_pixel_revision();
        for (i, (kind, x)) in [
            (POINTER_DOWN, 24.0),
            (POINTER_MOVE, 80.0),
            (POINTER_UP, 130.0),
        ]
        .into_iter()
        .enumerate()
        {
            misarin_bridge_pointer_event(
                kind,
                x,
                y,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                start + i as f64,
            );
        }
        assert!(misarin_bridge_pixel_revision() > pixels);
        let guard = core.lock().unwrap();
        assert!(guard.active_doc().active_stroke.is_none());
        guard.active_doc().undo_stack.len()
    };

    // A headless caller can consume the completed stroke without a display tick.
    assert_eq!(stroke(20.0, 0.0), 1);
    engine.wake();
    assert_eq!(engine.state().undo_count, 1);
    misarin_bridge_frame_tick(0.0);
    for i in 1..30 {
        misarin_bridge_frame_tick(i as f64 * 1000.0 / 60.0);
    }
    assert_eq!(stroke(45.0, 486.0), 2);
    assert_eq!(stroke(70.0, 493.0), 3);
    assert_eq!(engine.state().undo_count, 1);
    engine
        .preview_brush_size_pos(CanvasTool::Pen, 100.0)
        .unwrap();
    let pixels = misarin_bridge_pixel_revision();
    misarin_bridge_frame_tick(500.0);
    engine.wake();
    assert!(!engine.quiet());
    assert_eq!(engine.state().undo_count, 3);
    assert_eq!(engine.state().perf.fps, 60.0);
    assert_eq!(engine.state().brush_size_display.pos, 100.0);
    assert_eq!(misarin_bridge_pixel_revision(), pixels);
    misarin_bridge_frame_tick(516.67);
    engine.wake();
    assert!(engine.quiet());

    // Undo before the next frame must see the stroke that just ended.
    assert_eq!(stroke(95.0, 520.0), 4);
    engine.undo().unwrap();
    misarin_bridge_frame_tick(533.33);
    engine.wake();
    assert_eq!(engine.state().undo_count, 3);
    assert_eq!(engine.state().redo_count, 1);
    engine.redo().unwrap();
    assert_eq!(engine.state().undo_count, 4);
    drop(core);
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn brush_size_updates_only_visible_cursors_and_syncs_on_return() {
    use misa_rin_core::core_state::{POINTER_CANCEL, POINTER_HOVER};
    use misa_rin_core::native_bridge::overlay_json_string;

    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("cursor_diameter");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.complete_onboarding().unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    let cursor = || {
        let overlay: serde_json::Value = serde_json::from_str(&overlay_json_string()).unwrap();
        overlay["cursor"]["diameter"].as_f64().unwrap()
    };
    let pointer = |kind| {
        misarin_bridge_pointer_event(kind, 45.0, 36.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 50.0);
    };
    let original = cursor();
    let hidden = misarin_bridge_overlay_revision();
    let pixels = misarin_bridge_pixel_revision();
    let layers = engine.state().layers.as_ptr();
    let brushes = engine.state().brushes.as_ptr();
    let controls = engine.state().canvas_controls.clone();
    let options = engine.state().brush_options.clone();
    let display = engine.state().brush_size_display.clone();
    for size in [6.0, 15.0, 23.0] {
        engine.set_pen_size(size).unwrap();
        assert_eq!(engine.state().tools.pen_size, size);
        assert!(engine.state().brush_options == options);
        assert!(engine.state().brush_size_display == display);
    }
    misarin_bridge_frame_tick(0.0);
    engine.wake();
    assert_eq!(engine.state().brush_size_display.size, 23.0);
    assert_eq!(engine.state().brush_size_display.label, "23");
    assert_eq!(
        engine.state().brush_size_display.pos,
        engine.state().tools.pen_size_pos
    );
    assert!(!engine.quiet());
    misarin_bridge_frame_tick(16.67);
    engine.wake();
    assert!(engine.quiet());
    assert_ne!(original, 23.0);
    assert_eq!(engine.state().layers.as_ptr(), layers);
    assert_eq!(engine.state().brushes.as_ptr(), brushes);
    assert!(engine.state().canvas_controls == controls);
    assert_eq!(misarin_bridge_overlay_revision(), hidden);

    pointer(POINTER_HOVER);
    assert_eq!(misarin_bridge_overlay_revision(), hidden + 1);
    assert_eq!(cursor(), 23.0);
    pointer(POINTER_HOVER);
    engine.set_eraser_size(42.0).unwrap();
    misarin_bridge_frame_tick(33.33);
    engine.wake();
    assert!(engine.quiet());
    assert_eq!(engine.state().brush_size_display.size, 23.0);
    engine.set_pen_size(23.0).unwrap();
    assert_eq!(misarin_bridge_overlay_revision(), hidden + 1);
    engine.set_pen_size(26.0).unwrap();
    assert_eq!(misarin_bridge_overlay_revision(), hidden + 2);
    assert_eq!(cursor(), 26.0);

    pointer(POINTER_CANCEL);
    let outside = misarin_bridge_overlay_revision();
    engine.step_brush_preset(true).unwrap();
    assert_eq!(misarin_bridge_overlay_revision(), outside);
    pointer(POINTER_HOVER);
    assert_eq!(misarin_bridge_overlay_revision(), outside + 1);
    assert_eq!(cursor(), engine.state().tools.pen_size);
    assert_eq!(misarin_bridge_pixel_revision(), pixels);
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn diameter_drag_publishes_once_per_frame_and_release_wins() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("diameter_frame");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.set_pen_size(12.0).unwrap();
    let history = engine.state().undo_count;
    let pixels = misarin_bridge_pixel_revision();
    let overlay = misarin_bridge_overlay_revision();
    let canvas = engine.state().canvas_revision;
    let layers = engine.state().layers.as_ptr();
    for pos in 1..=100 {
        engine
            .preview_brush_size_pos(CanvasTool::Pen, f64::from(pos))
            .unwrap();
    }
    assert_eq!(engine.state().tools.pen_size, 12.0);
    let actual = engine.shared_core().lock().unwrap().prefs.pen_stroke_width;
    assert_ne!(actual, 12.0);
    misarin_bridge_frame_tick(0.0);
    engine.wake();
    assert!(!engine.quiet());
    assert_eq!(engine.state().tools.pen_size, actual);
    assert_eq!(engine.state().tools.pen_size_pos, 100.0);
    assert_eq!(engine.state().brush_size_display.pos, 100.0);
    misarin_bridge_frame_tick(16.67);
    engine.wake();
    assert!(engine.quiet());

    // A release between display callbacks must never be replaced by an earlier move.
    engine
        .preview_brush_size_pos(CanvasTool::Pen, 90.0)
        .unwrap();
    engine.set_pen_size_pos(0.0).unwrap();
    let committed = engine.state().tools.pen_size;
    assert_eq!(engine.state().tools.pen_size_pos, 0.0);
    assert_eq!(
        engine.shared_core().lock().unwrap().prefs.pen_stroke_width,
        committed
    );
    assert_eq!(engine.state().brush_size_display.pos, 100.0);
    misarin_bridge_frame_tick(33.33);
    engine.wake();
    assert_eq!(engine.state().tools.pen_size, committed);
    assert_eq!(engine.state().brush_size_display.size, committed);
    assert_eq!(engine.state().brush_size_display.pos, 0.0);
    assert!(!engine.quiet());
    misarin_bridge_frame_tick(50.0);
    engine.wake();
    assert!(engine.quiet());
    assert_eq!(engine.state().layers.as_ptr(), layers);
    assert_eq!(engine.state().undo_count, history);
    assert_eq!(engine.state().canvas_revision, canvas);
    assert_eq!(misarin_bridge_pixel_revision(), pixels);
    assert_eq!(misarin_bridge_overlay_revision(), overlay);
    drop(engine);
    let reopened = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert_eq!(reopened.state().tools.pen_size, committed);
    drop(reopened);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn every_diameter_track_matches_its_commit_even_with_a_perf_sample() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("all_tracks");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let controls = engine.state().canvas_controls.clone();
    let layers = engine.state().layers.as_ptr();
    let canvas = engine.state().canvas_revision;
    let overlay = misarin_bridge_overlay_revision();
    let mut t = 0.0;
    macro_rules! track {
        ($tool:ident, $commit:ident, $value:ident) => {{
            let before = engine.state().tools.$value;
            engine
                .preview_brush_size_pos(CanvasTool::$tool, 71.0)
                .unwrap();
            t += 17.0;
            misarin_bridge_frame_tick(t);
            misarin_bridge_report_perf(580, 17241);
            engine.wake();
            let preview = engine.state().tools.$value;
            assert_ne!(preview, before);
            engine.$commit(71.0).unwrap();
            assert_eq!(engine.state().tools.$value, preview);
            assert_eq!(engine.state().perf.fps, 58.0);
            assert_eq!(engine.state().canvas_revision, canvas);
            assert!(engine.state().canvas_controls == controls);
            assert_eq!(engine.state().layers.as_ptr(), layers);
            assert_eq!(misarin_bridge_overlay_revision(), overlay);
        }};
    }
    track!(Pen, set_pen_size_pos, pen_size);
    track!(Eraser, set_eraser_size_pos, eraser_size);
    track!(Spray, set_spray_size_pos, spray_size);
    track!(Smudge, set_smudge_size_pos, smudge_size);
    track!(Grab, set_grab_size_pos, grab_size);
    track!(Liquify, set_liquify_size_pos, liquify_size);
    track!(SelectionPen, set_selection_pen_size_pos, selection_pen_size);
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn switching_tools_presents_the_current_diameter_even_before_the_pending_frame() {
    let _guard = TEST_BRIDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("displayed_diameter");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.set_global_eraser_mode(true).unwrap();
    engine.set_smudge_strength_pct(74.0).unwrap();
    engine.set_liquify_strength_pct(55.0).unwrap();
    engine.set_stabilizer_strength(0.31).unwrap();
    let options = engine.state().brush_options.clone();
    assert!(options.global_eraser_mode);
    assert_eq!(options.smudge_strength_pct, 74);
    assert_eq!(options.liquify_strength_pct, 55);
    assert_eq!(options.stabilizer_pct, 31);
    engine.set_pen_size(11.5).unwrap();
    engine.set_eraser_size(26.0).unwrap();
    engine.set_spray_size_pos(45.0).unwrap();
    engine.set_smudge_size_pos(60.0).unwrap();
    engine.set_liquify_size_pos(78.0).unwrap();
    engine.set_selection_pen_size_pos(91.0).unwrap();
    macro_rules! check {
        ($tool:ident, $size:ident, $pos:ident) => {{
            engine.select_tool(CanvasTool::$tool).unwrap();
            let state = engine.state();
            assert_eq!(state.canvas_controls.active_tool, CanvasTool::$tool);
            assert!(state.brush_options == options);
            assert_eq!(state.brush_size_display.size, state.tools.$size);
            assert_eq!(state.brush_size_display.pos, state.tools.$pos);
        }};
    }
    check!(Eraser, eraser_size, eraser_size_pos);
    misarin_bridge_frame_tick(0.0);
    engine.wake();
    assert!(engine.quiet());
    assert_eq!(engine.state().brush_size_display.size, 26.0);
    check!(Spray, spray_size, spray_size_pos);
    check!(Smudge, smudge_size, smudge_size_pos);
    check!(Liquify, liquify_size, liquify_size_pos);
    check!(SelectionPen, selection_pen_size, selection_pen_size_pos);
    check!(PerspectivePen, pen_size, pen_size_pos);
    check!(CurvePen, pen_size, pen_size_pos);
    check!(Pen, pen_size, pen_size_pos);
    assert_eq!(engine.state().brush_size_display.label, "11.5");
    drop(engine);
    let _ = fs::remove_dir_all(dir);
}
