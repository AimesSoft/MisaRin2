use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::anime_pose::{
    AnimeCustomPose, AnimePoseAsset, anatomical_bone_quat, clamp_anatomical_bone_degs,
    quat_to_anatomical_bone_degs,
};

// ============================================================================
// 1. 7 个主控 IK 圆球手柄与四肢枚举
// ============================================================================

/// 视口中的 7 个主控 IK 拖拽圆球手柄
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimeIkHandle {
    /// 左手腕 (`handL`)
    LeftWrist,
    /// 右手腕 (`handR`)
    RightWrist,
    /// 左脚踝 (`footL`)
    LeftAnkle,
    /// 右脚踝 (`footR`)
    RightAnkle,
    /// 头部 (`head`)
    Head,
    /// 胸腔 (`chest`)
    Chest,
    /// 骨盆 (`hips`)
    Pelvis,
}

impl AnimeIkHandle {
    pub const ALL: [AnimeIkHandle; 7] = [
        Self::LeftWrist,
        Self::RightWrist,
        Self::LeftAnkle,
        Self::RightAnkle,
        Self::Head,
        Self::Chest,
        Self::Pelvis,
    ];

    #[inline]
    pub const fn bone_name(self) -> &'static str {
        match self {
            Self::LeftWrist => "handL",
            Self::RightWrist => "handR",
            Self::LeftAnkle => "footL",
            Self::RightAnkle => "footR",
            Self::Head => "head",
            Self::Chest => "chest",
            Self::Pelvis => "hips",
        }
    }

    #[inline]
    pub const fn bone_index(self) -> usize {
        match self {
            Self::Pelvis => 0,
            Self::Chest => 2,
            Self::Head => 4,
            Self::LeftWrist => 8,
            Self::RightWrist => 12,
            Self::LeftAnkle => 15,
            Self::RightAnkle => 18,
        }
    }

    #[inline]
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::LeftWrist => "左手腕 IK",
            Self::RightWrist => "右手腕 IK",
            Self::LeftAnkle => "左脚踝 IK",
            Self::RightAnkle => "右脚踝 IK",
            Self::Head => "头部朝向",
            Self::Chest => "胸腔摆动",
            Self::Pelvis => "骨盆重心",
        }
    }

    #[inline]
    pub const fn label_en(self) -> &'static str {
        match self {
            Self::LeftWrist => "Left Wrist IK",
            Self::RightWrist => "Right Wrist IK",
            Self::LeftAnkle => "Left Ankle IK",
            Self::RightAnkle => "Right Ankle IK",
            Self::Head => "Head Target",
            Self::Chest => "Chest Target",
            Self::Pelvis => "Pelvis Root",
        }
    }

    #[inline]
    pub const fn limb_kind(self) -> Option<AnimeLimbKind> {
        match self {
            Self::LeftWrist => Some(AnimeLimbKind::LeftArm),
            Self::RightWrist => Some(AnimeLimbKind::RightArm),
            Self::LeftAnkle => Some(AnimeLimbKind::LeftLeg),
            Self::RightAnkle => Some(AnimeLimbKind::RightLeg),
            Self::Head | Self::Chest | Self::Pelvis => None,
        }
    }

    #[inline]
    pub const fn mirror(self) -> Self {
        match self {
            Self::LeftWrist => Self::RightWrist,
            Self::RightWrist => Self::LeftWrist,
            Self::LeftAnkle => Self::RightAnkle,
            Self::RightAnkle => Self::LeftAnkle,
            other => other,
        }
    }

    #[inline]
    pub fn from_bone_index(bone_idx: usize) -> Option<Self> {
        match bone_idx {
            0 => Some(Self::Pelvis),
            2 => Some(Self::Chest),
            4 => Some(Self::Head),
            8 => Some(Self::LeftWrist),
            12 => Some(Self::RightWrist),
            15 => Some(Self::LeftAnkle),
            18 => Some(Self::RightAnkle),
            _ => None,
        }
    }

    #[inline]
    pub fn from_bone_name(name: &str) -> Option<Self> {
        AnimeCustomPose::bone_index(name).and_then(Self::from_bone_index)
    }
}

/// 四肢双骨解析 IK 链类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimeLimbKind {
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}

impl AnimeLimbKind {
    pub const ALL: [AnimeLimbKind; 4] =
        [Self::LeftArm, Self::RightArm, Self::LeftLeg, Self::RightLeg];

    /// 返回 `(锁骨可选名, 上段骨骼名, 中段铰链骨骼名, 末端骨骼名)`
    #[inline]
    pub const fn chain_bone_names(
        self,
    ) -> (
        Option<&'static str>,
        &'static str,
        &'static str,
        &'static str,
    ) {
        match self {
            Self::LeftArm => (Some("shoulderL"), "upperArmL", "lowerArmL", "handL"),
            Self::RightArm => (Some("shoulderR"), "upperArmR", "lowerArmR", "handR"),
            Self::LeftLeg => (None, "upperLegL", "lowerLegL", "footL"),
            Self::RightLeg => (None, "upperLegR", "lowerLegR", "footR"),
        }
    }

    #[inline]
    pub const fn is_arm(self) -> bool {
        matches!(self, Self::LeftArm | Self::RightArm)
    }

    #[inline]
    pub const fn is_left(self) -> bool {
        matches!(self, Self::LeftArm | Self::LeftLeg)
    }

    #[inline]
    pub const fn side_sign(self) -> f32 {
        if self.is_left() { 1.0 } else { -1.0 }
    }

    #[inline]
    pub const fn mirror(self) -> Self {
        match self {
            Self::LeftArm => Self::RightArm,
            Self::RightArm => Self::LeftArm,
            Self::LeftLeg => Self::RightLeg,
            Self::RightLeg => Self::LeftLeg,
        }
    }

    #[inline]
    pub const fn from_bone_index(bone_idx: usize) -> Option<Self> {
        match bone_idx {
            5..=8 => Some(Self::LeftArm),
            9..=12 => Some(Self::RightArm),
            13..=15 => Some(Self::LeftLeg),
            16..=18 => Some(Self::RightLeg),
            _ => None,
        }
    }

    #[inline]
    pub fn from_bone_name(name: &str) -> Option<Self> {
        AnimeCustomPose::bone_index(name).and_then(Self::from_bone_index)
    }
}

// ============================================================================
// 2. 双骨解析 IK（Two-Bone Analytical IK）、锁骨联动与肘/膝极向角（Pole Angle）
// ============================================================================

/// 计算节点 `node_idx` 的「世界<-中立」旋转增量 `W_i = Q_i * Q_{i,0}^-1`
#[inline]
pub(super) fn node_world_delta_quat(
    asset: &AnimePoseAsset,
    world_mats: &[Mat4],
    node_idx: usize,
) -> Quat {
    let q_posed = Quat::from_mat4(&world_mats[node_idx]).normalize();
    let q_neutral = asset.node_neutral_world_quat(node_idx);
    (q_posed * q_neutral.conjugate()).normalize()
}

/// 在上段父节点中立坐标系下，返回自然默认极向参考向量及伸直退化回退向量
#[inline]
pub(super) fn default_limb_pole_vectors(limb: AnimeLimbKind) -> (Vec3, Vec3, Vec3) {
    let s = limb.side_sign();
    if limb.is_arm() {
        // 手臂默认肘部朝后外下方 (-Z, ±X, -Y)，骨段完全伸直时弯曲凸出方向为 -Z
        (
            Vec3::new(0.42 * s, -0.45, -0.79).normalize(),
            Vec3::new(0.70 * s, 0.70, 0.0).normalize(),
            Vec3::NEG_Z,
        )
    } else {
        // 腿部默认膝部朝前微外方 (+Z, ±X)，骨段完全伸直时弯曲凸出方向为 +Z
        (
            Vec3::new(0.16 * s, 0.05, 0.985).normalize(),
            Vec3::Y,
            Vec3::Z,
        )
    }
}

#[inline]
pub(super) fn project_perp_unit(v: Vec3, axis_unit: Vec3, fallback: Vec3) -> Vec3 {
    let p = v - axis_unit * v.dot(axis_unit);
    if p.length_squared() > 1e-6 {
        p.normalize()
    } else {
        let fb = fallback - axis_unit * fallback.dot(axis_unit);
        if fb.length_squared() > 1e-6 {
            fb.normalize()
        } else {
            let alt = if axis_unit.x.abs() < 0.8 {
                Vec3::X
            } else {
                Vec3::Y
            };
            (alt - axis_unit * alt.dot(axis_unit)).normalize_or_zero()
        }
    }
}

#[inline]
pub(super) fn safe_rotation_arc(from_unit: Vec3, to_unit: Vec3, fallback_axis: Vec3) -> Quat {
    let d = from_unit.dot(to_unit);
    if d < -0.9999 {
        let ax = project_perp_unit(fallback_axis, from_unit, Vec3::Y);
        Quat::from_axis_angle(ax, std::f32::consts::PI)
    } else if d > 0.999999 {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_arc(from_unit, to_unit).normalize()
    }
}

/// 求解手臂或腿部的双骨解析 IK（含肩锁骨自然耸肩/前送联动、精确三维余弦-谐波铰链解算、极向角开合与手掌/脚掌自然朝向保持）。
pub fn solve_limb_two_bone_ik(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    limb: AnimeLimbKind,
    target_world_pos: Vec3,
    pole_angle_deg: f32,
) {
    solve_limb_two_bone_ik_internal(
        asset,
        pose,
        limb,
        target_world_pos,
        pole_angle_deg,
        true,
        None,
    );
}

pub(crate) fn solve_limb_two_bone_ik_internal(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    limb: AnimeLimbKind,
    target_world_pos: Vec3,
    pole_angle_deg: f32,
    drive_clavicle: bool,
    desired_end_world_rot: Option<Quat>,
) {
    let (collar_opt, upper_name, lower_name, end_name) = limb.chain_bone_names();
    let (Some(upper_ni), Some(lower_ni), Some(end_ni)) = (
        asset.find_node_index(upper_name),
        asset.find_node_index(lower_name),
        asset.find_node_index(end_name),
    ) else {
        return;
    };

    // 记录求解前的末端世界朝向（用于脚踝或手腕保持自然朝向不突兀翻折）
    let initial_mats = asset.evaluate_world_matrices(pose);
    let prev_end_world_rot = desired_end_world_rot.or_else(|| {
        initial_mats
            .get(end_ni)
            .map(|m| Quat::from_mat4(m).normalize())
    });

    // 1. 肩锁骨自然联动：当手腕目标高于肩关节或向内/向前大幅伸展时，驱动 shoulderL/R 约 15%-22% 仰角耸肩与前送
    if drive_clavicle {
        if let Some(collar_name) = collar_opt {
            if let (Some(collar_ni), Some(chest_ni)) = (
                asset.find_node_index(collar_name),
                asset.find_node_index("chest"),
            ) {
                let w_chest = node_world_delta_quat(asset, &initial_mats, chest_ni);
                let collar_pos = initial_mats[collar_ni].w_axis.truncate();
                let upper_neutral_off = asset.node_neutral_world_pos(upper_ni)
                    - asset.node_neutral_world_pos(collar_ni);
                let sh_anchor_local = upper_neutral_off;
                let target_in_chest = w_chest.conjugate().mul_vec3(target_world_pos - collar_pos);
                let reach_vec = target_in_chest - sh_anchor_local;
                let reach_len = reach_vec.length();
                if reach_len > 1e-4 {
                    let dir = reach_vec / reach_len;
                    let s = limb.side_sign();
                    let elev_deg = dir.y.clamp(-1.0, 1.0).asin().to_degrees();
                    let shrug = if elev_deg > -12.0 {
                        ((elev_deg + 12.0) * 0.19).clamp(0.0, 26.0)
                    } else {
                        ((elev_deg + 32.0).min(0.0) * 0.08).clamp(-6.0, 0.0)
                    };
                    let inward = (-s * dir.x).max(0.0);
                    let protract = (dir.z * 13.5 + inward * 11.5).clamp(-14.0, 20.0);
                    // 左锁骨：ry < 0 前送，rz > 0 耸肩；右锁骨镜像反号
                    pose.set_bone(collar_name, [0.0, -s * protract, s * shrug]);
                }
            }
        }
    }

    // 2. 重新评估上段父节点世界变换与上段根关节世界位置
    let mats_after_collar = asset.evaluate_world_matrices(pose);
    let root_world = mats_after_collar[upper_ni].w_axis.truncate();
    let parent_world_delta = asset
        .node_parent_index(upper_ni)
        .map(|pi| node_world_delta_quat(asset, &mats_after_collar, pi))
        .unwrap_or(Quat::IDENTITY);

    // 中立空间下的精确两段骨向量（完整保留绑定模型原有的细微生理预弯偏移，实现零毫米长度误差）
    let p0_upper = asset.node_neutral_world_pos(upper_ni);
    let p0_lower = asset.node_neutral_world_pos(lower_ni);
    let p0_end = asset.node_neutral_world_pos(end_ni);
    let v1_0 = p0_lower - p0_upper;
    let v2_0 = p0_end - p0_lower;
    if v1_0.length_squared() < 1e-8 || v2_0.length_squared() < 1e-8 {
        return;
    }

    // 保留小臂原有旋前/旋后 Twist 分量（膝关节为纯 1-DOF，ry = 0）
    let cur_lower_degs = pose.get_bone(lower_name);
    let lower_twist_deg = if limb.is_arm() {
        cur_lower_degs[1].clamp(-85.0, 85.0)
    } else {
        0.0
    };
    let v2_twisted = Quat::from_rotation_y(lower_twist_deg.to_radians()).mul_vec3(v2_0);

    // 3. 三维精确余弦-谐波定理求解肘/膝单轴铰链角 rx：
    //    ||v1_0 + Rx(theta) * v2_twisted||^2 = C + A cos(theta) + B sin(theta) = D^2
    let target_vec_world = target_world_pos - root_world;
    let target_vec_n = parent_world_delta.conjugate().mul_vec3(target_vec_world);
    let dist_sq = target_vec_n.length_squared();
    if dist_sq < 1e-8 {
        return;
    }

    let c_term = v1_0.length_squared() + v2_twisted.length_squared() + 2.0 * v1_0.x * v2_twisted.x;
    let a_term = 2.0 * (v1_0.y * v2_twisted.y + v1_0.z * v2_twisted.z);
    let b_term = 2.0 * (v1_0.z * v2_twisted.y - v1_0.y * v2_twisted.z);
    let r_amp = a_term.hypot(b_term).max(1e-7);
    let phi = b_term.atan2(a_term);

    let cos_arg = ((dist_sq - c_term) / r_amp).clamp(-1.0, 1.0);
    let alpha = cos_arg.acos(); // [0, PI]

    let hinge_rx_deg = if limb.is_arm() {
        // 肘关节合法屈伸域 [-145°, 0°]
        (phi - alpha).to_degrees().clamp(-145.0, 0.0)
    } else {
        // 膝关节合法屈伸域 [0°, 145°]
        (phi + alpha).to_degrees().clamp(0.0, 145.0)
    };
    let lower_degs = clamp_anatomical_bone_degs(lower_name, [hinge_rx_deg, lower_twist_deg, 0.0]);
    pose.set_bone(lower_name, lower_degs);

    // 4. 根据弯曲后的链向量 r_n 与 pole_angle_deg 求解上段（大臂/大腿）的三维旋转
    let delta_lower = anatomical_bone_quat(lower_name, lower_degs);
    let r_n = v1_0 + delta_lower.mul_vec3(v2_0);
    let r_len = r_n.length();
    if r_len < 1e-6 {
        return;
    }
    let r_hat = r_n / r_len;
    let d_hat = target_vec_n.normalize();

    let (pole_def, pole_fb, natural_bend_n) = default_limb_pole_vectors(limb);
    let s1 = safe_rotation_arc(r_hat, d_hat, pole_def);

    // 当前 s1 摆动后的肘/膝法平面凸出方向（在近似伸直时平滑过渡到解剖弯曲轴，消除 0° 奇点抖动）
    let mid_after_s1 = s1.mul_vec3(v1_0);
    let mid_perp = mid_after_s1 - d_hat * d_hat.dot(mid_after_s1);
    let bend_fallback = s1.mul_vec3(natural_bend_n);
    let cur_pole_dir = if mid_perp.length_squared() > 1e-5 {
        mid_perp.normalize()
    } else {
        project_perp_unit(bend_fallback, d_hat, pole_fb)
    };

    // 默认极向量投影到垂直于 d_hat 的平面，并绕 (side_sign * d_hat) 旋转 pole_angle_deg（左右严格镜像对称）
    let base_pole_dir = project_perp_unit(pole_def, d_hat, pole_fb);
    let pole_rad = pole_angle_deg.clamp(-120.0, 120.0).to_radians();
    let pole_rot = Quat::from_axis_angle(d_hat * limb.side_sign(), pole_rad);
    let desired_pole_dir = (pole_rot * base_pole_dir).normalize_or_zero();

    let s2 = safe_rotation_arc(cur_pole_dir, desired_pole_dir, d_hat);
    let delta_upper = (s2 * s1).normalize();
    let upper_degs = quat_to_anatomical_bone_degs(upper_name, delta_upper);
    pose.set_bone(upper_name, upper_degs);

    // 5. 保持末端（脚掌/手掌）自然朝向不突兀翻折
    if let Some(target_end_world_q) = prev_end_world_rot {
        let mats_after_limb = asset.evaluate_world_matrices(pose);
        let w_lower = node_world_delta_quat(asset, &mats_after_limb, lower_ni);
        let q_end_neutral = asset.node_neutral_world_quat(end_ni);
        let desired_end_world_delta = (target_end_world_q * q_end_neutral.conjugate()).normalize();
        let raw_delta_end = (w_lower.conjugate() * desired_end_world_delta).normalize();
        if !limb.is_arm() {
            // 脚踝：保持鞋底相对地面/目标旋转平稳贴合（下蹲时自动背屈勾脚、跳跃时保持绷脚）
            let foot_degs = quat_to_anatomical_bone_degs(end_name, raw_delta_end);
            pose.set_bone(end_name, foot_degs);
        } else {
            // 手腕：在小臂跟随与原手掌空间朝向之间做柔和阻尼融合，避免手腕折成死角
            let cur_hand_q = anatomical_bone_quat(end_name, pose.get_bone(end_name));
            let blended = cur_hand_q.slerp(raw_delta_end, 0.35).normalize();
            let hand_degs = quat_to_anatomical_bone_degs(end_name, blended);
            pose.set_bone(end_name, hand_degs);
        }
    }
}

/// 反解当前姿态下指定肢体的肘部/膝部极向开合角（度，`[-120.0, 120.0]`）
pub fn compute_limb_pole_angle_deg(
    asset: &AnimePoseAsset,
    pose: &AnimeCustomPose,
    limb: AnimeLimbKind,
) -> f32 {
    let (_, upper_name, lower_name, end_name) = limb.chain_bone_names();
    let (Some(upper_ni), Some(lower_ni), Some(end_ni)) = (
        asset.find_node_index(upper_name),
        asset.find_node_index(lower_name),
        asset.find_node_index(end_name),
    ) else {
        return 0.0;
    };

    let world_mats = asset.evaluate_world_matrices(pose);
    let p_root = world_mats[upper_ni].w_axis.truncate();
    let p_mid = world_mats[lower_ni].w_axis.truncate();
    let p_end = world_mats[end_ni].w_axis.truncate();

    let parent_world_delta = asset
        .node_parent_index(upper_ni)
        .map(|pi| node_world_delta_quat(asset, &world_mats, pi))
        .unwrap_or(Quat::IDENTITY);
    let inv_parent = parent_world_delta.conjugate();

    let d_n = inv_parent.mul_vec3(p_end - p_root);
    if d_n.length_squared() < 1e-8 {
        return 0.0;
    }
    let d_hat = d_n.normalize();

    let (pole_def, pole_fb, natural_bend_n) = default_limb_pole_vectors(limb);
    let base_pole_dir = project_perp_unit(pole_def, d_hat, pole_fb);

    let m_n = inv_parent.mul_vec3(p_mid - p_root);
    let m_perp = m_n - d_hat * d_hat.dot(m_n);
    let actual_pole_dir = if m_perp.length_squared() > 1e-5 {
        m_perp.normalize()
    } else {
        let w_upper = node_world_delta_quat(asset, &world_mats, upper_ni);
        let bend_n = inv_parent.mul_vec3(w_upper.mul_vec3(natural_bend_n));
        project_perp_unit(bend_n, d_hat, pole_fb)
    };

    let axis = d_hat * limb.side_sign();
    let sin_a = axis.cross(base_pole_dir).dot(actual_pole_dir);
    let cos_a = base_pole_dir.dot(actual_pole_dir);
    sin_a.atan2(cos_a).to_degrees().clamp(-120.0, 120.0)
}

/// 固定当前手腕/脚踝末端世界位置不动，按给定极向角 `pole_deg ∈ [-120°, 120°]` 沿圆弧旋转肘部/膝部开合方向
pub fn set_limb_pole_angle_deg(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    limb: AnimeLimbKind,
    pole_deg: f32,
) {
    let (_, _, _, end_name) = limb.chain_bone_names();
    let world_mats = asset.evaluate_world_matrices(pose);
    let Some(end_pos) = asset.bone_world_position(&world_mats, end_name) else {
        return;
    };
    let end_rot = asset.bone_world_rotation(&world_mats, end_name);
    // 调节纯极向角时不改动锁骨，使上段根关节与末端腕/踝严格钉死
    solve_limb_two_bone_ik_internal(
        asset,
        pose,
        limb,
        end_pos,
        pole_deg.clamp(-120.0, 120.0),
        false,
        end_rot,
    );
}
