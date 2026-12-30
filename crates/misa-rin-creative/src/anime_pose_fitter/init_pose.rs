use glam::{DVec3, Mat3, Mat4, Quat, Vec2, Vec3};

use super::*;
use crate::anime_pose::{
    AnimeCustomPose, AnimePoseAsset, anatomical_bone_quat, quat_to_anatomical_bone_degs,
};
use crate::anime_pose_ik::{AnimeLimbKind, solve_limb_two_bone_ik};
use crate::handref::photo_pose::fitter::fit_rotation;

// ============================================================================
// 1. 相机方位与俯仰角解耦
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub(super) struct CameraOrientationEstimate {
    pub(super) yaw_deg: f32,
    pub(super) pitch_deg: f32,
}

#[inline]
pub(super) fn wrap_deg_180(deg: f32) -> f32 {
    let mut d = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if d <= -180.0 {
        d += 360.0;
    }
    d
}

#[inline]
pub(super) fn safe_norm(v: Vec3, fallback: Vec3) -> Vec3 {
    if v.is_finite() && v.length_squared() > 1e-8 {
        v.normalize()
    } else {
        fallback
    }
}

#[inline]
pub(super) fn safe_norm_d(v: DVec3) -> Option<DVec3> {
    let l2 = v.length_squared();
    if v.is_finite() && l2 > 1e-10 {
        Some(v / l2.sqrt())
    } else {
        None
    }
}

#[inline]
pub(super) fn vis_weight(v: f32) -> f32 {
    let vc = v.clamp(0.0, 1.0);
    if vc < OCCLUSION_VIS_THRESHOLD {
        let t = vc / OCCLUSION_VIS_THRESHOLD;
        t * t * 0.20
    } else {
        0.20 + 0.80 * ((vc - OCCLUSION_VIS_THRESHOLD) / (1.0 - OCCLUSION_VIS_THRESHOLD))
    }
}

#[inline]
pub(super) fn pair_vis_weight(va: f32, vb: f32) -> f32 {
    vis_weight(va.min(vb))
}

/// 从右手相机系 3D 关键点（`+X` 画面右、`+Y` 上、`+Z` 朝向相机）估计拍摄机位 `(yaw_deg, pitch_deg)`。
///
/// 与 `AnimePoseAsset::camera_matrices` 严格互逆：
/// `R_world_to_cam = Rx(-pitch) * Ry(-yaw)`，`R_cam_to_world = Ry(yaw) * Rx(pitch)`。
pub(super) fn estimate_camera_orientation(
    pts: &[Vec3; 33],
    lm2d: &[[f32; 2]; 33],
    aspect: f32,
    vis: &[f32; 33],
) -> CameraOrientationEstimate {
    let mid_hip = (pts[LM_LEFT_HIP] + pts[LM_RIGHT_HIP]) * 0.5;
    let mid_sh = (pts[LM_LEFT_SHOULDER] + pts[LM_RIGHT_SHOULDER]) * 0.5;
    let hip_vis = vis[LM_LEFT_HIP].min(vis[LM_RIGHT_HIP]);
    let sh_vis = vis[LM_LEFT_SHOULDER].min(vis[LM_RIGHT_SHOULDER]);

    // 1. 估计世界竖直轴 Vec3::Y 在相机系中的投影 (0, cos(p), -sin(p))，提取相机俯仰角 pitch_deg。
    //    站立直腿对重力方向具有强约束（防止前倾鞠躬被误判为俯拍镜头）；坐姿曲膝时自动退化为小腿+躯干。
    let torso_up_cam = safe_norm(mid_sh - mid_hip, Vec3::Y);
    let mut leg_up_sum = Vec3::ZERO;
    let mut leg_w_sum = 0.0f32;

    for &(h_i, k_i, a_i) in &[
        (LM_LEFT_HIP, LM_LEFT_KNEE, LM_LEFT_ANKLE),
        (LM_RIGHT_HIP, LM_RIGHT_KNEE, LM_RIGHT_ANKLE),
    ] {
        let lv = vis[h_i].min(vis[k_i]).min(vis[a_i]);
        if lv < 0.35 {
            continue;
        }
        let thigh = pts[k_i] - pts[h_i];
        let shin = pts[a_i] - pts[k_i];
        let full = pts[h_i] - pts[a_i];
        if thigh.length_squared() < 1e-5
            || shin.length_squared() < 1e-5
            || full.length_squared() < 1e-5
        {
            continue;
        }
        let straightness = thigh.normalize().dot(shin.normalize()).clamp(0.0, 1.0);
        // 直腿（站立/行走）贡献全身腿轴；曲膝（坐姿）仅保留竖直小腿弱参考
        let w_straight = lv * straightness.powi(3);
        if w_straight > 0.05 {
            leg_up_sum += full.normalize() * w_straight;
            leg_w_sum += w_straight;
        } else {
            let shin_up = (-shin).normalize();
            if shin_up.y > 0.65 {
                let w_shin = lv * 0.35;
                leg_up_sum += shin_up * w_shin;
                leg_w_sum += w_shin;
            }
        }
    }

    let raw_pitch_deg = if leg_w_sum > 0.20 {
        let leg_up = safe_norm(leg_up_sum / leg_w_sum, Vec3::Y);
        // 腿轴与躯干轴同向倾斜时反映真实机位俯仰；若分歧过大（如深俯身），优先信任腿轴
        let body_up = safe_norm(leg_up * 0.72 + torso_up_cam * 0.28, Vec3::Y);
        (-body_up.z).atan2(body_up.y.max(0.25)).to_degrees()
    } else if hip_vis.min(sh_vis) > 0.25 {
        // 半身照缺少下肢锚点，保守阻尼俯仰估计，避免把微前倾当成极端俯拍
        let est = (-torso_up_cam.z)
            .atan2(torso_up_cam.y.max(0.35))
            .to_degrees();
        (est * 0.55).clamp(-20.0, 20.0)
    } else {
        DEFAULT_CAMERA_PITCH_DEG
    };
    // 对单目 3D 在平视照片上的微小深度噪声（< 3.5°）做平滑抑制，>= 9° 真实俯仰机位 100% 原样保留。
    let pitch_t = ((raw_pitch_deg.abs() - 3.5) / 5.5).clamp(0.0, 1.0);
    let pitch_smooth = pitch_t * pitch_t * (3.0 - 2.0 * pitch_t);
    let pitch_deg = (raw_pitch_deg * pitch_smooth)
        .clamp(-MAX_ALIGN_CAMERA_PITCH_DEG, MAX_ALIGN_CAMERA_PITCH_DEG);

    // 2. 先按 Rx(pitch) 消除相机俯仰倾角，再在水平面提取全局水平机位角 yaw_deg
    let r_level = Quat::from_rotation_x(pitch_deg.to_radians());
    let l_hip = r_level.mul_vec3(pts[LM_LEFT_HIP]);
    let r_hip = r_level.mul_vec3(pts[LM_RIGHT_HIP]);
    let l_sh = r_level.mul_vec3(pts[LM_LEFT_SHOULDER]);
    let r_sh = r_level.mul_vec3(pts[LM_RIGHT_SHOULDER]);

    let mid_hip_l = (l_hip + r_hip) * 0.5;
    let mid_sh_l = (l_sh + r_sh) * 0.5;
    let torso_up_l = safe_norm(mid_sh_l - mid_hip_l, Vec3::Y);

    let hip_left = l_hip - r_hip;
    let sh_left = l_sh - r_sh;
    let hip_fwd = hip_left.cross(torso_up_l);
    let sh_fwd = sh_left.cross(torso_up_l);

    let mut fwd_xz = Vec2::ZERO;
    if hip_fwd.length_squared() > 1e-6 {
        let h_dir = hip_fwd.normalize();
        let w = 0.62 * vis_weight(hip_vis).max(0.05);
        fwd_xz += Vec2::new(h_dir.x, h_dir.z) * w;
    }
    if sh_fwd.length_squared() > 1e-6 {
        let s_dir = sh_fwd.normalize();
        let w = 0.38 * vis_weight(sh_vis).max(0.05);
        fwd_xz += Vec2::new(s_dir.x, s_dir.z) * w;
    }

    // 极端正侧身导致水平宽投影退化时，用面部鼻-耳方向辅助消歧
    if fwd_xz.length_squared() < 1e-4 && vis[LM_NOSE] > 0.3 {
        let nose_l = r_level.mul_vec3(pts[LM_NOSE]);
        let mid_ear_l = r_level.mul_vec3((pts[LM_LEFT_EAR] + pts[LM_RIGHT_EAR]) * 0.5);
        let face_f = nose_l - mid_ear_l;
        if face_f.length_squared() > 1e-6 {
            let fn_dir = face_f.normalize();
            fwd_xz += Vec2::new(fn_dir.x, fn_dir.z) * 0.25;
        }
    }

    let mut yaw_deg = if fwd_xz.length_squared() > 1e-6 {
        // R_y(-yaw) * (0, 0, 1) = (-sin(yaw), 0, cos(yaw)) => yaw = atan2(-fx, fz)
        wrap_deg_180((-fwd_xz.x).atan2(fwd_xz.y).to_degrees())
    } else {
        DEFAULT_CAMERA_YAW_DEG
    };

    // 3. 2D 肩宽透视缩短门控：单目 3D 在单臂前伸/迈步时易放大肩髋 Z 深度差导致假侧转；
    //    若 2D 画面中左肩明显在右肩右侧且肩宽相对躯干高度未明显收窄，则按 2D 余弦缩短上限收束水平机位角。
    if sh_vis > 0.45 && hip_vis > 0.45 {
        let mid_sh_2d_y = 0.5 * (lm2d[LM_LEFT_SHOULDER][1] + lm2d[LM_RIGHT_SHOULDER][1]);
        let mid_hip_2d_y = 0.5 * (lm2d[LM_LEFT_HIP][1] + lm2d[LM_RIGHT_HIP][1]);
        let h2d_torso = (mid_hip_2d_y - mid_sh_2d_y).abs();
        if h2d_torso > 0.08 {
            let w2d_sh =
                (lm2d[LM_LEFT_SHOULDER][0] - lm2d[LM_RIGHT_SHOULDER][0]) * aspect.max(0.25);
            let sh_ratio = w2d_sh / h2d_torso;
            // 仅对明确朝前的正面/微侧画面施加上限（背身 sh_ratio <= 0 或真侧面 sh_ratio < 0.35 不受限）
            if sh_ratio >= 0.40 && yaw_deg.abs() < 85.0 {
                let cos_est = (sh_ratio / 0.54).clamp(0.0, 1.0);
                let max_plausible_yaw = cos_est.acos().to_degrees().max(16.0);
                if yaw_deg.abs() > max_plausible_yaw {
                    yaw_deg = yaw_deg.signum() * max_plausible_yaw;
                }
            }
        }
    }

    CameraOrientationEstimate { yaw_deg, pitch_deg }
}

// ============================================================================
// 2. 阶段 1：解析运动学初值（躯干 + 头颈 + 四肢双骨 IK + 腕踝）
// ============================================================================

/// 由观测解剖左轴 (+X) 与上轴 (+Y) 构造右手正交世界增量四元数
fn orthonormal_frame_from_left_up(left_raw: Vec3, up_raw: Vec3) -> Option<Quat> {
    if !left_raw.is_finite()
        || !up_raw.is_finite()
        || left_raw.length_squared() < 1e-7
        || up_raw.length_squared() < 1e-7
    {
        return None;
    }
    let y = up_raw.normalize();
    let x_proj = left_raw - y * left_raw.dot(y);
    if x_proj.length_squared() < 1e-6 {
        return None;
    }
    let x = x_proj.normalize();
    let z = x.cross(y);
    if z.length_squared() < 1e-6 {
        return None;
    }
    let z = z.normalize();
    let y_orth = z.cross(x).normalize();
    Some(Quat::from_mat3(&Mat3::from_cols(x, y_orth, z)).normalize())
}

#[inline]
fn default_limb_pole_vectors(limb: AnimeLimbKind) -> (Vec3, Vec3) {
    let s = limb.side_sign();
    if limb.is_arm() {
        (
            Vec3::new(0.42 * s, -0.45, -0.79).normalize(),
            Vec3::new(0.70 * s, 0.70, 0.0).normalize(),
        )
    } else {
        (Vec3::new(0.16 * s, 0.05, 0.985).normalize(), Vec3::Y)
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
pub(super) fn node_world_delta_quat(
    asset: &AnimePoseAsset,
    world_mats: &[Mat4],
    node_idx: usize,
) -> Quat {
    let q_posed = Quat::from_mat4(&world_mats[node_idx]).normalize();
    let q_neutral = asset.node_neutral_world_quat(node_idx);
    (q_posed * q_neutral.conjugate()).normalize()
}

/// 估计世界系下头部解剖朝向四元数（优先 Horn 1987 刚体旋转拟合，辅以耳/眼/鼻/口正交基验证）
pub(super) fn estimate_head_world_delta(pts: &[Vec3; 33], vis: &[f32; 33]) -> Option<(Quat, f32)> {
    // 1. 尝试利用耳 (7,8)、眼 (2,5)、鼻 (0)、嘴角 (9,10) 构造标准模板并调用 Horn `fit_rotation`
    const FACE_TEMPLATE: [(usize, [f64; 3]); 7] = [
        (LM_NOSE, [0.0, -0.015, 0.105]),
        (LM_LEFT_EYE, [0.032, 0.025, 0.080]),
        (LM_RIGHT_EYE, [-0.032, 0.025, 0.080]),
        (LM_LEFT_EAR, [0.075, 0.010, -0.015]),
        (LM_RIGHT_EAR, [-0.075, 0.010, -0.015]),
        (LM_MOUTH_LEFT, [0.024, -0.045, 0.082]),
        (LM_MOUTH_RIGHT, [-0.024, -0.045, 0.082]),
    ];

    let ear_vis = vis[LM_LEFT_EAR].min(vis[LM_RIGHT_EAR]);
    let eye_vis = vis[LM_LEFT_EYE].min(vis[LM_RIGHT_EYE]);
    let mouth_vis = vis[LM_MOUTH_LEFT].min(vis[LM_MOUTH_RIGHT]);
    let nose_vis = vis[LM_NOSE];

    // 构造稳定正交基作为基线（不依赖鼻尖/嘴角比例差异）
    let ear_left = pts[LM_LEFT_EAR] - pts[LM_RIGHT_EAR];
    let eye_left = pts[LM_LEFT_EYE] - pts[LM_RIGHT_EYE];
    let mut left_sum = Vec3::ZERO;
    if ear_left.length_squared() > 1e-6 && ear_vis > 0.15 {
        left_sum += ear_left.normalize() * (1.25 * ear_vis);
    }
    if eye_left.length_squared() > 1e-6 && eye_vis > 0.15 {
        left_sum += eye_left.normalize() * (0.85 * eye_vis);
    }

    let mid_ear = (pts[LM_LEFT_EAR] + pts[LM_RIGHT_EAR]) * 0.5;
    let mid_eye = (pts[LM_LEFT_EYE] + pts[LM_RIGHT_EYE]) * 0.5;
    let mid_mouth = (pts[LM_MOUTH_LEFT] + pts[LM_MOUTH_RIGHT]) * 0.5;
    let mid_sh = (pts[LM_LEFT_SHOULDER] + pts[LM_RIGHT_SHOULDER]) * 0.5;

    let basis_quat = if left_sum.length_squared() > 1e-5 {
        let hx = left_sum.normalize();
        let mut hz_sum = Vec3::ZERO;

        if ear_vis > 0.20 && (eye_vis > 0.20 || nose_vis > 0.20) {
            let face_front = if eye_vis > 0.20 && nose_vis > 0.20 {
                mid_eye * 0.55 + pts[LM_NOSE] * 0.45
            } else if eye_vis > 0.20 {
                mid_eye
            } else {
                pts[LM_NOSE]
            };
            let fwd = face_front - mid_ear;
            let fwd_perp = fwd - hx * fwd.dot(hx);
            if fwd_perp.length_squared() > 1e-6 {
                hz_sum += fwd_perp.normalize() * (0.65 * ear_vis.min(eye_vis.max(nose_vis)));
            }
        }

        if eye_vis > 0.20 && mouth_vis > 0.20 {
            let up_face = mid_eye - mid_mouth;
            if up_face.length_squared() > 1e-6 {
                let fwd_from_up = hx.cross(up_face.normalize());
                if fwd_from_up.length_squared() > 1e-6 {
                    hz_sum += fwd_from_up.normalize() * (0.45 * eye_vis.min(mouth_vis));
                }
            }
        }

        if hz_sum.length_squared() < 1e-6 {
            let up_neck = safe_norm(mid_ear - mid_sh, Vec3::Y);
            hz_sum = hx.cross(up_neck);
        }

        if hz_sum.length_squared() > 1e-6 {
            let hz = (hz_sum - hx * hz_sum.dot(hx)).normalize_or_zero();
            if hz.length_squared() > 1e-6 {
                let hy = hz.cross(hx).normalize();
                let hz_orth = hx.cross(hy).normalize();
                Some(Quat::from_mat3(&Mat3::from_cols(hx, hy, hz_orth)).normalize())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    // 同时收集可见关键点用 Horn 1987 刚体旋转求解
    let mut rest_d = Vec::with_capacity(7);
    let mut obs_d = Vec::with_capacity(7);
    let mut vis_sum = 0.0f32;
    for &(idx, tpl) in &FACE_TEMPLATE {
        if vis[idx] >= 0.30 {
            rest_d.push(DVec3::from_array(tpl));
            obs_d.push(pts[idx].as_dvec3());
            vis_sum += vis[idx];
        }
    }
    let horn_quat = if rest_d.len() >= 4 && (ear_vis >= 0.25 || eye_vis >= 0.25) {
        let qd = fit_rotation(&rest_d, &obs_d);
        let q = Quat::from_xyzw(qd.x as f32, qd.y as f32, qd.z as f32, qd.w as f32).normalize();
        if q.is_finite() { Some(q) } else { None }
    } else {
        None
    };

    let conf = (ear_vis.max(eye_vis) * nose_vis.max(eye_vis))
        .max(if !rest_d.is_empty() {
            (vis_sum / rest_d.len() as f32) * 0.85
        } else {
            0.0
        })
        .clamp(0.0, 1.0);

    match (basis_quat, horn_quat) {
        (Some(qb), Some(qh)) => Some((qb.slerp(qh, 0.35).normalize(), conf)),
        (Some(qb), None) => Some((qb, conf)),
        (None, Some(qh)) => Some((qh, conf)),
        (None, None) => None,
    }
}

/// 构造自然温和的放松站姿先验（用于在遮挡区域替代噪声观测）
pub(super) fn relaxed_natural_prior_pose() -> AnimeCustomPose {
    let mut p = AnimeCustomPose::default();
    p.set_bone("upperArmL", [4.0, 4.0, 14.0]);
    p.set_bone("lowerArmL", [-14.0, -6.0, 0.0]);
    p.set_bone("upperArmR", [4.0, -4.0, -14.0]);
    p.set_bone("lowerArmR", [-14.0, 6.0, 0.0]);
    p.set_bone("upperLegL", [0.0, 2.0, 3.0]);
    p.set_bone("lowerLegL", [4.0, 0.0, 0.0]);
    p.set_bone("upperLegR", [0.0, -2.0, -3.0]);
    p.set_bone("lowerLegR", [4.0, 0.0, 0.0]);
    p
}

/// 阶段 1：解析运动学初值（躯干 + 头颈 + 四肢双骨解析 IK + 腕/踝朝向）
pub(super) fn build_analytical_initial_pose(
    asset: &AnimePoseAsset,
    world_pts: &[Vec3; 33],
    vis: &[f32; 33],
) -> AnimeCustomPose {
    let prior_pose = relaxed_natural_prior_pose();
    let prior_wm = asset.evaluate_world_matrices(&prior_pose);
    let mut pose = prior_pose.clone();

    // ---- 1. 躯干链（hips, spine, chest）----
    let mid_hip = (world_pts[LM_LEFT_HIP] + world_pts[LM_RIGHT_HIP]) * 0.5;
    let mid_sh = (world_pts[LM_LEFT_SHOULDER] + world_pts[LM_RIGHT_SHOULDER]) * 0.5;
    let torso_up = safe_norm(mid_sh - mid_hip, Vec3::Y);
    let hip_left = world_pts[LM_LEFT_HIP] - world_pts[LM_RIGHT_HIP];
    let sh_left = world_pts[LM_LEFT_SHOULDER] - world_pts[LM_RIGHT_SHOULDER];

    let hip_vis = vis[LM_LEFT_HIP].min(vis[LM_RIGHT_HIP]);
    let sh_vis = vis[LM_LEFT_SHOULDER].min(vis[LM_RIGHT_SHOULDER]);

    // 利用 Horn 1987 刚体旋转拟合四点躯干框作为抗噪声参考
    let torso_horn_q = if hip_vis > 0.25 && sh_vis > 0.25 {
        if let (Some(sh_l_ni), Some(sh_r_ni), Some(h_l_ni), Some(h_r_ni)) = (
            asset.find_node_index("upperArmL"),
            asset.find_node_index("upperArmR"),
            asset.find_node_index("upperLegL"),
            asset.find_node_index("upperLegR"),
        ) {
            let rest4 = [
                asset.node_neutral_world_pos(sh_l_ni).as_dvec3(),
                asset.node_neutral_world_pos(sh_r_ni).as_dvec3(),
                asset.node_neutral_world_pos(h_l_ni).as_dvec3(),
                asset.node_neutral_world_pos(h_r_ni).as_dvec3(),
            ];
            let obs4 = [
                world_pts[LM_LEFT_SHOULDER].as_dvec3(),
                world_pts[LM_RIGHT_SHOULDER].as_dvec3(),
                world_pts[LM_LEFT_HIP].as_dvec3(),
                world_pts[LM_RIGHT_HIP].as_dvec3(),
            ];
            let qd = fit_rotation(&rest4, &obs4);
            let q = Quat::from_xyzw(qd.x as f32, qd.y as f32, qd.z as f32, qd.w as f32).normalize();
            if q.is_finite() { Some(q) } else { None }
        } else {
            None
        }
    } else {
        None
    };

    let w_pelvis_upright = orthonormal_frame_from_left_up(hip_left, Vec3::Y)
        .or(torso_horn_q)
        .unwrap_or(Quat::IDENTITY);
    let w_pelvis_full = orthonormal_frame_from_left_up(hip_left, torso_up)
        .or(torso_horn_q)
        .unwrap_or(w_pelvis_upright);
    // 骨盆承接约 52% 躯干俯仰/侧倾，余量平滑分配给 spine + chest
    let w_hips_raw = w_pelvis_upright.slerp(w_pelvis_full, 0.52).normalize();
    let hip_blend = vis_weight(hip_vis);
    let w_hips_target = Quat::IDENTITY.slerp(w_hips_raw, hip_blend).normalize();
    pose.set_bone("hips", quat_to_anatomical_bone_degs("hips", w_hips_target));
    let w_hips = anatomical_bone_quat("hips", pose.get_bone("hips"));

    let w_chest_raw = orthonormal_frame_from_left_up(sh_left, torso_up)
        .or(torso_horn_q)
        .unwrap_or(w_hips);
    let torso_blend = vis_weight(sh_vis.min(hip_vis.max(0.35)));
    let w_chest_target = w_hips.slerp(w_chest_raw, torso_blend).normalize();
    let q_torso_rel = (w_hips.conjugate() * w_chest_target).normalize();

    let q_spine_init = Quat::IDENTITY.slerp(q_torso_rel, 0.45).normalize();
    pose.set_bone("spine", quat_to_anatomical_bone_degs("spine", q_spine_init));
    let w_spine = (w_hips * anatomical_bone_quat("spine", pose.get_bone("spine"))).normalize();

    let q_chest_init = (w_spine.conjugate() * w_chest_target).normalize();
    pose.set_bone("chest", quat_to_anatomical_bone_degs("chest", q_chest_init));
    let w_chest = (w_spine * anatomical_bone_quat("chest", pose.get_bone("chest"))).normalize();

    // ---- 2. 头颈链（neck 30% + head 70%）----
    if let Some((w_head_raw, face_conf)) = estimate_head_world_delta(world_pts, vis) {
        let blend = vis_weight(face_conf);
        let w_head_target = w_chest.slerp(w_head_raw, blend).normalize();
        let q_head_rel = (w_chest.conjugate() * w_head_target).normalize();

        let q_neck = Quat::IDENTITY.slerp(q_head_rel, 0.30).normalize();
        pose.set_bone("neck", quat_to_anatomical_bone_degs("neck", q_neck));
        let w_neck = (w_chest * anatomical_bone_quat("neck", pose.get_bone("neck"))).normalize();

        let q_head = (w_neck.conjugate() * w_head_target).normalize();
        pose.set_bone("head", quat_to_anatomical_bone_degs("head", q_head));
    }

    // ---- 3. 四肢双骨解析 IK 初值（尺度无关方向映射 + 观测极向角）----
    let limbs: [(AnimeLimbKind, usize, usize, usize); 4] = [
        (
            AnimeLimbKind::LeftArm,
            LM_LEFT_SHOULDER,
            LM_LEFT_ELBOW,
            LM_LEFT_WRIST,
        ),
        (
            AnimeLimbKind::RightArm,
            LM_RIGHT_SHOULDER,
            LM_RIGHT_ELBOW,
            LM_RIGHT_WRIST,
        ),
        (
            AnimeLimbKind::LeftLeg,
            LM_LEFT_HIP,
            LM_LEFT_KNEE,
            LM_LEFT_ANKLE,
        ),
        (
            AnimeLimbKind::RightLeg,
            LM_RIGHT_HIP,
            LM_RIGHT_KNEE,
            LM_RIGHT_ANKLE,
        ),
    ];

    for (limb, i_root, i_mid, i_end) in limbs {
        init_limb_with_two_bone_ik(
            asset,
            &mut pose,
            &prior_wm,
            limb,
            world_pts[i_root],
            world_pts[i_mid],
            world_pts[i_end],
            vis[i_root],
            vis[i_mid],
            vis[i_end],
        );
    }

    // ---- 4. 腕部（前臂旋拧 + 手腕朝向）与踝部（脚掌朝向）解析初值 ----
    let wm_after_ik = asset.evaluate_world_matrices(&pose);
    init_hand_orientation(
        asset,
        &mut pose,
        &wm_after_ik,
        "lowerArmL",
        "handL",
        world_pts[LM_LEFT_WRIST],
        world_pts[LM_LEFT_PINKY],
        world_pts[LM_LEFT_INDEX],
        world_pts[LM_LEFT_THUMB],
        vis[LM_LEFT_WRIST],
        vis[LM_LEFT_PINKY],
        vis[LM_LEFT_INDEX],
        vis[LM_LEFT_THUMB],
    );
    init_hand_orientation(
        asset,
        &mut pose,
        &wm_after_ik,
        "lowerArmR",
        "handR",
        world_pts[LM_RIGHT_WRIST],
        world_pts[LM_RIGHT_PINKY],
        world_pts[LM_RIGHT_INDEX],
        world_pts[LM_RIGHT_THUMB],
        vis[LM_RIGHT_WRIST],
        vis[LM_RIGHT_PINKY],
        vis[LM_RIGHT_INDEX],
        vis[LM_RIGHT_THUMB],
    );
    init_foot_orientation(
        asset,
        &mut pose,
        &wm_after_ik,
        "lowerLegL",
        "footL",
        world_pts[LM_LEFT_HEEL],
        world_pts[LM_LEFT_FOOT_INDEX],
        vis[LM_LEFT_ANKLE],
        vis[LM_LEFT_HEEL],
        vis[LM_LEFT_FOOT_INDEX],
    );
    init_foot_orientation(
        asset,
        &mut pose,
        &wm_after_ik,
        "lowerLegR",
        "footR",
        world_pts[LM_RIGHT_HEEL],
        world_pts[LM_RIGHT_FOOT_INDEX],
        vis[LM_RIGHT_ANKLE],
        vis[LM_RIGHT_HEEL],
        vis[LM_RIGHT_FOOT_INDEX],
    );

    pose.clamp_all();
    pose
}

#[allow(clippy::too_many_arguments)]
fn init_limb_with_two_bone_ik(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    prior_wm: &[Mat4],
    limb: AnimeLimbKind,
    p_root: Vec3,
    p_mid: Vec3,
    p_end: Vec3,
    v_root: f32,
    v_mid: f32,
    v_end: f32,
) {
    let (_, upper_name, lower_name, end_name) = limb.chain_bone_names();
    let (Some(upper_ni), Some(lower_ni), Some(end_ni)) = (
        asset.find_node_index(upper_name),
        asset.find_node_index(lower_name),
        asset.find_node_index(end_name),
    ) else {
        return;
    };

    let l1_rig =
        (asset.node_neutral_world_pos(lower_ni) - asset.node_neutral_world_pos(upper_ni)).length();
    let l2_rig =
        (asset.node_neutral_world_pos(end_ni) - asset.node_neutral_world_pos(lower_ni)).length();
    if l1_rig < 1e-4 || l2_rig < 1e-4 {
        return;
    }

    // 自然先验方向（用于低可见度遮挡时的平滑回退，防止遮挡四肢乱拧）
    let p_up_prior = prior_wm[upper_ni].w_axis.truncate();
    let p_mid_prior = prior_wm[lower_ni].w_axis.truncate();
    let p_end_prior = prior_wm[end_ni].w_axis.truncate();
    let u1_prior = safe_norm(p_mid_prior - p_up_prior, Vec3::NEG_Y);
    let u2_prior = safe_norm(p_end_prior - p_mid_prior, Vec3::NEG_Y);

    let w1 = pair_vis_weight(v_root, v_mid);
    let w2 = pair_vis_weight(v_mid, v_end);
    if w1 < 0.08 && w2 < 0.08 {
        return;
    }

    let u1_obs = safe_norm(p_mid - p_root, u1_prior);
    let u2_obs = safe_norm(p_end - p_mid, u2_prior);
    let u1 = safe_norm(u1_prior.lerp(u1_obs, w1), u1_prior);
    let u2 = safe_norm(u2_prior.lerp(u2_obs, w2), u2_prior);

    // 针对手臂跑两遍：第一遍驱动锁骨耸肩/前送，第二遍在更新后的肩原点下精准对齐肘/腕与极向角
    let passes = if limb.is_arm() { 2 } else { 1 };
    for _ in 0..passes {
        let wm = asset.evaluate_world_matrices(pose);
        let rig_root = wm[upper_ni].w_axis.truncate();
        let target_mid = rig_root + u1 * l1_rig;
        let target_end = target_mid + u2 * l2_rig;

        let parent_world_delta = asset
            .node_parent_index(upper_ni)
            .map(|pi| node_world_delta_quat(asset, &wm, pi))
            .unwrap_or(Quat::IDENTITY);
        let inv_parent = parent_world_delta.conjugate();

        let d_n = inv_parent.mul_vec3(target_end - rig_root);
        let pole_deg = if d_n.length_squared() > 1e-6 {
            let d_hat = d_n.normalize();
            let m_n = inv_parent.mul_vec3(target_mid - rig_root);
            let m_perp = m_n - d_hat * d_hat.dot(m_n);
            if m_perp.length_squared() > 1e-4 {
                let (pole_def, pole_fb) = default_limb_pole_vectors(limb);
                let base_pole = project_perp_unit(pole_def, d_hat, pole_fb);
                let actual_pole = m_perp.normalize();
                let axis = d_hat * limb.side_sign();
                let sin_a = axis.cross(base_pole).dot(actual_pole);
                let cos_a = base_pole.dot(actual_pole);
                sin_a.atan2(cos_a).to_degrees().clamp(-120.0, 120.0)
            } else {
                0.0
            }
        } else {
            0.0
        };

        solve_limb_two_bone_ik(asset, pose, limb, target_end, pole_deg);
    }
}

#[allow(clippy::too_many_arguments)]
fn init_hand_orientation(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    wm: &[Mat4],
    lower_name: &str,
    hand_name: &str,
    p_wrist: Vec3,
    p_pinky: Vec3,
    p_index: Vec3,
    p_thumb: Vec3,
    v_wrist: f32,
    v_pinky: f32,
    v_index: f32,
    v_thumb: f32,
) {
    let Some(lower_ni) = asset.find_node_index(lower_name) else {
        return;
    };
    let hand_vis = v_wrist.min(v_pinky.max(v_index));
    if hand_vis < 0.35 {
        return;
    }

    let finger_mid = if v_pinky >= 0.30 && v_index >= 0.30 {
        (p_pinky + p_index) * 0.5
    } else if v_index >= 0.30 {
        p_index
    } else {
        p_pinky
    };
    let hand_dir = finger_mid - p_wrist;
    if hand_dir.length_squared() < 1e-6 {
        return;
    }
    // 中立约定：四指方向为 -Y，小指->食指/拇指方向为 +Z
    let hy = -hand_dir.normalize();

    let z_raw = if v_pinky >= 0.30 && v_index >= 0.30 {
        p_index - p_pinky
    } else if v_pinky >= 0.30 && v_thumb >= 0.30 {
        p_thumb - p_pinky
    } else {
        Vec3::ZERO
    };

    let w_lower_cur = node_world_delta_quat(asset, wm, lower_ni);
    let hz_fallback = w_lower_cur.mul_vec3(Vec3::Z);
    let z_proj = z_raw - hy * z_raw.dot(hy);
    let hz = if z_proj.length_squared() > 1e-6 {
        z_proj.normalize()
    } else {
        project_perp_unit(hz_fallback, hy, Vec3::Z)
    };
    let hx = hy.cross(hz);
    if hx.length_squared() < 1e-6 {
        return;
    }
    let hx = hx.normalize();
    let hz = hx.cross(hy).normalize();
    let w_hand_target = Quat::from_mat3(&Mat3::from_cols(hx, hy, hz)).normalize();

    let blend = vis_weight(hand_vis);
    let q_rel = (w_lower_cur.conjugate() * w_hand_target).normalize();

    // 将前臂旋前/旋后（绕自身 Y 轴扭转）的约 70% 分配给 lowerArm.ry，残余交给 handL/R
    if z_proj.length_squared() > 1e-6 {
        let mut q_twist = Quat::from_xyzw(0.0, q_rel.y, 0.0, q_rel.w);
        if q_twist.length_squared() > 1e-6 {
            q_twist = q_twist.normalize();
            if q_twist.w < 0.0 {
                q_twist = -q_twist;
            }
            let twist_deg = 2.0 * q_twist.y.atan2(q_twist.w).to_degrees();
            let mut cur_lower = pose.get_bone(lower_name);
            cur_lower[1] = (cur_lower[1] + twist_deg * 0.70 * blend).clamp(-85.0, 85.0);
            pose.set_bone(lower_name, cur_lower);
        }
    }

    let wm_updated = asset.evaluate_world_matrices(pose);
    let w_lower_new = node_world_delta_quat(asset, &wm_updated, lower_ni);
    let q_hand_res = (w_lower_new.conjugate() * w_hand_target).normalize();
    let q_hand_blended = Quat::IDENTITY.slerp(q_hand_res, blend).normalize();
    pose.set_bone(
        hand_name,
        quat_to_anatomical_bone_degs(hand_name, q_hand_blended),
    );
}

#[allow(clippy::too_many_arguments)]
fn init_foot_orientation(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    wm: &[Mat4],
    lower_name: &str,
    foot_name: &str,
    p_heel: Vec3,
    p_toe: Vec3,
    v_ankle: f32,
    v_heel: f32,
    v_toe: f32,
) {
    let Some(lower_ni) = asset.find_node_index(lower_name) else {
        return;
    };
    let foot_vis = v_ankle.min(v_heel).min(v_toe);
    if foot_vis < 0.35 {
        return;
    }
    let foot_fwd = p_toe - p_heel;
    if foot_fwd.length_squared() < 1e-6 {
        return;
    }
    let fz = foot_fwd.normalize();
    let w_lower = node_world_delta_quat(asset, wm, lower_ni);
    let up_ref = w_lower.mul_vec3(Vec3::Y);
    let fy = project_perp_unit(up_ref, fz, Vec3::Y);
    let fx = fy.cross(fz);
    if fx.length_squared() < 1e-6 {
        return;
    }
    let fx = fx.normalize();
    let fy_orth = fz.cross(fx).normalize();
    let w_foot_target = Quat::from_mat3(&Mat3::from_cols(fx, fy_orth, fz)).normalize();

    let blend = vis_weight(foot_vis);
    let q_rel = (w_lower.conjugate() * w_foot_target).normalize();
    let q_blended = Quat::IDENTITY.slerp(q_rel, blend).normalize();
    pose.set_bone(
        foot_name,
        quat_to_anatomical_bone_degs(foot_name, q_blended),
    );
}
