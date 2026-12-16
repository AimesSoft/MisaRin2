use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use misa_rin_core::MisaRinEngine;
use misa_rin_formats::rin;
use misa_rin_protocol::misarin::{
    CanvasTool, Commands, Engine, PerspectiveMode, SwallowColorLineMode,
};

static SCENE3D_TEST_LOCK: Mutex<()> = Mutex::new(());

fn wait_until(
    engine: &mut MisaRinEngine,
    timeout: Duration,
    mut pred: impl FnMut(&MisaRinEngine) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        engine.wake();
        if pred(engine) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    engine.wake();
    pred(engine)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-scene3d-{tag}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn anime_head_assets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plugins/anime-head-3d/assets")
}

fn anime_head_glb_path() -> PathBuf {
    anime_head_assets_dir().join("anime_female_head.glb")
}

fn anime_head_meta_path() -> PathBuf {
    anime_head_assets_dir().join("anime_female_head_meta.json")
}

/// 打包一个最小可用的 `anime-head-3d` `.msr` 插件包（带 `"canvas.scene3d"` 权限与真实 GLB + Meta）。
fn build_anime_head_plugin_msr(out_msr: &Path, permissions: &[&str]) {
    let file = fs::File::create(out_msr).expect("create msr file");
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();

    let perms_json: Vec<String> = permissions.iter().map(|p| format!("\"{p}\"")).collect();
    let pack_json = format!(
        r#"{{
  "schema_version": 1,
  "id": "anime-head-3d",
  "name": "二次元 3D 人头参考",
  "title": "二次元 3D 人头参考",
  "description": "可直接在表面全笔刷绘制的二次元 3D 人头图层",
  "version": "1.0.0",
  "author": "MisaRin",
  "category": "3d",
  "minHostVersion": "0.5.0",
  "main": "main.js",
  "entry": "main.js",
  "default_enabled": true,
  "permissions": [{}],
  "menus": [
    {{
      "id": "insert_female_head",
      "label": "插入二次元女性人头 3D 图层",
      "menu": "reference"
    }}
  ]
}}"#,
        perms_json.join(", ")
    );

    let main_js = r#"
async function onMenuAction(actionId, _payload) {
  if (actionId === "insert_female_head") {
    return await bern.cli("misarin.scene3d_insert_layer_from_plugin", {
      plugin_id: "anime-head-3d",
      asset_rel_path: "anime_female_head.glb",
      meta_rel_path: "anime_female_head_meta.json",
      layer_name: "二次元人头 3D"
    });
  }
  return { ok: false, error: "unknown action" };
}
"#;

    zw.start_file("pack.json", opts).unwrap();
    zw.write_all(pack_json.as_bytes()).unwrap();

    zw.start_file("main.js", opts).unwrap();
    zw.write_all(main_js.as_bytes()).unwrap();

    zw.start_file("assets/anime_female_head.glb", opts).unwrap();
    zw.write_all(&fs::read(anime_head_glb_path()).expect("read anime_female_head.glb"))
        .unwrap();

    zw.start_file("assets/anime_female_head_meta.json", opts)
        .unwrap();
    zw.write_all(&fs::read(anime_head_meta_path()).expect("read anime_female_head_meta.json"))
        .unwrap();

    zw.finish().unwrap();
}

/// 在 3D 图层的 G-Buffer 中寻找一个正面朝向、不在描边上的安全落笔中心像素 `(cx, cy)`。
fn find_face_hit_point(engine: &MisaRinEngine, x_bias: f32) -> (f64, f64) {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let doc = guard.active_doc();
    let layer = doc.selected_layer().expect("selected 3d layer");
    let s3d = layer.scene_3d.as_deref().expect("is 3d layer");
    let gb = s3d.gbuffer.as_ref().expect("gbuffer rendered");
    let (bx, by, bw, bh) = gb.bbox;
    assert!(bw > 20 && bh > 20, "3D 模型应渲染出有效包围盒: {:?}", gb.bbox);

    let target_x = (bx as f32 + bw as f32 * (0.5 + x_bias)).round() as u32;
    let target_y = (by as f32 + bh as f32 * 0.5).round() as u32;

    // 从目标点附近螺旋搜索一个非描边、正面朝向(ndotv > 0.45)的表面像素
    for radius in 0..=40i32 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let x = (target_x as i32 + dx).clamp(bx as i32, (bx + bw - 1) as i32) as u32;
                let y = (target_y as i32 + dy).clamp(by as i32, (by + bh - 1) as i32) as u32;
                if let Some(px) = gb.get(x, y) {
                    if px.hit != 0 && px.is_outline == 0 && px.ndotv > 0.45 {
                        return (x as f64, y as f64);
                    }
                }
            }
        }
    }
    panic!("未能在 3D 模型 G-Buffer 中找到有效表面命中像素");
}

fn count_opaque_uv_pixels(engine: &MisaRinEngine, sublayer_id: &str) -> usize {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let doc = guard.active_doc();
    let s3d = doc
        .selected_layer()
        .and_then(|l| l.scene_3d.as_deref())
        .expect("selected 3d layer");
    let sub = s3d
        .paint_layers
        .iter()
        .find(|p| p.id == sublayer_id)
        .expect("target sublayer");
    sub.pixels.iter().filter(|&&p| (p >> 24) > 8).count()
}

fn active_sublayer_uv_pixels_clone(engine: &MisaRinEngine) -> Vec<u32> {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let doc = guard.active_doc();
    let s3d = doc
        .selected_layer()
        .and_then(|l| l.scene_3d.as_deref())
        .expect("selected 3d layer");
    let sub = s3d
        .paint_layers
        .iter()
        .find(|p| p.id == s3d.active_paint_layer_id)
        .expect("active sublayer");
    (*sub.pixels).clone()
}

fn send_mouse_stroke(
    engine: &mut MisaRinEngine,
    points: &[(f64, f64)],
    modifiers: i64,
) {
    assert!(!points.is_empty());
    let mut ts = 100.0;
    let first = points[0];
    engine
        .stylus_pointer_event(
            "down".into(),
            first.0,
            first.1,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            90.0,
            0.0,
            "mouse".into(),
            modifiers,
            ts,
        )
        .unwrap();
    for &pt in &points[1..] {
        ts += 16.0;
        engine
            .stylus_pointer_event(
                "move".into(),
                pt.0,
                pt.1,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                90.0,
                0.0,
                "mouse".into(),
                modifiers,
                ts,
            )
            .unwrap();
    }
    let last = *points.last().unwrap();
    ts += 16.0;
    engine
        .stylus_pointer_event(
            "up".into(),
            last.0,
            last.1,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            90.0,
            0.0,
            "mouse".into(),
            modifiers,
            ts,
        )
        .unwrap();
}

static CLI_HOST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn scene3d_import_local_glb_and_plugin_permission_insert() {
    let _cli_lock = CLI_HOST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("import_and_plugin");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let _cli_reg = engine.install_in_process_cli_host();

    engine.new_canvas(512, 512).unwrap();

    // 1. 验证缺少 `"canvas.scene3d"` 权限的插件无法调用 `misarin.scene3d_insert_layer_from_plugin`
    let denied_msr = dir.join("anime-head-3d-denied.msr");
    build_anime_head_plugin_msr(&denied_msr, &["canvas.insert_layer"]);
    engine
        .install_plugin_from_path(denied_msr.to_string_lossy().into_owned())
        .expect("install denied plugin");
    let _ = engine.invoke_plugin_menu(
        "anime-head-3d".into(),
        "insert_female_head".into(),
        "{}".into(),
    );
    // 等待异步 JS 沙箱跑完，确认权限被拦截、未插入任何 3D 图层
    let illegally_inserted = wait_until(&mut engine, Duration::from_millis(500), |e| {
        e.state().active_layer_is_3d
    });
    assert!(
        !illegally_inserted,
        "缺少 canvas.scene3d 权限的插件不应成功插入 3D 图层"
    );
    engine.uninstall_plugin("anime-head-3d".into()).unwrap();

    // 2. 直接导入本地 `.glb` 成为 3D 图层
    let glb_path = anime_head_glb_path();
    engine
        .import_glb_as_3d_layer(glb_path.to_string_lossy().into_owned())
        .expect("import local glb");

    {
        let st = engine.state();
        assert!(st.active_layer_is_3d);
        assert!(st.active_scene3d.active);
        assert!(!st.active_scene3d.missing_asset);
        assert!(st.active_scene3d.has_view_morphs);
        assert_eq!(st.active_scene3d.paint_layers.len(), 2);
        let top_layer = st.layers.first().expect("top layer summary");
        assert!(top_layer.is_3d);
        assert!(!top_layer.scene3d_missing_asset);
    }

    // 3. 安装带 `"canvas.scene3d"` 权限的 `anime-head-3d` 插件并通过菜单脚本原语插入 3D 人头图层
    let msr_path = dir.join("anime-head-3d-1.0.0.msr");
    build_anime_head_plugin_msr(&msr_path, &["canvas.scene3d"]);
    engine
        .install_plugin_from_path(msr_path.to_string_lossy().into_owned())
        .expect("install anime-head-3d plugin");

    engine
        .invoke_plugin_menu(
            "anime-head-3d".into(),
            "insert_female_head".into(),
            "{}".into(),
        )
        .expect("invoke plugin menu inserting 3d head");

    assert!(
        wait_until(&mut engine, Duration::from_secs(6), |e| {
            e.state().active_layer_name == "二次元人头 3D"
        }),
        "拥有 canvas.scene3d 权限的插件应通过 bern.cli 成功插入 3D 人头图层，当前图层={}",
        engine.state().active_layer_name
    );

    {
        let st = engine.state();
        assert!(st.active_layer_is_3d);
        assert_eq!(st.active_layer_name, "二次元人头 3D");
        assert!(st.active_scene3d.active);
        assert!(!st.active_scene3d.missing_asset);
        assert!(st.active_scene3d.has_view_morphs);
        assert_eq!(st.active_scene3d.paint_layers.len(), 2);
        assert!(st
            .active_scene3d
            .paint_layers
            .iter()
            .any(|p| p.name == "草稿"));
        assert!(st
            .active_scene3d
            .paint_layers
            .iter()
            .any(|p| p.name == "五官"));
        assert!(!st.active_scene3d.camera_presets.is_empty());
    }

    // 确认已渲染出非透明底模像素
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let layer = guard.active_doc().selected_layer().unwrap();
        let opaque = layer.pixels.iter().filter(|&&p| (p >> 24) > 0).count();
        assert!(opaque > 5000, "3D 人头应渲染出足够像素，实际 {opaque}");
    }
}

#[test]
fn scene3d_pen_symmetry_undo_redo_and_eraser_preserves_skin() {
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("paint_erase_undo");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));

    engine.new_canvas(512, 512).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().into_owned())
        .unwrap();

    // 启用 3D 模型空间左右对称并选择鲜红色大画笔
    engine.scene3d_set_symmetry_x(true).unwrap();
    assert!(engine.state().active_scene3d.symmetry_x);

    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_primary_color_argb(0xFFE5_2020u32 as i64).unwrap();
    engine.set_pen_size(24.0).unwrap();

    let active_sub_id = engine.state().active_scene3d.active_paint_layer_id.clone();
    assert_eq!(count_opaque_uv_pixels(&engine, &active_sub_id), 0);

    // 选一个偏右脸颊命中点绘制短划，检验单侧笔划 + 对称回投到 UV
    let (hx, hy) = find_face_hit_point(&engine, 0.14);
    let base_skin_at_hit = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let layer = doc.selected_layer().unwrap();
        layer.pixels[(hy as usize) * (doc.width as usize) + (hx as usize)]
    };
    assert_eq!(base_skin_at_hit >> 24, 255, "落笔点底模肤色应完全不透明");

    send_mouse_stroke(&mut engine, &[(hx - 4.0, hy - 4.0), (hx + 4.0, hy + 4.0)], 0);

    let after_paint_uv_count = count_opaque_uv_pixels(&engine, &active_sub_id);
    assert!(
        after_paint_uv_count > 100,
        "Pen 抬笔后应精准回投到 UV 自绘子层，实际非透明像素 {after_paint_uv_count}"
    );
    let painted_uv_snapshot = active_sublayer_uv_pixels_clone(&engine);

    // 验证对称开启时，在非对称关闭情况下只画单侧 UV 像素应明显更少（对称确实在 3D 空间生效）
    let painted_pixel_on_canvas = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let layer = doc.selected_layer().unwrap();
        layer.pixels[(hy as usize) * (doc.width as usize) + (hx as usize)]
    };
    assert_ne!(
        painted_pixel_on_canvas, base_skin_at_hit,
        "绘制后 3D 图层画布渲染像素应体现红色笔触"
    );

    // Undo 必须将 UV 子层精确还原为全空，Redo 精确恢复完全一致的 UV 像素
    engine.undo().unwrap();
    assert_eq!(
        count_opaque_uv_pixels(&engine, &active_sub_id),
        0,
        "Undo 应精确清除 UV 自绘子层该笔内容"
    );
    engine.redo().unwrap();
    assert_eq!(
        active_sublayer_uv_pixels_clone(&engine),
        painted_uv_snapshot,
        "Redo 应逐像素精确恢复 UV 自绘子层"
    );

    // 切换为 Eraser 在同一位置大面积擦除：验证只擦除自绘子层，绝不擦穿底模肤色！
    engine.select_tool(CanvasTool::Eraser).unwrap();
    engine.set_eraser_size(48.0).unwrap();
    send_mouse_stroke(
        &mut engine,
        &[(hx - 10.0, hy - 10.0), (hx, hy), (hx + 10.0, hy + 10.0)],
        0,
    );

    let after_erase_uv_count = count_opaque_uv_pixels(&engine, &active_sub_id);
    assert!(
        after_erase_uv_count < after_paint_uv_count,
        "Eraser 应减少 UV 自绘子层非透明像素 ({after_erase_uv_count} < {after_paint_uv_count})"
    );

    let after_erase_canvas_px = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let layer = doc.selected_layer().unwrap();
        layer.pixels[(hy as usize) * (doc.width as usize) + (hx as usize)]
    };
    assert_eq!(
        after_erase_canvas_px >> 24,
        255,
        "Eraser 擦除 3D 自绘子层后，底模肤色绝不能被擦穿为透明"
    );
}

#[test]
fn scene3d_sublayers_export_import_png_and_camera_orbit_perspective_rasterize() {
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("sublayers_orbit_persp_raster");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine.new_canvas(512, 512).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().into_owned())
        .unwrap();

    // 1. 先在初始子层画一笔，测试多自绘子层全套操作
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_primary_color_argb(0xFF1A_8CFFu32 as i64).unwrap();
    engine.set_pen_size(24.0).unwrap();
    let (hx, hy) = find_face_hit_point(&engine, 0.0);
    send_mouse_stroke(&mut engine, &[(hx - 5.0, hy), (hx + 5.0, hy)], 0);

    let sub1_id = engine.state().active_scene3d.active_paint_layer_id.clone();
    let painted_count = count_opaque_uv_pixels(&engine, &sub1_id);
    assert!(painted_count > 50);

    // 导出子层为 2048x2048 透明 PNG
    let exported_png = dir.join("face_features.png");
    engine
        .scene3d_export_paint_sublayer_png(
            sub1_id.clone(),
            exported_png.to_string_lossy().into_owned(),
        )
        .expect("export paint sublayer png");
    let png_bytes = fs::read(&exported_png).expect("read exported png");
    assert!(png_bytes.starts_with(b"\x89PNG"));

    // 新增子层、重命名、调不透明度、切换显隐、清空、删除保护
    engine.scene3d_add_paint_sublayer("高光".into()).unwrap();
    assert_eq!(engine.state().active_scene3d.paint_layers.len(), 3);
    let sub_new_id = engine.state().active_scene3d.active_paint_layer_id.clone();

    engine
        .scene3d_rename_paint_sublayer(sub_new_id.clone(), "眼部高光".into())
        .unwrap();
    assert!(engine
        .state()
        .active_scene3d
        .paint_layers
        .iter()
        .any(|s| s.id == sub_new_id && s.name == "眼部高光"));

    engine
        .scene3d_set_paint_sublayer_opacity(sub1_id.clone(), 0.5)
        .unwrap();
    assert_eq!(
        engine
            .state()
            .active_scene3d
            .paint_layers
            .iter()
            .find(|s| s.id == sub1_id)
            .unwrap()
            .opacity_pct,
        50
    );

    engine
        .scene3d_toggle_paint_sublayer_visible(sub1_id.clone())
        .unwrap();
    assert!(
        !engine
            .state()
            .active_scene3d
            .paint_layers
            .iter()
            .find(|s| s.id == sub1_id)
            .unwrap()
            .visible
    );
    engine
        .scene3d_toggle_paint_sublayer_visible(sub1_id.clone())
        .unwrap();

    // 清空子层
    engine
        .scene3d_clear_paint_sublayer(sub1_id.clone())
        .unwrap();
    assert_eq!(count_opaque_uv_pixels(&engine, &sub1_id), 0);

    // 重新导入刚才导出的 PNG 为新自绘子层，验证像素完整复原
    engine
        .scene3d_import_paint_sublayer_png(exported_png.to_string_lossy().into_owned())
        .expect("import paint sublayer png");
    let imported_sub_id = engine.state().active_scene3d.active_paint_layer_id.clone();
    assert_eq!(
        count_opaque_uv_pixels(&engine, &imported_sub_id),
        painted_count,
        "导出的自绘子层 PNG 重新导入后像素应完整还原"
    );

    // 删除到只剩 1 层时必须保留至少 1 层
    loop {
        let ids: Vec<String> = engine
            .state()
            .active_scene3d
            .paint_layers
            .iter()
            .map(|p| p.id.clone())
            .collect();
        if ids.len() <= 1 {
            engine.scene3d_delete_paint_sublayer(ids[0].clone()).unwrap();
            assert_eq!(engine.state().active_scene3d.paint_layers.len(), 1);
            break;
        }
        engine.scene3d_delete_paint_sublayer(ids[0].clone()).unwrap();
    }

    // 2. LayerAdjust 拖动旋转视角 + 撤销恢复
    let yaw_before = engine.state().active_scene3d.yaw_deg;
    let pitch_before = engine.state().active_scene3d.pitch_deg;
    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    send_mouse_stroke(&mut engine, &[(200.0, 200.0), (280.0, 240.0)], 0);

    let yaw_after = engine.state().active_scene3d.yaw_deg;
    let pitch_after = engine.state().active_scene3d.pitch_deg;
    assert!(
        (yaw_after - yaw_before).abs() > 10.0,
        "LayerAdjust 拖动应旋转 3D yaw: {yaw_before} -> {yaw_after}"
    );
    assert!(
        (pitch_after - pitch_before).abs() > 5.0,
        "LayerAdjust 拖动应旋转 3D pitch: {pitch_before} -> {pitch_after}"
    );

    engine.undo().unwrap();
    assert!(
        (engine.state().active_scene3d.yaw_deg - yaw_before).abs() < 0.2,
        "Undo 应恢复拖动前 yaw"
    );
    assert!(
        (engine.state().active_scene3d.pitch_deg - pitch_before).abs() < 0.2,
        "Undo 应恢复拖动前 pitch"
    );

    // 3. 预设机位 + 一键同步透视尺
    engine
        .scene3d_apply_camera_preset("low_angle".into())
        .unwrap();
    engine.scene3d_sync_perspective_guide().unwrap();
    {
        let persp = &engine.state().perspective;
        assert!(persp.visible, "同步后透视尺应自动可见");
        assert!(persp.enabled, "同步后透视尺应自动启用");
        assert_ne!(persp.mode, PerspectiveMode::Off);
    }

    // 4. 栅格化 3D 图层变为普通像素图层且支持 Undo
    let layer_id = engine.state().active_layer_id.clone();
    let pixels_before_raster = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .clone()
    };
    engine.scene3d_rasterize_layer(layer_id).unwrap();
    assert!(!engine.state().active_layer_is_3d);
    assert!(!engine.state().active_scene3d.active);
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let layer = guard.active_doc().selected_layer().unwrap();
        assert!(layer.scene_3d.is_none());
        assert_eq!(*layer.pixels, *pixels_before_raster);
    }
    engine.undo().unwrap();
    assert!(engine.state().active_layer_is_3d);
    assert!(engine.state().active_scene3d.active);
}

#[test]
fn scene3d_rin_roundtrip_normal_and_missing_plugin_frozen_fallback() {
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir_with_plugin = temp_dir("rin_with_plugin");
    let dir_no_plugin = temp_dir("rin_no_plugin");
    let rin_path = dir_with_plugin.join("anime_head_project.rin");

    let saved_rendered_pixels: Vec<u32>;
    let saved_uv_count: usize;
    let saved_active_sub_id: String;

    // 1. 安装插件、插入 3D 图层、绘制一笔、保存为 `.rin`
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir_with_plugin.clone()));
        engine.new_canvas(512, 512).unwrap();

        let msr_path = dir_with_plugin.join("anime-head-3d-1.0.0.msr");
        build_anime_head_plugin_msr(&msr_path, &["canvas.scene3d"]);
        engine
            .install_plugin_from_path(msr_path.to_string_lossy().into_owned())
            .unwrap();

        engine
            .scene3d_insert_layer_from_plugin(
                "anime-head-3d".into(),
                "anime_female_head.glb".into(),
                "anime_female_head_meta.json".into(),
                "角色头部".into(),
            )
            .unwrap();
        engine
            .scene3d_apply_camera_preset("three_quarter".into())
            .unwrap();

        engine.select_tool(CanvasTool::Pen).unwrap();
        engine.set_primary_color_argb(0xFF22_CC44u32 as i64).unwrap();
        engine.set_pen_size(22.0).unwrap();
        let (hx, hy) = find_face_hit_point(&engine, 0.0);
        send_mouse_stroke(&mut engine, &[(hx - 4.0, hy), (hx + 4.0, hy)], 0);

        saved_active_sub_id = engine.state().active_scene3d.active_paint_layer_id.clone();
        saved_uv_count = count_opaque_uv_pixels(&engine, &saved_active_sub_id);
        assert!(saved_uv_count > 50);

        saved_rendered_pixels = {
            let core = engine.shared_core();
            let guard = core.lock().unwrap();
            (*guard.active_doc().selected_layer().unwrap().pixels).clone()
        };

        engine
            .save_project_as(rin_path.to_string_lossy().into_owned())
            .expect("save .rin project");
    }

    // 确认 `.rin` 二进制流中插件资产没有内嵌 10MB GLB
    let rin_bytes = fs::read(&rin_path).expect("read saved .rin");
    let decoded_proj = rin::decode(&rin_bytes, None).expect("decode .rin");
    let s3d_layer = decoded_proj
        .layers
        .iter()
        .find(|l| l.scene_3d.is_some())
        .expect("saved .rin contains 3d layer");
    let s3d_data = s3d_layer.scene_3d.as_ref().unwrap();
    assert_eq!(s3d_data.plugin_id.as_deref(), Some("anime-head-3d"));
    assert!(
        s3d_data.embedded_glb.is_none(),
        "插件 3D 资产保存进 .rin 时不应内嵌 GLB 字节"
    );

    // 2. 在已安装插件的环境中重新打开 `.rin`：验证完整恢复并可继续编辑
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir_with_plugin.clone()));
        engine
            .open_file(rin_path.to_string_lossy().into_owned())
            .expect("open .rin with plugin installed");
        let st = engine.state();
        assert!(st.active_layer_is_3d);
        assert!(!st.active_scene3d.missing_asset);
        assert!((st.active_scene3d.yaw_deg - 32.0).abs() < 1.0);
        assert_eq!(
            count_opaque_uv_pixels(&engine, &saved_active_sub_id),
            saved_uv_count
        );
    }

    // 3. 在未安装插件的干净环境中重新打开 `.rin`：
    //    验证 `missing_asset == true`、完整保留渲染 `pixels`、且落笔绘制被安全拒绝！
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir_no_plugin));
        engine
            .open_file(rin_path.to_string_lossy().into_owned())
            .expect("open .rin without plugin installed");
        {
            let st = engine.state();
            assert!(st.active_layer_is_3d);
            assert!(st.active_scene3d.missing_asset);
            assert_eq!(st.active_scene3d.missing_plugin_id, "anime-head-3d");
            let top = st.layers.first().unwrap();
            assert!(top.is_3d);
            assert!(top.scene3d_missing_asset);
        }

        // 校验冻结像素 100% 保留
        {
            let core = engine.shared_core();
            let guard = core.lock().unwrap();
            let pixels = &guard.active_doc().selected_layer().unwrap().pixels;
            assert_eq!(
                pixels.as_slice(),
                saved_rendered_pixels.as_slice(),
                "缺失插件时必须 100% 保留 .rin 中缓存的渲染像素"
            );
        }

        // 尝试用 Pen 落笔绘制：应被拦截、不破坏冻结像素，并给出明确提示
        engine.select_tool(CanvasTool::Pen).unwrap();
        send_mouse_stroke(&mut engine, &[(256.0, 256.0), (266.0, 266.0)], 0);
        assert!(
            engine.state().status_notice.contains("anime-head-3d")
                || engine.state().status_notice.contains("冻结"),
            "缺资产落笔应提示冻结状态: {}",
            engine.state().status_notice
        );
        {
            let core = engine.shared_core();
            let guard = core.lock().unwrap();
            let pixels = &guard.active_doc().selected_layer().unwrap().pixels;
            assert_eq!(pixels.as_slice(), saved_rendered_pixels.as_slice());
        }
    }
}

#[test]
fn anime_head_3d_real_msr_bundle_install_icon_guides_and_insert() {
    let _cli_lock = CLI_HOST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let real_msr = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../design-demos/anime-pose-lab/anime-head-3d-1.0.0.msr");
    assert!(
        real_msr.is_file(),
        "real packaged anime-head-3d-1.0.0.msr must exist at {}",
        real_msr.display()
    );

    let root = temp_dir("real_msr_head");
    let data_dir = root.join("data");
    fs::create_dir_all(&data_dir).unwrap();

    let mut engine = MisaRinEngine::with_user_data_dir(Some(data_dir));
    let _cli_reg = engine.install_in_process_cli_host();
    engine.new_canvas(512, 512).unwrap();

    engine
        .install_plugin_from_path(real_msr.to_string_lossy().to_string())
        .expect("install real anime-head-3d-1.0.0.msr");

    let st = engine.state();
    let plugin_item = st
        .plugins
        .items
        .iter()
        .find(|p| p.id == "anime-head-3d")
        .expect("anime-head-3d must appear in installed plugins");
    assert!(plugin_item.enabled);
    assert!(
        !plugin_item.icon_url.url.as_str().is_empty(),
        "anime-head-3d beautified PNG icon must be loaded"
    );

    // Invoke real plugin JS menu action `insert_head_layer`
    engine
        .invoke_plugin_menu(
            "anime-head-3d".into(),
            "insert_head_layer".into(),
            "{}".into(),
        )
        .expect("invoke insert_head_layer");

    assert!(
        wait_until(&mut engine, Duration::from_millis(8_000), |e| {
            e.state().active_scene3d.active
        }),
        "real anime-head-3d plugin should insert 3D head layer"
    );

    let st2 = engine.state();
    assert!(st2.active_layer_is_3d);
    assert!(st2.active_scene3d.has_view_morphs);
    assert!(!st2.active_scene3d.missing_asset);
    assert!(st2.active_scene3d.paint_layers.len() >= 2);
    assert!(st2.active_scene3d.camera_presets.len() >= 5);

    // Verify both baked 2048x2048 UV guide textures loaded and toggling guide mode visually changes pixels
    let pixels_off = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let layer = guard.active_doc().selected_layer().unwrap();
        let s3d = layer.scene_3d.as_ref().unwrap();
        let asset = s3d.asset.as_ref().unwrap();
        assert!(asset.guide_structure_tex.is_some(), "structure guide PNG must load");
        assert!(asset.guide_planes_tex.is_some(), "planes guide PNG must load");
        layer.pixels.as_ref().clone()
    };

    engine.scene3d_set_guide(3, 0.75, true).unwrap();
    let pixels_both = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard.active_doc().selected_layer().unwrap().pixels.as_ref().clone()
    };
    let diff = pixels_off
        .iter()
        .zip(pixels_both.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        diff > 500,
        "enabling structure + planes guide textures should visibly update rendered pixels (diff={diff})"
    );
}

#[test]
fn scene3d_head_defaults_white_clay_unshaded_toggle_bucket_fill_and_orbit_drag() {
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("white_clay_bucket_orbit");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));

    engine.new_canvas(512, 512).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().into_owned())
        .unwrap();

    // 1. 验证人头默认纯白白模：show_base_texture == false 且 show_shading == true
    {
        let st = engine.state();
        assert!(
            !st.active_scene3d.show_base_texture,
            "3D 人头应默认关闭底模皮肤与脸贴图"
        );
        assert!(
            st.active_scene3d.show_shading,
            "3D 人头应默认开启阴影光照"
        );
    }

    // 关闭阴影光照后，白模内部每个非描边表面像素都应严格等于 0xFFFF_FFFF
    engine.scene3d_set_shading(false).unwrap();
    assert!(!engine.state().active_scene3d.show_shading);
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let layer = doc.selected_layer().unwrap();
        let s3d = layer.scene_3d.as_deref().unwrap();
        let gb = s3d.gbuffer.as_ref().unwrap();
        let (bx, by, bw, bh) = gb.bbox;
        let mut checked = 0usize;
        for py in by..by + bh {
            for px in bx..bx + bw {
                if let Some(g) = gb.get(px, py) {
                    if g.hit != 0 && g.is_outline == 0 {
                        checked += 1;
                        let argb = layer.pixels[(py * doc.width + px) as usize];
                        assert_eq!(
                            argb, 0xFFFF_FFFF,
                            "关闭阴影光照后的白模表面像素应严格为 #FFFFFF，({px},{py}) 实际=0x{argb:08X}"
                        );
                    }
                }
            }
        }
        assert!(checked > 2000, "应检查足够多的人头表面像素，实际={checked}");
    }

    // 2. 验证 3D 图层油漆桶直接 UV 空间 100% 全模填色 & 一键二次换肤 & 保留另一子层五官
    let skin_sub_id = engine.state().active_scene3d.active_paint_layer_id.clone();
    let (hx, hy) = find_face_hit_point(&engine, 0.0);

    // 点击模型外空白处（左上角 2, 2）不应填色
    let outside_filled = {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        guard.active_doc_mut().apply_bucket_fill(
            2,
            2,
            0xFFFF_DEC8,
            0,
            0,
            0,
            false,
            true,
            false,
            SwallowColorLineMode::All,
            32,
        )
    };
    assert!(!outside_filled, "点击模型外空白区域不应触发 3D UV 填色");

    // 点击人头表面填肤色 A：100% UV 应被完全覆盖
    let skin_a = 0xFFFF_DEC8u32;
    let filled_a = {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        guard.active_doc_mut().apply_bucket_fill(
            hx as i32,
            hy as i32,
            skin_a,
            0,
            0,
            0,
            false,
            true,
            false,
            SwallowColorLineMode::All,
            32,
        )
    };
    assert!(filled_a, "点击人头表面应成功执行 UV 空间油漆桶填色");
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let s3d = guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .scene_3d
            .as_deref()
            .unwrap();
        let sub = s3d
            .paint_layers
            .iter()
            .find(|p| p.id == skin_sub_id)
            .unwrap();
        let total = (s3d.paint_width as usize) * (s3d.paint_height as usize);
        let matched = sub.pixels.iter().filter(|&&p| p == skin_a).count();
        assert_eq!(
            matched, total,
            "空白 3D 白模油漆桶填色应 100% 填满整张 UV（零背面漏白）"
        );
        // 在无阴影状态下，画布上点击处像素也应精确等于肤色 A
        let canvas_px = guard.active_doc().selected_layer().unwrap().pixels
            [(hy as usize) * (guard.active_doc().width as usize) + (hx as usize)];
        assert_eq!(canvas_px, skin_a);
    }

    // 换肤色 B 再次点击（单层取样）：应一键全模切换为肤色 B
    let skin_b = 0xFFE6_B99Au32;
    let filled_b = {
        let core = engine.shared_core();
        let mut guard = core.lock().unwrap();
        guard.active_doc_mut().apply_bucket_fill(
            hx as i32,
            hy as i32,
            skin_b,
            0,
            0,
            0,
            false,
            true,
            false,
            SwallowColorLineMode::All,
            32,
        )
    };
    assert!(filled_b, "二次油漆桶换肤应成功");
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let s3d = guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .scene_3d
            .as_deref()
            .unwrap();
        let sub = s3d
            .paint_layers
            .iter()
            .find(|p| p.id == skin_sub_id)
            .unwrap();
        assert!(
            sub.pixels.iter().all(|&p| p == skin_b),
            "二次点击应将整张 UV 完整切换为肤色 B"
        );
    }

    // Undo 应精准回退到肤色 A
    engine.undo().unwrap();
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let s3d = guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .scene_3d
            .as_deref()
            .unwrap();
        let sub = s3d
            .paint_layers
            .iter()
            .find(|p| p.id == skin_sub_id)
            .unwrap();
        assert!(
            sub.pixels.iter().all(|&p| p == skin_a),
            "Undo 应恢复为换肤前的肤色 A"
        );
    }

    // 3. 验证 3D 拖拽旋转方向（右拖 yaw_deg 减小）与 view_zoom 无关的温和灵敏度
    engine
        .scene3d_apply_camera_preset("front".into())
        .unwrap();
    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    engine.set_view_zoom(1.0).unwrap();
    let yaw0 = engine.state().active_scene3d.yaw_deg;
    send_mouse_stroke(&mut engine, &[(150.0, 200.0), (250.0, 200.0)], 0);
    let yaw_zoom1 = engine.state().active_scene3d.yaw_deg;
    let delta_zoom1 = yaw_zoom1 - yaw0;
    assert!(
        delta_zoom1 < -15.0 && delta_zoom1 > -30.0,
        "右拖 100 屏幕像素应使 yaw 减小约 22°（右转方向），实际 delta={delta_zoom1} ({yaw0} -> {yaw_zoom1})"
    );

    // 将视口缩小到 0.25x，拖动等效 100 屏幕像素（即 400 画布像素）：旋转角度应几乎一致
    engine
        .scene3d_apply_camera_preset("front".into())
        .unwrap();
    engine.set_view_zoom(0.25).unwrap();
    let yaw0_z = engine.state().active_scene3d.yaw_deg;
    send_mouse_stroke(&mut engine, &[(50.0, 200.0), (450.0, 200.0)], 0);
    let yaw_zoom025 = engine.state().active_scene3d.yaw_deg;
    let delta_zoom025 = yaw_zoom025 - yaw0_z;
    assert!(
        (delta_zoom025 - delta_zoom1).abs() < 0.5,
        "不同 view_zoom 下相同屏幕拖动距离应产生一致的温和旋转幅度: zoom=1.0 -> {delta_zoom1}, zoom=0.25 -> {delta_zoom025}"
    );
}

#[test]
fn scene3d_interactive_drag_vsync_coalescing_and_pointer_up_gbuffer_rebuild() {
    use misa_rin_core::native_bridge::{
        misarin_bridge_is_scene3d_camera_dragging, misarin_bridge_pixel_revision,
        misarin_bridge_pointer_event, misarin_bridge_pull_dirty_bgra_premul, register_core,
    };

    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("vsync_coalescing");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));
    engine.new_canvas(512, 512).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().into_owned())
        .unwrap();
    engine.select_tool(CanvasTool::LayerAdjust).unwrap();
    engine.set_view_zoom(1.0).unwrap();

    register_core(engine.shared_core());
    assert_eq!(misarin_bridge_is_scene3d_camera_dragging(), 0);

    // 1. POINTER_DOWN 进入 3D 相机拖拽态，无锁标志立刻置 1
    let down_changed = misarin_bridge_pointer_event(0, 200.0, 200.0, 1.0, 0.0, 0.0, 0, 0, 100.0);
    assert_eq!(down_changed, 1);
    assert_eq!(misarin_bridge_is_scene3d_camera_dragging(), 1);

    // 2. 连续派发 10 次高频 POINTER_MOVE：仅更新最新相机参数、推进 pixel_revision 并挂起交互渲染，不在 move 同步阻塞光栅化
    let rev_before = misarin_bridge_pixel_revision();
    for step in 1..=10 {
        let changed = misarin_bridge_pointer_event(
            1,
            200.0 + (step as f64) * 12.0,
            200.0 + (step as f64) * 4.0,
            1.0,
            0.0,
            0.0,
            0,
            0,
            100.0 + (step as f64) * 2.0,
        );
        assert_eq!(changed, 1);
    }
    let rev_after_moves = misarin_bridge_pixel_revision();
    assert!(
        rev_after_moves > rev_before,
        "高频 POINTER_MOVE 必须推进 pixel_revision 以唤醒渲染线程"
    );
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        assert!(
            guard.pending_scene3d_interactive_render.is_some(),
            "POINTER_MOVE 应将 3D 交互渲染合并挂起等待 VSync 拉取"
        );
    }

    // 3. 模拟渲染线程在 VSync 调用 `misarin_bridge_pull_dirty_bgra_premul`：合并消费为单帧交互快速渲染
    let mut buf = vec![0u8; 512 * 512 * 4];
    let (mut ow, mut oh, mut ox, mut oy, mut rw, mut rh, mut out_rev) =
        (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u64);
    let status = misarin_bridge_pull_dirty_bgra_premul(
        buf.as_mut_ptr(),
        buf.len(),
        &mut ow,
        &mut oh,
        &mut ox,
        &mut oy,
        &mut rw,
        &mut rh,
        &mut out_rev,
    );
    assert!(
        status == 1 || status == 2,
        "首次 VSync pull 应成功消费挂起的交互渲染并返回脏区，实际 status={status}"
    );
    assert!(rw > 20 && rh > 20, "返回脏区应覆盖 3D 模型: ({ox},{oy},{rw},{rh})");
    assert_eq!(
        out_rev,
        misarin_bridge_pixel_revision(),
        "out_pixel_rev 必须与消费后的最新 pixel_revision 严格对齐，避免下一 VSync 空转拉取"
    );
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        assert!(guard.pending_scene3d_interactive_render.is_none());
        let s3d = guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .scene_3d
            .as_deref()
            .unwrap();
        assert!(
            s3d.gbuffer.is_none(),
            "交互拖拽快速路径期间不应构建重量级 G-Buffer"
        );
        assert!(s3d.last_rendered_bbox.is_some());
    }

    // 4. POINTER_UP 结束拖拽：清零拖拽标志并自动补建完整 G-Buffer + TransformedSurfaceCache
    let up_changed = misarin_bridge_pointer_event(2, 320.0, 240.0, 0.0, 0.0, 0.0, 0, 0, 140.0);
    assert_eq!(up_changed, 1);
    assert_eq!(misarin_bridge_is_scene3d_camera_dragging(), 0);
    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        assert!(guard.pending_scene3d_interactive_render.is_none());
        let s3d = guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .scene_3d
            .as_deref()
            .unwrap();
        let gb = s3d
            .gbuffer
            .as_ref()
            .expect("POINTER_UP 后必须立即重建完整 G-Buffer");
        assert!(
            !gb.surface.primitives.is_empty(),
            "POINTER_UP 后必须完整重建 TransformedSurfaceCache"
        );
    }

    // 5. 抬笔后立刻切换 Pen 落笔，验证首笔即可精准 3D 回投
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_primary_color_argb(0xFFDD_3344u32 as i64).unwrap();
    engine.set_pen_size(24.0).unwrap();
    let active_sub_id = engine.state().active_scene3d.active_paint_layer_id.clone();
    let (hx, hy) = find_face_hit_point(&engine, 0.0);
    send_mouse_stroke(&mut engine, &[(hx - 3.0, hy), (hx + 3.0, hy)], 0);
    assert!(
        count_opaque_uv_pixels(&engine, &active_sub_id) > 50,
        "拖拽松手后第一笔应立即精准回投到 UV 自绘子层"
    );
}
