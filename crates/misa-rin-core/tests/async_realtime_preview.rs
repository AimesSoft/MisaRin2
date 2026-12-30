use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use misa_rin_core::{
    MisaRinEngine,
    document::{
        LayerOverflowBuffer, apply_filter_pixels, compute_filter_full_preview,
        filter_fast_preview_dimensions,
    },
    mem_images, native_bridge,
};
use misa_rin_protocol::misarin::{
    BakeAtmosphere, BakeGroundMaterial, BakePreset, BakeQuality, BakeResolution, CanvasCommands,
    CubeMaterialFace, CubeMaterialMode, CubeOverlayKind, DialogKind, Engine, FilterKind,
    FilterSessionState, SystemCommands, WorkspaceCommands,
};

static ASYNC_PREVIEW_LOCK: Mutex<()> = Mutex::new(());

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-async-preview-{tag}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn wait_filter_idle(engine: &mut MisaRinEngine, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        engine.wake();
        if !engine.state().filter_session.is_preview_pending {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    engine.wake();
    !engine.state().filter_session.is_preview_pending
}

fn fill_test_pattern(pixels: &mut [u32], w: usize, h: usize) {
    for y in 0..h {
        for x in 0..w {
            if x >= w / 8 && x < (w * 7) / 8 && y >= h / 8 && y < (h * 7) / 8 {
                let r = ((x * 255) / w.max(1)) as u32;
                let g = ((y * 255) / h.max(1)) as u32;
                let b = (((x + y) * 127) / (w + h).max(1)) as u32;
                let a = if (x + y) % 5 == 0 { 160u32 } else { 255u32 };
                pixels[y * w + x] = (a << 24) | (r << 16) | (g << 8) | b;
            } else {
                pixels[y * w + x] = 0;
            }
        }
    }
}

#[test]
fn async_filter_latest_wins_two_stage_non_modal_and_pixel_rev() {
    let _guard = ASYNC_PREVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("latest_wins");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    let (w, h) = (960usize, 720usize);
    engine
        .new_canvas_with_options("异步滤镜大画布".into(), w as i64, h as i64, 0x0000_0000)
        .unwrap();

    let orig_pixels = {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        fill_test_pattern(doc.layers[idx].pixels_mut(), w, h);
        doc.mark_changed(true);
        (*doc.layers[idx].pixels).clone()
    };
    engine.wake();

    // 1. Non-modal floating filter session: begin_filter MUST keep active_dialog == DialogKind::None.
    engine.begin_filter(FilterKind::GaussianBlur).unwrap();
    assert!(engine.state().filter_session.active);
    assert_eq!(
        engine.state().active_dialog,
        DialogKind::None,
        "滤镜会话应为画布非模态悬浮面板，不得设置 DialogKind::Filter"
    );

    // Explicit open_dialog(DialogKind::Filter) remains fault-tolerant.
    engine.open_dialog(DialogKind::Filter).unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::Filter);
    // Re-entering begin_filter resets modal dialog back to None.
    engine.begin_filter(FilterKind::GaussianBlur).unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::None);

    let pix_rev_before = native_bridge::current_pixel_revision();

    // 2. Rapidly fire 20 slider updates; main-thread calls must return immediately (non-blocking)
    //    and worker must settle on the latest parameter (radius = 22.0) at 100% full resolution.
    let drag_t0 = Instant::now();
    for step in 1..=20 {
        let radius = 2.0 + (step as f64);
        engine.set_filter_params(radius, 0.0, 0.0, 0).unwrap();
    }
    let drag_elapsed = drag_t0.elapsed();
    assert!(
        drag_elapsed < Duration::from_secs(2),
        "连续 20 次滤镜滑块更新应零阻塞投递，实际耗时 {:?}",
        drag_elapsed
    );
    assert!(
        engine.state().filter_session.is_preview_pending,
        "刚投递后台重型滤镜时 is_preview_pending 应为 true"
    );
    assert!((engine.state().filter_session.gaussian_blur_radius - 22.0).abs() < 1e-6);

    // Confirm two-stage preview is enabled for 960x720 GaussianBlur.
    assert!(
        filter_fast_preview_dimensions(w as u32, h as u32, &engine.state().filter_session)
            .is_some()
    );

    // Wait for Stage-1 + 80ms settle + Stage-2 full-resolution completion.
    assert!(
        wait_filter_idle(&mut engine, Duration::from_secs(10)),
        "后台两级预览应在超时前完成并令 is_preview_pending 回归 false"
    );
    let pix_rev_after = native_bridge::current_pixel_revision();
    assert!(
        pix_rev_after > pix_rev_before,
        "后台滤镜回写必须推高 native_bridge pixel_rev"
    );

    // 3. Verify settled layer pixels match 100% full-res exact computation for radius = 22.0.
    let expected_session = engine.state().filter_session.clone();
    let expected = apply_filter_pixels(&orig_pixels, w as u32, h as u32, &expected_session);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let layer = doc.selected_layer().unwrap();
        assert_eq!(
            layer.pixels.as_slice(),
            expected.as_slice(),
            "latest-wins 后台两级预览最终结果必须 100% 等于最新参数的全分辨率精算结果"
        );
        assert!(
            doc.filter_backup.as_ref().unwrap().preview_is_full_res,
            "全精度补算完成后 preview_is_full_res 必须为 true"
        );
    }

    // 4. Dragging radius back to 0.0 (identity) restores original pixels immediately without pending.
    engine.set_filter_params(0.0, 0.0, 0.0, 0).unwrap();
    assert!(!engine.state().filter_session.is_preview_pending);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(layer.pixels.as_slice(), orig_pixels.as_slice());
    }

    engine.cancel_filter().unwrap();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn morphology_preview_commit_and_recording_keep_hundredths_of_a_pixel() {
    use misa_rin_protocol::misarin::ActionLabelColor;

    let _guard = ASYNC_PREVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("fine_morphology");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("细线".into(), 256, 256, 0)
        .unwrap();
    let shared = engine.shared_core();
    let center = 128 * 256 + 128;
    {
        let mut core = shared.lock().unwrap();
        let doc = core.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        doc.layers[idx].pixels_mut()[center] = 0xff19_83cb;
        doc.mark_changed(true);
    }
    let pixels = || {
        let core = shared.lock().unwrap();
        core.active_doc().selected_layer().unwrap().pixels.clone()
    };
    let original = pixels();
    engine.create_action_set("微调".into()).unwrap();
    let set_id = engine.state().actions.sets.last().unwrap().id.clone();

    for (kind, edge, alpha, whole_pixel) in [
        (FilterKind::LineNarrow, center, 252, 0),
        (FilterKind::FillExpand, center + 1, 3, 0xff19_83cb),
    ] {
        engine
            .create_action(
                set_id.clone(),
                format!("{kind:?}"),
                String::new(),
                ActionLabelColor::None,
                true,
            )
            .unwrap();
        engine.begin_filter(kind.clone()).unwrap();
        let session = &engine.state().filter_session;
        assert_eq!(session.line_narrow_px, 0.10);
        assert_eq!(session.fill_expand_px, 0.10);
        assert_eq!(filter_fast_preview_dimensions(4096, 3072, session), None);

        engine.set_filter_params(0.01, 0.0, 0.0, 0).unwrap();
        assert!(wait_filter_idle(&mut engine, Duration::from_secs(5)));
        let preview = pixels();
        assert_eq!(preview[edge], (alpha << 24) | 0x19_83cb);
        engine.set_filter_params(0.0, 0.0, 0.0, 0).unwrap();
        assert_eq!(pixels(), original);

        // Simulate a drag then apply before the worker completes.
        engine.set_filter_params(2.75, 0.0, 0.0, 0).unwrap();
        engine.set_filter_params(0.01, 0.0, 0.0, 0).unwrap();
        engine.commit_filter().unwrap();
        engine.stop_action_recording().unwrap();
        assert_eq!(pixels(), preview);
        let set = engine.state().actions.sets.last().unwrap();
        let action = set.actions.last().unwrap();
        assert_eq!(action.steps.len(), 1);
        assert_eq!(action.steps[0].summary, "0.01 px");
        let id = action.id.clone();
        engine.undo().unwrap();
        assert_eq!(pixels(), original);
        engine.play_action(id).unwrap();
        assert_eq!(pixels(), preview);
        engine.undo().unwrap();

        // Playback of pre-subpixel actions uses the old integer slot.
        engine.apply_filter_direct(kind, 0.0, 0.0, 0.0, 1).unwrap();
        assert_eq!(pixels()[edge], whole_pixel);
        engine.undo().unwrap();
        assert_eq!(pixels(), original);
    }
    drop(engine);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn async_filter_mid_drag_commit_is_full_res_exact_and_undo_lossless() {
    let _guard = ASYNC_PREVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("mid_drag_commit");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let (w, h) = (800usize, 640usize);
    engine
        .new_canvas_with_options("中途提交精算测试".into(), w as i64, h as i64, 0x0000_0000)
        .unwrap();

    let overflow_marker = LayerOverflowBuffer {
        origin_x: -12,
        origin_y: -6,
        width: 4,
        height: 4,
        pixels: std::sync::Arc::new(vec![0xFFAA_BBCC; 16]),
    };

    let orig_pixels = {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        fill_test_pattern(doc.layers[idx].pixels_mut(), w, h);
        doc.layers[idx].overflow = Some(overflow_marker.clone());
        doc.mark_changed(true);
        (*doc.layers[idx].pixels).clone()
    };
    engine.wake();

    engine.begin_filter(FilterKind::GaussianBlur).unwrap();
    engine.set_filter_params(18.0, 0.0, 0.0, 0).unwrap();
    let target_session = engine.state().filter_session.clone();
    // Commit IMMEDIATELY without waiting for the background full-res frame!
    engine.commit_filter().unwrap();
    assert!(!engine.state().filter_session.active);

    // Wait briefly to confirm no stale background worker job overwrites the committed layer.
    std::thread::sleep(Duration::from_millis(160));
    engine.wake();

    let expected = apply_filter_pixels(&orig_pixels, w as u32, h as u32, &target_session);
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(
            layer.pixels.as_slice(),
            expected.as_slice(),
            "拖动中途立即提交必须同步精算 100% 全分辨率结果"
        );
        assert!(layer.overflow.is_none());
    }

    // Undo MUST losslessly restore both pixels and overflow!
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(layer.pixels.as_slice(), orig_pixels.as_slice());
        let ov = layer
            .overflow
            .as_ref()
            .expect("提交滤镜后撤销必须完整恢复 overflow 缓冲区");
        assert_eq!(
            (ov.origin_x, ov.origin_y, ov.width, ov.height),
            (-12, -6, 4, 4)
        );
        assert_eq!(ov.pixels[0], 0xFFAA_BBCC);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn async_filter_cancel_undo_and_tab_switch_prevent_stale_writeback() {
    let _guard = ASYNC_PREVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("cancel_race");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let (w, h) = (960usize, 720usize);
    engine
        .new_canvas_with_options("竞态取消测试".into(), w as i64, h as i64, 0x0000_0000)
        .unwrap();

    let orig_pixels = {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        fill_test_pattern(doc.layers[idx].pixels_mut(), w, h);
        doc.mark_changed(true);
        (*doc.layers[idx].pixels).clone()
    };
    engine.wake();

    // Case 1: Cancel mid-flight during heavy blur.
    engine.begin_filter(FilterKind::GaussianBlur).unwrap();
    engine.set_filter_params(35.0, 0.0, 0.0, 0).unwrap();
    engine.cancel_filter().unwrap();
    assert!(!engine.state().filter_session.active);
    assert!(!engine.state().filter_session.is_preview_pending);

    // Wait longer than Stage-1 + 80ms + Stage-2 so any unguarded writeback would show up.
    std::thread::sleep(Duration::from_millis(260));
    engine.wake();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(
            layer.pixels.as_slice(),
            orig_pixels.as_slice(),
            "cancel_filter 后在途后台任务不得污染已恢复的原图层像素"
        );
    }

    // Case 2: Undo mid-flight during heavy blur.
    engine.begin_filter(FilterKind::GaussianBlur).unwrap();
    engine.set_filter_params(30.0, 0.0, 0.0, 0).unwrap();
    engine.undo().unwrap();
    assert!(!engine.state().filter_session.active);
    assert!(!engine.state().filter_session.is_preview_pending);

    std::thread::sleep(Duration::from_millis(260));
    engine.wake();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        assert_eq!(
            layer.pixels.as_slice(),
            orig_pixels.as_slice(),
            "undo 取消滤镜后在途后台任务不得污染已恢复的原图层像素"
        );
    }

    // Case 3: Switching to a new tab mid-flight invalidates stale job safely.
    engine.begin_filter(FilterKind::GaussianBlur).unwrap();
    engine.set_filter_params(28.0, 0.0, 0.0, 0).unwrap();
    engine
        .new_canvas_with_options("第二个文档".into(), 64, 64, 0xFFFF_0000u32 as i64)
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    engine.wake();
    assert!(!engine.state().filter_session.active);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn per_pixel_filters_bbox_optimization_and_selection_mask_exact_parity() {
    let _guard = ASYNC_PREVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = (256u32, 256u32);
    let mut src = vec![0u32; (w * h) as usize];
    let bbox = Some((40u32, 60u32, 120u32, 140u32));
    for y in 60..140u32 {
        for x in 40..120u32 {
            let r = ((x * 3) & 0xff) as u32;
            let g = ((y * 2) & 0xff) as u32;
            let b = (((x ^ y) * 5) & 0xff) as u32;
            let a = if (x + y) % 3 == 0 { 96u32 } else { 240u32 };
            src[(y * w + x) as usize] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }

    let mut mask = vec![0u8; (w * h) as usize];
    for y in 80..120u32 {
        for x in 60..100u32 {
            mask[(y * w + x) as usize] = 255;
        }
    }

    let make_base = |kind: FilterKind| FilterSessionState {
        active: true,
        kind,
        edge_softening_level: 2,
        line_narrow_px: 1.0,
        fill_expand_px: 1.0,
        gaussian_blur_radius: 4.0,
        leak_removal_px: 2,
        hue: 65.0,
        saturation: 35.0,
        lightness: -15.0,
        brightness: 28.0,
        contrast: 40.0,
        bw_black: 10.0,
        bw_white: 90.0,
        bw_midtone: 25.0,
        binarize_threshold: 128,
        color_range_current_colors: 16,
        color_range_target_colors: 8,
        is_preview_pending: false,
    };

    for kind in [
        FilterKind::HueSaturation,
        FilterKind::BrightnessContrast,
        FilterKind::BlackWhite,
        FilterKind::Binarize,
        FilterKind::ScanPaperDrawing,
        FilterKind::Invert,
    ] {
        let session = make_base(kind.clone());
        let full_ref = apply_filter_pixels(&src, w, h, &session);

        // 1. content_bbox optimization must match full-image scan bit-for-bit.
        let (bbox_out, _) = compute_filter_full_preview(&src, w, h, &session, bbox, None);
        assert_eq!(
            bbox_out, full_ref,
            "{kind:?} 的 content_bbox 局部并行优化结果必须与全图扫描比特级完全一致"
        );

        // 2. Selection mask fusion must modify ONLY masked pixels and leave outside untouched.
        let (masked_out, _) = compute_filter_full_preview(&src, w, h, &session, bbox, Some(&mask));
        for i in 0..src.len() {
            let expected = if mask[i] != 0 { full_ref[i] } else { src[i] };
            assert_eq!(
                masked_out[i], expected,
                "{kind:?} 选区内外像素约束不匹配 at index {i}"
            );
        }
    }

    // 3. End-to-end engine async filter with selection mask.
    let dir = temp_test_dir("per_pixel_sel");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("选区逐像素滤镜".into(), w as i64, h as i64, 0x0000_0000)
        .unwrap();
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        doc.layers[idx].set_pixels_owned(src.clone());
        doc.set_selection_mask_owned(Some(mask.clone()));
        doc.mark_changed(true);
    }
    engine.wake();

    engine.begin_filter(FilterKind::BrightnessContrast).unwrap();
    engine.set_filter_params(28.0, 40.0, 0.0, 0).unwrap();
    assert!(wait_filter_idle(&mut engine, Duration::from_secs(5)));
    let expected_bc = apply_filter_pixels(&src, w, h, &engine.state().filter_session);
    engine.commit_filter().unwrap();
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        for i in 0..src.len() {
            let expected = if mask[i] != 0 { expected_bc[i] } else { src[i] };
            assert_eq!(layer.pixels[i], expected);
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bedrock_bake_params_and_cube3d_all_params_async_preview() {
    let _guard = ASYNC_PREVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("bedrock_cube3d");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins");
    engine
        .install_plugin_from_path(
            fixtures
                .join("minecraft-bedrock-3d")
                .to_string_lossy()
                .into_owned(),
        )
        .unwrap();
    engine
        .install_plugin_from_path(fixtures.join("cube-3d-text").to_string_lossy().into_owned())
        .unwrap();
    engine
        .new_canvas_with_options("3D异步预览".into(), 64, 64, 0xFF33_88DDu32 as i64)
        .unwrap();

    // 1. Bedrock bake params automatically trigger async bake preview render.
    let has_bedrock_model = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        g.bedrock_host.has_model(g.bedrock_state.model_kind.clone())
    };
    assert!(
        has_bedrock_model,
        "测试环境应能加载内置 Bedrock 模型以验证异步烘焙预览"
    );
    assert!(mem_images::is_blank_placeholder(
        &engine.state().bedrock.bake.last_baked_url
    ));

    let t0 = Instant::now();
    engine
        .set_bedrock_bake_params(
            BakePreset::Normal,
            10.0,
            false,
            true,
            true,
            true,
            false,
            1.1,
            1.05,
            BakeResolution::Custom,
            128,
            128,
        )
        .unwrap();
    engine
        .set_bedrock_bake_params(
            BakePreset::Cinematic,
            17.5,
            false,
            true,
            true,
            false,
            false,
            1.35,
            1.2,
            BakeResolution::Custom,
            128,
            128,
        )
        .unwrap();
    assert!(
        t0.elapsed() < Duration::from_secs(1),
        "set_bedrock_bake_params 应异步投递不阻塞主锁"
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    while mem_images::is_blank_placeholder(&engine.state().bedrock.bake.last_baked_url)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(15));
        engine.wake();
    }
    assert!(
        !mem_images::is_blank_placeholder(&engine.state().bedrock.bake.last_baked_url),
        "修改 Bedrock 烘焙参数后应自动后台渲染并填充 last_baked_url"
    );
    let first_bake_url = engine.state().bedrock.bake.last_baked_url.url.clone();

    // Adjust time_hours again and verify bake preview refreshes to a new PNG URL.
    engine
        .set_bedrock_bake_params(
            BakePreset::Cinematic,
            6.5,
            false,
            false,
            true,
            false,
            false,
            0.9,
            1.1,
            BakeResolution::Custom,
            128,
            128,
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while engine.state().bedrock.bake.last_baked_url.url == first_bake_url
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(15));
        engine.wake();
    }
    assert_ne!(
        engine.state().bedrock.bake.last_baked_url.url,
        first_bake_url,
        "再次修改 Bedrock 烘焙参数后应自动刷新 last_baked_url"
    );

    // 2. Cube 3D Art Text: all parameter updates are non-blocking async via cube3d_worker.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        g.cube3d_state.preview_url = mem_images::blank_placeholder();
        g.bridge_mutated = true;
    }
    engine.wake();
    assert!(mem_images::is_blank_placeholder(
        &engine.state().cube3d.preview_url
    ));

    let font_id = engine.state().cube3d.global_font_id.clone();
    let cube_t0 = Instant::now();
    engine
        .cube3d_set_active_text_font("TEST".into(), font_id)
        .unwrap();
    engine
        .cube3d_set_active_geometry(1.4, 0.5, 0.06, 0.12, 0.4, CubeOverlayKind::Toon)
        .unwrap();
    engine
        .cube3d_set_active_transform(0.5, -0.2, 0.1, 12.0, -18.0, 4.0)
        .unwrap();
    engine
        .cube3d_set_active_face_material(
            CubeMaterialFace::Front,
            CubeMaterialMode::Gradient,
            "#FF8800".into(),
            "#FF3366".into(),
            "#3399FF".into(),
            1.5,
            0.1,
        )
        .unwrap();
    engine.cube3d_set_export_flags(true, false, true).unwrap();
    assert!(
        cube_t0.elapsed() < Duration::from_secs(1),
        "连续 3D 艺术字全参数更新应通过 cube3d_worker 零阻塞异步投递"
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    while mem_images::is_blank_placeholder(&engine.state().cube3d.preview_url)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(15));
        engine.wake();
    }
    assert!(
        !mem_images::is_blank_placeholder(&engine.state().cube3d.preview_url),
        "Cube 3D 后台异步 worker 应完成最新参数预览并更新 preview_url"
    );

    // Committing / inserting to canvas still synchronously renders using the latest state.
    let layers_before = engine.state().layers.len();
    engine.cube3d_insert_to_canvas_layer().unwrap();
    assert_eq!(engine.state().layers.len(), layers_before + 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bedrock_progressive_atmosphere_presets_converge_with_valid_pixels() {
    let _guard = ASYNC_PREVIEW_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("bedrock_atmospheres");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins");
    engine
        .install_plugin_from_path(
            fixtures
                .join("minecraft-bedrock-3d")
                .to_string_lossy()
                .into_owned(),
        )
        .unwrap();
    engine
        .new_canvas_with_options("路径追踪预设".into(), 64, 64, 0xFFE6_8A45u32 as i64)
        .unwrap();

    // 默认预设应为晨曦水镜 DawnWater
    assert_eq!(
        engine.state().bedrock.bake.atmosphere,
        BakeAtmosphere::DawnWater
    );
    assert_eq!(engine.state().bedrock.bake.preset, BakePreset::Cycles);
    assert_eq!(
        engine.state().bedrock.bake.ground_material,
        BakeGroundMaterial::WaterMirror
    );

    // 设为 96x96 + Fast (24 spp) 便于 debug CI 快速完成全渐进收敛
    let mut bake = engine.state().bedrock.bake.clone();
    bake.resolution = BakeResolution::Custom;
    bake.custom_width = 96;
    bake.custom_height = 96;
    bake.quality = BakeQuality::Fast;
    engine.update_bedrock_bake_options(bake).unwrap();

    let wait_converged = |engine: &mut MisaRinEngine| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            engine.wake();
            let b = &engine.state().bedrock.bake;
            if b.progressive_done && b.current_samples >= b.target_samples && b.target_samples >= 24
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    };

    // 1. 日落火烧云 SunsetClouds
    engine
        .apply_bedrock_bake_atmosphere(BakeAtmosphere::SunsetClouds)
        .unwrap();
    assert_eq!(
        engine.state().bedrock.bake.ground_material,
        BakeGroundMaterial::WetReflective
    );
    assert!((engine.state().bedrock.bake.time_hours - 17.55).abs() < 1e-6);
    assert!(
        wait_converged(&mut engine),
        "SunsetClouds 渐进路径追踪应在限定时间内完成收敛"
    );
    let sunset_frame = native_bridge::read_viewport3d_frame("bedrock:bake")
        .expect("SunsetClouds 应发布有效 bedrock:bake 帧");
    assert_eq!((sunset_frame.width, sunset_frame.height), (96, 96));
    let sunset_bright = sunset_frame
        .rgba
        .chunks_exact(4)
        .filter(|px| px[3] > 200 && (px[0] > 10 || px[1] > 10 || px[2] > 10))
        .count();
    assert!(
        sunset_bright > 1000,
        "SunsetClouds 帧应包含大量非黑有效像素，实测 {sunset_bright}"
    );

    // 2. 手办棚拍 StudioFigure（关闭天空时仍由 StudioSoftbox 照亮，不黑屏）
    engine
        .apply_bedrock_bake_atmosphere(BakeAtmosphere::StudioFigure)
        .unwrap();
    assert_eq!(
        engine.state().bedrock.bake.ground_material,
        BakeGroundMaterial::StudioFloor
    );
    assert!(!engine.state().bedrock.bake.show_sky);
    assert!(
        wait_converged(&mut engine),
        "StudioFigure 渐进路径追踪应在限定时间内完成收敛"
    );
    let studio_frame = native_bridge::read_viewport3d_frame("bedrock:bake")
        .expect("StudioFigure 应发布有效 bedrock:bake 帧");
    let studio_bright = studio_frame
        .rgba
        .chunks_exact(4)
        .filter(|px| px[3] > 200 && (px[0] > 15 || px[1] > 15 || px[2] > 15))
        .count();
    assert!(
        studio_bright > 500,
        "StudioFigure 关天空时应由 StudioSoftbox 照亮模型，实测非黑像素 {studio_bright}"
    );

    // 3. 透明精修 TransparentCutout（同时存在完全透明背景与有效主体/阴影像素）
    engine
        .apply_bedrock_bake_atmosphere(BakeAtmosphere::TransparentCutout)
        .unwrap();
    assert!(engine.state().bedrock.bake.transparent_bg);
    assert_eq!(
        engine.state().bedrock.bake.ground_material,
        BakeGroundMaterial::TransparentShadow
    );
    assert!(
        wait_converged(&mut engine),
        "TransparentCutout 渐进路径追踪应在限定时间内完成收敛"
    );
    let cutout_frame = native_bridge::read_viewport3d_frame("bedrock:bake")
        .expect("TransparentCutout 应发布有效 bedrock:bake 帧");
    let transparent_px = cutout_frame
        .rgba
        .chunks_exact(4)
        .filter(|px| px[3] == 0)
        .count();
    let opaque_model_px = cutout_frame
        .rgba
        .chunks_exact(4)
        .filter(|px| px[3] >= 240 && (px[0] > 10 || px[1] > 10 || px[2] > 10))
        .count();
    assert!(
        transparent_px > 1000,
        "TransparentCutout 应包含透明背景像素，实测 {transparent_px}"
    );
    assert!(
        opaque_model_px > 200,
        "TransparentCutout 应包含完整照亮的模型主体像素，实测 {opaque_model_px}"
    );

    let _ = fs::remove_dir_all(&dir);
}
