use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use misa_rin_core::{
    MisaRinEngine, misarin_bridge_render_composite_rgba, misarin_bridge_viewport3d_copy_rgba,
    misarin_bridge_viewport3d_orbit, misarin_bridge_viewport3d_pointer,
    misarin_bridge_viewport3d_reset, misarin_bridge_viewport3d_revision,
    misarin_bridge_viewport3d_zoom, native_bridge,
};
use misa_rin_creative::handref::garment::{ViewportProjector, torso};
use misa_rin_protocol::misarin::{
    CreativeCommands, DialogKind, Engine, HandRefBakeResolution, HandRefGarmentKind,
    HandRefHandStyle, HandRefHandsMode, HandRefShadingMode, HandRefShirtFit, HandRefShirtSleeve,
    HandRefSubject, HandRefUpperFigure, HandRefViewportTool, SystemCommands, WorkspaceCommands,
};

static HANDREF_TEST_LOCK: Mutex<()> = Mutex::new(());

const SCRATCH_HAND_GLB: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/hand-right.glb";
const SCRATCH_TASK_MODEL: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/hand_landmarker.task";
const SCRATCH_SELFTEST_JPG: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/selftest-hand.jpg";

fn resolve_hand_glb_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("HANDREF_TEST_HAND_GLB") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plugins/handref-3d/assets/hand-right.glb");
    if fixture.is_file() {
        return Some(fixture);
    }
    let scratch = PathBuf::from(SCRATCH_HAND_GLB);
    scratch.is_file().then_some(scratch)
}

fn resolve_optional_file(env_key: &str, fallback: &str) -> Option<PathBuf> {
    if let Ok(p) = std::env::var(env_key) {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let fb = PathBuf::from(fallback);
    fb.is_file().then_some(fb)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("misarin2-handref-{tag}-{}", std::process::id()));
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

fn wait_viewport_frame_after(
    engine: &mut MisaRinEngine,
    viewport_id: &str,
    prev_rev: u64,
) -> native_bridge::Viewport3dFrame {
    let ok = wait_until(engine, Duration::from_secs(12), |_| {
        native_bridge::viewport3d_revision(viewport_id) > prev_rev
    });
    assert!(
        ok,
        "timeout waiting for viewport `{viewport_id}` frame > rev {prev_rev}"
    );
    native_bridge::read_viewport3d_frame(viewport_id).expect("viewport frame present")
}

fn pack_handref_test_msr(out_msr: &Path, hand_glb_bytes: &[u8]) {
    let file = fs::File::create(out_msr).unwrap();
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();

    let manifest = serde_json::json!({
        "id": "handref-3d",
        "name": "手部与服装 3D 参考",
        "name_en": "HandRef 3D Studio",
        "version": "1.0.0",
        "author": "MisaRin2",
        "description": "3D 手部、照片识手与服装褶皱参考",
        "entry": "main.js",
        "icon": "assets/icon.svg",
        "permissions": [
            "host3d.handref",
            "ui.floating_card",
            "ui.modal",
            "canvas.insert_layer",
            "file.save",
            "file.pick"
        ],
        "menus": [
            {
                "id": "open_studio",
                "label": "手部与服装 3D 参考工作台",
                "label_en": "HandRef 3D Studio",
                "target_menu": "reference"
            },
            {
                "id": "open_card",
                "label": "手部 3D 悬浮参考窗",
                "label_en": "HandRef Floating Card",
                "target_menu": "reference"
            }
        ]
    });

    let main_js = r#"
const PLUGIN_ID = "handref-3d";

async function onMenuAction(actionId, payload) {
  if (actionId === "open_card") {
    return await bern.cli("misarin.host3d_handref_open_card", {
      subject: (payload && payload.subject) || "",
    });
  }
  return await bern.cli("misarin.host3d_handref_open_studio", {
    subject: (payload && payload.subject) || "",
  });
}

async function onCardAction(cardId, actionId, _payload) {
  switch (actionId) {
    case "cycle_shading":
      return await bern.cli("misarin.host3d_handref_card_cycle_shading", { card_id: cardId });
    case "open_studio":
      return await bern.cli("misarin.host3d_handref_card_open_studio", { card_id: cardId });
    case "bake":
      return await bern.cli("misarin.host3d_handref_card_bake_to_canvas", { card_id: cardId });
    case "reset_camera":
      return await bern.cli("misarin.host3d_viewport_reset", {
        viewport_id: `handref:card:${cardId}`,
      });
    case "close":
      return await bern.cli("misarin.plugin_close_floating_card", { card_id: cardId });
    default:
      return { ok: false, error: `Unknown card action: ${actionId}` };
  }
}

globalThis.__misarinPlugins = globalThis.__misarinPlugins || {};
globalThis.__misarinPlugins[PLUGIN_ID] = { onMenuAction, onCardAction };
"#;

    let icon_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="12" fill="#2d6cdf"/><circle cx="32" cy="32" r="16" fill="#fff"/></svg>"##;

    zw.start_file("plugin.json", opts).unwrap();
    zw.write_all(serde_json::to_string_pretty(&manifest).unwrap().as_bytes())
        .unwrap();
    zw.start_file("main.js", opts).unwrap();
    zw.write_all(main_js.as_bytes()).unwrap();
    zw.start_file("assets/icon.svg", opts).unwrap();
    zw.write_all(icon_svg.as_bytes()).unwrap();
    zw.start_file("assets/hand-right.glb", opts).unwrap();
    zw.write_all(hand_glb_bytes).unwrap();
    zw.finish().unwrap();
}

fn read_canvas_composite_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0u8; (width * height * 4) as usize];
    let mut out_w = 0u32;
    let mut out_h = 0u32;
    let mut out_rev = 0u64;
    let written = misarin_bridge_render_composite_rgba(
        out.as_mut_ptr(),
        out.len(),
        &mut out_w,
        &mut out_h,
        &mut out_rev,
    );
    assert_eq!(written as usize, out.len(), "composite rgba read failed");
    assert_eq!((out_w, out_h), (width, height));
    out
}

#[test]
fn handref_plugin_end_to_end_m1_m2_m3_and_transparent_baking() {
    let _guard = HANDREF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(hand_glb_path) = resolve_hand_glb_path() else {
        panic!("missing hand-right.glb fixture");
    };
    let hand_glb_bytes = fs::read(&hand_glb_path).expect("read hand-right.glb");

    let dir = temp_dir("e2e");
    let msr_path = dir.join("handref-3d-1.0.0.msr");
    pack_handref_test_msr(&msr_path, &hand_glb_bytes);

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    let _cli_reg = engine.install_in_process_cli_host();

    // 1. 安装临时打包的 handref-3d 插件包并打开工作台
    engine
        .install_plugin_from_path(msr_path.to_string_lossy().into_owned())
        .expect("install handref-3d .msr");
    assert!(
        engine
            .state()
            .plugins
            .items
            .iter()
            .any(|p| p.id == "handref-3d" && p.enabled),
        "handref-3d 插件应成功安装并启用"
    );

    engine
        .invoke_plugin_menu("handref-3d".into(), "open_studio".into(), "{}".into())
        .expect("open studio via plugin menu");
    assert!(
        wait_until(&mut engine, Duration::from_secs(8), |e| {
            e.state().active_dialog == DialogKind::HandRefStudio
        }),
        "JS 插件菜单应经 bern.cli 打开 HandRefStudio，实际状态: {:?}",
        engine.state().active_dialog
    );
    assert!(
        engine.state().handref.model_loaded,
        "hand-right.glb 应从插件包成功加载"
    );
    assert_eq!(engine.state().handref.hand_presets.len(), 16);
    assert_eq!(engine.state().handref.hand_dof_sliders.len(), 23);
    assert!(
        !engine.state().handref.bake_include_bg,
        "A1 默认烘焙应为透明底（bake_include_bg == false）"
    );

    // 2. 切换手部样式 / 预设 / 关节角，校验工作台渲染非空帧
    let frame0 = wait_viewport_frame_after(&mut engine, "handref:studio", 0);
    assert!(frame0.width >= 128 && frame0.height >= 128);
    assert_eq!(
        frame0.rgba.len(),
        (frame0.width * frame0.height * 4) as usize
    );

    // 验证 C ABI 拷贝接口可用
    let vp_studio = b"handref:studio";
    assert!(
        misarin_bridge_viewport3d_revision(vp_studio.as_ptr(), vp_studio.len()) >= frame0.revision
    );
    let mut copy_buf = vec![0u8; frame0.rgba.len()];
    let mut cw = 0u32;
    let mut ch = 0u32;
    let copied = misarin_bridge_viewport3d_copy_rgba(
        vp_studio.as_ptr(),
        vp_studio.len(),
        copy_buf.as_mut_ptr(),
        copy_buf.len(),
        &mut cw,
        &mut ch,
    );
    assert_eq!(copied as usize, frame0.rgba.len());
    assert_eq!((cw, ch), (frame0.width, frame0.height));

    engine
        .host3d_handref_set_hand_style(HandRefHandStyle::Planar)
        .unwrap();
    let frame_planar = wait_viewport_frame_after(&mut engine, "handref:studio", frame0.revision);
    assert_ne!(
        *frame0.rgba, *frame_planar.rgba,
        "切换体块分面风格后帧像素应变化"
    );

    engine
        .host3d_handref_set_hand_style(HandRefHandStyle::Doll)
        .unwrap();
    let frame_doll =
        wait_viewport_frame_after(&mut engine, "handref:studio", frame_planar.revision);
    assert_ne!(
        *frame_planar.rgba, *frame_doll.rgba,
        "切换球关节风格后帧像素应变化"
    );

    engine
        .host3d_handref_set_hand_style(HandRefHandStyle::Realistic)
        .unwrap();
    engine
        .host3d_handref_apply_hand_preset("victory".into())
        .unwrap();
    assert_eq!(engine.state().handref.active_hand_preset_id, "victory");
    engine.host3d_handref_set_hand_dof(5, 45.0).unwrap();
    assert_eq!(engine.state().handref.active_hand_preset_id, "custom");
    assert!((engine.state().handref.hand_dof_sliders[5].value_deg - 45.0).abs() < 0.2);

    engine
        .host3d_handref_set_hands_mode(HandRefHandsMode::Both)
        .unwrap();
    engine
        .host3d_handref_set_camera_view_preset("front".into())
        .unwrap();
    let _frame_both = wait_viewport_frame_after(&mut engine, "handref:studio", frame_doll.revision);

    // 3. A1 默认透明底线稿烘焙插入画布图层（背景 Alpha == 0 且存在黑线像素）
    engine
        .new_canvas_with_options("HandRef透明测试".into(), 512, 512, 0x0000_0000)
        .unwrap();
    // 删除或隐藏默认纯色底，验证透明底画布上的新烘焙图层（0x0000_0000 创建的底图本身就是全透明）
    engine
        .host3d_handref_set_shading_mode(HandRefShadingMode::LineArt)
        .unwrap();
    engine
        .host3d_handref_set_shading_params(0, 0, 0.35, 2, 1.8, 12.0, false)
        .unwrap();
    engine
        .host3d_handref_set_bake_options(HandRefBakeResolution::R512, false)
        .unwrap();
    assert!(!engine.state().handref.bake_include_bg);

    let layers_before = engine.state().layers.len();
    engine.host3d_handref_bake_to_canvas().unwrap();
    assert_eq!(engine.state().layers.len(), layers_before + 1);

    let comp_transparent = read_canvas_composite_rgba(512, 512);
    // 四个角落背景像素 Alpha 必须为 0
    for (cx, cy) in [(0usize, 0usize), (511, 0), (0, 511), (511, 511)] {
        let a = comp_transparent[(cy * 512 + cx) * 4 + 3];
        assert_eq!(
            a, 0,
            "透明底线稿烘焙角落 ({cx},{cy}) Alpha 应为 0，实际={a}"
        );
    }
    let ink_pixels = comp_transparent
        .chunks_exact(4)
        .filter(|px| px[3] > 120 && px[0] < 90 && px[1] < 90 && px[2] < 90)
        .count();
    assert!(
        ink_pixels > 200,
        "透明底线稿烘焙应包含清晰黑色线条像素（实际 ink_pixels={ink_pixels}）"
    );

    // 导出透明 PNG 同样校验透明底 + 黑色线稿
    let out_png = dir.join("handref_lineart.png");
    engine
        .host3d_handref_export_png(out_png.to_string_lossy().into_owned())
        .unwrap();
    let exported = image::open(&out_png)
        .expect("decode exported png")
        .to_rgba8();
    assert_eq!(exported.get_pixel(0, 0)[3], 0);
    assert!(
        exported
            .pixels()
            .filter(|p| p[3] > 120 && p[0] < 90 && p[1] < 90 && p[2] < 90)
            .count()
            > 200
    );

    // 切换 bake_include_bg = true 烘焙验证不透明背景
    engine
        .new_canvas_with_options("HandRef不透明测试".into(), 512, 512, 0x0000_0000)
        .unwrap();
    engine
        .host3d_handref_set_bake_options(HandRefBakeResolution::R512, true)
        .unwrap();
    engine.host3d_handref_bake_to_canvas().unwrap();
    let comp_opaque = read_canvas_composite_rgba(512, 512);
    assert_eq!(
        comp_opaque[3], 255,
        "bake_include_bg=true 烘焙时背景四角应为完全不透明 (alpha=255)"
    );
    // 恢复默认透明底设置
    engine
        .host3d_handref_set_bake_options(HandRefBakeResolution::R512, false)
        .unwrap();

    // 添加为参考图
    let refs_before = engine.state().reference_cards.len();
    engine.host3d_handref_add_as_reference().unwrap();
    assert_eq!(engine.state().reference_cards.len(), refs_before + 1);

    // 4. 多开活体悬浮小窗 + 浮窗独立切换着色 + 浮窗烘焙 + 回工作台
    engine
        .host3d_handref_set_shading_mode(HandRefShadingMode::Skin)
        .unwrap();
    engine.host3d_handref_open_card("hands".into()).unwrap();
    engine.host3d_handref_open_card("upper".into()).unwrap();
    assert!(wait_until(&mut engine, Duration::from_secs(12), |e| {
        e.state()
            .plugins
            .floating_cards
            .iter()
            .filter(|c| c.plugin_id == "handref-3d" && c.viewport_revision > 0)
            .count()
            == 2
    }));

    let handref_cards: Vec<_> = engine
        .state()
        .plugins
        .floating_cards
        .iter()
        .filter(|c| c.plugin_id == "handref-3d")
        .cloned()
        .collect();
    assert_eq!(handref_cards.len(), 2, "应支持多开多个 HandRef 悬浮小窗");
    let action_ids: Vec<&str> = handref_cards[0]
        .actions
        .iter()
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(
        action_ids,
        vec![
            "cycle_shading",
            "open_studio",
            "bake",
            "reset_camera",
            "close"
        ]
    );

    let card1_id = handref_cards[0].id.clone();
    let card2_id = handref_cards[1].id.clone();
    let card1_vp = format!("handref:card:{card1_id}");
    let c1_frame0 = native_bridge::read_viewport3d_frame(&card1_vp).expect("card1 frame");

    // 经由插件卡片动作切换着色 Skin -> Notan -> LineArt
    engine
        .plugin_card_action(card1_id.clone(), "cycle_shading".into())
        .unwrap();
    let c1_frame1 = wait_viewport_frame_after(&mut engine, &card1_vp, c1_frame0.revision);
    assert_ne!(*c1_frame0.rgba, *c1_frame1.rgba, "浮窗切换着色后应实时重绘");

    // 测试浮窗独立 orbit / zoom / reset
    assert_eq!(
        misarin_bridge_viewport3d_orbit(card1_vp.as_ptr(), card1_vp.len(), 18.0, -8.0),
        1
    );
    let c1_frame2 = wait_viewport_frame_after(&mut engine, &card1_vp, c1_frame1.revision);
    assert_ne!(*c1_frame1.rgba, *c1_frame2.rgba);
    assert_eq!(
        misarin_bridge_viewport3d_zoom(card1_vp.as_ptr(), card1_vp.len(), 1.2),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_reset(card1_vp.as_ptr(), card1_vp.len()),
        1
    );

    // 浮窗烘焙入画布
    let layers_before_card_bake = engine.state().layers.len();
    engine
        .plugin_card_action(card1_id.clone(), "bake".into())
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(8), |e| {
            e.state().layers.len() == layers_before_card_bake + 1
        }),
        "浮窗点击烘焙应经 bern.cli 新增画布图层"
    );

    // 从上装浮窗回填打开工作台
    engine
        .plugin_card_action(card2_id.clone(), "open_studio".into())
        .unwrap();
    assert!(
        wait_until(&mut engine, Duration::from_secs(8), |e| {
            e.state().active_dialog == DialogKind::HandRefStudio
                && e.state().handref.subject == HandRefSubject::Upper
        }),
        "从上装浮窗回填打开工作台应切换为 Upper 主体"
    );

    // 5. M3 上/下装服装切换、步进、拽布指针命中、关节 Gizmo 指针命中与布形存档存取
    assert!(
        !engine.state().handref.active_cloth_backend.is_empty(),
        "应报告当前布料求解器后端名称"
    );
    #[cfg(target_os = "macos")]
    assert_eq!(engine.state().handref.active_cloth_backend, "Metal");

    engine
        .host3d_handref_set_garment_kind(HandRefGarmentKind::Shirt)
        .unwrap();
    engine
        .host3d_handref_set_upper_figure(HandRefUpperFigure::Female)
        .unwrap();
    engine
        .host3d_handref_set_shirt_options(HandRefShirtFit::Loose, HandRefShirtSleeve::Short)
        .unwrap();
    engine.host3d_handref_toggle_shirt_button(0).unwrap();
    assert_eq!(engine.state().handref.shirt_unbuttoned_mask, 1);
    engine
        .host3d_handref_apply_torso_preset("akimbo".into())
        .unwrap();
    engine.host3d_handref_step_cloth(8).unwrap();

    // 重置视角到正面并测试 PullCloth 拽布指针（命中中心返回 1，空白角落返回 0 回退 orbit）
    engine
        .host3d_handref_set_garment_kind(HandRefGarmentKind::Shirt)
        .unwrap();
    engine
        .host3d_handref_set_upper_figure(HandRefUpperFigure::Male)
        .unwrap();
    engine
        .host3d_handref_apply_torso_preset("stand".into())
        .unwrap();
    engine.host3d_handref_step_cloth(6).unwrap();
    assert_eq!(
        misarin_bridge_viewport3d_reset(vp_studio.as_ptr(), vp_studio.len()),
        1
    );
    engine
        .host3d_handref_set_viewport_tool(HandRefViewportTool::PullCloth)
        .unwrap();

    // 版型在后台重建，首张新衣服发布后才可以按它的网格拾取。
    let old_revision = native_bridge::viewport3d_revision("handref:studio");
    wait_viewport_frame_after(&mut engine, "handref:studio", old_revision);

    // 空白角落必须返回 0（交给原生端回退 Orbit）
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp_studio.as_ptr(), vp_studio.len(), 0, 0.02, 0.02, 0, 0),
        0,
        "空白区域拽布应返回 0 以回退轨道旋转"
    );
    // 衬衫正面中心应命中并返回 1
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp_studio.as_ptr(), vp_studio.len(), 0, 0.50, 0.50, 0, 0),
        1,
        "衬衫正面中心应命中拽布并返回 1"
    );
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp_studio.as_ptr(), vp_studio.len(), 1, 0.60, 0.46, 0, 0),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp_studio.as_ptr(), vp_studio.len(), 2, 0.60, 0.46, 0, 0),
        1
    );

    // 测试 FineTuneJoints 关节 Gizmo 指针拾取
    engine
        .host3d_handref_set_viewport_tool(HandRefViewportTool::FineTuneJoints)
        .unwrap();
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp_studio.as_ptr(), vp_studio.len(), 0, 0.02, 0.02, 0, 0),
        0,
        "关节微调模式下点击空白角落应返回 0 回退轨道旋转"
    );
    // 投影默认男性人台右肘关节点到归一化视口 UV（对齐 reset_camera 的自动构图取景）
    let mut cam = misa_rin_core::handref_host::default_camera_for_subject(&HandRefSubject::Upper);
    let fig = torso::figure_for(
        torso::BodyHalf::Upper,
        misa_rin_creative::handref::types::UpperFigure::Male,
    );
    let stand_angles = torso::torso_angles_by_preset("stand").unwrap();
    let frames = torso::torso_forward_kinematics(fig, &stand_angles, torso::SupportMode::Disabled);
    let framing_spec = torso::GarmentFramingSpec::from_garment_options(
        misa_rin_creative::handref::types::GarmentKind::Shirt,
        misa_rin_creative::handref::types::UpperFigure::Male,
        misa_rin_creative::handref::types::ShirtFit::Loose,
        misa_rin_creative::handref::types::ShirtSleeve::Short,
        None,
    );
    let framing_pts = torso::garment_framing_points_with_figure(fig, &frames, &framing_spec);
    cam = misa_rin_creative::handref::render::fit_camera_to_points(
        &cam,
        &framing_pts,
        560.0 / 520.0,
        misa_rin_creative::handref::render::DEFAULT_CAMERA_FILL,
    );
    let proj = ViewportProjector::from_camera(&cam, 560, 520);
    let elbow_px = proj
        .project_body_point(fig, frames.p[torso::JOINT_ELBOW_R])
        .expect("right elbow projected");
    let u = (elbow_px[0] / 560.0) as f64;
    let v = (elbow_px[1] / 520.0) as f64;
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp_studio.as_ptr(), vp_studio.len(), 0, u, v, 0, 0),
        1,
        "点击右肘关节投影位置 ({u:.3}, {v:.3}) 应命中关节 Gizmo"
    );
    assert_eq!(
        misarin_bridge_viewport3d_pointer(
            vp_studio.as_ptr(),
            vp_studio.len(),
            1,
            (u - 0.06).clamp(0.0, 1.0),
            (v - 0.06).clamp(0.0, 1.0),
            0,
            0
        ),
        1
    );
    assert_eq!(
        misarin_bridge_viewport3d_pointer(vp_studio.as_ptr(), vp_studio.len(), 2, u, v, 0, 0),
        1
    );

    // 切换下装百褶裙 + 吹风 + 布形存档存取删
    engine
        .host3d_handref_set_garment_kind(HandRefGarmentKind::Pleated)
        .unwrap();
    engine.host3d_handref_set_pleated_length(68.0).unwrap();
    engine
        .host3d_handref_apply_torso_preset("sit".into())
        .unwrap();
    engine.host3d_handref_set_wind(2.2, 65.0, false).unwrap();
    engine.host3d_handref_step_cloth(8).unwrap();

    engine
        .host3d_handref_save_cloth_archive("my_pleated_sit".into())
        .unwrap();
    assert!(
        engine
            .state()
            .handref
            .cloth_archive_names
            .contains(&"my_pleated_sit".to_string())
    );
    engine
        .host3d_handref_apply_torso_preset("upright".into())
        .unwrap();
    assert_eq!(engine.state().handref.active_torso_preset_id, "upright");
    engine
        .host3d_handref_load_cloth_archive("my_pleated_sit".into())
        .unwrap();
    assert_eq!(engine.state().handref.active_torso_preset_id, "sit");
    engine
        .host3d_handref_delete_cloth_archive("my_pleated_sit".into())
        .unwrap();
    assert!(
        !engine
            .state()
            .handref
            .cloth_archive_names
            .contains(&"my_pleated_sit".to_string())
    );

    // 6. A2 外置模型目录扫描与校验导入（以及存在测试夹具时的端到端照片识手）
    assert!(
        engine
            .state()
            .handref
            .models_dir
            .ends_with("plugins/handref/models")
            || engine
                .state()
                .handref
                .models_dir
                .ends_with("plugins\\handref\\models"),
        "外置模型目录路径应位于 <user_data_dir>/plugins/handref/models，实际: {}",
        engine.state().handref.models_dir
    );
    assert!(!engine.state().handref.has_task_model);
    assert!(!engine.state().handref.has_pose_prior);
    assert!(!engine.state().handref.has_order_model);

    let bad_file = dir.join("not_a_model.bin");
    fs::write(&bad_file, b"invalid model payload").unwrap();
    assert!(
        engine
            .host3d_handref_import_model_file(bad_file.to_string_lossy().into_owned())
            .is_err(),
        "非法模型文件导入必须被拒绝"
    );

    if let Some(task_model_path) =
        resolve_optional_file("HANDREF_TEST_TASK_MODEL", SCRATCH_TASK_MODEL)
    {
        engine
            .host3d_handref_import_model_file(task_model_path.to_string_lossy().into_owned())
            .expect("import valid hand_landmarker.task");
        assert!(engine.state().handref.has_task_model);
        assert!(
            Path::new(&engine.state().handref.models_dir)
                .join("hand_landmarker.task")
                .is_file()
        );

        if let Some(selftest_jpg_path) =
            resolve_optional_file("HANDREF_TEST_SELFTEST_JPG", SCRATCH_SELFTEST_JPG)
        {
            engine
                .host3d_handref_fit_photo_path(selftest_jpg_path.to_string_lossy().into_owned())
                .expect("start async photo pose fitting");
            assert!(
                wait_until(&mut engine, Duration::from_secs(15), |e| {
                    !e.state().handref.photo_fitting
                }),
                "照片识手后台推理应在超时前完成"
            );
            assert_eq!(engine.state().handref.subject, HandRefSubject::Hands);
            assert_eq!(engine.state().handref.active_hand_preset_id, "photo_fit");
            assert!(
                engine.state().handref.photo_status.contains("已识别"),
                "识手状态应提示成功，实际: {}",
                engine.state().handref.photo_status
            );
        }
    }

    // 7. 禁用插件自动清理所有悬浮窗与工作台弹窗
    engine
        .set_plugin_enabled("handref-3d".into(), false)
        .unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::None);
    assert!(
        !engine
            .state()
            .plugins
            .floating_cards
            .iter()
            .any(|c| c.plugin_id == "handref-3d"),
        "禁用 handref-3d 插件后应清理全部悬浮小窗"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cold_garment_studio_publishes_requested_skirt_without_an_export_or_input_tick() {
    use misa_rin_core::handref_host::HANDREF_STUDIO_VIEWPORT_ID as VP;
    use misa_rin_creative::handref::{GarmentKind, garment::ClothArchiveRecord};

    let _guard = HANDREF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("first-skirt");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    engine.wake();
    assert!(engine.state().handref.active_cloth_backend.is_empty());
    let revision = native_bridge::viewport3d_revision(VP);
    let start = Instant::now();
    engine.host3d_handref_open_studio("lower".into()).unwrap();
    engine.host3d_handref_set_cloth_sim_running(false).unwrap();
    engine
        .host3d_handref_set_garment_kind(HandRefGarmentKind::Pleated)
        .unwrap();
    engine.host3d_handref_set_pleated_length(62.0).unwrap();
    assert!(native_bridge::dispatch_viewport3d_resize(VP, 512, 512));
    let submitted = start.elapsed();
    // Only wake the engine. A synchronous save here would mask a missing
    // worker wakeup or a paused dressing sequence that never completes.
    assert!(wait_until(&mut engine, Duration::from_secs(40), |e| {
        !e.state().handref.active_cloth_backend.is_empty()
            && native_bridge::viewport3d_revision(VP) > revision
    }));
    eprintln!(
        "首次下装请求提交 {submitted:?}，视口首帧 {:?}",
        start.elapsed()
    );
    let frame = native_bridge::read_viewport3d_frame(VP).unwrap();
    assert_eq!((frame.width, frame.height), (512, 512));
    assert!(frame.rgba.chunks_exact(4).any(|p| p != &frame.rgba[..4]));
    engine
        .host3d_handref_save_cloth_archive("first".into())
        .unwrap();
    let json = fs::read_to_string(dir.join("plugins/handref/saves/pleated/first.json")).unwrap();
    let saved = ClothArchiveRecord::from_json(&json).unwrap();
    assert_eq!(saved.options.kind, GarmentKind::Pleated);
    assert_eq!(saved.options.pleated_length_cm, 62);
    drop(engine);
    native_bridge::remove_viewport3d(VP);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn garment_orbit_refines_to_export_and_archive_uses_latest_length() {
    use misa_rin_core::handref_host::HANDREF_STUDIO_VIEWPORT_ID as VP;
    use misa_rin_creative::handref::{GarmentKind, garment::ClothArchiveRecord};

    let _guard = HANDREF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("garment-preview");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.bind_native_bridge();
    let initial_revision = native_bridge::viewport3d_revision(VP);
    engine.host3d_handref_open_studio("upper".into()).unwrap();
    engine.host3d_handref_set_cloth_sim_running(false).unwrap();
    assert!(native_bridge::dispatch_viewport3d_resize(VP, 512, 512));
    engine
        .host3d_handref_set_bake_options(HandRefBakeResolution::R512, true)
        .unwrap();

    // 拖动期间可以有多张中间帧。等最终画面逐字节匹配带背景的同尺寸导出，
    // 不依赖 GPU 是否可用、空闲延迟或具体发布帧数。
    let wait_for_still = |engine: &mut MisaRinEngine, after: u64| {
        let png = dir.join("still.png");
        engine
            .host3d_handref_export_png(png.to_string_lossy().into_owned())
            .unwrap();
        let expected = image::open(png).unwrap().to_rgba8();
        assert_eq!(expected.dimensions(), (512, 512));
        let mut revision = after;
        let matched = wait_until(engine, Duration::from_secs(20), |_| {
            let Some(frame) = native_bridge::read_viewport3d_frame(VP) else {
                return false;
            };
            revision = frame.revision;
            revision > after
                && (frame.width, frame.height) == expected.dimensions()
                && frame.rgba.as_slice() == expected.as_raw().as_slice()
        });
        assert!(
            matched,
            "静帧未匹配导出图，起始版本 {after}，当前版本 {revision}"
        );
        (revision, expected)
    };
    let (start_rev, start) = wait_for_still(&mut engine, initial_revision);
    assert!(!engine.state().handref.active_cloth_backend.is_empty());
    for _ in 0..48 {
        assert_eq!(
            misarin_bridge_viewport3d_orbit(VP.as_ptr(), VP.len(), 1.0, -0.2),
            1
        );
    }
    let (orbit_rev, rotated) = wait_for_still(&mut engine, start_rev);
    assert!(start != rotated, "连续旋转后相机应离开初始角度");

    // 在暂停自动模拟时拉动布料，连续事件之间不调用 wake。松手后立即导出，
    // 应用最后一次拖动，并且后台的旧图不能覆盖最终布形。
    assert_eq!(misarin_bridge_viewport3d_reset(VP.as_ptr(), VP.len()), 1);
    engine
        .host3d_handref_set_viewport_tool(HandRefViewportTool::PullCloth)
        .unwrap();
    let (reset_rev, before_pull) = wait_for_still(&mut engine, orbit_rev);
    let pointer = |phase, u, v| {
        assert_eq!(
            misarin_bridge_viewport3d_pointer(VP.as_ptr(), VP.len(), phase, u, v, 0, 0),
            1
        );
    };
    pointer(0, 0.5, 0.5);
    let mut elapsed = [Duration::ZERO; 100];
    for (i, time) in elapsed.iter_mut().enumerate() {
        let start = Instant::now();
        pointer(1, 0.5 + i as f64 * 0.001, 0.5 - i as f64 * 0.0004);
        *time = start.elapsed();
    }
    pointer(2, 0.599, 0.4604);
    elapsed.sort_unstable();
    eprintln!(
        "拖布移动事件中位数 {:?}，P95 {:?}",
        elapsed[50], elapsed[94]
    );
    let (pull_rev, pulled) = wait_for_still(&mut engine, reset_rev);
    assert!(
        before_pull != pulled,
        "暂停模拟时，快速拖动并松手仍应改变布形"
    );

    // 连续修改后立即保存，存档必须包含最后一次请求对应的已完成布形。
    engine
        .host3d_handref_set_garment_kind(HandRefGarmentKind::Pleated)
        .unwrap();
    for cm in [43.0, 60.0, 74.0, 51.0, 67.0] {
        engine.host3d_handref_set_pleated_length(cm).unwrap();
    }
    engine
        .host3d_handref_save_cloth_archive("latest".into())
        .unwrap();
    let json = fs::read_to_string(dir.join("plugins/handref/saves/pleated/latest.json")).unwrap();
    let saved = ClothArchiveRecord::from_json(&json).unwrap();
    assert_eq!(saved.options.kind, GarmentKind::Pleated);
    assert_eq!(saved.options.pleated_length_cm, 67);
    let _ = wait_for_still(&mut engine, pull_rev);
    assert_eq!(engine.state().handref.pleated_length_int, 67);

    drop(engine);
    native_bridge::remove_viewport3d(VP);
    let _ = fs::remove_dir_all(&dir);
}
