//! 二次元人偶（三渲二视角矫正）GLB 加载、骨骼固定姿势、打光预设与离线/实时软件光栅化渲染器。
//!
//! 设计目标：
//! - 零新增外部依赖：基于 `glam` + `serde_json` + `image` (PNG) + `rayon`（原生多核），全六端（含 WASM）一致运行；
//! - 1:1 承接 `design-demos/anime-pose-lab/algorithms.js` 的 6×7 双线性 C² 视角形变、旧版 10 点 RBF、
//!   远侧眼微调、横顔の口、头部法线球面化、程序化 Face SDF 与 Inverted-Hull 平滑法线描边；
//! - 面向画师工作流：固定模特姿势库、多机位预设、多套打光预设（含「太阳自然光」按时间自动演算高度角与冷暖色温）
//!   及透明底高分辨率画布烘焙。

use std::collections::HashMap;
use std::f32::consts::PI;

use glam::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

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
            Self::FrontFull => (0.0, 4.0, 2.52, 0.86, 34.0),
            Self::FaceFront => (0.0, 0.0, 0.78, 1.43, 32.0),
            Self::Face34 => (36.0, -4.0, 0.80, 1.43, 32.0),
            Self::FaceProfile => (88.0, -1.0, 0.82, 1.43, 32.0),
            Self::LowAngle => (20.0, 26.0, 1.52, 1.16, 44.0),
            Self::HighAngle => (24.0, -34.0, 1.55, 1.12, 40.0),
            Self::WideAction => (18.0, -4.0, 1.42, 1.02, 58.0),
        }
    }
}

/// 内置固定模特姿势元数据
#[derive(Debug, Clone)]
pub struct AnimeBuiltinPose {
    pub id: &'static str,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub hips_offset: [f32; 3],
    /// 骨骼欧拉角旋转（XYZ 顺序，单位：度）
    pub rotations: &'static [(&'static str, [f32; 3])],
}

pub const BUILTIN_ANIME_POSES: &[AnimeBuiltinPose] = &[
    AnimeBuiltinPose {
        id: "stand_natural",
        label_zh: "自然站姿",
        label_en: "Natural Stand",
        hips_offset: [0.0, 0.0, 0.0],
        rotations: &[
            ("hips", [0.0, -8.0, 3.0]),
            ("spine", [2.0, 6.0, -3.0]),
            ("chest", [0.0, 6.0, -2.0]),
            ("neck", [2.0, 4.0, 2.0]),
            ("head", [-3.0, 6.0, 4.0]),
            ("upperArmL", [6.0, 0.0, 14.0]),
            ("lowerArmL", [-16.0, 0.0, 6.0]),
            ("handL", [0.0, 0.0, 8.0]),
            ("upperArmR", [8.0, 0.0, -16.0]),
            ("lowerArmR", [-22.0, 0.0, -6.0]),
            ("handR", [0.0, 0.0, -6.0]),
            ("upperLegL", [-4.0, 8.0, 5.0]),
            ("lowerLegL", [8.0, 0.0, 0.0]),
            ("footL", [-4.0, 4.0, -4.0]),
            ("upperLegR", [3.0, -6.0, -2.0]),
            ("lowerLegR", [4.0, 0.0, 0.0]),
            ("footR", [-6.0, -4.0, 2.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "hands_on_hips",
        label_zh: "叉腰立绘",
        label_en: "Hands on Hips",
        hips_offset: [0.0, 0.0, 0.0],
        rotations: &[
            ("hips", [0.0, 12.0, -5.0]),
            ("spine", [-4.0, -8.0, 4.0]),
            ("chest", [-4.0, -6.0, 3.0]),
            ("neck", [4.0, -4.0, -3.0]),
            ("head", [2.0, -8.0, -6.0]),
            ("upperArmL", [12.0, -16.0, 46.0]),
            ("lowerArmL", [-28.0, -58.0, 72.0]),
            ("handL", [0.0, 0.0, -24.0]),
            ("upperArmR", [10.0, 14.0, -44.0]),
            ("lowerArmR", [-26.0, 56.0, -70.0]),
            ("handR", [0.0, 0.0, 24.0]),
            ("upperLegL", [-6.0, 12.0, 8.0]),
            ("lowerLegL", [6.0, 0.0, 0.0]),
            ("footL", [-2.0, 6.0, -6.0]),
            ("upperLegR", [4.0, -8.0, -3.0]),
            ("lowerLegR", [12.0, 0.0, 0.0]),
            ("footR", [-14.0, -6.0, 2.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "look_back",
        label_zh: "回眸侧看",
        label_en: "Look Back",
        hips_offset: [0.0, 0.0, 0.0],
        rotations: &[
            ("hips", [0.0, -142.0, 4.0]),
            ("spine", [4.0, 24.0, -4.0]),
            ("chest", [4.0, 34.0, -4.0]),
            ("neck", [-2.0, 22.0, 4.0]),
            ("head", [-5.0, 36.0, 6.0]),
            ("upperArmL", [14.0, 0.0, 18.0]),
            ("lowerArmL", [-34.0, 0.0, 10.0]),
            ("handL", [10.0, 0.0, 14.0]),
            ("upperArmR", [-18.0, 12.0, -16.0]),
            ("lowerArmR", [-52.0, 0.0, -18.0]),
            ("handR", [-12.0, 0.0, -8.0]),
            ("upperLegL", [-6.0, 8.0, 4.0]),
            ("lowerLegL", [12.0, 0.0, 0.0]),
            ("footL", [-4.0, 0.0, 0.0]),
            ("upperLegR", [8.0, -6.0, -3.0]),
            ("lowerLegR", [10.0, 0.0, 0.0]),
            ("footR", [-14.0, 0.0, 0.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "reach_camera",
        label_zh: "向镜头伸手",
        label_en: "Reach Camera",
        hips_offset: [0.0, -0.02, 0.0],
        rotations: &[
            ("hips", [4.0, -18.0, 4.0]),
            ("spine", [6.0, 12.0, -3.0]),
            ("chest", [6.0, 14.0, -4.0]),
            ("neck", [-4.0, 6.0, 2.0]),
            ("head", [-6.0, 12.0, 6.0]),
            ("upperArmL", [-76.0, 18.0, 12.0]),
            ("lowerArmL", [-18.0, -12.0, 6.0]),
            ("handL", [18.0, 8.0, -12.0]),
            ("upperArmR", [24.0, -10.0, -28.0]),
            ("lowerArmR", [-42.0, 0.0, -8.0]),
            ("handR", [12.0, 0.0, 10.0]),
            ("upperLegL", [-12.0, 10.0, 6.0]),
            ("lowerLegL", [22.0, 0.0, 0.0]),
            ("footL", [-8.0, 0.0, -5.0]),
            ("upperLegR", [14.0, -10.0, -4.0]),
            ("lowerLegR", [16.0, 0.0, 0.0]),
            ("footR", [-18.0, 0.0, 4.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "sit_cute",
        label_zh: "坐姿托腮",
        label_en: "Cute Sit",
        hips_offset: [0.0, -0.34, 0.0],
        rotations: &[
            ("hips", [-8.0, -10.0, 0.0]),
            ("spine", [10.0, 6.0, -3.0]),
            ("chest", [8.0, 8.0, -2.0]),
            ("neck", [-4.0, 4.0, 3.0]),
            ("head", [-8.0, 8.0, 8.0]),
            ("upperArmL", [-46.0, 22.0, 16.0]),
            ("lowerArmL", [-102.0, 24.0, 18.0]),
            ("handL", [12.0, 0.0, 16.0]),
            ("upperArmR", [18.0, -8.0, -24.0]),
            ("lowerArmR", [-28.0, 0.0, -10.0]),
            ("handR", [48.0, 0.0, 12.0]),
            ("upperLegL", [-82.0, 14.0, 8.0]),
            ("lowerLegL", [92.0, 0.0, 0.0]),
            ("footL", [18.0, 0.0, -6.0]),
            ("upperLegR", [-78.0, -10.0, -4.0]),
            ("lowerLegR", [84.0, 0.0, 0.0]),
            ("footR", [24.0, 0.0, 4.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "jump_dynamic",
        label_zh: "轻盈跳跃",
        label_en: "Dynamic Jump",
        hips_offset: [0.0, 0.14, 0.0],
        rotations: &[
            ("hips", [-10.0, 18.0, -8.0]),
            ("spine", [-6.0, -10.0, 6.0]),
            ("chest", [-8.0, -14.0, 6.0]),
            ("neck", [6.0, -6.0, -4.0]),
            ("head", [8.0, -12.0, -8.0]),
            ("upperArmL", [-126.0, 16.0, 26.0]),
            ("lowerArmL", [-32.0, 0.0, 18.0]),
            ("handL", [18.0, 0.0, 14.0]),
            ("upperArmR", [24.0, -14.0, -52.0]),
            ("lowerArmR", [-48.0, 0.0, -16.0]),
            ("handR", [14.0, 0.0, -12.0]),
            ("upperLegL", [-54.0, 12.0, 12.0]),
            ("lowerLegL", [88.0, 0.0, 0.0]),
            ("footL", [34.0, 0.0, 0.0]),
            ("upperLegR", [22.0, -8.0, -8.0]),
            ("lowerLegR", [64.0, 0.0, 0.0]),
            ("footR", [42.0, 0.0, 0.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "lean_forward",
        label_zh: "俯身贴近",
        label_en: "Lean Forward",
        hips_offset: [0.0, -0.06, 0.05],
        rotations: &[
            ("hips", [24.0, 6.0, -3.0]),
            ("spine", [18.0, -4.0, 2.0]),
            ("chest", [14.0, -4.0, 2.0]),
            ("neck", [-22.0, 0.0, 0.0]),
            ("head", [-24.0, -4.0, 7.0]),
            ("upperArmL", [34.0, -12.0, 18.0]),
            ("lowerArmL", [-36.0, 0.0, 14.0]),
            ("handL", [12.0, 0.0, 10.0]),
            ("upperArmR", [32.0, 12.0, -20.0]),
            ("lowerArmR", [-42.0, 0.0, -12.0]),
            ("handR", [14.0, 0.0, -10.0]),
            ("upperLegL", [-22.0, 6.0, 4.0]),
            ("lowerLegL", [18.0, 0.0, 0.0]),
            ("footL", [6.0, 0.0, -4.0]),
            ("upperLegR", [-14.0, -8.0, -4.0]),
            ("lowerLegR", [14.0, 0.0, 0.0]),
            ("footR", [4.0, 0.0, 4.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "t_pose",
        label_zh: "标准 A-Pose",
        label_en: "Standard A-Pose",
        hips_offset: [0.0, 0.0, 0.0],
        rotations: &[
            ("upperArmL", [0.0, 0.0, 18.0]),
            ("upperArmR", [0.0, 0.0, -18.0]),
            ("upperLegL", [0.0, 0.0, 2.0]),
            ("upperLegR", [0.0, 0.0, -2.0]),
        ],
    },
];

pub fn find_builtin_pose(id: &str) -> &'static AnimeBuiltinPose {
    BUILTIN_ANIME_POSES
        .iter()
        .find(|p| p.id == id.trim())
        .unwrap_or(&BUILTIN_ANIME_POSES[0])
}

/// 6×7 视角网格坐标（与 `algorithms.js` 及 `anime_female_6head.glb` 完全一致）
const GRID_PITCHES: [f32; 6] = [38.0, 22.0, 0.0, -18.0, -36.0, -52.0];
const GRID_YAWS: [f32; 7] = [90.0, 60.0, 30.0, 0.0, -30.0, -60.0, -90.0];

const CLASSIC_RBF_ANCHORS: &[(&str, f32, f32)] = &[
    ("vd_yaw_45_l", -45.0, 0.0),
    ("vd_yaw_45_r", 45.0, 0.0),
    ("vd_yaw_90_l", -90.0, 0.0),
    ("vd_yaw_90_r", 90.0, 0.0),
    ("vd_pitch_up_45", 0.0, 45.0),
    ("vd_pitch_down_45", 0.0, -45.0),
    ("vd_diag_up_l", -45.0, 38.0),
    ("vd_diag_up_r", 45.0, 38.0),
    ("vd_diag_down_l", -45.0, -38.0),
    ("vd_diag_down_r", 45.0, -38.0),
];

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
    fn sample_bilinear_rgb(&self, uv: Vec2) -> Vec3 {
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
}

#[derive(Debug, Clone)]
struct MorphTargetData {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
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
}

#[derive(Debug, Clone)]
struct SkeletonNode {
    name: String,
    parent: Option<usize>,
    rest_translation: Vec3,
    rest_rotation: Quat,
    rest_scale: Vec3,
    /// 预计算的父节点 Rest 世界旋转（用于 1:1 复现世界直觉轴骨骼旋转）
    rest_parent_world_quat: Quat,
    rest_parent_world_quat_inv: Quat,
}

#[derive(Debug, Clone)]
pub struct AnimePoseAsset {
    primitives: Vec<AnimePrimitive>,
    textures: Vec<DecodedTexture>,
    nodes: Vec<SkeletonNode>,
    /// 节点拓扑排序（父节点永远在子节点之前）
    node_order: Vec<usize>,
    /// 骨骼皮肤关节索引 -> 节点索引
    skin_joints: Vec<usize>,
    inverse_bind_matrices: Vec<Mat4>,
    head_node_index: Option<usize>,
    hips_node_index: Option<usize>,
    use_grid_6x7: bool,
    pub meta: AnimeModelMeta,
    face_sdf: Vec<f32>,
    face_sdf_size: u32,
}

impl AnimePoseAsset {
    pub fn from_glb_bytes(
        glb: &[u8],
        meta_json: Option<&[u8]>,
    ) -> Result<Self, AnimePoseError> {
        if glb.len() < 20 {
            return Err(AnimePoseError::InvalidGlbHeader);
        }
        let magic = u32::from_le_bytes(glb[0..4].try_into().unwrap());
        let version = u32::from_le_bytes(glb[4..8].try_into().unwrap());
        if magic != 0x4654_6C67 || version != 2 {
            return Err(AnimePoseError::InvalidGlbHeader);
        }

        let mut offset = 12usize;
        let mut json_bytes: Option<&[u8]> = None;
        let mut bin_bytes: Option<&[u8]> = None;
        while offset + 8 <= glb.len() {
            let chunk_len = u32::from_le_bytes(glb[offset..offset + 4].try_into().unwrap()) as usize;
            let chunk_type = u32::from_le_bytes(glb[offset + 4..offset + 8].try_into().unwrap());
            offset += 8;
            if offset + chunk_len > glb.len() {
                break;
            }
            let slice = &glb[offset..offset + chunk_len];
            match chunk_type {
                0x4E4F_534A => json_bytes = Some(slice), // JSON
                0x004E_4942 => bin_bytes = Some(slice),  // BIN
                _ => {}
            }
            offset += chunk_len;
        }
        let json_slice = json_bytes.ok_or(AnimePoseError::MissingGlbChunk)?;
        let bin = bin_bytes.ok_or(AnimePoseError::MissingGlbChunk)?;
        let doc: serde_json::Value = serde_json::from_slice(json_slice)
            .map_err(|e| AnimePoseError::JsonParse(e.to_string()))?;

        let meta = meta_json
            .and_then(|b| serde_json::from_slice::<AnimeModelMeta>(b).ok())
            .unwrap_or_default();

        // 1. 解码所有内嵌 PNG 贴图
        let buffer_views = doc
            .get("bufferViews")
            .and_then(|v| v.as_array())
            .ok_or_else(|| AnimePoseError::InvalidAccessor("missing bufferViews".into()))?;
        let accessors = doc
            .get("accessors")
            .and_then(|v| v.as_array())
            .ok_or_else(|| AnimePoseError::InvalidAccessor("missing accessors".into()))?;

        let mut images = Vec::new();
        if let Some(img_arr) = doc.get("images").and_then(|v| v.as_array()) {
            for img_val in img_arr {
                if let Some(bv_idx) = img_val.get("bufferView").and_then(|v| v.as_u64()) {
                    let slice = read_buffer_view(bin, buffer_views, bv_idx as usize)?;
                    let dyn_img = image::load_from_memory(slice)
                        .map_err(|e| AnimePoseError::TextureDecode(e.to_string()))?;
                    let rgba = dyn_img.to_rgba8();
                    images.push(DecodedTexture {
                        width: rgba.width(),
                        height: rgba.height(),
                        rgba: rgba.into_raw(),
                    });
                } else {
                    images.push(DecodedTexture {
                        width: 1,
                        height: 1,
                        rgba: vec![246, 241, 238, 255],
                    });
                }
            }
        }

        // texture -> image index 映射
        let mut tex_to_img = Vec::new();
        if let Some(tex_arr) = doc.get("textures").and_then(|v| v.as_array()) {
            for t in tex_arr {
                tex_to_img.push(t.get("source").and_then(|v| v.as_u64()).map(|v| v as usize));
            }
        }
        // material -> (name, image_index)
        let mut materials_info: Vec<(String, Option<usize>)> = Vec::new();
        if let Some(mat_arr) = doc.get("materials").and_then(|v| v.as_array()) {
            for m in mat_arr {
                let name = m
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let img_idx = m
                    .get("pbrMetallicRoughness")
                    .and_then(|p| p.get("baseColorTexture"))
                    .and_then(|t| t.get("index"))
                    .and_then(|v| v.as_u64())
                    .and_then(|ti| tex_to_img.get(ti as usize).copied().flatten());
                materials_info.push((name, img_idx));
            }
        }

        // 2. 解析节点与骨骼层级
        let mut nodes = Vec::new();
        let node_arr = doc
            .get("nodes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        for n in &node_arr {
            let name = n
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let t = read_vec3_opt(n.get("translation")).unwrap_or(Vec3::ZERO);
            let r = read_quat_opt(n.get("rotation")).unwrap_or(Quat::IDENTITY);
            let s = read_vec3_opt(n.get("scale")).unwrap_or(Vec3::ONE);
            nodes.push(SkeletonNode {
                name,
                parent: None,
                rest_translation: t,
                rest_rotation: r,
                rest_scale: s,
                rest_parent_world_quat: Quat::IDENTITY,
                rest_parent_world_quat_inv: Quat::IDENTITY,
            });
        }
        for (pi, n) in node_arr.iter().enumerate() {
            if let Some(children) = n.get("children").and_then(|v| v.as_array()) {
                for c in children {
                    if let Some(ci) = c.as_u64() {
                        if let Some(child) = nodes.get_mut(ci as usize) {
                            child.parent = Some(pi);
                        }
                    }
                }
            }
        }
        // 拓扑排序（父在子前）
        let mut node_order = Vec::with_capacity(nodes.len());
        let mut visited = vec![false; nodes.len()];
        fn dfs_node(idx: usize, nodes: &[SkeletonNode], visited: &mut [bool], order: &mut Vec<usize>) {
            if visited[idx] {
                return;
            }
            if let Some(p) = nodes[idx].parent {
                dfs_node(p, nodes, visited, order);
            }
            visited[idx] = true;
            order.push(idx);
        }
        for i in 0..nodes.len() {
            dfs_node(i, &nodes, &mut visited, &mut node_order);
        }

        // 计算每个节点的 Rest 世界旋转与父节点 Rest 世界旋转
        let mut rest_world_quats = vec![Quat::IDENTITY; nodes.len()];
        for &ni in &node_order {
            let parent_q = nodes[ni]
                .parent
                .map(|p| rest_world_quats[p])
                .unwrap_or(Quat::IDENTITY);
            nodes[ni].rest_parent_world_quat = parent_q;
            nodes[ni].rest_parent_world_quat_inv = parent_q.conjugate();
            rest_world_quats[ni] = (parent_q * nodes[ni].rest_rotation).normalize();
        }

        // 3. 解析 Skin
        let mut skin_joints = Vec::new();
        let mut inverse_bind_matrices = Vec::new();
        if let Some(skin0) = doc
            .get("skins")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
        {
            if let Some(j_arr) = skin0.get("joints").and_then(|v| v.as_array()) {
                for j in j_arr {
                    if let Some(ji) = j.as_u64() {
                        skin_joints.push(ji as usize);
                    }
                }
            }
            if let Some(ibm_idx) = skin0.get("inverseBindMatrices").and_then(|v| v.as_u64()) {
                inverse_bind_matrices = read_mat4_accessor(bin, buffer_views, accessors, ibm_idx as usize)?;
            }
        }
        if inverse_bind_matrices.len() < skin_joints.len() {
            inverse_bind_matrices.resize(skin_joints.len(), Mat4::IDENTITY);
        }

        let head_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("head"));
        let hips_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("hips"));

        // 4. 解析所有 Mesh Primitives + Morph Targets
        let mut primitives = Vec::new();
        let mut use_grid_6x7 = false;
        let mesh_arr = doc
            .get("meshes")
            .and_then(|v| v.as_array())
            .ok_or(AnimePoseError::NoMeshFound)?;

        for m in mesh_arr {
            let target_names: Vec<String> = m
                .get("extras")
                .and_then(|e| e.get("targetNames"))
                .and_then(|t| t.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();

            let Some(prims) = m.get("primitives").and_then(|v| v.as_array()) else {
                continue;
            };
            for pr in prims {
                let attrs = pr
                    .get("attributes")
                    .and_then(|v| v.as_object())
                    .ok_or_else(|| AnimePoseError::InvalidAccessor("missing primitive attributes".into()))?;
                let pos_acc = attrs
                    .get("POSITION")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| AnimePoseError::InvalidAccessor("missing POSITION".into()))?
                    as usize;
                let positions = read_vec3_accessor(bin, buffer_views, accessors, pos_acc)?;
                let vcount = positions.len();
                let normals = if let Some(n_acc) = attrs.get("NORMAL").and_then(|v| v.as_u64()) {
                    read_vec3_accessor(bin, buffer_views, accessors, n_acc as usize)?
                } else {
                    vec![Vec3::Z; vcount]
                };
                let uvs = if let Some(uv_acc) = attrs.get("TEXCOORD_0").and_then(|v| v.as_u64()) {
                    read_vec2_accessor(bin, buffer_views, accessors, uv_acc as usize)?
                } else {
                    vec![Vec2::ZERO; vcount]
                };
                let joints = if let Some(j_acc) = attrs.get("JOINTS_0").and_then(|v| v.as_u64()) {
                    read_joints_accessor(bin, buffer_views, accessors, j_acc as usize)?
                } else {
                    vec![[0, 0, 0, 0]; vcount]
                };
                let weights = if let Some(w_acc) = attrs.get("WEIGHTS_0").and_then(|v| v.as_u64()) {
                    read_vec4_norm_accessor(bin, buffer_views, accessors, w_acc as usize)?
                } else {
                    vec![[1.0, 0.0, 0.0, 0.0]; vcount]
                };
                let (smooth_normals, outline_masks) =
                    if let Some(c_acc) = attrs.get("COLOR_0").and_then(|v| v.as_u64()) {
                        let cols =
                            read_vec4_norm_accessor(bin, buffer_views, accessors, c_acc as usize)?;
                        let mut sn = Vec::with_capacity(vcount);
                        let mut om = Vec::with_capacity(vcount);
                        for (i, c) in cols.into_iter().enumerate() {
                            let n = Vec3::new(c[0] * 2.0 - 1.0, c[1] * 2.0 - 1.0, c[2] * 2.0 - 1.0);
                            sn.push(if n.length_squared() > 1e-6 {
                                n.normalize()
                            } else {
                                normals[i]
                            });
                            om.push(c[3].clamp(0.0, 1.0));
                        }
                        (sn, om)
                    } else {
                        (normals.clone(), vec![1.0; vcount])
                    };

                let indices = if let Some(i_acc) = pr.get("indices").and_then(|v| v.as_u64()) {
                    read_indices_accessor(bin, buffer_views, accessors, i_acc as usize)?
                } else {
                    (0..vcount as u32).collect()
                };

                let mat_idx = pr.get("material").and_then(|v| v.as_u64()).map(|v| v as usize);
                let (mat_name, texture_index) = mat_idx
                    .and_then(|mi| materials_info.get(mi).cloned())
                    .unwrap_or_default();
                let is_head = mat_name.to_ascii_lowercase().contains("head")
                    || mat_name.to_ascii_lowercase().contains("face");

                let mut morphs = HashMap::new();
                if let Some(t_arr) = pr.get("targets").and_then(|v| v.as_array()) {
                    for (ti, t_val) in t_arr.iter().enumerate() {
                        let Some(name) = target_names.get(ti) else {
                            continue;
                        };
                        if name.starts_with("vd_g_") {
                            use_grid_6x7 = true;
                        }
                        if !(name.starts_with("vd_g_")
                            || name.starts_with("vd_yaw_")
                            || name.starts_with("vd_pitch_")
                            || name.starts_with("vd_diag_")
                            || name.starts_with("vd_eye_far_")
                            || name.starts_with("vd_mouth_shift_"))
                        {
                            continue;
                        }
                        let m_pos = t_val
                            .get("POSITION")
                            .and_then(|v| v.as_u64())
                            .map(|a| read_vec3_accessor(bin, buffer_views, accessors, a as usize))
                            .transpose()?
                            .unwrap_or_else(|| vec![Vec3::ZERO; vcount]);
                        let m_norm = t_val
                            .get("NORMAL")
                            .and_then(|v| v.as_u64())
                            .map(|a| read_vec3_accessor(bin, buffer_views, accessors, a as usize))
                            .transpose()?
                            .unwrap_or_else(|| vec![Vec3::ZERO; vcount]);
                        morphs.insert(
                            name.clone(),
                            MorphTargetData {
                                positions: m_pos,
                                normals: m_norm,
                            },
                        );
                    }
                }

                primitives.push(AnimePrimitive {
                    is_head,
                    texture_index,
                    positions,
                    normals,
                    uvs,
                    smooth_normals,
                    outline_masks,
                    joints,
                    weights,
                    indices,
                    morphs,
                });
            }
        }

        if primitives.is_empty() {
            return Err(AnimePoseError::NoMeshFound);
        }

        let face_sdf_size = 256u32;
        let face_sdf = build_procedural_face_sdf(face_sdf_size);

        Ok(Self {
            primitives,
            textures: images,
            nodes,
            node_order,
            skin_joints,
            inverse_bind_matrices,
            head_node_index,
            hips_node_index,
            use_grid_6x7,
            meta,
            face_sdf,
            face_sdf_size,
        })
    }

    pub fn morph_count(&self) -> usize {
        self.primitives
            .first()
            .map(|p| p.morphs.len())
            .unwrap_or(0)
    }

    pub fn vertex_count(&self) -> usize {
        self.primitives.iter().map(|p| p.positions.len()).sum()
    }

    #[inline]
    fn sample_face_sdf(&self, u: f32, v: f32) -> f32 {
        let s = self.face_sdf_size as f32;
        let x = (u.clamp(0.0, 1.0) * (s - 1.0)) as u32;
        let y = (v.clamp(0.0, 1.0) * (s - 1.0)) as u32;
        self.face_sdf[(y * self.face_sdf_size + x) as usize]
    }
}

/// 渲染参数包（供实时悬浮卡、工作台预览与高清画布烘焙共用）
#[derive(Debug, Clone)]
pub struct AnimePoseRenderParams {
    pub pose_id: String,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub zoom: f32,
    pub base_distance: f32,
    pub target_y: f32,
    pub fov_deg: f32,
    pub render_mode: AnimeRenderMode,
    pub lighting_preset: AnimeLightingPreset,
    /// 太阳打光时间（小时，5.0..=20.0）
    pub sun_time_hours: f32,
    /// 太阳水平朝向偏移（度，-180..=180）
    pub sun_azimuth_offset_deg: f32,
    /// 通用灯光方位/仰角（度）
    pub light_azimuth_deg: f32,
    pub light_elevation_deg: f32,
    pub follow_camera_light: bool,
    pub ambient_strength: f32,
    pub rim_strength: f32,
    pub cel_threshold: f32,
    pub anime_correct_enabled: bool,
    pub anime_correct_strength: f32,
    pub show_outline: bool,
    pub outline_width: f32,
    pub show_face_guides: bool,
    pub show_body_guides: bool,
    pub show_texture: bool,
    pub transparent_bg: bool,
    /// 高清烘焙启用 2× 超采样抗锯齿
    pub supersample_2x: bool,
}

impl Default for AnimePoseRenderParams {
    fn default() -> Self {
        let (yaw, pitch, dist, ty, fov) = AnimeCameraPreset::FrontFull.default_camera();
        Self {
            pose_id: "stand_natural".to_string(),
            yaw_deg: yaw,
            pitch_deg: pitch,
            zoom: 1.0,
            base_distance: dist,
            target_y: ty,
            fov_deg: fov,
            render_mode: AnimeRenderMode::Cel,
            lighting_preset: AnimeLightingPreset::Sun,
            sun_time_hours: 10.5,
            sun_azimuth_offset_deg: 24.0,
            light_azimuth_deg: 38.0,
            light_elevation_deg: 28.0,
            follow_camera_light: false,
            ambient_strength: 0.45,
            rim_strength: 0.42,
            cel_threshold: 0.06,
            anime_correct_enabled: true,
            anime_correct_strength: 1.0,
            show_outline: true,
            outline_width: 1.45,
            show_face_guides: false,
            show_body_guides: false,
            show_texture: true,
            transparent_bg: false,
            supersample_2x: false,
        }
    }
}

/// 演算后的有效光影氛围
#[derive(Debug, Clone, Copy)]
pub struct ResolvedAnimeLighting {
    pub key_dir: Vec3,
    pub key_color: Vec3,
    pub shadow_color: Vec3,
    pub rim_color: Vec3,
    pub rim_strength: f32,
    pub secondary_rim_dir: Vec3,
    pub secondary_rim_color: Vec3,
    pub secondary_rim_strength: f32,
    pub cel_threshold: f32,
    pub bg_top: Vec3,
    pub bg_bottom: Vec3,
    pub sun_elevation_deg: f32,
    pub sun_azimuth_deg: f32,
}

/// 根据预设打光类型与环境参数（含太阳时间）计算完整光照方向、冷暖光色、暗部色与边缘光
pub fn resolve_anime_lighting(
    params: &AnimePoseRenderParams,
    camera_dir_from_target: Vec3,
) -> ResolvedAnimeLighting {
    let amb = params.ambient_strength.clamp(0.0, 1.0);
    let cam_yaw = camera_dir_from_target.x.atan2(camera_dir_from_target.z).to_degrees();

    let (az_deg, el_deg, key_col, shadow_col, rim_col, rim_mul, sec_dir, sec_col, sec_str, thr, bg_t, bg_b) =
        match params.lighting_preset {
            AnimeLightingPreset::Sun => {
                // 太阳时间 5.0..=20.0 -> 日照弧线（正午 12.5 最高 ~74°，日出/日落低至 ~6°）
                let h = params.sun_time_hours.clamp(5.0, 20.0);
                let day_t = ((h - 5.5) / 14.0).clamp(0.0, 1.0); // 0=日出, 0.5=正午, 1=日落
                let sun_arc = (day_t * PI).sin().max(0.0);
                let el = -4.0 + sun_arc.powf(0.85) * 76.0;
                // 上午偏东 (+X)，下午偏西 (-X) + 用户偏移角
                let az = (95.0 - day_t * 190.0) + params.sun_azimuth_offset_deg;

                // 按时间段平滑插值冷暖光色、阴影色与背景氛围
                let (k_col, s_col, r_col, bt, bb) = if h < 7.5 {
                    // 晨曦：柔暖粉金光 + 清冷蓝紫影
                    let t = ((h - 5.0) / 2.5).clamp(0.0, 1.0);
                    (
                        Vec3::new(1.06, 0.84, 0.72).lerp(Vec3::new(1.04, 0.96, 0.90), t),
                        Vec3::new(0.60, 0.64, 0.82).lerp(Vec3::new(0.70, 0.70, 0.82), t),
                        Vec3::new(1.00, 0.85, 0.74),
                        Vec3::new(0.14, 0.16, 0.25),
                        Vec3::new(0.22, 0.19, 0.26),
                    )
                } else if h < 15.5 {
                    // 上午至正午：干净明快日光
                    let noon = 1.0 - ((h - 12.5).abs() / 4.0).clamp(0.0, 1.0);
                    (
                        Vec3::new(1.02, 0.99, 0.96).lerp(Vec3::new(1.04, 1.03, 1.01), noon),
                        Vec3::new(0.72, 0.70, 0.80).lerp(Vec3::new(0.66, 0.69, 0.80), noon),
                        Vec3::new(1.00, 0.97, 0.91),
                        Vec3::new(0.13, 0.16, 0.22),
                        Vec3::new(0.17, 0.19, 0.25),
                    )
                } else if h < 18.8 {
                    // 黄金时刻 / 日落晚霞：暖金橘光 + 暮紫蓝暗部
                    let t = ((h - 15.5) / 3.3).clamp(0.0, 1.0);
                    (
                        Vec3::new(1.02, 0.98, 0.93).lerp(Vec3::new(1.12, 0.76, 0.56), t),
                        Vec3::new(0.70, 0.69, 0.80).lerp(Vec3::new(0.56, 0.52, 0.74), t),
                        Vec3::new(1.05, 0.80, 0.58),
                        Vec3::new(0.16, 0.14, 0.23),
                        Vec3::new(0.26, 0.17, 0.21),
                    )
                } else {
                    // 暮光蓝调：深蓝紫柔光
                    let t = ((h - 18.8) / 1.2).clamp(0.0, 1.0);
                    (
                        Vec3::new(1.02, 0.74, 0.62).lerp(Vec3::new(0.72, 0.80, 1.02), t),
                        Vec3::new(0.54, 0.52, 0.74).lerp(Vec3::new(0.42, 0.48, 0.68), t),
                        Vec3::new(0.78, 0.85, 1.05),
                        Vec3::new(0.09, 0.11, 0.18),
                        Vec3::new(0.14, 0.14, 0.22),
                    )
                };
                // 环境光亮度提升暗部明度
                let s_lifted = s_col.lerp(Vec3::new(0.86, 0.85, 0.90), amb * 0.45);
                let rim_boost = if h < 7.5 || (h >= 16.5 && h <= 19.0) { 1.35 } else { 1.0 };
                (
                    az,
                    el,
                    k_col,
                    s_lifted,
                    r_col,
                    rim_boost,
                    Vec3::Y,
                    Vec3::ZERO,
                    0.0,
                    params.cel_threshold,
                    bt,
                    bb,
                )
            }
            AnimeLightingPreset::Studio => {
                let az = if params.follow_camera_light {
                    cam_yaw + params.light_azimuth_deg
                } else {
                    params.light_azimuth_deg
                };
                let s_col = Vec3::new(0.69, 0.67, 0.77).lerp(Vec3::new(0.85, 0.84, 0.89), amb * 0.5);
                (
                    az,
                    params.light_elevation_deg,
                    Vec3::new(1.01, 1.00, 0.99),
                    s_col,
                    Vec3::new(1.0, 0.96, 0.90),
                    1.0,
                    light_dir_from_angles(az - 130.0, 18.0),
                    Vec3::new(0.86, 0.91, 1.0),
                    0.22 * amb,
                    params.cel_threshold,
                    Vec3::new(0.12, 0.13, 0.17),
                    Vec3::new(0.17, 0.18, 0.23),
                )
            }
            AnimeLightingPreset::Backlight => {
                let az = cam_yaw + 155.0 + params.light_azimuth_deg * 0.35;
                let el = params.light_elevation_deg.clamp(5.0, 70.0);
                let s_col = Vec3::new(0.58, 0.60, 0.74).lerp(Vec3::new(0.76, 0.77, 0.86), amb * 0.55);
                (
                    az,
                    el,
                    Vec3::new(1.08, 1.01, 0.92),
                    s_col,
                    Vec3::new(1.12, 0.96, 0.78),
                    1.85,
                    light_dir_from_angles(cam_yaw, 12.0),
                    Vec3::new(0.78, 0.84, 0.96),
                    0.18 * amb,
                    params.cel_threshold + 0.08,
                    Vec3::new(0.10, 0.12, 0.18),
                    Vec3::new(0.20, 0.18, 0.22),
                )
            }
            AnimeLightingPreset::TopDrama => {
                let az = if params.follow_camera_light {
                    cam_yaw + params.light_azimuth_deg * 0.4
                } else {
                    params.light_azimuth_deg
                };
                let el = params.light_elevation_deg.clamp(48.0, 86.0);
                let s_col = Vec3::new(0.52, 0.53, 0.66).lerp(Vec3::new(0.72, 0.73, 0.82), amb * 0.45);
                (
                    az,
                    el,
                    Vec3::new(1.05, 1.02, 0.97),
                    s_col,
                    Vec3::new(0.95, 0.96, 1.02),
                    1.1,
                    Vec3::Y,
                    Vec3::ZERO,
                    0.0,
                    params.cel_threshold + 0.06,
                    Vec3::new(0.08, 0.09, 0.13),
                    Vec3::new(0.13, 0.14, 0.19),
                )
            }
            AnimeLightingPreset::Moonlight => {
                let az = if params.follow_camera_light {
                    cam_yaw + params.light_azimuth_deg
                } else {
                    params.light_azimuth_deg
                };
                let s_col = Vec3::new(0.40, 0.46, 0.68).lerp(Vec3::new(0.58, 0.64, 0.82), amb * 0.5);
                (
                    az,
                    params.light_elevation_deg.clamp(12.0, 75.0),
                    Vec3::new(0.84, 0.92, 1.12),
                    s_col,
                    Vec3::new(0.78, 0.92, 1.18),
                    1.45,
                    Vec3::Y,
                    Vec3::ZERO,
                    0.0,
                    params.cel_threshold + 0.02,
                    Vec3::new(0.06, 0.08, 0.15),
                    Vec3::new(0.11, 0.14, 0.24),
                )
            }
            AnimeLightingPreset::NeonDual => {
                let az = if params.follow_camera_light {
                    cam_yaw + params.light_azimuth_deg
                } else {
                    params.light_azimuth_deg
                };
                let s_col = Vec3::new(0.54, 0.48, 0.72).lerp(Vec3::new(0.70, 0.64, 0.84), amb * 0.45);
                (
                    az,
                    params.light_elevation_deg.clamp(-10.0, 55.0),
                    Vec3::new(0.78, 1.02, 1.14), // 青蓝主光
                    s_col,
                    Vec3::new(0.62, 1.04, 1.18),
                    1.35,
                    light_dir_from_angles(az + 165.0, 14.0),
                    Vec3::new(1.16, 0.52, 0.88), // 玫红对向霓虹轮廓光
                    0.78 * (0.45 + 0.55 * params.rim_strength.clamp(0.0, 1.5)),
                    params.cel_threshold,
                    Vec3::new(0.08, 0.09, 0.17),
                    Vec3::new(0.18, 0.10, 0.20),
                )
            }
        };

    ResolvedAnimeLighting {
        key_dir: light_dir_from_angles(az_deg, el_deg),
        key_color: key_col,
        shadow_color: shadow_col,
        rim_color: rim_col,
        rim_strength: (params.rim_strength * rim_mul).clamp(0.0, 1.6),
        secondary_rim_dir: sec_dir,
        secondary_rim_color: sec_col,
        secondary_rim_strength: sec_str,
        cel_threshold: thr.clamp(-0.6, 0.6),
        bg_top: bg_t,
        bg_bottom: bg_b,
        sun_elevation_deg: el_deg,
        sun_azimuth_deg: az_deg,
    }
}

#[inline]
fn light_dir_from_angles(az_deg: f32, el_deg: f32) -> Vec3 {
    let az = az_deg.to_radians();
    let el = el_deg.to_radians();
    let ce = el.cos();
    Vec3::new(ce * az.sin(), el.sin(), ce * az.cos()).normalize_or_zero()
}

/// 主渲染入口：输出直通 RGBA8 缓冲区 `(width * height * 4)`
pub fn render_anime_pose_rgba(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    out_w: u32,
    out_h: u32,
) -> Vec<u8> {
    let w = out_w.clamp(32, 4096);
    let h = out_h.clamp(32, 4096);
    if params.supersample_2x && w <= 2048 && h <= 2048 {
        let hi = render_anime_pose_rgba_internal(asset, params, w * 2, h * 2);
        return downsample_2x_box(&hi, w * 2, h * 2);
    }
    render_anime_pose_rgba_internal(asset, params, w, h)
}

fn downsample_2x_box(src: &[u8], sw: u32, sh: u32) -> Vec<u8> {
    let dw = sw / 2;
    let dh = sh / 2;
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        for x in 0..dw {
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut a = 0.0f32;
            for oy in 0..2 {
                for ox in 0..2 {
                    let i = (((y * 2 + oy) * sw + (x * 2 + ox)) * 4) as usize;
                    let af = src[i + 3] as f32 / 255.0;
                    r += (src[i] as f32) * af;
                    g += (src[i + 1] as f32) * af;
                    b += (src[i + 2] as f32) * af;
                    a += af;
                }
            }
            let out_i = ((y * dw + x) * 4) as usize;
            if a > 1e-4 {
                dst[out_i] = (r / a).clamp(0.0, 255.0) as u8;
                dst[out_i + 1] = (g / a).clamp(0.0, 255.0) as u8;
                dst[out_i + 2] = (b / a).clamp(0.0, 255.0) as u8;
                dst[out_i + 3] = ((a * 0.25) * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
    }
    dst
}

#[derive(Clone, Copy)]
struct TransformedVert {
    clip: Vec4,
    ndc_xy: Vec2,
    inv_w: f32,
    depth: f32,
    world_pos: Vec3,
    world_normal: Vec3,
    uv: Vec2,
    head_norm_pos: Vec3,
    head_mask: f32,
}

#[derive(Clone, Copy)]
struct OutlineVert {
    ndc_xy: Vec2,
    depth: f32,
    mask: f32,
}

fn render_anime_pose_rgba_internal(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    w: u32,
    h: u32,
) -> Vec<u8> {
    // 1. 计算相机矩阵
    let target = Vec3::new(0.0, params.target_y, 0.0);
    let dist = (params.base_distance / params.zoom.clamp(0.35, 4.5)).clamp(0.28, 6.5);
    let yaw_r = params.yaw_deg.to_radians();
    let pitch_r = params.pitch_deg.clamp(-78.0, 78.0).to_radians();
    // pitch > 0 代表相机在下方（仰视），与 anime-pose-lab 完全一致
    let cp = pitch_r.cos();
    let cam_dir = Vec3::new(cp * yaw_r.sin(), -pitch_r.sin(), cp * yaw_r.cos()).normalize();
    let cam_pos = target + cam_dir * dist;

    let view = Mat4::look_at_rh(cam_pos, target, Vec3::Y);
    let aspect = (w as f32) / (h as f32).max(1.0);
    let fov_rad = params.fov_deg.clamp(16.0, 85.0).to_radians();
    let proj = Mat4::perspective_rh(fov_rad, aspect, 0.05, 30.0);

    // 2. 应用固定骨骼姿势并计算蒙皮矩阵
    let pose = find_builtin_pose(&params.pose_id);
    let mut pose_rot_map: HashMap<&str, [f32; 3]> = HashMap::new();
    for &(bname, degs) in pose.rotations {
        pose_rot_map.insert(bname, degs);
    }

    let mut world_mats = vec![Mat4::IDENTITY; asset.nodes.len()];
    let rest_arm_deg = asset.meta.rest_arm_abduction_deg;
    for &ni in &asset.node_order {
        let node = &asset.nodes[ni];
        let mut trans = node.rest_translation;
        let mut rot = node.rest_rotation;

        if let Some(degs) = pose_rot_map.get(node.name.as_str()).copied() {
            let mut rx = degs[0];
            let ry = degs[1];
            let mut rz = degs[2];
            if node.name == "upperArmL" {
                rz -= rest_arm_deg;
            } else if node.name == "upperArmR" {
                rz += rest_arm_deg;
            }
            let delta_world = Quat::from_euler(
                EulerRot::XYZ,
                rx.to_radians(),
                ry.to_radians(),
                rz.to_radians(),
            );
            let delta_local =
                node.rest_parent_world_quat_inv * delta_world * node.rest_parent_world_quat;
            rot = (delta_local * node.rest_rotation).normalize();
            let _ = &mut rx;
        } else if node.name == "upperArmL" && rest_arm_deg.abs() > 1e-3 {
            let delta_world = Quat::from_euler(EulerRot::XYZ, 0.0, 0.0, (-rest_arm_deg).to_radians());
            let delta_local =
                node.rest_parent_world_quat_inv * delta_world * node.rest_parent_world_quat;
            rot = (delta_local * node.rest_rotation).normalize();
        } else if node.name == "upperArmR" && rest_arm_deg.abs() > 1e-3 {
            let delta_world = Quat::from_euler(EulerRot::XYZ, 0.0, 0.0, rest_arm_deg.to_radians());
            let delta_local =
                node.rest_parent_world_quat_inv * delta_world * node.rest_parent_world_quat;
            rot = (delta_local * node.rest_rotation).normalize();
        }

        if asset.hips_node_index == Some(ni) {
            let ho = Vec3::from_array(pose.hips_offset);
            trans += node.rest_parent_world_quat_inv * ho;
        }

        let local_mat = Mat4::from_scale_rotation_translation(node.rest_scale, rot, trans);
        world_mats[ni] = match node.parent {
            Some(p) => world_mats[p] * local_mat,
            None => local_mat,
        };
    }

    let mut skin_mats = Vec::with_capacity(asset.skin_joints.len());
    for (ji, &node_idx) in asset.skin_joints.iter().enumerate() {
        skin_mats.push(world_mats[node_idx] * asset.inverse_bind_matrices[ji]);
    }

    // 3. 计算头部世界矩阵与相机在头部局部空间的 (yaw_deg, pitch_deg)
    let head_world_mat = asset
        .head_node_index
        .map(|hi| world_mats[hi])
        .unwrap_or(Mat4::from_translation(Vec3::new(0.0, 1.32, 0.0)));
    let head_local_off = Vec3::from_array(asset.meta.head_local_offset_gltf);
    let head_world_center = head_world_mat.transform_point3(head_local_off);
    let head_world_rot = Mat3::from_mat4(head_world_mat);
    let head_world_inv = head_world_mat.inverse();
    let head_forward = head_world_rot.col(2).normalize_or_zero();
    let head_right = head_world_rot.col(0).normalize_or_zero();
    let body_pivot_world = asset
        .hips_node_index
        .map(|hi| world_mats[hi].transform_point3(Vec3::ZERO))
        .unwrap_or(Vec3::new(0.0, 0.86, 0.0));

    let cam_in_head = head_world_inv.transform_point3(cam_pos) - head_local_off;
    let (head_yaw_deg, head_pitch_deg) = if cam_in_head.length_squared() > 1e-8 {
        let d = cam_in_head.normalize();
        let yaw = d.x.atan2(d.z).to_degrees();
        let horiz = d.x.hypot(d.z);
        let pitch = (-d.y).atan2(horiz).to_degrees();
        (yaw, pitch)
    } else {
        (0.0, 0.0)
    };

    // 4. 评估视角驱动 Morph Weights（6×7 网格或旧版 10 点 RBF + 远眼/横顔の口）
    let eff_strength = if params.anime_correct_enabled {
        params.anime_correct_strength.clamp(0.0, 1.5)
    } else {
        0.0
    };
    let mut morph_weights: HashMap<String, f32> = HashMap::new();
    if eff_strength > 1e-4 {
        if asset.use_grid_6x7 {
            evaluate_grid_6x7_weights(head_yaw_deg, head_pitch_deg, eff_strength, &mut morph_weights);
        } else {
            evaluate_classic_rbf_weights(head_yaw_deg, head_pitch_deg, 32.0, eff_strength, &mut morph_weights);
            evaluate_anime_feature_weights(head_yaw_deg, eff_strength, 0.25, 0.85, &mut morph_weights);
        }
    }

    // 5. 解析光照参数
    let lighting = resolve_anime_lighting(params, cam_dir);

    // 6. 背景初始化（透明或渐变棚拍背景）
    let mut color_buf = vec![0u8; (w * h * 4) as usize];
    if !params.transparent_bg {
        for y in 0..h {
            let t = (y as f32) / (h.max(1) as f32);
            let bg = lighting.bg_top.lerp(lighting.bg_bottom, t);
            let r = (bg.x.clamp(0.0, 1.0) * 255.0) as u8;
            let g = (bg.y.clamp(0.0, 1.0) * 255.0) as u8;
            let b = (bg.z.clamp(0.0, 1.0) * 255.0) as u8;
            let row = (y * w * 4) as usize;
            for x in 0..w as usize {
                let i = row + x * 4;
                color_buf[i] = r;
                color_buf[i + 1] = g;
                color_buf[i + 2] = b;
                color_buf[i + 3] = 255;
            }
        }
    }
    let mut depth_buf = vec![f32::INFINITY; (w * h) as usize];

    // 7. 对每个 Primitive 变换顶点（Morph + 蒙皮 + 头部Z压扁 + 漫画透视）
    let head_radius = asset.meta.head_radius.max(0.05);
    let head_center_view = view.transform_point3(head_world_center);
    let pivot_view = view.transform_point3(body_pivot_world);
    let head_z_flatten = 0.06f32;
    let manga_persp = if params.fov_deg > 46.0 { 0.32 } else { 0.14 };
    let outline_px = params.outline_width.clamp(0.0, 5.0) * (h as f32 / 720.0).max(0.75);
    let outline_col = Vec3::new(0.15, 0.13, 0.17);

    // 预先收集所有 Primitive 的变换结果
    struct PrimDrawData {
        is_head: bool,
        texture_index: Option<usize>,
        verts: Vec<TransformedVert>,
        outline_verts: Vec<OutlineVert>,
    }

    let mut draw_prims: Vec<PrimDrawData> = Vec::with_capacity(asset.primitives.len());
    for prim in &asset.primitives {
        let active_morphs: Vec<(&MorphTargetData, f32)> = morph_weights
            .iter()
            .filter_map(|(name, &wt)| {
                if wt.abs() > 1e-4 {
                    prim.morphs.get(name).map(|m| (m, wt))
                } else {
                    None
                }
            })
            .collect();

        let vcount = prim.positions.len();
        let mut verts = Vec::with_capacity(vcount);
        let mut outline_verts = if params.show_outline {
            Vec::with_capacity(vcount)
        } else {
            Vec::new()
        };

        for i in 0..vcount {
            let mut p = prim.positions[i];
            let mut n = prim.normals[i];
            for &(md, wt) in &active_morphs {
                p += md.positions[i] * wt;
                n += md.normals[i] * wt;
            }
            n = n.normalize_or_zero();

            // 4-bone Linear Blend Skinning
            let j = prim.joints[i];
            let bw = prim.weights[i];
            let skin_m = if !skin_mats.is_empty() {
                skin_mats[j[0] as usize] * bw[0]
                    + skin_mats[j[1] as usize] * bw[1]
                    + skin_mats[j[2] as usize] * bw[2]
                    + skin_mats[j[3] as usize] * bw[3]
            } else {
                Mat4::IDENTITY
            };
            let world_pos = skin_m.transform_point3(p);
            let skin_mat3 = Mat3::from_mat4(skin_m);
            let world_normal = (skin_mat3 * n).normalize_or_zero();

            // 头部归一化局部坐标与遮罩
            let head_local = head_world_inv.transform_point3(world_pos) - head_local_off;
            let head_norm_pos = head_local / head_radius;
            let head_mask = if prim.is_head {
                1.0
            } else {
                1.0 - smoothstep(1.05, 1.55, head_norm_pos.length())
            };

            let mut view_pos = view.transform_point3(world_pos);
            if eff_strength > 1e-3 && head_mask > 1e-3 {
                let flatten = 1.0 - (head_z_flatten * eff_strength.min(1.0) * head_mask).clamp(0.0, 0.55);
                view_pos.z = head_center_view.z + (view_pos.z - head_center_view.z) * flatten;
            }
            if eff_strength > 1e-3 && manga_persp > 1e-3 {
                let rel_near = ((view_pos.z - pivot_view.z) / pivot_view.z.abs().max(0.5)).max(0.0);
                let limb_mask = 1.0 - head_mask * 0.88;
                let boost = 1.0 + manga_persp * eff_strength.min(1.0) * limb_mask * rel_near.powf(1.25) * 1.25;
                view_pos.x = pivot_view.x + (view_pos.x - pivot_view.x) * boost;
                view_pos.y = pivot_view.y + (view_pos.y - pivot_view.y) * boost;
            }

            let clip = proj * Vec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
            let inv_w = if clip.w.abs() > 1e-6 { 1.0 / clip.w } else { 0.0 };
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            let depth = clip.z * inv_w;

            verts.push(TransformedVert {
                clip,
                ndc_xy: Vec2::new(ndc_x, ndc_y),
                inv_w,
                depth,
                world_pos,
                world_normal,
                uv: prim.uvs[i],
                head_norm_pos,
                head_mask,
            });

            if params.show_outline {
                let omask = prim.outline_masks[i];
                let sn_world = (skin_mat3 * prim.smooth_normals[i]).normalize_or_zero();
                let sn_view = (Mat3::from_mat4(view) * sn_world).normalize_or_zero();
                // 透视补偿屏幕等宽描边挤出
                let world_per_px = (2.0 * (-view_pos.z).max(0.15) * (fov_rad * 0.5).tan()) / (h as f32).max(1.0);
                let extrude = outline_px * world_per_px * omask;
                let out_view = view_pos + Vec3::new(sn_view.x * extrude, sn_view.y * extrude, sn_view.z * extrude * 0.25);
                let out_clip = proj * Vec4::new(out_view.x, out_view.y, out_view.z, 1.0);
                let o_inv_w = if out_clip.w.abs() > 1e-6 { 1.0 / out_clip.w } else { 0.0 };
                outline_verts.push(OutlineVert {
                    ndc_xy: Vec2::new(out_clip.x * o_inv_w, out_clip.y * o_inv_w),
                    depth: out_clip.z * o_inv_w + 0.00018,
                    mask: omask,
                });
            }
        }

        draw_prims.push(PrimDrawData {
            is_head: prim.is_head,
            texture_index: prim.texture_index,
            verts,
            outline_verts,
        });
    }

    // 8. 光栅化（按屏幕 Y 条带并行，避免锁竞争且完全确定性）
    let band_h = 32u32;
    let num_bands = (h + band_h - 1) / band_h;
    let wf = w as f32;
    let hf = h as f32;

    let head_fwd_xz = Vec3::new(head_forward.x, 0.0, head_forward.z + 1e-4).normalize_or_zero();
    let head_right_xz = Vec3::new(head_right.x + 1e-4, 0.0, head_right.z).normalize_or_zero();
    let light_xz = Vec3::new(lighting.key_dir.x, 0.0, lighting.key_dir.z + 1e-4).normalize_or_zero();
    let f_dot_l = head_fwd_xz.dot(light_xz).clamp(-1.0, 1.0);
    let r_dot_l = head_right_xz.dot(light_xz);
    let light_angle01 = f_dot_l.acos() / PI;
    let pitch_bias = (-lighting.key_dir.y * 0.16).clamp(-0.18, 0.18);
    let sdf_edge = light_angle01 + 0.02 + pitch_bias;
    let guide_ys = asset.meta.face_guide_norm_ys;

    let rasterize_band = |band_idx: u32, band_color: &mut [u8], band_depth: &mut [f32]| {
        let y_start = band_idx * band_h;
        let y_end = (y_start + band_h).min(h);
        let bh = y_end - y_start;
        if bh == 0 {
            return;
        }

        // Pass 1: Inverted-Hull 描边（仅绘制背面朝向三角形，平滑法线外扩）
        if params.show_outline && outline_px > 0.05 {
            for (p_idx, pdata) in draw_prims.iter().enumerate() {
                let indices = &asset.primitives[p_idx].indices;
                let ovs = &pdata.outline_verts;
                for tri in indices.chunks_exact(3) {
                    let v0 = ovs[tri[0] as usize];
                    let v1 = ovs[tri[1] as usize];
                    let v2 = ovs[tri[2] as usize];
                    if v0.mask + v1.mask + v2.mask < 0.05 {
                        continue;
                    }
                    let sx0 = (v0.ndc_xy.x * 0.5 + 0.5) * wf;
                    let sy0 = (0.5 - v0.ndc_xy.y * 0.5) * hf;
                    let sx1 = (v1.ndc_xy.x * 0.5 + 0.5) * wf;
                    let sy1 = (0.5 - v1.ndc_xy.y * 0.5) * hf;
                    let sx2 = (v2.ndc_xy.x * 0.5 + 0.5) * wf;
                    let sy2 = (0.5 - v2.ndc_xy.y * 0.5) * hf;

                    // 屏幕空间有向面积：正值=正面(顺时针Y向下)，负值=背面(Inverted Hull)
                    let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                    if area <= 1e-4 {
                        // 注意 Y 轴翻转后 CCW 正面在屏幕系为 area < 0，故背面为 area > 0
                        continue;
                    }

                    let min_y = sy0.min(sy1).min(sy2).floor() as i32;
                    let max_y = sy0.max(sy1).max(sy2).ceil() as i32;
                    if max_y < y_start as i32 || min_y >= y_end as i32 {
                        continue;
                    }
                    let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(0);
                    let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(w as i32 - 1);
                    if min_x > max_x {
                        continue;
                    }
                    let inv_area = 1.0 / area;
                    let y0_clamped = min_y.max(y_start as i32);
                    let y1_clamped = max_y.min(y_end as i32 - 1);

                    let or = (outline_col.x * 255.0) as u8;
                    let og = (outline_col.y * 255.0) as u8;
                    let ob = (outline_col.z * 255.0) as u8;

                    for py in y0_clamped..=y1_clamped {
                        let fy = py as f32 + 0.5;
                        let local_row = (py as u32 - y_start) * w;
                        for px in min_x..=max_x {
                            let fx = px as f32 + 0.5;
                            let w0 = ((sx1 - fx) * (sy2 - fy) - (sx2 - fx) * (sy1 - fy)) * inv_area;
                            let w1 = ((sx2 - fx) * (sy0 - fy) - (sx0 - fx) * (sy2 - fy)) * inv_area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                                let z = w0 * v0.depth + w1 * v1.depth + w2 * v2.depth;
                                if z < -1.0 || z > 1.0 {
                                    continue;
                                }
                                let di = (local_row + px as u32) as usize;
                                if z < band_depth[di] {
                                    band_depth[di] = z;
                                    let ci = di * 4;
                                    band_color[ci] = or;
                                    band_color[ci + 1] = og;
                                    band_color[ci + 2] = ob;
                                    band_color[ci + 3] = 255;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Pass 2: 主角色着色（赛璐珞 + Face SDF + 法线球面化 + 多光预设 + 辅助线）
        let base_skin = Vec3::new(0.965, 0.945, 0.933);
        let sphere_strength = 0.72 * if params.anime_correct_enabled { eff_strength.min(1.0) } else { 0.0 };

        for (p_idx, pdata) in draw_prims.iter().enumerate() {
            let indices = &asset.primitives[p_idx].indices;
            let vs = &pdata.verts;
            let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));

            for tri in indices.chunks_exact(3) {
                let v0 = vs[tri[0] as usize];
                let v1 = vs[tri[1] as usize];
                let v2 = vs[tri[2] as usize];
                if v0.clip.w <= 0.02 || v1.clip.w <= 0.02 || v2.clip.w <= 0.02 {
                    continue;
                }
                let sx0 = (v0.ndc_xy.x * 0.5 + 0.5) * wf;
                let sy0 = (0.5 - v0.ndc_xy.y * 0.5) * hf;
                let sx1 = (v1.ndc_xy.x * 0.5 + 0.5) * wf;
                let sy1 = (0.5 - v1.ndc_xy.y * 0.5) * hf;
                let sx2 = (v2.ndc_xy.x * 0.5 + 0.5) * wf;
                let sy2 = (0.5 - v2.ndc_xy.y * 0.5) * hf;

                // 屏幕系 Y 向下，CCW 正面有向面积 < 0
                let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                if area >= -1e-4 {
                    continue;
                }

                let min_y = sy0.min(sy1).min(sy2).floor() as i32;
                let max_y = sy0.max(sy1).max(sy2).ceil() as i32;
                if max_y < y_start as i32 || min_y >= y_end as i32 {
                    continue;
                }
                let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(0);
                let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(w as i32 - 1);
                if min_x > max_x {
                    continue;
                }

                let inv_area = 1.0 / area;
                let y0_clamped = min_y.max(y_start as i32);
                let y1_clamped = max_y.min(y_end as i32 - 1);

                for py in y0_clamped..=y1_clamped {
                    let fy = py as f32 + 0.5;
                    let local_row = (py as u32 - y_start) * w;
                    for px in min_x..=max_x {
                        let fx = px as f32 + 0.5;
                        let w0 = ((sx1 - fx) * (sy2 - fy) - (sx2 - fx) * (sy1 - fy)) * inv_area;
                        let w1 = ((sx2 - fx) * (sy0 - fy) - (sx0 - fx) * (sy2 - fy)) * inv_area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let z = w0 * v0.depth + w1 * v1.depth + w2 * v2.depth;
                        if z < -1.0 || z > 1.0 {
                            continue;
                        }
                        let di = (local_row + px as u32) as usize;
                        if z >= band_depth[di] {
                            continue;
                        }
                        band_depth[di] = z;

                        // 透视校正插值权重
                        let pw0 = w0 * v0.inv_w;
                        let pw1 = w1 * v1.inv_w;
                        let pw2 = w2 * v2.inv_w;
                        let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
                        let b0 = pw0 * inv_pw;
                        let b1 = pw1 * inv_pw;
                        let b2 = pw2 * inv_pw;

                        let wpos = v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2;
                        let n_raw = (v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
                            .normalize_or_zero();
                        let uv = v0.uv * b0 + v1.uv * b1 + v2.uv * b2;
                        let hnp = v0.head_norm_pos * b0 + v1.head_norm_pos * b1 + v2.head_norm_pos * b2;
                        let hmask = v0.head_mask * b0 + v1.head_mask * b1 + v2.head_mask * b2;

                        let mut albedo = base_skin;
                        if params.show_texture && params.render_mode != AnimeRenderMode::Sketch {
                            if let Some(t) = tex {
                                let tcol = t.sample_bilinear_rgb(uv);
                                albedo = base_skin.lerp(tcol, 0.88);
                            }
                        }

                        // 前脸区域遮罩（Face SDF + 球面化法线 + 十字辅助线）
                        let face_front = smoothstep(0.45, 0.82, hmask)
                            * smoothstep(0.05, 0.38, hnp.z)
                            * (1.0 - smoothstep(0.78, 1.02, hnp.x.abs()))
                            * (1.0 - smoothstep(0.88, 1.12, hnp.y.abs()));

                        // Face SDF 光照因子
                        let face_u = (hnp.x * 0.55 + 0.5).clamp(0.0, 1.0);
                        let face_v = (hnp.y * 0.50 + 0.52).clamp(0.0, 1.0);
                        let sdf_u = if r_dot_l > 0.0 { face_u } else { 1.0 - face_u };
                        let sdf_thr = asset.sample_face_sdf(sdf_u, face_v);
                        let face_lit = smoothstep(sdf_edge - 0.045, sdf_edge + 0.045, sdf_thr);

                        // 脸部法线球面化
                        let sphere_n = (wpos - head_world_center).normalize_or_zero();
                        let anime_face_n = sphere_n.lerp(head_forward, 0.28).normalize_or_zero();
                        let sphere_mix = (face_front * sphere_strength).clamp(0.0, 1.0);
                        let n_shade = n_raw.lerp(anime_face_n, sphere_mix).normalize_or_zero();

                        let view_v = (cam_pos - wpos).normalize_or_zero();
                        let ndl = n_shade.dot(lighting.key_dir);
                        let body_lit = smoothstep(
                            lighting.cel_threshold - 0.06,
                            lighting.cel_threshold + 0.06,
                            ndl,
                        );
                        let combined_lit = body_lit + (face_lit - body_lit) * face_front;

                        let fresnel = (1.0 - n_shade.dot(view_v).clamp(0.0, 1.0)).powf(3.4);
                        let rim_mask = fresnel * smoothstep(-0.15, 0.45, ndl) * lighting.rim_strength;
                        let sec_rim = if lighting.secondary_rim_strength > 1e-3 {
                            let ndl2 = n_shade.dot(lighting.secondary_rim_dir);
                            fresnel * smoothstep(-0.15, 0.45, ndl2) * lighting.secondary_rim_strength
                        } else {
                            0.0
                        };

                        let mut col = match params.render_mode {
                            AnimeRenderMode::Cel => {
                                let lit_c = albedo * lighting.key_color;
                                let mut dark_c = albedo * lighting.shadow_color;
                                dark_c *= 0.90 + 0.16 * (n_raw.y * 0.5 + 0.5);
                                let base = dark_c.lerp(lit_c, combined_lit);
                                base + lighting.rim_color * rim_mask * (1.0 - face_front * 0.52)
                                    + lighting.secondary_rim_color * sec_rim * (1.0 - face_front * 0.45)
                            }
                            AnimeRenderMode::Sketch => {
                                let soft = smoothstep(-0.7, 0.85, ndl) * 0.14 + 0.86;
                                let edge = (1.0 - n_raw.dot(view_v).clamp(0.0, 1.0)).powf(2.5);
                                Vec3::new(0.95, 0.955, 0.97) * soft - Vec3::new(0.06, 0.07, 0.09) * edge
                            }
                            AnimeRenderMode::Sculpt => {
                                let half_l = ndl * 0.5 + 0.5;
                                let term = smoothstep(0.32, 0.68, half_l);
                                let warm = albedo * lighting.key_color;
                                let cool = albedo * lighting.shadow_color.lerp(Vec3::new(0.55, 0.58, 0.68), 0.4);
                                let bounce = Vec3::new(0.10, 0.09, 0.11) * (-n_raw.y).clamp(0.0, 1.0);
                                cool.lerp(warm, term)
                                    + bounce
                                    + lighting.rim_color * rim_mask * 0.45
                                    + lighting.secondary_rim_color * sec_rim * 0.40
                            }
                        };

                        // 可选：脸部五官十字参考线
                        if params.show_face_guides && face_front > 0.04 {
                            let c_line = 1.0 - smoothstep(0.011, 0.022, hnp.x.abs());
                            let b_line = 1.0 - smoothstep(0.008, 0.018, (hnp.y - guide_ys[0]).abs());
                            let e_line = 1.0 - smoothstep(0.011, 0.022, (hnp.y - guide_ys[1]).abs());
                            let n_line = 1.0 - smoothstep(0.007, 0.017, (hnp.y - guide_ys[2]).abs());
                            let m_line = 1.0 - smoothstep(0.007, 0.017, (hnp.y - guide_ys[3]).abs());
                            let sec_g = b_line.max(n_line).max(m_line);
                            let pri_g = c_line.max(e_line);
                            col = col.lerp(Vec3::new(0.28, 0.55, 0.85), sec_g * face_front * 0.55);
                            col = col.lerp(Vec3::new(0.88, 0.28, 0.44), pri_g * face_front * 0.82);
                        }

                        // 可选：身体中线与结构环
                        if params.show_body_guides && hmask < 0.35 && !pdata.is_head {
                            let rx = (wpos.x - body_pivot_world.x).abs();
                            let torso_c = (1.0 - smoothstep(0.0035, 0.007, rx))
                                * smoothstep(0.15, 0.55, n_raw.z.abs())
                                * (1.0 - smoothstep(0.22, 0.30, rx));
                            let r1 = 1.0 - smoothstep(0.003, 0.006, (wpos.y - (body_pivot_world.y + 0.23)).abs());
                            let r2 = 1.0 - smoothstep(0.003, 0.006, (wpos.y - (body_pivot_world.y + 0.04)).abs());
                            let r3 = 1.0 - smoothstep(0.003, 0.006, (wpos.y - (body_pivot_world.y - 0.12)).abs());
                            let rings = r1.max(r2).max(r3) * (1.0 - smoothstep(0.19, 0.26, rx));
                            let bl = (torso_c * 0.65).max(rings * 0.42);
                            col = col.lerp(Vec3::new(0.24, 0.50, 0.78), bl * 0.55);
                        }

                        let ci = di * 4;
                        band_color[ci] = (col.x.clamp(0.0, 1.0) * 255.0) as u8;
                        band_color[ci + 1] = (col.y.clamp(0.0, 1.0) * 255.0) as u8;
                        band_color[ci + 2] = (col.z.clamp(0.0, 1.0) * 255.0) as u8;
                        band_color[ci + 3] = 255;
                    }
                }
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        let row_bytes = (w * 4) as usize;
        let band_color_len = (band_h as usize) * row_bytes;
        let band_depth_len = (band_h as usize) * (w as usize);
        color_buf
            .par_chunks_mut(band_color_len)
            .zip(depth_buf.par_chunks_mut(band_depth_len))
            .enumerate()
            .for_each(|(idx, (cb, db))| {
                rasterize_band(idx as u32, cb, db);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        let row_bytes = (w * 4) as usize;
        let band_color_len = (band_h as usize) * row_bytes;
        let band_depth_len = (band_h as usize) * (w as usize);
        for idx in 0..num_bands as usize {
            let cs = idx * band_color_len;
            let ce = (cs + band_color_len).min(color_buf.len());
            let ds = idx * band_depth_len;
            let de = (ds + band_depth_len).min(depth_buf.len());
            rasterize_band(idx as u32, &mut color_buf[cs..ce], &mut depth_buf[ds..de]);
        }
    }
    let _ = num_bands;

    color_buf
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if (e1 - e0).abs() < 1e-8 {
        return if x >= e1 { 1.0 } else { 0.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn smootherstep01(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    c * c * c * (c * (c * 6.0 - 15.0) + 10.0)
}

fn locate_desc_interval(axis: &[f32], value: f32) -> (usize, usize, f32) {
    let last = axis.len() - 1;
    if value >= axis[0] {
        return (0, 0, 0.0);
    }
    if value <= axis[last] {
        return (last, last, 0.0);
    }
    for i in 0..last {
        let hi = axis[i];
        let lo = axis[i + 1];
        if value <= hi && value >= lo {
            let span = hi - lo;
            let t = if span > 1e-6 { (hi - value) / span } else { 0.0 };
            return (i, i + 1, t);
        }
    }
    (last, last, 0.0)
}

fn evaluate_grid_6x7_weights(
    yaw_deg: f32,
    pitch_deg: f32,
    strength: f32,
    out: &mut HashMap<String, f32>,
) {
    let back_fade = 1.0 - smoothstep(105.0, 145.0, yaw_deg.abs());
    if back_fade <= 1e-5 {
        return;
    }
    let eval_yaw = yaw_deg.clamp(-90.0, 90.0);
    let eval_pitch = pitch_deg.clamp(GRID_PITCHES[5], GRID_PITCHES[0]);
    let (r0, r1, t_row) = locate_desc_interval(&GRID_PITCHES, eval_pitch);
    let (c0, c1, t_col) = locate_desc_interval(&GRID_YAWS, eval_yaw);

    let u_row = smootherstep01(t_row);
    let u_col = smootherstep01(t_col);
    let wr0 = 1.0 - u_row;
    let wr1 = u_row;
    let wc0 = 1.0 - u_col;
    let wc1 = u_col;
    let scale = strength * back_fade;

    let corners = [
        (r0, c0, wr0 * wc0),
        (r0, c1, wr0 * wc1),
        (r1, c0, wr1 * wc0),
        (r1, c1, wr1 * wc1),
    ];
    for (ri, ci, w) in corners {
        if w <= 1e-6 || (ri == 2 && ci == 3) {
            continue;
        }
        let key = format!("vd_g_r{}_c{}", ri + 1, ci + 1);
        *out.entry(key).or_insert(0.0) += w * scale;
    }
}

fn evaluate_classic_rbf_weights(
    yaw_deg: f32,
    pitch_deg: f32,
    sigma_deg: f32,
    strength: f32,
    out: &mut HashMap<String, f32>,
) {
    let back_fade = 1.0 - smoothstep(105.0, 145.0, yaw_deg.abs());
    if back_fade <= 1e-5 {
        return;
    }
    let eval_yaw = yaw_deg.clamp(-90.0, 90.0);
    let support_r = (sigma_deg * 1.65).max(46.0);
    let wendland = |dist: f32| -> f32 {
        let u = dist / support_r;
        let core = if u < 1.0 {
            (1.0 - u).powi(4) * (4.0 * u + 1.0)
        } else {
            0.0
        };
        core + 1e-4 * (-(dist * dist) / (2.0 * 48.0 * 48.0)).exp()
    };

    let d0 = (eval_yaw * eval_yaw + (pitch_deg * 1.15).powi(2)).sqrt();
    let mut sum = wendland(d0);
    let mut raws = Vec::with_capacity(CLASSIC_RBF_ANCHORS.len());
    for &(name, ay, ap) in CLASSIC_RBF_ANCHORS {
        let dy = eval_yaw - ay;
        let dp = (pitch_deg - ap) * 1.15;
        let w = wendland((dy * dy + dp * dp).sqrt());
        raws.push((name, w));
        sum += w;
    }
    let scale = (strength * back_fade) / sum.max(1e-6);
    for (name, w) in raws {
        if w * scale > 1e-4 {
            out.insert(name.to_string(), w * scale);
        }
    }
}

fn evaluate_anime_feature_weights(
    yaw_deg: f32,
    strength: f32,
    eye_counter_persp: f32,
    mouth_shift: f32,
    out: &mut HashMap<String, f32>,
) {
    let abs_yaw = yaw_deg.abs();
    let back_fade = 1.0 - smoothstep(105.0, 145.0, abs_yaw);
    if back_fade <= 1e-5 {
        return;
    }
    let eff = strength * back_fade;
    let eye_bell = (smoothstep(14.0, 44.0, abs_yaw) * (1.0 - smoothstep(66.0, 90.0, abs_yaw))).clamp(0.0, 1.0);
    let mouth_bell = (smoothstep(24.0, 62.0, abs_yaw) * (1.0 - smoothstep(82.0, 108.0, abs_yaw))).clamp(0.0, 1.0);
    if yaw_deg > 0.0 {
        out.insert("vd_eye_far_r".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_r".into(), mouth_bell * mouth_shift * eff);
    } else if yaw_deg < 0.0 {
        out.insert("vd_eye_far_l".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_l".into(), mouth_bell * mouth_shift * eff);
    }
}

/// 1:1 复刻 `algorithms.js:createProceduralFaceSdfTexture`（256×256 单通道阈值图）
fn build_procedural_face_sdf(size: u32) -> Vec<f32> {
    let mut data = vec![0.5f32; (size * size) as usize];
    for iy in 0..size {
        let v = iy as f32 / (size - 1) as f32;
        let ny = (v - 0.5) * 2.0;
        for ix in 0..size {
            let u = ix as f32 / (size - 1) as f32;
            let mut thr = 1.0 - u;
            let nose_w = (-( (ny + 0.14) / 0.22 ).powi(2)).exp();
            let nose_x = (-( (u - 0.52) / 0.14 ).powi(2)).exp();
            thr += 0.14 * nose_w * nose_x;

            let brow_w = (-( (ny - 0.24) / 0.16 ).powi(2)).exp();
            thr += 0.07 * brow_w * (1.0 - (u - 0.5).abs() * 1.4).max(0.0);

            let cheek_w = (-( (ny + 0.24) / 0.28 ).powi(2)).exp();
            let cheek_x = (-( (u - 0.72) / 0.20 ).powi(2)).exp();
            thr += 0.09 * cheek_w * cheek_x;

            let chin_w = (-( (ny + 0.72) / 0.18 ).powi(2)).exp();
            let chin_x = (-( (u - 0.5) / 0.25 ).powi(2)).exp();
            thr -= 0.05 * chin_w * chin_x;

            let forehead_w = ((ny - 0.35) / 0.65).clamp(0.0, 1.0);
            thr += 0.04 * forehead_w * (1.0 - (u - 0.5).abs() * 1.2).max(0.0);

            data[(iy * size + ix) as usize] = thr.clamp(0.02, 0.98);
        }
    }
    data
}

// --- GLB 二进制访问器解析辅助 ---

fn read_buffer_view<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    bv_idx: usize,
) -> Result<&'a [u8], AnimePoseError> {
    let bv = bvs
        .get(bv_idx)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} out of range")))?;
    let offset = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let len = bv
        .get("byteLength")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} missing byteLength")))?
        as usize;
    bin.get(offset..offset + len)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} slice OOB")))
}

fn accessor_slice<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<(&'a [u8], usize, u64, usize), AnimePoseError> {
    let acc = accs
        .get(acc_idx)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} out of range")))?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing bufferView")))?
        as usize;
    let count = acc
        .get("count")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing count")))?
        as usize;
    let comp_type = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing componentType")))?;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv = &bvs[bv_idx];
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let slice = read_buffer_view(bin, bvs, bv_idx)?;
    let sub = slice
        .get(acc_off..)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} offset OOB")))?;
    Ok((sub, count, comp_type, stride))
}

fn read_vec2_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Vec2>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    if comp != 5126 {
        return Err(AnimePoseError::InvalidAccessor(format!("expected f32 VEC2, got {comp}")));
    }
    let step = if stride > 0 { stride } else { 8 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * step;
        let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
        let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
        out.push(Vec2::new(x, y));
    }
    Ok(out)
}

fn read_vec3_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Vec3>, AnimePoseError> {
    let acc = accs
        .get(acc_idx)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} out of range")))?;
    let count = acc
        .get("count")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing count")))?
        as usize;
    let comp = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing componentType")))?;
    if comp != 5126 {
        return Err(AnimePoseError::InvalidAccessor(format!(
            "expected f32 VEC3, got {comp}"
        )));
    }

    // glTF 2.0: 缺少 bufferView 时基础数组全零（常见于稀疏 Morph Target 访问器）
    let mut out = if acc.get("bufferView").and_then(|v| v.as_u64()).is_some() {
        let (data, _, _, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
        let step = if stride > 0 { stride } else { 12 };
        let mut base = Vec::with_capacity(count);
        for i in 0..count {
            let o = i * step;
            if o + 12 > data.len() {
                return Err(AnimePoseError::InvalidAccessor(format!(
                    "accessor {acc_idx} VEC3 element {i} OOB"
                )));
            }
            let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
            let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
            let z = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap());
            base.push(Vec3::new(x, y, z));
        }
        base
    } else {
        vec![Vec3::ZERO; count]
    };

    // glTF 2.0 Sparse Accessor 覆盖层
    if let Some(sparse) = acc.get("sparse") {
        let s_count = sparse
            .get("count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        if s_count > 0 {
            let idx_obj = sparse.get("indices").ok_or_else(|| {
                AnimePoseError::InvalidAccessor(format!("sparse accessor {acc_idx} missing indices"))
            })?;
            let val_obj = sparse.get("values").ok_or_else(|| {
                AnimePoseError::InvalidAccessor(format!("sparse accessor {acc_idx} missing values"))
            })?;
            let idx_bv = idx_obj
                .get("bufferView")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!(
                        "sparse indices {acc_idx} missing bufferView"
                    ))
                })? as usize;
            let idx_off = idx_obj
                .get("byteOffset")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            let idx_comp = idx_obj
                .get("componentType")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!(
                        "sparse indices {acc_idx} missing componentType"
                    ))
                })?;
            let val_bv = val_obj
                .get("bufferView")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!(
                        "sparse values {acc_idx} missing bufferView"
                    ))
                })? as usize;
            let val_off = val_obj
                .get("byteOffset")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;

            let idx_slice = read_buffer_view(bin, bvs, idx_bv)?
                .get(idx_off..)
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!("sparse indices {acc_idx} offset OOB"))
                })?;
            let val_slice = read_buffer_view(bin, bvs, val_bv)?
                .get(val_off..)
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!("sparse values {acc_idx} offset OOB"))
                })?;

            for k in 0..s_count {
                let target_i = match idx_comp {
                    5121 => {
                        if k >= idx_slice.len() {
                            return Err(AnimePoseError::InvalidAccessor(format!(
                                "sparse u8 index {k} OOB"
                            )));
                        }
                        idx_slice[k] as usize
                    }
                    5123 => {
                        let o = k * 2;
                        if o + 2 > idx_slice.len() {
                            return Err(AnimePoseError::InvalidAccessor(format!(
                                "sparse u16 index {k} OOB"
                            )));
                        }
                        u16::from_le_bytes(idx_slice[o..o + 2].try_into().unwrap()) as usize
                    }
                    5125 => {
                        let o = k * 4;
                        if o + 4 > idx_slice.len() {
                            return Err(AnimePoseError::InvalidAccessor(format!(
                                "sparse u32 index {k} OOB"
                            )));
                        }
                        u32::from_le_bytes(idx_slice[o..o + 4].try_into().unwrap()) as usize
                    }
                    other => {
                        return Err(AnimePoseError::InvalidAccessor(format!(
                            "unsupported sparse index componentType {other}"
                        )));
                    }
                };
                let vo = k * 12;
                if vo + 12 > val_slice.len() {
                    return Err(AnimePoseError::InvalidAccessor(format!(
                        "sparse VEC3 value {k} OOB"
                    )));
                }
                let x = f32::from_le_bytes(val_slice[vo..vo + 4].try_into().unwrap());
                let y = f32::from_le_bytes(val_slice[vo + 4..vo + 8].try_into().unwrap());
                let z = f32::from_le_bytes(val_slice[vo + 8..vo + 12].try_into().unwrap());
                if let Some(slot) = out.get_mut(target_i) {
                    *slot = Vec3::new(x, y, z);
                }
            }
        }
    }

    Ok(out)
}

fn read_vec4_norm_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<[f32; 4]>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5126 => {
            let step = if stride > 0 { stride } else { 16 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    f32::from_le_bytes(data[o..o + 4].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap()),
                ]);
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 8 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 4..o + 6].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 6..o + 8].try_into().unwrap()) as f32 / 65535.0,
                ]);
            }
        }
        5121 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    data[o] as f32 / 255.0,
                    data[o + 1] as f32 / 255.0,
                    data[o + 2] as f32 / 255.0,
                    data[o + 3] as f32 / 255.0,
                ]);
            }
        }
        _ => {
            return Err(AnimePoseError::InvalidAccessor(format!(
                "unsupported VEC4 componentType {comp}"
            )));
        }
    }
    Ok(out)
}

fn read_joints_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<[u16; 4]>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5121 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    data[o] as u16,
                    data[o + 1] as u16,
                    data[o + 2] as u16,
                    data[o + 3] as u16,
                ]);
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 8 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    u16::from_le_bytes(data[o..o + 2].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 4..o + 6].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 6..o + 8].try_into().unwrap()),
                ]);
            }
        }
        _ => {
            return Err(AnimePoseError::InvalidAccessor(format!(
                "unsupported JOINTS_0 componentType {comp}"
            )));
        }
    }
    Ok(out)
}

fn read_indices_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<u32>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5123 => {
            let step = if stride > 0 { stride } else { 2 };
            for i in 0..count {
                let o = i * step;
                out.push(u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as u32);
            }
        }
        5125 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                out.push(u32::from_le_bytes(data[o..o + 4].try_into().unwrap()));
            }
        }
        _ => {
            return Err(AnimePoseError::InvalidAccessor(format!(
                "unsupported indices componentType {comp}"
            )));
        }
    }
    Ok(out)
}

fn read_mat4_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Mat4>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    if comp != 5126 {
        return Err(AnimePoseError::InvalidAccessor(format!("expected f32 MAT4, got {comp}")));
    }
    let step = if stride > 0 { stride } else { 64 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * step;
        let mut cols = [0.0f32; 16];
        for k in 0..16 {
            cols[k] = f32::from_le_bytes(data[o + k * 4..o + k * 4 + 4].try_into().unwrap());
        }
        out.push(Mat4::from_cols_array(&cols));
    }
    Ok(out)
}

fn read_vec3_opt(v: Option<&serde_json::Value>) -> Option<Vec3> {
    let a = v?.as_array()?;
    if a.len() < 3 {
        return None;
    }
    Some(Vec3::new(
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
    ))
}

fn read_quat_opt(v: Option<&serde_json::Value>) -> Option<Quat> {
    let a = v?.as_array()?;
    if a.len() < 4 {
        return None;
    }
    Some(Quat::from_xyzw(
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
        a[3].as_f64()? as f32,
    ))
}
