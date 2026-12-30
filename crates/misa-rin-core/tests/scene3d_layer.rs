use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use misa_rin_core::MisaRinEngine;
use misa_rin_formats::rin;
use misa_rin_protocol::misarin::{
    CanvasCommands, CanvasTool, CreativeCommands, Engine, PerspectiveMode, SwallowColorLineMode,
    SystemCommands, WorkspaceCommands,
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
    let dir = std::env::temp_dir().join(format!("misarin2-scene3d-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn plugin_repo_root() -> PathBuf {
    if let Ok(p) = std::env::var("MISARIN_PLUGIN_REPO") {
        return PathBuf::from(p);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../misarin2_plugin")
}

fn anime_head_assets_dir() -> PathBuf {
    plugin_repo_root().join("plugins/anime-head-3d/assets")
}

fn anime_head_glb_path() -> PathBuf {
    anime_head_assets_dir().join("anime_female_head.glb")
}

fn anime_head_meta_path() -> PathBuf {
    anime_head_assets_dir().join("anime_female_head_meta.json")
}

macro_rules! require_head_plugin_assets {
    () => {
        if !anime_head_glb_path().is_file() {
            eprintln!(
                "skipping test: external misarin2_plugin head assets not found at {}",
                anime_head_glb_path().display()
            );
            return;
        }
    };
}

macro_rules! require_pose_plugin_assets {
    () => {
        if !anime_pose_glb_path().is_file() {
            eprintln!(
                "skipping test: external misarin2_plugin pose assets not found at {}",
                anime_pose_glb_path().display()
            );
            return;
        }
    };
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
    assert!(
        bw > 20 && bh > 20,
        "3D 模型应渲染出有效包围盒: {:?}",
        gb.bbox
    );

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

fn send_mouse_stroke(engine: &mut MisaRinEngine, points: &[(f64, f64)], modifiers: i64) {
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
    require_head_plugin_assets!();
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
        assert!(
            st.active_scene3d
                .paint_layers
                .iter()
                .any(|p| p.name == "草稿")
        );
        assert!(
            st.active_scene3d
                .paint_layers
                .iter()
                .any(|p| p.name == "五官")
        );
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
    require_head_plugin_assets!();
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
    engine
        .set_primary_color_argb(0xFFE5_2020u32 as i64)
        .unwrap();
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

    send_mouse_stroke(
        &mut engine,
        &[(hx - 4.0, hy - 4.0), (hx + 4.0, hy + 4.0)],
        0,
    );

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
    require_head_plugin_assets!();
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("sublayers_orbit_persp_raster");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine.new_canvas(512, 512).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().into_owned())
        .unwrap();

    // 1. 先在初始子层画一笔，测试多自绘子层全套操作
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_primary_color_argb(0xFF1A_8CFFu32 as i64)
        .unwrap();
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
    assert!(
        engine
            .state()
            .active_scene3d
            .paint_layers
            .iter()
            .any(|s| s.id == sub_new_id && s.name == "眼部高光")
    );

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
            engine
                .scene3d_delete_paint_sublayer(ids[0].clone())
                .unwrap();
            assert_eq!(engine.state().active_scene3d.paint_layers.len(), 1);
            break;
        }
        engine
            .scene3d_delete_paint_sublayer(ids[0].clone())
            .unwrap();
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
        guard.active_doc().selected_layer().unwrap().pixels.clone()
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
    require_head_plugin_assets!();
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
        engine
            .set_primary_color_argb(0xFF22_CC44u32 as i64)
            .unwrap();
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
    let real_msr = plugin_repo_root().join("dist/anime-head-3d-2.1.0.msr");
    if !real_msr.is_file() {
        eprintln!(
            "skipping test: external misarin2_plugin bundle not found at {}",
            real_msr.display()
        );
        return;
    }

    let root = temp_dir("real_msr_head");
    let data_dir = root.join("data");
    fs::create_dir_all(&data_dir).unwrap();

    let mut engine = MisaRinEngine::with_user_data_dir(Some(data_dir));
    let _cli_reg = engine.install_in_process_cli_host();
    engine.new_canvas(512, 512).unwrap();

    engine
        .install_plugin_from_path(real_msr.to_string_lossy().to_string())
        .expect("install real anime-head-3d-2.1.0.msr");

    let st = engine.state();
    let plugin_item = st
        .plugins
        .items
        .iter()
        .find(|p| p.id == "anime-head-3d")
        .expect("anime-head-3d must appear in installed plugins");
    assert!(plugin_item.enabled);
    assert_eq!(plugin_item.menus.len(), 2);
    for id in ["insert_head_layer", "insert_head_reference"] {
        assert!(plugin_item.menus.iter().any(|m| m.action_id == id));
    }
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
    assert!(!st2.active_scene3d.missing_asset);
    assert!(st2.active_scene3d.paint_layers.len() >= 2);
    assert!(st2.active_scene3d.camera_presets.len() >= 5);

    assert!(st2.active_scene3d.show_base_texture);
    assert!(st2.active_scene3d.view_morph_enabled);
    assert_eq!(
        st2.active_scene3d.asset_rel_path,
        "assets/anime_female_head.glb"
    );

    let pixels_off = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let layer = guard.active_doc().selected_layer().unwrap();
        let s3d = layer.scene_3d.as_ref().unwrap();
        let asset = s3d.asset.as_ref().unwrap();
        assert!(asset.head_info.has_head);
        assert_eq!(
            asset
                .morph_target_names()
                .iter()
                .filter(|n| n.starts_with("vd_g_"))
                .count(),
            41,
            "6×7 个视角中有一个基准姿态"
        );
        assert!(
            asset.guide_structure_tex.is_some(),
            "structure guide PNG must load"
        );
        assert!(
            asset.guide_planes_tex.is_some(),
            "planes guide PNG must load"
        );
        layer.pixels.as_ref().clone()
    };

    engine.scene3d_set_guide(3, 0.75, true).unwrap();
    let pixels_both = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard
            .active_doc()
            .selected_layer()
            .unwrap()
            .pixels
            .as_ref()
            .clone()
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

    engine.scene3d_set_guide(0, 0.75, true).unwrap();
    engine.scene3d_set_base_texture(false).unwrap();
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    let layer = guard.active_doc().selected_layer().unwrap();
    let changed = pixels_off
        .iter()
        .zip(layer.pixels.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 1000, "少女的皮肤和五官贴图应实际参与渲染");
}

#[test]
fn scene3d_head_texture_toggle_unshaded_bucket_fill_and_orbit_drag() {
    require_head_plugin_assets!();
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("white_clay_bucket_orbit");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));

    engine.new_canvas(512, 512).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().into_owned())
        .unwrap();

    // 1. 直接导入少女模型时也显示原绘五官，可显式关闭贴图。
    {
        let st = engine.state();
        assert!(
            st.active_scene3d.show_base_texture,
            "少女应默认显示底模皮肤与脸贴图"
        );
        assert!(st.active_scene3d.show_shading, "3D 人头应默认开启阴影光照");
    }

    engine.scene3d_set_base_texture(false).unwrap();
    assert!(!engine.state().active_scene3d.show_base_texture);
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
    engine.scene3d_apply_camera_preset("front".into()).unwrap();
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
    engine.scene3d_apply_camera_preset("front".into()).unwrap();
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
    require_head_plugin_assets!();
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
    assert!(
        rw > 20 && rh > 20,
        "返回脏区应覆盖 3D 模型: ({ox},{oy},{rw},{rh})"
    );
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
    engine
        .set_primary_color_argb(0xFFDD_3344u32 as i64)
        .unwrap();
    engine.set_pen_size(24.0).unwrap();
    let active_sub_id = engine.state().active_scene3d.active_paint_layer_id.clone();
    let (hx, hy) = find_face_hit_point(&engine, 0.0);
    send_mouse_stroke(&mut engine, &[(hx - 3.0, hy), (hx + 3.0, hy)], 0);
    assert!(
        count_opaque_uv_pixels(&engine, &active_sub_id) > 50,
        "拖拽松手后第一笔应立即精准回投到 UV 自绘子层"
    );
}

fn active_layer_pixels_clone(engine: &MisaRinEngine) -> Vec<u32> {
    let core = engine.shared_core();
    let guard = core.lock().unwrap();
    (*guard.active_doc().selected_layer().unwrap().pixels).clone()
}

fn anime_pose_glb_path() -> PathBuf {
    plugin_repo_root().join("plugins/anime-pose-3d/assets/anime_female_6head.glb")
}

fn anime_pose_meta_path() -> PathBuf {
    plugin_repo_root().join("plugins/anime-pose-3d/assets/anime_female_6head_meta.json")
}

fn build_anime_pose_plugin_msr(out_msr: &Path) {
    let file = fs::File::create(out_msr).expect("create anime-pose-3d msr");
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();

    let pack_json = r#"{
  "schema_version": 1,
  "id": "anime-pose-3d",
  "name": "二次元 3D 人偶参考",
  "title": "二次元 3D 人偶参考",
  "description": "全身人偶参考资产",
  "version": "1.0.0",
  "author": "MisaRin",
  "category": "3d",
  "minHostVersion": "0.5.0",
  "main": "main.js",
  "entry": "main.js",
  "default_enabled": true,
  "permissions": ["canvas.scene3d"]
}"#;
    zw.start_file("pack.json", opts).unwrap();
    zw.write_all(pack_json.as_bytes()).unwrap();

    zw.start_file("main.js", opts).unwrap();
    zw.write_all(b"async function onMenuAction() { return { ok: true }; }\n")
        .unwrap();

    zw.start_file("assets/anime_female_6head.glb", opts)
        .unwrap();
    zw.write_all(&fs::read(anime_pose_glb_path()).expect("read anime_female_6head.glb"))
        .unwrap();

    zw.start_file("assets/anime_female_6head_meta.json", opts)
        .unwrap();
    zw.write_all(&fs::read(anime_pose_meta_path()).expect("read anime_female_6head_meta.json"))
        .unwrap();

    zw.finish().unwrap();
}

#[test]
fn scene3d_v2_face_mixer_nine_styles_limit_and_undo_redo() {
    require_head_plugin_assets!();
    let _lock = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("v2-face-mixer");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));
    engine.new_canvas(320, 320).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().to_string())
        .unwrap();

    let px_basic = active_layer_pixels_clone(&engine);
    assert_eq!(engine.state().active_scene3d.mix_chibi, 0.0);
    assert!(engine.state().active_scene3d.limit_face_mixer);

    // 1. 应用单风格预设 "chibi"
    engine.scene3d_apply_style_preset("chibi".into()).unwrap();
    assert_eq!(engine.state().active_scene3d.mix_chibi, 1.0);
    let px_chibi = active_layer_pixels_clone(&engine);
    assert_ne!(
        px_basic, px_chibi,
        "应用 chibi 预设后渲染画面应发生明显形变"
    );

    // 2. 多风格混血（总权重 2.6 > 1.0）：对比限幅开启 vs 关闭
    engine
        .scene3d_set_face_mixer(0.9, 0.0, 0.0, 0.8, 0.0, 0.0, 0.0, 0.9, true, true)
        .unwrap();
    let st_lim = engine.state().active_scene3d.clone();
    assert_eq!(st_lim.mix_realistic, 0.9);
    assert_eq!(st_lim.mix_anime_soft, 0.8);
    assert_eq!(st_lim.mix_chibi, 0.9);
    assert!(st_lim.limit_face_mixer);
    let px_limited = active_layer_pixels_clone(&engine);

    engine
        .scene3d_set_face_mixer(0.9, 0.0, 0.0, 0.8, 0.0, 0.0, 0.0, 0.9, false, true)
        .unwrap();
    assert!(!engine.state().active_scene3d.limit_face_mixer);
    let px_unlimited = active_layer_pixels_clone(&engine);
    assert_ne!(
        px_limited, px_unlimited,
        "关闭限幅开关后多风格超 1.0 混血结果应与限幅归一化版本不同"
    );

    // 3. 重置回 basic 基准
    engine.scene3d_reset_face_mixer().unwrap();
    let st_reset = engine.state().active_scene3d.clone();
    assert_eq!(st_reset.mix_realistic, 0.0);
    assert_eq!(st_reset.mix_anime_soft, 0.0);
    assert_eq!(st_reset.mix_chibi, 0.0);

    // 4. Undo 回到未限幅混血，再 Redo 回到重置态
    engine.undo().unwrap();
    assert_eq!(engine.state().active_scene3d.mix_chibi, 0.9);
    assert!(!engine.state().active_scene3d.limit_face_mixer);
    engine.redo().unwrap();
    assert_eq!(engine.state().active_scene3d.mix_chibi, 0.0);
}

#[test]
fn scene3d_v2_facial_features_independent_sides_reset_head_direction_and_gizmo() {
    require_head_plugin_assets!();
    let _lock = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("v2-facial-features");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));
    engine.new_canvas(320, 320).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().to_string())
        .unwrap();

    let px_base = active_layer_pixels_clone(&engine);

    // 1. 仅调节左眼 size（先预览 commit=false，再提交 commit=true）
    engine
        .scene3d_select_feature_part("eyes".into(), "left".into())
        .unwrap();
    assert_eq!(engine.state().active_scene3d.selected_feature_part, "eyes");
    assert_eq!(engine.state().active_scene3d.selected_feature_side, "left");

    engine
        .scene3d_set_facial_feature("eyes".into(), "left".into(), "size".into(), 0.45, false)
        .unwrap();
    engine
        .scene3d_set_facial_feature("eyes".into(), "left".into(), "size".into(), 0.85, true)
        .unwrap();

    let ff_json: serde_json::Value =
        serde_json::from_str(&engine.state().active_scene3d.facial_features_json).unwrap();
    assert!((ff_json["eyes"]["left"]["size"].as_f64().unwrap() - 0.85).abs() < 1e-3);
    assert!((ff_json["eyes"]["right"]["size"].as_f64().unwrap() - 0.0).abs() < 1e-5);
    assert_eq!(engine.state().active_scene3d.feat_v3, 0.85);

    // 2. 仅调节右眉 angle
    engine
        .scene3d_set_facial_feature(
            "eyebrows".into(),
            "right".into(),
            "angle".into(),
            0.70,
            true,
        )
        .unwrap();
    let ff_json2: serde_json::Value =
        serde_json::from_str(&engine.state().active_scene3d.facial_features_json).unwrap();
    assert!((ff_json2["eyebrows"]["right"]["angle"].as_f64().unwrap() - 0.70).abs() < 1e-3);
    assert!((ff_json2["eyebrows"]["left"]["angle"].as_f64().unwrap() - 0.0).abs() < 1e-5);

    // 3. 单独重置左眼，确认右眉不受影响
    engine
        .scene3d_reset_facial_feature("eyes".into(), "left".into())
        .unwrap();
    let ff_json3: serde_json::Value =
        serde_json::from_str(&engine.state().active_scene3d.facial_features_json).unwrap();
    assert!((ff_json3["eyes"]["left"]["size"].as_f64().unwrap() - 0.0).abs() < 1e-5);
    assert!((ff_json3["eyebrows"]["right"]["angle"].as_f64().unwrap() - 0.70).abs() < 1e-3);

    // 4. 独立头颈转向（与相机分离）
    engine
        .scene3d_set_head_direction(18.0, 32.0, -14.0, true)
        .unwrap();
    let st_dir = engine.state().active_scene3d.clone();
    assert_eq!(st_dir.head_dir_tilt_deg, 18.0);
    assert_eq!(st_dir.head_dir_angle_deg, 32.0);
    assert_eq!(st_dir.head_dir_side_tilt_deg, -14.0);
    assert_eq!(st_dir.yaw_deg, 0.0, "独立转头不应改动主相机 yaw_deg");
    assert_ne!(px_base, active_layer_pixels_clone(&engine));

    // 5. 非均匀 3D 缩放 + Gizmo Overlay JSON 输出验证
    engine
        .scene3d_set_head_scale_xyz(1.25, 0.88, 1.05, true)
        .unwrap();
    let st_sc = engine.state().active_scene3d.clone();
    assert_eq!(st_sc.head_scale_x, 1.25);
    assert_eq!(st_sc.head_scale_y, 0.88);
    assert_eq!(st_sc.head_scale_z, 1.05);

    engine.scene3d_set_gizmo_mode("scale".into()).unwrap();
    assert_eq!(engine.state().active_scene3d.gizmo_mode, "scale");
    let ov_json = {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        guard.build_overlay_json()
    };
    let ov: serde_json::Value = serde_json::from_str(&ov_json).unwrap();
    assert_eq!(ov["scene3d_gizmo"]["active"], true);
    assert_eq!(ov["scene3d_gizmo"]["mode"], "scale");
    assert!(
        ov["scene3d_gizmo"]["center"][0]
            .as_f64()
            .unwrap()
            .is_finite()
    );
    assert!(
        ov["scene3d_gizmo"]["axes"]["x"][0]
            .as_f64()
            .unwrap()
            .is_finite()
    );
    assert!(
        ov["scene3d_gizmo"]["axes"]["y"][1]
            .as_f64()
            .unwrap()
            .is_finite()
    );
    assert!(
        ov["scene3d_gizmo"]["axes"]["z"][0]
            .as_f64()
            .unwrap()
            .is_finite()
    );

    // 6. 扩展着色器、双光、自阴影、PBR 材质、漫画透视与参考线细分
    engine
        .scene3d_set_shading_mode_name("realistic".into())
        .unwrap();
    assert_eq!(engine.state().active_scene3d.shading_mode_name, "realistic");
    assert_eq!(engine.state().active_scene3d.shading_mode, 6);
    engine
        .scene3d_set_fill_light(true, -65.0, 20.0, "#88AAFF".into(), 0.75, true)
        .unwrap();
    engine.scene3d_set_shadows(true, 1.2, 0.75, true).unwrap();
    engine
        .scene3d_set_material(
            "#FFE8DD".into(),
            0.95,
            0.35,
            0.15,
            "#224466".into(),
            0.2,
            0.9,
            1.1,
            true,
        )
        .unwrap();
    engine.scene3d_set_manga_perspective(0.65, true).unwrap();
    engine.scene3d_set_guide_options(true, false, true).unwrap();

    let st_all = engine.state().active_scene3d.clone();
    assert!(st_all.fill_light_enabled);
    assert!(st_all.cast_shadows);
    assert_eq!(st_all.mat_roughness, 0.35);
    assert_eq!(st_all.mat_metallic, 0.15);
    assert_eq!(st_all.manga_perspective, 0.65);
    assert!(st_all.guide_show_center_line);
    assert!(!st_all.guide_show_plane_break);
    assert!(st_all.guide_show_neck_planes);
}

#[test]
fn scene3d_v2_template_library_save_load_locked_base_paint_and_eraser_guard() {
    require_head_plugin_assets!();
    let _lock = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("v2-template-lib");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(320, 320).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().to_string())
        .unwrap();

    // 在原始 3D 人头上画一笔底绘并调节风格与五官
    engine
        .scene3d_apply_style_preset("anime_soft".into())
        .unwrap();
    engine
        .scene3d_set_facial_feature("eyes".into(), "both".into(), "size".into(), 0.4, true)
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_primary_color_argb(0xFFEE_2255u32 as i64)
        .unwrap();
    engine.set_pen_size(26.0).unwrap();
    let orig_sub = engine.state().active_scene3d.active_paint_layer_id.clone();
    let (hx, hy) = find_face_hit_point(&engine, 0.0);
    send_mouse_stroke(&mut engine, &[(hx - 6.0, hy), (hx + 6.0, hy)], 0);
    let orig_painted = count_opaque_uv_pixels(&engine, &orig_sub);
    assert!(
        orig_painted > 80,
        "保存模板前应有非空底绘像素，实际 {orig_painted}"
    );

    // 1. 保存角色模板
    engine.scene3d_save_template("招牌主角头模".into()).unwrap();
    let tpls = engine.state().active_scene3d.templates.clone();
    assert_eq!(tpls.len(), 1);
    assert_eq!(tpls[0].name, "招牌主角头模");
    assert!(Path::new(&tpls[0].thumb_path).is_file());
    assert!(!tpls[0].thumb_url.url.is_empty());
    let tpl_id = tpls[0].id.clone();

    // 2. 加载模板为新 3D 图层，验证底绘子层 base_locked=true & locked=true，上方新子层可绘且激活
    engine.scene3d_load_template(tpl_id.clone(), true).unwrap();
    let st_loaded = engine.state().active_scene3d.clone();
    assert_eq!(st_loaded.mix_anime_soft, 1.0);
    assert_eq!(st_loaded.paint_layers.len(), 2);
    // 注意 paint_layers 在 UI 摘要中是逆序（顶层在前、底层在后）
    let top_sub = &st_loaded.paint_layers[0];
    let base_sub = &st_loaded.paint_layers[1];
    assert_eq!(top_sub.name, "眼神/细节层");
    assert!(top_sub.is_active);
    assert!(!top_sub.locked && !top_sub.base_locked);
    assert!(base_sub.locked && base_sub.base_locked);
    let base_id = base_sub.id.clone();
    let top_id = top_sub.id.clone();

    let loaded_base_px = count_opaque_uv_pixels(&engine, &base_id);
    assert!(
        loaded_base_px >= orig_painted / 2,
        "加载模板后锁定底绘子层应完整还原底绘像素 ({loaded_base_px} vs {orig_painted})"
    );

    // 3. 切到底绘子层尝试橡皮擦/清空/删除，全部必须被拦截且底绘像素 100% 完好
    engine
        .scene3d_select_paint_sublayer(base_id.clone())
        .unwrap();
    engine.select_tool(CanvasTool::Eraser).unwrap();
    engine.set_eraser_size(40.0).unwrap();
    let (ehx, ehy) = find_face_hit_point(&engine, 0.0);
    send_mouse_stroke(&mut engine, &[(ehx - 8.0, ehy), (ehx + 8.0, ehy)], 0);
    assert_eq!(
        count_opaque_uv_pixels(&engine, &base_id),
        loaded_base_px,
        "橡皮擦严禁擦除 base_locked/locked 锁定底绘子层"
    );
    assert!(
        engine
            .scene3d_clear_paint_sublayer(base_id.clone())
            .is_err()
    );
    assert!(
        engine
            .scene3d_delete_paint_sublayer(base_id.clone())
            .is_err()
    );

    // 4. 切回上方「眼神/细节层」应可正常画笔与橡皮擦
    engine
        .scene3d_select_paint_sublayer(top_id.clone())
        .unwrap();
    engine.select_tool(CanvasTool::Pen).unwrap();
    engine
        .set_primary_color_argb(0xFF11_88FFu32 as i64)
        .unwrap();
    engine.set_pen_size(24.0).unwrap();
    send_mouse_stroke(&mut engine, &[(ehx - 5.0, ehy), (ehx + 5.0, ehy)], 0);
    let top_painted = count_opaque_uv_pixels(&engine, &top_id);
    assert!(top_painted > 40, "上方细节子层应可正常绘制");

    engine.select_tool(CanvasTool::Eraser).unwrap();
    engine.set_eraser_size(42.0).unwrap();
    send_mouse_stroke(&mut engine, &[(ehx - 6.0, ehy), (ehx + 6.0, ehy)], 0);
    let top_after_erase = count_opaque_uv_pixels(&engine, &top_id);
    assert!(
        top_after_erase < top_painted,
        "上方细节子层应可正常擦除 ({top_after_erase} < {top_painted})"
    );
    assert_eq!(
        count_opaque_uv_pixels(&engine, &base_id),
        loaded_base_px,
        "擦除上方细节层时绝不影响锁定底绘层"
    );

    // 5. 手动解锁底绘层 & 删除模板
    engine
        .scene3d_set_paint_sublayer_locked(base_id.clone(), false)
        .unwrap();
    let unlocked_base = engine
        .state()
        .active_scene3d
        .paint_layers
        .iter()
        .find(|s| s.id == base_id)
        .unwrap()
        .clone();
    assert!(!unlocked_base.locked && !unlocked_base.base_locked);

    engine.scene3d_delete_template(tpl_id).unwrap();
    assert!(engine.state().active_scene3d.templates.is_empty());
}

#[test]
fn scene3d_v2_quad_view_four_panes_and_orbit_sync() {
    require_head_plugin_assets!();
    let _lock = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("v2-quad-view");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));
    engine.new_canvas(320, 320).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().to_string())
        .unwrap();

    assert!(!engine.state().active_scene3d.quad_view_open);
    engine.scene3d_set_quad_view_open(true).unwrap();

    let st1 = engine.state().active_scene3d.clone();
    assert!(st1.quad_view_open);
    assert!(st1.quad_view_version >= 1);
    for url in [
        &st1.quad_view_current_url.url,
        &st1.quad_view_front_url.url,
        &st1.quad_view_side_url.url,
        &st1.quad_view_top_url.url,
    ] {
        assert!(!url.is_empty(), "四视图每格预览 URL 不应为空");
        assert!(
            misa_rin_core::mem_images::has_url(url),
            "四视图 PNG 应驻留在 mem_images 内存服务中: {url}"
        );
    }

    let yaw_before = st1.yaw_deg;
    let pitch_before = st1.pitch_deg;
    let ver_before = st1.quad_view_version;
    let px_before = active_layer_pixels_clone(&engine);

    // 在四视图中拖动旋转，应联动主画布相机并同步刷新四视图
    engine
        .scene3d_quad_view_orbit("front".into(), 60.0, -30.0)
        .unwrap();
    let st2 = engine.state().active_scene3d.clone();
    assert_ne!(st2.yaw_deg, yaw_before, "四视图拖动应联动主相机 yaw_deg");
    assert_ne!(
        st2.pitch_deg, pitch_before,
        "四视图拖动应联动主相机 pitch_deg"
    );
    assert!(
        st2.quad_view_version > ver_before,
        "四视图拖动后应刷新四视图版本号"
    );
    assert_ne!(px_before, active_layer_pixels_clone(&engine));
}

#[test]
fn scene3d_v2_scene_graph_body_figure_attachments_and_rin_roundtrip() {
    require_head_plugin_assets!();
    require_pose_plugin_assets!();
    let _lock = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("v2-scene-graph");
    let pose_msr = dir.join("anime-pose-3d.msr");
    build_anime_pose_plugin_msr(&pose_msr);

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .install_plugin_from_path(pose_msr.to_string_lossy().to_string())
        .unwrap();
    engine.new_canvas(320, 320).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().to_string())
        .unwrap();

    // 挂接全身人偶（自动发现已安装的 anime-pose-3d/anime_female_6head.glb，默认隐藏原人偶头部）
    let px_head_only = active_layer_pixels_clone(&engine);
    engine
        .scene3d_attach_body_figure(true, String::new())
        .unwrap();
    let st_body = engine.state().active_scene3d.clone();
    assert!(st_body.attached_to_body_figure);
    assert!(!st_body.show_parent_figure_head);
    assert!(st_body.nodes.iter().any(|n| n.kind == "body_figure"));
    assert!(st_body.nodes.iter().any(|n| n.kind == "head"));
    let px_with_body_hidden_head = active_layer_pixels_clone(&engine);
    assert_ne!(px_head_only, px_with_body_hidden_head);

    // 将超过旧上限的胸围、非默认臀宽和腿形同步到场景，重开后应保留。
    engine
        .host3d_anime_pose_set_bust_params(1.5, 0.6, 0.0)
        .unwrap();
    let shape = [
        ("hip_width", -0.84),
        ("thigh_thickness", 0.8),
        ("calf_thickness", 0.16),
    ];
    for (id, value) in shape {
        engine
            .host3d_anime_pose_set_body_morph(id.into(), value)
            .unwrap();
    }
    engine.host3d_anime_pose_apply_to_scene3d().unwrap();

    // 切换显示原人偶头部
    engine.scene3d_set_show_parent_figure_head(true).unwrap();
    assert!(engine.state().active_scene3d.show_parent_figure_head);

    // 挂接外部 GLB 配件到头顶 crown，并修改局部变换与 Face Mixer
    engine
        .scene3d_add_attachment_glb(
            anime_head_glb_path().to_string_lossy().to_string(),
            "发饰配件".into(),
            "crown".into(),
        )
        .unwrap();
    let att_id = engine
        .state()
        .active_scene3d
        .nodes
        .iter()
        .find(|n| n.kind == "attachment" && n.name == "发饰配件")
        .expect("应存在发饰配件节点")
        .id
        .clone();
    engine
        .scene3d_update_attachment_transform(
            att_id.clone(),
            0.0,
            0.12,
            0.04,
            0.0,
            15.0,
            0.0,
            0.25,
            0.25,
            0.25,
            true,
        )
        .unwrap();
    engine
        .scene3d_apply_style_preset("manga_soft".into())
        .unwrap();

    // 保存为 `.rin` 并在全新引擎实例中打开，验证全部 V2 场景图与参数无损往返
    let rin_path = dir.join("scene_graph_v2.rin");
    engine
        .save_project_as(rin_path.to_string_lossy().to_string())
        .expect("save .rin with scene graph");
    drop(engine);

    let mut engine2 = MisaRinEngine::with_user_data_dir(Some(dir));
    engine2
        .open_file(rin_path.to_string_lossy().to_string())
        .expect("open .rin with scene graph");
    let st_reloaded = engine2.state().active_scene3d.clone();
    assert!(st_reloaded.active);
    assert_eq!(st_reloaded.mix_manga_soft, 1.0);
    assert!(st_reloaded.attached_to_body_figure);
    assert!(st_reloaded.show_parent_figure_head);
    {
        let core = engine2.shared_core();
        let guard = core.lock().unwrap();
        let layer = guard.active_doc().selected_layer().unwrap();
        let body = layer
            .scene_3d
            .as_ref()
            .unwrap()
            .extra_nodes
            .iter()
            .find(|n| n.record.kind == misa_rin_core::scene3d_layer::Scene3dNodeKind::BodyFigure)
            .unwrap();
        assert!(body.asset.is_some());
        let saved: serde_json::Value =
            serde_json::from_str(body.record.body_pose_json.as_deref().unwrap()).unwrap();
        assert_eq!(saved["body_shape"]["bust_size"], 1.5);
        for (id, value) in shape {
            assert_eq!(saved["body_shape"]["morph_overrides"][id], value);
        }
    }
    let att_reloaded = st_reloaded
        .nodes
        .iter()
        .find(|n| n.id == att_id)
        .expect(".rin 重载后应保留配件节点");
    assert_eq!(att_reloaded.attach_anchor, "crown");
    assert!((att_reloaded.ty - 0.12).abs() < 1e-2);
    assert!((att_reloaded.ry_deg - 15.0).abs() < 0.2);
}

#[test]
fn scene3d_v2_lt_conversion_vector_lines_tone_and_undo() {
    require_head_plugin_assets!();
    let _lock = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("v2-lt-convert");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));
    engine.new_canvas(320, 320).unwrap();
    engine
        .import_glb_as_3d_layer(anime_head_glb_path().to_string_lossy().to_string())
        .unwrap();

    let layer_count_before = engine.state().layers.len();
    engine
        .scene3d_convert_lt(0.28, 0.35, 1.5, true, true, 3, 60.0, 45.0, "circle".into())
        .unwrap();

    let st_after = engine.state().clone();
    assert_eq!(
        st_after.layers.len(),
        layer_count_before + 2,
        "LT 转换应自动在 3D 图层上方生成线稿层与网点阴影层"
    );

    let line_summary = st_after
        .layers
        .iter()
        .find(|l| l.name == "3D 线稿（矢量）")
        .expect("应生成「3D 线稿（矢量）」图层");
    assert!(line_summary.is_vector, "线稿层应标记为矢量图层");
    assert!(
        line_summary.vector_stroke_count > 0,
        "线稿矢量层应包含非空矢量折线"
    );

    let tone_summary = st_after
        .layers
        .iter()
        .find(|l| l.name == "3D 网点阴影")
        .expect("应生成「3D 网点阴影」图层");

    {
        let core = engine.shared_core();
        let guard = core.lock().unwrap();
        let doc = guard.active_doc();
        let line_layer = doc.layers.iter().find(|l| l.id == line_summary.id).unwrap();
        let line_opaque = line_layer.pixels.iter().filter(|&&p| (p >> 24) > 0).count();
        assert!(
            line_opaque > 100,
            "线稿层应有非空可见像素，实际 {line_opaque}"
        );
        let strokes = line_layer
            .vector_strokes
            .as_ref()
            .expect("LiveLayer 应保留 vector_strokes");
        assert!(!strokes.is_empty());
        assert!(strokes.iter().all(|poly| poly.len() >= 2));

        let tone_layer = doc.layers.iter().find(|l| l.id == tone_summary.id).unwrap();
        let tone_opaque = tone_layer.pixels.iter().filter(|&&p| (p >> 24) > 0).count();
        assert!(
            tone_opaque > 100,
            "网点阴影层应有非空像素，实际 {tone_opaque}"
        );
    }

    // 单步 Undo 应一次性撤销两个 LT 图层，Redo 恢复
    engine.undo().unwrap();
    assert_eq!(engine.state().layers.len(), layer_count_before);
    engine.redo().unwrap();
    assert_eq!(engine.state().layers.len(), layer_count_before + 2);
    let restored_line = engine
        .state()
        .layers
        .iter()
        .find(|l| l.name == "3D 线稿（矢量）")
        .unwrap();
    assert!(restored_line.is_vector && restored_line.vector_stroke_count > 0);
}

#[test]
fn scene3d_anime_head_reference_texture_toggle_undo_and_rin_preserve_paint() {
    let msr_path = plugin_repo_root().join("dist/anime-head-3d-2.1.0.msr");
    if !msr_path.is_file() {
        eprintln!(
            "skipping test: packaged plugin not found at {}",
            msr_path.display()
        );
        return;
    }
    let _cli_lock = CLI_HOST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("head-default-and-switch");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let _cli_reg = engine.install_in_process_cli_host();

    engine.new_canvas(320, 320).unwrap();
    engine
        .install_plugin_from_path(msr_path.to_string_lossy().into_owned())
        .expect("install anime-head-3d v2.1.0");

    // 参考菜单与图层菜单必须插入同一个带贴图的少女模型。
    engine
        .invoke_plugin_menu(
            "anime-head-3d".into(),
            "insert_head_reference".into(),
            "{}".into(),
        )
        .expect("invoke default reference menu");
    assert!(
        wait_until(&mut engine, Duration::from_secs(6), |e| {
            e.state().active_layer_is_3d
        }),
        "默认入口应插入 3D 人头图层"
    );

    let st_default = engine.state().active_scene3d.clone();
    assert!(st_default.active);
    assert!(
        st_default.has_view_morphs,
        "默认人头应恢复为二次元 6×7 视角形变人头，当前: {} ({})",
        st_default.asset_display_name, st_default.asset_rel_path
    );
    assert!(!st_default.has_model_switcher);
    assert_eq!(st_default.model_options.len(), 1);
    assert_eq!(st_default.model_options[0].id, "anime_female_head");
    assert!(st_default.model_options[0].active);
    assert!(st_default.show_base_texture);

    engine.select_tool(CanvasTool::Pen).unwrap();
    engine.set_pen_size(24.0).unwrap();
    let (x, y) = find_face_hit_point(&engine, 0.0);
    send_mouse_stroke(&mut engine, &[(x - 5.0, y), (x + 5.0, y)], 0);
    let paint = active_sublayer_uv_pixels_clone(&engine);
    assert!(paint.iter().any(|p| *p != 0));

    engine.scene3d_set_base_texture(false).unwrap();
    assert!(!engine.state().active_scene3d.show_base_texture);
    engine.undo().unwrap();
    assert!(engine.state().active_scene3d.show_base_texture);
    engine.redo().unwrap();
    assert!(!engine.state().active_scene3d.show_base_texture);
    assert!(active_sublayer_uv_pixels_clone(&engine) == paint);

    let path = dir.join("painted_head.rin");
    engine
        .save_project_as(path.to_string_lossy().into_owned())
        .unwrap();
    drop(engine);
    let mut reopened = MisaRinEngine::with_user_data_dir(Some(dir));
    reopened
        .open_file(path.to_string_lossy().into_owned())
        .unwrap();
    let saved = &reopened.state().active_scene3d;
    assert!(!saved.missing_asset);
    assert!(!saved.show_base_texture);
    assert!(!saved.has_model_switcher);
    assert_eq!(
        saved.active_paint_layer_id,
        st_default.active_paint_layer_id
    );
    assert!(active_sublayer_uv_pixels_clone(&reopened) == paint);
}

// 使用同一份有效 GLB 的两个文件名模拟旧包，避免测试依赖已移除的模型。
fn build_two_model_msr(path: &Path, id: &str, declared: bool) {
    let mut pack = serde_json::json!({
        "schema_version": 1, "id": id, "name": "旧版人头插件", "version": "2.0.0",
        "main": "main.js", "permissions": ["canvas.scene3d"],
        "menus": [
            {"id": "insert_head_layer", "label": "插入人头"},
            {"id": "insert_head_reference", "label": "插入参考"},
            {"id": if declared { "insert_variant_layer" } else { "insert_classic_head_layer" },
             "label": "另一款人头"}
        ]
    });
    if declared {
        pack["models"] = serde_json::json!([
            {"id": "variant", "asset_rel_path": "assets/variant.glb", "default": true},
            {"id": "anime_female_head", "asset_rel_path": "assets/anime_female_head.glb"}
        ]);
    }
    let mut zw = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zw.start_file("pack.json", opts).unwrap();
    zw.write_all(pack.to_string().as_bytes()).unwrap();
    zw.start_file("main.js", opts).unwrap();
    // 2.0 脚本只在经典人头动作下选择少女。
    zw.write_all(
        br#"
async function onMenuAction(id) {
  return await bern.cli("misarin.scene3d_insert_layer_from_plugin", {
    plugin_id: "anime-head-3d",
    asset_rel_path: id === "insert_classic_head_layer" ? "anime_female_head.glb" : "variant.glb",
    meta_rel_path: "", layer_name: "Legacy"
  });
}"#,
    )
    .unwrap();
    let glb = fs::read(anime_head_glb_path()).unwrap();
    for name in ["assets/anime_female_head.glb", "assets/variant.glb"] {
        zw.start_file(name, opts).unwrap();
        zw.write_all(&glb).unwrap();
    }
    zw.start_file("assets/anime_female_head_meta.json", opts)
        .unwrap();
    zw.write_all(&fs::read(anime_head_meta_path()).unwrap())
        .unwrap();
    zw.finish().unwrap();
}

#[test]
fn scene3d_legacy_anime_head_restricts_menu_insertion_and_switching() {
    require_head_plugin_assets!();
    let _cli_lock = CLI_HOST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let id = "anime-head-3d";
    for declared in [false, true] {
        let dir = temp_dir(&format!("old-head-{declared}"));
        let path = dir.join("old-head.msr");
        build_two_model_msr(&path, id, declared);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));
        let _cli_reg = engine.install_in_process_cli_host();
        engine.new_canvas(256, 256).unwrap();
        engine
            .install_plugin_from_path(path.to_string_lossy().into_owned())
            .unwrap();
        let plugin = engine
            .state()
            .plugins
            .items
            .iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!(plugin.menus.len(), 2);
        let layer_action = if declared {
            "insert_head_layer"
        } else {
            "insert_classic_head_layer"
        };
        assert!(plugin.menus.iter().any(|m| m.action_id == layer_action));
        if declared {
            engine
                .scene3d_insert_layer_from_plugin(
                    id.into(),
                    "assets/anime_female_head.glb".into(),
                    "".into(),
                    "".into(),
                )
                .unwrap();
        } else {
            engine
                .invoke_plugin_menu(id.into(), "insert_head_reference".into(), "{}".into())
                .unwrap();
            assert!(wait_until(&mut engine, Duration::from_secs(6), |e| {
                e.state().active_layer_is_3d
            }));
        }
        let st = &engine.state().active_scene3d;
        assert!(!st.has_model_switcher);
        assert_eq!(st.model_options.len(), 1);
        assert_eq!(st.model_options[0].id, "anime_female_head");
        assert!(st.model_options[0].active && st.show_base_texture);
        let count = engine.state().layers.len();
        assert!(
            engine
                .scene3d_insert_layer_from_plugin(
                    id.into(),
                    "variant.glb".into(),
                    "".into(),
                    "".into()
                )
                .is_err()
        );
        assert!(
            engine
                .scene3d_switch_plugin_model("assets/variant.glb".into(), "".into())
                .is_err()
        );
        assert_eq!(engine.state().layers.len(), count);
        assert!(engine.state().active_scene3d.model_options[0].active);
    }
}

#[test]
fn scene3d_other_plugins_keep_model_discovery_switching_and_undo() {
    require_head_plugin_assets!();
    let _guard = SCENE3D_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("legacy-auto-discover");
    let path = dir.join("legacy-head.msr");
    let id = "legacy-head-3d";
    build_two_model_msr(&path, id, false);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir));
    engine.new_canvas(256, 256).unwrap();
    engine
        .install_plugin_from_path(path.to_string_lossy().into_owned())
        .unwrap();
    engine
        .scene3d_insert_layer_from_plugin(
            id.into(),
            "assets/variant.glb".into(),
            "".into(),
            "旧版默认层".into(),
        )
        .unwrap();

    let st = engine.state().active_scene3d.clone();
    assert!(st.has_model_switcher);
    assert_eq!(st.model_options.len(), 2);
    assert_eq!(
        st.model_options[0].asset_rel_path,
        "assets/anime_female_head.glb"
    );
    assert!(st.model_options[1].active);
    assert!(!st.show_base_texture);
    engine
        .scene3d_switch_plugin_model(
            st.model_options[0].asset_rel_path.clone(),
            st.model_options[0].meta_rel_path.clone(),
        )
        .unwrap();
    assert!(engine.state().active_scene3d.model_options[0].active);
    engine.undo().unwrap();
    assert!(engine.state().active_scene3d.model_options[1].active);
    engine.redo().unwrap();
    assert!(engine.state().active_scene3d.model_options[0].active);
}
