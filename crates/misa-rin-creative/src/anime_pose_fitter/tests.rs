use super::*;
use glam::Mat4;
use crate::anime_pose::{ANIME_BONE_DOF_SPECS, AnimePoseRenderParams, render_anime_pose_rgba};
use crate::anime_pose_ik::AnimeLimbKind;
use crate::handref::hand::preset_angles;
use std::path::{Path, PathBuf};

const FULL_POSE_TASK_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/3c041dc3-7448-4bb2-b98e-452da37bb430/scratch/pose_landmarker_full.task";

/// 构造带完整 19 根主骨骼层级的轻量合成人偶 GLB（无需外部大文件即可全量测试拟合算法）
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

/// 由已知全身姿态与拍摄相机 `(yaw_deg, pitch_deg)` 合成高保真 33 点 `DetectedBodyPose`（含模拟真人身高比例缩放）
fn synthesize_detected_pose(
    asset: &AnimePoseAsset,
    pose: &AnimeCustomPose,
    cam_yaw_deg: f32,
    cam_pitch_deg: f32,
    scale_factor: f32,
) -> DetectedBodyPose {
    let wm = asset.evaluate_world_matrices(pose);
    let pos = |name: &str| asset.bone_world_position(&wm, name).unwrap();
    let w_delta = |name: &str| {
        let ni = asset.find_node_index(name).unwrap();
        node_world_delta_quat(asset, &wm, ni)
    };

    let mut world = [Vec3::ZERO; 33];
    let head_ni = asset.find_node_index("head").unwrap();
    let head_c =
        wm[head_ni].transform_point3(Vec3::from_array(asset.meta.head_local_offset_gltf));
    let q_head = w_delta("head");

    world[LM_NOSE] = head_c + q_head.mul_vec3(Vec3::new(0.0, -0.015, 0.105));
    world[LM_LEFT_EYE] = head_c + q_head.mul_vec3(Vec3::new(0.032, 0.025, 0.080));
    world[LM_RIGHT_EYE] = head_c + q_head.mul_vec3(Vec3::new(-0.032, 0.025, 0.080));
    world[LM_LEFT_EAR] = head_c + q_head.mul_vec3(Vec3::new(0.075, 0.010, -0.015));
    world[LM_RIGHT_EAR] = head_c + q_head.mul_vec3(Vec3::new(-0.075, 0.010, -0.015));
    world[LM_MOUTH_LEFT] = head_c + q_head.mul_vec3(Vec3::new(0.024, -0.045, 0.082));
    world[LM_MOUTH_RIGHT] = head_c + q_head.mul_vec3(Vec3::new(-0.024, -0.045, 0.082));

    world[LM_LEFT_SHOULDER] = pos("upperArmL");
    world[LM_RIGHT_SHOULDER] = pos("upperArmR");
    world[LM_LEFT_ELBOW] = pos("lowerArmL");
    world[LM_RIGHT_ELBOW] = pos("lowerArmR");
    world[LM_LEFT_WRIST] = pos("handL");
    world[LM_RIGHT_WRIST] = pos("handR");

    let q_hl = w_delta("handL");
    let q_hr = w_delta("handR");
    world[LM_LEFT_PINKY] = world[LM_LEFT_WRIST] + q_hl.mul_vec3(Vec3::new(0.0, -0.08, -0.025));
    world[LM_LEFT_INDEX] = world[LM_LEFT_WRIST] + q_hl.mul_vec3(Vec3::new(0.0, -0.085, 0.025));
    world[LM_LEFT_THUMB] = world[LM_LEFT_WRIST] + q_hl.mul_vec3(Vec3::new(0.0, -0.045, 0.045));
    world[LM_RIGHT_PINKY] =
        world[LM_RIGHT_WRIST] + q_hr.mul_vec3(Vec3::new(0.0, -0.08, -0.025));
    world[LM_RIGHT_INDEX] =
        world[LM_RIGHT_WRIST] + q_hr.mul_vec3(Vec3::new(0.0, -0.085, 0.025));
    world[LM_RIGHT_THUMB] =
        world[LM_RIGHT_WRIST] + q_hr.mul_vec3(Vec3::new(0.0, -0.045, 0.045));

    world[LM_LEFT_HIP] = pos("upperLegL");
    world[LM_RIGHT_HIP] = pos("upperLegR");
    world[LM_LEFT_KNEE] = pos("lowerLegL");
    world[LM_RIGHT_KNEE] = pos("lowerLegR");
    world[LM_LEFT_ANKLE] = pos("footL");
    world[LM_RIGHT_ANKLE] = pos("footR");

    let q_fl = w_delta("footL");
    let q_fr = w_delta("footR");
    world[LM_LEFT_HEEL] = world[LM_LEFT_ANKLE] + q_fl.mul_vec3(Vec3::new(0.0, -0.05, -0.035));
    world[LM_LEFT_FOOT_INDEX] =
        world[LM_LEFT_ANKLE] + q_fl.mul_vec3(Vec3::new(0.0, -0.05, 0.125));
    world[LM_RIGHT_HEEL] = world[LM_RIGHT_ANKLE] + q_fr.mul_vec3(Vec3::new(0.0, -0.05, -0.035));
    world[LM_RIGHT_FOOT_INDEX] =
        world[LM_RIGHT_ANKLE] + q_fr.mul_vec3(Vec3::new(0.0, -0.05, 0.125));

    let mid_hip = (world[LM_LEFT_HIP] + world[LM_RIGHT_HIP]) * 0.5;
    let r_world_to_cam = Quat::from_rotation_x((-cam_pitch_deg).to_radians())
        * Quat::from_rotation_y((-cam_yaw_deg).to_radians());

    let mut cam_params = AnimePoseRenderParams::default();
    cam_params.yaw_deg = cam_yaw_deg;
    cam_params.pitch_deg = cam_pitch_deg;
    let (w_f, h_f) = (512.0f32, 640.0f32);
    let (_, view, proj) = AnimePoseAsset::camera_matrices(&cam_params, w_f / h_f);

    let mut world_3d = [Vec3::ZERO; 33];
    let mut landmarks_px = [[0.0f32; 3]; 33];
    let mut landmarks_2d_norm = [[0.0f32; 2]; 33];
    for i in 0..33 {
        world_3d[i] = r_world_to_cam.mul_vec3((world[i] - mid_hip) * scale_factor);
        if let Some((px, depth)) =
            AnimePoseAsset::project_world_point(world[i], &view, &proj, w_f, h_f)
        {
            landmarks_px[i] = [px.x, px.y, depth];
            landmarks_2d_norm[i] = [px.x / w_f, px.y / h_f];
        }
    }

    DetectedBodyPose {
        score: 0.96,
        landmarks_px,
        landmarks_2d_norm,
        world_3d,
        visibility: [0.95; 33],
        presence: [0.98; 33],
    }
}

fn bone_dir_cos(
    asset: &AnimePoseAsset,
    wm_a: &[Mat4],
    wm_b: &[Mat4],
    start: &str,
    end: &str,
) -> f32 {
    let da = (asset.bone_world_position(wm_a, end).unwrap()
        - asset.bone_world_position(wm_a, start).unwrap())
    .normalize();
    let db = (asset.bone_world_position(wm_b, end).unwrap()
        - asset.bone_world_position(wm_b, start).unwrap())
    .normalize();
    da.dot(db)
}

fn assert_all_bones_legal(pose: &AnimeCustomPose) {
    for (bi, spec) in ANIME_BONE_DOF_SPECS.iter().enumerate() {
        for ax in 0..3 {
            let v = pose.bone_eulers[bi][ax];
            assert!(
                v.is_finite(),
                "bone {} axis {} is non-finite",
                spec.name,
                ax
            );
            if spec.active_axes[ax] {
                assert!(
                    v >= spec.min_deg[ax] - 1e-3 && v <= spec.max_deg[ax] + 1e-3,
                    "bone {} axis {} out of bounds: {} not in [{}, {}]",
                    spec.name,
                    ax,
                    v,
                    spec.min_deg[ax],
                    spec.max_deg[ax]
                );
            } else {
                assert!(
                    v.abs() < 1e-4,
                    "inactive axis {} on bone {} must be 0, got {}",
                    ax,
                    spec.name,
                    v
                );
            }
        }
    }
}

// 拟合测试直接设置关节，避免预设库调整后测试样本回退到默认站姿。
fn bent_elbows() -> AnimeCustomPose {
    let mut pose = AnimeCustomPose::from_builtin("stand_natural");
    pose.set_bone("upperArmL", [6.0, -54.0, 46.0]);
    pose.set_bone("lowerArmL", [-82.0, -24.0, 0.0]);
    pose.set_bone("upperArmR", [5.0, 54.0, -44.0]);
    pose.set_bone("lowerArmR", [-80.0, 24.0, 0.0]);
    pose
}

fn left_arm_forward() -> AnimeCustomPose {
    let mut pose = AnimeCustomPose::from_builtin("stand_natural");
    pose.set_bone("shoulderL", [0.0, -12.0, 8.0]);
    pose.set_bone("upperArmL", [-74.0, -12.0, 14.0]);
    pose.set_bone("lowerArmL", [-16.0, -18.0, 0.0]);
    pose
}

#[test]
fn synthetic_standing_and_raised_arms_and_bent_elbows_fit_accurately() {
    let asset = build_synthetic_humanoid_asset();

    // 1. 自然站姿（同时测试 1.22x 比例缩放下的尺度无关性）
    let stand_gt = AnimeCustomPose::from_builtin("stand_natural");
    let stand_det = synthesize_detected_pose(&asset, &stand_gt, 0.0, 4.0, 1.22);
    let stand_fit = fit_detected_body_pose_to_anime_rig(&stand_det, None, &asset, true, None);
    assert_all_bones_legal(&stand_fit.pose);

    let wm_gt = asset.evaluate_world_matrices(&stand_gt);
    let wm_fit = asset.evaluate_world_matrices(&stand_fit.pose);
    for &(s, e) in &[
        ("upperArmL", "lowerArmL"),
        ("lowerArmL", "handL"),
        ("upperArmR", "lowerArmR"),
        ("lowerArmR", "handR"),
        ("upperLegL", "lowerLegL"),
        ("lowerLegL", "footL"),
        ("upperLegR", "lowerLegR"),
        ("lowerLegR", "footR"),
    ] {
        let cos_sim = bone_dir_cos(&asset, &wm_gt, &wm_fit, s, e);
        assert!(
            cos_sim > 0.94,
            "stand_natural segment {s}->{e} cos_sim too low: {cos_sim}"
        );
    }
    assert!(
        asset.lowest_foot_world_y(&wm_fit).abs() < 0.005,
        "fitted stand pose must be auto-grounded"
    );

    // 2. 双手高举
    let mut raised_gt = AnimeCustomPose::default();
    raised_gt.set_bone("upperArmL", [-138.0, -16.0, 26.0]);
    raised_gt.set_bone("upperArmR", [-138.0, 16.0, -26.0]);
    let raised_det = synthesize_detected_pose(&asset, &raised_gt, 0.0, 0.0, 1.15);
    let raised_fit = fit_detected_body_pose_to_anime_rig(&raised_det, None, &asset, true, None);
    assert_all_bones_legal(&raised_fit.pose);
    let wm_r = asset.evaluate_world_matrices(&raised_fit.pose);
    let sh_l = asset.bone_world_position(&wm_r, "upperArmL").unwrap();
    let hand_l = asset.bone_world_position(&wm_r, "handL").unwrap();
    let sh_r = asset.bone_world_position(&wm_r, "upperArmR").unwrap();
    let hand_r = asset.bone_world_position(&wm_r, "handR").unwrap();
    assert!(
        hand_l.y > sh_l.y + 0.25 && hand_r.y > sh_r.y + 0.25,
        "both hands should be raised well above shoulders: L={:?}/{:?}, R={:?}/{:?}",
        hand_l,
        sh_l,
        hand_r,
        sh_r
    );

    // 3. 双侧弯肘
    let hips_gt = bent_elbows();
    let hips_det = synthesize_detected_pose(&asset, &hips_gt, 0.0, 4.0, 1.18);
    let hips_fit = fit_detected_body_pose_to_anime_rig(&hips_det, None, &asset, true, None);
    assert_all_bones_legal(&hips_fit.pose);
    let el_l = hips_fit.pose.get_bone("lowerArmL")[0];
    let el_r = hips_fit.pose.get_bone("lowerArmR")[0];
    assert!(
        el_l < -55.0 && el_r < -55.0,
        "both elbows should bend strongly: L={el_l}, R={el_r}"
    );
}

#[test]
fn synthetic_side_45_deg_align_camera_toggle_comparison() {
    let asset = build_synthetic_humanoid_asset();
    let mut gt = AnimeCustomPose::default();
    gt.set_bone("upperArmL", [-25.0, -35.0, 40.0]);
    gt.set_bone("lowerArmL", [-75.0, -15.0, 0.0]);
    gt.set_bone("upperArmR", [12.0, 20.0, -24.0]);
    gt.set_bone("lowerArmR", [-35.0, 10.0, 0.0]);
    gt.set_bone("upperLegL", [-8.0, 4.0, 5.0]);
    gt.set_bone("lowerLegL", [14.0, 0.0, 0.0]);

    let det = synthesize_detected_pose(&asset, &gt, 45.0, -12.0, 1.15);

    let fit_aligned = fit_detected_body_pose_to_anime_rig(&det, None, &asset, true, None);
    let fit_canonical = fit_detected_body_pose_to_anime_rig(&det, None, &asset, false, None);

    assert_all_bones_legal(&fit_aligned.pose);
    assert_all_bones_legal(&fit_canonical.pose);

    // align_camera == true：写入估计水平方位角 (~45°) 与合理俯仰角 (~-12°, 在 [-32°, 32°] 内)
    assert!(
        (fit_aligned.suggested_camera_yaw_deg - 45.0).abs() < 7.0,
        "expected suggested yaw ~45 deg, got {}",
        fit_aligned.suggested_camera_yaw_deg
    );
    assert!(
        (-MAX_ALIGN_CAMERA_PITCH_DEG..=MAX_ALIGN_CAMERA_PITCH_DEG)
            .contains(&fit_aligned.suggested_camera_pitch_deg),
        "pitch out of range: {}",
        fit_aligned.suggested_camera_pitch_deg
    );
    assert!(
        (fit_aligned.suggested_camera_pitch_deg - (-12.0)).abs() < 7.0,
        "expected suggested pitch ~-12 deg, got {}",
        fit_aligned.suggested_camera_pitch_deg
    );
    assert!(
        fit_aligned.pose.get_bone("hips")[1].abs() < 18.0,
        "character should stay roughly front-facing (+Z) in world space: hips={:?}",
        fit_aligned.pose.get_bone("hips")
    );

    // align_camera == false：保持用户默认机位不变，同时剥离全局相机转角在标准正面系中拟合
    assert!((fit_canonical.suggested_camera_yaw_deg - DEFAULT_CAMERA_YAW_DEG).abs() < 1e-4);
    assert!((fit_canonical.suggested_camera_pitch_deg - DEFAULT_CAMERA_PITCH_DEG).abs() < 1e-4);
    assert!(
        fit_canonical.pose.get_bone("hips")[1].abs() < 18.0,
        "canonical fit should strip global camera yaw: hips={:?}",
        fit_canonical.pose.get_bone("hips")
    );
    // 两种模式都应还原出左肘大幅弯曲
    assert!(fit_aligned.pose.get_bone("lowerArmL")[0] < -50.0);
    assert!(fit_canonical.pose.get_bone("lowerArmL")[0] < -50.0);
}

#[test]
fn synthetic_low_visibility_occlusion_protects_occluded_limb() {
    let asset = build_synthetic_humanoid_asset();
    let mut gt = AnimeCustomPose::default();
    gt.set_bone("upperArmR", [-20.0, 35.0, -42.0]);
    gt.set_bone("lowerArmR", [-78.0, 15.0, 0.0]);

    let mut det = synthesize_detected_pose(&asset, &gt, 0.0, 4.0, 1.1);
    // 模拟左臂被完全遮挡并出现极端噪声坐标（甩到脑后上方）
    det.world_3d[LM_LEFT_ELBOW] =
        det.world_3d[LM_LEFT_SHOULDER] + Vec3::new(-0.25, 0.30, -0.35);
    det.world_3d[LM_LEFT_WRIST] = det.world_3d[LM_LEFT_ELBOW] + Vec3::new(-0.30, -0.10, -0.35);
    for &idx in &[
        LM_LEFT_ELBOW,
        LM_LEFT_WRIST,
        LM_LEFT_PINKY,
        LM_LEFT_INDEX,
        LM_LEFT_THUMB,
    ] {
        det.visibility[idx] = 0.08;
    }

    let fitted = fit_detected_body_pose_to_anime_rig(&det, None, &asset, true, None);
    assert_all_bones_legal(&fitted.pose);

    // 被遮挡左臂应保持温和自然姿态，不被噪声拉扯到脑后或乱拧
    let ua_l = fitted.pose.get_bone("upperArmL");
    let la_l = fitted.pose.get_bone("lowerArmL");
    assert!(
        ua_l[0].abs() < 42.0 && ua_l[2] < 48.0 && la_l[0] > -50.0,
        "occluded left arm twisted wildly: upperArmL={:?}, lowerArmL={:?}",
        ua_l,
        la_l
    );
    // 可见的右臂仍应准确还原弯曲姿态
    assert!(
        fitted.pose.get_bone("lowerArmR")[0] < -55.0,
        "visible right arm should still fit accurately: {:?}",
        fitted.pose.get_bone("lowerArmR")
    );
}

#[test]
fn hand_23dof_to_anime_hand_pose_mapping_matches_semantics() {
    let open = fitted_hand_angles_to_anime_hand_pose(&preset_angles("open").unwrap());
    let fist = fitted_hand_angles_to_anime_hand_pose(&preset_angles("fist").unwrap());
    let peace = fitted_hand_angles_to_anime_hand_pose(&preset_angles("victory").unwrap());
    let point = fitted_hand_angles_to_anime_hand_pose(&preset_angles("point").unwrap());
    let ok = fitted_hand_angles_to_anime_hand_pose(&preset_angles("ok").unwrap());

    assert!(open.spread > 0.65 && open.finger_curls[1] < 0.05 && open.thumb_oppose < 0.15);
    assert!(
        fist.finger_curls[1] > 0.85
            && fist.finger_curls[2] > 0.85
            && fist.finger_curls[3] > 0.85
            && fist.finger_curls[4] > 0.85
    );
    assert!(
        peace.finger_curls[1] < 0.15
            && peace.finger_curls[2] < 0.15
            && peace.finger_curls[3] > 0.85
            && peace.finger_curls[4] > 0.85
            && peace.spread > 0.35
    );
    assert!(
        point.finger_curls[1] < 0.15
            && point.finger_curls[2] > 0.85
            && point.finger_curls[3] > 0.85
    );
    assert!(ok.thumb_oppose > 0.55 && ok.finger_curls[1] > 0.35 && ok.finger_curls[2] < 0.30);
}

fn locate_anime_female_6head_asset() -> Option<AnimePoseAsset> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(repo) = std::env::var("MISARIN_PLUGIN_REPO") {
        candidates.push(PathBuf::from(repo).join("plugins/anime-pose-3d/assets"));
    }
    candidates.push(manifest_dir.join("../../../misarin2_plugin/plugins/anime-pose-3d/assets"));
    candidates.push(manifest_dir.join("../../design-demos/anime-pose-lab/assets"));

    for dir in candidates {
        let glb_path = dir.join("anime_female_6head.glb");
        if glb_path.is_file() {
            let glb = std::fs::read(&glb_path).ok()?;
            let meta = std::fs::read(dir.join("anime_female_6head_meta.json")).ok();
            return AnimePoseAsset::from_glb_bytes(&glb, meta.as_deref()).ok();
        }
    }
    None
}

#[test]
fn e2e_real_model_render_roundtrip_recovers_bent_elbows_and_forward_reach() {
    if !Path::new(FULL_POSE_TASK_PATH).is_file() {
        return;
    }
    let Some(asset) = locate_anime_female_6head_asset() else {
        return;
    };

    let task_bytes =
        std::fs::read(FULL_POSE_TASK_PATH).expect("read pose_landmarker_full.task");
    let engine =
        AnimePosePhotoEngine::from_task_bytes(&task_bytes).expect("init AnimePosePhotoEngine");

    let mut render_params = AnimePoseRenderParams::default();
    render_params.custom_pose = Some(bent_elbows());
    render_params.transparent_bg = false;
    let (w, h) = (512u32, 640u32);
    let rgba = render_anime_pose_rgba(&asset, &render_params, w, h);

    let fitted = engine
        .detect_and_fit_rgba(&rgba, w, h, &asset, true, None)
        .expect("detect and fit bent elbows");
    assert_all_bones_legal(&fitted.pose);
    assert!(fitted.score > 0.90, "low pose score: {}", fitted.score);

    let el_l = fitted.pose.get_bone("lowerArmL")[0];
    let el_r = fitted.pose.get_bone("lowerArmR")[0];
    let ua_l_abduct = fitted.pose.get_bone("upperArmL")[2];
    let ua_r_abduct = fitted.pose.get_bone("upperArmR")[2];
    assert!(
        el_l < -45.0 && el_r < -45.0,
        "must recover both bent elbows: lowerArmL={:?}, lowerArmR={:?}",
        fitted.pose.get_bone("lowerArmL"),
        fitted.pose.get_bone("lowerArmR")
    );
    assert!(
        ua_l_abduct > 20.0 && ua_r_abduct < -20.0,
        "must flare both upper arms outward: upperArmL={:?}, upperArmR={:?}",
        fitted.pose.get_bone("upperArmL"),
        fitted.pose.get_bone("upperArmR")
    );

    let wm = asset.evaluate_world_matrices(&fitted.pose);
    assert!(
        asset.lowest_foot_world_y(&wm).abs() < 0.02,
        "e2e fitted pose should be grounded, lowest_y={}",
        asset.lowest_foot_world_y(&wm)
    );

    // 左臂前伸向镜头，右臂自然下垂微曲。
    let mut reach_params = AnimePoseRenderParams::default();
    reach_params.custom_pose = Some(left_arm_forward());
    reach_params.transparent_bg = false;
    let reach_rgba = render_anime_pose_rgba(&asset, &reach_params, w, h);
    let reach_fit = engine
        .detect_and_fit_rgba(&reach_rgba, w, h, &asset, true, None)
        .expect("detect and fit forward reach");
    assert_all_bones_legal(&reach_fit.pose);
    assert!(
        reach_fit.score > 0.85,
        "low forward reach score: {}",
        reach_fit.score
    );
    let wm_reach = asset.evaluate_world_matrices(&reach_fit.pose);
    let hand_l = asset.bone_world_position(&wm_reach, "handL").unwrap();
    let hand_r = asset.bone_world_position(&wm_reach, "handR").unwrap();
    let sh_l = asset.bone_world_position(&wm_reach, "upperArmL").unwrap();
    // 左手明显抬高且伸向镜头前方（y 高于右手，z 明显大于肩部与右手）
    assert!(
        hand_l.y > hand_r.y + 0.12 && hand_l.z > sh_l.z + 0.15 && hand_l.z > hand_r.z + 0.12,
        "must lift & extend left hand forward: handL={:?}, handR={:?}, shL={:?}",
        hand_l,
        hand_r,
        sh_l
    );
    assert!(
        asset.lowest_foot_world_y(&wm_reach).abs() < 0.02,
        "forward reach should be grounded"
    );
}

#[test]
#[ignore = "visual verification contact sheet generator"]
fn render_free_pose_and_photo_fit_verification_sheets() {
    let out_dir = std::env::var("ANIME_POSE_VERIFY_DIR")
        .expect("set ANIME_POSE_VERIFY_DIR to output directory");
    let out_dir = std::path::PathBuf::from(out_dir);
    std::fs::create_dir_all(&out_dir).expect("create output dir");

    let asset = locate_anime_female_6head_asset().expect("anime_female_6head.glb must exist");
    let task_bytes = std::fs::read(FULL_POSE_TASK_PATH).expect("pose_landmarker_full.task");
    let engine =
        AnimePosePhotoEngine::from_task_bytes(&task_bytes).expect("init AnimePosePhotoEngine");

    let (pw, ph) = (384u32, 480u32);
    let blit = |canvas: &mut [u8], cw: u32, tile: &[u8], ox: u32, oy: u32| {
        for y in 0..ph {
            let dst_row = ((oy + y) * cw + ox) as usize * 4;
            let src_row = (y * pw) as usize * 4;
            canvas[dst_row..dst_row + (pw as usize * 4)]
                .copy_from_slice(&tile[src_row..src_row + (pw as usize * 4)]);
        }
    };

    // 1. 自由调姿 Gizmo + 双骨 IK + 合法自由度旋转弧 + 快捷宏 4 连对比图
    let mut sheet1 = vec![24u8; (pw * 4 * ph * 4) as usize];
    let base_params = AnimePoseRenderParams::default();

    // Panel 0: 自然站姿 + 7 主控 IK 圆球 + 选中左大臂 (3 条合法 RGB 弧)
    let pose0 = AnimeCustomPose::from_builtin("stand_natural");
    let mut p0 = base_params.clone();
    p0.custom_pose = Some(pose0.clone());
    let g0 = crate::anime_pose_ik::build_pose_gizmo_overlay(
        &asset,
        &p0,
        &pose0,
        Some(6),
        None,
        pw,
        ph,
    );
    let t0 =
        crate::anime_pose::render_anime_pose_studio_rgba(&asset, &p0, pw, ph, None, Some(&g0));
    blit(&mut sheet1, pw * 4, &t0, 0, 0);

    // Panel 1: 左手腕高举双骨 IK（锁骨自动联动）+ 选中左小臂（仅 2 条合法弧，无 Z 轴）
    let mut pose1 = AnimeCustomPose::from_builtin("stand_natural");
    let wm1 = asset.evaluate_world_matrices(&pose1);
    let sh_l = asset.bone_world_position(&wm1, "upperArmL").unwrap();
    crate::anime_pose_ik::solve_limb_two_bone_ik(
        &asset,
        &mut pose1,
        AnimeLimbKind::LeftArm,
        sh_l + Vec3::new(0.28, 0.34, 0.22),
        12.0,
    );
    let mut p1 = base_params.clone();
    p1.custom_pose = Some(pose1.clone());
    let g1 = crate::anime_pose_ik::build_pose_gizmo_overlay(
        &asset,
        &p1,
        &pose1,
        Some(7),
        None,
        pw,
        ph,
    );
    let t1 =
        crate::anime_pose::render_anime_pose_studio_rgba(&asset, &p1, pw, ph, None, Some(&g1));
    blit(&mut sheet1, pw * 4, &t1, pw, 0);

    // Panel 2: 骨盆下移 + pin_feet 钉脚自然下蹲 + 选中左小腿（仅 1 条合法屈膝弧）
    let mut pose2 = AnimeCustomPose::from_builtin("stand_natural");
    let wm2 = asset.evaluate_world_matrices(&pose2);
    let foot_l = asset.bone_world_position(&wm2, "footL").unwrap();
    let foot_r = asset.bone_world_position(&wm2, "footR").unwrap();
    pose2.hips_offset[1] -= 0.16;
    pose2.hips_offset[2] -= 0.04;
    crate::anime_pose_ik::solve_limb_two_bone_ik(
        &asset,
        &mut pose2,
        AnimeLimbKind::LeftLeg,
        foot_l,
        8.0,
    );
    crate::anime_pose_ik::solve_limb_two_bone_ik(
        &asset,
        &mut pose2,
        AnimeLimbKind::RightLeg,
        foot_r,
        -8.0,
    );
    let mut p2 = base_params.clone();
    p2.custom_pose = Some(pose2.clone());
    let g2 = crate::anime_pose_ik::build_pose_gizmo_overlay(
        &asset,
        &p2,
        &pose2,
        Some(14),
        None,
        pw,
        ph,
    );
    let t2 =
        crate::anime_pose::render_anime_pose_studio_rgba(&asset, &p2, pw, ph, None, Some(&g2));
    blit(&mut sheet1, pw * 4, &t2, pw * 2, 0);

    // Panel 3: 快捷宏组合（重心 S 曲线 + 挺胸 + 看向斜侧镜头）
    let base_macro = AnimeCustomPose::from_builtin("stand_natural");
    let mut pose3 = base_macro.clone();
    crate::anime_pose_ik::apply_contrapposto(&mut pose3, &base_macro, 0.85);
    let pose3_mid = pose3.clone();
    crate::anime_pose_ik::apply_torso_arch(&mut pose3, &pose3_mid, 0.55);
    let mut p3 = base_params.clone();
    p3.yaw_deg = 28.0;
    p3.pitch_deg = 8.0;
    let (cam_pos3, _, _) = AnimePoseAsset::camera_matrices(&p3, pw as f32 / ph as f32);
    crate::anime_pose_ik::apply_look_at_camera(&asset, &mut pose3, cam_pos3);
    crate::anime_pose_ik::apply_auto_ground(&asset, &mut pose3);
    p3.custom_pose = Some(pose3.clone());
    let t3 = render_anime_pose_rgba(&asset, &p3, pw, ph);
    blit(&mut sheet1, pw * 4, &t3, pw * 3, 0);

    image::RgbaImage::from_raw(pw * 4, ph, sheet1)
        .unwrap()
        .save(out_dir.join("gizmo_and_ik_showcase.png"))
        .expect("save gizmo_and_ik_showcase.png");

    // 2. 参考图 AI 自动识姿 + 视口半透明叠影 + 纯净烘焙输出（双侧弯肘与左臂前伸）
    let mut sheet2 = vec![24u8; (pw * 3 * ph * 2 * 4) as usize];
    for (row, pose) in [bent_elbows(), left_arm_forward()].into_iter().enumerate() {
        let mut ref_p = AnimePoseRenderParams::default();
        ref_p.custom_pose = Some(pose);
        let ref_rgba = render_anime_pose_rgba(&asset, &ref_p, pw, ph);
        let fit = engine
            .detect_and_fit_rgba(&ref_rgba, pw, ph, &asset, true, None)
            .expect("fit reference pose");

        let mut fit_p = AnimePoseRenderParams::default();
        fit_p.custom_pose = Some(fit.pose.clone());
        fit_p.left_hand = fit.pose.left_hand;
        fit_p.right_hand = fit.pose.right_hand;
        fit_p.yaw_deg = fit.suggested_camera_yaw_deg;
        fit_p.pitch_deg = fit.suggested_camera_pitch_deg;

        let g = crate::anime_pose_ik::build_pose_gizmo_overlay(
            &asset, &fit_p, &fit.pose, None, None, pw, ph,
        );
        let studio_onion = crate::anime_pose::render_anime_pose_studio_rgba(
            &asset,
            &fit_p,
            pw,
            ph,
            Some((&ref_rgba, pw, ph, 0.38)),
            Some(&g),
        );
        let clean_bake = render_anime_pose_rgba(&asset, &fit_p, pw, ph);

        let oy = row as u32 * ph;
        blit(&mut sheet2, pw * 3, &ref_rgba, 0, oy);
        blit(&mut sheet2, pw * 3, &studio_onion, pw, oy);
        blit(&mut sheet2, pw * 3, &clean_bake, pw * 2, oy);
    }

    image::RgbaImage::from_raw(pw * 3, ph * 2, sheet2)
        .unwrap()
        .save(out_dir.join("photo_pose_and_onion_skin_showcase.png"))
        .expect("save photo_pose_and_onion_skin_showcase.png");
}
