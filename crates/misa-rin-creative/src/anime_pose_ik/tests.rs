use glam::Vec3;
use crate::anime_pose::{AnimeCustomPose, AnimePoseAsset, AnimePoseRenderParams};
use super::gizmo::sample_bone_fk_arcs;
use super::*;

/// 构造一个带完整 19 根主骨骼层级的轻量合成人偶 GLB，确保无需外部大文件也能 100% 验证 IK/FK/Gizmo/快捷宏
fn build_synthetic_humanoid_asset() -> AnimePoseAsset {
    let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [0.08, 0.0, 0.0], [0.0, 0.12, 0.0]];
    let normals: [[f32; 3]; 3] = [[0.0, 0.0, 1.0]; 3];
    let indices: [u16; 3] = [0, 1, 2];

    let mut bin = Vec::new();
    let pos_off = bin.len();
    for p in &positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_off;
    let nrm_off = bin.len();
    for n in &normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let nrm_len = bin.len() - nrm_off;
    let idx_off = bin.len();
    for i in &indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let idx_len = bin.len() - idx_off;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    // 0..19 严格采用与真实 6 头身二次元人偶一致的中立解剖树（无需 57.92° 补偿即可直接测试 I-Pose，故设 rest_arm_abduction_deg = 0）
    let nodes = serde_json::json!([
        { "name": "hips",      "translation": [0.0, 0.82, 0.05],  "children": [1, 13, 16] },
        { "name": "spine",     "translation": [0.0, 0.135, 0.0],  "children": [2] },
        { "name": "chest",     "translation": [0.0, 0.144, 0.0],  "children": [3, 5, 9] },
        { "name": "neck",      "translation": [0.0, 0.171, 0.0],  "children": [4] },
        { "name": "head",      "translation": [0.0, 0.068, 0.0] },
        { "name": "shoulderL", "translation": [0.032, 0.090, 0.0], "children": [6] },
        { "name": "upperArmL", "translation": [0.079, 0.008, 0.0], "children": [7] },
        { "name": "lowerArmL", "translation": [0.0, -0.225, -0.01], "children": [8] },
        { "name": "handL",     "translation": [0.0, -0.228, 0.01] },
        { "name": "shoulderR", "translation": [-0.032, 0.090, 0.0], "children": [10] },
        { "name": "upperArmR", "translation": [-0.079, 0.008, 0.0], "children": [11] },
        { "name": "lowerArmR", "translation": [0.0, -0.225, -0.01], "children": [12] },
        { "name": "handR",     "translation": [0.0, -0.228, 0.01] },
        { "name": "upperLegL", "translation": [0.068, -0.023, 0.0], "children": [14] },
        { "name": "lowerLegL", "translation": [0.0, -0.346, -0.01], "children": [15] },
        { "name": "footL",     "translation": [0.0, -0.372, -0.01] },
        { "name": "upperLegR", "translation": [-0.068, -0.023, 0.0], "children": [17] },
        { "name": "lowerLegR", "translation": [0.0, -0.346, -0.01], "children": [18] },
        { "name": "footR",     "translation": [0.0, -0.372, -0.01] },
        { "name": "MeshNode",  "mesh": 0 }
    ]);

    let json_val = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0, 19] }],
        "nodes": nodes,
        "meshes": [{
            "name": "DummyMesh",
            "primitives": [{
                "attributes": { "POSITION": 0, "NORMAL": 1 },
                "indices": 2
            }]
        }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
            { "buffer": 0, "byteOffset": nrm_off, "byteLength": nrm_len },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR" }
        ],
        "buffers": [{ "byteLength": bin.len() }]
    });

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

    let meta_json = br#"{"rest_arm_abduction_deg": 0.0, "head_radius": 0.1369, "head_local_offset_gltf": [0.0, 0.1117, 0.0154]}"#;
    AnimePoseAsset::from_glb_bytes(&glb, Some(meta_json)).expect("parse synthetic humanoid")
}

#[test]
fn analytical_two_bone_ik_reaches_targets_and_couples_clavicle() {
    let asset = build_synthetic_humanoid_asset();
    let mut pose = AnimeCustomPose::default();

    // 将左手腕抬向高处前内侧目标：验证末端精准命中 + 左锁骨自然耸肩前送 + 肘部合法屈伸
    let high_target = Vec3::new(0.14, 1.34, 0.24);
    solve_limb_two_bone_ik(&asset, &mut pose, AnimeLimbKind::LeftArm, high_target, 15.0);

    let wm = asset.evaluate_world_matrices(&pose);
    let hand_pos = asset.bone_world_position(&wm, "handL").unwrap();
    assert!(
        hand_pos.distance(high_target) < 0.008,
        "handL expected {:?}, got {:?} (err={})",
        high_target,
        hand_pos,
        hand_pos.distance(high_target)
    );
    let sh_l = pose.get_bone("shoulderL");
    assert!(
        sh_l[2] > 2.0,
        "clavicle should shrug upward when hand reaches above shoulder: {:?}",
        sh_l
    );
    let elbow_l = pose.get_bone("lowerArmL");
    assert!(elbow_l[0] <= 0.0 && elbow_l[0] >= -145.0 && elbow_l[2].abs() < 1e-5);
}

#[test]
fn limb_pole_angle_slider_pins_wrist_and_swings_elbow() {
    let asset = build_synthetic_humanoid_asset();
    let mut pose = AnimeCustomPose::default();
    let target = Vec3::new(0.18, 1.04, 0.22);
    solve_limb_two_bone_ik(&asset, &mut pose, AnimeLimbKind::LeftArm, target, 0.0);

    let wm0 = asset.evaluate_world_matrices(&pose);
    let wrist0 = asset.bone_world_position(&wm0, "handL").unwrap();
    let elbow0 = asset.bone_world_position(&wm0, "lowerArmL").unwrap();

    set_limb_pole_angle_deg(&asset, &mut pose, AnimeLimbKind::LeftArm, 52.0);
    let wm1 = asset.evaluate_world_matrices(&pose);
    let wrist1 = asset.bone_world_position(&wm1, "handL").unwrap();
    let elbow1 = asset.bone_world_position(&wm1, "lowerArmL").unwrap();
    let recovered = compute_limb_pole_angle_deg(&asset, &pose, AnimeLimbKind::LeftArm);

    // 手腕末端必须钉死不动，而肘部明显沿圆弧摆开，且反解极向角吻合
    assert!(
        wrist0.distance(wrist1) < 0.004,
        "wrist drifted during pole slider: {} -> {}",
        wrist0,
        wrist1
    );
    assert!(
        elbow0.distance(elbow1) > 0.05,
        "elbow did not swing when pole angle changed"
    );
    assert!(
        (recovered - 52.0).abs() < 4.0,
        "expected pole ~52 deg, got {}",
        recovered
    );
}

#[test]
fn pelvis_drag_with_pin_feet_automatically_squats_and_pins_ankles() {
    let asset = build_synthetic_humanoid_asset();
    let params = AnimePoseRenderParams::default();
    let mut pose = AnimeCustomPose::default();
    let mut state = AnimePoseInteractiveState::new();
    state.pin_feet = true;

    let wm_before = asset.evaluate_world_matrices(&pose);
    let foot_l_before = asset.bone_world_position(&wm_before, "footL").unwrap();
    let foot_r_before = asset.bone_world_position(&wm_before, "footR").unwrap();
    let hips_before = asset.bone_world_position(&wm_before, "hips").unwrap();

    let (_, view, proj) = AnimePoseAsset::camera_matrices(&params, 1.0);
    let (hips_px, _) =
        AnimePoseAsset::project_world_point(hips_before, &view, &proj, 600.0, 600.0).unwrap();

    assert!(state.pointer_down(&asset, &params, &pose, 600, 600, hips_px.x, hips_px.y));
    assert_eq!(
        state.selected_bone,
        Some(AnimeIkHandle::Pelvis.bone_index())
    );
    // 向下拖动骨盆 55 像素 -> 自动屈膝下蹲且双脚踝钉在原地
    assert!(state.pointer_move(
        &asset,
        &params,
        &mut pose,
        600,
        600,
        hips_px.x,
        hips_px.y + 55.0
    ));
    assert!(state.pointer_up());

    let wm_after = asset.evaluate_world_matrices(&pose);
    let foot_l_after = asset.bone_world_position(&wm_after, "footL").unwrap();
    let foot_r_after = asset.bone_world_position(&wm_after, "footR").unwrap();
    assert!(
        pose.hips_offset[1] < -0.05,
        "hips should lower: {:?}",
        pose.hips_offset
    );
    assert!(
        pose.get_bone("lowerLegL")[0] > 20.0,
        "left knee should flex during squat"
    );
    assert!(
        pose.get_bone("lowerLegR")[0] > 20.0,
        "right knee should flex during squat"
    );
    assert!(foot_l_before.distance(foot_l_after) < 0.005);
    assert!(foot_r_before.distance(foot_r_after) < 0.005);
}

#[test]
fn gizmo_draws_only_legal_dofs_and_blank_click_falls_back_to_orbit() {
    let asset = build_synthetic_humanoid_asset();
    let params = AnimePoseRenderParams::default();
    let mut pose = AnimeCustomPose::default();

    // 1. 选中左小腿 lowerLegL (index 14)：仅 1 个合法自由度 (X)，不得生成 Y/Z 弧线
    let (_, view, proj) = AnimePoseAsset::camera_matrices(&params, 1.0);
    let (cam_pos, _, _) = AnimePoseAsset::camera_matrices(&params, 1.0);
    let wm = asset.evaluate_world_matrices(&pose);
    let knee_arcs = sample_bone_fk_arcs(
        &asset, &params, &pose, &wm, 14, cam_pos, &view, &proj, 600.0, 600.0,
    );
    assert_eq!(knee_arcs.len(), 1);
    assert_eq!(knee_arcs[0].axis_index, 0);

    // 2. 选中左小臂 lowerArmL (index 7)：仅 2 个合法自由度 (X, Y)，不得生成 Z 弧线
    let elbow_arcs = sample_bone_fk_arcs(
        &asset, &params, &pose, &wm, 7, cam_pos, &view, &proj, 600.0, 600.0,
    );
    assert_eq!(elbow_arcs.len(), 2);
    assert!(elbow_arcs.iter().all(|a| a.axis_index != 2));

    // 3. 点击视口左上角空白背景必须返回 false，让宿主无阻进入左键旋转相机
    let mut state = AnimePoseInteractiveState::new();
    state.selected_bone = Some(6);
    assert!(
        !state.handle_viewport_pointer(&asset, &params, &mut pose, 600, 600, 0, 0.03, 0.03)
    );
    // 原选中骨骼保留，方便旋转相机换角度继续调圆弧
    assert_eq!(state.selected_bone, Some(6));
}

#[test]
fn quick_macros_flip_mirror_reset_look_contrapposto_arch_and_ground() {
    let asset = build_synthetic_humanoid_asset();
    let mut orig = AnimeCustomPose::from_builtin("stand_natural");
    orig.hips_offset[0] = 0.08;
    orig.left_hand = crate::anime_pose::find_builtin_hand_pose("peace").pose;

    // 1. 左右翻转两次严格还原
    let mut flipped = orig.clone();
    flip_pose_left_right(&mut flipped);
    assert_ne!(flipped, orig);
    assert!((flipped.hips_offset[0] + orig.hips_offset[0]).abs() < 1e-5);
    assert_eq!(flipped.left_hand, orig.right_hand);
    flip_pose_left_right(&mut flipped);
    for i in 0..19 {
        for k in 0..3 {
            assert!((flipped.bone_eulers[i][k] - orig.bone_eulers[i][k]).abs() < 1e-4);
        }
    }
    assert_eq!(flipped.left_hand, orig.left_hand);

    // 2. 单侧镜像 + 分区重置
    let mut mirrored = orig.clone();
    mirror_pose_side(&mut mirrored, true);
    assert_eq!(mirrored.right_hand, mirrored.left_hand);
    assert!(
        (mirrored.get_bone("upperArmL")[0] - mirrored.get_bone("upperArmR")[0]).abs() < 1e-4
    );
    assert!(
        (mirrored.get_bone("upperArmL")[2] + mirrored.get_bone("upperArmR")[2]).abs() < 1e-4
    );

    reset_pose_part(&mut mirrored, AnimePoseResetPart::LeftArm);
    assert_eq!(mirrored.get_bone("upperArmL"), [0.0, 0.0, 0.0]);
    assert_ne!(mirrored.get_bone("upperArmR"), [0.0, 0.0, 0.0]);

    // 3. 看向镜头：相机在左侧 (+X) 高处时，头颈 30%/70% 协同左转并微抬头
    let mut look_pose = AnimeCustomPose::default();
    apply_look_at_camera(&asset, &mut look_pose, Vec3::new(1.2, 1.8, 1.5));
    let nk = look_pose.get_bone("neck");
    let hd = look_pose.get_bone("head");
    assert!(
        nk[1] > 5.0 && hd[1] > nk[1] * 2.0,
        "neck={:?}, head={:?}",
        nk,
        hd
    );
    assert!(nk[0] < -2.0 && hd[0] < nk[0] * 2.0);

    // 4. Contrapposto 与 Torso Arch 在 amount=0 时恒等，正负对称
    let base = AnimeCustomPose::default();
    let mut cp_pos = AnimeCustomPose::default();
    let mut cp_neg = AnimeCustomPose::default();
    apply_contrapposto(&mut cp_pos, &base, 0.8);
    apply_contrapposto(&mut cp_neg, &base, -0.8);
    assert!((cp_pos.hips_offset[0] + cp_neg.hips_offset[0]).abs() < 1e-5);
    assert!(cp_pos.get_bone("hips")[2] < -5.0 && cp_pos.get_bone("chest")[2] > 3.0);

    let mut arch_pose = AnimeCustomPose::default();
    apply_torso_arch(&mut arch_pose, &base, 0.75);
    assert!(arch_pose.get_bone("chest")[0] < -10.0);

    // 5. 一键自动贴地：将悬空人偶精准落回 y = 0.0
    let mut floating = AnimeCustomPose::default();
    floating.hips_offset[1] = 0.35;
    apply_auto_ground(&asset, &mut floating);
    let wm_grounded = asset.evaluate_world_matrices(&floating);
    let lowest_y = asset.lowest_foot_world_y(&wm_grounded);
    assert!(
        lowest_y.abs() < 1e-4,
        "expected lowest_y == 0.0, got {}",
        lowest_y
    );
}
