use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::rig::clamp_anatomical_bone_degs;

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
