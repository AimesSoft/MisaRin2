use std::f32::consts::PI;

use super::tests::{fixture_asset, plugin_repo_root};
use super::*;

#[test]
fn anatomical_bone_quat_and_euler_roundtrip_all_19_bones() {
    assert_eq!(ANIME_POSE_BONE_NAMES.len(), 19);
    assert_eq!(ANIME_BONE_DOF_SPECS.len(), 19);
    for (idx, spec) in ANIME_BONE_DOF_SPECS.iter().enumerate() {
        assert_eq!(spec.index, idx);
        assert_eq!(spec.name, ANIME_POSE_BONE_NAMES[idx]);
    }

    // 1. 验证所有内置姿势中各关节四元数 <-> 欧拉角严格互逆
    for builtin in BUILTIN_ANIME_POSES {
        let cp = AnimeCustomPose::from_builtin(builtin.id);
        for &(name, angles) in builtin.rotations {
            assert_eq!(cp.get_bone(name), angles, "{} {name}", builtin.id);
        }
        for (idx, &bname) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
            let degs = cp.bone_eulers[idx];
            let q = anatomical_bone_quat(bname, degs);
            let recovered = quat_to_anatomical_bone_degs(bname, q);
            let q_rec = anatomical_bone_quat(bname, recovered);
            let chord_err = (q - q_rec).length().min((q + q_rec).length());
            assert!(
                chord_err < 1e-4,
                "pose={} bone={} degs={:?} recovered={:?} chord_err={}",
                builtin.id,
                bname,
                degs,
                recovered,
                chord_err
            );
        }
    }

    // 2. 重点测试超过 ±90° 外展角（Cardan 第二分支）的左右大臂、1-DOF 膝关节、2-DOF 肘关节与全 3 轴骨盆
    let edge_cases: &[(&str, [f32; 3])] = &[
        ("hips", [-62.0, -148.0, 44.0]),
        ("hips", [54.0, 165.0, -38.0]),
        ("upperArmL", [-25.0, 35.0, 142.0]),
        ("upperArmR", [-25.0, -35.0, -142.0]),
        ("lowerArmL", [-128.0, 64.0, 0.0]),
        ("lowerArmR", [-95.0, -72.0, 0.0]),
        ("lowerLegL", [132.0, 0.0, 0.0]),
        ("lowerLegR", [78.0, 0.0, 0.0]),
        ("head", [-32.0, 58.0, -24.0]),
    ];
    for &(bname, degs) in edge_cases {
        let q = anatomical_bone_quat(bname, degs);
        let rec = quat_to_anatomical_bone_degs(bname, q);
        let q2 = anatomical_bone_quat(bname, rec);
        let chord_err = (q - q2).length().min((q + q2).length());
        assert!(
            chord_err < 1e-4,
            "edge roundtrip failed on {}: {:?} -> {:?} (chord_err={})",
            bname,
            degs,
            rec,
            chord_err
        );
    }
}

#[test]
fn custom_pose_matches_builtin_render_and_studio_overlay_is_isolated() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let cp = AnimeCustomPose::from_builtin("t_pose");
    let mut p_builtin = AnimePoseRenderParams::default();
    p_builtin.pose_id = "t_pose".to_string();
    p_builtin.left_hand = cp.left_hand;
    p_builtin.right_hand = cp.right_hand;

    let mut p_custom = p_builtin.clone();
    p_custom.pose_id = "stand_natural".to_string();
    p_custom.custom_pose = Some(cp.clone());

    let img_builtin = render_anime_pose_rgba(&asset, &p_builtin, 128, 160);
    let img_custom = render_anime_pose_rgba(&asset, &p_custom, 128, 160);
    assert_eq!(img_builtin, img_custom);

    // Studio 叠影：宽画幅参考图在竖视口中上下留白不污染人偶，中间区域按 opacity 叠加
    let ref_img = vec![255u8; 32 * 8 * 4]; // 4:1 纯白不透明条
    let gizmo = crate::anime_pose_ik::build_pose_gizmo_overlay(
        &asset,
        &p_custom,
        &cp,
        Some(6),
        None,
        128,
        160,
    );
    let studio = render_anime_pose_studio_rgba(
        &asset,
        &p_custom,
        128,
        160,
        Some((&ref_img, 32, 8, 0.5)),
        Some(&gizmo),
    );
    assert_eq!(studio.len(), img_custom.len());
    // 顶部留白第 2 行未被叠影覆盖
    assert_eq!(&studio[0..16], &img_custom[0..16]);
    assert_ne!(studio, img_custom);
}

#[test]
fn pose_scene3d_body_asset_updates_mesh_bones_and_head_info() {
    let pose_assets = plugin_repo_root().join("plugins/anime-pose-3d/assets");
    let glb_path = pose_assets.join("anime_female_6head.glb");
    if !glb_path.is_file() {
        return;
    }
    let meta_path = pose_assets.join("anime_female_6head_meta.json");
    let glb = std::fs::read(&glb_path).unwrap();
    let meta = std::fs::read(&meta_path).unwrap();
    let pose_asset = AnimePoseAsset::from_glb_bytes(&glb, Some(&meta)).unwrap();
    let base_scene = crate::scene3d::Scene3dAsset::from_glb_bytes(&glb, Some(&meta)).unwrap();

    let mut turned = AnimeCustomPose::default();
    turned.set_bone("hips", [0.0, -132.0, 0.0]);
    turned.set_bone("spine", [0.0, 22.0, 0.0]);
    turned.set_bone("chest", [0.0, 30.0, 0.0]);
    turned.set_bone("neck", [0.0, 24.0, 0.0]);
    turned.set_bone("head", [0.0, 38.0, 0.0]);
    let posed_scene =
        pose_asset.pose_scene3d_body_asset(&base_scene, &turned, &AnimeBodyShapeParams::default());

    assert_eq!(posed_scene.normalize_center, base_scene.normalize_center);
    assert_eq!(posed_scene.normalize_scale, base_scene.normalize_scale);
    assert!(posed_scene.bone_transform("head").is_some());
    assert!(posed_scene.bone_transform("neck").is_some());
    assert!(posed_scene.bone_transform("necksocket").is_some());
    // 骨盆背转 -132°，躯干与头颈转向镜头，最终头部距正前方约 -18°。
    let hips_posed = posed_scene.bone_transform("hips").unwrap();
    let hips_base = base_scene.bone_transform("hips").unwrap();
    let hips_fwd_posed = hips_posed.transform_vector3(Vec3::Z).normalize();
    let hips_fwd_base = hips_base.transform_vector3(Vec3::Z).normalize();
    assert!(
        hips_fwd_posed.dot(hips_fwd_base) < -0.3,
        "hips forward did not turn away: {:?} vs {:?}",
        hips_fwd_posed,
        hips_fwd_base
    );
    assert!(
        posed_scene.head_info.forward.x.abs() > 0.25
            && posed_scene
                .head_info
                .forward
                .dot(base_scene.head_info.forward)
                < 0.97,
        "head forward did not rotate: {:?} vs {:?}",
        posed_scene.head_info.forward,
        base_scene.head_info.forward
    );
}
fn build_box_primitive(center: Vec3, half_ext: Vec3, is_head: bool) -> AnimePrimitive {
    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::Z, Vec3::X, Vec3::Y),   // +Z front
        (-Vec3::Z, -Vec3::X, Vec3::Y), // -Z back
        (Vec3::X, -Vec3::Z, Vec3::Y),  // +X right
        (-Vec3::X, Vec3::Z, Vec3::Y),  // -X left
        (Vec3::Y, Vec3::X, -Vec3::Z),  // +Y top
        (-Vec3::Y, Vec3::X, Vec3::Z),  // -Y bottom
    ];
    let mut positions = Vec::with_capacity(24);
    let mut normals = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut smooth_normals = Vec::with_capacity(24);
    let mut outline_masks = Vec::with_capacity(24);
    let mut joints = Vec::with_capacity(24);
    let mut weights = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);

    for (n, u, v) in faces {
        let base = positions.len() as u32;
        let f_center = center + n * half_ext;
        let du = u * half_ext;
        let dv = v * half_ext;
        let corners = [
            f_center - du - dv,
            f_center + du - dv,
            f_center + du + dv,
            f_center - du + dv,
        ];
        let fuvs = [
            Vec2::new(0.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 0.0),
        ];
        for (c, uv) in corners.into_iter().zip(fuvs) {
            positions.push(c);
            normals.push(n);
            uvs.push(uv);
            smooth_normals.push((c - center).normalize_or_zero());
            outline_masks.push(1.0);
            joints.push([0, 0, 0, 0]);
            weights.push([1.0, 0.0, 0.0, 0.0]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    AnimePrimitive {
        is_head,
        texture_index: None,
        positions,
        normals,
        uvs,
        smooth_normals,
        outline_masks,
        joints,
        weights,
        indices,
        morphs: HashMap::new(),
        body_surface: BodySurface::default(),
    }
}

fn build_sphere_primitive(center: Vec3, radius: f32, stacks: u32, slices: u32) -> AnimePrimitive {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut smooth_normals = Vec::new();
    let mut outline_masks = Vec::new();
    let mut joints = Vec::new();
    let mut weights = Vec::new();
    let mut indices = Vec::new();

    for i in 0..=stacks {
        let v = i as f32 / stacks as f32;
        let phi = v * PI;
        let sp = phi.sin();
        let cp = phi.cos();
        for j in 0..=slices {
            let u = j as f32 / slices as f32;
            let theta = u * 2.0 * PI;
            let n = Vec3::new(sp * theta.sin(), cp, sp * theta.cos()).normalize();
            positions.push(center + n * radius);
            normals.push(n);
            uvs.push(Vec2::new(u, v));
            smooth_normals.push(n);
            outline_masks.push(1.0);
            joints.push([0, 0, 0, 0]);
            weights.push([1.0, 0.0, 0.0, 0.0]);
        }
    }
    let stride = slices + 1;
    for i in 0..stacks {
        for j in 0..slices {
            let a = i * stride + j;
            let b = (i + 1) * stride + j;
            let c = (i + 1) * stride + (j + 1);
            let d = i * stride + (j + 1);
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    AnimePrimitive {
        is_head: false,
        texture_index: None,
        positions,
        normals,
        uvs,
        smooth_normals,
        outline_masks,
        joints,
        weights,
        indices,
        morphs: HashMap::new(),
        body_surface: BodySurface::default(),
    }
}

fn build_procedural_pose_asset(with_occluder: bool) -> AnimePoseAsset {
    let mut primitives = vec![build_box_primitive(
        Vec3::new(0.0, 0.86, 0.0),
        Vec3::new(0.45, 0.45, 0.08),
        false,
    )];
    if with_occluder {
        // 位于受光板右前上方，在 Studio(az=25°, el=25°) 光照下会在受光板中左下方投射清晰自阴影
        primitives.push(build_box_primitive(
            Vec3::new(0.14, 1.00, 0.36),
            Vec3::new(0.12, 0.12, 0.12),
            false,
        ));
        // 左侧光滑球体用于验证曲面二分与 LineArt 2/3 阶明暗
        primitives.push(build_sphere_primitive(
            Vec3::new(-0.34, 0.86, 0.24),
            0.18,
            16,
            24,
        ));
    }
    AnimePoseAsset {
        primitives,
        textures: Vec::new(),
        nodes: Vec::new(),
        node_order: Vec::new(),
        skin_joints: Vec::new(),
        inverse_bind_matrices: Vec::new(),
        head_node_index: None,
        hips_node_index: None,
        chest_node_index: None,
        chest_rest_world_quat: Quat::IDENTITY,
        upper_arm_l_node_index: None,
        upper_arm_r_node_index: None,
        lower_arm_l_node_index: None,
        lower_arm_r_node_index: None,
        use_grid_6x7: false,
        discovered_body_morphs: Vec::new(),
        foot_sole_samples: Vec::new(),
        meta: AnimeModelMeta::default(),
        face_sdf: vec![0.5; 4],
        face_sdf_size: 2,
    }
}

#[test]
fn stylized_params_serde_backward_compat_and_defaults() {
    let legacy_json = r#"{"pose_id":"stand_natural","render_mode":"Cel"}"#;
    let params: AnimePoseRenderParams =
        serde_json::from_str(legacy_json).expect("legacy json deserializes");
    assert_eq!(
        params.stylized_params(),
        crate::stylized_shading::StylizedShadingParams::default()
    );
    assert!((params.notan_threshold - 0.35).abs() < 1e-6);
    assert!((params.line_width - 1.5).abs() < 1e-6);
    assert!((params.line_threshold_deg - 12.0).abs() < 1e-6);
    assert!(!params.line_shade);
    assert_eq!(params.toon_steps, 2);

    let notan_json = r#"{"render_mode":"Notan","notan_threshold":0.5}"#;
    let np: AnimePoseRenderParams = serde_json::from_str(notan_json).expect("notan json");
    assert_eq!(np.render_mode, AnimeRenderMode::Notan);
    assert!((np.notan_threshold - 0.5).abs() < 1e-6);

    let line_json =
        r#"{"render_mode":"LineArt","line_width":2.0,"line_shade":true,"toon_steps":3}"#;
    let lp: AnimePoseRenderParams = serde_json::from_str(line_json).expect("lineart json");
    assert_eq!(lp.render_mode, AnimeRenderMode::LineArt);
    assert!(lp.line_shade);
    assert_eq!(lp.toon_steps, 3);
}

#[test]
fn notan_renders_two_tone_with_real_self_shadow_and_ssaa() {
    let receiver_only = build_procedural_pose_asset(false);
    let with_occluder = build_procedural_pose_asset(true);

    let mut params = AnimePoseRenderParams::default();
    params.render_mode = AnimeRenderMode::Notan;
    params.lighting_preset = AnimeLightingPreset::Studio;
    params.light_azimuth_deg = 25.0;
    params.light_elevation_deg = 25.0;
    params.yaw_deg = 0.0;
    params.pitch_deg = 0.0;
    params.base_distance = 2.4;
    params.target_y = 0.86;
    params.anime_correct_enabled = false;
    params.transparent_bg = true;
    params.notan_threshold = 0.35;

    let (w, h) = (160u32, 160u32);
    let img_no_occ = render_anime_pose_rgba(&receiver_only, &params, w, h);
    let img_occ = render_anime_pose_rgba(&with_occluder, &params, w, h);
    assert_eq!(img_occ.len(), (w * h * 4) as usize);

    // 透明底角落应完全透明
    assert_eq!(img_occ[3], 0);

    let light_u8 = [0xecu8, 0xe7, 0xde];
    let shadow_u8 = [0x6fu8, 0x69, 0x64];
    let color_dist = |px: &[u8], target: [u8; 3]| -> i32 {
        (px[0] as i32 - target[0] as i32).abs()
            + (px[1] as i32 - target[1] as i32).abs()
            + (px[2] as i32 - target[2] as i32).abs()
    };

    // 无遮挡器时，正面大板内部完全受光（#ece7de）
    let mut lit_no_occ = 0usize;
    let mut shadow_no_occ = 0usize;
    for px in img_no_occ.chunks_exact(4) {
        if px[3] == 255 {
            if color_dist(px, light_u8) <= 3 {
                lit_no_occ += 1;
            } else if color_dist(px, shadow_u8) <= 3 {
                shadow_no_occ += 1;
            }
        }
    }
    assert!(
        lit_no_occ > 1500,
        "receiver plate should be mostly lit: {lit_no_occ}"
    );
    assert_eq!(shadow_no_occ, 0, "receiver plate alone has no self-shadow");

    // 加入前方遮挡块后，既有亮面也有真实投影暗面，并且有 2× SSAA 半透明抗锯齿边缘
    let mut lit_occ = 0usize;
    let mut shadow_occ = 0usize;
    let mut partial_alpha = 0usize;
    for px in img_occ.chunks_exact(4) {
        if px[3] == 255 {
            if color_dist(px, light_u8) <= 3 {
                lit_occ += 1;
            } else if color_dist(px, shadow_u8) <= 3 {
                shadow_occ += 1;
            }
        } else if px[3] > 0 && px[3] < 255 {
            partial_alpha += 1;
        }
    }
    assert!(lit_occ > 800, "expected Notan lit pixels, got {lit_occ}");
    assert!(
        shadow_occ > 200,
        "expected Notan real cast/form shadow pixels, got {shadow_occ}"
    );
    assert!(
        partial_alpha > 10,
        "expected 2x SSAA partial alpha edge pixels, got {partial_alpha}"
    );

    // 不透明底保留工作室背景（角落不透明且不是纯白纸色）
    let mut params_opaque = params.clone();
    params_opaque.transparent_bg = false;
    let img_opaque = render_anime_pose_rgba(&with_occluder, &params_opaque, w, h);
    assert_eq!(img_opaque[3], 255);
    assert!(
        img_opaque[0] < 80,
        "expected dark studio backdrop in opaque Notan"
    );
}

#[test]
fn studio_relighting_matches_clean_render_after_camera_asset_and_overlay_changes() {
    use std::sync::Arc;

    let mut studio = AnimePoseStudioRenderer::default();
    let asset = Arc::new(build_procedural_pose_asset(true));
    let mut p = AnimePoseRenderParams {
        render_mode: AnimeRenderMode::LineArt,
        lighting_preset: AnimeLightingPreset::Studio,
        base_distance: 2.4,
        target_y: 0.86,
        line_width: 3.75,
        line_shade: true,
        toon_steps: 3,
        transparent_bg: true,
        ..Default::default()
    };
    // 非整块尺寸，右边和下边都有不足一个块的尾部。
    let (w, h) = (187, 163);
    let mut previous = Vec::new();
    for angle in [-45.0, -10.0, 25.0, 53.0] {
        p.light_azimuth_deg = angle;
        let frame = studio.render(&asset, &p, w, h, None, None);
        assert!(
            frame != previous,
            "light direction should affect the preview"
        );
        assert!(frame == render_anime_pose_rgba(&asset, &p, w, h));
        previous = frame;
    }
    let reference = [255, 40, 20, 255];
    let overlay = Some((reference.as_slice(), 1, 1, 0.6));
    let over = studio.render(&asset, &p, w, h, overlay, None);
    assert!(over != previous);
    assert!(over == render_anime_pose_studio_rgba(&asset, &p, w, h, overlay, None));
    assert!(previous == studio.render(&asset, &p, w, h, None, None));

    p.fov_deg += 14.0;
    p.light_azimuth_deg += 18.0;
    let moved = studio.render(&asset, &p, w, h, None, None);
    assert!(moved != previous);
    assert!(moved == render_anime_pose_rgba(&asset, &p, w, h));

    let other = Arc::new(build_procedural_pose_asset(false));
    let replaced = studio.render(&other, &p, w, h, None, None);
    assert!(replaced != moved);
    assert!(replaced == render_anime_pose_rgba(&other, &p, w, h));
    p.line_shade = false;
    let ink = studio.render(&asset, &p, w, h, None, None);
    p.light_elevation_deg += 20.0;
    assert!(ink == studio.render(&asset, &p, w, h, None, None));
    p.zoom *= 1.3;
    assert!(
        studio.render(&asset, &p, h, w, None, None) == render_anime_pose_rgba(&asset, &p, h, w)
    );
    p.render_mode = AnimeRenderMode::Cel;
    let _ = studio.render(&asset, &p, w, h, None, None);
    assert!(!studio.has_preview());
}

#[test]
fn lineart_renders_paper_transparent_ink_and_toon_shade_modes() {
    let asset = build_procedural_pose_asset(true);

    let mut params = AnimePoseRenderParams::default();
    params.render_mode = AnimeRenderMode::LineArt;
    params.lighting_preset = AnimeLightingPreset::Studio;
    params.light_azimuth_deg = 25.0;
    params.light_elevation_deg = 25.0;
    params.yaw_deg = 0.0;
    params.pitch_deg = 0.0;
    params.base_distance = 2.4;
    params.target_y = 0.86;
    params.anime_correct_enabled = false;
    params.line_width = 1.6;
    params.line_threshold_deg = 12.0;

    let (w, h) = (160u32, 160u32);

    // 1. 不透明暖纸底 + 纯墨线
    params.transparent_bg = false;
    params.line_shade = false;
    let paper_img = render_anime_pose_rgba(&asset, &params, w, h);
    assert_eq!(paper_img.len(), (w * h * 4) as usize);
    // 角落为暖纸色 #f4f1ea (244, 241, 234)
    assert!((paper_img[0] as i32 - 0xf4).abs() <= 1);
    assert!((paper_img[1] as i32 - 0xf1).abs() <= 1);
    assert!((paper_img[2] as i32 - 0xea).abs() <= 1);
    assert_eq!(paper_img[3], 255);
    let dark_ink_px = paper_img
        .chunks_exact(4)
        .filter(|px| px[0] < 90 && px[1] < 90 && px[2] < 90)
        .count();
    assert!(
        dark_ink_px > 200,
        "expected crisp ink contours on warm paper, got {dark_ink_px}"
    );

    // 2. 透明底纯墨线（#1d1b1a + 透明底）
    params.transparent_bg = true;
    params.line_shade = false;
    let trans_img = render_anime_pose_rgba(&asset, &params, w, h);
    assert_eq!(trans_img[3], 0, "corner must be transparent");
    let mut ink_rgb_ok = 0usize;
    let mut transparent_interior = 0usize;
    for px in trans_img.chunks_exact(4) {
        if px[3] == 0 {
            transparent_interior += 1;
        } else if px[3] > 160 {
            assert!(
                (px[0] as i32 - 0x1d).abs() <= 2
                    && (px[1] as i32 - 0x1b).abs() <= 2
                    && (px[2] as i32 - 0x1a).abs() <= 2,
                "transparent pure-ink pixel must be #1d1b1a, got {:?}",
                px
            );
            ink_rgb_ok += 1;
        }
    }
    assert!(
        ink_rgb_ok > 180,
        "expected strong pure-ink contour pixels, got {ink_rgb_ok}"
    );
    assert!(
        transparent_interior > (w * h) as usize / 2,
        "background and flat interiors must remain transparent"
    );

    // 3. line_shade = true（2 阶与 3 阶明暗着色）
    params.transparent_bg = true;
    params.line_shade = true;
    params.toon_steps = 2;
    let shade2_img = render_anime_pose_rgba(&asset, &params, w, h);
    params.toon_steps = 3;
    let shade3_img = render_anime_pose_rgba(&asset, &params, w, h);

    let opaque_px_2 = shade2_img.chunks_exact(4).filter(|px| px[3] == 255).count();
    assert!(
        opaque_px_2 > 2000,
        "line_shade=true should fill shaded object interior, got {opaque_px_2}"
    );
    // 3 阶与 2 阶在球体曲面过渡带应有明显明暗差异
    let diff_2_3 = shade2_img
        .chunks_exact(4)
        .zip(shade3_img.chunks_exact(4))
        .filter(|(a, b)| {
            (a[0] as i32 - b[0] as i32).abs()
                + (a[1] as i32 - b[1] as i32).abs()
                + (a[2] as i32 - b[2] as i32).abs()
                > 20
        })
        .count();
    assert!(
        diff_2_3 > 30,
        "expected 2-step vs 3-step toon shade difference on curved surface, got {diff_2_3}"
    );

    // 4. 原有 Cel / Sketch / Sculpt 模式零回归
    let mut p_cel = params.clone();
    p_cel.render_mode = AnimeRenderMode::Cel;
    p_cel.transparent_bg = false;
    let mut p_sketch = p_cel.clone();
    p_sketch.render_mode = AnimeRenderMode::Sketch;
    let mut p_sculpt = p_cel.clone();
    p_sculpt.render_mode = AnimeRenderMode::Sculpt;

    let img_cel = render_anime_pose_rgba(&asset, &p_cel, 96, 96);
    let img_sketch = render_anime_pose_rgba(&asset, &p_sketch, 96, 96);
    let img_sculpt = render_anime_pose_rgba(&asset, &p_sculpt, 96, 96);
    assert_ne!(img_cel, img_sketch);
    assert_ne!(img_cel, img_sculpt);
    assert_ne!(img_sketch, img_sculpt);
}

#[test]
fn real_asset_notan_lineart_and_studio_overlays_work() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let cp = AnimeCustomPose::from_builtin("stand_natural");
    let mut params = AnimePoseRenderParams::default();
    params.custom_pose = Some(cp.clone());
    params.left_hand = cp.left_hand;
    params.right_hand = cp.right_hand;

    let (w, h) = (128u32, 160u32);
    let gizmo =
        crate::anime_pose_ik::build_pose_gizmo_overlay(&asset, &params, &cp, Some(6), None, w, h);
    let ref_img = vec![255u8; 32 * 8 * 4];

    // Notan + Studio overlay
    params.render_mode = AnimeRenderMode::Notan;
    params.transparent_bg = false;
    let notan_clean = render_anime_pose_rgba(&asset, &params, w, h);
    let notan_studio = render_anime_pose_studio_rgba(
        &asset,
        &params,
        w,
        h,
        Some((&ref_img, 32, 8, 0.45)),
        Some(&gizmo),
    );
    assert_eq!(notan_clean.len(), (w * h * 4) as usize);
    assert_ne!(notan_clean, notan_studio);

    // LineArt + Studio overlay
    params.render_mode = AnimeRenderMode::LineArt;
    params.transparent_bg = false;
    params.line_shade = true;
    let line_clean = render_anime_pose_rgba(&asset, &params, w, h);
    let line_studio = render_anime_pose_studio_rgba(
        &asset,
        &params,
        w,
        h,
        Some((&ref_img, 32, 8, 0.45)),
        Some(&gizmo),
    );
    assert_eq!(line_clean.len(), (w * h * 4) as usize);
    assert_ne!(line_clean, line_studio);
}

#[test]
fn camera_pan_tracks_screen_delta_1_to_1_across_angles() {
    let cases = [
        (0.0_f32, 0.0_f32, 1.0_f32, 1.25_f32),
        (90.0, 0.0, 1.6, 0.8),
        (36.0, -28.0, 2.2, 1.0),
        (-135.0, 22.0, 0.85, 1.5),
    ];
    let (w, h) = (560.0_f32, 480.0_f32);
    let dx_norm = 0.18_f32;
    let dy_norm = -0.14_f32;

    for (yaw, pitch, zoom, aspect_mul) in cases {
        let vw = w * aspect_mul;
        let aspect = vw / h;
        let mut params = AnimePoseRenderParams::default();
        params.yaw_deg = yaw;
        params.pitch_deg = pitch;
        params.zoom = zoom;

        let anchor = params.camera_target();
        let (_, view0, proj0) = AnimePoseAsset::camera_matrices(&params, aspect);
        let (p0, _) = AnimePoseAsset::project_world_point(anchor, &view0, &proj0, vw, h)
            .expect("anchor should project before pan");

        let delta = AnimePoseRenderParams::pan_target_delta(
            params.yaw_deg,
            params.pitch_deg,
            params.roll_deg,
            params.zoom,
            params.base_distance,
            params.fov_deg,
            aspect,
            dx_norm,
            dy_norm,
        );
        params.target_x += delta.x;
        params.target_y += delta.y;
        params.target_z += delta.z;

        let (_, view1, proj1) = AnimePoseAsset::camera_matrices(&params, aspect);
        let (p1, _) = AnimePoseAsset::project_world_point(anchor, &view1, &proj1, vw, h)
            .expect("anchor should project after pan");

        let expected_dx = dx_norm * vw;
        let expected_dy = dy_norm * h;
        assert!(
            ((p1.x - p0.x) - expected_dx).abs() < 0.25,
            "yaw={yaw} pitch={pitch}: dx got {}, expected {expected_dx}",
            p1.x - p0.x
        );
        assert!(
            ((p1.y - p0.y) - expected_dy).abs() < 0.25,
            "yaw={yaw} pitch={pitch}: dy got {}, expected {expected_dy}",
            p1.y - p0.y
        );
    }
}

#[test]
fn camera_roll_rotates_image_clockwise_and_keeps_pan_1_to_1() {
    let (w, h) = (480.0_f32, 480.0_f32);
    let aspect = w / h;
    let mut params = AnimePoseRenderParams::default();
    params.yaw_deg = 0.0;
    params.pitch_deg = 0.0;
    params.roll_deg = 90.0;

    // 1. 正向 roll_deg = +90° 应将目标点正上方的点旋转到屏幕右侧（顺时针 90°）
    let anchor = params.camera_target();
    let above = anchor + Vec3::new(0.0, 0.4, 0.0);
    let (_, view, proj) = AnimePoseAsset::camera_matrices(&params, aspect);
    let (p_anchor, _) = AnimePoseAsset::project_world_point(anchor, &view, &proj, w, h)
        .expect("anchor should project");
    let (p_above, _) = AnimePoseAsset::project_world_point(above, &view, &proj, w, h)
        .expect("above should project");
    assert!(
        p_above.x > p_anchor.x + 20.0 && (p_above.y - p_anchor.y).abs() < 0.5,
        "roll=+90° 时头顶应旋至右侧，实际 anchor={p_anchor:?}, above={p_above:?}"
    );

    // 2. 在已旋转视角（含非零 yaw/pitch/roll）下执行平移，仍应保持 1:1 跟手
    params.yaw_deg = 32.0;
    params.pitch_deg = -18.0;
    params.roll_deg = -47.5;
    let (dx_norm, dy_norm) = (0.16_f32, 0.11_f32);
    let (_, view0, proj0) = AnimePoseAsset::camera_matrices(&params, aspect);
    let (p0, _) = AnimePoseAsset::project_world_point(anchor, &view0, &proj0, w, h).unwrap();
    let delta = AnimePoseRenderParams::pan_target_delta(
        params.yaw_deg,
        params.pitch_deg,
        params.roll_deg,
        params.zoom,
        params.base_distance,
        params.fov_deg,
        aspect,
        dx_norm,
        dy_norm,
    );
    params.target_x += delta.x;
    params.target_y += delta.y;
    params.target_z += delta.z;
    let (_, view1, proj1) = AnimePoseAsset::camera_matrices(&params, aspect);
    let (p1, _) = AnimePoseAsset::project_world_point(anchor, &view1, &proj1, w, h).unwrap();
    assert!(((p1.x - p0.x) - dx_norm * w).abs() < 0.25);
    assert!(((p1.y - p0.y) - dy_norm * h).abs() < 0.25);
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn wgpu_preview_pose_matches_export_and_preserves_overlays() {
    let Some(asset) = fixture_asset() else { return };
    if crate::gpu_viewport::device(4).is_none() {
        return;
    }
    use crate::gpu_viewport::DRAW_COUNT;
    for mode in [
        AnimeRenderMode::Cel,
        AnimeRenderMode::Sketch,
        AnimeRenderMode::Sculpt,
        AnimeRenderMode::Notan,
    ] {
        let params = AnimePoseRenderParams {
            render_mode: mode,
            show_body_guides: true,
            show_face_guides: true,
            transparent_bg: true,
            yaw_deg: 22.,
            pitch_deg: 11.,
            ..Default::default()
        };
        let before = DRAW_COUNT.get();
        let cpu = render_anime_pose_rgba(&asset, &params, 413, 511);
        assert_eq!(
            before,
            DRAW_COUNT.get(),
            "export must not dispatch preview passes"
        );
        let gpu = render_anime_pose_studio_rgba(&asset, &params, 413, 511, None, None);
        assert_eq!(DRAW_COUNT.get(), before + 1);
        let hits = cpu.chunks_exact(4).filter(|p| p[3] > 0).count();
        let delta = cpu
            .chunks_exact(4)
            .zip(gpu.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 3))
            .count();
        eprintln!("pose {mode:?}: {delta} differing pixels over {hits} covered pixels");
        assert!(hits > 1000 && delta * 100 < hits);
    }
}
