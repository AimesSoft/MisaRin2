//! MisaRin2 3D Creative V2 引擎全覆盖单元测试：
//! 1. 9 风格 Face Mixer（限幅/非限幅、GLB `style_*` Morph 与参数化兜底、旧 JSON 向后兼容）
//! 2. 7 部位五官精细调节（左右眼/眉/耳严格单侧隔离不串边、重置、非均匀缩放、独立头颈转向）
//! 3. Gouraud / Phong / Realistic GGX PBR、双平行光、512×512 Shadow Map 自阴影、半透明与参考线细分、漫画透视
//! 4. 四视图并行渲染（`render_scene3d_quad_view`）
//! 5. 多节点 3D 场景图（父子挂点、隐藏原人偶头部、头转联动、共享 Z-Buffer、完整 vs 交互逐像素一致）
//! 6. G-Buffer 驱动的 LT 转换（线稿、矢量折线 `vector_polylines`、三种半调漫画网点 `tone_argb_pixels`）
//! 7. 交互极速渲染 vs 完整渲染在新模式/新特性组合下的逐像素 100% 一致性

use std::f32::consts::PI;

use glam::Vec3;

use crate::{
    Scene3dAsset, Scene3dAttachAnchor, Scene3dCamera, Scene3dCompositeNode, Scene3dFaceMixer,
    Scene3dFacialFeatures, Scene3dFeaturePart, Scene3dFeatureSide, Scene3dGuideMode,
    Scene3dLtParams, Scene3dMaterialOverride, Scene3dNodeTransform, Scene3dRenderParams,
    Scene3dShadingMode, Scene3dToneDotStyle, compute_perspective_guide_from_camera,
    extract_scene3d_lt_layers, render_scene3d_frame, render_scene3d_frame_interactive_into,
    render_scene3d_quad_view, render_scene3d_scene_graph,
    render_scene3d_scene_graph_interactive_into, resolve_attach_anchor_matrix,
};

/// 构造一个带法线、UV、可选 `style_*` Morph、可选 `"Head"` 节点的 3D 球体/人头 GLB，
/// 顶点对称分布在 `[-0.8, 0.8]` 范围并附加向下延伸的颈部顶点，用于全面验证五官/转向/着色/LT。
fn build_procedural_head_glb(with_style_morph: bool, mesh_name: &str) -> Vec<u8> {
    let rings = 18usize;
    let sectors = 28usize;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u16> = Vec::new();

    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        // phi: 0 (头顶 +Y) .. PI (底部 -Y)，下半部略延伸成颈部轮廓
        let phi = v * PI;
        let sin_p = phi.sin();
        let cos_p = phi.cos();
        let y_scale = if cos_p < -0.65 { 1.25 } else { 1.0 };
        let xz_scale = if cos_p < -0.72 { 0.55 } else { 0.85 };
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * 2.0 * PI;
            let nx = sin_p * theta.sin();
            let ny = cos_p;
            let nz = sin_p * theta.cos();
            let px = nx * xz_scale;
            let py = ny * y_scale;
            let pz = nz * 0.90;
            positions.push([px, py, pz]);
            let n = Vec3::new(nx, ny, nz).normalize_or_zero();
            normals.push(n.to_array());
            uvs.push([u, v]);
        }
    }
    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let a = (r * stride + s) as u16;
            let b = ((r + 1) * stride + s) as u16;
            let c = ((r + 1) * stride + s + 1) as u16;
            let d = (r * stride + s + 1) as u16;
            // 外法线朝外的 CCW 缠绕
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    let vcount = positions.len();
    let mut bin = Vec::new();
    let push_f32_slice = |bin: &mut Vec<u8>, data: &[[f32; 3]]| -> (usize, usize) {
        let off = bin.len();
        for item in data {
            for c in item {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        (off, bin.len() - off)
    };

    let (pos_off, pos_len) = push_f32_slice(&mut bin, &positions);
    let (norm_off, norm_len) = push_f32_slice(&mut bin, &normals);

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

    let mut buffer_views = vec![
        serde_json::json!({ "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len }),
        serde_json::json!({ "buffer": 0, "byteOffset": norm_off, "byteLength": norm_len }),
        serde_json::json!({ "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len }),
        serde_json::json!({ "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }),
    ];
    let mut accessors = vec![
        serde_json::json!({ "bufferView": 0, "componentType": 5126, "count": vcount, "type": "VEC3" }),
        serde_json::json!({ "bufferView": 1, "componentType": 5126, "count": vcount, "type": "VEC3" }),
        serde_json::json!({ "bufferView": 2, "componentType": 5126, "count": vcount, "type": "VEC2" }),
        serde_json::json!({ "bufferView": 3, "componentType": 5123, "count": indices.len(), "type": "SCALAR" }),
    ];

    let mut prim_obj = serde_json::json!({
        "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
        "indices": 3,
        "material": 0
    });

    if with_style_morph {
        let mut morph_pos = Vec::with_capacity(vcount);
        let mut morph_norm = Vec::with_capacity(vcount);
        for p in &positions {
            // style_chibi：加宽 X，缩短底部 Y
            morph_pos.push([p[0] * 0.25, -p[1] * 0.12, 0.0]);
            morph_norm.push([0.0, 0.0, 0.0]);
        }
        let (mp_off, mp_len) = push_f32_slice(&mut bin, &morph_pos);
        let (mn_off, mn_len) = push_f32_slice(&mut bin, &morph_norm);
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        buffer_views
            .push(serde_json::json!({ "buffer": 0, "byteOffset": mp_off, "byteLength": mp_len }));
        buffer_views
            .push(serde_json::json!({ "buffer": 0, "byteOffset": mn_off, "byteLength": mn_len }));
        accessors.push(
            serde_json::json!({ "bufferView": 4, "componentType": 5126, "count": vcount, "type": "VEC3" }),
        );
        accessors.push(
            serde_json::json!({ "bufferView": 5, "componentType": 5126, "count": vcount, "type": "VEC3" }),
        );
        prim_obj["targets"] = serde_json::json!([{ "POSITION": 4, "NORMAL": 5 }]);
        prim_obj["extras"] = serde_json::json!({ "targetNames": ["style_chibi"] });
    }

    let json_val = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "Head", "mesh": 0 }],
        "materials": [{
            "name": "HeadMat",
            "doubleSided": false,
            "pbrMetallicRoughness": { "baseColorFactor": [0.95, 0.90, 0.86, 1.0] }
        }],
        "meshes": [{
            "name": mesh_name,
            "primitives": [prim_obj]
        }],
        "bufferViews": buffer_views,
        "accessors": accessors,
        "buffers": [{ "byteLength": bin.len() }]
    });

    pack_glb(json_val, bin)
}

/// 构造一个带两个独立 Primitive（`BodyMat` 躯干板 + `HeadMat` 头部板）和 `"Head"` 骨骼节点的测试人偶 GLB
fn build_body_plus_head_glb() -> Vec<u8> {
    // Primitive 0: 躯干矩形（下方 y ∈ [-1.0, 0.1]）
    let body_pos: [[f32; 3]; 4] = [
        [-0.45, -1.0, 0.0],
        [0.45, -1.0, 0.0],
        [0.45, 0.1, 0.0],
        [-0.45, 0.1, 0.0],
    ];
    // Primitive 1: 原人偶头部矩形（上方 y ∈ [0.2, 1.0]）
    let head_pos: [[f32; 3]; 4] = [
        [-0.35, 0.2, 0.0],
        [0.35, 0.2, 0.0],
        [0.35, 1.0, 0.0],
        [-0.35, 1.0, 0.0],
    ];
    let norms: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
    let uvs: [[f32; 2]; 4] = [[0.1, 0.9], [0.9, 0.9], [0.9, 0.1], [0.1, 0.1]];
    let idxs: [u16; 6] = [0, 1, 2, 0, 2, 3];

    let mut bin = Vec::new();
    let push_v3 = |b: &mut Vec<u8>, s: &[[f32; 3]]| -> (usize, usize) {
        let o = b.len();
        for p in s {
            for c in p {
                b.extend_from_slice(&c.to_le_bytes());
            }
        }
        (o, b.len() - o)
    };
    let (bp_off, bp_len) = push_v3(&mut bin, &body_pos);
    let (hp_off, hp_len) = push_v3(&mut bin, &head_pos);
    let (n_off, n_len) = push_v3(&mut bin, &norms);
    let uv_off = bin.len();
    for u in &uvs {
        for c in u {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let uv_len = bin.len() - uv_off;
    let i_off = bin.len();
    for &i in &idxs {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let i_len = bin.len() - i_off;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json_val = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "name": "BodyRoot", "mesh": 0 },
            { "name": "Head", "translation": [0.0, 0.6, 0.0] }
        ],
        "materials": [
            { "name": "BodyMat", "pbrMetallicRoughness": { "baseColorFactor": [0.35, 0.55, 0.85, 1.0] } },
            { "name": "HeadMat", "pbrMetallicRoughness": { "baseColorFactor": [0.95, 0.25, 0.25, 1.0] } }
        ],
        "meshes": [{
            "name": "FigureMesh",
            "primitives": [
                { "attributes": { "POSITION": 0, "NORMAL": 2, "TEXCOORD_0": 3 }, "indices": 4, "material": 0 },
                { "attributes": { "POSITION": 1, "NORMAL": 2, "TEXCOORD_0": 3 }, "indices": 4, "material": 1 }
            ]
        }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": bp_off, "byteLength": bp_len },
            { "buffer": 0, "byteOffset": hp_off, "byteLength": hp_len },
            { "buffer": 0, "byteOffset": n_off, "byteLength": n_len },
            { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len },
            { "buffer": 0, "byteOffset": i_off, "byteLength": i_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 3, "componentType": 5126, "count": 4, "type": "VEC2" },
            { "bufferView": 4, "componentType": 5123, "count": 6, "type": "SCALAR" }
        ],
        "buffers": [{ "byteLength": bin.len() }]
    });
    pack_glb(json_val, bin)
}

/// 构造一前一后两块分离平面，用于在主光正对 +Z 时清晰验证局部 Shadow Map 投射阴影
fn build_shadow_caster_receiver_glb() -> Vec<u8> {
    let positions: [[f32; 3]; 8] = [
        // 后方大受光板 z = -0.35
        [-1.0, -1.0, -0.35],
        [1.0, -1.0, -0.35],
        [1.0, 1.0, -0.35],
        [-1.0, 1.0, -0.35],
        // 前方小遮挡板（偏向右上方，沿 +Z/+X 光路投射阴影到后板左下区域）
        [0.05, 0.05, 0.35],
        [0.65, 0.05, 0.35],
        [0.65, 0.65, 0.35],
        [0.05, 0.65, 0.35],
    ];
    let normals: [[f32; 3]; 8] = [[0.0, 0.0, 1.0]; 8];
    let uvs: [[f32; 2]; 8] = [
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
    ];
    let indices: [u16; 12] = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];

    let mut bin = Vec::new();
    let p_off = bin.len();
    for p in &positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let p_len = bin.len() - p_off;
    let n_off = bin.len();
    for n in &normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let n_len = bin.len() - n_off;
    let u_off = bin.len();
    for u in &uvs {
        for c in u {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let u_len = bin.len() - u_off;
    let i_off = bin.len();
    for &i in &indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let i_len = bin.len() - i_off;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json_val = serde_json::json!({
        "asset": { "version": "2.0" },
        "meshes": [{
            "name": "ShadowTest",
            "primitives": [{
                "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
                "indices": 3
            }]
        }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": p_off, "byteLength": p_len },
            { "buffer": 0, "byteOffset": n_off, "byteLength": n_len },
            { "buffer": 0, "byteOffset": u_off, "byteLength": u_len },
            { "buffer": 0, "byteOffset": i_off, "byteLength": i_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 8, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 8, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5123, "count": 12, "type": "SCALAR" }
        ],
        "buffers": [{ "byteLength": bin.len() }]
    });
    pack_glb(json_val, bin)
}

fn pack_glb(json_val: serde_json::Value, bin: Vec<u8>) -> Vec<u8> {
    let mut json_bytes = serde_json::to_vec(&json_val).unwrap();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    glb
}

// ============================================================================
// 测试 1：Face Mixer 限幅/非限幅、GLB Morph 与参数化兜底、旧 JSON 向后兼容
// ============================================================================

#[test]
fn face_mixer_limiting_presets_morph_and_parametric_fallback() {
    let mut fm = Scene3dFaceMixer::default();
    assert!(fm.is_neutral());
    assert!(fm.limit_face_mixer);

    fm.set_preset("chibi");
    assert_eq!(fm.chibi, 1.0);
    assert_eq!(fm.realistic, 0.0);

    // 限幅开启：0.8 + 0.8 = 1.6 -> 归一化到 0.5 + 0.5 = 1.0
    fm.realistic = 0.8;
    fm.chibi = 0.8;
    fm.limit_face_mixer = true;
    let lim = fm.effective_weights();
    assert!((lim[0] - 0.5).abs() < 1e-5);
    assert!((lim[7] - 0.5).abs() < 1e-5);
    assert!((lim.iter().sum::<f32>() - 1.0).abs() < 1e-5);

    // 限幅关闭：保留原始值（clamped 到 1.5）
    fm.limit_face_mixer = false;
    fm.chibi = 2.0;
    let raw = fm.effective_weights();
    assert!((raw[0] - 0.8).abs() < 1e-5);
    assert!((raw[7] - 1.5).abs() < 1e-5);

    fm.reset();
    assert!(fm.is_neutral());
    assert!(!fm.limit_face_mixer, "reset should keep user limit switch");

    // 1) 带 style_chibi Morph Target 的 GLB
    let morph_glb = build_procedural_head_glb(true, "HeadMorph");
    let morph_asset = Scene3dAsset::from_glb_bytes(&morph_glb, None).unwrap();
    assert!(morph_asset.has_style_morphs);
    assert!(
        morph_asset
            .morph_target_names()
            .contains(&"style_chibi".to_string())
    );

    let base_params = Scene3dRenderParams::default();
    let mut chibi_params = base_params.clone();
    chibi_params.face_mixer.set_preset("chibi");
    let f_base = render_scene3d_frame(&morph_asset, None, 0, 0, &base_params, 160, 160);
    let f_chibi = render_scene3d_frame(&morph_asset, None, 0, 0, &chibi_params, 160, 160);
    assert_ne!(
        f_base.canvas_argb, f_chibi.canvas_argb,
        "style_chibi morph should alter rendered frame"
    );
    assert!(
        f_chibi.bbox.2 > f_base.bbox.2,
        "style_chibi morph widens the head"
    );

    // 2) 不含 style_* Morph 的旧资产：参数化几何风格兜底依然产生清晰自然的变化
    let plain_glb = build_procedural_head_glb(false, "HeadLegacy");
    let plain_asset = Scene3dAsset::from_glb_bytes(&plain_glb, None).unwrap();
    assert!(!plain_asset.has_style_morphs);
    let p_base = render_scene3d_frame(&plain_asset, None, 0, 0, &base_params, 160, 160);
    let p_chibi = render_scene3d_frame(&plain_asset, None, 0, 0, &chibi_params, 160, 160);
    assert_ne!(
        p_base.canvas_argb, p_chibi.canvas_argb,
        "parametric style fallback should deform legacy head"
    );

    // 3) 向后兼容旧序列化 JSON（不含任何 V2 字段）
    let legacy_json = serde_json::json!({
        "camera": { "yaw_deg": 15.0, "pitch_deg": -5.0 },
        "shading_mode": "Cel",
        "light_preset": 1,
        "sun_time_hours": 10.5,
        "light_azimuth_deg": 36.0,
        "light_elevation_deg": 28.0,
        "follow_camera_light": false,
        "ambient_strength": 0.48,
        "rim_strength": 0.35,
        "cel_threshold": 0.05,
        "show_outline": true,
        "outline_width": 1.35,
        "outline_argb": 0xFF26212Bu32,
        "show_base_texture": true,
        "view_morph_enabled": true,
        "view_morph_strength": 1.0,
        "guide_mode": "Off",
        "guide_opacity": 0.65,
        "guide_above_paint": true,
        "symmetry_x": false
    });
    let decoded: Scene3dRenderParams = serde_json::from_value(legacy_json)
        .expect("legacy Scene3dRenderParams JSON must deserialize");
    assert_eq!(decoded.camera.manga_perspective, 0.0);
    assert!(decoded.face_mixer.is_neutral());
    assert!(decoded.face_mixer.limit_face_mixer);
    assert!(decoded.facial_features.is_neutral());
    assert!(decoded.key_light_enabled);
    assert!(!decoded.fill_light_enabled);
    assert!(!decoded.cast_shadows);
    assert_eq!(decoded.material, Scene3dMaterialOverride::default());
    assert!(decoded.guide_show_center_line);
    assert!(decoded.guide_show_plane_break);
    assert!(decoded.guide_show_neck_planes);
}

// ============================================================================
// 测试 2：7 部位五官精细调节、左右独立不串边、非均匀缩放与独立头颈转向
// ============================================================================

#[test]
fn facial_features_left_right_isolation_reset_scale_and_head_direction() {
    let glb = build_procedural_head_glb(false, "HeadFeatures");
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

    // 1. reset_part 左右独立重置验证
    let mut ff = Scene3dFacialFeatures::default();
    ff.eyes.left.pos_y = 0.8;
    ff.eyes.right.pos_y = -0.6;
    ff.reset_part(Scene3dFeaturePart::Eyes, Scene3dFeatureSide::Left);
    assert_eq!(ff.eyes.left.pos_y, 0.0);
    assert_eq!(ff.eyes.right.pos_y, -0.6);
    ff.reset_all();
    assert!(ff.is_neutral());

    // 2. 仅调节左眼（x > 0），验证右侧（x < 0）全部顶点零位移（严格不串边！）
    let base_params = Scene3dRenderParams::default();
    let f_base = render_scene3d_frame(&asset, None, 0, 0, &base_params, 160, 160);

    let mut left_eye_params = base_params.clone();
    left_eye_params.facial_features.eyes.left.pos_y = 1.0;
    left_eye_params.facial_features.eyes.left.size = 0.9;
    left_eye_params.facial_features.eyes.left.angle = 0.8;
    let f_left = render_scene3d_frame(&asset, None, 0, 0, &left_eye_params, 160, 160);

    let base_pos = &f_base.gbuffer.surface.primitives[0].positions_local;
    let left_pos = &f_left.gbuffer.surface.primitives[0].positions_local;
    let mut max_left_side_disp = 0.0f32;
    let mut max_right_side_disp = 0.0f32;
    for (p0, p1) in base_pos.iter().zip(left_pos.iter()) {
        let d = (*p1 - *p0).length();
        if p0.x > 0.05 {
            max_left_side_disp = max_left_side_disp.max(d);
        } else if p0.x < -0.05 {
            max_right_side_disp = max_right_side_disp.max(d);
        }
    }
    assert!(
        max_left_side_disp > 0.02,
        "left eye region (x > 0) must deform noticeably, got {max_left_side_disp}"
    );
    assert!(
        max_right_side_disp < 1e-6,
        "right side (x < 0) must NOT bleed when only left eye changes, got {max_right_side_disp}"
    );

    // 3. 独立头颈转向 Direction（抬头 + 右转 + 歪头）：头部显著转动，颈根部保持稳定不撕裂
    let mut dir_params = base_params.clone();
    dir_params.facial_features.direction.tilt_deg = 22.0;
    dir_params.facial_features.direction.angle_deg = 32.0;
    dir_params.facial_features.direction.side_tilt_deg = -14.0;
    let f_dir = render_scene3d_frame(&asset, None, 0, 0, &dir_params, 160, 160);
    let dir_pos = &f_dir.gbuffer.surface.primitives[0].positions_local;
    let mut max_top_disp = 0.0f32;
    let mut max_neck_root_disp = 0.0f32;
    for (p0, p1) in base_pos.iter().zip(dir_pos.iter()) {
        let h_y = (p0.y - asset.head_info.center.y) / asset.head_info.radius.max(0.05);
        let d = (*p1 - *p0).length();
        if h_y > 0.4 {
            max_top_disp = max_top_disp.max(d);
        } else if h_y < -1.4 {
            max_neck_root_disp = max_neck_root_disp.max(d);
        }
    }
    assert!(
        max_top_disp > 0.15,
        "head top should rotate strongly with Direction, got {max_top_disp}"
    );
    assert!(
        max_neck_root_disp < 0.05,
        "neck root should stay anchored, got {max_neck_root_disp}"
    );

    // 4. 非均匀缩放 scale_xyz：拉宽 X 并压扁 Y
    let mut scale_params = base_params.clone();
    scale_params.facial_features.head.scale_xyz = [1.45, 0.78, 1.0];
    let f_scale = render_scene3d_frame(&asset, None, 0, 0, &scale_params, 160, 160);
    assert!(
        f_scale.bbox.2 > f_base.bbox.2 + 8,
        "scale_xyz.x=1.45 should widen screen bbox"
    );
}

// ============================================================================
// 测试 3：Gouraud / Phong / Realistic PBR、双光源、Shadow Map 自阴影、半透明、漫画透视、参考线细分
// ============================================================================

#[test]
fn shaders_dual_lights_pbr_shadow_map_manga_perspective_and_guide_filters() {
    let head_glb = build_procedural_head_glb(false, "HeadShading");
    let head = Scene3dAsset::from_glb_bytes(&head_glb, None).unwrap();

    // 1. 全 7 种着色模式（含新增 Gouraud / Phong / Realistic）正常渲染且素白模式严格纯白
    let mut mode_frames = Vec::new();
    for mode in [
        Scene3dShadingMode::Cel,
        Scene3dShadingMode::Sketch,
        Scene3dShadingMode::Sculpt,
        Scene3dShadingMode::Shaded,
        Scene3dShadingMode::Gouraud,
        Scene3dShadingMode::Phong,
        Scene3dShadingMode::Realistic,
    ] {
        let mut p = Scene3dRenderParams::default();
        p.shading_mode = mode;
        p.show_outline = false;
        let f = render_scene3d_frame(&head, None, 0, 0, &p, 128, 128);
        assert!(
            f.gbuffer.hit_pixel_count() > 500,
            "mode={mode:?} must render hits"
        );
        mode_frames.push((mode, f.canvas_argb));

        // 素白模式验证
        p.show_shading = false;
        p.show_base_texture = false;
        let f_white = render_scene3d_frame(&head, None, 0, 0, &p, 96, 96);
        let c = f_white.canvas_argb[48 * 96 + 48];
        assert_eq!(
            c, 0xFFFF_FFFF,
            "unshaded white clay for {mode:?} must be #FFFFFF"
        );
    }
    // Gouraud / Phong / Realistic 彼此结果不同
    assert_ne!(
        mode_frames[4].1, mode_frames[5].1,
        "Gouraud and Phong must differ"
    );
    assert_ne!(
        mode_frames[5].1, mode_frames[6].1,
        "Phong and Realistic PBR must differ"
    );

    // 2. Realistic PBR：金属度、粗糙度、自发光与半透明 opacity 生效
    let mut p_pbr = Scene3dRenderParams::default();
    p_pbr.shading_mode = Scene3dShadingMode::Realistic;
    p_pbr.show_outline = false;
    p_pbr.material.roughness = 0.85;
    p_pbr.material.metallic = 0.0;
    let f_dielectric = render_scene3d_frame(&head, None, 0, 0, &p_pbr, 128, 128);

    p_pbr.material.roughness = 0.15;
    p_pbr.material.metallic = 0.95;
    let f_metal = render_scene3d_frame(&head, None, 0, 0, &p_pbr, 128, 128);
    assert_ne!(
        f_dielectric.canvas_argb, f_metal.canvas_argb,
        "PBR metallic/roughness must change shading"
    );

    p_pbr.material.glow_color = [0.2, 0.8, 1.0];
    p_pbr.material.glow_strength = 0.45;
    p_pbr.material.opacity = 0.5;
    let f_glow_semi = render_scene3d_frame(&head, None, 0, 0, &p_pbr, 128, 128);
    let center_px = f_glow_semi.canvas_argb[64 * 128 + 64];
    let alpha = (center_px >> 24) & 0xFF;
    assert!(
        (alpha as i32 - 128).abs() <= 2,
        "opacity=0.5 should yield alpha≈128, got {alpha}"
    );

    // 3. 双平行光：关闭主光并开启蓝色副光，显著照亮画面并抬升蓝色通道
    let mut p_dark = Scene3dRenderParams::default();
    p_dark.shading_mode = Scene3dShadingMode::Phong;
    p_dark.show_outline = false;
    p_dark.key_light_enabled = false;
    p_dark.fill_light_enabled = false;
    let f_no_light = render_scene3d_frame(&head, None, 0, 0, &p_dark, 128, 128);

    let mut p_fill = p_dark.clone();
    p_fill.fill_light_enabled = true;
    p_fill.fill_light_azimuth_deg = 0.0;
    p_fill.fill_light_elevation_deg = 10.0;
    p_fill.fill_light_color = [0.1, 0.3, 1.0];
    p_fill.fill_light_intensity = 1.2;
    let f_with_fill = render_scene3d_frame(&head, None, 0, 0, &p_fill, 128, 128);
    let c0 = f_no_light.canvas_argb[64 * 128 + 64];
    let c1 = f_with_fill.canvas_argb[64 * 128 + 64];
    assert!(
        (c1 & 0xFF) > (c0 & 0xFF) + 35,
        "blue fill light must brighten blue channel: 0x{c0:08X} -> 0x{c1:08X}"
    );

    // 4. 局部 512×512 Shadow Map 自阴影验证
    let shadow_glb = build_shadow_caster_receiver_glb();
    let shadow_asset = Scene3dAsset::from_glb_bytes(&shadow_glb, None).unwrap();
    let mut p_sm = Scene3dRenderParams::default();
    p_sm.shading_mode = Scene3dShadingMode::Phong;
    p_sm.show_outline = false;
    p_sm.light_preset = 1; // Studio：直接采用 light_azimuth_deg / light_elevation_deg
    p_sm.light_azimuth_deg = 28.0;
    p_sm.light_elevation_deg = 26.0;
    p_sm.key_light_enabled = true;
    p_sm.cast_shadows = false;
    let f_unshadowed = render_scene3d_frame(&shadow_asset, None, 0, 0, &p_sm, 160, 160);

    p_sm.cast_shadows = true;
    p_sm.shadow_strength = 0.85;
    p_sm.shadow_softness = 1.0;
    let f_shadowed = render_scene3d_frame(&shadow_asset, None, 0, 0, &p_sm, 160, 160);

    let mut darkened_pixels = 0usize;
    for (&u, &s) in f_unshadowed
        .canvas_argb
        .iter()
        .zip(f_shadowed.canvas_argb.iter())
    {
        if (u >> 24) > 0 && (s >> 24) > 0 {
            let lu = ((u >> 16) & 0xFF) + ((u >> 8) & 0xFF) + (u & 0xFF);
            let ls = ((s >> 16) & 0xFF) + ((s >> 8) & 0xFF) + (s & 0xFF);
            if ls + 24 < lu {
                darkened_pixels += 1;
            }
        }
    }
    assert!(
        darkened_pixels > 150,
        "cast_shadows=true must darken shadow receiver region behind occluder, got {darkened_pixels} pixels"
    );

    // 5. 漫画透视：拉高 manga_perspective 后，近端物体相对远端物体投影跨度增大，且透视尺仍正常有限
    let mut p_mp0 = Scene3dRenderParams::default();
    p_mp0.camera.manga_perspective = 0.0;
    let f_mp0 = render_scene3d_frame(&shadow_asset, None, 0, 0, &p_mp0, 160, 160);

    let mut p_mp1 = p_mp0.clone();
    p_mp1.camera.manga_perspective = 0.9;
    let f_mp1 = render_scene3d_frame(&shadow_asset, None, 0, 0, &p_mp1, 160, 160);
    assert_ne!(
        f_mp0.canvas_argb, f_mp1.canvas_argb,
        "manga_perspective must change perspective projection"
    );
    // 前板在 z=+0.35（索引 4..8），漫画透视下前板在屏幕上的宽度更大
    let s0 = &f_mp0.gbuffer.surface.primitives[0].screen_xy;
    let s1 = &f_mp1.gbuffer.surface.primitives[0].screen_xy;
    let front_w0 = (s0[5].x - s0[4].x).abs();
    let back_w0 = (s0[1].x - s0[0].x).abs();
    let front_w1 = (s1[5].x - s1[4].x).abs();
    let back_w1 = (s1[1].x - s1[0].x).abs();
    assert!(
        (front_w1 / back_w1) > (front_w0 / back_w0) * 1.15,
        "manga_perspective should exaggerate near/far ratio: {:.3} vs {:.3}",
        front_w1 / back_w1,
        front_w0 / back_w0
    );
    let guide_mp = compute_perspective_guide_from_camera(&p_mp1.camera, 160, 160);
    assert!(guide_mp.horizon_y.is_finite() && guide_mp.vp1.0.is_finite());

    // 6. 参考线细分过滤开关
    let mut p_g_all = Scene3dRenderParams::default();
    p_g_all.guide_mode = Scene3dGuideMode::Both;
    p_g_all.guide_opacity = 0.85;
    let f_g_all = render_scene3d_frame(&head, None, 0, 0, &p_g_all, 128, 128);
    let mut p_g_filtered = p_g_all.clone();
    p_g_filtered.guide_show_center_line = false;
    p_g_filtered.guide_show_plane_break = false;
    let f_g_filtered = render_scene3d_frame(&head, None, 0, 0, &p_g_filtered, 128, 128);
    assert_ne!(
        f_g_all.canvas_argb, f_g_filtered.canvas_argb,
        "guide sub-toggles must filter guide pixels"
    );
}

// ============================================================================
// 测试 4：四视图并行渲染（render_scene3d_quad_view）
// ============================================================================

#[test]
fn quad_view_renders_four_distinct_synchronized_panes() {
    let glb = build_procedural_head_glb(false, "HeadQuad");
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

    let mut params = Scene3dRenderParams::default();
    params.camera.yaw_deg = 32.0;
    params.camera.pitch_deg = -10.0;
    params.guide_mode = Scene3dGuideMode::ColorPlanes;

    let [cur, front, side, top] = render_scene3d_quad_view(&asset, None, 0, 0, &params, 120, 120);
    for (idx, buf) in [&cur, &front, &side, &top].iter().enumerate() {
        assert_eq!(buf.len(), 120 * 120);
        let hits = buf.iter().filter(|&&c| (c >> 24) > 0).count();
        assert!(
            hits > 400,
            "quad view pane {idx} should render visible pixels, got {hits}"
        );
    }
    assert_ne!(
        cur, front,
        "Current(32deg) and Front(0deg) panes should differ"
    );
    assert_ne!(front, side, "Front and Side panes should differ");
    assert_ne!(front, top, "Front and Top panes should differ");
}

// ============================================================================
// 测试 5：多节点 3D 场景图（父子挂点、隐藏原人偶头部、头转联动、完整 vs 交互一致）
// ============================================================================

#[test]
fn scene_graph_parent_child_attachment_hide_head_and_interactive_parity() {
    let figure_glb = build_body_plus_head_glb();
    let figure = Scene3dAsset::from_glb_bytes(&figure_glb, None).unwrap();
    let head_glb = build_procedural_head_glb(false, "AttachedHead");
    let head = Scene3dAsset::from_glb_bytes(&head_glb, None).unwrap();
    let prop_glb = build_procedural_head_glb(false, "NoseProp");
    let prop = Scene3dAsset::from_glb_bytes(&prop_glb, None).unwrap();

    let mut params = Scene3dRenderParams::default();
    params.show_outline = true;
    params.camera.yaw_deg = 18.0;
    params.cast_shadows = true;
    params.fill_light_enabled = true;

    // 对比 hide_head_primitives = false 与 true：隐藏原人偶头部后像素显著变化且顶部红块消失
    let mut node_body_with_head = Scene3dCompositeNode::new(&figure);
    node_body_with_head.hide_head_primitives = false;
    let out_with_orig_head = render_scene3d_scene_graph(&[node_body_with_head], &params, 192, 192);

    let mut node_body_no_head = Scene3dCompositeNode::new(&figure);
    node_body_no_head.hide_head_primitives = true;
    let out_without_orig_head = render_scene3d_scene_graph(&[node_body_no_head], &params, 192, 192);
    assert!(
        out_without_orig_head.gbuffer.hit_pixel_count()
            < out_with_orig_head.gbuffer.hit_pixel_count(),
        "hiding parent head primitives must remove original head pixels"
    );

    // 组装完整 3 节点场景图：全身人偶（隐藏原头） + 3D 人头挂到 Head + 饰品挂到 Nose
    let mut n0 = Scene3dCompositeNode::new(&figure);
    n0.hide_head_primitives = true;

    let mut n1 = Scene3dCompositeNode::new(&head);
    n1.parent_index = Some(0);
    n1.attach_anchor = Scene3dAttachAnchor::Head;
    n1.transform = Scene3dNodeTransform {
        translation: [0.0, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        scale: [0.42, 0.42, 0.42],
    };

    let mut n2 = Scene3dCompositeNode::new(&prop);
    n2.parent_index = Some(1);
    n2.attach_anchor = Scene3dAttachAnchor::Nose;
    n2.transform = Scene3dNodeTransform {
        translation: [0.0, 0.0, 0.05],
        rotation_deg: [0.0, 0.0, 0.0],
        scale: [0.18, 0.18, 0.18],
    };

    let nodes = [n0, n1, n2];
    let full_graph = render_scene3d_scene_graph(&nodes, &params, 192, 192);
    assert!(
        full_graph.gbuffer.hit_pixel_count() > out_without_orig_head.gbuffer.hit_pixel_count(),
        "attaching 3D head and nose accessory should add rendered geometry"
    );

    // 验证交互快速路径与完整多节点渲染逐像素 100% 一致
    let mut inter_buf = vec![0u32; 192 * 192];
    let mut depth_scratch = Vec::new();
    let inter_bbox = render_scene3d_scene_graph_interactive_into(
        &nodes,
        &params,
        192,
        192,
        None,
        &mut inter_buf,
        &mut depth_scratch,
    );
    assert_eq!(inter_bbox, full_graph.bbox);
    assert_eq!(
        inter_buf, full_graph.canvas_argb,
        "multi-node interactive render must match full render pixel-for-pixel"
    );

    // 验证头颈 Direction 旋转联动挂点矩阵（Nose 挂点随头转向偏移）
    let m_nose_0 = resolve_attach_anchor_matrix(&head, &Scene3dAttachAnchor::Nose, &params);
    let mut turned_params = params.clone();
    turned_params.facial_features.direction.angle_deg = 40.0;
    let m_nose_turned =
        resolve_attach_anchor_matrix(&head, &Scene3dAttachAnchor::Nose, &turned_params);
    let p0 = m_nose_0.transform_point3(Vec3::ZERO);
    let p1 = m_nose_turned.transform_point3(Vec3::ZERO);
    assert!(
        (p1 - p0).length() > 0.15,
        "Nose anchor must follow head Direction rotation: {p0:?} -> {p1:?}"
    );
}

// ============================================================================
// 测试 6：G-Buffer 驱动的 LT 转换（线稿、矢量折线与三类半调网点）
// ============================================================================

#[test]
fn gbuffer_lt_extraction_produces_valid_lines_vector_polylines_and_tones() {
    let glb = build_procedural_head_glb(false, "HeadLt");
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

    let mut params = Scene3dRenderParams::default();
    params.shading_mode = Scene3dShadingMode::Cel;
    params.light_azimuth_deg = 62.0;
    params.light_elevation_deg = 22.0;
    params.ambient_strength = 0.25;
    params.show_outline = true;
    params.outline_width = 1.6;

    let frame = render_scene3d_frame(&asset, None, 0, 0, &params, 220, 220);

    // 验证 G-Buffer 已记录有效单位法线
    let center = frame.gbuffer.get(110, 110).expect("center must hit");
    assert_eq!(center.hit, 1);
    let n_len = Vec3::from_array(center.normal).length();
    assert!(
        (n_len - 1.0).abs() < 0.05,
        "G-Buffer normal should be unit length, got {n_len}"
    );

    let lt_circle = extract_scene3d_lt_layers(&frame.gbuffer, &params, &Scene3dLtParams::default());
    assert_eq!(lt_circle.line_argb_pixels.len(), 220 * 220);
    assert_eq!(lt_circle.tone_argb_pixels.len(), 220 * 220);

    let line_px_count = lt_circle
        .line_argb_pixels
        .iter()
        .filter(|&&c| (c >> 24) > 0)
        .count();
    let tone_px_count = lt_circle
        .tone_argb_pixels
        .iter()
        .filter(|&&c| (c >> 24) > 0)
        .count();
    assert!(
        line_px_count > 180,
        "LT line layer should have substantial line pixels, got {line_px_count}"
    );
    assert!(
        tone_px_count > 120,
        "LT tone layer should have halftone dots in shadow area, got {tone_px_count}"
    );
    assert!(
        !lt_circle.vector_polylines.is_empty(),
        "LT must extract non-empty vector_polylines"
    );
    for poly in &lt_circle.vector_polylines {
        assert!(poly.len() >= 2);
        for &[x, y] in poly {
            assert!(
                x >= 0.0 && x <= 220.0 && y >= 0.0 && y <= 220.0,
                "vector polyline point out of canvas bounds: ({x}, {y})"
            );
        }
    }

    // 验证 Line 与 Cross 网点样式也能生成有效且不同的网点像素
    let mut p_line = Scene3dLtParams::default();
    p_line.tone_dot_style = Scene3dToneDotStyle::Line;
    let lt_line = extract_scene3d_lt_layers(&frame.gbuffer, &params, &p_line);
    let mut p_cross = Scene3dLtParams::default();
    p_cross.tone_dot_style = Scene3dToneDotStyle::Cross;
    let lt_cross = extract_scene3d_lt_layers(&frame.gbuffer, &params, &p_cross);

    assert_ne!(lt_circle.tone_argb_pixels, lt_line.tone_argb_pixels);
    assert_ne!(lt_line.tone_argb_pixels, lt_cross.tone_argb_pixels);
}

// ============================================================================
// 测试 7：新增着色/光照/自阴影/透视/五官组合下，交互快速路径与完整渲染逐像素 100% 一致
// ============================================================================

#[test]
fn interactive_fast_render_matches_full_render_across_all_v2_features() {
    let glb = build_procedural_head_glb(true, "HeadParity");
    let asset = Scene3dAsset::from_glb_bytes(&glb, None).unwrap();

    let cw = 180u32;
    let ch = 180u32;
    let tex_w = 64u32;
    let tex_h = 64u32;
    let paint = vec![0x9930_AAEEu32; (tex_w * tex_h) as usize];

    let mut inter_buf = vec![0u32; (cw * ch) as usize];
    let mut depth_scratch = Vec::new();
    let mut prev_bbox = None;

    for (idx, mode) in [
        Scene3dShadingMode::Gouraud,
        Scene3dShadingMode::Phong,
        Scene3dShadingMode::Realistic,
        Scene3dShadingMode::Cel,
    ]
    .into_iter()
    .enumerate()
    {
        let mut params = Scene3dRenderParams::default();
        params.shading_mode = mode;
        params.camera = Scene3dCamera {
            yaw_deg: -25.0 + idx as f32 * 22.0,
            pitch_deg: -8.0 + idx as f32 * 6.0,
            manga_perspective: if idx % 2 == 0 { 0.55 } else { 0.0 },
            ..Default::default()
        };
        params.face_mixer.chibi = 0.45;
        params.facial_features.eyes.left.pos_y = 0.5;
        params.facial_features.direction.angle_deg = 15.0;
        params.fill_light_enabled = true;
        params.cast_shadows = true;
        params.material.roughness = 0.32;
        params.material.metallic = if mode == Scene3dShadingMode::Realistic {
            0.65
        } else {
            0.0
        };
        params.material.opacity = if idx == 2 { 0.72 } else { 1.0 };
        params.material.glow_color = [0.25, 0.55, 0.9];
        params.material.glow_strength = if idx == 1 { 0.25 } else { 0.0 };
        params.guide_mode = if idx == 3 {
            Scene3dGuideMode::Both
        } else {
            Scene3dGuideMode::Off
        };

        let full = render_scene3d_frame(&asset, Some(&paint), tex_w, tex_h, &params, cw, ch);
        let bbox = render_scene3d_frame_interactive_into(
            &asset,
            Some(&paint),
            tex_w,
            tex_h,
            &params,
            cw,
            ch,
            prev_bbox,
            &mut inter_buf,
            &mut depth_scratch,
        );
        prev_bbox = Some(bbox);

        assert_eq!(bbox, full.bbox, "bbox mismatch in mode={mode:?}");
        assert_eq!(
            inter_buf, full.canvas_argb,
            "interactive vs full pixel mismatch in V2 mode={mode:?}"
        );
    }
}
