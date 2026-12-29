//! 参考图（本地图片 / 剪贴板）全身 3D 骨骼与双手联合运动学拟合管线。
//!
//! 算法架构（纯 Rust、零外部依赖，全六端一致运行）：
//! 1. **相机方位与俯仰解耦（防倾斜失衡）**：
//!    由双髋 `(23, 24)`、双肩 `(11, 12)` 与站立下肢估计拍摄相机水平方位角与合理范围 `[-32°, 32°]` 内的俯仰角，
//!    将 BlazePose GHUM 右手相机系 3D 关键点旋回标准正面直立世界系（`+X` 解剖左、`+Y` 上、`+Z` 正面）。
//!    - `align_camera == true`：将估计的机位角写入 `suggested_camera_yaw_deg / pitch_deg`，使视口半透明叠影（Onion-Skin）严丝合缝，同时模特立足地面且解剖正面朝 `+Z`；
//!    - `align_camera == false`：在角色标准正面系中拟合姿势（剥离全局相机转角），保持用户当前机位不变。
//! 2. **两阶段运动学求解**：
//!    - 阶段 1（解析初值）：躯干链（`hips`, `spine`, `chest`）+ 头颈链（`neck` 30% + `head` 70%，结合 Horn 1987 刚体旋转与面部正交基）
//!      + 四肢尺度无关双骨解析 IK（含观测肘/膝极向角）+ 前臂旋拧与腕/踝朝向解析初值；
//!    - 阶段 2（有界 Levenberg–Marquardt 精细优化）：基于纯 `f64` 紧凑正向运动学（消除 `f32` 差分噪声），
//!      严格遵循 `ANIME_BONE_DOF_SPECS` 激活轴与上下界，联合最小化「尺度无关 3D 单位骨骼方向残差 + 2D 屏幕投影方向残差 + 遮挡抗噪与自然舒适度先验」，
//!      最后调用 `apply_auto_ground` 精准贴地。
//! 3. **全身 + 双手五指联合拟合**：
//!    当提供 `hand_engine: Option<&PhotoPoseEngine>` 与源 RGBA 图像时，围绕可见左右手腕裁剪带充足边距（`3.2×`，最小 `128px`）的正方形局部图调用手部拟合器
//!    （未命中时回退整图检测并按侧别与腕距匹配），将 23-DOF `FittedHand` 映射为 `AnimeHandPose`。

use std::collections::{HashMap, HashSet};

use glam::{DMat4, DQuat, DVec2, DVec3, DVec4, EulerRot, Mat3, Mat4, Quat, Vec2, Vec3};

use crate::anime_pose::{
    ANIME_BONE_DOF_SPECS, ANIME_POSE_BONE_NAMES, AnimeCustomPose, AnimeHandPose, AnimePoseAsset,
    AnimePoseRenderParams, anatomical_bone_quat, quat_to_anatomical_bone_degs,
};
use crate::anime_pose_detector::{DetectedBodyPose, PoseLandmarkDetector};
use crate::anime_pose_ik::{AnimeLimbKind, apply_auto_ground, solve_limb_two_bone_ik};
use crate::handref::photo_pose::PhotoPoseEngine;
use crate::handref::photo_pose::fitter::{
    FittedHand, FitterRig, fit_rotation, solve_least_squares,
};
use crate::handref::types::{HAND_ANGLE_COUNT, HandSide};

// BlazePose 33 关键点索引常量
const LM_NOSE: usize = 0;
const LM_LEFT_EYE: usize = 2;
const LM_RIGHT_EYE: usize = 5;
const LM_LEFT_EAR: usize = 7;
const LM_RIGHT_EAR: usize = 8;
const LM_MOUTH_LEFT: usize = 9;
const LM_MOUTH_RIGHT: usize = 10;
const LM_LEFT_SHOULDER: usize = 11;
const LM_RIGHT_SHOULDER: usize = 12;
const LM_LEFT_ELBOW: usize = 13;
const LM_RIGHT_ELBOW: usize = 14;
const LM_LEFT_WRIST: usize = 15;
const LM_RIGHT_WRIST: usize = 16;
const LM_LEFT_PINKY: usize = 17;
const LM_RIGHT_PINKY: usize = 18;
const LM_LEFT_INDEX: usize = 19;
const LM_RIGHT_INDEX: usize = 20;
const LM_LEFT_THUMB: usize = 21;
const LM_RIGHT_THUMB: usize = 22;
const LM_LEFT_HIP: usize = 23;
const LM_RIGHT_HIP: usize = 24;
const LM_LEFT_KNEE: usize = 25;
const LM_RIGHT_KNEE: usize = 26;
const LM_LEFT_ANKLE: usize = 27;
const LM_RIGHT_ANKLE: usize = 28;
const LM_LEFT_HEEL: usize = 29;
const LM_RIGHT_HEEL: usize = 30;
const LM_LEFT_FOOT_INDEX: usize = 31;
const LM_RIGHT_FOOT_INDEX: usize = 32;

// 19 根主控骨骼下标（与 ANIME_POSE_BONE_NAMES / ANIME_BONE_DOF_SPECS 严格一致）
const BONE_HIPS: usize = 0;
const BONE_SPINE: usize = 1;
const BONE_CHEST: usize = 2;
const BONE_NECK: usize = 3;
const BONE_HEAD: usize = 4;
const BONE_SHOULDER_L: usize = 5;
const BONE_UPPER_ARM_L: usize = 6;
const BONE_LOWER_ARM_L: usize = 7;
const BONE_HAND_L: usize = 8;
const BONE_SHOULDER_R: usize = 9;
const BONE_UPPER_ARM_R: usize = 10;
const BONE_LOWER_ARM_R: usize = 11;
const BONE_HAND_R: usize = 12;
const BONE_UPPER_LEG_L: usize = 13;
const BONE_LOWER_LEG_L: usize = 14;
const BONE_FOOT_L: usize = 15;
const BONE_UPPER_LEG_R: usize = 16;
const BONE_LOWER_LEG_R: usize = 17;
const BONE_FOOT_R: usize = 18;

const DEFAULT_CAMERA_YAW_DEG: f32 = 0.0;
const DEFAULT_CAMERA_PITCH_DEG: f32 = 4.0;
const MAX_ALIGN_CAMERA_PITCH_DEG: f32 = 32.0;
const OCCLUSION_VIS_THRESHOLD: f32 = 0.4;
const LM_MAX_ITERATIONS: usize = 28;
const HAND_CROP_MARGIN_SCALE: f32 = 3.2;
const HAND_CROP_MIN_PX: u32 = 128;
const HAND_CROP_MAX_OUT_PX: u32 = 384;
const HAND_MIN_WRIST_VIS: f32 = 0.25;
const HAND_MIN_DET_SCORE: f32 = 0.28;

/// 参考图全身（及可选双手）运动学拟合结果
#[derive(Debug, Clone)]
pub struct AnimeFittedPhotoPose {
    /// 拟合后的 19 根全身主控骨骼 + 骨盆偏移 + 左右五指手势
    pub pose: AnimeCustomPose,
    /// 检测置信度 (0.0..=1.0)
    pub score: f32,
    /// 当开启「对齐参考图镜头」时建议同步的相机水平角 (deg)
    pub suggested_camera_yaw_deg: f32,
    /// 当开启「对齐参考图镜头」时建议同步的相机俯仰角 (deg)
    pub suggested_camera_pitch_deg: f32,
    /// 通过 `hand_landmarker.task` 额外精细拟合的手部数量 (0..=2)
    pub fitted_hands_count: usize,
}

/// 线程安全 (`Send + Sync`) 的全身参考图识姿与骨骼拟合引擎
#[derive(Debug, Clone)]
pub struct AnimePosePhotoEngine {
    detector: PoseLandmarkDetector,
}

impl AnimePosePhotoEngine {
    pub fn from_task_bytes(task_bytes: &[u8]) -> Result<Self, String> {
        let detector = PoseLandmarkDetector::from_task_bytes(task_bytes)?;
        Ok(Self { detector })
    }

    pub fn detector(&self) -> &PoseLandmarkDetector {
        &self.detector
    }

    pub fn detect_and_fit_image_bytes(
        &self,
        image_bytes: &[u8],
        asset: &AnimePoseAsset,
        align_camera: bool,
        hand_engine: Option<&PhotoPoseEngine>,
    ) -> Result<AnimeFittedPhotoPose, String> {
        let img = image::load_from_memory(image_bytes)
            .map_err(|e| format!("解码参考图失败: {e}"))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        self.detect_and_fit_rgba(img.as_raw(), w, h, asset, align_camera, hand_engine)
    }

    pub fn detect_and_fit_rgba(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        asset: &AnimePoseAsset,
        align_camera: bool,
        hand_engine: Option<&PhotoPoseEngine>,
    ) -> Result<AnimeFittedPhotoPose, String> {
        let detected = self
            .detector
            .detect_rgba(rgba, width, height)?
            .ok_or_else(|| "未在参考图中检测到清晰的人物姿态".to_string())?;
        Ok(fit_detected_body_pose_to_anime_rig(
            &detected,
            Some((rgba, width, height)),
            asset,
            align_camera,
            hand_engine,
        ))
    }
}

/// 将 33 点 BlazePose 2D/3D 观测结果拟合到二次元 19 根全身主控骨骼与可选双手五指手势。
pub fn fit_detected_body_pose_to_anime_rig(
    detected: &DetectedBodyPose,
    image_rgba: Option<(&[u8], u32, u32)>,
    asset: &AnimePoseAsset,
    align_camera: bool,
    hand_engine: Option<&PhotoPoseEngine>,
) -> AnimeFittedPhotoPose {
    // 0. 清洗输入 3D 点与可见度（防范 NaN/Inf）
    let mut vis = [0.0f32; 33];
    let mut cam_pts = [Vec3::ZERO; 33];
    for i in 0..33 {
        vis[i] = if detected.visibility[i].is_finite() {
            detected.visibility[i].clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = detected.world_3d[i];
        cam_pts[i] = if p.is_finite() { p } else { Vec3::ZERO };
    }

    // 1. 相机方位解耦：结合 3D 骨架与 2D 透视缩短约束估计全局水平机位角与俯仰角，旋回角色标准正面直立系
    let img_aspect = image_rgba
        .filter(|(_, w, h)| *w > 0 && *h > 0)
        .map(|(_, w, h)| w as f32 / h as f32)
        .unwrap_or(0.8);
    let cam_est =
        estimate_camera_orientation(&cam_pts, &detected.landmarks_2d_norm, img_aspect, &vis);
    let r_cam_to_world = Quat::from_rotation_y(cam_est.yaw_deg.to_radians())
        * Quat::from_rotation_x(cam_est.pitch_deg.to_radians());
    let mut world_pts = [Vec3::ZERO; 33];
    for i in 0..33 {
        world_pts[i] = r_cam_to_world.mul_vec3(cam_pts[i]);
    }

    // 2. 阶段 1：解析运动学初值（躯干 + 头颈 + 四肢双骨 IK + 前臂扭转与腕/踝朝向）
    let mut pose = build_analytical_initial_pose(asset, &world_pts, &vis);

    // 3. 阶段 2：基于纯 f64 紧凑 FK 的有界 Levenberg–Marquardt 联合精细优化
    refine_pose_with_bounded_lm(
        asset,
        &mut pose,
        detected,
        &world_pts,
        &vis,
        cam_est,
        image_rgba.map(|(_, w, h)| (w, h)),
        align_camera,
    );

    // 4. 清理骨盆偏移并执行精准自动贴地
    pose.hips_offset = [0.0, 0.0, 0.0];
    pose.clamp_all();
    apply_auto_ground(asset, &mut pose);
    pose.clamp_all();

    // 5. 阶段 3（可选）：双手五指联合精细拟合
    let mut fitted_hands_count = 0usize;
    if let (Some(he), Some((rgba, img_w, img_h))) = (hand_engine, image_rgba) {
        fitted_hands_count =
            fit_hands_for_body_pose(he, rgba, img_w, img_h, detected, &vis, &mut pose);
    }

    let (suggested_camera_yaw_deg, suggested_camera_pitch_deg) = if align_camera {
        (
            wrap_deg_180(cam_est.yaw_deg),
            cam_est
                .pitch_deg
                .clamp(-MAX_ALIGN_CAMERA_PITCH_DEG, MAX_ALIGN_CAMERA_PITCH_DEG),
        )
    } else {
        (DEFAULT_CAMERA_YAW_DEG, DEFAULT_CAMERA_PITCH_DEG)
    };

    let score = if detected.score.is_finite() {
        detected.score.clamp(0.0, 1.0)
    } else {
        0.0
    };

    AnimeFittedPhotoPose {
        pose,
        score,
        suggested_camera_yaw_deg,
        suggested_camera_pitch_deg,
        fitted_hands_count,
    }
}

// ============================================================================
// 1. 相机方位与俯仰角解耦
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct CameraOrientationEstimate {
    yaw_deg: f32,
    pitch_deg: f32,
}

#[inline]
fn wrap_deg_180(deg: f32) -> f32 {
    let mut d = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if d <= -180.0 {
        d += 360.0;
    }
    d
}

#[inline]
fn safe_norm(v: Vec3, fallback: Vec3) -> Vec3 {
    if v.is_finite() && v.length_squared() > 1e-8 {
        v.normalize()
    } else {
        fallback
    }
}

#[inline]
fn safe_norm_d(v: DVec3) -> Option<DVec3> {
    let l2 = v.length_squared();
    if v.is_finite() && l2 > 1e-10 {
        Some(v / l2.sqrt())
    } else {
        None
    }
}

#[inline]
fn vis_weight(v: f32) -> f32 {
    let vc = v.clamp(0.0, 1.0);
    if vc < OCCLUSION_VIS_THRESHOLD {
        let t = vc / OCCLUSION_VIS_THRESHOLD;
        t * t * 0.20
    } else {
        0.20 + 0.80 * ((vc - OCCLUSION_VIS_THRESHOLD) / (1.0 - OCCLUSION_VIS_THRESHOLD))
    }
}

#[inline]
fn pair_vis_weight(va: f32, vb: f32) -> f32 {
    vis_weight(va.min(vb))
}

/// 从右手相机系 3D 关键点（`+X` 画面右、`+Y` 上、`+Z` 朝向相机）估计拍摄机位 `(yaw_deg, pitch_deg)`。
///
/// 与 `AnimePoseAsset::camera_matrices` 严格互逆：
/// `R_world_to_cam = Rx(-pitch) * Ry(-yaw)`，`R_cam_to_world = Ry(yaw) * Rx(pitch)`。
fn estimate_camera_orientation(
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
fn node_world_delta_quat(asset: &AnimePoseAsset, world_mats: &[Mat4], node_idx: usize) -> Quat {
    let q_posed = Quat::from_mat4(&world_mats[node_idx]).normalize();
    let q_neutral = asset.node_neutral_world_quat(node_idx);
    (q_posed * q_neutral.conjugate()).normalize()
}

/// 估计世界系下头部解剖朝向四元数（优先 Horn 1987 刚体旋转拟合，辅以耳/眼/鼻/口正交基验证）
fn estimate_head_world_delta(pts: &[Vec3; 33], vis: &[f32; 33]) -> Option<(Quat, f32)> {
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
fn relaxed_natural_prior_pose() -> AnimeCustomPose {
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
fn build_analytical_initial_pose(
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

// ============================================================================
// 3. 阶段 2：纯 f64 紧凑正向运动学 + 有界 Levenberg–Marquardt 联合优化
// ============================================================================

#[derive(Debug, Clone)]
struct FkNode64 {
    parent: Option<usize>,
    bone_idx: Option<usize>,
    is_limb: bool,
    rest_translation: DVec3,
    rest_scale: DVec3,
    neutral_local_rotation: DQuat,
    neutral_parent_world_quat: DQuat,
    neutral_parent_world_quat_inv: DQuat,
    neutral_world_quat_inv: DQuat,
}

#[derive(Debug, Clone)]
struct CompactFk64 {
    nodes: Vec<FkNode64>,
    bone_slot: [Option<usize>; 19],
    head_local_offset: DVec3,
}

impl CompactFk64 {
    fn from_asset(asset: &AnimePoseAsset) -> Self {
        let mut needed: HashSet<usize> = HashSet::new();
        let mut bone_orig = [None; 19];
        for (bi, &name) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
            if let Some(ni) = asset.find_node_index(name) {
                bone_orig[bi] = Some(ni);
                let mut cur = Some(ni);
                while let Some(idx) = cur {
                    if !needed.insert(idx) {
                        break;
                    }
                    cur = asset.node_parent_index(idx);
                }
            }
        }

        // 拓扑排序（父在前、子在后）
        let mut order: Vec<usize> = Vec::with_capacity(needed.len());
        let mut visited: HashSet<usize> = HashSet::with_capacity(needed.len());
        fn dfs(
            ni: usize,
            asset: &AnimePoseAsset,
            needed: &HashSet<usize>,
            visited: &mut HashSet<usize>,
            order: &mut Vec<usize>,
        ) {
            if !needed.contains(&ni) || !visited.insert(ni) {
                return;
            }
            if let Some(p) = asset.node_parent_index(ni) {
                dfs(p, asset, needed, visited, order);
            }
            order.push(ni);
        }
        let mut sorted_needed: Vec<usize> = needed.iter().copied().collect();
        sorted_needed.sort_unstable();
        for ni in sorted_needed {
            dfs(ni, asset, &needed, &mut visited, &mut order);
        }

        let mut orig_to_compact: HashMap<usize, usize> = HashMap::with_capacity(order.len());
        for (ci, &oi) in order.iter().enumerate() {
            orig_to_compact.insert(oi, ci);
        }

        let mut bone_slot = [None; 19];
        let mut orig_bone_idx: HashMap<usize, usize> = HashMap::with_capacity(19);
        for (bi, oi_opt) in bone_orig.iter().enumerate() {
            if let Some(oi) = oi_opt {
                if let Some(&ci) = orig_to_compact.get(oi) {
                    bone_slot[bi] = Some(ci);
                    orig_bone_idx.insert(*oi, bi);
                }
            }
        }

        let mut nodes = Vec::with_capacity(order.len());
        for &oi in &order {
            let info = asset
                .node_neutral_info(oi)
                .expect("compact FK node must exist in asset");
            let parent = info
                .parent_index
                .and_then(|pi| orig_to_compact.get(&pi).copied());
            let bone_idx = orig_bone_idx.get(&oi).copied();
            let is_limb = bone_idx
                .map(|bi| ANIME_BONE_DOF_SPECS[bi].is_limb)
                .unwrap_or(false);
            let npwq = quat_to_dquat(info.neutral_parent_world_quat);
            let nwq = quat_to_dquat(info.neutral_world_quat);
            nodes.push(FkNode64 {
                parent,
                bone_idx,
                is_limb,
                rest_translation: info.rest_translation.as_dvec3(),
                rest_scale: info.rest_scale.as_dvec3(),
                neutral_local_rotation: quat_to_dquat(info.neutral_local_rotation),
                neutral_parent_world_quat: npwq,
                neutral_parent_world_quat_inv: npwq.conjugate(),
                neutral_world_quat_inv: nwq.conjugate(),
            });
        }

        let ho = asset.meta.head_local_offset_gltf;
        Self {
            nodes,
            bone_slot,
            head_local_offset: DVec3::new(ho[0] as f64, ho[1] as f64, ho[2] as f64),
        }
    }

    fn evaluate(
        &self,
        eulers_rad: &[[f64; 3]; 19],
        world_mats: &mut [DMat4],
        world_pos: &mut [DVec3],
        world_rot: &mut [DQuat],
    ) {
        for (i, node) in self.nodes.iter().enumerate() {
            let rot = if let Some(bi) = node.bone_idx {
                let [rx, ry, rz] = eulers_rad[bi];
                let delta_neutral = anatomical_bone_quat_d(node.is_limb, rx, ry, rz);
                let delta_local = node.neutral_parent_world_quat_inv
                    * delta_neutral
                    * node.neutral_parent_world_quat;
                (delta_local * node.neutral_local_rotation).normalize()
            } else {
                node.neutral_local_rotation
            };

            let local_mat =
                DMat4::from_scale_rotation_translation(node.rest_scale, rot, node.rest_translation);
            let (wm, wr) = match node.parent {
                Some(p) => (world_mats[p] * local_mat, (world_rot[p] * rot).normalize()),
                None => (local_mat, rot),
            };
            world_mats[i] = wm;
            world_pos[i] = wm.w_axis.truncate();
            world_rot[i] = wr;
        }
    }

    #[inline]
    fn bone_pos(&self, world_pos: &[DVec3], bone_idx: usize) -> Option<DVec3> {
        self.bone_slot[bone_idx].map(|ci| world_pos[ci])
    }

    #[inline]
    fn bone_world_delta(&self, world_rot: &[DQuat], bone_idx: usize) -> Option<DQuat> {
        self.bone_slot[bone_idx]
            .map(|ci| (world_rot[ci] * self.nodes[ci].neutral_world_quat_inv).normalize())
    }

    #[inline]
    fn head_center_pos(&self, world_mats: &[DMat4]) -> Option<DVec3> {
        self.bone_slot[BONE_HEAD].map(|ci| world_mats[ci].transform_point3(self.head_local_offset))
    }
}

#[inline]
fn quat_to_dquat(q: Quat) -> DQuat {
    DQuat::from_xyzw(q.x as f64, q.y as f64, q.z as f64, q.w as f64).normalize()
}

#[inline]
fn mat4_to_dmat4(m: &Mat4) -> DMat4 {
    DMat4::from_cols_array(&m.to_cols_array().map(|v| v as f64))
}

#[inline]
fn anatomical_bone_quat_d(is_limb: bool, rx: f64, ry: f64, rz: f64) -> DQuat {
    if is_limb {
        DQuat::from_euler(EulerRot::XZY, rx, rz, ry)
    } else {
        DQuat::from_euler(EulerRot::YXZ, ry, rx, rz)
    }
}

#[inline]
fn project_world_point_d(
    world_pt: DVec3,
    view: &DMat4,
    proj: &DMat4,
    width: f64,
    height: f64,
) -> Option<DVec2> {
    let view_pos = view.transform_point3(world_pt);
    let cam_depth = -view_pos.z;
    if cam_depth <= 0.02 {
        return None;
    }
    let clip = *proj * DVec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
    if clip.w <= 1e-6 {
        return None;
    }
    let inv_w = 1.0 / clip.w;
    let ndc_x = clip.x * inv_w;
    let ndc_y = clip.y * inv_w;
    let sx = (ndc_x * 0.5 + 0.5) * width;
    let sy = (0.5 - ndc_y * 0.5) * height;
    if !sx.is_finite() || !sy.is_finite() {
        return None;
    }
    Some(DVec2::new(sx, sy))
}

#[derive(Debug, Clone, Copy)]
enum RigPointRef {
    Bone(usize),
    HeadCenter,
}

#[derive(Debug, Clone, Copy)]
struct Dir3dTerm {
    start: RigPointRef,
    end: RigPointRef,
    target_dir: DVec3,
    weight: f64,
}

#[derive(Debug, Clone, Copy)]
struct BoneAxis3dTerm {
    bone_idx: usize,
    local_axis: DVec3,
    target_dir: DVec3,
    weight: f64,
}

#[derive(Debug, Clone, Copy)]
struct Dir2dTerm {
    start: RigPointRef,
    end: RigPointRef,
    target_dir: DVec2,
    weight: f64,
}

fn extract_2d_square_pixels(
    detected: &DetectedBodyPose,
    image_dims: Option<(u32, u32)>,
) -> ([[f64; 2]; 33], f64, f64, bool) {
    let (img_w, img_h) = match image_dims {
        Some((w, h)) if w > 0 && h > 0 => (w as f64, h as f64),
        _ => (512.0, 640.0),
    };

    // 检查 landmarks_px 是否有效非零
    let mut px_min = DVec2::splat(f64::INFINITY);
    let mut px_max = DVec2::splat(f64::NEG_INFINITY);
    for p in &detected.landmarks_px {
        if p[0].is_finite() && p[1].is_finite() {
            let v = DVec2::new(p[0] as f64, p[1] as f64);
            px_min = px_min.min(v);
            px_max = px_max.max(v);
        }
    }
    if px_min.is_finite() && px_max.is_finite() && (px_max - px_min).length() > 4.0 {
        let mut pts = [[0.0f64; 2]; 33];
        for i in 0..33 {
            pts[i] = [
                detected.landmarks_px[i][0] as f64,
                detected.landmarks_px[i][1] as f64,
            ];
        }
        return (pts, img_w, img_h, true);
    }

    // 回退检查 landmarks_2d_norm
    let mut n_min = DVec2::splat(f64::INFINITY);
    let mut n_max = DVec2::splat(f64::NEG_INFINITY);
    for p in &detected.landmarks_2d_norm {
        if p[0].is_finite() && p[1].is_finite() {
            let v = DVec2::new(p[0] as f64, p[1] as f64);
            n_min = n_min.min(v);
            n_max = n_max.max(v);
        }
    }
    if n_min.is_finite() && n_max.is_finite() && (n_max - n_min).length() > 0.02 {
        let mut pts = [[0.0f64; 2]; 33];
        for i in 0..33 {
            pts[i] = [
                detected.landmarks_2d_norm[i][0] as f64 * img_w,
                detected.landmarks_2d_norm[i][1] as f64 * img_h,
            ];
        }
        return (pts, img_w, img_h, true);
    }

    ([[0.0; 2]; 33], img_w, img_h, false)
}

#[allow(clippy::too_many_arguments)]
fn refine_pose_with_bounded_lm(
    asset: &AnimePoseAsset,
    pose: &mut AnimeCustomPose,
    detected: &DetectedBodyPose,
    world_pts: &[Vec3; 33],
    vis: &[f32; 33],
    cam_est: CameraOrientationEstimate,
    image_dims: Option<(u32, u32)>,
    align_camera: bool,
) {
    let fk = CompactFk64::from_asset(asset);
    if fk.nodes.is_empty() {
        return;
    }

    // 1. 按 ANIME_BONE_DOF_SPECS 激活轴构建优化参数向量（单位：弧度）与严格盒式上下界
    let mut param_map: Vec<(usize, usize)> = Vec::with_capacity(51);
    let mut lower: Vec<f64> = Vec::with_capacity(51);
    let mut upper: Vec<f64> = Vec::with_capacity(51);
    let mut params: Vec<f64> = Vec::with_capacity(51);

    let mut base_eulers_rad = [[0.0f64; 3]; 19];
    for (bi, spec) in ANIME_BONE_DOF_SPECS.iter().enumerate() {
        let degs = pose.bone_eulers[bi];
        for ax in 0..3 {
            let lo = (spec.min_deg[ax] as f64).to_radians();
            let hi = (spec.max_deg[ax] as f64).to_radians();
            let val = (degs[ax] as f64).to_radians().clamp(lo, hi);
            base_eulers_rad[bi][ax] = val;
            if spec.active_axes[ax] && fk.bone_slot[bi].is_some() {
                param_map.push((bi, ax));
                lower.push(lo);
                upper.push(hi);
                params.push(val);
            }
        }
    }
    if params.is_empty() {
        return;
    }

    // 2. 构建尺度无关 3D 单位骨骼方向残差项
    let mid_hip_3d = ((world_pts[LM_LEFT_HIP] + world_pts[LM_RIGHT_HIP]) * 0.5).as_dvec3();
    let mid_sh_3d = ((world_pts[LM_LEFT_SHOULDER] + world_pts[LM_RIGHT_SHOULDER]) * 0.5).as_dvec3();
    let mid_ear_3d = ((world_pts[LM_LEFT_EAR] + world_pts[LM_RIGHT_EAR]) * 0.5).as_dvec3();
    let hip_vis = vis[LM_LEFT_HIP].min(vis[LM_RIGHT_HIP]);
    let sh_vis = vis[LM_LEFT_SHOULDER].min(vis[LM_RIGHT_SHOULDER]);
    let torso_vis = hip_vis.min(sh_vis);

    let mut dir3d_terms: Vec<Dir3dTerm> = Vec::with_capacity(20);
    let mut push_dir3d = |start: RigPointRef, end: RigPointRef, v: DVec3, w: f64| {
        if w > 1e-4 {
            if let Some(d) = safe_norm_d(v) {
                dir3d_terms.push(Dir3dTerm {
                    start,
                    end,
                    target_dir: d,
                    weight: w,
                });
            }
        }
    };

    // 躯干与骨盆/肩线
    push_dir3d(
        RigPointRef::Bone(BONE_HIPS),
        RigPointRef::Bone(BONE_CHEST),
        mid_sh_3d - mid_hip_3d,
        2.4 * vis_weight(torso_vis) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_UPPER_LEG_R),
        RigPointRef::Bone(BONE_UPPER_LEG_L),
        (world_pts[LM_LEFT_HIP] - world_pts[LM_RIGHT_HIP]).as_dvec3(),
        2.2 * vis_weight(hip_vis) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_UPPER_ARM_R),
        RigPointRef::Bone(BONE_UPPER_ARM_L),
        (world_pts[LM_LEFT_SHOULDER] - world_pts[LM_RIGHT_SHOULDER]).as_dvec3(),
        2.2 * vis_weight(sh_vis) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_HIPS),
        RigPointRef::Bone(BONE_UPPER_ARM_L),
        world_pts[LM_LEFT_SHOULDER].as_dvec3() - mid_hip_3d,
        1.35 * pair_vis_weight(hip_vis, vis[LM_LEFT_SHOULDER]) as f64,
    );
    push_dir3d(
        RigPointRef::Bone(BONE_HIPS),
        RigPointRef::Bone(BONE_UPPER_ARM_R),
        world_pts[LM_RIGHT_SHOULDER].as_dvec3() - mid_hip_3d,
        1.35 * pair_vis_weight(hip_vis, vis[LM_RIGHT_SHOULDER]) as f64,
    );

    // 胸腔 -> 头部中心（颈部倾角）
    let ear_vis = vis[LM_LEFT_EAR].min(vis[LM_RIGHT_EAR]);
    if ear_vis > 0.20 {
        push_dir3d(
            RigPointRef::Bone(BONE_CHEST),
            RigPointRef::HeadCenter,
            mid_ear_3d - mid_sh_3d,
            1.45 * pair_vis_weight(sh_vis, ear_vis) as f64,
        );
    }

    // 左臂 / 右臂 / 左腿 / 右腿（上段 + 下段 + 弦方向）
    let limb_3d_specs: [(usize, usize, usize, usize, usize, usize); 4] = [
        (
            BONE_UPPER_ARM_L,
            BONE_LOWER_ARM_L,
            BONE_HAND_L,
            LM_LEFT_SHOULDER,
            LM_LEFT_ELBOW,
            LM_LEFT_WRIST,
        ),
        (
            BONE_UPPER_ARM_R,
            BONE_LOWER_ARM_R,
            BONE_HAND_R,
            LM_RIGHT_SHOULDER,
            LM_RIGHT_ELBOW,
            LM_RIGHT_WRIST,
        ),
        (
            BONE_UPPER_LEG_L,
            BONE_LOWER_LEG_L,
            BONE_FOOT_L,
            LM_LEFT_HIP,
            LM_LEFT_KNEE,
            LM_LEFT_ANKLE,
        ),
        (
            BONE_UPPER_LEG_R,
            BONE_LOWER_LEG_R,
            BONE_FOOT_R,
            LM_RIGHT_HIP,
            LM_RIGHT_KNEE,
            LM_RIGHT_ANKLE,
        ),
    ];
    for &(b_up, b_lo, b_end, lm_up, lm_lo, lm_end) in &limb_3d_specs {
        push_dir3d(
            RigPointRef::Bone(b_up),
            RigPointRef::Bone(b_lo),
            (world_pts[lm_lo] - world_pts[lm_up]).as_dvec3(),
            2.6 * pair_vis_weight(vis[lm_up], vis[lm_lo]) as f64,
        );
        push_dir3d(
            RigPointRef::Bone(b_lo),
            RigPointRef::Bone(b_end),
            (world_pts[lm_end] - world_pts[lm_lo]).as_dvec3(),
            2.6 * pair_vis_weight(vis[lm_lo], vis[lm_end]) as f64,
        );
        push_dir3d(
            RigPointRef::Bone(b_up),
            RigPointRef::Bone(b_end),
            (world_pts[lm_end] - world_pts[lm_up]).as_dvec3(),
            1.35 * pair_vis_weight(vis[lm_up], vis[lm_end]) as f64,
        );
    }

    // 3. 末端骨骼局部方向残差（头朝向、左右掌方向与掌宽、左右脚掌朝向）
    let mut axis3d_terms: Vec<BoneAxis3dTerm> = Vec::with_capacity(8);
    if let Some((w_head_q, face_conf)) = estimate_head_world_delta(world_pts, vis) {
        let w = vis_weight(face_conf) as f64;
        if w > 0.05 {
            axis3d_terms.push(BoneAxis3dTerm {
                bone_idx: BONE_HEAD,
                local_axis: DVec3::Z,
                target_dir: w_head_q.mul_vec3(Vec3::Z).as_dvec3().normalize(),
                weight: 1.85 * w,
            });
            axis3d_terms.push(BoneAxis3dTerm {
                bone_idx: BONE_HEAD,
                local_axis: DVec3::X,
                target_dir: w_head_q.mul_vec3(Vec3::X).as_dvec3().normalize(),
                weight: 1.45 * w,
            });
        }
    }

    for &(hand_bi, lm_w, lm_p, lm_i) in &[
        (BONE_HAND_L, LM_LEFT_WRIST, LM_LEFT_PINKY, LM_LEFT_INDEX),
        (BONE_HAND_R, LM_RIGHT_WRIST, LM_RIGHT_PINKY, LM_RIGHT_INDEX),
    ] {
        let hv = vis[lm_w].min(vis[lm_p].max(vis[lm_i]));
        let w = vis_weight(hv) as f64;
        if w > 0.08 {
            let mid = if vis[lm_p] >= 0.3 && vis[lm_i] >= 0.3 {
                (world_pts[lm_p] + world_pts[lm_i]) * 0.5
            } else if vis[lm_i] >= 0.3 {
                world_pts[lm_i]
            } else {
                world_pts[lm_p]
            };
            if let Some(d) = safe_norm_d((mid - world_pts[lm_w]).as_dvec3()) {
                axis3d_terms.push(BoneAxis3dTerm {
                    bone_idx: hand_bi,
                    local_axis: DVec3::NEG_Y,
                    target_dir: d,
                    weight: 1.05 * w,
                });
            }
            let side_v = vis[lm_p].min(vis[lm_i]);
            let sw = vis_weight(side_v) as f64;
            if sw > 0.08 {
                if let Some(d) = safe_norm_d((world_pts[lm_i] - world_pts[lm_p]).as_dvec3()) {
                    axis3d_terms.push(BoneAxis3dTerm {
                        bone_idx: hand_bi,
                        local_axis: DVec3::Z,
                        target_dir: d,
                        weight: 0.65 * sw,
                    });
                }
            }
        }
    }

    for &(foot_bi, lm_a, lm_h, lm_t) in &[
        (BONE_FOOT_L, LM_LEFT_ANKLE, LM_LEFT_HEEL, LM_LEFT_FOOT_INDEX),
        (
            BONE_FOOT_R,
            LM_RIGHT_ANKLE,
            LM_RIGHT_HEEL,
            LM_RIGHT_FOOT_INDEX,
        ),
    ] {
        let fv = vis[lm_a].min(vis[lm_h]).min(vis[lm_t]);
        let w = vis_weight(fv) as f64;
        if w > 0.08 {
            if let Some(d) = safe_norm_d((world_pts[lm_t] - world_pts[lm_h]).as_dvec3()) {
                axis3d_terms.push(BoneAxis3dTerm {
                    bone_idx: foot_bi,
                    local_axis: DVec3::Z,
                    target_dir: d,
                    weight: 1.15 * w,
                });
            }
        }
    }

    // 4. 构建 2D 屏幕投影方向残差（尺度/平移无关，按透视缩短比例平滑加权）
    let (pts_2d, proj_w, proj_h, has_2d) = extract_2d_square_pixels(detected, image_dims);
    let aspect = (proj_w / proj_h.max(1.0)) as f32;
    let mut cam_params = AnimePoseRenderParams::default();
    cam_params.yaw_deg = cam_est.yaw_deg;
    cam_params.pitch_deg = cam_est.pitch_deg;
    let (_, view_f, proj_f) = AnimePoseAsset::camera_matrices(&cam_params, aspect);
    let view_d = mat4_to_dmat4(&view_f);
    let proj_d = mat4_to_dmat4(&proj_f);

    let mut dir2d_terms: Vec<Dir2dTerm> = Vec::with_capacity(14);
    if has_2d {
        let p2 = |idx: usize| DVec2::new(pts_2d[idx][0], pts_2d[idx][1]);
        let mid_hip_2d = (p2(LM_LEFT_HIP) + p2(LM_RIGHT_HIP)) * 0.5;
        let mid_sh_2d = (p2(LM_LEFT_SHOULDER) + p2(LM_RIGHT_SHOULDER)) * 0.5;
        let torso_len_2d = (mid_sh_2d - mid_hip_2d).length().max(12.0);
        let mode_scale = if align_camera { 1.0 } else { 0.65 };

        let mut push_dir2d = |start: RigPointRef, end: RigPointRef, v: DVec2, base_w: f64| {
            let len = v.length();
            if len > 1e-3 && base_w > 1e-4 {
                // 透视缩短过严重时自动降低 2D 权重，避免指向镜头的肢体 2D 角度抖动
                let foreshort = (len / (torso_len_2d * 0.16)).clamp(0.0, 1.0);
                let w = base_w * foreshort * mode_scale;
                if w > 1e-3 {
                    dir2d_terms.push(Dir2dTerm {
                        start,
                        end,
                        target_dir: v / len,
                        weight: w,
                    });
                }
            }
        };

        push_dir2d(
            RigPointRef::Bone(BONE_HIPS),
            RigPointRef::Bone(BONE_CHEST),
            mid_sh_2d - mid_hip_2d,
            1.15 * vis_weight(torso_vis) as f64,
        );
        push_dir2d(
            RigPointRef::Bone(BONE_UPPER_LEG_R),
            RigPointRef::Bone(BONE_UPPER_LEG_L),
            p2(LM_LEFT_HIP) - p2(LM_RIGHT_HIP),
            0.85 * vis_weight(hip_vis) as f64,
        );
        push_dir2d(
            RigPointRef::Bone(BONE_UPPER_ARM_R),
            RigPointRef::Bone(BONE_UPPER_ARM_L),
            p2(LM_LEFT_SHOULDER) - p2(LM_RIGHT_SHOULDER),
            0.95 * vis_weight(sh_vis) as f64,
        );
        if vis[LM_NOSE] > 0.30 {
            push_dir2d(
                RigPointRef::Bone(BONE_CHEST),
                RigPointRef::HeadCenter,
                p2(LM_NOSE) - mid_sh_2d,
                0.70 * pair_vis_weight(sh_vis, vis[LM_NOSE]) as f64,
            );
        }

        for &(b_up, b_lo, b_end, lm_up, lm_lo, lm_end) in &limb_3d_specs {
            push_dir2d(
                RigPointRef::Bone(b_up),
                RigPointRef::Bone(b_lo),
                p2(lm_lo) - p2(lm_up),
                1.85 * pair_vis_weight(vis[lm_up], vis[lm_lo]) as f64,
            );
            push_dir2d(
                RigPointRef::Bone(b_lo),
                RigPointRef::Bone(b_end),
                p2(lm_end) - p2(lm_lo),
                1.85 * pair_vis_weight(vis[lm_lo], vis[lm_end]) as f64,
            );
            push_dir2d(
                RigPointRef::Bone(b_up),
                RigPointRef::Bone(b_end),
                p2(lm_end) - p2(lm_up),
                1.0 * pair_vis_weight(vis[lm_up], vis[lm_end]) as f64,
            );
        }
    }

    // 5. 构建遮挡抗噪与自然舒适度先验正则权重
    let bone_vis: [f32; 19] = [
        hip_vis,   // hips
        torso_vis, // spine
        torso_vis, // chest
        vis[LM_NOSE]
            .max(ear_vis)
            .max(vis[LM_LEFT_EYE].min(vis[LM_RIGHT_EYE])), // neck
        vis[LM_NOSE]
            .max(ear_vis)
            .max(vis[LM_LEFT_EYE].min(vis[LM_RIGHT_EYE])), // head
        vis[LM_LEFT_SHOULDER], // shoulderL
        vis[LM_LEFT_SHOULDER].min(vis[LM_LEFT_ELBOW]), // upperArmL
        vis[LM_LEFT_ELBOW].min(vis[LM_LEFT_WRIST]), // lowerArmL
        vis[LM_LEFT_WRIST].min(vis[LM_LEFT_PINKY].max(vis[LM_LEFT_INDEX])), // handL
        vis[LM_RIGHT_SHOULDER], // shoulderR
        vis[LM_RIGHT_SHOULDER].min(vis[LM_RIGHT_ELBOW]), // upperArmR
        vis[LM_RIGHT_ELBOW].min(vis[LM_RIGHT_WRIST]), // lowerArmR
        vis[LM_RIGHT_WRIST].min(vis[LM_RIGHT_PINKY].max(vis[LM_RIGHT_INDEX])), // handR
        vis[LM_LEFT_HIP].min(vis[LM_LEFT_KNEE]), // upperLegL
        vis[LM_LEFT_KNEE].min(vis[LM_LEFT_ANKLE]), // lowerLegL
        vis[LM_LEFT_ANKLE].min(vis[LM_LEFT_HEEL].max(vis[LM_LEFT_FOOT_INDEX])), // footL
        vis[LM_RIGHT_HIP].min(vis[LM_RIGHT_KNEE]), // upperLegR
        vis[LM_RIGHT_KNEE].min(vis[LM_RIGHT_ANKLE]), // lowerLegR
        vis[LM_RIGHT_ANKLE].min(vis[LM_RIGHT_HEEL].max(vis[LM_RIGHT_FOOT_INDEX])), // footR
    ];

    let prior_pose = relaxed_natural_prior_pose();
    let mut prior_targets = Vec::with_capacity(params.len());
    let mut prior_weights = Vec::with_capacity(params.len());

    for &(bi, ax) in &param_map {
        let bv = bone_vis[bi];
        let occ = ((OCCLUSION_VIS_THRESHOLD - bv) / OCCLUSION_VIS_THRESHOLD).clamp(0.0, 1.0) as f64;

        // 舒适度基础先验：锁骨、轴向扭转（ry）与解耦后的骨盆偏航角保持温和正则防漂移
        let (target_rad, base_reg) = if bi == BONE_HIPS && ax == 1 {
            // 锚定到相机解耦后的初值，防止 LM 逆向扭转全身对抗已对齐的机位角
            (base_eulers_rad[BONE_HIPS][1], 0.30)
        } else {
            let pr = (prior_pose.bone_eulers[bi][ax] as f64).to_radians();
            let reg = match (bi, ax) {
                (BONE_SHOULDER_L | BONE_SHOULDER_R, _) => 0.24,
                (BONE_UPPER_ARM_L | BONE_UPPER_ARM_R, 1) => 0.16,
                (BONE_UPPER_LEG_L | BONE_UPPER_LEG_R, 1) => 0.22,
                (BONE_LOWER_ARM_L | BONE_LOWER_ARM_R, 1) => 0.20,
                (BONE_HAND_L | BONE_HAND_R | BONE_FOOT_L | BONE_FOOT_R, _) => 0.16,
                _ => 0.08,
            };
            (pr, reg)
        };

        // 当 visibility < 0.4 时显著提升温和自然先验权重，防止被遮挡四肢乱拧
        let reg_w = base_reg + occ * 0.55 + occ * occ * 1.75;
        prior_targets.push(target_rad);
        prior_weights.push(reg_w);
    }

    // 6. 总残差维度：3D 骨骼方向 + 3D 末端轴向 + 2D 屏幕方向 + 遮挡/舒适度先验 + 脊柱/头颈平滑耦合
    let coupling_count = 6usize;
    let residual_count = dir3d_terms.len() * 3
        + axis3d_terms.len() * 3
        + dir2d_terms.len() * 2
        + params.len()
        + coupling_count;

    let mut world_mats = vec![DMat4::IDENTITY; fk.nodes.len()];
    let mut world_pos = vec![DVec3::ZERO; fk.nodes.len()];
    let mut world_rot = vec![DQuat::IDENTITY; fk.nodes.len()];
    let mut work_eulers = base_eulers_rad;

    let resolve_pt = |pt_ref: RigPointRef, mats: &[DMat4], pos: &[DVec3]| -> Option<DVec3> {
        match pt_ref {
            RigPointRef::Bone(bi) => fk.bone_pos(pos, bi),
            RigPointRef::HeadCenter => fk.head_center_pos(mats),
        }
    };

    solve_least_squares(
        &lower,
        &upper,
        residual_count,
        |p, out| {
            for (k, &(bi, ax)) in param_map.iter().enumerate() {
                work_eulers[bi][ax] = p[k];
            }
            fk.evaluate(
                &work_eulers,
                &mut world_mats,
                &mut world_pos,
                &mut world_rot,
            );

            let mut idx = 0usize;

            // (a) 尺度无关 3D 单位骨骼方向残差
            for term in &dir3d_terms {
                if let (Some(a), Some(b)) = (
                    resolve_pt(term.start, &world_mats, &world_pos),
                    resolve_pt(term.end, &world_mats, &world_pos),
                ) {
                    if let Some(d) = safe_norm_d(b - a) {
                        let diff = (d - term.target_dir) * term.weight;
                        out[idx] = diff.x;
                        out[idx + 1] = diff.y;
                        out[idx + 2] = diff.z;
                    } else {
                        out[idx] = 0.0;
                        out[idx + 1] = 0.0;
                        out[idx + 2] = 0.0;
                    }
                } else {
                    out[idx] = 0.0;
                    out[idx + 1] = 0.0;
                    out[idx + 2] = 0.0;
                }
                idx += 3;
            }

            // (b) 末端骨骼局部轴方向残差（头/腕/踝）
            for term in &axis3d_terms {
                if let Some(w_delta) = fk.bone_world_delta(&world_rot, term.bone_idx) {
                    let cur = w_delta.mul_vec3(term.local_axis);
                    let diff = (cur - term.target_dir) * term.weight;
                    out[idx] = diff.x;
                    out[idx + 1] = diff.y;
                    out[idx + 2] = diff.z;
                } else {
                    out[idx] = 0.0;
                    out[idx + 1] = 0.0;
                    out[idx + 2] = 0.0;
                }
                idx += 3;
            }

            // (c) 2D 屏幕投影方向残差
            for term in &dir2d_terms {
                if let (Some(a3), Some(b3)) = (
                    resolve_pt(term.start, &world_mats, &world_pos),
                    resolve_pt(term.end, &world_mats, &world_pos),
                ) {
                    if let (Some(a2), Some(b2)) = (
                        project_world_point_d(a3, &view_d, &proj_d, proj_w, proj_h),
                        project_world_point_d(b3, &view_d, &proj_d, proj_w, proj_h),
                    ) {
                        let v2 = b2 - a2;
                        let len2 = v2.length();
                        if len2 > 1e-4 {
                            let d2 = v2 / len2;
                            let diff = (d2 - term.target_dir) * term.weight;
                            out[idx] = diff.x;
                            out[idx + 1] = diff.y;
                        } else {
                            out[idx] = 0.0;
                            out[idx + 1] = 0.0;
                        }
                    } else {
                        out[idx] = 0.0;
                        out[idx + 1] = 0.0;
                    }
                } else {
                    out[idx] = 0.0;
                    out[idx + 1] = 0.0;
                }
                idx += 2;
            }

            // (d) 遮挡抗噪与舒适度先验正则
            for k in 0..p.len() {
                out[idx] = (p[k] - prior_targets[k]) * prior_weights[k];
                idx += 1;
            }

            // (e) 脊柱-胸腔 & 颈部(30%)-头部(70%) 协调平滑耦合
            for ax in 0..3 {
                out[idx] = (work_eulers[BONE_SPINE][ax] - work_eulers[BONE_CHEST][ax]) * 0.22;
                idx += 1;
            }
            for ax in 0..3 {
                out[idx] = (work_eulers[BONE_NECK][ax] - 0.43 * work_eulers[BONE_HEAD][ax]) * 0.22;
                idx += 1;
            }
        },
        &mut params,
        LM_MAX_ITERATIONS,
    );

    // 7. 写回优化结果（弧度 -> 度，并按解剖学规格裁剪）
    for (k, &(bi, ax)) in param_map.iter().enumerate() {
        work_eulers[bi][ax] = params[k];
    }
    for (bi, &name) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
        let degs = [
            work_eulers[bi][0].to_degrees() as f32,
            work_eulers[bi][1].to_degrees() as f32,
            work_eulers[bi][2].to_degrees() as f32,
        ];
        pose.set_bone(name, degs);
    }
}

// ============================================================================
// 4. 阶段 3：全身 + 双手五指联合精细拟合（裁剪 ROI + 整图回退 + 23-DOF 映射）
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct HandCropSpec {
    x0: f32,
    y0: f32,
    src_size: f32,
    out_size: u32,
    wrist_px: [f32; 2],
}

fn compute_hand_crop_spec(
    detected: &DetectedBodyPose,
    vis: &[f32; 33],
    img_w: u32,
    img_h: u32,
    lm_elbow: usize,
    lm_wrist: usize,
    lm_pinky: usize,
    lm_index: usize,
    lm_thumb: usize,
) -> Option<HandCropSpec> {
    if vis[lm_wrist] < HAND_MIN_WRIST_VIS {
        return None;
    }
    let w_px = Vec2::new(
        detected.landmarks_px[lm_wrist][0],
        detected.landmarks_px[lm_wrist][1],
    );
    if !w_px.is_finite() {
        return None;
    }

    let img_wf = img_w as f32;
    let img_hf = img_h as f32;
    // 若腕部严重超出画面外，不裁剪
    if w_px.x < -img_wf * 0.15
        || w_px.x > img_wf * 1.15
        || w_px.y < -img_hf * 0.15
        || w_px.y > img_hf * 1.15
    {
        return None;
    }

    let mut pts = Vec::with_capacity(4);
    pts.push(w_px);
    for &lm in &[lm_pinky, lm_index, lm_thumb] {
        if vis[lm] >= 0.20 {
            let p = Vec2::new(detected.landmarks_px[lm][0], detected.landmarks_px[lm][1]);
            if p.is_finite() {
                pts.push(p);
            }
        }
    }

    let center = if vis[lm_index] >= 0.25 && vis[lm_pinky] >= 0.25 {
        let pi = Vec2::new(
            detected.landmarks_px[lm_index][0],
            detected.landmarks_px[lm_index][1],
        );
        let pp = Vec2::new(
            detected.landmarks_px[lm_pinky][0],
            detected.landmarks_px[lm_pinky][1],
        );
        let pt = if vis[lm_thumb] >= 0.25 {
            Vec2::new(
                detected.landmarks_px[lm_thumb][0],
                detected.landmarks_px[lm_thumb][1],
            )
        } else {
            w_px
        };
        w_px * 0.35 + pi * 0.35 + pp * 0.20 + pt * 0.10
    } else if vis[lm_elbow] >= 0.25 {
        let e_px = Vec2::new(
            detected.landmarks_px[lm_elbow][0],
            detected.landmarks_px[lm_elbow][1],
        );
        if e_px.is_finite() {
            w_px + (w_px - e_px) * 0.28
        } else {
            w_px
        }
    } else {
        w_px
    };

    let mut max_rad = 0.0f32;
    for &p in &pts {
        max_rad = max_rad.max(p.distance(center));
    }
    let mut hand_span = max_rad * 2.0;

    // 结合前臂像素长度提供下限（防指尖重叠在腕部时裁剪框塌陷过小）
    if vis[lm_elbow] >= 0.25 {
        let e_px = Vec2::new(
            detected.landmarks_px[lm_elbow][0],
            detected.landmarks_px[lm_elbow][1],
        );
        if e_px.is_finite() {
            hand_span = hand_span.max(w_px.distance(e_px) * 0.65);
        }
    }

    let max_dim = img_wf.max(img_hf);
    let src_size = (hand_span * HAND_CROP_MARGIN_SCALE)
        .max(HAND_CROP_MIN_PX as f32)
        .min(max_dim * 1.15);
    let out_size = (src_size.round() as u32).clamp(HAND_CROP_MIN_PX, HAND_CROP_MAX_OUT_PX);

    Some(HandCropSpec {
        x0: center.x - src_size * 0.5,
        y0: center.y - src_size * 0.5,
        src_size,
        out_size,
        wrist_px: [w_px.x, w_px.y],
    })
}

/// 从源 RGBA8 图像双线性裁剪正方形局部区域（越界像素按边缘钳制填充，避免黑边干扰手掌检测器）
fn crop_square_rgba_bilinear(rgba: &[u8], img_w: u32, img_h: u32, spec: &HandCropSpec) -> Vec<u8> {
    let out_s = spec.out_size as usize;
    let mut buf = vec![0u8; out_s * out_s * 4];
    let wf = img_w as f32;
    let hf = img_h as f32;
    let wu = img_w as usize;
    let max_x = img_w.saturating_sub(1) as usize;
    let max_y = img_h.saturating_sub(1) as usize;
    let scale = spec.src_size / spec.out_size as f32;

    for dy in 0..out_s {
        let sy = (spec.y0 + (dy as f32 + 0.5) * scale - 0.5).clamp(0.0, (hf - 1.0).max(0.0));
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(max_y);
        let fy = sy - y0 as f32;
        let row_dst = dy * out_s * 4;

        for dx in 0..out_s {
            let sx = (spec.x0 + (dx as f32 + 0.5) * scale - 0.5).clamp(0.0, (wf - 1.0).max(0.0));
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(max_x);
            let fx = sx - x0 as f32;

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w01 = fx * (1.0 - fy);
            let w10 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let i00 = (y0 * wu + x0) * 4;
            let i01 = (y0 * wu + x1) * 4;
            let i10 = (y1 * wu + x0) * 4;
            let i11 = (y1 * wu + x1) * 4;
            let dst = row_dst + dx * 4;

            for c in 0..4 {
                let v = rgba[i00 + c] as f32 * w00
                    + rgba[i01 + c] as f32 * w01
                    + rgba[i10 + c] as f32 * w10
                    + rgba[i11 + c] as f32 * w11;
                buf[dst + c] = v.clamp(0.0, 255.0).round() as u8;
            }
        }
    }
    buf
}

fn select_hand_from_crop<'a>(
    hands: &'a [FittedHand],
    expected_side: HandSide,
    spec: &HandCropSpec,
) -> Option<&'a FittedHand> {
    let wrist_target = Vec2::from_array(spec.wrist_px);
    let max_dist = spec.src_size * 0.55;

    let hand_wrist_dist = |h: &FittedHand| -> f32 {
        let hx = spec.x0 + h.landmarks_2d_norm[0][0] * spec.src_size;
        let hy = spec.y0 + h.landmarks_2d_norm[0][1] * spec.src_size;
        Vec2::new(hx, hy).distance(wrist_target)
    };

    // 1. 优先匹配侧别完全一致且距目标腕部最近的手
    let side_match = hands
        .iter()
        .filter(|h| h.score >= HAND_MIN_DET_SCORE && h.side == expected_side)
        .min_by(|a, b| hand_wrist_dist(a).total_cmp(&hand_wrist_dist(b)));
    if let Some(h) = side_match {
        if hand_wrist_dist(h) <= max_dist {
            return Some(h);
        }
    }

    // 2. 局部裁剪仅检出一只手时，若腕部位置准确落在目标手腕附近则接纳（兼容手背/特殊角度左右翻判）
    if hands.len() == 1
        && hands[0].score >= HAND_MIN_DET_SCORE
        && hand_wrist_dist(&hands[0]) <= max_dist
    {
        return Some(&hands[0]);
    }

    None
}

fn fit_hands_for_body_pose(
    hand_engine: &PhotoPoseEngine,
    rgba: &[u8],
    img_w: u32,
    img_h: u32,
    detected: &DetectedBodyPose,
    vis: &[f32; 33],
    pose: &mut AnimeCustomPose,
) -> usize {
    let expected_bytes = (img_w as usize)
        .saturating_mul(img_h as usize)
        .saturating_mul(4);
    if img_w == 0 || img_h == 0 || rgba.len() < expected_bytes {
        return 0;
    }

    let rig = FitterRig::default_anatomical();
    let specs: [(HandSide, Option<HandCropSpec>); 2] = [
        (
            HandSide::Left,
            compute_hand_crop_spec(
                detected,
                vis,
                img_w,
                img_h,
                LM_LEFT_ELBOW,
                LM_LEFT_WRIST,
                LM_LEFT_PINKY,
                LM_LEFT_INDEX,
                LM_LEFT_THUMB,
            ),
        ),
        (
            HandSide::Right,
            compute_hand_crop_spec(
                detected,
                vis,
                img_w,
                img_h,
                LM_RIGHT_ELBOW,
                LM_RIGHT_WRIST,
                LM_RIGHT_PINKY,
                LM_RIGHT_INDEX,
                LM_RIGHT_THUMB,
            ),
        ),
    ];

    let mut fitted: [Option<AnimeHandPose>; 2] = [None, None];
    let mut need_full_fallback = false;

    // 1. 优先在左右手腕局部高清裁剪区域检测并拟合五指
    for (slot, &(side, spec_opt)) in specs.iter().enumerate() {
        let Some(spec) = spec_opt else {
            continue;
        };
        let crop_rgba = crop_square_rgba_bilinear(rgba, img_w, img_h, &spec);
        if let Ok(res) =
            hand_engine.detect_and_fit_rgba(&crop_rgba, spec.out_size, spec.out_size, &rig)
        {
            if let Some(hand) = select_hand_from_crop(&res.hands, side, &spec) {
                fitted[slot] = Some(fitted_hand_angles_to_anime_hand_pose(&hand.angles));
                continue;
            }
        }
        need_full_fallback = true;
    }

    // 2. 若任一可见手腕的局部裁剪未命中，回退整图检测一次，按侧别与腕部像素距离精准匹配
    if need_full_fallback {
        if let Ok(full_res) = hand_engine.detect_and_fit_rgba(rgba, img_w, img_h, &rig) {
            let wf = img_w as f32;
            let hf = img_h as f32;
            let img_diag = wf.hypot(hf).max(1.0);
            let mut used = vec![false; full_res.hands.len()];

            for (slot, &(side, spec_opt)) in specs.iter().enumerate() {
                if fitted[slot].is_some() {
                    continue;
                }
                let Some(spec) = spec_opt else {
                    continue;
                };
                let target_w = Vec2::from_array(spec.wrist_px);
                let other_w = specs[1 - slot].1.map(|s| Vec2::from_array(s.wrist_px));

                let mut best_idx: Option<usize> = None;
                let mut best_cost = f32::INFINITY;
                for (hi, h) in full_res.hands.iter().enumerate() {
                    if used[hi] || h.score < HAND_MIN_DET_SCORE {
                        continue;
                    }
                    let hw = Vec2::new(
                        h.landmarks_2d_norm[0][0] * wf,
                        h.landmarks_2d_norm[0][1] * hf,
                    );
                    let dist = hw.distance(target_w);
                    let max_accept = img_diag * 0.28;
                    if dist > max_accept {
                        continue;
                    }
                    // 若未匹配侧别，必须明显更靠近目标手腕才允许接纳
                    if h.side != side {
                        if let Some(ow) = other_w {
                            if dist >= hw.distance(ow) * 0.85 {
                                continue;
                            }
                        }
                    }
                    let side_penalty = if h.side == side { 0.0 } else { img_diag * 0.08 };
                    let cost = dist + side_penalty;
                    if cost < best_cost {
                        best_cost = cost;
                        best_idx = Some(hi);
                    }
                }

                if let Some(hi) = best_idx {
                    used[hi] = true;
                    fitted[slot] = Some(fitted_hand_angles_to_anime_hand_pose(
                        &full_res.hands[hi].angles,
                    ));
                }
            }
        }
    }

    let mut count = 0usize;
    if let Some(lh) = fitted[0] {
        pose.left_hand = lh.clamped();
        count += 1;
    }
    if let Some(rh) = fitted[1] {
        pose.right_hand = rh.clamped();
        count += 1;
    }
    count
}

/// 将 HandRef 23-DOF 关节角（弧度）映射为二次元人偶的 `AnimeHandPose`。
///
/// 23-DOF 索引约定（与 `handref::hand::HAND_DOF_SPECS` 严格一致）：
/// - 拇指：`0=CMC lift, 1=CMC across, 2=CMC twist, 3=MCP flex, 4=IP flex`
/// - 食指：`5=MCP flex, 6=MCP spread (+外展), 7=PIP flex, 8=DIP flex`
/// - 中指：`9=MCP flex, 10=MCP spread (+偏向食指), 11=PIP flex, 12=DIP flex`
/// - 无名指：`13=CMC cup, 14=MCP flex, 15=MCP spread (-外展), 16=PIP flex, 17=DIP flex`
/// - 小指：`18=CMC cup, 19=MCP flex, 20=MCP spread (-外展), 21=PIP flex, 22=DIP flex`
pub(crate) fn fitted_hand_angles_to_anime_hand_pose(
    angles: &[f32; HAND_ANGLE_COUNT],
) -> AnimeHandPose {
    let deg = |idx: usize| -> f32 {
        let v = angles[idx];
        if v.is_finite() { v.to_degrees() } else { 0.0 }
    };

    // 1. 大拇指弯曲度（MCP 3 + IP 4）
    let thumb_lift = deg(0);
    let thumb_across = deg(1);
    let thumb_mcp = deg(3);
    let thumb_ip = deg(4);
    let thumb_curl = (0.45 * (thumb_mcp / 58.0) + 0.55 * (thumb_ip / 92.0)).clamp(-0.25, 1.0);

    // 2. 四长指弯曲度（MCP / PIP / DIP 加权综合）
    let long_curl = |mcp_i: usize, pip_i: usize, dip_i: usize| -> f32 {
        let c =
            0.42 * (deg(mcp_i) / 88.0) + 0.42 * (deg(pip_i) / 100.0) + 0.16 * (deg(dip_i) / 70.0);
        c.clamp(-0.25, 1.0)
    };
    let index_curl = long_curl(5, 7, 8);
    let middle_curl = long_curl(9, 11, 12);
    let ring_curl = long_curl(14, 16, 17);
    let pinky_curl = long_curl(19, 21, 22);

    // 3. 拇指对掌内收度（综合 CMC across / lift，握拳时随指弯适度贴合掌心）
    let raw_oppose = ((thumb_across + 12.0) / 52.0) * 0.65 + ((thumb_lift + 6.0) / 52.0) * 0.45;
    let fist_assist = if thumb_curl > 0.55 && thumb_across >= -2.0 {
        (thumb_curl - 0.55) * 0.85
    } else {
        0.0
    };
    let thumb_oppose = (raw_oppose + fist_assist).clamp(0.0, 1.0);

    // 4. 五指张开/并拢度（仅对伸展手指加权统计，避免握拳指缝干扰；兼顾剪刀手 V 字分叉）
    let ext_w = |c: f32| -> f32 { (1.0 - c.clamp(0.0, 1.0) * 0.85).max(0.08) };
    let s_idx = deg(6);
    let s_mid = deg(10);
    let s_ring = -deg(15);
    let s_pinky = -deg(20);

    let w_idx = 1.0 * ext_w(index_curl);
    let w_mid = 0.35 * ext_w(middle_curl);
    let w_ring = 1.0 * ext_w(ring_curl);
    let w_pinky = 1.0 * ext_w(pinky_curl);
    let w_sum = (w_idx + w_mid + w_ring + w_pinky).max(1e-4);

    let mut spread_deg =
        (s_idx * w_idx + (s_mid * 1.5) * w_mid + s_ring * w_ring + s_pinky * w_pinky) / w_sum;
    // 剪刀手特化：食指与中指伸展而无名指弯曲时，额外捕捉食/中指相对夹角
    if index_curl < 0.25 && middle_curl < 0.25 && ring_curl > 0.55 {
        let v_gap = (s_idx - s_mid).max(0.0);
        spread_deg = spread_deg.max(v_gap * 1.15);
    }
    let spread = (spread_deg / 16.0).clamp(-0.5, 1.0);

    AnimeHandPose::new(
        [thumb_curl, index_curl, middle_curl, ring_curl, pinky_curl],
        spread,
        thumb_oppose,
    )
    .clamped()
}

// ============================================================================
// 5. 单元测试（合成姿态验证 + 23-DOF 手势映射 + 真机端到端闭环验证）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anime_pose::render_anime_pose_rgba;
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
}
