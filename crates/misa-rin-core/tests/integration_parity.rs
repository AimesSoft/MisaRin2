//! Comprehensive end-to-end integration tests for `misa-rin-protocol` and `misa-rin-core`.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use misa_rin_core::{
    MisaRinEngine,
    core_state::{
        DEVICE_STYLUS, GESTURE_PENCIL_DOUBLE_TAP, GESTURE_PINCH_PAN_ROTATE,
        GESTURE_TWO_FINGER_FLICK_RESET, GESTURE_TWO_FINGER_TAP_UNDO, POINTER_DOWN, POINTER_MOVE,
        POINTER_UP,
    },
    misarin_bridge_canvas_dimensions, misarin_bridge_gesture, misarin_bridge_overlay_json,
    misarin_bridge_pointer_event, misarin_bridge_render_composite_rgba, misarin_bridge_revision,
};
use misa_rin_protocol::misarin::{
    self, BakePreset, BakeResolution, BedrockModelKind, BedrockViewMode, BitmapExportFormat,
    BlendMode, CanvasTool, CanvasCommands, SystemCommands, WorkspaceCommands, CubeExportFormat, Engine, ExportModeKind, FilterKind,
    PerspectiveMode, TextAlign, TextOrientation,
};

/// Serialize tests that exercise the process-global `native_bridge` symbols.
static BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-core-test-{}-{}-{}",
        tag,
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
fn test_startup_loads_all_builtin_assets_and_protocol_descriptor() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("startup");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    {
        let state = engine.state();
        assert!(state.engine_ready);
        assert_eq!(state.brushes.len(), 11, "应加载全部 11 个内置 .mrb 笔刷");
        let builtin_shapes = state.brush_shapes.iter().filter(|s| s.is_builtin).count();
        assert_eq!(builtin_shapes, 4, "应加载全部 4 个内置 SVG 笔尖");
        assert!(
            state.brush_shapes.len() >= 4,
            "笔尖列表应包含 4 个内置笔尖及内置笔刷附带的自定义笔尖"
        );
        assert!(
            !state.plugins.has_installed_plugins,
            "本体启动默认不含预装 3D 插件"
        );
        assert_eq!(state.bedrock.animations.len(), 0);
    }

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

    let state = engine.state();
    assert_eq!(
        state.bedrock.animations.len(),
        42,
        "安装插件后应热重载全部 42 组 Bedrock 姿势与动画"
    );
    // Compare the actual load order and names, including the gold preset.
    let manifest = fixtures.join("cube-3d-text/assets/materials/index.json");
    let indexed: Vec<String> = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
    assert_eq!(indexed.len(), 18);
    assert!(indexed.iter().any(|id| id == "gold"));
    let mut expected = vec!["default".to_string()];
    expected.extend(indexed);
    assert_eq!(state.cube3d.material_presets, expected);
    assert!(
        !state.cube3d.available_fonts.is_empty(),
        "安装插件后应热重载 Cube 3D 字体"
    );
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        assert_eq!(
            guard.bedrock_host.loaded_builtin_model_count(),
            3,
            "安装插件后应热重载 Steve / Alex / Cube 3 个 Bedrock 模型"
        );
    }

    // Verify protocol descriptor validates cleanly.
    let desc = misarin::descriptor();
    assert_eq!(desc.namespace, "misarin");
    assert_eq!(desc.version, 1);
    assert!(desc.commands.len() >= 100, "协议命令数应完整覆盖全部功能");

    // Verify in-memory image service serves layer & navigator thumbnails.
    assert!(bern::files::served(&state.view.navigator_thumbnail_url.url));
    let nav_png = bern::files::read_served(&state.view.navigator_thumbnail_url.url)
        .expect("导航器缩略图应可读");
    assert!(nav_png.starts_with(b"\x89PNG"), "导航器缩略图应为有效 PNG");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_native_bridge_stylus_stroke_composite_undo_redo_and_gestures() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("bridge");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();

    engine
        .new_canvas_with_options("测试画布".into(), 128, 128, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFFFF_0000u32 as i64)
        .unwrap();
    engine.set_pen_size(12.0).unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();

    let mut w = 0u32;
    let mut h = 0u32;
    assert_eq!(misarin_bridge_canvas_dimensions(&mut w, &mut h), 1);
    assert_eq!((w, h), (128, 128));

    let rev_before = misarin_bridge_revision();

    // Simulate stylus down -> move -> up across center.
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_DOWN,
            20.0,
            64.0,
            0.8,
            0.1,
            -0.1,
            DEVICE_STYLUS,
            0,
            10.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            64.0,
            64.0,
            0.9,
            0.1,
            -0.1,
            DEVICE_STYLUS,
            0,
            20.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_MOVE,
            108.0,
            64.0,
            0.7,
            0.1,
            -0.1,
            DEVICE_STYLUS,
            0,
            30.0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_pointer_event(
            POINTER_UP,
            108.0,
            64.0,
            0.0,
            0.0,
            0.0,
            DEVICE_STYLUS,
            0,
            40.0
        ),
        1
    );

    let rev_after = misarin_bridge_revision();
    assert!(rev_after > rev_before);

    // Pull composite RGBA via C ABI bridge and verify red painted pixels exist.
    let mut buf = vec![0u8; (128 * 128 * 4) as usize];
    let mut out_w = 0u32;
    let mut out_h = 0u32;
    let mut out_rev = 0u64;
    let written = misarin_bridge_render_composite_rgba(
        buf.as_mut_ptr(),
        buf.len(),
        &mut out_w,
        &mut out_h,
        &mut out_rev,
    );
    assert_eq!(written as usize, buf.len());
    assert_eq!((out_w, out_h), (128, 128));
    assert_eq!(out_rev, rev_after);

    let red_pixels = buf
        .chunks_exact(4)
        .filter(|px| px[0] > 200 && px[1] < 80 && px[2] < 80 && px[3] > 200)
        .count();
    assert!(
        red_pixels > 50,
        "笔触合成后应存在红色像素，实际={red_pixels}"
    );

    // Wake engine and verify stylus diagnostic log & undo count updated.
    engine.wake();
    assert!(engine.state().can_undo);
    assert!(!engine.state().preferences.stylus_diagnostics_log.is_empty());

    // Two-finger tap undo via native_bridge gesture!
    assert_eq!(
        misarin_bridge_gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1.0, 0.0, 0.0, 0.0),
        1
    );
    engine.wake();
    assert!(engine.state().can_redo);

    let written2 = misarin_bridge_render_composite_rgba(
        buf.as_mut_ptr(),
        buf.len(),
        &mut out_w,
        &mut out_h,
        &mut out_rev,
    );
    assert_eq!(written2 as usize, buf.len());
    let red_after_undo = buf
        .chunks_exact(4)
        .filter(|px| px[0] > 200 && px[1] < 80 && px[2] < 80 && px[3] > 200)
        .count();
    assert_eq!(red_after_undo, 0, "双指撤销后画布应恢复空白");

    // Redo restores the stroke.
    engine.redo().unwrap();
    let _ = misarin_bridge_render_composite_rgba(
        buf.as_mut_ptr(),
        buf.len(),
        &mut out_w,
        &mut out_h,
        &mut out_rev,
    );
    let red_after_redo = buf
        .chunks_exact(4)
        .filter(|px| px[0] > 200 && px[1] < 80 && px[2] < 80 && px[3] > 200)
        .count();
    assert!(red_after_redo > 50, "重做后应恢复红色笔迹");

    // Test pinch zoom/rotate, two-finger flick reset, and Apple Pencil double tap.
    assert_eq!(
        misarin_bridge_gesture(GESTURE_PINCH_PAN_ROTATE, 2.0, 0.5, 15.0, -10.0),
        1
    );
    engine.wake();
    assert!((engine.state().view.zoom - 2.0).abs() < 1e-6);
    assert_eq!(
        misarin_bridge_gesture(GESTURE_TWO_FINGER_FLICK_RESET, 1.0, 0.0, 0.0, 0.0),
        1
    );
    engine.wake();
    assert!((engine.state().view.zoom - 1.0).abs() < 1e-6);

    assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);
    assert_eq!(
        misarin_bridge_gesture(GESTURE_PENCIL_DOUBLE_TAP, 1.0, 0.0, 0.0, 0.0),
        1
    );
    engine.wake();
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Eraser);

    // Overlay JSON check (with selection + 2-point perspective + curve pen + free transform).
    engine.select_all().unwrap();
    engine
        .set_perspective_mode(PerspectiveMode::TwoPoint)
        .unwrap();
    engine.curve_pen_add_point(10.0, 10.0, 1.0).unwrap();
    engine.begin_free_transform().unwrap();

    let need = misarin_bridge_overlay_json(std::ptr::null_mut(), 0);
    assert!(need < 0);
    let mut json_buf = vec![0u8; (-need) as usize];
    let got = misarin_bridge_overlay_json(json_buf.as_mut_ptr(), json_buf.len());
    assert_eq!(got as usize, json_buf.len());
    let overlay_val: serde_json::Value = serde_json::from_slice(&json_buf).unwrap();
    assert!(
        !overlay_val["selection_polygons"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        !overlay_val["perspective"]["lines"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(overlay_val["free_transform"]["active"], true);
    assert_eq!(overlay_val["curve_points"].as_array().unwrap().len(), 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_layers_27_blend_modes_clipping_merge_and_all_filters() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("layers_filters");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("滤镜测试".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // Paint multi-color blocks on layer 2 so every filter & ColorRange has rich input.
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        for y in 8..56 {
            for x in 8..56 {
                let r = ((x * 4) & 0xff) as u32;
                let g_ch = ((y * 4) & 0xff) as u32;
                let b = (((x + y) * 2) & 0xff) as u32;
                doc.layers[idx].pixels_mut()[y * 64 + x] =
                    0xFF00_0000 | (r << 16) | (g_ch << 8) | b;
            }
        }
        doc.mark_changed(true);
    }

    // Exercise all 27 blend modes + clipping mask + merge down.
    let all_modes = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Dissolve,
        BlendMode::Darken,
        BlendMode::ColorBurn,
        BlendMode::LinearBurn,
        BlendMode::DarkerColor,
        BlendMode::Lighten,
        BlendMode::Screen,
        BlendMode::ColorDodge,
        BlendMode::LinearDodge,
        BlendMode::LighterColor,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::HardLight,
        BlendMode::VividLight,
        BlendMode::LinearLight,
        BlendMode::PinLight,
        BlendMode::HardMix,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Subtract,
        BlendMode::Divide,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
    ];
    assert_eq!(all_modes.len(), 27);

    engine.add_layer().unwrap();
    let top_id = engine.state().selected_layer_id.clone();
    engine
        .set_primary_color_argb(0xFF40_80C0u32 as i64)
        .unwrap();
    engine.fill_layer(top_id.clone()).unwrap();
    engine
        .set_layer_clipping_mask(top_id.clone(), true)
        .unwrap();
    engine.set_layer_opacity(top_id.clone(), 0.75).unwrap();
    for mode in all_modes {
        engine.set_layer_blend_mode(top_id.clone(), mode).unwrap();
    }
    let layer_count_before = engine.state().layers.len();
    engine.merge_layer_down(top_id).unwrap();
    assert_eq!(engine.state().layers.len(), layer_count_before - 1);

    // Execute every single one of the 12 layer filters!
    let preview_filters = [
        FilterKind::EdgeSoftening,
        FilterKind::LineNarrow,
        FilterKind::FillExpand,
        FilterKind::GaussianBlur,
        FilterKind::LeakRemoval,
        FilterKind::HueSaturation,
        FilterKind::BrightnessContrast,
        FilterKind::BlackWhite,
        FilterKind::Binarize,
        FilterKind::ScanPaperDrawing,
    ];
    for kind in preview_filters {
        engine.begin_filter(kind.clone()).unwrap();
        let mut session = engine.state().filter_session.clone();
        assert!(session.active);
        session.hue = 30.0;
        session.brightness = 10.0;
        session.gaussian_blur_radius = 2.0;
        engine.update_filter_params(session).unwrap();
        engine.cancel_filter().unwrap();
        assert!(!engine.state().filter_session.active);
    }

    // ColorRange 5-bit quantization: reduce to 4 colors and commit!
    engine.begin_filter(FilterKind::ColorRange).unwrap();
    let mut cr = engine.state().filter_session.clone();
    assert!(cr.color_range_current_colors >= 4);
    cr.color_range_target_colors = 4;
    engine.update_filter_params(cr).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while engine.state().filter_session.is_preview_pending && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        engine.wake();
    }
    assert!(!engine.state().filter_session.is_preview_pending);
    assert!(engine.state().filter_session.color_range_current_colors <= 4);
    engine.commit_filter().unwrap();

    // Immediate Invert filter.
    engine.apply_invert_immediately().unwrap();

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_manga_text_horizontal_vertical_and_rasterize() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("text");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("文本测试".into(), 256, 256, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();

    // Horizontal text with stroke
    let mut draft = engine.state().text_tool.clone();
    draft.text = "Hello 漫画".to_string();
    draft.font_size = 32.0;
    draft.origin_x = 20.0;
    draft.origin_y = 20.0;
    draft.align = TextAlign::Left;
    draft.orientation = TextOrientation::Horizontal;
    draft.stroke_enabled = true;
    draft.stroke_width = 2.0;
    engine.update_text_tool(draft).unwrap();
    engine.create_or_update_text_layer().unwrap();

    let h_layer_id = engine.state().selected_layer_id.clone();
    assert!(
        engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == h_layer_id)
            .unwrap()
            .is_text
    );

    // Re-edit as vertical manga text
    engine.edit_text_layer(h_layer_id.clone()).unwrap();
    let mut v_draft = engine.state().text_tool.clone();
    v_draft.orientation = TextOrientation::Vertical;
    v_draft.text = "竖排测试".to_string();
    engine.update_text_tool(v_draft).unwrap();
    engine.create_or_update_text_layer().unwrap();

    // Verify rendered pixels are non-empty.
    {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let layer = g.active_doc().selected_layer().unwrap();
        let non_empty = layer
            .pixels
            .iter()
            .filter(|&&px| ((px >> 24) & 0xff) > 0)
            .count();
        assert!(non_empty > 20, "文本图层像素应非空，实际={non_empty}");
    }

    // Rasterize text layer.
    engine.rasterize_text_layer(h_layer_id.clone()).unwrap();
    assert!(
        !engine
            .state()
            .layers
            .iter()
            .find(|l| l.id == h_layer_id)
            .unwrap()
            .is_text
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_all_file_formats_rin_sai2_psd_png_webp_svg() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("formats");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("导出测试".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    engine
        .set_primary_color_argb(0xFF22_88EEu32 as i64)
        .unwrap();
    let sel_id = engine.state().selected_layer_id.clone();
    engine.fill_layer(sel_id).unwrap();

    // 1. .rin v9 save + reopen
    let rin_path = dir.join("work.rin");
    engine
        .save_project_as(rin_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(rin_path.is_file());
    let tabs_before = engine.state().tabs.len();
    engine
        .open_file(rin_path.to_string_lossy().into_owned())
        .unwrap();
    assert_eq!(engine.state().tabs.len(), tabs_before + 1);
    assert_eq!(engine.state().canvas_width, 64);

    // 2. .psd export + reopen
    let psd_path = dir.join("work.psd");
    engine
        .export_psd(psd_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(psd_path.is_file());
    engine
        .open_file(psd_path.to_string_lossy().into_owned())
        .unwrap();
    assert_eq!(engine.state().canvas_width, 64);

    // 3. .sai2 export + reopen
    let sai2_path = dir.join("work.sai2");
    engine
        .export_sai2(sai2_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(sai2_path.is_file());
    engine
        .open_file(sai2_path.to_string_lossy().into_owned())
        .unwrap();
    assert_eq!(engine.state().canvas_width, 64);

    // 4. PNG export (with 0–9 edge softening)
    let mut eo = engine.state().export_options.clone();
    eo.mode = ExportModeKind::Bitmap;
    eo.bitmap_format = BitmapExportFormat::Png;
    eo.edge_softening_enabled = true;
    eo.edge_softening_level = 3;
    engine.update_export_options(eo.clone()).unwrap();
    let png_path = dir.join("out.png");
    engine
        .export_artwork(png_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(fs::read(&png_path).unwrap().starts_with(b"\x89PNG"));

    // 5. WebP export
    eo.bitmap_format = BitmapExportFormat::Webp;
    eo.webp_lossless = true;
    engine.update_export_options(eo.clone()).unwrap();
    let webp_path = dir.join("out.webp");
    engine
        .export_artwork(webp_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(fs::read(&webp_path).unwrap().starts_with(b"RIFF"));

    // 6. SVG vectorized export
    eo.mode = ExportModeKind::Vector;
    eo.vector_max_colors = 6;
    eo.vector_simplify_epsilon = 1.5;
    engine.update_export_options(eo).unwrap();
    let svg_path = dir.join("out.svg");
    engine
        .export_artwork(svg_path.to_string_lossy().into_owned())
        .unwrap();
    let svg_text = fs::read_to_string(&svg_path).unwrap();
    assert!(svg_text.contains("<svg"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_bedrock_3d_realtime_cycles_bake_and_cube3d_art_text() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("creative_3d");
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
        .new_canvas_with_options("3D皮肤".into(), 64, 64, 0xFF33_66AAu32 as i64)
        .unwrap();

    // Bedrock 3D real-time rendering (Steve / Alex / Quad view + animation)
    engine.select_bedrock_model(BedrockModelKind::Alex).unwrap();
    engine.set_bedrock_view_mode(BedrockViewMode::Quad).unwrap();
    engine.set_bedrock_camera(35.0, 15.0, 1.2).unwrap();
    let rt_url = engine.state().bedrock.preview_url.url.clone();
    let rt_png = bern::files::read_served(&rt_url).expect("Bedrock 实时预览 PNG 应可读");
    assert!(rt_png.starts_with(b"\x89PNG"));

    // Bedrock Cycles offline bake (custom 128x128 for fast CI test)
    let mut bake = engine.state().bedrock.bake.clone();
    bake.preset = BakePreset::Cycles;
    bake.resolution = BakeResolution::Custom;
    bake.custom_width = 128;
    bake.custom_height = 128;
    bake.time_hours = 16.5;
    bake.show_clouds = true;
    bake.show_sky = true;
    bake.show_ground = true;
    engine.update_bedrock_bake_options(bake).unwrap();

    let bake_png_path = dir.join("bedrock_cycles.png");
    engine
        .export_bedrock_bake_png(bake_png_path.to_string_lossy().into_owned())
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !bake_png_path.is_file() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(15));
        engine.wake();
    }
    assert!(fs::read(&bake_png_path).unwrap().starts_with(b"\x89PNG"));

    // Cube 3D Art Text preview, material preset, canvas insertion, and PNG/OBJ/GLB export
    engine
        .cube3d_apply_material_preset("crystal".into())
        .unwrap();
    engine.cube3d_render_preview().unwrap();
    let cube_url = engine.state().cube3d.preview_url.url.clone();
    let cube_png = bern::files::read_served(&cube_url).expect("Cube 3D 预览 PNG 应可读");
    assert!(cube_png.starts_with(b"\x89PNG"));

    let layers_before = engine.state().layers.len();
    engine.cube3d_insert_to_canvas_layer().unwrap();
    assert_eq!(engine.state().layers.len(), layers_before + 1);

    let obj_path = dir.join("text.obj");
    let glb_path = dir.join("text.glb");
    let png_path = dir.join("text.png");
    let ws_path = dir.join("workspace.json");
    engine
        .cube3d_export_file(
            CubeExportFormat::Obj,
            obj_path.to_string_lossy().into_owned(),
        )
        .unwrap();
    engine
        .cube3d_export_file(
            CubeExportFormat::Glb,
            glb_path.to_string_lossy().into_owned(),
        )
        .unwrap();
    engine
        .cube3d_export_file(
            CubeExportFormat::Png,
            png_path.to_string_lossy().into_owned(),
        )
        .unwrap();
    engine
        .cube3d_export_workspace_json(ws_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(fs::metadata(&obj_path).unwrap().len() > 64);
    assert!(fs::read(&glb_path).unwrap().starts_with(b"glTF"));
    assert!(fs::read(&png_path).unwrap().starts_with(b"\x89PNG"));
    assert!(fs::read_to_string(&ws_path).unwrap().contains("objects"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_scalar_dialog_bindings_roundtrip_for_all_six_panels() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("scalar_bindings");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .new_canvas_with_options("双向参数验证".into(), 64, 64, 0xFFFF_FFFFu32 as i64)
        .unwrap();

    // 1. Filter & ColorRange scalar live params
    {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let idx = doc.selected_layer_index().unwrap();
        for y in 0..64 {
            for x in 0..64 {
                doc.layers[idx].pixels_mut()[y * 64 + x] =
                    0xFF00_0000 | (((x * 4) as u32) << 16) | (((y * 4) as u32) << 8) | 0x40;
            }
        }
        doc.mark_changed(true);
    }
    engine.begin_filter(FilterKind::HueSaturation).unwrap();
    engine.set_filter_params(45.0, 20.0, -10.0, 0).unwrap();
    assert!((engine.state().filter_session.hue - 45.0).abs() < 1e-6);
    assert!((engine.state().filter_session.saturation - 20.0).abs() < 1e-6);
    assert!((engine.state().filter_session.lightness + 10.0).abs() < 1e-6);
    engine.cancel_filter().unwrap();

    engine.begin_filter(FilterKind::ColorRange).unwrap();
    engine.set_filter_params(0.0, 0.0, 0.0, 6).unwrap();
    assert_eq!(engine.state().filter_session.color_range_target_colors, 6);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while engine.state().filter_session.is_preview_pending && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        engine.wake();
    }
    assert!(!engine.state().filter_session.is_preview_pending);
    assert!(engine.state().filter_session.color_range_current_colors <= 6);
    engine.commit_filter().unwrap();

    // 2. BrushEditor 23 attributes -> save to BrushLibrary -> export .mrb
    let first_brush_id = engine.state().selected_brush_id.clone();
    engine.begin_edit_brush(first_brush_id).unwrap();
    engine
        .set_brush_draft_basic(
            "自定义赛璐璐笔".into(),
            misarin::BrushShapeKind::Star,
            "star".into(),
            "Tester".into(),
            "2.0.0".into(),
            0.22,
            0.75,
            0.88,
            0.35,
            5,
        )
        .unwrap();
    engine
        .set_brush_draft_rotation(true, false, 0.65, true)
        .unwrap();
    engine.set_brush_draft_hollow(true, 0.42, true).unwrap();
    engine
        .set_brush_draft_screentone(
            true,
            misarin::BrushShapeKind::Square,
            14.0,
            0.55,
            60.0,
            0.25,
        )
        .unwrap();
    engine.save_brush_draft().unwrap();
    let saved_id = engine.state().selected_brush_id.clone();
    let saved = engine
        .state()
        .brushes
        .iter()
        .find(|b| b.id == saved_id)
        .expect("saved brush should be in BrushLibrary")
        .clone();
    assert_eq!(saved.name, "自定义赛璐璐笔");
    assert_eq!(saved.antialias_level, 5);
    assert!(saved.hollow_enabled && (saved.hollow_ratio - 0.42).abs() < 1e-6);
    assert!(saved.screentone_enabled && (saved.screentone_rotation - 60.0).abs() < 1e-6);
    assert!(saved.random_rotation && !saved.smooth_rotation && saved.snap_to_pixel);
    assert!((saved.rotation_jitter - 0.65).abs() < 1e-6);
    let mrb_path = dir.join("custom_cel.mrb");
    engine
        .export_brush_file(saved_id, mrb_path.to_string_lossy().into_owned())
        .unwrap();
    let mrb_text = fs::read_to_string(&mrb_path).unwrap();
    assert!(mrb_text.contains("MRB-TEXT") && mrb_text.contains("自定义赛璐璐笔"));

    // 3. Manga Text 10+ scalar attributes -> create & update layer
    engine
        .set_text_tool_content(
            "竖排台词验证".into(),
            engine.state().text_tool.font_family.clone(),
        )
        .unwrap();
    engine
        .set_text_tool_style(
            28.0,
            1.4,
            4.0,
            TextAlign::Center,
            TextOrientation::Vertical,
            true,
            true,
            0xFF00_00FFu32 as i64,
            3.0,
        )
        .unwrap();
    engine.create_or_update_text_layer().unwrap();
    assert_eq!(engine.state().text_tool.text, "竖排台词验证");
    assert_eq!(
        engine.state().text_tool.orientation,
        TextOrientation::Vertical
    );
    assert!(engine.state().text_tool.stroke_enabled);

    // 4. Export full scalar params (2x PNG with edge softening + SVG vector)
    engine
        .set_export_params(
            ExportModeKind::Bitmap,
            BitmapExportFormat::Png,
            2.0,
            misarin::ResampleMode::Bilinear,
            false,
            92,
            true,
            4,
            10,
            1.8,
        )
        .unwrap();
    assert_eq!(engine.state().export_options.width, 128);
    assert_eq!(engine.state().export_options.height, 128);
    let scaled_png = dir.join("scaled_2x.png");
    engine
        .export_artwork(scaled_png.to_string_lossy().into_owned())
        .unwrap();
    let decoded = image::load_from_memory(&fs::read(&scaled_png).unwrap()).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (128, 128));

    // 5. Bedrock offline bake scalar params
    engine
        .set_bedrock_bake_params(
            BakePreset::Cinematic,
            18.5,
            true,
            true,
            true,
            false,
            false,
            1.3,
            1.15,
            BakeResolution::Custom,
            128,
            96,
        )
        .unwrap();
    assert_eq!(engine.state().bedrock.bake.preset, BakePreset::Cinematic);
    assert_eq!(engine.state().bedrock.bake.custom_width, 128);
    assert_eq!(engine.state().bedrock.bake.custom_height, 96);
    engine.render_bedrock_bake_preview().unwrap();

    // 6. Cube 3D Art Text active object & 7-face material scalar params
    let font_id = engine.state().cube3d.global_font_id.clone();
    engine
        .cube3d_set_active_text_font("HI".into(), font_id)
        .unwrap();
    engine
        .cube3d_set_active_geometry(1.5, 0.6, 0.08, 0.1, 0.45, misarin::CubeOverlayKind::Toon)
        .unwrap();
    engine
        .cube3d_set_active_transform(1.0, -0.5, 0.25, 10.0, -15.0, 5.0)
        .unwrap();
    engine
        .cube3d_select_material_face(misarin::CubeMaterialFace::Up)
        .unwrap();
    engine
        .cube3d_set_active_face_material(
            misarin::CubeMaterialFace::Up,
            misarin::CubeMaterialMode::Gradient,
            "#FFAA00".into(),
            "#FF0000".into(),
            "#0000FF".into(),
            2.0,
            0.25,
        )
        .unwrap();
    assert_eq!(engine.state().cube3d.active_object.content, "HI");
    assert_eq!(
        engine.state().cube3d.active_object.overlay,
        misarin::CubeOverlayKind::Toon
    );
    assert_eq!(
        engine.state().cube3d.active_face,
        misarin::CubeMaterialFace::Up
    );
    assert_eq!(
        engine.state().cube3d.active_face_slot.gradient_start_hex,
        "#FF0000"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_topbar_protocol_fields_pos_commands_and_precision() {
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("topbar_pos");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. Clean rounding on direct setters (no 12.000068945223807 tails).
    engine.set_pen_size(12.000068945223807).unwrap();
    assert_eq!(engine.state().tools.pen_size, 12.0);
    assert_eq!(engine.state().tools.pen_size_label, "12");
    engine.set_pen_size(12.50001).unwrap();
    assert_eq!(engine.state().tools.pen_size, 12.5);
    assert_eq!(engine.state().tools.pen_size_label, "12.5");

    // Persistence round-trip keeps exact 12.0 without drift.
    engine.set_pen_size(12.0).unwrap();
    drop(engine);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert_eq!(engine.state().tools.pen_size, 12.0);
    assert_eq!(engine.state().tools.pen_size_label, "12");

    // 2. Logarithmic pos commands & step commands across pen / eraser / spray.
    engine
        .set_pen_slider_range(misarin::StrokeSliderRange::Compact)
        .unwrap();
    engine.set_pen_size_pos(0.0).unwrap();
    assert_eq!(engine.state().tools.pen_size, 1.0);
    assert_eq!(engine.state().tools.pen_size_pos, 0.0);
    engine.set_pen_size_pos(100.0).unwrap();
    assert_eq!(engine.state().tools.pen_size, 60.0);
    assert_eq!(engine.state().tools.pen_size_pos, 100.0);
    engine.step_pen_size(-1.5).unwrap();
    assert_eq!(engine.state().tools.pen_size, 58.5);
    assert_eq!(engine.state().tools.pen_size_label, "58.5");

    engine
        .set_eraser_slider_range(misarin::StrokeSliderRange::Medium)
        .unwrap();
    engine.set_eraser_size_pos(50.0).unwrap();
    let mid_eraser = engine.state().tools.eraser_size;
    assert!(
        mid_eraser > 15.0 && mid_eraser < 30.0,
        "log mid of 1..500 should be ~22.5, got {mid_eraser}"
    );
    engine.step_eraser_size(2.0).unwrap();
    assert_eq!(engine.state().tools.eraser_size, mid_eraser + 2.0);

    engine.set_spray_size_pos(100.0).unwrap();
    assert_eq!(engine.state().tools.spray_size, 5000.0);
    assert_eq!(engine.state().tools.spray_size_label, "5000");
    engine.step_spray_size(-10.0).unwrap();
    assert_eq!(engine.state().tools.spray_size, 4990.0);

    // 3. Stabilizer / streamline pct & step commands.
    engine.set_stabilizer_pct(35.0).unwrap();
    assert_eq!(engine.state().tools.stabilizer_pct, 35);
    assert!((engine.state().tools.stabilizer_strength - 0.35).abs() < 1e-12);
    engine.step_stabilizer(5.0).unwrap();
    assert_eq!(engine.state().tools.stabilizer_pct, 40);
    // The toolbar's four-point step leaves individual percentages addressable.
    engine.set_stabilizer_pct(0.0).unwrap();
    for level in 1..=25 {
        engine.step_stabilizer(4.0).unwrap();
        assert_eq!(engine.state().tools.stabilizer_pct, level * 4);
    }
    engine.step_stabilizer(4.0).unwrap();
    assert_eq!(engine.state().tools.stabilizer_pct, 100);
    engine.set_stabilizer_strength(0.534).unwrap();
    assert_eq!(engine.state().tools.stabilizer_pct, 53);
    engine.step_stabilizer(-4.0).unwrap();
    assert_eq!(engine.state().tools.stabilizer_pct, 49);
    engine.set_stabilizer_pct(40.0).unwrap();

    engine.set_streamline_pct(62.0).unwrap();
    assert_eq!(engine.state().tools.streamline_pct, 62);
    engine.step_streamline(-12.0).unwrap();
    assert_eq!(engine.state().tools.streamline_pct, 50);

    // 4. Smudge / Liquify / Bucket / Wand / SelectionPen pos & pct commands.
    engine.set_smudge_size_pos(0.0).unwrap();
    assert_eq!(engine.state().tools.smudge_size, 8.0);
    assert_eq!(engine.state().tools.smudge_size_pos, 0.0);
    engine.set_smudge_strength_pct(74.0).unwrap();
    assert_eq!(engine.state().tools.smudge_strength_pct, 74);
    engine.set_smudge_softness_pct(28.0).unwrap();
    assert_eq!(engine.state().tools.smudge_softness_pct, 28);

    engine.set_liquify_size_pos(100.0).unwrap();
    assert_eq!(engine.state().tools.liquify_size, 500.0);
    assert_eq!(engine.state().tools.liquify_size_pos, 100.0);
    engine.set_liquify_strength_pct(55.0).unwrap();
    assert_eq!(engine.state().tools.liquify_strength_pct, 55);
    engine.set_liquify_softness_pct(81.0).unwrap();
    assert_eq!(engine.state().tools.liquify_softness_pct, 81);
    engine.set_liquify_blend_pct(33.0).unwrap();
    assert_eq!(engine.state().tools.liquify_blend_pct, 33);

    engine.set_wand_tolerance_pos(100.0).unwrap();
    assert_eq!(engine.state().tools.magic_wand_tolerance, 255);
    assert_eq!(engine.state().tools.wand_tolerance_pos, 100.0);

    engine.set_bucket_tolerance_pos(50.0).unwrap();
    assert_eq!(engine.state().tools.bucket_tolerance, 128);
    engine.set_bucket_gap_pos(50.0).unwrap();
    assert_eq!(engine.state().tools.bucket_fill_gap, 32);
    assert_eq!(engine.state().tools.bucket_gap_pos, 50.0);

    engine.set_selection_pen_size_pos(100.0).unwrap();
    assert_eq!(engine.state().tools.selection_pen_size, 500.0);
    assert_eq!(engine.state().tools.selection_pen_size_pos, 100.0);

    // 5. ViewTransformState zoom_pct & rotation_deg_int.
    engine.set_view_zoom(0.27).unwrap();
    assert_eq!(engine.state().view.zoom_pct, 27);
    engine.set_view_rotation(15.6).unwrap();
    assert_eq!(engine.state().view.rotation_deg_int, 16);

    // 6. Verify all 21 new commands are registered in Bern protocol descriptor.
    let desc = misarin::descriptor();
    for expected in [
        "set_pen_size_pos",
        "step_pen_size",
        "set_eraser_size_pos",
        "step_eraser_size",
        "set_spray_size_pos",
        "step_spray_size",
        "set_stabilizer_pct",
        "step_stabilizer",
        "set_streamline_pct",
        "step_streamline",
        "set_wand_tolerance_pos",
        "set_bucket_tolerance_pos",
        "set_bucket_gap_pos",
        "set_smudge_size_pos",
        "set_smudge_strength_pct",
        "set_smudge_softness_pct",
        "set_liquify_size_pos",
        "set_liquify_strength_pct",
        "set_liquify_softness_pct",
        "set_liquify_blend_pct",
        "set_selection_pen_size_pos",
    ] {
        assert!(
            desc.commands.iter().any(|c| c.name == expected),
            "protocol descriptor missing command `{expected}`"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn brush_shortcuts_select_adjacent_sizes_and_retain_bindings() {
    fn matching_bindings(engine: &MisaRinEngine) -> Vec<(&str, &str)> {
        let mut bindings: Vec<_> = engine
            .state()
            .preferences
            .shortcut_entries
            .iter()
            .map(|entry| (entry.id.as_str(), entry.keys.as_str()))
            .collect();
        bindings.sort_unstable();
        bindings
    }

    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("brush_shortcuts");
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.complete_onboarding().unwrap();
        engine.select_tool(CanvasTool::Pen).unwrap();
        engine.set_pen_size(8.5).unwrap();
        engine.step_brush_preset(true).unwrap();
        assert_eq!(engine.state().tools.pen_size, 12.0);
        engine.step_brush_preset(false).unwrap();
        assert_eq!(engine.state().tools.pen_size, 5.0);
        engine.select_tool(CanvasTool::Eraser).unwrap();
        engine.set_eraser_size(60.0).unwrap();
        engine.step_brush_preset(true).unwrap();
        assert_eq!(engine.state().tools.eraser_size, 120.0);
        assert_eq!(engine.state().tools.pen_size, 5.0);
        engine.set_eraser_size(4900.0).unwrap();
        engine.step_brush_preset(true).unwrap();
        engine.step_brush_preset(true).unwrap();
        assert_eq!(engine.state().tools.eraser_size, 5000.0);
        engine.set_eraser_size(1.5).unwrap();
        engine.step_brush_preset(false).unwrap();
        assert_eq!(engine.state().tools.eraser_size, 1.0);
        engine
            .open_dialog(misarin::DialogKind::Preferences)
            .unwrap();
        engine
            .set_preferences_tab(misarin::PreferencesTab::Shortcuts)
            .unwrap();
        engine.set_shortcut_query("]".into()).unwrap();
        let bracket_bindings = [
            ("brush_larger", "]"),
            ("mb_layer_extend_up", "alt+shift+]"),
            ("mb_layer_select_up", "alt+]"),
        ];
        assert_eq!(matching_bindings(&engine), bracket_bindings);
        engine
            .set_shortcut("brush_larger".into(), "b".into())
            .unwrap();
        assert!(!engine.state().preferences.shortcut_conflict.is_empty());
        assert_eq!(engine.state().keymap.brush_larger, "]");
        engine.reassign_shortcut().unwrap();
        assert_eq!(engine.state().keymap.brush_larger, "b");
        assert!(engine.state().keymap.tool_pen.is_empty());
        assert_eq!(matching_bindings(&engine), &bracket_bindings[1..]);
        engine
            .set_shortcut("brush_larger".into(), "Shift+9".into())
            .unwrap();
        engine
            .set_brush_drag(misarin::BrushDragBinding::ShiftAlt)
            .unwrap();
    }
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(engine.state().keymap.brush_larger, "shift+9");
        assert_eq!(
            engine.state().preferences.brush_drag,
            misarin::BrushDragBinding::ShiftAlt
        );
        let path = dir.join("brush-keymap.json").to_string_lossy().into_owned();
        engine.export_shortcuts(path.clone()).unwrap();
        engine.reset_shortcuts().unwrap();
        assert_eq!(engine.state().keymap.brush_larger, "]");
        engine.import_shortcuts(path.clone()).unwrap();
        assert_eq!(engine.state().keymap.brush_larger, "shift+9");
        fs::write(
            &path,
            r#"{"overrides":{"brush_larger":"e"},"drag":"disabled"}"#,
        )
        .unwrap();
        assert!(engine.import_shortcuts(path).is_err());
        assert_eq!(engine.state().keymap.brush_larger, "shift+9");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn brush_shortcuts_drag_captures_until_release_and_cancels_without_painting() {
    use misa_rin_core::core_state::{
        CoreState, DEVICE_MOUSE, MOD_ALT, MOD_CTRL, MOD_META, MOD_SECONDARY, POINTER_CANCEL,
    };
    let _guard = BRIDGE_LOCK.lock().unwrap();
    let dir = temp_test_dir("brush_resize_drag");
    let mut core = CoreState::initialize(Some(dir.clone()));
    core.active_dialog = misarin::DialogKind::None;
    core.active_tool = CanvasTool::Pen;
    core.prefs.pen_stroke_width = 12.0;
    let color = core.prefs.primary_color;
    let revision = core.active_doc().pixel_revision;
    let mods = MOD_ALT
        | if cfg!(target_vendor = "apple") {
            MOD_META
        } else {
            MOD_CTRL
        };
    let pointer = |c: &mut CoreState, kind, x, flags| {
        c.handle_pointer_event(kind, x, 48., 1., 0., 0., DEVICE_MOUSE, flags, 100.)
    };
    pointer(&mut core, POINTER_DOWN, 60., mods);
    pointer(&mut core, POINTER_MOVE, 72., 0);
    assert_eq!(core.prefs.pen_stroke_width, 36.);
    let overlay: serde_json::Value = serde_json::from_str(&core.build_overlay_json()).unwrap();
    assert_eq!(overlay["cursor"]["resizing"], true);
    assert_eq!(overlay["cursor"]["x"], 54.);
    pointer(&mut core, POINTER_UP, 56., 0);
    assert_eq!(core.prefs.pen_stroke_width, 4.);
    pointer(&mut core, POINTER_DOWN, 60., mods);
    pointer(&mut core, POINTER_MOVE, 90., mods);
    pointer(&mut core, POINTER_CANCEL, 0., 0);
    assert_eq!(core.prefs.pen_stroke_width, 4.);
    assert_eq!(core.prefs.primary_color, color);
    assert_eq!(core.active_doc().pixel_revision, revision);
    assert!(core.active_doc().active_stroke.is_none());
    pointer(&mut core, POINTER_DOWN, 60., mods | MOD_SECONDARY);
    let overlay: serde_json::Value = serde_json::from_str(&core.build_overlay_json()).unwrap();
    assert_eq!(overlay["cursor"]["resizing"], false);
    drop(core);
    fs::remove_dir_all(dir).unwrap();
}
