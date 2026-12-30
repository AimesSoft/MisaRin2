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

use glam::{Quat, Vec3};

use crate::anime_pose::{AnimeCustomPose, AnimePoseAsset};
use crate::anime_pose_detector::{DetectedBodyPose, PoseLandmarkDetector};
use crate::anime_pose_ik::apply_auto_ground;
use crate::handref::photo_pose::PhotoPoseEngine;

mod hand_fit;
mod init_pose;
mod lm_solver;

#[cfg(test)]
mod tests;

#[cfg(test)]
use hand_fit::fitted_hand_angles_to_anime_hand_pose;
use hand_fit::fit_hands_for_body_pose;
use init_pose::{build_analytical_initial_pose, estimate_camera_orientation, wrap_deg_180};
#[cfg(test)]
use init_pose::node_world_delta_quat;
use lm_solver::refine_pose_with_bounded_lm;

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

