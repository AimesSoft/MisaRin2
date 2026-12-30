use std::path::{Path, PathBuf};

use misa_rin_creative::cube_text::CubeTextMaterialOption;
use misa_rin_protocol::misarin::{
    Cube3dTextState, CubeExportFormat, CubeMaterialFace, CubeMaterialMode, CubeOverlayKind,
};

use super::render::sample_material_rgb;
use super::*;
use crate::core_state::CoreState;

#[test]
fn font_probe_matches_disk_fallback_and_missing_face() {
    let mut entry = SystemFontEntry {
        family: String::new(),
        path: None,
        face_index: 7,
        is_cjk_preferred: false,
    };
    assert!(with_system_entry(&entry, |_, _| ()).is_none());
    // A known file suffices here. The callback tests the byte source and
    // face index independently of any fonts installed on this computer.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    entry.path = Some(path.clone());
    let mut calls = 0;
    let value = with_system_entry(&entry, |bytes, index| {
        calls += 1;
        assert_eq!(bytes, include_bytes!("../../Cargo.toml"));
        index
    });
    assert_eq!(calls, 1);
    assert_eq!(value, Some(7));
    entry.path = Some(path.join("absent.ttc"));
    assert!(with_system_entry(&entry, |_, _| ()).is_none());
}

#[test]
fn cube3d_front_face_not_occluded_by_dark_outline_and_preview_has_checkerboard() {
    let mut core = CoreState::initialize(None);
    // Set pure bright cyan front + pitch black outline with generous outline_width.
    core.cube3d_state.objects[0].front.mode = CubeMaterialMode::Color;
    core.cube3d_state.objects[0].front.color_hex = "#40E0FF".to_string();
    core.cube3d_state.objects[0].outline.mode = CubeMaterialMode::Color;
    core.cube3d_state.objects[0].outline.color_hex = "#101010".to_string();
    core.cube3d_state.objects[0].outline_width = 0.08;
    core.cube3d_state.transparent_bg = true;
    core.cube3d_state.trim_transparent = false;

    // Export RGBA keeps true transparent background and bright un-occluded front face pixels.
    let (ew, eh, export_rgba) = core
        .cube3d_host
        .render_rgba(&core.cube3d_state, 256, 144)
        .expect("export render_rgba");
    assert_eq!((ew, eh), (256, 144));
    assert_eq!(
        export_rgba[3], 0,
        "exported RGBA corner must remain truly transparent"
    );
    let bright_front_pixels = export_rgba
        .chunks_exact(4)
        .filter(|px| px[3] == 255 && px[2] > 160 && px[1] > 120)
        .count();
    assert!(
        bright_front_pixels > 200,
        "front face must remain bright and visible instead of occluded by dark outline (found {bright_front_pixels} bright px)"
    );

    // Preview PNG composites darkroom checkerboard over transparent pixels.
    let preview_png = core
        .cube3d_host
        .render_preview_png(&core.cube3d_state, 256, 144)
        .expect("preview render_preview_png");
    let preview_img = image::load_from_memory(&preview_png)
        .expect("valid preview PNG")
        .to_rgba8();
    assert_eq!(
        preview_img.get_pixel(0, 0).0[3],
        255,
        "preview checkerboard must be opaque"
    );
    assert_ne!(
        preview_img.get_pixel(0, 0).0,
        preview_img.get_pixel(12, 0).0,
        "preview checkerboard tiles must alternate"
    );
}

fn test_cube3d_plugin_assets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins/cube-3d-text/assets")
}

#[test]
fn cube3d_system_font_lazy_conversion_and_cjk_rendering() {
    let assets_dir = crate::core_state::discover_assets_dir();
    let plugin_assets = test_cube3d_plugin_assets_dir();
    let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), true);

    // Startup must NOT eagerly convert any font into cache.
    assert_eq!(
        host.cached_font_count(),
        0,
        "Cube3dHost::load must stay lazy and convert zero fonts at startup"
    );
    let fonts = host.available_fonts();
    assert!(
        fonts.iter().any(|f| f == "Unifont_ASCII_Regular"),
        "bundled Unifont_ASCII_Regular fallback must always be present"
    );
    // Ensure deduplicated and no hidden dot-prefixed macOS private fonts leaked in.
    let unique: HashSet<&String> = fonts.iter().collect();
    assert_eq!(unique.len(), fonts.len(), "font list must be deduplicated");
    assert!(
        fonts.iter().all(|f| !f.starts_with('.')),
        "hidden dot-prefixed system fonts must be filtered out"
    );

    // If the host OS provides a CJK system font, verify auto-selection + lazy conversion + zero tofu.
    if let Some(cjk_font_id) = host.preferred_cjk_font_id().map(str::to_string) {
        assert!(
            cjk_font_id.ends_with(SYSTEM_FONT_SUFFIX),
            "system font entries should carry clear system suffix: {cjk_font_id}"
        );
        assert_eq!(
            host.default_font_id_for_text("中文艺术字"),
            cjk_font_id,
            "CJK text must automatically prefer a verified CJK system font"
        );
        assert!(
            !host.is_font_cached(&cjk_font_id),
            "CJK system font must remain uncached before first render"
        );

        // Simulate user typing Chinese while current font is still the bundled ASCII font.
        let mut obj = default_cube_object("obj_1", "你好艺术字", "Unifont_ASCII_Regular");
        obj.outline_width = 0.02;
        let state = Cube3dTextState {
            active_object: obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: get_face_slot(&obj, &CubeMaterialFace::Front),
            objects: vec![obj],
            selected_object_id: "obj_1".to_string(),
            global_font_id: "Unifont_ASCII_Regular".to_string(),
            available_fonts: fonts.clone(),
            font_items: Vec::new(),
            material_presets: host.material_preset_names(),
            selected_material_preset: "default".to_string(),
            camera_yaw_deg: 16.0,
            camera_pitch_deg: 10.0,
            camera_zoom: 1.0,
            transparent_bg: true,
            ssaa_2x: false,
            trim_transparent: false,
            preview_url: crate::mem_images::blank_placeholder(),
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
        };

        let scene = host
            .build_scene(&state)
            .expect("CJK scene must build via on-demand system font conversion");
        assert!(
            !scene.positions.is_empty() && !scene.indices.is_empty(),
            "CJK 3D mesh must contain extruded geometry"
        );
        assert!(
            !scene.warnings.iter().any(|w| w.contains("方块占位符")),
            "CJK rendering must not produce tofu placeholders, got warnings: {:?}",
            scene.warnings
        );
        assert!(
            host.is_font_cached(&cjk_font_id),
            "selected CJK system font must be cached in memory after lazy conversion"
        );

        // Render again with new Chinese characters to verify incremental cache extension & RGBA raster.
        let mut state2 = state.clone();
        state2.objects[0].content = "你好世界".to_string();
        let scene2 = host
            .build_scene(&state2)
            .expect("incremental CJK extension must succeed");
        assert!(
            !scene2.warnings.iter().any(|w| w.contains("方块占位符")),
            "extended CJK characters must not produce tofu placeholders: {:?}",
            scene2.warnings
        );
        let (w, h, rgba) = host
            .render_rgba(&state2, 160, 96)
            .expect("CJK render_rgba must succeed");
        assert_eq!((w, h), (160, 96));
        assert!(
            rgba.chunks_exact(4).any(|px| px[3] > 0),
            "rendered CJK image must contain visible non-transparent pixels"
        );
    }
}

#[test]
fn cube3d_headless_fallback_to_bundled_ascii_font() {
    let assets_dir = crate::core_state::discover_assets_dir();
    let empty_host = Cube3dHost::load_with_plugin_dir(&assets_dir, None, false);
    assert!(empty_host.available_fonts().is_empty());

    let plugin_assets = test_cube3d_plugin_assets_dir();
    let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);

    assert_eq!(host.system_font_count(), 0);
    assert!(host.preferred_cjk_font_id().is_none());
    assert_eq!(host.default_font_id(), "Unifont_ASCII_Regular");
    assert_eq!(
        host.default_font_id_for_text("无系统字体回退"),
        "Unifont_ASCII_Regular",
        "headless environment without system fonts must gracefully fall back to bundled ASCII font"
    );

    let obj = default_cube_object("obj_1", "MisaRin", "NonExistentSystemFont");
    let state = Cube3dTextState {
        active_object: obj.clone(),
        active_face: CubeMaterialFace::Front,
        active_face_slot: get_face_slot(&obj, &CubeMaterialFace::Front),
        objects: vec![obj],
        selected_object_id: "obj_1".to_string(),
        global_font_id: "NonExistentSystemFont".to_string(),
        available_fonts: host.available_fonts(),
        font_items: Vec::new(),
        material_presets: host.material_preset_names(),
        selected_material_preset: "default".to_string(),
        camera_yaw_deg: 18.0,
        camera_pitch_deg: 12.0,
        camera_zoom: 1.0,
        transparent_bg: true,
        ssaa_2x: false,
        trim_transparent: false,
        preview_url: crate::mem_images::blank_placeholder(),
        viewport_id: "cube3d:preview".to_string(),
        viewport_revision: 0,
        output_width: 1600,
        output_height: 900,
        fov_deg: 35.0,
        export_format: CubeExportFormat::Png,
        suggested_export_name: "cube_3d_text.png".to_string(),
    };

    let (w, h, rgba) = host
        .render_rgba(&state, 160, 96)
        .expect("missing system font must fall back to bundled Unifont_ASCII_Regular");
    assert_eq!((w, h), (160, 96));
    assert!(
        rgba.chunks_exact(4).any(|px| px[3] > 0),
        "fallback ASCII render must produce visible pixels"
    );
}

#[test]
fn cube3d_color_parsing_and_all_18_material_presets_render_non_gray() {
    // 1) 全面颜色格式解析验证
    assert_eq!(parse_color_rgb("#f0a"), Some([255, 0, 170]));
    assert_eq!(parse_color_rgb("#7f4668"), Some([127, 70, 104]));
    assert_eq!(parse_color_rgb("#ff345678"), Some([0x34, 0x56, 0x78]));
    assert_eq!(parse_color_rgb("rgb(248,193,39)"), Some([248, 193, 39]));
    assert_eq!(
        parse_color_rgb("rgba( 59, 132, 136, 0.8 )"),
        Some([59, 132, 136])
    );

    // 2) 遍历全部 19 套内置材质预设，验证非灰块渲染与 mode: "image" 纹理采样
    let assets_dir = crate::core_state::discover_assets_dir();
    let plugin_assets = test_cube3d_plugin_assets_dir();
    let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);
    let presets = host.material_preset_names();
    assert_eq!(
        presets.len(),
        19,
        "应完整加载 19 套内置材质预设（default + 18 套 JSON 含 gold），实际: {:?}",
        presets
    );

    let image_presets = [
        "cherry",
        "deepdark",
        "crystal",
        "grass",
        "snow",
        "winter",
        "atmosphere",
        "cracked",
        "gold",
    ];
    for name in &presets {
        let bundle = host
            .get_material_preset(name)
            .cloned()
            .expect("material preset must exist");
        let mut obj = default_cube_object("obj_1", "AB", "Unifont_ASCII_Regular");
        obj.outline_width = 0.0;
        bundle.apply_to_object(&mut obj);

        let state = Cube3dTextState {
            active_object: obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: get_face_slot(&obj, &CubeMaterialFace::Front),
            objects: vec![obj],
            selected_object_id: "obj_1".to_string(),
            global_font_id: "Unifont_ASCII_Regular".to_string(),
            available_fonts: host.available_fonts(),
            font_items: Vec::new(),
            material_presets: presets.clone(),
            selected_material_preset: name.clone(),
            camera_yaw_deg: 10.0,
            camera_pitch_deg: 8.0,
            camera_zoom: 1.2,
            transparent_bg: true,
            ssaa_2x: false,
            trim_transparent: false,
            preview_url: crate::mem_images::blank_placeholder(),
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
        };

        let (w, h, rgba) = host
            .render_rgba_sized(&state, 128, 96, false)
            .unwrap_or_else(|e| panic!("preset `{name}` render failed: {e}"));
        assert_eq!((w, h), (128, 96));

        let opaque_pixels: Vec<[u8; 3]> = rgba
            .chunks_exact(4)
            .filter(|px| px[3] == 255)
            .map(|px| [px[0], px[1], px[2]])
            .collect();
        assert!(
            opaque_pixels.len() > 200,
            "preset `{name}` should render visible pixels, got {}",
            opaque_pixels.len()
        );

        // 非 default / cracked 的所有彩色或纹理预设，必须存在明显的彩色通道差（不再退化为灰白 [230,230,230]）
        if name != "default" && name != "cracked" {
            let colored = opaque_pixels
                .iter()
                .filter(|p| {
                    let max_c = p[0].max(p[1]).max(p[2]);
                    let min_c = p[0].min(p[1]).min(p[2]);
                    max_c.saturating_sub(min_c) >= 12
                })
                .count();
            assert!(
                colored > 80,
                "preset `{name}` should render colorful/textured pixels rather than gray fallback (colored={colored})"
            );
        }
        if image_presets.contains(&name.as_str()) {
            assert!(
                host.resolve_material_texture(&bundle.front.image).is_some(),
                "image preset `{name}` front texture data URI must decode and cache cleanly"
            );
            // 纹理贴图表面应具有多色像素变化（若退化为纯色/灰块，front 面仅会有极少单一色阶）
            let unique_colors: HashSet<[u8; 3]> = opaque_pixels.iter().copied().collect();
            assert!(
                unique_colors.len() >= 5,
                "image preset `{name}` should sample textured pixels with variation, got {} unique colors",
                unique_colors.len()
            );
        }
    }
}

#[test]
fn cube3d_multi_object_independent_overlays_and_sized_export() {
    let assets_dir = crate::core_state::discover_assets_dir();
    let plugin_assets = test_cube3d_plugin_assets_dir();
    let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);

    let mut left_obj = default_cube_object("obj_left", "A", "Unifont_ASCII_Regular");
    left_obj.x = -1.2;
    left_obj.outline_width = 0.0;
    left_obj.front.mode = CubeMaterialMode::Color;
    left_obj.front.color_hex = "#4080C0".to_string();
    left_obj.overlay = CubeOverlayKind::None;

    let mut right_obj = default_cube_object("obj_right", "A", "Unifont_ASCII_Regular");
    right_obj.x = 1.2;
    right_obj.outline_width = 0.0;
    right_obj.front.mode = CubeMaterialMode::Color;
    right_obj.front.color_hex = "#4080C0".to_string();
    right_obj.overlay = CubeOverlayKind::Gloss;

    let mut state_select_left = Cube3dTextState {
        active_object: left_obj.clone(),
        active_face: CubeMaterialFace::Front,
        active_face_slot: get_face_slot(&left_obj, &CubeMaterialFace::Front),
        objects: vec![left_obj.clone(), right_obj.clone()],
        selected_object_id: "obj_left".to_string(),
        global_font_id: "Unifont_ASCII_Regular".to_string(),
        available_fonts: host.available_fonts(),
        font_items: Vec::new(),
        material_presets: host.material_preset_names(),
        selected_material_preset: "default".to_string(),
        camera_yaw_deg: 0.0,
        camera_pitch_deg: 0.0,
        camera_zoom: 1.0,
        transparent_bg: true,
        ssaa_2x: false,
        trim_transparent: false,
        preview_url: crate::mem_images::blank_placeholder(),
        viewport_id: "cube3d:preview".to_string(),
        viewport_revision: 0,
        output_width: 1600,
        output_height: 900,
        fov_deg: 35.0,
        export_format: CubeExportFormat::Png,
        suggested_export_name: "cube_3d_text.png".to_string(),
    };

    let (w1, h1, rgba_sel_left) = host
        .render_rgba_sized(&state_select_left, 240, 120, false)
        .expect("render with left selected");

    state_select_left.selected_object_id = "obj_right".to_string();
    let (w2, h2, rgba_sel_right) = host
        .render_rgba_sized(&state_select_left, 240, 120, false)
        .expect("render with right selected");

    assert_eq!((w1, h1), (240, 120));
    assert_eq!((w2, h2), (240, 120));
    #[cfg(not(target_family = "wasm"))]
    if misa_rin_creative::gpu_viewport::device(2).is_some() {
        use super::render::PREVIEW_DRAWS;
        let mut large = state_select_left.clone();
        large.transparent_bg = false;
        large.camera_yaw_deg = 15.;
        large.camera_pitch_deg = 12.;
        for fov in [0., 35.] {
            large.fov_deg = fov;
            large.ssaa_2x = fov > 0.;
            let before = PREVIEW_DRAWS.get();
            let (_, _, cpu) = host.render_rgba(&large, 513, 251).unwrap();
            assert_eq!(before, PREVIEW_DRAWS.get());
            let (_, _, preview) = host.render_preview_rgba(&large, 513, 251).unwrap();
            assert_eq!(before + 1, PREVIEW_DRAWS.get());
            let delta = cpu
                .chunks_exact(4)
                .zip(preview.chunks_exact(4))
                .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 2))
                .count();
            assert!(
                delta < 500,
                "{delta} pixels diverge in preview at {fov} degrees"
            );
        }
    }
    // 切换选中对象绝对不能影响各自独立 overlay 的渲染结果
    assert_eq!(
        rgba_sel_left, rgba_sel_right,
        "switching selected_object_id must not cause overlay bleeding across objects"
    );

    // 左半屏 (None) 与右半屏 (Gloss) 平均亮度应有明显差异（Gloss 更亮）
    let half_avg_luma = |x_range: std::ops::Range<usize>| -> f64 {
        let mut sum = 0u64;
        let mut cnt = 0u64;
        for y in 0..120 {
            for x in x_range.clone() {
                let off = (y * 240 + x) * 4;
                if rgba_sel_left[off + 3] == 255 {
                    sum += rgba_sel_left[off] as u64
                        + rgba_sel_left[off + 1] as u64
                        + rgba_sel_left[off + 2] as u64;
                    cnt += 1;
                }
            }
        }
        assert!(cnt > 50);
        sum as f64 / cnt as f64
    };
    let left_luma = half_avg_luma(0..120);
    let right_luma = half_avg_luma(120..240);
    assert!(
        right_luma > left_luma + 15.0,
        "Gloss object (right={right_luma:.1}) should be visibly brighter than None object (left={left_luma:.1})"
    );

    // 自定义分辨率 PNG 导出与零拷贝预览 RGBA 验证
    let sized_png = host
        .export_png_sized(&state_select_left, 320, 180)
        .expect("export_png_sized should succeed");
    let img = image::load_from_memory(&sized_png).unwrap();
    assert_eq!((img.width(), img.height()), (320, 180));

    let (pw, ph, preview_rgba) = host
        .render_preview_rgba(&state_select_left, 200, 100)
        .expect("render_preview_rgba should succeed");
    assert_eq!((pw, ph), (200, 100));
    assert_eq!(preview_rgba[3], 255, "preview RGBA composites checkerboard");
}

#[test]
fn cube3d_pattern_repeat_scale_gradient_orientation_and_gold_multiface_parity() {
    let assets_dir = crate::core_state::discover_assets_dir();
    let plugin_assets = test_cube3d_plugin_assets_dir();
    let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);

    // 1) Gradient orientation matches Three.js CanvasTexture (top v=1 = start, bottom v=0 = end)
    //    and clamps at edges instead of wrapping v=1 back to 0.
    let grad_opt = CubeTextMaterialOption {
        mode: "gradient".to_string(),
        color: "#ffffff".to_string(),
        color_gradual_start: "#ff0000".to_string(),
        color_gradual_end: "#0000ff".to_string(),
        repeat: 1.0,
        offset: 0.0,
        image: String::new(),
        repeat_x: 1.0,
        repeat_y: 1.0,
        offset_x: 0.0,
        offset_y: 0.0,
    };
    assert_eq!(
        sample_material_rgb(Some(&grad_opt), None, 0.5, 1.0),
        [255, 0, 0]
    );
    assert_eq!(
        sample_material_rgb(Some(&grad_opt), None, 0.5, 0.0),
        [0, 0, 255]
    );
    assert_eq!(
        sample_material_rgb(Some(&grad_opt), None, 0.5, 1.5),
        [255, 0, 0]
    );
    assert_eq!(
        sample_material_rgb(Some(&grad_opt), None, 0.5, -0.5),
        [0, 0, 255]
    );

    // 2) Texture boundary sampling: v=0 maps to bottom row (y=1), not top row (y=0).
    let tex_2x2 = DecodedTexture {
        width: 2,
        height: 2,
        // row 0 (top): red, green; row 1 (bottom): blue, yellow
        rgba: vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    };
    let tex_opt = CubeTextMaterialOption {
        mode: "image".to_string(),
        repeat: 1.0,
        repeat_x: 1.0,
        repeat_y: 1.0,
        offset: 0.0,
        offset_x: 0.0,
        offset_y: 0.0,
        ..Default::default()
    };
    assert_eq!(
        sample_material_rgb(Some(&tex_opt), Some(&tex_2x2), 0.1, 0.0),
        [0, 0, 255],
        "v=0 must sample bottom row rather than wrapping to top row"
    );
    assert_eq!(
        sample_material_rgb(Some(&tex_opt), Some(&tex_2x2), 0.1, 0.99),
        [255, 0, 0],
        "v near 1 must sample top row"
    );

    // 3) Per-object aspect-ratio repeatScale keeps pixel patterns 1:1 on wide text.
    let cherry = host
        .get_material_preset("cherry")
        .cloned()
        .expect("cherry preset");
    let mut wide_obj = default_cube_object("obj_wide", "MISARIN", "Unifont_ASCII_Regular");
    wide_obj.outline_width = 0.0;
    cherry.apply_to_object(&mut wide_obj);
    assert_eq!(wide_obj.front.repeat, 1.0);
    assert_eq!(wide_obj.front.repeat_y, 2.0);
    assert_eq!(wide_obj.overlay, CubeOverlayKind::None);

    let wide_state = Cube3dTextState {
        active_object: wide_obj.clone(),
        active_face: CubeMaterialFace::Front,
        active_face_slot: get_face_slot(&wide_obj, &CubeMaterialFace::Front),
        objects: vec![wide_obj],
        selected_object_id: "obj_wide".to_string(),
        global_font_id: "Unifont_ASCII_Regular".to_string(),
        available_fonts: host.available_fonts(),
        font_items: Vec::new(),
        material_presets: host.material_preset_names(),
        selected_material_preset: "cherry".to_string(),
        camera_yaw_deg: 0.0,
        camera_pitch_deg: 0.0,
        camera_zoom: 1.0,
        transparent_bg: true,
        ssaa_2x: false,
        trim_transparent: false,
        preview_url: crate::mem_images::blank_placeholder(),
        viewport_id: "cube3d:preview".to_string(),
        viewport_revision: 0,
        output_width: 1600,
        output_height: 900,
        fov_deg: 35.0,
        export_format: CubeExportFormat::Png,
        suggested_export_name: "cube_3d_text.png".to_string(),
    };
    let scene = host
        .build_scene(&wide_state)
        .expect("build wide cherry scene");
    let width = (scene.bounds_max[0] - scene.bounds_min[0]).abs();
    let height = (scene.bounds_max[1] - scene.bounds_min[1]).abs();
    let expected_rx = 1.0 * (width / height);
    let front_mat = scene
        .materials
        .iter()
        .find(|m| m.slot == "front")
        .expect("front material");
    assert!(
        (front_mat.option.repeat_x - expected_rx).abs() < 0.05 && front_mat.option.repeat_x > 3.0,
        "front repeat_x should scale by W/H (~{expected_rx:.2}), got {}",
        front_mat.option.repeat_x
    );
    assert!(
        (front_mat.option.repeat_y - 2.0).abs() < 1e-4,
        "cherry front repeat_y must remain 2.0, got {}",
        front_mat.option.repeat_y
    );

    // 4) Gold preset shares one 16x16 image across all 6 faces with distinct repeat/offset.
    let gold = host
        .get_material_preset("gold")
        .cloned()
        .expect("gold preset");
    let mut gold_obj = default_cube_object("obj_gold", "GOLD", "Unifont_ASCII_Regular");
    gold.apply_to_object(&mut gold_obj);
    assert!((gold_obj.front.repeat - 1.445).abs() < 1e-6);
    assert!((gold_obj.front.repeat_y - 1.62).abs() < 1e-6);
    assert!((gold_obj.up.repeat - 0.005).abs() < 1e-6);
    assert!((gold_obj.up.repeat_y - 0.1).abs() < 1e-6);
    assert!((gold_obj.left.repeat - 0.005).abs() < 1e-6);
    assert!((gold_obj.left.offset - 4.74).abs() < 1e-6);
    assert!((gold_obj.down.repeat - 0.1).abs() < 1e-6);
    assert!((gold_obj.down.repeat_y - 0.1).abs() < 1e-6);

    // 5) Unlit default (`CubeOverlayKind::None`) must render exact flat front color without washout.
    let mut flat_obj = default_cube_object("obj_flat", "H", "Unifont_ASCII_Regular");
    flat_obj.outline_width = 0.0;
    flat_obj.front.mode = CubeMaterialMode::Color;
    flat_obj.front.color_hex = "#306090".to_string();
    let flat_state = Cube3dTextState {
        active_object: flat_obj.clone(),
        active_face: CubeMaterialFace::Front,
        active_face_slot: get_face_slot(&flat_obj, &CubeMaterialFace::Front),
        objects: vec![flat_obj],
        selected_object_id: "obj_flat".to_string(),
        global_font_id: "Unifont_ASCII_Regular".to_string(),
        available_fonts: host.available_fonts(),
        font_items: Vec::new(),
        material_presets: host.material_preset_names(),
        selected_material_preset: "default".to_string(),
        camera_yaw_deg: 0.0,
        camera_pitch_deg: 0.0,
        camera_zoom: 1.0,
        transparent_bg: true,
        ssaa_2x: false,
        trim_transparent: false,
        preview_url: crate::mem_images::blank_placeholder(),
        viewport_id: "cube3d:preview".to_string(),
        viewport_revision: 0,
        output_width: 1600,
        output_height: 900,
        fov_deg: 35.0,
        export_format: CubeExportFormat::Png,
        suggested_export_name: "cube_3d_text.png".to_string(),
    };
    let (_, _, flat_rgba) = host
        .render_rgba_sized(&flat_state, 160, 120, false)
        .expect("render flat unlit");
    let exact_matches = flat_rgba
        .chunks_exact(4)
        .filter(|px| px[3] == 255 && px[0] == 0x30 && px[1] == 0x60 && px[2] == 0x90)
        .count();
    assert!(
        exact_matches > 200,
        "CubeOverlayKind::None must preserve exact unlit RGB (#306090), got {exact_matches} exact px"
    );
}
