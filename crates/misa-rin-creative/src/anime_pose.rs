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

/// 单手五指灵活姿态参数（左右手可独立配置或联动镜像）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnimeHandPose {
    /// 五指弯曲度 [大拇指, 食指, 中指, 无名指, 小指]，范围 -0.25..=1.0（0=自然伸直，1=完全握紧）
    pub finger_curls: [f32; 5],
    /// 五指张开/并拢度，范围 -0.5..=1.0（-0.5=紧密并拢，0=自然微张，1=大幅张开）
    pub spread: f32,
    /// 拇指对掌内收度，范围 0.0..=1.0（0=外展平摊，1=扣向掌心/对准食中指）
    pub thumb_oppose: f32,
}

impl AnimeHandPose {
    pub const fn new(finger_curls: [f32; 5], spread: f32, thumb_oppose: f32) -> Self {
        Self {
            finger_curls,
            spread,
            thumb_oppose,
        }
    }

    pub fn clamped(self) -> Self {
        Self {
            finger_curls: [
                self.finger_curls[0].clamp(-0.25, 1.0),
                self.finger_curls[1].clamp(-0.25, 1.0),
                self.finger_curls[2].clamp(-0.25, 1.0),
                self.finger_curls[3].clamp(-0.25, 1.0),
                self.finger_curls[4].clamp(-0.25, 1.0),
            ],
            spread: self.spread.clamp(-0.5, 1.0),
            thumb_oppose: self.thumb_oppose.clamp(0.0, 1.0),
        }
    }
}

impl Default for AnimeHandPose {
    fn default() -> Self {
        BUILTIN_ANIME_HAND_POSES[0].pose
    }
}

/// 内置常用手势预设
#[derive(Debug, Clone)]
pub struct AnimeBuiltinHandPose {
    pub id: &'static str,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub pose: AnimeHandPose,
}

pub const BUILTIN_ANIME_HAND_POSES: &[AnimeBuiltinHandPose] = &[
    AnimeBuiltinHandPose {
        id: "relax",
        label_zh: "自然放松",
        label_en: "Relaxed",
        pose: AnimeHandPose::new([0.16, 0.18, 0.28, 0.38, 0.48], 0.08, 0.24),
    },
    AnimeBuiltinHandPose {
        id: "open",
        label_zh: "五指张开",
        label_en: "Open Hand",
        pose: AnimeHandPose::new([-0.06, -0.04, -0.04, -0.02, 0.0], 0.88, 0.0),
    },
    AnimeBuiltinHandPose {
        id: "fist",
        label_zh: "紧握拳头",
        label_en: "Fist",
        pose: AnimeHandPose::new([0.74, 0.98, 1.0, 1.0, 0.98], -0.28, 0.95),
    },
    AnimeBuiltinHandPose {
        id: "peace",
        label_zh: "剪刀手",
        label_en: "Peace Sign",
        pose: AnimeHandPose::new([0.66, -0.04, -0.04, 0.96, 0.96], 0.56, 0.88),
    },
    AnimeBuiltinHandPose {
        id: "point",
        label_zh: "食指指向",
        label_en: "Point",
        pose: AnimeHandPose::new([0.64, -0.06, 0.96, 0.98, 0.98], -0.10, 0.86),
    },
    AnimeBuiltinHandPose {
        id: "hold",
        label_zh: "轻握道具",
        label_en: "Hold Grip",
        pose: AnimeHandPose::new([0.40, 0.56, 0.62, 0.68, 0.74], -0.10, 0.66),
    },
    AnimeBuiltinHandPose {
        id: "ok",
        label_zh: "OK 捏持",
        label_en: "OK / Pinch",
        pose: AnimeHandPose::new([0.52, 0.74, 0.12, 0.18, 0.26], 0.34, 0.82),
    },
    AnimeBuiltinHandPose {
        id: "thumbs_up",
        label_zh: "竖大拇指",
        label_en: "Thumbs Up",
        pose: AnimeHandPose::new([-0.12, 0.96, 0.98, 0.98, 0.96], -0.22, 0.02),
    },
    AnimeBuiltinHandPose {
        id: "flat",
        label_zh: "并拢手刀",
        label_en: "Flat Blade",
        pose: AnimeHandPose::new([0.14, 0.0, 0.0, 0.0, 0.0], -0.45, 0.30),
    },
    AnimeBuiltinHandPose {
        id: "cute_paw",
        label_zh: "轻勾手势",
        label_en: "Soft Curl",
        pose: AnimeHandPose::new([0.34, 0.44, 0.50, 0.56, 0.62], 0.20, 0.34),
    },
];

pub fn find_builtin_hand_pose(id: &str) -> &'static AnimeBuiltinHandPose {
    BUILTIN_ANIME_HAND_POSES
        .iter()
        .find(|p| p.id == id.trim())
        .unwrap_or(&BUILTIN_ANIME_HAND_POSES[0])
}

/// 内置固定模特姿势元数据
#[derive(Debug, Clone)]
pub struct AnimeBuiltinPose {
    pub id: &'static str,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub default_left_hand: &'static str,
    pub default_right_hand: &'static str,
    pub hips_offset: [f32; 3],
    /// 骨骼欧拉角旋转（解剖局部轴，单位：度）
    pub rotations: &'static [(&'static str, [f32; 3])],
}

pub const BUILTIN_ANIME_POSES: &[AnimeBuiltinPose] = &[
    AnimeBuiltinPose {
        id: "stand_natural",
        label_zh: "自然站姿",
        label_en: "Natural Stand",
        default_left_hand: "relax",
        default_right_hand: "relax",
        hips_offset: [0.0, 0.0, 0.0],
        rotations: &[
            ("hips", [0.0, -7.0, 2.5]),
            ("spine", [2.0, 4.0, -2.0]),
            ("chest", [0.0, 4.0, -1.5]),
            ("neck", [2.0, 3.0, 1.5]),
            ("head", [-3.0, 5.0, 3.5]),
            ("shoulderL", [0.0, 0.0, -1.0]),
            ("upperArmL", [4.0, 10.0, 14.0]),
            ("lowerArmL", [-16.0, -10.0, 0.0]),
            ("handL", [0.0, 0.0, -5.0]),
            ("shoulderR", [0.0, 0.0, 1.0]),
            ("upperArmR", [6.0, -10.0, -15.0]),
            ("lowerArmR", [-22.0, 10.0, 0.0]),
            ("handR", [0.0, 0.0, 5.0]),
            ("upperLegL", [-3.0, 6.0, 4.5]),
            ("lowerLegL", [6.0, 0.0, 0.0]),
            ("footL", [-3.0, 4.0, -4.0]),
            ("upperLegR", [3.0, -5.0, -2.0]),
            ("lowerLegR", [4.0, 0.0, 0.0]),
            ("footR", [-6.0, -4.0, 2.0]),
        ],
    },
    AnimeBuiltinPose {
        // 保留旧 ID，兼容已有的 A-Pose 调用。
        id: "t_pose",
        label_zh: "标准 A-Pose",
        label_en: "Standard A-Pose",
        default_left_hand: "flat",
        default_right_hand: "flat",
        hips_offset: [0.0, 0.0, 0.0],
        rotations: &[
            ("upperArmL", [0.0, 0.0, 20.0]),
            ("upperArmR", [0.0, 0.0, -20.0]),
            ("upperLegL", [0.0, 0.0, 2.5]),
            ("upperLegR", [0.0, 0.0, -2.5]),
        ],
    },
    AnimeBuiltinPose {
        id: "balance_001",
        label_zh: "001 展臂后点地",
        label_en: "001 Arms Out, Toe Back",
        default_left_hand: "open",
        default_right_hand: "flat",
        // 左脚承重，右脚后伸点地。横向偏移使双手在正面全身视图中居中。
        hips_offset: [-0.11, -0.0098, 0.0],
        rotations: &[
            ("hips", [4.6, -94.9, 8.9]),
            ("spine", [-3.6, 22.0, -16.2]),
            ("chest", [-7.7, 26.3, -7.9]),
            ("neck", [2.9, 7.4, 0.9]),
            ("head", [1.0, 6.3, 1.4]),
            ("shoulderL", [-3.8, -8.0, 14.1]),
            ("upperArmL", [30.9, 42.9, 57.4]),
            ("lowerArmL", [-7.2, -30.4, 0.0]),
            ("handL", [47.0, -7.0, 8.0]),
            ("shoulderR", [6.7, 7.0, -17.4]),
            ("upperArmR", [18.0, -69.1, -48.1]),
            ("lowerArmR", [-10.5, 55.2, 0.0]),
            ("handR", [7.3, 13.9, -41.0]),
            ("upperLegL", [-11.5, 6.6, -8.9]),
            ("lowerLegL", [4.7, 0.0, 0.0]),
            ("footL", [2.4, 8.5, 0.7]),
            ("upperLegR", [20.8, 1.8, -10.7]),
            ("lowerLegR", [4.9, 0.0, 0.0]),
            ("footR", [28.0, 5.4, -10.9]),
        ],
    },
    AnimeBuiltinPose {
        id: "w_sit_002",
        label_zh: "002 鸭子坐",
        label_en: "002 W-Sit",
        default_left_hand: "hold",
        default_right_hand: "hold",
        // 小腿折向髋外侧，双手在膝前一前一后轻握。
        hips_offset: [0.0, -0.728, 0.0],
        rotations: &[
            ("hips", [2.0, -22.0, 0.0]),
            ("spine", [10.0, 4.0, -2.0]),
            ("chest", [-7.0, 5.0, 1.0]),
            ("neck", [-5.0, 3.0, 1.0]),
            ("head", [-7.0, 1.0, 0.0]),
            ("shoulderL", [-1.2, -23.9, 0.6]),
            ("upperArmL", [-39.6, -34.8, 9.3]),
            ("lowerArmL", [-5.5, -26.5, 0.0]),
            ("handL", [-22.1, -1.9, -20.7]),
            ("shoulderR", [-1.1, 11.0, -7.0]),
            ("upperArmR", [-32.9, 27.5, -1.8]),
            ("lowerArmR", [-11.1, 11.6, 0.0]),
            ("handR", [14.3, -1.0, 38.9]),
            ("upperLegL", [-87.0, -79.0, 22.0]),
            ("lowerLegL", [145.0, 0.0, 0.0]),
            ("footL", [23.0, 7.7, -3.0]),
            ("upperLegR", [-87.0, 79.0, -22.0]),
            ("lowerLegR", [145.0, 0.0, 0.0]),
            ("footR", [23.0, -7.7, 3.0]),
        ],
    },
    AnimeBuiltinPose {
        id: "feet_together_003",
        label_zh: "003 正面并脚",
        label_en: "003 Feet Together",
        default_left_hand: "flat",
        default_right_hand: "flat",
        // 双腿向中线收拢，脚踝反向补偿，保持两侧脚底水平。
        hips_offset: [0.0, -0.002, 0.0],
        rotations: &[
            ("upperArmL", [1.0, -12.0, 13.5]),
            ("lowerArmL", [-6.0, -20.0, 0.0]),
            ("handL", [2.0, 0.0, 10.0]),
            ("upperArmR", [1.0, 12.0, -13.5]),
            ("lowerArmR", [-6.0, 20.0, 0.0]),
            ("handR", [2.0, 0.0, -10.0]),
            ("upperLegL", [-2.0, 0.0, -2.6]),
            ("lowerLegL", [4.0, 0.0, 0.0]),
            ("footL", [-2.0, -2.1, 2.6]),
            ("upperLegR", [-2.0, 0.0, 2.6]),
            ("lowerLegR", [4.0, 0.0, 0.0]),
            ("footR", [-2.0, 2.1, -2.6]),
        ],
    },
    AnimeBuiltinPose {
        id: "hands_on_hips_004",
        label_zh: "004 双手叉腰",
        label_en: "004 Hands on Hips",
        default_left_hand: "relax",
        default_right_hand: "relax",
        // 重心落在右腿，左脚向外轻点，双肘随肩线错开。
        hips_offset: [-0.056, -0.0156, 0.0],
        rotations: &[
            ("hips", [4.0, -8.2, -8.7]),
            ("spine", [1.1, -3.7, 0.9]),
            ("chest", [0.2, -8.7, 3.6]),
            ("neck", [-1.2, -0.9, 2.0]),
            ("head", [-1.7, 0.3, 9.7]),
            ("shoulderL", [1.4, -3.7, 14.0]),
            ("upperArmL", [46.2, -18.9, 14.2]),
            ("lowerArmL", [-116.5, 18.4, 0.0]),
            ("handL", [26.7, -10.2, 37.6]),
            ("shoulderR", [-1.0, 2.5, -11.3]),
            ("upperArmR", [29.9, 31.1, -35.1]),
            ("lowerArmR", [-120.2, -22.8, 0.0]),
            ("handR", [41.6, 4.2, -45.0]),
            ("upperLegL", [-2.2, 11.2, 24.7]),
            ("lowerLegL", [0.6, 0.0, 0.0]),
            ("footL", [0.8, -11.8, -16.1]),
            ("upperLegR", [-8.8, 8.5, 12.6]),
            ("lowerLegR", [9.7, 0.0, 0.0]),
            ("footR", [-4.5, 3.3, -3.1]),
        ],
    },
];

pub fn find_builtin_pose(id: &str) -> &'static AnimeBuiltinPose {
    BUILTIN_ANIME_POSES
        .iter()
        .find(|p| p.id == id.trim())
        .unwrap_or(&BUILTIN_ANIME_POSES[0])
}

/// 固定顺序的 19 根主控骨骼名称表（与 `ANIME_BONE_DOF_SPECS` 及 `AnimeCustomPose::bone_eulers` 一一对应）
pub const ANIME_POSE_BONE_NAMES: [&str; 19] = [
    "hips",
    "spine",
    "chest",
    "neck",
    "head",
    "shoulderL",
    "upperArmL",
    "lowerArmL",
    "handL",
    "shoulderR",
    "upperArmR",
    "lowerArmR",
    "handR",
    "upperLegL",
    "lowerLegL",
    "footL",
    "upperLegR",
    "lowerLegR",
    "footR",
];

/// 单根主控骨骼的解剖学自由度规格（角度范围与 `anatomical_joint_quat` 严格一致）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimeBoneDofSpec {
    pub index: usize,
    pub name: &'static str,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub min_deg: [f32; 3],
    pub max_deg: [f32; 3],
    pub active_axes: [bool; 3],
    pub axis_labels_zh: [&'static str; 3],
    pub is_limb: bool,
}

pub const ANIME_BONE_DOF_SPECS: [AnimeBoneDofSpec; 19] = [
    AnimeBoneDofSpec {
        index: 0,
        name: "hips",
        label_zh: "骨盆",
        label_en: "Pelvis / Hips",
        min_deg: [-85.0, -180.0, -65.0],
        max_deg: [85.0, 180.0, 65.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["俯仰倾胯", "左右转胯", "侧倾歪胯"],
        is_limb: false,
    },
    AnimeBoneDofSpec {
        index: 1,
        name: "spine",
        label_zh: "腰椎",
        label_en: "Spine",
        min_deg: [-40.0, -45.0, -30.0],
        max_deg: [45.0, 45.0, 30.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["俯仰弯腰", "左右转体", "侧倾折腰"],
        is_limb: false,
    },
    AnimeBoneDofSpec {
        index: 2,
        name: "chest",
        label_zh: "胸腔",
        label_en: "Chest",
        min_deg: [-40.0, -45.0, -30.0],
        max_deg: [45.0, 45.0, 30.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["挺胸含胸", "左右转体", "侧倾摆胸"],
        is_limb: false,
    },
    AnimeBoneDofSpec {
        index: 3,
        name: "neck",
        label_zh: "颈部",
        label_en: "Neck",
        min_deg: [-35.0, -45.0, -25.0],
        max_deg: [35.0, 45.0, 25.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["俯仰点头", "左右转体", "侧倾歪头"],
        is_limb: false,
    },
    AnimeBoneDofSpec {
        index: 4,
        name: "head",
        label_zh: "头部",
        label_en: "Head",
        min_deg: [-40.0, -65.0, -35.0],
        max_deg: [40.0, 65.0, 35.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["俯仰点头", "左右转体", "侧倾歪头"],
        is_limb: false,
    },
    AnimeBoneDofSpec {
        index: 5,
        name: "shoulderL",
        label_zh: "左锁骨",
        label_en: "Left Shoulder",
        min_deg: [-20.0, -25.0, -12.0],
        max_deg: [20.0, 25.0, 32.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后倾肩", "前后送肩", "耸肩沉肩"],
        is_limb: false,
    },
    AnimeBoneDofSpec {
        index: 6,
        name: "upperArmL",
        label_zh: "左大臂",
        label_en: "Left Upper Arm",
        min_deg: [-170.0, -105.0, -35.0],
        max_deg: [70.0, 105.0, 165.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 7,
        name: "lowerArmL",
        label_zh: "左小臂",
        label_en: "Left Forearm",
        min_deg: [-145.0, -85.0, 0.0],
        max_deg: [0.0, 85.0, 0.0],
        active_axes: [true, true, false],
        axis_labels_zh: ["屈伸弯曲", "前臂旋拧", ""],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 8,
        name: "handL",
        label_zh: "左手腕",
        label_en: "Left Wrist",
        min_deg: [-75.0, -30.0, -45.0],
        max_deg: [75.0, 30.0, 45.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 9,
        name: "shoulderR",
        label_zh: "右锁骨",
        label_en: "Right Shoulder",
        min_deg: [-20.0, -25.0, -32.0],
        max_deg: [20.0, 25.0, 12.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后倾肩", "前后送肩", "耸肩沉肩"],
        is_limb: false,
    },
    AnimeBoneDofSpec {
        index: 10,
        name: "upperArmR",
        label_zh: "右大臂",
        label_en: "Right Upper Arm",
        min_deg: [-170.0, -105.0, -165.0],
        max_deg: [70.0, 105.0, 35.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 11,
        name: "lowerArmR",
        label_zh: "右小臂",
        label_en: "Right Forearm",
        min_deg: [-145.0, -85.0, 0.0],
        max_deg: [0.0, 85.0, 0.0],
        active_axes: [true, true, false],
        axis_labels_zh: ["屈伸弯曲", "前臂旋拧", ""],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 12,
        name: "handR",
        label_zh: "右手腕",
        label_en: "Right Wrist",
        min_deg: [-75.0, -30.0, -45.0],
        max_deg: [75.0, 30.0, 45.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 13,
        name: "upperLegL",
        label_zh: "左大腿",
        label_en: "Left Thigh",
        // 鸭子坐时大腿需要更大的内旋，才能让小腿平放在髋外侧。左右腿的内旋方向相反。
        min_deg: [-130.0, -80.0, -25.0],
        max_deg: [45.0, 55.0, 75.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 14,
        name: "lowerLegL",
        label_zh: "左小腿",
        label_en: "Left Shin",
        min_deg: [0.0, 0.0, 0.0],
        max_deg: [145.0, 0.0, 0.0],
        active_axes: [true, false, false],
        axis_labels_zh: ["屈膝弯曲", "", ""],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 15,
        name: "footL",
        label_zh: "左脚踝",
        label_en: "Left Ankle",
        min_deg: [-45.0, -25.0, -25.0],
        max_deg: [65.0, 25.0, 25.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 16,
        name: "upperLegR",
        label_zh: "右大腿",
        label_en: "Right Thigh",
        min_deg: [-130.0, -55.0, -75.0],
        max_deg: [45.0, 80.0, 25.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 17,
        name: "lowerLegR",
        label_zh: "右小腿",
        label_en: "Right Shin",
        min_deg: [0.0, 0.0, 0.0],
        max_deg: [145.0, 0.0, 0.0],
        active_axes: [true, false, false],
        axis_labels_zh: ["屈膝弯曲", "", ""],
        is_limb: true,
    },
    AnimeBoneDofSpec {
        index: 18,
        name: "footR",
        label_zh: "右脚踝",
        label_en: "Right Ankle",
        min_deg: [-45.0, -25.0, -25.0],
        max_deg: [65.0, 25.0, 25.0],
        active_axes: [true, true, true],
        axis_labels_zh: ["前后摆动", "轴向旋转", "侧向抬展"],
        is_limb: true,
    },
];

#[inline]
pub fn find_bone_dof_spec(bone_name: &str) -> Option<&'static AnimeBoneDofSpec> {
    let trimmed = bone_name.trim();
    ANIME_BONE_DOF_SPECS.iter().find(|s| s.name == trimmed)
}

/// 可自由编辑并持久化的全身 19 主控骨骼 + 双手五指姿态
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimeCustomPose {
    #[serde(default)]
    pub hips_offset: [f32; 3],
    #[serde(default = "default_bone_eulers")]
    pub bone_eulers: [[f32; 3]; 19],
    #[serde(default)]
    pub left_hand: AnimeHandPose,
    #[serde(default)]
    pub right_hand: AnimeHandPose,
}

fn default_bone_eulers() -> [[f32; 3]; 19] {
    [[0.0; 3]; 19]
}

impl Default for AnimeCustomPose {
    fn default() -> Self {
        Self {
            hips_offset: [0.0, 0.0, 0.0],
            bone_eulers: [[0.0; 3]; 19],
            left_hand: AnimeHandPose::default(),
            right_hand: AnimeHandPose::default(),
        }
    }
}

impl AnimeCustomPose {
    /// 从内置固定姿势预设初始化可编辑姿态（含默认左右手势）
    pub fn from_builtin(pose_id: &str) -> Self {
        let bp = find_builtin_pose(pose_id);
        let mut out = Self {
            hips_offset: bp.hips_offset,
            bone_eulers: [[0.0; 3]; 19],
            left_hand: find_builtin_hand_pose(bp.default_left_hand).pose,
            right_hand: find_builtin_hand_pose(bp.default_right_hand).pose,
        };
        for &(bname, degs) in bp.rotations {
            out.set_bone(bname, degs);
        }
        out.clamp_all();
        out
    }

    #[inline]
    pub fn bone_index(name: &str) -> Option<usize> {
        let trimmed = name.trim();
        ANIME_POSE_BONE_NAMES.iter().position(|&n| n == trimmed)
    }

    #[inline]
    pub fn get_bone(&self, name: &str) -> [f32; 3] {
        Self::bone_index(name)
            .map(|idx| self.bone_eulers[idx])
            .unwrap_or([0.0; 3])
    }

    #[inline]
    pub fn set_bone(&mut self, name: &str, degs: [f32; 3]) {
        if let Some(idx) = Self::bone_index(name) {
            self.bone_eulers[idx] = clamp_anatomical_bone_degs(ANIME_POSE_BONE_NAMES[idx], degs);
        }
    }

    pub fn clamp_all(&mut self) {
        for c in &mut self.hips_offset {
            *c = if c.is_finite() {
                c.clamp(-3.0, 3.0)
            } else {
                0.0
            };
        }
        for (idx, eulers) in self.bone_eulers.iter_mut().enumerate() {
            let clean = [
                if eulers[0].is_finite() {
                    eulers[0]
                } else {
                    0.0
                },
                if eulers[1].is_finite() {
                    eulers[1]
                } else {
                    0.0
                },
                if eulers[2].is_finite() {
                    eulers[2]
                } else {
                    0.0
                },
            ];
            *eulers = clamp_anatomical_bone_degs(ANIME_POSE_BONE_NAMES[idx], clean);
        }
        self.left_hand = self.left_hand.clamped();
        self.right_hand = self.right_hand.clamped();
    }
}

/// 预置胸围档位，自动带入协调的重力与聚拢初值
#[derive(Debug, Clone, Copy)]
pub struct AnimeBuiltinBustPreset {
    pub id: &'static str,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    /// 胸围尺寸（-1.0=平胸，0.0=标准，+1.0=夸张巨乳，+2.0=超乳）
    pub bust_size: f32,
    /// 重力/托举感（0.0=紧身塑形 .. 0.65=日常承托 .. 1.0=自然水球垂坠）
    pub bust_gravity: f32,
    /// 聚拢/外扩（-1.0=自然外扩 .. 0.0=中性 .. +1.0=聚拢托高）
    pub bust_cleavage: f32,
}

pub const BUILTIN_ANIME_BUST_PRESETS: &[AnimeBuiltinBustPreset] = &[
    AnimeBuiltinBustPreset {
        id: "flat",
        label_zh: "平胸",
        label_en: "Flat",
        bust_size: -1.0,
        bust_gravity: 0.25,
        bust_cleavage: 0.0,
    },
    AnimeBuiltinBustPreset {
        id: "petite",
        label_zh: "纤细",
        label_en: "Petite",
        bust_size: -0.45,
        bust_gravity: 0.45,
        bust_cleavage: 0.0,
    },
    AnimeBuiltinBustPreset {
        id: "standard",
        label_zh: "标准",
        label_en: "Standard",
        bust_size: 0.0,
        bust_gravity: 0.60,
        bust_cleavage: 0.0,
    },
    AnimeBuiltinBustPreset {
        id: "full",
        label_zh: "丰满",
        label_en: "Full",
        bust_size: 0.55,
        bust_gravity: 0.72,
        bust_cleavage: 0.08,
    },
    AnimeBuiltinBustPreset {
        id: "voluptuous",
        label_zh: "夸张巨乳",
        label_en: "Voluptuous",
        bust_size: 1.0,
        bust_gravity: 0.85,
        bust_cleavage: 0.05,
    },
    AnimeBuiltinBustPreset {
        id: "exaggerated",
        label_zh: "超乳",
        label_en: "Exaggerated",
        bust_size: AnimeBodyShapeParams::MAX_BUST_SIZE,
        bust_gravity: 0.90,
        bust_cleavage: 0.10,
    },
];

pub fn find_builtin_bust_preset(id: &str) -> &'static AnimeBuiltinBustPreset {
    BUILTIN_ANIME_BUST_PRESETS
        .iter()
        .find(|p| p.id == id.trim())
        .unwrap_or(&BUILTIN_ANIME_BUST_PRESETS[2])
}

/// 通用体型 Morph 规格（从 `meta.json` 反序列化，或从 GLB `body_*` / `morph_body_*` 自动发现）
#[derive(Debug, Clone, Deserialize)]
pub struct AnimeBodyMorphSpec {
    pub id: String,
    #[serde(default)]
    pub label_zh: String,
    #[serde(default)]
    pub label_en: String,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_morph_min")]
    pub min: f32,
    #[serde(default = "default_morph_max")]
    pub max: f32,
    #[serde(default)]
    pub default_value: f32,
    #[serde(default)]
    pub negative_morph: Option<String>,
    #[serde(default)]
    pub positive_morph: Option<String>,
}

fn default_morph_min() -> f32 {
    0.0
}
fn default_morph_max() -> f32 {
    1.0
}

/// 运行时体型调节参数（胸围/重力/聚拢三滑块 + 通用体型 Morph 覆盖表）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimeBodyShapeParams {
    /// 胸围尺寸（-1.0..=2.0）
    pub bust_size: f32,
    /// 重力/柔软度（0.0=紧身塑形 .. 1.0=自然水球垂坠）
    pub bust_gravity: f32,
    /// 聚拢/外扩（-1.0=外扩 .. +1.0=聚拢）
    pub bust_cleavage: f32,
    /// 通用自定义体型 Morph 权重表（key 可为 meta `body_morph_specs` 的 `id` 或 GLB 原始 morph 名称）
    pub morph_overrides: HashMap<String, f32>,
}

impl Default for AnimeBodyShapeParams {
    fn default() -> Self {
        Self {
            bust_size: 0.0,
            bust_gravity: 0.60,
            bust_cleavage: 0.0,
            morph_overrides: HashMap::new(),
        }
    }
}

impl AnimeBodyShapeParams {
    pub const MAX_BUST_SIZE: f32 = 2.0;

    pub fn clamped(&self) -> Self {
        Self {
            bust_size: self.bust_size.clamp(-1.0, Self::MAX_BUST_SIZE),
            bust_gravity: self.bust_gravity.clamp(0.0, 1.0),
            bust_cleavage: self.bust_cleavage.clamp(-1.0, 1.0),
            morph_overrides: self.morph_overrides.clone(),
        }
    }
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

fn is_body_morph(name: &str) -> bool {
    name.starts_with("body_") || name.starts_with("morph_body_")
}

mod lower_body;

/// 以原大体型为基准生成第二段形变。直接外推原始位移会让内侧顶点穿过中线。
/// 从原形态键的有效区域估算缩放中心，向胸壁平滑衰减，保留原来的重力校正键。
fn add_extended_bust(prim: &mut AnimePrimitive) {
    if prim.morphs.contains_key("body_bust_extended") {
        return;
    }
    let Some(large) = prim.morphs.get("body_bust_large") else {
        return;
    };
    let peak = large
        .positions
        .iter()
        .map(|d| d.length_squared())
        .fold(0., f32::max)
        .sqrt();
    if peak < 1e-5 || large.positions.len() != prim.positions.len() {
        return;
    }
    let samples = prim
        .positions
        .iter()
        .zip(&large.positions)
        .map(|(&p, &d)| (p + d, d.length() / peak));
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for (p, weight) in samples.clone() {
        if weight > 0.12 {
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    // 横向以胸骨为中心，限制前伸幅度，避免侧面被拉长。
    let pivot = lo + (hi - lo) * Vec3::new(0.5, 0.52, 0.16);
    let height = (hi.y - lo.y).max(1e-5);
    let depth = (hi.z - pivot.z).max(1e-5);
    let positions = samples
        .map(|(p, weight)| {
            let rel = p - pivot;
            let mut delta = rel * Vec3::new(0.45, 0.43, 0.29);
            // 上半部逐渐收回到胸廓，前缘只少量下移，保留下缘圆弧。
            let upper = smoothstep(-0.10, 0.48, rel.y / height);
            delta.y -= 0.10 * rel.z.max(0.).powi(2) / depth;
            delta * (1.0 - 0.40 * upper) * smoothstep(0.025, 0.62, weight)
        })
        .collect();
    prim.morphs.insert(
        "body_bust_extended".into(),
        MorphTargetData {
            positions,
            normals: vec![Vec3::ZERO; prim.positions.len()],
        },
    );
}

/// 只缓存体型键覆盖的三角形。UV 拆点在同一位置累加，保持光照连续。
#[derive(Debug, Clone, Default)]
struct BodySurface {
    triangles: Vec<[usize; 3]>,
    vertices: Vec<(usize, usize, f32)>,
}

impl BodySurface {
    fn new(positions: &[Vec3], indices: &[u32], morphs: &HashMap<String, MorphTargetData>) -> Self {
        let mut active = vec![false; positions.len()];
        let mut bust_extent = vec![0.0_f32; positions.len()];
        for (name, morph) in morphs.iter().filter(|(name, _)| is_body_morph(name)) {
            let bust = name.starts_with("body_bust_");
            for (i, delta) in morph.positions.iter().take(positions.len()).enumerate() {
                let r = delta.length_squared();
                active[i] |= r > 1e-12;
                if bust {
                    bust_extent[i] = bust_extent[i].max(r);
                }
            }
        }
        if !active.contains(&true) {
            return Self::default();
        }
        let faces = indices
            .chunks_exact(3)
            .map(|t| [t[0] as usize, t[1] as usize, t[2] as usize])
            .filter(|t| t.iter().all(|&i| i < positions.len()));
        // 多取两环，让细分区边界和原网格共享平滑法线。
        for _ in 0..2 {
            let before = active.clone();
            for face in faces.clone() {
                if face.iter().any(|&i| before[i]) {
                    for i in face {
                        active[i] = true;
                    }
                }
            }
        }
        let mut welded = HashMap::new();
        let mut vertices = Vec::new();
        for (i, p) in positions.iter().enumerate() {
            if active[i] {
                let key = p.to_array().map(f32::to_bits);
                // 腰腹和胸根平滑法线，只按胸部位移保留冠部曲率。
                let blend = 0.8 * (1.0 - smoothstep(0.005, 0.025, bust_extent[i].sqrt()));
                vertices.push((i, *welded.entry(key).or_insert(i), blend));
            }
        }
        let triangles = faces.filter(|t| t.iter().any(|&i| active[i])).collect();
        Self {
            triangles,
            vertices,
        }
    }

    fn update(&self, verts: &mut [TransformedVert], outline: &mut [Vec3]) {
        if self.vertices.is_empty() {
            return;
        }
        // 校正键是相对大体型的位移，GLB 法线增量却相对 Basis。
        // 用变形并蒙皮后的三角面重算法线，用 Max 权重减小不规则环线的曲率误差。
        let mut normals = vec![Vec3::ZERO; verts.len()];
        let edge = |a: usize, b: usize| {
            let e = verts[b].world_pos - verts[a].world_pos;
            e / e.length_squared().max(1e-12)
        };
        for &[a, b, c] in &self.triangles {
            let ab = edge(a, b);
            let bc = edge(b, c);
            let ca = edge(c, a);
            normals[a] += ca.cross(ab);
            normals[b] += ab.cross(bc);
            normals[c] += bc.cross(ca);
        }
        // 对每个 UV 岛的拆点汇总，再用相邻顶点平滑四次，减少色阶边界的碎折。
        for pass in 0..=4 {
            if pass > 0 {
                normals.fill(Vec3::ZERO);
                for &[a, b, c] in &self.triangles {
                    normals[a] += verts[b].world_normal + verts[c].world_normal;
                    normals[b] += verts[c].world_normal + verts[a].world_normal;
                    normals[c] += verts[a].world_normal + verts[b].world_normal;
                }
            }
            for &(i, root, _) in &self.vertices {
                if i != root {
                    let n = normals[i];
                    normals[root] += n;
                }
            }
            for &(i, root, blend) in &self.vertices {
                if let Some(n) = normals[root].try_normalize() {
                    let normal = &mut verts[i].world_normal;
                    *normal = if pass == 0 {
                        n
                    } else {
                        normal.lerp(n, blend).normalize_or_zero()
                    };
                }
            }
        }
        if !outline.is_empty() {
            for &(i, _, _) in &self.vertices {
                outline[i] = verts[i].world_normal;
            }
        }
    }

    fn update_positions_and_normals(
        &self,
        world_positions: &[Vec3],
        world_normals: &mut [Vec3],
        outline: &mut [Vec3],
    ) {
        if self.vertices.is_empty() {
            return;
        }
        let mut normals = vec![Vec3::ZERO; world_positions.len()];
        let edge = |a: usize, b: usize| {
            let e = world_positions[b] - world_positions[a];
            e / e.length_squared().max(1e-12)
        };
        for &[a, b, c] in &self.triangles {
            let ab = edge(a, b);
            let bc = edge(b, c);
            let ca = edge(c, a);
            normals[a] += ca.cross(ab);
            normals[b] += ab.cross(bc);
            normals[c] += bc.cross(ca);
        }
        for pass in 0..=4 {
            if pass > 0 {
                normals.fill(Vec3::ZERO);
                for &[a, b, c] in &self.triangles {
                    normals[a] += world_normals[b] + world_normals[c];
                    normals[b] += world_normals[c] + world_normals[a];
                    normals[c] += world_normals[a] + world_normals[b];
                }
            }
            for &(i, root, _) in &self.vertices {
                if i != root {
                    let n = normals[i];
                    normals[root] += n;
                }
            }
            for &(i, root, blend) in &self.vertices {
                if let Some(n) = normals[root].try_normalize() {
                    let normal = &mut world_normals[i];
                    *normal = if pass == 0 {
                        n
                    } else {
                        normal.lerp(n, blend).normalize_or_zero()
                    };
                }
            }
        }
        if !outline.is_empty() {
            for &(i, _, _) in &self.vertices {
                outline[i] = world_normals[i];
            }
        }
    }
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

#[derive(Debug, Clone, Copy)]
pub(crate) struct DualQuat {
    pub(crate) real: Quat,
    pub(crate) dual: Quat,
}

impl DualQuat {
    #[inline]
    pub(crate) fn from_rigid_mat4(m: Mat4) -> Self {
        let r = Quat::from_mat4(&m).normalize();
        let t = m.w_axis.truncate();
        let qt = Quat::from_xyzw(t.x, t.y, t.z, 0.0);
        let d = (qt * r) * 0.5;
        Self { real: r, dual: d }
    }

    #[inline]
    pub(crate) fn transform_point_and_normal(self, p: Vec3, n: Vec3) -> (Vec3, Vec3) {
        let tq = self.dual * self.real.conjugate();
        let t = Vec3::new(tq.x, tq.y, tq.z) * 2.0;
        let wp = self.real.mul_vec3(p) + t;
        let wn = self.real.mul_vec3(n).normalize_or_zero();
        (wp, wn)
    }
}

#[inline]
pub(crate) fn is_rigid_mat4(m: &Mat4) -> bool {
    let c0 = m.x_axis.truncate();
    let c1 = m.y_axis.truncate();
    let c2 = m.z_axis.truncate();
    let len_ok = (c0.length_squared() - 1.0).abs() < 2e-2
        && (c1.length_squared() - 1.0).abs() < 2e-2
        && (c2.length_squared() - 1.0).abs() < 2e-2;
    let ortho_ok = c0.dot(c1).abs() < 2e-2 && c0.dot(c2).abs() < 2e-2 && c1.dot(c2).abs() < 2e-2;
    let det_ok = c0.cross(c1).dot(c2) > 0.95;
    len_ok && ortho_ok && det_ok
}

#[inline]
pub(crate) fn blend_dual_quats(dqs: &[DualQuat], joints: [u16; 4], weights: [f32; 4]) -> DualQuat {
    let len = dqs.len();
    let mut ref_idx = 0usize;
    let mut max_w = -1.0f32;
    for k in 0..4 {
        let ji = joints[k] as usize;
        if ji < len && weights[k] > max_w {
            max_w = weights[k];
            ref_idx = ji;
        }
    }
    let q_ref = dqs[ref_idx].real;
    let mut r_sum = Vec4::ZERO;
    let mut d_sum = Vec4::ZERO;
    for k in 0..4 {
        let w = weights[k];
        if w <= 1e-6 {
            continue;
        }
        let ji = joints[k] as usize;
        if ji >= len {
            continue;
        }
        let dq = dqs[ji];
        let sign = if dq.real.dot(q_ref) < 0.0 { -1.0 } else { 1.0 };
        let sw = w * sign;
        r_sum += Vec4::from_array(dq.real.to_array()) * sw;
        d_sum += Vec4::from_array(dq.dual.to_array()) * sw;
    }
    let r_len = r_sum.length();
    if r_len < 1e-8 {
        return DualQuat {
            real: Quat::IDENTITY,
            dual: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
        };
    }
    let inv = 1.0 / r_len;
    let r_v = r_sum * inv;
    let mut d_v = d_sum * inv;
    // 严格正交化：保证单位对偶四元数性质 real · dual == 0，避免大位移下平移漂移
    d_v -= r_v * r_v.dot(d_v);
    DualQuat {
        real: Quat::from_array(r_v.to_array()),
        dual: Quat::from_array(d_v.to_array()),
    }
}

/// 按骨骼解剖学自由度规格裁剪欧拉角（单位：度），被禁用的轴强制归零
#[inline]
pub fn clamp_anatomical_bone_degs(bone_name: &str, degs: [f32; 3]) -> [f32; 3] {
    if let Some(spec) = find_bone_dof_spec(bone_name) {
        [
            if spec.active_axes[0] {
                degs[0].clamp(spec.min_deg[0], spec.max_deg[0])
            } else {
                0.0
            },
            if spec.active_axes[1] {
                degs[1].clamp(spec.min_deg[1], spec.max_deg[1])
            } else {
                0.0
            },
            if spec.active_axes[2] {
                degs[2].clamp(spec.min_deg[2], spec.max_deg[2])
            } else {
                0.0
            },
        ]
    } else if is_finger_bone(bone_name) {
        [
            degs[0].clamp(-45.0, 65.0),
            degs[1].clamp(-85.0, 85.0),
            degs[2].clamp(-115.0, 115.0),
        ]
    } else {
        degs
    }
}

/// 按人体解剖学关节自由度限制并构造中立系局部旋转：
/// - 肢体关节采用 `XZY`（先 Swing `(rx, rz)`，再绕骨段自身 `-Y` 轴做纯轴向 Twist `ry`）；
///   肘关节严格 1-DOF 屈伸 + 前臂旋前/旋后（禁止侧向折弯与反折），膝关节严格 1-DOF 向后弯曲；
/// - 躯干与头颈采用 `YXZ`（先左右转 Yaw，再俯仰 Pitch，再侧倾 Roll）。
#[inline]
pub fn anatomical_bone_quat(bone_name: &str, degs: [f32; 3]) -> Quat {
    let clamped = clamp_anatomical_bone_degs(bone_name, degs);
    let is_limb = find_bone_dof_spec(bone_name)
        .map(|s| s.is_limb)
        .unwrap_or_else(|| is_finger_bone(bone_name));
    let [rx, ry, rz] = clamped;
    if is_limb {
        Quat::from_euler(
            EulerRot::XZY,
            rx.to_radians(),
            rz.to_radians(),
            ry.to_radians(),
        )
    } else {
        Quat::from_euler(
            EulerRot::YXZ,
            ry.to_radians(),
            rx.to_radians(),
            rz.to_radians(),
        )
    }
}

#[inline]
fn wrap_deg_180(deg: f32) -> f32 {
    let mut d = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if d <= -180.0 {
        d += 360.0;
    }
    d
}

/// 将中立系局部四元数反解为解剖学欧拉角（度）并按关节合法自由度 clamp，与 `anatomical_bone_quat` 严格互逆。
///
/// 同时评估 Cardan 欧拉角的双等价分支（避免 `upperArmL/R` 外展超过 `±90°` 时因 `to_euler` 主值截断而翻折 180°），
/// 并针对肘/膝铰链关节做精确轴投影，兼顾精确往返与外部噪声旋转的最优合法投影。
pub fn quat_to_anatomical_bone_degs(bone_name: &str, q_neutral: Quat) -> [f32; 3] {
    let q = if q_neutral.length_squared() > 1e-10 {
        q_neutral.normalize()
    } else {
        return [0.0, 0.0, 0.0];
    };

    let trimmed = bone_name.trim();
    if matches!(trimmed, "lowerLegL" | "lowerLegR") {
        // 1-DOF X 轴纯屈膝铰链：直接由中立骨段方向 `-Y` 投影提取屈伸角
        let v = q.mul_vec3(Vec3::NEG_Y);
        let rx_deg = (-v.z).atan2(-v.y).to_degrees();
        return clamp_anatomical_bone_degs(trimmed, [rx_deg, 0.0, 0.0]);
    }
    if matches!(trimmed, "lowerArmL" | "lowerArmR") {
        // 2-DOF (X 轴屈肘 + Y 轴旋前/旋后, rz == 0)：先由 `-Y` 投影提取 X 轴屈伸，再分解残余 Y 轴纯扭转
        let v = q.mul_vec3(Vec3::NEG_Y);
        let rx_rad = (-v.z).atan2(-v.y);
        let q_swing_inv = Quat::from_rotation_x(-rx_rad);
        let mut q_twist = (q_swing_inv * q).normalize();
        if q_twist.w < 0.0 {
            q_twist = -q_twist;
        }
        let ry_rad = 2.0 * q_twist.y.atan2(q_twist.w);
        return clamp_anatomical_bone_degs(
            trimmed,
            [rx_rad.to_degrees(), ry_rad.to_degrees(), 0.0],
        );
    }

    let is_limb = find_bone_dof_spec(trimmed)
        .map(|s| s.is_limb)
        .unwrap_or_else(|| is_finger_bone(trimmed));

    let (raw_a, raw_b) = if is_limb {
        // EulerRot::XZY 返回 (rx, rz, ry)
        let (rx, rz, ry) = q.to_euler(EulerRot::XZY);
        let rx_d = rx.to_degrees();
        let ry_d = ry.to_degrees();
        let rz_d = rz.to_degrees();
        let branch1 = [rx_d, ry_d, rz_d];
        let branch2 = [
            wrap_deg_180(rx_d + 180.0),
            wrap_deg_180(ry_d + 180.0),
            wrap_deg_180(180.0 - rz_d),
        ];
        (branch1, branch2)
    } else {
        // EulerRot::YXZ 返回 (ry, rx, rz)
        let (ry, rx, rz) = q.to_euler(EulerRot::YXZ);
        let rx_d = rx.to_degrees();
        let ry_d = ry.to_degrees();
        let rz_d = rz.to_degrees();
        let branch1 = [rx_d, ry_d, rz_d];
        let branch2 = [
            wrap_deg_180(180.0 - rx_d),
            wrap_deg_180(ry_d + 180.0),
            wrap_deg_180(rz_d + 180.0),
        ];
        (branch1, branch2)
    };

    let cand_a = clamp_anatomical_bone_degs(trimmed, raw_a);
    let cand_b = clamp_anatomical_bone_degs(trimmed, raw_b);
    let qa = anatomical_bone_quat(trimmed, cand_a);
    let qb = anatomical_bone_quat(trimmed, cand_b);
    let err_a = q.angle_between(qa);
    let err_b = q.angle_between(qb);
    let clamp_dist = |raw: [f32; 3], cl: [f32; 3]| -> f32 {
        (raw[0] - cl[0]).powi(2) + (raw[1] - cl[1]).powi(2) + (raw[2] - cl[2]).powi(2)
    };
    if err_b + 1e-4 < err_a
        || ((err_b - err_a).abs() <= 1e-4
            && clamp_dist(raw_b, cand_b) + 1e-3 < clamp_dist(raw_a, cand_a))
    {
        cand_b
    } else {
        cand_a
    }
}

#[inline]
fn anatomical_joint_quat(bone_name: &str, degs: [f32; 3]) -> Quat {
    anatomical_bone_quat(bone_name, degs)
}

#[inline]
fn is_finger_bone(name: &str) -> bool {
    name.starts_with("thumb")
        || name.starts_with("index")
        || name.starts_with("middle")
        || name.starts_with("ring")
        || name.starts_with("pinky")
}

/// 将单手五指参数展开为 15 根指骨的中立解剖系欧拉角（单位：度）
/// 中立系约定（左手掌心朝 -X、右手掌心朝 +X、拇指朝 +Z、四指沿 -Y）：
/// - 四指弯曲：左手绕 -Z（rz < 0），右手绕 +Z（rz > 0）；张开：绕 ±X（-X 朝拇指，+X 朝小指）
/// - 拇指对掌：左手绕 -Y（ry < 0）+ +X + -Z 转向掌心对准食中指，右手镜像
fn populate_hand_finger_rotations(
    is_left: bool,
    hand: AnimeHandPose,
    out: &mut HashMap<&'static str, [f32; 3]>,
) {
    let h = hand.clamped();
    let s = if is_left { 1.0f32 } else { -1.0f32 };

    // 1. 大拇指（CMC / MCP / IP）
    let th_curl = h.finger_curls[0];
    let th_opp = h.thumb_oppose;
    let th_spread_adj = (h.spread.max(0.0) * 18.0 + (1.0 - th_opp) * 6.0) * (1.0 - th_opp * 0.78);
    let th1_rx = th_opp * 24.0 - th_spread_adj;
    let th1_ry = -s * (th_opp * 58.0 + th_curl.max(0.0) * 14.0);
    let th1_rz = -s * (th_opp * 16.0 + th_curl * 24.0);
    let th2_rz = -s * (th_curl * 42.0 + th_opp * 10.0);
    let th2_ry = -s * (th_curl.max(0.0) * 14.0);
    let th3_rz = -s * (th_curl * 56.0);

    // 2. 四指（食/中/无名/小指）：MCP 含张开与主弯曲，PIP/DIP 为纯单轴屈伸
    let base_spread_weights = [-0.78f32, -0.15, 0.48, 1.05];
    let finger_names_l: [[&'static str; 3]; 4] = [
        ["index1L", "index2L", "index3L"],
        ["middle1L", "middle2L", "middle3L"],
        ["ring1L", "ring2L", "ring3L"],
        ["pinky1L", "pinky2L", "pinky3L"],
    ];
    let finger_names_r: [[&'static str; 3]; 4] = [
        ["index1R", "index2R", "index3R"],
        ["middle1R", "middle2R", "middle3R"],
        ["ring1R", "ring2R", "ring3R"],
        ["pinky1R", "pinky2R", "pinky3R"],
    ];
    let thumb_names = if is_left {
        ["thumb1L", "thumb2L", "thumb3L"]
    } else {
        ["thumb1R", "thumb2R", "thumb3R"]
    };
    out.insert(thumb_names[0], [th1_rx, th1_ry, th1_rz]);
    out.insert(thumb_names[1], [0.0, th2_ry, th2_rz]);
    out.insert(thumb_names[2], [0.0, 0.0, th3_rz]);

    let fnames = if is_left {
        &finger_names_l
    } else {
        &finger_names_r
    };
    let idx_curl = h.finger_curls[1];
    let mid_curl = h.finger_curls[2];
    let ring_curl = h.finger_curls[3];
    // 剪刀手 V 字自动分叉：食指与中指伸直而无名指弯曲时，中指自动向小指侧展开构成清晰 V 字
    let v_sign_bonus = if idx_curl < 0.2 && mid_curl < 0.2 && ring_curl > 0.55 {
        h.spread.max(0.0) * 12.0
    } else {
        0.0
    };

    for fi in 0..4 {
        let c = h.finger_curls[fi + 1];
        // 弯曲越深，MCP 自然向掌心收拢（减少指缝穿插）
        let spread_damp = 1.0 - c.clamp(0.0, 1.0) * 0.72;
        let mut mcp_rx = base_spread_weights[fi] * h.spread * 16.0 * spread_damp;
        if fi == 1 {
            mcp_rx += v_sign_bonus;
        }
        // 负弯曲仅作用于 MCP 轻微反翘，PIP/DIP 绝不反折
        let mcp_rz = -s * (c * 84.0);
        let pip_rz = -s * (c.max(0.0) * 98.0);
        let dip_rz = -s * (c.max(0.0) * 66.0);
        out.insert(fnames[fi][0], [mcp_rx, 0.0, mcp_rz]);
        out.insert(fnames[fi][1], [0.0, 0.0, pip_rz]);
        out.insert(fnames[fi][2], [0.0, 0.0, dip_rz]);
    }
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
    chest_node_index: Option<usize>,
    chest_rest_world_quat: Quat,
    upper_arm_l_node_index: Option<usize>,
    upper_arm_r_node_index: Option<usize>,
    lower_arm_l_node_index: Option<usize>,
    lower_arm_r_node_index: Option<usize>,
    use_grid_6x7: bool,
    /// 模型提供的通用体型 Morph 列表（含 meta.json 声明与 GLB 自动发现的自定义 body_* / morph_body_* 形态键）
    discovered_body_morphs: Vec<AnimeBodyMorphSpec>,
    /// 预提取的脚底极值蒙皮采样点（用于微秒级精确计算任意脚踝旋转下的最低脚底世界高度 `lowest_foot_world_y`）
    foot_sole_samples: Vec<FootSoleSample>,
    pub meta: AnimeModelMeta,
    face_sdf: Vec<f32>,
    face_sdf_size: u32,
}

impl AnimePoseAsset {
    pub fn from_glb_bytes(glb: &[u8], meta_json: Option<&[u8]>) -> Result<Self, AnimePoseError> {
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
            let chunk_len =
                u32::from_le_bytes(glb[offset..offset + 4].try_into().unwrap()) as usize;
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

        let mut meta = meta_json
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
                neutral_rotation: r,
                neutral_parent_world_quat: Quat::IDENTITY,
                neutral_parent_world_quat_inv: Quat::IDENTITY,
                neutral_world_quat: Quat::IDENTITY,
                neutral_world_pos: Vec3::ZERO,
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
        fn dfs_node(
            idx: usize,
            nodes: &[SkeletonNode],
            visited: &mut [bool],
            order: &mut Vec<usize>,
        ) {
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

        // 计算解剖学中立站姿（I-Pose：将 A-Pose 双臂归零至垂直下垂，子节点 lowerArm/hand 随大臂同步进入中立系）
        // 这样后续所有子骨骼（尤其是 lowerArm 肘关节）均在真正垂直下垂的中立解剖坐标系下施加局部铰链旋转，
        // 彻底消除 57.92° A-Pose 导致的“曲肘变拧麻花”问题。
        let rest_arm_rad = meta.rest_arm_abduction_deg.to_radians();
        let mut neutral_world_quats = vec![Quat::IDENTITY; nodes.len()];
        let mut neutral_world_mats = vec![Mat4::IDENTITY; nodes.len()];
        for &ni in &node_order {
            let parent_q = nodes[ni]
                .parent
                .map(|p| neutral_world_quats[p])
                .unwrap_or(Quat::IDENTITY);
            let parent_q_inv = parent_q.conjugate();
            let mut neutral_local = nodes[ni].rest_rotation;
            if rest_arm_rad.abs() > 1e-4 {
                if nodes[ni].name == "upperArmL" {
                    let bring_down = Quat::from_rotation_z(-rest_arm_rad);
                    let dl = parent_q_inv * bring_down * parent_q;
                    neutral_local = (dl * nodes[ni].rest_rotation).normalize();
                } else if nodes[ni].name == "upperArmR" {
                    let bring_down = Quat::from_rotation_z(rest_arm_rad);
                    let dl = parent_q_inv * bring_down * parent_q;
                    neutral_local = (dl * nodes[ni].rest_rotation).normalize();
                }
            }
            let nwq = (parent_q * neutral_local).normalize();
            let local_mat = Mat4::from_scale_rotation_translation(
                nodes[ni].rest_scale,
                neutral_local,
                nodes[ni].rest_translation,
            );
            let nwm = match nodes[ni].parent {
                Some(p) => neutral_world_mats[p] * local_mat,
                None => local_mat,
            };
            nodes[ni].neutral_rotation = neutral_local;
            nodes[ni].neutral_parent_world_quat = parent_q;
            nodes[ni].neutral_parent_world_quat_inv = parent_q_inv;
            nodes[ni].neutral_world_quat = nwq;
            nodes[ni].neutral_world_pos = nwm.w_axis.truncate();
            neutral_world_quats[ni] = nwq;
            neutral_world_mats[ni] = nwm;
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
                inverse_bind_matrices =
                    read_mat4_accessor(bin, buffer_views, accessors, ibm_idx as usize)?;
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
        let chest_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("chest"));
        let chest_rest_world_quat = chest_node_index
            .map(|ci| neutral_world_quats[ci])
            .unwrap_or(Quat::IDENTITY);
        let upper_arm_l_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("upperArmL"));
        let upper_arm_r_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("upperArmR"));
        let lower_arm_l_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("lowerArmL"));
        let lower_arm_r_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("lowerArmR"));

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
                    .ok_or_else(|| {
                        AnimePoseError::InvalidAccessor("missing primitive attributes".into())
                    })?;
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

                let mat_idx = pr
                    .get("material")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize);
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
                            || name.starts_with("vd_mouth_shift_")
                            || is_body_morph(name))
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
                    body_surface: BodySurface::default(),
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

        lower_body::add_morphs(
            &mut primitives,
            &nodes,
            &skin_joints,
            &mut meta.body_morph_specs,
        );
        // 仅修正插件自带骨架的踝部过渡，保留其他 GLB 的原始绑定和体型键。
        if doc["skins"][0]["name"].as_str() == Some("AnimeRig") {
            lower_body::smooth_ankle_weights(&mut primitives, &nodes, &skin_joints);
        }
        for prim in primitives.iter_mut().filter(|p| !p.is_head) {
            prim.body_surface = BodySurface::new(&prim.positions, &prim.indices, &prim.morphs);
            // 扩展键完全落在 large 覆盖区内，沿用原有法线平滑权重，旧档位的打光保持不变。
            add_extended_bust(prim);
        }

        // 汇总通用体型 Morph 规格：先采纳 meta.json 中声明的非专用扩展项，再自动发现 GLB 里未声明的自定义 body_* / morph_body_* 键
        let mut all_loaded_morphs: Vec<String> = Vec::new();
        for prim in &primitives {
            for k in prim.morphs.keys() {
                if !all_loaded_morphs.contains(k) {
                    all_loaded_morphs.push(k.clone());
                }
            }
        }
        all_loaded_morphs.sort();

        let mut discovered_body_morphs: Vec<AnimeBodyMorphSpec> = Vec::new();
        let mut claimed_morph_keys: Vec<String> = Vec::new();
        for spec in &meta.body_morph_specs {
            if let Some(ref nk) = spec.negative_morph {
                claimed_morph_keys.push(nk.clone());
            }
            if let Some(ref pk) = spec.positive_morph {
                claimed_morph_keys.push(pk.clone());
            }
            if spec.category != "bust" {
                discovered_body_morphs.push(spec.clone());
            }
        }
        for key in &all_loaded_morphs {
            let is_body_key = is_body_morph(key);
            let is_builtin_bust = key.starts_with("body_bust_");
            if is_body_key && !is_builtin_bust && !claimed_morph_keys.contains(key) {
                let pretty = key
                    .trim_start_matches("morph_body_")
                    .trim_start_matches("body_")
                    .replace('_', " ");
                discovered_body_morphs.push(AnimeBodyMorphSpec {
                    id: key.clone(),
                    label_zh: pretty.clone(),
                    label_en: pretty,
                    category: "custom".to_string(),
                    min: 0.0,
                    max: 1.0,
                    default_value: 0.0,
                    negative_morph: None,
                    positive_morph: Some(key.clone()),
                });
            }
        }

        let face_sdf_size = 256u32;
        let face_sdf = build_procedural_face_sdf(face_sdf_size);

        // 预提取左右脚底极值蒙皮采样点（按 8×16 XZ 网格每格保留最低 Y 顶点，覆盖脚跟、足弓、前掌与脚尖边缘）
        let foot_sole_samples = extract_foot_sole_samples(&primitives, &skin_joints, &nodes);

        Ok(Self {
            primitives,
            textures: images,
            nodes,
            node_order,
            skin_joints,
            inverse_bind_matrices,
            head_node_index,
            hips_node_index,
            chest_node_index,
            chest_rest_world_quat,
            upper_arm_l_node_index,
            upper_arm_r_node_index,
            lower_arm_l_node_index,
            lower_arm_r_node_index,
            use_grid_6x7,
            discovered_body_morphs,
            foot_sole_samples,
            meta,
            face_sdf,
            face_sdf_size,
        })
    }

    /// 返回模型可用于 UI 自动渲染的通用扩展体型 Morph 列表（不含专用胸围三滑块）
    pub fn extra_body_morph_specs(&self) -> &[AnimeBodyMorphSpec] {
        &self.discovered_body_morphs
    }

    pub fn morph_count(&self) -> usize {
        self.primitives.first().map(|p| p.morphs.len()).unwrap_or(0)
    }

    pub fn vertex_count(&self) -> usize {
        self.primitives.iter().map(|p| p.positions.len()).sum()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn node_name(&self, node_idx: usize) -> Option<&str> {
        self.nodes.get(node_idx).map(|n| n.name.as_str())
    }

    /// 按骨骼名称查找节点索引（优先精确匹配，其次大小写不敏感匹配）
    pub fn find_node_index(&self, name: &str) -> Option<usize> {
        let trimmed = name.trim();
        self.nodes
            .iter()
            .position(|n| n.name == trimmed)
            .or_else(|| {
                self.nodes
                    .iter()
                    .position(|n| n.name.eq_ignore_ascii_case(trimmed))
            })
    }

    #[inline]
    pub fn node_parent_index(&self, node_idx: usize) -> Option<usize> {
        self.nodes.get(node_idx).and_then(|n| n.parent)
    }

    #[inline]
    pub fn node_neutral_world_pos(&self, node_idx: usize) -> Vec3 {
        self.nodes
            .get(node_idx)
            .map(|n| n.neutral_world_pos)
            .unwrap_or(Vec3::ZERO)
    }

    #[inline]
    pub fn node_neutral_world_quat(&self, node_idx: usize) -> Quat {
        self.nodes
            .get(node_idx)
            .map(|n| n.neutral_world_quat)
            .unwrap_or(Quat::IDENTITY)
    }

    #[inline]
    pub fn node_neutral_info(&self, node_idx: usize) -> Option<AnimeNodeNeutralInfo> {
        let n = self.nodes.get(node_idx)?;
        Some(AnimeNodeNeutralInfo {
            node_index: node_idx,
            parent_index: n.parent,
            rest_translation: n.rest_translation,
            rest_rotation: n.rest_rotation,
            rest_scale: n.rest_scale,
            neutral_local_rotation: n.neutral_rotation,
            neutral_parent_world_quat: n.neutral_parent_world_quat,
            neutral_world_quat: n.neutral_world_quat,
            neutral_world_pos: n.neutral_world_pos,
        })
    }

    fn evaluate_fk_from_rot_map(
        &self,
        hips_offset: [f32; 3],
        pose_rot_map: &HashMap<&str, [f32; 3]>,
    ) -> Vec<Mat4> {
        let mut world_mats = vec![Mat4::IDENTITY; self.nodes.len()];
        for &ni in &self.node_order {
            let node = &self.nodes[ni];
            let mut trans = node.rest_translation;
            let mut rot = node.neutral_rotation;

            if let Some(degs) = pose_rot_map.get(node.name.as_str()).copied() {
                let delta_neutral = anatomical_joint_quat(&node.name, degs);
                let delta_local = node.neutral_parent_world_quat_inv
                    * delta_neutral
                    * node.neutral_parent_world_quat;
                rot = (delta_local * node.neutral_rotation).normalize();
            }

            if self.hips_node_index == Some(ni) {
                let ho = Vec3::from_array(hips_offset);
                trans += node.neutral_parent_world_quat_inv * ho;
            }

            let local_mat = Mat4::from_scale_rotation_translation(node.rest_scale, rot, trans);
            world_mats[ni] = match node.parent {
                Some(p) => world_mats[p] * local_mat,
                None => local_mat,
            };
        }
        world_mats
    }

    /// 精确复用渲染器的中立解剖系正向运动学（FK）求解全部节点的世界空间变换矩阵
    pub fn evaluate_world_matrices(&self, pose: &AnimeCustomPose) -> Vec<Mat4> {
        let mut pose_rot_map: HashMap<&str, [f32; 3]> = HashMap::with_capacity(50);
        for (idx, &bname) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
            pose_rot_map.insert(bname, pose.bone_eulers[idx]);
        }
        populate_hand_finger_rotations(true, pose.left_hand, &mut pose_rot_map);
        populate_hand_finger_rotations(false, pose.right_hand, &mut pose_rot_map);
        self.evaluate_fk_from_rot_map(pose.hips_offset, &pose_rot_map)
    }

    /// 查询指定骨骼在 `world_mats` 下的世界空间关节原点坐标
    #[inline]
    pub fn bone_world_position(&self, world_mats: &[Mat4], bone_name: &str) -> Option<Vec3> {
        let ni = self.find_node_index(bone_name)?;
        world_mats.get(ni).map(|m| m.w_axis.truncate())
    }

    /// 查询指定骨骼在 `world_mats` 下的世界空间旋转四元数
    #[inline]
    pub fn bone_world_rotation(&self, world_mats: &[Mat4], bone_name: &str) -> Option<Quat> {
        let ni = self.find_node_index(bone_name)?;
        world_mats.get(ni).map(|m| Quat::from_mat4(m).normalize())
    }

    /// 计算当前姿态下双脚最低脚底世界空间 Y 坐标（用于一键精准贴地 `y = 0.0`）
    pub fn lowest_foot_world_y(&self, world_mats: &[Mat4]) -> f32 {
        if world_mats.len() < self.nodes.len() {
            return 0.0;
        }
        if !self.foot_sole_samples.is_empty() && !self.skin_joints.is_empty() {
            let mut skin_mats = Vec::with_capacity(self.skin_joints.len());
            let mut use_dqs = true;
            for (ji, &node_idx) in self.skin_joints.iter().enumerate() {
                let sm = world_mats[node_idx] * self.inverse_bind_matrices[ji];
                if use_dqs && !is_rigid_mat4(&sm) {
                    use_dqs = false;
                }
                skin_mats.push(sm);
            }
            let skin_dqs: Vec<DualQuat> = if use_dqs {
                skin_mats
                    .iter()
                    .copied()
                    .map(DualQuat::from_rigid_mat4)
                    .collect()
            } else {
                Vec::new()
            };
            let mut min_y = f32::INFINITY;
            for sample in &self.foot_sole_samples {
                let wy = if use_dqs {
                    let dq = blend_dual_quats(&skin_dqs, sample.joints, sample.weights);
                    dq.transform_point_and_normal(sample.rest_pos, Vec3::Y).0.y
                } else {
                    let j = sample.joints;
                    let bw = sample.weights;
                    let sm = skin_mats[j[0] as usize] * bw[0]
                        + skin_mats[j[1] as usize] * bw[1]
                        + skin_mats[j[2] as usize] * bw[2]
                        + skin_mats[j[3] as usize] * bw[3];
                    sm.transform_point3(sample.rest_pos).y
                };
                if wy.is_finite() && wy < min_y {
                    min_y = wy;
                }
            }
            if min_y.is_finite() {
                return min_y;
            }
        }

        // 无蒙皮脚底采样时的几何回退：由 footL / footR 中立脚踝高度推算脚跟与脚尖底面极值
        let mut min_y = f32::INFINITY;
        for fname in ["footL", "footR"] {
            if let Some(fi) = self.find_node_index(fname) {
                let wm = world_mats[fi];
                let ankle_pos = wm.w_axis.truncate();
                let ankle_h = self.nodes[fi].neutral_world_pos.y.clamp(0.0, 0.12);
                let w_delta = Quat::from_mat4(&wm).normalize()
                    * self.nodes[fi].neutral_world_quat.conjugate();
                let sole_offsets = [
                    Vec3::new(0.0, -ankle_h, -0.045),
                    Vec3::new(0.0, -ankle_h, 0.0),
                    Vec3::new(0.0, -ankle_h, 0.105),
                    Vec3::new(0.0, -ankle_h, 0.145),
                ];
                for off in sole_offsets {
                    let p = ankle_pos + w_delta.mul_vec3(off);
                    if p.y < min_y {
                        min_y = p.y;
                    }
                }
            }
        }
        if min_y.is_finite() { min_y } else { 0.0 }
    }

    /// 计算与渲染器严格一致的 `(cam_pos, view, proj)` 相机矩阵组
    pub fn camera_matrices(params: &AnimePoseRenderParams, aspect: f32) -> (Vec3, Mat4, Mat4) {
        let target = params.camera_target();
        let dist = (params.base_distance / params.zoom.clamp(0.35, 4.5)).clamp(0.28, 6.5);
        let (cam_dir, _, cam_up) = AnimePoseRenderParams::camera_basis_rolled(
            params.yaw_deg,
            params.pitch_deg,
            params.roll_deg,
        );
        let cam_pos = target + cam_dir * dist;

        let up = if params.roll_deg.is_finite() && params.roll_deg.to_radians().abs() > 1e-6 {
            cam_up
        } else {
            Vec3::Y
        };
        let view = Mat4::look_at_rh(cam_pos, target, up);
        let safe_aspect = if aspect.is_finite() && aspect > 1e-4 {
            aspect
        } else {
            1.0
        };
        let fov_rad = params.fov_deg.clamp(16.0, 85.0).to_radians();
        let proj = Mat4::perspective_rh(fov_rad, safe_aspect, 0.05, 30.0);
        (cam_pos, view, proj)
    }

    /// 将世界空间点投影到视口像素坐标 `((sx, sy), cam_depth)`（`cam_depth = -view_pos.z > 0`）
    pub fn project_world_point(
        world_pt: Vec3,
        view: &Mat4,
        proj: &Mat4,
        width: f32,
        height: f32,
    ) -> Option<(Vec2, f32)> {
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let view_pos = view.transform_point3(world_pt);
        let cam_depth = -view_pos.z;
        if cam_depth <= 0.02 {
            return None;
        }
        let clip = *proj * Vec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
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
        Some((Vec2::new(sx, sy), cam_depth))
    }

    /// 将当前全身骨骼姿态与体型/重力形变同步烘焙到画布 3D 图层 `BodyFigure` 的 `Scene3dAsset` 克隆副本中。
    ///
    /// - 严格保留 `base_scene.normalize_center` 与 `base_scene.normalize_scale`，防止 3D 图层整体位移或缩放跳变；
    /// - 应用 `evaluate_world_matrices(pose)` + `body_shape` 重力/体型 Morph + 4 骨骼对偶四元数蒙皮（DQS）及 `BodySurface` 法线平滑；
    /// - 同步刷新 `bone_transforms`（含 `head`、`neck`、`necksocket` 等所有挂点）与 `head_info`（中心与局部三轴），
    ///   使 3D 图层中挂接在全身人偶上的独立 3D 二次元人头与配饰自动跟随摆好姿势的脖颈与头部移动旋转。
    pub fn pose_scene3d_body_asset(
        &self,
        base_scene: &crate::scene3d::Scene3dAsset,
        pose: &AnimeCustomPose,
        body_shape: &AnimeBodyShapeParams,
    ) -> crate::scene3d::Scene3dAsset {
        let mut cloned = base_scene.clone();
        let center = base_scene.normalize_center;
        let scale = base_scene.normalize_scale;

        let world_mats = self.evaluate_world_matrices(pose);

        let mut skin_mats = Vec::with_capacity(self.skin_joints.len());
        let mut use_dqs = !self.skin_joints.is_empty();
        for (ji, &node_idx) in self.skin_joints.iter().enumerate() {
            let sm = world_mats[node_idx] * self.inverse_bind_matrices[ji];
            if use_dqs && !is_rigid_mat4(&sm) {
                use_dqs = false;
            }
            skin_mats.push(sm);
        }
        let skin_dqs: Vec<DualQuat> = if use_dqs {
            skin_mats
                .iter()
                .copied()
                .map(DualQuat::from_rigid_mat4)
                .collect()
        } else {
            Vec::new()
        };

        let chest_world_quat = self
            .chest_node_index
            .map(|ci| {
                let cur_q = Quat::from_mat4(&world_mats[ci]).normalize();
                (cur_q * self.chest_rest_world_quat.conjugate()).normalize()
            })
            .unwrap_or(Quat::IDENTITY);
        let arm_lift = compute_upper_arm_lift_factor(self, &world_mats, chest_world_quat);
        let mut morph_weights: HashMap<String, f32> = HashMap::new();
        populate_body_shape_morph_weights(
            body_shape,
            self.extra_body_morph_specs(),
            chest_world_quat,
            arm_lift,
            &mut morph_weights,
        );

        let prims_compatible = self.primitives.len() == cloned.primitives.len()
            && self
                .primitives
                .iter()
                .zip(cloned.primitives.iter())
                .all(|(a, b)| a.positions.len() == b.positions.len());

        if prims_compatible {
            let mut bbox_min = Vec3::splat(f32::INFINITY);
            let mut bbox_max = Vec3::splat(f32::NEG_INFINITY);

            for (src_prim, dst_prim) in self.primitives.iter().zip(cloned.primitives.iter_mut()) {
                let active_morphs: Vec<(&MorphTargetData, f32)> = morph_weights
                    .iter()
                    .filter_map(|(name, &wt)| {
                        if wt.abs() > 1e-4 {
                            src_prim.morphs.get(name).map(|m| (m, wt))
                        } else {
                            None
                        }
                    })
                    .collect();

                let vcount = src_prim.positions.len();
                let mut world_positions = Vec::with_capacity(vcount);
                let mut world_normals = Vec::with_capacity(vcount);
                let mut outline_normals = Vec::with_capacity(vcount);
                let mut vert_rot_quats: Vec<Option<Quat>> = Vec::with_capacity(vcount);
                let mut vert_rot_mats: Vec<Mat3> =
                    Vec::with_capacity(if use_dqs { 0 } else { vcount });

                for i in 0..vcount {
                    let mut p = src_prim.positions[i];
                    let mut n = src_prim.normals[i];
                    let mut n_morph_delta = Vec3::ZERO;
                    for &(md, wt) in &active_morphs {
                        p += md.positions[i] * wt;
                        let dn = md.normals[i] * wt;
                        n += dn;
                        n_morph_delta += dn;
                    }
                    n = n.normalize_or_zero();

                    let j = src_prim.joints[i];
                    let bw = src_prim.weights[i];
                    let (wp, wn, rq_opt, rm3) = if use_dqs {
                        let dq = blend_dual_quats(&skin_dqs, j, bw);
                        let (wp, wn) = dq.transform_point_and_normal(p, n);
                        (wp, wn, Some(dq.real), Mat3::IDENTITY)
                    } else if !skin_mats.is_empty() {
                        let skin_m = skin_mats[j[0] as usize] * bw[0]
                            + skin_mats[j[1] as usize] * bw[1]
                            + skin_mats[j[2] as usize] * bw[2]
                            + skin_mats[j[3] as usize] * bw[3];
                        let sm3 = Mat3::from_mat4(skin_m);
                        (
                            skin_m.transform_point3(p),
                            (sm3 * n).normalize_or_zero(),
                            None,
                            sm3,
                        )
                    } else {
                        (p, n, Some(Quat::IDENTITY), Mat3::IDENTITY)
                    };

                    let base_sn = if !src_prim.is_head && n_morph_delta.length_squared() > 1e-8 {
                        (src_prim.smooth_normals[i] + n_morph_delta).normalize_or_zero()
                    } else {
                        src_prim.smooth_normals[i]
                    };
                    let wsn = if let Some(rq) = rq_opt {
                        rq.mul_vec3(base_sn).normalize_or_zero()
                    } else {
                        (rm3 * base_sn).normalize_or_zero()
                    };

                    bbox_min = bbox_min.min(wp);
                    bbox_max = bbox_max.max(wp);
                    world_positions.push(wp);
                    world_normals.push(wn);
                    outline_normals.push(wsn);
                    vert_rot_quats.push(rq_opt);
                    if !use_dqs {
                        vert_rot_mats.push(rm3);
                    }
                }

                src_prim.body_surface.update_positions_and_normals(
                    &world_positions,
                    &mut world_normals,
                    &mut outline_normals,
                );

                for i in 0..vcount {
                    dst_prim.positions[i] = (world_positions[i] - center) * scale;
                    dst_prim.normals[i] = world_normals[i];
                    dst_prim.smooth_normals[i] = outline_normals[i];
                }

                // 若该 Primitive 含有视角形变 Morph（如头部 6×7 `vd_g_*`），同步将增量旋转到当前骨骼姿态朝向
                if !dst_prim.morphs.is_empty() {
                    for (mname, dst_md) in dst_prim.morphs.iter_mut() {
                        let Some(src_md) = src_prim.morphs.get(mname) else {
                            continue;
                        };
                        let n_pos = dst_md
                            .positions
                            .len()
                            .min(src_md.positions.len())
                            .min(vcount);
                        let n_nrm = dst_md.normals.len().min(src_md.normals.len()).min(vcount);
                        for i in 0..n_pos {
                            let dp = src_md.positions[i];
                            if dp.length_squared() <= 1e-12 {
                                dst_md.positions[i] = Vec3::ZERO;
                            } else if let Some(rq) = vert_rot_quats[i] {
                                dst_md.positions[i] = rq.mul_vec3(dp) * scale;
                            } else {
                                dst_md.positions[i] = (vert_rot_mats[i] * dp) * scale;
                            }
                        }
                        for i in 0..n_nrm {
                            let dn = src_md.normals[i];
                            if dn.length_squared() <= 1e-12 {
                                dst_md.normals[i] = Vec3::ZERO;
                            } else if let Some(rq) = vert_rot_quats[i] {
                                dst_md.normals[i] = rq.mul_vec3(dn);
                            } else {
                                dst_md.normals[i] = vert_rot_mats[i] * dn;
                            }
                        }
                    }
                }
            }

            if bbox_min.is_finite() && bbox_max.is_finite() {
                cloned.raw_bounds_min = bbox_min;
                cloned.raw_bounds_max = bbox_max;
            }
        }

        // 同步更新全部骨骼在 base_scene 归一化空间中的位姿矩阵
        for (ni, node) in self.nodes.iter().enumerate() {
            if !node.name.is_empty() {
                cloned.set_posed_bone_transform(&node.name, world_mats[ni]);
            }
        }
        if !cloned.bone_transforms.contains_key("necksocket") {
            if let Some(hi) = self
                .head_node_index
                .or_else(|| self.find_node_index("neck"))
            {
                cloned.set_posed_bone_transform("necksocket", world_mats[hi]);
            }
        }

        // 同步更新 head_info 的中心与局部旋转三轴（供 Crown / Nose / Ear / Head 挂点跟随旋转）
        if let Some(hi) = self.head_node_index {
            let head_world_mat = world_mats[hi];
            let head_local_off = Vec3::from_array(self.meta.head_local_offset_gltf);
            let head_world_center = head_world_mat.transform_point3(head_local_off);
            let head_world_rot = Mat3::from_mat4(head_world_mat);
            let right = head_world_rot.col(0).normalize_or_zero();
            let up = head_world_rot.col(1).normalize_or_zero();
            let forward = head_world_rot.col(2).normalize_or_zero();
            cloned.head_info.has_head = true;
            cloned.head_info.center = (head_world_center - center) * scale;
            cloned.head_info.radius = (self.meta.head_radius * scale).max(0.05);
            cloned.head_info.right = if right.length_squared() > 0.1 {
                right
            } else {
                Vec3::X
            };
            cloned.head_info.up = if up.length_squared() > 0.1 {
                up
            } else {
                Vec3::Y
            };
            cloned.head_info.forward = if forward.length_squared() > 0.1 {
                forward
            } else {
                Vec3::Z
            };
        }

        cloned
    }

    #[inline]
    fn sample_face_sdf(&self, u: f32, v: f32) -> f32 {
        let s = self.face_sdf_size as f32;
        let x = (u.clamp(0.0, 1.0) * (s - 1.0)) as u32;
        let y = (v.clamp(0.0, 1.0) * (s - 1.0)) as u32;
        self.face_sdf[(y * self.face_sdf_size + x) as usize]
    }
}

fn extract_foot_sole_samples(
    primitives: &[AnimePrimitive],
    skin_joints: &[usize],
    nodes: &[SkeletonNode],
) -> Vec<FootSoleSample> {
    let mut foot_l_skin: Option<u16> = None;
    let mut foot_r_skin: Option<u16> = None;
    for (si, &ni) in skin_joints.iter().enumerate() {
        if let Some(node) = nodes.get(ni) {
            if node.name.eq_ignore_ascii_case("footL") {
                foot_l_skin = Some(si as u16);
            } else if node.name.eq_ignore_ascii_case("footR") {
                foot_r_skin = Some(si as u16);
            }
        }
    }
    if foot_l_skin.is_none() && foot_r_skin.is_none() {
        return Vec::new();
    }

    // 按左右脚各划分 6×12 XZ 网格，每个格子保留静止 Y 最低的脚部顶点
    let mut bins: HashMap<(u8, i32, i32), FootSoleSample> = HashMap::new();
    for prim in primitives {
        if prim.is_head {
            continue;
        }
        for i in 0..prim.positions.len() {
            let js = prim.joints[i];
            let ws = prim.weights[i];
            let mut side = 0u8;
            let mut w_foot = 0.0f32;
            for k in 0..4 {
                if Some(js[k]) == foot_l_skin && ws[k] > w_foot {
                    w_foot = ws[k];
                    side = 1;
                } else if Some(js[k]) == foot_r_skin && ws[k] > w_foot {
                    w_foot = ws[k];
                    side = 2;
                }
            }
            if side == 0 || w_foot < 0.20 {
                continue;
            }
            let p = prim.positions[i];
            let bx = (p.x * 80.0).floor() as i32;
            let bz = (p.z * 60.0).floor() as i32;
            let key = (side, bx, bz);
            let replace = match bins.get(&key) {
                Some(prev) => p.y < prev.rest_pos.y,
                None => true,
            };
            if replace {
                bins.insert(
                    key,
                    FootSoleSample {
                        rest_pos: p,
                        joints: js,
                        weights: ws,
                    },
                );
            }
        }
    }
    let mut samples: Vec<FootSoleSample> = bins.into_values().collect();
    samples.sort_by(|a, b| a.rest_pos.y.total_cmp(&b.rest_pos.y));
    if samples.len() > 160 {
        samples.truncate(160);
    }
    samples
}

fn default_notan_threshold() -> f32 {
    crate::stylized_shading::DEFAULT_NOTAN_THRESHOLD
}

fn default_line_width() -> f32 {
    crate::stylized_shading::DEFAULT_LINE_WIDTH
}

fn default_line_threshold_deg() -> f32 {
    crate::stylized_shading::DEFAULT_LINE_THRESHOLD_DEG
}

fn default_line_shade() -> bool {
    false
}

fn default_toon_steps() -> u8 {
    crate::stylized_shading::DEFAULT_LINE_TOON_STEPS
}
/// 渲染参数包（供实时悬浮卡、工作台预览与高清画布烘焙共用）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimePoseRenderParams {
    pub pose_id: String,
    #[serde(default)]
    pub custom_pose: Option<AnimeCustomPose>,
    pub left_hand: AnimeHandPose,
    pub right_hand: AnimeHandPose,
    pub body_shape: AnimeBodyShapeParams,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    #[serde(default)]
    pub roll_deg: f32,
    pub zoom: f32,
    pub base_distance: f32,
    #[serde(default)]
    pub target_x: f32,
    pub target_y: f32,
    #[serde(default)]
    pub target_z: f32,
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
    /// 二分（Notan）亮暗切换阈值（0.0..=0.95）
    #[serde(default = "default_notan_threshold")]
    pub notan_threshold: f32,
    /// 线稿（LineArt）墨线宽度（输出像素）
    #[serde(default = "default_line_width")]
    pub line_width: f32,
    /// 线稿（LineArt）法线折痕角度阈值（度）
    #[serde(default = "default_line_threshold_deg")]
    pub line_threshold_deg: f32,
    /// 线稿（LineArt）是否叠加 2/3 阶明暗着色
    #[serde(default = "default_line_shade")]
    pub line_shade: bool,
    /// 线稿（LineArt）明暗色阶数（2 或 3）
    #[serde(default = "default_toon_steps")]
    pub toon_steps: u8,
}

impl AnimePoseRenderParams {
    /// 视口相机注视目标点（世界空间，支持上下左右平移后的 3D 目标点）
    #[inline]
    pub fn camera_target(&self) -> Vec3 {
        let x = if self.target_x.is_finite() {
            self.target_x
        } else {
            0.0
        };
        let y = if self.target_y.is_finite() {
            self.target_y
        } else {
            0.86
        };
        let z = if self.target_z.is_finite() {
            self.target_z
        } else {
            0.0
        };
        Vec3::new(x, y, z)
    }

    /// 计算与 `camera_matrices` 严格一致的相机正交基 `(cam_dir, cam_right, cam_up)`：
    /// - `cam_dir`：由目标点指向相机的单位向量（视图空间 `+Z`）
    /// - `cam_right`：屏幕向右方向的单位向量（视图空间 `+X`）
    /// - `cam_up`：屏幕向上方向的单位向量（视图空间 `+Y`）
    #[inline]
    pub fn camera_basis(yaw_deg: f32, pitch_deg: f32) -> (Vec3, Vec3, Vec3) {
        let yaw_r = yaw_deg.to_radians();
        let pitch_r = pitch_deg.clamp(-78.0, 78.0).to_radians();
        let cp = pitch_r.cos();
        let cam_dir = Vec3::new(cp * yaw_r.sin(), -pitch_r.sin(), cp * yaw_r.cos()).normalize();
        let cam_right = Vec3::Y.cross(cam_dir).normalize_or_zero();
        let cam_up = cam_dir.cross(cam_right).normalize_or_zero();
        (cam_dir, cam_right, cam_up)
    }

    /// 计算含画面滚转角 `roll_deg` 的相机正交基 `(cam_dir, cam_right, cam_up)`：
    /// - `roll_deg > 0` 表示画面在屏幕上顺时针旋转（与 2D 画布旋转及双指顺时针旋转手势一致）
    #[inline]
    pub fn camera_basis_rolled(yaw_deg: f32, pitch_deg: f32, roll_deg: f32) -> (Vec3, Vec3, Vec3) {
        let (cam_dir, right0, up0) = Self::camera_basis(yaw_deg, pitch_deg);
        let r = if roll_deg.is_finite() {
            roll_deg.to_radians()
        } else {
            0.0
        };
        if r.abs() <= 1e-6 {
            return (cam_dir, right0, up0);
        }
        let (sr, cr) = r.sin_cos();
        let cam_right = (right0 * cr + up0 * sr).normalize_or_zero();
        let cam_up = (up0 * cr - right0 * sr).normalize_or_zero();
        (cam_dir, cam_right, cam_up)
    }

    /// 将归一化屏幕拖拽增量 `(dx_norm, dy_norm)`（`+x` 向右、`+y` 向下，相对于视口绘制宽高 `0..1`）
    /// 换算为注视目标点在世界空间的 1:1 跟手平移量。
    #[allow(clippy::too_many_arguments)]
    pub fn pan_target_delta(
        yaw_deg: f32,
        pitch_deg: f32,
        roll_deg: f32,
        zoom: f32,
        base_distance: f32,
        fov_deg: f32,
        aspect: f32,
        dx_norm: f32,
        dy_norm: f32,
    ) -> Vec3 {
        if !dx_norm.is_finite() || !dy_norm.is_finite() {
            return Vec3::ZERO;
        }
        let dist = (base_distance / zoom.clamp(0.35, 4.5)).clamp(0.28, 6.5);
        let fov_rad = fov_deg.clamp(16.0, 85.0).to_radians();
        let safe_aspect = if aspect.is_finite() && aspect > 1e-4 {
            aspect
        } else {
            1.0
        };
        let visible_h = 2.0 * dist * (fov_rad * 0.5).tan();
        let visible_w = visible_h * safe_aspect;
        let (_, cam_right, cam_up) = Self::camera_basis_rolled(yaw_deg, pitch_deg, roll_deg);
        // 拖拽向右 (+dx) -> 画面中的人偶向右移动 -> 相机及注视点沿 -cam_right 平移
        // 拖拽向下 (+dy) -> 画面中的人偶向下移动 -> 相机及注视点沿 +cam_up 平移
        -cam_right * (dx_norm * visible_w) + cam_up * (dy_norm * visible_h)
    }

    /// 提取共享二分/线稿风格化参数包
    pub fn stylized_params(&self) -> crate::stylized_shading::StylizedShadingParams {
        crate::stylized_shading::StylizedShadingParams {
            notan_threshold: self.notan_threshold,
            line_width: self.line_width,
            line_threshold_deg: self.line_threshold_deg,
            line_shade: self.line_shade,
            toon_steps: self.toon_steps,
        }
    }
}

impl Default for AnimePoseRenderParams {
    fn default() -> Self {
        let (yaw, pitch, dist, ty, fov) = AnimeCameraPreset::FrontFull.default_camera();
        Self {
            pose_id: "stand_natural".to_string(),
            custom_pose: None,
            left_hand: AnimeHandPose::default(),
            right_hand: AnimeHandPose::default(),
            body_shape: AnimeBodyShapeParams::default(),
            yaw_deg: yaw,
            pitch_deg: pitch,
            roll_deg: 0.0,
            zoom: 1.0,
            base_distance: dist,
            target_x: 0.0,
            target_y: ty,
            target_z: 0.0,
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
            notan_threshold: default_notan_threshold(),
            line_width: default_line_width(),
            line_threshold_deg: default_line_threshold_deg(),
            line_shade: default_line_shade(),
            toon_steps: default_toon_steps(),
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
    let cam_yaw = camera_dir_from_target
        .x
        .atan2(camera_dir_from_target.z)
        .to_degrees();

    let (
        az_deg,
        el_deg,
        key_col,
        shadow_col,
        rim_col,
        rim_mul,
        sec_dir,
        sec_col,
        sec_str,
        thr,
        bg_t,
        bg_b,
    ) = match params.lighting_preset {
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
            let rim_boost = if h < 7.5 || (h >= 16.5 && h <= 19.0) {
                1.35
            } else {
                1.0
            };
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
pub(crate) fn light_dir_from_angles(az_deg: f32, el_deg: f32) -> Vec3 {
    let az = az_deg.to_radians();
    let el = el_deg.to_radians();
    let ce = el.cos();
    Vec3::new(ce * az.sin(), el.sin(), ce * az.cos()).normalize_or_zero()
}

/// 主渲染入口：输出直通 RGBA8 缓冲区 `(width * height * 4)`（纯净无参考图叠影、无 Gizmo，供画布烘焙、PNG 导出与悬浮卡共用）
pub fn render_anime_pose_rgba(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    out_w: u32,
    out_h: u32,
) -> Vec<u8> {
    let w = out_w.clamp(32, 4096);
    let h = out_h.clamp(32, 4096);
    match params.render_mode {
        AnimeRenderMode::Notan => {
            let use_ss2x = (w * 2 <= 2560 && h * 2 <= 2560)
                && (params.supersample_2x || (w <= 1024 && h <= 1024));
            if use_ss2x {
                let hi = render_anime_pose_rgba_internal(asset, params, w * 2, h * 2);
                return crate::stylized_shading::downsample_rgba_2x2_premul(&hi, w, h);
            }
            render_anime_pose_rgba_internal(asset, params, w, h)
        }
        AnimeRenderMode::LineArt => {
            // LineArt 内部统一按 2×（上限 2560）光栅化 StylizedLineSample 并经 premul SSAA 解析输出 (w, h)
            render_anime_pose_rgba_internal(asset, params, w, h)
        }
        AnimeRenderMode::Cel | AnimeRenderMode::Sketch | AnimeRenderMode::Sculpt => {
            if params.supersample_2x && w <= 2048 && h <= 2048 {
                let hi = render_anime_pose_rgba_internal(asset, params, w * 2, h * 2);
                return downsample_2x_box(&hi, w * 2, h * 2);
            }
            render_anime_pose_rgba_internal(asset, params, w, h)
        }
    }
}

/// 工作台（Studio）专用视口渲染入口：在纯净人偶画面之上叠加可选参考图半透明叠影（Onion-skin）与 3D IK/FK Gizmo。
pub fn render_anime_pose_studio_rgba(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    out_w: u32,
    out_h: u32,
    ref_overlay: Option<(&[u8], u32, u32, f32)>,
    gizmo: Option<&crate::anime_pose_ik::AnimePoseGizmoOverlay>,
) -> Vec<u8> {
    let w = out_w.clamp(32, 4096);
    let h = out_h.clamp(32, 4096);
    let buf = render_anime_pose_rgba(asset, params, w, h);
    composite_studio_overlays(buf, w, h, ref_overlay, gizmo)
}

fn composite_studio_overlays(
    mut buf: Vec<u8>,
    w: u32,
    h: u32,
    ref_overlay: Option<(&[u8], u32, u32, f32)>,
    gizmo: Option<&crate::anime_pose_ik::AnimePoseGizmoOverlay>,
) -> Vec<u8> {
    if let Some((ref_rgba, rw, rh, opacity)) = ref_overlay {
        let eff_opacity = opacity.clamp(0.0, 0.9);
        let expected_len = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);
        if eff_opacity > 0.005 && rw > 0 && rh > 0 && ref_rgba.len() >= expected_len {
            composite_letterbox_reference_overlay(&mut buf, w, h, ref_rgba, rw, rh, eff_opacity);
        }
    }

    if let Some(ov) = gizmo {
        crate::anime_pose_ik::draw_pose_gizmo_overlay(&mut buf, w, h, ov);
    }

    buf
}

fn composite_letterbox_reference_overlay(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    ref_rgba: &[u8],
    rw: u32,
    rh: u32,
    opacity: f32,
) {
    let wf = dst_w as f32;
    let hf = dst_h as f32;
    let scale = (wf / rw as f32).min(hf / rh as f32);
    let box_w = (rw as f32 * scale).max(1.0);
    let box_h = (rh as f32 * scale).max(1.0);
    let off_x = (wf - box_w) * 0.5;
    let off_y = (hf - box_h) * 0.5;

    let x_start = off_x.floor().max(0.0) as u32;
    let x_end = (off_x + box_w).ceil().min(wf) as u32;
    let y_start = off_y.floor().max(0.0) as u32;
    let y_end = (off_y + box_h).ceil().min(hf) as u32;

    let max_sx = (rw - 1) as f32;
    let max_sy = (rh - 1) as f32;

    for py in y_start..y_end {
        let v = (py as f32 + 0.5 - off_y) / box_h;
        if !(0.0..=1.0).contains(&v) {
            continue;
        }
        let fy = (v * max_sy).clamp(0.0, max_sy);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(rh - 1);
        let ty = fy - y0 as f32;

        for px in x_start..x_end {
            let u = (px as f32 + 0.5 - off_x) / box_w;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let fx = (u * max_sx).clamp(0.0, max_sx);
            let x0 = fx.floor() as u32;
            let x1 = (x0 + 1).min(rw - 1);
            let tx = fx - x0 as f32;

            let fetch_premul = |sx: u32, sy: u32| -> [f32; 4] {
                let si = ((sy * rw + sx) * 4) as usize;
                let a = ref_rgba[si + 3] as f32 / 255.0;
                [
                    (ref_rgba[si] as f32 / 255.0) * a,
                    (ref_rgba[si + 1] as f32 / 255.0) * a,
                    (ref_rgba[si + 2] as f32 / 255.0) * a,
                    a,
                ]
            };
            let c00 = fetch_premul(x0, y0);
            let c10 = fetch_premul(x1, y0);
            let c01 = fetch_premul(x0, y1);
            let c11 = fetch_premul(x1, y1);

            let mut pm = [0.0f32; 4];
            for c in 0..4 {
                let top = c00[c] + (c10[c] - c00[c]) * tx;
                let bot = c01[c] + (c11[c] - c01[c]) * tx;
                pm[c] = top + (bot - top) * ty;
            }
            let src_a = pm[3].clamp(0.0, 1.0);
            let alpha = (opacity * src_a).clamp(0.0, 0.9);
            if alpha <= 1e-4 || src_a <= 1e-5 {
                continue;
            }
            let inv_sa = 1.0 / src_a;
            let sr = (pm[0] * inv_sa).clamp(0.0, 1.0);
            let sg = (pm[1] * inv_sa).clamp(0.0, 1.0);
            let sb = (pm[2] * inv_sa).clamp(0.0, 1.0);

            let di = ((py * dst_w + px) * 4) as usize;
            let da = dst[di + 3] as f32 / 255.0;
            let out_a = alpha + da * (1.0 - alpha);
            if out_a <= 1e-5 {
                continue;
            }
            let inv_out_a = 1.0 / out_a;
            let dr = dst[di] as f32 / 255.0;
            let dg = dst[di + 1] as f32 / 255.0;
            let db = dst[di + 2] as f32 / 255.0;
            dst[di] = (((sr * alpha + dr * da * (1.0 - alpha)) * inv_out_a).clamp(0.0, 1.0) * 255.0
                + 0.5) as u8;
            dst[di + 1] = (((sg * alpha + dg * da * (1.0 - alpha)) * inv_out_a).clamp(0.0, 1.0)
                * 255.0
                + 0.5) as u8;
            dst[di + 2] = (((sb * alpha + db * da * (1.0 - alpha)) * inv_out_a).clamp(0.0, 1.0)
                * 255.0
                + 0.5) as u8;
            dst[di + 3] = (out_a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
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
    view_pos: Vec3,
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

mod lineart;
mod studio_preview;
pub use studio_preview::AnimePoseStudioRenderer;

struct PrimDrawData {
    is_head: bool,
    texture_index: Option<usize>,
    verts: Vec<TransformedVert>,
    outline_verts: Vec<OutlineVert>,
}

fn build_pose_shadow_map(
    asset: &AnimePoseAsset,
    draw_prims: &[PrimDrawData],
    light: Vec3,
) -> Option<crate::scene3d_shadow::Scene3dShadowMap> {
    let mut world_min = Vec3::splat(f32::INFINITY);
    let mut world_max = Vec3::splat(f32::NEG_INFINITY);
    for pdata in draw_prims {
        for v in &pdata.verts {
            if v.world_pos.is_finite() {
                world_min = world_min.min(v.world_pos);
                world_max = world_max.max(v.world_pos);
            }
        }
    }
    if world_min.is_finite() && world_max.is_finite() {
        let tri_iter = draw_prims.iter().enumerate().flat_map(|(p_idx, pdata)| {
            let indices = &asset.primitives[p_idx].indices;
            let vs = &pdata.verts;
            indices.as_chunks::<3>().0.iter().map(move |tri| {
                (
                    vs[tri[0] as usize].world_pos,
                    vs[tri[1] as usize].world_pos,
                    vs[tri[2] as usize].world_pos,
                )
            })
        });
        crate::scene3d_shadow::Scene3dShadowMap::build_from_world_bounds_and_tris_with_size(
            world_min, world_max, light, 1024, tri_iter,
        )
    } else {
        None
    }
}

fn render_anime_pose_rgba_internal(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    w: u32,
    h: u32,
) -> Vec<u8> {
    render_pose_frame(asset, params, w, h, None)
}

fn render_pose_frame(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    w: u32,
    h: u32,
    capture: Option<&mut Option<lineart::Relight>>,
) -> Vec<u8> {
    // 1. 计算相机矩阵
    let aspect = (w as f32) / (h as f32).max(1.0);
    let fov_rad = params.fov_deg.clamp(16.0, 85.0).to_radians();
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, aspect);
    let target = params.camera_target();
    let cam_dir = (cam_pos - target).normalize_or_zero();

    // 2. 应用自定义骨骼姿态（若启用）或内置固定姿势，并叠加左右手五指姿态计算蒙皮矩阵
    let mut pose_rot_map: HashMap<&str, [f32; 3]> = HashMap::with_capacity(50);
    let hips_offset = if let Some(ref cp) = params.custom_pose {
        for (idx, &bname) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
            pose_rot_map.insert(bname, cp.bone_eulers[idx]);
        }
        cp.hips_offset
    } else {
        let pose = find_builtin_pose(&params.pose_id);
        for &(bname, degs) in pose.rotations {
            pose_rot_map.insert(bname, degs);
        }
        pose.hips_offset
    };
    populate_hand_finger_rotations(true, params.left_hand, &mut pose_rot_map);
    populate_hand_finger_rotations(false, params.right_hand, &mut pose_rot_map);

    let world_mats = asset.evaluate_fk_from_rot_map(hips_offset, &pose_rot_map);

    let mut skin_mats = Vec::with_capacity(asset.skin_joints.len());
    let mut use_dqs = !asset.skin_joints.is_empty();
    for (ji, &node_idx) in asset.skin_joints.iter().enumerate() {
        let sm = world_mats[node_idx] * asset.inverse_bind_matrices[ji];
        if use_dqs && !is_rigid_mat4(&sm) {
            use_dqs = false;
        }
        skin_mats.push(sm);
    }
    let skin_dqs: Vec<DualQuat> = if use_dqs {
        skin_mats
            .iter()
            .copied()
            .map(DualQuat::from_rigid_mat4)
            .collect()
    } else {
        Vec::new()
    };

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
            evaluate_grid_6x7_weights(
                head_yaw_deg,
                head_pitch_deg,
                eff_strength,
                &mut morph_weights,
            );
        } else {
            evaluate_classic_rbf_weights(
                head_yaw_deg,
                head_pitch_deg,
                32.0,
                eff_strength,
                &mut morph_weights,
            );
            evaluate_anime_feature_weights(
                head_yaw_deg,
                eff_strength,
                0.25,
                0.85,
                &mut morph_weights,
            );
        }
    }

    // 4.5 评估体型与重力水球形变 Morph Weights（胸围 + 4 向重力 + 抬臂牵引 + 聚拢/外扩 + 通用体型扩展）
    //     使用相对静姿的纯世界旋转增量 `chest_world * chest_rest^-1`，保证静姿与 glTF 绑定坐标轴 (+X左/+Y上/+Z前) 严格对齐
    let chest_world_quat = asset
        .chest_node_index
        .map(|ci| {
            let cur_q = Quat::from_mat4(&world_mats[ci]).normalize();
            (cur_q * asset.chest_rest_world_quat.conjugate()).normalize()
        })
        .unwrap_or(Quat::IDENTITY);
    let arm_lift = compute_upper_arm_lift_factor(asset, &world_mats, chest_world_quat);
    populate_body_shape_morph_weights(
        &params.body_shape,
        asset.extra_body_morph_specs(),
        chest_world_quat,
        arm_lift,
        &mut morph_weights,
    );

    // 5. 解析光照参数
    let lighting = resolve_anime_lighting(params, cam_dir);

    // 6. 顶点变换准备（Notan / LineArt 跳过 Inverted-Hull 描边壳）
    let draw_inverted_hull = params.show_outline
        && !matches!(
            params.render_mode,
            AnimeRenderMode::Notan | AnimeRenderMode::LineArt
        );

    // 7. 对每个 Primitive 变换顶点（Morph + 蒙皮 + 头部Z压扁 + 漫画透视）
    let head_radius = asset.meta.head_radius.max(0.05);
    let head_center_view = view.transform_point3(head_world_center);
    let pivot_view = view.transform_point3(body_pivot_world);
    let head_z_flatten = 0.06f32;
    let manga_persp = if params.fov_deg > 46.0 { 0.32 } else { 0.14 };
    let outline_px = params.outline_width.clamp(0.0, 5.0) * (h as f32 / 720.0).max(0.75);
    let outline_col = Vec3::new(0.15, 0.13, 0.17);

    // 预先收集所有 Primitive 的变换结果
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
        let mut outline_verts = if draw_inverted_hull {
            Vec::with_capacity(vcount)
        } else {
            Vec::new()
        };

        let mut outline_normals = Vec::with_capacity(outline_verts.capacity());
        for i in 0..vcount {
            let mut p = prim.positions[i];
            let mut n = prim.normals[i];
            let mut n_morph_delta = Vec3::ZERO;
            for &(md, wt) in &active_morphs {
                p += md.positions[i] * wt;
                let dn = md.normals[i] * wt;
                n += dn;
                n_morph_delta += dn;
            }
            n = n.normalize_or_zero();

            // 4-bone Dual Quaternion Skinning（大角度关节弯曲与扭转保持 100% 体积，无糖果纸塌陷）
            let j = prim.joints[i];
            let bw = prim.weights[i];
            let (world_pos, world_normal, outline_rot_quat, outline_mat3) = if use_dqs {
                let dq = blend_dual_quats(&skin_dqs, j, bw);
                let (wp, wn) = dq.transform_point_and_normal(p, n);
                (wp, wn, Some(dq.real), Mat3::IDENTITY)
            } else if !skin_mats.is_empty() {
                let skin_m = skin_mats[j[0] as usize] * bw[0]
                    + skin_mats[j[1] as usize] * bw[1]
                    + skin_mats[j[2] as usize] * bw[2]
                    + skin_mats[j[3] as usize] * bw[3];
                let skin_mat3 = Mat3::from_mat4(skin_m);
                (
                    skin_m.transform_point3(p),
                    (skin_mat3 * n).normalize_or_zero(),
                    None,
                    skin_mat3,
                )
            } else {
                (p, n, Some(Quat::IDENTITY), Mat3::IDENTITY)
            };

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
                let flatten =
                    1.0 - (head_z_flatten * eff_strength.min(1.0) * head_mask).clamp(0.0, 0.55);
                view_pos.z = head_center_view.z + (view_pos.z - head_center_view.z) * flatten;
            }
            if eff_strength > 1e-3 && manga_persp > 1e-3 {
                let rel_near = ((view_pos.z - pivot_view.z) / pivot_view.z.abs().max(0.5)).max(0.0);
                let limb_mask = 1.0 - head_mask * 0.88;
                let boost = 1.0
                    + manga_persp * eff_strength.min(1.0) * limb_mask * rel_near.powf(1.25) * 1.25;
                view_pos.x = pivot_view.x + (view_pos.x - pivot_view.x) * boost;
                view_pos.y = pivot_view.y + (view_pos.y - pivot_view.y) * boost;
            }

            let clip = proj * Vec4::new(view_pos.x, view_pos.y, view_pos.z, 1.0);
            let inv_w = if clip.w.abs() > 1e-6 {
                1.0 / clip.w
            } else {
                0.0
            };
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            let depth = clip.z * inv_w;

            verts.push(TransformedVert {
                view_pos,
                ndc_xy: Vec2::new(ndc_x, ndc_y),
                inv_w,
                depth,
                world_pos,
                world_normal,
                uv: prim.uvs[i],
                head_norm_pos,
                head_mask,
            });

            if draw_inverted_hull {
                // 身体区域受体型/重力 Morph 变形时，将法线增量同步融入平滑描边法线，防止大胸/悬垂时轮廓线偏移
                let base_sn = if !prim.is_head && n_morph_delta.length_squared() > 1e-8 {
                    (prim.smooth_normals[i] + n_morph_delta).normalize_or_zero()
                } else {
                    prim.smooth_normals[i]
                };
                let sn_world = if let Some(rq) = outline_rot_quat {
                    rq.mul_vec3(base_sn).normalize_or_zero()
                } else {
                    (outline_mat3 * base_sn).normalize_or_zero()
                };
                outline_normals.push(sn_world);
            }
        }

        prim.body_surface.update(&mut verts, &mut outline_normals);
        if draw_inverted_hull {
            for (i, sn_world) in outline_normals.into_iter().enumerate() {
                let omask = prim.outline_masks[i];
                let view_pos = verts[i].view_pos;
                let sn_view = (Mat3::from_mat4(view) * sn_world).normalize_or_zero();
                // 透视补偿屏幕等宽描边挤出
                let world_per_px =
                    (2.0 * (-view_pos.z).max(0.15) * (fov_rad * 0.5).tan()) / (h as f32).max(1.0);
                let extrude = outline_px * world_per_px * omask;
                let out_view = view_pos
                    + Vec3::new(
                        sn_view.x * extrude,
                        sn_view.y * extrude,
                        sn_view.z * extrude * 0.25,
                    );
                let out_clip = proj * Vec4::new(out_view.x, out_view.y, out_view.z, 1.0);
                let o_inv_w = if out_clip.w.abs() > 1e-6 {
                    1.0 / out_clip.w
                } else {
                    0.0
                };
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

    // 线稿按块完成超采样、轮廓解析和缩小，不分配整幅超采样表面。
    if params.render_mode == AnimeRenderMode::LineArt {
        return lineart::render(
            asset,
            draw_prims,
            params,
            w,
            h,
            Mat3::from_mat4(view),
            proj.y_axis.y,
            lighting.key_dir,
            capture,
        );
    }

    let shadow_map = if params.render_mode == AnimeRenderMode::Notan {
        build_pose_shadow_map(asset, &draw_prims, lighting.key_dir)
    } else {
        None
    };

    // 8. 背景初始化（透明或渐变棚拍背景）与常规 / Notan 光栅化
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

    // 按屏幕 Y 条带并行，避免锁竞争且完全确定性
    let band_h = 32u32;
    let num_bands = (h + band_h - 1) / band_h;
    let wf = w as f32;
    let hf = h as f32;

    let head_fwd_xz = Vec3::new(head_forward.x, 0.0, head_forward.z + 1e-4).normalize_or_zero();
    let head_right_xz = Vec3::new(head_right.x + 1e-4, 0.0, head_right.z).normalize_or_zero();
    let light_xz =
        Vec3::new(lighting.key_dir.x, 0.0, lighting.key_dir.z + 1e-4).normalize_or_zero();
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
        if draw_inverted_hull && outline_px > 0.05 {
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
        let sphere_strength = 0.72
            * if params.anime_correct_enabled {
                eff_strength.min(1.0)
            } else {
                0.0
            };

        for (p_idx, pdata) in draw_prims.iter().enumerate() {
            let indices = &asset.primitives[p_idx].indices;
            let vs = &pdata.verts;
            let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));

            for tri in indices.chunks_exact(3) {
                let v0 = vs[tri[0] as usize];
                let v1 = vs[tri[1] as usize];
                let v2 = vs[tri[2] as usize];
                if v0.view_pos.z >= -0.02 || v1.view_pos.z >= -0.02 || v2.view_pos.z >= -0.02 {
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
                        let n_raw =
                            (v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
                                .normalize_or_zero();
                        let uv = v0.uv * b0 + v1.uv * b1 + v2.uv * b2;
                        let hnp =
                            v0.head_norm_pos * b0 + v1.head_norm_pos * b1 + v2.head_norm_pos * b2;
                        let hmask = v0.head_mask * b0 + v1.head_mask * b1 + v2.head_mask * b2;

                        let mut albedo = base_skin;
                        if params.show_texture
                            && !matches!(
                                params.render_mode,
                                AnimeRenderMode::Sketch
                                    | AnimeRenderMode::Notan
                                    | AnimeRenderMode::LineArt
                            )
                        {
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
                        let rim_mask =
                            fresnel * smoothstep(-0.15, 0.45, ndl) * lighting.rim_strength;
                        let sec_rim = if lighting.secondary_rim_strength > 1e-3 {
                            let ndl2 = n_shade.dot(lighting.secondary_rim_dir);
                            fresnel
                                * smoothstep(-0.15, 0.45, ndl2)
                                * lighting.secondary_rim_strength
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
                                    + lighting.secondary_rim_color
                                        * sec_rim
                                        * (1.0 - face_front * 0.45)
                            }
                            AnimeRenderMode::Sketch => {
                                let soft = smoothstep(-0.7, 0.85, ndl) * 0.14 + 0.86;
                                let edge = (1.0 - n_raw.dot(view_v).clamp(0.0, 1.0)).powf(2.5);
                                Vec3::new(0.95, 0.955, 0.97) * soft
                                    - Vec3::new(0.06, 0.07, 0.09) * edge
                            }
                            AnimeRenderMode::Sculpt => {
                                let half_l = ndl * 0.5 + 0.5;
                                let term = smoothstep(0.32, 0.68, half_l);
                                let warm = albedo * lighting.key_color;
                                let cool = albedo
                                    * lighting.shadow_color.lerp(Vec3::new(0.55, 0.58, 0.68), 0.4);
                                let bounce =
                                    Vec3::new(0.10, 0.09, 0.11) * (-n_raw.y).clamp(0.0, 1.0);
                                cool.lerp(warm, term)
                                    + bounce
                                    + lighting.rim_color * rim_mask * 0.45
                                    + lighting.secondary_rim_color * sec_rim * 0.40
                            }
                            AnimeRenderMode::Notan => {
                                let ndl_geom = n_raw.dot(lighting.key_dir);
                                let vis = shadow_map.as_ref().map_or(1.0, |sm| {
                                    sm.sample_visibility_pcf_bilinear(
                                        wpos,
                                        n_raw,
                                        lighting.key_dir,
                                        1.25,
                                    )
                                });
                                Vec3::from_array(crate::stylized_shading::eval_notan_srgb(
                                    ndl_geom,
                                    vis,
                                    params.notan_threshold,
                                ))
                            }
                            AnimeRenderMode::LineArt => unreachable!("LineArt handled above"),
                        };

                        // 可选：脸部五官十字参考线
                        if params.show_face_guides && face_front > 0.04 {
                            let c_line = 1.0 - smoothstep(0.011, 0.022, hnp.x.abs());
                            let b_line =
                                1.0 - smoothstep(0.008, 0.018, (hnp.y - guide_ys[0]).abs());
                            let e_line =
                                1.0 - smoothstep(0.011, 0.022, (hnp.y - guide_ys[1]).abs());
                            let n_line =
                                1.0 - smoothstep(0.007, 0.017, (hnp.y - guide_ys[2]).abs());
                            let m_line =
                                1.0 - smoothstep(0.007, 0.017, (hnp.y - guide_ys[3]).abs());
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
                            let r1 = 1.0
                                - smoothstep(
                                    0.003,
                                    0.006,
                                    (wpos.y - (body_pivot_world.y + 0.23)).abs(),
                                );
                            let r2 = 1.0
                                - smoothstep(
                                    0.003,
                                    0.006,
                                    (wpos.y - (body_pivot_world.y + 0.04)).abs(),
                                );
                            let r3 = 1.0
                                - smoothstep(
                                    0.003,
                                    0.006,
                                    (wpos.y - (body_pivot_world.y - 0.12)).abs(),
                                );
                            let rings = r1.max(r2).max(r3) * (1.0 - smoothstep(0.19, 0.26, rx));
                            let bl = (torso_c * 0.65).max(rings * 0.42);
                            col = col.lerp(Vec3::new(0.24, 0.50, 0.78), bl * 0.55);
                        }

                        let ci = di * 4;
                        if params.render_mode == AnimeRenderMode::Notan {
                            band_color[ci] = (col.x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                            band_color[ci + 1] = (col.y.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                            band_color[ci + 2] = (col.z.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                        } else {
                            band_color[ci] = (col.x.clamp(0.0, 1.0) * 255.0) as u8;
                            band_color[ci + 1] = (col.y.clamp(0.0, 1.0) * 255.0) as u8;
                            band_color[ci + 2] = (col.z.clamp(0.0, 1.0) * 255.0) as u8;
                        }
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
pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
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
            let t = if span > 1e-6 {
                (hi - value) / span
            } else {
                0.0
            };
            return (i, i + 1, t);
        }
    }
    (last, last, 0.0)
}

pub(crate) fn evaluate_grid_6x7_weights(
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

pub(crate) fn evaluate_classic_rbf_weights(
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

pub(crate) fn evaluate_anime_feature_weights(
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
    let eye_bell =
        (smoothstep(14.0, 44.0, abs_yaw) * (1.0 - smoothstep(66.0, 90.0, abs_yaw))).clamp(0.0, 1.0);
    let mouth_bell = (smoothstep(24.0, 62.0, abs_yaw) * (1.0 - smoothstep(82.0, 108.0, abs_yaw)))
        .clamp(0.0, 1.0);
    if yaw_deg > 0.0 {
        out.insert("vd_eye_far_r".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_r".into(), mouth_bell * mouth_shift * eff);
    } else if yaw_deg < 0.0 {
        out.insert("vd_eye_far_l".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_l".into(), mouth_bell * mouth_shift * eff);
    }
}

/// 1:1 复刻 `algorithms.js:createProceduralFaceSdfTexture`（256×256 单通道阈值图）
pub(crate) fn build_procedural_face_sdf(size: u32) -> Vec<f32> {
    let mut data = vec![0.5f32; (size * size) as usize];
    for iy in 0..size {
        let v = iy as f32 / (size - 1) as f32;
        let ny = (v - 0.5) * 2.0;
        for ix in 0..size {
            let u = ix as f32 / (size - 1) as f32;
            let mut thr = 1.0 - u;
            let nose_w = (-((ny + 0.14) / 0.22).powi(2)).exp();
            let nose_x = (-((u - 0.52) / 0.14).powi(2)).exp();
            thr += 0.14 * nose_w * nose_x;

            let brow_w = (-((ny - 0.24) / 0.16).powi(2)).exp();
            thr += 0.07 * brow_w * (1.0 - (u - 0.5).abs() * 1.4).max(0.0);

            let cheek_w = (-((ny + 0.24) / 0.28).powi(2)).exp();
            let cheek_x = (-((u - 0.72) / 0.20).powi(2)).exp();
            thr += 0.09 * cheek_w * cheek_x;

            let chin_w = (-((ny + 0.72) / 0.18).powi(2)).exp();
            let chin_x = (-((u - 0.5) / 0.25).powi(2)).exp();
            thr -= 0.05 * chin_w * chin_x;

            let forehead_w = ((ny - 0.35) / 0.65).clamp(0.0, 1.0);
            thr += 0.04 * forehead_w * (1.0 - (u - 0.5).abs() * 1.2).max(0.0);

            data[(iy * size + ix) as usize] = thr.clamp(0.02, 0.98);
        }
    }
    data
}

#[inline]
pub(crate) fn sample_face_sdf(sdf: &[f32], size: u32, u: f32, v: f32) -> f32 {
    if size == 0 || sdf.is_empty() {
        return 0.5;
    }
    let s = size as f32;
    let x = (u.clamp(0.0, 1.0) * (s - 1.0)) as u32;
    let y = (v.clamp(0.0, 1.0) * (s - 1.0)) as u32;
    sdf[(y * size + x) as usize]
}

// --- GLB 二进制访问器解析辅助 ---

fn read_buffer_view<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    bv_idx: usize,
) -> Result<&'a [u8], AnimePoseError> {
    let bv = bvs.get(bv_idx).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} out of range"))
    })?;
    let offset = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let len = bv
        .get("byteLength")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} missing byteLength"))
        })? as usize;
    bin.get(offset..offset + len)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} slice OOB")))
}

fn accessor_slice<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<(&'a [u8], usize, u64, usize), AnimePoseError> {
    let acc = accs.get(acc_idx).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} out of range"))
    })?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing bufferView"))
        })? as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing count"))
    })? as usize;
    let comp_type = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing componentType"))
        })?;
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
        return Err(AnimePoseError::InvalidAccessor(format!(
            "expected f32 VEC2, got {comp}"
        )));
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
    let acc = accs.get(acc_idx).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} out of range"))
    })?;
    let count = acc.get("count").and_then(|v| v.as_u64()).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing count"))
    })? as usize;
    let comp = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing componentType"))
        })?;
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
        let s_count = sparse.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        if s_count > 0 {
            let idx_obj = sparse.get("indices").ok_or_else(|| {
                AnimePoseError::InvalidAccessor(format!(
                    "sparse accessor {acc_idx} missing indices"
                ))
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
        return Err(AnimePoseError::InvalidAccessor(format!(
            "expected f32 MAT4, got {comp}"
        )));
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

/// 计算双臂相对胸腔的抬举系数（0.0=自然下垂/水平，1.0=高举过头伸懒腰），用于模拟抬臂时胸大肌对乳房的轻微提拉
fn compute_upper_arm_lift_factor(
    asset: &AnimePoseAsset,
    world_mats: &[Mat4],
    chest_rotation: Quat,
) -> f32 {
    let mut sum = 0.0f32;
    let mut count = 0u32;
    let pairs = [
        (asset.upper_arm_l_node_index, asset.lower_arm_l_node_index),
        (asset.upper_arm_r_node_index, asset.lower_arm_r_node_index),
    ];
    for (u_opt, l_opt) in pairs {
        if let (Some(ui), Some(li)) = (u_opt, l_opt) {
            let p_sh = world_mats[ui].w_axis.truncate();
            let p_el = world_mats[li].w_axis.truncate();
            let dir = (p_el - p_sh).normalize_or_zero();
            let lift = smoothstep(0.05, 0.85, (chest_rotation.inverse() * dir).y);
            sum += lift;
            count += 1;
        }
    }
    if count > 0 { sum / (count as f32) } else { 0.0 }
}

/// 根据胸围三滑块、胸腔实时世界重力方向与通用体型扩展表，计算各体型 Morph 权重
///
/// 重力物理直觉（水球准静态平衡）：
/// - 将世界重力 `(0, -1, 0)` 变换到胸腔局部坐标系 `g_local = chest_world_quat^-1 * (0, -1, 0)`；
/// - `mass` 按胸围非线性增长（平胸趋近 0，夸张巨乳达到 1.0）；
/// - `down = (-g_local.y)+` 驱动水滴垂直下坠（抬臂时适度提拉减弱）；
/// - `forward = g_local.z+` 驱动俯身前倾悬垂下挂；
/// - `back = (-g_local.z)+` 驱动后仰/仰躺压平与向两侧自然摊开；
/// - `side_l / side_r = ±g_local.x+` 驱动左右侧倾非对称滑移。
pub(crate) fn populate_body_shape_morph_weights(
    shape: &AnimeBodyShapeParams,
    extra_specs: &[AnimeBodyMorphSpec],
    chest_world_quat: Quat,
    arm_lift: f32,
    out: &mut HashMap<String, f32>,
) {
    let s = shape.clamped();
    let lift = arm_lift.clamp(0.0, 1.0);

    // 1. 旧档位仍使用原形态键，超过 1 时在原最大档上连续叠加扩展键。
    if s.bust_size < -1e-4 {
        out.insert(
            "body_bust_small".to_string(),
            (-s.bust_size).clamp(0.0, 1.0),
        );
    } else if s.bust_size > 1e-4 {
        out.insert("body_bust_large".to_string(), s.bust_size.min(1.0));
        if s.bust_size > 1.0 {
            out.insert("body_bust_extended".to_string(), s.bust_size - 1.0);
        }
    }

    // 2. 水球重力响应（体积质量非线性因子 × 用户重力/柔软度滑块）
    //    平胸 (-1.0) -> mass ≈ 0.0；标准 (0.0) -> ~0.27；丰满 (0.5) -> ~0.60；夸张巨乳 (1.0) -> 1.0
    let mass = ((s.bust_size + 0.90) / 1.90).clamp(0.0, 1.0).powf(1.80);
    let grav_strength = mass * s.bust_gravity;

    if grav_strength > 1e-4 {
        let g_local = chest_world_quat
            .inverse()
            .mul_vec3(Vec3::NEG_Y)
            .normalize_or_zero();

        // 方向校正键共享同一个大体型基准，归一化后总权重不超过 grav_strength。
        let raw_down = (-g_local.y).clamp(0.0, 1.0) * (1.0 - lift * 0.40);
        let raw_forward = g_local.z.clamp(0.0, 1.0);
        let raw_back = (-g_local.z).clamp(0.0, 1.0) * (1.0 + lift * 0.65);
        let raw_side_l = g_local.x.clamp(0.0, 1.0);
        let raw_side_r = (-g_local.x).clamp(0.0, 1.0);

        let sum_raw = raw_down + raw_forward + raw_back + raw_side_l + raw_side_r;
        let norm = if sum_raw > 1.0 { 1.0 / sum_raw } else { 1.0 };

        let w_down = raw_down * norm * grav_strength;
        let w_forward = raw_forward * norm * grav_strength;
        let w_back = raw_back * norm * grav_strength;
        let w_side_l = raw_side_l * norm * grav_strength;
        let w_side_r = raw_side_r * norm * grav_strength;

        if w_down > 1e-4 {
            out.insert("body_bust_gravity_down".to_string(), w_down);
        }
        if w_forward > 1e-4 {
            out.insert("body_bust_gravity_forward".to_string(), w_forward);
        }
        if w_back > 1e-4 {
            out.insert("body_bust_gravity_back".to_string(), w_back);
        }
        if w_side_l > 1e-4 {
            out.insert("body_bust_gravity_side_l".to_string(), w_side_l);
        }
        if w_side_r > 1e-4 {
            out.insert("body_bust_gravity_side_r".to_string(), w_side_r);
        }
    }

    // 3. 聚拢 / 外扩调节（按胸围体量自适应缩放避免平胸出现无意义拉扯）
    let shape_scale = ((s.bust_size + 0.85) / 1.85).clamp(0.0, 1.0).powf(0.85);
    let eff_cleavage = s.bust_cleavage * shape_scale;
    if eff_cleavage > 1e-4 {
        out.insert("body_bust_gather".to_string(), eff_cleavage);
    } else if eff_cleavage < -1e-4 {
        out.insert("body_bust_spread".to_string(), -eff_cleavage);
    }

    // 4. 通用扩展体型 Morph 覆盖表（支持 meta.json 声明的双向规格或直接指定 GLB morph 键名）
    for (id, &val) in &s.morph_overrides {
        if val.abs() <= 1e-4 {
            continue;
        }
        if let Some(spec) = extra_specs.iter().find(|sp| &sp.id == id) {
            let clamped = val.clamp(spec.min, spec.max);
            if clamped < 0.0 {
                if let Some(ref nk) = spec.negative_morph {
                    *out.entry(nk.clone()).or_insert(0.0) += -clamped;
                }
            } else if clamped > 0.0 {
                if let Some(ref pk) = spec.positive_morph {
                    *out.entry(pk.clone()).or_insert(0.0) += clamped;
                }
            }
        } else {
            *out.entry(id.clone()).or_insert(0.0) += val;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dqs_preserves_length_under_large_bend_and_antipodal_quats() {
        let m0 = Mat4::from_translation(Vec3::new(0.1, 1.0, 0.0));
        let m1 = Mat4::from_rotation_translation(
            Quat::from_rotation_x((-120.0f32).to_radians()),
            Vec3::new(0.1, 1.0, 0.0),
        );
        let dq0 = DualQuat::from_rigid_mat4(m0);
        let mut dq1 = DualQuat::from_rigid_mat4(m1);
        // 故意翻转符号以测试 antipodal 半球对齐
        dq1.real = -dq1.real;
        dq1.dual = -dq1.dual;
        let dqs = [dq0, dq1];
        let blended = blend_dual_quats(&dqs, [0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0]);
        let (p0, n0) = blended.transform_point_and_normal(Vec3::new(0.0, 0.0, 0.05), Vec3::Z);
        let (p1, _) = blended.transform_point_and_normal(Vec3::new(0.0, 0.0, -0.05), Vec3::Z);
        // 直径必须严格保持 0.10（普通 LBS 在 120° 弯曲下会塌陷为 0.05）
        assert!((p0.distance(p1) - 0.10).abs() < 1e-4);
        assert!((n0.length() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn anatomical_joint_limits_prevent_sideways_elbow_and_knee() {
        // 肘关节禁止横向 Z 折弯与反向过伸
        let q_elbow = anatomical_joint_quat("lowerArmL", [30.0, 0.0, 72.0]);
        assert!(q_elbow.angle_between(Quat::IDENTITY) < 1e-4);

        // 膝关节禁止前折与横向扭转
        let q_knee = anatomical_joint_quat("lowerLegL", [-25.0, 40.0, 35.0]);
        assert!(q_knee.angle_between(Quat::IDENTITY) < 1e-4);

        // 所有内置姿势的肘/膝 Z 轴均为 0，且不会出现反解剖折角
        for pose in BUILTIN_ANIME_POSES {
            for &(bname, degs) in pose.rotations {
                if matches!(bname, "lowerArmL" | "lowerArmR") {
                    assert!(
                        degs[0] <= 0.0 && degs[0] >= -145.0,
                        "pose {} {} flexion out of range: {}",
                        pose.id,
                        bname,
                        degs[0]
                    );
                    assert!(
                        degs[2].abs() < 1e-4,
                        "pose {} {} has illegal lateral bend: {}",
                        pose.id,
                        bname,
                        degs[2]
                    );
                }
                if matches!(bname, "lowerLegL" | "lowerLegR") {
                    assert!(
                        degs[0] >= 0.0 && degs[0] <= 145.0,
                        "pose {} {} knee flexion out of range: {}",
                        pose.id,
                        bname,
                        degs[0]
                    );
                    assert!(degs[1].abs() < 1e-4 && degs[2].abs() < 1e-4);
                }
            }
        }
    }

    #[test]
    fn hand_presets_and_finger_rotations_cover_all_30_finger_bones() {
        assert_eq!(BUILTIN_ANIME_HAND_POSES.len(), 10);
        for hp in BUILTIN_ANIME_HAND_POSES {
            let mut map = HashMap::new();
            populate_hand_finger_rotations(true, hp.pose, &mut map);
            populate_hand_finger_rotations(false, hp.pose, &mut map);
            assert_eq!(
                map.len(),
                30,
                "hand preset {} must drive all 30 finger bones",
                hp.id
            );
        }
        // 验证左右手弯曲轴严格对称反向（左手 rz < 0，右手 rz > 0）
        let mut fist_map = HashMap::new();
        let fist = find_builtin_hand_pose("fist").pose;
        populate_hand_finger_rotations(true, fist, &mut fist_map);
        populate_hand_finger_rotations(false, fist, &mut fist_map);
        assert!(fist_map["index1L"][2] < -40.0);
        assert!(fist_map["index1R"][2] > 40.0);
        assert!((fist_map["index2L"][2] + fist_map["index2R"][2]).abs() < 1e-4);
    }

    fn plugin_repo_root() -> std::path::PathBuf {
        if let Ok(p) = std::env::var("MISARIN_PLUGIN_REPO") {
            return std::path::PathBuf::from(p);
        }
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../misarin2_plugin")
    }

    #[test]
    fn basic_poses_are_distinct_and_unknown_ids_use_natural_stand() {
        let stand = AnimeCustomPose::from_builtin("stand_natural");
        let a_pose = AnimeCustomPose::from_builtin("t_pose");
        assert_ne!(stand.bone_eulers, a_pose.bone_eulers);
        assert_eq!(find_builtin_pose("unknown").id, "stand_natural");
        assert_eq!(AnimeCustomPose::from_builtin("unknown"), stand);
    }

    #[test]
    fn reference_poses_keep_ground_contact_and_limb_placement() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let evaluate = |id: &str| {
            let pose = AnimeCustomPose::from_builtin(id);
            let world = asset.evaluate_world_matrices(&pose);
            assert!(asset.lowest_foot_world_y(&world).abs() < 0.001, "{id}");
            world
        };
        let pos = |world: &[Mat4], name: &str| asset.bone_world_position(world, name).unwrap();
        let sit = evaluate("w_sit_002");
        let stand = evaluate("feet_together_003");
        let akimbo = evaluate("hands_on_hips_004");
        let hips = pos(&sit, "hips");
        assert!(hips.y < 0.12);
        let across = (pos(&akimbo, "shoulderL") - pos(&akimbo, "shoulderR")).normalize();
        for (side, sign) in [("L", 1.0), ("R", -1.0)] {
            let foot = pos(&sit, &format!("foot{side}"));
            let knee = pos(&sit, &format!("lowerLeg{side}"));
            assert!(knee.z > foot.z + 0.25 && knee.y < 0.08);
            assert!((foot.x - hips.x) * sign > 0.18);
            let hand = pos(&akimbo, &format!("hand{side}"));
            let elbow = pos(&akimbo, &format!("lowerArm{side}"));
            // 叉腰时躯干略有转动，按肩线判断双肘是否向外打开。
            assert!((elbow - hand).dot(across) * sign > 0.06);
            assert!(hand.distance(pos(&akimbo, "spine")) < 0.19);
        }
        let span = pos(&stand, "footL") - pos(&stand, "footR");
        assert!((0.05..0.07).contains(&span.x) && span.y.abs() < 0.001);
    }

    #[test]
    fn w_sit_ankles_preserve_face_orientation_when_pointing_feet() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let sit = AnimeCustomPose::from_builtin("w_sit_002");
        // 坐姿放松脚背，避免脚跟在正视图中折回小腿。手动绷脚时也不能翻面。
        for name in ["footL", "footR"] {
            assert!(sit.get_bone(name)[0].abs() < 35.0);
        }
        let mut pointed = sit.clone();
        pointed.set_bone("footL", [60.0, -5.6, 4.0]);
        pointed.set_bone("footR", [60.0, 5.6, -4.0]);
        for pose in [sit, pointed] {
            let world = asset.evaluate_world_matrices(&pose);
            let dqs: Vec<_> = asset
                .skin_joints
                .iter()
                .zip(&asset.inverse_bind_matrices)
                .map(|(&i, &bind)| DualQuat::from_rigid_mat4(world[i] * bind))
                .collect();
            let mut checked = [0; 2];
            for prim in asset.primitives.iter().filter(|p| !p.is_head) {
                for tri in prim.indices.as_chunks::<3>().0 {
                    let idx = tri.map(|i| i as usize);
                    let [a, b, c] = idx.map(|i| prim.positions[i]);
                    if a.y.max(b.y).max(c.y) > 0.16 {
                        continue;
                    }
                    let normal = (b - a).cross(c - a);
                    if normal.length_squared() < 1e-20 {
                        continue;
                    }
                    // 对比变形后的绕序和随骨骼旋转的原面法线，排除腿部整体旋转的影响。
                    let [(p, u), (q, v), (r, w)] = idx.map(|i| {
                        blend_dual_quats(&dqs, prim.joints[i], prim.weights[i])
                            .transform_point_and_normal(prim.positions[i], normal)
                    });
                    assert!(
                        (q - p).cross(r - p).dot(u + v + w) > 0.0,
                        "flipped at {a:?}"
                    );
                    checked[usize::from(a.x > 0.0)] += 1;
                }
            }
            assert!(checked.iter().all(|&n| n > 0));
        }
    }

    #[test]
    #[ignore]
    fn render_all_poses_contact_sheet() {
        let pose_assets = plugin_repo_root().join("plugins/anime-pose-3d/assets");
        let glb_path = pose_assets.join("anime_female_6head.glb");
        let meta_path = pose_assets.join("anime_female_6head_meta.json");
        let glb = std::fs::read(&glb_path).expect("read glb from misarin2_plugin");
        let meta = std::fs::read(&meta_path).ok();
        let asset = AnimePoseAsset::from_glb_bytes(&glb, meta.as_deref()).expect("parse glb");

        let out_dir = std::env::var("ANIME_POSE_SHEET_DIR").unwrap_or_else(|_| "/tmp".to_string());
        std::fs::create_dir_all(&out_dir).expect("mkdir");

        let cell_w = 320u32;
        let cell_h = 460u32;
        let count = BUILTIN_ANIME_POSES.len() as u32;
        let cols = count.min(4);
        let rows = count.div_ceil(cols);

        for (tag, yaw_off) in [("front", 0.0f32), ("three_quarter", 36.0f32)] {
            let mut sheet = image::RgbaImage::new(cell_w * cols, cell_h * rows);
            for (idx, pose) in BUILTIN_ANIME_POSES.iter().enumerate() {
                let mut params = AnimePoseRenderParams::default();
                params.pose_id = pose.id.to_string();
                params.left_hand = find_builtin_hand_pose(pose.default_left_hand).pose;
                params.right_hand = find_builtin_hand_pose(pose.default_right_hand).pose;
                params.yaw_deg = yaw_off;
                params.pitch_deg = 2.0;
                params.base_distance = 2.95;
                params.target_y = 0.8;
                params.supersample_2x = true;
                let rgba = render_anime_pose_rgba(&asset, &params, cell_w, cell_h);
                let col = (idx as u32) % cols;
                let row = (idx as u32) / cols;
                for y in 0..cell_h {
                    for x in 0..cell_w {
                        let si = ((y * cell_w + x) * 4) as usize;
                        sheet.put_pixel(
                            col * cell_w + x,
                            row * cell_h + y,
                            image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                        );
                    }
                }
            }
            let out_path = format!("{out_dir}/poses_{tag}.png");
            sheet.save(&out_path).expect("save sheet");
            println!("Wrote {out_path}");
        }

        // 手势特写以 A-Pose 左手中指根部为镜头中心。
        let hand_pose = AnimeCustomPose::from_builtin("t_pose");
        let world = asset.evaluate_world_matrices(&hand_pose);
        let focus = asset.bone_world_position(&world, "middle1L").unwrap();
        let h_cols = 5u32;
        let h_rows = 2u32;
        let h_w = 280u32;
        let h_h = 280u32;
        let mut h_sheet = image::RgbaImage::new(h_w * h_cols, h_h * h_rows);
        for (idx, hp) in BUILTIN_ANIME_HAND_POSES.iter().enumerate() {
            let mut params = AnimePoseRenderParams::default();
            params.custom_pose = Some(hand_pose.clone());
            params.left_hand = hp.pose;
            params.right_hand = hp.pose;
            params.yaw_deg = 50.0;
            params.pitch_deg = -4.0;
            params.base_distance = 0.6;
            params.target_x = focus.x;
            params.target_y = focus.y;
            params.target_z = focus.z;
            params.fov_deg = 24.0;
            let rgba = render_anime_pose_rgba(&asset, &params, h_w, h_h);
            let col = (idx as u32) % h_cols;
            let row = (idx as u32) / h_cols;
            for y in 0..h_h {
                for x in 0..h_w {
                    let si = ((y * h_w + x) * 4) as usize;
                    h_sheet.put_pixel(
                        col * h_w + x,
                        row * h_h + y,
                        image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                    );
                }
            }
        }
        let h_out = format!("{out_dir}/hands_presets.png");
        h_sheet.save(&h_out).expect("save hands sheet");
        println!("Wrote {h_out}");
    }

    #[test]
    fn bust_extension_starts_at_the_old_limit_and_caps_at_the_new_preset() {
        let max = find_builtin_bust_preset("exaggerated");
        assert_eq!(max.bust_size, 2.0);
        for (size, large, extra) in [
            (0.55, 0.55, 0.),
            (1., 1., 0.),
            (1.5, 1., 0.5),
            (2., 1., 1.),
            (3., 1., 1.),
        ] {
            let shape = AnimeBodyShapeParams {
                bust_size: size,
                bust_gravity: 1.,
                bust_cleavage: 1.,
                ..Default::default()
            };
            let mut w = HashMap::new();
            populate_body_shape_morph_weights(&shape, &[], Quat::IDENTITY, 0., &mut w);
            assert_eq!(w["body_bust_large"], large);
            assert_eq!(w.get("body_bust_extended").copied().unwrap_or(0.), extra);
            if size >= 1. {
                assert_eq!(w["body_bust_gravity_down"], 1.);
                assert_eq!(w["body_bust_gather"], 1.);
            }
        }
    }

    #[test]
    fn bust_gravity_morphs_follow_chest_world_orientation() {
        // 1. 夸张巨乳直立站姿：垂直重力下垂生效，前后侧向为 0
        let big = AnimeBodyShapeParams {
            bust_size: 1.0,
            bust_gravity: 1.0,
            bust_cleavage: 0.0,
            morph_overrides: HashMap::new(),
        };
        let mut w_stand = HashMap::new();
        populate_body_shape_morph_weights(&big, &[], Quat::IDENTITY, 0.0, &mut w_stand);
        assert!((*w_stand.get("body_bust_large").unwrap_or(&0.0) - 1.0).abs() < 1e-4);
        assert!((*w_stand.get("body_bust_gravity_down").unwrap_or(&0.0) - 1.0).abs() < 1e-4);
        assert!(*w_stand.get("body_bust_gravity_forward").unwrap_or(&0.0) < 1e-4);
        assert!(*w_stand.get("body_bust_gravity_back").unwrap_or(&0.0) < 1e-4);

        // 2. 前倾 60°（绕 +X 旋转 +60°）：重力相对胸腔指向 +Z（前悬激活且总重力权重严格 <= 1.0 不超调）
        let q_bend = Quat::from_rotation_x(60.0f32.to_radians());
        let mut w_bend = HashMap::new();
        populate_body_shape_morph_weights(&big, &[], q_bend, 0.0, &mut w_bend);
        let bend_fwd = *w_bend.get("body_bust_gravity_forward").unwrap_or(&0.0);
        let bend_down = *w_bend.get("body_bust_gravity_down").unwrap_or(&0.0);
        assert!(bend_fwd > 0.55 && (bend_fwd + bend_down) <= 1.001);
        assert!(*w_bend.get("body_bust_gravity_back").unwrap_or(&0.0) < 1e-4);

        // 3. 后仰 35° + 双臂高举：重力压向胸壁并向两侧摊开，同时垂直下垂减弱
        let q_arch = Quat::from_rotation_x((-35.0f32).to_radians());
        let mut w_arch = HashMap::new();
        populate_body_shape_morph_weights(&big, &[], q_arch, 0.9, &mut w_arch);
        assert!(*w_arch.get("body_bust_gravity_back").unwrap_or(&0.0) > 0.50);
        assert!(*w_arch.get("body_bust_gravity_forward").unwrap_or(&0.0) < 1e-4);
        assert!(
            *w_arch.get("body_bust_gravity_down").unwrap_or(&0.0)
                < *w_stand.get("body_bust_gravity_down").unwrap_or(&0.0)
        );

        // 4. 左右侧倾：绕 -Z 旋转让身体向左侧 (+X) 倾斜 -> 激活 side_l；绕 +Z 向右侧 (-X) 倾斜 -> 激活 side_r
        let q_tilt_l = Quat::from_rotation_z((-35.0f32).to_radians());
        let q_tilt_r = Quat::from_rotation_z(35.0f32.to_radians());
        let mut w_tl = HashMap::new();
        let mut w_tr = HashMap::new();
        populate_body_shape_morph_weights(&big, &[], q_tilt_l, 0.0, &mut w_tl);
        populate_body_shape_morph_weights(&big, &[], q_tilt_r, 0.0, &mut w_tr);
        let sl = *w_tl.get("body_bust_gravity_side_l").unwrap_or(&0.0);
        let sr = *w_tr.get("body_bust_gravity_side_r").unwrap_or(&0.0);
        assert!(sl > 0.35 && (sl - sr).abs() < 1e-4);

        // 零重力不应隐式聚拢，前倾抬臂也不应同时触发反方向的校正。
        let mut supported = big.clone();
        supported.bust_gravity = 0.0;
        let mut w = HashMap::new();
        populate_body_shape_morph_weights(&supported, &[], q_bend, 1.0, &mut w);
        assert_eq!(w.len(), 1);
        assert_eq!(w["body_bust_large"], 1.0);
        w.clear();
        populate_body_shape_morph_weights(&big, &[], q_bend, 1.0, &mut w);
        assert!(!w.contains_key("body_bust_gravity_back"));

        // 5. 平胸几乎不受重力影响
        let flat = AnimeBodyShapeParams {
            bust_size: -1.0,
            bust_gravity: 1.0,
            bust_cleavage: 0.0,
            morph_overrides: HashMap::new(),
        };
        let mut w_flat = HashMap::new();
        populate_body_shape_morph_weights(&flat, &[], q_bend, 0.0, &mut w_flat);
        assert!((*w_flat.get("body_bust_small").unwrap_or(&0.0) - 1.0).abs() < 1e-4);
        assert!(*w_flat.get("body_bust_gravity_forward").unwrap_or(&0.0) < 1e-4);
    }

    fn fixture_asset() -> Option<AnimePoseAsset> {
        let pose_assets = plugin_repo_root().join("plugins/anime-pose-3d/assets");
        let glb_path = pose_assets.join("anime_female_6head.glb");
        if !glb_path.is_file() {
            return None;
        }
        let meta_path = pose_assets.join("anime_female_6head_meta.json");
        let glb = std::fs::read(&glb_path).expect("read glb");
        let meta = std::fs::read(&meta_path).expect("read meta");
        Some(AnimePoseAsset::from_glb_bytes(&glb, Some(&meta)).expect("parse glb"))
    }

    #[test]
    fn custom_body_morph_overrides_and_glb_bust_morphs_load() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        assert_eq!(asset.morph_count(), 56);
        assert_eq!(
            asset
                .primitives
                .iter()
                .find(|p| p.is_head)
                .unwrap()
                .morphs
                .keys()
                .filter(|k| k.starts_with("vd_"))
                .count(),
            45
        );
        assert_eq!(BUILTIN_ANIME_BUST_PRESETS.len(), 6);

        assert_eq!(find_builtin_bust_preset("full").bust_size, 0.55);
        let body = asset
            .primitives
            .iter()
            .find(|p| !p.body_surface.vertices.is_empty())
            .unwrap();
        assert!(!body.body_surface.triangles.is_empty());
        assert_eq!(
            body.morphs
                .keys()
                .filter(|k| k.starts_with("body_bust_"))
                .count(),
            10
        );
        // 满档聚拢与下垂同时启用时，中线两侧的顶点必须仍在各自一侧。
        for &(i, _, _) in &body.body_surface.vertices {
            let x = body.positions[i].x;
            if x.abs() > 1e-5 {
                let end = x
                    + body.morphs["body_bust_large"].positions[i].x
                    + body.morphs["body_bust_extended"].positions[i].x
                    + body.morphs["body_bust_gravity_down"].positions[i].x
                    + body.morphs["body_bust_gather"].positions[i].x;
                assert!(end * x > 0.0, "crossed midline at vertex {i}");
            }
        }
    }

    #[test]
    fn extended_bust_grows_in_width_and_depth_without_flipping_faces() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
        let extra = &body.morphs["body_bust_extended"].positions;
        let large = &body.morphs["body_bust_large"].positions;
        // 比较同一组顶点在 0、1、2 档的实际轮廓，而非单个顶点的位移峰值。
        let mut standard = Vec3::ZERO;
        let mut full = Vec3::ZERO;
        let mut extended = Vec3::ZERO;
        for ((&p, &base), &d) in body.positions.iter().zip(large).zip(extra) {
            if base.length_squared() <= 1e-12 {
                assert_eq!(d, Vec3::ZERO);
                continue;
            }
            standard = standard.max(p);
            full = full.max(p + base);
            extended = extended.max(p + base + d);
        }
        let growth = extended - full;
        assert!(growth.x > 0.04 && growth.z > 0.02);
        assert!(growth.z < growth.x && growth.z <= full.z - standard.z);

        // 检查所有重力方向和两端校正组合，扩展前后同一三角面朝向应一致。
        for direction in ["down", "forward", "back", "side_l", "side_r"] {
            let gravity = &body.morphs[&format!("body_bust_gravity_{direction}")].positions;
            for key in ["body_bust_gather", "body_bust_spread"] {
                let adjust = &body.morphs[key].positions;
                let base = |i: usize| body.positions[i] + large[i] + gravity[i] + adjust[i];
                for &[a, b, c] in &body.body_surface.triangles {
                    if [a, b, c].iter().all(|&i| extra[i] == Vec3::ZERO) {
                        continue;
                    }
                    let ab = base(b) - base(a);
                    let ac = base(c) - base(a);
                    let before = ab.cross(ac);
                    let after = (ab + extra[b] - extra[a]).cross(ac + extra[c] - extra[a]);
                    assert!(before.dot(after) > 0., "{direction} + {key} at {a}");
                }
            }
        }
    }

    #[test]
    fn custom_body_surface_updates_shading_and_outline_from_world_positions() {
        let positions = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let morphs = HashMap::from([(
            "morph_body_waist".to_owned(),
            MorphTargetData {
                positions: vec![Vec3::ZERO, Vec3::ZERO, Vec3::Z],
                normals: vec![Vec3::ZERO; 3],
            },
        )]);
        let surface = BodySurface::new(&positions, &[0, 1, 2], &morphs);
        let mut verts = positions.map(|world_pos| TransformedVert {
            world_pos,
            world_normal: Vec3::Z,
            view_pos: Vec3::ZERO,
            ndc_xy: Vec2::ZERO,
            inv_w: 1.,
            depth: 0.,
            uv: Vec2::ZERO,
            head_norm_pos: Vec3::ZERO,
            head_mask: 0.,
        });
        verts[2].world_pos += Vec3::Z;
        let mut outline = [Vec3::ZERO; 3];
        surface.update(&mut verts, &mut outline);
        let expected = (Vec3::Z - Vec3::Y).normalize();
        for (v, n) in verts.iter().zip(outline) {
            assert!(v.world_normal.distance(expected) < 1e-6);
            assert_eq!(v.world_normal, n);
        }
    }

    #[test]
    fn waist_size_loads_and_drives_both_body_targets() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let specs = asset.extra_body_morph_specs();
        let waist = specs.iter().find(|s| s.id == "waist_size").unwrap();
        assert_eq!(waist.category, "waist");
        assert_eq!((waist.min, waist.default_value, waist.max), (-1., 0., 1.));
        let slim = "body_waist_slim";
        let wide = "body_waist_wide";
        assert_eq!(waist.negative_morph.as_deref(), Some(slim));
        assert_eq!(waist.positive_morph.as_deref(), Some(wide));
        assert!(!specs.iter().any(|s| s.id == slim || s.id == wide));

        let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
        let mut covered = vec![false; body.positions.len()];
        for &(i, _, _) in &body.body_surface.vertices {
            covered[i] = true;
        }
        for key in [slim, wide] {
            let target = &body.morphs[key];
            assert!(target.normals.iter().any(|n| n.length() > 0.01));
            assert!(target.positions.iter().any(|p| p.length() > 0.01));
            for (i, delta) in target.positions.iter().enumerate() {
                if delta.length_squared() > 1e-12 {
                    assert!(covered[i], "{key} vertex {i} missing from normal update");
                }
            }
        }
        for value in [-1.0_f32, -0.5, 0., 0.5, 1.] {
            let mut shape = AnimeBodyShapeParams::default();
            shape.morph_overrides.insert(waist.id.clone(), value);
            let mut weights = HashMap::new();
            populate_body_shape_morph_weights(&shape, specs, Quat::IDENTITY, 0., &mut weights);
            assert_eq!(weights.get(slim).copied().unwrap_or(0.), (-value).max(0.));
            assert_eq!(weights.get(wide).copied().unwrap_or(0.), value.max(0.));
        }
    }

    #[test]
    fn hip_width_changes_only_lateral_positions_and_preserves_waist_mesh_orientation() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let specs = asset.extra_body_morph_specs();
        let hip = specs.iter().find(|s| s.id == "hip_width").unwrap();
        assert_eq!((hip.min, hip.default_value, hip.max), (-1., -0.6, 1.));
        let narrow = hip.negative_morph.as_deref().unwrap();
        let wide = hip.positive_morph.as_deref().unwrap();
        assert!(!specs.iter().any(|s| s.id == narrow || s.id == wide));
        let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
        let mut covered = vec![false; body.positions.len()];
        for &(i, _, _) in &body.body_surface.vertices {
            covered[i] = true;
        }
        for (key, scale) in [(narrow, -0.20), (wide, 0.12)] {
            let delta = &body.morphs[key].positions;
            let mut peak = 0.0_f32;
            for (i, (&p, &d)) in body.positions.iter().zip(delta).enumerate() {
                if d.length_squared() <= 1e-12 {
                    continue;
                }
                assert!(covered[i], "missing normal update for vertex {i}");
                assert_eq!((d.y, d.z), (0., 0.));
                assert!(d.x * scale * p.x > 0.);
                assert!((0.45..1.05).contains(&p.y) && p.x.abs() < 0.19);
                peak = peak.max(d.x.abs());
            }
            assert!((peak - 0.176 * scale.abs()).abs() < 0.001);

            // 腰围和臀宽同时拉到端点，交界处的三角形也不能翻面。
            for waist in ["body_waist_slim", "body_waist_wide"] {
                let base = |i| body.positions[i] + body.morphs[waist].positions[i];
                for &[a, b, c] in &body.body_surface.triangles {
                    if [a, b, c].iter().all(|&i| delta[i] == Vec3::ZERO) {
                        continue;
                    }
                    let ab = base(b) - base(a);
                    let ac = base(c) - base(a);
                    let deformed = (ab + delta[b] - delta[a]).cross(ac + delta[c] - delta[a]);
                    assert!(ab.cross(ac).dot(deformed) > 0., "{waist} + {key} at {a}");
                }
            }
        }
    }

    #[test]
    fn thigh_and_calf_thickness_are_independent_and_preserve_leg_geometry() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let body = asset.primitives.iter().find(|p| !p.is_head).unwrap();
        let joint_y = |name| {
            let i = asset.find_node_index(name).unwrap();
            asset.node_neutral_world_pos(i).y
        };
        let knee = joint_y("lowerLegL");
        let ankle = joint_y("footL");
        let specs = asset.extra_body_morph_specs();
        let spec = |id: &str| specs.iter().find(|s| s.id == id).unwrap();
        let targets = |id: &str| {
            let s = spec(id);
            [
                s.negative_morph.as_deref().unwrap(),
                s.positive_morph.as_deref().unwrap(),
            ]
        };
        for (id, range) in [
            ("thigh_thickness", knee..0.89),
            ("calf_thickness", ankle..knee),
        ] {
            let s = spec(id);
            assert_eq!((s.min, s.default_value, s.max), (-1., 0., 1.));
            for key in targets(id) {
                let mut peak = Vec3::ZERO;
                for (&p, &d) in body.positions.iter().zip(&body.morphs[key].positions) {
                    if d != Vec3::ZERO {
                        assert!(range.contains(&p.y), "{key} outside leg segment at {p:?}");
                        assert_eq!(d.y, 0.);
                        peak = peak.max(d.abs());
                    }
                }
                assert!(peak.x > 0.005 && peak.z > 0.005, "{key}: {peak:?}");
            }
        }

        // 三个滑块的所有端点组合都须保留腿间隙和三角面朝向。
        for hip in targets("hip_width") {
            for thigh in targets("thigh_thickness") {
                for calf in targets("calf_thickness") {
                    let mut posed = body.positions.clone();
                    for key in [hip, thigh, calf] {
                        for (p, &d) in posed.iter_mut().zip(&body.morphs[key].positions) {
                            *p += d;
                        }
                    }
                    for (p, q) in body.positions.iter().zip(&posed) {
                        if p.x.abs() > 1e-5 {
                            assert!(p.x * q.x > 0., "{hip}/{thigh}/{calf} at {p:?}");
                        }
                    }
                    for &[a, b, c] in &body.body_surface.triangles {
                        let p = body.positions[a];
                        let normal = (body.positions[b] - p).cross(body.positions[c] - p);
                        let after = (posed[b] - posed[a]).cross(posed[c] - posed[a]);
                        if normal.length_squared() > 1e-18 {
                            assert!(normal.dot(after) > 0., "{hip}/{thigh}/{calf} at {a}: {p:?}");
                        }
                    }
                }
            }
        }
    }

    // 体型对照图通过躯干联动生成前倾、后仰样本。
    #[derive(Clone, Copy, PartialEq)]
    enum TorsoPose {
        Stand,
        ArmsOut,
        Bend,
        Arch,
    }

    impl TorsoPose {
        fn build(self) -> AnimeCustomPose {
            let amount = match self {
                Self::Stand => return AnimeCustomPose::from_builtin("stand_natural"),
                Self::ArmsOut => return AnimeCustomPose::from_builtin("t_pose"),
                Self::Bend => -1.0,
                Self::Arch => 1.0,
            };
            let base = AnimeCustomPose::from_builtin("t_pose");
            let mut pose = AnimeCustomPose::default();
            crate::anime_pose_ik::apply_torso_arch(&mut pose, &base, amount);
            pose
        }
    }

    #[test]
    #[ignore]
    fn render_waist_and_torso_contact_sheet() {
        use TorsoPose::*;
        let Some(mut asset) = fixture_asset() else {
            return;
        };
        let dir = std::env::var("ANIME_POSE_SHEET_DIR").unwrap_or_else(|_| "/tmp".into());
        std::fs::create_dir_all(&dir).unwrap();
        let hips = asset.hips_node_index.unwrap();
        let rest = asset.nodes[hips].rest_translation;
        let inv = asset.nodes[hips].neutral_parent_world_quat_inv;
        // 仅在对照图中抬起双臂，以便 90° 检查完整腰背轮廓。
        let arms = [
            asset.upper_arm_l_node_index.unwrap(),
            asset.upper_arm_r_node_index.unwrap(),
        ];
        let neutral = arms.map(|i| asset.nodes[i].neutral_rotation);
        // 每列依次指定姿势、腰围、胸围和重力，各行使用相同的相机角度。
        let mut sheet = |name: &str, cases: &[(TorsoPose, f32, f32, f32)], views: &[f32]| {
            let (w, h) = (336, 420);
            let mut grid = image::RgbaImage::new(w * cases.len() as u32, h * views.len() as u32);
            for (col, &(pose, waist, bust, gravity)) in cases.iter().enumerate() {
                let (target_y, tz) = match pose {
                    Bend => (0.87, 0.13),
                    Arch => (1.04, 0.04),
                    _ => (1.015, 0.08),
                };
                asset.nodes[hips].rest_translation = rest - inv * Vec3::Z * tz;
                for (j, i) in arms.into_iter().enumerate() {
                    let node = &mut asset.nodes[i];
                    node.neutral_rotation = if pose == ArmsOut {
                        let angle = if j == 0 { 0.5 } else { -0.5 };
                        node.neutral_parent_world_quat_inv
                            * Quat::from_rotation_z(angle)
                            * node.neutral_parent_world_quat
                            * node.rest_rotation
                    } else {
                        neutral[j]
                    };
                }
                for (row, &yaw_deg) in views.iter().enumerate() {
                    let params = AnimePoseRenderParams {
                        custom_pose: Some(pose.build()),
                        yaw_deg,
                        pitch_deg: if pose == Bend && yaw_deg == 38. {
                            24.
                        } else {
                            0.
                        },
                        base_distance: if pose == Bend { 1.50 } else { 1.32 },
                        target_y,
                        fov_deg: 22.,
                        supersample_2x: true,
                        body_shape: AnimeBodyShapeParams {
                            bust_size: bust,
                            bust_gravity: gravity,
                            morph_overrides: HashMap::from([("waist_size".into(), waist)]),
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let rgba = render_anime_pose_rgba(&asset, &params, w, h);
                    let tile = image::RgbaImage::from_raw(w, h, rgba).unwrap();
                    image::imageops::replace(
                        &mut grid,
                        &tile,
                        (w * col as u32).into(),
                        (h * row as u32).into(),
                    );
                }
            }
            let path = format!("{dir}/{name}.png");
            grid.save(&path).unwrap();
            println!("Wrote {path}");
        };
        sheet(
            "waist_and_torso_comparison",
            &[-1., -0.5, 0., 0.5, 1.].map(|v| (ArmsOut, v, 0., 0.)),
            &[0., 38., 90., 180.],
        );
        sheet(
            "waist_poses_and_combinations",
            &[
                (Stand, -1., -1., 0.),
                (Stand, -1., 1., 0.),
                (Stand, 1., 1., 1.),
                (Bend, -1., 1., 1.),
                (Bend, 1., 1., 1.),
                (Arch, -1., 1., 1.),
                (Arch, 1., 1., 1.),
            ],
            &[0., 38., 90.],
        );
    }

    #[test]
    #[ignore]
    fn render_bust_and_gravity_contact_sheet() {
        let Some(asset) = fixture_asset() else {
            return;
        };

        let out_dir = std::env::var("ANIME_POSE_SHEET_DIR").unwrap_or_else(|_| "/tmp".to_string());
        std::fs::create_dir_all(&out_dir).expect("mkdir");

        // 图 1：各档胸围对比（第 1 行正面、第 2 行侧前方、第 3 行聚拢/外扩对比）
        let cw = 320u32;
        let ch = 360u32;
        let mut sheet1 =
            image::RgbaImage::new(cw * BUILTIN_ANIME_BUST_PRESETS.len() as u32, ch * 3);
        let row_cfgs: Vec<(f32, f32, Option<f32>)> = vec![
            (0.0, 2.0, None),  // 行0：正面
            (52.0, 2.0, None), // 行1：侧面 3/4（最直观展示前凸与水滴轮廓）
        ];
        for (row_idx, (yaw, pitch, _)) in row_cfgs.iter().enumerate() {
            for (col_idx, preset) in BUILTIN_ANIME_BUST_PRESETS.iter().enumerate() {
                let mut params = AnimePoseRenderParams::default();
                params.supersample_2x = true;
                params.pose_id = "stand_natural".to_string();
                params.yaw_deg = *yaw;
                params.pitch_deg = *pitch;
                params.base_distance = 1.48;
                params.target_y = 1.15;
                params.body_shape = AnimeBodyShapeParams {
                    bust_size: preset.bust_size,
                    bust_gravity: preset.bust_gravity,
                    bust_cleavage: preset.bust_cleavage,
                    morph_overrides: HashMap::new(),
                };
                let rgba = render_anime_pose_rgba(&asset, &params, cw, ch);
                for y in 0..ch {
                    for x in 0..cw {
                        let si = ((y * cw + x) * 4) as usize;
                        sheet1.put_pixel(
                            col_idx as u32 * cw + x,
                            row_idx as u32 * ch + y,
                            image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                        );
                    }
                }
            }
        }
        // 行2：原最大档的外扩、居中、聚拢、两端重力与新最大档。
        let row2_variants: [(f32, f32, f32, f32); 6] = [
            (1.0, 0.80, -1.0, 0.0), // 外扩正面
            (1.0, 0.80, 0.0, 0.0),  // 中性正面
            (1.0, 0.80, 1.0, 0.0),  // 聚拢正面
            (1.0, 0.0, 0.0, 56.0),  // 塑形无下垂侧面
            (1.0, 1.0, 0.0, 56.0),  // 自然水球垂坠侧面
            (2.0, 1.0, 0.0, 56.0),  // 扩展上限
        ];
        for (col_idx, (bs, bg, bc, yaw)) in row2_variants.iter().enumerate() {
            let mut params = AnimePoseRenderParams::default();
            params.supersample_2x = true;
            params.pose_id = "stand_natural".to_string();
            params.yaw_deg = *yaw;
            params.pitch_deg = 2.0;
            params.base_distance = 1.48;
            params.target_y = 1.15;
            params.body_shape = AnimeBodyShapeParams {
                bust_size: *bs,
                bust_gravity: *bg,
                bust_cleavage: *bc,
                morph_overrides: HashMap::new(),
            };
            let rgba = render_anime_pose_rgba(&asset, &params, cw, ch);
            for y in 0..ch {
                for x in 0..cw {
                    let si = ((y * cw + x) * 4) as usize;
                    sheet1.put_pixel(
                        col_idx as u32 * cw + x,
                        2 * ch + y,
                        image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                    );
                }
            }
        }
        let p1 = format!("{out_dir}/bust_presets_and_shapes.png");
        sheet1.save(&p1).expect("save sheet1");
        println!("Wrote {p1}");

        use TorsoPose::*;
        // 图 2：前倾与后仰时的重力对比（4 列 × 2 行）
        // 行0: 侧面 62°（看悬垂下挂/压平轮廓）；行1: 3/4 前侧 24°（看立体光影、乳沟与外摊）
        let gw = 360u32;
        let gh = 420u32;
        let mut sheet2 = image::RgbaImage::new(gw * 4, gh * 2);
        let grav_cols: [(TorsoPose, f32, f32); 4] = [
            (Bend, 0.0, 1.04),
            (Bend, 1.0, 1.04),
            (Arch, 0.0, 1.16),
            (Arch, 1.0, 1.16),
        ];
        for (row_idx, yaw) in [64.0f32, 22.0f32].iter().enumerate() {
            for (col_idx, (pose, grav, ty)) in grav_cols.iter().enumerate() {
                let mut params = AnimePoseRenderParams::default();
                params.supersample_2x = true;
                params.custom_pose = Some(pose.build());
                params.yaw_deg = *yaw;
                params.pitch_deg = 2.0;
                params.base_distance = 1.85;
                params.target_y = *ty;
                params.body_shape = AnimeBodyShapeParams {
                    bust_size: 1.0,
                    bust_gravity: *grav,
                    bust_cleavage: 0.0,
                    morph_overrides: HashMap::new(),
                };
                let rgba = render_anime_pose_rgba(&asset, &params, gw, gh);
                for y in 0..gh {
                    for x in 0..gw {
                        let si = ((y * gw + x) * 4) as usize;
                        sheet2.put_pixel(
                            col_idx as u32 * gw + x,
                            row_idx as u32 * gh + y,
                            image::Rgba([rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]]),
                        );
                    }
                }
            }
        }
        let p2 = format!("{out_dir}/bust_gravity_poses.png");
        sheet2.save(&p2).expect("save sheet2");
        println!("Wrote {p2}");

        // 近景将人偶移到镜头轴上，避免深俯身时画面裁掉前缘。
        let mut model = asset;
        let hips = model.hips_node_index.unwrap();
        let rest = model.nodes[hips].rest_translation;
        let parent_inv = model.nodes[hips].neutral_parent_world_quat_inv;
        let tile = 384;
        let mut profiles = image::RgbaImage::new(tile * 4, tile * 5);
        let chest = model.chest_node_index.unwrap();
        let rest_chest = model.nodes[chest].neutral_rotation;
        let chest_inv = model.nodes[chest].neutral_parent_world_quat_inv;
        let cases = [
            (Stand, 0.55, 0.72, 0., 68.),
            (Stand, 1., 0., 0., 68.),
            (Stand, 1., 0.65, 0., 68.),
            (Stand, 1., 1., 0., 68.),
            (Stand, -1., 1., 0., 90.),
            (Stand, 0., 0.6, 0., 90.),
            (Stand, 1., 0., 0., 90.),
            (Stand, 1., 1., 0., 90.),
            (Bend, 1., 0., 0., 68.),
            (Bend, 1., 1., 0., 68.),
            (Bend, 1., 1., 0., 26.),
            (Arch, 1., 1., 0., 56.),
            (Stand, 1., 1., -1., 0.),
            (Stand, 1., 1., 0., 0.),
            (Stand, 1., 1., 1., 0.),
            (Arch, 1., 1., 0., 0.),
            (Stand, 1., 0., 0., 0.),
            (Stand, 1., 1., 0., 0.),
            (Stand, 1., 0., 0., 0.),
            (Stand, 1., 1., 0., 0.),
        ];
        for (i, (pose, size, gravity, cleavage, yaw)) in cases.into_iter().enumerate() {
            // 最后一行直接旋转胸骨，不向公开姿势列表添加诊断用姿势。
            let roll: f32 = match i {
                16 | 17 => -28.,
                18 | 19 => 28.,
                _ => 0.,
            };
            model.nodes[chest].neutral_rotation = chest_inv
                * Quat::from_rotation_z(roll.to_radians())
                * chest_inv.conjugate()
                * rest_chest;
            let (ty, tz) = match pose {
                Bend => (0.88, 0.34),
                Arch => (1.17, 0.02),
                _ => (1.13, 0.12),
            };
            model.nodes[hips].rest_translation = rest - parent_inv * Vec3::Z * tz;
            let params = AnimePoseRenderParams {
                custom_pose: Some(pose.build()),
                yaw_deg: yaw,
                pitch_deg: 0.,
                base_distance: 1.08,
                target_y: ty,
                fov_deg: 21.,
                supersample_2x: true,
                body_shape: AnimeBodyShapeParams {
                    bust_size: size,
                    bust_gravity: gravity,
                    bust_cleavage: cleavage,
                    ..Default::default()
                },
                ..Default::default()
            };
            let rgba = render_anime_pose_rgba(&model, &params, tile, tile);
            let view = image::RgbaImage::from_raw(tile, tile, rgba).unwrap();
            let col = i as u32 % 4;
            let row = i as u32 / 4;
            image::imageops::replace(
                &mut profiles,
                &view,
                (tile * col).into(),
                (tile * row).into(),
            );
        }
        let p3 = format!("{out_dir}/bust_closeup_profiles.png");
        profiles.save(&p3).expect("save profiles");
        println!("Wrote {p3}");
    }

    #[test]
    fn anatomical_bone_quat_and_euler_roundtrip_all_19_bones() {
        assert_eq!(ANIME_POSE_BONE_NAMES.len(), 19);
        assert_eq!(ANIME_BONE_DOF_SPECS.len(), 19);
        for (idx, spec) in ANIME_BONE_DOF_SPECS.iter().enumerate() {
            assert_eq!(spec.index, idx);
            assert_eq!(spec.name, ANIME_POSE_BONE_NAMES[idx]);
        }

        // 1. 验证所有内置姿势中各关节四元数 <-> 欧拉角严格互逆
        for builtin in BUILTIN_ANIME_POSES {
            let cp = AnimeCustomPose::from_builtin(builtin.id);
            for &(name, angles) in builtin.rotations {
                assert_eq!(cp.get_bone(name), angles, "{} {name}", builtin.id);
            }
            for (idx, &bname) in ANIME_POSE_BONE_NAMES.iter().enumerate() {
                let degs = cp.bone_eulers[idx];
                let q = anatomical_bone_quat(bname, degs);
                let recovered = quat_to_anatomical_bone_degs(bname, q);
                let q_rec = anatomical_bone_quat(bname, recovered);
                let chord_err = (q - q_rec).length().min((q + q_rec).length());
                assert!(
                    chord_err < 1e-4,
                    "pose={} bone={} degs={:?} recovered={:?} chord_err={}",
                    builtin.id,
                    bname,
                    degs,
                    recovered,
                    chord_err
                );
            }
        }

        // 2. 重点测试超过 ±90° 外展角（Cardan 第二分支）的左右大臂、1-DOF 膝关节、2-DOF 肘关节与全 3 轴骨盆
        let edge_cases: &[(&str, [f32; 3])] = &[
            ("hips", [-62.0, -148.0, 44.0]),
            ("hips", [54.0, 165.0, -38.0]),
            ("upperArmL", [-25.0, 35.0, 142.0]),
            ("upperArmR", [-25.0, -35.0, -142.0]),
            ("lowerArmL", [-128.0, 64.0, 0.0]),
            ("lowerArmR", [-95.0, -72.0, 0.0]),
            ("lowerLegL", [132.0, 0.0, 0.0]),
            ("lowerLegR", [78.0, 0.0, 0.0]),
            ("head", [-32.0, 58.0, -24.0]),
        ];
        for &(bname, degs) in edge_cases {
            let q = anatomical_bone_quat(bname, degs);
            let rec = quat_to_anatomical_bone_degs(bname, q);
            let q2 = anatomical_bone_quat(bname, rec);
            let chord_err = (q - q2).length().min((q + q2).length());
            assert!(
                chord_err < 1e-4,
                "edge roundtrip failed on {}: {:?} -> {:?} (chord_err={})",
                bname,
                degs,
                rec,
                chord_err
            );
        }
    }

    #[test]
    fn custom_pose_matches_builtin_render_and_studio_overlay_is_isolated() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let cp = AnimeCustomPose::from_builtin("t_pose");
        let mut p_builtin = AnimePoseRenderParams::default();
        p_builtin.pose_id = "t_pose".to_string();
        p_builtin.left_hand = cp.left_hand;
        p_builtin.right_hand = cp.right_hand;

        let mut p_custom = p_builtin.clone();
        p_custom.pose_id = "stand_natural".to_string();
        p_custom.custom_pose = Some(cp.clone());

        let img_builtin = render_anime_pose_rgba(&asset, &p_builtin, 128, 160);
        let img_custom = render_anime_pose_rgba(&asset, &p_custom, 128, 160);
        assert_eq!(img_builtin, img_custom);

        // Studio 叠影：宽画幅参考图在竖视口中上下留白不污染人偶，中间区域按 opacity 叠加
        let ref_img = vec![255u8; 32 * 8 * 4]; // 4:1 纯白不透明条
        let gizmo = crate::anime_pose_ik::build_pose_gizmo_overlay(
            &asset,
            &p_custom,
            &cp,
            Some(6),
            None,
            128,
            160,
        );
        let studio = render_anime_pose_studio_rgba(
            &asset,
            &p_custom,
            128,
            160,
            Some((&ref_img, 32, 8, 0.5)),
            Some(&gizmo),
        );
        assert_eq!(studio.len(), img_custom.len());
        // 顶部留白第 2 行未被叠影覆盖
        assert_eq!(&studio[0..16], &img_custom[0..16]);
        assert_ne!(studio, img_custom);
    }

    #[test]
    fn pose_scene3d_body_asset_updates_mesh_bones_and_head_info() {
        let pose_assets = plugin_repo_root().join("plugins/anime-pose-3d/assets");
        let glb_path = pose_assets.join("anime_female_6head.glb");
        if !glb_path.is_file() {
            return;
        }
        let meta_path = pose_assets.join("anime_female_6head_meta.json");
        let glb = std::fs::read(&glb_path).unwrap();
        let meta = std::fs::read(&meta_path).unwrap();
        let pose_asset = AnimePoseAsset::from_glb_bytes(&glb, Some(&meta)).unwrap();
        let base_scene = crate::scene3d::Scene3dAsset::from_glb_bytes(&glb, Some(&meta)).unwrap();

        let mut turned = AnimeCustomPose::default();
        turned.set_bone("hips", [0.0, -132.0, 0.0]);
        turned.set_bone("spine", [0.0, 22.0, 0.0]);
        turned.set_bone("chest", [0.0, 30.0, 0.0]);
        turned.set_bone("neck", [0.0, 24.0, 0.0]);
        turned.set_bone("head", [0.0, 38.0, 0.0]);
        let posed_scene = pose_asset.pose_scene3d_body_asset(
            &base_scene,
            &turned,
            &AnimeBodyShapeParams::default(),
        );

        assert_eq!(posed_scene.normalize_center, base_scene.normalize_center);
        assert_eq!(posed_scene.normalize_scale, base_scene.normalize_scale);
        assert!(posed_scene.bone_transform("head").is_some());
        assert!(posed_scene.bone_transform("neck").is_some());
        assert!(posed_scene.bone_transform("necksocket").is_some());
        // 骨盆背转 -132°，躯干与头颈转向镜头，最终头部距正前方约 -18°。
        let hips_posed = posed_scene.bone_transform("hips").unwrap();
        let hips_base = base_scene.bone_transform("hips").unwrap();
        let hips_fwd_posed = hips_posed.transform_vector3(Vec3::Z).normalize();
        let hips_fwd_base = hips_base.transform_vector3(Vec3::Z).normalize();
        assert!(
            hips_fwd_posed.dot(hips_fwd_base) < -0.3,
            "hips forward did not turn away: {:?} vs {:?}",
            hips_fwd_posed,
            hips_fwd_base
        );
        assert!(
            posed_scene.head_info.forward.x.abs() > 0.25
                && posed_scene
                    .head_info
                    .forward
                    .dot(base_scene.head_info.forward)
                    < 0.97,
            "head forward did not rotate: {:?} vs {:?}",
            posed_scene.head_info.forward,
            base_scene.head_info.forward
        );
    }
    fn build_box_primitive(center: Vec3, half_ext: Vec3, is_head: bool) -> AnimePrimitive {
        let faces: [(Vec3, Vec3, Vec3); 6] = [
            (Vec3::Z, Vec3::X, Vec3::Y),   // +Z front
            (-Vec3::Z, -Vec3::X, Vec3::Y), // -Z back
            (Vec3::X, -Vec3::Z, Vec3::Y),  // +X right
            (-Vec3::X, Vec3::Z, Vec3::Y),  // -X left
            (Vec3::Y, Vec3::X, -Vec3::Z),  // +Y top
            (-Vec3::Y, Vec3::X, Vec3::Z),  // -Y bottom
        ];
        let mut positions = Vec::with_capacity(24);
        let mut normals = Vec::with_capacity(24);
        let mut uvs = Vec::with_capacity(24);
        let mut smooth_normals = Vec::with_capacity(24);
        let mut outline_masks = Vec::with_capacity(24);
        let mut joints = Vec::with_capacity(24);
        let mut weights = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);

        for (n, u, v) in faces {
            let base = positions.len() as u32;
            let f_center = center + n * half_ext;
            let du = u * half_ext;
            let dv = v * half_ext;
            let corners = [
                f_center - du - dv,
                f_center + du - dv,
                f_center + du + dv,
                f_center - du + dv,
            ];
            let fuvs = [
                Vec2::new(0.0, 1.0),
                Vec2::new(1.0, 1.0),
                Vec2::new(1.0, 0.0),
                Vec2::new(0.0, 0.0),
            ];
            for (c, uv) in corners.into_iter().zip(fuvs) {
                positions.push(c);
                normals.push(n);
                uvs.push(uv);
                smooth_normals.push((c - center).normalize_or_zero());
                outline_masks.push(1.0);
                joints.push([0, 0, 0, 0]);
                weights.push([1.0, 0.0, 0.0, 0.0]);
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        AnimePrimitive {
            is_head,
            texture_index: None,
            positions,
            normals,
            uvs,
            smooth_normals,
            outline_masks,
            joints,
            weights,
            indices,
            morphs: HashMap::new(),
            body_surface: BodySurface::default(),
        }
    }

    fn build_sphere_primitive(
        center: Vec3,
        radius: f32,
        stacks: u32,
        slices: u32,
    ) -> AnimePrimitive {
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut smooth_normals = Vec::new();
        let mut outline_masks = Vec::new();
        let mut joints = Vec::new();
        let mut weights = Vec::new();
        let mut indices = Vec::new();

        for i in 0..=stacks {
            let v = i as f32 / stacks as f32;
            let phi = v * PI;
            let sp = phi.sin();
            let cp = phi.cos();
            for j in 0..=slices {
                let u = j as f32 / slices as f32;
                let theta = u * 2.0 * PI;
                let n = Vec3::new(sp * theta.sin(), cp, sp * theta.cos()).normalize();
                positions.push(center + n * radius);
                normals.push(n);
                uvs.push(Vec2::new(u, v));
                smooth_normals.push(n);
                outline_masks.push(1.0);
                joints.push([0, 0, 0, 0]);
                weights.push([1.0, 0.0, 0.0, 0.0]);
            }
        }
        let stride = slices + 1;
        for i in 0..stacks {
            for j in 0..slices {
                let a = i * stride + j;
                let b = (i + 1) * stride + j;
                let c = (i + 1) * stride + (j + 1);
                let d = i * stride + (j + 1);
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }

        AnimePrimitive {
            is_head: false,
            texture_index: None,
            positions,
            normals,
            uvs,
            smooth_normals,
            outline_masks,
            joints,
            weights,
            indices,
            morphs: HashMap::new(),
            body_surface: BodySurface::default(),
        }
    }

    fn build_procedural_pose_asset(with_occluder: bool) -> AnimePoseAsset {
        let mut primitives = vec![build_box_primitive(
            Vec3::new(0.0, 0.86, 0.0),
            Vec3::new(0.45, 0.45, 0.08),
            false,
        )];
        if with_occluder {
            // 位于受光板右前上方，在 Studio(az=25°, el=25°) 光照下会在受光板中左下方投射清晰自阴影
            primitives.push(build_box_primitive(
                Vec3::new(0.14, 1.00, 0.36),
                Vec3::new(0.12, 0.12, 0.12),
                false,
            ));
            // 左侧光滑球体用于验证曲面二分与 LineArt 2/3 阶明暗
            primitives.push(build_sphere_primitive(
                Vec3::new(-0.34, 0.86, 0.24),
                0.18,
                16,
                24,
            ));
        }
        AnimePoseAsset {
            primitives,
            textures: Vec::new(),
            nodes: Vec::new(),
            node_order: Vec::new(),
            skin_joints: Vec::new(),
            inverse_bind_matrices: Vec::new(),
            head_node_index: None,
            hips_node_index: None,
            chest_node_index: None,
            chest_rest_world_quat: Quat::IDENTITY,
            upper_arm_l_node_index: None,
            upper_arm_r_node_index: None,
            lower_arm_l_node_index: None,
            lower_arm_r_node_index: None,
            use_grid_6x7: false,
            discovered_body_morphs: Vec::new(),
            foot_sole_samples: Vec::new(),
            meta: AnimeModelMeta::default(),
            face_sdf: vec![0.5; 4],
            face_sdf_size: 2,
        }
    }

    #[test]
    fn stylized_params_serde_backward_compat_and_defaults() {
        let legacy_json = r#"{"pose_id":"stand_natural","render_mode":"Cel"}"#;
        let params: AnimePoseRenderParams =
            serde_json::from_str(legacy_json).expect("legacy json deserializes");
        assert_eq!(
            params.stylized_params(),
            crate::stylized_shading::StylizedShadingParams::default()
        );
        assert!((params.notan_threshold - 0.35).abs() < 1e-6);
        assert!((params.line_width - 1.5).abs() < 1e-6);
        assert!((params.line_threshold_deg - 12.0).abs() < 1e-6);
        assert!(!params.line_shade);
        assert_eq!(params.toon_steps, 2);

        let notan_json = r#"{"render_mode":"Notan","notan_threshold":0.5}"#;
        let np: AnimePoseRenderParams = serde_json::from_str(notan_json).expect("notan json");
        assert_eq!(np.render_mode, AnimeRenderMode::Notan);
        assert!((np.notan_threshold - 0.5).abs() < 1e-6);

        let line_json =
            r#"{"render_mode":"LineArt","line_width":2.0,"line_shade":true,"toon_steps":3}"#;
        let lp: AnimePoseRenderParams = serde_json::from_str(line_json).expect("lineart json");
        assert_eq!(lp.render_mode, AnimeRenderMode::LineArt);
        assert!(lp.line_shade);
        assert_eq!(lp.toon_steps, 3);
    }

    #[test]
    fn notan_renders_two_tone_with_real_self_shadow_and_ssaa() {
        let receiver_only = build_procedural_pose_asset(false);
        let with_occluder = build_procedural_pose_asset(true);

        let mut params = AnimePoseRenderParams::default();
        params.render_mode = AnimeRenderMode::Notan;
        params.lighting_preset = AnimeLightingPreset::Studio;
        params.light_azimuth_deg = 25.0;
        params.light_elevation_deg = 25.0;
        params.yaw_deg = 0.0;
        params.pitch_deg = 0.0;
        params.base_distance = 2.4;
        params.target_y = 0.86;
        params.anime_correct_enabled = false;
        params.transparent_bg = true;
        params.notan_threshold = 0.35;

        let (w, h) = (160u32, 160u32);
        let img_no_occ = render_anime_pose_rgba(&receiver_only, &params, w, h);
        let img_occ = render_anime_pose_rgba(&with_occluder, &params, w, h);
        assert_eq!(img_occ.len(), (w * h * 4) as usize);

        // 透明底角落应完全透明
        assert_eq!(img_occ[3], 0);

        let light_u8 = [0xecu8, 0xe7, 0xde];
        let shadow_u8 = [0x6fu8, 0x69, 0x64];
        let color_dist = |px: &[u8], target: [u8; 3]| -> i32 {
            (px[0] as i32 - target[0] as i32).abs()
                + (px[1] as i32 - target[1] as i32).abs()
                + (px[2] as i32 - target[2] as i32).abs()
        };

        // 无遮挡器时，正面大板内部完全受光（#ece7de）
        let mut lit_no_occ = 0usize;
        let mut shadow_no_occ = 0usize;
        for px in img_no_occ.chunks_exact(4) {
            if px[3] == 255 {
                if color_dist(px, light_u8) <= 3 {
                    lit_no_occ += 1;
                } else if color_dist(px, shadow_u8) <= 3 {
                    shadow_no_occ += 1;
                }
            }
        }
        assert!(
            lit_no_occ > 1500,
            "receiver plate should be mostly lit: {lit_no_occ}"
        );
        assert_eq!(shadow_no_occ, 0, "receiver plate alone has no self-shadow");

        // 加入前方遮挡块后，既有亮面也有真实投影暗面，并且有 2× SSAA 半透明抗锯齿边缘
        let mut lit_occ = 0usize;
        let mut shadow_occ = 0usize;
        let mut partial_alpha = 0usize;
        for px in img_occ.chunks_exact(4) {
            if px[3] == 255 {
                if color_dist(px, light_u8) <= 3 {
                    lit_occ += 1;
                } else if color_dist(px, shadow_u8) <= 3 {
                    shadow_occ += 1;
                }
            } else if px[3] > 0 && px[3] < 255 {
                partial_alpha += 1;
            }
        }
        assert!(lit_occ > 800, "expected Notan lit pixels, got {lit_occ}");
        assert!(
            shadow_occ > 200,
            "expected Notan real cast/form shadow pixels, got {shadow_occ}"
        );
        assert!(
            partial_alpha > 10,
            "expected 2x SSAA partial alpha edge pixels, got {partial_alpha}"
        );

        // 不透明底保留工作室背景（角落不透明且不是纯白纸色）
        let mut params_opaque = params.clone();
        params_opaque.transparent_bg = false;
        let img_opaque = render_anime_pose_rgba(&with_occluder, &params_opaque, w, h);
        assert_eq!(img_opaque[3], 255);
        assert!(
            img_opaque[0] < 80,
            "expected dark studio backdrop in opaque Notan"
        );
    }

    #[test]
    fn studio_relighting_matches_clean_render_after_camera_asset_and_overlay_changes() {
        use std::sync::Arc;

        let mut studio = AnimePoseStudioRenderer::default();
        let asset = Arc::new(build_procedural_pose_asset(true));
        let mut p = AnimePoseRenderParams {
            render_mode: AnimeRenderMode::LineArt,
            lighting_preset: AnimeLightingPreset::Studio,
            base_distance: 2.4,
            target_y: 0.86,
            line_width: 3.75,
            line_shade: true,
            toon_steps: 3,
            transparent_bg: true,
            ..Default::default()
        };
        // 非整块尺寸，右边和下边都有不足一个块的尾部。
        let (w, h) = (187, 163);
        let mut previous = Vec::new();
        for angle in [-45.0, -10.0, 25.0, 53.0] {
            p.light_azimuth_deg = angle;
            let frame = studio.render(&asset, &p, w, h, None, None);
            assert!(
                frame != previous,
                "light direction should affect the preview"
            );
            assert!(frame == render_anime_pose_rgba(&asset, &p, w, h));
            previous = frame;
        }
        let reference = [255, 40, 20, 255];
        let overlay = Some((reference.as_slice(), 1, 1, 0.6));
        let over = studio.render(&asset, &p, w, h, overlay, None);
        assert!(over != previous);
        assert!(over == render_anime_pose_studio_rgba(&asset, &p, w, h, overlay, None));
        assert!(previous == studio.render(&asset, &p, w, h, None, None));

        p.fov_deg += 14.0;
        p.light_azimuth_deg += 18.0;
        let moved = studio.render(&asset, &p, w, h, None, None);
        assert!(moved != previous);
        assert!(moved == render_anime_pose_rgba(&asset, &p, w, h));

        let other = Arc::new(build_procedural_pose_asset(false));
        let replaced = studio.render(&other, &p, w, h, None, None);
        assert!(replaced != moved);
        assert!(replaced == render_anime_pose_rgba(&other, &p, w, h));
        p.line_shade = false;
        let ink = studio.render(&asset, &p, w, h, None, None);
        p.light_elevation_deg += 20.0;
        assert!(ink == studio.render(&asset, &p, w, h, None, None));
        p.zoom *= 1.3;
        assert!(
            studio.render(&asset, &p, h, w, None, None) == render_anime_pose_rgba(&asset, &p, h, w)
        );
        p.render_mode = AnimeRenderMode::Cel;
        let _ = studio.render(&asset, &p, w, h, None, None);
        assert!(!studio.has_preview());
    }

    #[test]
    fn lineart_renders_paper_transparent_ink_and_toon_shade_modes() {
        let asset = build_procedural_pose_asset(true);

        let mut params = AnimePoseRenderParams::default();
        params.render_mode = AnimeRenderMode::LineArt;
        params.lighting_preset = AnimeLightingPreset::Studio;
        params.light_azimuth_deg = 25.0;
        params.light_elevation_deg = 25.0;
        params.yaw_deg = 0.0;
        params.pitch_deg = 0.0;
        params.base_distance = 2.4;
        params.target_y = 0.86;
        params.anime_correct_enabled = false;
        params.line_width = 1.6;
        params.line_threshold_deg = 12.0;

        let (w, h) = (160u32, 160u32);

        // 1. 不透明暖纸底 + 纯墨线
        params.transparent_bg = false;
        params.line_shade = false;
        let paper_img = render_anime_pose_rgba(&asset, &params, w, h);
        assert_eq!(paper_img.len(), (w * h * 4) as usize);
        // 角落为暖纸色 #f4f1ea (244, 241, 234)
        assert!((paper_img[0] as i32 - 0xf4).abs() <= 1);
        assert!((paper_img[1] as i32 - 0xf1).abs() <= 1);
        assert!((paper_img[2] as i32 - 0xea).abs() <= 1);
        assert_eq!(paper_img[3], 255);
        let dark_ink_px = paper_img
            .chunks_exact(4)
            .filter(|px| px[0] < 90 && px[1] < 90 && px[2] < 90)
            .count();
        assert!(
            dark_ink_px > 200,
            "expected crisp ink contours on warm paper, got {dark_ink_px}"
        );

        // 2. 透明底纯墨线（#1d1b1a + 透明底）
        params.transparent_bg = true;
        params.line_shade = false;
        let trans_img = render_anime_pose_rgba(&asset, &params, w, h);
        assert_eq!(trans_img[3], 0, "corner must be transparent");
        let mut ink_rgb_ok = 0usize;
        let mut transparent_interior = 0usize;
        for px in trans_img.chunks_exact(4) {
            if px[3] == 0 {
                transparent_interior += 1;
            } else if px[3] > 160 {
                assert!(
                    (px[0] as i32 - 0x1d).abs() <= 2
                        && (px[1] as i32 - 0x1b).abs() <= 2
                        && (px[2] as i32 - 0x1a).abs() <= 2,
                    "transparent pure-ink pixel must be #1d1b1a, got {:?}",
                    px
                );
                ink_rgb_ok += 1;
            }
        }
        assert!(
            ink_rgb_ok > 180,
            "expected strong pure-ink contour pixels, got {ink_rgb_ok}"
        );
        assert!(
            transparent_interior > (w * h) as usize / 2,
            "background and flat interiors must remain transparent"
        );

        // 3. line_shade = true（2 阶与 3 阶明暗着色）
        params.transparent_bg = true;
        params.line_shade = true;
        params.toon_steps = 2;
        let shade2_img = render_anime_pose_rgba(&asset, &params, w, h);
        params.toon_steps = 3;
        let shade3_img = render_anime_pose_rgba(&asset, &params, w, h);

        let opaque_px_2 = shade2_img.chunks_exact(4).filter(|px| px[3] == 255).count();
        assert!(
            opaque_px_2 > 2000,
            "line_shade=true should fill shaded object interior, got {opaque_px_2}"
        );
        // 3 阶与 2 阶在球体曲面过渡带应有明显明暗差异
        let diff_2_3 = shade2_img
            .chunks_exact(4)
            .zip(shade3_img.chunks_exact(4))
            .filter(|(a, b)| {
                (a[0] as i32 - b[0] as i32).abs()
                    + (a[1] as i32 - b[1] as i32).abs()
                    + (a[2] as i32 - b[2] as i32).abs()
                    > 20
            })
            .count();
        assert!(
            diff_2_3 > 30,
            "expected 2-step vs 3-step toon shade difference on curved surface, got {diff_2_3}"
        );

        // 4. 原有 Cel / Sketch / Sculpt 模式零回归
        let mut p_cel = params.clone();
        p_cel.render_mode = AnimeRenderMode::Cel;
        p_cel.transparent_bg = false;
        let mut p_sketch = p_cel.clone();
        p_sketch.render_mode = AnimeRenderMode::Sketch;
        let mut p_sculpt = p_cel.clone();
        p_sculpt.render_mode = AnimeRenderMode::Sculpt;

        let img_cel = render_anime_pose_rgba(&asset, &p_cel, 96, 96);
        let img_sketch = render_anime_pose_rgba(&asset, &p_sketch, 96, 96);
        let img_sculpt = render_anime_pose_rgba(&asset, &p_sculpt, 96, 96);
        assert_ne!(img_cel, img_sketch);
        assert_ne!(img_cel, img_sculpt);
        assert_ne!(img_sketch, img_sculpt);
    }

    #[test]
    fn real_asset_notan_lineart_and_studio_overlays_work() {
        let Some(asset) = fixture_asset() else {
            return;
        };
        let cp = AnimeCustomPose::from_builtin("stand_natural");
        let mut params = AnimePoseRenderParams::default();
        params.custom_pose = Some(cp.clone());
        params.left_hand = cp.left_hand;
        params.right_hand = cp.right_hand;

        let (w, h) = (128u32, 160u32);
        let gizmo = crate::anime_pose_ik::build_pose_gizmo_overlay(
            &asset,
            &params,
            &cp,
            Some(6),
            None,
            w,
            h,
        );
        let ref_img = vec![255u8; 32 * 8 * 4];

        // Notan + Studio overlay
        params.render_mode = AnimeRenderMode::Notan;
        params.transparent_bg = false;
        let notan_clean = render_anime_pose_rgba(&asset, &params, w, h);
        let notan_studio = render_anime_pose_studio_rgba(
            &asset,
            &params,
            w,
            h,
            Some((&ref_img, 32, 8, 0.45)),
            Some(&gizmo),
        );
        assert_eq!(notan_clean.len(), (w * h * 4) as usize);
        assert_ne!(notan_clean, notan_studio);

        // LineArt + Studio overlay
        params.render_mode = AnimeRenderMode::LineArt;
        params.transparent_bg = false;
        params.line_shade = true;
        let line_clean = render_anime_pose_rgba(&asset, &params, w, h);
        let line_studio = render_anime_pose_studio_rgba(
            &asset,
            &params,
            w,
            h,
            Some((&ref_img, 32, 8, 0.45)),
            Some(&gizmo),
        );
        assert_eq!(line_clean.len(), (w * h * 4) as usize);
        assert_ne!(line_clean, line_studio);
    }

    #[test]
    fn camera_pan_tracks_screen_delta_1_to_1_across_angles() {
        let cases = [
            (0.0_f32, 0.0_f32, 1.0_f32, 1.25_f32),
            (90.0, 0.0, 1.6, 0.8),
            (36.0, -28.0, 2.2, 1.0),
            (-135.0, 22.0, 0.85, 1.5),
        ];
        let (w, h) = (560.0_f32, 480.0_f32);
        let dx_norm = 0.18_f32;
        let dy_norm = -0.14_f32;

        for (yaw, pitch, zoom, aspect_mul) in cases {
            let vw = w * aspect_mul;
            let aspect = vw / h;
            let mut params = AnimePoseRenderParams::default();
            params.yaw_deg = yaw;
            params.pitch_deg = pitch;
            params.zoom = zoom;

            let anchor = params.camera_target();
            let (_, view0, proj0) = AnimePoseAsset::camera_matrices(&params, aspect);
            let (p0, _) = AnimePoseAsset::project_world_point(anchor, &view0, &proj0, vw, h)
                .expect("anchor should project before pan");

            let delta = AnimePoseRenderParams::pan_target_delta(
                params.yaw_deg,
                params.pitch_deg,
                params.roll_deg,
                params.zoom,
                params.base_distance,
                params.fov_deg,
                aspect,
                dx_norm,
                dy_norm,
            );
            params.target_x += delta.x;
            params.target_y += delta.y;
            params.target_z += delta.z;

            let (_, view1, proj1) = AnimePoseAsset::camera_matrices(&params, aspect);
            let (p1, _) = AnimePoseAsset::project_world_point(anchor, &view1, &proj1, vw, h)
                .expect("anchor should project after pan");

            let expected_dx = dx_norm * vw;
            let expected_dy = dy_norm * h;
            assert!(
                ((p1.x - p0.x) - expected_dx).abs() < 0.25,
                "yaw={yaw} pitch={pitch}: dx got {}, expected {expected_dx}",
                p1.x - p0.x
            );
            assert!(
                ((p1.y - p0.y) - expected_dy).abs() < 0.25,
                "yaw={yaw} pitch={pitch}: dy got {}, expected {expected_dy}",
                p1.y - p0.y
            );
        }
    }

    #[test]
    fn camera_roll_rotates_image_clockwise_and_keeps_pan_1_to_1() {
        let (w, h) = (480.0_f32, 480.0_f32);
        let aspect = w / h;
        let mut params = AnimePoseRenderParams::default();
        params.yaw_deg = 0.0;
        params.pitch_deg = 0.0;
        params.roll_deg = 90.0;

        // 1. 正向 roll_deg = +90° 应将目标点正上方的点旋转到屏幕右侧（顺时针 90°）
        let anchor = params.camera_target();
        let above = anchor + Vec3::new(0.0, 0.4, 0.0);
        let (_, view, proj) = AnimePoseAsset::camera_matrices(&params, aspect);
        let (p_anchor, _) = AnimePoseAsset::project_world_point(anchor, &view, &proj, w, h)
            .expect("anchor should project");
        let (p_above, _) = AnimePoseAsset::project_world_point(above, &view, &proj, w, h)
            .expect("above should project");
        assert!(
            p_above.x > p_anchor.x + 20.0 && (p_above.y - p_anchor.y).abs() < 0.5,
            "roll=+90° 时头顶应旋至右侧，实际 anchor={p_anchor:?}, above={p_above:?}"
        );

        // 2. 在已旋转视角（含非零 yaw/pitch/roll）下执行平移，仍应保持 1:1 跟手
        params.yaw_deg = 32.0;
        params.pitch_deg = -18.0;
        params.roll_deg = -47.5;
        let (dx_norm, dy_norm) = (0.16_f32, 0.11_f32);
        let (_, view0, proj0) = AnimePoseAsset::camera_matrices(&params, aspect);
        let (p0, _) = AnimePoseAsset::project_world_point(anchor, &view0, &proj0, w, h).unwrap();
        let delta = AnimePoseRenderParams::pan_target_delta(
            params.yaw_deg,
            params.pitch_deg,
            params.roll_deg,
            params.zoom,
            params.base_distance,
            params.fov_deg,
            aspect,
            dx_norm,
            dy_norm,
        );
        params.target_x += delta.x;
        params.target_y += delta.y;
        params.target_z += delta.z;
        let (_, view1, proj1) = AnimePoseAsset::camera_matrices(&params, aspect);
        let (p1, _) = AnimePoseAsset::project_world_point(anchor, &view1, &proj1, w, h).unwrap();
        assert!(((p1.x - p0.x) - dx_norm * w).abs() < 0.25);
        assert!(((p1.y - p0.y) - dy_norm * h).abs() < 0.25);
    }
}
