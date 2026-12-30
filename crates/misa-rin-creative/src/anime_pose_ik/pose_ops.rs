use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::anime_pose::{
    ANIME_POSE_BONE_NAMES, AnimeCustomPose, AnimeHandPose, AnimePoseAsset,
    clamp_anatomical_bone_degs,
};
use super::two_bone::node_world_delta_quat;

// ============================================================================
// 5. 对称镜像规则与二次元画师快捷宏函数
// ============================================================================

const MIRROR_BONE_PAIRS: [(usize, usize); 7] = [
    (5, 9),   // shoulderL <-> shoulderR
    (6, 10),  // upperArmL <-> upperArmR
    (7, 11),  // lowerArmL <-> lowerArmR
    (8, 12),  // handL <-> handR
    (13, 16), // upperLegL <-> upperLegR
    (14, 17), // lowerLegL <-> lowerLegR
    (15, 18), // footL <-> footR
];

#[inline]
fn mirror_euler_yz(e: [f32; 3]) -> [f32; 3] {
    [e[0], -e[1], -e[2]]
}

/// 将单根源骨骼（`0..19`）的当前欧拉角对称同步到对侧骨骼（中轴骨骼开启对称时自动将偏航/侧倾归零）
pub fn sync_symmetric_bone(pose: &mut AnimeCustomPose, source_bone_index: usize) {
    if source_bone_index >= 19 {
        return;
    }
    if source_bone_index <= 4 {
        let e = pose.bone_eulers[source_bone_index];
        pose.set_bone(ANIME_POSE_BONE_NAMES[source_bone_index], [e[0], 0.0, 0.0]);
        return;
    }
    for &(l, r) in &MIRROR_BONE_PAIRS {
        if source_bone_index == l {
            let mirrored = mirror_euler_yz(pose.bone_eulers[l]);
            pose.set_bone(ANIME_POSE_BONE_NAMES[r], mirrored);
            if l == 8 {
                pose.right_hand = pose.left_hand;
            }
            return;
        } else if source_bone_index == r {
            let mirrored = mirror_euler_yz(pose.bone_eulers[r]);
            pose.set_bone(ANIME_POSE_BONE_NAMES[l], mirrored);
            if r == 12 {
                pose.left_hand = pose.right_hand;
            }
            return;
        }
    }
}

/// 整姿左右镜像翻转：翻转 `hips_offset[0]`，中轴骨骼 `(ry, rz)` 取反，左右四肢成对交换且 `(ry, rz)` 取反，左右手势互换
pub fn flip_pose_left_right(pose: &mut AnimeCustomPose) {
    pose.hips_offset[0] = -pose.hips_offset[0];
    for idx in 0..=4 {
        let mirrored = mirror_euler_yz(pose.bone_eulers[idx]);
        pose.bone_eulers[idx] = clamp_anatomical_bone_degs(ANIME_POSE_BONE_NAMES[idx], mirrored);
    }
    for &(l, r) in &MIRROR_BONE_PAIRS {
        let el = mirror_euler_yz(pose.bone_eulers[l]);
        let er = mirror_euler_yz(pose.bone_eulers[r]);
        pose.bone_eulers[l] = clamp_anatomical_bone_degs(ANIME_POSE_BONE_NAMES[l], er);
        pose.bone_eulers[r] = clamp_anatomical_bone_degs(ANIME_POSE_BONE_NAMES[r], el);
    }
    std::mem::swap(&mut pose.left_hand, &mut pose.right_hand);
    pose.clamp_all();
}

/// 单侧姿态复制镜像（`left_to_right == true`: 左肢+左手 -> 右肢+右手；`false`: 右 -> 左）
pub fn mirror_pose_side(pose: &mut AnimeCustomPose, left_to_right: bool) {
    for &(l, r) in &MIRROR_BONE_PAIRS {
        if left_to_right {
            let mirrored = mirror_euler_yz(pose.bone_eulers[l]);
            pose.bone_eulers[r] = clamp_anatomical_bone_degs(ANIME_POSE_BONE_NAMES[r], mirrored);
        } else {
            let mirrored = mirror_euler_yz(pose.bone_eulers[r]);
            pose.bone_eulers[l] = clamp_anatomical_bone_degs(ANIME_POSE_BONE_NAMES[l], mirrored);
        }
    }
    if left_to_right {
        pose.right_hand = pose.left_hand;
    } else {
        pose.left_hand = pose.right_hand;
    }
    pose.clamp_all();
}

/// 局部骨骼重置分区枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimePoseResetPart {
    All,
    TorsoHead,
    LeftArm,
    RightArm,
    Legs,
}

/// 按身体分区重置姿态到干净解剖中立初值
pub fn reset_pose_part(pose: &mut AnimeCustomPose, part: AnimePoseResetPart) {
    match part {
        AnimePoseResetPart::All => {
            *pose = AnimeCustomPose::default();
        }
        AnimePoseResetPart::TorsoHead => {
            pose.hips_offset = [0.0, 0.0, 0.0];
            for idx in 0..=4 {
                pose.bone_eulers[idx] = [0.0, 0.0, 0.0];
            }
        }
        AnimePoseResetPart::LeftArm => {
            for idx in 5..=8 {
                pose.bone_eulers[idx] = [0.0, 0.0, 0.0];
            }
            pose.left_hand = AnimeHandPose::default();
        }
        AnimePoseResetPart::RightArm => {
            for idx in 9..=12 {
                pose.bone_eulers[idx] = [0.0, 0.0, 0.0];
            }
            pose.right_hand = AnimeHandPose::default();
        }
        AnimePoseResetPart::Legs => {
            for idx in 13..=18 {
                pose.bone_eulers[idx] = [0.0, 0.0, 0.0];
            }
        }
    }
}

/// 一键「看向镜头」：由 `neck`（30%）+ `head`（70%）自然协同转向世界空间摄影机位置 `cam_pos`
pub fn apply_look_at_camera(asset: &AnimePoseAsset, pose: &mut AnimeCustomPose, cam_pos: Vec3) {
    let mut base_pose = pose.clone();
    base_pose.set_bone("neck", [0.0, 0.0, 0.0]);
    base_pose.set_bone("head", [0.0, 0.0, 0.0]);
    let wm0 = asset.evaluate_world_matrices(&base_pose);

    let head_center = asset
        .find_node_index("head")
        .map(|hi| wm0[hi].transform_point3(Vec3::from_array(asset.meta.head_local_offset_gltf)))
        .unwrap_or(Vec3::new(0.0, 1.44, 0.03));
    let w_chest = asset
        .find_node_index("chest")
        .map(|ci| node_world_delta_quat(asset, &wm0, ci))
        .unwrap_or(Quat::IDENTITY);

    let to_cam_world = cam_pos - head_center;
    if to_cam_world.length_squared() < 1e-6 {
        return;
    }
    let dir_local = w_chest.conjugate().mul_vec3(to_cam_world).normalize();

    // 在胸腔中立坐标系下，正前脸为 +Z，左为 +X，上为 +Y
    let total_yaw_deg = dir_local
        .x
        .atan2(dir_local.z)
        .to_degrees()
        .clamp(-110.0, 110.0);
    let horiz = dir_local.x.hypot(dir_local.z);
    // rx < 0 抬头向上看 (dir_local.y > 0)，rx > 0 低头向下看 (dir_local.y < 0)
    let total_pitch_deg = (-dir_local.y).atan2(horiz).to_degrees().clamp(-75.0, 75.0);

    let neck_yaw = (total_yaw_deg * 0.30).clamp(-45.0, 45.0);
    let head_yaw = (total_yaw_deg - neck_yaw).clamp(-65.0, 65.0);
    let neck_pitch = (total_pitch_deg * 0.30).clamp(-35.0, 35.0);
    let head_pitch = (total_pitch_deg - neck_pitch).clamp(-40.0, 40.0);

    pose.set_bone("neck", [neck_pitch, neck_yaw, 0.0]);
    pose.set_bone("head", [head_pitch, head_yaw, 0.0]);
}

/// 经典二次元立绘重心偏移 S 曲线（Contrapposto，`amount ∈ [-1.0, 1.0]`）：
/// `amount > 0` 重心压在左腿、右腿放松微曲；`amount < 0` 重心压在右腿、左腿放松微曲
pub fn apply_contrapposto(pose: &mut AnimeCustomPose, base: &AnimeCustomPose, amount: f32) {
    let a = amount.clamp(-1.0, 1.0);
    *pose = base.clone();
    if a.abs() <= 1e-5 {
        pose.clamp_all();
        return;
    }

    pose.hips_offset[0] += a * 0.042;
    pose.hips_offset[1] -= a.abs() * 0.012;

    let add_bone = |p: &mut AnimeCustomPose, name: &str, d: [f32; 3]| {
        let cur = p.get_bone(name);
        p.set_bone(name, [cur[0] + d[0], cur[1] + d[1], cur[2] + d[2]]);
    };

    // 骨盆侧倾沉胯 + 腰胸反向 S 曲线平衡 + 头颈轻微回正
    add_bone(pose, "hips", [0.0, -a * 7.5, -a * 11.0]);
    add_bone(pose, "spine", [0.0, a * 4.5, a * 7.5]);
    add_bone(pose, "chest", [-a.abs() * 2.5, a * 4.0, a * 6.5]);
    add_bone(pose, "neck", [0.0, -a * 1.5, -a * 2.0]);
    add_bone(pose, "head", [0.0, -a * 2.0, -a * 2.8]);
    add_bone(pose, "shoulderL", [0.0, 0.0, -a * 3.2]);
    add_bone(pose, "shoulderR", [0.0, 0.0, -a * 3.2]);

    // 支撑腿内收承重 vs 放松腿微前迈屈膝
    if a > 0.0 {
        add_bone(pose, "upperLegL", [a * 2.0, a * 4.0, -a * 6.5]);
        add_bone(pose, "lowerLegL", [-a * 3.0, 0.0, 0.0]);
        add_bone(pose, "footL", [0.0, 0.0, a * 5.5]);

        add_bone(pose, "upperLegR", [-a * 14.0, -a * 6.0, -a * 5.0]);
        add_bone(pose, "lowerLegR", [a * 22.0, 0.0, 0.0]);
        add_bone(pose, "footR", [a * 8.0, 0.0, 0.0]);
    } else {
        let s = -a;
        add_bone(pose, "upperLegR", [s * 2.0, -s * 4.0, s * 6.5]);
        add_bone(pose, "lowerLegR", [-s * 3.0, 0.0, 0.0]);
        add_bone(pose, "footR", [0.0, 0.0, -s * 5.5]);

        add_bone(pose, "upperLegL", [-s * 14.0, s * 6.0, s * 5.0]);
        add_bone(pose, "lowerLegL", [s * 22.0, 0.0, 0.0]);
        add_bone(pose, "footL", [s * 8.0, 0.0, 0.0]);
    }
    pose.clamp_all();
}

/// 挺胸后仰 / 含胸前倾躯干联动（`amount ∈ [-1.0, 1.0]`：`+1.0` 挺胸舒展后仰，`-1.0` 含胸俯身前倾）
pub fn apply_torso_arch(pose: &mut AnimeCustomPose, base: &AnimeCustomPose, amount: f32) {
    let a = amount.clamp(-1.0, 1.0);
    *pose = base.clone();
    if a.abs() <= 1e-5 {
        pose.clamp_all();
        return;
    }

    pose.hips_offset[1] -= a.abs() * 0.014;
    pose.hips_offset[2] += a * 0.026;

    let add_bone = |p: &mut AnimeCustomPose, name: &str, d: [f32; 3]| {
        let cur = p.get_bone(name);
        p.set_bone(name, [cur[0] + d[0], cur[1] + d[1], cur[2] + d[2]]);
    };

    // rx < 0 为向后挺仰，rx > 0 为向前俯弯；双肩与大腿同步反向平衡保持重心稳固
    add_bone(pose, "hips", [-a * 10.0, 0.0, 0.0]);
    add_bone(pose, "spine", [-a * 15.0, 0.0, 0.0]);
    add_bone(pose, "chest", [-a * 18.0, 0.0, 0.0]);
    add_bone(pose, "shoulderL", [0.0, a * 8.0, 0.0]);
    add_bone(pose, "shoulderR", [0.0, -a * 8.0, 0.0]);
    add_bone(pose, "neck", [a * 9.0, 0.0, 0.0]);
    add_bone(pose, "head", [a * 6.0, 0.0, 0.0]);
    add_bone(pose, "upperLegL", [a * 8.5, 0.0, 0.0]);
    add_bone(pose, "upperLegR", [a * 8.5, 0.0, 0.0]);
    pose.clamp_all();
}

/// 一键自动贴地：调整 `pose.hips_offset[1]` 使当前姿态下最低脚底精准贴合地面 `y = 0.0`
pub fn apply_auto_ground(asset: &AnimePoseAsset, pose: &mut AnimeCustomPose) {
    let world_mats = asset.evaluate_world_matrices(pose);
    let lowest_y = asset.lowest_foot_world_y(&world_mats);
    if lowest_y.is_finite() {
        pose.hips_offset[1] = (pose.hips_offset[1] - lowest_y).clamp(-3.0, 3.0);
    }
}
