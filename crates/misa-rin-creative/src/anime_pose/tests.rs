use glam::Mat4;
use super::*;

#[test]
fn dqs_preserves_length_under_large_bend_and_antipodal_quats() {
    let m0 = Mat4::from_translation(Vec3::new(0.1, 1.0, 0.0));
    let m1 = Mat4::from_rotation_translation(
        Quat::from_rotation_x((-120.0f32).to_radians()),
        Vec3::new(0.1, 1.0, 0.0),
    );
    let dq0 = DualQuat::from_rigid_mat4(m0);
    let mut dq1 = DualQuat::from_rigid_mat4(m1);
    // 故意翻转符号以测试 antipodal 半球对齐
    dq1.real = -dq1.real;
    dq1.dual = -dq1.dual;
    let dqs = [dq0, dq1];
    let blended = blend_dual_quats(&dqs, [0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0]);
    let (p0, n0) = blended.transform_point_and_normal(Vec3::new(0.0, 0.0, 0.05), Vec3::Z);
    let (p1, _) = blended.transform_point_and_normal(Vec3::new(0.0, 0.0, -0.05), Vec3::Z);
    // 直径必须严格保持 0.10（普通 LBS 在 120° 弯曲下会塌陷为 0.05）
    assert!((p0.distance(p1) - 0.10).abs() < 1e-4);
    assert!((n0.length() - 1.0).abs() < 1e-4);
}

#[test]
fn anatomical_joint_limits_prevent_sideways_elbow_and_knee() {
    // 肘关节禁止横向 Z 折弯与反向过伸
    let q_elbow = anatomical_joint_quat("lowerArmL", [30.0, 0.0, 72.0]);
    assert!(q_elbow.angle_between(Quat::IDENTITY) < 1e-4);

    // 膝关节禁止前折与横向扭转
    let q_knee = anatomical_joint_quat("lowerLegL", [-25.0, 40.0, 35.0]);
    assert!(q_knee.angle_between(Quat::IDENTITY) < 1e-4);

    // 所有内置姿势的肘/膝 Z 轴均为 0，且不会出现反解剖折角
    for pose in BUILTIN_ANIME_POSES {
        for &(bname, degs) in pose.rotations {
            if matches!(bname, "lowerArmL" | "lowerArmR") {
                assert!(
                    degs[0] <= 0.0 && degs[0] >= -145.0,
                    "pose {} {} flexion out of range: {}",
                    pose.id,
                    bname,
                    degs[0]
                );
                assert!(
                    degs[2].abs() < 1e-4,
                    "pose {} {} has illegal lateral bend: {}",
                    pose.id,
                    bname,
                    degs[2]
                );
            }
            if matches!(bname, "lowerLegL" | "lowerLegR") {
                assert!(
                    degs[0] >= 0.0 && degs[0] <= 145.0,
                    "pose {} {} knee flexion out of range: {}",
                    pose.id,
                    bname,
                    degs[0]
                );
                assert!(degs[1].abs() < 1e-4 && degs[2].abs() < 1e-4);
            }
        }
    }
}

#[test]
fn hand_presets_and_finger_rotations_cover_all_30_finger_bones() {
    assert_eq!(BUILTIN_ANIME_HAND_POSES.len(), 10);
    for hp in BUILTIN_ANIME_HAND_POSES {
        let mut map = HashMap::new();
        populate_hand_finger_rotations(true, hp.pose, &mut map);
        populate_hand_finger_rotations(false, hp.pose, &mut map);
        assert_eq!(
            map.len(),
            30,
            "hand preset {} must drive all 30 finger bones",
            hp.id
        );
    }
    // 验证左右手弯曲轴严格对称反向（左手 rz < 0，右手 rz > 0）
    let mut fist_map = HashMap::new();
    let fist = find_builtin_hand_pose("fist").pose;
    populate_hand_finger_rotations(true, fist, &mut fist_map);
    populate_hand_finger_rotations(false, fist, &mut fist_map);
    assert!(fist_map["index1L"][2] < -40.0);
    assert!(fist_map["index1R"][2] > 40.0);
    assert!((fist_map["index2L"][2] + fist_map["index2R"][2]).abs() < 1e-4);
}

pub(super) fn plugin_repo_root() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MISARIN_PLUGIN_REPO") {
        return std::path::PathBuf::from(p);
    }
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../misarin2_plugin")
}

#[test]
fn basic_poses_are_distinct_and_unknown_ids_use_natural_stand() {
    let stand = AnimeCustomPose::from_builtin("stand_natural");
    let a_pose = AnimeCustomPose::from_builtin("t_pose");
    assert_ne!(stand.bone_eulers, a_pose.bone_eulers);
    assert_eq!(find_builtin_pose("unknown").id, "stand_natural");
    assert_eq!(AnimeCustomPose::from_builtin("unknown"), stand);
}

#[test]
fn reference_poses_keep_ground_contact_and_limb_placement() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let evaluate = |id: &str| {
        let pose = AnimeCustomPose::from_builtin(id);
        let world = asset.evaluate_world_matrices(&pose);
        assert!(asset.lowest_foot_world_y(&world).abs() < 0.001, "{id}");
        world
    };
    let pos = |world: &[Mat4], name: &str| asset.bone_world_position(world, name).unwrap();
    let sit = evaluate("w_sit_002");
    let stand = evaluate("feet_together_003");
    let akimbo = evaluate("hands_on_hips_004");
    let hips = pos(&sit, "hips");
    assert!(hips.y < 0.12);
    let across = (pos(&akimbo, "shoulderL") - pos(&akimbo, "shoulderR")).normalize();
    for (side, sign) in [("L", 1.0), ("R", -1.0)] {
        let foot = pos(&sit, &format!("foot{side}"));
        let knee = pos(&sit, &format!("lowerLeg{side}"));
        assert!(knee.z > foot.z + 0.25 && knee.y < 0.08);
        assert!((foot.x - hips.x) * sign > 0.18);
        let hand = pos(&akimbo, &format!("hand{side}"));
        let elbow = pos(&akimbo, &format!("lowerArm{side}"));
        // 叉腰时躯干略有转动，按肩线判断双肘是否向外打开。
        assert!((elbow - hand).dot(across) * sign > 0.06);
        assert!(hand.distance(pos(&akimbo, "spine")) < 0.19);
    }
    let span = pos(&stand, "footL") - pos(&stand, "footR");
    assert!((0.05..0.07).contains(&span.x) && span.y.abs() < 0.001);
}

#[test]
fn w_sit_ankles_preserve_face_orientation_when_pointing_feet() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let sit = AnimeCustomPose::from_builtin("w_sit_002");
    // 坐姿放松脚背，避免脚跟在正视图中折回小腿。手动绷脚时也不能翻面。
    for name in ["footL", "footR"] {
        assert!(sit.get_bone(name)[0].abs() < 35.0);
    }
    let mut pointed = sit.clone();
    pointed.set_bone("footL", [60.0, -5.6, 4.0]);
    pointed.set_bone("footR", [60.0, 5.6, -4.0]);
    for pose in [sit, pointed] {
        let world = asset.evaluate_world_matrices(&pose);
        let dqs: Vec<_> = asset
            .skin_joints
            .iter()
            .zip(&asset.inverse_bind_matrices)
            .map(|(&i, &bind)| DualQuat::from_rigid_mat4(world[i] * bind))
            .collect();
        let mut checked = [0; 2];
        for prim in asset.primitives.iter().filter(|p| !p.is_head) {
            for tri in prim.indices.as_chunks::<3>().0 {
                let idx = tri.map(|i| i as usize);
                let [a, b, c] = idx.map(|i| prim.positions[i]);
                if a.y.max(b.y).max(c.y) > 0.16 {
                    continue;
                }
                let normal = (b - a).cross(c - a);
                if normal.length_squared() < 1e-20 {
                    continue;
                }
                // 对比变形后的绕序和随骨骼旋转的原面法线，排除腿部整体旋转的影响。
                let [(p, u), (q, v), (r, w)] = idx.map(|i| {
                    blend_dual_quats(&dqs, prim.joints[i], prim.weights[i])
                        .transform_point_and_normal(prim.positions[i], normal)
                });
                assert!(
                    (q - p).cross(r - p).dot(u + v + w) > 0.0,
                    "flipped at {a:?}"
                );
                checked[usize::from(a.x > 0.0)] += 1;
            }
        }
        assert!(checked.iter().all(|&n| n > 0));
    }
}

#[test]
#[ignore]
fn render_all_poses_contact_sheet() {
    let pose_assets = plugin_repo_root().join("plugins/anime-pose-3d/assets");
    let glb_path = pose_assets.join("anime_female_6head.glb");
    let meta_path = pose_assets.join("anime_female_6head_meta.json");
    let glb = std::fs::read(&glb_path).expect("read glb from misarin2_plugin");
    let meta = std::fs::read(&meta_path).ok();
    let asset = AnimePoseAsset::from_glb_bytes(&glb, meta.as_deref()).expect("parse glb");

    let out_dir = std::env::var("ANIME_POSE_SHEET_DIR").unwrap_or_else(|_| "/tmp".to_string());
    std::fs::create_dir_all(&out_dir).expect("mkdir");

    let cell_w = 320u32;
    let cell_h = 460u32;
    let count = BUILTIN_ANIME_POSES.len() as u32;
    let cols = count.min(4);
    let rows = count.div_ceil(cols);

    for (tag, yaw_off) in [("front", 0.0f32), ("three_quarter", 36.0f32)] {
        let mut sheet = image::RgbaImage::new(cell_w * cols, cell_h * rows);
        for (idx, pose) in BUILTIN_ANIME_POSES.iter().enumerate() {
            let mut params = AnimePoseRenderParams::default();
            params.pose_id = pose.id.to_string();
            params.left_hand = find_builtin_hand_pose(pose.default_left_hand).pose;
            params.right_hand = find_builtin_hand_pose(pose.default_right_hand).pose;
            params.yaw_deg = yaw_off;
            params.pitch_deg = 2.0;
            params.base_distance = 2.95;
            params.target_y = 0.8;
            params.supersample_2x = true;
            let rgba = render_anime_pose_rgba(&asset, &params, cell_w, cell_h);
            let col = (idx as u32) % cols;
            let row = (idx as u32) / cols;
            for y in 0..cell_h {
                for x in 0..cell_w {
                    let si = ((y * cell_w + x) * 4) as usize;
                    sheet.put_pixel(
                        col * cell_w + x,
                        row * cell_h + y,
                        image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                    );
                }
            }
        }
        let out_path = format!("{out_dir}/poses_{tag}.png");
        sheet.save(&out_path).expect("save sheet");
        println!("Wrote {out_path}");
    }

    // 手势特写以 A-Pose 左手中指根部为镜头中心。
    let hand_pose = AnimeCustomPose::from_builtin("t_pose");
    let world = asset.evaluate_world_matrices(&hand_pose);
    let focus = asset.bone_world_position(&world, "middle1L").unwrap();
    let h_cols = 5u32;
    let h_rows = 2u32;
    let h_w = 280u32;
    let h_h = 280u32;
    let mut h_sheet = image::RgbaImage::new(h_w * h_cols, h_h * h_rows);
    for (idx, hp) in BUILTIN_ANIME_HAND_POSES.iter().enumerate() {
        let mut params = AnimePoseRenderParams::default();
        params.custom_pose = Some(hand_pose.clone());
        params.left_hand = hp.pose;
        params.right_hand = hp.pose;
        params.yaw_deg = 50.0;
        params.pitch_deg = -4.0;
        params.base_distance = 0.6;
        params.target_x = focus.x;
        params.target_y = focus.y;
        params.target_z = focus.z;
        params.fov_deg = 24.0;
        let rgba = render_anime_pose_rgba(&asset, &params, h_w, h_h);
        let col = (idx as u32) % h_cols;
        let row = (idx as u32) / h_cols;
        for y in 0..h_h {
            for x in 0..h_w {
                let si = ((y * h_w + x) * 4) as usize;
                h_sheet.put_pixel(
                    col * h_w + x,
                    row * h_h + y,
                    image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                );
            }
        }
    }
    let h_out = format!("{out_dir}/hands_presets.png");
    h_sheet.save(&h_out).expect("save hands sheet");
    println!("Wrote {h_out}");
}

#[test]
fn bust_extension_starts_at_the_old_limit_and_caps_at_the_new_preset() {
    let max = find_builtin_bust_preset("exaggerated");
    assert_eq!(max.bust_size, 2.0);
    for (size, large, extra) in [
        (0.55, 0.55, 0.),
        (1., 1., 0.),
        (1.5, 1., 0.5),
        (2., 1., 1.),
        (3., 1., 1.),
    ] {
        let shape = AnimeBodyShapeParams {
            bust_size: size,
            bust_gravity: 1.,
            bust_cleavage: 1.,
            ..Default::default()
        };
        let mut w = HashMap::new();
        populate_body_shape_morph_weights(&shape, &[], Quat::IDENTITY, 0., &mut w);
        assert_eq!(w["body_bust_large"], large);
        assert_eq!(w.get("body_bust_extended").copied().unwrap_or(0.), extra);
        if size >= 1. {
            assert_eq!(w["body_bust_gravity_down"], 1.);
            assert_eq!(w["body_bust_gather"], 1.);
        }
    }
}

#[test]
fn bust_gravity_morphs_follow_chest_world_orientation() {
    // 1. 夸张巨乳直立站姿：垂直重力下垂生效，前后侧向为 0
    let big = AnimeBodyShapeParams {
        bust_size: 1.0,
        bust_gravity: 1.0,
        bust_cleavage: 0.0,
        morph_overrides: HashMap::new(),
    };
    let mut w_stand = HashMap::new();
    populate_body_shape_morph_weights(&big, &[], Quat::IDENTITY, 0.0, &mut w_stand);
    assert!((*w_stand.get("body_bust_large").unwrap_or(&0.0) - 1.0).abs() < 1e-4);
    assert!((*w_stand.get("body_bust_gravity_down").unwrap_or(&0.0) - 1.0).abs() < 1e-4);
    assert!(*w_stand.get("body_bust_gravity_forward").unwrap_or(&0.0) < 1e-4);
    assert!(*w_stand.get("body_bust_gravity_back").unwrap_or(&0.0) < 1e-4);

    // 2. 前倾 60°（绕 +X 旋转 +60°）：重力相对胸腔指向 +Z（前悬激活且总重力权重严格 <= 1.0 不超调）
    let q_bend = Quat::from_rotation_x(60.0f32.to_radians());
    let mut w_bend = HashMap::new();
    populate_body_shape_morph_weights(&big, &[], q_bend, 0.0, &mut w_bend);
    let bend_fwd = *w_bend.get("body_bust_gravity_forward").unwrap_or(&0.0);
    let bend_down = *w_bend.get("body_bust_gravity_down").unwrap_or(&0.0);
    assert!(bend_fwd > 0.55 && (bend_fwd + bend_down) <= 1.001);
    assert!(*w_bend.get("body_bust_gravity_back").unwrap_or(&0.0) < 1e-4);

    // 3. 后仰 35° + 双臂高举：重力压向胸壁并向两侧摊开，同时垂直下垂减弱
    let q_arch = Quat::from_rotation_x((-35.0f32).to_radians());
    let mut w_arch = HashMap::new();
    populate_body_shape_morph_weights(&big, &[], q_arch, 0.9, &mut w_arch);
    assert!(*w_arch.get("body_bust_gravity_back").unwrap_or(&0.0) > 0.50);
    assert!(*w_arch.get("body_bust_gravity_forward").unwrap_or(&0.0) < 1e-4);
    assert!(
        *w_arch.get("body_bust_gravity_down").unwrap_or(&0.0)
            < *w_stand.get("body_bust_gravity_down").unwrap_or(&0.0)
    );

    // 4. 左右侧倾：绕 -Z 旋转让身体向左侧 (+X) 倾斜 -> 激活 side_l；绕 +Z 向右侧 (-X) 倾斜 -> 激活 side_r
    let q_tilt_l = Quat::from_rotation_z((-35.0f32).to_radians());
    let q_tilt_r = Quat::from_rotation_z(35.0f32.to_radians());
    let mut w_tl = HashMap::new();
    let mut w_tr = HashMap::new();
    populate_body_shape_morph_weights(&big, &[], q_tilt_l, 0.0, &mut w_tl);
    populate_body_shape_morph_weights(&big, &[], q_tilt_r, 0.0, &mut w_tr);
    let sl = *w_tl.get("body_bust_gravity_side_l").unwrap_or(&0.0);
    let sr = *w_tr.get("body_bust_gravity_side_r").unwrap_or(&0.0);
    assert!(sl > 0.35 && (sl - sr).abs() < 1e-4);

    // 零重力不应隐式聚拢，前倾抬臂也不应同时触发反方向的校正。
    let mut supported = big.clone();
    supported.bust_gravity = 0.0;
    let mut w = HashMap::new();
    populate_body_shape_morph_weights(&supported, &[], q_bend, 1.0, &mut w);
    assert_eq!(w.len(), 1);
    assert_eq!(w["body_bust_large"], 1.0);
    w.clear();
    populate_body_shape_morph_weights(&big, &[], q_bend, 1.0, &mut w);
    assert!(!w.contains_key("body_bust_gravity_back"));

    // 5. 平胸几乎不受重力影响
    let flat = AnimeBodyShapeParams {
        bust_size: -1.0,
        bust_gravity: 1.0,
        bust_cleavage: 0.0,
        morph_overrides: HashMap::new(),
    };
    let mut w_flat = HashMap::new();
    populate_body_shape_morph_weights(&flat, &[], q_bend, 0.0, &mut w_flat);
    assert!((*w_flat.get("body_bust_small").unwrap_or(&0.0) - 1.0).abs() < 1e-4);
    assert!(*w_flat.get("body_bust_gravity_forward").unwrap_or(&0.0) < 1e-4);
}

pub(super) fn fixture_asset() -> Option<AnimePoseAsset> {
    let pose_assets = plugin_repo_root().join("plugins/anime-pose-3d/assets");
    let glb_path = pose_assets.join("anime_female_6head.glb");
    if !glb_path.is_file() {
        return None;
    }
    let meta_path = pose_assets.join("anime_female_6head_meta.json");
    let glb = std::fs::read(&glb_path).expect("read glb");
    let meta = std::fs::read(&meta_path).expect("read meta");
    Some(AnimePoseAsset::from_glb_bytes(&glb, Some(&meta)).expect("parse glb"))
}

#[test]
fn custom_body_morph_overrides_and_glb_bust_morphs_load() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    assert_eq!(asset.morph_count(), 56);
    assert_eq!(
        asset
            .primitives
            .iter()
            .find(|p| p.is_head)
            .unwrap()
            .morphs
            .keys()
            .filter(|k| k.starts_with("vd_"))
            .count(),
        45
    );
    assert_eq!(BUILTIN_ANIME_BUST_PRESETS.len(), 6);

    assert_eq!(find_builtin_bust_preset("full").bust_size, 0.55);
    let body = asset
        .primitives
        .iter()
        .find(|p| !p.body_surface.vertices.is_empty())
        .unwrap();
    assert!(!body.body_surface.triangles.is_empty());
    assert_eq!(
        body.morphs
            .keys()
            .filter(|k| k.starts_with("body_bust_"))
            .count(),
        10
    );
    // 满档聚拢与下垂同时启用时，中线两侧的顶点必须仍在各自一侧。
    for &(i, _, _) in &body.body_surface.vertices {
        let x = body.positions[i].x;
        if x.abs() > 1e-5 {
            let end = x
                + body.morphs["body_bust_large"].positions[i].x
                + body.morphs["body_bust_extended"].positions[i].x
                + body.morphs["body_bust_gravity_down"].positions[i].x
                + body.morphs["body_bust_gather"].positions[i].x;
            assert!(end * x > 0.0, "crossed midline at vertex {i}");
        }
    }
}

#[test]
fn extended_bust_grows_in_width_and_depth_without_flipping_faces() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
    let extra = &body.morphs["body_bust_extended"].positions;
    let large = &body.morphs["body_bust_large"].positions;
    // 比较同一组顶点在 0、1、2 档的实际轮廓，而非单个顶点的位移峰值。
    let mut standard = Vec3::ZERO;
    let mut full = Vec3::ZERO;
    let mut extended = Vec3::ZERO;
    for ((&p, &base), &d) in body.positions.iter().zip(large).zip(extra) {
        if base.length_squared() <= 1e-12 {
            assert_eq!(d, Vec3::ZERO);
            continue;
        }
        standard = standard.max(p);
        full = full.max(p + base);
        extended = extended.max(p + base + d);
    }
    let growth = extended - full;
    assert!(growth.x > 0.04 && growth.z > 0.02);
    assert!(growth.z < growth.x && growth.z <= full.z - standard.z);

    // 检查所有重力方向和两端校正组合，扩展前后同一三角面朝向应一致。
    for direction in ["down", "forward", "back", "side_l", "side_r"] {
        let gravity = &body.morphs[&format!("body_bust_gravity_{direction}")].positions;
        for key in ["body_bust_gather", "body_bust_spread"] {
            let adjust = &body.morphs[key].positions;
            let base = |i: usize| body.positions[i] + large[i] + gravity[i] + adjust[i];
            for &[a, b, c] in &body.body_surface.triangles {
                if [a, b, c].iter().all(|&i| extra[i] == Vec3::ZERO) {
                    continue;
                }
                let ab = base(b) - base(a);
                let ac = base(c) - base(a);
                let before = ab.cross(ac);
                let after = (ab + extra[b] - extra[a]).cross(ac + extra[c] - extra[a]);
                assert!(before.dot(after) > 0., "{direction} + {key} at {a}");
            }
        }
    }
}

#[test]
fn custom_body_surface_updates_shading_and_outline_from_world_positions() {
    let positions = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let morphs = HashMap::from([(
        "morph_body_waist".to_owned(),
        MorphTargetData {
            positions: vec![Vec3::ZERO, Vec3::ZERO, Vec3::Z],
            normals: vec![Vec3::ZERO; 3],
        },
    )]);
    let surface = BodySurface::new(&positions, &[0, 1, 2], &morphs);
    let mut verts = positions.map(|world_pos| TransformedVert {
        world_pos,
        world_normal: Vec3::Z,
        view_pos: Vec3::ZERO,
        ndc_xy: Vec2::ZERO,
        inv_w: 1.,
        depth: 0.,
        uv: Vec2::ZERO,
        head_norm_pos: Vec3::ZERO,
        head_mask: 0.,
    });
    verts[2].world_pos += Vec3::Z;
    let mut outline = [Vec3::ZERO; 3];
    surface.update(&mut verts, &mut outline);
    let expected = (Vec3::Z - Vec3::Y).normalize();
    for (v, n) in verts.iter().zip(outline) {
        assert!(v.world_normal.distance(expected) < 1e-6);
        assert_eq!(v.world_normal, n);
    }
}

#[test]
fn waist_size_loads_and_drives_both_body_targets() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let specs = asset.extra_body_morph_specs();
    let waist = specs.iter().find(|s| s.id == "waist_size").unwrap();
    assert_eq!(waist.category, "waist");
    assert_eq!((waist.min, waist.default_value, waist.max), (-1., 0., 1.));
    let slim = "body_waist_slim";
    let wide = "body_waist_wide";
    assert_eq!(waist.negative_morph.as_deref(), Some(slim));
    assert_eq!(waist.positive_morph.as_deref(), Some(wide));
    assert!(!specs.iter().any(|s| s.id == slim || s.id == wide));

    let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
    let mut covered = vec![false; body.positions.len()];
    for &(i, _, _) in &body.body_surface.vertices {
        covered[i] = true;
    }
    for key in [slim, wide] {
        let target = &body.morphs[key];
        assert!(target.normals.iter().any(|n| n.length() > 0.01));
        assert!(target.positions.iter().any(|p| p.length() > 0.01));
        for (i, delta) in target.positions.iter().enumerate() {
            if delta.length_squared() > 1e-12 {
                assert!(covered[i], "{key} vertex {i} missing from normal update");
            }
        }
    }
    for value in [-1.0_f32, -0.5, 0., 0.5, 1.] {
        let mut shape = AnimeBodyShapeParams::default();
        shape.morph_overrides.insert(waist.id.clone(), value);
        let mut weights = HashMap::new();
        populate_body_shape_morph_weights(&shape, specs, Quat::IDENTITY, 0., &mut weights);
        assert_eq!(weights.get(slim).copied().unwrap_or(0.), (-value).max(0.));
        assert_eq!(weights.get(wide).copied().unwrap_or(0.), value.max(0.));
    }
}

#[test]
fn hip_width_changes_only_lateral_positions_and_preserves_waist_mesh_orientation() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let specs = asset.extra_body_morph_specs();
    let hip = specs.iter().find(|s| s.id == "hip_width").unwrap();
    assert_eq!((hip.min, hip.default_value, hip.max), (-1., -0.6, 1.));
    let narrow = hip.negative_morph.as_deref().unwrap();
    let wide = hip.positive_morph.as_deref().unwrap();
    assert!(!specs.iter().any(|s| s.id == narrow || s.id == wide));
    let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
    let mut covered = vec![false; body.positions.len()];
    for &(i, _, _) in &body.body_surface.vertices {
        covered[i] = true;
    }
    for (key, scale) in [(narrow, -0.20), (wide, 0.12)] {
        let delta = &body.morphs[key].positions;
        let mut peak = 0.0_f32;
        for (i, (&p, &d)) in body.positions.iter().zip(delta).enumerate() {
            if d.length_squared() <= 1e-12 {
                continue;
            }
            assert!(covered[i], "missing normal update for vertex {i}");
            assert_eq!((d.y, d.z), (0., 0.));
            assert!(d.x * scale * p.x > 0.);
            assert!((0.45..1.05).contains(&p.y) && p.x.abs() < 0.19);
            peak = peak.max(d.x.abs());
        }
        assert!((peak - 0.176 * scale.abs()).abs() < 0.001);

        // 腰围和臀宽同时拉到端点，交界处的三角形也不能翻面。
        for waist in ["body_waist_slim", "body_waist_wide"] {
            let base = |i| body.positions[i] + body.morphs[waist].positions[i];
            for &[a, b, c] in &body.body_surface.triangles {
                if [a, b, c].iter().all(|&i| delta[i] == Vec3::ZERO) {
                    continue;
                }
                let ab = base(b) - base(a);
                let ac = base(c) - base(a);
                let deformed = (ab + delta[b] - delta[a]).cross(ac + delta[c] - delta[a]);
                assert!(ab.cross(ac).dot(deformed) > 0., "{waist} + {key} at {a}");
            }
        }
    }
}

#[test]
fn thigh_and_calf_thickness_are_independent_and_preserve_leg_geometry() {
    let Some(asset) = fixture_asset() else {
        return;
    };
    let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
    let joint_y = |name| {
        let i = asset.find_node_index(name).unwrap();
        asset.node_neutral_world_pos(i).y
    };
    let knee = joint_y("lowerLegL");
    let ankle = joint_y("footL");
    let specs = asset.extra_body_morph_specs();
    let spec = |id: &str| specs.iter().find(|s| s.id == id).unwrap();
    let targets = |id: &str| {
        let s = spec(id);
        [
            s.negative_morph.as_deref().unwrap(),
            s.positive_morph.as_deref().unwrap(),
        ]
    };
    for (id, range) in [
        ("thigh_thickness", knee..0.89),
        ("calf_thickness", ankle..knee),
    ] {
        let s = spec(id);
        assert_eq!((s.min, s.default_value, s.max), (-1., 0., 1.));
        for key in targets(id) {
            let mut peak = Vec3::ZERO;
            for (&p, &d) in body.positions.iter().zip(&body.morphs[key].positions) {
                if d != Vec3::ZERO {
                    assert!(range.contains(&p.y), "{key} outside leg segment at {p:?}");
                    assert_eq!(d.y, 0.);
                    peak = peak.max(d.abs());
                }
            }
            assert!(peak.x > 0.005 && peak.z > 0.005, "{key}: {peak:?}");
        }
    }

    // 三个滑块的所有端点组合都须保留腿间隙和三角面朝向。
    for hip in targets("hip_width") {
        for thigh in targets("thigh_thickness") {
            for calf in targets("calf_thickness") {
                let mut posed = body.positions.clone();
                for key in [hip, thigh, calf] {
                    for (p, &d) in posed.iter_mut().zip(&body.morphs[key].positions) {
                        *p += d;
                    }
                }
                for (p, q) in body.positions.iter().zip(&posed) {
                    if p.x.abs() > 1e-5 {
                        assert!(p.x * q.x > 0., "{hip}/{thigh}/{calf} at {p:?}");
                    }
                }
                for &[a, b, c] in &body.body_surface.triangles {
                    let p = body.positions[a];
                    let normal = (body.positions[b] - p).cross(body.positions[c] - p);
                    let after = (posed[b] - posed[a]).cross(posed[c] - posed[a]);
                    if normal.length_squared() > 1e-18 {
                        assert!(normal.dot(after) > 0., "{hip}/{thigh}/{calf} at {a}: {p:?}");
                    }
                }
            }
        }
    }
}

// 体型对照图通过躯干联动生成前倾、后仰样本。
#[derive(Clone, Copy, PartialEq)]
enum TorsoPose {
    Stand,
    ArmsOut,
    Bend,
    Arch,
}

impl TorsoPose {
    fn build(self) -> AnimeCustomPose {
        let amount = match self {
            Self::Stand => return AnimeCustomPose::from_builtin("stand_natural"),
            Self::ArmsOut => return AnimeCustomPose::from_builtin("t_pose"),
            Self::Bend => -1.0,
            Self::Arch => 1.0,
        };
        let base = AnimeCustomPose::from_builtin("t_pose");
        let mut pose = AnimeCustomPose::default();
        crate::anime_pose_ik::apply_torso_arch(&mut pose, &base, amount);
        pose
    }
}

#[test]
#[ignore]
fn render_waist_and_torso_contact_sheet() {
    use TorsoPose::*;
    let Some(mut asset) = fixture_asset() else {
        return;
    };
    let dir = std::env::var("ANIME_POSE_SHEET_DIR").unwrap_or_else(|_| "/tmp".into());
    std::fs::create_dir_all(&dir).unwrap();
    let hips = asset.hips_node_index.unwrap();
    let rest = asset.nodes[hips].rest_translation;
    let inv = asset.nodes[hips].neutral_parent_world_quat_inv;
    // 仅在对照图中抬起双臂，以便 90° 检查完整腰背轮廓。
    let arms = [
        asset.upper_arm_l_node_index.unwrap(),
        asset.upper_arm_r_node_index.unwrap(),
    ];
    let neutral = arms.map(|i| asset.nodes[i].neutral_rotation);
    // 每列依次指定姿势、腰围、胸围和重力，各行使用相同的相机角度。
    let mut sheet = |name: &str, cases: &[(TorsoPose, f32, f32, f32)], views: &[f32]| {
        let (w, h) = (336, 420);
        let mut grid = image::RgbaImage::new(w * cases.len() as u32, h * views.len() as u32);
        for (col, &(pose, waist, bust, gravity)) in cases.iter().enumerate() {
            let (target_y, tz) = match pose {
                Bend => (0.87, 0.13),
                Arch => (1.04, 0.04),
                _ => (1.015, 0.08),
            };
            asset.nodes[hips].rest_translation = rest - inv * Vec3::Z * tz;
            for (j, i) in arms.into_iter().enumerate() {
                let node = &mut asset.nodes[i];
                node.neutral_rotation = if pose == ArmsOut {
                    let angle = if j == 0 { 0.5 } else { -0.5 };
                    node.neutral_parent_world_quat_inv
                        * Quat::from_rotation_z(angle)
                        * node.neutral_parent_world_quat
                        * node.rest_rotation
                } else {
                    neutral[j]
                };
            }
            for (row, &yaw_deg) in views.iter().enumerate() {
                let params = AnimePoseRenderParams {
                    custom_pose: Some(pose.build()),
                    yaw_deg,
                    pitch_deg: if pose == Bend && yaw_deg == 38. {
                        24.
                    } else {
                        0.
                    },
                    base_distance: if pose == Bend { 1.50 } else { 1.32 },
                    target_y,
                    fov_deg: 22.,
                    supersample_2x: true,
                    body_shape: AnimeBodyShapeParams {
                        bust_size: bust,
                        bust_gravity: gravity,
                        morph_overrides: HashMap::from([("waist_size".into(), waist)]),
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let rgba = render_anime_pose_rgba(&asset, &params, w, h);
                let tile = image::RgbaImage::from_raw(w, h, rgba).unwrap();
                image::imageops::replace(
                    &mut grid,
                    &tile,
                    (w * col as u32).into(),
                    (h * row as u32).into(),
                );
            }
        }
        let path = format!("{dir}/{name}.png");
        grid.save(&path).unwrap();
        println!("Wrote {path}");
    };
    sheet(
        "waist_and_torso_comparison",
        &[-1., -0.5, 0., 0.5, 1.].map(|v| (ArmsOut, v, 0., 0.)),
        &[0., 38., 90., 180.],
    );
    sheet(
        "waist_poses_and_combinations",
        &[
            (Stand, -1., -1., 0.),
            (Stand, -1., 1., 0.),
            (Stand, 1., 1., 1.),
            (Bend, -1., 1., 1.),
            (Bend, 1., 1., 1.),
            (Arch, -1., 1., 1.),
            (Arch, 1., 1., 1.),
        ],
        &[0., 38., 90.],
    );
}

#[test]
#[ignore]
fn render_bust_and_gravity_contact_sheet() {
    let Some(asset) = fixture_asset() else {
        return;
    };

    let out_dir = std::env::var("ANIME_POSE_SHEET_DIR").unwrap_or_else(|_| "/tmp".to_string());
    std::fs::create_dir_all(&out_dir).expect("mkdir");

    // 图 1：各档胸围对比（第 1 行正面、第 2 行侧前方、第 3 行聚拢/外扩对比）
    let cw = 320u32;
    let ch = 360u32;
    let mut sheet1 =
        image::RgbaImage::new(cw * BUILTIN_ANIME_BUST_PRESETS.len() as u32, ch * 3);
    let row_cfgs: Vec<(f32, f32, Option<f32>)> = vec![
        (0.0, 2.0, None),  // 行0：正面
        (52.0, 2.0, None), // 行1：侧面 3/4（最直观展示前凸与水滴轮廓）
    ];
    for (row_idx, (yaw, pitch, _)) in row_cfgs.iter().enumerate() {
        for (col_idx, preset) in BUILTIN_ANIME_BUST_PRESETS.iter().enumerate() {
            let mut params = AnimePoseRenderParams::default();
            params.supersample_2x = true;
            params.pose_id = "stand_natural".to_string();
            params.yaw_deg = *yaw;
            params.pitch_deg = *pitch;
            params.base_distance = 1.48;
            params.target_y = 1.15;
            params.body_shape = AnimeBodyShapeParams {
                bust_size: preset.bust_size,
                bust_gravity: preset.bust_gravity,
                bust_cleavage: preset.bust_cleavage,
                morph_overrides: HashMap::new(),
            };
            let rgba = render_anime_pose_rgba(&asset, &params, cw, ch);
            for y in 0..ch {
                for x in 0..cw {
                    let si = ((y * cw + x) * 4) as usize;
                    sheet1.put_pixel(
                        col_idx as u32 * cw + x,
                        row_idx as u32 * ch + y,
                        image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                    );
                }
            }
        }
    }
    // 行2：原最大档的外扩、居中、聚拢、两端重力与新最大档。
    let row2_variants: [(f32, f32, f32, f32); 6] = [
        (1.0, 0.80, -1.0, 0.0), // 外扩正面
        (1.0, 0.80, 0.0, 0.0),  // 中性正面
        (1.0, 0.80, 1.0, 0.0),  // 聚拢正面
        (1.0, 0.0, 0.0, 56.0),  // 塑形无下垂侧面
        (1.0, 1.0, 0.0, 56.0),  // 自然水球垂坠侧面
        (2.0, 1.0, 0.0, 56.0),  // 扩展上限
    ];
    for (col_idx, (bs, bg, bc, yaw)) in row2_variants.iter().enumerate() {
        let mut params = AnimePoseRenderParams::default();
        params.supersample_2x = true;
        params.pose_id = "stand_natural".to_string();
        params.yaw_deg = *yaw;
        params.pitch_deg = 2.0;
        params.base_distance = 1.48;
        params.target_y = 1.15;
        params.body_shape = AnimeBodyShapeParams {
            bust_size: *bs,
            bust_gravity: *bg,
            bust_cleavage: *bc,
            morph_overrides: HashMap::new(),
        };
        let rgba = render_anime_pose_rgba(&asset, &params, cw, ch);
        for y in 0..ch {
            for x in 0..cw {
                let si = ((y * cw + x) * 4) as usize;
                sheet1.put_pixel(
                    col_idx as u32 * cw + x,
                    2 * ch + y,
                    image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                );
            }
        }
    }
    let p1 = format!("{out_dir}/bust_presets_and_shapes.png");
    sheet1.save(&p1).expect("save sheet1");
    println!("Wrote {p1}");

    use TorsoPose::*;
    // 图 2：前倾与后仰时的重力对比（4 列 × 2 行）
    // 行0: 侧面 62°（看悬垂下挂/压平轮廓）；行1: 3/4 前侧 24°（看立体光影、乳沟与外摊）
    let gw = 360u32;
    let gh = 420u32;
    let mut sheet2 = image::RgbaImage::new(gw * 4, gh * 2);
    let grav_cols: [(TorsoPose, f32, f32); 4] = [
        (Bend, 0.0, 1.04),
        (Bend, 1.0, 1.04),
        (Arch, 0.0, 1.16),
        (Arch, 1.0, 1.16),
    ];
    for (row_idx, yaw) in [64.0f32, 22.0f32].iter().enumerate() {
        for (col_idx, (pose, grav, ty)) in grav_cols.iter().enumerate() {
            let mut params = AnimePoseRenderParams::default();
            params.supersample_2x = true;
            params.custom_pose = Some(pose.build());
            params.yaw_deg = *yaw;
            params.pitch_deg = 2.0;
            params.base_distance = 1.85;
            params.target_y = *ty;
            params.body_shape = AnimeBodyShapeParams {
                bust_size: 1.0,
                bust_gravity: *grav,
                bust_cleavage: 0.0,
                morph_overrides: HashMap::new(),
            };
            let rgba = render_anime_pose_rgba(&asset, &params, gw, gh);
            for y in 0..gh {
                for x in 0..gw {
                    let si = ((y * gw + x) * 4) as usize;
                    sheet2.put_pixel(
                        col_idx as u32 * gw + x,
                        row_idx as u32 * gh + y,
                        image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                    );
                }
            }
        }
    }
    let p2 = format!("{out_dir}/bust_gravity_poses.png");
    sheet2.save(&p2).expect("save sheet2");
    println!("Wrote {p2}");

    // 近景将人偶移到镜头轴上，避免深俯身时画面裁掉前缘。
    let mut model = asset;
    let hips = model.hips_node_index.unwrap();
    let rest = model.nodes[hips].rest_translation;
    let parent_inv = model.nodes[hips].neutral_parent_world_quat_inv;
    let tile = 384;
    let mut profiles = image::RgbaImage::new(tile * 4, tile * 5);
    let chest = model.chest_node_index.unwrap();
    let rest_chest = model.nodes[chest].neutral_rotation;
    let chest_inv = model.nodes[chest].neutral_parent_world_quat_inv;
    let cases = [
        (Stand, 0.55, 0.72, 0., 68.),
        (Stand, 1., 0., 0., 68.),
        (Stand, 1., 0.65, 0., 68.),
        (Stand, 1., 1., 0., 68.),
        (Stand, -1., 1., 0., 90.),
        (Stand, 0., 0.6, 0., 90.),
        (Stand, 1., 0., 0., 90.),
        (Stand, 1., 1., 0., 90.),
        (Bend, 1., 0., 0., 68.),
        (Bend, 1., 1., 0., 68.),
        (Bend, 1., 1., 0., 26.),
        (Arch, 1., 1., 0., 56.),
        (Stand, 1., 1., -1., 0.),
        (Stand, 1., 1., 0., 0.),
        (Stand, 1., 1., 1., 0.),
        (Arch, 1., 1., 0., 0.),
        (Stand, 1., 0., 0., 0.),
        (Stand, 1., 1., 0., 0.),
        (Stand, 1., 0., 0., 0.),
        (Stand, 1., 1., 0., 0.),
    ];
    for (i, (pose, size, gravity, cleavage, yaw)) in cases.into_iter().enumerate() {
        // 最后一行直接旋转胸骨，不向公开姿势列表添加诊断用姿势。
        let roll: f32 = match i {
            16 | 17 => -28.,
            18 | 19 => 28.,
            _ => 0.,
        };
        model.nodes[chest].neutral_rotation = chest_inv
            * Quat::from_rotation_z(roll.to_radians())
            * chest_inv.conjugate()
            * rest_chest;
        let (ty, tz) = match pose {
            Bend => (0.88, 0.34),
            Arch => (1.17, 0.02),
            _ => (1.13, 0.12),
        };
        model.nodes[hips].rest_translation = rest - parent_inv * Vec3::Z * tz;
        let params = AnimePoseRenderParams {
            custom_pose: Some(pose.build()),
            yaw_deg: yaw,
            pitch_deg: 0.,
            base_distance: 1.08,
            target_y: ty,
            fov_deg: 21.,
            supersample_2x: true,
            body_shape: AnimeBodyShapeParams {
                bust_size: size,
                bust_gravity: gravity,
                bust_cleavage: cleavage,
                ..Default::default()
            },
            ..Default::default()
        };
        let rgba = render_anime_pose_rgba(&model, &params, tile, tile);
        let view = image::RgbaImage::from_raw(tile, tile, rgba).unwrap();
        let col = i as u32 % 4;
        let row = i as u32 / 4;
        image::imageops::replace(
            &mut profiles,
            &view,
            (tile * col).into(),
            (tile * row).into(),
        );
    }
    let p3 = format!("{out_dir}/bust_closeup_profiles.png");
    profiles.save(&p3).expect("save profiles");
    println!("Wrote {p3}");
}

