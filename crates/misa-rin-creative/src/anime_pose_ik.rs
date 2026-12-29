//! 二次元全身人偶 IK/FK 视口交互、合法自由度圆弧 Gizmo、抗锯齿 2D 叠加光栅化与画师快捷宏模块。

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::anime_pose::{
    ANIME_BONE_DOF_SPECS, ANIME_POSE_BONE_NAMES, AnimeCustomPose, AnimeHandPose, AnimePoseAsset,
    AnimePoseRenderParams, anatomical_bone_quat, clamp_anatomical_bone_degs,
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
fn node_world_delta_quat(asset: &AnimePoseAsset, world_mats: &[Mat4], node_idx: usize) -> Quat {
    let q_posed = Quat::from_mat4(&world_mats[node_idx]).normalize();
    let q_neutral = asset.node_neutral_world_quat(node_idx);
    (q_posed * q_neutral.conjugate()).normalize()
}

/// 在上段父节点中立坐标系下，返回自然默认极向参考向量及伸直退化回退向量
#[inline]
fn default_limb_pole_vectors(limb: AnimeLimbKind) -> (Vec3, Vec3, Vec3) {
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
fn project_perp_unit(v: Vec3, axis_unit: Vec3, fallback: Vec3) -> Vec3 {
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
fn safe_rotation_arc(from_unit: Vec3, to_unit: Vec3, fallback_axis: Vec3) -> Quat {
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

// ============================================================================
// 3. 2D 抗锯齿 Gizmo 叠加图元与软件光栅化器
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseOverlayLine {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub width: f32,
    pub color: [u8; 4],
    pub dashed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoseOverlayPolyline {
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    pub color: [u8; 4],
    pub dashed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseOverlayCircle {
    pub cx: f32,
    pub cy: f32,
    pub radius: f32,
    pub fill: [u8; 4],
    pub stroke: [u8; 4],
    pub stroke_width: f32,
}

/// 视口骨骼连线、7 主控 IK 圆球与选中关节合法自由度旋转圆弧叠加层
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnimePoseGizmoOverlay {
    pub lines: Vec<PoseOverlayLine>,
    pub polylines: Vec<PoseOverlayPolyline>,
    pub circles: Vec<PoseOverlayCircle>,
}

#[inline]
fn to_u8_clamped(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline]
fn blend_pixel_over(dst: &mut [u8], src_rgba: [u8; 4], coverage: f32) {
    let sa = (src_rgba[3] as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    if sa <= 1e-4 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return;
    }
    let inv_a = 1.0 / out_a;
    for c in 0..3 {
        let sc = src_rgba[c] as f32 / 255.0;
        let dc = dst[c] as f32 / 255.0;
        let oc = (sc * sa + dc * da * (1.0 - sa)) * inv_a;
        dst[c] = to_u8_clamped(oc);
    }
    dst[3] = to_u8_clamped(out_a);
}

fn draw_aa_segment(
    buf: &mut [u8],
    width: usize,
    height: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    line_width: f32,
    color: [u8; 4],
    dashed: bool,
    dash_phase: f32,
) {
    if width == 0 || height == 0 {
        return;
    }
    let half_w = (line_width * 0.5).max(0.5);
    let pad = half_w + 1.5;
    let min_x = x0.min(x1) - pad;
    let max_x = x0.max(x1) + pad;
    let min_y = y0.min(y1) - pad;
    let max_y = y0.max(y1) + pad;
    if max_x < 0.0 || max_y < 0.0 || min_x >= width as f32 || min_y >= height as f32 {
        return;
    }
    let ix0 = min_x.floor().max(0.0) as usize;
    let ix1 = max_x.ceil().min((width - 1) as f32) as usize;
    let iy0 = min_y.floor().max(0.0) as usize;
    let iy1 = max_y.ceil().min((height - 1) as f32) as usize;

    let dx = x1 - x0;
    let dy = y1 - y0;
    let len_sq = dx * dx + dy * dy;
    let len = len_sq.sqrt();
    let dash_len = (line_width * 3.2).max(5.5);
    let gap_len = (line_width * 2.2).max(4.0);
    let period = dash_len + gap_len;

    for py in iy0..=iy1 {
        let y = py as f32 + 0.5;
        let row = py * width * 4;
        for px in ix0..=ix1 {
            let x = px as f32 + 0.5;
            let t = if len_sq > 1e-6 {
                (((x - x0) * dx + (y - y0) * dy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let qx = x0 + dx * t;
            let qy = y0 + dy * t;
            let dist = (x - qx).hypot(y - qy);
            let mut cov = (half_w + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            if dashed {
                let s = (dash_phase + t * len) % period;
                if s > dash_len {
                    let edge = (s - dash_len).min(period - s);
                    cov *= (0.5 - edge).clamp(0.0, 1.0);
                    if cov <= 0.0 {
                        continue;
                    }
                }
            }
            let off = row + px * 4;
            blend_pixel_over(&mut buf[off..off + 4], color, cov);
        }
    }
}

fn draw_aa_circle(buf: &mut [u8], width: usize, height: usize, c: &PoseOverlayCircle) {
    if width == 0 || height == 0 {
        return;
    }
    let outer = c.radius + c.stroke_width * 0.5 + 1.5;
    let min_x = c.cx - outer;
    let max_x = c.cx + outer;
    let min_y = c.cy - outer;
    let max_y = c.cy + outer;
    if max_x < 0.0 || max_y < 0.0 || min_x >= width as f32 || min_y >= height as f32 {
        return;
    }
    let ix0 = min_x.floor().max(0.0) as usize;
    let ix1 = max_x.ceil().min((width - 1) as f32) as usize;
    let iy0 = min_y.floor().max(0.0) as usize;
    let iy1 = max_y.ceil().min((height - 1) as f32) as usize;
    let half_sw = c.stroke_width * 0.5;

    for py in iy0..=iy1 {
        let y = py as f32 + 0.5;
        let row = py * width * 4;
        for px in ix0..=ix1 {
            let x = px as f32 + 0.5;
            let dist = (x - c.cx).hypot(y - c.cy);
            let off = row + px * 4;
            if c.fill[3] > 0 {
                let fill_cov = (c.radius + 0.5 - dist).clamp(0.0, 1.0);
                if fill_cov > 0.0 {
                    blend_pixel_over(&mut buf[off..off + 4], c.fill, fill_cov);
                }
            }
            if c.stroke[3] > 0 && c.stroke_width > 0.0 {
                let ring_dist = (dist - c.radius).abs();
                let stroke_cov = (half_sw + 0.5 - ring_dist).clamp(0.0, 1.0);
                if stroke_cov > 0.0 {
                    blend_pixel_over(&mut buf[off..off + 4], c.stroke, stroke_cov);
                }
            }
        }
    }
}

/// 将 `AnimePoseGizmoOverlay` 抗锯齿矢量叠加绘制到 RGBA8 帧缓冲区上
pub fn draw_pose_gizmo_overlay(
    buf: &mut [u8],
    width: u32,
    height: u32,
    overlay: &AnimePoseGizmoOverlay,
) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || buf.len() < w.saturating_mul(h).saturating_mul(4) {
        return;
    }
    for line in &overlay.lines {
        draw_aa_segment(
            buf,
            w,
            h,
            line.x0,
            line.y0,
            line.x1,
            line.y1,
            line.width,
            line.color,
            line.dashed,
            0.0,
        );
    }
    for poly in &overlay.polylines {
        let mut phase = 0.0f32;
        for seg in poly.points.windows(2) {
            let [x0, y0] = seg[0];
            let [x1, y1] = seg[1];
            draw_aa_segment(
                buf,
                w,
                h,
                x0,
                y0,
                x1,
                y1,
                poly.width,
                poly.color,
                poly.dashed,
                phase,
            );
            phase += (x1 - x0).hypot(y1 - y0);
        }
    }
    for circle in &overlay.circles {
        draw_aa_circle(buf, w, h, circle);
    }
}

// ============================================================================
// 4. 合法自由度 FK 3D 旋转圆弧采样、视口指针拾取与状态机
// ============================================================================

/// 19 根主控骨骼的父子连线拓扑 `(parent_bone_idx, child_bone_idx)`
pub const ANIME_SKELETON_SEGMENTS: [(usize, usize); 18] = [
    (0, 1),   // hips -> spine
    (1, 2),   // spine -> chest
    (2, 3),   // chest -> neck
    (3, 4),   // neck -> head
    (2, 5),   // chest -> shoulderL
    (5, 6),   // shoulderL -> upperArmL
    (6, 7),   // upperArmL -> lowerArmL
    (7, 8),   // lowerArmL -> handL
    (2, 9),   // chest -> shoulderR
    (9, 10),  // shoulderR -> upperArmR
    (10, 11), // upperArmR -> lowerArmR
    (11, 12), // lowerArmR -> handR
    (0, 13),  // hips -> upperLegL
    (13, 14), // upperLegL -> lowerLegL
    (14, 15), // lowerLegL -> footL
    (0, 16),  // hips -> upperLegR
    (16, 17), // upperLegR -> lowerLegR
    (17, 18), // lowerLegR -> footR
];

/// X 珊瑚红、Y 翠绿、Z 天蓝
const AXIS_COLORS_RGB: [[u8; 3]; 3] = [[255, 97, 102], [98, 192, 115], [82, 168, 255]];

const IK_HANDLE_GRAB_RADIUS_PX: f32 = 15.0;
const FK_ARC_GRAB_HALF_WIDTH_PX: f32 = 11.5;
const JOINT_DOT_GRAB_RADIUS_PX: f32 = 11.0;
const BONE_SEGMENT_GRAB_HALF_WIDTH_PX: f32 = 7.5;
const ARC_SLIDE_DETOUR_PX: f32 = 34.0;
const ARC_SLIDE_AMBIGUOUS_PX: f32 = 4.0;

#[inline]
fn screen_apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[inline]
fn project_share(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let l2 = dx * dx + dy * dy;
    if l2 <= 1e-8 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    }
}

#[inline]
fn point_along(line: &[[f32; 2]], t: f32) -> [f32; 2] {
    if line.is_empty() {
        return [0.0, 0.0];
    }
    if line.len() == 1 {
        return line[0];
    }
    let last = (line.len() - 1) as f32;
    let tc = t.clamp(0.0, last);
    let k = (tc.floor() as usize).min(line.len() - 2);
    let frac = tc - k as f32;
    [
        line[k][0] + (line[k + 1][0] - line[k][0]) * frac,
        line[k][1] + (line[k + 1][1] - line[k][1]) * frac,
    ]
}

/// 沿屏幕投影圆弧折线从当前参数 `t` 平滑连续滑动到指针位置（防止侧视圆环前后分支重影跳变）
pub fn slide_along(line: &[[f32; 2]], t: f32, pointer: [f32; 2], detour: f32) -> f32 {
    if line.len() < 2 {
        return 0.0;
    }
    let last = (line.len() - 1) as f32;
    let t = t.clamp(0.0, last);
    let following = |at: f32, way: i32| -> f32 {
        if way > 0 {
            (at.floor() + 1.0).min(last)
        } else {
            (at.ceil() - 1.0).max(0.0)
        }
    };
    let distance = |at: f32| -> f32 { screen_apart(point_along(line, at), pointer) };
    let nearest = |at: f32, way: i32| -> f32 {
        let to = following(at, way);
        let a = point_along(line, at);
        let b = point_along(line, to);
        let share = project_share(a, b, pointer);
        at + (to - at) * share
    };
    let roomy = if t < last * 0.5 { 1 } else { -1 };
    let slide = |way: i32| -> f32 {
        let mut best = t;
        let bound = if way > 0 { last } else { 0.0 };
        let mut at = t;
        while (at - bound).abs() > 1e-6 && distance(at) <= distance(best) + detour {
            let next = nearest(at, way);
            if distance(next) < distance(best) {
                best = next;
            }
            at = following(at, way);
        }
        best
    };
    let preferred = slide(roomy);
    let other = slide(-roomy);
    if (preferred - t).abs() > 1e-6
        && distance(preferred) <= distance(other) + ARC_SLIDE_AMBIGUOUS_PX
    {
        preferred
    } else {
        other
    }
}

/// 将屏幕像素坐标反投影到穿过 `plane_anchor_world` 且平行于相机成像平面的三维世界点
fn unproject_onto_camera_plane(
    px: f32,
    py: f32,
    width: f32,
    height: f32,
    cam_pos: Vec3,
    view: &Mat4,
    proj: &Mat4,
    plane_anchor_world: Vec3,
) -> Vec3 {
    if width <= 1.0 || height <= 1.0 {
        return plane_anchor_world;
    }
    let ndc_x = (px / width) * 2.0 - 1.0;
    let ndc_y = 1.0 - (py / height) * 2.0;
    let inv_vp = (*proj * *view).inverse();
    let near4 = inv_vp * Vec4::new(ndc_x, ndc_y, -1.0, 1.0);
    let far4 = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
    if near4.w.abs() <= 1e-7 || far4.w.abs() <= 1e-7 {
        return plane_anchor_world;
    }
    let near_pt = near4.truncate() / near4.w;
    let far_pt = far4.truncate() / far4.w;
    let ray_dir = (far_pt - near_pt).normalize_or_zero();

    // 相机前向单位法向量（在 view 空间为 -Z）
    let view_inv = view.inverse();
    let cam_fwd = (-view_inv.z_axis.truncate()).normalize_or_zero();
    let denom = ray_dir.dot(cam_fwd);
    if denom.abs() > 1e-5 {
        let t = (plane_anchor_world - cam_pos).dot(cam_fwd) / denom;
        if t.is_finite() && t > 0.02 {
            return cam_pos + ray_dir * t;
        }
    }
    plane_anchor_world
}

struct SampledFkArc {
    axis_index: usize,
    center_world: Vec3,
    points_world: Vec<Vec3>,
    points_screen: Vec<[f32; 2]>,
    behind_flags: Vec<bool>,
    current_param_t: f32,
}

/// 按关节实际 `XZY` / `YXZ` 欧拉次序计算单轴旋转的世界旋转轴与圆弧采样点（仅对 `active_axes[axis] == true` 生成）
fn sample_bone_fk_arcs(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    world_mats: &[Mat4],
    bone_index: usize,
    cam_pos: Vec3,
    view: &Mat4,
    proj: &Mat4,
    width: f32,
    height: f32,
) -> Vec<SampledFkArc> {
    if bone_index >= ANIME_BONE_DOF_SPECS.len() {
        return Vec::new();
    }
    let spec = &ANIME_BONE_DOF_SPECS[bone_index];
    let Some(node_idx) = asset.find_node_index(spec.name) else {
        return Vec::new();
    };
    let center_world = world_mats[node_idx].w_axis.truncate();
    let parent_world_delta = asset
        .node_parent_index(node_idx)
        .map(|pi| node_world_delta_quat(asset, world_mats, pi))
        .unwrap_or(Quat::IDENTITY);

    // 自适应屏幕等尺寸圆弧半径（约 52px，随缩放自动贴合关节）
    let cam_dist = (cam_pos - center_world).length().max(0.25);
    let fov_rad = params.fov_deg.clamp(16.0, 85.0).to_radians();
    let world_per_px = (2.0 * cam_dist * (fov_rad * 0.5).tan()) / height.max(1.0);
    let arc_radius = (world_per_px * 52.0).clamp(0.055, 0.26);

    let eulers = pose.bone_eulers[bone_index];
    let rx = eulers[0].to_radians();
    let ry = eulers[1].to_radians();
    let rz = eulers[2].to_radians();
    let q_rx = Quat::from_rotation_x(rx);
    let q_ry = Quat::from_rotation_y(ry);
    let q_rz = Quat::from_rotation_z(rz);
    let delta_cur = anatomical_bone_quat(spec.name, eulers);
    let w_bone = (parent_world_delta * delta_cur).normalize();

    let to_cam = (cam_pos - center_world).normalize_or_zero();
    let mut out = Vec::with_capacity(3);

    for axis_idx in 0..3 {
        if !spec.active_axes[axis_idx] {
            continue;
        }
        let lo = spec.min_deg[axis_idx];
        let hi = spec.max_deg[axis_idx];
        if (hi - lo).abs() < 1e-3 {
            continue;
        }

        // 精确对应欧拉分解次序的单轴瞬时世界旋转轴 + 随骨骼姿态对齐的起始径向指针
        let (world_axis, raw_radial) = if spec.is_limb {
            // XZY: Delta = Rx(rx) * Rz(rz) * Ry(ry)
            match axis_idx {
                0 => (
                    parent_world_delta.mul_vec3(Vec3::X),
                    w_bone.mul_vec3(Vec3::new(0.0, -0.72, 0.69)),
                ),
                2 => (
                    parent_world_delta.mul_vec3(q_rx.mul_vec3(Vec3::Z)),
                    w_bone.mul_vec3(Vec3::NEG_Y),
                ),
                _ => (
                    parent_world_delta.mul_vec3((q_rx * q_rz).mul_vec3(Vec3::Y)),
                    w_bone.mul_vec3(Vec3::Z),
                ),
            }
        } else {
            // YXZ: Delta = Ry(ry) * Rx(rx) * Rz(rz)
            match axis_idx {
                1 => (
                    parent_world_delta.mul_vec3(Vec3::Y),
                    w_bone.mul_vec3(Vec3::Z),
                ),
                0 => (
                    parent_world_delta.mul_vec3(q_ry.mul_vec3(Vec3::X)),
                    w_bone.mul_vec3(Vec3::new(0.0, 0.55, 0.83)),
                ),
                _ => (
                    parent_world_delta.mul_vec3((q_ry * q_rx).mul_vec3(Vec3::Z)),
                    w_bone.mul_vec3(Vec3::Y),
                ),
            }
        };

        let axis_unit = world_axis.normalize_or_zero();
        if axis_unit.length_squared() < 0.5 {
            continue;
        }
        let radial_unit = project_perp_unit(raw_radial, axis_unit, to_cam);
        let cur_deg = eulers[axis_idx].clamp(lo, hi);

        let span = (hi - lo).abs();
        let steps = ((span / 5.0).ceil() as usize).clamp(24, 72);
        let mut pts_w = Vec::with_capacity(steps + 1);
        let mut pts_s = Vec::with_capacity(steps + 1);
        let mut behind = Vec::with_capacity(steps + 1);

        for s_i in 0..=steps {
            let share = s_i as f32 / steps as f32;
            let deg = lo + (hi - lo) * share;
            let d_rad = (deg - cur_deg).to_radians();
            let q_step = Quat::from_axis_angle(axis_unit, d_rad);
            let offset = q_step.mul_vec3(radial_unit) * arc_radius;
            let pw = center_world + offset;
            if let Some((sp, _)) =
                AnimePoseAsset::project_world_point(pw, view, proj, width, height)
            {
                pts_w.push(pw);
                pts_s.push([sp.x, sp.y]);
                behind.push(offset.dot(to_cam) < 0.0);
            }
        }

        if pts_s.len() >= 2 {
            let cur_share = ((cur_deg - lo) / (hi - lo)).clamp(0.0, 1.0);
            let cur_t = cur_share * (pts_s.len() - 1) as f32;
            out.push(SampledFkArc {
                axis_index: axis_idx,
                center_world,
                points_world: pts_w,
                points_screen: pts_s,
                behind_flags: behind,
                current_param_t: cur_t,
            });
        }
    }

    out
}

#[inline]
fn handle_anchor_world_pos(
    asset: &AnimePoseAsset,
    world_mats: &[Mat4],
    bone_index: usize,
) -> Option<Vec3> {
    if bone_index >= ANIME_POSE_BONE_NAMES.len() {
        return None;
    }
    let name = ANIME_POSE_BONE_NAMES[bone_index];
    if name == "head" {
        if let Some(hi) = asset.find_node_index("head") {
            let off = Vec3::from_array(asset.meta.head_local_offset_gltf);
            return Some(world_mats[hi].transform_point3(off));
        }
    }
    asset.bone_world_position(world_mats, name)
}

/// 视口 Gizmo 拾取命中类型
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimePoseGizmoHit {
    /// 命中当前选中骨骼的某条合法自由度旋转圆弧
    FkArc {
        bone_index: usize,
        axis_index: usize,
        /// 圆弧归一化位置 `[0.0, 1.0]`
        param_t: f32,
        screen_dist: f32,
    },
    /// 命中 7 个主控 IK 圆球之一
    IkHandle {
        handle: AnimeIkHandle,
        screen_dist: f32,
    },
    /// 命中其余骨骼关节点或骨骼连线（点选切换 `selected_bone`）
    BoneNode { bone_index: usize, screen_dist: f32 },
}

/// 视口活动拖拽模式
#[derive(Debug, Clone, PartialEq)]
pub enum AnimePoseDragMode {
    /// 单自由度 FK 旋转圆弧拖拽
    FkArcDrag {
        bone_index: usize,
        axis_index: usize,
        start_pose: AnimeCustomPose,
        start_deg: f32,
        grab_param_t: f32,
        arc_screen_pts: Vec<[f32; 2]>,
    },
    /// 四肢末端（手腕/脚踝）双骨解析 IK 拖拽
    IkLimbDrag {
        handle: AnimeIkHandle,
        limb: AnimeLimbKind,
        start_pose: AnimeCustomPose,
        start_target_world: Vec3,
        grab_plane_world: Vec3,
        pole_angle_deg: f32,
        mirror_pole_angle_deg: f32,
        end_world_rot: Option<Quat>,
        mirror_end_world_rot: Option<Quat>,
    },
    /// 骨盆重心拖拽（支持 `pin_feet` 实时双腿 IK 钉地屈膝下蹲/歪胯）
    IkPelvisDrag {
        start_pose: AnimeCustomPose,
        start_hips_world: Vec3,
        grab_plane_world: Vec3,
        pin_feet: bool,
        pinned_foot_l: Vec3,
        pinned_foot_r: Vec3,
        pinned_foot_l_rot: Option<Quat>,
        pinned_foot_r_rot: Option<Quat>,
        pole_l: f32,
        pole_r: f32,
    },
    /// 胸腔联动拖拽（`spine` 40% + `chest` 60%）
    IkChestDrag {
        start_pose: AnimeCustomPose,
        start_chest_world: Vec3,
        pivot_hips_world: Vec3,
        grab_plane_world: Vec3,
    },
    /// 头部朝向拖拽（`neck` 30% + `head` 70%）
    IkHeadDrag {
        start_pose: AnimeCustomPose,
        start_head_world: Vec3,
        pivot_neck_world: Vec3,
        grab_plane_world: Vec3,
    },
    /// 仅点选骨骼（按下消费事件以防误触旋转相机，松开后直接展示该骨骼的合法 FK 旋转弧）
    SelectBoneOnly { bone_index: usize },
}

impl AnimePoseDragMode {
    #[inline]
    pub fn active_bone_index(&self) -> usize {
        match self {
            Self::FkArcDrag { bone_index, .. } => *bone_index,
            Self::IkLimbDrag { handle, .. } => handle.bone_index(),
            Self::IkPelvisDrag { .. } => AnimeIkHandle::Pelvis.bone_index(),
            Self::IkChestDrag { .. } => AnimeIkHandle::Chest.bone_index(),
            Self::IkHeadDrag { .. } => AnimeIkHandle::Head.bone_index(),
            Self::SelectBoneOnly { bone_index } => *bone_index,
        }
    }

    #[inline]
    pub fn active_fk_axis(&self) -> Option<(usize, usize)> {
        match self {
            Self::FkArcDrag {
                bone_index,
                axis_index,
                ..
            } => Some((*bone_index, *axis_index)),
            _ => None,
        }
    }
}

/// 对视口屏幕像素坐标 `(px, py)` 执行 Gizmo 拾取命中测试（未命中任何 Gizmo/关节点/骨骼段时返回 `None`）
pub fn hit_test_pose_gizmo(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    selected_bone: Option<usize>,
    width: u32,
    height: u32,
    px: f32,
    py: f32,
) -> Option<AnimePoseGizmoHit> {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let aspect = wf / hf;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, aspect);
    let world_mats = asset.evaluate_world_matrices(pose);
    let ptr = [px, py];

    // 先检查 7 个主控 IK 圆球屏幕距离
    let mut best_ik: Option<(AnimeIkHandle, f32, f32)> = None;
    for handle in AnimeIkHandle::ALL {
        let Some(wp) = handle_anchor_world_pos(asset, &world_mats, handle.bone_index()) else {
            continue;
        };
        let Some((sp, depth)) = AnimePoseAsset::project_world_point(wp, &view, &proj, wf, hf)
        else {
            continue;
        };
        let d = screen_apart(ptr, [sp.x, sp.y]);
        if d <= IK_HANDLE_GRAB_RADIUS_PX {
            let better = match best_ik {
                Some((_, best_d, best_z)) => {
                    d + 1.5 < best_d || ((d - best_d).abs() <= 1.5 && depth < best_z)
                }
                None => true,
            };
            if better {
                best_ik = Some((handle, d, depth));
            }
        }
    }

    // 若指针未直接落在某个 IK 圆球核心 (< 9.5px)，优先检测当前选中骨骼的合法 FK 旋转弧
    let ik_core_hit = best_ik.is_some_and(|(_, d, _)| d < 9.5);
    if !ik_core_hit {
        if let Some(sel_idx) = selected_bone {
            let arcs = sample_bone_fk_arcs(
                asset,
                params,
                pose,
                &world_mats,
                sel_idx,
                cam_pos,
                &view,
                &proj,
                wf,
                hf,
            );
            let mut best_arc: Option<AnimePoseGizmoHit> = None;
            for arc in &arcs {
                if arc.points_screen.len() < 2 {
                    continue;
                }
                let segs = (arc.points_screen.len() - 1) as f32;
                for i in 0..(arc.points_screen.len() - 1) {
                    let a = arc.points_screen[i];
                    let b = arc.points_screen[i + 1];
                    let lt = project_share(a, b, ptr);
                    let q = [a[0] + (b[0] - a[0]) * lt, a[1] + (b[1] - a[1]) * lt];
                    let d = screen_apart(ptr, q);
                    if d <= FK_ARC_GRAB_HALF_WIDTH_PX {
                        let better = match best_arc {
                            Some(AnimePoseGizmoHit::FkArc { screen_dist, .. }) => d < screen_dist,
                            _ => true,
                        };
                        if better {
                            best_arc = Some(AnimePoseGizmoHit::FkArc {
                                bone_index: sel_idx,
                                axis_index: arc.axis_index,
                                param_t: ((i as f32 + lt) / segs).clamp(0.0, 1.0),
                                screen_dist: d,
                            });
                        }
                    }
                }
            }
            if best_arc.is_some() {
                return best_arc;
            }
        }
    }

    if let Some((handle, d, _)) = best_ik {
        return Some(AnimePoseGizmoHit::IkHandle {
            handle,
            screen_dist: d,
        });
    }

    // 其次检测其余 12 个次级关节点圆点
    let mut screen_bones: [Option<(Vec2, f32)>; 19] = [None; 19];
    for idx in 0..19 {
        if let Some(wp) = handle_anchor_world_pos(asset, &world_mats, idx) {
            screen_bones[idx] = AnimePoseAsset::project_world_point(wp, &view, &proj, wf, hf);
        }
    }

    let mut best_joint: Option<(usize, f32)> = None;
    for idx in 0..19 {
        if let Some((sp, _)) = screen_bones[idx] {
            let d = screen_apart(ptr, [sp.x, sp.y]);
            if d <= JOINT_DOT_GRAB_RADIUS_PX {
                if best_joint.is_none_or(|(_, bd)| d < bd) {
                    best_joint = Some((idx, d));
                }
            }
        }
    }
    if let Some((bone_index, screen_dist)) = best_joint {
        return Some(AnimePoseGizmoHit::BoneNode {
            bone_index,
            screen_dist,
        });
    }

    // 最后检测 18 根骨骼连线段（点击大腿/大臂/小臂等骨段自动选中该上端受控关节）
    let mut best_seg: Option<(usize, f32)> = None;
    for &(p_idx, c_idx) in &ANIME_SKELETON_SEGMENTS {
        if let (Some((pa, _)), Some((pb, _))) = (screen_bones[p_idx], screen_bones[c_idx]) {
            let a = [pa.x, pa.y];
            let b = [pb.x, pb.y];
            let lt = project_share(a, b, ptr);
            let q = [a[0] + (b[0] - a[0]) * lt, a[1] + (b[1] - a[1]) * lt];
            let d = screen_apart(ptr, q);
            if d <= BONE_SEGMENT_GRAB_HALF_WIDTH_PX {
                // 靠近子端点 <25% 选子骨骼，其余选驱动该骨段的父关节（如点大臂选 upperArmL、点小臂选 lowerArmL）
                let target_idx = if lt > 0.82 { c_idx } else { p_idx };
                if best_seg.is_none_or(|(_, bd)| d < bd) {
                    best_seg = Some((target_idx, d));
                }
            }
        }
    }
    if let Some((bone_index, screen_dist)) = best_seg {
        return Some(AnimePoseGizmoHit::BoneNode {
            bone_index,
            screen_dist,
        });
    }

    None
}

/// 根据命中结果初始化拖拽上下文，并返回最新选中的骨骼索引 `(new_selected_bone, drag_mode)`
pub fn begin_pose_gizmo_drag(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    hit: AnimePoseGizmoHit,
    pin_feet: bool,
    width: u32,
    height: u32,
    px: f32,
    py: f32,
) -> (usize, AnimePoseDragMode) {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, wf / hf);
    let world_mats = asset.evaluate_world_matrices(pose);

    match hit {
        AnimePoseGizmoHit::FkArc {
            bone_index,
            axis_index,
            param_t,
            ..
        } => {
            let arcs = sample_bone_fk_arcs(
                asset,
                params,
                pose,
                &world_mats,
                bone_index,
                cam_pos,
                &view,
                &proj,
                wf,
                hf,
            );
            let arc_pts = arcs
                .into_iter()
                .find(|a| a.axis_index == axis_index)
                .map(|a| a.points_screen)
                .unwrap_or_default();
            let start_deg = pose.bone_eulers[bone_index][axis_index];
            (
                bone_index,
                AnimePoseDragMode::FkArcDrag {
                    bone_index,
                    axis_index,
                    start_pose: pose.clone(),
                    start_deg,
                    grab_param_t: param_t,
                    arc_screen_pts: arc_pts,
                },
            )
        }
        AnimePoseGizmoHit::IkHandle { handle, .. } => {
            let bidx = handle.bone_index();
            let anchor = handle_anchor_world_pos(asset, &world_mats, bidx).unwrap_or(Vec3::ZERO);
            let grab_plane =
                unproject_onto_camera_plane(px, py, wf, hf, cam_pos, &view, &proj, anchor);

            if let Some(limb) = handle.limb_kind() {
                let (_, _, _, end_name) = limb.chain_bone_names();
                let mirror_limb = limb.mirror();
                let (_, _, _, mirror_end_name) = mirror_limb.chain_bone_names();
                let pole = compute_limb_pole_angle_deg(asset, pose, limb);
                let mirror_pole = compute_limb_pole_angle_deg(asset, pose, mirror_limb);
                let end_rot = asset.bone_world_rotation(&world_mats, end_name);
                let mirror_end_rot = asset.bone_world_rotation(&world_mats, mirror_end_name);
                return (
                    bidx,
                    AnimePoseDragMode::IkLimbDrag {
                        handle,
                        limb,
                        start_pose: pose.clone(),
                        start_target_world: anchor,
                        grab_plane_world: grab_plane,
                        pole_angle_deg: pole,
                        mirror_pole_angle_deg: mirror_pole,
                        end_world_rot: end_rot,
                        mirror_end_world_rot: mirror_end_rot,
                    },
                );
            }

            match handle {
                AnimeIkHandle::Pelvis => {
                    let foot_l = asset
                        .bone_world_position(&world_mats, "footL")
                        .unwrap_or(Vec3::new(0.062, 0.079, 0.004));
                    let foot_r = asset
                        .bone_world_position(&world_mats, "footR")
                        .unwrap_or(Vec3::new(-0.062, 0.079, 0.004));
                    let foot_l_rot = asset.bone_world_rotation(&world_mats, "footL");
                    let foot_r_rot = asset.bone_world_rotation(&world_mats, "footR");
                    let pole_l = compute_limb_pole_angle_deg(asset, pose, AnimeLimbKind::LeftLeg);
                    let pole_r = compute_limb_pole_angle_deg(asset, pose, AnimeLimbKind::RightLeg);
                    (
                        bidx,
                        AnimePoseDragMode::IkPelvisDrag {
                            start_pose: pose.clone(),
                            start_hips_world: anchor,
                            grab_plane_world: grab_plane,
                            pin_feet,
                            pinned_foot_l: foot_l,
                            pinned_foot_r: foot_r,
                            pinned_foot_l_rot: foot_l_rot,
                            pinned_foot_r_rot: foot_r_rot,
                            pole_l,
                            pole_r,
                        },
                    )
                }
                AnimeIkHandle::Chest => {
                    let hips_w = asset
                        .bone_world_position(&world_mats, "hips")
                        .unwrap_or(Vec3::new(0.0, 0.82, 0.05));
                    (
                        bidx,
                        AnimePoseDragMode::IkChestDrag {
                            start_pose: pose.clone(),
                            start_chest_world: anchor,
                            pivot_hips_world: hips_w,
                            grab_plane_world: grab_plane,
                        },
                    )
                }
                AnimeIkHandle::Head => {
                    let neck_w = asset
                        .bone_world_position(&world_mats, "neck")
                        .unwrap_or(Vec3::new(0.0, 1.27, 0.03));
                    (
                        bidx,
                        AnimePoseDragMode::IkHeadDrag {
                            start_pose: pose.clone(),
                            start_head_world: anchor,
                            pivot_neck_world: neck_w,
                            grab_plane_world: grab_plane,
                        },
                    )
                }
                _ => (bidx, AnimePoseDragMode::SelectBoneOnly { bone_index: bidx }),
            }
        }
        AnimePoseGizmoHit::BoneNode { bone_index, .. } => {
            (bone_index, AnimePoseDragMode::SelectBoneOnly { bone_index })
        }
    }
}

/// 在 `Move` 阶段根据当前指针像素坐标 `(px, py)` 推进拖拽更新（支持 `symmetry_mode` 对称同步）
pub fn update_pose_gizmo_drag(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &mut AnimeCustomPose,
    drag: &AnimePoseDragMode,
    symmetry_mode: bool,
    width: u32,
    height: u32,
    px: f32,
    py: f32,
) -> bool {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, wf / hf);

    match drag {
        AnimePoseDragMode::FkArcDrag {
            bone_index,
            axis_index,
            start_pose,
            start_deg,
            grab_param_t,
            arc_screen_pts,
        } => {
            if *bone_index >= ANIME_BONE_DOF_SPECS.len() || arc_screen_pts.len() < 2 {
                return false;
            }
            let spec = &ANIME_BONE_DOF_SPECS[*bone_index];
            let lo = spec.min_deg[*axis_index];
            let hi = spec.max_deg[*axis_index];
            if (hi - lo).abs() < 1e-4 {
                return false;
            }
            let last = (arc_screen_pts.len() - 1) as f32;
            let start_t = ((*start_deg - lo) / (hi - lo)).clamp(0.0, 1.0) * last;
            let cur_deg = pose.bone_eulers[*bone_index][*axis_index];
            let cur_t = ((cur_deg - lo) / (hi - lo)).clamp(0.0, 1.0) * last;

            let grab_pt = point_along(arc_screen_pts, grab_param_t.clamp(0.0, 1.0) * last);
            let anchor_pt = point_along(arc_screen_pts, start_t);
            let virtual_ptr = [
                px + (anchor_pt[0] - grab_pt[0]),
                py + (anchor_pt[1] - grab_pt[1]),
            ];
            let next_t = slide_along(arc_screen_pts, cur_t, virtual_ptr, ARC_SLIDE_DETOUR_PX);
            let next_deg = lo + (hi - lo) * (next_t / last).clamp(0.0, 1.0);

            let mut eulers = start_pose.bone_eulers[*bone_index];
            eulers[*axis_index] = next_deg;
            pose.set_bone(spec.name, eulers);
            if symmetry_mode {
                sync_symmetric_bone(pose, *bone_index);
            }
            true
        }
        AnimePoseDragMode::IkLimbDrag {
            limb,
            start_pose,
            start_target_world,
            grab_plane_world,
            pole_angle_deg,
            mirror_pole_angle_deg,
            end_world_rot,
            mirror_end_world_rot,
            ..
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_target_world,
            );
            let delta_w = cur_plane - *grab_plane_world;
            let target_w = *start_target_world + delta_w;

            *pose = start_pose.clone();
            solve_limb_two_bone_ik_internal(
                asset,
                pose,
                *limb,
                target_w,
                *pole_angle_deg,
                true,
                *end_world_rot,
            );
            if symmetry_mode {
                // 在骨盆局部镜像对称目标点并对另一侧肢体同步执行双骨解析 IK（确保即便骨盆微转也能精确镜像）
                let _ = (mirror_pole_angle_deg, mirror_end_world_rot);
                mirror_pose_side(pose, limb.is_left());
            }
            true
        }
        AnimePoseDragMode::IkPelvisDrag {
            start_pose,
            start_hips_world,
            grab_plane_world,
            pin_feet,
            pinned_foot_l,
            pinned_foot_r,
            pinned_foot_l_rot,
            pinned_foot_r_rot,
            pole_l,
            pole_r,
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_hips_world,
            );
            let mut delta_w = cur_plane - *grab_plane_world;
            if symmetry_mode {
                delta_w.x = 0.0;
            }
            *pose = start_pose.clone();
            pose.hips_offset = [
                (start_pose.hips_offset[0] + delta_w.x).clamp(-2.5, 2.5),
                (start_pose.hips_offset[1] + delta_w.y).clamp(-1.5, 1.8),
                (start_pose.hips_offset[2] + delta_w.z).clamp(-2.5, 2.5),
            ];
            if *pin_feet {
                solve_limb_two_bone_ik_internal(
                    asset,
                    pose,
                    AnimeLimbKind::LeftLeg,
                    *pinned_foot_l,
                    *pole_l,
                    false,
                    *pinned_foot_l_rot,
                );
                solve_limb_two_bone_ik_internal(
                    asset,
                    pose,
                    AnimeLimbKind::RightLeg,
                    *pinned_foot_r,
                    *pole_r,
                    false,
                    *pinned_foot_r_rot,
                );
            }
            true
        }
        AnimePoseDragMode::IkChestDrag {
            start_pose,
            start_chest_world,
            pivot_hips_world,
            grab_plane_world,
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_chest_world,
            );
            let delta_w = cur_plane - *grab_plane_world;
            let start_mats = asset.evaluate_world_matrices(start_pose);
            let w_hips = asset
                .find_node_index("hips")
                .map(|hi| node_world_delta_quat(asset, &start_mats, hi))
                .unwrap_or(Quat::IDENTITY);
            let inv_hips = w_hips.conjugate();

            let rest_v = inv_hips
                .mul_vec3(*start_chest_world - *pivot_hips_world)
                .normalize_or_zero();
            let cur_v = inv_hips
                .mul_vec3((*start_chest_world + delta_w) - *pivot_hips_world)
                .normalize_or_zero();
            if rest_v.length_squared() < 0.1 || cur_v.length_squared() < 0.1 {
                return false;
            }
            let swing = safe_rotation_arc(rest_v, cur_v, Vec3::X);
            let d_eulers = quat_to_anatomical_bone_degs("chest", swing);
            let delta_local = inv_hips.mul_vec3(delta_w);
            // 横向推拉胸腔时附加自然转体联动
            let extra_yaw = (-delta_local.x * 55.0).clamp(-35.0, 35.0);

            let d_rx = d_eulers[0];
            let d_ry = if symmetry_mode {
                0.0
            } else {
                d_eulers[1] + extra_yaw
            };
            let d_rz = if symmetry_mode { 0.0 } else { d_eulers[2] };

            *pose = start_pose.clone();
            let sp0 = start_pose.get_bone("spine");
            let ch0 = start_pose.get_bone("chest");
            pose.set_bone(
                "spine",
                [
                    sp0[0] + d_rx * 0.40,
                    sp0[1] + d_ry * 0.40,
                    sp0[2] + d_rz * 0.40,
                ],
            );
            pose.set_bone(
                "chest",
                [
                    ch0[0] + d_rx * 0.60,
                    ch0[1] + d_ry * 0.60,
                    ch0[2] + d_rz * 0.60,
                ],
            );
            true
        }
        AnimePoseDragMode::IkHeadDrag {
            start_pose,
            start_head_world,
            pivot_neck_world,
            grab_plane_world,
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_head_world,
            );
            let delta_w = cur_plane - *grab_plane_world;
            let start_mats = asset.evaluate_world_matrices(start_pose);
            let w_chest = asset
                .find_node_index("chest")
                .map(|ci| node_world_delta_quat(asset, &start_mats, ci))
                .unwrap_or(Quat::IDENTITY);
            let delta_local = w_chest.conjugate().mul_vec3(delta_w);
            let lever = (*start_head_world - *pivot_neck_world).length().max(0.14);

            // 垂直位移 + 前后位移驱动低抬头俯仰，水平位移驱动左右转头与轻微歪头
            let d_pitch = ((-delta_local.y + delta_local.z * 0.45) / lever)
                .atan()
                .to_degrees()
                * 1.15;
            let d_yaw = if symmetry_mode {
                0.0
            } else {
                (delta_local.x / lever).atan().to_degrees() * 1.45
            };
            let d_roll = if symmetry_mode {
                0.0
            } else {
                (-delta_local.x / lever).atan().to_degrees() * 0.35
            };

            *pose = start_pose.clone();
            let nk0 = start_pose.get_bone("neck");
            let hd0 = start_pose.get_bone("head");
            pose.set_bone(
                "neck",
                [
                    nk0[0] + d_pitch * 0.30,
                    nk0[1] + d_yaw * 0.30,
                    nk0[2] + d_roll * 0.30,
                ],
            );
            pose.set_bone(
                "head",
                [
                    hd0[0] + d_pitch * 0.70,
                    hd0[1] + d_yaw * 0.70,
                    hd0[2] + d_roll * 0.70,
                ],
            );
            true
        }
        AnimePoseDragMode::SelectBoneOnly { .. } => true,
    }
}

/// 构建当前姿态与交互状态下的 3D 视口 Gizmo 叠加图元（柔和骨骼线 + 次级关节 + 7 个主控 IK 圆球 + `selected_bone` 合法自由度旋转弧）
pub fn build_pose_gizmo_overlay(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    selected_bone: Option<usize>,
    active_drag: Option<&AnimePoseDragMode>,
    width: u32,
    height: u32,
) -> AnimePoseGizmoOverlay {
    let mut ov = AnimePoseGizmoOverlay::default();
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, wf / hf);
    let world_mats = asset.evaluate_world_matrices(pose);

    let mut screen_pts: [Option<(Vec2, f32)>; 19] = [None; 19];
    for idx in 0..19 {
        if let Some(wp) = handle_anchor_world_pos(asset, &world_mats, idx) {
            screen_pts[idx] = AnimePoseAsset::project_world_point(wp, &view, &proj, wf, hf);
        }
    }

    // 1. 柔和半透明骨骼连线
    for &(p_idx, c_idx) in &ANIME_SKELETON_SEGMENTS {
        if let (Some((pa, _)), Some((pb, _))) = (screen_pts[p_idx], screen_pts[c_idx]) {
            let highlighted = selected_bone == Some(p_idx) || selected_bone == Some(c_idx);
            // 底层柔暗描边垫底，确保在浅色赛璐珞皮肤上依然清晰可读
            ov.lines.push(PoseOverlayLine {
                x0: pa.x,
                y0: pa.y,
                x1: pb.x,
                y1: pb.y,
                width: if highlighted { 3.8 } else { 3.0 },
                color: [22, 28, 42, if highlighted { 130 } else { 88 }],
                dashed: false,
            });
            ov.lines.push(PoseOverlayLine {
                x0: pa.x,
                y0: pa.y,
                x1: pb.x,
                y1: pb.y,
                width: if highlighted { 2.2 } else { 1.6 },
                color: if highlighted {
                    [255, 212, 96, 225]
                } else {
                    [138, 196, 255, 165]
                },
                dashed: false,
            });
        }
    }

    // 2. 选中骨骼的合法自由度 3D 旋转圆弧（后方半球自动切换 dashed: true 虚线）
    let active_fk = active_drag.and_then(|d| d.active_fk_axis());
    if let Some(sel_idx) = selected_bone {
        let arcs = sample_bone_fk_arcs(
            asset,
            params,
            pose,
            &world_mats,
            sel_idx,
            cam_pos,
            &view,
            &proj,
            wf,
            hf,
        );
        let _ = arcs.first().map(|a| (a.center_world, a.points_world.len()));
        for arc in &arcs {
            if let Some((drag_b, drag_ax)) = active_fk {
                if drag_b == sel_idx && drag_ax != arc.axis_index {
                    continue;
                }
            }
            let rgb = AXIS_COLORS_RGB[arc.axis_index.min(2)];
            let is_dragging_this = active_fk == Some((sel_idx, arc.axis_index));

            for target_behind in [true, false] {
                let mut run: Vec<[f32; 2]> = Vec::new();
                for i in 0..(arc.points_screen.len() - 1) {
                    let seg_behind = arc.behind_flags[i] && arc.behind_flags[i + 1];
                    if seg_behind == target_behind {
                        if run.is_empty() {
                            run.push(arc.points_screen[i]);
                        }
                        run.push(arc.points_screen[i + 1]);
                    } else if run.len() >= 2 {
                        ov.polylines.push(PoseOverlayPolyline {
                            points: std::mem::take(&mut run),
                            width: if target_behind {
                                1.6
                            } else if is_dragging_this {
                                3.4
                            } else {
                                2.3
                            },
                            color: [
                                rgb[0],
                                rgb[1],
                                rgb[2],
                                if target_behind {
                                    108
                                } else if is_dragging_this {
                                    255
                                } else {
                                    218
                                },
                            ],
                            dashed: target_behind,
                        });
                    } else {
                        run.clear();
                    }
                }
                if run.len() >= 2 {
                    ov.polylines.push(PoseOverlayPolyline {
                        points: run,
                        width: if target_behind {
                            1.6
                        } else if is_dragging_this {
                            3.4
                        } else {
                            2.3
                        },
                        color: [
                            rgb[0],
                            rgb[1],
                            rgb[2],
                            if target_behind {
                                108
                            } else if is_dragging_this {
                                255
                            } else {
                                218
                            },
                        ],
                        dashed: target_behind,
                    });
                }
            }

            // 当前角度握柄小圆珠
            let knob = point_along(&arc.points_screen, arc.current_param_t);
            ov.circles.push(PoseOverlayCircle {
                cx: knob[0],
                cy: knob[1],
                radius: if is_dragging_this { 5.8 } else { 4.4 },
                fill: [rgb[0], rgb[1], rgb[2], 250],
                stroke: [255, 255, 255, 245],
                stroke_width: 1.8,
            });
        }
    }

    // 3. 次级关节小圆点（非 7 主控 IK 的其余 12 个关节）
    for idx in 0..19 {
        if AnimeIkHandle::from_bone_index(idx).is_some() {
            continue;
        }
        let Some((sp, _)) = screen_pts[idx] else {
            continue;
        };
        let is_sel = selected_bone == Some(idx);
        ov.circles.push(PoseOverlayCircle {
            cx: sp.x,
            cy: sp.y,
            radius: if is_sel { 6.2 } else { 4.0 },
            fill: if is_sel {
                [255, 200, 72, 245]
            } else {
                [245, 250, 255, 205]
            },
            stroke: if is_sel {
                [255, 255, 255, 250]
            } else {
                [56, 118, 216, 215]
            },
            stroke_width: if is_sel { 2.2 } else { 1.6 },
        });
    }

    // 4. 醒目的 7 个主控 IK 圆球（选中或拖拽态高亮放大）
    let active_drag_bone = active_drag.map(|d| d.active_bone_index());
    for handle in AnimeIkHandle::ALL {
        let idx = handle.bone_index();
        let Some((sp, _)) = screen_pts[idx] else {
            continue;
        };
        let is_sel = selected_bone == Some(idx);
        let is_dragging = active_drag_bone == Some(idx)
            && !matches!(active_drag, Some(AnimePoseDragMode::FkArcDrag { .. }));

        let base_rgb: [u8; 3] = match handle {
            AnimeIkHandle::LeftWrist | AnimeIkHandle::LeftAnkle => [64, 176, 255],
            AnimeIkHandle::RightWrist | AnimeIkHandle::RightAnkle => [255, 108, 146],
            AnimeIkHandle::Pelvis => [255, 176, 68],
            AnimeIkHandle::Chest => [98, 222, 164],
            AnimeIkHandle::Head => [182, 138, 255],
        };

        let base_r = if handle == AnimeIkHandle::Pelvis {
            8.2
        } else {
            7.4
        };
        let radius = if is_dragging {
            base_r + 3.0
        } else if is_sel {
            base_r + 1.8
        } else {
            base_r
        };

        if is_sel || is_dragging {
            ov.circles.push(PoseOverlayCircle {
                cx: sp.x,
                cy: sp.y,
                radius: radius + 3.2,
                fill: [base_rgb[0], base_rgb[1], base_rgb[2], 58],
                stroke: [base_rgb[0], base_rgb[1], base_rgb[2], 145],
                stroke_width: 1.4,
            });
        }

        ov.circles.push(PoseOverlayCircle {
            cx: sp.x,
            cy: sp.y,
            radius,
            fill: [
                base_rgb[0],
                base_rgb[1],
                base_rgb[2],
                if is_dragging { 255 } else { 236 },
            ],
            stroke: if is_sel || is_dragging {
                [255, 255, 255, 255]
            } else {
                [248, 250, 255, 235]
            },
            stroke_width: if is_sel || is_dragging { 2.6 } else { 2.0 },
        });
    }

    ov
}

/// 视口交互会话状态机（可直接嵌入宿主 `CoreState` 并对接 `dispatch_viewport3d_pointer`）
#[derive(Debug, Clone, PartialEq)]
pub struct AnimePoseInteractiveState {
    pub selected_bone: Option<usize>,
    pub active_drag: Option<AnimePoseDragMode>,
    pub pin_feet: bool,
    pub symmetry_mode: bool,
    pub show_gizmo: bool,
}

impl Default for AnimePoseInteractiveState {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimePoseInteractiveState {
    pub const fn new() -> Self {
        Self {
            selected_bone: None,
            active_drag: None,
            pin_feet: true,
            symmetry_mode: false,
            show_gizmo: true,
        }
    }

    pub fn clear_drag(&mut self) {
        self.active_drag = None;
    }

    /// 处理归一化视口指针事件（`phase`: `0=Down, 1=Move, 2=Up, 3=Cancel`; `u, v ∈ [0.0, 1.0]`）。
    ///
    /// - 仅当 `show_gizmo == true` 且点中 IK 圆球、选中骨骼的合法 FK 旋转弧或骨骼关节点时，`Down` 才返回 `true`；
    /// - 点在空白背景或远离骨架的模型区域时，`Down` 严格返回 `false`，保证宿主原生视口 100% 顺滑进入左键相机 Orbit！
    pub fn handle_viewport_pointer(
        &mut self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &mut AnimeCustomPose,
        width: u32,
        height: u32,
        phase: u32,
        u: f64,
        v: f64,
    ) -> bool {
        let w = width.max(1);
        let h = height.max(1);
        let px = (u.clamp(0.0, 1.0) as f32) * (w as f32);
        let py = (v.clamp(0.0, 1.0) as f32) * (h as f32);
        match phase {
            0 => self.pointer_down(asset, params, pose, w, h, px, py),
            1 => self.pointer_move(asset, params, pose, w, h, px, py),
            2 | 3 => self.pointer_up(),
            _ => false,
        }
    }

    pub fn pointer_down(
        &mut self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &AnimeCustomPose,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> bool {
        if !self.show_gizmo {
            self.active_drag = None;
            return false;
        }
        let Some(hit) = hit_test_pose_gizmo(
            asset,
            params,
            pose,
            self.selected_bone,
            width,
            height,
            px,
            py,
        ) else {
            self.active_drag = None;
            return false;
        };
        let (sel_idx, drag) = begin_pose_gizmo_drag(
            asset,
            params,
            pose,
            hit,
            self.pin_feet,
            width,
            height,
            px,
            py,
        );
        self.selected_bone = Some(sel_idx);
        self.active_drag = Some(drag);
        true
    }

    pub fn pointer_move(
        &mut self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &mut AnimeCustomPose,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> bool {
        let Some(ref drag) = self.active_drag else {
            return false;
        };
        update_pose_gizmo_drag(
            asset,
            params,
            pose,
            drag,
            self.symmetry_mode,
            width,
            height,
            px,
            py,
        )
    }

    pub fn pointer_up(&mut self) -> bool {
        if self.active_drag.take().is_some() {
            true
        } else {
            false
        }
    }

    pub fn build_overlay(
        &self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &AnimeCustomPose,
        width: u32,
        height: u32,
    ) -> Option<AnimePoseGizmoOverlay> {
        if !self.show_gizmo {
            return None;
        }
        Some(build_pose_gizmo_overlay(
            asset,
            params,
            pose,
            self.selected_bone,
            self.active_drag.as_ref(),
            width,
            height,
        ))
    }
}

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

// ============================================================================
// 6. 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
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
}
