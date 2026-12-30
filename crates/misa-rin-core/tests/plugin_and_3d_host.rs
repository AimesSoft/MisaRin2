use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use misa_rin_core::{
    MisaRinEngine, mem_images, misarin_bridge_card_drag, misarin_bridge_card_focus,
    misarin_bridge_viewport3d_copy_bgra_premul, misarin_bridge_viewport3d_copy_rgba,
    misarin_bridge_viewport3d_orbit, misarin_bridge_viewport3d_pan,
    misarin_bridge_viewport3d_pointer, misarin_bridge_viewport3d_reset,
    misarin_bridge_viewport3d_resize, misarin_bridge_viewport3d_revision,
    misarin_bridge_viewport3d_roll, misarin_bridge_viewport3d_zoom, native_bridge,
};
use misa_rin_protocol::misarin::{
    AnimePoseBakeResolution, AnimePoseCameraPreset, AnimePoseLightingPreset, AnimePoseRenderMode,
    BakePreset, BakeResolution, BedrockModelKind, CanvasCommands, CreativeCommands,
    CubeExportFormat, CubeMaterialMode, DialogKind, Engine, PluginSource, SystemCommands,
    WorkspaceCommands,
};

static PLUGIN_TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("misarin2-plugin3d-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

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

fn plugin_fixture_dir(id: &str) -> PathBuf {
    let local = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plugins")
        .join(id);
    if local.is_dir() {
        return local;
    }
    let repo = std::env::var("MISARIN_PLUGIN_REPO")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../misarin2_plugin")
        });
    repo.join("plugins").join(id)
}

fn pack_dir_to_msr(src_dir: &std::path::Path, out_msr: &std::path::Path) {
    let file = fs::File::create(out_msr).unwrap();
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    fn add_rec(
        root: &std::path::Path,
        dir: &std::path::Path,
        zw: &mut zip::ZipWriter<fs::File>,
        opts: zip::write::SimpleFileOptions,
    ) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                add_rec(root, &path, zw, opts);
            } else if path.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                zw.start_file(rel, opts).unwrap();
                zw.write_all(&fs::read(&path).unwrap()).unwrap();
            }
        }
    }
    add_rec(src_dir, src_dir, &mut zw, opts);
    zw.finish().unwrap();
}

#[test]
fn plugin_discovery_icons_persistence_and_install_uninstall() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("discovery");

    // 1. Clean startup has 0 bundled plugins; installing official `.msr` packages populates
    //    icons, seamless target_menu slots, and hot-reloads 3D hosts without restart.
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(
            !engine.state().plugins.has_installed_plugins,
            "新安装本体默认不含预装插件"
        );
        assert!(!engine.state().plugins.has_menu_reference);
        assert!(!engine.state().plugins.has_menu_text);

        let bedrock_msr = dir.join("minecraft-bedrock-3d-1.0.0.msr");
        let cube_msr = dir.join("cube-3d-text-1.0.0.msr");
        pack_dir_to_msr(&plugin_fixture_dir("minecraft-bedrock-3d"), &bedrock_msr);
        pack_dir_to_msr(&plugin_fixture_dir("cube-3d-text"), &cube_msr);

        engine
            .install_plugin_from_path(bedrock_msr.to_string_lossy().into_owned())
            .unwrap();
        engine
            .install_plugin_from_path(cube_msr.to_string_lossy().into_owned())
            .unwrap();

        let plugins = &engine.state().plugins;
        assert!(plugins.has_installed_plugins);
        assert_eq!(plugins.items.len(), 2);

        let bedrock = plugins
            .items
            .iter()
            .find(|p| p.id == "minecraft-bedrock-3d")
            .expect("minecraft-bedrock-3d 应存在");
        assert_eq!(bedrock.source, PluginSource::User);
        assert!(bedrock.enabled);
        assert!(!mem_images::is_blank_placeholder(&bedrock.icon_url));
        let icon_png = bern::files::read_served(&bedrock.icon_url.url)
            .expect("minecraft-bedrock-3d SVG 图标应光栅化为 PNG 并注册到 mem_images");
        assert!(icon_png.starts_with(b"\x89PNG"));

        let cube = plugins
            .items
            .iter()
            .find(|p| p.id == "cube-3d-text")
            .expect("cube-3d-text 应存在");
        assert_eq!(cube.source, PluginSource::User);
        assert!(cube.enabled);
        let cube_icon = bern::files::read_served(&cube.icon_url.url)
            .expect("cube-3d-text SVG 图标应光栅化为 PNG 并注册到 mem_images");
        assert!(cube_icon.starts_with(b"\x89PNG"));

        // Verify seamless menu slot integration (reference + text, NEVER dumped in "plugins")
        assert!(
            plugins.has_menu_reference,
            "MC 3D 插件应集成到参考图像菜单与面板"
        );
        assert!(
            plugins.has_menu_text,
            "3D 艺术字插件应集成到文本工具栏与工具菜单"
        );
        assert!(
            plugins
                .enabled_menus
                .iter()
                .all(|m| m.target_menu != "plugins"),
            "任何插件都不应塞入「插件」菜单"
        );
        assert!(
            plugins
                .enabled_menus
                .iter()
                .any(|m| m.plugin_id == "minecraft-bedrock-3d"
                    && m.action_id == "open_steve"
                    && m.target_menu == "reference")
        );
        assert!(
            plugins
                .enabled_menus
                .iter()
                .any(|m| m.plugin_id == "cube-3d-text"
                    && m.action_id == "open_cube3d"
                    && m.target_menu == "text")
        );

        // 2. Disable plugin -> immediately removed from enabled_menus & persisted to plugins_state.json
        //    without modifying .rinconfig.
        engine
            .set_plugin_enabled("cube-3d-text".into(), false)
            .unwrap();
        assert!(!engine.state().plugins.has_menu_text);
        assert!(
            !engine
                .state()
                .plugins
                .enabled_menus
                .iter()
                .any(|m| m.plugin_id == "cube-3d-text")
        );
        let state_file = dir.join("plugins_state.json");
        assert!(state_file.is_file(), "应持久化到 plugins_state.json");
        assert!(
            !dir.join("app_preferences.rinconfig").is_file(),
            "切换插件开关不应修改 .rinconfig"
        );

        // 3. Install user plugin from .zip archive & verify path traversal protection.
        let bad_zip_path = dir.join("traversal.mrplugin");
        {
            let file = fs::File::create(&bad_zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        assert!(
            engine
                .install_plugin_from_path(bad_zip_path.to_string_lossy().into_owned())
                .is_err(),
            "含路径穿越 .. 的插件包必须被拒绝"
        );

        let good_zip_path = dir.join("sample-plugin.mrplugin");
        {
            let file = fs::File::create(&good_zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("sample-ext/plugin.json", opts).unwrap();
            zw.write_all(
                r#"{
                  "schema_version": 1,
                  "id": "sample-ext",
                  "title": "示例外部插件",
                  "description": "ZIP 安装测试",
                  "version": "0.1.0",
                  "author": "Tester",
                  "icon": "icon.svg",
                  "entry": "main.js",
                  "default_enabled": true,
                  "permissions": ["ui.floating_card"],
                  "menus": [{ "id": "ping", "label": "打开测试卡片" }]
                }"#
                .as_bytes(),
            )
            .unwrap();
            zw.start_file("sample-ext/icon.svg", opts).unwrap();
            zw.write_all(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" fill="#44aaee"/></svg>"##
                    .as_bytes(),
            )
            .unwrap();
            zw.start_file("sample-ext/main.js", opts).unwrap();
            zw.write_all(
                br#"globalThis.__misarinPlugins = globalThis.__misarinPlugins || {};
globalThis.__misarinPlugins["sample-ext"] = {
  async onMenuAction(actionId) { return { ok: true, actionId }; }
};"#,
            )
            .unwrap();
            zw.finish().unwrap();
        }
        engine
            .install_plugin_from_path(good_zip_path.to_string_lossy().into_owned())
            .unwrap();
        let installed = engine
            .state()
            .plugins
            .items
            .iter()
            .find(|p| p.id == "sample-ext")
            .expect("ZIP 安装的用户插件应出现在列表中");
        assert_eq!(installed.source, PluginSource::User);
        assert!(installed.enabled);
        assert!(!mem_images::is_blank_placeholder(&installed.icon_url));
        assert!(
            engine.state().plugins.has_menu_tools
                && engine
                    .state()
                    .plugins
                    .enabled_menus
                    .iter()
                    .all(|m| m.target_menu != "plugins"),
            "未指定 target_menu 的插件应无缝归入「工具」菜单，而非「插件」菜单"
        );

        // Uninstall user plugin cleanly.
        engine.uninstall_plugin("sample-ext".into()).unwrap();
        assert!(
            !engine
                .state()
                .plugins
                .items
                .iter()
                .any(|p| p.id == "sample-ext")
        );
    }

    // 4. Restart engine with same user_data_dir: disabled state of cube-3d-text persists.
    {
        let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let cube = engine
            .state()
            .plugins
            .items
            .iter()
            .find(|p| p.id == "cube-3d-text")
            .unwrap();
        assert!(
            !cube.enabled,
            "重启后插件禁用状态应从 plugins_state.json 恢复"
        );
        assert!(
            !engine
                .state()
                .plugins
                .enabled_menus
                .iter()
                .any(|m| m.plugin_id == "cube-3d-text")
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn external_js_plugins_drive_host3d_cards_live_texture_sync_zero_copy_ffi_and_async_bake() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("js_host3d");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .install_plugin_from_path(
            plugin_fixture_dir("minecraft-bedrock-3d")
                .to_string_lossy()
                .into_owned(),
        )
        .unwrap();
    engine
        .install_plugin_from_path(
            plugin_fixture_dir("cube-3d-text")
                .to_string_lossy()
                .into_owned(),
        )
        .unwrap();
    engine.bind_native_bridge();
    let _cli_reg = engine.install_in_process_cli_host();

    engine
        .new_canvas_with_options("MC皮肤".into(), 64, 64, 0xFF22_55CCu32 as i64)
        .unwrap();

    // 1. Invoke external JS plugin `minecraft-bedrock-3d` via Boa 0.22 to open Steve + Alex + Cube cards.
    engine
        .invoke_plugin_menu(
            "minecraft-bedrock-3d".into(),
            "open_steve".into(),
            "{}".into(),
        )
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(6), |e| {
            e.state().plugins.floating_cards.len() == 1
                && e.state().plugins.floating_cards[0].viewport_revision > 0
        }),
        "外部 JS 插件应经 Boa + bern.cli 打开 Steve 悬浮卡片并完成首次 3D 渲染"
    );

    engine
        .invoke_plugin_menu(
            "minecraft-bedrock-3d".into(),
            "open_alex".into(),
            "{}".into(),
        )
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(6), |e| {
            e.state().plugins.floating_cards.len() == 2
                && e.state()
                    .plugins
                    .floating_cards
                    .iter()
                    .all(|c| c.viewport_revision > 0)
        }),
        "多开第 2 张 Alex 悬浮卡片应独立渲染"
    );

    // Check +28px cascade offset & z-order focus + C FFI drag.
    let card1 = engine.state().plugins.floating_cards[0].clone();
    let card2 = engine.state().plugins.floating_cards[1].clone();
    assert!((card2.x - card1.x - 28.0).abs() < 1e-6);
    assert!((card2.y - card1.y - 28.0).abs() < 1e-6);
    assert!(card2.z_order > card1.z_order);

    assert_eq!(
        misarin_bridge_card_focus(card1.id.as_ptr(), card1.id.len()),
        1
    );
    assert_eq!(
        misarin_bridge_card_drag(card1.id.as_ptr(), card1.id.len(), 45.0, 30.0),
        1
    );
    engine.wake();
    let card1_after = engine
        .state()
        .plugins
        .floating_cards
        .iter()
        .find(|c| c.id == card1.id)
        .unwrap()
        .clone();
    let card2_after = engine
        .state()
        .plugins
        .floating_cards
        .iter()
        .find(|c| c.id == card2.id)
        .unwrap()
        .clone();
    assert!(
        card1_after.z_order > card2_after.z_order,
        "点击聚焦应置顶卡片"
    );
    assert!((card1_after.x - (card1.x + 45.0)).abs() < 1e-6);
    assert!((card1_after.y - (card1.y + 30.0)).abs() < 1e-6);

    // 2. Zero-copy C FFI viewport3d frame read (RGBA8 & Premul BGRA8) + orbit / zoom / reset / resize.
    let vp_id = card1.viewport_id.clone();
    let rev1 = misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len());
    assert!(rev1 > 0);

    let mut w = 0u32;
    let mut h = 0u32;
    let probe = misarin_bridge_viewport3d_copy_rgba(
        vp_id.as_ptr(),
        vp_id.len(),
        std::ptr::null_mut(),
        0,
        &mut w,
        &mut h,
    );
    assert!(probe < 0 && w >= 64 && h >= 64);
    let required = (-probe) as usize;
    let mut rgba_before = vec![0u8; required];
    let written = misarin_bridge_viewport3d_copy_rgba(
        vp_id.as_ptr(),
        vp_id.len(),
        rgba_before.as_mut_ptr(),
        rgba_before.len(),
        &mut w,
        &mut h,
    );
    assert_eq!(written as usize, required);

    let mut bgra = vec![0u8; required];
    let bgra_written = misarin_bridge_viewport3d_copy_bgra_premul(
        vp_id.as_ptr(),
        vp_id.len(),
        bgra.as_mut_ptr(),
        bgra.len(),
        &mut w,
        &mut h,
    );
    assert_eq!(bgra_written as usize, required);
    // Verify channel swap on opaque pixels (B <-> R).
    if rgba_before[3] == 255 {
        assert_eq!(bgra[0], rgba_before[2]);
        assert_eq!(bgra[1], rgba_before[1]);
        assert_eq!(bgra[2], rgba_before[0]);
        assert_eq!(bgra[3], 255);
    }

    assert_eq!(
        misarin_bridge_viewport3d_orbit(vp_id.as_ptr(), vp_id.len(), 35.0, -10.0),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_zoom(vp_id.as_ptr(), vp_id.len(), 1.25),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_resize(vp_id.as_ptr(), vp_id.len(), 320, 280),
        1
    );
    assert!(
        wait_until(&mut engine, Duration::from_secs(6), |_| {
            let f = native_bridge::read_viewport3d_frame(&vp_id);
            f.is_some_and(|frame| {
                frame.revision > rev1 && frame.width == 320 && frame.height == 280
            })
        }),
        "orbit/zoom/resize 应异步刷新零拷贝 3D 帧缓冲"
    );

    let rev_before_reset = misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len());
    assert_eq!(
        misarin_bridge_viewport3d_reset(vp_id.as_ptr(), vp_id.len()),
        1
    );
    assert!(wait_until(&mut engine, Duration::from_secs(6), |_| {
        misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len()) > rev_before_reset
    }));

    // 3. Live canvas painting -> automatic 3D skin texture sync!
    let frame_before_paint = native_bridge::read_viewport3d_frame(&vp_id).unwrap();
    let rev_before_paint = frame_before_paint.revision;
    let active_layer_id = engine.state().selected_layer_id.clone();
    engine.set_primary_color_hex("#FF2233".into()).unwrap();
    engine.fill_layer(active_layer_id).unwrap();

    assert!(
        wait_until(&mut engine, Duration::from_secs(6), |_| {
            misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len()) > rev_before_paint
        }),
        "画布像素修改后，打开的 Bedrock 3D 悬浮卡片贴图应自动异步重绘"
    );
    let frame_after_paint = native_bridge::read_viewport3d_frame(&vp_id).unwrap();
    assert_ne!(
        *frame_before_paint.rgba, *frame_after_paint.rgba,
        "画布改为亮红色后，3D 皮肤渲染帧像素必须随之变化"
    );

    // 4. Card actions via external JS `onCardAction`: SixView locks orbit, Actions modal, Bake modal + async insert to canvas!
    engine
        .plugin_card_action(card1.id.clone(), "toggle_six_view".into())
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(5), |e| {
            e.state()
                .plugins
                .floating_cards
                .iter()
                .find(|c| c.id == card1.id)
                .is_some_and(|c| c.show_six_view_labels)
        }),
        "点击六视图按钮应经插件 JS 切换到六视图模式"
    );
    assert_eq!(
        misarin_bridge_viewport3d_orbit(vp_id.as_ptr(), vp_id.len(), 20.0, 5.0),
        0,
        "六视图模式下应锁定旋转手势"
    );

    // Open Actions modal via JS `onCardAction` and select an animation.
    engine
        .plugin_card_action(card1.id.clone(), "actions".into())
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(5), |e| {
            e.state().active_dialog == DialogKind::BedrockActions
                && e.state().bedrock_actions.viewport_revision > 0
        }),
        "动作弹窗打开后应自动渲染独立 3D 预览"
    );
    engine
        .host3d_bedrock_actions_set_filter("芳文跳".into(), "all".into())
        .unwrap();
    assert!(
        engine
            .state()
            .bedrock_actions
            .filtered_animations
            .iter()
            .any(|a| a.name == "animation.dfsteve_armor.houbunjump_pose"
                && a.display_name == "芳文跳"),
        "动作搜索应支持按中文显示名（如 芳文跳）过滤"
    );
    engine
        .host3d_bedrock_actions_set_filter("walk".into(), "dynamic".into())
        .unwrap();
    assert!(
        engine
            .state()
            .bedrock_actions
            .filtered_animations
            .iter()
            .all(|a| a.is_dynamic && a.name.to_ascii_lowercase().contains("walk"))
    );

    // Open Bake modal via JS `onCardAction` -> immediate async bake preview + insert to canvas layer!
    engine
        .plugin_card_action(card1.id.clone(), "bake".into())
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(10), |e| {
            e.state().active_dialog == DialogKind::BedrockBake
                && e.state().bedrock.bake.viewport_revision > 0
        }),
        "打开烘焙弹窗应立即异步渲染烘焙视口，不再空白"
    );

    // Set fast custom 128x96 resolution and insert bake output as a new canvas layer asynchronously.
    engine
        .set_bedrock_bake_params(
            BakePreset::Normal,
            12.0,
            true,
            false,
            false,
            true,
            true,
            1.0,
            1.0,
            BakeResolution::Custom,
            128,
            96,
        )
        .unwrap();
    let hour_before = engine.state().bedrock.bake.time_hours;
    engine.host3d_bedrock_bake_step_time(0.5).unwrap();
    assert!((engine.state().bedrock.bake.time_hours - (hour_before + 1.0)).abs() < 1e-6);

    let layers_before = engine.state().layers.len();
    engine.host3d_bedrock_bake_insert_to_canvas().unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(10), |e| {
            e.state().layers.len() == layers_before + 1
        }),
        "烘焙结果应异步插入当前画布成为新图层"
    );
    assert_eq!(engine.state().layers[0].name, "Bedrock 3D 烘焙");

    // 5. Disabling plugin immediately tears down its cards, 3D viewports & active modal.
    engine
        .set_plugin_enabled("minecraft-bedrock-3d".into(), false)
        .unwrap();
    assert!(engine.state().plugins.floating_cards.is_empty());
    assert_eq!(engine.state().active_dialog, DialogKind::None);
    assert_eq!(
        misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len()),
        0
    );

    // 6. Invoke external JS plugin `cube-3d-text` via Boa 0.22 + test output_size, fov, export_format & texture path.
    engine
        .invoke_plugin_menu("cube-3d-text".into(), "open_cube3d".into(), "{}".into())
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(8), |e| {
            e.state().active_dialog == DialogKind::Cube3dText
                && e.state().cube3d.viewport_revision > 0
        }),
        "cube-3d-text 外部 JS 插件应打开 3D 艺术字弹窗并渲染零拷贝视口"
    );
    assert_eq!(engine.state().cube3d.viewport_id, "cube3d:preview");
    assert_eq!(engine.state().cube3d.output_width, 1600);
    assert_eq!(engine.state().cube3d.output_height, 900);
    assert!((engine.state().cube3d.fov_deg - 35.0).abs() < 1e-6);

    engine.cube3d_set_output_size(800, 450).unwrap();
    assert_eq!(engine.state().cube3d.output_width, 800);
    assert_eq!(engine.state().cube3d.output_height, 450);

    engine
        .cube3d_set_export_format(CubeExportFormat::Glb)
        .unwrap();
    assert_eq!(
        engine.state().cube3d.suggested_export_name,
        "cube_3d_text.glb"
    );
    engine
        .cube3d_set_export_format(CubeExportFormat::Obj)
        .unwrap();
    assert_eq!(
        engine.state().cube3d.suggested_export_name,
        "cube_3d_text.obj"
    );

    let cube_rev_before =
        misarin_bridge_viewport3d_revision(b"cube3d:preview".as_ptr(), b"cube3d:preview".len());
    engine.cube3d_set_fov(0.0).unwrap();
    assert!(wait_until(&mut engine, Duration::from_secs(6), |_| {
        misarin_bridge_viewport3d_revision(b"cube3d:preview".as_ptr(), b"cube3d:preview".len())
            > cube_rev_before
    }));

    engine
        .cube3d_set_active_face_texture_path("custom_tex.png".into())
        .unwrap();
    assert_eq!(
        engine.state().cube3d.active_face_slot.mode,
        CubeMaterialMode::Texture
    );
    assert_eq!(
        engine.state().cube3d.active_face_slot.texture_path,
        "custom_tex.png"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bedrock_cube_card_hides_actions_and_disables_six_view() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("cube_card");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine
        .host3d_open_bedrock_card(BedrockModelKind::Cube, String::new())
        .unwrap();
    assert_eq!(engine.state().plugins.floating_cards.len(), 1);
    let card = &engine.state().plugins.floating_cards[0];
    assert!(
        !card.actions.iter().any(|a| a.id == "actions"),
        "方块模型卡片应隐藏动作按钮"
    );
    let six = card
        .actions
        .iter()
        .find(|a| a.id == "toggle_six_view")
        .expect("应保留六视图按钮但置为禁用");
    assert!(!six.enabled, "方块模型卡片的六视图按钮应禁用");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn host3d_viewport_resize_allows_hidpi_bounds_and_has_no_4px_deadzone() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("host3d_hidpi_resize");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine
        .install_plugin_from_path(
            plugin_fixture_dir("minecraft-bedrock-3d")
                .to_string_lossy()
                .into_owned(),
        )
        .unwrap();

    engine
        .host3d_open_bedrock_card(BedrockModelKind::Steve, String::new())
        .unwrap();
    let vp_id = engine.state().plugins.floating_cards[0].viewport_id.clone();

    // 1. HiDPI sizes > 1024 up to 1600 must be honored without clamping at 1024,
    //    and exact same dimensions return 0 while a 1px delta returns 1 (no 4px deadzone).
    let rev_before_1200 = misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len());
    assert_eq!(
        misarin_bridge_viewport3d_resize(vp_id.as_ptr(), vp_id.len(), 1200, 900),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_resize(vp_id.as_ptr(), vp_id.len(), 1200, 900),
        0,
        "identical viewport dimensions should be skipped"
    );
    assert!(wait_until(&mut engine, Duration::from_secs(6), |_| {
        let rev = misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len());
        let (w, h) = match native_bridge::copy_viewport3d_rgba(&vp_id, &mut []) {
            Ok((w, h, _, _)) | Err((w, h, _, _)) => (w, h),
        };
        rev > rev_before_1200 && (w, h) == (1200, 900)
    }));
    let (rw, rh) = match native_bridge::copy_viewport3d_rgba(&vp_id, &mut []) {
        Ok((w, h, _, _)) | Err((w, h, _, _)) => (w, h),
    };
    assert_eq!((rw, rh), (1200, 900));

    let rev_before_1px = misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len());
    assert_eq!(
        misarin_bridge_viewport3d_resize(vp_id.as_ptr(), vp_id.len(), 1201, 900),
        1,
        "1px width delta must not be swallowed by a 4px resize deadzone"
    );
    assert!(wait_until(&mut engine, Duration::from_secs(6), |_| {
        let rev = misarin_bridge_viewport3d_revision(vp_id.as_ptr(), vp_id.len());
        let (w, h) = match native_bridge::copy_viewport3d_rgba(&vp_id, &mut []) {
            Ok((w, h, _, _)) | Err((w, h, _, _)) => (w, h),
        };
        rev > rev_before_1px && (w, h) == (1201, 900)
    }));
    let (rw2, rh2) = match native_bridge::copy_viewport3d_rgba(&vp_id, &mut []) {
        Ok((w, h, _, _)) | Err((w, h, _, _)) => (w, h),
    };
    assert_eq!((rw2, rh2), (1201, 900));

    // 2. Cube3D viewport also honors 1px/2px delta and HiDPI dimensions > 1024.
    engine.open_dialog(DialogKind::Cube3dText).unwrap();
    let cube_vp = b"cube3d:preview";
    let rev_cube = misarin_bridge_viewport3d_revision(cube_vp.as_ptr(), cube_vp.len());
    assert_eq!(
        misarin_bridge_viewport3d_resize(cube_vp.as_ptr(), cube_vp.len(), 1200, 800),
        1
    );
    assert!(wait_until(&mut engine, Duration::from_secs(6), |_| {
        misarin_bridge_viewport3d_revision(cube_vp.as_ptr(), cube_vp.len()) > rev_cube
    }));
    let rev_cube_1px = misarin_bridge_viewport3d_revision(cube_vp.as_ptr(), cube_vp.len());
    assert_eq!(
        misarin_bridge_viewport3d_resize(cube_vp.as_ptr(), cube_vp.len(), 1202, 801),
        1,
        "cube3d 2px/1px delta must trigger re-render without 4px deadzone"
    );
    assert!(wait_until(&mut engine, Duration::from_secs(6), |_| {
        misarin_bridge_viewport3d_revision(cube_vp.as_ptr(), cube_vp.len()) > rev_cube_1px
    }));

    // 3. bedrock:bake and bedrock:actions also honor 1px resize and > 640 / > 768 bounds up to 1280.
    let bake_vp = b"bedrock:bake";
    assert_eq!(
        misarin_bridge_viewport3d_resize(bake_vp.as_ptr(), bake_vp.len(), 1024, 960),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_resize(bake_vp.as_ptr(), bake_vp.len(), 1025, 960),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_resize(bake_vp.as_ptr(), bake_vp.len(), 1025, 960),
        0
    );

    let act_vp = b"bedrock:actions";
    assert_eq!(
        misarin_bridge_viewport3d_resize(act_vp.as_ptr(), act_vp.len(), 1100, 1000),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_resize(act_vp.as_ptr(), act_vp.len(), 1101, 1000),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_resize(act_vp.as_ptr(), act_vp.len(), 1101, 1000),
        0
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "requires live network access to AimesSoft/misarin2_plugin"]
fn live_plugin_store_fetch_install_and_hot_reload() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("live_store");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine.refresh_plugin_store().unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(30), |e| {
            !e.state().plugins.store_loading && e.state().plugins.store_loaded
        }),
        "商店索引应在 30s 内拉取完成，错误: {}",
        engine.state().plugins.store_error
    );
    assert!(
        engine.state().plugins.store_items.len() >= 2,
        "官方商店应返回至少 2 个插件"
    );

    // Install minecraft-bedrock-3d and cube-3d-text from live store (.msr + SHA-256)
    for id in ["minecraft-bedrock-3d", "cube-3d-text"] {
        engine.install_store_plugin(id.to_string()).unwrap();
        assert!(
            wait_until(&mut engine, Duration::from_secs(60), |e| {
                e.state().plugins.items.iter().any(|p| p.id == id)
            }),
            "在线安装 {id} 应成功，notice={}, store_err={}",
            engine.state().plugins.last_notice,
            engine.state().plugins.store_error
        );
    }

    let plugins = &engine.state().plugins;
    assert!(plugins.has_menu_reference);
    assert!(plugins.has_menu_text);
    assert!(
        plugins
            .enabled_menus
            .iter()
            .all(|m| m.target_menu != "plugins")
    );
    assert!(
        engine.state().bedrock.animations.len() == 42,
        "安装 MC 3D 插件后应立即热重载 42 组内置动作"
    );
    assert!(
        engine.state().cube3d.material_presets.len() >= 18,
        "安装 3D 艺术字插件后应立即热重载 18 套材质预设"
    );
    assert!(
        engine
            .state()
            .cube3d
            .available_fonts
            .iter()
            .any(|f| f == "HYLiLiangHeiJ_Regular"),
        "安装 3D 艺术字插件后应立即热重载中文字体 JSON"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn anime_pose_3d_plugin_preview_lighting_poses_and_bake_to_canvas() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("anime_pose_3d");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    let _cli_reg = engine.install_in_process_cli_host();

    // 1. Package & install anime-pose-3d `.msr` plugin, verify hot-reload loads GLB + reference menu
    let pose_src = plugin_fixture_dir("anime-pose-3d");
    if !pose_src.is_dir() {
        eprintln!(
            "skipping anime_pose_3d_plugin test: plugin repo not found at {}",
            pose_src.display()
        );
        return;
    }
    let msr_path = dir.join("anime-pose-3d-1.0.0.msr");
    pack_dir_to_msr(&pose_src, &msr_path);
    engine
        .install_plugin_from_path(msr_path.to_string_lossy().into_owned())
        .unwrap();
    assert!(
        engine
            .state()
            .plugins
            .items
            .iter()
            .any(|p| p.id == "anime-pose-3d" && p.enabled),
        "安装 anime-pose-3d 后插件应立即启用"
    );
    assert!(engine.state().plugins.has_menu_reference);
    assert!(
        engine.state().anime_pose.model_loaded,
        "安装 anime-pose-3d 后宿主应立即热加载 anime_female_6head.glb"
    );
    assert_eq!(
        engine
            .state()
            .anime_pose
            .poses
            .iter()
            .map(|pose| pose.id.as_str())
            .collect::<Vec<_>>(),
        [
            "stand_natural",
            "t_pose",
            "balance_001",
            "w_sit_002",
            "feet_together_003",
            "hands_on_hips_004",
        ],
        "两种基础姿势之后应按编号列出展臂后点地、鸭子坐、正面并脚和双手叉腰"
    );

    assert!(
        engine
            .state()
            .plugins
            .enabled_menus
            .iter()
            .any(|m| m.plugin_id == "anime-pose-3d" && m.action_id == "open_studio"),
        "插件应注册参考菜单项 open_studio"
    );
    assert!(
        engine
            .state()
            .plugins
            .enabled_menus
            .iter()
            .any(|m| m.plugin_id == "anime-pose-3d" && m.action_id == "open_floating_card"),
        "插件应注册参考菜单项 open_floating_card"
    );

    let wait_studio_frame_after = |eng: &mut MisaRinEngine, prev_rev: u64| {
        let vp_studio = b"anime_pose:studio";
        assert!(
            wait_until(eng, Duration::from_secs(10), |_| {
                misarin_bridge_viewport3d_revision(vp_studio.as_ptr(), vp_studio.len()) > prev_rev
            }),
            "等待 anime_pose:studio 异步渲染帧更新超时 (prev_rev={prev_rev})"
        );
        native_bridge::read_viewport3d_frame("anime_pose:studio").unwrap()
    };

    // Restart with the installed plugin. Its menus must work before the first
    // studio request, and reopening must not eagerly decode the model.
    drop(_cli_reg);
    drop(engine);
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    let _cli_reg = engine.install_in_process_cli_host();
    assert!(engine.state().plugins.has_menu_reference);
    assert!(!engine.state().anime_pose.model_loaded);
    assert_eq!(engine.state().anime_pose.studio_viewport_revision, 0);

    // 2. Open AnimePoseStudio modal -> renders 3D viewport frame via zero-copy viewport_3d bridge
    engine.host3d_open_anime_pose_studio().unwrap();
    assert!(engine.state().anime_pose.model_loaded);
    assert_eq!(engine.state().active_dialog, DialogKind::AnimePoseStudio);
    assert!(
        wait_until(&mut engine, Duration::from_secs(10), |e| {
            e.state().anime_pose.studio_viewport_revision > 0
        }),
        "打开人偶工作台后应异步渲染首帧 3D 视口"
    );
    let frame_initial = native_bridge::read_viewport3d_frame("anime_pose:studio").unwrap();
    let rev_initial = frame_initial.revision;

    // 旧插件没有臀宽形态键。工作台应提供独立滑块，并以收窄的比例打开。
    let morph_value = |eng: &MisaRinEngine, id: &str| {
        eng.state()
            .anime_pose
            .body_morphs
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .value
    };
    let default_hip = morph_value(&engine, "hip_width");
    assert_eq!(default_hip, -0.6);
    engine
        .host3d_anime_pose_set_body_morph("hip_width".into(), 0.4)
        .unwrap();
    let frame_hip = wait_studio_frame_after(&mut engine, rev_initial);
    assert!(
        frame_initial.rgba != frame_hip.rgba,
        "臀宽变化应触发预览更新"
    );
    assert_eq!(morph_value(&engine, "waist_size"), 0.0);

    // 两段腿围可单独修改，切换姿势后仍保留各自数值。
    let mut last_frame = frame_hip;
    for (id, value) in [("thigh_thickness", 0.8), ("calf_thickness", -0.2)] {
        assert_eq!(morph_value(&engine, id), 0.0);
        engine
            .host3d_anime_pose_set_body_morph(id.into(), value)
            .unwrap();
        let next = wait_studio_frame_after(&mut engine, last_frame.revision);
        assert!(next.rgba != last_frame.rgba, "{id} 没有更新人偶预览");
        last_frame = next;
    }

    // 3. Switch pose, hand presets, per-finger flexible controls, camera preset, lighting preset, orbit, and render mode
    assert!(
        engine.state().anime_pose.hand_presets.len() >= 10,
        "应包含 10 套常用手势预设"
    );
    assert_eq!(engine.state().anime_pose.pose_id, "stand_natural");
    assert_eq!(engine.state().anime_pose.left_hand.preset_id, "relax");
    assert_eq!(engine.state().anime_pose.right_hand.preset_id, "relax");
    engine.host3d_anime_pose_set_pose("t_pose".into()).unwrap();
    assert_eq!(engine.state().anime_pose.pose_id, "t_pose");
    assert_eq!(engine.state().anime_pose.left_hand.preset_id, "flat");
    assert_eq!(engine.state().anime_pose.right_hand.preset_id, "flat");

    let frame_flat_hand = wait_studio_frame_after(&mut engine, last_frame.revision);
    assert!(
        last_frame.rgba != frame_flat_hand.rgba,
        "切换姿势应更新预览"
    );
    engine
        .host3d_anime_pose_set_hand_preset("left".into(), "peace".into())
        .unwrap();
    assert_eq!(engine.state().anime_pose.left_hand.preset_id, "peace");
    assert_eq!(
        engine.state().anime_pose.right_hand.preset_id,
        "flat",
        "单独切换左手手势不应覆盖右手"
    );
    let frame_peace_hand = wait_studio_frame_after(&mut engine, frame_flat_hand.revision);
    assert_ne!(
        *frame_flat_hand.rgba, *frame_peace_hand.rgba,
        "切换左手手势为剪刀手后，3D 预览像素应实时变化"
    );

    engine
        .host3d_anime_pose_set_hand_fingers("both".into(), 0.72, 0.95, 0.98, 0.98, 0.95, -0.2, 0.92)
        .unwrap();
    assert_eq!(engine.state().anime_pose.left_hand.preset_id, "custom");
    assert_eq!(engine.state().anime_pose.right_hand.preset_id, "custom");
    assert!((engine.state().anime_pose.left_hand.index_curl - 0.95).abs() < 1e-6);
    let rev_fingers = wait_studio_frame_after(&mut engine, frame_peace_hand.revision).revision;

    // 3.5 用躯干联动调出前倾姿势，测试胸围预设和重力、聚拢滑块。
    assert_eq!(
        engine
            .state()
            .anime_pose
            .bust_presets
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        [
            "flat",
            "petite",
            "standard",
            "full",
            "voluptuous",
            "exaggerated"
        ]
    );
    engine
        .host3d_anime_pose_set_macro_torso_arch(-100.0)
        .unwrap();
    assert_eq!(engine.state().anime_pose.macro_torso_arch, -100.0);
    let rev_bend = wait_studio_frame_after(&mut engine, rev_fingers).revision;
    engine
        .host3d_anime_pose_set_bust_preset("voluptuous".into())
        .unwrap();
    assert_eq!(engine.state().anime_pose.bust_preset, "voluptuous");
    assert_eq!(engine.state().anime_pose.bust_size, 1.0);
    assert_eq!(engine.state().anime_pose.bust_gravity, 0.85);
    let rev_before_firm = wait_studio_frame_after(&mut engine, rev_bend).revision;
    engine
        .host3d_anime_pose_set_bust_params(1.0, 0.0, 0.0)
        .unwrap();
    let frame_bend_firm = wait_studio_frame_after(&mut engine, rev_before_firm);
    engine
        .host3d_anime_pose_set_bust_params(1.0, 1.0, 0.2)
        .unwrap();
    assert_eq!(engine.state().anime_pose.bust_preset, "custom");
    let frame_bend_grav = wait_studio_frame_after(&mut engine, frame_bend_firm.revision);
    assert_ne!(
        *frame_bend_firm.rgba, *frame_bend_grav.rgba,
        "俯身前倾姿态下调整重力水球滑块后，3D 预览像素应实时变化"
    );

    // 固定重力和聚拢，确认胸围超过旧上限后仍能连续调节。
    let mut previous = frame_bend_grav;
    for (input, expected) in [(1.5, 1.5), (2.5, 2.0)] {
        engine
            .host3d_anime_pose_set_bust_params(input, 1.0, 0.2)
            .unwrap();
        assert_eq!(engine.state().anime_pose.bust_size, expected);
        let next = wait_studio_frame_after(&mut engine, previous.revision);
        assert!(next.rgba != previous.rgba, "胸围调至 {expected} 应更新预览");
        previous = next;
    }
    engine
        .host3d_anime_pose_set_bust_params(-2.0, 1.0, 0.2)
        .unwrap();
    assert_eq!(engine.state().anime_pose.bust_size, -1.0);
    engine
        .host3d_anime_pose_set_bust_preset("exaggerated".into())
        .unwrap();
    assert_eq!(engine.state().anime_pose.bust_preset, "exaggerated");
    assert_eq!(engine.state().anime_pose.bust_size, 2.0);

    // 3.6 Verify waist_size body morph discovery, live preview diff, rapid non-blocking slider coalescing, and reset
    assert!(
        engine.state().anime_pose.has_extra_body_morphs
            && engine
                .state()
                .anime_pose
                .body_morphs
                .iter()
                .any(|m| m.id == "waist_size"),
        "应从 GLB + meta.json 自动载入 waist_size 腰围调节项"
    );
    engine
        .host3d_anime_pose_set_pose("stand_natural".into())
        .unwrap();
    assert_eq!(engine.state().anime_pose.macro_torso_arch, 0.0);
    assert_eq!(engine.state().anime_pose.left_hand.preset_id, "relax");
    assert_eq!(engine.state().anime_pose.right_hand.preset_id, "relax");
    let rev_before_slim = native_bridge::read_viewport3d_frame("anime_pose:studio")
        .unwrap()
        .revision;
    engine
        .host3d_anime_pose_set_body_morph("waist_size".into(), -1.0)
        .unwrap();
    let frame_waist_slim = wait_studio_frame_after(&mut engine, rev_before_slim);

    // 连续高频拖拽 50 次（模拟 60Hz 连续滑块）：命令线程绝不应被 3D 软件光栅阻塞导致 350ms 回退
    let drag_t0 = Instant::now();
    for step_i in 0..50 {
        let v = -1.0 + (step_i as f64) * 0.04;
        engine
            .host3d_anime_pose_set_body_morph("waist_size".into(), v)
            .unwrap();
    }
    engine
        .host3d_anime_pose_set_body_morph("waist_size".into(), 1.0)
        .unwrap();
    let drag_elapsed = drag_t0.elapsed();
    assert!(
        drag_elapsed < Duration::from_millis(250),
        "50 次连续滑块提交不应阻塞引擎命令线程，实际耗时: {drag_elapsed:?}"
    );
    assert_eq!(morph_value(&engine, "waist_size"), 1.0);
    assert_eq!(morph_value(&engine, "hip_width"), 0.4);
    assert_eq!(morph_value(&engine, "thigh_thickness"), 0.8);
    assert_eq!(morph_value(&engine, "calf_thickness"), -0.2);
    // 拖拽第一笔仍是 -1，异步渲染可能先送来同一宽度的新帧。
    assert!(
        wait_until(&mut engine, Duration::from_secs(10), |_| {
            native_bridge::read_viewport3d_frame("anime_pose:studio").is_some_and(|frame| {
                frame.revision > frame_waist_slim.revision && frame.rgba != frame_waist_slim.rgba
            })
        }),
        "调节腰围滑块（-1.0 -> +1.0）后，3D 预览像素应实时变化"
    );

    let rev_before_reset = native_bridge::read_viewport3d_frame("anime_pose:studio")
        .unwrap()
        .revision;
    engine.host3d_anime_pose_reset_body_shape().unwrap();
    assert_eq!(engine.state().anime_pose.bust_preset, "standard");
    assert_eq!(engine.state().anime_pose.bust_size, 0.0);
    assert_eq!(morph_value(&engine, "waist_size"), 0.0);
    assert_eq!(morph_value(&engine, "hip_width"), default_hip);
    assert_eq!(morph_value(&engine, "thigh_thickness"), 0.0);
    assert_eq!(morph_value(&engine, "calf_thickness"), 0.0);
    // 自然站姿重置体型后应回到初始画面，先等这一帧，避免后续把它当成转动机位的结果。
    assert!(
        wait_until(&mut engine, Duration::from_secs(10), |_| {
            native_bridge::read_viewport3d_frame("anime_pose:studio").is_some_and(|frame| {
                frame.revision > rev_before_reset && frame.rgba == frame_initial.rgba
            })
        }),
        "重置体型后应恢复自然站姿初始预览"
    );

    engine.host3d_anime_pose_set_pose("t_pose".into()).unwrap();
    assert_eq!(engine.state().anime_pose.pose_id, "t_pose");

    engine
        .host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::Face34)
        .unwrap();
    assert_eq!(
        engine.state().anime_pose.camera_preset,
        AnimePoseCameraPreset::Face34
    );

    engine
        .host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Sun)
        .unwrap();
    engine
        .host3d_anime_pose_set_studio_params(17.75, 18.0, 38.0, 28.0, false, 0.45, 0.55, 0.06, 34.0)
        .unwrap();
    assert!(
        engine.state().anime_pose.sun_time_label.contains("17:45"),
        "太阳时间应正确格式化为 17:45 时段标签，实际: {}",
        engine.state().anime_pose.sun_time_label
    );

    engine
        .host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Cel)
        .unwrap();
    let rev_before_orbit = native_bridge::read_viewport3d_frame("anime_pose:studio")
        .unwrap()
        .revision;
    let vp_studio = b"anime_pose:studio";
    assert_eq!(
        misarin_bridge_viewport3d_orbit(vp_studio.as_ptr(), vp_studio.len(), 12.0, -5.0),
        1
    );
    let frame_after = wait_studio_frame_after(&mut engine, rev_before_orbit);
    assert!(frame_after.revision > rev_initial);
    assert_ne!(
        *frame_initial.rgba, *frame_after.rgba,
        "切换姿势/机位/太阳日落光及轨道旋转后，3D 预览帧像素应发生变化"
    );

    let rev_before_pan = frame_after.revision;
    assert_eq!(
        misarin_bridge_viewport3d_pan(vp_studio.as_ptr(), vp_studio.len(), 0.12, -0.08),
        1
    );
    let frame_after_pan = wait_studio_frame_after(&mut engine, rev_before_pan);
    assert_ne!(
        *frame_after.rgba, *frame_after_pan.rgba,
        "平移摄像机后，3D 预览帧像素应发生变化"
    );

    let rev_before_roll = frame_after_pan.revision;
    assert_eq!(
        misarin_bridge_viewport3d_roll(vp_studio.as_ptr(), vp_studio.len(), 25.0),
        1
    );
    let frame_after_roll = wait_studio_frame_after(&mut engine, rev_before_roll);
    assert_ne!(
        *frame_after_pan.rgba, *frame_after_roll.rgba,
        "旋转摄像机后，3D 预览帧像素应发生变化"
    );

    // 4. Open floating reference card & cycle pose / reset camera
    engine.host3d_open_anime_pose_card().unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(10), |e| {
            e.state()
                .plugins
                .floating_cards
                .iter()
                .any(|c| c.plugin_id == "anime-pose-3d" && c.viewport_revision > 0)
        }),
        "应异步打开带实时 3D 视口的二次元人偶悬浮参考卡"
    );
    let card_id = engine
        .state()
        .plugins
        .floating_cards
        .iter()
        .find(|c| c.plugin_id == "anime-pose-3d" && c.viewport_revision > 0)
        .expect("应打开带实时 3D 视口的二次元人偶悬浮参考卡")
        .id
        .clone();
    for (expected, left_hand, right_hand) in [
        ("balance_001", "open", "flat"),
        ("w_sit_002", "hold", "hold"),
        ("feet_together_003", "flat", "flat"),
        ("hands_on_hips_004", "relax", "relax"),
        ("stand_natural", "relax", "relax"),
        ("t_pose", "flat", "flat"),
    ] {
        engine
            .host3d_anime_pose_card_next_pose(card_id.clone())
            .unwrap();
        assert_eq!(engine.state().anime_pose.pose_id, expected);
        assert_eq!(engine.state().anime_pose.left_hand.preset_id, left_hand);
        assert_eq!(engine.state().anime_pose.right_hand.preset_id, right_hand);
    }
    engine.host3d_anime_pose_card_reset_camera(card_id).unwrap();

    // 5. Bake to canvas layer (transparent background) -> inserts new non-empty layer onto active canvas!
    engine
        .new_canvas_with_options("人偶测试画布".into(), 512, 512, 0xFFFF_FFFFu32 as i64)
        .unwrap();
    let layers_before = engine.state().layers.len();
    engine
        .host3d_anime_pose_set_bake_options(true, AnimePoseBakeResolution::Canvas)
        .unwrap();
    engine.host3d_anime_pose_bake_insert_to_canvas().unwrap();
    assert_eq!(
        engine.state().layers.len(),
        layers_before + 1,
        "烘焙到画布后应新增一个图层"
    );
    assert!(
        engine
            .state()
            .layers
            .iter()
            .any(|l| l.name.starts_with("二次元人偶")),
        "新烘焙图层应带有二次元人偶前缀名称"
    );

    // 6. Export transparent PNG file and verify silhouette coverage + transparent background
    let out_png = dir.join("anime_pose_baked.png");
    engine
        .host3d_anime_pose_export_png(out_png.to_string_lossy().to_string())
        .unwrap();
    let png_bytes = fs::read(&out_png).unwrap();
    assert!(
        png_bytes.len() > 2048 && png_bytes.starts_with(b"\x89PNG"),
        "导出 PNG 应为有效图像文件"
    );
    let img = image::load_from_memory(&png_bytes).unwrap().to_rgba8();
    assert_eq!(img.get_pixel(0, 0)[3], 0, "透明背景烘焙时四角应为透明像素");
    let opaque_px = img.pixels().filter(|p| p[3] > 200).count();
    let total_px = (img.width() * img.height()) as usize;
    assert!(
        opaque_px > total_px / 25,
        "烘焙结果应包含完整可见的二次元人偶像素（opaque={opaque_px}/{total_px}）"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn anime_pose_custom_joint_and_hand_survive_restart_and_preset_switch() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("anime-pose-custom");
    let elbow = misa_rin_creative::AnimeCustomPose::bone_index("lowerArmL").unwrap() as i64;
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.host3d_anime_pose_select_bone(elbow).unwrap();
    engine
        .host3d_anime_pose_set_selected_bone_axis(0, -83.0)
        .unwrap();
    engine
        .host3d_anime_pose_set_hand_preset("left".into(), "peace".into())
        .unwrap();
    engine
        .host3d_anime_pose_save_custom_pose("左臂弯曲".into())
        .unwrap();
    let saved_id = engine.state().anime_pose.pose_id.clone();
    drop(engine);

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let state = &engine.state().anime_pose;
    assert_eq!(state.custom_poses.len(), 1);
    assert_eq!(state.custom_poses[0].id, saved_id);
    assert!(state.poses.iter().all(|p| p.id != saved_id));
    engine.host3d_anime_pose_set_pose("t_pose".into()).unwrap();
    engine
        .host3d_anime_pose_apply_custom_pose(saved_id)
        .unwrap();
    engine.host3d_anime_pose_select_bone(elbow).unwrap();
    let restored = &engine.state().anime_pose;
    assert!(restored.is_custom_pose);
    assert_eq!(restored.pose_label, "左臂弯曲");
    assert_eq!(restored.selected_bone_x_deg, -83.0);
    assert_eq!(restored.left_hand.preset_id, "peace");
    assert_eq!(restored.right_hand.preset_id, "relax");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn anime_pose_full_camera_tracks_sitting_and_preserves_manual_views() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("anime-pose-framing");
    let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let shared = engine.shared_core();
    let mut core = shared.lock().unwrap();
    let id = "test-card";
    core.anime_pose_scenes.insert(id.into(), Default::default());
    core.anime_pose_state.active_card_id = id.into();
    let standing = core.anime_pose_studio_target_y;

    core.anime_pose_set_pose("w_sit_002");
    let seated = core.anime_pose_studio_target_y;
    assert!(seated < standing - 0.2);
    assert_eq!(core.anime_pose_scenes[id].target_y, seated);
    core.anime_pose_undo();
    assert_eq!(core.anime_pose_studio_target_y, standing);
    core.anime_pose_redo();
    assert_eq!(core.anime_pose_studio_target_y, seated);

    // 工作台的手动平移不应阻止卡片跟随站姿，反之亦然。
    assert!(core.host3d_viewport_pan("anime_pose:studio", 0.1, 0.0));
    let pan = core.anime_pose_studio_target_x;
    core.anime_pose_card_next_pose(id);
    assert_eq!(core.anime_pose_studio_target_x, pan);
    assert_eq!(core.anime_pose_studio_target_y, seated);
    assert_eq!(core.anime_pose_scenes[id].target_y, standing);
    core.anime_pose_set_camera_preset(AnimePoseCameraPreset::FrontFull);
    assert!(core.host3d_viewport_orbit("anime_pose:card:test-card", 15.0, 0.0));
    core.anime_pose_set_pose("w_sit_002");
    assert_eq!(core.anime_pose_studio_target_y, seated);
    assert_eq!(core.anime_pose_scenes[id].yaw_deg, -15.0);
    assert_eq!(core.anime_pose_scenes[id].target_y, standing);
    core.anime_pose_card_reset_camera(id);
    assert_eq!(core.anime_pose_scenes[id].target_y, seated);
    assert_eq!(core.anime_pose_scenes[id].yaw_deg, 0.0);
    drop(core);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn anime_pose_studio_camera_pan_bridge_and_pan_mode_work() {
    let _guard = PLUGIN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("anime-pose-pan");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    let vp = b"anime_pose:studio";

    assert!(!engine.state().anime_pose.camera_pan_mode);
    assert_eq!(
        misarin_bridge_viewport3d_pan(vp.as_ptr(), vp.len(), 0.15, -0.10),
        1,
        "anime_pose:studio 应支持桥接平移"
    );
    assert_eq!(
        misarin_bridge_viewport3d_pan(vp.as_ptr(), vp.len(), 0.0, 0.0),
        0,
        "零增量平移应返回 0"
    );

    engine.host3d_anime_pose_set_camera_pan_mode(true).unwrap();
    assert!(engine.state().anime_pose.camera_pan_mode);
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp.as_ptr(), vp.len(), 0, 0.40, 0.50, 0, 0),
        1,
        "平移模式下左键按下应直接进入平移拖拽"
    );
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp.as_ptr(), vp.len(), 1, 0.52, 0.38, 0, 0),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp.as_ptr(), vp.len(), 2, 0.52, 0.38, 0, 0),
        1
    );

    engine.host3d_anime_pose_set_camera_pan_mode(false).unwrap();
    assert!(!engine.state().anime_pose.camera_pan_mode);

    assert_eq!(engine.state().anime_pose.roll_deg, 0.0);
    assert_eq!(
        misarin_bridge_viewport3d_roll(vp.as_ptr(), vp.len(), 32.5),
        1,
        "anime_pose:studio 应支持桥接滚转旋转"
    );
    engine.wake();
    assert!((engine.state().anime_pose.roll_deg - 32.5).abs() < 0.2);

    engine.host3d_anime_pose_set_camera_roll(-45.0).unwrap();
    assert!((engine.state().anime_pose.roll_deg + 45.0).abs() < 0.2);

    assert_eq!(misarin_bridge_viewport3d_reset(vp.as_ptr(), vp.len()), 1);
    engine.wake();
    assert_eq!(engine.state().anime_pose.roll_deg, 0.0);

    let _ = fs::remove_dir_all(&dir);
}
