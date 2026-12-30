//! 人台骨架关节索引、DOF 规格与站立/上肢/下肢预设姿态。

use crate::handref::types::{HandSide, TORSO_ANGLE_COUNT, TORSO_JOINT_COUNT};
use glam::{Quat, Vec3};

/// 人台在场景空间中的缩放比例（与 HandRef `TORSO_SCALE` 一致）。
pub const TORSO_SCALE: f32 = 0.4;

/// 上/下半身标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyHalf {
    Upper,
    Lower,
}

/// 17 个关节名称，父关节严格排在子关节之前，便于正向运动学顺序遍历。
pub const TORSO_JOINTS: [&str; TORSO_JOINT_COUNT] = [
    "pelvis",
    "chest",
    "neck",
    "shoulder-right",
    "elbow-right",
    "wrist-right",
    "shoulder-left",
    "elbow-left",
    "wrist-left",
    "hip-right",
    "knee-right",
    "ankle-right",
    "toe-right",
    "hip-left",
    "knee-left",
    "ankle-left",
    "toe-left",
];

pub const JOINT_PELVIS: usize = 0;
pub const JOINT_CHEST: usize = 1;
pub const JOINT_NECK: usize = 2;
pub const JOINT_SHOULDER_R: usize = 3;
pub const JOINT_ELBOW_R: usize = 4;
pub const JOINT_WRIST_R: usize = 5;
pub const JOINT_SHOULDER_L: usize = 6;
pub const JOINT_ELBOW_L: usize = 7;
pub const JOINT_WRIST_L: usize = 8;
pub const JOINT_HIP_R: usize = 9;
pub const JOINT_KNEE_R: usize = 10;
pub const JOINT_ANKLE_R: usize = 11;
pub const JOINT_TOE_R: usize = 12;
pub const JOINT_HIP_L: usize = 13;
pub const JOINT_KNEE_L: usize = 14;
pub const JOINT_ANKLE_L: usize = 15;
pub const JOINT_TOE_L: usize = 16;

/// 每个关节的父关节下标（根骨盆为 -1）。
pub const TORSO_PARENT: [i32; TORSO_JOINT_COUNT] = [
    -1, // pelvis
    0,  // chest
    1,  // neck
    1,  // shoulder-right
    3,  // elbow-right
    4,  // wrist-right
    1,  // shoulder-left
    6,  // elbow-left
    7,  // wrist-left
    0,  // hip-right
    9,  // knee-right
    10, // ankle-right
    11, // toe-right
    0,  // hip-left
    13, // knee-left
    14, // ankle-left
    15, // toe-left
];

/// 每个关节的第一个子关节（末端为 -1）。
pub const TORSO_CHILD: [i32; TORSO_JOINT_COUNT] = [
    1,  // pelvis -> chest
    2,  // chest -> neck
    -1, // neck
    4,  // shoulder-right -> elbow-right
    5,  // elbow-right -> wrist-right
    -1, // wrist-right
    7,  // shoulder-left -> elbow-left
    8,  // elbow-left -> wrist-left
    -1, // wrist-left
    10, // hip-right -> knee-right
    11, // knee-right -> ankle-right
    12, // ankle-right -> toe-right
    -1, // toe-right
    14, // hip-left -> knee-left
    15, // knee-left -> ankle-left
    16, // ankle-left -> toe-left
    -1, // toe-left
];

/// 关节所在左右侧（躯干中线为 None）。
pub fn joint_side(joint: usize) -> Option<HandSide> {
    match joint {
        JOINT_SHOULDER_R | JOINT_ELBOW_R | JOINT_WRIST_R | JOINT_HIP_R | JOINT_KNEE_R
        | JOINT_ANKLE_R | JOINT_TOE_R => Some(HandSide::Right),
        JOINT_SHOULDER_L | JOINT_ELBOW_L | JOINT_WRIST_L | JOINT_HIP_L | JOINT_KNEE_L
        | JOINT_ANKLE_L | JOINT_TOE_L => Some(HandSide::Left),
        _ => None,
    }
}

/// 关节自由度规格（共 27 DOF，与 HandRef `TORSO_DOFS` 逐一对应）。
#[derive(Debug, Clone, Copy)]
pub struct TorsoDofSpec {
    pub index: usize,
    pub joint: usize,
    pub key: &'static str,
    /// 0 = X, 1 = Y, 2 = Z
    pub axis: usize,
    pub sign: f32,
    pub min_deg: f32,
    pub max_deg: f32,
    pub twist: bool,
}

impl TorsoDofSpec {
    pub fn min_rad(self) -> f32 {
        self.min_deg.to_radians()
    }
    pub fn max_rad(self) -> f32 {
        self.max_deg.to_radians()
    }
}

pub const TORSO_DOFS: [TorsoDofSpec; TORSO_ANGLE_COUNT] = [
    // pelvis (0..2)
    TorsoDofSpec {
        index: 0,
        joint: JOINT_PELVIS,
        key: "flexion",
        axis: 0,
        sign: 1.0,
        min_deg: -40.0,
        max_deg: 40.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 1,
        joint: JOINT_PELVIS,
        key: "lateral",
        axis: 2,
        sign: 1.0,
        min_deg: -25.0,
        max_deg: 25.0,
        twist: false,
    },
    // chest (2..5)
    TorsoDofSpec {
        index: 2,
        joint: JOINT_CHEST,
        key: "flexion",
        axis: 0,
        sign: 1.0,
        min_deg: -45.0,
        max_deg: 75.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 3,
        joint: JOINT_CHEST,
        key: "lateral",
        axis: 2,
        sign: 1.0,
        min_deg: -40.0,
        max_deg: 40.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 4,
        joint: JOINT_CHEST,
        key: "twist",
        axis: 1,
        sign: 1.0,
        min_deg: -60.0,
        max_deg: 60.0,
        twist: true,
    },
    // shoulder-right (5..8)
    TorsoDofSpec {
        index: 5,
        joint: JOINT_SHOULDER_R,
        key: "forward",
        axis: 0,
        sign: -1.0,
        min_deg: -50.0,
        max_deg: 180.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 6,
        joint: JOINT_SHOULDER_R,
        key: "sideways",
        axis: 2,
        sign: -1.0,
        min_deg: -20.0,
        max_deg: 180.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 7,
        joint: JOINT_SHOULDER_R,
        key: "rotation",
        axis: 1,
        sign: 1.0,
        min_deg: -80.0,
        max_deg: 80.0,
        twist: true,
    },
    // elbow-right (8..10)
    TorsoDofSpec {
        index: 8,
        joint: JOINT_ELBOW_R,
        key: "flexion",
        axis: 0,
        sign: -1.0,
        min_deg: 0.0,
        max_deg: 150.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 9,
        joint: JOINT_ELBOW_R,
        key: "pronation",
        axis: 1,
        sign: 1.0,
        min_deg: -80.0,
        max_deg: 90.0,
        twist: true,
    },
    // shoulder-left (10..13)
    TorsoDofSpec {
        index: 10,
        joint: JOINT_SHOULDER_L,
        key: "forward",
        axis: 0,
        sign: -1.0,
        min_deg: -50.0,
        max_deg: 180.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 11,
        joint: JOINT_SHOULDER_L,
        key: "sideways",
        axis: 2,
        sign: -1.0,
        min_deg: -20.0,
        max_deg: 180.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 12,
        joint: JOINT_SHOULDER_L,
        key: "rotation",
        axis: 1,
        sign: 1.0,
        min_deg: -80.0,
        max_deg: 80.0,
        twist: true,
    },
    // elbow-left (13..15)
    TorsoDofSpec {
        index: 13,
        joint: JOINT_ELBOW_L,
        key: "flexion",
        axis: 0,
        sign: -1.0,
        min_deg: 0.0,
        max_deg: 150.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 14,
        joint: JOINT_ELBOW_L,
        key: "pronation",
        axis: 1,
        sign: 1.0,
        min_deg: -80.0,
        max_deg: 90.0,
        twist: true,
    },
    // hip-right (15..18)
    TorsoDofSpec {
        index: 15,
        joint: JOINT_HIP_R,
        key: "forward",
        axis: 0,
        sign: -1.0,
        min_deg: -35.0,
        max_deg: 125.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 16,
        joint: JOINT_HIP_R,
        key: "sideways",
        axis: 2,
        sign: -1.0,
        min_deg: -30.0,
        max_deg: 70.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 17,
        joint: JOINT_HIP_R,
        key: "rotation",
        axis: 1,
        sign: 1.0,
        min_deg: -60.0,
        max_deg: 55.0,
        twist: true,
    },
    // knee-right (18)
    TorsoDofSpec {
        index: 18,
        joint: JOINT_KNEE_R,
        key: "flexion",
        axis: 0,
        sign: 1.0,
        min_deg: 0.0,
        max_deg: 150.0,
        twist: false,
    },
    // ankle-right (19..21)
    TorsoDofSpec {
        index: 19,
        joint: JOINT_ANKLE_R,
        key: "dorsiflexion",
        axis: 0,
        sign: -1.0,
        min_deg: -60.0,
        max_deg: 35.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 20,
        joint: JOINT_ANKLE_R,
        key: "rotation",
        axis: 1,
        sign: 1.0,
        min_deg: -15.0,
        max_deg: 15.0,
        twist: true,
    },
    // hip-left (21..24)
    TorsoDofSpec {
        index: 21,
        joint: JOINT_HIP_L,
        key: "forward",
        axis: 0,
        sign: -1.0,
        min_deg: -35.0,
        max_deg: 125.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 22,
        joint: JOINT_HIP_L,
        key: "sideways",
        axis: 2,
        sign: -1.0,
        min_deg: -30.0,
        max_deg: 70.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 23,
        joint: JOINT_HIP_L,
        key: "rotation",
        axis: 1,
        sign: 1.0,
        min_deg: -60.0,
        max_deg: 55.0,
        twist: true,
    },
    // knee-left (24)
    TorsoDofSpec {
        index: 24,
        joint: JOINT_KNEE_L,
        key: "flexion",
        axis: 0,
        sign: 1.0,
        min_deg: 0.0,
        max_deg: 150.0,
        twist: false,
    },
    // ankle-left (25..27)
    TorsoDofSpec {
        index: 25,
        joint: JOINT_ANKLE_L,
        key: "dorsiflexion",
        axis: 0,
        sign: -1.0,
        min_deg: -60.0,
        max_deg: 35.0,
        twist: false,
    },
    TorsoDofSpec {
        index: 26,
        joint: JOINT_ANKLE_L,
        key: "rotation",
        axis: 1,
        sign: 1.0,
        min_deg: -15.0,
        max_deg: 15.0,
        twist: true,
    },
];

pub type TorsoAngles = [f32; TORSO_ANGLE_COUNT];

/// 静止姿态关节角（全 0）。
pub fn rest_torso_angles() -> TorsoAngles {
    [0.0; TORSO_ANGLE_COUNT]
}

/// 沿 X 镜像向量。
#[inline]
pub fn mirror_x(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

/// 沿 X 镜像四元数旋转（S·R·S）：X 分量不变，Y/Z 分量取反。
#[inline]
pub fn mirror_rotation(q: Quat) -> Quat {
    Quat::from_xyzw(q.x, -q.y, -q.z, q.w)
}

/// 27 DOF 关节角（弧度）→ 17 关节局部四元数旋转。
pub fn torso_pose_from_angles(angles: &[f32; TORSO_ANGLE_COUNT]) -> [Quat; TORSO_JOINT_COUNT] {
    let mut out = [Quat::IDENTITY; TORSO_JOINT_COUNT];
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let mut d = 0usize;
    for joint in 0..TORSO_JOINT_COUNT {
        let mut swing = Vec3::ZERO;
        let first = d;
        while d < TORSO_ANGLE_COUNT && TORSO_DOFS[d].joint == joint {
            let dof = TORSO_DOFS[d];
            if !dof.twist {
                match dof.axis {
                    0 => swing.x += dof.sign * angles[d],
                    1 => swing.y += dof.sign * angles[d],
                    _ => swing.z += dof.sign * angles[d],
                }
            }
            d += 1;
        }
        let mag = swing.length();
        let mut q = if mag > 1e-7 {
            Quat::from_axis_angle(swing / mag, mag)
        } else {
            Quat::IDENTITY
        };
        for k in first..d {
            let dof = TORSO_DOFS[k];
            if dof.twist {
                q *= Quat::from_axis_angle(axes[dof.axis], dof.sign * angles[k]);
            }
        }
        if joint_side(joint) == Some(HandSide::Left) {
            q = mirror_rotation(q);
        }
        out[joint] = q.normalize();
    }
    out
}

/// 上装 6 预设 ID。
pub const UPPER_PRESET_IDS: [&str; 6] = ["stand", "akimbo", "hold", "reach", "raise", "twist"];
/// 下装 6 预设 ID。
pub const LOWER_PRESET_IDS: [&str; 6] =
    ["upright", "sit", "kneesTogether", "squat", "wSit", "seiza"];

pub(super) fn set_dof_deg(angles: &mut TorsoAngles, joint: usize, key: &str, deg: f32) {
    if let Some(spec) = TORSO_DOFS.iter().find(|d| d.joint == joint && d.key == key) {
        angles[spec.index] = deg.to_radians();
    }
}

/// 根据预设名称生成 27 DOF 关节角（与 HandRef `presets.ts` 精确一致）。
pub fn torso_angles_by_preset(id: &str) -> Option<TorsoAngles> {
    let mut a = rest_torso_angles();
    match id {
        "stand" => {
            for s in [JOINT_SHOULDER_R, JOINT_SHOULDER_L] {
                set_dof_deg(&mut a, s, "sideways", 8.0);
            }
            for e in [JOINT_ELBOW_R, JOINT_ELBOW_L] {
                set_dof_deg(&mut a, e, "flexion", 12.0);
                set_dof_deg(&mut a, e, "pronation", 15.0);
            }
        }
        "akimbo" => {
            set_dof_deg(&mut a, JOINT_CHEST, "flexion", -3.0);
            for s in [JOINT_SHOULDER_R, JOINT_SHOULDER_L] {
                set_dof_deg(&mut a, s, "sideways", 45.0);
                set_dof_deg(&mut a, s, "forward", -8.0);
                set_dof_deg(&mut a, s, "rotation", 80.0);
            }
            for e in [JOINT_ELBOW_R, JOINT_ELBOW_L] {
                set_dof_deg(&mut a, e, "flexion", 95.0);
                set_dof_deg(&mut a, e, "pronation", 10.0);
            }
        }
        "hold" => {
            for s in [JOINT_SHOULDER_R, JOINT_SHOULDER_L] {
                set_dof_deg(&mut a, s, "forward", 12.0);
                set_dof_deg(&mut a, s, "sideways", 10.0);
                set_dof_deg(&mut a, s, "rotation", 10.0);
            }
            for e in [JOINT_ELBOW_R, JOINT_ELBOW_L] {
                set_dof_deg(&mut a, e, "flexion", 95.0);
                set_dof_deg(&mut a, e, "pronation", 60.0);
            }
        }
        "reach" => {
            set_dof_deg(&mut a, JOINT_CHEST, "flexion", 8.0);
            for s in [JOINT_SHOULDER_R, JOINT_SHOULDER_L] {
                set_dof_deg(&mut a, s, "forward", 80.0);
                set_dof_deg(&mut a, s, "sideways", 8.0);
            }
            for e in [JOINT_ELBOW_R, JOINT_ELBOW_L] {
                set_dof_deg(&mut a, e, "flexion", 15.0);
                set_dof_deg(&mut a, e, "pronation", 50.0);
            }
        }
        "raise" => {
            set_dof_deg(&mut a, JOINT_CHEST, "lateral", -8.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_R, "sideways", 150.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_R, "forward", 20.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_R, "rotation", -10.0);
            set_dof_deg(&mut a, JOINT_ELBOW_R, "flexion", 25.0);
            set_dof_deg(&mut a, JOINT_ELBOW_R, "pronation", 20.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_L, "sideways", 13.0);
            set_dof_deg(&mut a, JOINT_ELBOW_L, "flexion", 12.0);
            set_dof_deg(&mut a, JOINT_ELBOW_L, "pronation", 15.0);
        }
        "twist" => {
            set_dof_deg(&mut a, JOINT_CHEST, "twist", 35.0);
            set_dof_deg(&mut a, JOINT_CHEST, "flexion", 6.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_R, "forward", 45.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_R, "sideways", 12.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_R, "rotation", 20.0);
            set_dof_deg(&mut a, JOINT_ELBOW_R, "flexion", 70.0);
            set_dof_deg(&mut a, JOINT_ELBOW_R, "pronation", 40.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_L, "forward", -25.0);
            set_dof_deg(&mut a, JOINT_SHOULDER_L, "sideways", 15.0);
            set_dof_deg(&mut a, JOINT_ELBOW_L, "flexion", 25.0);
            set_dof_deg(&mut a, JOINT_ELBOW_L, "pronation", 15.0);
        }
        "upright" => {
            set_dof_deg(&mut a, JOINT_HIP_R, "rotation", 7.0);
            set_dof_deg(&mut a, JOINT_HIP_L, "rotation", 7.0);
        }
        "sit" => {
            set_dof_deg(&mut a, JOINT_PELVIS, "flexion", -10.0);
            set_dof_deg(&mut a, JOINT_CHEST, "flexion", 10.0);
            set_dof_deg(&mut a, JOINT_HIP_R, "forward", 72.6);
            set_dof_deg(&mut a, JOINT_HIP_R, "sideways", 9.0);
            set_dof_deg(&mut a, JOINT_HIP_R, "rotation", -19.5);
            set_dof_deg(&mut a, JOINT_KNEE_R, "flexion", 96.0);
            set_dof_deg(&mut a, JOINT_ANKLE_R, "dorsiflexion", 11.0);
            set_dof_deg(&mut a, JOINT_ANKLE_R, "rotation", 8.5);
            set_dof_deg(&mut a, JOINT_HIP_L, "forward", 76.0);
            set_dof_deg(&mut a, JOINT_HIP_L, "sideways", -11.0);
            set_dof_deg(&mut a, JOINT_HIP_L, "rotation", 18.5);
            set_dof_deg(&mut a, JOINT_KNEE_L, "flexion", 97.0);
            set_dof_deg(&mut a, JOINT_ANKLE_L, "dorsiflexion", 10.0);
            set_dof_deg(&mut a, JOINT_ANKLE_L, "rotation", 5.0);
        }
        "kneesTogether" => {
            set_dof_deg(&mut a, JOINT_PELVIS, "flexion", -12.0);
            set_dof_deg(&mut a, JOINT_HIP_R, "forward", 72.0);
            set_dof_deg(&mut a, JOINT_HIP_R, "sideways", 1.5);
            set_dof_deg(&mut a, JOINT_HIP_R, "rotation", 1.0);
            set_dof_deg(&mut a, JOINT_KNEE_R, "flexion", 95.0);
            set_dof_deg(&mut a, JOINT_ANKLE_R, "dorsiflexion", 10.0);
            set_dof_deg(&mut a, JOINT_HIP_L, "forward", 72.8);
            set_dof_deg(&mut a, JOINT_HIP_L, "sideways", 1.5);
            set_dof_deg(&mut a, JOINT_HIP_L, "rotation", -1.0);
            set_dof_deg(&mut a, JOINT_KNEE_L, "flexion", 88.0);
            set_dof_deg(&mut a, JOINT_ANKLE_L, "dorsiflexion", 3.0);
        }
        "squat" => {
            set_dof_deg(&mut a, JOINT_PELVIS, "flexion", -26.0);
            set_dof_deg(&mut a, JOINT_CHEST, "flexion", 48.0);
            for (h, k, an) in [
                (JOINT_HIP_R, JOINT_KNEE_R, JOINT_ANKLE_R),
                (JOINT_HIP_L, JOINT_KNEE_L, JOINT_ANKLE_L),
            ] {
                set_dof_deg(&mut a, h, "forward", 84.0);
                set_dof_deg(&mut a, h, "sideways", 3.0);
                set_dof_deg(&mut a, h, "rotation", -3.0);
                set_dof_deg(&mut a, k, "flexion", 140.0);
                set_dof_deg(&mut a, an, "dorsiflexion", 30.0);
                set_dof_deg(&mut a, an, "rotation", 7.0);
            }
        }
        "wSit" => {
            set_dof_deg(&mut a, JOINT_PELVIS, "flexion", -7.0);
            for (h, k, an) in [
                (JOINT_HIP_R, JOINT_KNEE_R, JOINT_ANKLE_R),
                (JOINT_HIP_L, JOINT_KNEE_L, JOINT_ANKLE_L),
            ] {
                set_dof_deg(&mut a, h, "forward", 66.6);
                set_dof_deg(&mut a, h, "sideways", 7.0);
                set_dof_deg(&mut a, h, "rotation", 55.0);
                set_dof_deg(&mut a, k, "flexion", 150.0);
                set_dof_deg(&mut a, an, "dorsiflexion", -51.0);
            }
        }
        "seiza" => {
            for (h, k, an) in [
                (JOINT_HIP_R, JOINT_KNEE_R, JOINT_ANKLE_R),
                (JOINT_HIP_L, JOINT_KNEE_L, JOINT_ANKLE_L),
            ] {
                set_dof_deg(&mut a, h, "forward", 60.6);
                set_dof_deg(&mut a, h, "sideways", 1.0);
                set_dof_deg(&mut a, h, "rotation", 3.0);
                set_dof_deg(&mut a, k, "flexion", 150.0);
                set_dof_deg(&mut a, an, "dorsiflexion", -60.0);
            }
        }
        _ => return None,
    }
    Some(a)
}
