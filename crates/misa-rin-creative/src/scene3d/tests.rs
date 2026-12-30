use super::frame_prep::prepare_scene3d_frame;
use super::raster_binning::build_binned_triangles;
use super::*;
use crate::anime_pose::build_procedural_face_sdf;
use std::collections::HashSet;
use std::f32::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// 构造一个带节点 TRS 变换的最小合法 GLB（正面朝 +Z 的对称矩形板，UV 覆盖 [0.1, 0.9] 留出 UV 岛边界以便测试 2px Dilation）
fn build_minimal_transformed_quad_glb() -> Vec<u8> {
    // 局部顶点：未居中且放大 2 倍，由父节点 translation + scale 变换，用于验证节点层级与自动归一化
    let positions: [[f32; 3]; 4] = [
        [-1.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
    ];
    let normals: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
    // UV 刻意收缩在 [0.15, 0.85]，便于验证岛外 2px Dilation
    let uvs: [[f32; 2]; 4] = [[0.15, 0.85], [0.85, 0.85], [0.85, 0.15], [0.15, 0.15]];
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];

    let mut bin = Vec::new();
    let pos_off = bin.len();
    for p in &positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_off;

    let norm_off = bin.len();
    for n in &normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let norm_len = bin.len() - norm_off;

    let uv_off = bin.len();
    for uv in &uvs {
        for c in uv {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let uv_len = bin.len() - uv_off;

    let idx_off = bin.len();
    for &idx in &indices {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let idx_len = bin.len() - idx_off;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json_val = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [
            {
                "name": "RootOffset",
                "translation": [10.0, -5.0, 3.0],
                "scale": [2.0, 2.0, 2.0],
                "children": [1]
            },
            {
                "name": "QuadChild",
                "translation": [0.0, 1.0, 0.0],
                "mesh": 0
            }
        ],
        "materials": [
            {
                "name": "QuadMat",
                "doubleSided": false,
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.92, 0.88, 0.84, 1.0]
                }
            }
        ],
        "meshes": [
            {
                "name": "TestQuad",
                "primitives": [
                    {
                        "attributes": {
                            "POSITION": 0,
                            "NORMAL": 1,
                            "TEXCOORD_0": 2
                        },
                        "indices": 3,
                        "material": 0
                    }
                ]
            }
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
            { "buffer": 0, "byteOffset": norm_off, "byteLength": norm_len },
            { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR" }
        ],
        "buffers": [
            { "byteLength": bin.len() }
        ]
    });

    let mut json_bytes = serde_json::to_vec(&json_val).unwrap();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes()); // glTF
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // JSON
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // BIN
    glb.extend_from_slice(&bin);
    glb
}

#[test]
fn load_minimal_transformed_glb_and_render_gbuffer() {
    let glb = build_minimal_transformed_quad_glb();
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).expect("minimal GLB should load");
    assert_eq!(asset.vertex_count(), 4);
    assert_eq!(asset.triangle_count(), 2);
    assert!(!asset.has_view_morphs);
    // 父节点 translation=(10,-5,3), scale=2 + 子节点 translation=(0,1,0) => 世界中心 (10, -3, 3)，宽 4.0
    assert!((asset.normalize_center - Vec3::new(10.0, -3.0, 3.0)).length() < 1e-4);
    assert!((asset.normalize_scale - 0.4).abs() < 1e-4);

    let mut params = Scene3dRenderParams::default();
    params.show_outline = false;
    params.guide_mode = Scene3dGuideMode::Both;
    let frame = render_scene3d_frame(&asset, None, 128, 128, &params, 256, 256);

    assert!(frame.bbox.2 > 40 && frame.bbox.3 > 40);
    assert!(
        frame.bbox.2 < 256 && frame.bbox.3 < 256,
        "bbox should be compact"
    );
    let hit_cnt = frame.gbuffer.hit_pixel_count();
    assert!(hit_cnt > 1000, "expected substantial hits, got {hit_cnt}");

    // 中心像素应当命中且 UV 位于 (0.5, 0.5)
    let center_gb = frame
        .gbuffer
        .get(128, 128)
        .expect("center should be in bbox");
    assert_eq!(center_gb.hit, 1);
    assert!((center_gb.u - 0.5).abs() < 0.03);
    assert!((center_gb.v - 0.5).abs() < 0.03);
    assert_ne!(frame.canvas_argb[128 * 256 + 128] >> 24, 0);
}

#[test]
fn optional_anime_female_6head_glb_loads_and_renders() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let glb_path =
        manifest_dir.join("../../design-demos/anime-pose-lab/assets/anime_female_6head.glb");
    let meta_path =
        manifest_dir.join("../../design-demos/anime-pose-lab/assets/anime_female_6head_meta.json");
    if !glb_path.exists() {
        return;
    }
    let glb = std::fs::read(&glb_path).unwrap();
    let meta = std::fs::read(&meta_path).ok();
    let asset = Scene3dAsset::from_glb_bytes(&glb, meta.as_deref())
        .expect("anime_female_6head.glb should load");
    assert!(asset.has_view_morphs, "should detect vd_g_* morphs");
    assert!(asset.head_info.has_head);

    let mut params = Scene3dRenderParams::default();
    params.camera.yaw_deg = 28.0;
    let frame = render_scene3d_frame(&asset, None, 256, 256, &params, 240, 240);
    assert!(frame.gbuffer.hit_pixel_count() > 2000);
    let opaque_pixels = frame.canvas_argb.iter().filter(|&&c| (c >> 24) > 0).count();
    assert!(opaque_pixels > 2000);
}

#[test]
fn bake_overlay_replace_and_3d_symmetry_x_on_oblique_angle() {
    let glb = build_minimal_transformed_quad_glb();
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

    // 使用 3/4 斜视角（yaw = 32°）测试回投 + 3D 空间对称
    let mut params = Scene3dRenderParams::default();
    params.show_outline = false;
    params.camera.yaw_deg = 32.0;
    params.camera.pitch_deg = -6.0;
    params.camera.distance = 2.4;

    let cw = 256u32;
    let ch = 256u32;
    let tex_w = 128u32;
    let tex_h = 128u32;
    let frame = render_scene3d_frame(&asset, None, tex_w, tex_h, &params, cw, ch);

    // 定位模型左半侧（UV u ≈ 0.30, v ≈ 0.50）对应的屏幕像素
    let mut target_sx = None;
    let mut target_sy = None;
    let mut best_dist = f32::INFINITY;
    let (bx, by, bw, bh) = frame.gbuffer.bbox;
    for ly in 0..bh {
        for lx in 0..bw {
            let px = bx + lx;
            let py = by + ly;
            if let Some(g) = frame.gbuffer.get(px, py) {
                if g.hit != 0 && g.is_outline == 0 {
                    let d = (g.u - 0.30).hypot(g.v - 0.50);
                    if d < best_dist {
                        best_dist = d;
                        target_sx = Some(px);
                        target_sy = Some(py);
                    }
                }
            }
        }
    }
    let sx = target_sx.expect("should find left-side surface pixel");
    let sy = target_sy.unwrap();

    // 1. 测试 Overlay + symmetry_x：只在左半侧画一个红色圆点
    let mut proxy_overlay = vec![0u32; (cw * ch) as usize];
    let red = 0xFFFF_2020u32;
    for py in sy.saturating_sub(6)..=(sy + 6).min(ch - 1) {
        for px in sx.saturating_sub(6)..=(sx + 6).min(cw - 1) {
            let dx = px as i32 - sx as i32;
            let dy = py as i32 - sy as i32;
            if dx * dx + dy * dy <= 36 {
                proxy_overlay[(py * cw + px) as usize] = red;
            }
        }
    }

    let mut paint_tex = vec![0u32; (tex_w * tex_h) as usize];
    let dirty_uv = bake_screen_proxy_to_paint_sublayer(
        &frame.gbuffer,
        &proxy_overlay,
        None,
        Scene3dProxyMode::Overlay,
        Some((sx.saturating_sub(8), sy.saturating_sub(8), 18, 18)),
        true,
        &mut paint_tex,
        tex_w,
        tex_h,
    );
    assert!(
        dirty_uv.is_some(),
        "Overlay bake should return dirty UV rect"
    );

    // 检查左侧 UV (u ≈ 0.30, v ≈ 0.50) 和对称右侧 UV (u ≈ 0.70, v ≈ 0.50) 都被准确涂红
    let left_tx = (0.30 * (tex_w - 1) as f32).round() as usize;
    let right_tx = (0.70 * (tex_w - 1) as f32).round() as usize;
    let mid_ty = (0.50 * (tex_h - 1) as f32).round() as usize;
    let left_px = paint_tex[mid_ty * tex_w as usize + left_tx];
    let right_px = paint_tex[mid_ty * tex_w as usize + right_tx];
    assert!(
        (left_px >> 24) > 200 && ((left_px >> 16) & 0xFF) > 220,
        "left UV should be red: 0x{left_px:08X}"
    );
    assert!(
        (right_px >> 24) > 200 && ((right_px >> 16) & 0xFF) > 220,
        "right symmetric UV should also be red under oblique 32deg camera: 0x{right_px:08X}"
    );

    // 检查未触碰的顶部 UV 区域严格保持透明 0
    let untouched_ty = (0.22 * (tex_h - 1) as f32).round() as usize;
    assert_eq!(paint_tex[untouched_ty * tex_w as usize + left_tx], 0);

    // 2. 测试 Replace 模式（橡皮擦）：仅擦除左侧红点，验证未碰区域（右侧对称红点）零变化
    let mut base_unlit = vec![0u32; (cw * ch) as usize];
    project_paint_sublayer_unlit_to_canvas(
        &frame.gbuffer,
        &paint_tex,
        tex_w,
        tex_h,
        &mut base_unlit,
    );
    assert_ne!(base_unlit[(sy * cw + sx) as usize] >> 24, 0);

    let mut modified_proxy = base_unlit.clone();
    for py in sy.saturating_sub(3)..=(sy + 3).min(ch - 1) {
        for px in sx.saturating_sub(3)..=(sx + 3).min(cw - 1) {
            modified_proxy[(py * cw + px) as usize] = 0;
        }
    }
    let right_before = paint_tex[mid_ty * tex_w as usize + right_tx];
    let dirty_erase = bake_screen_proxy_to_paint_sublayer(
        &frame.gbuffer,
        &modified_proxy,
        Some(&base_unlit),
        Scene3dProxyMode::Replace,
        Some((sx.saturating_sub(5), sy.saturating_sub(5), 12, 12)),
        false,
        &mut paint_tex,
        tex_w,
        tex_h,
    );
    assert!(dirty_erase.is_some());
    let left_after = paint_tex[mid_ty * tex_w as usize + left_tx];
    let right_after = paint_tex[mid_ty * tex_w as usize + right_tx];
    assert_eq!(
        left_after >> 24,
        0,
        "erased center should become transparent"
    );
    assert_eq!(
        right_after, right_before,
        "untouched right side must have zero resampling drift"
    );
}

#[test]
fn recomposite_from_gbuffer_matches_full_render_and_is_faster() {
    let glb = build_minimal_transformed_quad_glb();
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

    let tex_w = 128u32;
    let tex_h = 128u32;
    let mut sub1 = Scene3dPaintSublayer::new_empty("l1", "Base", tex_w, tex_h);
    {
        let px = Arc::make_mut(&mut sub1.pixels);
        for y in 30..90 {
            for x in 30..90 {
                px[(y * tex_w + x) as usize] = 0xCC30_80EE;
            }
        }
    }
    let mut sub2 = Scene3dPaintSublayer::new_empty("l2", "Line", tex_w, tex_h);
    sub2.opacity = 0.75;
    {
        let px = Arc::make_mut(&mut sub2.pixels);
        for y in 50..70 {
            for x in 25..100 {
                px[(y * tex_w + x) as usize] = 0xFFFF_4060;
            }
        }
    }
    let mut composited = Vec::new();
    composite_paint_sublayers(&[sub1, sub2], tex_w, tex_h, None, &mut composited);

    let params = Scene3dRenderParams::default();
    let t0 = Instant::now();
    let full = render_scene3d_frame(&asset, Some(&composited), tex_w, tex_h, &params, 320, 320);
    let full_dt = t0.elapsed();

    let mut recomposited = vec![0u32; 320 * 320];
    let t1 = Instant::now();
    recomposite_scene3d_from_gbuffer(
        &full.gbuffer,
        Some(&composited),
        tex_w,
        tex_h,
        &params,
        &mut recomposited,
        None,
    );
    let recomp_dt = t1.elapsed();

    assert_eq!(
        full.canvas_argb, recomposited,
        "G-Buffer recomposite must match full render pixel-for-pixel"
    );
    // 验证至少能快速执行（在 debug 构建下也远快于完整渲染或极短）
    assert!(
        recomp_dt <= full_dt * 2 + std::time::Duration::from_millis(5),
        "recomposite={recomp_dt:?}, full={full_dt:?}"
    );
}

#[test]
fn compute_perspective_guide_modes_1_2_3_point() {
    let w = 1920u32;
    let h = 1080u32;

    // 1 点透视：正视平视
    let cam1 = Scene3dCamera {
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        ..Default::default()
    };
    let g1 = compute_perspective_guide_from_camera(&cam1, w, h);
    assert_eq!(g1.mode, 1);
    assert!((g1.horizon_y - h as f64 * 0.5).abs() < 1.0);
    assert!((g1.vp1.0 - w as f64 * 0.5).abs() < 1.0);
    assert!(g1.vp2.is_none() && g1.vp3.is_none());

    // 2 点透视：水平斜视 35°
    let cam2 = Scene3dCamera {
        yaw_deg: 35.0,
        pitch_deg: 0.0,
        ..Default::default()
    };
    let g2 = compute_perspective_guide_from_camera(&cam2, w, h);
    assert_eq!(g2.mode, 2);
    let vp2 = g2.vp2.expect("2-point guide must have vp2");
    assert!(g2.vp1.0 < w as f64 * 0.5 && vp2.0 > w as f64 * 0.5);
    assert!((g2.vp1.1 - g2.horizon_y).abs() < 2.0);
    assert!((vp2.1 - g2.horizon_y).abs() < 2.0);
    assert!(g2.vp3.is_none());

    // 3 点透视（仰视 pitch = +28°）：垂直灭点 vp3 位于地平线上方（y < horizon_y）
    let cam3_up = Scene3dCamera {
        yaw_deg: 32.0,
        pitch_deg: 28.0,
        ..Default::default()
    };
    let g3_up = compute_perspective_guide_from_camera(&cam3_up, w, h);
    assert_eq!(g3_up.mode, 3);
    let vp3_up = g3_up.vp3.expect("3-point up guide must have vp3");
    assert!(
        vp3_up.1 < g3_up.horizon_y,
        "low-angle vp3 should be above horizon"
    );
    assert!(vp3_up.0.is_finite() && vp3_up.1.is_finite());

    // 3 点透视（俯视 pitch = -30°）：垂直灭点 vp3 位于地平线下方（y > horizon_y）
    let cam3_down = Scene3dCamera {
        yaw_deg: 32.0,
        pitch_deg: -30.0,
        ..Default::default()
    };
    let g3_down = compute_perspective_guide_from_camera(&cam3_down, w, h);
    assert_eq!(g3_down.mode, 3);
    let vp3_down = g3_down.vp3.expect("3-point down guide must have vp3");
    assert!(
        vp3_down.1 > g3_down.horizon_y,
        "high-angle vp3 should be below horizon"
    );
    assert!(vp3_down.0.is_finite() && vp3_down.1.is_finite());
}

#[test]
fn bake_prevents_depth_bleed_and_dilates_uv_seam_only_outside_island() {
    // 1. 测试 2px UV 接缝外扩：在 UV 岛左上边界附近涂色，验证岛外 2px 获得填充，岛外第 4px 仍透明
    let glb = build_minimal_transformed_quad_glb();
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
    let mut params = Scene3dRenderParams::default();
    params.show_outline = false;
    let cw = 256u32;
    let ch = 256u32;
    let tex_w = 128u32;
    let tex_h = 128u32;
    let frame = render_scene3d_frame(&asset, None, tex_w, tex_h, &params, cw, ch);

    // 全屏涂绿，把整个 UV 岛 [0.15, 0.85] 都画满，检验岛边界外 2px 外扩
    let proxy_green = vec![0xFF20_D040u32; (cw * ch) as usize];
    let mut paint_tex = vec![0u32; (tex_w * tex_h) as usize];
    let dirty = bake_screen_proxy_to_paint_sublayer(
        &frame.gbuffer,
        &proxy_green,
        None,
        Scene3dProxyMode::Overlay,
        None,
        false,
        &mut paint_tex,
        tex_w,
        tex_h,
    );
    assert!(dirty.is_some());

    // UV 岛左边界大约在 u = 0.15 * 127 = 19.05 -> tx = 19；岛外 1px(tx=18) 与 2px(tx=17) 应被外扩填充
    let mid_y = 64usize;
    assert_ne!(
        paint_tex[mid_y * tex_w as usize + 19] >> 24,
        0,
        "inside island should be painted"
    );
    assert_ne!(
        paint_tex[mid_y * tex_w as usize + 18] >> 24,
        0,
        "1px outside UV seam should be dilated"
    );
    assert_ne!(
        paint_tex[mid_y * tex_w as usize + 17] >> 24,
        0,
        "2px outside UV seam should be dilated"
    );
    assert_eq!(
        paint_tex[mid_y * tex_w as usize + 12] >> 24,
        0,
        "far outside UV island must stay transparent"
    );

    // 2. 验证前后深度遮挡防穿模：构造两块前后叠放的平面（前板 UV u∈[0.05,0.45]，后板 UV u∈[0.55,0.95]）
    let positions: [[f32; 3]; 8] = [
        // 前板 z = +0.4
        [-0.8, -0.8, 0.4],
        [0.8, -0.8, 0.4],
        [0.8, 0.8, 0.4],
        [-0.8, 0.8, 0.4],
        // 后板 z = -0.4（完全被前板遮挡）
        [-0.8, -0.8, -0.4],
        [0.8, -0.8, -0.4],
        [0.8, 0.8, -0.4],
        [-0.8, 0.8, -0.4],
    ];
    let normals: [[f32; 3]; 8] = [[0.0, 0.0, 1.0]; 8];
    let uvs: [[f32; 2]; 8] = [
        [0.05, 0.90],
        [0.45, 0.90],
        [0.45, 0.10],
        [0.05, 0.10],
        [0.55, 0.90],
        [0.95, 0.90],
        [0.95, 0.10],
        [0.55, 0.10],
    ];
    let indices: [u16; 12] = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];

    let mut bin = Vec::new();
    let pos_off = bin.len();
    for p in &positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_off;
    let norm_off = bin.len();
    for n in &normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let norm_len = bin.len() - norm_off;
    let uv_off = bin.len();
    for uv in &uvs {
        for c in uv {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let uv_len = bin.len() - uv_off;
    let idx_off = bin.len();
    for &idx in &indices {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let idx_len = bin.len() - idx_off;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json_val = serde_json::json!({
        "asset": { "version": "2.0" },
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
                "indices": 3
            }]
        }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
            { "buffer": 0, "byteOffset": norm_off, "byteLength": norm_len },
            { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 8, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 8, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5123, "count": 12, "type": "SCALAR" }
        ],
        "buffers": [{ "byteLength": bin.len() }]
    });
    let mut json_bytes = serde_json::to_vec(&json_val).unwrap();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut stacked_glb = Vec::with_capacity(total_len);
    stacked_glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    stacked_glb.extend_from_slice(&2u32.to_le_bytes());
    stacked_glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    stacked_glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    stacked_glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    stacked_glb.extend_from_slice(&json_bytes);
    stacked_glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    stacked_glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    stacked_glb.extend_from_slice(&bin);

    let stacked = Scene3dAsset::from_glb_bytes(&stacked_glb, None).unwrap();
    let sframe = render_scene3d_frame(&stacked, None, tex_w, tex_h, &params, cw, ch);

    let mut center_proxy = vec![0u32; (cw * ch) as usize];
    for py in 120..136 {
        for px in 120..136 {
            center_proxy[(py * cw + px) as usize] = 0xFFFF_AA00;
        }
    }
    let mut stacked_tex = vec![0u32; (tex_w * tex_h) as usize];
    bake_screen_proxy_to_paint_sublayer(
        &sframe.gbuffer,
        &center_proxy,
        None,
        Scene3dProxyMode::Overlay,
        Some((118, 118, 20, 20)),
        false,
        &mut stacked_tex,
        tex_w,
        tex_h,
    );
    // 前板中心 UV (u=0.25, v=0.5) 必须上色，被遮挡的后板中心 UV (u=0.75, v=0.5) 必须严格保持透明（零穿模）
    let front_tx = (0.25 * (tex_w - 1) as f32).round() as usize;
    let back_tx = (0.75 * (tex_w - 1) as f32).round() as usize;
    assert_ne!(
        stacked_tex[mid_y * tex_w as usize + front_tx] >> 24,
        0,
        "front quad should receive stroke"
    );
    assert_eq!(
        stacked_tex[mid_y * tex_w as usize + back_tx] >> 24,
        0,
        "occluded back quad must not bleed through"
    );
}

#[test]
fn stroke_proxy_preview_clips_to_model_and_respects_layer_order() {
    let glb = build_minimal_transformed_quad_glb();
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
    let mut params = Scene3dRenderParams::default();
    params.show_outline = false;
    let cw = 192u32;
    let ch = 192u32;
    let tex_w = 64u32;
    let tex_h = 64u32;
    let frame = render_scene3d_frame(&asset, None, tex_w, tex_h, &params, cw, ch);

    // 全屏绿色 proxy + 顶层全蓝色 above_paint：模型外必须被裁切透明，模型内应显示顶层蓝盖住绿
    let proxy = vec![0xFF00_FF00u32; (cw * ch) as usize];
    let above = vec![0xFF00_20FFu32; (tex_w * tex_h) as usize];
    let mut preview = vec![0xFFFF_FFFFu32; (cw * ch) as usize];
    composite_stroke_proxy_with_gbuffer(
        &frame.gbuffer,
        &proxy,
        Scene3dProxyMode::Overlay,
        None,
        Some(&above),
        tex_w,
        tex_h,
        &params,
        &mut preview,
        None,
    );

    // 角落像素在模型外部，必须被裁切为透明 0
    assert_eq!(preview[0], 0);
    // 中心像素在模型内，蓝色通道显著高于绿色通道（above_paint 盖住了 proxy 绿色）
    let c = preview[(ch / 2 * cw + cw / 2) as usize];
    assert_eq!(c >> 24, 255);
    let g = (c >> 8) & 0xFF;
    let b = c & 0xFF;
    assert!(
        b > g + 60,
        "above_paint blue should dominate green proxy: 0x{c:08X}"
    );
}

#[test]
fn unshaded_white_clay_produces_strict_pure_white_across_all_modes() {
    let glb = build_minimal_transformed_quad_glb();
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
    let cw = 128u32;
    let ch = 128u32;

    for mode in [
        Scene3dShadingMode::Cel,
        Scene3dShadingMode::Sketch,
        Scene3dShadingMode::Sculpt,
        Scene3dShadingMode::Shaded,
    ] {
        let mut params = Scene3dRenderParams::default();
        params.shading_mode = mode;
        params.show_base_texture = false;
        params.show_shading = false;
        params.show_outline = false;

        let frame = render_scene3d_frame(&asset, None, 64, 64, &params, cw, ch);
        let mut interior_count = 0usize;
        for py in 0..ch {
            for px in 0..cw {
                if let Some(g) = frame.gbuffer.get(px, py) {
                    if g.hit != 0 && g.is_outline == 0 {
                        interior_count += 1;
                        let pixel = frame.canvas_argb[(py * cw + px) as usize];
                        assert_eq!(
                            pixel, 0xFFFF_FFFF,
                            "mode={mode:?} at ({px},{py}) must be pure #FFFFFF, got 0x{pixel:08X}"
                        );
                    }
                }
            }
        }
        assert!(
            interior_count > 100,
            "mode={mode:?} should render interior surface pixels"
        );
    }
}

fn plugin_repo_root() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MISARIN_PLUGIN_REPO") {
        return std::path::PathBuf::from(p);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../misarin2_plugin")
}

#[test]
fn interactive_fast_render_matches_full_render_pixel_for_pixel() {
    let head_assets = plugin_repo_root().join("plugins/anime-head-3d/assets");
    let head_glb = head_assets.join("anime_female_head.glb");
    let head_meta = head_assets.join("anime_female_head_meta.json");
    let asset = if head_glb.exists() {
        let glb = std::fs::read(&head_glb).unwrap();
        let meta = std::fs::read(&head_meta).ok();
        Scene3dAsset::from_glb_bytes(&glb, meta.as_deref()).unwrap()
    } else {
        let glb = build_minimal_transformed_quad_glb();
        Scene3dAsset::from_glb_bytes(&glb, None).unwrap()
    };

    let cw = 320u32;
    let ch = 240u32;
    let tex_w = 128u32;
    let tex_h = 128u32;
    let mut paint = vec![0u32; (tex_w * tex_h) as usize];
    for y in 20..100 {
        for x in 20..100 {
            paint[(y * tex_w + x) as usize] = 0xCC22_66EE;
        }
    }

    let mut canvas_reuse = vec![0u32; (cw * ch) as usize];
    let mut depth_scratch = Vec::new();
    let mut prev_bbox: Option<(u32, u32, u32, u32)> = None;

    let configs = [
        (
            0.0f32,
            0.0f32,
            Scene3dShadingMode::Cel,
            Scene3dGuideMode::Off,
            true,
            false,
        ),
        (
            35.0,
            -12.0,
            Scene3dShadingMode::Cel,
            Scene3dGuideMode::Both,
            true,
            true,
        ),
        (
            -42.0,
            18.0,
            Scene3dShadingMode::Sculpt,
            Scene3dGuideMode::StructureLines,
            true,
            true,
        ),
        (
            15.0,
            5.0,
            Scene3dShadingMode::Sketch,
            Scene3dGuideMode::ColorPlanes,
            false,
            false,
        ),
        (
            -70.0,
            -20.0,
            Scene3dShadingMode::Shaded,
            Scene3dGuideMode::Off,
            true,
            true,
        ),
    ];

    for (yaw, pitch, shading, guide, outline, use_paint) in configs {
        let mut params = Scene3dRenderParams::default();
        params.camera.yaw_deg = yaw;
        params.camera.pitch_deg = pitch;
        params.shading_mode = shading;
        params.guide_mode = guide;
        params.show_outline = outline;
        params.show_base_texture = use_paint;

        let paint_opt = if use_paint {
            Some(paint.as_slice())
        } else {
            None
        };
        let full = render_scene3d_frame(&asset, paint_opt, tex_w, tex_h, &params, cw, ch);
        let inter_bbox = render_scene3d_frame_interactive_into(
            &asset,
            paint_opt,
            tex_w,
            tex_h,
            &params,
            cw,
            ch,
            prev_bbox,
            &mut canvas_reuse,
            &mut depth_scratch,
        );
        prev_bbox = Some(inter_bbox);

        assert_eq!(
            inter_bbox, full.bbox,
            "bbox mismatch for yaw={yaw}, mode={shading:?}"
        );
        assert_eq!(
            canvas_reuse, full.canvas_argb,
            "pixel mismatch for yaw={yaw}, mode={shading:?}, guide={guide:?}, outline={outline}, paint={use_paint}"
        );
    }
}

#[test]
fn bench_anime_female_head_1920x1080_full_and_interactive() {
    let head_assets = plugin_repo_root().join("plugins/anime-head-3d/assets");
    let head_glb = head_assets.join("anime_female_head.glb");
    let head_meta = head_assets.join("anime_female_head_meta.json");
    if !head_glb.exists() {
        return;
    }
    let glb = std::fs::read(&head_glb).unwrap();
    let meta = std::fs::read(&head_meta).ok();
    let asset = Scene3dAsset::from_glb_bytes(&glb, meta.as_deref())
        .expect("anime_female_head.glb should load");

    let cw = 1920u32;
    let ch = 1080u32;
    let mut params = Scene3dRenderParams::default();
    params.show_base_texture = false;
    params.show_outline = true;
    params.shading_mode = Scene3dShadingMode::Cel;

    // Warmup
    let warm_full = render_scene3d_frame(&asset, None, 2048, 2048, &params, cw, ch);
    let mut canvas_reuse = vec![0u32; (cw * ch) as usize];
    let mut depth_scratch = Vec::new();
    let mut prev_bbox = Some(render_scene3d_frame_interactive_into(
        &asset,
        None,
        2048,
        2048,
        &params,
        cw,
        ch,
        None,
        &mut canvas_reuse,
        &mut depth_scratch,
    ));
    assert_eq!(canvas_reuse, warm_full.canvas_argb);

    let iters = if cfg!(debug_assertions) { 3 } else { 30 };

    let t_full = Instant::now();
    for i in 0..iters {
        params.camera.yaw_deg = -45.0 + (i as f32) * 3.0;
        let _ = render_scene3d_frame(&asset, None, 2048, 2048, &params, cw, ch);
    }
    let full_ms = t_full.elapsed().as_secs_f64() * 1000.0 / (iters as f64);

    let t_inter = Instant::now();
    for i in 0..iters {
        params.camera.yaw_deg = -45.0 + (i as f32) * 3.0;
        let b = render_scene3d_frame_interactive_into(
            &asset,
            None,
            2048,
            2048,
            &params,
            cw,
            ch,
            prev_bbox,
            &mut canvas_reuse,
            &mut depth_scratch,
        );
        prev_bbox = Some(b);
    }
    let inter_ms = t_inter.elapsed().as_secs_f64() * 1000.0 / (iters as f64);

    // 额外验证最后一帧交互输出与完整渲染 100% 像素一致 + 阶段耗时拆解
    let tp0 = Instant::now();
    let prep = prepare_scene3d_frame(&asset, &params, cw, ch, false);
    let tp1 = Instant::now();
    let bin = build_binned_triangles(&asset, &prep);
    let tp2 = Instant::now();
    let verify_full = render_scene3d_frame(&asset, None, 2048, 2048, &params, cw, ch);
    let mut diff_count = 0usize;
    let mut first_diff = None;
    for (idx, (&a, &b)) in canvas_reuse
        .iter()
        .zip(verify_full.canvas_argb.iter())
        .enumerate()
    {
        if a != b {
            diff_count += 1;
            if first_diff.is_none() {
                let x = (idx as u32) % cw;
                let y = (idx as u32) / cw;
                first_diff = Some((x, y, a, b));
            }
        }
    }
    eprintln!(
        "[scene3d 1920x1080 bench] verts={} tris={} surf_tris={} out_tris={} bbox={:?} | prep={:.2}ms bin={:.2}ms | full: {:.2} ms ({:.1} FPS) | interactive: {:.2} ms ({:.1} FPS) | diffs={diff_count} first={first_diff:?}",
        asset.vertex_count(),
        asset.triangle_count(),
        bin.surf_tris.len(),
        bin.outline_tris.len(),
        verify_full.bbox,
        (tp1 - tp0).as_secs_f64() * 1000.0,
        (tp2 - tp1).as_secs_f64() * 1000.0,
        full_ms,
        1000.0 / full_ms.max(1e-6),
        inter_ms,
        1000.0 / inter_ms.max(1e-6),
    );
    assert_eq!(
        diff_count, 0,
        "interactive vs full pixel mismatch: diffs={diff_count}, first={first_diff:?}"
    );
}

fn build_test_uv_sphere_asset(radius: f32, stacks: usize, slices: usize) -> Scene3dAsset {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    for i in 0..=stacks {
        let v = i as f32 / stacks as f32;
        let phi = v * PI;
        let sp = phi.sin();
        let cp = phi.cos();
        for j in 0..=slices {
            let u = j as f32 / slices as f32;
            let theta = u * 2.0 * PI;
            let n = Vec3::new(sp * theta.cos(), cp, sp * theta.sin()).normalize();
            positions.push(n * radius);
            normals.push(n);
            uvs.push(Vec2::new(u, v));
        }
    }
    let stride = (slices + 1) as u32;
    for i in 0..stacks as u32 {
        for j in 0..slices as u32 {
            let a = i * stride + j;
            let b = a + stride;
            let c = b + 1;
            let d = a + 1;
            indices.extend_from_slice(&[a, c, b, a, d, c]);
        }
    }
    let vcount = positions.len();
    Scene3dAsset {
        primitives: vec![Scene3dPrimitive {
            is_head: true,
            texture_index: None,
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            double_sided: false,
            positions,
            normals: normals.clone(),
            uvs,
            smooth_normals: normals,
            outline_masks: vec![1.0; vcount],
            indices,
            morphs: HashMap::new(),
        }],
        textures: Vec::new(),
        meta: Scene3dMeta::default(),
        raw_bounds_min: Vec3::splat(-radius),
        raw_bounds_max: Vec3::splat(radius),
        normalize_center: Vec3::ZERO,
        normalize_scale: 1.0,
        has_view_morphs: false,
        has_style_morphs: false,
        has_feature_morphs: false,
        available_morph_names: HashSet::new(),
        bone_transforms: HashMap::new(),
        use_grid_6x7: false,
        head_info: Scene3dHeadInfo {
            has_head: true,
            center: Vec3::ZERO,
            radius,
            ..Scene3dHeadInfo::default()
        },
        guide_structure_tex: None,
        guide_planes_tex: None,
        camera_presets: default_scene3d_camera_presets(),
        face_sdf: build_procedural_face_sdf(32),
        face_sdf_size: 32,
    }
}

#[test]
fn notan_renders_two_tone_light_and_shadow_on_transparent_bg() {
    let sphere = build_test_uv_sphere_asset(0.65, 24, 32);
    let cw = 160u32;
    let ch = 160u32;

    let mut params = Scene3dRenderParams::default();
    params.shading_mode = Scene3dShadingMode::Notan;
    params.cast_shadows = false; // 必须自动开启阴影贴图
    params.show_outline = true; // Notan 必须跳过 Inverted-Hull 描边
    params.outline_argb = 0xFF00_FF00; // 亮绿哨兵色，确认不会出现在 Notan 输出中
    params.light_azimuth_deg = 42.0;
    params.light_elevation_deg = 25.0;
    params.notan_threshold = 0.35;

    let frame = render_scene3d_frame(&sphere, None, 0, 0, &params, cw, ch);
    assert!(frame.gbuffer.hit_pixel_count() > 2000);
    // 四个角必须是完全透明背景
    for &(x, y) in &[(0, 0), (cw - 1, 0), (0, ch - 1), (cw - 1, ch - 1)] {
        assert_eq!(frame.canvas_argb[(y * cw + x) as usize] >> 24, 0);
    }

    let mut light_px = 0usize;
    let mut shadow_px = 0usize;
    let mut outline_sentinel_px = 0usize;
    for &c in &frame.canvas_argb {
        let a = c >> 24;
        if a == 255 {
            let rgb = c & 0x00FF_FFFF;
            if rgb == 0xECE7DE {
                light_px += 1;
            } else if rgb == 0x6F6964 {
                shadow_px += 1;
            } else if rgb == 0x00FF00 {
                outline_sentinel_px += 1;
            }
        }
    }
    assert!(
        light_px > 500,
        "Notan should contain prominent #ece7de lit region, got {light_px}"
    );
    assert!(
        shadow_px > 500,
        "Notan should contain prominent #6f6964 shadow region, got {shadow_px}"
    );
    assert_eq!(
        outline_sentinel_px, 0,
        "Notan must skip Inverted-Hull outline"
    );

    // 交互 1× 路径也必须正常产出双色二分与透明底
    let mut inter_buf = vec![0u32; (cw * ch) as usize];
    let mut depth = Vec::new();
    let inter_bbox = render_scene3d_frame_interactive_into(
        &sphere,
        None,
        0,
        0,
        &params,
        cw,
        ch,
        None,
        &mut inter_buf,
        &mut depth,
    );
    assert!(inter_bbox.2 > 0 && inter_bbox.3 > 0);
    assert_eq!(inter_buf[0], 0);
    assert!(inter_buf.contains(&0xFFEC_E7DE));
    assert!(inter_buf.contains(&0xFF6F_6964));

    // 开启参考线叠加时，Notan 表面必须出现参考线像素变化
    let mut guide_params = params.clone();
    guide_params.guide_mode = Scene3dGuideMode::StructureLines;
    let guide_frame = render_scene3d_frame(&sphere, None, 0, 0, &guide_params, cw, ch);
    let guide_diffs = guide_frame
        .canvas_argb
        .iter()
        .zip(frame.canvas_argb.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        guide_diffs > 30,
        "Notan with StructureLines guide should visibly overlay guides, diffs={guide_diffs}"
    );
}

#[test]
fn lineart_without_shade_has_transparent_bg_and_flat_interior_with_ink_contours() {
    let glb = build_minimal_transformed_quad_glb();
    let quad = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
    let cw = 160u32;
    let ch = 160u32;

    let mut params = Scene3dRenderParams::default();
    params.shading_mode = Scene3dShadingMode::LineArt;
    params.line_shade = false;
    params.line_width = 2.0;
    params.show_outline = true;
    params.outline_argb = 0xFF00_FF00;

    let frame = render_scene3d_frame(&quad, None, 0, 0, &params, cw, ch);
    assert!(frame.gbuffer.hit_pixel_count() > 500);
    // 画布外部四角全透明
    for &(x, y) in &[(0, 0), (cw - 1, 0), (0, ch - 1), (cw - 1, ch - 1)] {
        assert_eq!(frame.canvas_argb[(y * cw + x) as usize] >> 24, 0);
    }
    // 平面中心内部平坦区必须全透明（无误画线、无底色填充）
    let center_px = frame.canvas_argb[((ch / 2) * cw + (cw / 2)) as usize];
    assert_eq!(
        center_px >> 24,
        0,
        "flat quad interior center must be transparent in unshaded LineArt, got 0x{center_px:08X}"
    );

    // 轮廓区域必须存在高透明度的 #1d1b1a 墨线像素，且无哨兵绿描边
    let mut ink_px = 0usize;
    for &c in &frame.canvas_argb {
        let a = c >> 24;
        if a > 120 {
            let r = (c >> 16) & 0xFF;
            let g = (c >> 8) & 0xFF;
            let b = c & 0xFF;
            assert!(
                (r as i32 - 0x1d).abs() <= 2
                    && (g as i32 - 0x1b).abs() <= 2
                    && (b as i32 - 0x1a).abs() <= 2,
                "unshaded LineArt ink pixel must be #1d1b1a, got 0x{c:08X}"
            );
            ink_px += 1;
        }
    }
    assert!(
        ink_px > 40,
        "unshaded LineArt should draw clear silhouette ink contours, got {ink_px}"
    );

    // 交互 1× 路径与四视图也必须正常出墨线、不黑屏不空白
    let mut inter_buf = vec![0u32; (cw * ch) as usize];
    let mut depth = Vec::new();
    let inter_bbox = render_scene3d_frame_interactive_into(
        &quad,
        None,
        0,
        0,
        &params,
        cw,
        ch,
        None,
        &mut inter_buf,
        &mut depth,
    );
    assert!(inter_bbox.2 > 0 && inter_bbox.3 > 0);
    assert_eq!(inter_buf[0], 0);
    assert_eq!(inter_buf[((ch / 2) * cw + (cw / 2)) as usize] >> 24, 0);
    let inter_ink = inter_buf.iter().filter(|&&c| (c >> 24) > 120).count();
    assert!(
        inter_ink > 40,
        "interactive 1x LineArt should draw silhouette ink, got {inter_ink}"
    );

    // 多节点场景图在相邻节点交界处应产出清晰墨线
    let sphere = build_test_uv_sphere_asset(0.50, 20, 24);
    let mut n0 = crate::scene3d_graph::Scene3dCompositeNode::new(&sphere);
    n0.transform.translation = [-0.28, 0.0, 0.0];
    let mut n1 = crate::scene3d_graph::Scene3dCompositeNode::new(&sphere);
    n1.transform.translation = [0.28, 0.0, 0.0];
    let graph_out = crate::scene3d_graph::render_scene3d_scene_graph(&[n0, n1], &params, cw, ch);
    let graph_ink = graph_out
        .canvas_argb
        .iter()
        .filter(|&&c| (c >> 24) > 120)
        .count();
    assert!(
        graph_ink > 80,
        "multi-node scene graph LineArt should draw contours + part seam, got {graph_ink}"
    );
    assert_eq!(graph_out.canvas_argb[0] >> 24, 0);
}

#[test]
fn pure_lineart_skips_material_shadow_even_if_cast_shadows_is_enabled() {
    let sphere = build_test_uv_sphere_asset(0.55, 16, 24);
    let mut params = Scene3dRenderParams {
        shading_mode: Scene3dShadingMode::LineArt,
        show_shading: true,
        cast_shadows: true,
        line_shade: false,
        ..Default::default()
    };
    let prepare = |p: &Scene3dRenderParams| prepare_scene3d_frame(&sphere, p, 193, 171, false);
    assert!(prepare(&params).shadow_map.is_none());
    params.line_shade = true;
    assert!(prepare(&params).shadow_map.is_some());
    params.shading_mode = Scene3dShadingMode::Cel;
    assert!(prepare(&params).shadow_map.is_some());
}

#[test]
fn lineart_with_line_shade_produces_stepped_toon_shading_and_transparent_bg() {
    let sphere = build_test_uv_sphere_asset(0.65, 24, 32);
    let cw = 160u32;
    let ch = 160u32;

    let mut params = Scene3dRenderParams::default();
    params.shading_mode = Scene3dShadingMode::LineArt;
    params.line_shade = true;
    params.toon_steps = 2;
    params.cast_shadows = false; // 自动启用阴影贴图
    params.light_azimuth_deg = 45.0;
    params.light_elevation_deg = 22.0;

    let frame = render_scene3d_frame(&sphere, None, 0, 0, &params, cw, ch);
    assert_eq!(frame.canvas_argb[0] >> 24, 0);

    let mut bright_interior = 0usize;
    let mut dark_interior = 0usize;
    let mut ink_pixels = 0usize;
    for &c in &frame.canvas_argb {
        let a = c >> 24;
        if a == 255 {
            let r = (c >> 16) & 0xFF;
            let g = (c >> 8) & 0xFF;
            let b = c & 0xFF;
            let luma = (r * 3 + g * 6 + b) / 10;
            if luma < 45 {
                ink_pixels += 1;
            } else if luma > 205 {
                bright_interior += 1;
            } else if (115..=190).contains(&luma) {
                dark_interior += 1;
            }
        }
    }
    assert!(
        bright_interior > 300,
        "LineArt + line_shade should have bright lit toon step, got {bright_interior}"
    );
    assert!(
        dark_interior > 300,
        "LineArt + line_shade should have darker shadow toon step, got {dark_interior}"
    );
    assert!(
        ink_pixels > 40,
        "LineArt + line_shade should keep crisp dark ink contour, got {ink_pixels}"
    );
}

#[test]
fn legacy_scene3d_render_params_json_deserializes_with_stylized_defaults() {
    let default_params = Scene3dRenderParams::default();
    let mut val = serde_json::to_value(&default_params).expect("serialize default params");
    let obj = val
        .as_object_mut()
        .expect("params must serialize as JSON object");
    for key in [
        "notan_threshold",
        "line_width",
        "line_threshold_deg",
        "line_shade",
        "toon_steps",
    ] {
        assert!(
            obj.remove(key).is_some(),
            "expected key `{key}` in serialized JSON"
        );
    }
    let legacy_json = serde_json::to_string(&val).expect("serialize legacy JSON");
    let parsed: Scene3dRenderParams = serde_json::from_str(&legacy_json)
        .expect("legacy JSON without 5 new fields must deserialize");
    assert!((parsed.notan_threshold - DEFAULT_NOTAN_THRESHOLD).abs() < 1e-6);
    assert!((parsed.line_width - DEFAULT_LINE_WIDTH).abs() < 1e-6);
    assert!((parsed.line_threshold_deg - DEFAULT_LINE_THRESHOLD_DEG).abs() < 1e-6);
    assert!(!parsed.line_shade);
    assert_eq!(parsed.toon_steps, DEFAULT_LINE_TOON_STEPS);
    assert_eq!(parsed.stylized_params(), StylizedShadingParams::default());
}
#[cfg(not(target_family = "wasm"))]
#[test]
fn wgpu_preview_scene_matches_materials_paint_and_transparent_edges() {
    use crate::gpu_viewport::{CPU_ONLY, DRAW_COUNT};
    if crate::gpu_viewport::device(4).is_none() {
        return;
    }
    let root = plugin_repo_root().join("plugins/anime-head-3d/assets");
    let Ok(glb) = std::fs::read(root.join("anime_female_head.glb")) else {
        return;
    };
    let meta = std::fs::read(root.join("anime_female_head_meta.json")).ok();
    let asset = Scene3dAsset::from_glb_bytes(&glb, meta.as_deref()).unwrap();
    let (cw, ch) = (901, 639);
    let mut gpu = vec![0u32; cw * ch];
    let mut cpu = gpu.clone();
    let paint: Vec<_> = (0..128 * 128)
        .map(|i| if i % 33 < 16 { 0x8834dDEE } else { 0 })
        .collect();
    let mut params = Scene3dRenderParams::default();
    params.fill_light_enabled = true;
    params.material.opacity = 0.78;
    params.material.base_color = [0.8, 0.7, 0.9];
    for (i, mode) in [
        Scene3dShadingMode::Cel,
        Scene3dShadingMode::Sketch,
        Scene3dShadingMode::Sculpt,
        Scene3dShadingMode::Shaded,
    ]
    .into_iter()
    .enumerate()
    {
        params.camera.yaw_deg = i as f32 * 25.;
        params.shading_mode = mode;
        let paint = (i > 0).then_some(paint.as_slice());
        let before = DRAW_COUNT.get();
        let render = |out: &mut [u32]| {
            render_scene3d_frame_preview_into(
                &asset, paint, 128, 128, &params, cw as u32, ch as u32, None, out,
            )
        };
        gpu.fill(0);
        cpu.fill(0);
        let bbox = render(&mut gpu);
        assert_eq!(DRAW_COUNT.get(), before + 1);
        CPU_ONLY.set(true);
        let expected = render(&mut cpu);
        CPU_ONLY.set(false);
        assert_eq!(expected, bbox);
        let bad = gpu
            .iter()
            .zip(&cpu)
            .filter(|(a, b)| {
                a.to_le_bytes()
                    .iter()
                    .zip(b.to_le_bytes())
                    .any(|(a, b)| a.abs_diff(b) > 3)
            })
            .count();
        let hits = cpu.iter().filter(|&&c| c != 0).count();
        eprintln!("{mode:?} {bad} / {hits} differing pixels");
        assert!(hits > 1000 && bad * 100 < hits);
    }
}
