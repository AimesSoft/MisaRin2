//! 二次元人偶（三渲二视角矫正）GLB 加载、骨骼固定姿势、打光预设与离线/实时软件光栅化渲染器。
//!
//! 设计目标：
//! - 零新增外部依赖：基于 `glam` + `serde_json` + `image` (PNG) + `rayon`（原生多核），全六端（含 WASM）一致运行；
//! - 1:1 承接 `design-demos/anime-pose-lab/algorithms.js` 的 6×7 双线性 C² 视角形变、旧版 10 点 RBF、
//!   远侧眼微调、横顔の口、头部法线球面化、程序化 Face SDF 与 Inverted-Hull 平滑法线描边；
//! - 面向画师工作流：固定模特姿势库、多机位预设、多套打光预设（含「太阳自然光」按时间自动演算高度角与冷暖色温）
//!   及透明底高分辨率画布烘焙。

use std::collections::HashMap;

use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use thiserror::Error;

mod asset;
mod gltf_loader;
mod lighting;
mod lineart;
mod lower_body;
mod presets;
mod render;
mod rig;
mod studio_preview;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_render;

pub use asset::AnimePoseAsset;
pub(crate) use lighting::{
    build_procedural_face_sdf, evaluate_anime_feature_weights, evaluate_classic_rbf_weights,
    evaluate_grid_6x7_weights, sample_face_sdf, smoothstep,
};
pub use lighting::{AnimePoseRenderParams, ResolvedAnimeLighting, resolve_anime_lighting};
pub use presets::{
    ANIME_BONE_DOF_SPECS, ANIME_POSE_BONE_NAMES, AnimeBodyMorphSpec, AnimeBodyShapeParams,
    AnimeBoneDofSpec, AnimeBuiltinBustPreset, AnimeBuiltinHandPose, AnimeBuiltinPose,
    AnimeCustomPose, AnimeHandPose, BUILTIN_ANIME_BUST_PRESETS, BUILTIN_ANIME_HAND_POSES,
    BUILTIN_ANIME_POSES, find_bone_dof_spec, find_builtin_bust_preset, find_builtin_hand_pose,
    find_builtin_pose,
};
pub use render::{render_anime_pose_rgba, render_anime_pose_studio_rgba};
use render::{
    PrimDrawData, TransformedVert, build_pose_shadow_map, composite_studio_overlays,
    render_pose_frame,
};
pub(crate) use rig::{DualQuat, blend_dual_quats, is_rigid_mat4};
#[cfg(test)]
use rig::populate_body_shape_morph_weights;
pub use rig::{
    anatomical_bone_quat, clamp_anatomical_bone_degs, quat_to_anatomical_bone_degs,
};
use rig::BodySurface;
#[cfg(test)]
use rig::{anatomical_joint_quat, populate_hand_finger_rotations};
pub use studio_preview::AnimePoseStudioRenderer;

#[derive(Debug, Error)]
pub enum AnimePoseError {
    #[error("无效的 GLB 文件头或版本不受支持")]
    InvalidGlbHeader,
    #[error("GLB 缺少 JSON 或 BIN 数据块")]
    MissingGlbChunk,
    #[error("GLB JSON 解析失败: {0}")]
    JsonParse(String),
    #[error("GLB 缓冲区或访问器越界: {0}")]
    InvalidAccessor(String),
    #[error("GLB 中未找到可渲染网格")]
    NoMeshFound,
    #[error("内嵌 PNG 贴图解码失败: {0}")]
    TextureDecode(String),
}

/// 渲染风格模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AnimeRenderMode {
    /// 赛璐珞二分上色 + Face SDF
    #[default]
    Cel,
    /// 起稿线稿素白体模
    Sketch,
    /// 素描体积灰模（半兰伯特 + 天地光）
    Sculpt,
    /// 二分黑白光影块（Notan，含真实自阴影与 2× SSAA）
    Notan,
    /// 屏幕空间商业级线稿（LineArt，可选 2/3 阶明暗与透明底纯墨线）
    LineArt,
}

/// 预设打光类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AnimeLightingPreset {
    /// 太阳自然光（按时间 5:00-20:00 自动演算出太阳仰角、方位与晨/午/夕色温）
    #[default]
    Sun,
    /// 棚拍柔光（三点布光）
    Studio,
    /// 动漫逆光轮廓
    Backlight,
    /// 戏剧顶光
    TopDrama,
    /// 月夜冷光
    Moonlight,
    /// 双色霓虹（冷暖双光）
    NeonDual,
}

impl AnimeLightingPreset {
    pub fn as_id(self) -> &'static str {
        match self {
            Self::Sun => "sun",
            Self::Studio => "studio",
            Self::Backlight => "backlight",
            Self::TopDrama => "top_drama",
            Self::Moonlight => "moonlight",
            Self::NeonDual => "neon_dual",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "sun" => Self::Sun,
            "studio" => Self::Studio,
            "backlight" | "rim" => Self::Backlight,
            "top_drama" | "top" => Self::TopDrama,
            "moonlight" | "night" => Self::Moonlight,
            "neon_dual" | "neon" => Self::NeonDual,
            _ => Self::Sun,
        }
    }
}

/// 预设摄影机角度
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AnimeCameraPreset {
    #[default]
    FrontFull,
    FaceFront,
    Face34,
    FaceProfile,
    LowAngle,
    HighAngle,
    WideAction,
}

impl AnimeCameraPreset {
    pub fn as_id(self) -> &'static str {
        match self {
            Self::FrontFull => "front_full",
            Self::FaceFront => "face_front",
            Self::Face34 => "face_34",
            Self::FaceProfile => "face_profile",
            Self::LowAngle => "low_angle",
            Self::HighAngle => "high_angle",
            Self::WideAction => "wide_action",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "front_full" => Self::FrontFull,
            "face_front" => Self::FaceFront,
            "face_34" => Self::Face34,
            "face_profile" => Self::FaceProfile,
            "low_angle" => Self::LowAngle,
            "high_angle" => Self::HighAngle,
            "wide_action" => Self::WideAction,
            _ => Self::FrontFull,
        }
    }

    /// 返回 (yaw_deg, pitch_deg, distance, target_y, fov_deg)
    pub fn default_camera(self) -> (f32, f32, f32, f32, f32) {
        match self {
            Self::FrontFull => (0.0, -2.0, 2.96, 0.79, 34.0),
            Self::FaceFront => (0.0, 0.0, 0.78, 1.43, 32.0),
            Self::Face34 => (36.0, -4.0, 0.80, 1.43, 32.0),
            Self::FaceProfile => (88.0, -1.0, 0.82, 1.43, 32.0),
            Self::LowAngle => (20.0, 26.0, 1.52, 1.16, 44.0),
            Self::HighAngle => (24.0, -34.0, 1.55, 1.12, 40.0),
            Self::WideAction => (18.0, -4.0, 1.42, 1.02, 58.0),
        }
    }
}


#[derive(Debug, Clone, Deserialize)]
pub struct AnimeModelMeta {
    #[serde(default = "default_head_radius")]
    pub head_radius: f32,
    #[serde(default = "default_head_local_offset")]
    pub head_local_offset_gltf: [f32; 3],
    #[serde(default = "default_face_guide_norm_ys")]
    pub face_guide_norm_ys: [f32; 4],
    #[serde(default = "default_rest_arm_abduction")]
    pub rest_arm_abduction_deg: f32,
    #[serde(default)]
    pub body_morph_specs: Vec<AnimeBodyMorphSpec>,
}

fn default_head_radius() -> f32 {
    0.1369
}
fn default_head_local_offset() -> [f32; 3] {
    [0.0, 0.1117, 0.0154]
}
fn default_face_guide_norm_ys() -> [f32; 4] {
    [-0.0377, -0.2471, -0.4649, -0.6718]
}
fn default_rest_arm_abduction() -> f32 {
    57.92
}

impl Default for AnimeModelMeta {
    fn default() -> Self {
        Self {
            head_radius: default_head_radius(),
            head_local_offset_gltf: default_head_local_offset(),
            face_guide_norm_ys: default_face_guide_norm_ys(),
            rest_arm_abduction_deg: default_rest_arm_abduction(),
            body_morph_specs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    /// sRGB RGBA8（0..255）
    pub rgba: Vec<u8>,
}

impl DecodedTexture {
    #[inline]
    pub(crate) fn sample_bilinear_rgb(&self, uv: Vec2) -> Vec3 {
        if self.width == 0 || self.height == 0 || self.rgba.is_empty() {
            return Vec3::ONE;
        }
        let u = uv.x.rem_euclid(1.0);
        let v = uv.y.rem_euclid(1.0);
        let fx = u * (self.width as f32 - 1.0);
        let fy = v * (self.height as f32 - 1.0);
        let x0 = (fx.floor() as u32).min(self.width - 1);
        let y0 = (fy.floor() as u32).min(self.height - 1);
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let fetch = |x: u32, y: u32| -> Vec3 {
            let idx = ((y * self.width + x) * 4) as usize;
            Vec3::new(
                self.rgba[idx] as f32 / 255.0,
                self.rgba[idx + 1] as f32 / 255.0,
                self.rgba[idx + 2] as f32 / 255.0,
            )
        };
        let c00 = fetch(x0, y0);
        let c10 = fetch(x1, y0);
        let c01 = fetch(x0, y1);
        let c11 = fetch(x1, y1);
        let c0 = c00.lerp(c10, tx);
        let c1 = c01.lerp(c11, tx);
        c0.lerp(c1, ty)
    }

    #[inline]
    pub(crate) fn sample_bilinear_rgba(&self, uv: Vec2) -> [f32; 4] {
        if self.width == 0 || self.height == 0 || self.rgba.is_empty() {
            return [0.0, 0.0, 0.0, 0.0];
        }
        let u = uv.x.rem_euclid(1.0);
        let v = uv.y.rem_euclid(1.0);
        let fx = u * (self.width as f32 - 1.0);
        let fy = v * (self.height as f32 - 1.0);
        let x0 = (fx.floor() as u32).min(self.width - 1);
        let y0 = (fy.floor() as u32).min(self.height - 1);
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let fetch = |x: u32, y: u32| -> [f32; 4] {
            let idx = ((y * self.width + x) * 4) as usize;
            let a = self.rgba[idx + 3] as f32 / 255.0;
            [
                (self.rgba[idx] as f32 / 255.0) * a,
                (self.rgba[idx + 1] as f32 / 255.0) * a,
                (self.rgba[idx + 2] as f32 / 255.0) * a,
                a,
            ]
        };
        let c00 = fetch(x0, y0);
        let c10 = fetch(x1, y0);
        let c01 = fetch(x0, y1);
        let c11 = fetch(x1, y1);
        let mut p = [0.0f32; 4];
        for i in 0..4 {
            let r0 = c00[i] + (c10[i] - c00[i]) * tx;
            let r1 = c01[i] + (c11[i] - c01[i]) * tx;
            p[i] = r0 + (r1 - r0) * ty;
        }
        if p[3] > 1e-5 {
            let inv = 1.0 / p[3];
            [
                (p[0] * inv).clamp(0.0, 1.0),
                (p[1] * inv).clamp(0.0, 1.0),
                (p[2] * inv).clamp(0.0, 1.0),
                p[3].clamp(0.0, 1.0),
            ]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct MorphTargetData {
    pub(crate) positions: Vec<Vec3>,
    pub(crate) normals: Vec<Vec3>,
}


#[derive(Debug, Clone)]
struct AnimePrimitive {
    is_head: bool,
    texture_index: Option<usize>,
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    /// 平滑描边法线（模型空间单位向量）与分区描边权重 mask
    smooth_normals: Vec<Vec3>,
    outline_masks: Vec<f32>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
    morphs: HashMap<String, MorphTargetData>,
    body_surface: BodySurface,
}

#[derive(Debug, Clone)]
struct SkeletonNode {
    name: String,
    parent: Option<usize>,
    rest_translation: Vec3,
    rest_rotation: Quat,
    rest_scale: Vec3,
    /// 解剖学中立站姿（双臂自然垂于体侧、掌心朝内、拇指朝前）下的节点局部旋转
    neutral_rotation: Quat,
    /// 预计算的父节点中立站姿世界旋转（用于把解剖局部轴旋转无畸变映射到任意绑定姿态）
    neutral_parent_world_quat: Quat,
    neutral_parent_world_quat_inv: Quat,
    /// 预计算的节点中立站姿世界旋转与世界坐标（供 IK/FK 与外部姿态重定位查询）
    neutral_world_quat: Quat,
    neutral_world_pos: Vec3,
}

/// 骨骼节点在解剖中立站姿（I-Pose）下的变换元数据（供 IK/FK 与外部识姿重定位使用）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimeNodeNeutralInfo {
    pub node_index: usize,
    pub parent_index: Option<usize>,
    pub rest_translation: Vec3,
    pub rest_rotation: Quat,
    pub rest_scale: Vec3,
    pub neutral_local_rotation: Quat,
    pub neutral_parent_world_quat: Quat,
    pub neutral_world_quat: Quat,
    pub neutral_world_pos: Vec3,
}

#[derive(Debug, Clone, Copy)]
struct FootSoleSample {
    rest_pos: Vec3,
    joints: [u16; 4],
    weights: [f32; 4],
}

